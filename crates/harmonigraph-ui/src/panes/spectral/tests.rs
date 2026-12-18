//! Tests for the Spectral pane: its axes in every orientation, the
//! gestures that move them, and what the whole pane paints.

use super::axes::*;
use super::gestures::*;
use super::settings::*;
use super::*;
use crate::tests::probe::{fresh_picture as fresh, painted_full, painted_into, themed};
use crate::{SpectralOrientation, SpectrumConfig, SpectrumWindow};
use harmonigraph_core::{NoteEvent, NoteEventKind, SourceId};

/// A 300x100 pane at an offset origin, so a mistake that assumes the
/// rect starts at zero shows up.
const WIDE: egui::Rect = egui::Rect { min: egui::pos2(10.0, 20.0), max: egui::pos2(310.0, 120.0) };
const TALL: egui::Rect = egui::Rect { min: egui::pos2(10.0, 20.0), max: egui::pos2(110.0, 320.0) };

/// The window the pane is painted into. Bigger than [`WIDE`] and [`TALL`] on
/// both axes on purpose: a pane that draws outside its own rect then leaves
/// the ink in the shape list, where a test can find it, instead of having it
/// clipped away by a screen the size of the pane.
const SCREEN: egui::Vec2 = egui::vec2(500.0, 500.0);

/// The 8-bit alpha the analyzer body paints. Several tests pick the body out
/// of the pane's shape list by it, and it is the pane's own constant so that
/// retuning the fill moves the tests with it rather than leaving them matching
/// nothing.
const BODY_ALPHA: u8 = profile::FILL_ALPHA_U8;

/// One frame of the whole Spectral pane into `rect` at `now`, on a themed
/// context of its own.
fn painted_pane(rect: egui::Rect, state: &mut PictureState, now: f64) -> egui::FullOutput {
    painted_into(SCREEN, rect, |ui| {
        spectral_pane(
            ui,
            state,
            now,
            0,
            1.0,
            Navigation::Docked,
            state.shown(),
            crate::panes::lattice::NO_SOLO,
        )
    })
}

fn axes(rect: egui::Rect, orientation: SpectralOrientation) -> Axes {
    let cfg = SpectrumConfig { orientation, ..Default::default() };
    Axes::new(rect, &cfg)
}

/// `power` for a level in dB, undoing the 10*log10 `loudness` applies.
fn power_at(db: f32) -> f32 {
    10.0f32.powf(db / 10.0)
}

#[test]
fn footprint_resampling_returns_db_for_average_interpolation_and_silence() {
    use super::spectrogram::footprint_mean_db;
    let powers = [power_at(-20.0), power_at(-80.0)];
    for (from, to, expected) in
        [(0.0, 2.0, -50.0), (0.75, 1.25, -50.0), (0.0, 0.5, -20.0), (1.0, 1.5, -65.0)]
    {
        assert!((footprint_mean_db(&powers, from, to) - expected).abs() < 1e-5);
    }
    for powers in [&[][..], &[0.0][..], &[0.0, 0.0][..]] {
        assert_eq!(footprint_mean_db(powers, 0.0, 2.0), power_db(0.0));
    }
}

/// The note names follow the pitch zoom and the markings do not, which is
/// the whole of the difference between text written ON the picture and
/// text labelling the axis it is drawn against.
///
/// Both ends of the zoom are pinned, because both are claims: at the whole
/// axis a name is exactly the size it was dialled at, and at the tightest
/// range the analyzer offers it is five times that — the axis being ten
/// octaves and the floor two, and the law being a constant share of the axis
/// rather than some softened fraction of one.
#[test]
fn names_follow_the_pitch_zoom_and_markings_hold_still() {
    let cfg = SpectrumConfig::default();
    let axes = axes(reference_pane(), SpectralOrientation::Left);
    let at = |span| text_scales(&cfg, &axes, span, 2.0);
    // Every size comes out snapped onto a whole physical pixel, and a name
    // is 12.35pt, which is not one at 2x — so the law is met to within half
    // a pixel of type and no closer. See `text::snap_scale`.
    let pixel = 0.5 / (names::LABEL_PT * 2.0);

    let full = at(FULL_PITCH_SPAN).names.label;
    assert!(
        (full - cfg.note_name_scale).abs() <= pixel,
        "the whole axis draws names at {full}, not {}",
        cfg.note_name_scale,
    );
    let tightest = at(crate::PITCH_RANGE_MIN_SPAN).names.label;
    assert!(
        (tightest - cfg.note_name_scale * FULL_PITCH_SPAN / crate::PITCH_RANGE_MIN_SPAN).abs()
            <= pixel,
        "the tightest range draws names at {tightest}, not in proportion to its zoom",
    );
    // Monotone in between, and never under the size it started at: the
    // reference is the widest range there is, so the only way is up.
    let mut previous = cfg.note_name_scale;
    for span in [FULL_PITCH_SPAN, 96.0, 60.0, 36.0, crate::PITCH_RANGE_MIN_SPAN] {
        let names = at(span).names.label;
        assert!(names >= previous, "{span} semitones drew smaller names than the span above");
        previous = names;
    }
    // A range zoomed past either end (a hand-edited blob; the bars cannot
    // do it) still lands inside the band rather than off it.
    assert_eq!(at(0.0).names.label, tightest);
    assert_eq!(at(1e6).names.label, full);

    // The markings ignore all of it, and answer to their own bar.
    assert_eq!(at(FULL_PITCH_SPAN).markings, at(crate::PITCH_RANGE_MIN_SPAN).markings);
    let bigger = SpectrumConfig { marking_scale: 2.0, ..SpectrumConfig::default() };
    let doubled = text_scales(&bigger, &axes, 24.0, 2.0).markings;
    // Within a rung of the size ladder, which is what the bar's 2 is
    // rounded onto — see `text::snap_scale`.
    assert!((doubled / 2.0 - 1.0).abs() <= 0.04, "the bar's 2 drew at {doubled}");
    assert_eq!(
        text_scales(&bigger, &axes, 24.0, 2.0).names.label,
        at(24.0).names.label,
        "and the two bars are independent",
    );

    // The air a name keeps in front of it answers to neither: it is a distance
    // on the screen, and the zoom that grows the type is exactly what it must
    // not follow — see `names::LABEL_INSET`.
    //
    // Read together with the `.label` assertions above, this is also what holds
    // the PAIR the right way round. The two halves of a `NameScale` are both
    // `f32` and are equal in any picture that is not zoomed, so a construction
    // that swapped them would draw correctly at the dialled view and wrongly at
    // every other — and `text_scales` is the one place that builds one.
    assert_eq!(at(FULL_PITCH_SPAN).names.air, at(crate::PITCH_RANGE_MIN_SPAN).names.air);
    let louder = SpectrumConfig { note_name_scale: 2.0, ..SpectrumConfig::default() };
    assert_eq!(text_scales(&louder, &axes, 24.0, 2.0).names.air, at(24.0).names.air);
}

/// A pane at the size these sizes were chosen at, so a test about anything
/// else is not also a test about the pane being some other size.
fn reference_pane() -> egui::Rect {
    egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(300.0, REFERENCE_PITCH_LEN))
}

/// Text shrinks with the pane it is drawn on — every kind of it, and in
/// proportion.
///
/// This is one mechanism doing three jobs that were three mechanisms: a
/// window dragged narrower, the Render preview drawing this pane small,
/// and the offline render drawing it large. A kind of text that missed it
/// would come out at some other size in the video than in the pane the
/// look was dialled in on, which is the divergence this codebase least
/// wants.
#[test]
fn text_shrinks_with_the_pane() {
    let cfg = SpectrumConfig::default();
    let half = egui::Rect::from_min_size(
        reference_pane().min,
        egui::vec2(300.0, REFERENCE_PITCH_LEN * 0.5),
    );
    let full = axes(reference_pane(), SpectralOrientation::Left);
    let small = axes(half, SpectralOrientation::Left);
    let docked = text_scales(&cfg, &full, 48.0, 2.0);
    let shrunk = text_scales(&cfg, &small, 48.0, 2.0);
    assert!((shrunk.names.label / docked.names.label - 0.5).abs() < 0.02);
    assert!((shrunk.markings / docked.markings - 0.5).abs() < 0.02);
    // The air in front of a name too, and this is the whole reason it is a
    // scale rather than flat points: the preview and the video are one picture
    // at two sizes, so a name has to stand off its note by the same fraction of
    // the pane in both.
    assert!((shrunk.names.air / docked.names.air - 0.5).abs() < 0.02);
    // ...and at the reference pane the bars read what they say, within the
    // rung of the size ladder the bar is rounded onto.
    assert!((docked.markings / cfg.marking_scale - 1.0).abs() <= 0.04, "{}", docked.markings);
}

/// History uses seconds for both the readout and numeric entry.
#[test]
fn the_span_readout_names_its_own_unit() {
    assert_eq!(span_readout(1.0), "1.0 s");
    assert_eq!(span_readout(12.34), "12.3 s");
    assert_eq!(span_readout(59.97), "60.0 s");
    assert_eq!(span_readout(600.0), "600.0 s");
}

/// The level range is a window with two ends: the floor reads as silence
/// and the ceiling as full height, wherever each is put. Pulling the
/// ceiling down is what lets quiet material fill the picture.
#[test]
fn the_level_range_maps_floor_to_zero_and_ceiling_to_one() {
    // No tilt, so the pivot pitch drops out and dB is dB.
    let cfg = SpectrumConfig { floor_db: -60.0, ceiling_db: 0.0, tilt: 0.0, ..Default::default() };
    let at = |db| loudness(&cfg, power_at(db), TILT_PIVOT_MIDI);
    assert!(at(-60.0).abs() < 1e-4, "the floor is silence");
    assert!((at(0.0) - 1.0).abs() < 1e-4, "the ceiling is full height");
    assert!((at(-30.0) - 0.5).abs() < 1e-4, "and it is linear in dB between them");
    assert_eq!(at(-90.0), 0.0, "under the floor stays at silence");

    // A ceiling pulled down onto the material lifts it to full height,
    // which the fixed 0 dB top could not do.
    let quiet =
        SpectrumConfig { floor_db: -60.0, ceiling_db: -30.0, tilt: 0.0, ..Default::default() };
    assert!((loudness(&quiet, power_at(-30.0), TILT_PIVOT_MIDI) - 1.0).abs() < 1e-4);
    assert!((loudness(&quiet, power_at(-45.0), TILT_PIVOT_MIDI) - 0.5).abs() < 1e-4);
}

/// A hand-edited state blob can carry a collapsed or inverted pair; the
/// bar cannot. Unclamped that divides by zero and paints NaN geometry,
/// which egui panics on — inside the host, for a plugin.
#[test]
fn a_collapsed_level_range_still_maps_to_a_finite_number() {
    for (floor, ceiling) in [(-60.0, -60.0), (-20.0, -80.0), (0.0, 0.0)] {
        let cfg = SpectrumConfig {
            floor_db: floor,
            ceiling_db: ceiling,
            tilt: 0.0,
            ..Default::default()
        };
        for db in [-120.0, -60.0, -12.0, 0.0] {
            let level = loudness(&cfg, power_at(db), TILT_PIVOT_MIDI);
            assert!(
                level.is_finite() && (0.0..=1.0).contains(&level),
                "{floor}..{ceiling} dB at {db} dB gave {level}",
            );
        }
    }
}

/// Every orientation the pane offers — the loop the axis tests run over.
///
/// [`SpectralOrientation::ALL`], not a second list of the same four names:
/// that one is built through an exhaustive `match`, so a fifth variant
/// fails to compile until it is added and every sweep below picks it up.
/// A literal here would leave the sweeps quietly covering four of five.
const EVERY_ORIENTATION: [SpectralOrientation; 4] = SpectralOrientation::ALL;

/// Each orientation puts the NOW-line on the side it is named for, which
/// is the whole meaning of the setting: that is where the spectrum sits,
/// where a ribbon arrives, and where the heatmap's newest column is. The
/// far corner pins the direction time then runs in.
#[test]
fn the_now_line_lands_on_the_side_the_orientation_names() {
    // WIDE is (10, 20)..(310, 120): 300 across, 100 down.
    let now_and_past = |o| {
        let a = axes(WIDE, o);
        (a.at(0.0, 0.0), a.at(0.0, 1.0))
    };
    assert_eq!(
        now_and_past(SpectralOrientation::Left),
        (egui::pos2(10.0, 120.0), egui::pos2(310.0, 120.0)),
        "now on the left, past to the right",
    );
    assert_eq!(
        now_and_past(SpectralOrientation::Right),
        (egui::pos2(310.0, 120.0), egui::pos2(10.0, 120.0)),
        "now on the right, past to the left",
    );
    assert_eq!(
        now_and_past(SpectralOrientation::Top),
        (egui::pos2(10.0, 20.0), egui::pos2(10.0, 120.0)),
        "now along the top, past below",
    );
    assert_eq!(
        now_and_past(SpectralOrientation::Bottom),
        (egui::pos2(10.0, 120.0), egui::pos2(10.0, 20.0)),
        "now along the bottom, past above",
    );
}

/// The reconstruction filter is pointed along the axis a name actually
/// travels, in every orientation — see [`names_slide`].
///
/// Asked of the DEPTH axis rather than of `is_time_vertical`: a name rides
/// time, `dir_depth` is where the pane puts time, and this is the claim that
/// the two agree. The filter is one-dimensional and separable, so pointing it
/// across a pane whose text scrolls downward is not a smaller correction but
/// no correction at all — measured at 89.6% of a hairline's coverage swinging
/// as it slides, against the 40% bound `a_sliding_hairline_keeps_its_weight`
/// holds it to.
///
/// Compared as the UNIT VECTOR the shader reads, which is what keeps this from
/// being the same sentence twice. Naming the two ends by
/// [`SlideAxis::vertical`] on both sides is a tautology whatever that function
/// does with its argument: the constructor is injective, so it cancels, and a
/// build with its two arms exchanged — every orientation's filter turned 90°,
/// including the two that were right — passes. `unit` is the value that
/// reaches `Locals::filter_axis`, so an assertion against it cannot cancel.
///
/// Unsigned, because the filter's two taps sit at `±FILTER_TAP` along this and
/// so cannot tell the ends of the axis apart: `Bottom` runs time up the pane
/// and `Top` runs it down, and both want the same offset.
///
/// Exact rather than within a tolerance. Every orientation lays its axes out
/// square with the screen, so `dir_depth` normalizes an axis-aligned vector
/// and the components are exactly 0 and 1. A future orientation that is not
/// square with the screen should fail here rather than round to whichever axis
/// it leans toward — a diagonal has no answer in this filter, and quietly
/// picking one would be the wrong kind of pass.
///
/// Nothing else on the pane cares: the axis labels share the batch and stand
/// still.
#[test]
fn the_names_filter_follows_the_axis_time_runs_along() {
    for orientation in EVERY_ORIENTATION {
        let cfg = SpectrumConfig { orientation, ..Default::default() };
        // Both pane shapes. `names_slide` cannot see a rect, so this is not
        // asking it about one — it holds the OTHER side of the comparison,
        // that the depth axis is the orientation's and not the aspect ratio's,
        // which is what makes the reading it is compared against a fact about
        // the setting rather than about a 300x100 pane.
        for rect in [WIDE, TALL] {
            let depth = Axes::new(rect, &cfg).dir_depth();
            assert_eq!(
                super::names_slide(&cfg).unit(),
                [depth.x.abs(), depth.y.abs()],
                "{orientation:?} on {rect:?} runs time along {depth:?}, \
                 and the filter is pointed elsewhere",
            );
        }
    }
}

/// Pitch reads the conventional way in all four, rather than mirroring
/// with time: low at the BOTTOM wherever time is horizontal, low at the
/// LEFT wherever it is vertical. Flipping it along with time would turn
/// Right and Bottom into upside-down pictures of their partners, where
/// what they are for is the same picture arriving from the other side.
#[test]
fn pitch_climbs_the_same_way_in_the_pair_that_shares_an_axis() {
    for (o, low, high) in
        [(SpectralOrientation::Left, 120.0, 20.0), (SpectralOrientation::Right, 120.0, 20.0)]
    {
        let a = axes(WIDE, o);
        assert_eq!(a.at(0.0, 0.5).y, low, "{o:?}: low pitch is not at the bottom");
        assert_eq!(a.at(1.0, 0.5).y, high, "{o:?}: high pitch is not at the top");
    }
    for o in [SpectralOrientation::Top, SpectralOrientation::Bottom] {
        let a = axes(WIDE, o);
        assert_eq!(a.at(0.0, 0.5).x, 10.0, "{o:?}: low pitch is not at the left");
        assert_eq!(a.at(1.0, 0.5).x, 310.0, "{o:?}: high pitch is not at the right");
    }
}

/// Which side is the pitch axis and which the time axis, in each pair.
#[test]
fn the_axes_take_the_pane_sides_the_orientation_asks_for() {
    for o in [SpectralOrientation::Left, SpectralOrientation::Right] {
        let a = axes(WIDE, o);
        assert_eq!(a.pitch_len(), 100.0, "{o:?}: pitch is the vertical side");
        assert_eq!(a.depth_len(), 300.0, "{o:?}: time is the horizontal side");
    }
    for o in [SpectralOrientation::Top, SpectralOrientation::Bottom] {
        let a = axes(TALL, o);
        assert_eq!(a.pitch_len(), 100.0, "{o:?}: pitch is the horizontal side");
        assert_eq!(a.depth_len(), 300.0, "{o:?}: time is the vertical side");
    }
}

/// The far region's screen-to-time rate had three independent-looking
/// derivations across roll.rs, names.rs and the spectrogram plan before they
/// were unified as `TimeAxis::seconds_per_point` — nothing tied them
/// together. Checked here against the names.rs-style form directly: how far
/// apart `time_at(1.0)` and `time_at(0.0)` land, per point of the full depth
/// axis.
///
/// Splits stop at 0.8. Past that the two forms are not the same computation:
/// the names.rs form floors `axes.depth_len()` alone, which for an ordinary
/// pane (hundreds of points) never engages, while `seconds_per_point` floors
/// the REGION's own width (`depth_len * depth_span`), which does once the far
/// region is dragged under a point wide — a real numeric difference, not
/// float rounding, and the two grow apart without bound as the region closes
/// further. What keeps it from being a regression is that the region is what
/// a name is drawn IN: under a point wide there is no room for one letter,
/// let alone a name, whichever rate is used to space them — so the corner
/// where the two forms disagree is also the corner where nothing depends on
/// which one answered.
#[test]
fn seconds_per_point_matches_the_time_at_derivation() {
    for depth_len in [40.0f32, 300.0, 1200.0] {
        for orientation in EVERY_ORIENTATION {
            let rect = if orientation.is_time_vertical() {
                egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(100.0, depth_len))
            } else {
                egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(depth_len, 100.0))
            };
            let a = axes(rect, orientation);
            for split in [0.0f32, 0.2, 0.5, 0.8] {
                let time = TimeAxis {
                    split,
                    depth_span: 1.0 - split,
                    window: 12.0,
                    origin: 5.0,
                    now: 5.0,
                };
                let direct = (time.time_at(1.0) - time.time_at(0.0)).abs()
                    / f64::from(a.depth_len().max(1.0));
                let via_method = time.seconds_per_point(&a);
                // `time_at` divides in f32 before widening to f64
                // (`(d - split) / depth_span`), so the two derivations round
                // differently even within the splits swept here — an
                // f32-epsilon difference, not the real one named above.
                assert!(
                    (via_method - direct).abs() < 1e-6,
                    "{orientation:?} @{split}, {depth_len}pt: {via_method} vs {direct}",
                );
            }
        }
    }
}

/// Hover has to find the pitch the pointer is actually over, in every
/// orientation — the lattice highlight hangs off this one inverse.
#[test]
fn pitch_at_inverts_at_whichever_way_the_axes_run() {
    for rect in [WIDE, TALL] {
        for orientation in EVERY_ORIENTATION {
            let a = axes(rect, orientation);
            for step in 0..=10 {
                let p = step as f32 / 10.0;
                // Any depth: the inverse reads the pitch axis only.
                let back = a.pitch_at(a.at(p, 0.37));
                assert!((back - p).abs() < 1e-4, "{orientation:?}: {p} -> {back}");
            }
        }
    }
}

/// The divider drag reads the pointer through this inverse, so it has to
/// agree with `at` in every orientation — a sign flip would send the
/// handle the wrong way, and the two reversed layouts are exactly where a
/// missing flip hides.
#[test]
fn depth_at_inverts_at_whichever_way_the_axes_run() {
    for rect in [WIDE, TALL] {
        for orientation in EVERY_ORIENTATION {
            let a = axes(rect, orientation);
            for step in 0..=10 {
                let d = step as f32 / 10.0;
                // Any pitch: the inverse reads the depth axis only.
                let back = a.depth_at(a.at(0.37, d));
                assert!((back - d).abs() < 1e-4, "{orientation:?}: {d} -> {back}");
            }
        }
    }
}

/// The grab band straddles the divider, stays inside the pane (so a
/// divider dragged flat against an edge is still grabbable), and spans
/// the pitch axis.
#[test]
fn the_split_band_straddles_the_divider_and_stays_inside_the_pane() {
    for rect in [WIDE, TALL] {
        for orientation in EVERY_ORIENTATION {
            let a = axes(rect, orientation);
            for split in [0.0, 0.5, 1.0] {
                let band = a.depth_band(split, SPLIT_GRAB_HALF);
                assert!(rect.contains_rect(band), "{orientation:?} @{split}: {band:?}");
                assert!(band.contains(a.at(0.5, split)), "{orientation:?} @{split}: off-line");
                // Thin across depth, full width across pitch.
                let (thin, wide_) = if a.time_vertical {
                    (band.height(), band.width())
                } else {
                    (band.width(), band.height())
                };
                assert!(thin <= 2.0 * SPLIT_GRAB_HALF, "{orientation:?}: band too thick");
                assert_eq!(wide_, a.pitch_len(), "{orientation:?}: band must span pitch");
            }
        }
    }
}

/// Dragging the divider away from the spectrum GROWS the spectrum's
/// share, in every orientation, by the distance dragged — the whole
/// point of the handle, and the one thing an axis sign error breaks.
///
/// The drag is taken along `dir_depth` rather than written out per case,
/// so "away from the spectrum" means the same thing in the two reversed
/// layouts, where it points back toward the screen's origin.
#[test]
fn dragging_the_divider_moves_the_split_with_the_pointer() {
    for (rect, orientation) in EVERY_ORIENTATION.map(|o| (along_depth(o), o)) {
        let a = axes(rect, orientation);
        let before = 0.5;
        let after = drag_divider(rect, orientation, before, a.dir_depth() * 30.0);
        // Depth runs away from the spectrum, so +30 px of depth takes
        // 30/depth_len off the roll's share.
        let expected = before - 30.0 / a.depth_len();
        assert!(
            (after - expected).abs() < 0.02,
            "{orientation:?}: {before} -> {after}, wanted ~{expected}",
        );
    }
}

/// And back the other way, into the spectrum: the roll grows.
#[test]
fn dragging_the_divider_into_the_spectrum_grows_the_roll() {
    for (rect, orientation) in EVERY_ORIENTATION.map(|o| (along_depth(o), o)) {
        let drag = axes(rect, orientation).dir_depth() * -30.0;
        let after = drag_divider(rect, orientation, 0.5, drag);
        assert!(after > 0.55, "{orientation:?}: roll share should have grown, got {after}");
    }
}

/// Press on the divider, drag by `delta`, and return the resulting
/// `roll_fraction` — [`drag_pane`] aimed at the handle, which sits at the
/// split by definition.
fn drag_divider(
    rect: egui::Rect,
    orientation: SpectralOrientation,
    roll_fraction: f32,
    delta: egui::Vec2,
) -> f32 {
    let cfg = SpectrumConfig { orientation, roll_fraction, show_roll: true, ..pinned() };
    drag_pane(rect, cfg, 1.0 - roll_fraction, delta).roll_fraction
}

/// A pane `depth` points along its depth axis, whichever screen axis the
/// orientation puts that on. The other side is fixed: the hold reads one axis
/// and a test that varied both could not say which it read.
fn pane_of(orientation: SpectralOrientation, depth: f32) -> egui::Vec2 {
    if orientation.is_time_vertical() {
        egui::vec2(200.0, depth)
    } else {
        egui::vec2(depth, 200.0)
    }
}

/// The two regions in POINTS as the DOCKED pane draws them on a pane with
/// `depth` points of depth axis — the spectrum, then the spectrogram and
/// roll's share.
///
/// Read through `spectrum_split`, which is what every layer of the pane takes
/// its boundary from. Reading `roll_fraction` instead would be asking the dial
/// what the hold answered, and the whole point of the hold is that those two
/// differ once the pane has been resized.
fn regions(state: &PictureState, depth: f32) -> (f32, f32) {
    let split = spectrum_split(state, DOCKED);
    (split * depth, (1.0 - split) * depth)
}

/// The surface the hold is kept for — the docked Analyzer pane. Slot 1 is the
/// Video tab's preview, which composes from the dial alone.
const DOCKED: usize = 0;

/// A state whose divider has been dialled to the fresh split on a pane
/// `depth` points deep — the hold's starting point, and the picture every
/// resize below is measured against.
fn dialled_at(orientation: SpectralOrientation, depth: f32) -> PictureState {
    let mut state = fresh();
    state.appearance.spectrum = SpectrumConfig { orientation, ..pinned() };
    hold_spectrum(&mut state, pane_of(orientation, depth));
    state
}

/// Resizing the pane leaves the spectrum the size it was dialled at and
/// gives the spectrogram every point the pane gained — the whole of what
/// the hold is for.
///
/// Every orientation, because which screen axis the depth runs along is the
/// orientation's to say and a hold that read the other one would keep the
/// analyzer's size against a resize that never touched it.
///
/// Three sizes in sequence rather than one, and they are cumulative on
/// purpose: the hold writes the config it reads, so a version that took its
/// own answer for a new dial would drift a little further at every step and
/// pass a single-resize test.
#[test]
fn the_spectrum_keeps_its_size_as_the_pane_grows() {
    for orientation in EVERY_ORIENTATION {
        let mut state = dialled_at(orientation, 400.0);
        let (dialled, _) = regions(&state, 400.0);
        for depth in [500.0, 800.0, 1600.0] {
            hold_spectrum(&mut state, pane_of(orientation, depth));
            let (spectrum, far) = regions(&state, depth);
            assert!(
                (spectrum - dialled).abs() < 0.5,
                "{orientation:?} at {depth}: the spectrum went {dialled} -> {spectrum}",
            );
            assert!(
                (far - (depth - dialled)).abs() < 0.5,
                "{orientation:?} at {depth}: the far region got {far}, not the whole rest",
            );
        }
    }
}

/// Shrinking, the same until the far region is down to its floor: the
/// spectrogram gives way first, and only what it has to.
#[test]
fn the_spectrogram_gives_way_down_to_its_floor_and_then_the_spectrum_yields() {
    /// The pane the split is dialled on, before any of the squeezes below.
    const DIALLED_DEPTH: f32 = 400.0;
    let mut state = dialled_at(SpectralOrientation::Left, DIALLED_DEPTH);
    let (dialled, _) = regions(&state, DIALLED_DEPTH);
    // Every point of the squeeze comes off the spectrogram while it has one
    // to give — the dialled spectrum plus the far region's floor is where it
    // runs out, with the spectrum still whole.
    for depth in [380.0, 300.0, dialled + FAR_REGION_FLOOR_PT] {
        hold_spectrum(&mut state, pane_of(SpectralOrientation::Left, depth));
        let (spectrum, far) = regions(&state, depth);
        assert!((spectrum - dialled).abs() < 0.5, "at {depth}: the spectrum shrank to {spectrum}");
        assert!(far >= FAR_REGION_FLOOR_PT - 0.5, "at {depth}: the far region is down to {far}");
    }
    // Past that the promise is the far region's floor instead, and the
    // spectrum is what shrinks — but only down to where the PROPORTIONAL band
    // takes over from the floor (`spectrum_hold`), under which the far region
    // is a share again and a reading there measures the band rather than this
    // claim. Both ends of that window move with the fresh split, so both are
    // derived from it: written down, they follow one default and stop
    // straddling the floor when it moves.
    let crossover = dialled + FAR_REGION_FLOOR_PT;
    let banded = FAR_REGION_FLOOR_PT / (1.0 - dialled / DIALLED_DEPTH);
    assert!(banded + 20.0 < crossover - 20.0, "the floor holds over too little depth to read");
    for depth in [crossover - 20.0, (crossover + banded) / 2.0, banded + 20.0] {
        hold_spectrum(&mut state, pane_of(SpectralOrientation::Left, depth));
        let (spectrum, far) = regions(&state, depth);
        assert!(
            (far - FAR_REGION_FLOOR_PT).abs() < 0.5,
            "at {depth}: the far region should be held at its floor, got {far}",
        );
        assert!(spectrum < dialled, "at {depth}: the spectrum should have yielded, got {spectrum}");
    }
    // And squeezed past even that — past `banded`, where the far region's
    // floor would take more than the whole share — the split is simply the
    // proportion it was dialled at, which is what a pane with no hold on it
    // draws at any size.
    let share =
        spectrum_share(&dialled_at(SpectralOrientation::Left, DIALLED_DEPTH).appearance.spectrum);
    for depth in [banded - 10.0, banded * 0.5, banded * 0.2] {
        hold_spectrum(&mut state, pane_of(SpectralOrientation::Left, depth));
        let (spectrum, _) = regions(&state, depth);
        assert!(
            (spectrum / depth - share).abs() < 1e-3,
            "at {depth}: {spectrum} of {depth} is not the dialled {share} share",
        );
    }
}

/// A pane squeezed past what the hold can keep and opened out again comes
/// back to the picture it was dialled at, rather than to whatever the squeeze
/// left it holding.
///
/// This is what the hold remembers a DIAL for rather than tracking the last
/// size it settled: the two are the same everywhere the clamps don't bite,
/// and where they do, tracking the last size makes every squeeze permanent.
///
/// So the squeeze has to go through a depth where a clamp actually MOVES the
/// split, or the test proves nothing about which of the two is remembered:
/// deep enough that the far region is still held at its floor rather than back
/// on the proportional band, and shallow enough that the floor has taken real
/// points off the spectrum. That is a window either side of the depth where
/// the far region first reaches its floor, and it moves with the fresh split —
/// so the squeeze is derived from that depth rather than written down, the
/// band under it being where the split sits exactly where it started and the
/// test would pass against either answer.
#[test]
fn a_pane_squeezed_and_opened_again_comes_back_to_its_picture() {
    /// The pane the split is dialled on, before the squeezes below.
    const DIALLED_DEPTH: f32 = 400.0;
    let mut state = dialled_at(SpectralOrientation::Left, DIALLED_DEPTH);
    let dialled = state.appearance.spectrum.roll_fraction;
    let (spectrum, _) = regions(&state, DIALLED_DEPTH);
    // Forty points inside the crossover, so the far region is on its floor and
    // the spectrum has given up those forty.
    let squeeze = spectrum + FAR_REGION_FLOOR_PT - 40.0;
    let squeezed = {
        hold_spectrum(&mut state, pane_of(SpectralOrientation::Left, squeeze));
        regions(&state, squeeze)
    };
    assert!(
        (squeezed.0 - spectrum).abs() > 20.0,
        "a squeeze that leaves the spectrum at {} of {spectrum} points tests nothing",
        squeezed.0,
    );
    for depth in [90.0, 40.0, squeeze] {
        hold_spectrum(&mut state, pane_of(SpectralOrientation::Left, depth));
    }
    hold_spectrum(&mut state, pane_of(SpectralOrientation::Left, DIALLED_DEPTH));
    let (back, _) = regions(&state, DIALLED_DEPTH);
    let split = state.appearance.spectrum.roll_fraction;
    assert!(
        (back - spectrum).abs() < 0.5 && (split - dialled).abs() < 1e-3,
        "the split came back at {split} holding {back} points, not {dialled} holding {spectrum}",
    );
}

/// The divider dialled at the size the pane is NOW is the size that is kept
/// from then on — the hold follows the last dial, wherever it was made.
///
/// Written straight into the config, which is exactly what `drag_split` does
/// with the pointer: what the hold has to notice is a fraction that moved
/// under it, not a gesture.
#[test]
fn a_divider_dialled_at_the_new_size_is_the_size_that_is_kept() {
    let mut state = dialled_at(SpectralOrientation::Left, 400.0);
    hold_spectrum(&mut state, pane_of(SpectralOrientation::Left, 800.0));
    state.appearance.spectrum.roll_fraction = 0.5;
    let (dialled, _) = regions(&state, 800.0);
    // The frame the dial lands on keeps it exactly: a dial is already the
    // answer for the pane it was made on.
    hold_spectrum(&mut state, pane_of(SpectralOrientation::Left, 800.0));
    assert_eq!(state.appearance.spectrum.roll_fraction, 0.5, "the dial itself was overwritten");
    hold_spectrum(&mut state, pane_of(SpectralOrientation::Left, 1600.0));
    let (spectrum, _) = regions(&state, 1600.0);
    assert!(
        (spectrum - dialled).abs() < 0.5,
        "the hold kept {spectrum} points, not the {dialled} just dialled",
    );
}

/// A resize ACROSS the pitch axis is not a resize of anything the split
/// divides, so the split does not move. The pane is a picture that gets wider
/// or narrower; where the analyzer hands over to the spectrogram is the other
/// axis entirely.
#[test]
fn resizing_across_the_pitch_axis_leaves_the_split_alone() {
    for orientation in EVERY_ORIENTATION {
        let mut state = dialled_at(orientation, 400.0);
        let before = state.appearance.spectrum.roll_fraction;
        for pitch in [50.0, 900.0] {
            let pane = if orientation.is_time_vertical() {
                egui::vec2(pitch, 400.0)
            } else {
                egui::vec2(400.0, pitch)
            };
            hold_spectrum(&mut state, pane);
            assert_eq!(
                state.appearance.spectrum.roll_fraction, before,
                "{orientation:?}: a {pitch}-point pitch axis moved the split",
            );
        }
    }
}

/// With no far region there is no divider to hold and nothing to write —
/// and the dial is not forgotten while the spectrogram is off, so turning it
/// back on returns the picture it was turned off at rather than whatever the
/// pane has been resized to since.
#[test]
fn a_pane_with_no_far_region_holds_nothing_and_forgets_nothing() {
    let mut state = dialled_at(SpectralOrientation::Left, 400.0);
    let (dialled, _) = regions(&state, 400.0);
    let split = state.appearance.spectrum.roll_fraction;
    state.appearance.spectrum.show_roll = false;
    state.appearance.spectrum.show_spectrogram = false;
    for depth in [800.0, 1600.0] {
        hold_spectrum(&mut state, pane_of(SpectralOrientation::Left, depth));
        assert_eq!(
            state.appearance.spectrum.roll_fraction, split,
            "the split moved on a pane that has no divider on it",
        );
    }
    state.appearance.spectrum.show_spectrogram = true;
    hold_spectrum(&mut state, pane_of(SpectralOrientation::Left, 1600.0));
    let (spectrum, _) = regions(&state, 1600.0);
    assert!(
        (spectrum - dialled).abs() < 0.5,
        "the spectrogram came back to {spectrum} points of spectrum, not the {dialled} held",
    );
}

/// A pane with no depth yet — the first frame of a dock, or a leaf folded to
/// its tab bar — writes nothing. The alternative is a division by zero in a
/// setting that persists.
#[test]
fn a_pane_with_no_depth_writes_nothing() {
    let mut state = dialled_at(SpectralOrientation::Left, 400.0);
    let split = state.appearance.spectrum.roll_fraction;
    for depth in [0.0, -10.0, f32::NAN] {
        hold_spectrum(&mut state, pane_of(SpectralOrientation::Left, depth));
        let after = state.appearance.spectrum.roll_fraction;
        assert_eq!(after, split, "a {depth}-point pane moved the split");
    }
}

/// The pane whose depth axis is its LONG side, for the orientation given —
/// which is the one a depth gesture has room to run along.
fn along_depth(orientation: SpectralOrientation) -> egui::Rect {
    if orientation.is_time_vertical() {
        TALL
    } else {
        WIDE
    }
}

/// The analyzer the layout and drag tests here measure on. What a picture's
/// layout and a drag's outcome turn on — the orientation, how the depth axis is
/// shared, and where the Span and the Level start — is pinned rather than read
/// off the fresh look, which is retuned whenever one is captured from the DAW:
/// a roll share that grows puts a press on the divider's grab band, and a
/// window dialled near its limit starts a zoom against its own clamp and rules
/// too few levels to be a grid. A test about the orientations overrides that
/// one field; the rest is the default.
fn pinned() -> SpectrumConfig {
    SpectrumConfig {
        orientation: SpectralOrientation::Left,
        roll_fraction: 0.5,
        roll_seconds: 30.0,
        floor_db: -80.0,
        ceiling_db: -20.0,
        marking_scale: 1.0,
        ..SpectrumConfig::default()
    }
}

/// A depth half way into the spectrum's own region, which is where a press
/// has to land to reach the Level — derived, so the press follows the region
/// wherever the share puts it rather than a number that was once inside it.
fn in_spectrum(cfg: &SpectrumConfig) -> f32 {
    spectrum_share(cfg) / 2.0
}

/// And half way into the far region, where a press zooms the Span.
fn in_far(cfg: &SpectrumConfig) -> f32 {
    let share = spectrum_share(cfg);
    share + (1.0 - share) / 2.0
}

/// Press at depth `grab` on the pane's own depth axis, drag by `delta`, and
/// return the config that leaves behind.
///
/// Four frames: egui needs the widget to exist before the press, and a drag
/// only registers once the pointer has moved while held. Which gesture runs
/// is the caller's business, chosen by where `grab` puts the press — on the
/// divider's band for the handle, clear of it for the pane behind.
fn drag_pane(
    rect: egui::Rect,
    cfg: SpectrumConfig,
    grab: f32,
    delta: egui::Vec2,
) -> SpectrumConfig {
    drag_pane_with_navigation(rect, cfg, grab, delta, Navigation::Docked)
}

fn drag_pane_with_navigation(
    rect: egui::Rect,
    cfg: SpectrumConfig,
    grab: f32,
    delta: egui::Vec2,
    navigation: Navigation,
) -> SpectrumConfig {
    let mut state = fresh();
    state.appearance.spectrum = cfg;
    let ctx = themed();
    // A window big enough for the widest `rect` a caller passes, so the drag
    // is bounded by the pane rather than by the screen's edge.
    let screen = egui::vec2(900.0, 900.0);
    let at = Axes::new(rect, &cfg).at(0.5, grab);
    let surface = if matches!(navigation, Navigation::Docked) { 0 } else { 1 };
    let modifiers = egui::Modifiers::NONE;
    let frame = |events: Vec<egui::Event>, state: &mut PictureState| {
        let _ = crate::tests::probe::run(
            &ctx,
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, screen)),
                events: crate::tests::probe::holding(&ctx, modifiers, events),
                ..Default::default()
            },
            |ui| {
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                spectral_pane(
                    &mut child,
                    state,
                    100.0,
                    surface,
                    1.0,
                    navigation,
                    state.shown(),
                    crate::panes::lattice::NO_SOLO,
                );
            },
        );
    };
    let button = |pressed| egui::Event::PointerButton {
        pos: if pressed { at } else { at + delta },
        button: egui::PointerButton::Primary,
        pressed,
        modifiers,
    };
    frame(vec![egui::Event::PointerMoved(at)], &mut state);
    frame(vec![egui::Event::PointerMoved(at), button(true)], &mut state);
    frame(vec![egui::Event::PointerMoved(at + delta)], &mut state);
    frame(vec![button(false)], &mut state);
    state.appearance.spectrum
}

#[test]
fn preview_navigation_reaches_both_depth_zoom_options() {
    let (rect, cfg) = (WIDE, pinned());
    let axes = Axes::new(rect, &cfg);
    let span = drag_pane_with_navigation(
        rect,
        cfg,
        in_far(&cfg),
        axes.dir_depth() * 40.0,
        Navigation::Preview,
    );
    assert!(span.roll_seconds < cfg.roll_seconds - 0.5, "the preview did not zoom Span");
    assert_eq!(span.ceiling_db, cfg.ceiling_db, "the Span gesture moved Level too");

    let level = drag_pane_with_navigation(
        rect,
        cfg,
        in_spectrum(&cfg),
        -axes.dir_depth() * 40.0,
        Navigation::Preview,
    );
    assert!(level.ceiling_db < cfg.ceiling_db - 3.0, "the preview did not zoom Level");
    assert_eq!(level.roll_seconds, cfg.roll_seconds, "the Level gesture moved Span too");
}

#[test]
fn preview_wheel_zooms_pitch_with_or_without_shift_and_consumes_both_axes() {
    let rect = WIDE;
    let pointer = rect.center();
    for modifiers in [egui::Modifiers::NONE, egui::Modifiers::SHIFT] {
        let mut state = fresh();
        state.appearance.spectrum.low_midi = 36.0;
        state.appearance.spectrum.high_midi = 96.0;
        let before = state.appearance.spectrum;
        let ctx = themed();
        let remaining_scroll = std::cell::Cell::new(egui::Vec2::ZERO);
        for events in [
            vec![egui::Event::PointerMoved(pointer)],
            vec![egui::Event::PointerMoved(pointer)],
            vec![
                egui::Event::PointerMoved(pointer),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, 40.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers,
                },
            ],
        ] {
            let _ = crate::tests::probe::run(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(900.0, 900.0),
                    )),
                    events: crate::tests::probe::holding(&ctx, modifiers, events),
                    ..Default::default()
                },
                |ui| {
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                    let shown = state.shown();
                    spectral_pane(
                        &mut child,
                        &mut state,
                        100.0,
                        1,
                        1.0,
                        Navigation::Preview,
                        shown,
                        crate::panes::lattice::NO_SOLO,
                    );
                    remaining_scroll.set(ui.input(|input| input.smooth_scroll_delta));
                },
            );
        }
        let after = state.appearance.spectrum;
        assert!(
            after.high_midi - after.low_midi < before.high_midi - before.low_midi - 1.0,
            "{modifiers:?} wheel did not zoom pitch",
        );
        assert_eq!(after.roll_seconds, before.roll_seconds, "the preview wheel moved Span");
        assert_eq!(
            remaining_scroll.get(),
            egui::Vec2::ZERO,
            "{modifiers:?} wheel escaped to the Video scroll area"
        );
    }
}

/// Where the curve grows from its baseline, as a screen direction: away
/// from the far region it is joined to, or — with that region off — up from
/// the outer edge, which is the direction the whole depth axis runs in.
///
/// The gesture's own sign, written the other way round: it reads the
/// picture, and these tests read the layout, so a sign error in one does
/// not cancel in the other.
fn curve_grows(a: &Axes, joined: bool) -> egui::Vec2 {
    if joined {
        -a.dir_depth()
    } else {
        a.dir_depth()
    }
}

/// Dragging the spectrum away from its baseline spreads the curve out, so
/// the dB window it spans closes in — the Span's gesture on the axis the
/// spectrum measures, anchored on the baseline the way the Span is on the
/// now-line.
///
/// Every orientation, because "away from the baseline" is a different
/// screen direction in each and a sign error is invisible in the one it was
/// written against.
#[test]
fn dragging_the_spectrum_outward_closes_the_level_window() {
    for orientation in EVERY_ORIENTATION {
        let rect = along_depth(orientation);
        let cfg = SpectrumConfig { orientation, ..pinned() };
        let out = curve_grows(&Axes::new(rect, &cfg), true) * 40.0;
        let after = drag_pane(rect, cfg, in_spectrum(&cfg), out);
        assert!(
            after.ceiling_db < cfg.ceiling_db - 3.0,
            "{orientation:?}: ceiling {} -> {}, wanted it down",
            cfg.ceiling_db,
            after.ceiling_db,
        );
        // The floor IS the baseline this zoom is about, so it does not move:
        // a window that slid bodily would be the Level range bar's other gesture.
        assert_eq!(after.floor_db, cfg.floor_db, "{orientation:?}: the floor moved");
    }
}

/// And back toward the baseline, which flattens the curve by opening the
/// window — the same drag, read the other way.
#[test]
fn dragging_the_spectrum_inward_opens_the_level_window() {
    for orientation in EVERY_ORIENTATION {
        let rect = along_depth(orientation);
        let cfg = SpectrumConfig { orientation, ..pinned() };
        let inward = curve_grows(&Axes::new(rect, &cfg), true) * -40.0;
        let after = drag_pane(rect, cfg, in_spectrum(&cfg), inward);
        assert!(
            after.ceiling_db > cfg.ceiling_db + 3.0,
            "{orientation:?}: ceiling {} -> {}, wanted it up",
            cfg.ceiling_db,
            after.ceiling_db,
        );
        assert_eq!(after.floor_db, cfg.floor_db, "{orientation:?}: the floor moved");
    }
}

/// With the roll and the spectrogram both off, the spectrum stands up from
/// the outer edge instead of hanging from the divider — so the direction it
/// grows in is the other way down the depth axis, and the gesture turns
/// with it. Held apart from the joined case because the two share a sign
/// and a fix that turns one turns the other.
#[test]
fn the_level_zoom_turns_with_the_curve_when_the_spectrum_owns_the_pane() {
    for orientation in EVERY_ORIENTATION {
        let rect = along_depth(orientation);
        let cfg =
            SpectrumConfig { orientation, show_roll: false, show_spectrogram: false, ..pinned() };
        assert_eq!(spectrum_share(&cfg), 1.0, "the spectrum should own the whole pane here");
        let out = curve_grows(&Axes::new(rect, &cfg), false) * 40.0;
        // Both EDGES as well as the middle: the spectrum's region runs to the
        // far edge INCLUSIVE here, and a region test written as "nearer than
        // the split" leaves that last line of pixels panning while every other
        // pixel of the same pane zooms.
        for grab in [0.0, 0.5, 1.0] {
            let after = drag_pane(rect, cfg, grab, out);
            assert!(
                after.ceiling_db < cfg.ceiling_db - 3.0,
                "{orientation:?} @{grab}: ceiling {} -> {}, wanted it down",
                cfg.ceiling_db,
                after.ceiling_db,
            );
            assert_eq!(after.floor_db, cfg.floor_db, "{orientation:?} @{grab}: the floor moved");
        }
    }
}

/// One gesture, two values, and neither region touches the other's: a drag
/// over the far end zooms the Span alone, one over the spectrum the Level
/// alone. What decides is where the press landed, which is what makes it a
/// drag on the picture rather than a mode.
#[test]
fn a_depth_drag_moves_only_the_value_its_region_measures() {
    let (rect, cfg) = (WIDE, pinned());
    let a = Axes::new(rect, &cfg);
    // Toward the past and outward along the curve are the same screen
    // direction here (the curve grows back out of the divider), so the two
    // drags below differ only in where they start.
    let far = drag_pane(rect, cfg, in_far(&cfg), a.dir_depth() * 40.0);
    assert!(far.roll_seconds < cfg.roll_seconds - 0.5, "far region: Span should have zoomed");
    assert_eq!(far.ceiling_db, cfg.ceiling_db, "far region: the level moved too");

    let near = drag_pane(rect, cfg, in_spectrum(&cfg), -a.dir_depth() * 40.0);
    assert!(near.ceiling_db < cfg.ceiling_db - 3.0, "spectrum: level should have zoomed");
    assert_eq!(near.roll_seconds, cfg.roll_seconds, "spectrum: the Span moved too");
}

/// A drag ACROSS the spectrum still pans the pitch range. Panning is the
/// default everywhere on the pane; the level zoom is what a drag has to
/// lean into, exactly as the Span zoom is.
#[test]
fn a_drag_across_the_spectrum_still_pans_the_pitch_range() {
    let rect = WIDE;
    // Off both ends of the axis, so the pan has room to move rather than
    // sitting against a clamp.
    let cfg = SpectrumConfig { low_midi: 48.0, high_midi: 84.0, ..pinned() };
    let after = drag_pane(rect, cfg, in_spectrum(&cfg), Axes::new(rect, &cfg).dir_pitch() * 30.0);
    assert!(after.low_midi < cfg.low_midi - 1.0, "the range should have panned down");
    assert_eq!(after.ceiling_db, cfg.ceiling_db, "a pan must not move the level");
}

/// Panning stays the default through the NEAR-TIE, which is the only place
/// the lean margin is what decides. A drag leaning a couple of points more
/// along depth than across pitch is a pan that wandered, not a zoom aimed at
/// the Level — and with the margin dropped it would be read as the zoom.
///
/// The pitch-dominant case a page up is carried by the comparison alone and
/// says nothing about the margin, which is why this one is written to the
/// margin's own value.
#[test]
fn a_pan_that_leans_slightly_along_depth_is_still_a_pan() {
    let rect = WIDE;
    let cfg = SpectrumConfig { low_midi: 48.0, high_midi: 84.0, ..pinned() };
    let a = Axes::new(rect, &cfg);
    // Depth ahead of pitch by three points — written out rather than derived
    // from the margin, because a lean computed off `DEPTH_ZOOM_LEAN` shrinks
    // with it and the test then passes at every value including zero. The
    // premise is asserted instead, so a margin narrowed under three points
    // fails here loudly rather than turning this into a test of nothing.
    let (across, lean) = (30.0, 3.0);
    assert!(lean < DEPTH_ZOOM_LEAN, "this drag has to sit INSIDE the margin to test it");
    let wobble = a.dir_pitch() * across + curve_grows(&a, true) * (across + lean);
    let after = drag_pane(rect, cfg, in_spectrum(&cfg), wobble);
    assert_eq!(after.ceiling_db, cfg.ceiling_db, "a lean inside the margin moved the level");
    assert!(after.low_midi < cfg.low_midi - 0.5, "and the pan it was should still have run");
}

/// However far the drag runs, the window stops at the closest the pair may
/// come — the same limit the Level range bar holds to, both of them writing the
/// same pair.
#[test]
fn the_level_zoom_stops_at_the_minimum_span() {
    let (rect, cfg) = (WIDE, pinned());
    let out = curve_grows(&Axes::new(rect, &cfg), true) * 4_000.0;
    let after = drag_pane(rect, cfg, in_spectrum(&cfg), out);
    assert!(
        (after.ceiling_db - (after.floor_db + crate::LEVEL_RANGE_MIN_SPAN)).abs() < 1e-3,
        "closed to {} dB, wanted {}",
        after.ceiling_db - after.floor_db,
        crate::LEVEL_RANGE_MIN_SPAN,
    );
    // And the other way, where what stops it is the top of the scale.
    let after = drag_pane(rect, cfg, in_spectrum(&cfg), -out);
    assert_eq!(after.ceiling_db, crate::LEVEL_MAX_DB, "opened past full scale");
}

/// Whichever way the pane is turned, a label sits inside the pane and grows
/// further in rather than off it.
///
/// Both layouts, because they anchor against OPPOSITE edges of the depth axis
/// (see [`label_anchor`]) — an offset that runs inward from one runs straight
/// off the other, and the four orientations decide which screen edge each of
/// those is.
#[test]
fn label_anchors_grow_into_the_pane() {
    for orientation in EVERY_ORIENTATION {
        let a = axes(WIDE, orientation);
        for split in [spectrum_share(&SpectrumConfig::default()), 1.0] {
            let (d, into) = label_anchor(split);
            let (pos, align) = a.text_anchor(0.5, d, LABEL_GAP_PT, into);
            // A nominal 40x12 label placed by this anchor.
            let box_ = align.anchor_size(pos, egui::vec2(40.0, 12.0));
            assert!(
                WIDE.contains_rect(box_),
                "{orientation:?} at split {split}: {box_:?} escapes {WIDE:?}",
            );
        }
    }
}

/// The frequency labels ride the end of the spectrum its PEAKS reach, not the
/// baseline they stand on — and that is the opposite end of the depth axis in
/// the curve's two layouts, since joining a roll mirrors it.
///
/// Stated against `spectrum_share` rather than a literal split, so the two
/// arms are the two layouts the pane can actually be in rather than two
/// numbers that happen to straddle the branch.
#[test]
fn the_frequency_labels_ride_the_peak_end_of_the_spectrum() {
    // Joined: the curve hangs off the now-line with its peaks pointing back
    // out to depth 0, so that outer edge is where the numbers go.
    let split = spectrum_share(&SpectrumConfig::default());
    assert!(split > 0.0 && split < 1.0, "this needs a pane the spectrum shares");
    let (d, into) = label_anchor(split);
    assert_eq!(d, 0.0, "the labels sat on the baseline, not the peak end");
    assert!(into > 0.0, "the offset runs off the pane rather than into it");

    // Nothing to join: the curve stands up from the outer edge instead, so the
    // peaks reach the far end of the axis and the labels follow them there.
    let alone =
        SpectrumConfig { show_roll: false, show_spectrogram: false, ..SpectrumConfig::default() };
    let (d, into) = label_anchor(spectrum_share(&alone));
    assert_eq!(d, 1.0, "the labels sat on the baseline, not the peak end");
    assert!(into < 0.0, "the offset runs off the pane rather than into it");

    // A zero spectrum share still turns labels inward at the near edge.
    assert_eq!(label_anchor(0.0), (0.0, into.abs()));
}

/// The pitch range the whole analyzer covers, plus a hair either side, so a
/// frequency landing exactly on an end is inside the range rather than on the
/// float boundary of it — 20 Hz and 20 kHz are what the axis is DEFINED as, and
/// whether `hz_to_midi` lands a ulp above or below the constant is not what any
/// test here is about.
fn whole_axis() -> PitchScale {
    use harmonigraph_core::spectrum::{SPECTRUM_MAX_MIDI, SPECTRUM_MIN_MIDI};
    let (min_midi, max_midi) = (SPECTRUM_MIN_MIDI - 0.5, SPECTRUM_MAX_MIDI + 0.5);
    PitchScale { min_midi, max_midi, span: max_midi - min_midi }
}

/// The frequency grid is a decade ladder — every 10 Hz below 100, every 100 Hz
/// below 1 kHz, every 1 kHz below 10 — and the 1-2-5 series of each decade is
/// the part of it that carries a number.
#[test]
fn the_frequency_grid_rules_one_step_per_decade() {
    // A long axis, so nothing is thinned for room (that is the next test) and
    // what comes back is the whole ladder.
    let grid = frequency_grid(&whole_axis(), 4_000.0);
    let hz: Vec<f32> = grid.iter().map(|r| r.hz).collect();
    // From 20 Hz, where the analyzer's axis starts — 10 Hz is a step of this
    // ladder and simply falls off the bottom of the range.
    let ladder: Vec<f32> = (2..=9)
        .map(|s| s as f32 * 10.0)
        .chain((1..=9).map(|s| s as f32 * 100.0))
        .chain((1..=9).map(|s| s as f32 * 1_000.0))
        .chain([10_000.0, 20_000.0])
        .collect();
    assert_eq!(hz, ladder, "the ladder is not one even step per decade");

    // The numbered marks: an analyzer's 1-2-5 series, which is exactly the set
    // the pane writes a label beside. Pinned as a list rather than a count, so
    // a ladder that swapped one number for another is named and not just
    // tallied.
    let numbered: Vec<f32> = grid.iter().filter(|r| r.numbered).map(|r| r.hz).collect();
    assert_eq!(
        numbered,
        vec![20.0, 50.0, 100.0, 200.0, 500.0, 1_000.0, 2_000.0, 5_000.0, 10_000.0, 20_000.0],
    );

    // The decade boundaries, which are what gets the stronger ink — the three
    // places on this axis where the ladder's step size changes tenfold, and NOT
    // the numbered marks between them. 20 kHz is a number and not a decade;
    // 100 Hz is both.
    let decades: Vec<f32> = grid.iter().filter(|r| r.decade).map(|r| r.hz).collect();
    assert_eq!(decades, vec![100.0, 1_000.0, 10_000.0]);

    // Low to high, and on the axis: the pane draws these in the order they come
    // back and clips nothing.
    assert!(grid.windows(2).all(|w| w[0].t < w[1].t), "the ladder came back out of order");
    assert!(grid.iter().all(|r| (0.0..=1.0).contains(&r.t)), "a ruling landed off the axis");

    // A range showing part of a decade gets that part and no more.
    let octave = PitchScale { min_midi: 60.0, max_midi: 72.0, span: 12.0 }; // 262..523 Hz
    let inside: Vec<f32> = frequency_grid(&octave, 4_000.0).iter().map(|r| r.hz).collect();
    assert_eq!(inside, vec![300.0, 400.0, 500.0]);
}

/// A short axis thins the ladder rather than smearing it, and thins it the
/// same way in every decade — but never drops a numbered mark, which would
/// leave a label sitting on nothing.
#[test]
fn a_short_axis_thins_the_ladder_and_keeps_the_numbers() {
    let scale = whole_axis();
    let long = frequency_grid(&scale, 4_000.0);
    let short = frequency_grid(&scale, 200.0);
    assert!(short.len() < long.len(), "a 200-point axis kept the whole ladder");

    let numbered = |grid: &[Ruling]| -> Vec<f32> {
        grid.iter().filter(|r| r.numbered).map(|r| r.hz).collect()
    };
    assert_eq!(numbered(&short), numbered(&long), "thinning ate a numbered mark");

    // Which steps survive turns on the length of a decade, which is the same
    // everywhere on a log axis — so the two full decades on this range keep the
    // same steps as each other rather than the grid thinning out along the axis.
    let steps = |grid: &[Ruling], base: f32| -> Vec<i32> {
        grid.iter()
            .filter(|r| r.hz >= base && r.hz < base * 10.0)
            .map(|r| (r.hz / base).round() as i32)
            .collect()
    };
    assert_eq!(steps(&short, 100.0), steps(&short, 1_000.0));
    assert!(steps(&short, 100.0).len() < 9, "nothing was thinned at all");

    // And what is left is spaced far enough apart to read as separate lines.
    for pair in short.windows(2) {
        let gap = (pair[1].t - pair[0].t) * 200.0;
        assert!(
            gap >= MIN_RULING_GAP_PT,
            "{} Hz and {} Hz came out {gap} points apart",
            pair[0].hz,
            pair[1].hz,
        );
    }

    // Squeezed hard enough it wears down to the numbers alone, rather than to
    // some arbitrary subset that happens to fit.
    let tiny = frequency_grid(&scale, 100.0);
    assert_eq!(tiny.iter().map(|r| r.hz).collect::<Vec<_>>(), numbered(&long));
}

/// A collapsed, inverted or NaN pitch range — which the bars cannot produce and
/// a hand-edited state blob can — rules nothing at all. Its span is what a
/// position divides by, so any ruling it kept would be placed at a NaN, and egui
/// panics on NaN geometry.
#[test]
fn a_collapsed_range_rules_nothing() {
    // A frequency landing EXACTLY on a collapsed range is the case that gets
    // through a guard on the decade length alone: 1 kHz is inside `60.0..60.0`
    // once the range is written at 1 kHz's own pitch.
    let khz = harmonigraph_core::spectrum::hz_to_midi(1_000.0);
    for (min_midi, max_midi) in [(khz, khz), (60.0, 60.0), (90.0, 30.0), (f32::NAN, f32::NAN)] {
        let scale = PitchScale { min_midi, max_midi, span: max_midi - min_midi };
        assert!(
            frequency_grid(&scale, 300.0).is_empty(),
            "{min_midi}..{max_midi} ruled a line on an axis with no length",
        );
    }
}

/// How much room for a level number the PANE measures on `rect` — the number
/// [`level_grid`] thins the drawn ladder against.
///
/// A test comparing against what the pane painted has to thin its reference by
/// this and not by a stand-in. A generous stand-in agrees with the pane only
/// while the level axis is long enough that neither binds, and parts from it —
/// silently, as a ladder that is simply a different one — as soon as the axis
/// shortens enough for the stand-in to bind first. Shrinking the spectrum's
/// share of the pane is what shortens it.
///
/// The ladder's OWN tests pass a room instead, and should: there the room is
/// the input under test.
fn pane_label_room(rect: egui::Rect, cfg: &SpectrumConfig) -> f32 {
    let axes = Axes::new(rect, cfg);
    let ctx = egui::Context::default();
    // Measure the Iosevka numerals the pane actually uses, rather than egui's
    // wider bundled monospace fallback.
    crate::theme::apply_theme(&ctx);
    let mut room = 0.0;
    let _ = crate::tests::probe::run(&ctx, egui::RawInput::default(), |ui| {
        let painter = ui.painter();
        // The span reaches only the note names, which this discards; a
        // level number is set in the markings, and those are the pane's
        // alone.
        //
        // Ordered the way the pane orders it, and not by the raw pair: an
        // inverted or collapsed range reaches the pane as
        // `PITCH_RANGE_MIN_SPAN` and would reach this as a zero or negative
        // span, which is a different markings scale and so a different
        // font — the stand-in this helper exists to remove, put back where
        // the range is degenerate.
        let span = cfg.high_midi.max(cfg.low_midi + crate::PITCH_RANGE_MIN_SPAN) - cfg.low_midi;
        let text = text_scales(cfg, &axes, span, painter.ctx().pixels_per_point());
        room = level_label_room(
            painter,
            &axes,
            &crate::theme::picture_font(MARKING_PT * text.markings),
        );
    });
    room
}

/// A level window, as the two Level values the pane reads.
fn level_cfg(floor: f32, ceiling: f32) -> SpectrumConfig {
    SpectrumConfig { floor_db: floor, ceiling_db: ceiling, ..Default::default() }
}

fn ruled_db(cfg: &SpectrumConfig, level_len: f32, room: f32) -> Vec<f32> {
    level_grid(cfg, level_len, room).iter().map(|r| r.db).collect()
}

fn numbered_db(cfg: &SpectrumConfig, level_len: f32, room: f32) -> Vec<f32> {
    level_grid(cfg, level_len, room).iter().filter(|r| r.numbered).map(|r| r.db).collect()
}

/// The volume grid is a ladder of tens: every 10 dB of the Level window, the
/// FLOOR among them where it lands on one, and never the ceiling.
#[test]
fn the_volume_grid_rules_every_ten_decibels() {
    // A representative -60..-20 window on an axis with comfortable room for a
    // 10 dB step, so nothing is coarsened or subdivided — that is the next
    // test. The floor is a ten and is ruled; the ceiling is a ten and is not,
    // being the edge the picture already stops at.
    let cfg = level_cfg(-60.0, -20.0);
    assert_eq!(ruled_db(&cfg, 400.0, 60.0), vec![-60.0, -50.0, -40.0, -30.0]);

    // Whole tens, not a phase of the window: dragged to an off-ten floor the
    // ladder stays on the round numbers rather than sliding with the edge, and
    // -63 gets no rung of its own — there is nothing round to write on it.
    assert_eq!(ruled_db(&level_cfg(-63.0, -21.0), 400.0, 60.0), vec![-60.0, -50.0, -40.0, -30.0]);
    // The pair either side of a floor landing exactly on a rung, so the
    // whole-count test that decides it is pinned rather than assumed.
    assert_eq!(ruled_db(&level_cfg(-60.5, -20.0), 400.0, 60.0)[0], -60.0);
    assert_eq!(ruled_db(&level_cfg(-59.5, -20.0), 400.0, 60.0)[0], -50.0);

    // Low to high, on the axis, and each level exactly where the window puts it.
    let grid = level_grid(&cfg, 400.0, 60.0);
    assert!(grid.windows(2).all(|w| w[0].level < w[1].level), "the ladder came back out of order");
    for ruling in &grid {
        assert!((0.0..=1.0).contains(&ruling.level), "a ruling landed off the axis");
        let want = (ruling.db - cfg.floor_db) / (cfg.ceiling_db - cfg.floor_db);
        assert!(
            (ruling.level - want).abs() < 1e-6,
            "{} dB was placed at {}",
            ruling.db,
            ruling.level,
        );
    }
}

/// A ruling and the curve agree about where a level is — the whole case for
/// drawing a grid over a picture at all.
///
/// Read back through `loudness`, which is what the curve's own height is mapped
/// by, rather than by re-deriving the window here: a grid settling its own idea
/// of the ceiling would rule -30 dB somewhere the curve does not put it, and be
/// wrong in the one way a grid cannot survive.
#[test]
fn a_ruling_lands_where_the_curve_reaching_that_level_lands() {
    let cfg = level_cfg(-60.0, -20.0);
    for ruling in level_grid(&cfg, 400.0, 60.0) {
        // At the tilt's own pivot, where the slope takes nothing.
        let height = loudness(&cfg, power_at(ruling.db), TILT_PIVOT_MIDI);
        assert!(
            (height - ruling.level).abs() < 1e-4,
            "{} dB is ruled at {} and drawn at {height}",
            ruling.db,
            ruling.level,
        );
    }
}

/// Density follows the zoom in both directions: the Level window closed to its
/// minimum subdivides below 10 dB rather than ruling a single line across the
/// picture, and a window opened wide on a short analyzer coarsens rather than
/// closing to a wash.
#[test]
fn the_volume_grid_follows_the_level_zoom_in_both_directions() {
    let gaps = |cfg: &SpectrumConfig, level_len: f32, room: f32| -> Vec<f32> {
        let (floor, ceiling) = level_window(cfg);
        level_grid(cfg, level_len, room)
            .windows(2)
            .map(|w| (w[1].db - w[0].db) / (ceiling - floor) * level_len)
            .collect()
    };

    // Zoomed IN to the narrowest window the Level range bar allows. A 10 dB step has
    // one line to give here, which brackets the picture instead of measuring
    // it — so even the shortest axis subdivides rather than rule it, which is
    // the whole of what the sparse bound is for.
    let tight = level_cfg(-32.0, -20.0);
    assert_eq!(
        ruled_db(&tight, 40.0, 60.0),
        vec![-30.0, -25.0],
        "the shortest axis ruled a bracket rather than a measure",
    );
    let zoomed = ruled_db(&tight, 400.0, 60.0);
    assert_eq!(
        zoomed,
        vec![-32.0, -30.0, -28.0, -26.0, -24.0, -22.0],
        "the ladder did not subdivide",
    );

    // Zoomed OUT to the whole legal range on a short analyzer, where a 10 dB
    // step would rule ten lines into 200 points.
    let wide = level_cfg(-100.0, 0.0);
    assert_eq!(
        ruled_db(&wide, 200.0, 60.0),
        vec![-100.0, -80.0, -60.0, -40.0, -20.0],
        "nothing coarsened",
    );

    // ...and the same window coarsens FURTHER for larger type on the same axis,
    // which is the half of "too big against the separation" the numbers cannot
    // fix by thinning.
    assert_eq!(
        ruled_db(&wide, 200.0, 140.0),
        vec![-100.0, -50.0],
        "the type grew and the grid did not",
    );

    // Whatever it settled on, the lines are far enough apart to read as lines —
    // both absolutely and against the type — and close enough to measure
    // between, at every window the two controls can reach.
    for floor in [-100.0, -60.0, -32.0, -12.5] {
        for ceiling in [-20.0, -0.5, 0.0] {
            let cfg = level_cfg(floor, ceiling);
            for level_len in [40.0, 100.0, 300.0, 900.0] {
                for room in [20.0, 60.0, 140.0] {
                    let closest = MIN_LEVEL_GAP_PT.max(room * NUMBERED_LINE_SHARE);
                    // The crowding bound binds only where honouring it still
                    // leaves a grid. Where the two bounds disagree the SPARSE
                    // one wins — coarsening to buy the type its room would
                    // spend the last line the window has between its ends, and
                    // a grid that rules nothing is not a grid.
                    // Which is a question about the next rung UP, not about how
                    // many lines this one drew: the ladder's rungs are a factor
                    // of 2 or 2.5 apart, so a three-line grid can be the last
                    // one that measures just as a two-line grid can.
                    let grid = level_grid(&cfg, level_len, room);
                    let step = grid.windows(2).map(|w| w[1].db - w[0].db).next();
                    let (lo, hi) = level_window(&cfg);
                    let rungs_at = |s: f32| {
                        let r = lo / s;
                        let first = if (r - r.round()).abs() < 1e-4 {
                            r.round() as i32
                        } else {
                            r.floor() as i32 + 1
                        };
                        (hi / s).ceil() as i32 - first
                    };
                    let coarser_measures = step.is_some_and(|s| {
                        let coarser = LEVEL_STEPS_DB.iter().find(|&&c| c > s + 1e-3);
                        coarser.is_some_and(|&c| rungs_at(c) >= 2)
                    });
                    if coarser_measures {
                        for gap in gaps(&cfg, level_len, room) {
                            assert!(
                                gap >= closest,
                                "{floor}..{ceiling} on {level_len} points at room {room} \
                                 ruled {gap} points apart",
                            );
                        }
                    }
                    // The sparse bound binds only where the ladder has a finer
                    // rung left to take: below 1 dB there is nothing to
                    // subdivide to, and the crowding bound wins where they
                    // disagree.
                    if step.is_some_and(|s| s > LEVEL_STEPS_DB[0]) && closest <= MAX_LEVEL_GAP_PT {
                        for gap in gaps(&cfg, level_len, room) {
                            assert!(
                                gap <= MAX_LEVEL_GAP_PT.max(closest),
                                "{floor}..{ceiling} on {level_len} points left a {gap}-point hole",
                            );
                        }
                    }
                }
            }
        }
    }
}

/// Type asking for more room than the axis can give it: the two bounds on
/// ruling density cannot both hold, and the SPARSE one wins.
///
/// The room bound would take the ladder to a rung that leaves a hole wider than
/// the grid is allowed to leave, so the search walks back off it — the two loops
/// both run, which is the case the ordering of them decides. Losing the type's
/// bound costs a crowded grid under numbers that thin hard; losing the other
/// costs a rung so coarse it rules nothing across the picture, and a grid that
/// rules nothing is not a grid.
#[test]
fn the_sparse_bound_wins_where_the_type_wants_more_room_than_the_axis_has() {
    // 30.5 dB over 100 points, against numbers wanting 500 to themselves: the
    // room bound asks for rungs at least 250 points apart, which nothing under
    // 100 dB reaches — and 100 dB leaves a 328-point hole.
    let cfg = level_cfg(-60.0, -29.5);
    let (level_len, room) = (100.0, 500.0);
    let grid = level_grid(&cfg, level_len, room);
    assert!(grid.len() >= 2, "this needs a ladder with a gap in it: {grid:?}");

    let (floor, ceiling) = level_window(&cfg);
    let gap = (grid[1].db - grid[0].db) / (ceiling - floor) * level_len;
    assert!(
        gap <= MAX_LEVEL_GAP_PT,
        "the ladder left a {gap}-point hole rather than give up the type's bound",
    );
    assert!(
        gap < room * NUMBERED_LINE_SHARE,
        "this fixture no longer has the two bounds disagreeing at all",
    );
    // The bottom of the scale is still named, which is the one thing that holds
    // through every regime.
    assert!(grid[0].numbered);
}

/// A grid that is ruled at all is ruled with something BETWEEN its lines.
///
/// [`MAX_LEVEL_GAP_PT`] is the bound written against exactly one outcome — a
/// single line across the whole analyzer, which brackets the picture rather
/// than measuring it — and it states the reason: the reading a grid exists for
/// is the one between its lines, and there is no between with one line.
///
/// But that bound is quoted on the step's NOMINAL spacing, `step/span *
/// level_len`, which says nothing about how many multiples of the step land
/// inside the window. Once the ladder climbs to a step near or past the span
/// itself, the nominal gap is still comfortably inside the bound while the
/// window holds one rung or none — so the bound passes and the outcome it
/// forbids is drawn anyway. What the picture needs is a count, and this asserts
/// the count.
///
/// Swept rather than pinned to the one exemplar, because the hole is a relation
/// between three inputs (the window's span, the axis's length, and the type's
/// room) and any pinned triple reads as a special case.
#[test]
fn a_ruled_level_axis_always_has_a_between() {
    for (floor, ceiling) in [(-60.0, -20.0), (-100.0, 0.0), (-32.0, -20.0), (-63.0, -21.0)] {
        let cfg = level_cfg(floor, ceiling);
        for level_len in [40.0, 52.0, 100.0, 300.0, 900.0] {
            for room in [20.0, 60.0, 140.0, 500.0] {
                let grid = level_grid(&cfg, level_len, room);
                assert!(
                    grid.len() != 1,
                    "{floor}..{ceiling} on {level_len} points at room {room} ruled ONE line \
                     ({} dB) across the whole axis — a grid with no between",
                    grid[0].db,
                );
            }
        }
    }
}

/// Ten is where the RULINGS live. The numbers start from whatever the rulings
/// settled on and are as dense as the type allows from there — which is the
/// only rule that survives both ends of the Level zoom.
#[test]
fn the_numbers_are_as_dense_as_the_type_allows() {
    assert_eq!(LEVEL_STEPS_DB[LEVEL_STEP], 10.0, "the volume grid's home step is 10 dB");
    let cfg = level_cfg(-60.0, -20.0);

    // Room to spare: every ruling is numbered, and they are tens.
    assert_eq!(numbered_db(&cfg, 400.0, 60.0), ruled_db(&cfg, 400.0, 60.0));
    assert_eq!(numbered_db(&cfg, 400.0, 60.0), vec![-60.0, -50.0, -40.0, -30.0]);

    // Squeezed, the numbers thin and the rulings do not — a grid that kept its
    // lines and dropped every other number, rather than a coarser grid. The
    // pair that survives is counted from the BOTTOM, so the floor keeps its
    // number.
    assert_eq!(
        ruled_db(&cfg, 200.0, 80.0),
        vec![-60.0, -50.0, -40.0, -30.0],
        "the lines coarsened too",
    );
    assert_eq!(numbered_db(&cfg, 200.0, 80.0), vec![-60.0, -40.0], "the numbers did not thin",);

    // On an axis long enough that the lines subdivide to fives, the numbers
    // follow them down rather than staying on the tens: there is room, and a
    // number the reader has to count lines to reach is a number withheld.
    let ruled = ruled_db(&cfg, 900.0, 60.0);
    assert!(ruled.contains(&-45.0), "a 900-point axis kept a 10 dB step: {ruled:?}");
    assert_eq!(numbered_db(&cfg, 900.0, 60.0), ruled);

    // ...and closed to the narrowest window the Level range bar allows, the numbers
    // reach 2 dB. Pinned to tens this axis would carry exactly one number.
    let tight = level_cfg(-32.0, -20.0);
    assert_eq!(numbered_db(&tight, 400.0, 60.0), vec![-32.0, -30.0, -28.0, -26.0, -24.0, -22.0],);
}

/// A number is only ever written beside a line that was drawn, is never closer
/// to the next number than the type it is set in — and the LOWEST line always
/// carries one.
///
/// The bottom of the scale is the one level a reader cannot infer from the
/// others: the floor itself is not ruled, so every other number is measured
/// from somewhere, and where the numbers thin is exactly where the axis most
/// needs its bottom stated. Swept across every window the two controls reach,
/// at every type size, because "always" is the claim.
#[test]
fn the_lowest_ruling_always_carries_a_number() {
    for (floor, ceiling) in [(-60.0, -20.0), (-100.0, 0.0), (-32.0, -20.0), (-63.0, -21.0)] {
        let cfg = level_cfg(floor, ceiling);
        for level_len in [40.0, 100.0, 300.0, 900.0] {
            for room in [20.0, 60.0, 140.0] {
                let grid = level_grid(&cfg, level_len, room);
                let Some(lowest) = grid.first() else { continue };
                assert!(
                    lowest.numbered,
                    "{floor}..{ceiling} on {level_len} points at room {room} left its \
                     lowest ruling ({} dB) bare",
                    lowest.db,
                );

                let ruled: Vec<f32> = grid.iter().map(|r| r.db).collect();
                let numbered: Vec<f32> = grid.iter().filter(|r| r.numbered).map(|r| r.db).collect();
                for db in &numbered {
                    assert!(ruled.contains(db), "{db} dB was numbered and never ruled");
                }
                // Thinning by NUMBERING one line in two or five is what buys
                // that: it is the one way of making room that cannot leave a
                // number sitting on nothing.
                let (floor, ceiling) = level_window(&cfg);
                let apart = |a: f32, b: f32| (b - a) / (ceiling - floor) * level_len;
                for pair in numbered.windows(2) {
                    assert!(
                        apart(pair[0], pair[1]) >= room,
                        "{} and {} came out {} points apart, under {room}",
                        pair[0],
                        pair[1],
                        apart(pair[0], pair[1]),
                    );
                }
            }
        }
    }
}

/// A NaN or zero-length level axis — which the bars cannot produce and a
/// hand-edited state blob can — rules nothing at all. The window's span is what
/// a level's position divides by, so any ruling it kept would be placed at a
/// NaN, and egui panics on NaN geometry.
#[test]
fn a_collapsed_level_window_rules_nothing() {
    for cfg in [level_cfg(f32::NAN, -20.0), level_cfg(-60.0, f32::NAN), level_cfg(-60.0, -20.0)] {
        for level_len in [0.0, -10.0, f32::NAN] {
            assert!(
                level_grid(&cfg, level_len, 60.0).is_empty(),
                "a level axis of {level_len} points was ruled",
            );
        }
    }
    let nan_floor = level_cfg(f32::NAN, -20.0);
    assert!(level_grid(&nan_floor, 400.0, 60.0).is_empty(), "a NaN floor was ruled");

    // A NaN CEILING is repaired rather than refused, and the repair is not this
    // function's: `f32::max` takes the other arm, so `level_window` hands back
    // the minimum span and the grid rules it. That the curve is drawn through
    // the same repair is the whole point — a grid that refused what the curve
    // still draws would leave the picture unmeasured exactly where it is wrong.
    let repaired = level_cfg(-60.0, f32::NAN);
    assert_eq!(level_window(&repaired), (-60.0, -60.0 + crate::LEVEL_RANGE_MIN_SPAN));
    assert!(!level_grid(&repaired, 400.0, 60.0).is_empty());

    // The Level range bar cannot collapse the window — `level_window` holds the pair
    // apart — so an ordered one always has something to rule.
    assert!(!level_grid(&level_cfg(-20.0, -20.0), 400.0, 60.0).is_empty());
}

/// With the roll off, the spectrum gets the whole depth axis.
#[test]
fn the_roll_only_takes_depth_when_it_is_shown() {
    // Isolate the roll's depth share. The spectrogram claims depth the
    // same way and is on by default, so turn it off to test the roll alone.
    let mut cfg = SpectrumConfig { roll_fraction: 0.4, ..Default::default() };
    cfg.show_spectrogram = false;
    cfg.show_roll = false;
    assert_eq!(spectrum_share(&cfg), 1.0);
    cfg.show_roll = true;
    assert_eq!(spectrum_share(&cfg), 0.6);
    cfg.roll_fraction = 1.0;
    assert_eq!(spectrum_share(&cfg), 0.0, "the roll may take the whole pane");
}

/// What the curve leaves between itself and the pane's outer edge is a
/// constant number of points, not a share of the pane.
///
/// A share is an empty band that grows with the pane, so the picture reads
/// emptier the more room it is given — and the band is a border the analyzer
/// draws inside itself, next to the one the dock separator already draws
/// around it. The measured contour keeps its half-point clearance when the
/// shading changes, rather than moving with the appearance controls.
///
/// Both halves are the claim: the budget is what the drawn curve is scaled by,
/// and the paint is where a slab could still land somewhere else.
#[test]
fn the_curve_clears_the_pane_edge_by_the_same_points_at_any_size() {
    for depth_len in [40.0f32, 300.0, 1200.0] {
        let gap = (0.6 - plot_budget(0.6, depth_len)) * depth_len;
        assert!(
            (gap - PLOT_HEADROOM_PT).abs() < 1e-3,
            "a {depth_len}-point axis left {gap} points of clearance, not {PLOT_HEADROOM_PT}",
        );
    }
    // A pane with no room even for that draws a flat curve, rather than one
    // reaching back through the now-line into the roll's half. Held at the
    // degenerate end too, where a divisor guarded into range would quietly
    // hand back a curve worth half the axis instead.
    assert_eq!(plot_budget(0.001, 10.0), 0.0);
    assert_eq!(plot_budget(1.0, 0.4), 0.0, "a sub-point axis is not a pane to draw on");
    assert_eq!(plot_budget(1.0, 0.0), 0.0, "and a zero-length one divides to a floor, not a NaN");

    // Painted: a tone well over the ceiling clamps, so the curve is drawn at
    // the full budget and the slab end nearest `edge` IS the clearance. `edge`
    // is the depth the curve grows toward, which is the only thing the two
    // layouts below disagree about.
    let reach = |rect: egui::Rect, cfg: SpectrumConfig, edge: f32| {
        let axes = Axes::new(rect, &cfg);
        let mut nearest = f32::INFINITY;
        for shape in paint_tone(rect, cfg) {
            let egui::Shape::Mesh(mesh) = shape else { continue };
            // The body ends at the original measured contour, and its
            // floor vertices sit at the far end of the curve from `edge`.
            for vertex in &mesh.vertices {
                if vertex.color.a() == BODY_ALPHA {
                    let depth = (axes.depth_at(vertex.pos) - edge).abs();
                    nearest = nearest.min(depth * axes.depth_len());
                }
            }
        }
        assert!(nearest.is_finite(), "{rect:?} drew no spectrum at all");
        nearest
    };
    // Both layouts the pane has, because they place the curve against
    // different edges and reach the clearance down different branches of `sd`:
    // joined to the spectrogram it grows from the now-line toward depth 0, and
    // with the roll and spectrogram both off it owns the axis and grows from
    // depth 0 toward 1. A headroom applied to the wrong end shows up in one and
    // not the other.
    let alone =
        SpectrumConfig { show_roll: false, show_spectrogram: false, ..SpectrumConfig::default() };
    for (cfg, edge, layout) in
        [(SpectrumConfig::default(), 0.0, "joined"), (alone, 1.0, "whole-axis")]
    {
        for size in [egui::vec2(300.0, 100.0), egui::vec2(1200.0, 400.0)] {
            let rect = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), size);
            let gap = reach(rect, cfg, edge);
            assert!(
                (gap - PLOT_HEADROOM_PT).abs() < 0.1,
                "a {layout} {size:?} pane left {gap} points at its edge, \
                 not {PLOT_HEADROOM_PT}",
            );
        }
    }
}

/// The pane under `cfg`, painted with a 1 kHz tone loud enough to clamp
/// against the default ceiling, so the spectrum curve is drawn at its full
/// depth budget. 1 kHz because it is the tilt's own pivot, where the slope
/// takes nothing off and the level is the tone's alone.
///
/// Loud by 40 dB rather than by a little, because a pixel of the curve
/// resamples the whole run of buckets under it
/// ([`footprint_mean_db`](super::spectrogram::footprint_mean_db)) and a tone is
/// narrower than that run on a small pane: at 100 points of pitch axis across
/// the analyzer's ten octaves the tone's own buckets are a fraction of what
/// its pixel covers, so the level drawn is a fraction of the way up from the
/// floor. The headroom this measures is a property of the axis, so the
/// fixture's job is only to peg the curve at the top of it.
fn paint_tone(rect: egui::Rect, cfg: SpectrumConfig) -> Vec<egui::Shape> {
    let mut state = fresh();
    state.appearance.spectrum = cfg;
    let sr = 48_000.0;
    let samples: Vec<f32> = (0..48_000)
        .map(|i| 100.0 * (std::f32::consts::TAU * 1_000.0 * i as f32 / sr).sin())
        .collect();
    crate::spectrum::heard_at(&mut state.runtime.spectrum, &samples, 1, sr, 1.0, &cfg);

    // A screen of its own: `rect` here runs to 1200x400, which SCREEN could
    // not hold, and this fixture is about what the curve reaches inside the
    // pane rather than about anything at the window's edge.
    let output = painted_into(egui::vec2(2000.0, 2000.0), rect, |ui| {
        let shown = state.shown();
        spectral_pane(
            ui,
            &mut state,
            1.0,
            0,
            1.0,
            Navigation::Docked,
            shown,
            crate::panes::lattice::NO_SOLO,
        );
    });
    output.shapes.into_iter().map(|s| s.shape).collect()
}

#[test]
fn analyzer_fill_is_flat_and_independent_of_spectrogram_effects() {
    let mut cfg =
        SpectrumConfig { show_spectrogram: false, show_roll: false, ..Default::default() };
    // The fill alone: the outline is always drawn, last, and is checked by
    // `analyzer_outline_is_independent_of_the_fill_and_leaves_silence_dark`.
    let meshes = |cfg| {
        let mut meshes = paint_tone(reference_pane(), cfg)
            .into_iter()
            .filter_map(|shape| match shape {
                egui::Shape::Mesh(mesh) => Some(mesh),
                _ => None,
            })
            .collect::<Vec<_>>();
        meshes.pop().expect("the outline");
        meshes
    };
    let fill = meshes(cfg);
    let [body] = &fill[..] else { panic!("expected the body alone, not {} meshes", fill.len()) };
    assert!(body.vertices.len() > 100, "fixture must reach the sampled contour");
    // Each sample is one color and one alpha from the floor to its contour:
    // the flat fill, or nothing where the curve is a sliver.
    for column in body.vertices.as_chunks::<{ profile::BODY_STOPS }>().0 {
        let tall = column[1].pos.distance(column[0].pos) > profile::BODY_SLIVER_PT;
        let alpha = if tall { BODY_ALPHA } else { 0 };
        assert!(column.iter().all(|v| v.color == column[0].color && v.color.a() == alpha));
    }
    assert!(body.vertices.iter().any(|v| v.color.a() == BODY_ALPHA), "fixture must draw a body");
    cfg.atmosphere.pitch_softness = 0.0;
    cfg.atmosphere.time_softness = 0.0;
    cfg.atmosphere.cloud_depth = 0.0;
    assert_eq!(meshes(cfg), fill, "other effects changed the analyzer");
}

#[test]
fn analyzer_outline_is_independent_of_the_fill_and_leaves_silence_dark() {
    let mut cfg = SpectrumConfig {
        floor_db: -100.0,
        ceiling_db: 0.0,
        volume_floor_db: -40.0,
        volume_ceiling_db: 0.0,
        tilt: 0.0,
        ..Default::default()
    };
    // Silence, a subpixel sliver, two visible but palette-black levels,
    // and a bright peak. The quiet levels must reach actual body vertices.
    let visible = [-120.0, -99.9, -99.0, -80.0, 0.0].map(|db| (69.0, (db + 120.0) / 120.0, db));
    let draw = |cfg: SpectrumConfig, samples: &[(f32, f32, f32)]| {
        let axes = Axes::new(WIDE, &cfg);
        let out = painted_into(SCREEN, WIDE, |ui| {
            profile::draw_profile(
                ui.painter(),
                &axes,
                &cfg,
                samples,
                plot_budget(1.0, axes.depth_len()),
                1.0,
            );
        });
        let mut meshes: Vec<_> = out
            .shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::Shape::Mesh(mesh) => Some(mesh),
                _ => None,
            })
            .collect();
        // The body, then the outline when shown.
        let outlines = meshes.split_off(1.min(meshes.len()));
        assert_eq!(meshes.len(), 1);
        assert!(outlines.len() <= 1);
        (meshes, outlines)
    };
    // Four vertices across the ribbon, the second of them solid.
    let solid = |outline: &egui::Mesh| {
        outline.vertices.as_chunks::<4>().0.iter().map(|across| across[1].color).collect::<Vec<_>>()
    };
    let (meshes, outlines) = draw(cfg, &visible);
    assert_eq!(outlines.len(), 1);
    let stops = profile::BODY_STOPS;
    let body = &meshes[0];
    assert_eq!(body.vertices.len(), visible.len() * stops);
    assert!(
        body.vertices[2 * stops..4 * stops].iter().all(|v| v
            .color
            .r()
            .max(v.color.g())
            .max(v.color.b())
            <= 2),
        "quiet measured frequencies must keep their near-black fill"
    );
    assert!(
        body.vertices[2 * stops + stops - 1].pos.distance(body.vertices[2 * stops].pos)
            > profile::BODY_SLIVER_PT,
        "fixture needs a visible quiet contour"
    );
    cfg.keyline_lift = 1.0;
    let (white_meshes, white_outlines) = draw(cfg, &visible);
    assert_eq!(white_meshes, meshes, "the outline's lift changed the fill");
    let pos = |m: &egui::Mesh| m.vertices.iter().map(|v| v.pos).collect::<Vec<_>>();
    assert_eq!(pos(&white_outlines[0]), pos(&outlines[0]), "the lift moved the outline");
    cfg.keyline_lift = SpectrumConfig::default().keyline_lift;
    // The outline takes the fill's color: the palette-black quiet levels are
    // lifted to the floor, the bright peak keeps its own color, and a full
    // lift is the plain white outline.
    let fill = |i: usize| {
        let (midi, _, level) = visible[i];
        super::spectrogram::cell_color(
            cfg.spectrogram_gradient,
            spectrogram_level_db(&cfg, level, midi),
        )
    };
    let luminance = |c: egui::Color32| {
        let c = egui::Rgba::from(c);
        0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b()
    };
    let floor = profile::keyline_floor(cfg.keyline_lift);
    assert!(luminance(fill(4)) > floor, "fixture needs a peak brighter than the floor");
    assert!(luminance(fill(2)) < 0.01, "fixture needs a palette-black level");
    let tinted = solid(&draw(cfg, &visible).1[0]);
    assert_eq!(tinted.last(), Some(&fill(4)), "a bright level must wear its own color");
    assert!(
        tinted.iter().map(|&c| (luminance(c) - floor).abs()).any(|off| off < 0.01)
            && tinted.iter().all(|&c| luminance(c) > floor - 0.01),
        "a dark level must be lifted to the floor"
    );
    cfg.keyline_lift = 1.0;
    assert!(solid(&draw(cfg, &visible).1[0]).iter().all(|&c| c == egui::Color32::WHITE));
    cfg.keyline_lift = SpectrumConfig::default().keyline_lift;
    cfg.tilt = -6.0;
    assert!(loudness_db(&cfg, -120.0, 135.0) > 0.05, "fixture must lift the stored silence floor");
    let (silence, outlines) = draw(cfg, &[(135.0, 0.0, -120.0), (135.0, 1.0, -120.0)]);
    assert!(outlines.is_empty(), "digital silence must not draw an outline");
    assert!(
        silence
            .iter()
            .flat_map(|mesh| &mesh.vertices)
            .all(|v| v.color == egui::Color32::TRANSPARENT),
        "tilt gave digital silence a visible body"
    );
}

/// How much ink `mesh` lays at `at`, each triangle's vertex alpha interpolated
/// the way the GPU does at a pixel center and stacked over the ones before it.
fn ink_at(mesh: &egui::Mesh, at: egui::Pos2) -> f32 {
    let mut clear = 1.0;
    for tri in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|i| mesh.vertices[i as usize]);
        let area = (b.pos - a.pos).x * (c.pos - a.pos).y - (b.pos - a.pos).y * (c.pos - a.pos).x;
        if area == 0.0 {
            continue;
        }
        let edge =
            |p: egui::Pos2, q: egui::Pos2| ((q - p).x * (at - p).y - (q - p).y * (at - p).x) / area;
        let weights = [edge(b.pos, c.pos), edge(c.pos, a.pos), edge(a.pos, b.pos)];
        if weights.iter().all(|&w| w >= 0.0) {
            let alpha = |v: egui::epaint::Vertex| f32::from(v.color.a()) / 255.0;
            clear *= 1.0 - weights[0] * alpha(a) - weights[1] * alpha(b) - weights[2] * alpha(c);
        }
    }
    1.0 - clear
}

/// A spectrum that swings between neighbouring pixel columns has an outline
/// bending sharply at every sample, and the sample columns are all the pixel
/// centers there are. The line has to reach them on the way from a trough to a
/// tip, or only its tips land and they float free of each other.
#[test]
fn an_outline_swinging_every_column_keeps_its_ink_between_the_tips() {
    for pixel in [0.5, 1.0] {
        let (trough, tip) = (5.0, 45.0);
        let columns: Vec<_> = (0..16)
            .map(|c| egui::pos2((c as f32 + 0.5) * pixel, if c % 2 == 0 { trough } else { tip }))
            .collect();
        let mesh =
            profile::stroke_mesh(&columns, &vec![egui::Color32::WHITE; columns.len()], 1.0, pixel);
        for column in &columns[2..14] {
            let ink = ink_at(&mesh, egui::pos2(column.x, 0.5 * (trough + tip)));
            assert!(ink > 0.4, "{ink} ink on the flank at {pixel} points per pixel");
        }
    }
}

/// A spike's tip ends in a round cap about the sample, half the line's width
/// past it in every direction, rather than cut square on the level or drawn out
/// to a point.
#[test]
fn an_outline_spike_ends_round() {
    let (pixel, width) = (0.5, 1.0);
    let tip = egui::pos2(0.75, 40.0);
    let spike = [egui::pos2(0.25, 0.0), tip, egui::pos2(1.25, 0.0)];
    let mesh = profile::stroke_mesh(&spike, &[egui::Color32::WHITE; 3], width, pixel);
    assert!(ink_at(&mesh, tip + egui::vec2(0.0, 0.4 * width)) > 0.5, "the tip is cut square");
    let past = tip + egui::vec2(0.0, 0.5 * width + pixel);
    assert_eq!(ink_at(&mesh, past), 0.0, "the tip shoots off");
}

/// The line's two ends have no bend to round, whichever way the line runs: it
/// has its whole width on the first and the last sample.
#[test]
fn an_outline_starts_and_ends_at_its_full_width() {
    for direction in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        let along = egui::Vec2::from(direction).normalized();
        let (start, end) = (egui::pos2(50.0, 50.0), egui::pos2(50.0, 50.0) + 10.0 * along);
        let mesh = profile::stroke_mesh(&[start, end], &[egui::Color32::WHITE; 2], 1.0, 0.5);
        for inside in [start + 0.1 * along, end - 0.1 * along] {
            let ink = ink_at(&mesh, inside + 0.2 * along.rot90());
            assert!(ink > 0.9, "{ink} ink at the end of a line running {direction:?}");
        }
    }
}

/// The whole pane, painted in every orientation with a roll that has
/// held notes, bent notes, notes off the pitch range and notes older
/// than the window. Geometry this fiddly is easy to make degenerate
/// (zero-area quads, NaN from a zero span), and egui panics on those.
#[test]
fn the_pane_paints_in_every_orientation() {
    for rect in [WIDE, TALL] {
        for orientation in EVERY_ORIENTATION {
            for roll_fraction in [0.0, 0.55, 1.0] {
                let shapes = paint(rect, orientation, roll_fraction);
                assert!(!shapes.is_empty(), "{orientation:?} drew nothing");
            }
        }
    }
}

/// The near edge sits past the newest slab's centre by the analysis delay.
/// With no second tap to blend towards, this sliver holds the centre's value.
/// The fixture makes it several slabs wide so the split is unambiguous.
///
/// Where the slab coordinate stops, the mesh SPLITS: a quad spanning the
/// corner would interpolate it across itself, and since this is a vertex
/// attribute that rescales the whole picture, once per slab as the corner
/// crosses it. So the drawn strip is a flat leading quad (one coordinate on
/// all four corners) joined to the data quad at that same coordinate.
///
/// On the vertex builder rather than on a frame's shapes: the heatmap is a
/// paint callback now, and a callback carries no geometry a test can read off
/// the shape. What a frame would add is that the pane hands these the layout it
/// folded, which `a_second_frame_on_the_same_columns_reuses_the_run_it_sent`
/// holds from the other side.
#[test]
fn the_strip_holds_its_leading_sliver_instead_of_running_past_the_run() {
    let mut state = fresh();
    state.appearance.spectrum.orientation = SpectralOrientation::Left;
    state.appearance.spectrum.roll_seconds = 2.0; // zoomed in: the sliver is widest
    let cfg = state.appearance.spectrum;
    let axes = Axes::new(WIDE, &cfg);
    // Twenty slabs ending a slab and a half before the now-line, which is the
    // analyzer's lag: several slabs at this Span, so the sliver is real.
    let bucket = 0.016;
    let layout = crate::spectrogram::TexLayout { bucket, t_origin: 90.0, tex_span: 20.0 * bucket };
    let now = layout.t_origin + layout.tex_span + 0.171;
    let time = super::axes::TimeAxis::new(&state, 0.35, now);
    let vertices = super::spectrogram::heatmap_vertices(&axes, &time, &layout, 0.35, 1.0);

    // Two quads as a triangle list, split where the coordinate stops.
    assert_eq!(vertices.len(), 12, "not two quads");
    let mut slabs: Vec<f32> = vertices.iter().map(|v| v.slab).collect();
    slabs.sort_by(f32::total_cmp);
    let (far, hold) = (slabs[0], slabs[11]);
    assert!(far < hold, "the data quad spans no time at all");
    // The newest slab's CENTRE, which is the last point with two taps to blend.
    assert!((hold - 19.5).abs() < 1e-4, "the sliver holds {hold} slabs in, not 19.5");
    // The flat quad's six, plus the data quad's near edge.
    assert_eq!(
        slabs.iter().filter(|s| **s == hold).count(),
        9,
        "not one flat leading quad: {slabs:?}",
    );
    assert_eq!(slabs.iter().filter(|s| **s == far).count(), 3, "the data quad bends: {slabs:?}");
    // And the pitch fraction is the plain one, corner to corner: the row
    // geometry is the shader's, so nothing here may pre-apply it.
    let mut ts: Vec<f32> = vertices.iter().map(|v| v.t).collect();
    ts.sort_by(f32::total_cmp);
    assert_eq!(ts, [0.0; 6].into_iter().chain([1.0; 6]).collect::<Vec<f32>>());
}

/// Fresh columns fill the analysis delay and delivery jitter with held color;
/// a stalled stream retreats to its last measurement instead of smearing it.
#[test]
fn the_live_strip_fills_the_analysis_gap_only_while_fresh() {
    let mut state = fresh();
    state.appearance.spectrum.roll_seconds = 1.5;
    let (split, now) = (0.35, 90.0);
    let time = super::axes::TimeAxis::new(&state, split, now);
    for window in [SpectrumWindow::Fast, SpectrumWindow::Balanced, SpectrumWindow::Precise] {
        let lag = SpectrumConfig { window, ..Default::default() }.column_lag(48_000.0);
        for extra_age in [0.0, 0.1, 0.2] {
            let newest = now - lag - extra_age;
            let layout = crate::spectrogram::TexLayout {
                bucket: 0.016,
                t_origin: newest - 0.64,
                tex_span: 0.64,
            };
            let (near, far) = super::spectrogram::strip_depths(&time, split, &layout, newest, lag);
            assert!(time.depth_of(newest) > split, "fixture has no analysis gap");
            if extra_age < 0.12 {
                assert_eq!(near, split, "{window:?}: fresh strip leaves a gap");
            } else {
                assert_eq!(near, time.depth_of(newest), "stale data extends to now");
            }
            assert_eq!(far, time.depth_of(layout.t_origin));
            assert!(far > near, "fixture has no visible history");
        }
    }
}

/// The now-line is painted after the roll that arrives at it.
///
/// A sounding note's ribbon reaches the line and carries its lead THROUGH it,
/// which makes the roll the one layer that lands on the boundary rather than
/// merely arriving at it: drawn over the line it takes the line's whole width
/// away under every note that is sounding, so the divider frays exactly where
/// the picture is busiest and the boundary hardest to follow. Painted last, the
/// line stays one unbroken mark and the ribbon still passes under it.
#[test]
fn the_now_line_paints_over_the_roll_that_arrives_at_it() {
    // Both the roll and the label batch are paint callbacks (the roll's notes
    // are instanced quads, not shapes), and a callback carries no identity a
    // test can read off the shape — so the roll is pinned by switching it off
    // instead, with the same note sounding in both frames. The count of
    // callbacks BEFORE the line is what the roll has to move, and that holds
    // however many other layers become callbacks and wherever in the order
    // they land. Two weaker versions of this both pass under either
    // draw order: testing the LAST callback finds the label batch, and
    // indexing the FIRST one assumes nothing before the roll emits a callback,
    // which the spectrogram breaks — it draws through one of its own.
    let frame = |show_roll: bool| {
        let mut state = fresh();
        state.appearance.spectrum.orientation = SpectralOrientation::Left;
        state.appearance.spectrum.low_midi = 60.0;
        state.appearance.spectrum.high_midi = 72.0;
        state.appearance.spectrum.show_roll = show_roll;
        state.runtime.tracker.handle_event(NoteEvent::on(0.0, SourceId::DIRECT, 0, 69, 1.0));
        let out = painted_pane(WIDE, &mut state, 0.1);
        let callbacks: Vec<usize> = out
            .shapes
            .iter()
            .enumerate()
            .filter(|(_, s)| matches!(&s.shape, egui::Shape::Callback(_)))
            .map(|(i, _)| i)
            .collect();
        // The now-line is the one segment in the handover's color clean across
        // the pitch axis.
        let line = super::profile::handover_color(&state.appearance.spectrum);
        let now_line = out.shapes.iter().position(|s| {
            matches!(&s.shape, egui::Shape::LineSegment { stroke, .. }
                if stroke.color == line)
        });
        let now_line = now_line.expect("expected a now-line in the frame");
        (callbacks.len(), callbacks.iter().filter(|&&c| c < now_line).count())
    };

    let (hidden_total, hidden_early) = frame(false);
    let (shown_total, shown_early) = frame(true);
    assert_eq!(
        shown_total,
        hidden_total + 1,
        "showing the roll did not add its paint callback, so there is no roll here \
         to have drawn in either order",
    );
    assert_eq!(
        shown_early,
        hidden_early + 1,
        "the roll paints over the line it arrives at, biting half its width out \
         under every sounding note",
    );
}

/// A note sounding where the visible lattice has no node is flagged by a
/// band down the spectrum at its pitch — the lattice shows nothing for
/// such a note by definition, so this pane is the only place you can learn
/// one is playing. Put in the spectrum's territory rather than on the
/// note, whose color is already saying which voice it is.
#[test]
fn an_off_lattice_note_gets_a_band_down_the_spectrum() {
    let bands = |tuning_offset: f32| {
        let mut state = fresh();
        state.appearance.spectrum.orientation = SpectralOrientation::Left;
        state.appearance.spectrum.low_midi = 55.0;
        state.appearance.spectrum.high_midi = 67.0;
        // The band rides the note's envelope, and the pane below is drawn 50ms
        // in — a fraction of any real arrival. No envelope at all, so what is
        // counted is whether the flag is DRAWN rather than how far its note
        // has eased in.
        state.appearance.view.fade_time = 0.0;
        state.runtime.tracker.handle_event(NoteEvent::on(0.0, SourceId::DIRECT, 0, 60, 1.0));
        if tuning_offset != 0.0 {
            state.runtime.tracker.handle_event(NoteEvent {
                source: SourceId::DIRECT,
                time: 0.0,
                channel: 0,
                note: 60,
                kind: NoteEventKind::Tuning { semitones: tuning_offset },
            });
        }
        let out = painted_pane(WIDE, &mut state, 0.05);
        let want = theme::picture_off_scale().gamma_multiply(0.3);
        out.shapes
            .into_iter()
            .filter(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == want))
            .count()
    };
    assert_eq!(bands(0.0), 0, "a plain C has a node, so nothing to flag");
    assert_eq!(bands(0.5), 1, "half a semitone sharp has none");
}

/// The band asks for frames while its note's envelope moves, its arrival and
/// its fade after the key comes up, and holds nothing once a held note has
/// arrived: the lattice draws nothing for such a note, so nothing else would
/// draw the band in.
#[test]
fn an_off_lattice_band_asks_for_frames_while_its_envelope_moves() {
    let mut state = fresh();
    state.appearance.spectrum.orientation = SpectralOrientation::Left;
    state.appearance.spectrum.low_midi = 55.0;
    state.appearance.spectrum.high_midi = 67.0;
    state.appearance.view.fade_time = 0.5;
    let quarter = NoteEventKind::Tuning { semitones: 0.5 };
    let bent = NoteEvent { kind: quarter, ..NoteEvent::off(0.0, SourceId::DIRECT, 0, 60) };
    state.runtime.tracker.handle_event(NoteEvent::on(0.0, SourceId::DIRECT, 0, 60, 1.0));
    state.runtime.tracker.handle_event(bent);
    let asks = |state: &mut PictureState, now: f64| {
        state.surfaces.moving_this_frame = Default::default();
        let env = state.appearance.view.envelope();
        let voice = state.runtime.tracker.voices().next().expect("the fixture's note sounds");
        let want = theme::picture_off_scale().gamma_multiply(0.3 * voice.activation(now, &env));
        let out = painted_pane(WIDE, state, now);
        let banded =
            out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == want));
        (banded, state.surfaces.moving_this_frame.asks_for(crate::Reason::Envelope))
    };
    assert_eq!(asks(&mut state, 0.2), (true, true), "an arriving band asked for nothing");
    assert_eq!(asks(&mut state, 0.6), (true, false), "a band that has arrived held the loop");
    state.runtime.tracker.handle_event(NoteEvent::off(1.0, SourceId::DIRECT, 0, 60));
    assert_eq!(asks(&mut state, 1.2), (true, true), "a fading band asked for nothing");
}

/// A note the lattice is LIGHTING is never flagged as off it, however far out
/// the node sits.
///
/// The band asks what the picture shows, and the picture is the camera's
/// window rather than the naming reach. The two are sized apart and the drawn
/// one is much the wider — at 16:9, fully zoomed out, a perspective pane draws
/// 73% of its nodes outside the reach — so asking the reach put a red band
/// down the spectrum for a note lit on screen, with the roll's and spiral's
/// note names showing no node for it and naming it in equal temperament. That needs a
/// tuning where distinct positions are distinct pitches to see: the default
/// 12-TET lattice collapses, and a match turns up within six fifths whatever
/// you play.
#[test]
fn a_note_lit_on_the_lattice_is_not_flagged_off_it() {
    // The window a zoomed-out perspective pane really draws, and a node at its
    // own far edge: inside the picture, outside the reach.
    let view = harmonigraph_scene::ViewConfig::default();
    let camera = harmonigraph_scene::Camera {
        projection: harmonigraph_scene::Projection::Perspective,
        distance: harmonigraph_scene::Camera::MAX_DISTANCE,
        ..Default::default()
    };
    let window = view.scrolled(&camera, 16.0 / 9.0);
    // Whichever edge of the picture has left the reach — which one that is
    // depends on where the default camera is pointed, and the disagreement is
    // the same at any of them.
    let far = [
        harmonigraph_core::LatticePos::new(0, window.min.fives, 0),
        harmonigraph_core::LatticePos::new(0, window.max.fives, 0),
        harmonigraph_core::LatticePos::new(window.min.threes, 0, 0),
        harmonigraph_core::LatticePos::new(window.max.threes, 0, 0),
    ]
    .into_iter()
    .find(|&pos| window.contains(pos) && !view.reach().contains(pos))
    .expect("a zoomed-out perspective pane draws nothing the reach cannot name");

    let bands = |shown: Option<harmonigraph_scene::DrawnWindow>| {
        let mut state = fresh();
        state.runtime.tuning = harmonigraph_core::Tuning::just();
        state.appearance.spectrum.orientation = SpectralOrientation::Left;
        state.appearance.spectrum.low_midi = 55.0;
        state.appearance.spectrum.high_midi = 73.0;
        state.appearance.view.fade_time = 0.0;
        state.surfaces.drawn = shown;
        // Bent onto that node's own pitch exactly, which is what a retuned
        // keyboard or an MPE part does and the only way to sound one.
        let cents = state.runtime.tuning.pitch_class(far).to_cents();
        state.runtime.tracker.handle_event(NoteEvent::on(0.0, SourceId::DIRECT, 0, 60, 1.0));
        state.runtime.tracker.handle_event(NoteEvent {
            source: SourceId::DIRECT,
            time: 0.0,
            channel: 0,
            note: 60,
            kind: NoteEventKind::Tuning { semitones: cents / 100.0 },
        });
        let out = painted_pane(WIDE, &mut state, 0.05);
        let want = theme::picture_off_scale().gamma_multiply(0.3);
        out.shapes
            .into_iter()
            .filter(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == want))
            .count()
    };

    // No lattice pane has drawn, so the reach is all there is to go on — and
    // it cannot reach this node.
    assert_eq!(bands(None), 1, "with only the reach to ask, the note reads as off the lattice");
    assert_eq!(
        bands(Some(window)),
        0,
        "the lattice is lighting this note and the band says it is not there",
    );
}

/// The axis labels carry a rim, like the lattice's node names. What sits
/// behind them is a picture — a bright spectrogram slab, the spectrum's
/// own fill — so plain text has no contrast to rely on, and a label you
/// can't read doesn't say which pitch a lane is.
///
/// The rim is drawn from the glyph's own coverage now rather than by
/// stamping the text, so what this can check is that every label is
/// handed a rim color to draw it with.
#[test]
fn the_axis_labels_are_rimmed() {
    let mut state = fresh();
    state.appearance.spectrum.orientation = SpectralOrientation::Left;
    state.appearance.spectrum.roll_fraction = 0.55;
    let out = painted_pane(WIDE, &mut state, 0.05);
    // The labels leave the shape list as one paint callback; what is
    // checkable from here is that the pane emitted one at all, and the
    // glyphs' colors are checked where they are built (`crate::text`).
    assert!(
        out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Callback(_))),
        "the pane drew no label callback at all",
    );
}

/// The frequency rulings go UNDER the picture and stop where the spectrum
/// does.
///
/// Both halves are the whole case for ruling this pane at all. Over the
/// spectrum's fill they would be a mesh laid across a picture for a reading the
/// numbers already give; under it they are what the picture stands on. And run
/// the full depth they would cross the roll's ribbons and outrun the
/// spectrogram's heatmap, which only grows out from the now-line as history
/// accumulates — leaving the far part of every line sitting bare on the bed.
/// Checked in every orientation, because which screen side the spectrum is on
/// is exactly what the pane's four turns change: a ruling drawn along a
/// hardcoded screen axis is right in one of them and crosses the picture in
/// the other three.
#[test]
fn the_rulings_go_under_the_spectrum_and_stop_at_the_now_line() {
    for orientation in EVERY_ORIENTATION {
        let cfg = SpectrumConfig { orientation, ..Default::default() };
        let rect = reference_pane();
        let axes = Axes::new(rect, &cfg);
        let split = spectrum_share(&cfg);
        assert!(split > 0.0 && split < 1.0, "this needs a pane the spectrum shares");

        let (rulings, slabs) = painted_rulings(rect, cfg);
        assert!(rulings.len() > 4, "{orientation:?} ruled {} frequencies", rulings.len());
        assert!(!slabs.is_empty(), "{orientation:?}: the tone drew no spectrum to be behind");
        assert!(
            rulings.last().unwrap().index < slabs[0],
            "{orientation:?}: a ruling is painted over the spectrum's fill",
        );

        // Every ruling spans the spectrum's share end to end — depth 0 to the
        // now-line — and none of it reaches past into the heatmap's half.
        for ruling in &rulings {
            let ends: Vec<f32> = ruling.points.iter().map(|p| axes.depth_at(*p)).collect();
            for d in &ends {
                assert!(
                    (-1e-3..=split + 1e-3).contains(d),
                    "{orientation:?}: a ruling reaches depth {d}, past the now-line at {split}",
                );
            }
            assert!(
                ends.iter().any(|d| d.abs() < 1e-3)
                    && ends.iter().any(|d| (d - split).abs() < 1e-3),
                "{orientation:?}: a ruling covers {ends:?} rather than 0..{split}",
            );
        }
    }
}

/// The volume rulings cross the pitch axis end to end, at the depth the level
/// they name is drawn at — perpendicular to the frequency ladder, and under the
/// picture with it.
///
/// Checked in every orientation for the same reason the frequency ladder is:
/// which screen direction "across the pitch axis" means is exactly what the
/// pane's four turns change, and a grid drawn along a hardcoded screen axis is
/// right in one of them and lies flat along the wrong one in the other three —
/// where it would be indistinguishable from the frequency grid it is supposed
/// to cross.
#[test]
fn the_volume_rulings_cross_the_pitch_axis_under_the_spectrum() {
    for orientation in EVERY_ORIENTATION {
        let cfg = SpectrumConfig { orientation, ..pinned() };
        let rect = reference_pane();
        let axes = Axes::new(rect, &cfg);
        let split = spectrum_share(&cfg);
        let budget = plot_budget(split, axes.depth_len());

        // Thinned by the room the PANE measures, not a stand-in: this ladder
        // is the reference the painted one is compared against below, so a
        // second answer here is a reference to a different picture.
        let want = level_grid(&cfg, budget * axes.depth_len(), pane_label_room(rect, &cfg));
        assert!(want.len() >= 3, "the pinned window drew too few rulings to test a grid: {want:?}",);

        let (levels, slabs) = painted_levels(rect, cfg);
        assert_eq!(levels.len(), want.len(), "{orientation:?} ruled a different ladder");
        assert!(!slabs.is_empty(), "{orientation:?}: the tone drew no spectrum to be behind");
        assert!(
            levels.last().unwrap().index < slabs[0],
            "{orientation:?}: a level is painted over the spectrum's fill",
        );

        for (ruling, want) in levels.iter().zip(&want) {
            // Clean across the pitch axis: one end at each end of it.
            let pitch: Vec<f32> = ruling.points.iter().map(|p| axes.pitch_at(*p)).collect();
            assert!(
                pitch.iter().any(|t| t.abs() < 1e-3)
                    && pitch.iter().any(|t| (t - 1.0).abs() < 1e-3),
                "{orientation:?}: a level covers pitch {pitch:?} rather than 0..1",
            );
            // ...at ONE depth, and the depth the curve reaching that level is
            // drawn at. Joined, the spectrum is mirrored so its ceiling sits at
            // the outer edge and its floor on the now-line.
            let depth: Vec<f32> = ruling.points.iter().map(|p| axes.depth_at(*p)).collect();
            assert!(
                (depth[0] - depth[1]).abs() < 1e-3,
                "{orientation:?}: a level runs from depth {} to {}",
                depth[0],
                depth[1],
            );
            let drawn = split - want.level * budget;
            assert!(
                (depth[0] - drawn).abs() < 1e-3,
                "{orientation:?}: {} dB was ruled at depth {} rather than {drawn}",
                want.db,
                depth[0],
            );
            assert!(
                (-1e-3..=split + 1e-3).contains(&depth[0]),
                "{orientation:?}: a level reaches depth {}, past the now-line at {split}",
                depth[0],
            );
        }
    }
}

/// A numbered level is inked stronger than the steps between, and the ruling
/// nearest the FLOOR is always one of them.
///
/// Both halves are about the same ambiguity. A level number is set beside its
/// line rather than across it, so on a ladder of identical lines it has to be
/// attributed by counting — the ink is what settles which line was named. And
/// the bottom of the scale is the one level nothing else on the pane states,
/// since the floor is not ruled; read through the ink, this is what says the
/// pane never leaves it unnamed.
///
/// Checked in every orientation because which end of the depth axis the floor
/// is on flips with the layout — the spectrum mirrors to meet the now-line —
/// so a rule written against a screen side would name the ceiling in half of
/// them.
#[test]
fn the_lowest_level_is_inked_as_a_numbered_one() {
    for orientation in EVERY_ORIENTATION {
        let cfg = SpectrumConfig { orientation, ..Default::default() };
        let rect = reference_pane();
        let axes = Axes::new(rect, &cfg);
        let split = spectrum_share(&cfg);

        let (levels, _) = painted_levels(rect, cfg);
        assert!(!levels.is_empty(), "{orientation:?} ruled no levels at all");
        assert!(
            levels.iter().any(|ruling| ruling.strong),
            "{orientation:?}: no level was inked as a numbered one",
        );

        // The floor is where the curve stands — depth `split` mirrored, or 0
        // standing alone — so the lowest level is the ruling furthest from the
        // end its peaks reach.
        let joined = split < 1.0;
        let floor_end = if joined { split } else { 0.0 };
        let lowest = levels
            .iter()
            .min_by(|a, b| {
                let depth = |r: &PaintedRuling| (axes.depth_at(r.points[0]) - floor_end).abs();
                depth(a).total_cmp(&depth(b))
            })
            .unwrap();
        assert!(
            lowest.strong,
            "{orientation:?}: the ruling nearest the floor was inked as an unnumbered step",
        );
    }
}

/// Every level number sits on the side of its ruling that the analyzer is on —
/// left of the line where the analyzer runs down the left of the pane, right
/// where it runs down the right, above where it lies along the top.
///
/// One rule covers all four because the spectrum MIRRORS to meet the now-line:
/// the end its peaks reach is the outer edge in every layout, so "the side the
/// analyzer is on" and "the side its peaks reach" are the same side, and only
/// the second is expressible without naming a screen edge. Checked against the
/// pane's own geometry rather than against a hardcoded direction, which is the
/// only way the claim means anything in four orientations.
#[test]
fn every_level_number_sits_on_the_side_its_peaks_reach() {
    for orientation in EVERY_ORIENTATION {
        let cfg = SpectrumConfig { orientation, ..Default::default() };
        let axes = Axes::new(reference_pane(), &cfg);
        for split in [spectrum_share(&cfg), 1.0] {
            let joined = split < 1.0;
            let budget = plot_budget(split, axes.depth_len());
            let sd = |d: f32| if joined { split - d } else { d };

            // Where the analyzer is, in the pane's own terms: from the level its
            // curve stands on to the level its peaks reach.
            let outward = axes.at(1.0, sd(budget)) - axes.at(1.0, sd(0.0));
            let grows = axes.dir_depth() * level_label_into(joined);
            assert!(
                grows.dot(outward) > 0.0,
                "{orientation:?} joined={joined}: the number grows {grows:?}, \
                 where the analyzer runs {outward:?}",
            );
            // ...and beside the line, not across it.
            assert!(grows.length() > 0.0, "{orientation:?}: the number straddles its ruling");
        }
    }
}

/// A number with no room on that side is not written, rather than set on the
/// other one — the side is what makes a column of them readable at a glance.
///
/// The ceiling is the end that can run out, being wherever the Level range bar was
/// dragged rather than a rung, so a ruling can sit hard against it. The lowest
/// rung is exempt: the bottom of the scale is stated whatever it costs.
#[test]
fn a_level_number_with_no_room_is_not_written() {
    // A ceiling dragged to half a dB above a rung, so the topmost ruling sits
    // hard against it with too little room left for a number — reachable
    // wherever the Level range bar lands.
    let cfg = level_cfg(-60.0, -29.5);
    let grid = level_grid(&cfg, 400.0, 60.0);
    let ruled: Vec<f32> = grid.iter().map(|r| r.db).collect();
    assert_eq!(ruled, vec![-60.0, -50.0, -40.0, -30.0], "the ladder is not the one this tests");
    assert_eq!(
        numbered_db(&cfg, 400.0, 60.0),
        vec![-60.0, -50.0, -40.0],
        "a number was written into the {} points left above the topmost ruling",
        (1.0 - grid.last().unwrap().level) * 400.0,
    );

    // The floor keeps its number however tight the axis: it is the ruling
    // furthest from the ceiling, so it never wants for room in the first place.
    assert!(grid[0].numbered, "the bottom of the scale went unnamed");
    let squeezed = level_grid(&cfg, 100.0, 100.0);
    assert_eq!(squeezed.len(), 2, "this wants an axis tight enough to thin hard");
    assert!(squeezed[0].numbered, "...and unnamed on an axis with room for one number");
    assert!(!squeezed[1].numbered);
}

/// `level_label_room` measures a label along whichever screen axis depth
/// actually runs on: width for a horizontal depth axis, height for a
/// vertical one.
///
/// Isolated from the pane it feeds, because every other level-axis test
/// builds its `want` off a hand-picked `label_room` and never calls this
/// function at all — a swap between the two projections still draws some
/// ladder, just not the one the type actually needs room for, so nothing
/// else here would catch it.
#[test]
fn level_label_room_answers_to_the_axis_the_depth_runs_on() {
    let ctx = egui::Context::default();
    let font = crate::theme::picture_font(MARKING_PT);
    let _ = crate::tests::probe::run(&ctx, egui::RawInput::default(), |ui| {
        let painter = ui.painter();
        let galley =
            painter.layout_no_wrap("-100".to_owned(), font.clone(), egui::Color32::PLACEHOLDER);
        let horizontal = axes(reference_pane(), SpectralOrientation::Left);
        let vertical = axes(reference_pane(), SpectralOrientation::Top);
        assert!(
            (horizontal.dir_depth().x.abs() - 1.0).abs() < 1e-4,
            "Left's depth axis is not horizontal in this test's own terms",
        );
        assert!(
            (vertical.dir_depth().y.abs() - 1.0).abs() < 1e-4,
            "Top's depth axis is not vertical in this test's own terms",
        );
        let room_h = level_label_room(painter, &horizontal, &font);
        let room_v = level_label_room(painter, &vertical, &font);
        assert!(
            (room_h - (galley.size().x + LABEL_GAP_PT * 2.0)).abs() < 1e-3,
            "a horizontal depth axis measured {room_h}, not the label's width",
        );
        assert!(
            (room_v - (galley.size().y + LABEL_GAP_PT * 2.0)).abs() < 1e-3,
            "a vertical depth axis measured {room_v}, not the label's height",
        );
        assert!(
            room_h != room_v,
            "width {} and height {} came out equal, which cannot tell a swap apart",
            galley.size().x,
            galley.size().y,
        );
    });
}

/// The stronger ink goes on the decade boundaries and nowhere else.
///
/// Pinned as a MAPPING — which pitches got which weight — rather than as two
/// counts. Two weights and the right totals is what swapping the arms also
/// produces, and the picture it makes is the ladder highlighted everywhere
/// except where the step size actually changes.
#[test]
fn only_the_decade_boundaries_take_the_stronger_ink() {
    for orientation in EVERY_ORIENTATION {
        let cfg = SpectrumConfig { orientation, ..Default::default() };
        let rect = reference_pane();
        let axes = Axes::new(rect, &cfg);
        let scale = PitchScale {
            min_midi: cfg.low_midi,
            max_midi: cfg.high_midi,
            span: cfg.high_midi - cfg.low_midi,
        };
        let grid = frequency_grid(&scale, axes.pitch_len());
        let want: Vec<f32> = grid.iter().filter(|r| r.decade).map(|r| r.t).collect();
        assert_eq!(want.len(), 3, "the default range holds 100 Hz, 1 kHz and 10 kHz");

        // Back from the painted segment to the pitch it was drawn at, so this
        // reads the placement rather than re-deriving it.
        let (rulings, _) = painted_rulings(rect, cfg);
        assert_eq!(rulings.len(), grid.len(), "{orientation:?} drew a different ladder");
        let strong: Vec<f32> = rulings
            .iter()
            .filter(|ruling| ruling.strong)
            .map(|ruling| axes.pitch_at(ruling.points[0]))
            .collect();
        let inked = strong.len();
        assert_eq!(inked, want.len(), "{orientation:?} inked {inked} lines strongly");
        for (got, want) in strong.iter().zip(&want) {
            assert!(
                (got - want).abs() < 1e-4,
                "{orientation:?}: the stronger ink landed at pitch {got}, not {want}",
            );
        }
    }
}

/// Whether a stroke color is one of the two a ruling — of either grid — is
/// drawn in.
fn is_ruling(color: egui::Color32) -> bool {
    [1.0, 0.4].into_iter().any(|fade| {
        color == theme::picture_ruling().gamma_multiply(RULING_FADE.0 * fade)
            || color == theme::picture_ruling().gamma_multiply(RULING_FADE.1 * fade)
    })
}

/// Whether a painted segment is a FREQUENCY ruling rather than a level one.
///
/// Read off the geometry, because the two grids share an ink by design (see
/// [`RULING_FADE`]) and a color test cannot separate them: a frequency ruling
/// stands at one pitch and runs down the depth axis, a level ruling crosses the
/// pitch axis at one depth.
fn rules_a_frequency(axes: &Axes, points: [egui::Pos2; 2]) -> bool {
    (axes.pitch_at(points[0]) - axes.pitch_at(points[1])).abs() < 1e-3
}

/// One frequency ruling as it came off the painter: where in the shape list
/// it landed, the two screen points it was drawn between, and whether it took
/// the stronger of the two inks.
struct PaintedRuling {
    index: usize,
    points: [egui::Pos2; 2],
    strong: bool,
}

/// One frame of the pane with a tone in it, split into the frequency rulings
/// and the shape indices of the spectrum's own slabs.
fn painted_rulings(rect: egui::Rect, cfg: SpectrumConfig) -> (Vec<PaintedRuling>, Vec<usize>) {
    let strong = theme::picture_ruling().gamma_multiply(RULING_FADE.0 * 0.4);
    let axes = Axes::new(rect, &cfg);
    let (mut rulings, mut slabs) = (Vec::new(), Vec::new());
    for (i, shape) in paint_tone(rect, cfg).into_iter().enumerate() {
        if matches!(&shape, egui::Shape::Mesh(mesh) if mesh.vertices.iter().any(|v| v.color.a() == BODY_ALPHA))
        {
            slabs.push(i);
        }
        let egui::Shape::LineSegment { points, stroke } = shape else { continue };
        if is_ruling(stroke.color) && rules_a_frequency(&axes, points) {
            rulings.push(PaintedRuling { index: i, points, strong: stroke.color == strong });
        }
    }
    (rulings, slabs)
}

/// The same frame's LEVEL rulings, in paint order. `strong` is the ink a
/// NUMBERED level takes — the only thing in the shape list that says which
/// rulings the pane wrote a number beside, since the numbers themselves leave
/// it as one opaque text callback.
fn painted_levels(rect: egui::Rect, cfg: SpectrumConfig) -> (Vec<PaintedRuling>, Vec<usize>) {
    let strong = theme::picture_ruling().gamma_multiply(RULING_FADE.0 * 0.4);
    let axes = Axes::new(rect, &cfg);
    let (mut levels, mut slabs) = (Vec::new(), Vec::new());
    for (i, shape) in paint_tone(rect, cfg).into_iter().enumerate() {
        if matches!(&shape, egui::Shape::Mesh(mesh) if mesh.vertices.iter().any(|v| v.color.a() == BODY_ALPHA))
        {
            slabs.push(i);
        }
        let egui::Shape::LineSegment { points, stroke } = shape else { continue };
        if is_ruling(stroke.color) && !rules_a_frequency(&axes, points) {
            levels.push(PaintedRuling { index: i, points, strong: stroke.color == strong });
        }
    }
    (levels, slabs)
}

/// The readout names its own unit, and switches to kHz where an analyzer
/// axis does.
#[test]
fn the_hz_readout_carries_its_unit() {
    assert_eq!(hz_readout(69.0), "440 Hz", "A440, the one value worth checking by hand");
    assert_eq!(hz_readout(harmonigraph_core::spectrum::SPECTRUM_MIN_MIDI), "20 Hz");
    assert_eq!(hz_readout(harmonigraph_core::spectrum::SPECTRUM_MAX_MIDI), "20.0 kHz");
    // The switch is at 1000 Hz exactly, not somewhere near it.
    let khz = harmonigraph_core::spectrum::hz_to_midi(1000.0);
    assert_eq!(hz_readout(khz), "1.0 kHz");
    assert!(hz_readout(khz - 0.1).ends_with(" Hz"));
}

/// The settings pane, whose pitch-range bar derives rects from a PAIR of
/// values — the shape of thing that folds to zero area and panics egui.
/// Painted at both the widest and the narrowest range it allows.
#[test]
fn the_settings_pane_paints_at_either_extreme_of_the_pitch_range() {
    let axis = (
        harmonigraph_core::spectrum::SPECTRUM_MIN_MIDI,
        harmonigraph_core::spectrum::SPECTRUM_MAX_MIDI,
    );
    for (low, high) in [axis, (40.5, 40.5 + crate::PITCH_RANGE_MIN_SPAN)] {
        let mut state = fresh();
        state.appearance.spectrum.low_midi = low;
        state.appearance.spectrum.high_midi = high;
        // A settings column rather than a picture: narrow and tall, and the
        // pane takes the whole of it.
        let column = egui::vec2(320.0, 700.0);
        let output =
            painted_full(column, |ui| view_section(ui, &mut state, &mut Default::default()));
        assert!(!output.shapes.is_empty(), "{low}..{high} drew nothing");
    }
}

/// A state blob carrying a collapsed or inverted pitch range must not
/// take the editor down with it.
#[test]
fn a_degenerate_pitch_range_still_paints() {
    for (low, high) in [(60.0, 60.0), (90.0, 30.0)] {
        let mut state = fresh();
        state.appearance.spectrum.low_midi = low;
        state.appearance.spectrum.high_midi = high;
        let output = painted_pane(WIDE, &mut state, 100.0);
        assert!(!output.shapes.is_empty(), "{low}..{high} drew nothing");
    }
}

/// Run one frame of the Spectral pane into `rect` and count the shapes
/// it emitted.
fn paint(
    rect: egui::Rect,
    orientation: SpectralOrientation,
    roll_fraction: f32,
) -> Vec<egui::Shape> {
    let mut state = fresh();
    state.appearance.spectrum.orientation = orientation;
    state.appearance.spectrum.roll_fraction = roll_fraction;
    state.appearance.spectrum.roll_seconds = 10.0;
    state.appearance.view.note_bloom = 1.2; // exercise the ribbon bloom passes

    // Exercise the spectrogram's mesh path in every orientation too, with
    // energy at both axis extremes (where cell clamping is most likely to
    // fold a quad to zero area — which egui panics on).
    state.appearance.spectrum.show_spectrogram = true;
    let mut spectrum_bins = [0.0f32; harmonigraph_core::spectrum::SPECTRUM_BINS];
    spectrum_bins[0] = 1.0;
    spectrum_bins[harmonigraph_core::spectrum::SPECTRUM_BINS / 2] = 0.5;
    spectrum_bins[harmonigraph_core::spectrum::SPECTRUM_BINS - 1] = 0.3;
    for i in 0..80 {
        state.runtime.spectrum.push_history(90.0 + f64::from(i) * 0.125, &spectrum_bins);
    }

    let on = |time, note| NoteEvent::on(time, SourceId::DIRECT, 0, note, 0.7);
    let off = |time, note| NoteEvent::off(time, SourceId::DIRECT, 0, note);
    // Long past the window; inside it; bent across it; off the top of
    // the pitch range; and one still held at `now`.
    state.runtime.tracker.handle_event(on(0.0, 60));
    state.runtime.tracker.handle_event(off(1.0, 60));
    state.runtime.tracker.handle_event(on(95.0, 62));
    state.runtime.tracker.handle_event(off(96.0, 62));
    state.runtime.tracker.handle_event(on(96.0, 64));
    state.runtime.tracker.handle_event(NoteEvent {
        source: SourceId::DIRECT,
        time: 97.0,
        channel: 0,
        note: 64,
        kind: NoteEventKind::Tuning { semitones: 7.5 },
    });
    state.runtime.tracker.handle_event(off(99.0, 64));
    state.runtime.tracker.handle_event(on(97.0, 127));
    state.runtime.tracker.handle_event(on(99.0, 67));
    let now = 100.0;
    state.runtime.tracker.prune(now, &harmonigraph_core::Envelope::default());

    let output = painted_pane(rect, &mut state, now);
    output.shapes.into_iter().map(|s| s.shape).collect()
}

/// The roll's ink stops where the LEAD says it does, and nowhere further:
/// everything it draws is clipped to its own share of the pane grown by exactly
/// that reach, so how far the roll paints on the spectrum is one setting's
/// decision rather than a side effect of some other one.
///
/// The outline stands off EVERY side of a note, and a note sounding now has
/// its leading end ON the line — so without the clip the roll paints its edge,
/// and the halo the bloom lays over it, across the line and onto the curve, by
/// however wide the outline happens to be set. The spectrum is the one
/// neighbour the roll shares an edge with, and what it may spend on it is a few
/// points of ribbon fading out (see [`roll::lead`]) and not an outline's worth
/// of black around every held note.
///
/// Checked in depth fractions rather than screen coordinates, and in every
/// orientation, because which screen side the spectrum is on is exactly what
/// the pane's four turns change.
///
/// Driven straight at [`roll::draw_rolls`] rather than through the whole pane,
/// so the one callback in the output is the roll's — the markings draw one of
/// their own (`crate::text`), and theirs is allowed everywhere.
#[test]
fn the_rolls_ink_stops_at_the_now_line() {
    // The two ends of the Lead bar's travel: no lead at all, where the roll's
    // ink stops dead on the line, and the widest one there is. Nothing between
    // them is a third case — the boundary is `split` less the lead, and both
    // of these read it off the same arithmetic.
    for lead in [0.0, crate::ROLL_LEAD_MAX] {
        for orientation in [
            SpectralOrientation::Left,
            SpectralOrientation::Right,
            SpectralOrientation::Top,
            SpectralOrientation::Bottom,
        ] {
            let mut state = fresh();
            state.appearance.spectrum.orientation = orientation;
            state.appearance.spectrum.roll_fraction = 0.55;
            // The longest surround there is, so the reach that would cross the
            // line is as big as the setting allows, and a bloom over it.
            state.appearance.spectrum.note_cut_reach =
                *harmonigraph_render::SURROUND_REACH_RANGE.end();
            state.appearance.spectrum.roll_lead = lead;
            state.appearance.spectrum.roll_lead_fade = lead;
            state.appearance.view.note_bloom = 1.2;
            // Held at `now`, so its leading end sits exactly on the line.
            state.runtime.tracker.handle_event(NoteEvent::on(99.0, SourceId::DIRECT, 0, 60, 0.8));

            let a = axes(WIDE, orientation);
            let split = spectrum_share(&state.appearance.spectrum);
            // Where the roll's ink may reach, as a depth: the now-line, less
            // whatever the lead is allowed to carry past it — which is the set
            // share of the spectrum's own share, and so a share of `split`.
            let near = split - lead * split;
            let scale = PitchScale { min_midi: 48.0, max_midi: 84.0, span: 36.0 };
            super::roll::take_roll_draw_probe();
            let output = painted_into(SCREEN, WIDE, |ui| {
                let _ = roll::draw_live_roll(
                    ui.painter(),
                    &a,
                    &scale,
                    &roll::Width::of(&state, &a, &scale, 1.0),
                    &state,
                    roll::RollDrawOptions { split, now: 100.0, surface: 0, point_scale: 1.0 },
                );
            });

            let rolls: Vec<&egui::epaint::ClippedShape> = output
                .shapes
                .iter()
                .filter(|s| matches!(s.shape, egui::Shape::Callback(_)))
                .collect();
            assert_eq!(rolls.len(), 1, "expected one roll callback, got {}", rolls.len());
            let roll = rolls[0];
            let egui::Shape::Callback(cb) = &roll.shape else { unreachable!() };

            // Both the callback's own rect — which is what the bloom chain
            // covers — and the clip that actually cuts the ink.
            for (what, rect) in [("the callback rect", cb.rect), ("the clip", roll.clip_rect)] {
                let corners =
                    [rect.left_top(), rect.right_top(), rect.left_bottom(), rect.right_bottom()];
                for corner in corners {
                    let d = a.depth_at(corner);
                    assert!(
                        d >= near - 1e-3,
                        "{what} reaches depth {d} in {orientation:?}, past the lead's own \
                         edge at {near} (the now-line is {split})",
                    );
                }
            }
            // And it is not clipped to nothing either — the roll still gets its
            // whole share of the axis, or this passes by drawing no roll at all.
            let far = a
                .depth_at(roll.clip_rect.left_top())
                .max(a.depth_at(roll.clip_rect.right_bottom()));
            assert!(
                roll.clip_rect.area() > 0.0 && far > 1.0 - 1e-3,
                "the roll was clipped short of its own far edge in {orientation:?}",
            );

            // The other axis, which the depth checks above say nothing about: a
            // region that kept every one of them and covered half the pitch
            // range would throw away half the notes at every orientation.
            //
            // By AREA, which is the one statement here that goes through
            // neither `at` nor its inverse: `pitch_len` and `depth_len` are the
            // pane rect's own two sides, so a region the whole pitch axis wide
            // and the roll's share of depth long has exactly this area
            // whichever way the pane is turned — and a mapping that lost an
            // axis cannot produce it.
            for (what, rect) in [("the callback rect", cb.rect), ("the clip", roll.clip_rect)] {
                let want = a.pitch_len() * a.depth_len() * (1.0 - near);
                assert!(
                    (rect.area() - want).abs() < 1.0,
                    "{what} covers {} of the pane in {orientation:?}, against {want}",
                    rect.area(),
                );
            }
            // And the ends of the pitch axis are inside it, so the area above
            // is the roll's own share of the pane rather than the same area
            // somewhere else on it.
            for p in [0.0, 1.0] {
                let corner = a.at(p, (split + 1.0) * 0.5);
                assert!(
                    cb.rect.expand(1e-3).contains(corner),
                    "pitch {p} sits outside the roll's region in {orientation:?}",
                );
            }
            // Inside that region, the history stops AT the line and the tongue
            // stands between it and the lead's edge, so no cap or outline the
            // history wears at its near end, held or released, reaches past it.
            let clip = super::roll::take_roll_draw_probe().expect("the roll drew").clip;
            let depths = |r: egui::Rect| {
                let (from, to) = (a.depth_at(r.min), a.depth_at(r.max));
                (from.min(to), from.max(to))
            };
            for (what, rect, want) in
                [("history", clip.head, (split, 1.0)), ("tongue", clip.tail, (near, split))]
            {
                let got = depths(rect);
                assert!(
                    (got.0 - want.0).abs() < 1e-3 && (got.1 - want.1).abs() < 1e-3,
                    "the {what} is clipped to depths {got:?} in {orientation:?}, not {want:?}",
                );
            }
        }
    }
}

/// Pins what [`Axes`] derives for each [`SpectralOrientation`] against the
/// four direction pairs the roll shader is drawn with, the same way
/// [`the_names_filter_follows_the_axis_time_runs_along`] binds the text
/// filter's axis to it. An orientation whose roll drew turned or mirrored
/// against its own spectrum and spectrogram would otherwise ship exactly as
/// green as one that agreed with them.
///
/// The four pairs are typed out here rather than imported: harmonigraph-render
/// spells the same table as `TOP`/`BOTTOM`/`LEFT`/`RIGHT` in its own `roll.rs`,
/// but those are `#[cfg(test)]` constants and no `#[cfg(test)]` item is
/// reachable from another crate. So this is a hand copy, and what it holds is
/// THIS side — that `Axes` keeps deriving the directions the shader is known
/// to want. A change to the render side's own convention would not fail here;
/// render's orientation tests are what cover that half.
#[test]
fn roll_axes_match_what_axes_derives_for_the_same_orientation() {
    use harmonigraph_render::RollAxes;
    let cases = [
        (SpectralOrientation::Top, RollAxes { pitch_dir: [1.0, 0.0], depth_dir: [0.0, 1.0] }),
        (SpectralOrientation::Bottom, RollAxes { pitch_dir: [1.0, 0.0], depth_dir: [0.0, -1.0] }),
        (SpectralOrientation::Left, RollAxes { pitch_dir: [0.0, -1.0], depth_dir: [1.0, 0.0] }),
        (SpectralOrientation::Right, RollAxes { pitch_dir: [0.0, -1.0], depth_dir: [-1.0, 0.0] }),
    ];
    for (orientation, roll) in cases {
        let a = axes(WIDE, orientation);
        assert_eq!(
            [a.dir_pitch().x, a.dir_pitch().y],
            roll.pitch_dir,
            "{orientation:?}: Axes::dir_pitch disagrees with roll.rs's RollAxes::pitch_dir",
        );
        assert_eq!(
            [a.dir_depth().x, a.dir_depth().y],
            roll.depth_dir,
            "{orientation:?}: Axes::dir_depth disagrees with roll.rs's RollAxes::depth_dir",
        );
    }
}

/// A divider dragged shut STAYS shut when the pane is resized. Shutting the
/// far region is a state to sit in — the pane keeps the handle grabbable at the
/// edge precisely so it is not one-way — and a hold that kept the spectrum's
/// points against it would re-open a region that was closed on purpose, on
/// nothing but a window drag.
///
/// The other end is not symmetric and needs no guard: a spectrum dragged shut
/// has no length to keep, so every size draws it shut.
#[test]
fn a_divider_dragged_shut_stays_shut_through_a_resize() {
    for (shut, name) in [(0.0, "the far region"), (1.0, "the spectrum")] {
        let mut state = fresh();
        state.appearance.spectrum.roll_fraction = shut;
        let split_at = |state: &mut PictureState, depth| {
            hold_spectrum(state, pane_of(SpectralOrientation::Left, depth));
            spectrum_split(state, DOCKED)
        };
        let before = split_at(&mut state, 275.0);
        for depth in [385.0, 1000.0, 120.0] {
            let after = split_at(&mut state, depth);
            assert_eq!(after, before, "{name} shut re-opened at {depth} points");
        }
    }
}

/// Turning the pane over re-dials rather than spending a length measured down
/// the pane on the way across it.
///
/// The Now-line control says which side the spectrum sits on and nothing about
/// how much of the pane it gets, so a flip that also resized the spectrum would
/// be a second setting hidden in the first — and on the analyzer's own column,
/// 207 points across against 676 down, "the same points" on the other axis is
/// the spectrum going from just under half the pane to an eighth of it.
#[test]
fn turning_the_pane_over_re_dials_rather_than_carrying_points_across() {
    // The default dock's analyzer column, 207 across by 676 down.
    let column = egui::vec2(207.0, 676.0);
    let mut state = fresh();
    state.appearance.spectrum.orientation = SpectralOrientation::Left;
    hold_spectrum(&mut state, column);
    let dialled = spectrum_share(&state.appearance.spectrum);
    for orientation in EVERY_ORIENTATION {
        state.appearance.spectrum.orientation = orientation;
        hold_spectrum(&mut state, column);
        let split = spectrum_split(&state, DOCKED);
        // Near rather than equal: a pane held at the size it was dialled on
        // still runs the dialled share through points and back, which is a
        // last-bit round trip. It is the same value every frame — nothing
        // accumulates — and a whole ulp here is a thousandth of a point of
        // divider on the widest pane the analyzer draws on.
        assert!(
            (split - dialled).abs() < 1e-4,
            "{orientation:?}: turning the pane over moved the split to {split}, not {dialled}",
        );
    }
}

/// The hold never writes the DIAL — which is the field a take carries into a
/// render (`save_persist`) and the Video tab's preview composes from.
///
/// So the editor window's size cannot reach a video. Written through, dragging
/// the plugin wider would restyle every render made afterwards, with the
/// preview shifting under the composition it is there to settle; the analyzer's
/// own pane holds its picture, and the export keeps the one that was dialled.
#[test]
fn resizing_the_editors_pane_leaves_the_exported_split_alone() {
    for orientation in EVERY_ORIENTATION {
        let mut state = dialled_at(orientation, 207.0);
        let dialled = state.appearance.spectrum.roll_fraction;
        // Enlarged, squeezed, and squeezed past what the hold can keep.
        for depth in [373.0, 800.0, 150.0, 40.0] {
            hold_spectrum(&mut state, pane_of(orientation, depth));
            assert_eq!(
                state.appearance.spectrum.roll_fraction, dialled,
                "{orientation:?}: a {depth}-point editor pane moved the exported split",
            );
        }
        // And the preview draws that dial, not the docked pane's hold: slot 1
        // is the Video tab's copy, whose size is its own layout's business.
        let preview = spectrum_split(&state, 1);
        assert_eq!(
            preview,
            spectrum_share(&state.appearance.spectrum),
            "{orientation:?}: the Video preview followed the editor's hold",
        );
    }
}

/// The heatmap and the spectrum curve size themselves from ONE reading of the
/// display's density, and that reading is raw.
///
/// Pinned textually because neither call site can see the other, and every
/// pane at 1x or above draws identically either way: the count each derives
/// declares a footprint — the heatmap's rows become the shader's `0.5 / rows`,
/// the curve's columns become `footprint_mean_db`'s span — and a floor claims
/// more pixels than the device has, so each sample integrates a fraction of
/// the buckets it covers. Only a render BELOW 1x separates them, which
/// `--scale` reaches with no clamp.
#[test]
fn both_spectral_pictures_size_themselves_from_one_raw_reading_of_the_density() {
    let heatmap = include_str!("spectrogram.rs");
    let curve = include_str!("mod.rs");

    // A shallow parse fails by finding nothing, which would pass the floor
    // assertions below, so each file shows it found its own read first.
    assert!(
        heatmap.contains("ppp: crate::spectrogram::pane_ppp(painter.ctx())"),
        "the heatmap does not size its rows through `pane_ppp`, so this test \
         is measuring nothing",
    );
    assert!(
        curve.contains("let ppp = crate::spectrogram::pane_ppp(painter.ctx())"),
        "the curve does not size its columns through `pane_ppp`, so this test \
         is measuring nothing",
    );

    // Text sizing reads the density in the same file and is right to: a glyph
    // is snapped onto whole pixels, where a floor costs nothing. A picture's
    // footprint is the case that cannot carry one.
    for (name, code) in [("the heatmap", heatmap), ("the curve", curve)] {
        assert!(
            !code.contains("pixels_per_point().max("),
            "{name} floors the density it sizes a footprint from: the two \
             pictures then read different runs of buckets below 1x, and a \
             ridge sits at a different height from the curve drawn over it",
        );
    }
}

#[test]
fn the_live_time_axis_keeps_a_nonzero_geometry_window() {
    let mut state = crate::tests::probe::fresh_picture();
    for seconds in [0.0, 0.02, 0.05, 0.1] {
        state.appearance.spectrum.roll_seconds = seconds;
        let time = TimeAxis::new(&state, 0.4, 5.0);
        assert_eq!(time.window(), f64::from(seconds).max(0.05));
        for t in [time.oldest(), 4.975, 5.0] {
            let depth = time.depth_of_unclamped(t);
            assert!(depth.is_finite());
            assert!((time.time_at(depth) - t).abs() < 1e-6);
        }
    }
}

/// A skin colors the chrome and nothing in the picture: the pane paints the
/// same shapes, rulings included, whichever skin is in force. Text arrives as
/// paint callbacks, compared by identity rather than content, so those are
/// left out. The fixture sounds no note, so the off-scale band is not reached
/// here; `an_off_lattice_note_gets_a_band_down_the_spectrum` pins its color to
/// the fixed `picture_off_scale` instead.
#[test]
fn the_picture_paints_the_same_in_every_skin() {
    use harmonigraph_scene::skin::{set_active_skin, SkinDials, LIGHTNESS_RANGE};
    let paint = |dials| {
        set_active_skin(dials);
        let shapes = paint_tone(reference_pane(), SpectrumConfig::default());
        shapes.into_iter().filter(|s| !matches!(s, egui::Shape::Callback(_))).collect::<Vec<_>>()
    };
    let default = paint(SkinDials::default());
    assert!(
        default.iter().any(
            |s| matches!(s, egui::Shape::LineSegment { stroke, .. } if is_ruling(stroke.color))
        ),
        "the fixture has to reach the rulings for this to say anything",
    );
    let other = SkinDials {
        lightness: *LIGHTNESS_RANGE.start(),
        tint_hue: 60.0,
        tint: 1.0,
        accent_hue: 20.0,
        accent_saturation: 1.0,
    };
    assert!(paint(other) == default, "{other:?} changed the picture");
    set_active_skin(SkinDials::default());
}

/// The bed under the spectrogram region is the heatmap's own silence colour,
/// so on a gradient whose floor is lifted the depths no column covers yet read
/// as the same silence as the ones it does, rather than as black beside it.
#[test]
fn the_spectrogram_bed_is_the_gradients_floor() {
    let mut state = fresh();
    state.appearance.spectrum.spectrogram_gradient.lightness = 60.0;
    state.appearance.spectrum.spectrogram_gradient.lightness_ramp = 60.0;
    let floor = crate::spectrogram::silence_color(state.appearance.spectrum.spectrogram_gradient);
    assert_ne!(floor, egui::Color32::BLACK, "the fixture's floor is not lifted");
    let out = painted_pane(WIDE, &mut state, 0.05);
    let beds = out
        .shapes
        .iter()
        .filter(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == floor))
        .count();
    assert_eq!(beds, 1, "no bed in the gradient's floor");
}

/// The handover wears the spectrum outline's color at silence, so a silent
/// stretch of the curve runs into it as one line — but stays visible at an
/// Intensity that leaves that outline black on the black ground.
#[test]
fn the_handover_wears_the_silent_outline_and_never_vanishes() {
    let mut cfg = SpectrumConfig::default();
    let silent = |cfg: &SpectrumConfig| {
        let floor = super::spectrogram::cell_color(cfg.spectrogram_gradient, 0.0);
        profile::keyline_color(floor, profile::keyline_floor(cfg.keyline_lift))
    };
    assert_eq!(profile::handover_color(&cfg), silent(&cfg));
    cfg.keyline_lift = 0.0;
    assert_eq!(silent(&cfg), egui::Color32::BLACK, "fixture needs a black silent outline");
    let line = profile::handover_color(&cfg);
    assert!(
        line.r().max(line.g()).max(line.b()) >= 32,
        "the handover vanished into the black ground: {line:?}"
    );
}

/// A picture whose plugin holds 40 s of warm tape from the song's start, in
/// Tape mode, on [`pinned`]'s analyzer.
fn on_tape() -> PictureState {
    let mut state = fresh();
    state.appearance.spectrum = pinned();
    let span = crate::tape::TapeSpan {
        start: 0.0,
        end: 40.0,
        warm: true,
        recorded: std::time::Instant::now(),
    };
    state.runtime.tape = crate::tape::TapeView {
        present: true,
        enabled: true,
        showing: true,
        spans: vec![span],
        ..Default::default()
    };
    state
}

/// One frame of each event list through the pane in [`WIDE`].
fn tape_frames(
    state: &mut PictureState,
    navigation: Navigation,
    frames: Vec<Vec<egui::Event>>,
) -> egui::Context {
    let ctx = themed();
    for events in frames {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN)),
            events,
            ..Default::default()
        };
        let _ = crate::tests::probe::run(&ctx, input, |ui| {
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(WIDE));
            spectral_pane(
                &mut child,
                state,
                100.0,
                0,
                1.0,
                navigation,
                state.shown(),
                crate::panes::lattice::NO_SOLO,
            );
        });
    }
    ctx
}

fn press(at: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

/// Tape mode rolls the recording's notes along the song, and during an
/// audition the notes played live over it: not those played before it, and
/// not the tape's own playback, which the recording already draws.
#[test]
fn tape_mode_rolls_the_recording_and_what_was_played_over_the_audition() {
    use harmonigraph_core::notes::{NoteEvent, SourceId};
    use harmonigraph_core::{NoteRoll, VoiceKey};
    let mut state = on_tape();
    state.appearance.spectrum.show_roll = true;
    let mut recorded = NoteRoll::uncapped();
    let key = VoiceKey { source: SourceId(1), channel: 0, note: 60 };
    recorded.note_on(key, 1.0, 60.0, 10.0);
    recorded.note_off(key, 12.0);
    state.runtime.tape.notes = std::sync::Arc::new(recorded);
    let drawn = |state: &mut PictureState| {
        super::roll::take_roll_draw_probe();
        tape_frames(state, Navigation::Docked, vec![vec![]]);
        super::roll::take_roll_draw_probe().map(|probe| probe.note_count)
    };
    assert_eq!(drawn(&mut state), Some(1));

    // An audition from 20 s of song, reaching the picture at display time
    // 98; the pane draws at 100.
    state.runtime.tape.audition =
        Some(crate::tape::Audition { clock: 98.0, song: 20.0, speed: 1.0, until: None });
    let tracker = &mut state.runtime.tracker;
    tracker.handle_event(NoteEvent::on(97.0, SourceId::DIRECT, 0, 62, 1.0));
    tracker.handle_event(NoteEvent::on(99.0, SourceId::DIRECT, 0, 64, 1.0));
    tracker.handle_event(NoteEvent::on(99.0, SourceId::DIRECT.on_tape(), 0, 67, 1.0));
    assert_eq!(drawn(&mut state), Some(2));
}

/// Tape mode's roll holds no full-rate frames: its song axis stands still,
/// so neither the recording's notes nor a note played over the audition and
/// released moves once drawn, names included. A held one is its voice's to
/// hold (#1835).
#[test]
fn tape_modes_roll_holds_nothing_once_its_notes_are_drawn() {
    use harmonigraph_core::notes::{NoteEvent, SourceId};
    use harmonigraph_core::{NoteRoll, VoiceKey};
    let mut state = on_tape();
    state.appearance.spectrum.show_roll = true;
    state.appearance.spectrum.note_names = true;
    let mut recorded = NoteRoll::uncapped();
    let key = VoiceKey { source: SourceId(1), channel: 0, note: 60 };
    recorded.note_on(key, 1.0, 60.0, 10.0);
    recorded.note_off(key, 12.0);
    state.runtime.tape.notes = std::sync::Arc::new(recorded);
    state.runtime.tape.audition =
        Some(crate::tape::Audition { clock: 98.0, song: 20.0, speed: 1.0, until: None });
    let tracker = &mut state.runtime.tracker;
    tracker.handle_event(NoteEvent::on(99.0, SourceId::DIRECT, 0, 64, 1.0));
    tracker.handle_event(NoteEvent::off(99.5, SourceId::DIRECT, 0, 64));
    super::roll::take_roll_draw_probe();
    state.surfaces.moving_this_frame = Default::default();
    tape_frames(&mut state, Navigation::Docked, vec![vec![]]);
    let drawn = super::roll::take_roll_draw_probe().map(|probe| probe.note_count);
    assert_eq!(drawn, Some(2), "the fixture draws the recorded note and the one played over it");
    assert!(!state.surfaces.moving_this_frame.asks_for(crate::Reason::RollOnScreen));
}

/// Tape mode names the notes it rolls (#1728): the recording's in the window,
/// and those played live over the audition, but not those played before it
/// nor the tape's own playback. Nor a note later than the window: the live
/// roll has none, and its name would be clamped onto the near edge.
#[test]
fn tape_mode_names_the_notes_it_rolls() {
    use harmonigraph_core::notes::{NoteEvent, SourceId};
    use harmonigraph_core::{NoteRoll, VoiceKey};
    let mut state = on_tape();
    state.appearance.spectrum.show_roll = true;
    state.appearance.spectrum.note_names = true;
    let mut recorded = NoteRoll::uncapped();
    let key = |note| VoiceKey { source: SourceId(1), channel: 0, note };
    recorded.note_on(key(60), 1.0, 60.0, 10.0);
    recorded.note_off(key(60), 12.0);
    recorded.note_on(key(64), 1.0, 64.0, 20.0);
    recorded.note_off(key(64), 30.0);
    // Past the window, which fits the 40 s recorded.
    recorded.note_on(key(67), 1.0, 67.0, 50.0);
    recorded.note_off(key(67), 55.0);
    state.runtime.tape.notes = std::sync::Arc::new(recorded);
    let named = |state: &mut PictureState| {
        tape_frames(state, Navigation::Docked, vec![vec![]]);
        state.surfaces.note_names[&0].named()
    };
    assert_eq!(named(&mut state), [(key(60), 10.0), (key(64), 20.0)]);

    // As the roll test's audition: 20 s of song reaching the picture at 98.
    state.runtime.tape.audition =
        Some(crate::tape::Audition { clock: 98.0, song: 20.0, speed: 1.0, until: None });
    let tracker = &mut state.runtime.tracker;
    tracker.handle_event(NoteEvent::on(97.0, SourceId::DIRECT, 0, 67, 1.0));
    tracker.handle_event(NoteEvent::on(99.0, SourceId::DIRECT, 0, 72, 1.0));
    tracker.handle_event(NoteEvent::on(99.0, SourceId::DIRECT.on_tape(), 0, 76, 1.0));
    let over = VoiceKey { source: SourceId::DIRECT, channel: 0, note: 72 };
    assert_eq!(named(&mut state), [(key(60), 10.0), (key(64), 20.0), (over, 99.0)]);
}

#[test]
fn a_click_in_tape_mode_cues_the_song_under_it_with_the_start_at_the_far_edge() {
    let cfg = pinned();
    let split = spectrum_share(&cfg);
    // A quarter of the way from the spectrum to the far edge, over a region
    // that fits the 40 s recorded with 5% to spare: 42 s down to 0.
    let at = Axes::new(WIDE, &cfg).at(0.5, split + 0.25 * (1.0 - split));
    let click =
        || vec![vec![egui::Event::PointerMoved(at)], vec![press(at, true)], vec![press(at, false)]];

    let mut state = on_tape();
    tape_frames(&mut state, Navigation::Docked, click());
    match state.runtime.tape.request.take() {
        Some(crate::tape::TapeRequest::Cue(seconds)) => {
            assert!((seconds - 31.5).abs() < 0.2, "{seconds}");
        }
        other => panic!("asked {other:?}"),
    }
    state.runtime.tape.rolling = true;
    tape_frames(&mut state, Navigation::Docked, click());
    assert_eq!(state.runtime.tape.request, None, "a cue while rolling would be cut at once");

    // The Video preview draws the live picture, whatever the editor shows.
    let mut state = on_tape();
    let ctx = tape_frames(&mut state, Navigation::Preview, click());
    assert_eq!(state.runtime.tape.request, None);
    assert_eq!(tape::kept_window(&ctx, 0), None);
}

#[test]
fn a_depth_drag_in_tape_mode_moves_neither_the_song_nor_the_span_nor_the_pitch() {
    let cfg = pinned();
    let axes = Axes::new(WIDE, &cfg);
    let split = spectrum_share(&cfg);
    let at = axes.at(0.5, split + 0.5 * (1.0 - split));
    let to = at + axes.dir_depth() * 40.0;
    let mut state = on_tape();
    let ctx = tape_frames(&mut state, Navigation::Docked, drag(at, to));
    assert_eq!(tape::kept_window(&ctx, 0), Some((0.0, 42.0)), "the song moved");
    assert_eq!(state.appearance.spectrum.roll_seconds, cfg.roll_seconds, "the Span moved");
    let range = (state.appearance.spectrum.low_midi, state.appearance.spectrum.high_midi);
    assert_eq!(range, (cfg.low_midi, cfg.high_midi), "the pitch range moved");
    assert_eq!(state.runtime.tape.request, None, "a drag is not a click");
}

/// The roll builds no note later than the stretch shown: the live roll has
/// none, but the tape's runs on past the window, and every note there would
/// be laid out, sorted and uploaded only for the scissor to take it off.
#[test]
fn tape_mode_rolls_no_note_later_than_the_stretch_shown() {
    use harmonigraph_core::notes::SourceId;
    use harmonigraph_core::{NoteRoll, VoiceKey};
    let ctx = themed();
    let mut state = on_tape();
    state.appearance.spectrum.show_roll = true;
    let mut recorded = NoteRoll::uncapped();
    let key = |note| VoiceKey { source: SourceId(1), channel: 0, note };
    recorded.note_on(key(60), 1.0, 60.0, 1.0);
    recorded.note_off(key(60), 2.0);
    recorded.note_on(key(64), 1.0, 64.0, 20.0);
    recorded.note_off(key(64), 30.0);
    state.runtime.tape.notes = std::sync::Arc::new(recorded);
    // The box's late end pulled in to 8 s.
    overview_frames(&ctx, &mut state, drag(on_overview(41.8), on_overview(8.0)));
    let (from, to) = shown(&ctx);
    assert!(from == 0.0 && (to - 8.0).abs() < 0.3, "the fixture shows {from}..{to}");
    super::roll::take_roll_draw_probe();
    overview_frames(&ctx, &mut state, vec![vec![]]);
    let drawn = super::roll::take_roll_draw_probe().map(|probe| probe.note_count);
    assert_eq!(drawn, Some(1), "built a note past the stretch shown");
}

/// In Tape mode a drag on the tape picture pans nothing, a pitch-leaning one
/// included, and a press that wobbles on its way down is still the click that
/// cues; on the spectrum's share a pitch drag pans as in Live mode.
#[test]
fn a_pitch_drag_on_the_tape_leaves_the_pitch_range_where_it_was() {
    let cfg = pinned();
    let axes = Axes::new(WIDE, &cfg);
    let split = spectrum_share(&cfg);
    let at = axes.at(0.5, split + 0.25 * (1.0 - split));
    let range = |state: &PictureState| {
        (state.appearance.spectrum.low_midi, state.appearance.spectrum.high_midi)
    };
    let mut state = on_tape();
    tape_frames(&mut state, Navigation::Docked, drag(at, at + axes.dir_pitch() * 30.0));
    assert_eq!(range(&state), (cfg.low_midi, cfg.high_midi), "the drag panned the pitch");
    let mut state = on_tape();
    tape_frames(&mut state, Navigation::Docked, drag(at, at + axes.dir_pitch() * 2.0));
    assert!(matches!(state.runtime.tape.request, Some(crate::tape::TapeRequest::Cue(_))));
    let on_spectrum = axes.at(0.5, in_spectrum(&cfg));
    let mut state = on_tape();
    tape_frames(
        &mut state,
        Navigation::Docked,
        drag(on_spectrum, on_spectrum + axes.dir_pitch() * 30.0),
    );
    assert!(state.appearance.spectrum.low_midi < cfg.low_midi, "the spectrum's drag did not pan");
}

fn drag(from: egui::Pos2, to: egui::Pos2) -> Vec<Vec<egui::Event>> {
    vec![
        vec![egui::Event::PointerMoved(from)],
        vec![press(from, true)],
        vec![egui::Event::PointerMoved(to)],
        vec![press(to, false)],
    ]
}

/// The tape's overview under [`WIDE`], as the docked pane lays it.
const STRIP: egui::Rect =
    egui::Rect { min: egui::pos2(10.0, 120.0), max: egui::pos2(310.0, 172.0) };

/// One frame of each event list through the overview in [`STRIP`] and then
/// the pane in [`WIDE`], in the docked pane's order, on `ctx`'s clock.
fn overview_frames(ctx: &egui::Context, state: &mut PictureState, frames: Vec<Vec<egui::Event>>) {
    for events in frames {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN)),
            time: Some(ctx.input(|i| i.time) + 1.0 / 60.0),
            events,
            ..Default::default()
        };
        let _ = crate::tests::probe::run(ctx, input, |ui| {
            tape::overview(ui, STRIP, state, 0);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(WIDE));
            spectral_pane(
                &mut child,
                state,
                100.0,
                0,
                1.0,
                Navigation::Docked,
                state.shown(),
                crate::panes::lattice::NO_SOLO,
            );
        });
    }
}

/// Where song seconds `seconds` sit on the overview of [`on_tape`]'s
/// recording, which it fits as 42 s.
fn on_overview(seconds: f64) -> egui::Pos2 {
    tape::overview_axes(STRIP, &pinned()).at(0.5, ((42.0 - seconds) / 42.0) as f32)
}

fn shown(ctx: &egui::Context) -> (f64, f64) {
    tape::kept_window(ctx, 0).expect("Tape mode keeps its window")
}

#[test]
fn the_overview_box_moves_the_stretch_shown_and_its_ends_resize_it() {
    let ctx = themed();
    let mut state = on_tape();
    // The box's late end, from the recording's end to its middle.
    overview_frames(&ctx, &mut state, drag(on_overview(41.8), on_overview(21.0)));
    let (from, to) = shown(&ctx);
    assert!(from == 0.0 && (to - 21.0).abs() < 0.3, "resized to {from}..{to}");
    // The box itself, 10 s later.
    overview_frames(&ctx, &mut state, drag(on_overview(10.0), on_overview(20.0)));
    let (from, to) = shown(&ctx);
    assert!((from - 10.0).abs() < 0.3 && (to - from - 21.0).abs() < 0.3, "moved to {from}..{to}");
    // Its early end, 5 s later.
    overview_frames(&ctx, &mut state, drag(on_overview(10.2), on_overview(15.0)));
    let (from, to) = shown(&ctx);
    assert!((from - 15.0).abs() < 0.3 && (to - 31.0).abs() < 0.3, "resized to {from}..{to}");
    // Past the strip's late end, where the box stops at the end of the strip.
    let later = (on_overview(41.0) - on_overview(1.0)).normalized();
    let past = on_overview(41.0) + later * 200.0;
    overview_frames(&ctx, &mut state, drag(on_overview(20.0), past));
    let (_, to) = shown(&ctx);
    assert!((to - 42.0).abs() < 1e-6, "the box ran off the strip to {to}");
    // And back past the song's start, where it stops.
    overview_frames(&ctx, &mut state, drag(on_overview(20.0), on_overview(0.0)));
    assert_eq!(shown(&ctx).0, 0.0);
    assert_eq!(state.runtime.tape.request, None, "a drag on the overview is not a cue");
}

/// Both Tape heatmaps hand a still frame the run they already drew, and a
/// slab replaced mid-history, as a re-analysis or a winning pass replaces
/// one, reaches the next frame's run although the run's newest slab is the
/// same allocation as before (#1869).
#[test]
fn the_tape_heatmaps_keep_their_runs_until_the_tape_is_written() {
    use crate::spectrogram::TapeStrip;
    use crate::tape::spectrogram::{COLUMN_SECONDS, LEVELS};
    use harmonigraph_core::spectrum::SPECTRUM_BINS;
    let mut state = on_tape();
    // 40 s of columns at -60 dB, settled into every level, so the runs both
    // strips read hold real slabs rather than the shared silent one.
    let byte = harmonigraph_core::spectrogram::quantize(1e-6);
    let tape = &mut state.runtime.tape.spectrogram;
    for k in 0..(40.0 / COLUMN_SECONDS) as i64 {
        tape.set_column(k, Some(std::sync::Arc::from([byte; SPECTRUM_BINS])));
    }
    tape.settle(&mut Default::default());
    let ctx = themed();
    let runs = |state: &mut PictureState| {
        let surface = state.surfaces.spectrogram.at(0);
        [TapeStrip::Region, TapeStrip::Overview].map(|strip| {
            surface.tape[strip as usize].tape_run().expect("the strip drew a Tape run")
        })
    };
    overview_frames(&ctx, &mut state, vec![vec![]]);
    let before = runs(&mut state);
    overview_frames(&ctx, &mut state, vec![vec![]]);
    for ((key, run), (held_key, held)) in runs(&mut state).iter().zip(&before) {
        assert_eq!(key, held_key);
        assert!(std::sync::Arc::ptr_eq(run, held), "a still frame rebuilt the run of {key:?}");
    }

    // A louder slab in the middle of the far region's run, at its level.
    let (key, run) = &before[TapeStrip::Region as usize];
    assert!(key.level < LEVELS && run.len() >= 3, "fixture's run is too short: {key:?}");
    let middle = key.first + run.len() as i64 / 2;
    let louder: harmonigraph_render::SpectrogramSlab =
        std::sync::Arc::from([harmonigraph_core::spectrogram::quantize(1e-3); SPECTRUM_BINS]);
    state.runtime.tape.spectrogram.put(key.level, middle, Some(louder.clone()));
    overview_frames(&ctx, &mut state, vec![vec![]]);
    let (after_key, after) = &runs(&mut state)[TapeStrip::Region as usize];
    assert_eq!((after_key.first, after.len()), (key.first, run.len()), "the window moved");
    assert!(
        std::sync::Arc::ptr_eq(after.last().unwrap(), run.last().unwrap()),
        "fixture: the newest slab must stay the same allocation"
    );
    let at = (middle - key.first) as usize;
    assert!(std::sync::Arc::ptr_eq(&after[at], &louder), "the replaced slab was not drawn");
}

/// Which parts of the Tape picture [`playhead_frames`] draws.
#[derive(Clone, Copy)]
enum Drawn {
    Overview,
    Pane,
}

/// `frames` frames of `part` alone, 1/60 s apart on `ctx`'s clock, each first
/// moving the playheads on at the rates they run when `advance` (the
/// audition's at its cue's speed, the position while the transport rolls).
/// The seconds until the frame the last one asked for a playhead, if it asked;
/// nothing else in the fixture moves.
fn playhead_frames(
    ctx: &egui::Context,
    state: &mut PictureState,
    part: Drawn,
    frames: usize,
    advance: bool,
) -> Option<f64> {
    let dt = 1.0 / 60.0;
    for _ in 0..frames {
        let tape = &mut state.runtime.tape;
        if advance {
            let speed = tape.audition.map_or(1.0, |audition| audition.speed);
            tape.heard = tape.heard.map(|at| at + speed * dt);
            tape.position = tape.position.map(|at| if tape.rolling { at + dt } else { at });
        }
        state.surfaces.moving_this_frame = Default::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN)),
            time: Some(ctx.input(|i| i.time) + dt),
            ..Default::default()
        };
        let _ = crate::tests::probe::run(ctx, input, |ui| match part {
            Drawn::Overview => tape::overview(ui, STRIP, state, 0),
            Drawn::Pane => {
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(WIDE));
                spectral_pane(
                    &mut child,
                    state,
                    100.0,
                    0,
                    1.0,
                    Navigation::Docked,
                    state.shown(),
                    crate::panes::lattice::NO_SOLO,
                );
            }
        });
    }
    state.surfaces.moving_this_frame.after(crate::Reason::Playhead)
}

/// [`on_tape`] auditioning from 1 s at `speed`, on fine pixels, as the
/// Retina display is, with the region zoomed to its narrowest 2 s when
/// `zoomed`: there a playhead at full speed is well past a pixel a refresh,
/// and across the whole 42 s song well under it.
fn auditioning(speed: f64, zoomed: bool) -> (egui::Context, PictureState) {
    let ctx = themed();
    ctx.set_pixels_per_point(4.0);
    let mut state = on_tape();
    state.runtime.tape.audition =
        Some(crate::tape::Audition { clock: 0.0, song: 1.0, speed, until: None });
    state.runtime.tape.heard = Some(1.0);
    if zoomed {
        overview_frames(&ctx, &mut state, drag(on_overview(41.8), on_overview(2.0)));
        let (from, to) = shown(&ctx);
        assert!(from == 0.0 && (to - 2.0).abs() < 0.3, "the fixture shows {from}..{to}");
    }
    (ctx, state)
}

/// A Tape mode playhead in the pane asks for a frame each time it will have
/// crossed a device pixel (#1911), and only while it moves on the stretch
/// shown (#1837): advancing, on the stretch, at the speed its audition was
/// cued at.
#[test]
fn a_tape_playhead_asks_for_a_frame_each_device_pixel_it_crosses() {
    let (ctx, mut state) = auditioning(1.0, true);
    let zoomed =
        playhead_frames(&ctx, &mut state, Drawn::Pane, 5, true).expect("the audition idled");
    // Zoomed to 2 s, a playhead at full speed is well past a pixel a refresh.
    assert!(zoomed < 1.0 / 144.0, "a fast playhead waited {zoomed} s");
    // Its value standing still, as a stalled input worker leaves it.
    let stalled = playhead_frames(&ctx, &mut state, Drawn::Pane, 30, false);
    assert_eq!(stalled, None, "a playhead that stopped advancing held the loop");

    let (ctx, mut state) = auditioning(1.0, true);
    state.runtime.tape.heard = Some(30.0);
    let off = playhead_frames(&ctx, &mut state, Drawn::Pane, 5, true);
    assert_eq!(off, None, "an audition off the stretch shown held the loop");

    // Cued at a quarter speed, with Double chosen since: it plays on at a
    // quarter until it is cued again, so a pixel takes four times as long.
    let (ctx, mut state) = auditioning(0.25, true);
    state.runtime.tape.speed = crate::tape::Speed::Double;
    let slow = playhead_frames(&ctx, &mut state, Drawn::Pane, 5, true).expect("a slow cue idled");
    assert!(
        (slow / zoomed - 4.0).abs() < 0.1,
        "a quarter-speed cue paced at {slow} s, not 4 x {zoomed}"
    );

    // Across the whole song it crosses a pixel less often than the 50 ms poll
    // it rode until #1994 HW1, and asks for the frame each pixel falls on.
    let (ctx, mut state) = auditioning(1.0, false);
    let crawl = playhead_frames(&ctx, &mut state, Drawn::Pane, 5, true)
        .expect("a playhead crawling over the whole song left its pixels to the idle poll");
    assert!(crawl > 0.05, "the fixture's playhead must crawl: {crawl} s a pixel");

    let (ctx, mut state) = auditioning(1.0, true);
    state.runtime.tape.heard = None;
    state.runtime.tape.rolling = true;
    state.runtime.tape.position = Some(1.0);
    let rolling = playhead_frames(&ctx, &mut state, Drawn::Pane, 5, true);
    assert!(rolling.is_some(), "the transport idled");
}

/// A cue's first heard frame already asks for the next, rather than leaving
/// the playhead's start to the idle poll that would see it move.
#[test]
fn a_cues_first_heard_frame_asks_for_the_next() {
    let (ctx, mut state) = auditioning(1.0, true);
    let first = playhead_frames(&ctx, &mut state, Drawn::Pane, 1, false);
    assert!(
        first.is_some_and(|wait| wait < 1.0 / 144.0),
        "the cue's first frame waited: {first:?}"
    );
}

/// A live note struck over an audition and still held once it has stopped
/// grows along the song axis at the audition's speed with no playhead left
/// to ask for frames, so the overlay asks for its own, a device pixel at a
/// time; released, it stands still and asks nothing.
#[test]
fn a_live_note_held_over_a_stopped_audition_asks_for_its_pixels() {
    let (ctx, mut state) = auditioning(1.0, false);
    // The pane draws at the display time 100 s: the audition began from
    // song 1 s at 99 s and stopped at 99.5 s, the note struck at 99.2 s.
    state.runtime.tape.audition =
        Some(crate::tape::Audition { clock: 99.0, song: 1.0, speed: 1.0, until: Some(99.5) });
    state.runtime.tape.heard = None;
    state.appearance.spectrum.show_roll = true;
    state.runtime.tracker.handle_event(NoteEvent::on(99.2, SourceId::DIRECT, 0, 60, 1.0));
    let held = |state: &mut PictureState| {
        playhead_frames(&ctx, state, Drawn::Pane, 1, false);
        let drawn = crate::panes::spectral::roll::take_roll_draw_probe();
        (drawn.map_or(0, |probe| probe.note_count), state.surfaces.moving_this_frame)
    };
    let (drawn, asked) = held(&mut state);
    assert!(drawn > 0, "the fixture's live note must be drawn over the song");
    let pace = asked.after(crate::Reason::RollOnScreen).expect("the growing note idled");
    assert!(pace > 0.0, "a growing note asked for every frame: {pace} s");
    state.runtime.tracker.handle_event(NoteEvent::off(99.8, SourceId::DIRECT, 0, 60));
    let (_, asked) = held(&mut state);
    assert!(!asked.asks_for(crate::Reason::RollOnScreen), "a released overlay asked");
}

/// The overview's playhead, drawn alone, by the same rule as the pane's: on a
/// short recording its fitted strip moves a playhead visibly, and a recording
/// whose end the position sets grows with it, so the mark stands still on
/// screen while the song runs under it (#1837).
#[test]
fn the_overview_playhead_holds_the_loop_only_while_it_moves_on_screen() {
    let short = |end: f64, position: f64| {
        let ctx = themed();
        ctx.set_pixels_per_point(8.0);
        let mut state = on_tape();
        state.runtime.tape.spans[0].end = end;
        state.runtime.tape.rolling = true;
        state.runtime.tape.position = Some(position);
        playhead_frames(&ctx, &mut state, Drawn::Overview, 5, true)
    };
    assert!(short(9.0, 5.0).is_some(), "the position crossing a short strip idled");
    assert_eq!(short(9.0, 9.0), None, "a position standing at the end it sets held the loop");
}

/// The pane's sideways scroll pans the song only as far as the strip's end,
/// its width kept, as the overview's moves do (#1722's scroll had no end).
#[test]
fn a_sideways_scroll_in_tape_mode_stops_at_the_end_of_the_strip() {
    let ctx = themed();
    let mut state = on_tape();
    // The box's late end pulled in to the middle, so there is room to pan.
    overview_frames(&ctx, &mut state, drag(on_overview(41.8), on_overview(21.0)));
    let (_, width) = shown(&ctx);
    let cfg = pinned();
    let axes = Axes::new(WIDE, &cfg);
    let split = spectrum_share(&cfg);
    let at = axes.at(0.5, split + 0.5 * (1.0 - split));
    // A sideways scroll pans later by its share along the depth axis.
    let wheel = egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(axes.dir_depth().x.signum() * 400.0, 0.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: egui::Modifiers::NONE,
    };
    let frames = (0..30).map(|_| vec![egui::Event::PointerMoved(at), wheel.clone()]).collect();
    overview_frames(&ctx, &mut state, frames);
    let (from, to) = shown(&ctx);
    assert!((to - 42.0).abs() < 1e-6 && (to - from - width).abs() < 1e-6, "{from}..{to}");
}

#[test]
fn a_click_on_the_overview_brings_the_box_there_and_a_double_click_shows_it_all() {
    let ctx = themed();
    let mut state = on_tape();
    overview_frames(&ctx, &mut state, drag(on_overview(41.8), on_overview(21.0)));
    let click =
        |at: egui::Pos2| vec![egui::Event::PointerMoved(at), press(at, true), press(at, false)];
    overview_frames(&ctx, &mut state, vec![click(on_overview(30.0))]);
    let (from, to) = shown(&ctx);
    assert!((from - 19.5).abs() < 0.3 && (to - from - 21.0).abs() < 0.3, "{from}..{to}");
    // Near the end, it stops at the strip's end. Each click a second after
    // the last, or egui counts them as one double-click.
    let apart = |at: egui::Pos2| {
        let mut frames = vec![vec![]; 60];
        frames.push(click(at));
        frames
    };
    overview_frames(&ctx, &mut state, apart(on_overview(5.0)));
    overview_frames(&ctx, &mut state, apart(on_overview(38.0)));
    assert_eq!(shown(&ctx), (21.0, 42.0));
    // A second of frames first, or egui counts the click above as the first
    // of three.
    let mut frames = vec![vec![]; 60];
    frames.extend([click(on_overview(10.0)), click(on_overview(10.0))]);
    overview_frames(&ctx, &mut state, frames);
    assert_eq!(shown(&ctx), (0.0, 42.0));
}

#[test]
fn tape_mode_needs_a_far_region_to_draw_in() {
    let mut state = on_tape();
    assert!(tape::active(&state, Navigation::Docked));
    state.appearance.spectrum.show_roll = false;
    state.appearance.spectrum.show_spectrogram = false;
    assert!(!tape::active(&state, Navigation::Docked), "nowhere to draw the tape");
}

/// Tape mode's harmony row under [`WIDE`], as the docked pane lays it.
const HARMONY_ROW: egui::Rect =
    egui::Rect { min: egui::pos2(10.0, 120.0), max: egui::pos2(310.0, 192.0) };

/// [`on_tape`]'s recording heard as two harmonies, on a just lattice: a C
/// alone from the start, and from 20 s that C held with the G a just fifth
/// over it struck at `g_struck`.
fn on_tape_in_two_sections(g_struck: f64) -> PictureState {
    use crate::tape::harmony::{Entry, Harmony, Section};
    let mut state = on_tape();
    state.runtime.tuning = harmonigraph_core::Tuning::just();
    // The home sheet alone, so only a test decides when another sheet enters
    // the reach.
    let view = &mut state.appearance.view;
    (view.center_threes, view.center_fives) = (0, 0);
    (view.min_sevens, view.center_sevens, view.max_sevens) = (0, 0, 0);
    let c = Entry { pitch: 60.0, held: false, strikes: vec![0.0] };
    let g = Entry { pitch: 67.019_55, held: false, strikes: vec![g_struck] };
    let sections = vec![
        Section { start: 0.0, end: 20.0, strength: 1.0, entries: vec![c.clone()] },
        Section {
            start: 20.0,
            end: 40.0,
            strength: 0.5,
            entries: vec![Entry { held: true, strikes: vec![], ..c }, g],
        },
    ];
    state.runtime.tape.shown_harmony = std::sync::Arc::new(Harmony { sections });
    state
}

/// One frame of the harmony row, a sixtieth of a second on: the rings it
/// drew, as each one's centre and colour. A ring is a filled circle bigger
/// than the lattice's idle dots.
fn harmony_frame(
    ctx: &egui::Context,
    state: &mut PictureState,
    events: Vec<egui::Event>,
) -> Vec<(egui::Pos2, egui::Color32)> {
    state.surfaces.moving_this_frame = Default::default();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN)),
        time: Some(ctx.input(|i| i.time) + 1.0 / 60.0),
        events,
        ..Default::default()
    };
    let output =
        crate::tests::probe::run(ctx, input, |ui| tape::harmony(ui, HARMONY_ROW, state, 0));
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Circle(circle) if circle.radius > 2.0 && circle.fill.a() > 0 => {
                Some((circle.center, circle.fill))
            }
            _ => None,
        })
        .collect()
}

/// Where song seconds `seconds` sit on [`HARMONY_ROW`].
fn on_harmony_row(seconds: f64) -> egui::Pos2 {
    tape::overview_axes(HARMONY_ROW, &pinned()).at(0.5, ((42.0 - seconds) / 42.0) as f32)
}

#[test]
fn the_harmony_row_lights_each_sections_nodes_and_a_click_cues_its_start() {
    let mut state = on_tape_in_two_sections(20.0);
    let ctx = themed();
    let rings = harmony_frame(&ctx, &mut state, vec![]);
    // The first section's C, then the second's C with its G: one node each,
    // the G a fifth up, straight over its C.
    assert_eq!(rings.len(), 3, "{rings:?}");
    let (c, g) = (rings[1].0, rings[2].0);
    let (c, g) = if c.y > g.y { (c, g) } else { (g, c) };
    assert!((c.x - g.x).abs() < 0.01 && g.y < c.y - 4.0, "{rings:?}");
    assert_ne!(rings[1].1, rings[2].1, "a pitch's colour is its height");
    // Both thumbnails stand in one frame: the first section's C is where the
    // second's is, a section's width along.
    assert!((rings[0].0.y - c.y).abs() < 0.01, "{rings:?}");

    let at = on_harmony_row(30.0);
    for events in
        [vec![egui::Event::PointerMoved(at)], vec![press(at, true)], vec![press(at, false)]]
    {
        harmony_frame(&ctx, &mut state, events);
    }
    assert_eq!(state.runtime.tape.request, Some(crate::tape::TapeRequest::Cue(20.0)));

    // Rolling, a cue would be cut at once, so a click asks for none.
    state.runtime.tape.request = None;
    state.runtime.tape.rolling = true;
    for events in [vec![press(at, true)], vec![press(at, false)]] {
        harmony_frame(&ctx, &mut state, events);
    }
    assert_eq!(state.runtime.tape.request, None);
}

#[test]
fn under_an_advancing_playhead_a_struck_note_arrives_at_its_attack_and_asks_for_its_frames() {
    let mut state = on_tape_in_two_sections(22.03);
    let ctx = themed();
    let settled = harmony_frame(&ctx, &mut state, vec![]);
    assert_eq!(settled.len(), 3);
    let pacing =
        |state: &PictureState| state.surfaces.moving_this_frame.after(crate::Reason::Playhead);
    assert_eq!(pacing(&state), None, "a still row asks for no frame");

    // The audition reaches the second section before its G is struck: the
    // held C is there, the G is not, and the row asks for the frame it
    // arrives on.
    state.runtime.tape.heard = Some(22.0);
    let before = harmony_frame(&ctx, &mut state, vec![]);
    assert_eq!(before.len(), 2, "{before:?}");
    let wait = pacing(&state).expect("a frame for the attack");
    assert!((wait - 0.03).abs() < 1e-6, "{wait}");

    // Struck: there, nearer white than its own colour, and settling at the
    // chrome's rate.
    state.runtime.tape.heard = Some(22.1);
    let struck = harmony_frame(&ctx, &mut state, vec![]);
    assert_eq!(struck.len(), 3, "{struck:?}");
    let light = |colour: egui::Color32| {
        u32::from(colour.r()) + u32::from(colour.g()) + u32::from(colour.b())
    };
    let g = |rings: &[(egui::Pos2, egui::Color32)]| {
        rings.iter().map(|ring| ring.1).max_by_key(|&c| light(c)).unwrap()
    };
    assert!(light(g(&struck)) > light(g(&settled)), "{struck:?} against {settled:?}");
    assert_eq!(pacing(&state), Some(crate::CHROME_CUE));

    // The playhead stands on the same value past the stall allowance: the
    // section draws whole and settled again, and nothing is asked for.
    for _ in 0..20 {
        harmony_frame(&ctx, &mut state, vec![]);
    }
    let stalled = harmony_frame(&ctx, &mut state, vec![]);
    assert_eq!(stalled, settled);
    assert_eq!(pacing(&state), None);

    // Stopped, then played again from where it stopped: seen afresh, so the
    // G still settling is drawn so, and asks for its frames.
    state.runtime.tape.heard = None;
    harmony_frame(&ctx, &mut state, vec![]);
    state.runtime.tape.heard = Some(22.1);
    let resumed = harmony_frame(&ctx, &mut state, vec![]);
    assert!(light(g(&resumed)) > light(g(&settled)), "{resumed:?}");
    assert_eq!(pacing(&state), Some(crate::CHROME_CUE));
}

#[test]
fn a_note_struck_again_in_its_section_arrives_again() {
    let mut state = on_tape_in_two_sections(22.03);
    let mut sections = state.runtime.tape.shown_harmony.sections.clone();
    sections[1].entries[1].strikes.push(26.0);
    state.runtime.tape.shown_harmony =
        std::sync::Arc::new(crate::tape::harmony::Harmony { sections });
    let ctx = themed();
    let settled = harmony_frame(&ctx, &mut state, vec![]);
    let pacing =
        |state: &PictureState| state.surfaces.moving_this_frame.after(crate::Reason::Playhead);
    let light = |rings: &[(egui::Pos2, egui::Color32)]| {
        rings.iter().map(|(_, c)| u32::from(c.r()) + u32::from(c.g()) + u32::from(c.b())).max()
    };
    // Long after its first strike, the G has settled and the row waits for
    // the second.
    state.runtime.tape.heard = Some(25.97);
    assert_eq!(light(&harmony_frame(&ctx, &mut state, vec![])), light(&settled));
    let wait = pacing(&state).expect("a frame for the second strike");
    assert!((wait - 0.03).abs() < 1e-6, "{wait}");
    // Struck again: white again.
    state.runtime.tape.heard = Some(26.05);
    assert!(light(&harmony_frame(&ctx, &mut state, vec![])) > light(&settled));
    assert_eq!(pacing(&state), Some(crate::CHROME_CUE));
}

/// A recording no pitch of which the lattice holds: nothing lights, and the
/// row still shows its sections and cues them.
#[test]
fn with_nothing_lit_the_sections_still_cue() {
    let mut state = on_tape_in_two_sections(20.0);
    let mut sections = state.runtime.tape.shown_harmony.sections.clone();
    // Four cents sharp: past the just reach's half-cent tolerance of every
    // node for both the C and the G. The reach is dense enough that most
    // offsets land on some node far out (thirty cents sharp of C is within
    // tolerance of the node one fifth down and five thirds up).
    for entry in sections.iter_mut().flat_map(|s| &mut s.entries) {
        entry.pitch += 0.04;
    }
    state.runtime.tape.shown_harmony =
        std::sync::Arc::new(crate::tape::harmony::Harmony { sections });
    let ctx = themed();
    assert_eq!(harmony_frame(&ctx, &mut state, vec![]), []);
    let at = on_harmony_row(30.0);
    for events in
        [vec![egui::Event::PointerMoved(at)], vec![press(at, true)], vec![press(at, false)]]
    {
        harmony_frame(&ctx, &mut state, events);
    }
    assert_eq!(state.runtime.tape.request, Some(crate::tape::TapeRequest::Cue(20.0)));
}

/// A recorded part off the lattice's tuning beside one in it: a G 2.6 cents
/// flat of the just one lights no node in the reach, and must not take the
/// just G's node away with it, whichever the row meets first. (A 12-TET G
/// would light one: seven fifths and a third down is 700.001 cents.)
#[test]
fn a_pitch_off_the_lattice_does_not_blank_its_neighbour_on_it() {
    use crate::tape::harmony::{Entry, Harmony};
    let off = Entry { pitch: 66.993_55, held: false, strikes: vec![0.0] };
    for first in [vec![off.clone()], vec![]] {
        let mut state = on_tape_in_two_sections(20.0);
        let mut sections = state.runtime.tape.shown_harmony.sections.clone();
        // The first section holds the off G alone, or nothing but its C;
        // the second holds both Gs.
        sections[0].entries.extend(first);
        sections[1].entries.insert(1, off.clone());
        // And a G two tenths of a cent sharp of the just one, within the
        // lattice's tolerance of its node and nearer it than any other: the
        // same ring, not a second.
        sections[1].entries.push(Entry { pitch: 67.021_55, ..off.clone() });
        state.runtime.tape.shown_harmony = std::sync::Arc::new(Harmony { sections });
        let rings = harmony_frame(&themed(), &mut state, vec![]);
        assert_eq!(rings.len(), 3, "the two Cs and the just G: {rings:?}");
    }
}

/// In an equal temperament a dozen nodes of the reach answer to one pitch.
/// The row lights the one the roll names the note by, so a thumbnail is the
/// chord and not a wallpaper of it.
#[test]
fn under_a_temperament_a_pitch_lights_the_one_node_it_is_named_by() {
    use crate::tape::harmony::{Entry, Harmony, Section};
    let mut state = on_tape();
    state.runtime.tuning = harmonigraph_core::Tuning::default();
    let view = &mut state.appearance.view;
    (view.center_threes, view.center_fives) = (0, 0);
    let entries =
        [60.0, 65.0, 67.0].map(|pitch| Entry { pitch, held: false, strikes: vec![0.0] }).to_vec();
    let sections = vec![Section { start: 0.0, end: 40.0, strength: 1.0, entries }];
    state.runtime.tape.shown_harmony = std::sync::Arc::new(Harmony { sections });
    let mut rings = harmony_frame(&themed(), &mut state, vec![]);
    // F, C and G by their plain spellings: one column of fifths, a node apart.
    assert_eq!(rings.len(), 3, "{rings:?}");
    rings.sort_by(|a, b| b.0.y.total_cmp(&a.0.y));
    let (f, c, g) = (rings[0].0, rings[1].0, rings[2].0);
    assert!((c.x - g.x).abs() < 0.01 && (c.x - f.x).abs() < 0.01, "{rings:?}");
    assert!(((f.y - c.y) - (c.y - g.y)).abs() < 0.01 && c.y - g.y > 4.0, "{rings:?}");
}

/// The row keeps which node each pitch lights from frame to frame, for what
/// it is worked out from: the tuning, the reach and the analysis each move it.
#[test]
fn the_rows_node_placement_follows_the_tuning_the_reach_and_the_analysis() {
    let mut state = on_tape_in_two_sections(20.0);
    let ctx = themed();
    let rings = |state: &mut PictureState| harmony_frame(&ctx, state, vec![]).len();
    assert_eq!(rings(&mut state), 3);
    // Kept without the analysis itself, which the worker frees off the lock
    // once it displaces it.
    assert_eq!(std::sync::Arc::strong_count(&state.runtime.tape.shown_harmony), 1);
    // In 12-TET the just G is two cents from any node.
    state.runtime.tuning = harmonigraph_core::Tuning::default();
    assert_eq!(rings(&mut state), 2);
    state.runtime.tuning = harmonigraph_core::Tuning::just();
    assert_eq!(rings(&mut state), 3);
    // The reach's sheets: a septimal seventh struck with the G, two tenths of
    // a cent sharp so that no home-sheet node is within the half-cent
    // tolerance of it, lights nothing while the reach holds the home sheet
    // alone, and its node once it holds the sheet above, over the same
    // analysis.
    let mut sections = state.runtime.tape.shown_harmony.sections.clone();
    let seventh = 60.0 + (1200.0 * 1.75f32.log2() + 0.2) / 100.0;
    let g = sections[1].entries[1].clone();
    sections[1].entries.push(crate::tape::harmony::Entry { pitch: seventh, ..g });
    state.runtime.tape.shown_harmony =
        std::sync::Arc::new(crate::tape::harmony::Harmony { sections });
    assert_eq!(rings(&mut state), 3);
    state.appearance.view.max_sevens = 1;
    assert_eq!(rings(&mut state), 4);
    state.appearance.view.max_sevens = 0;
    assert_eq!(rings(&mut state), 3);
    // A new analysis: of a recording without the G, and on a context that has
    // only ever drawn that one, of the recording with it.
    let with_g = std::sync::Arc::clone(&state.runtime.tape.shown_harmony);
    let mut sections = with_g.sections.clone();
    sections[1].entries.truncate(1);
    let without_g = std::sync::Arc::new(crate::tape::harmony::Harmony { sections });
    state.runtime.tape.shown_harmony = std::sync::Arc::clone(&without_g);
    assert_eq!(rings(&mut state), 2);
    let ctx = themed();
    assert_eq!(harmony_frame(&ctx, &mut state, vec![]).len(), 2);
    state.runtime.tape.shown_harmony = with_g;
    assert_eq!(harmony_frame(&ctx, &mut state, vec![]).len(), 3);
}

/// `RenderConfig::hide_db_numbers` hides the dB level numbers in the Video
/// preview and offline exports while keeping every dB grid line and frequency
/// label, and leaves the docked live Analyzer (open or folded) unchanged.
#[test]
fn hide_db_numbers_drops_only_level_labels_in_video_views() {
    let rect = reference_pane();
    let cfg = SpectrumConfig { orientation: SpectralOrientation::Left, ..pinned() };
    let axes = Axes::new(rect, &cfg);
    let split = spectrum_share(&cfg);
    let budget = plot_budget(split, axes.depth_len());
    let expected_levels = level_grid(&cfg, budget * axes.depth_len(), pane_label_room(rect, &cfg));
    let expected_db: Vec<String> =
        expected_levels.iter().filter(|l| l.numbered).map(|l| level_label(l.db)).collect();
    assert!(!expected_db.is_empty(), "fixture must draw at least one numbered dB level");
    let axis_labels: Vec<(f32, String)> = frequency_grid(&PitchScale::of(&cfg), axes.pitch_len())
        .into_iter()
        .filter(|r| r.numbered)
        .map(|r| (r.t, frequency_label(r.hz)))
        .collect();
    assert!(!axis_labels.is_empty(), "fixture must draw frequency labels");
    let (label_d, label_into) = label_anchor(split);
    let font = crate::theme::picture_font(MARKING_PT);

    let draw_lines = |navigation: Navigation, hide_db_numbers: bool| {
        let mut state = fresh();
        state.appearance.spectrum = cfg;
        state.appearance.render.hide_db_numbers = hide_db_numbers;
        let shown = state.shown();
        let out = painted_into(egui::vec2(2000.0, 2000.0), rect, |ui| {
            spectral_pane(
                ui,
                &mut state,
                0.05,
                0,
                1.0,
                navigation,
                shown,
                crate::panes::lattice::NO_SOLO,
            )
        });
        out.shapes
            .iter()
            .filter(|s| {
                let egui::Shape::LineSegment { points, stroke } = &s.shape else { return false };
                is_ruling(stroke.color) && !rules_a_frequency(&axes, *points)
            })
            .count()
    };

    let draw_labels = |navigation: Navigation, hide_db_numbers: bool| {
        let mut batch = crate::text::TextBatch::default();
        let _ = painted_into(egui::vec2(2000.0, 2000.0), rect, |ui| {
            let painter = ui.painter_at(rect);
            paint_axis_labels(
                &painter,
                &axes,
                &axis_labels,
                label_d,
                label_into,
                &expected_levels,
                |level| split - level * budget,
                true,
                true,
                navigation,
                hide_db_numbers,
                &font,
                &mut batch,
            );
        });
        batch.pieces().iter().map(|p| p.text.clone()).collect::<Vec<_>>()
    };

    // Folded is only ever constructed with at least one region hidden (`collapse.rs`).
    let folded = Navigation::Folded(RegionView { split, shown: [true, false] });
    for (navigation, hides) in [
        (Navigation::Docked, false),
        (folded, false),
        (Navigation::Preview, true),
        (Navigation::None, true),
    ] {
        let shown_lines = draw_lines(navigation, false);
        assert_eq!(shown_lines, expected_levels.len(), "{navigation:?} shown level lines");
        let shown_labels = draw_labels(navigation, false);
        for db in &expected_db {
            assert!(shown_labels.contains(db), "{navigation:?} missing dB label {db}");
        }

        let hidden_lines = draw_lines(navigation, true);
        assert_eq!(
            hidden_lines, shown_lines,
            "{navigation:?}: hiding dB numbers must keep every dB grid line",
        );
        let hidden_labels = draw_labels(navigation, true);
        for (_, freq) in &axis_labels {
            assert!(hidden_labels.contains(freq), "{navigation:?} lost frequency label {freq}");
        }
        for db in &expected_db {
            assert_eq!(
                hidden_labels.contains(db),
                !hides,
                "{navigation:?} hide_db_numbers=true for dB label {db}: {hidden_labels:?}",
            );
        }
    }
}
