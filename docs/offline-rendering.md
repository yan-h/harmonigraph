# Making a video without recording your screen

The visualization is deterministic in `(note events, parameters, view, camera)` and the frame times it is stepped through.
It carries state from frame to frame (glow levels, colour memory, drift), but nothing in the draw path consults a wall clock or a random number generator.
So the picture does not have to be produced at the same speed as the music —
you can record the *inputs* once and render the *output* later, as slowly as the GPU needs, at any frame rate and any resolution.

That is the whole idea:

```
   arm "Record take" in the Video pane, play the piece once
                    │
                    ├──> take-<stamp>.take   what the plugin saw
                    └──> take-<stamp>.wav    the captured audio
                    │
                    ▼
        harmonigraph-offline take.take --out piece.mp4
                    │
                    ▼
               piece.mp4  (exact CFR, any size, audio muxed)
```

The notes are placed on the take's own recorded audio, so they line up with no offset to work out.

Nothing is captured from a screen, so nothing is limited by your monitor, your refresh rate, or whether a window was in front.

## The short version

```sh
# 1. In Bitwig: arm "Record take" (Video pane) and play the piece;
#    the take ends when the transport stops.
#    The take captures the selected Main or Sidechain audio as its soundtrack.
# 2. Render:
cargo build --release -p harmonigraph-plugin   # builds the renderer too
./target/release/harmonigraph-offline ~/Music/"Harmonigraph Takes"/take-2026-08-25_14-32-08.take \
    --out piece.mp4 \
    --size 3840x2160
```

## Saved appearance

Takes use format v9 and carry a version-1 appearance document captured when recording is armed.
It contains camera, view, spectrum and the whole video configuration;
dock layout, selected editor page, the Spiral's framing and other workspace settings stay in the editor save.
Automatic export uses that recorded appearance, including the captured Aspect and Output size.
In **Exports**, **Queue last take** and **Queue paths** capture the appearance the **Appearance** row selects (**Recorded** or **Current**),
with the current Video output settings and dimensions.
Under **Recorded** only Output size, Tail, Encoder and Archive copy are the current ones:
each take keeps the rest of the look it was recorded with, its frame (aspect, lattice side and split) included.
The Video pane refuses a take recorded without a look, with the reason in the export list.
Camera movement is recorded through host parameters;
see [What is and isn't captured](#what-is-and-isnt-captured).

For an explicit replacement file:

```sh
./read-plugin-state --appearance project.bwproject > appearance.ron
./target/release/harmonigraph-offline piece.take --appearance appearance.ron --out piece.mp4
# Or synthesize a look without a DAW project:
cargo run -p harmonigraph-ui --example appearance -- min_sevens=-1 max_sevens=1 > appearance.ron
```

Save the Bitwig project before extracting its appearance; the window may stay open.
The extraction command requires exactly one editor appearance;
multiple editor instances are reported instead of concatenated into an invalid file.
`--appearance` takes a standalone appearance document, not an enclosing editor save.
It replaces the recorded document completely;
`--size` and other explicit output flags retain their precedence.

Editor saves below version 7 are refused whole and a fresh instance opens at defaults, with a console message.
Take formats before v9 are refused with a version error and must be recorded again;
there is no converter.
An unreadable or unsupported selected appearance document refuses the export with an error on stderr.
A valid replacement overrides the recorded document completely.
A take with no recorded appearance is refused unless `--appearance` gives one, as the Video pane's export refuses it under **Recorded**;
every take writer records one.
Missing settings groups use their normal defaults.
A key this build does not read, such as a retired setting, costs that setting alone and is not saved again;
an export names each one in a `warning:` line.
Lattice steps are fixed at one world unit.
Old appearance files' `spacing` keys are ignored without discarding their other settings;
custom-spacing looks are lost,
and the appearance generator rejects new `spacing=` input.
Camera,
zoom and label controls remain available.
The retired **Playhead** spectrogram mode and `--playhead` flag are no longer supported.
An editor blob naming `Playhead` loses that setting, as the persistence-contract skill sets out for a dropped variant.
An appearance naming it is refused whole, and offline export reports the failure and refuses the export.
No older format is migrated.

## Audio input memory

The renderer reads uncompressed WAV input through bounded decoding buffers.
Frame analysis advances through the render window using the same bounded history as the live analyzer.
A long source therefore does not require a decoded copy of the whole file in memory.
Notes, spectrogram columns and the encoder have their own storage costs.
See [the input design and measurements](offline-audio-input.md) for the scope and measured limits.

## Pass 1 — recording a take

### From the DAW

**Turn on "Record take" in the Video pane, then play the piece.** That's it.
You do not have to export, and you do not have to do anything differently from how you'd play it anyway.

Takes are written to `~/Music/Harmonigraph Takes/take-<stamp>.take`, where the stamp is the UTC calendar date and time the recording started —
`take-2026-08-25_14-32-08.take` —
so the directory sorts chronologically by name.
A second take inside the same second gets `_1`, `_2`.
(`LATTICE_TAKE_DIR` overrides the directory).
The status line under the toggle says whether the take is waiting for playback, recording or paused, and how many events have landed.
Once you stop it says `finishing…` until the take is sealed, then clears:
the video's progress and outcome are on its export row under Render.

The plugin also writes a WAV beside the take —
always, with nothing to tick —
so the render gets its spectrum and its soundtrack with no separate bounce and nothing to point at.
It records whichever **Audio input** is selected on the Analyzer settings tab:
Main, or the host-routed Sidechain.
An unrouted Sidechain records silence and never falls back to Main.
The catch is placement:
audio has to reach the selected input —
put the device after the instrument or on a bus for Main, or route the wanted signal to its sidechain.

The WAV is 32-bit float, exactly as the input arrives, and it carries the take time of its first sample —
so arming part-way into a song still lines the sound up with the picture, in both the spectrum and the muxed track.

Three things to know:

- **Nothing is recorded until the transport rolls.** A take starts at the *transport position*,
and the notes after that follow the audio recorded with them,
so notes and audio line up automatically —
no offset to work out, across a pause too.
While the transport is stopped the status line says so.
- **The look is captured when you arm**, from what is on screen at that
moment.
(You can override it at render time with `--appearance`.)
- **The device has to receive both the notes and the selected audio input.**
The notes drive the lattice, and the WAV recorded from Main or Sidechain drives the spectrum and soundtrack in the automatic render.
A device on a pure note track records silence unless the wanted audio is routed to its sidechain.
Manual renders use this same captured WAV.

> **Why a button and not automatic.** The first version armed itself when
> nice-plug reported `ProcessMode::Offline`, on the theory that exporting
> audio should also export a take. Bitwig disproved it: an export produced
> a take with parameter values, 37 `AllOff`s and *no notes*, while the
> lattice visibly lit up the whole time. Both can only be true if the pass
> carrying the notes wasn't the pass flagged offline — the host runs a
> short offline probe and then renders in realtime mode. Recording is
> explicit now, and works in any process mode.

#### Does this work during an audio export?

Yes.
Recording is not gated on the host's process mode —
if Record take is on and the transport is moving, the take is captured, offline render or not.
**Finish recording** is *Transport stop* by default, so the video renders itself when the export finishes.

Two subtleties are what make it land on the right file.

A host reporting `playing` records immediately.
A stopped host records when its position advances by the previous callback's duration,
with an inclusive tolerance of 50% either way for timing and position-reporting variation.
At 48 kHz with 64-frame callbacks,
that means a forward step from 0.667 to 2 ms.
The first stopped observation only seeds the comparison;
a discontinuous jump updates that history without writing parameters, configuration or audio.
Some hosts report `playing = false` throughout an offline render,
so continuous stopped progress still records.

A manual scrub inside that same interval is indistinguishable from one export callback:
it records one block.
Repeated accepted tiny scrubs each add one block.
A larger forward/back scrub before playback contributes nothing and leaves the take armed.

Bitwig restores the playhead the moment an export finishes, which lands in the plugin as one backward block with the transport stopped:
it records nothing, so the export the take holds is not followed by a fragment of the song's start.
Under *Transport stop* the 0.4 s of stillness that follows ends the take,
including after just one accepted callback,
and without waiting for a note.

A jump while playing, back or forward, records on under every trigger but *Loop end*:
the next block continues the take's one WAV, so the video runs on through the jump without a gap.
A looped take renders all its loops, one after another, as one video;
to render only the last, give `--start`.
Under *Loop end* a backward jump after accepted forward progress — the loop wrapping — ends the take instead.
Playing hosts retain a 50 ms backward jitter allowance for loop detection.

#### Rendering automatically when the take ends

A finished take always renders:
the plugin runs `harmonigraph-offline` itself and writes the video next to the take.
There is nothing to enable, and no field for the renderer's path —
it uses the copy `load-plugin.sh` installs, and the audio it muxes and analyzes is the take's own recording.
What you do choose is **when** a take counts as finished, in the **Finish recording** row below.

The video's size comes from **Aspect ratio** and **Output size (px)** in the Frame section, which the renderer reads from the appearance the plugin hands it (the plugin passes no `--size`).
There is no field for raw renderer flags:
there was one, defaulting to `--size 1920x1080`, and since the renderer reads `--size` *after* resolving the take's frame it outranked every Aspect but 16:9 —
a 9:16 frame previewed tall and rendered wide.
The flags it could reach are all reachable by running the renderer on the take by hand, which has completion, `--help`, and real error messages.

The Video preview scales spectral shadows with the output frame and follows audio time during a faster-than-realtime bounce,
so shadow width stays representative of the export.
So does spectrogram duration under **Scrolling**;
under **Fit video**, the fresh choice, the export spans the render's own length while the preview keeps the Analyzer's history span.
Under **Frequency range** → **Fit piece**, also the fresh choice, the renderer analyzes the soundtrack the frames will analyze once before the first frame,
about 0.9 s at Fast and 2.9 s at Precise for a 98 s take,
and draws the whole video at the range the pitches it lit and the notes the video draws fill (a source hidden with Show left out), at least two octaves, whatever the Analyzer's range,
while the preview keeps the range as dialled.
A render run by hand prints the range it drew, and the dialled one, before the progress line;
the Video pane's export row keeps only warnings, and the video's frequency markings show the range.
Under **Auto-frame on export**, beside **Frame notes** in Frame, the renderer similarly scans every shown note in the take under each moment's recorded tuning before the first frame, fits the lattice camera pan, zoom and frame split to them at the opening angle, and holds that pan and zoom in place of recorded pan/zoom automation while keeping yaw, pitch and projection;
the preview keeps the framing as dialled.
Under **Hide dB numbers**, in Render, both the Video preview and exported videos omit the Analyzer's dB level numbers while keeping the dB grid lines.
The display can skip ahead between updates during a fast bounce;
it does not need to draw every video frame to preserve those proportions.

**Finish recording** has four settings:

| setting | what ends the take |
|---|---|
| Manually | you switch Record take off — predictable, and it works however the transport behaves |
| Transport stop | the transport stays stopped for 0.4 s after something was recorded; recording disarms at the same moment. A jump records on |
| Loop end | one arranger-loop pass, ending when the loop wraps: the first jump back after the take has moved forward, a scrub back included, with up to 50 ms of backward movement while playing ignored. A forward seek records on. With no jump back, it waits for a disarm |
| At bar | the transport plays through the bar set beside it, ending there. A rewind or forward seek records on, so a scrub back and a replay renders every attempt, end to end |

*Transport stop* is what makes **exporting audio produce a video with nothing further to click**:
arm Record take, export, and both files land together.

**Tail**, under Render, is how long the video runs past the last recorded note or automation so releases finish fading — 0 s fresh (#1472).
The video never ends before the recorded audio does,
so a Tail of 0 ends an export's video at its range end rather than a few silent seconds past it.
A take recorded under *Loop end* honours it like any other (#1677).
A note still held when the take ends is released there, so the Tail fades it and counts from the take's end (#1803):
its own release sounds after the last recorded block, as a host's releases do when the transport stops, and the take does not hold it.
The renderer reads the Tail from the look it draws with —
the recorded one, or the current one on a queued export —
and `--tail` overrides it.

**Encoder**, under Render, picks the H.264 encoder ffmpeg runs, read the same way and overridden by `--encoder x264|hardware`.
The picture is the same either way.
**x264** encodes at `--crf` (10) with grain tuning, which keeps the spectrogram's noise floor from flickering at each keyframe.
**Hardware**, the fresh choice (#1475), is the Mac's VideoToolbox encoder at constant quality 88 on its 0-100 scale (#1561),
with no B-frames and no grain tuning.
It replaced a bitrate scaled to the frame, 60 Mb/s at 1440p60, which it matches in SSIM for a file a fifth smaller.
A machine with no hardware encoder fails the export and says so rather than falling back to Apple's slower software encoder,
and so does an Intel Mac, whose encoder has no constant-quality mode.

At 1440p the encoder is what an export waits on, whichever it is.
On an M5 Pro an 82.6 s video at 2560x1440@60 took 40-42 s end to end through x264 and 30.1 s through the hardware encoder,
for 548 MB against 527;
a denser 88.4 s one took 46-48 s against 32.4 s, for 650 MB against 818.
x264 keeps about fifteen of the eighteen cores busy for that time, the hardware encoder about two.
Those are timed at the priority the plugin launches the renderer with.
A shell held to utility QoS, as an agent session started from a LaunchAgent with no `ProcessType` is, ran the same x264 export in 176 s,
which is the likely source of the 90.2 s this section used to give;
the hardware figure reads the same either way.
The hardware encoder runs at about 155 fps there, the same given ready-made YUV as given RGBA to convert,
so converting colour on the GPU would not shorten an export;
and with one encode engine on the chip, two encodes at once are no faster than one.
The overlap of drawing and readback below shortens a PNG sequence or a raw stream;
under either encoder the drawing finishes ahead of it.

ffmpeg is found automatically —
on `PATH`, then in the usual install locations.
This matters more than it sounds:
a macOS app launched from Finder gets a `PATH` of `/usr/bin:/bin:/usr/sbin:/sbin`, with no Homebrew in it, so a plugin-launched render would otherwise fail with "install ffmpeg" on a machine that has ffmpeg.
Override with `--ffmpeg /path` when running the renderer by hand, or set `LATTICE_FFMPEG`.

The render runs on its own thread and never touches the audio thread or the GUI, so a long one does not hold up the DAW.
Each export gets a row under Render, named for its video, with a progress bar while it runs.
A failed row shows the renderer's own error, and a finished one each distinct warning it printed, one per line —
the only place you'll see them, since a plugin has no terminal.

Every build of the plugin package builds the renderer as well, and `./load-plugin.sh` installs it alongside the plugin to `~/Library/Application Support/Harmonigraph/harmonigraph-offline`, so a completed build installs a matching pair.
A host still running the plugin from before a load can still queue an export to the new renderer, so the renderer warns on that export's row when the plugin that queued it is another build (#1936).

Note the ordering:
the render is launched by the *writer thread*, right after it closes the file.
That is the only point that knows the take is actually complete on disk.

### From the standalone harness (no DAW)

```sh
LATTICE_TAKE=/tmp/piece.take cargo run --release -p harmonigraph-standalone
```

Records every note the harness sees —
the mock progression, a MIDI keyboard, or the DAW over an IAC bus —
plus any parameter you move.
The harness's audio is a mock synth and is not recorded, so these takes render without a soundtrack.
Record in the plugin to capture audio alongside the notes.

## Pass 2 — rendering

```sh
harmonigraph-offline <take> [options]
```

The flags worth knowing (`--help` lists them all):

| flag | what it does |
|---|---|
| `--out` | `.mp4`/`.mov`/`.mkv` → ffmpeg; `.png` → numbered stills; `.rgba` → raw |
| `--size` | output pixels, e.g. `3840x2160`; default is the take's own aspect and Output size, whose fresh short edge is 1440 |
| `--scale` | pixels per point: how large point-sized details (shadows, hairlines, insets) draw against the frame; text sizes with its pane |
| `--fps` | default 60 |
| `--lead` | extra empty frame before the recording starts; default 0 |
| `--start` / `--end` / `--tail` | trim; `--start` is an absolute song position, `--tail` the run-out after the last note, the appearance's **Tail** by default |
| `--encoder` | `x264` or `hardware` — the appearance's **Encoder**, Hardware fresh; `--crf` applies to x264 only |
| `--appearance` | use a different look than the one in the take |

### Where the video starts

Take times are **song positions**: a take starts at the host's transport position, and runs on with its own audio,
so time zero is the song's start, not the record button's.
After a pause, a loop wrap or a seek the notes follow the audio rather than the playhead,
so a `--start` or `--end` read off the DAW's timeline drifts by any parked block the take recorded,
and past a loop wrap or seek it is the audio's own position.
Play a passage from a minute into the arrangement and its first note lands at 60-odd seconds —
so a render from zero opens with a minute of empty lattice, however little silence you heard before playing.

The render therefore begins **where the recording did**, wherever in the song that falls.
Nothing exists before that point —
no events, no audio —
so everything it trims was guaranteed empty.
The anchor is the take's first event, and arming writes a full parameter snapshot whether or not anything is played, so a take carrying sound but **no MIDI at all** anchors correctly too;
recorded audio contributes its own start as well, and the earliest wins.

`--lead` adds stillness *before* that, per render.
Default 0 because the run-up you actually played is already in the video —
the lead is a taste, not a correction, and it is empty frame by construction.

`--start` still means an absolute song position and outranks the lead:
use it to skip *to* a passage, or `--start 0` to open at song zero.

A take played from song zero is unaffected either way —
the recording already begins at the start, so there is nothing to trim.

`--size` is a *size*, not a shape.
Left off, it takes the aspect and short edge the take was framed at —
fresh 1440, so 16:9 renders 2560x1440 and 9:16 renders 1440x2560. Given a different aspect it does not letterbox or crop:
the layout recomposes at whatever pixels it is handed, so the split falls elsewhere and the lattice camera exposes a different amount of the board.
That is a legitimate thing to ask for, so it is allowed, but it renders a different picture from the preview and the renderer says so.

`--scale` is the one that isn't obvious.
It is pixels per point, and text sizes with its pane,
so at a given `--size` it scales point-sized details such as shadows, hairlines and insets relative to the frame, and not the text;
`--size` alone sets how many pixels there are.
The default puts 1280 points across the frame at any output resolution, as the Video preview does.

The spectrogram and roll scroll past a fixed now-line.
Under **Scrolling** they span the Analyzer's history;
under **Fit video**, the fresh choice, that span is the render's own length, capped at 10 minutes.

Rendering is faster than realtime on an M-series Mac: an 82.6 s video at 2560x1440@60 took 40-42 s through x264 and 30.1 s through the hardware encoder on an M5 Pro, so a five-minute piece is a coffee, not an afternoon.

Every export ends with a line saying where that time went, here from an early export (#903), when x264 ran its `slow` preset and the encoder was the bottleneck:

```
timing: a 5442-frame export in 774.6 s, 718.9 s of it drawing at 7.6 fps — ui+tess 5.54 ms/frame (4%), submit 7.20 ms/frame (5%), readback 20.79 ms/frame (16%), emit 98.47 ms/frame (75%)
```

`ui+tess` is everything on the CPU before the GPU hears about the frame, `submit` is handing the frame's commands over, `readback` is blocked waiting for the GPU and unpacking the result, and `emit` is handing the pixels to ffmpeg — which blocks once the encoder is behind, so a large `emit` share means the encoder is the bottleneck rather than the picture.
The GPU draws each frame while the CPU builds and submits the next one and emits the one before,
so `readback` is only the drawing those did not cover, and a large `readback` share means the GPU is the bottleneck.
The shares are of the drawing clock;
the gap between it and the total is setup plus the encoder's backlog after the last frame.

### Archive copy

With the appearance's **Archive copy** on, as it is fresh, a video export also writes `<name>-archive.mp4` beside it:
the finished video re-encoded to AV1 (SVT-AV1, preset 6, CRF 28) with its soundtrack copied as it is.
At 2560x1440@60 it is about a fourteenth of the video's size, and it encodes at about 0.6 s per second of video, after the video and on the same progress bar.
It is for keeping once the video is uploaded, not for uploading:
YouTube's upload guidance names only H.264, and the copy has already lost a little that a re-encode would add to.
It needs an ffmpeg with `libsvtav1`, which Homebrew's has;
a copy that fails is removed and reported as a warning, and the video still saves.
Cancelling during the copy cancels the export, video included.
The copy's chroma position reads unspecified, because AV1 in MP4 cannot say "centred";
macOS plays AV1 natively only on M3 and later.
`docs/intent/video-export.md` has the measurements behind the settings.

## Recorded audio

The renderer uses the WAV the take's header names, beside the `.take` file, for both spectrum analysis and the soundtrack;
keep it beside the `.take` file when moving a take.
If the named WAV is missing, the renderer warns and exports without audio or spectrum.
Separate-WAV replacement is no longer supported;
`-a` and `--audio` are rejected as unknown options.

The take's first `Run` gives its WAV's first sample a song time, so sound and picture align without an offset to work out.
A take with no `Run` recorded nothing and reads empty; manual alignment overrides are no longer supported.

## Layouts

Offline rendering does **not** reproduce the plugin's dock.
It composes its own picture —
no tab bars, no settings columns, and whatever proportions suit the piece.

Export uses the captured or overridden appearance's **Lattice placement** and **Proportion** (unless **Auto-frame on export** fits the split to the take's notes),
through the same `Layout::split` as the Video preview.
Left, Right, Top and Bottom remain available,
alongside aspect, resolution and every Analyzer orientation.
Nothing infers Analyzer orientation from the output aspect.
The `--layout` presets and `--dump-layout` are retired;
old invocations fail visibly.
Editor panes, saved dock layouts and the captured Video frame are unaffected.
Internal pixel fixtures and scratch look prototypes still compose a single pane through the offline test harness.

## What is and isn't captured

**Captured:** every note event with its own sub-frame timestamp (so a 60 fps render is not quantized to 60 fps —
envelopes start where they actually started), per-note tuning and MPE bends, the five camera parameters a take records over time, the tuning configuration at each change, and the view/camera/spectrum settings, Note fade and the Pitch color range among them, as they stood when the take was armed.

**Captured alongside the notes:** the selected analysis input as 32-bit float, aligned to them.

**Camera movement is captured through its five host parameters** (yaw, pitch, distance and the two pan axes).
Dragging or navigating the lattice, and choosing a camera preset, writes those parameters, so a take records the move like any other automation and the export replays it.
Every take records the camera at its start.
Recorded camera movement also overrides replacement camera movement during replay, unless **Auto-frame on export** is on, which replaces recorded camera pan and zoom with the whole-take fit while keeping yaw, pitch and projection;
camera projection remains part of the selected appearance.

**Not captured:** anything else you click mid-piece.

## Why not just record the plugin window?

That was investigated first;
see [`docs/window-recording.md`](window-recording.md).
Short version:
it needs a vendored `egui-baseview` patch to get a copyable surface and a reachable device, and even then it is capped by live frame pacing —
the plugin repaints on demand, not at a fixed rate, so a frame-counting recorder drifts against the music.
Offline replay sidesteps all of it, and this route needs no patch at all:
the fonts, the panes and the lattice's paint callback all work the same off a plain `egui_wgpu::Renderer` as they do in the DAW.

## Crates

- `harmonigraph-take` — the take format. Line-oriented RON, appendable,
flushed once per batch of records so an interrupted export still renders everything up to its last flushed batch.
Deliberately tiny:
it is linked into the plugin.
- `harmonigraph-record` — the recording end. The audio thread's ring
producers, the writer thread that turns them into a take, and the subprocess driver that runs `harmonigraph-offline` on a finished one.
Sits beside the format crate rather than inside it because recording is a different job from reading:
audio-thread rings, transport handling and a subprocess driver, none of which reading a take should have to link.
- `harmonigraph-offline` — the renderer. Headless wgpu device, egui driven by
synthesized input, frames read back and piped to ffmpeg.
A library: its binary is a thin `main` in `harmonigraph-plugin`, so a plugin build always builds the renderer of its commit (#1954).

Determinism is tested, but the test is narrower than the property:
`render.rs` renders the same take twice and asserts the frames are byte-identical, at 320x200 with an explicit test composition, ten frames of one second.
If it ever fails, something time- or machine-dependent has entered the draw path.

The test is still narrower than the property, so treat it as a tripwire on the pipeline rather than a guarantee about a real export.
What it cannot see is a tie:
its take is three chords on one channel with no two voices sharing a pitch class, so nothing in it exercises the case where two voices light one node and something has to choose between them.
That blind spot is what let issue #135 —
a hash map's per-map iteration order deciding a doubled node's color, and so its pixels —
live in shipped renders while this stayed green.

#135 is fixed (the tracker's collections are ordered, not hashed), and what guards it now is a set of unit tests on those collections' iteration order rather than this render.
That is deliberate:
a hash map can always come back sorted, so an end-to-end render is at best a probabilistic detector of one, while asserting key order over a few hundred keys fails with probability 1.
