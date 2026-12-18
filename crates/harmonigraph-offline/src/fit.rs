//! Whole-take pre-passes ahead of the frames:
//! - Frequency range: Fit piece analyzes the soundtrack once and scans shown
//!   notes into a [`PitchFit`].
//! - Auto-frame on export scans shown notes under each moment's recorded tuning
//!   and fits the lattice camera pan, zoom and frame split to them.

use std::collections::BTreeSet;

use crate::render::Settings;
use crate::replay::ReplayParams;
use crate::wav::Audio;
use harmonigraph_core::{LatticePos, NoteTracker, PitchClass, SourceId, Tuning};
use harmonigraph_take::{CanonicalRecord, NoteKind, Take, WARNING_PREFIX};
use harmonigraph_ui::params::{ParamBackend, ParamKey};
use harmonigraph_ui::{
    AppearanceDocument, PitchFit, PitchRangeRender, SpectrumAnalysis, SpectrumConfig,
};

/// The range Fit piece draws `take` at over `settings`' window, or `None` to
/// keep the dialled one (see [`PitchFit::range`]).
///
/// About 0.9 s at Fast and 2.9 s at Precise for a 98 s take on an M5 Pro
/// (`take-2026-11-19_06-40-06`), against the 30-40 s its 1440p60 export takes.
pub fn pitch_range(
    take: &Take,
    audio: Option<&mut Audio>,
    settings: &Settings,
    config: &SpectrumConfig,
) -> Result<Option<(f32, f32)>, String> {
    let mut fit = PitchFit::new(config);
    if let Some(audio) = audio {
        let (channels, rate) = (audio.channels, audio.sample_rate);
        // The stretch the frames analyze, the pre-roll before the first and the
        // read-ahead past the last included, so a band they draw near a
        // `--start` or `--end` is counted as they draw it.
        let (from, to) = settings.soundtrack_window(config, rate);
        let range = audio.range_seconds(from - settings.audio_start, to - settings.audio_start);
        let mut analysis = SpectrumAnalysis::default();
        audio.for_frames(range, |chunk| {
            analysis.feed_source(chunk, channels, rate, 0.0, config, |delivery| {
                if let Some(column) = delivery.column() {
                    fit.column(column);
                }
            })
        })?;
    }
    // The notes the frames draw: each shown voice's pitch, bends included,
    // through the tracker the replay draws with, sampled at every record up to
    // the render's end. From the take's start rather than the render's, since
    // the first frame's roll draws what was released before it (Yan, #1976);
    // a released voice was counted while it was held.
    let mut tracker = NoteTracker::new();
    for record in take.events.iter().take_while(|record| record.time() <= settings.end) {
        record.apply(&mut tracker).expect("validated canonical take");
        for voice in tracker.held_shown() {
            fit.note(voice.pitch);
        }
    }
    Ok(fit.range())
}

/// Frequency range: Fit piece, set on `config` once before the first frame as
/// Video history's Fit video is, and named, since the preview showed the range
/// as dialled. Dialled leaves `config` as it is.
pub fn apply(
    mode: PitchRangeRender,
    take: &Take,
    audio: Option<&mut Audio>,
    settings: &Settings,
    config: &mut SpectrumConfig,
) -> Result<(), String> {
    if mode != PitchRangeRender::Fit {
        return Ok(());
    }
    let readout = harmonigraph_ui::hz_readout;
    match pitch_range(take, audio, settings, config)? {
        Some((low, high)) => {
            eprintln!(
                "frequency range fitted to the piece: {}-{} (dialled {}-{})",
                readout(low),
                readout(high),
                readout(config.low_midi),
                readout(config.high_midi),
            );
            (config.low_midi, config.high_midi) = (low, high);
        }
        None => eprintln!("frequency range: nothing lit or played to fit, so drawn as dialled"),
    }
    Ok(())
}

/// The camera parameters at the opening of the render window: everything at or
/// before `start`, filled in for any still-missing camera channel from the
/// first recorded value up to `end` (so `--lead` frames at the take's opening
/// angle rather than an older look's).
fn opening_params(take: &Take, start: f64, end: f64) -> ReplayParams {
    let params = ReplayParams::default();
    for record in take.params.iter().take_while(|r| r.t <= start) {
        if let Some(key) = ParamKey::from_id(&record.id) {
            params.set(key, record.value);
        }
    }
    for record in take.params.iter().skip_while(|r| r.t <= start).take_while(|r| r.t <= end) {
        if let Some(key) = ParamKey::from_id(&record.id) {
            if params.camera_value(key).is_none() {
                params.set(key, record.value);
            }
        }
    }
    params
}

/// The distinct `(yaw, pitch)` camera orbits active over `[start, end]`,
/// starting from `opening`. Equal-timestamp `CameraYaw` and `CameraPitch`
/// records are applied together so no intermediate pair is sampled; dense
/// automation is sampled at ~0.01 rad steps while keeping exact endpoints and
/// per-axis extrema.
fn orbit_angles(
    take: &Take,
    start: f64,
    end: f64,
    opening: &AppearanceDocument,
) -> Vec<(f32, f32)> {
    const STEP_RAD: f32 = 0.01;
    let params = ReplayParams::default();
    let mut probe = opening.clone();
    let mut i = 0;
    while let Some(record) = take.params.get(i).filter(|r| r.t <= start) {
        if let Some(key) = ParamKey::from_id(&record.id) {
            if !key.is_framing() {
                params.set(key, record.value);
            }
        }
        i += 1;
    }
    probe.sync_camera(&params);
    let current = |probe: &AppearanceDocument| {
        let [yaw, pitch, ..] = probe.camera_movement();
        (yaw, pitch)
    };
    let first = current(&probe);
    let mut angles = vec![first];
    let mut extremes = [first; 4]; // min yaw, max yaw, min pitch, max pitch
    while let Some(record) = take.params.get(i).filter(|r| r.t <= end) {
        let t = record.t;
        let mut moved = false;
        while let Some(record) = take.params.get(i).filter(|r| r.t <= t) {
            if let Some(key) = ParamKey::from_id(&record.id) {
                if !key.is_framing() {
                    params.set(key, record.value);
                    moved = true;
                }
            }
            i += 1;
        }
        if moved {
            probe.sync_camera(&params);
            let pair = current(&probe);
            if pair.0 < extremes[0].0 {
                extremes[0] = pair;
            }
            if pair.0 > extremes[1].0 {
                extremes[1] = pair;
            }
            if pair.1 < extremes[2].1 {
                extremes[2] = pair;
            }
            if pair.1 > extremes[3].1 {
                extremes[3] = pair;
            }
            let &(ly, lp) = angles.last().expect("seeded with opening angle");
            if (pair.0 - ly).abs().max((pair.1 - lp).abs()) >= STEP_RAD {
                angles.push(pair);
            }
        }
    }
    let last = current(&probe);
    if angles.last().copied() != Some(last) {
        angles.push(last);
    }
    for pair in extremes {
        if !angles.contains(&pair) {
            angles.push(pair);
        }
    }
    angles
}

/// What [`lattice_positions`] found across a take up to `end`.
#[derive(Debug, PartialEq, Eq)]
pub struct LatticeScan {
    pub positions: Vec<LatticePos>,
    /// Whether any shown note sounded at all, distinguishing an empty take from
    /// one whose played pitches lit nothing inside the opening camera's reach.
    pub saw_shown_notes: bool,
}

/// Every lattice node lit by shown notes in `take` up to `end`, resolved under
/// the tuning in force at each moment and nearest `probe`'s camera center.
///
/// Equal-timestamp batches are applied whole before reading source visibility
/// (so `Hub::publish` deltas preceding an opening `shown: false` baseline, or a
/// `NoteOn` followed at the same timestamp by `Tuning`, never leak hidden or
/// pre-bend pitches), and short notes still waiting out their attack
/// (`Envelope::release_start`) stay active across tuning changes just as
/// `NodeMotion` keeps them lit on the lattice (#1893).
pub fn lattice_positions(take: &Take, end: f64, probe: &AppearanceDocument) -> LatticeScan {
    let env = probe.view.envelope();
    let mut tracker = NoteTracker::new();
    let mut tuning =
        take.configurations.first().map(|record| record.resolved().tuning).unwrap_or_default();
    let mut positions = Vec::new();
    let mut pending = BTreeSet::<PitchClass>::new();
    let mut attacking: Vec<(f64, PitchClass)> = Vec::new();
    let mut saw_shown_notes = false;
    let flush =
        |pending: &mut BTreeSet<PitchClass>, tuning: &Tuning, positions: &mut Vec<LatticePos>| {
            if pending.is_empty() {
                return;
            }
            let classes: Vec<PitchClass> = pending.iter().copied().collect();
            positions.extend(harmonigraph_ui::framing::lit_positions(&classes, tuning, probe));
            pending.clear();
        };

    let mut ci = 0;
    let mut ei = 0;
    loop {
        let next_c = take.configurations.get(ci).filter(|r| r.t <= end).map(|r| r.t);
        let next_e = take.events.get(ei).filter(|r| r.time() <= end).map(|r| r.time());
        let Some(t) = (match (next_c, next_e) {
            (Some(c), Some(e)) => Some(c.min(e)),
            (Some(c), None) => Some(c),
            (None, Some(e)) => Some(e),
            (None, None) => None,
        }) else {
            break;
        };
        let mut tuning_changed = false;
        while let Some(record) = take.configurations.get(ci).filter(|r| r.t <= t) {
            let next = record.resolved().tuning;
            if next != tuning {
                flush(&mut pending, &tuning, &mut positions);
                tuning = next;
                tuning_changed = true;
            }
            ci += 1;
        }
        let mut released = Vec::new();
        let mut had_events = false;
        while let Some(record) = take.events.get(ei).filter(|r| r.time() <= t) {
            had_events = true;
            if let CanonicalRecord::Delta(delta) = record {
                match delta.event.kind {
                    NoteKind::Off | NoteKind::On { .. } => {
                        let source = SourceId(delta.event.source);
                        for voice in tracker.held_voices() {
                            if voice.source == source
                                && voice.channel == delta.event.channel
                                && voice.note == delta.event.note
                            {
                                released.push((voice.source, voice.on_time, voice.pitch_class));
                            }
                        }
                    }
                    NoteKind::SourceReset => {
                        let source = SourceId(delta.event.source);
                        for voice in tracker.held_voices() {
                            if voice.source == source {
                                released.push((voice.source, voice.on_time, voice.pitch_class));
                            }
                        }
                    }
                    NoteKind::SessionReset => {
                        for voice in tracker.held_voices() {
                            released.push((voice.source, voice.on_time, voice.pitch_class));
                        }
                    }
                    NoteKind::Tuning { .. } | NoteKind::Expression { .. } => {}
                }
            }
            record.apply(&mut tracker).expect("validated canonical take");
            ei += 1;
        }
        for (source, on_time, pitch_class) in released {
            if tracker.hides(source) {
                continue;
            }
            saw_shown_notes = true;
            let release_at = env.release_start(on_time, t);
            if release_at > t {
                attacking.push((release_at, pitch_class));
            }
            if !tuning_changed || on_time == t || release_at > t {
                pending.insert(pitch_class);
            }
        }
        if tuning_changed {
            attacking.retain(|&(until, _)| until > t);
            for &(_, pitch_class) in &attacking {
                pending.insert(pitch_class);
            }
        }
        if tuning_changed || had_events {
            for voice in tracker.held_shown() {
                saw_shown_notes = true;
                pending.insert(voice.pitch_class);
            }
        }
    }
    flush(&mut pending, &tuning, &mut positions);
    positions.sort_unstable_by_key(|p| (p.threes, p.fives, p.sevens));
    positions.dedup();
    LatticeScan { positions, saw_shown_notes }
}

/// Auto-frame on export (`RenderConfig::frame_notes`): fit the lattice camera
/// pan, zoom and frame split to every shown note in `take` up to `end`,
/// against the output aspect of `size` and every recorded `(yaw, pitch)` orbit
/// over `[start, end]`, and strip recorded framing channels (`ParamKey::FRAMING`)
/// from `take.params` so replay keeps the fitted pan and zoom while yaw and
/// pitch still follow the take.
///
/// Returns `true` when framing was applied, or `false` when disabled or when
/// nothing in the take lit a node in reach (leaving `appearance` and `take`
/// untouched).
pub fn apply_lattice(
    take: &mut Take,
    size: [u32; 2],
    start: f64,
    end: f64,
    appearance: &mut AppearanceDocument,
) -> bool {
    if !appearance.render.frame_notes {
        return false;
    }
    let opening = opening_params(take, start, end);
    let mut candidate = appearance.clone();
    candidate.sync_camera(&opening);
    let scan = lattice_positions(take, end, &candidate);
    let orbits = orbit_angles(take, start, end, &candidate);
    let aspect = size[0] as f32 / size[1].max(1) as f32;
    let Some(fits) = candidate.frame_lattice_at(&scan.positions, aspect, &orbits) else {
        if scan.saw_shown_notes {
            eprintln!(
                "{WARNING_PREFIX}lattice framing: none of the notes played lit a node near the \
                 opening camera, so drawn as dialled"
            );
        } else {
            eprintln!("lattice framing: nothing played to frame, so drawn as dialled");
        }
        return false;
    };
    let split = candidate.render.frame.split;
    let [_, _, distance, fives, threes] = candidate.camera_movement();
    if !fits {
        eprintln!(
            "{WARNING_PREFIX}lattice framing: the notes span more than the camera can show \
             zoomed out; the outermost are cut off"
        );
    } else {
        eprintln!(
            "lattice framed to {} notes: split {:.0}%, distance {:.2}, center ({:.1}, {:.1})",
            scan.positions.len(),
            split * 100.0,
            distance,
            fives,
            threes,
        );
    }
    *appearance = candidate;
    take.params.retain(|record| ParamKey::from_id(&record.id).is_none_or(|key| !key.is_framing()));
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use harmonigraph_take::canonical::{BaselineRecord, DeltaRecord};
    use harmonigraph_take::{CanonicalRecord, NoteKind, NoteRecord};

    /// The soundtrack the frames analyze and the notes they draw set the
    /// range: a 3 kHz tone that ends 0.15 s into the render, which its first
    /// frames draw from the audio read before them, but not a 7 kHz tone a
    /// second before the render, past that read; and a note's recorded pitch
    /// rather than its key and one before the render, but not one after it or
    /// one while its source is hidden.
    #[test]
    fn the_fit_reads_what_the_frames_analyze_and_draw() {
        let rate = 48_000.0;
        let tone = |hz: f64, from: f64, to: f64| {
            move |t: f64| (from..to).contains(&t).then(|| (std::f64::consts::TAU * hz * t).sin())
        };
        let tones = [tone(7_040.0, 0.0, 1.0), tone(3_000.0, 1.5, 2.15), tone(880.0, 2.2, 4.0)];
        let samples = (0..(4.0 * rate) as usize)
            .flat_map(|frame| {
                let t = frame as f64 / rate;
                let sample = 0.5 * tones.iter().filter_map(|tone| tone(t)).sum::<f64>();
                [sample as f32; 2]
            })
            .collect();
        let mut audio = Audio::from_samples(rate as f32, samples, 2);
        let note = |t: f64, note: u8, on: bool| {
            let kind = if on { NoteKind::On { velocity: 0.8 } } else { NoteKind::Off };
            NoteRecord { t, note, kind, ..Default::default() }
        };
        let shown = |t: f64, shown: bool| {
            CanonicalRecord::Baseline(Box::new(BaselineRecord { t, shown, ..Default::default() }))
        };
        let take = Take {
            events: vec![
                shown(2.1, false),
                CanonicalRecord::Delta(note(2.2, 27, true).into()),
                CanonicalRecord::Delta(note(2.3, 27, false).into()),
                shown(2.4, true),
                CanonicalRecord::Delta(DeltaRecord {
                    event: note(2.5, 50, true),
                    pitch_microcents: Some(3_000_000_000),
                    ..Default::default()
                }),
                CanonicalRecord::Delta(note(4.5, 22, true).into()),
            ],
            ..Default::default()
        };
        let settings = Settings {
            layout: harmonigraph_ui::Layout::split(harmonigraph_ui::LatticeSide::Left, 0.5),
            size: [64, 36],
            pixels_per_point: 1.0,
            fps: 10.0,
            start: 2.0,
            end: 4.0,
            audio_start: 0.0,
        };
        // Precise, whose half-second analysis frame is the read before the
        // first frame.
        let config = SpectrumConfig {
            window: harmonigraph_ui::SpectrumWindow::Precise,
            volume_floor_db: -68.0,
            volume_ceiling_db: -35.0,
            tilt: -4.5,
            ..Default::default()
        };

        let (low, high) =
            pitch_range(&take, Some(&mut audio), &settings, &config).unwrap().unwrap();
        assert!((low - 29.0).abs() < 1e-3, "the pitch 30 holds the low end under it: {low}");
        // 3 kHz is MIDI 102.4, and 7 kHz 117.3.
        assert!((103.0..110.0).contains(&high), "the 3 kHz tone holds the high end: {high}");

        // A note released before the render, which its first frames draw in
        // their history.
        let mut earlier = take.clone();
        earlier.events.splice(
            0..0,
            [
                CanonicalRecord::Delta(note(0.2, 25, true).into()),
                CanonicalRecord::Delta(note(0.3, 25, false).into()),
            ],
        );
        let (low, _) =
            pitch_range(&earlier, Some(&mut audio), &settings, &config).unwrap().unwrap();
        assert!((low - 24.0).abs() < 1e-3, "the note at 25 holds the low end under it: {low}");
    }

    /// Fit piece sets the range it fits; Dialled draws the range as dialled.
    #[test]
    fn only_fit_piece_replaces_the_dialled_range() {
        let take = Take {
            events: vec![CanonicalRecord::Delta(
                NoteRecord {
                    t: 2.5,
                    note: 60,
                    kind: NoteKind::On { velocity: 0.8 },
                    ..Default::default()
                }
                .into(),
            )],
            ..Default::default()
        };
        let settings = Settings {
            layout: harmonigraph_ui::Layout::split(harmonigraph_ui::LatticeSide::Left, 0.5),
            size: [64, 36],
            pixels_per_point: 1.0,
            fps: 10.0,
            start: 2.0,
            end: 4.0,
            audio_start: 0.0,
        };
        let dialled = SpectrumConfig { low_midi: 12.0, high_midi: 120.0, ..Default::default() };
        let fitted = pitch_range(&take, None, &settings, &dialled).unwrap().unwrap();
        assert_ne!(fitted, (dialled.low_midi, dialled.high_midi), "a fit that moves the range");
        for (mode, range) in [
            (PitchRangeRender::Dialled, (dialled.low_midi, dialled.high_midi)),
            (PitchRangeRender::Fit, fitted),
        ] {
            let mut config = dialled;
            apply(mode, &take, None, &settings, &mut config).unwrap();
            assert_eq!((config.low_midi, config.high_midi), range, "{mode:?}");
        }
    }

    /// Auto-frame collects shown notes across tuning changes (skipping hidden
    /// sources and notes after `settings.end`), fits pan, zoom and split to the
    /// output aspect, and leaves the appearance untouched when disabled or empty.
    #[test]
    fn auto_frame_fits_shown_notes_across_tunings_and_honours_toggle() {
        use harmonigraph_core::configuration::{ConfigMutation, ConfigReducer, TuningModes};
        use harmonigraph_core::Tempered;
        use harmonigraph_take::{ConfigurationRecord, ParamRecord};
        let note = |t: f64, note: u8, on: bool| {
            let kind = if on { NoteKind::On { velocity: 0.8 } } else { NoteKind::Off };
            NoteRecord { t, note, kind, ..Default::default() }
        };
        let shown = |t: f64, shown: bool| {
            CanonicalRecord::Baseline(Box::new(BaselineRecord { t, shown, ..Default::default() }))
        };
        // Start in 12-TET (only multiples of 100¢ match), then switch to
        // unlinked pure JI at t = 1.0 (where just E = 386.3¢ and 5 fifths live).
        let mut reducer = ConfigReducer::default();
        reducer.apply(ConfigMutation::Restore {
            raw: Tuning::default(),
            modes: TuningModes { tempered: Tempered::default(), learning: false },
            policy: Default::default(),
        });
        let twelve_tet = reducer.resolved();
        reducer.apply(ConfigMutation::Restore {
            raw: Tuning::just(),
            modes: TuningModes { tempered: Tempered::default(), learning: false },
            policy: Default::default(),
        });
        let just = reducer.resolved();
        let origin = LatticePos::new(0, 0, 0);
        let fifth = LatticePos::new(1, 0, 0);
        let just_e = LatticePos::new(0, 1, 0);
        let just_far = LatticePos::new(5, 0, 0);
        let pitch_of = |tuning: Tuning, pos: LatticePos| {
            let cents = tuning.pitch_class(pos).to_cents() as f64;
            (6_000_000_000.0 + cents * 1_000_000.0).round() as i64
        };
        let mut opening_probe = AppearanceDocument::default();
        opening_probe.view.center_fives = 0;
        opening_probe.view.center_threes = 0;
        assert!(
            harmonigraph_ui::framing::lit_positions(
                &[just.tuning.pitch_class(just_e)],
                &twelve_tet.tuning,
                &opening_probe,
            )
            .is_empty(),
            "fixture must require the t = 1.0 tuning change to match just_e",
        );

        let take = Take {
            configurations: vec![
                ConfigurationRecord::new(0.0, twelve_tet),
                ConfigurationRecord::new(1.0, just),
            ],
            params: vec![
                ParamRecord { t: 0.0, id: ParamKey::CameraYaw.id().into(), value: 0.2 },
                ParamRecord { t: 0.0, id: ParamKey::CameraPitch.id().into(), value: 0.1 },
                ParamRecord { t: 0.0, id: ParamKey::CameraDistance.id().into(), value: 20.0 },
                ParamRecord { t: 0.0, id: ParamKey::CameraPanX.id().into(), value: 0.0 },
                ParamRecord { t: 0.0, id: ParamKey::CameraPanY.id().into(), value: 0.0 },
            ],
            events: vec![
                // Hidden note at MIDI 61 (C#): must be excluded.
                shown(0.1, false),
                CanonicalRecord::Delta(note(0.2, 61, true).into()),
                CanonicalRecord::Delta(note(0.3, 61, false).into()),
                shown(0.4, true),
                // Shown notes under 12-TET: C (0,0,0) and G (1,0,0).
                CanonicalRecord::Delta(note(0.5, 60, true).into()),
                CanonicalRecord::Delta(note(0.6, 67, true).into()),
                // Struck before the tuning change at t = 1.0 at pure just E
                // (386.3¢) and held across it: matches nothing under 12-TET,
                // and lights just_e once pure JI arrives at t = 1.0.
                CanonicalRecord::Delta(DeltaRecord {
                    event: note(0.7, 64, true),
                    pitch_microcents: Some(pitch_of(just.tuning, just_e)),
                    ..Default::default()
                }),
                CanonicalRecord::Delta(note(0.8, 60, false).into()),
                CanonicalRecord::Delta(note(0.8, 67, false).into()),
                // Released right after the tuning change and before the next
                // onset, so only the configuration-change flush can capture it.
                CanonicalRecord::Delta(note(1.1, 64, false).into()),
                // Shown note after t = 1.0 under pure JI.
                CanonicalRecord::Delta(DeltaRecord {
                    event: note(1.2, 70, true),
                    pitch_microcents: Some(pitch_of(just.tuning, just_far)),
                    ..Default::default()
                }),
                CanonicalRecord::Delta(note(1.5, 70, false).into()),
                // Note after settings.end: must be excluded.
                CanonicalRecord::Delta(DeltaRecord {
                    event: note(3.0, 65, true),
                    pitch_microcents: Some(pitch_of(just.tuning, LatticePos::new(9, 0, 0))),
                    ..Default::default()
                }),
            ],
            ..Default::default()
        };
        let settings = Settings {
            layout: harmonigraph_ui::Layout::split(harmonigraph_ui::LatticeSide::Left, 0.5),
            size: [1600, 900],
            pixels_per_point: 1.0,
            fps: 10.0,
            start: 0.0,
            end: 2.0,
            audio_start: 0.0,
        };

        // Disabled: nothing changes.
        let mut disabled = AppearanceDocument::default();
        disabled.render.frame_notes = false;
        let before = disabled.serialize();
        let mut disabled_take = take.clone();
        assert!(!apply_lattice(
            &mut disabled_take,
            settings.size,
            settings.start,
            settings.end,
            &mut disabled,
        ));
        assert_eq!(disabled.serialize(), before);
        assert_eq!(disabled_take.params, take.params);

        // Enabled: frames all four shown nodes across both tunings (including
        // the one held across the tuning change, excluding hidden and late),
        // and strips only the framing channels from `take.params` so replay
        // keeps the fitted pan/zoom while yaw and pitch stay live.
        let mut enabled = AppearanceDocument::default();
        enabled.render.frame_notes = true;
        enabled.render.frame.split = 0.85;
        let scan = lattice_positions(&take, settings.end, &opening_probe);
        assert!(scan.saw_shown_notes);
        assert_eq!(scan.positions, vec![origin, just_e, fifth, just_far]);
        let mut framed_take = take.clone();
        framed_take.params.push(ParamRecord {
            t: 1.0,
            id: ParamKey::CameraYaw.id().into(),
            value: 0.7,
        });
        framed_take.params.push(ParamRecord {
            t: 1.0,
            id: ParamKey::CameraDistance.id().into(),
            value: 4.0,
        });
        assert!(apply_lattice(
            &mut framed_take,
            settings.size,
            settings.start,
            settings.end,
            &mut enabled,
        ));
        assert_ne!(enabled.render.frame.split, 0.85);
        assert_ne!(enabled.camera.distance, 20.0);
        // Opening yaw and pitch from take.params were preserved, and replay
        // advances yaw while holding fitted pan/zoom.
        let [yaw, pitch, fitted_dist, fitted_x, fitted_y] = enabled.camera_movement();
        assert!((yaw - 0.2).abs() < 1e-6, "{yaw}");
        assert!((pitch - 0.1).abs() < 1e-6, "{pitch}");
        let mut replay = crate::replay::Replay::new(framed_take);
        let mut state = harmonigraph_ui::PictureState::new(
            harmonigraph_render::wgpu::TextureFormat::Rgba8Unorm,
        );
        state.install_appearance(enabled.clone());
        replay.advance_to(&mut state.runtime, 1.5);
        state.appearance.sync_camera(&replay.params);
        let [replayed_yaw, replayed_pitch, dist, x, y] = state.appearance.camera_movement();
        assert!((replayed_yaw - 0.7).abs() < 1e-6, "{replayed_yaw}");
        assert!((replayed_pitch - 0.1).abs() < 1e-6, "{replayed_pitch}");
        assert!((dist - fitted_dist).abs() < 1e-6, "{dist} vs {fitted_dist}");
        assert!((x - fitted_x).abs() < 1e-6, "{x} vs {fitted_x}");
        assert!((y - fitted_y).abs() < 1e-6, "{y} vs {fitted_y}");

        // Empty take: returns false and leaves the look untouched.
        let mut empty_look = AppearanceDocument::default();
        empty_look.render.frame_notes = true;
        let before_empty = empty_look.serialize();
        let mut empty_take = Take::default();
        assert!(!apply_lattice(
            &mut empty_take,
            settings.size,
            settings.start,
            settings.end,
            &mut empty_look,
        ));
        assert_eq!(empty_look.serialize(), before_empty);
    }

    /// Simultaneous deltas and baselines/tuning at one timestamp are applied
    /// as one batch (so `Hub::publish` deltas before an opening `shown: false`
    /// baseline and pre-`Tuning` pitches never leak into the fit, while a
    /// shown zero-length pulse still counts); and a short note still finishing
    /// its attack (`Envelope::release_start`) across a tuning change lights
    /// its node under the new tuning too.
    #[test]
    fn lattice_scan_respects_same_timestamp_batches_and_attacking_releases() {
        use harmonigraph_core::configuration::{ConfigMutation, ConfigReducer, TuningModes};
        use harmonigraph_core::Tempered;
        use harmonigraph_take::ConfigurationRecord;

        let mut reducer = ConfigReducer::default();
        reducer.apply(ConfigMutation::Restore {
            raw: Tuning::default(),
            modes: TuningModes { tempered: Tempered::default(), learning: false },
            policy: Default::default(),
        });
        let twelve_tet = reducer.resolved();
        reducer.apply(ConfigMutation::Restore {
            raw: Tuning::just(),
            modes: TuningModes { tempered: Tempered::default(), learning: false },
            policy: Default::default(),
        });
        let just = reducer.resolved();

        let take = Take {
            configurations: vec![
                ConfigurationRecord::new(0.0, twelve_tet),
                ConfigurationRecord::new(0.10, just),
            ],
            events: vec![
                // Hidden source 1: `Hub::publish` flushes onset delta before
                // its opening `shown: false` baseline at the same timestamp.
                CanonicalRecord::Delta(DeltaRecord {
                    event: NoteRecord {
                        source: 1,
                        t: 0.0,
                        channel: 0,
                        note: 61,
                        kind: NoteKind::On { velocity: 0.8 },
                    },
                    sequence: 1,
                    lifetime: 1,
                    ..Default::default()
                }),
                CanonicalRecord::Baseline(Box::new(BaselineRecord {
                    source: 1,
                    t: 0.0,
                    output_cut: 1,
                    shown: false,
                    ..Default::default()
                })),
                // Shown source 0: NoteOn at 60 immediately bent by Tuning at
                // the same timestamp to 67 (G, +1 fifth) — raw C must not leak.
                CanonicalRecord::Delta(
                    NoteRecord {
                        source: 0,
                        t: 0.0,
                        channel: 0,
                        note: 60,
                        kind: NoteKind::On { velocity: 0.8 },
                    }
                    .into(),
                ),
                CanonicalRecord::Delta(
                    NoteRecord {
                        source: 0,
                        t: 0.0,
                        channel: 0,
                        note: 60,
                        kind: NoteKind::Tuning { semitones: 7.0 },
                    }
                    .into(),
                ),
                // Released at 50 ms while `fade_time` is 339 ms: still attacking
                // when tuning switches to pure JI at 100 ms, where 12-TET G
                // (700¢) matches `(-7, -1, 0)` (700.001¢).
                CanonicalRecord::Delta(
                    NoteRecord { source: 0, t: 0.05, channel: 0, note: 60, kind: NoteKind::Off }
                        .into(),
                ),
                // Zero-length shown pulse at t = 0.20 (just C, origin): still counts.
                CanonicalRecord::Delta(
                    NoteRecord {
                        source: 0,
                        t: 0.20,
                        channel: 0,
                        note: 60,
                        kind: NoteKind::On { velocity: 0.8 },
                    }
                    .into(),
                ),
                CanonicalRecord::Delta(
                    NoteRecord { source: 0, t: 0.20, channel: 0, note: 60, kind: NoteKind::Off }
                        .into(),
                ),
            ],
            ..Default::default()
        };

        let mut probe = AppearanceDocument::default();
        probe.view.center_fives = 0;
        probe.view.center_threes = 0;
        probe.view.fade_time = 0.339;
        let scan = lattice_positions(&take, 1.0, &probe);
        assert!(scan.saw_shown_notes);
        // Must contain: 12-TET G (1, 0, 0), JI-attacking 12-TET G (-7, -1, 0),
        // and the t = 0.20 zero-length C pulse (0, 0, 0). Must NOT contain
        // hidden source 1's C# or the pre-Tuning C under 12-TET (already absent
        // if we test without the pulse, and verified via exact position list).
        assert_eq!(
            scan.positions,
            vec![LatticePos::new(-7, -1, 0), LatticePos::new(0, 0, 0), LatticePos::new(1, 0, 0),],
            "{:?}",
            scan.positions
        );
        // Verify pre-Tuning C really did not leak before t = 0.20.
        let before_pulse = lattice_positions(&take, 0.15, &probe);
        assert_eq!(
            before_pulse.positions,
            vec![LatticePos::new(-7, -1, 0), LatticePos::new(1, 0, 0)],
            "{:?}",
            before_pulse.positions
        );

        // Shown note that lights nothing in reach: `saw_shown_notes` is true,
        // `positions` is empty, and `apply_lattice` leaves look untouched.
        let mut unlit_take = Take {
            events: vec![CanonicalRecord::Delta(DeltaRecord {
                event: NoteRecord {
                    source: 0,
                    t: 0.1,
                    channel: 0,
                    note: 60,
                    kind: NoteKind::On { velocity: 0.8 },
                },
                pitch_microcents: Some(6_050_000_000), // 50¢ between nodes in 12-TET
                ..Default::default()
            })],
            ..Default::default()
        };
        let unlit_scan = lattice_positions(&unlit_take, 1.0, &probe);
        assert!(unlit_scan.saw_shown_notes);
        assert!(unlit_scan.positions.is_empty());
        let mut look = probe.clone();
        look.render.frame_notes = true;
        let before = look.serialize();
        assert!(!apply_lattice(&mut unlit_take, [1600, 900], 0.0, 1.0, &mut look));
        assert_eq!(look.serialize(), before);
    }

    /// Recorded orbit automation (`CameraPitch` moving from tilted to flat in
    /// Orthographic projection) is accounted for so later frames do not clip.
    #[test]
    fn auto_frame_accounts_for_recorded_orbit_changes() {
        use harmonigraph_core::configuration::{ConfigMutation, ConfigReducer, TuningModes};
        use harmonigraph_core::Tempered;
        use harmonigraph_take::{ConfigurationRecord, ParamRecord};

        let mut reducer = ConfigReducer::default();
        reducer.apply(ConfigMutation::Restore {
            raw: Tuning::just(),
            modes: TuningModes { tempered: Tempered::default(), learning: false },
            policy: Default::default(),
        });
        let just = reducer.resolved();
        let pitch_of = |pos: LatticePos| {
            let cents = just.tuning.pitch_class(pos).to_cents() as f64;
            (6_000_000_000.0 + cents * 1_000_000.0).round() as i64
        };
        let lo = LatticePos::new(-6, 0, 0);
        let hi = LatticePos::new(6, 0, 0);

        let mut static_take = Take {
            configurations: vec![ConfigurationRecord::new(0.0, just)],
            params: vec![
                ParamRecord { t: 0.0, id: ParamKey::CameraYaw.id().into(), value: 0.0 },
                ParamRecord { t: 0.0, id: ParamKey::CameraPitch.id().into(), value: 0.7 },
                ParamRecord { t: 0.0, id: ParamKey::CameraPanX.id().into(), value: 0.0 },
                ParamRecord { t: 0.0, id: ParamKey::CameraPanY.id().into(), value: 0.0 },
            ],
            events: vec![
                CanonicalRecord::Delta(DeltaRecord {
                    event: NoteRecord {
                        t: 0.1,
                        note: 60,
                        kind: NoteKind::On { velocity: 0.8 },
                        ..Default::default()
                    },
                    pitch_microcents: Some(pitch_of(lo)),
                    ..Default::default()
                }),
                CanonicalRecord::Delta(DeltaRecord {
                    event: NoteRecord {
                        t: 0.2,
                        note: 67,
                        kind: NoteKind::On { velocity: 0.8 },
                        ..Default::default()
                    },
                    pitch_microcents: Some(pitch_of(hi)),
                    ..Default::default()
                }),
            ],
            ..Default::default()
        };
        let mut moving_take = static_take.clone();
        moving_take.params.push(ParamRecord {
            t: 0.5,
            id: ParamKey::CameraPitch.id().into(),
            value: 0.0,
        });

        let mut base = AppearanceDocument::default();
        base.render.frame_notes = true;
        base.camera.projection = harmonigraph_scene::Projection::Orthographic;
        let mut static_look = base.clone();
        let mut moving_look = base;
        assert!(apply_lattice(&mut static_take, [1000, 1000], 0.0, 1.0, &mut static_look));
        assert!(apply_lattice(&mut moving_take, [1000, 1000], 0.0, 1.0, &mut moving_look));
        assert!(
            moving_look.camera.distance > static_look.camera.distance + 1.0,
            "moving pitch 0.7 -> 0.0 must pull further back: {} vs {}",
            moving_look.camera.distance,
            static_look.camera.distance
        );
    }
}
