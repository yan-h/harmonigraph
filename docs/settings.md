# Settings guide

The Settings column's tabs run from the pictures to the editor:
**Tuning** sets intervals and temperaments;
under CLAP it also configures adaptive tuning and each connected Tune instance.
**Lattice** and **Analyzer** hold everything their pictures draw, down to light and shadow.
**Mappings** holds the color tables and note intensity mappings every picture shares.
**Video** records takes, frames the exported Lattice and Analyzer, chooses the spectrogram timeline and render trigger, and starts or reruns export.
**System** holds rendering cost and the editor's own interface.
**Console** is the editor's log.

| Tab | What you will find |
| --- | --- |
| Tuning | Lattice tuning and temperaments, note matching, retuning engine and saved maps, adaptive tuning and connected tuning sources. |
| Lattice | **View**: camera, seventh layers. Independent sections for **Note layers**, **Octave layout**, **Note animation**, **Note labels**, **Audio ring**, **Idle lattice**, **Note bloom**, **Background glow**, **Glow pattern**, **Glow material**, and **Shadows**. |
| Analyzer | **Spectrogram**: pitch/time softness, Watercolor, Scales or Stars texture. **MIDI ribbons**: width, held-note extension, note names and bloom. **Tape harmony**: Tape mode's row of small lattices, one per section of the song as the tracks shown play it, and the Detail and Span its sections are cut by. **View**: dock, spectrum edge, shared frequency range, axis label scale and history, spectrum outline. **Analysis**: audio input, frequency resolution, level mapping and tilt, live response. **Shadows**: the **Note surround** around MIDI ribbons and Spiral dots, and the label shadow. |
| Mappings | MIDI note colors by pitch and audio colors by level, with separate ranges and previews. **MIDI note intensity** maps velocity, gain, pressure and timbre to opacity or thickness. |
| Video | Record take, output frame and size, history mode, re-rendering, and an interactive composition preview. |
| System | **Editor and exports**: lattice resolution and spectrogram time sampling. **Editor only**: frame rate (a fraction of the display's) and performance overlay; interface scale, interface lightness, tint and accent colors, tab-bar visibility and layout reset. |
| Console | The log, the held-note count and Clear. When a restore loses something, such as saved editor settings this build refuses or a field or parameter it cannot read, the editor opens on this tab with the reason. |

Settings opens on Tuning in a fresh workspace.
Tabs that do not fit the column move, from the right, into a trailing overflow menu.
Every section heading folds its section, and folds are remembered.
A section whose feature can be switched off (Spectrogram, MIDI ribbons, Tape harmony) carries the switch in front of its name;
off, the section is its heading alone, dimmed and with no fold arrow.
A switch turns on a feature or a mode (a section of settings, or how notes are tuned or read, or what a click does: Meantone, Learn, Decode fifths, Edit shape on lattice);
a checkbox is every other on/off: an option inside a feature, one thing to show or include, a child option under its parent, or a column that can be mixed (Retune and Show).
A checkbox that only enables or reveals a few rows under it (Show note names, Performance overlay) stays a checkbox: a switch needs a whole section or a mode.
Where both states have names, a two-option choice names them (Name at: Now-line or Onset).
Right-clicking the Lattice or Analyzer picture offers a link to its settings tab.
Each tab keeps a single owner for its controls.
Explanation lives in tooltips rather than in lines between the controls:
hover a bar, a choice or a button for what it does and what else it reaches,
and a section heading (Analysis, Audio level colors) for the scope every control under it shares.
The only text left inline is state the controls cannot show on their own:
a hidden audio ring's restoration instruction, a pending tuning change, a disabled glow effect's reason, a live readout.

## Finding a control

Lattice note geometry, animation, labels and light effects fold independently.
**Note layers** sits beside **Octave layout**;
**Audio ring** keeps restoration instructions when its width is zero.
**Octaves** divides the ring into 2–11 equal slices;
**Center pitch** sets the pitch at the top of every ring.
**Label size** also controls cross thickness.

Analyzer textures read in decision order:
choose **Style**, set **Texture mix**, then adjust **Motion**, **Appearance** and **Color response**,
with Stars' **Appearance** before their **Motion**, since their size and spacing matter more than how they drift.
For Stars, **Stars resolution** comes first among its controls in both pictures,
after Texture mix in the spectrogram and Material amount in the lattice,
at 75% by default and in quarters from 25%:
a ratio just below 100% saves almost nothing yet softens the stars nearly as much as 75%.
**Color pickup** follows brighter sound;
**Color release** retains color as sound fades.
Both use seconds, with zero responding immediately.

Detail folds such as **Source details** reopen closed with the editor.

## Combined controls

Related settings can be edited directly in diagrams:
drag a round handle.
The arrow keys leave a handle where it is;
the sliders beside the picture take exact values.
A fixed-width picture sits beside compact sliders with labels and value readouts.
The sliders remain independently editable:
drag a bar, double-click it to reset, or Cmd-click it (Ctrl-click on Windows and Linux) to type in the displayed units.

| Control | What the handles change |
| --- | --- |
| Ring threshold | The upper handle sets the opening threshold; the lower sets hysteresis. The white marker shows the effective closing threshold, including the small floor that prevents silent rings from staying latched. A zero opening threshold deliberately shows silent rings. |
| Drift | Point the vector along the direction of travel and drag outward for speed. Stars use a direction compass and keep their per-layer speeds. |
| Note fade | Move the endpoint horizontally for duration and the midpoint vertically for curve shape. |
| Cabinet depth axis | Point the endpoint along the depth axis; its distance from the origin sets the depth-step scale. |
| Softness | Move the bounding corner of the blur footprint: horizontally for time, vertically for pitch. |
| Response | The rising and falling curves have independent time handles. Zero is immediate; otherwise each handle marks one time constant, at 63% risen or 37% remaining. |
| Star layers (Per layer) | Choose Size, Spacing, Speed or Solid above the plot. Layers run left to right from the back, drawn underneath, to the front, drawn over it, and the Solo buttons count them the same way. Which one looks far is up to its values. Drag one layer's dot vertically, or press on the plot's empty space and drag a line across the layers to set every layer it spans onto it. The bar beside it spans the drawn layers: drag an end to stretch them all, or its middle to slide them. Size and spacing use a logarithmic vertical scale; the rest are linear. Star layers draws the first layers in order, so fewer layers leave out the front-most, and a layer left out keeps its values. |
| Shadows | Width, Darkness and Spread bars sit beside a rendered shadow around a sample shape. The sample is scaled to fit; the shadow on each drawn shape depends on its size and outline. |
| Interface tint and accent | Click the swatch button for a hue/amount picker using the interface's own color model. |
| Spectrum edge | Click one of four buttons forming a compact rectangle: Left and Right span both rows, with Top and Bottom stacked between them. |


## Condensed appearance controls

**Pitch softness** and **Time softness** set the spectrogram's single Gaussian blur.
The former Wide blur mix is fixed at its fresh value of zero;
the extra wide blur passes are removed.
Increase the softness axes for a broader field.
The balance of a close core and a separate broad haze is no longer independently adjustable.

**Pattern contrast** at zero turns the glow pattern off;
there is no separate None/Clouds choice.
**Stagger spread** at zero starts every slice simultaneously;
above zero, both ends start at the seam where the highest and lowest meet and sweep toward each other.
There is no Slice order choice: the Circular and Random stagger orders are removed.

Saved Wide blur mix keys and every lattice pickup key are ignored.
The retired pattern selector is ignored too,
so a previously bypassed pattern uses its saved contrast:
set contrast to zero to turn it off again.
A saved Slice order is ignored, the removed Simultaneous one included,
and draws the bidirectional sweep;
its spread and motion settings are kept.
There is no Lit slices first switch either:
the slices a note lights always appear first and leave in their turn,
and a saved setting is ignored.
Each of these saved keys opens the Console on a `persist dropped` line naming it.

## Note bloom

**Note bloom** is one shared control in **Lattice → Note bloom** and **Analyzer → MIDI ribbons**.
Changing either slider changes all three pictures it lights: the lattice, the MIDI ribbons and the Spiral's dots.
It runs from 0 (off) to 2×,
with 1× as the reference halo.
Bloom has no mapping of its own;
each note's bloom follows its Opacity.

## MIDI note intensity

On **Mappings → MIDI note intensity**,
below **Audio level colors**,
the **Opacity** and **Thickness** groups each hold their base and incoming mappings.
Use **Add mapping** to assign a source;
each source can affect several targets with an independent weight in each group.
The **Delete** button removes only that mapping;
adding it again starts at weight 1.
Every target starts at its base and adds the weighted contributions routed to it.
**Opacity base** applies even with every mapping off.
**Thickness base** applies too,
in multiples of the pane's reference width:
**Ribbon width** in the Analyzer and the MIDI layer width in the Lattice.
Its default of 0.989× starts at about that reference width;
0.5× starts at half of it.
A thickness contribution of 1 adds one such width;
a zero-width layer remains hidden.

| Source | Contribution before multiplying by its weight |
| --- | --- |
| Velocity | 0 to 1; full velocity adds one whole weight. |
| Pressure | 0 to 1; unpressed adds nothing and full pressure adds one whole weight. |
| Gain | Linear gain: silence adds nothing, unity (0 dB) adds one whole weight, and gain 2 (about +6 dB) adds twice the weight. Cuts add less but never subtract. |
| Timbre | −1 to +1: minimum subtracts one whole weight, center (0.5) adds nothing, and maximum adds one whole weight. |

Only timbre can reduce a target below its base.
The contributions are summed before the final limits:
opacity stays between 0 and 1,
and thickness between zero and **Thickness max** times its reference width.
An opacity base of 1 leaves no room for positive additions;
lower it to see velocity or pressure brighten the note.
Note-release fading still applies,
and the lattice's background node glow follows Opacity as the ink does,
shining as strongly as the node's most opaque slice,
but not Thickness.

The colored bands sit inside each standard base slider,
behind its label and value,
and share its value scale.
The bands have square left ends and rounded right ends.
Their colors match the weight slider fills;
each band shows that source's possible reach from the base.
The ranges keep the same colors when the pointer passes over them or a weight slider.
Striped ends mark clipping at zero or the target ceiling.
Gain's solid band ends at unity gain;
the dashed continuation shows that boosts can extend it farther.
These indicators show configured possibilities,
not a live note reading.
Lowering **Thickness max** also clamps **Thickness base** to that ceiling.

Old one-target-per-source routes and weights are dropped on load, each with a `persist dropped` line in the Console,
so those mappings must be added again.
Base values are retained.
A saved **Gain range** setting is ignored on load, with a `persist dropped` line in the Console.
Saved opacity bases above 1 are clamped to 1, with a `persist repaired` line in the Console.
Saved projects without **Thickness base** load it at its default of 0.989×.

## Layout and folding

The editor has three sections: Lattice, Analyzer, and Settings.
Analyzer and Spiral are alternative tabs in the same section.
The Analyzer tab's **Dock** setting places the Analyzer **Right** of or **Below** the Lattice;
each arrangement remembers its own divider sizes.
Settings stays to the right of the pictures.

Each section folds independently using its header arrow.
Click anywhere on its labelled rail to reopen it.
Folding a side-by-side section narrows the window;
folding a stacked picture shortens it while preserving the other picture's height.
Settings follows the available height.
When both stacked pictures are folded,
their rails move beside Settings for a compact settings-only layout.
Host minimum sizes or refused resize requests can make the open panes share the available space.

Drag the separators to resize visible sections.
Tabs and sections cannot be dragged into arbitrary arrangements.
**System → Reset layout** restores the default arrangement and unfolds everything.

On macOS the editor opens in a window of its own rather than in the host's,
so it stays on screen while another app is in front:
Bitwig takes its plugin windows off screen whenever it is in the background.
**System → Own window** turns this off, and the project remembers the choice.
The window floats above the host while the host is in front.
When another app comes forward, it goes just behind that app's windows and stays above the rest.
It stays in its own Space, so an app in a fullscreen Space does not show it.
It remembers where it was; its size is the editor size the project saves.
It grows to at most 8192 points a side, where the picture would stop following it.
Its close button closes the editor as the host's own control does.

## Folding the Analyzer

The arrows at the outer ends of the Analyzer's spectrum and history regions fold them independently.
Click a labelled rail to restore its region at its remembered size.
The spectrogram fold includes the piano roll and its note labels;
the Analyzer's tab-bar arrow still folds the whole pane and remembers both region states.

A region fold keeps its space inside the Analyzer, in every orientation and arrangement:
the open region widens into it, and the editor window and the other panes keep their sizes.
Folding the whole Analyzer is what gives its width back.
Restoring both regions brings back their previous split at the original spectrum position.
These folds are saved with the editor layout and do not change the Video preview or exported composition.
Hide tab bars hides their controls;
press Tab to show them again.
Hide tab bars is saved with the editor workspace and never in an appearance or take.
Tab takes priority over focus traversal except while editing text.

## Undo

Cmd-Z undoes the last edit to the look and Cmd-Shift-Z redoes it (Ctrl on other systems).
Camera movement, tuning and output are not part of the look, so undo leaves them as they are.
Note fade and the Pitch color range are part of the look:
an edit to either undoes like any other, and an export of the current look uses their values.
A drag, or one wheel or trackpad zoom of the Analyzer, is one edit.
The history lasts while the plugin is loaded, so closing and reopening the editor window keeps it,
and a drag the close cuts off is one edit.
Loading a project or preset, or undoing one in the host, replaces the settings and starts the history afresh,
unless this build refuses the saved settings whole (below its version floor, or a document or look it cannot read),
which leaves the settings and history as they were and opens the Console to say why.
A scroll or pinch anywhere in the window keeps a pending appearance edit open until the gesture settles,
so appearance changes made during the same scroll join that edit.
Scrolling a settings pane without changing an appearance creates no edit.

## Shared settings and dependencies

| Setting | Scope |
| --- | --- |
| Frequency range | Analyzer and Spiral views, and exports under Video → Frequency range → Dialled; does not limit which frequencies are analyzed. |
| Audio input, Frequency resolution | All audio views, including spectrogram history. They do not alter pass-through sound. |
| Spectrum level range | Analyzer height and lattice audio-ring levels. Audio colors, including the Spiral's, have a separate Level color range. |
| Live attack/release | Live Analyzer, Spiral and lattice audio rings. Spectrogram history keeps unsmoothed measurements. |
| Ring attack/release | Additional audio-ring smoothing after the shared live response. |
| History duration | MIDI ribbons and spectrogram; also Video history → Scrolling. Fit video (max 10 min) expands both histories to the render length, up to 10 minutes. |
| Octave layout | MIDI ring, audio ring and melody/bass marks. The layer stack controls their widths and visibility. |
| Note fade | MIDI slices, marks and labels, plus audio-ring visibility. Background glow has its own response. |
| Motion and starting pose | MIDI slices and marks ease smoothly from the selected starting offset and scale. |
| Fade-out delay | Holds a node's MIDI slices after its last note is released, before they sweep out. The released pitches' colour, the node glow, the marks and the note names' ink dim from white at the release regardless, so the node stands uncoloured through the wait. |
| Audio level colors | Shared palette; lattice rings substitute gray at Silent slice brightness for its quiet endpoint. |
| Glow pattern, material and breathing | Require nonzero Background glow reach and gain. Pattern varies the glow; material reshapes the result. Each effect retains its own settings when bypassed. |
| Lattice resolution, Spectrogram time step | Rendering quality/cost in the editor, preview and exports. Video output dimensions are separate. |
| Editor frame rate, interface scale, Hide tab bars | Editor only; exports run at 60 fps. The frame rate applies on macOS only. |

Fresh projects use **Fast** frequency resolution, captured from the DAW look in #1475:
a 6144-sample frame at 48 kHz read as sharply as a 4096-sample Hann window.
Each resolution is a length of time, so its frame doubles at 88.2 and 96 kHz and it looks and lags the same there as at 44.1 and 48 kHz, to within 9%.
Every resolution draws a partial at its own pitch;
Fast trades how sharply it resolves neighbouring pitches for response time,
and its wider peaks can lose low audio-ring fundamental wedges while their harmonics still light the pitch class.
The cutoff depends on the material.
**Silent slice brightness** lives in Note layers and colours silent MIDI octave slices on sounding or fading nodes,
plus the audio ring’s quiet endpoint.
Idle lattice positions use the separate label/cross brightness.

With the audio ring set to **Octave levels**,
**Pitch tolerance** sets how far neighboring frequencies can light a slice;
in **Spectrum** mode,
**Pitch span** sets the displayed range.
**Note match tolerance** on Tuning controls which MIDI pitches match lattice nodes and the Analyzer's off-lattice band.
Adaptive **Same-note tolerance** decides which onsets count as one context note.
These are three independent tolerances.

Tuning separates lattice pitch/temperaments,
note matching,
output **Note retuning**,
and connected **Tuning sources**.
**Pass through** leaves incoming note pitches unchanged while the lattice's display tuning still applies,
except that with Decode fifths on it draws the lattice-board's tuning (below).
**Tuning** puts the **Meantone** switch beside **Major third** and **Marvel** beside **Harmonic seventh**.
A linked interval shows its calculated value with a ↔ indicator;
in narrow panes its switch wraps below the interval.
Meantone makes syntonic-comma equivalents share a pitch and name without syntonic marks.
Marvel makes the harmonic seventh share the augmented sixth’s pitch and spelling (`A♯−2` from C with Marvel alone,
plain `A♯` with both links).
Typing,
dragging,
presets and Learn recognize temperaments automatically when their interval relationship is within 0.5¢,
then impose the relationship exactly.
Editing a linked interval independently recognizes or releases its link;
editing its generators keeps it following them.
Switching a link off keeps the currently displayed interval and stays off until a relevant tuning entry or sufficiently informative Learn result.
Learn leaves relationships without enough evidence unchanged.
The third and seventh ranges include every interval their links can derive,
so switching off a link does not clamp the pitch to an older slider limit.
There is no separate Auto setting.
The links are tuning, not part of the look:
undo leaves them alone.
The axes and links are plugin settings, not host parameters (#1756): nothing automates or maps them, and Bitwig's own undo does not cover them.
The plugin saves them with the project's tuning,
and saved links and recorded configurations are restored as saved,
without running recognition again.
The standalone app does not save them, and opens with both linked.
**Note retuning** holds the engine choice.
**Decode fifths** and the **Decoded fifth** have a section of their own, **Lattice-board**, between **Note matching** and **Note retuning**, which a fresh editor opens folded:
above the engines, so its switch stays put and everything it changes is drawn below it.
Decode fifths reads the MIDI of the [lattice-board](https://github.com/yan-h/lattice-board), a custom chain-of-fifths keyboard, and is to be left off for any other input.
It is one setting for the project, saved with the musical settings:
while it is on, every source with Retune on is decoded,
so a 12-TET or MPE track with Retune on is read as the board's encoding too.
A playing Lattice Map ignores the decoding,
so it changes nothing heard there and can stay on while Note retuning switches;
an empty map slot sounds the decoded chain.
While it is on, a lattice-board plugged into the Mac also lights its keys for every held note the lattice draws, from any track or the Tape:
the key nearest the note's sounding pitch in the Decoded fifth, sent in the board's own encoding, so a note a Lattice Map moved lights the key it sounds on.
Under Adaptive a note lights the key it was played on instead, when the board has that key:
a strip note can sound nearer its enharmonic neighbour's key than its own.
The board's firmware reads these, and a note whose nearest spelling the board lacks lights the nearest key it has.
There is nothing to route in Bitwig; the board may be plugged in or out at any time, and the Console says when it is found, missing or lost.
The Decoded fifth is the fifth a decoded source sounds its chain of fifths at wherever a Lattice Map is not tuning it.
Under Pass through with Decode fifths on the lattice is drawn in the board's tuning,
the Decoded fifth with Meantone linked,
in the editor and in a take:
**Tuning**'s Perfect fifth then shows and edits the Decoded fifth,
and the other intervals, their links and the Just and 12-TET presets are greyed,
since they edit saved intervals only Lattice Map and Adaptive draw.
Learn is suspended while Decode fifths is on.
Each engine's controls follow in a section of their own.
Adaptive tuning's **Keyboard** and **Context** are blocks,
open like the rest of the section.
With Decode fifths on, the section is a **Strip** block instead:
the strip's four columns and its wolf ("F C G D · wolf D–A"), a **Moved** line for how far following has moved it, the Position fifths' Fine and Coarse bars that set it (the same lanes the Lattice Map section's Position shows), **Follow spellings**, **Show strip dots** (the same setting as Show map dots), and the three resets (Silence reset, Reset context on stop, on loop / seek), which return the strip to the Position.
Follow spellings, on by default, moves the strip the fewest fifths that make a new note's fifths and minor thirds sound pure against the held notes, or the note just played, and leaves it where it is when they already do (D over a held F major moves it a fifth flat);
off, the strip stays where the Position puts it, so a piece plays the same from any bar.
The search's rows, Keyboard and the Context block are hidden there, since nothing reads them, with a line saying they return with Decode fifths off,
and the lattice draws Lattice Map's map marks on the strip's four columns.
A row is greyed while it shows a value in force, as Tuning's intervals are under Pass through, and hidden while it decides nothing.
The **Lattice Map** section starts with the saved map's number, its name field and a menu of rarer actions,
then **Show map dots**, **Edit shape on lattice**, **Undo shape edit** and **Duplicate as new map**,
then the **Position** offsets, one row per axis holding its Fine and Coarse bars side by side with the totals beneath, and **Follow harmony**.
With Follow harmony on,
its block shows the same settings as Adaptive's **Context**, except Weight per octave.
Pending map and tuning changes are reported at the end of the pane,
so a notice never moves a control being dragged.
**Tuning sources** appears only when connected tuning sources are available.
Host map-offset parameters explicitly name whole generator steps rather than tuning intervals.

Video keeps **Finish recording**, **Stop at bar**, **Clear display history** and **Clear on record** with Record take.
**Clear on record** automatically clears the live display history when arming Record take so the editor starts from the same empty picture an export draws;
exports always start empty either way.
Finishing a take starts rendering;
**Queue last take** in **Exports** renders the last take again with the selected look and the current video settings.
The **Appearance** row picks that look: **Recorded** (each take's own) or **Current**.
Under **Recorded** only Output size, Tail, Encoder and Archive copy are the current ones:
the take keeps the rest of the look it was recorded with.
A take recorded without a look is refused, with the reason in the export list.
**Output size (px)** shows the actual width and height for the chosen aspect ratio.
**Archive copy** also saves a small AV1 copy beside each video, to keep once the video is uploaded;
see [Archive copy](offline-rendering.md#archive-copy).
**Frame notes** pans and zooms the lattice onto the notes held or fading and up to 384 distinct pitches played since Clear display history or Clear label history, each at its node nearest the camera, and sizes the lattice's share of the frame to fit them,
so play the piece through first.
**Auto-frame on export**, beside it, runs that fit automatically when exporting over every shown note played in the take under each moment's recorded tuning, overriding recorded camera pan and zoom while keeping yaw, pitch and projection;
the preview continues to show your dialled framing.
**Hide dB numbers**, under Render, hides the Analyzer's dB level numbers in the Video preview and exported videos while keeping the dB grid lines;
the docked Analyzer always shows them.
Shift-drag either picture to an edge of the preview to arrange the pictures.
Drag either picture without Shift to navigate,
and scroll or pinch to zoom.
**Fit video (max 10 min)** changes exported history;
the preview continues to use live **History duration**.
**Frequency range** → **Fit piece**, the fresh choice, frames what the piece fills, anywhere from 20 Hz to 20 kHz, whatever the Analyzer's **Frequency range**:
every pitch the soundtrack lights a fifth of the way up its colours for half a second in all, and every recorded note, with a semitone to spare.
A band at either end that the spectrogram leaves dark is dropped.
The preview keeps showing the range as dialled.
**Dialled** draws the Analyzer's range as set, which is how to crop an export by hand.

## Specialist controls to reconsider

This is a code-based assessment of complexity and overlapping concepts,
not evidence of how often a setting is used.

| Candidate | Recommendation and tradeoff |
| --- | --- |
| Stagger, starting offset/scale | Best candidate for motion presets with an expandable custom section. Keep the current freedom until preferred presets are known. |
| Three shadow groups, each with width/darkness/spread | Prefer basic width/darkness and an expandable spread if the page still feels too long. |
| Ring hysteresis and extra attack/release | Keep available as advanced response controls: hysteresis prevents threshold flicker, while smoothing changes level motion. |
| Glow pattern, material and breathing | Pattern and material have their own folds; breathing stays with glow response. Consider presets if only a few combinations prove useful. |
| Lattice resolution above 100% | Candidate for removing costly supersampling if visual comparison shows no useful improvement. Existing range is retained. |
| Editor frame rate (the display's rate, or a half, third or quarter of it) and Frame breakdown | Candidates for simplifying the editor controls or moving diagnostics to Console. Neither is a video setting. |

The Spiral needs no separate settings page:
its frequency/level ranges,
analysis and colors are shared,
while pan and magnification are gestures.
Its remaining controls are drag to pan,
scroll/pinch to magnify,
and double-click to reset.

## Reading and entering values

- **%** measures a proportion or a position between named endpoints.
  Brightness runs from black at 0% to white at 100%, using perceptual lightness.
  Lattice gaps, cross length, background glow reach and lattice shadow width use the node radius as their reference.
  Held-note extension uses the spectrum region's depth.
- **×** measures a multiplier: label sizes, depth-layer size, bloom and background glow gain.
  Spectrogram time step measures effect-sample spacing in multiples of a displayed history column.
  The tooltip states the reference that 1× multiplies.
- **ms** measures short response and fade times;
  **s** measures longer spans such as history duration and adaptive silence reset.
- **¢** measures cents, with 100 cents per semitone;
  **st** measures semitones, **Hz/kHz** frequency, and **dB** level.
- **°** measures camera angles.
  Analyzer and Spiral shadow widths use screen points (**pt**), independent of pitch zoom.
- MIDI note numbers set pitch centers and color endpoints;
  **px** sets video size, **fps** labels the frame-rate limit, **dB/oct** sets spectrum tilt, and adaptive delay is measured in host buffers.
- Layer, octave and buffer counts remain whole numbers;
  **Stop at bar** accepts fractional bars,
  and is the one number typed and dragged as a plain field rather than a bar, since a bar's travel cannot resolve a range of 100,000.
- The background glow falloff curve keeps its signed shape value and a preview:
  zero is linear, positive fades early, and negative fades late.

Every shadow is a blur of its caster.
**Shadow spread** strengthens a shadow without changing the visible ink.
For rings and marks it expands the shadow caster before blurring.
The percentage is a fraction of the resolved Shadow width:
100% expands the caster by one Shadow width on each side.
For the two label groups — names, axis labels and the idle crosses —
it brightens the blurred shadow by up to five stops before it is clamped,
so a name's shadow darkens first and then spreads into a solid plate around the word.
At 100% that plate reaches about one Shadow width past wide ink, as for the other groups,
but its edge is harder: it ends where the blur itself ends, at one and a half Shadow widths.
A Shadow width of zero still removes the shadow.

MIDI ribbons and the Spiral's note dots wear no shadow.
Their **Note surround** is a backdrop cut measured from the note's edge rather than a blur of the note,
so a hairline ribbon is held as firmly as a wide one.
**Backdrop cut** is how much of the picture it takes away at the note's edge; 0% turns it off.
What it takes away is filled with the note's own hue at **Fill lightness** (L*), the same for every note,
so wherever the cut is whole every note stands against the same surround;
over black that is the hue laid on, and over bright energy it is what keeps the note legible.
A Fill lightness of 0 fills it with black, and the bar stops at about the fullest tint, before the fill pales.
**Tint fade** is the power of the cut's fade that this color follows:
at 1 they fade together, and higher keeps the color close to the note while the cut stays dark out to its reach.
**Cut reach** is how far the cut fades out, in points,
and **Cut shape** bends that fade:
a straight line at 0%, a steep drop at the note with a long soft tail toward −100%,
and a hold near the note with a steep drop at the far end toward 100%.
Where two notes' cuts meet, the stronger one stands, with its color.

Lattice text shadows use local darkness.
They attenuate bright slices and finished bloom only inside their footprint,
with foreground ink covering shadows behind it.

Drag a numeric bar to change its value.
As on the host's own controls, double-click resets it to its default and Cmd-click (Ctrl-click on Windows and Linux) types a value.
Entry uses the displayed units:
`25%` or `25` means 25 percent on a percentage bar, and `250 ms` or `250` means 250 milliseconds on a timing bar.
Multi-handle bars have no typed entry and also reset to their defaults on double-click,
except the star layers' bar (Star size and the other per-layer properties):
its ends are read off the layers and have no default of their own, so a double-click leaves it alone.
Every bar's hover ends with one line naming the gestures that bar answers to and nothing else,
so a bar with no reset or no typed entry does not offer one.
On a bar with several parts that line names the parts,
and where they move different things, hover text describes what each handle moves.
