use std::time::Instant;

use harmonigraph_ui::SharedState;

use super::clock::ClockMapper;
use super::input::DisplayClock;
use super::ASSUMED_SURFACE_FORMAT;

/// State shared between the plugin (which owns the ring buffer producer)
/// and the GUI thread. Lives for the whole plugin lifetime; the editor
/// window may open and close many times around it.
pub struct EditorShared {
    /// The clock frames draw by. The input it maps is the input worker's
    /// ([`LiveInput`](super::input::LiveInput)), out of this lock.
    pub(crate) clock: DisplayClock,
    /// Crate-visible because [`crate::background`] shares this state with the
    /// frame, and shares more of it than a drainer would need: its holds of
    /// the editor lock install a host restore into this field WHOLE — dock,
    /// camera, view and every setting, off the GUI thread (see
    /// [`EditorLock`](super::EditorLock)) — and it logs a failure to start
    /// into the same console. Its tests read back the history it filled.
    pub(crate) ui: SharedState,
    /// The host gestures the editor holds open ([`super::gestures`]).
    pub(crate) gestures: std::cell::Cell<super::gestures::Gestures>,
    /// Take recording, driven from the Video pane's toggle.
    ///
    /// `pub(crate)` for the same reason [`ui`](Self::ui) is: the input worker
    /// polls the end of a take through this state, and its tests read back
    /// what that round decided.
    pub(crate) take: harmonigraph_record::Control,
    /// Whether the transport was rolling as of the last
    /// [`poll_take_end`](Self::poll_take_end), for the status line. Derived,
    /// not authoritative.
    take_rolling: bool,
    /// The recorder's note count for the current take, as of the last
    /// [`poll_take_end`](Self::poll_take_end), for the status line.
    take_last_count: u64,
    /// When [`poll_take_end`](Self::poll_take_end) first found the transport
    /// stopped, on [`DisplayClock::now`]'s clock, while a take is recording and
    /// it has stayed stopped since. Debounces the OnTransportStop trigger: a
    /// host reporting one still block mid-playback must not end a take.
    take_still_since: Option<f64>,
    /// The device every window of this editor opens on (#698). Here rather
    /// than on the editor because activation creates it, before any window,
    /// and starts compiling on it ([`super::start_graphics`]).
    pub(crate) gpu_context: egui_baseview::SharedGpuContext,
}

impl EditorShared {
    pub fn new(take: harmonigraph_record::Control) -> Self {
        EditorShared {
            clock: DisplayClock { start: Instant::now(), mapper: ClockMapper::new() },
            ui: SharedState::new(ASSUMED_SURFACE_FORMAT),
            gestures: Default::default(),
            take,
            take_rolling: false,
            take_last_count: 0,
            take_still_since: None,
            gpu_context: egui_baseview::SharedGpuContext::default(),
        }
    }

    /// Seconds the transport must be still before OnTransportStop ends a
    /// take: long enough to ride out a host reporting one stalled block (a
    /// 4096-sample block at 48 kHz is 85 ms), short enough that the render
    /// feels immediate.
    ///
    /// Counted in seconds rather than in calls to
    /// [`poll_take_end`](Self::poll_take_end), because its one caller, the
    /// input worker, calls it every [`POLL`](crate::background::POLL) with the
    /// window open and every [`SHUT_POLL`](crate::background::SHUT_POLL) with
    /// it shut. Counted in calls, as when frames polled too, the same debounce
    /// ran from 139 ms to 1.3 s (#1567). It starts at the first poll to find
    /// the transport still, so a take ends up to one poll interval after this.
    pub(crate) const STOP_SECONDS: f64 = 0.4;

    /// One editor pass's share of the take, around `draw`, the pass's UI:
    /// the recorder's progress mirrored into the Video pane before it draws,
    /// and what the pane asked for (Record, Stop, the export actions)
    /// applied after, in the pass that received the click. Applied at the
    /// next pass instead, a click followed by the editor going unseen would
    /// wait for it to be seen again, since an unseen editor runs no passes.
    pub(super) fn take_pass<R>(&mut self, draw: impl FnOnce(&mut Self) -> R) -> R {
        self.mirror_take();
        let drawn = draw(self);
        self.apply_take_commands();
        drawn
    }

    /// Reflect the Video pane's toggle and export actions into the recorder.
    fn apply_take_commands(&mut self) {
        let recording = self.take.is_recording();
        if self.ui.workspace.interaction.take.recording && !recording {
            // Start from the CURRENT look, not the last-saved one: what
            // is on screen right now is what the render should reproduce.
            self.take_last_count = 0;
            // Every take records audio, rather than from a setting: the
            // render uses the selected analysis input as the spectrogram,
            // aligned to the picture by construction (no bounce, no offset).
            // Silent-but-harmless if no audio reaches that input.
            self.take.start(self.ui.picture.appearance.serialize());
            if self.take.is_recording() && self.ui.workspace.interaction.prefs.clear_on_record {
                self.ui.picture.clear_accumulated();
            }
        } else if !self.ui.workspace.interaction.take.recording && recording {
            self.take.stop();
        }
        for action in std::mem::take(&mut self.ui.workspace.interaction.take.export_actions) {
            match action {
                harmonigraph_ui::ExportAction::Queue { take, appearance, size } => {
                    self.take.queue_export(take, appearance, size)
                }
                harmonigraph_ui::ExportAction::Cancel(id) => self.take.cancel_export(id),
                harmonigraph_ui::ExportAction::Retry(id) => self.take.retry_export(id),
                harmonigraph_ui::ExportAction::ClearFinished => self.take.clear_finished_exports(),
                harmonigraph_ui::ExportAction::OpenTakeFolder => {
                    open_folder(&harmonigraph_record::take_dir())
                }
                harmonigraph_ui::ExportAction::Reveal(video) => reveal_file(&video),
            }
        }
    }

    /// Reflect the recorder's progress into the Video pane, before it draws.
    fn mirror_take(&mut self) {
        // The plugin can record; the control is hidden in shells that
        // can't (the standalone uses an env var instead).
        self.ui.workspace.interaction.take.supported = true;
        self.ui.workspace.interaction.take.last_take = self.take.last_take();
        // As the input worker's last step left them: it alone polls the end.
        self.take.tick(self.take_rolling, self.take_last_count);
        self.ui.workspace.interaction.take.status = self.take.status();
        self.ui.workspace.interaction.take.exports = self.take.export_jobs();
        // The shell may have refused to start (unwritable directory);
        // don't leave the indicator claiming otherwise.
        self.ui.workspace.interaction.take.recording = self.take.is_recording();
        // Steady dot vs. breathing one: whether capture is actually happening.
        self.ui.workspace.interaction.take.rolling = self.take_rolling;
    }

    /// Everything that can end a take without you clicking anything: publish
    /// the two settings the audio thread decides on, then act on whichever
    /// signal came back.
    ///
    /// **The input worker's alone, called every step, window open or shut.**
    /// Every trigger but `OnDisarm` decides here, and a frame runs only while
    /// the editor can be seen: polled from frames, a take armed and then left
    /// with the window closed — a Bitwig audio export is exactly that — or
    /// with it unseen never ended itself and never rendered, whichever
    /// trigger was chosen. It is also the one publisher of the two settings,
    /// so they reach the audio thread within a step of changing.
    ///
    /// Nothing here draws or reads a widget, which is what makes it callable
    /// from that thread: it moves settings out to the recorder and take state
    /// back into `Interaction`, and the next frame — whenever there is one —
    /// mirrors and draws what it left ([`take_pass`](Self::take_pass)).
    pub(crate) fn poll_take_end(&mut self) {
        self.poll_take_end_at(self.clock.now());
    }

    /// [`poll_take_end`](Self::poll_take_end) at `now` on [`DisplayClock::now`]'s
    /// clock, which times the OnTransportStop debounce
    /// ([`STOP_SECONDS`](Self::STOP_SECONDS)): tests date polls rather than
    /// wait for them.
    fn poll_take_end_at(&mut self, now: f64) {
        // Counted by the recorder, which every note reaches the take through:
        // the Hub publishes it there, and nothing in `process` sees it (#818).
        let count = self.take.captured();
        self.take_last_count = count;
        // The audio thread's own view, rather than inferring it from
        // events arriving: music has gaps, and a gap is not a stop.
        self.take_rolling = self.take.is_rolling();

        // Loop end finishes at the wrap.
        let trigger = self.ui.picture.appearance.render.trigger;
        let ends_at_rewind = trigger.ends_at_rewind();
        self.take.set_end_at_rewind(ends_at_rewind);
        // And the bar it ends at, which is `None` under every other trigger —
        // so a stop bar saved in a project cannot end a take recorded under one
        // of them.
        self.take.set_stop_bar(self.ui.picture.appearance.render.stop_at_bar());

        // Honor the audio-owned completion even if the trigger changed before
        // this poll.
        let ended = self.take.has_ended();
        if self.take.is_recording() && ended {
            self.ui.workspace.interaction.take.recording = false;
            self.take.stop();
        }

        // "The take is done" as soon as the transport stops, if asked —
        // so a play-through or an audio export yields a video with
        // nothing further to click.
        if self.take.is_recording()
            && self.ui.picture.appearance.render.trigger
                == harmonigraph_ui::RenderTrigger::OnTransportStop
        {
            // Only after the take has rolled: arming ahead of the downbeat
            // must not immediately end the take.
            if self.take_rolling || !self.take.has_rolled() {
                self.take_still_since = None;
            } else {
                let since = *self.take_still_since.get_or_insert(now);
                if now >= since + Self::STOP_SECONDS {
                    self.ui.workspace.interaction.take.recording = false;
                    self.take.stop();
                }
            }
        } else {
            self.take_still_since = None;
        }
    }

    /// Two [`poll_take_end`](Self::poll_take_end)s a whole OnTransportStop
    /// debounce apart, the second dated that far ahead rather than waited for.
    /// Ahead of the running input worker's own polls, so it cannot be the one
    /// whose clock the debounce started on and leave this one short.
    #[cfg(test)]
    pub(crate) fn poll_through_stop_debounce(&mut self) {
        let now = self.clock.now();
        self.poll_take_end_at(now);
        self.poll_take_end_at(now + Self::STOP_SECONDS);
    }
}

/// Open `dir` in the file browser, creating it first: before the first take
/// it does not exist yet, and it is where that take will go anyway.
fn open_folder(dir: &std::path::Path) {
    let _ = std::fs::create_dir_all(dir);
    browse(&[], dir);
}

/// Show `file` selected in its folder. One deleted since it was written opens
/// the folder instead, as does a Linux build, whose `xdg-open` cannot select.
fn reveal_file(file: &std::path::Path) {
    if cfg!(target_os = "macos") && file.is_file() {
        browse(&["-R"], file);
    } else if let Some(dir) = file.parent() {
        browse(&[], dir);
    }
}

/// Fire-and-forget on a thread of its own, so the GUI never waits on the file
/// browser. A failure has nowhere useful to be shown and is dropped.
fn browse(flags: &'static [&'static str], path: &std::path::Path) {
    let program = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let path = path.to_owned();
    std::thread::spawn(move || {
        let _ = std::process::Command::new(program).args(flags).arg(path).status();
    });
}

#[cfg(test)]
mod tests {
    use super::EditorShared;
    use harmonigraph_core::notes::SourceId;

    /// The OnTransportStop debounce ends a take a fixed time after the
    /// transport was first seen still, however many polls fall in between:
    /// here a 144 Hz window's worth, which counted in calls ended it at 139 ms.
    #[test]
    fn recording_stop_debounce_counts_seconds_not_calls() {
        let (mut recorder, control) = harmonigraph_record::channel(crate::BUILD_TAG);
        let directory =
            std::env::temp_dir().join(format!("runtime-recording-cadence-{}", std::process::id()));
        let probe = harmonigraph_record::testing::worker_probe(&control, directory.clone());
        let mut shared = EditorShared::new(control);
        shared.ui.picture.appearance.render.trigger =
            harmonigraph_ui::RenderTrigger::OnTransportStop;
        harmonigraph_record::testing::set_renderer_program(
            &shared.take,
            directory.join("absent-renderer"),
        );
        shared.take_pass(|shared| shared.ui.workspace.interaction.take.recording = true);
        assert!(shared.take.is_recording());
        // One note captured, as the Hub publishes one into the take's first
        // run, and the transport stopped after it, parked back where it
        // started as Bitwig returns it.
        recorder.is_armed();
        let block = 64.0 / 48_000.0;
        let origin = recorder.observe_transport(0.0, true, block);
        recorder.record(0.0, origin);
        let on = harmonigraph_core::NoteEvent::on(0.0, SourceId::DIRECT, 0, 60, 1.0);
        let _ = recorder.publish_note(on.into());
        let parked = recorder.observe_transport(0.0, false, block);
        recorder.record(block, parked);
        let first_still = 1.0;
        let frame = 1.0 / 144.0;
        let mut now = first_still;
        while now < first_still + EditorShared::STOP_SECONDS - frame / 2.0 {
            shared.poll_take_end_at(now);
            assert!(shared.take.is_recording(), "ended {:.3} s after the stop", now - first_still);
            now += frame;
        }
        assert_eq!(shared.take_still_since, Some(first_still));
        shared.poll_take_end_at(first_still + EditorShared::STOP_SECONDS);
        assert!(!shared.take.is_recording(), "still for the whole debounce, the take ends");
        drop(shared);
        drop(recorder);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !probe.finished() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(probe.finished());
        let _ = std::fs::remove_dir_all(directory);
    }

    /// The real arm path snapshots live appearance even when workspace state
    /// is unrelated, and later knob edits cannot rewrite the starting look.
    #[test]
    fn arming_captures_the_whole_live_appearance_without_workspace_state() {
        let (recorder, control) = harmonigraph_record::channel(crate::BUILD_TAG);
        let directory =
            std::env::temp_dir().join(format!("appearance-capture-{}", std::process::id()));
        let probe = harmonigraph_record::testing::worker_probe(&control, directory.clone());
        let mut shared = EditorShared::new(control);
        shared.ui.picture.appearance.camera.yaw = 1.23;
        shared.ui.picture.appearance.view.max_sevens = 3;
        shared.ui.picture.appearance.spectrum.low_midi = 40.5;
        shared.ui.picture.appearance.render.short_edge = 2160;
        shared.ui.workspace.interaction.prefs.ui_scale = 1.25;
        let expected = shared.ui.picture.appearance.serialize();
        shared.take_pass(|shared| shared.ui.workspace.interaction.take.recording = true);
        assert!(shared.take.is_recording(), "{}", shared.take.status());
        shared.ui.picture.appearance = Default::default();
        // Closing the producer finalizes the writer without launching an export.
        drop(shared);
        drop(recorder);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !probe.finished() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(probe.finished(), "the writer must close before reading its take");
        let path = std::fs::read_dir(&directory)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| path.extension().is_some_and(|ext| ext == "take"))
            .unwrap();
        let take = harmonigraph_take::Take::read(path).unwrap();
        let blob = take.header.appearance.unwrap();
        assert_eq!(blob, expected);
        assert!(
            !blob.contains("dock:") && !blob.contains("ui_scale:") && !blob.contains("spiral:")
        );
        let appearance = harmonigraph_ui::AppearanceDocument::parse(&blob).unwrap();
        assert_eq!(appearance.serialize(), expected);
        std::fs::remove_dir_all(directory).unwrap();
    }

    /// `EditorPrefs::clear_on_record` clears accumulated live display history
    /// (label trail and roll) on the arm transition when enabled, and leaves it
    /// intact when off.
    #[test]
    fn clear_on_record_clears_live_display_history_only_when_enabled() {
        for clear_on_record in [false, true] {
            let (recorder, control) = harmonigraph_record::channel(crate::BUILD_TAG);
            let directory = std::env::temp_dir()
                .join(format!("clear-on-record-{clear_on_record}-{}", std::process::id()));
            let probe = harmonigraph_record::testing::worker_probe(&control, directory.clone());
            let mut shared = EditorShared::new(control);
            shared.ui.workspace.interaction.prefs.clear_on_record = clear_on_record;
            let tracker = &mut shared.ui.picture.runtime.tracker;
            tracker.handle_event(harmonigraph_core::NoteEvent::on(
                0.0,
                SourceId::DIRECT,
                0,
                60,
                0.8,
            ));
            tracker.handle_event(harmonigraph_core::NoteEvent::off(0.1, SourceId::DIRECT, 0, 60));
            tracker.prune(10.0, &harmonigraph_core::Envelope::default());
            assert!(!tracker.history().is_empty(), "fixture must hold label history");
            assert_eq!(tracker.roll().notes().count(), 1, "fixture must hold a roll note");

            shared.take_pass(|shared| shared.ui.workspace.interaction.take.recording = true);
            assert!(shared.take.is_recording(), "{}", shared.take.status());
            assert_eq!(
                shared.ui.picture.runtime.tracker.history().is_empty(),
                clear_on_record,
                "clear_on_record={clear_on_record}: label history",
            );
            assert_eq!(
                shared.ui.picture.runtime.tracker.roll().notes().count(),
                usize::from(!clear_on_record),
                "clear_on_record={clear_on_record}: roll notes",
            );
            drop(shared);
            drop(recorder);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while !probe.finished() && std::time::Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(probe.finished());
            let _ = std::fs::remove_dir_all(directory);
        }
    }
}
