//! Turning a recorded take back into the state a frame is drawn from.
//!
//! The contract that makes this work is that the display is a pure
//! function of `(events so far, parameter values, view/camera, now)`.
//! So a replay is just: advance `now` in exact steps, feed everything
//! that happened before it, and draw. No wall clock is consulted, which
//! is precisely why the output is constant-frame-rate and reproducible.
//!
//! Note events keep **their own** timestamps rather than being snapped to
//! the frame they are delivered on — the tracker derives envelopes from
//! those, so a note that started a third of the way through a frame still
//! fades from exactly there. The replay is sub-frame accurate even though
//! the frames are not.

use std::cell::Cell;

use harmonigraph_take::Take;
use harmonigraph_ui::params::{ParamBackend, ParamKey};
#[cfg(test)]
use harmonigraph_ui::PictureState;

/// The parameter values at one instant of the replay.
///
/// A [`ParamBackend`] whose values are set by the replay rather than by
/// the UI. The replay applies each automation record through `set`; a UI
/// write (the camera's, which an offline frame has no input to make) is
/// accepted and kept until the next record overwrites it.
pub struct ReplayParams {
    values: [Cell<f32>; ParamKey::ALL.len()],
    present: [Cell<bool>; ParamKey::ALL.len()],
    /// When Auto-frame on export fitted the lattice camera, hold out recorded
    /// pan and zoom (`CameraDistance`, `CameraPanX`, `CameraPanY`) so `sync_camera`
    /// keeps the fitted framing while yaw and pitch still follow the take.
    hold_framing: bool,
}

impl Default for ReplayParams {
    fn default() -> Self {
        ReplayParams {
            values: std::array::from_fn(|i| Cell::new(ParamKey::ALL[i].default_value())),
            present: std::array::from_fn(|_| Cell::new(false)),
            hold_framing: false,
        }
    }
}

impl ReplayParams {
    fn index(key: ParamKey) -> usize {
        ParamKey::ALL.iter().position(|k| *k == key).expect("ParamKey::ALL is exhaustive")
    }

    /// Hold out recorded camera pan and zoom so an auto-framed export keeps its
    /// fitted camera distance and target while yaw and pitch still follow the take.
    pub fn hold_framing(&mut self) {
        self.hold_framing = true;
    }
}

impl ParamBackend for ReplayParams {
    fn camera_value(&self, key: ParamKey) -> Option<f32> {
        if self.hold_framing
            && matches!(key, ParamKey::CameraDistance | ParamKey::CameraPanX | ParamKey::CameraPanY)
        {
            return None;
        }
        self.present[Self::index(key)].get().then(|| self.get(key))
    }

    fn get(&self, key: ParamKey) -> f32 {
        self.values[ReplayParams::index(key)].get()
    }

    fn set(&self, key: ParamKey, value: f32) {
        self.values[ReplayParams::index(key)].set(value);
        self.present[Self::index(key)].set(true);
    }

    fn begin_set(&self, _key: ParamKey) {}

    fn end_set(&self, _key: ParamKey) {}
}

/// Walks a take forward in time, feeding a [`VisualRuntime`](harmonigraph_ui::VisualRuntime).
pub struct Replay {
    take: Take,
    pub params: ReplayParams,
    /// Index of the first note not yet delivered.
    next_note: usize,
    /// Index of the first parameter change not yet applied.
    next_param: usize,
    next_configuration: usize,
    /// The take's first configuration record, until the first advance opens
    /// the runtime with it. Frames before that record (a lead-in, an early
    /// start) draw and spell under the tuning the take was recorded with
    /// rather than the fresh default.
    opening: Option<harmonigraph_core::configuration::ResolvedConfig>,
}

impl Replay {
    pub fn new(take: Take) -> Replay {
        Replay {
            opening: take.configurations.first().map(|r| r.resolved()),
            take,
            params: ReplayParams::default(),
            next_note: 0,
            next_param: 0,
            next_configuration: 0,
        }
    }

    #[cfg(test)]
    pub fn take(&self) -> &Take {
        &self.take
    }

    /// Deliver everything that happens at or before `now` and has not
    /// been delivered yet. Call once per frame with a strictly increasing
    /// `now`; seeking backwards is not supported (use [`Replay::new`]).
    pub fn advance_to(&mut self, runtime: &mut harmonigraph_ui::VisualRuntime, now: f64) {
        // Before the first record, the runtime draws what it will install.
        if let Some(opening) = self.opening.take() {
            runtime.open(opening);
        }
        while let Some(record) = self.take.configurations.get(self.next_configuration) {
            if record.t > now {
                break;
            }
            runtime.replayed_configuration = Some(record.resolved());
            self.next_configuration += 1;
        }

        while let Some(record) = self.take.events.get(self.next_note) {
            if record.time() > now {
                break;
            }
            record.apply(&mut runtime.tracker).expect("validated canonical take");
            self.next_note += 1;
        }

        while let Some(record) = self.take.params.get(self.next_param) {
            if record.t > now {
                break;
            }
            // A take written by a newer build can name a parameter this
            // one has never heard of; skipping it beats refusing to
            // render the whole piece.
            if let Some(key) = ParamKey::from_id(&record.id) {
                self.params.set(key, record.value);
            }
            self.next_param += 1;
        }
    }

    /// Whether every recorded event has been delivered.
    #[cfg(test)]
    pub fn is_spent(&self) -> bool {
        self.next_note == self.take.events.len()
            && self.next_param == self.take.params.len()
            && self.next_configuration == self.take.configurations.len()
    }
}

#[cfg(test)]
mod recorder_parity;

#[cfg(test)]
mod tests {
    use super::*;
    use harmonigraph_render::wgpu::TextureFormat;
    use harmonigraph_take::{Header, NoteKind, NoteRecord, ParamRecord};

    // Independent of frame cadence: apply the complete validated event stream
    // directly, so replay assertions retain an all-at-once observation path.
    fn roll_from_all_events(take: &Take) -> harmonigraph_core::NoteRoll {
        let mut tracker = harmonigraph_core::NoteTracker::new();
        for record in &take.events {
            record.apply(&mut tracker).expect("validated canonical take");
        }
        tracker.roll().clone()
    }

    /// A header and the one run, from time 0 at offset zero, that a fixture's
    /// records are read in.
    fn opened() -> String {
        use harmonigraph_take::{Record, RunRecord};
        let run = ron::to_string(&Record::Run(RunRecord::default())).unwrap();
        format!("{}\n{run}", ron::to_string(&Record::Header(Header::default())).unwrap())
    }

    /// `records` as the recorder writes them: in one run from time 0, at
    /// offset zero.
    fn one_run(records: impl IntoIterator<Item = harmonigraph_take::CanonicalRecord>) -> String {
        use harmonigraph_take::Record;
        let mut text = opened();
        for record in records.into_iter().map(Record::Canonical) {
            text.push('\n');
            text.push_str(&ron::to_string(&record).unwrap());
        }
        text
    }

    fn take_with(notes: Vec<NoteRecord>, params: Vec<ParamRecord>) -> Take {
        Take {
            header: Header::default(),
            events: notes
                .into_iter()
                .map(|note| harmonigraph_take::CanonicalRecord::Delta(note.into()))
                .collect(),
            params,
            configurations: Vec::new(),
            truncated: false,
            ..Default::default()
        }
    }

    fn on(t: f64, note: u8) -> NoteRecord {
        NoteRecord { source: 0, t, channel: 0, note, kind: NoteKind::On { velocity: 0.8 } }
    }

    fn off(t: f64, note: u8) -> NoteRecord {
        NoteRecord { source: 0, t, channel: 0, note, kind: NoteKind::Off }
    }

    /// #712: a release the outage swallowed must not leave a held visual for
    /// the rest of the render. The gap itself changes nothing; the snapshot
    /// after it says the key is not sounding, and the note is drawn to that
    /// snapshot rather than to the end of the take (#1798 F1).
    #[test]
    fn a_release_lost_to_an_outage_does_not_stay_held_for_the_rest_of_a_replay() {
        use harmonigraph_core::canonical::*;
        use harmonigraph_core::{NoteEvent, SourceId};
        use harmonigraph_take::{CanonicalRecord, Record};
        let source = SourceId::DIRECT;
        let silent = SourceBaseline::new(source, 3.0, 0, true, &[]).unwrap();
        let mut text = opened();
        for record in [
            CanonicalRecord::from_event(CanonicalEvent::Note(
                NoteEvent::on(1.0, source, 0, 60, 0.8).into(),
            )),
            // The Off for key 60 never reaches the file: it is inside the gap.
            CanonicalRecord::from_event(CanonicalEvent::Gap(PublicationGap {
                time: 2.0,
                through: 2.0,
                first: 2,
                last: 2,
            })),
            CanonicalRecord::from_event(CanonicalEvent::Baseline(&silent)),
        ] {
            text.push('\n');
            text.push_str(&ron::to_string(&Record::Canonical(record)).unwrap());
        }
        let take = Take::parse(std::io::Cursor::new(text)).unwrap();
        let mut replay = Replay::new(take);
        let mut state = PictureState::new(TextureFormat::Bgra8Unorm);
        let mut now = 0.0;
        while now < 10.0 {
            replay.advance_to(&mut state.runtime, now);
            now += 1.0 / 24.0;
        }
        assert_eq!(state.runtime.tracker.held_count(), 0, "no key is left sounding");
        let note = state.runtime.tracker.roll().notes().next().unwrap();
        assert_eq!((note.start, note.end, note.observed_until), (1.0, None, Some(3.0)));
        assert!(
            note.segments(10.0).all(|segment| segment.1 .0 <= 3.0),
            "nothing is drawn past the snapshot that stopped observing it"
        );
        assert_eq!(
            state.runtime.tracker.roll().notes().count(),
            1,
            "the snapshot adds no second note"
        );
    }

    #[test]
    fn visibility_boundaries_keep_pitch_history_independent_of_prune_cadence() {
        use harmonigraph_core::canonical::*;
        use harmonigraph_core::{NoteEvent, SourceId};
        use harmonigraph_take::{CanonicalRecord, Record};
        let source = SourceId::DIRECT;
        let off = SourceBaseline::new(source, 0.03, 0, false, &[]).unwrap();
        let rejoin = SourceBaseline::new(source, 0.08, 0, true, &[]).unwrap();
        let mut text = opened();
        for record in [
            CanonicalRecord::from_event(CanonicalEvent::Note(
                NoteEvent::on(0.01, source, 0, 60, 0.8).into(),
            )),
            CanonicalRecord::from_event(CanonicalEvent::Note(
                NoteEvent::off(0.02, source, 0, 60).into(),
            )),
            CanonicalRecord::from_event(CanonicalEvent::Baseline(&off)),
            CanonicalRecord::from_event(CanonicalEvent::Baseline(&rejoin)),
        ] {
            text.push('\n');
            text.push_str(&ron::to_string(&Record::Canonical(record)).unwrap());
        }
        let take = Take::parse(std::io::Cursor::new(text)).unwrap();
        for cadence in [0.001, 1.0 / 24.0, 1.0 / 60.0] {
            let mut replay = Replay::new(take.clone());
            let mut state = PictureState::new(TextureFormat::Bgra8Unorm);
            let envelope = harmonigraph_core::Envelope {
                attack_time: 0.0,
                fade_time: 0.0,
                ..Default::default()
            };
            let mut now = 0.0;
            while now < 0.1 {
                replay.advance_to(&mut state.runtime, now);
                state.runtime.tracker.prune(now, &envelope);
                now += cadence;
            }
            replay.advance_to(&mut state.runtime, 0.1);
            state.runtime.tracker.prune(0.1, &envelope);
            let history: Vec<_> =
                state.runtime.tracker.history().visits().map(|v| (v.pitch, v.last_off)).collect();
            assert_eq!(history, [(60.0, 0.02)], "cadence {cadence}");
        }
    }

    #[test]
    fn canonical_serialization_has_one_history_at_every_replay_cadence() {
        use harmonigraph_core::canonical::*;
        use harmonigraph_core::{NoteEvent, NoteEventKind, SourceId};
        use harmonigraph_take::CanonicalRecord;
        let source = SourceId(1);
        let delta = |event: NoteEvent, sequence| {
            CanonicalRecord::from_event(CanonicalEvent::Note(NoteDelta {
                event,
                sequence,
                lifetime: 61,
                pitch_microcents: None,
                assignment: None,
            }))
        };
        let first = delta(NoteEvent::on(0.01, source, 0, 60, 0.8), 1);
        let empty = SourceBaseline::new(source, 0.08, 3, true, &[]).unwrap();
        let row = VoiceBaseline {
            note: 60,
            lifetime: 61,
            actual_onset: 0.1,
            pitch_microcents: 6_025_000_000,
            velocity: 0.8,
            ..Default::default()
        };
        let held = SourceBaseline::new(source, 0.15, 5, true, &[row]).unwrap();
        let recovered = SourceBaseline::new(source, 0.3, 8, true, &[row]).unwrap();
        let events = [
            first,
            delta(
                NoteEvent {
                    time: 0.02,
                    source,
                    channel: 0,
                    note: 60,
                    kind: NoteEventKind::Tuning { semitones: 0.25 },
                },
                2,
            ),
            delta(NoteEvent::off(0.07, source, 0, 60), 3),
            CanonicalRecord::from_event(CanonicalEvent::Baseline(&empty)),
            delta(NoteEvent::on(0.1, source, 0, 60, 0.8), 4),
            delta(
                NoteEvent {
                    time: 0.11,
                    source,
                    channel: 0,
                    note: 60,
                    kind: NoteEventKind::Tuning { semitones: 0.25 },
                },
                5,
            ),
            CanonicalRecord::from_event(CanonicalEvent::Baseline(&held)),
            CanonicalRecord::from_event(CanonicalEvent::Gap(PublicationGap {
                time: 0.2,
                through: 0.29,
                first: 6,
                last: 8,
            })),
            CanonicalRecord::from_event(CanonicalEvent::Baseline(&recovered)),
            delta(NoteEvent::off(0.4, source, 0, 60), 9),
        ];
        let encoded = one_run(events);
        let take = Take::parse(std::io::Cursor::new(encoded)).unwrap();
        assert!(take.gap().is_some());
        let roll_snapshot = |roll: &harmonigraph_core::NoteRoll| {
            roll.notes()
                .map(|n| {
                    (
                        n.source,
                        n.lifetime,
                        n.start,
                        n.end,
                        n.observed_until,
                        n.history_complete,
                        n.settled_pitch(),
                        n.segments(0.5).collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>()
        };
        let mut expected = None;
        for cadence in [0.001, 1.0 / 24.0, 1.0 / 60.0] {
            let mut replay = Replay::new(take.clone());
            let mut state = PictureState::new(TextureFormat::Bgra8Unorm);
            let mut now = 0.0;
            while now < 0.5 {
                replay.advance_to(&mut state.runtime, now);
                now += cadence;
            }
            replay.advance_to(&mut state.runtime, 0.5);
            assert!(replay.is_spent());
            let snapshot = roll_snapshot(state.runtime.tracker.roll());
            assert_eq!(snapshot, roll_snapshot(&roll_from_all_events(replay.take())));
            assert_eq!(snapshot.len(), 2);
            assert_eq!((snapshot[0].2, snapshot[0].3, snapshot[0].6), (0.01, Some(0.07), 60.25));
            // The gap draws no break: the snapshots restate the pitch the note
            // holds, so one line runs from the onset to the off (#1798 F1).
            assert_eq!(
                (snapshot[1].2, snapshot[1].3, snapshot[1].4, snapshot[1].5),
                (0.1, Some(0.4), None, true)
            );
            assert_eq!(
                snapshot[1].7,
                [((0.1, 60.0), (0.11, 60.25)), ((0.11, 60.25), (0.4, 60.25))]
            );
            if let Some(ref expected) = expected {
                assert_eq!(&snapshot, expected);
            } else {
                expected = Some(snapshot);
            }
        }
    }

    #[test]
    fn resolved_configuration_round_trip_is_independent_of_replay_cadence() {
        use harmonigraph_core::configuration::{
            ConfigEdit, ConfigMutation, ConfigReducer, TuningAxis,
        };
        use harmonigraph_take::{ConfigurationRecord, Record};
        let mut reducer = ConfigReducer::default();
        let mut encoded = opened();
        let mut expected = Vec::new();
        for (t, edit) in [
            (0.005, ConfigEdit { learning: Some(true), ..Default::default() }),
            (0.013, ConfigEdit::axis(TuningAxis::Five, 390_000_000)),
            (0.031, ConfigEdit::axis(TuningAxis::Three, 696_000_000)),
        ] {
            reducer.apply(ConfigMutation::Edit(edit));
            let config = reducer.resolved();
            expected.push((t, config));
            encoded.push('\n');
            encoded.push_str(
                &ron::to_string(&Record::Configuration(ConfigurationRecord::new(t, config)))
                    .unwrap(),
            );
        }
        // A held chord would trigger GUI learning or detection if replay
        // accidentally treated these exact records as hints.
        for note in [on(0.0, 60), on(0.0, 64)] {
            let record = Record::Canonical(harmonigraph_take::CanonicalRecord::Delta(note.into()));
            encoded.push('\n');
            encoded.push_str(&ron::to_string(&record).unwrap());
        }
        for cadence in [0.001, 1.0 / 24.0, 1.0 / 60.0] {
            let take = Take::parse(std::io::Cursor::new(&encoded)).unwrap();
            assert!(!take.truncated);
            let mut replay = Replay::new(take);
            let mut state = PictureState::new(TextureFormat::Rgba8Unorm);
            for frame in 0..=100 {
                let now = f64::from(frame) * cadence;
                replay.advance_to(&mut state.runtime, now);
                harmonigraph_ui::begin_frame(&mut state, &replay.params, now);
                let Some((_, config)) = expected.iter().rev().find(|(t, _)| *t <= now) else {
                    assert_eq!(
                        state.runtime.replayed_configuration, None,
                        "configuration cannot apply before its timestamp"
                    );
                    continue;
                };
                let config = *config;
                assert_eq!(state.runtime.tuning, config.tuning);
                assert_eq!(state.runtime.tempered, config.modes.tempered);
                assert_eq!(state.runtime.learn_active, config.modes.learning);
                assert_eq!(state.runtime.replayed_configuration, Some(config));
            }
        }
    }

    /// An export can open before the take's first configuration record (a
    /// lead-in, an early `--start`), and lattice names are drawn with nothing
    /// sounding. Those frames draw and spell under the tuning and links the
    /// take was recorded with, not the fresh default, so nothing moves at the
    /// first record.
    #[test]
    fn frames_before_the_first_configuration_record_use_its_tuning_and_links() {
        use harmonigraph_core::configuration::ConfigReducer;
        use harmonigraph_take::{ConfigurationRecord, Record};
        let mut config = ConfigReducer::default().resolved();
        assert!(config.modes.tempered.syntonic, "the fresh default links Meantone");
        config.modes.tempered = harmonigraph_core::Tempered::default();
        config.tuning = harmonigraph_core::Tuning::just();
        let mut encoded = opened();
        encoded.push('\n');
        encoded.push_str(
            &ron::to_string(&Record::Configuration(ConfigurationRecord::new(1.0, config))).unwrap(),
        );
        let take = Take::parse(std::io::Cursor::new(&encoded)).unwrap();
        let mut replay = Replay::new(take);
        let mut state = PictureState::new(TextureFormat::Rgba8Unorm);
        for now in [0.0, 0.5, 1.0, 1.5] {
            replay.advance_to(&mut state.runtime, now);
            harmonigraph_ui::begin_frame(&mut state, &replay.params, now);
            assert_eq!(state.runtime.replayed_configuration.is_some(), now >= 1.0);
            assert_eq!(state.runtime.tempered, config.modes.tempered, "at {now}");
            assert_eq!(state.runtime.tuning, config.tuning, "at {now}");
        }
    }

    #[test]
    fn events_arrive_on_the_frame_that_passes_them_and_not_before() {
        let mut state = PictureState::new(TextureFormat::Rgba8Unorm);
        let mut replay = Replay::new(take_with(vec![on(0.5, 60), on(1.5, 64)], vec![]));

        replay.advance_to(&mut state.runtime, 0.25);
        assert_eq!(state.runtime.tracker.held_count(), 0, "not yet");
        replay.advance_to(&mut state.runtime, 0.75);
        assert_eq!(state.runtime.tracker.held_count(), 1);
        assert!(!replay.is_spent(), "a note is still to come");
        // A frame exactly on an event's time is the frame that passes it.
        replay.advance_to(&mut state.runtime, 1.5);
        assert_eq!(state.runtime.tracker.held_count(), 2);
        assert!(replay.is_spent());
    }

    /// The reason a 60 fps replay isn't quantized to 60 fps: a voice
    /// keeps the timestamp it was recorded with, so its envelope starts
    /// where it actually started.
    #[test]
    fn a_note_keeps_its_own_timestamp_not_the_frames() {
        let mut state = PictureState::new(TextureFormat::Rgba8Unorm);
        let mut replay = Replay::new(take_with(vec![on(0.5, 60), off(0.6, 60)], vec![]));
        replay.advance_to(&mut state.runtime, 1.0);
        let voice = state.runtime.tracker.voices().next().unwrap();
        assert_eq!(voice.on_time, 0.5);
        // Released at 0.6 with a 1 s straight-line fade: 40% gone by t=1.0.
        // The envelope is spelled out rather than taken from the state's view
        // because what is under test is the TIMESTAMP — reading it through
        // whatever curve the default view happens to carry would have this
        // fail the day that default is retuned, for no reason it names.
        let env = harmonigraph_core::Envelope { fade_time: 1.0, ..Default::default() };
        assert!((voice.activation(1.0, &env) - 0.6).abs() < 1e-6);
    }

    /// Two sources as the Hub publishes them: each delta sequenced in its
    /// source and naming its press, a cut of one source as the Hub makes it
    /// (`Hub::adopt`: its empty snapshot, with no release before it), and the
    /// session's reset as a direct observation. The snapshot ends A's held
    /// press as a history gap: observed until the cut, with no release.
    #[test]
    fn source_scopes_and_bends_round_trip_into_incremental_and_full_replay() {
        use harmonigraph_core::canonical::{CanonicalEvent, NoteDelta, SourceBaseline};
        use harmonigraph_core::{NoteEvent, NoteEventKind, SourceId, VoiceState};
        use harmonigraph_take::{CanonicalRecord, Record};
        let (a, b) = (SourceId(1), SourceId(2));
        let tuning = |time, source, semitones| NoteEvent {
            time,
            source,
            channel: 0,
            note: 60,
            kind: NoteEventKind::Tuning { semitones },
        };
        // Each event with the press it belongs to.
        let played = [
            (NoteEvent::on(0.125, a, 0, 60, 0.8), 1),
            (tuning(0.125, a, 0.25), 1),
            (NoteEvent::on(0.25, b, 0, 60, 0.6), 2),
            (tuning(0.25, b, -0.25), 2),
            (NoteEvent::off(0.75, a, 0, 60), 1),
            (NoteEvent::on(1.0, a, 0, 60, 0.8), 3),
            (NoteEvent::on(1.25, a, 0, 60, 0.7), 4),
            (tuning(1.75, b, -0.5), 2),
            (NoteEvent::on(2.0, a, 0, 60, 0.9), 5),
        ];
        let mut sequence = std::collections::BTreeMap::<SourceId, u64>::new();
        let mut records = Vec::new();
        // A's cut at 1.5, between its retrigger and its last press.
        let mut cut = Some(1.5);
        for (event, lifetime) in played {
            if let Some(at) = cut.take_if(|at| event.time > *at) {
                let empty = SourceBaseline::new(a, at, sequence[&a], true, &[]).unwrap();
                records.push(CanonicalRecord::from_event(CanonicalEvent::Baseline(&empty)));
            }
            let next = sequence.entry(event.source).or_default();
            *next += 1;
            let delta = NoteDelta { sequence: *next, lifetime, ..event.into() };
            records.push(CanonicalRecord::from_event(CanonicalEvent::Note(delta)));
        }
        let reset = NoteDelta::from(NoteEvent::session_reset(2.25));
        records.push(CanonicalRecord::from_event(CanonicalEvent::Note(reset)));
        let mut encoded = opened();
        for record in records {
            encoded.push('\n');
            encoded.push_str(&ron::to_string(&Record::Canonical(record)).unwrap());
        }
        let take = Take::parse(std::io::Cursor::new(encoded)).unwrap();
        assert!(!take.truncated);
        let events: Vec<_> = played
            .iter()
            .map(|(event, _)| *event)
            .chain([NoteEvent::session_reset(2.25)])
            .collect();
        assert_eq!(take.notes().map(NoteEvent::from).collect::<Vec<_>>(), events);
        let mut replay = Replay::new(take);
        let mut state = PictureState::new(TextureFormat::Rgba8Unorm);
        replay.advance_to(&mut state.runtime, 0.5);
        assert_eq!(state.runtime.tracker.held_count(), 2);
        let pitches: Vec<_> = state.runtime.tracker.voices().map(|v| (v.source, v.pitch)).collect();
        assert_eq!(pitches, vec![(a, 60.25), (b, 59.75)]);
        replay.advance_to(&mut state.runtime, 1.9);
        let held: Vec<_> =
            state.runtime.tracker.voices().filter(|v| v.state == VoiceState::Held).collect();
        assert_eq!(held.len(), 1);
        assert_eq!((held[0].source, held[0].pitch, held[0].on_time), (b, 59.5, 0.25));
        replay.advance_to(&mut state.runtime, 3.0);
        assert_eq!(state.runtime.tracker.held_count(), 0);
        assert!(replay.is_spent());

        for roll in [state.runtime.tracker.roll(), &roll_from_all_events(replay.take())] {
            let mut notes: Vec<_> = roll
                .notes()
                .map(|n| (n.source, n.start, n.end, n.observed_until, n.end_pitch()))
                .collect();
            notes.sort_by(|x, y| x.partial_cmp(y).unwrap());
            assert_eq!(
                notes,
                vec![
                    (a, 0.125, Some(0.75), None, 60.25),
                    (a, 1.0, Some(1.25), None, 60.0),
                    (a, 1.25, None, Some(1.5), 60.0),
                    (a, 2.0, Some(2.25), None, 60.0),
                    (b, 0.25, Some(2.25), None, 59.5),
                ]
            );
            let note_b = roll.notes().find(|n| n.source == b).unwrap();
            assert_eq!(
                note_b.segments(3.0).collect::<Vec<_>>(),
                vec![((0.25, 59.75), (1.75, 59.5)), ((1.75, 59.5), (2.25, 59.5)),]
            );
        }
    }

    #[test]
    fn parameter_automation_is_applied_in_time_order() {
        let mut state = PictureState::new(TextureFormat::Rgba8Unorm);
        let id = ParamKey::CameraYaw.id().to_string();
        // Two values a bar can actually reach, so what the test replays is a
        // lane that could have been recorded (`ParamKey::CameraYaw.range()`).
        let mut replay = Replay::new(take_with(
            vec![],
            vec![
                ParamRecord { t: 0.0, id: id.clone(), value: 0.25 },
                ParamRecord { t: 1.0, id: id.clone(), value: 0.75 },
            ],
        ));
        replay.advance_to(&mut state.runtime, 0.5);
        assert_eq!(replay.params.get(ParamKey::CameraYaw), 0.25);
        assert!(!replay.is_spent(), "a change is still to come");
        replay.advance_to(&mut state.runtime, 1.0);
        assert_eq!(replay.params.get(ParamKey::CameraYaw), 0.75);
    }

    #[test]
    fn an_unknown_parameter_id_is_skipped_rather_than_fatal() {
        let mut state = PictureState::new(TextureFormat::Rgba8Unorm);
        let mut replay = Replay::new(take_with(
            vec![],
            vec![ParamRecord { t: 0.0, id: "invented-by-a-later-build".into(), value: 9.0 }],
        ));
        replay.advance_to(&mut state.runtime, 1.0);
        assert!(replay.is_spent());
        assert_eq!(replay.params.get(ParamKey::CameraYaw), ParamKey::CameraYaw.default_value());
    }

    #[test]
    fn params_start_at_their_defaults() {
        let params = ReplayParams::default();
        for key in ParamKey::ALL {
            assert_eq!(params.get(key), key.default_value());
        }
    }

    /// Holding framing suppresses recorded distance and pan channels while
    /// keeping recorded yaw and pitch live for `sync_camera`.
    #[test]
    fn holding_framing_keeps_fitted_pan_and_zoom_over_recorded_camera_params() {
        let mut params = ReplayParams::default();
        params.set(ParamKey::CameraYaw, 0.9);
        params.set(ParamKey::CameraPitch, -0.2);
        params.set(ParamKey::CameraDistance, 25.0);
        params.set(ParamKey::CameraPanX, 8.0);
        params.set(ParamKey::CameraPanY, -5.0);
        params.hold_framing();

        let mut look = harmonigraph_ui::AppearanceDocument::default();
        look.frame_lattice(&[
            harmonigraph_core::LatticePos::new(-1, 2, 0),
            harmonigraph_core::LatticePos::new(1, 4, 0),
        ])
        .expect("two nodes frame");
        let [_, _, fitted_distance, fitted_fives, fitted_threes] = look.camera_movement();
        look.sync_camera(&params);
        let [yaw, pitch, distance, fives, threes] = look.camera_movement();
        assert!((yaw - 0.9).abs() < 1e-6, "{yaw}");
        assert!((pitch - -0.2).abs() < 1e-6, "{pitch}");
        assert!((distance - fitted_distance).abs() < 1e-6, "{distance}");
        assert!((fives - fitted_fives).abs() < 1e-6, "{fives}");
        assert!((threes - fitted_threes).abs() < 1e-6, "{threes}");
    }
}
