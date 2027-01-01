//! `harmonigraph-offline` — render a recorded take to video, with no DAW, no
//! window, and no realtime.
//!
//! ```text
//! harmonigraph-offline piece.take --out piece.mp4 --size 3840x2160
//! ```
//!
//! The visualization is a pure function of its inputs, so a take
//! (recorded once, in the DAW or the standalone harness) can be re-rendered
//! as often as you like, at any frame rate and resolution
//! — long after the music stopped and as slowly as the GPU needs.
//!
//! See `docs/offline-rendering.md` for the whole workflow.

mod fit;
mod frames;
#[cfg(test)]
mod golden;
mod render;
mod replay;
mod sink;
mod wav;

use harmonigraph_take::{RenderProgress, WARNING_PREFIX};
use harmonigraph_ui::layout::export_pixels_per_point as default_scale;
use harmonigraph_ui::Layout;
use harmonigraph_ui::VideoEncoder;
use render::Settings;
use replay::Replay;
use sink::{Sink, VideoOptions};

/// How often the progress line may be rewritten. The Video pane's bar moves
/// at this rate, and ffmpeg's own report, which drives it for a video, comes
/// half as often.
const PROGRESS_PERIOD: std::time::Duration = std::time::Duration::from_millis(250);

const USAGE: &str = "\
harmonigraph-offline — render a recorded take to video

USAGE:
    harmonigraph-offline <take.take> [OPTIONS]

OPTIONS:
    -o, --out <PATH>       Output. .png writes a numbered sequence
                           (<stem>-00000.png on); .rgba or .raw writes a
                           raw stream; anything else (.mp4, .mov, .mkv)
                           goes through ffmpeg.  [default: <take>.mp4]
    -s, --size <WxH>       Output pixels. At an aspect other than the one the
                           take was framed at, the picture is recomposed to
                           fit rather than letterboxed, and it says so.
                           [default: the take's own aspect and Output size]
        --scale <F>        Pixels per point. Text sizes with its pane, so
                           this scales point-sized details (shadows,
                           hairlines, insets) against the frame; --size sets
                           the pixels.
                           [default: 1280 points across, as the Video preview]
        --fps <N>          Frames per second.  [default: 60]
        --start <SEC>      Skip to here, as a song position — take times are
                           the take's own audio position, so 0 is the song's
                           start, not the recording's.
                           [default: where the recording begins, less --lead]
        --lead <SEC>       Extra empty frame before the recording starts. The
                           render already opens where the take was captured,
                           so this is only for holding on a still frame first.
                           [default: 0]
        --end <SEC>        Stop here.  [default: the take plus its tail]
        --tail <SEC>       Extra time after the last event, for fades and
                           the roll to clear; short audio pads with silence.
                           [default: the appearance's Tail (0 s fresh)]
        --encoder <E>      x264 or hardware. hardware is the machine's
                           H.264 encoder (VideoToolbox) at a constant
                           quality: about a third faster at 1440p on far
                           less processor, a file up to a quarter larger,
                           and no grain tuning; it fails
                           rather than falling back where there is no hardware
                           encoder, and needs Apple Silicon.
                           A frame over 4096 px a side goes through x264.
                           [default: the appearance's Encoder (hardware fresh)]
        --crf <N>          x264 quality, lower is better and bigger. The
                           default meets YouTube's recommended bitrate at
                           720p; at 4K, lower it to get there. x264 only:
                           the hardware encoder has its own quality.
                           [default: 10]
        --appearance <FILE>  Override the look recorded in the take with a
                           versioned appearance RON (./read-plugin-state --appearance).
        --ffmpeg <PATH>    ffmpeg to run. Normally found automatically, on
                           PATH or in the usual install locations.
        --plugin-build <TAG>  The build tag of the plugin queueing this render,
                           which the plugin passes; a renderer of another
                           build warns, and renders all the same.
    -h, --help             Show this.

ENVIRONMENT:
    LATTICE_FFMPEG         ffmpeg to run, if --ffmpeg is not given.
";

/// The renderer's whole command line, for the `harmonigraph-offline` binary
/// in `harmonigraph-plugin`, which passes the tag its build script stamped on
/// both of that package's artifacts.
pub fn main(build_tag: &str) -> std::process::ExitCode {
    match run(build_tag) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("harmonigraph-offline: {message}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// Hand-rolled rather than a CLI crate: a dozen flags do not justify a
/// dependency in a workspace that documents every one it takes.
struct Args {
    take: Option<String>,
    out: Option<String>,
    /// `None` means "size to the take's frame aspect".
    size: Option<[u32; 2]>,
    scale: Option<f32>,
    fps: f64,
    /// `None` means "start where the take's capture begins", backed off by
    /// whatever `--lead` asks for — see `start_of_render`. An explicit
    /// `--start 0` is NOT the same thing, which is why this is an Option
    /// rather than defaulting to zero: a take that opens ten seconds in
    /// renders from second ten, not from second zero.
    start: Option<f64>,
    /// `None` means no extra lead — the render opens exactly where the take
    /// was captured.
    lead: Option<f64>,
    end: Option<f64>,
    /// `None` means "the Tail of the look this render draws with" — the
    /// replacement's on a queued export, so a run-out chosen after recording
    /// reaches the video like Output size does.
    tail: Option<f64>,
    /// `None` means "the Encoder of the look this render draws with", as for
    /// the tail.
    encoder: Option<VideoEncoder>,
    crf: u32,
    appearance: Option<String>,
    ffmpeg: Option<String>,
    /// The build tag of the plugin that queued this render, which a renderer
    /// of another build warns of. `None` for a render run by hand.
    plugin_build: Option<String>,
}

impl Default for Args {
    fn default() -> Self {
        Args {
            take: None,
            out: None,
            size: None,
            scale: None,
            fps: 60.0,
            start: None,
            lead: None,
            end: None,
            tail: None,
            encoder: None,
            // Sized against YouTube's recommended bitrates: 7.4 Mbps on a
            // 720p60 take, where YouTube asks for 7.5. It re-encodes whatever
            // it is given, so a leaner source is a second generation of loss.
            // A fixed CRF spends less per pixel as the detail spreads over
            // more of them, so the larger sizes land below YouTube's figures
            // — roughly on it at 1440p, 29 Mbps against 53 on a 4K segment.
            crf: 10,
            appearance: None,
            ffmpeg: None,
            plugin_build: None,
        }
    }
}

fn parse_args() -> Result<Option<Args>, String> {
    parse_args_from(std::env::args().skip(1))
}

/// Split from [`parse_args`] so the flag handling can be tested without a
/// process to hang it off.
///
/// A repeated flag keeps the LAST one, which falls out of assigning into
/// `args` as the loop goes and is what a person recalling a command line and
/// appending a new `--size` expects. Worth a test rather than left implicit:
/// the alternative failure is silent, keeping the earlier value while the
/// typed one looks like it took.
fn parse_args_from(raw: impl IntoIterator<Item = String>) -> Result<Option<Args>, String> {
    let mut args = Args::default();
    let mut raw = raw.into_iter();
    while let Some(arg) = raw.next() {
        let mut value = |name: &str| -> Result<String, String> {
            raw.next().ok_or_else(|| format!("{name} needs a value"))
        };
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                return Ok(None);
            }
            "-o" | "--out" => args.out = Some(value("--out")?),
            "-s" | "--size" => args.size = Some(parse_size(&value("--size")?)?),
            "--scale" => args.scale = Some(parse_number("--scale", &value("--scale")?)?),
            "--fps" => args.fps = parse_number("--fps", &value("--fps")?)?,
            "--start" => args.start = Some(parse_number("--start", &value("--start")?)?),
            "--lead" => args.lead = Some(parse_number("--lead", &value("--lead")?)?),
            "--end" => args.end = Some(parse_number("--end", &value("--end")?)?),
            "--tail" => {
                let tail: f64 = parse_number("--tail", &value("--tail")?)?;
                // A NaN or negative tail would reach the render's end and make
                // its frame count meaningless, as the Tail field's sanitize says.
                if !(tail.is_finite() && tail >= 0.0) {
                    return Err(format!("--tail: {tail} is not a length of time"));
                }
                args.tail = Some(tail);
            }
            "--encoder" => args.encoder = Some(parse_encoder(&value("--encoder")?)?),
            "--crf" => args.crf = parse_number::<f64>("--crf", &value("--crf")?)? as u32,
            "--appearance" => args.appearance = Some(value("--appearance")?),
            "--ffmpeg" => args.ffmpeg = Some(value("--ffmpeg")?),
            "--plugin-build" => args.plugin_build = Some(value("--plugin-build")?),
            other if other.starts_with('-') => {
                return Err(format!("unknown option {other:?} (--help for the list)"))
            }
            other => args.take = Some(other.to_string()),
        }
    }
    Ok(Some(args))
}

/// The `--encoder` names, which are the Video pane's choices in lower case.
fn parse_encoder(text: &str) -> Result<VideoEncoder, String> {
    match text {
        "x264" => Ok(VideoEncoder::X264),
        "hardware" => Ok(VideoEncoder::Hardware),
        _ => Err(format!("--encoder: {text:?} is not x264 or hardware")),
    }
}

fn parse_number<T: std::str::FromStr>(name: &str, text: &str) -> Result<T, String> {
    text.parse().map_err(|_| format!("{name}: {text:?} is not a number"))
}

fn parse_size(text: &str) -> Result<[u32; 2], String> {
    let (w, h) = text
        .split_once(['x', 'X', '*'])
        .ok_or_else(|| format!("--size: expected WxH, got {text:?}"))?;
    Ok([parse_number("--size", w)?, parse_number("--size", h)?])
}

/// The pixels a render lands on: `--size` if it was given, otherwise the take's
/// own frame at the resolution it was composed for.
///
/// BOTH halves come out of the take, and that is the point — the frame decides
/// the shape and `short_edge` decides how big, and they are the same two things
/// the Video pane's Aspect and Output size rows set. A plain
/// `harmonigraph-offline take.take` therefore reproduces what was previewed,
/// which is what makes re-rendering a take by hand to change one unrelated flag
/// safe: changing `--fps` on its own must not also take a 4K take back down to
/// 1080. A take with no look is refused before this (`render::appearance_for`).
fn output_size(size: Option<[u32; 2]>, config: &harmonigraph_ui::RenderConfig) -> [u32; 2] {
    size.unwrap_or_else(|| config.frame.pixels(config.short_edge))
}

/// Where the video starts, in take time.
///
/// Take times are song positions (a take starts at the host's transport
/// position and runs on with its own audio), so time zero is the song's
/// start and not the record button's. A passage played from a minute into the
/// arrangement was captured from 60-odd seconds, and rendering from zero opens
/// the video with a minute of empty lattice — nothing was recorded there to
/// draw. That is the bug this exists to fix, reported against a take whose
/// recording begins at 5.48s.
///
/// So the anchor is where the RECORDING begins, not where the song does, and
/// not where the first note lands: a take can carry sound without any MIDI at
/// all, and anchoring to notes would send that case back to song zero. The
/// take's first event serves, since arming writes a full parameter snapshot
/// whether or not anything is played; recorded audio contributes its own start
/// too, and the earliest of them wins.
///
/// `lead` then backs off from that point, for a beat of stillness before the
/// music. It is empty frame by construction — nothing was captured before the
/// recording started — which is why it defaults to none and is a choice rather
/// than a correction.
///
/// `--start` overrides, and stays absolute: it answers "where in the song",
/// which is what you want when skipping to a passage, and it is the only way
/// back to opening at song zero (`--start 0`).
fn start_of_render(explicit: Option<f64>, capture_start: Option<f64>, lead: f64) -> f64 {
    match (explicit, capture_start) {
        (Some(start), _) => start,
        // An empty take: no events, no audio, nothing to anchor to.
        (None, None) => 0.0,
        (None, Some(capture)) => (capture - lead.max(0.0)).max(0.0),
    }
}

/// Where the render stops when `--end` does not say.
///
/// The last event plus the tail (`--tail`, else the look's Tail), so releases finish
/// fading and the roll clears instead of the video cutting mid-decay — and
/// never before the soundtrack runs out, because a video that stops while the
/// music is still playing is a bug, where one that holds a second of settled
/// picture is a fade.
///
/// Beside [`start_of_render`] rather than inline in `export`, and for the same
/// reason: it is a policy with four ways through it, and a policy that only
/// exists inside a function nothing can call is a policy nothing can test.
fn end_of_render(explicit: Option<f64>, events_end: f64, tail: f64, audio_end: Option<f64>) -> f64 {
    explicit.unwrap_or_else(|| {
        let visual = events_end + tail;
        audio_end.map_or(visual, |audio| visual.max(audio))
    })
}

/// Whether an explicit `--size` composes the frame the take was dialed in at.
///
/// Compares shape, not pixels: `--size` is how you render the same picture
/// larger, and 3840x2160 is the same picture as 1920x1080. A ratio that
/// disagrees is a different composition — the split falls elsewhere and the
/// lattice camera exposes a different amount of the board — so the render
/// stops matching the preview it was framed in. Half a percent of tolerance
/// covers rounding an odd ratio onto even pixels (21:9 at 1080 is 2520x1080,
/// which is 2.333 against 2.334).
fn size_matches_frame(size: [u32; 2], frame: &harmonigraph_ui::RenderFrame) -> bool {
    let asked = size[0] as f64 / size[1].max(1) as f64;
    let framed = frame.aspect_w.max(1) as f64 / frame.aspect_h.max(1) as f64;
    (asked - framed).abs() <= framed * 0.005
}

/// The warning for a render the plugin of another build queued: the video is
/// drawn by this binary's code, so it may not be the picture the editor
/// shows (PR #340). The render goes ahead. The tag names a commit, so two
/// builds of one commit from different source pass as the same.
fn build_mismatch(own: &str, plugin: Option<&str>) -> Option<String> {
    // A tag is `<branch> @<sha>`: one commit is one build, whichever branch.
    let commit = |tag: &str| tag.rsplit_once(" @").map_or(tag, |(_, sha)| sha).to_owned();
    let plugin = plugin.filter(|plugin| commit(plugin) != commit(own))?;
    Some(format!(
        "{WARNING_PREFIX}this renderer is build {own}, but the plugin that queued \
         the export is build {plugin}, so the video may not draw what the editor \
         shows; a host still running the plugin from before a load needs its audio \
         engine deactivated and reactivated"
    ))
}

/// What is wrong with the take itself, one line per fact, in the order a
/// person should hear it: a failed recording, then a hole in its note history,
/// then a file cut off mid-record (Yan, 2026-11-27).
///
/// A `Vec` of warnings and no `Result`: nothing about how the recording went
/// refuses a take. Refusing belongs to [`Take::read`](harmonigraph_take::Take::read)
/// — a bad version, a corrupt line, no header — and to
/// [`render::appearance_for`] — no look to draw it in — because those are takes
/// nothing can be drawn from.
///
/// Missing note history used to refuse here, which was the recording path
/// disagreeing with itself: the gap is written precisely so the roll can draw
/// the hole (`observed_until`), and then the renderer declined to draw it. The
/// surviving records are still the truth about what was played, and #712 makes
/// them a video with a warning on it rather than no video at all. Nothing is
/// invented to fill the hole — no fabricated notes, no guessed durations.
fn take_warnings(take_path: &str, take: &harmonigraph_take::Take) -> Vec<String> {
    let mut warnings = Vec::new();
    if take.failed {
        warnings.push(format!(
            "{WARNING_PREFIX}{take_path}: the recording failed (lost records, lost input, or \
             the plugin removed mid-take) — rendering the records that survived."
        ));
    }
    if let Some(gap) = take.gap() {
        warnings.push(format!(
            "{WARNING_PREFIX}{take_path}: note history {}..={} is missing — rendering \
             the records that survived, so notes may be missing or drawn short. \
             Nothing is invented to fill the hole.",
            gap.first, gap.last
        ));
    }
    if take.truncated {
        warnings.push(format!(
            "{WARNING_PREFIX}{take_path} ends mid-record — the recording was cut off \
             mid-write, as by a crash. Rendering the {} events that survived.",
            take.notes().count()
        ));
    }
    warnings
}

fn run(build_tag: &str) -> Result<(), String> {
    let Some(args) = parse_args()? else { return Ok(()) };
    // First, so a take or look that this build cannot read, which another
    // build's plugin may have written, still says which builds met.
    if let Some(warning) = build_mismatch(build_tag, args.plugin_build.as_deref()) {
        eprintln!("{warning}");
    }
    export(args)
}

fn export(args: Args) -> Result<(), String> {
    // The whole run, so the summary's total covers reading the take, decoding
    // the audio and the encoder's backlog as well as
    // the loop — everything between typing the command and having the file.
    let began = std::time::Instant::now();
    let take_path = args.take.ok_or("no take file given (--help for usage)")?;
    let mut take = harmonigraph_take::Take::read(&take_path).map_err(|e| e.to_string())?;
    let replacement = args
        .appearance
        .as_ref()
        .map(|path| std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}")))
        .transpose()?;
    // Ahead of anything the command line can complain about, so the take's own
    // trouble leads the warnings its export job's row shows, after the build's.
    for warning in take_warnings(&take_path, &take) {
        eprintln!("{warning}");
    }

    // The frame the take was composed for in the Video pane. The offline
    // render defaults its size and layout to this, so a plain `harmonigraph-offline
    // take.take` reproduces exactly what was previewed; --appearance and --size
    // explicitly override it.
    let (mut appearance, warnings) = render::appearance_for(&take, replacement.as_deref())?;
    for warning in warnings {
        eprintln!("{warning}");
    }
    let frame = appearance.render.frame;
    let size = output_size(args.size, &appearance.render);
    // An explicit --size at a different aspect renders a DIFFERENT picture
    // from the one the take was framed in — nothing letterboxes or crops to
    // reconcile them, the layout simply recomposes at the pixels it is given.
    // It stays legal (rendering a take at a new shape on purpose is a real
    // thing to want), but silently is how you end up with a tall composition
    // in a wide video and no idea which setting did it.
    if args.size.is_some() && !size_matches_frame(size, &frame) {
        let [w, h] = size;
        eprintln!(
            "{WARNING_PREFIX}--size {w}x{h} is not the {}:{} this take was framed at — \
             the picture is recomposed to fit, not letterboxed. Drop --size to \
             render the frame as previewed.",
            frame.aspect_w, frame.aspect_h
        );
    }

    // The WAV the take recorded, beside the take file, if any.
    let audio_path = take
        .header
        .audio_file
        .as_ref()
        .map(|name| {
            std::path::Path::new(&take_path)
                .parent()
                .unwrap_or(std::path::Path::new("."))
                .join(name)
        })
        .filter(|path| path.is_file());

    if take.header.audio_file.is_some() && audio_path.is_none() {
        // A missing recording would otherwise produce a silent render with
        // no spectrum and no explanation.
        eprintln!(
            "{WARNING_PREFIX}take names {:?} but it is not beside the take",
            take.header.audio_file.as_deref().unwrap_or_default()
        );
    }
    let mut audio = audio_path.as_deref().map(crate::wav::read).transpose()?;
    if let (Some(path), Some(audio)) = (&audio_path, audio.as_ref().filter(|a| a.unfinished)) {
        eprintln!(
            "{WARNING_PREFIX}{}: its header was never finished, by a quit mid-take or a \
             finalization that failed; it holds {:.1} s of whole frames",
            path.display(),
            audio.seconds()
        );
    }

    let audio_start = take.audio_start.unwrap_or(0.0);

    let events_end = take.duration();
    let end = end_of_render(
        args.end,
        events_end,
        args.tail.unwrap_or(appearance.render.tail),
        audio.as_ref().map(|a| audio_start + a.seconds()),
    );
    let scale = args.scale.unwrap_or_else(|| default_scale(size));
    let lead = args.lead.unwrap_or(0.0);
    // Where the recording begins: its first event, or the start of its own
    // audio if that came first (an audio part can be captured before anything
    // is played, and a take may carry no notes at all).
    let capture_start = match (take.first_event(), take.audio_start) {
        (Some(event), Some(audio)) => Some(event.min(audio)),
        (only, None) => only,
        (None, only) => only,
    };
    let start = start_of_render(args.start, capture_start, lead);
    if Settings::count(start, end, args.fps) == 0 {
        return Err(format!(
            "nothing to render: the start ({start:.2}s) is at or past the end ({end:.2}s)"
        ));
    }

    // Here rather than in `render` because they read the take.
    // Auto-frame updates `appearance.render.frame.split` and strips recorded
    // pan/zoom from `take.params` before `Layout` and `Replay` are built.
    fit::apply_lattice(&mut take, size, start, end, &mut appearance);
    let layout = Layout::split(appearance.render.frame.lattice, appearance.render.frame.split);
    let settings =
        Settings { layout, size, pixels_per_point: scale, fps: args.fps, start, end, audio_start };
    fit::apply(
        appearance.render.pitch_range,
        &take,
        audio.as_mut(),
        &settings,
        &mut appearance.spectrum,
    )?;

    let out = args.out.unwrap_or_else(|| {
        std::path::Path::new(&take_path).with_extension("mp4").display().to_string()
    });
    let out = std::path::PathBuf::from(out);
    let audio_offset = start - audio_start;
    let total = settings.frame_count();
    let mut sink = Sink::create(
        &out,
        &VideoOptions {
            size,
            fps: args.fps,
            audio: audio_path.as_deref(),
            frames: total,
            encoder: args.encoder.unwrap_or(appearance.render.encoder),
            crf: args.crf,
            ffmpeg: args.ffmpeg.as_deref(),
            audio_offset,
        },
    )?;
    // Only a video has an archive copy: a PNG sequence or raw stream is
    // already the material one would be made from.
    let archive = (appearance.render.archive && matches!(sink, Sink::Video { .. }))
        .then(|| harmonigraph_take::render::archive_path(&out));
    // One bar over both encodes: the archive pass is as long again in frames,
    // and a bar that sat full through it would read as a hang.
    let progress_total = if archive.is_some() { total * 2 } else { total };

    let [w, h] = size;
    // The take's own length: `duration()` is where it ENDS on the host's
    // transport, so a take armed partway into the song would count the song
    // before it too.
    let length = (take.duration() - capture_start.unwrap_or(0.0)).max(0.0);
    eprintln!(
        "{take_path}: {length:.1}s take -> {total} frames at {} fps, {w}x{h} @ {scale:.2}x -> {}",
        args.fps,
        out.display(),
    );
    eprintln!("{}", RenderProgress { done: 0, total: progress_total });
    // Progress on one rewritten line; renders are long enough that silence
    // reads as a hang.
    //
    // `done` is frames FINISHED: encoded, for a video, where frames handed to
    // ffmpeg are not that (see `sink::Encoded`), and written for the sinks
    // with no encoder behind them. Those change every frame, hence the period.
    let mut shown = (0u64, std::time::Instant::now());
    let mut written = 0u64;
    let mut report = |done: u64| {
        written = done;
        if done != shown.0 && (done == progress_total || shown.1.elapsed() >= PROGRESS_PERIOD) {
            eprint!("\r{progress}", progress = RenderProgress { done, total: progress_total });
            shown = (done, std::time::Instant::now());
        }
    };
    let mut replay = Replay::new(take);
    let mut pushed = 0u64;
    let rendered = render::render(&mut replay, audio.as_mut(), &settings, appearance, |frame| {
        let next = sink.push(frame)?;
        pushed += 1;
        report(sink.encoded().unwrap_or(pushed));
        Ok(next)
    });
    // Always close stdin, drain progress and reap ffmpeg, even if drawing or
    // writing failed. Its exit status is usually more useful than a pipe error.
    let finished = sink.finish(&mut report);
    eprintln!();
    let stages = match (rendered, finished) {
        (Ok(stages), Ok(())) => stages,
        (Err(render), Err(finish)) => return Err(format!("{finish}; rendering failed: {render}")),
        (Err(error), Ok(())) | (Ok(_), Err(error)) => return Err(error),
    };

    // Asked of the take's length and not of what the replay delivered: a
    // record in the last frame's interval, or at the end itself as the
    // reader's release of held notes is, is never delivered and cuts nothing.
    if events_end > end {
        eprintln!(
            "note: stopped at {end:.2}s with events still to come — \
             raise --end (or drop it to render the whole take)"
        );
    }
    // `finish` held the video's count to `total`.
    eprintln!("done: {total} frames -> {}", out.display());
    // Where the time went. Printed for every export rather than behind a flag:
    // a number nobody asked for is what makes the next question askable, and
    // the alternative is that the tool's cost stays unattributed exactly as
    // long as nobody remembers the flag exists (#895, stream B). Before the
    // archive pass, whose time is its own line rather than a gap in this one.
    eprintln!("{}", stages.summary(began.elapsed()));
    if matches!(out.extension().and_then(|e| e.to_str()), Some("rgba") | Some("raw")) {
        eprintln!(
            "  encode with: ffmpeg -f rawvideo -pix_fmt rgba -s {w}x{h} -r {} -i {} out.mp4",
            args.fps,
            out.display()
        );
    }
    // After the video, which is the export: a copy that fails leaves it whole
    // and says why on the export job's row, as a warning.
    if let Some(archive) = &archive {
        let began = std::time::Instant::now();
        match sink::archive(&out, archive, args.ffmpeg.as_deref(), total, |count| {
            report(total + count)
        }) {
            Ok(()) => eprintln!(
                "\narchive: {} in {:.1}s",
                archive.display(),
                began.elapsed().as_secs_f64()
            ),
            Err(error) => eprintln!("\n{WARNING_PREFIX}no archive copy: {error}"),
        }
    }
    // Always publish the encoder's final count, even inside the reporting period.
    eprintln!("{}", RenderProgress { done: written, total: progress_total });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Through CLI parsing, files, output selection and the real render loop:
    /// replacing appearance must draw exactly what recording it would draw.
    #[test]
    fn appearance_files_replace_recorded_output_and_picture_together() {
        let directory =
            std::env::temp_dir().join(format!("appearance-export-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let take_path = directory.join("recorded.take");
        let replacement_path = directory.join("replacement.ron");
        let mut recorded = harmonigraph_ui::AppearanceDocument::default();
        recorded.camera.cabinet_scale = 0.7;
        recorded.view.max_sevens = 3;
        recorded.spectrum.low_midi = 40.5;
        recorded.spectrum.roll_thickness = 1.75;
        recorded.render.short_edge = 180;
        recorded.render.frame.aspect_w = 16;
        recorded.render.frame.aspect_h = 9;
        let write_take = |appearance: &harmonigraph_ui::AppearanceDocument| {
            harmonigraph_take::Writer::create(
                &take_path,
                &harmonigraph_take::Header {
                    appearance: Some(appearance.serialize()),
                    ..Default::default()
                },
            )
            .unwrap()
            .flush()
            .unwrap();
        };
        let draw = |name: &str, extra: &[&str]| {
            let out = directory.join(format!("{name}.png"));
            let mut raw = vec![
                take_path.display().to_string(),
                "--out".into(),
                out.display().to_string(),
                "--start".into(),
                "0".into(),
                "--end".into(),
                "0.1".into(),
                "--fps".into(),
                "10".into(),
            ];
            raw.extend(extra.iter().map(|arg| (*arg).to_string()));
            let args = parse_args_from(raw).unwrap().unwrap();
            match export(args) {
                Ok(()) => Some(
                    image::open(directory.join(format!("{name}-00000.png"))).unwrap().into_rgba8(),
                ),
                Err(err) if err.contains("no usable GPU adapter") => {
                    eprintln!("skipping: {err}");
                    None
                }
                Err(err) => panic!("{err}"),
            }
        };
        write_take(&recorded);
        let Some(original) = draw("recorded", &[]) else {
            std::fs::remove_dir_all(directory).unwrap();
            return;
        };
        assert_eq!(original.dimensions(), (320, 180));
        let mut replacement = recorded.clone();
        replacement.camera.cabinet_scale = 0.9;
        replacement.view.max_sevens = 1;
        replacement.spectrum.low_midi = 45.0;
        replacement.spectrum.roll_thickness = 0.5;
        replacement.render.frame.aspect_w = 1;
        replacement.render.frame.aspect_h = 1;
        replacement.render.short_edge = 256;
        replacement.render.frame.lattice = harmonigraph_ui::LatticeSide::Bottom;
        std::fs::write(&replacement_path, replacement.serialize()).unwrap();
        let replacement_path = replacement_path.to_str().unwrap();
        let overridden = draw("overridden", &["--appearance", replacement_path]).unwrap();
        assert_eq!(overridden.dimensions(), (256, 256));
        let mut control = recorded.clone();
        control.render = replacement.render.clone();
        write_take(&control);
        let control = draw("same_output_recorded_look", &[]).unwrap();
        assert_eq!(control.dimensions(), overridden.dimensions());
        assert_ne!(control, overridden, "the replacement's visual settings must reach the picture");
        write_take(&replacement);
        assert_eq!(overridden, draw("rerecorded", &[]).unwrap());
        let explicit =
            draw("explicit", &["--appearance", replacement_path, "--size", "160x120"]).unwrap();
        assert_eq!(explicit.dimensions(), (160, 120));
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn size_accepts_the_forms_people_actually_type() {
        assert_eq!(parse_size("1920x1080").unwrap(), [1920, 1080]);
        assert_eq!(parse_size("3840X2160").unwrap(), [3840, 2160]);
        assert!(parse_size("1920").is_err());
        assert!(parse_size("widexhigh").is_err());
    }

    /// The default zoom has to keep the UI's proportions across output
    /// sizes — a 4K render with 1080p-sized text would look like a
    /// screenshot of a much bigger window.
    #[test]
    fn default_scale_keeps_the_ui_the_same_relative_size() {
        let points_across = |size: [u32; 2]| size[0] as f32 / default_scale(size);
        assert!((points_across([1920, 1080]) - points_across([3840, 2160])).abs() < 1.0);
        for width in [320, 640, 1280, 1920, 3840, 7680] {
            assert!((points_across([width, width * 9 / 16]) - 1280.0).abs() < 0.01);
        }
    }

    fn frame(aspect_w: u32, aspect_h: u32) -> harmonigraph_ui::RenderFrame {
        harmonigraph_ui::RenderFrame { aspect_w, aspect_h, ..Default::default() }
    }

    /// At a short edge the test chooses rather than the Output size control's
    /// default, which is a look retuned with the rest of it and says nothing
    /// about how a frame is sized.
    #[test]
    fn the_short_edge_lands_where_asked_with_even_dimensions() {
        let sz = |w, h| frame(w, h).pixels(1080);
        assert_eq!(sz(16, 9), [1920, 1080]);
        assert_eq!(sz(9, 16), [1080, 1920]);
        assert_eq!(sz(1, 1), [1080, 1080]);
        // A non-integer ratio still comes out even (ffmpeg requires it).
        let [w, h] = sz(21, 9);
        assert_eq!(h, 1080);
        assert!(w % 2 == 0 && h % 2 == 0, "{w}x{h} not even");
    }

    /// Re-rendering a take by hand honours the Output size it was composed at.
    ///
    /// The take carries `short_edge` (the Video pane's Output size row) exactly
    /// as it carries the frame. Both automatic and plain command-line renders
    /// read it from the captured appearance — and a renderer that reads the frame but defaults the resolution
    /// takes a 4K take back down to 1080 with no flag saying so.
    #[test]
    fn a_plain_command_line_renders_at_the_resolution_the_take_was_composed_at() {
        let config = harmonigraph_ui::RenderConfig {
            frame: frame(9, 16),
            short_edge: 2160,
            ..Default::default()
        };
        assert_eq!(output_size(None, &config), [2160, 3840]);

        // An explicit --size still wins: it is the override, and the warning
        // about an aspect it does not match is aimed at exactly that case.
        assert_eq!(output_size(Some([1280, 720]), &config), [1280, 720]);

        // A take with no blob at all falls back to the config's own defaults,
        // both halves together.
        let bare = harmonigraph_ui::RenderConfig::default();
        assert_eq!(output_size(None, &bare), bare.frame.pixels(bare.short_edge));
    }

    /// A repeated flag keeps the last, the way every CLI a person types at
    /// behaves — so a second `--size` on the end of a recalled command line
    /// replaces the first rather than erroring or, worse, silently keeping the
    /// earlier one.
    #[test]
    fn a_repeated_size_keeps_the_last_one() {
        let parse = |flags: &[&str]| {
            parse_args_from(flags.iter().map(|s| s.to_string()))
                .expect("flags parse")
                .expect("not --help")
                .size
        };
        assert_eq!(parse(&["--size", "1920x1080", "--size", "3840x2160"]), Some([3840, 2160]));
        // Across other flags, and across the two spellings.
        assert_eq!(
            parse(&["--size", "1080x1920", "--fps", "30", "-s", "2560x1440"]),
            Some([2560, 1440])
        );
        // And with nothing after it, the only one stands.
        assert_eq!(parse(&["--size", "1080x1920", "--fps", "30"]), Some([1080, 1920]));
    }

    /// The render opens where the RECORDING did, wherever in the song that
    /// falls — the bug being that take times are song positions, so a
    /// passage played from a minute in used to open on a minute of empty
    /// lattice.
    #[test]
    fn the_render_starts_where_the_recording_did() {
        // The take that prompted this: captured from 5.48s of song time.
        assert!((start_of_render(None, Some(5.48), 0.0) - 5.48).abs() < 1e-9);
        // A lead backs off from there, into frame that is empty by
        // construction — nothing was captured before the take began.
        assert!((start_of_render(None, Some(5.48), 2.0) - 3.48).abs() < 1e-9);
        // ...but never past song zero, which has no frames behind it.
        assert_eq!(start_of_render(None, Some(0.2), 1.0), 0.0);
        assert_eq!(start_of_render(None, Some(0.0), 0.0), 0.0);
        // A negative lead would push the start PAST the capture point and clip
        // the opening, so it is treated as none.
        assert!((start_of_render(None, Some(5.48), -2.0) - 5.48).abs() < 1e-9);
        // An empty take: nothing to anchor to.
        assert_eq!(start_of_render(None, None, 1.0), 0.0);
    }

    /// `--start` is absolute song position and outranks the lead — the only
    /// way back to opening at song zero, and what you want when skipping to a
    /// passage rather than trimming the run-up to one.
    #[test]
    fn an_explicit_start_beats_the_lead() {
        assert_eq!(start_of_render(Some(0.0), Some(5.48), 1.0), 0.0);
        assert_eq!(start_of_render(Some(30.0), Some(5.48), 1.0), 30.0);
        // Including when there are no notes to anchor to.
        assert_eq!(start_of_render(Some(12.0), None, 1.0), 12.0);
    }

    /// The default end waits for BOTH the picture and the sound, whichever
    /// finishes last.
    ///
    /// The tail is the visual half: a note released on the last beat is still
    /// fading, and the roll still has it on screen. The soundtrack is the other
    /// half and is the one that used to be missed — a take whose recording runs
    /// past its last note (a pedal, a reverb tail, or simply the transport left
    /// rolling) would have had its sound cut off by a video that ended with the
    /// notes.
    #[test]
    fn the_render_ends_after_both_the_last_release_and_the_soundtrack() {
        // No audio at all: the last event plus the tail.
        assert_eq!(end_of_render(None, 30.0, 2.0, None), 32.0);
        // A soundtrack that outlasts the picture holds the render open...
        assert_eq!(end_of_render(None, 30.0, 2.0, Some(40.0)), 40.0);
        // ...and one that stops first does not cut the fade short.
        assert_eq!(end_of_render(None, 30.0, 2.0, Some(31.0)), 32.0);
        // --end outranks both, including cutting a take short on purpose...
        assert_eq!(end_of_render(Some(10.0), 30.0, 2.0, Some(40.0)), 10.0);
        // ...and including 0, which `frame_count() == 0` then refuses by name
        // rather than quietly falling back to the whole take.
        assert_eq!(end_of_render(Some(0.0), 30.0, 2.0, None), 0.0);
    }

    /// A tail that is not a length of time is refused at the flag rather than
    /// reaching the render's end as a NaN frame count or a cut before the last
    /// note.
    #[test]
    fn a_tail_that_is_not_a_length_is_refused() {
        let parse = |tail: &str| parse_args_from(["--tail".into(), tail.to_string()]);
        for bad in ["NaN", "inf", "-1"] {
            assert!(parse(bad).is_err(), "--tail {bad}");
        }
        assert_eq!(parse("0").unwrap().unwrap().tail, Some(0.0));
    }

    /// `--encoder` takes the two names the help lists and refuses anything
    /// else, rather than exporting through an encoder nobody asked for.
    #[test]
    fn the_encoder_flag_takes_x264_or_hardware() {
        let parse = |name: &str| parse_args_from(["--encoder".into(), name.to_string()]);
        assert_eq!(parse("x264").unwrap().unwrap().encoder, Some(VideoEncoder::X264));
        assert_eq!(parse("hardware").unwrap().unwrap().encoder, Some(VideoEncoder::Hardware));
        assert!(parse("videotoolbox").is_err());
        assert_eq!(parse_args_from(Vec::<String>::new()).unwrap().unwrap().encoder, None);
    }

    /// `--start 0` has to survive parsing as a REQUEST, not as the absence of
    /// one: if it collapsed to the default the flag would silently do the
    /// opposite of what it says, since the default is now nonzero.
    #[test]
    fn start_zero_is_distinguishable_from_no_start() {
        let parse = |flags: &[&str]| {
            parse_args_from(flags.iter().map(|s| s.to_string())).unwrap().unwrap().start
        };
        assert_eq!(parse(&["--start", "0"]), Some(0.0));
        assert_eq!(parse(&["--fps", "30"]), None);
    }

    /// A renderer told the plugin's build checks it against its own (#1928 B):
    /// another commit is a warning naming both tags, which the export's row
    /// keeps; the same commit on any branch, or a render nobody queued, says
    /// nothing. `harmonigraph-plugin`'s `tests/take_warning.rs` runs the flag
    /// through the binary.
    #[test]
    fn a_renderer_of_another_build_than_the_plugin_says_so() {
        let warning = build_mismatch("tape @89abcde", Some("main @1234567"))
            .expect("another build passed unseen");
        assert!(warning.starts_with(WARNING_PREFIX), "{warning}");
        assert!(
            warning.contains("tape @89abcde") && warning.contains("main @1234567"),
            "{warning}"
        );
        assert_eq!(build_mismatch("main @1234567", Some("main @1234567")), None);
        assert_eq!(build_mismatch("tape @1234567", Some("main @1234567")), None, "one commit");
        assert_eq!(build_mismatch("main @1234567", None), None);
    }

    #[test]
    fn separate_audio_replacement_flags_are_rejected() {
        for flag in ["-a", "--audio", "--align"] {
            let result =
                parse_args_from(["recorded.take", flag, "replacement.wav"].map(str::to_owned));
            let Err(error) = result else { panic!("accepted retired flag {flag}") };
            assert!(error.contains("unknown option") && error.contains(flag), "{error}");
        }
    }

    /// The warning fires on a different SHAPE and stays quiet for a bigger
    /// render of the same one — otherwise every 4K render nags.
    #[test]
    fn a_size_at_the_frames_own_aspect_is_not_a_mismatch() {
        for short in [1080, 1440, 2160] {
            for (w, h) in [(16, 9), (9, 16), (1, 1), (21, 9)] {
                let f = frame(w, h);
                let size = f.pixels(short);
                assert!(size_matches_frame(size, &f), "{w}:{h} at {short} read as a mismatch");
            }
        }
        // The default Options string this replaced, against a portrait frame:
        // the case that shipped a wide video from a tall preview.
        assert!(!size_matches_frame([1920, 1080], &frame(9, 16)));
        assert!(!size_matches_frame([1920, 1080], &frame(1, 1)));
        assert!(!size_matches_frame([1080, 1080], &frame(16, 9)));
    }

    /// #712's acceptance behaviour: a take that lost part of its note history
    /// is exported with a warning instead of refused.
    ///
    /// The fixture has its hole for the RIGHT reason: a `Gap` record carrying
    /// a lost publication range, the same record the roll draws its hole from,
    /// and the one `Take::gap` reads. A fixture that reached this through a
    /// truncated last line, or through a `Take::default()` with an event
    /// poked in, would warn for a reason the recording path does not produce.
    /// The same take failed after its gap then warns of both, failure first.
    ///
    /// Both notes are asserted present afterwards, because "render the
    /// surviving data with gaps" is the other half of the decision: not
    /// refusing is worth nothing if the surviving records are dropped too.
    #[test]
    fn a_take_missing_note_history_is_exported_with_a_warning() {
        use harmonigraph_core::canonical::PublicationGap;
        use harmonigraph_take::{CanonicalRecord, Header, NoteKind, NoteRecord, Record, Take};

        let note = |t: f64, note: u8| {
            let event =
                NoteRecord { t, note, kind: NoteKind::On { velocity: 0.8 }, ..Default::default() };
            Record::Canonical(CanonicalRecord::Delta(event.into()))
        };
        let gap = Record::Canonical(CanonicalRecord::Gap(
            PublicationGap { time: 0.4, through: 0.9, first: 6, last: 8 }.into(),
        ));
        let run = Record::Run(harmonigraph_take::RunRecord::default());
        let header = Header {
            appearance: Some(harmonigraph_ui::AppearanceDocument::default().serialize()),
            ..Default::default()
        };
        let lines = [Record::Header(header), run, note(0.2, 60), gap, note(1.2, 64)];
        let encoded = lines
            .iter()
            .map(|record| ron::to_string(record).unwrap())
            .collect::<Vec<_>>()
            .join("\n");

        let take = Take::parse(std::io::Cursor::new(&encoded)).unwrap();
        let gap = take.gap().expect("a Gap record is the take's hole");
        assert_eq!((gap.first, gap.last), (6, 8));

        let warnings = take_warnings("take-1.take", &take);
        assert_eq!(warnings.len(), 1, "one warning, and no refusal: {warnings:?}");
        // The prefix `harmonigraph-record`'s `follow` keeps an export job's
        // warnings by: a format contract between the two binaries.
        assert!(warnings[0].starts_with(WARNING_PREFIX), "{}", warnings[0]);
        assert!(warnings[0].contains("6..=8"), "the lost range is named: {}", warnings[0]);
        assert!(!warnings[0].contains("PublicationFull"), "{}", warnings[0]);

        let played: Vec<u8> = take.notes().map(|n| n.note).collect();
        assert_eq!(played, [60, 64], "the records either side of the hole still render");

        // The same take failed after its gap: each fact on its own line, the
        // failure first, rather than the gap's line standing for both.
        let marker = ron::to_string(&Record::Incomplete(Default::default())).unwrap();
        let failed = Take::parse(std::io::Cursor::new(format!("{encoded}\n{marker}"))).unwrap();
        let warnings = take_warnings("take-1.take", &failed);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings[0].contains("the recording failed"), "{}", warnings[0]);
        assert!(warnings[1].contains("6..=8"), "{}", warnings[1]);
    }

    /// Both new export options reach the rendered pixels through `export()`:
    /// `frame_notes` moves the exported camera/split over recorded pan/zoom
    /// params, and `hide_db_numbers` omits the dB labels from the rendered frame.
    #[test]
    fn auto_frame_and_hide_db_numbers_reach_exported_frames() {
        use harmonigraph_take::{
            CanonicalRecord, Header, NoteKind, NoteRecord, ParamRecord, Record, RunRecord,
        };
        use harmonigraph_ui::params::ParamKey;

        let directory =
            std::env::temp_dir().join(format!("video-export-options-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let take_path = directory.join("piece.take");
        let mut base = harmonigraph_ui::AppearanceDocument::default();
        base.render.short_edge = 180;
        base.render.frame.aspect_w = 16;
        base.render.frame.aspect_h = 9;
        base.render.frame.split = 0.5;
        base.spectrum.roll_fraction = 0.5;
        base.render.hide_db_numbers = false;

        let write_take = |path: &std::path::Path, distance: f32| {
            let lines = [
                Record::Header(Header { appearance: Some(base.serialize()), ..Default::default() }),
                Record::Run(RunRecord::default()),
                Record::Param(ParamRecord {
                    t: 0.0,
                    id: ParamKey::CameraDistance.id().into(),
                    value: distance,
                }),
                Record::Param(ParamRecord {
                    t: 0.0,
                    id: ParamKey::CameraPanX.id().into(),
                    value: 8.0,
                }),
                Record::Param(ParamRecord {
                    t: 0.0,
                    id: ParamKey::CameraPanY.id().into(),
                    value: 6.0,
                }),
                Record::Canonical(CanonicalRecord::Delta(
                    NoteRecord {
                        t: 0.0,
                        note: 60,
                        kind: NoteKind::On { velocity: 0.8 },
                        ..Default::default()
                    }
                    .into(),
                )),
                Record::Canonical(CanonicalRecord::Delta(
                    NoteRecord {
                        t: 0.0,
                        note: 67,
                        kind: NoteKind::On { velocity: 0.8 },
                        ..Default::default()
                    }
                    .into(),
                )),
            ];
            let encoded =
                lines.iter().map(|r| ron::to_string(r).unwrap()).collect::<Vec<_>>().join("\n");
            std::fs::write(path, encoded).unwrap();
        };
        write_take(&take_path, 24.0);
        let near_take_path = directory.join("piece-near.take");
        write_take(&near_take_path, 4.0);

        let render_with =
            |name: &str,
             path: &std::path::Path,
             appearance: &harmonigraph_ui::AppearanceDocument| {
                let look = directory.join(format!("{name}.ron"));
                std::fs::write(&look, appearance.serialize()).unwrap();
                let out = directory.join(format!("{name}.png"));
                let args = parse_args_from([
                    path.display().to_string(),
                    "--appearance".into(),
                    look.display().to_string(),
                    "--out".into(),
                    out.display().to_string(),
                    "--start".into(),
                    "0".into(),
                    "--end".into(),
                    "0.1".into(),
                    "--fps".into(),
                    "10".into(),
                ])
                .unwrap()
                .unwrap();
                match export(args) {
                    Ok(()) => Some(
                        image::open(directory.join(format!("{name}-00000.png")))
                            .unwrap()
                            .into_rgba8(),
                    ),
                    Err(err) if err.contains("no usable GPU adapter") => None,
                    Err(err) => panic!("{err}"),
                }
            };

        let Some(baseline) = render_with("baseline", &take_path, &base) else {
            std::fs::remove_dir_all(directory).unwrap();
            return;
        };
        let mut framed_look = base.clone();
        framed_look.render.frame_notes = true;
        let framed = render_with("framed", &take_path, &framed_look).unwrap();
        let framed_near = render_with("framed-near", &near_take_path, &framed_look).unwrap();
        assert!(framed != baseline, "frame_notes must change the exported framing");
        assert!(
            framed == framed_near,
            "frame_notes must override recorded camera distance regardless of the take's zoom"
        );

        let mut no_db_look = base.clone();
        no_db_look.render.hide_db_numbers = true;
        let no_db = render_with("no_db", &take_path, &no_db_look).unwrap();
        assert!(no_db != baseline, "hide_db_numbers must change the exported spectrum");
        std::fs::remove_dir_all(directory).unwrap();
    }
}
