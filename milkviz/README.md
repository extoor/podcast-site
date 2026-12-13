# milkviz

**English** | [Українська](README.uk.md) | [Русский](README.ru.md)

A visualizer that plays MilkDrop presets (`.milk`), in Rust built to WebAssembly, for a
panel of the [text player](../web/textplayer/) in the analyzer's place; the page
draws with WebGL2 ([`web/milkviz`](../web/milkviz/)). The engine and the sound analysis
follow MilkDrop 2's own source, which Nullsoft opened under BSD-3-Clause (its notice is in
`src/engine.rs` and `src/sound.rs`); the expression language is written from its
description. No code of projectM is taken (LGPL; this project is MIT): its renders are
only a reference to check against.

## Presets

One file format for both versions: `[preset00]`, then `key=value` lines.

- **MilkDrop 1**: values (zoom, rotation, decay, the wave's mode and colors, borders,
  motion vectors, …) and equations run per frame, per vertex of the warp mesh, per point
  of the four custom waves and per frame of the four custom shapes;
- **MilkDrop 2** (`MILKDROP_PRESET_VERSION=201`, `PSVERSION=2` or `3`): the same plus two
  pixel shaders in HLSL, `warp` and `comp`. Most presets around are of this kind.

The presets live on the server and the player loads one at a time, when it needs it, as
it does with media and SoundFonts.

## Done

- `preset`: a `.milk` read into values, equations (lines joined in number order) and
  shaders; UTF-8 or Windows-1252, any case of keys.
- `eel`: the expression language — numbers only, variables ignoring case, operators and
  functions of the presets, `megabuf` (one per context: per frame, per vertex, each wave,
  each shape) and `gmegabuf`, the shared registers `reg00`…`reg99`, whitespace ignored even
  inside names (presets count on that). Whole numbers as the x87 makes them: `%` in 32 bits,
  `|` and `&` in 64, past that the "integer indefinite" (presets count on that too: a
  scatter of stars from `%` with huge numbers is one point in MilkDrop). Arithmetic as the x87 does it under MilkDrop: 24-bit precision (Direct3D 9) and truncation (ns-eel), so `+ - * /`, `sqr` and `sqrt` come out with a 24-bit mantissa cut toward zero; `x/0` is infinity, `0/0` NaN, but `=` stores 0 for an infinity, a NaN or a denormal (ns-eel's assignment; `+=` and the like store as they are). A name is its first 16 letters, as ns-eel keeps it. `rand(n)` is ns-eel's: a Mersenne Twister with a fixed seed (MilkDrop draws the same numbers every run), a fraction from 0 to floor(n), at least 1 — not a whole number. `band(a, b)` and `bor(a, b)` are functions and evaluate both sides; `&&` and `||` skip the second. `time`, `fps` and `progress` are floats, as MilkDrop hands them over. Loops share one budget of steps a frame, all
  programs together: the per-vertex program runs 2,401 times a frame, a budget per run
  would let a preset take seconds a frame. A program that can't be read is skipped; the
  rest of the preset plays.
- `sound`: the waveform (576 samples a channel, the scale of 8-bit audio), the spectrum and
  bass, mid, treble relative to the last seconds (`bass`, `bass_att`, …), as MilkDrop 2
  measures them: Winamp's 8-bit samples (the 16-bit sample's high byte, so a faint negative
  sample is −1), the bands on the waveform after it is aligned with the last frame's —
  checked against real MilkDrop 2 frame by frame (600 frames, to float precision).
- `engine`: a MilkDrop 1 preset frame by frame — the per-frame and per-vertex equations, the
  warp mesh (zoom, rotation, stretch, warp, shift), decay, motion vectors, custom shapes
  (textured, instances), custom waves (dots, thick, spectrum), the main wave's 8 modes,
  borders, darken center; for the composite: video echo, gamma, hue, brighten, darken,
  solarize, invert. Colors wrap around as bytes (1.2 is 50/255), as in MilkDrop.
- `hlsl`: MilkDrop 2's pixel shaders translated into GLSL ES 3.00 for WebGL2 — the
  preset's text wrapped as MilkDrop wraps it (`include.fx`, the warp or composite
  shader's defines), then our own preprocessor, parser and typed writer: HLSL's implicit
  conversions, matrices (`mul`, `floatRxC`), intrinsics, the sampler names (wrap or clamp,
  smooth or point; noise, blur, texture files). Lookups count v from the top, as
  Direct3D; the pictures are kept as GL keeps them. Floats multiply and divide as on
  Direct3D 9, the hardware MilkDrop was made for: 0 times anything, infinity too, is 0, so
  0 / 0 is 0. Presets rely on it (a q never set divided by another, a 1 / 0 times a q of
  0): in GL that is NaN, and the whole frame is black. `atan2(0, 0)` is 0, as Direct3D 9's
  `atan2` gives it; GL leaves it undefined, and drivers differ. `sqrt`, `rsqrt`, the logarithms
  and `pow` take the absolute value, as shader models 2 and 3 compute them (`rsq` and `log`
  do): `sqrt(-0.5)` is 0.7, not NaN.
- `md2`: what the shaders read each frame (time, sound, blur ranges, roaming values,
  q1…q32, random vectors, 24 rotation matrices — the last four the composite's own), the default and fallback shaders, the
  blur passes, the composite grid and the six noise textures — from MilkDrop 2's source.
- `wasm` and [`web/milkviz`](../web/milkviz/): the frame as a mesh, vertices and draw
  calls, the shaders as GLSL and their values; two frames drawn into in turn (the panel's own pixels, any shape; 512×512 on the test page),
  with MilkDrop 2 the warp shader, up to six blur passes and the composite shader.

Checked on 10,347 presets (the projectM "Cream of the Crop" pack and MilkDrop's own):
10,340 read with every equation; the 7 others have broken code. Each runs 60 frames
without a panic (`run_presets`, in batches); a frame takes 2 ms on average (native, Intel N100), up to 27 ms for the heaviest 1%; memory up to 17 MB.

Shaders: all 16,380 of both packs translate but one (it has a syntax error), and every
translation compiles (`glslangValidator`); all 249 MilkDrop 2 presets of MilkDrop's own
set play in WebGL2 (headless Chromium, SwiftShader) without a shader GL refuses.

```sh
cargo test -p milkviz
cargo run --release -p milkviz --example check_presets -- <folder>...
cargo run --release -p milkviz --example translate_presets -- <folder>... --out <dir>
nice -n 19 cargo run --release -p milkviz --example run_presets -- <folder>... --skip 0 --limit 200
node utils/milkviz-test.mjs <presets folder> <sound file>     # the test page
```

## Starter set

The server keeps every preset; the player starts with a starter set,
[`presets/starter.txt`](presets/starter.txt) (one preset a line, `<pack>/<path in it>`, a tab and its
version: 1, or 2 — with MilkDrop 2 shaders),
made by the `pick_presets` example: first our own (2, [below](#our-own-presets)), then MilkDrop's own presets rated 4 or 5 (167) and from
each subcategory of "Cream of the Crop" 4 different ones, variants of one preset counted
once (694); presets whose equations don't all read are left out, those that show a brand, the subcategory
«! Transition» (fades to black, made to go between presets) and those
of [`presets/excluded.txt`](presets/excluded.txt) (they stay black or hang the page; a line a preset, or `<start>*` for a whole family) and those whose name has `#`, `?`, `%`, `;` or `\` (the ingress in front of the site refuses them encoded in a path). 863 presets (159 of version 1, 704 of version 2), about 10 MB
(a preset is ~10 KB, 2–4 KB gzipped). 145 of them flash — more than three times in some
second over a quarter of the picture or more, the light turns or the picture goes to
saturated red and back (the flash thresholds of WCAG 2.3.1, a danger to people with
photosensitive epilepsy): they stay in the list with a third column `flash`
([`presets/flashing.txt`](presets/flashing.txt), found by `utils/milkviz-flicker.mjs` on what
`utils/milkviz-test.mjs --flicker` measured), and the plugin shows them only when the filter
«Presets» is «all, flashing too». How the rest are shown (the visitors' ratings,
categories) is for later.

```sh
cargo run --release -p milkviz --example pick_presets -- <original> <cream> > presets/starter.txt
```

## Our own presets

[`presets/quasar/`](presets/quasar/) is part of the visualizer: presets of our own, by extoor
and Claude, MIT like the crate. On the server they are a third pack, `quasar/`, next to
`original/` and `cream/`; they open the starter set. "spectrum cubes" is a 3D spectrum
analyzer: 12 bands by 11 rows of cubes sliding forward, the last 1.6 s of the music, the
back row live. It comes in two versions: MilkDrop 1 (custom shapes, the view sways and
drifts) and "glow", MilkDrop 2 (the warp shader traces the field with a camera turning
round it, glowing smoke over the peaks; the composite adds a glow on the bass, stars and
scan lines; its shaders are `ps_3_0` — the trace is a loop that breaks, more than `ps_2_0`
allows with Microsoft's compiler — and real MilkDrop 2 draws it as we do, checked with `utils/milkdrop-wine`). Both are written by [`cubes.py`](presets/quasar/cubes.py), which describes how
they work; change the script, not the files. The site opens the plugin with "glow" the
first time; after that it starts with the preset that played last (`milkviz.js` keeps it in
the browser).

```sh
python3 milkviz/presets/quasar/cubes.py
```

## Textures and preset archives

About a fifth of the presets read pictures (`sampler_worms`, `sampler_clouds`, random
`sampler_rand00`). MilkDrop's own pictures are not under a free license, nor is the set
projectM gathers, so the site has its own set under the same names: drawn by program
(`examples/make_textures.rs`: gradients, optical illusions, flames, noise, cells, worms;
MIT) and photographs and maps under CC0, public domain or CC BY
([`textures/sources.tsv`](textures/sources.tsv): source, author, license and sha256 of
each). `utils/milkviz-textures.sh` builds the archive `milkdrop-textures.tar.gz` (67
pictures, 2.7 MB, with `CREDITS.md`); `utils/milkviz-presets.sh` the two preset archives
(MilkDrop's own set and "Cream of the Crop", from projectM's repositories). Presets that
show a brand (Winamp: a `sampler_winamp…` picture) are left out — of the archives and of
the starter set (`Preset::branded`, example `branded_presets`). The archives are
assets of a release `milkdrop-<n>` of this repository, built by GitHub
(`.github/workflows/milkdrop.yml`); on the server the chart's Job unpacks them and the web
server serves them under `/milkdrop/` (`docs/deploy.md`), sitegen adds the plugin itself,
the starter list and our own presets (`--milkdrop`).

[`web/milkviz`](../web/milkviz/) loads a preset's pictures when it starts (`textures`
option: the folder with `index.json`); a random one is picked from those whose name
starts with the prefix; a picture that isn't there reads black, as in MilkDrop.

## Check against a reference

`utils/milkviz-ref.sh` draws the same frame of a preset with libprojectM 4 (a tool built
from its sources, its code not taken) on the same sound and time, and gives PSNR and SSIM;
the example `frame_values` and the reference's `PM_VALUES_LOG` print the per-frame values
of both. projectM is not MilkDrop: where the two differ, MilkDrop's source decides. Found
that way so far (09.12.2026):

- in projectM, not here: bass, mid and treble (MilkDrop takes them from the left channel's
  8-bit samples without smoothing, projectM from a smoothed float spectrum); the frame stands
  the other way up; the y of the warp waves; a negative zoom's power; the hue applied
  without the composite shader whatever `fShader` is; echo, gamma and the four filters, the
  main wave's mode and its additive, thick and dots flags taken from the preset file, not
  from the frame's equations; decay as a float, not a byte; motion vectors smoothed, at
  least 1.25 pixels long, the warp read at the mirrored point and the vector drawn on the
  point it reads (MilkDrop's stands mirrored from it); a textured shape's alpha
  times the previous frame's; `%` keeping the sign; arithmetic in full double precision
  (MilkDrop's x87 keeps 24 bits) and a divisor under 0.00001 giving 0 (MilkDrop's: infinity); a custom wave of dots smoothed (twice the
  dots; MilkDrop smooths only lines); its dots 1 pixel on desktop GL whatever the thickness
  (`gl_PointSize` without `GL_PROGRAM_POINT_SIZE`); pixel centres where GL has them, half a
  pixel off Direct3D 9's (MilkDrop's drawing lands half a pixel right of and below GL's);
  textured shapes reading the frame by its nearest texel and always wrapping (MilkDrop's
  read it bilinear, wrapping by `bTexWrap` after a warp without shader, always after a warp
  shader, clamped after blur — as the warp and blur leave the sampler); the copies of thick
  lines half a pixel apart for custom waves and shapes, and up for the main wave (MilkDrop's:
  a whole pixel, down); the main wave's modes 4, 6 and 7 with a third of 288 points
  (MilkDrop's: a third of the width, 170 at 512 — its dots came out as dashes); a blurring
  preset's first frame of shapes and waves drawn to the screen, not into the frame (the blur
  textures, made then, leave it bound), so its second frame black; some
  presets it cannot load and shows its idle logo instead;
- here: textured shapes read the previous frame upside down; motion vectors were never
  drawn (a feedback loop WebGL refuses) and counted y from the top; the hue's random start
  too narrow; the sound and the frame count started over with each preset (the init code
  saw levels of 1, not the sound playing or, before any, 0); `%` kept the sign; motion
  vectors read this frame's warp mesh, not the last one's; everything drawn half a pixel off
  Direct3D 9's pixel centres; the copies of thick lines went up (MilkDrop's projection turns
  y over); the test page drew frames past the one asked for; the waveform was not aligned with
  the last frame's (`AlignWaves`: MilkDrop and projectM both do it); arithmetic in full double precision, `x/0`
  0 and the time a double — all fixed.

On silence (the sound levels of both exactly 1) 27 presets of one feature each — zoom,
rotation, warp, centre, stretch, decay, echo, gamma, the filters, motion vectors, shapes,
borders — agree at 21–31 dB PSNR, SSIM 0.92–0.98, the rest is projectM's borders and
filtering; motion vectors of one feature each (shift, rotation, centre, a fractional grid)
at 22–38 dB. Of the 28 MilkDrop 1 presets that differed most, 18 now agree at 18–34 dB
(Sugar Spun Sister 8.4 → 32.2, PeopleWhoEatAcid 5.6 → 29.2, Unified Drag 2 13.9 → 29.5);
Demonology (Vampire Soul Mix) 9.3 → 23.3. Over 140 of the 204 MilkDrop 1 presets without
randomness: 12 the same, 56 at 30 dB or more, 61 at 20–30, 7 at 15–20, 4 below 15 (before:
38, 53, 17 and 20). With the dots fixed in the reference (11.12.2026; silence, frame 60): of
201 MilkDrop 1 presets 15 the same, 77 at 30 dB or more, 104 at 15–30, 5 below 15; of 117
MilkDrop 2 presets 3 the same, 43, 54 and 17 (multisphere 11.9 → 26.6, hey suse 3.4 → 31.5).
With what is drawn half a pixel right and down, as on Direct3D 9, the composite on its quad
a pixel past the window, and textured shapes bilinear, wrapping as MilkDrop's warp and blur
leave the sampler, thick lines a whole pixel right and down (both): MilkDrop 1 — 15, 132, 51
and 3, then, with the reference's main wave of MilkDrop's points and its motion vectors far
past the screen cut short (llvmpipe filled wedges for them), 15, 133, 51 and 2 (The Lurker 35 → 64, Hard Science 26 → 50, oldschool tree 13.2 → 40.1, Temporal
singularities 13.1 → 49.0, Tripmaker (Space Trip Mix) 9.5 → 24.9); MilkDrop 2 — 3, 47, 49 and
18 (night in the forest 28.3 → 42.4, a Trees preset 20.9 → 58.2). Of the 19 MilkDrop 2
presets below 15 dB 14 call `rand()` in their equations, so theirs and the reference's
pictures part by chance. The presets that got worse (Sub-Spinal Daemon 19.8 → 6.3, hey
suse 31.5 → 9.5) agree on their first frames (borders alone bit for bit) and part slowly,
blown up by their feedback — a `zoomexp` of 100 and a gamma of 2, motion vectors over a
`ret*ret/rad` warp. Xtal's negative zoom (about −0.11, ninefold) blows up
its first frame's rasterization the same way. Of the MilkDrop 2 presets without `rand()`,
Comic Book Curves 2 is feedback too (its warp adds the crisp image's difference from the
blurred one, ×1.3 a frame); Angels Of Glory parts by one column of its border, whose edge
falls 0.024 of a pixel past a pixel's centre (the test page's rasteriser snaps vertices to
1/16 of a pixel, llvmpipe to 1/256), blown up by a `zoomexp` of 100; Royal - Mashup (30)
masks its warp by `atan2(0, 0)` (11.7 → 38.0 dB, MilkDrop 2 — 3, 49, 47 and 18). Marphet's
Shrine was the reference's: its motion vectors read the u/v from a frame the warp's
triangles drew, not the mesh's vertices — a column of vectors on a column of vertices whose
`rot` is 0 took in its neighbours (13.5 → 27.3 dB; Jester's Surreal Tornado 26.6 → 43.6, Fog
Of Time 18.7 → 30.1, Alpha Conflict 32.4 → 43.3; MilkDrop 1 — 15, 136, 49 and 1, MilkDrop 2 —
3, 49, 48 and 17, none worse). Flexi's braggadocio scatters its stars by `%` of numbers past
2^31, one point in MilkDrop (x87, 32 bits): ours took 64 bits, the reference read whole
numbers in 32 bits wrapping (22.5 → 49.2 dB; MilkDrop 1 — 15, 137, 48 and 1). The reference loaded texture files without
their mip levels, which MilkDrop makes and samples (Planet escher 24.5 → 30.1, shelter in
infinity 35.1 → 40.4; MilkDrop 2 — 3, 50, 47 and 17). Demonology agrees at 38–48 dB on its first frames and parts in
fine detail only.

With sound (11.12.2026; the test sound, frame 60) the reference draws with ours — the levels,
the aligned waveform and the spectrum of each frame (example `sound_frames`), as projectM's
analysis is not MilkDrop's — and takes a custom wave's samples as MilkDrop does (from
(480 − n) / 2 on, the channels `sep / 2` apart, all 576 samples kept; projectM stretched 480
over the wave). Ours did not align the waveform with the last frame's, and read 0 past a
channel's samples where MilkDrop reads the next one's. MilkDrop 1: 2 the same, 127 at 30 dB or
more, 70 at 15–30, 2 below 15, 32.7 dB on average (before: 2, 12, 118 and 69, 17.8); MilkDrop 2:
3, 34, 56 and 24, 24.1 dB (on silence 28.2). The worst without `rand()` agree on their first frames
(41–65 dB on frame 2) and part by their feedback, as the sound keeps moving the warp. A name
given twice in a file counted as last given, MilkDrop takes the first: 12 files carry a shape's
block twice, enabled, then disabled (BrainStain-re entry 16.3 → 29.0 dB). Names are read as MilkDrop
spells them (it finds a line with `strcmp`), and a program's lines up to the first number missing
(Clouded Bottle skips 12: 22.2 → 43.6 dB). BrainStain-Blackwidow
agrees bit for bit up to frame 12, then its shapes magnifying the frame 80 times show the
rasterisers' steps of bilinear filtering (5 at most on frame 13), and its feedback blows them up.
With the x87's arithmetic and the time as a float (on both sides; the per-frame values of 98 of
117 MilkDrop 2 presets now the same for 61 frames, the rest `rand()` and the like): MilkDrop 1 —
2, 129, 68 and 3; MilkDrop 2 — 7, 37, 52 and 21, four more of them bit for bit.

## Profiles and the plugin

Two profiles, MilkDrop and projectM (`engine::Profile`): the MilkDrop profile follows
MilkDrop's code; the projectM profile draws as projectM 4 does where it departs from it —
the sound's levels (samples not cut to 8 bits, the spectra of the first 480 samples, the bands
on the damped spectrum), custom waves stretching the 480 samples over themselves (`sep` left
out), `%` with
the left side's sign, arithmetic in full double precision with a divisor under 0.00001
giving 0, the warp waves' y, the main wave's mode and flags and the
composite's echo, gamma and filters from the preset file only, the hue on every preset
without shader, decay not cut to a byte, the motion vectors, a textured shape's alpha; and (12.12.2026) the
shaders as projectM's translator writes them (`hlsl::translate_as`: `/` and `*=` plain, `%`
and `fmod` as GL's `mod`, `atan2` as `atan`, powers and roots of the absolute value,
`asin`/`acos` past ±1 on its curve), its main wave (16 modes, 512 samples smoothed in place),
custom waves, shapes' outlines, a blurring preset's first frame without shapes and waves, a
negative zoom's power as Mesa's GLSL takes it (NaN: the warp reads the frame's corner),
motion vectors from a half-float u/v texture of the warp, file pictures without mip levels,
`rand` from MilkDrop's own Mersenne Twister (projectM's draws the same numbers), smooth lines
for outlines and motion vectors (`GL_LINE_SMOOTH` on Mesa; none longer than 2^15 pixels), the frame's alpha kept by the
warp from a start at 0 (textured shapes multiply by it), the blur levels as its passes, the
spectrum with its FFT's arithmetic and the file read as it reads it (a name ends at a space or `=`).
Checked against projectM as it is (`MILKVIZ_PROFILE=projectm utils/milkviz-ref.sh`; 201
MilkDrop 1 and 117 MilkDrop 2 presets, median PSNR): frame 2 — MD1 42.7 → 47.4 dB, MD2 31.6
→ 51.1; frame 60 with sound — MD1 26.9 → 32.0, MD2 19.9 → 29.1; none worse by more than 6
dB. The values of every frame (sound levels, the preset's variables) match projectM's in all
checked presets.

`MilkViz.attach` ([`web/milkviz`](../web/milkviz/milkviz.js)) is the plugin on its own: it
plays the presets of a list in turn and keeps its settings in `localStorage`; a profile
brings its program's defaults (MilkDrop 2: 16 s and up to 10 more, a random order, hard
cuts off at 2.5, a 48×36 mesh, 30 frames a second; projectM 4: 30 ± 1 s, hard cuts off at
2.0 and not before 20 s, 32×24, 35), each can be changed: preset time, random extra,
soft change (seconds, 0 — a cut), order, hard cuts on loud beats and their loudness, mesh, resolution (the canvas's own
pixels or fewer of the same shape), frames a second, the preset's name;
and, outside the profiles, «Presets» (all, MilkDrop 1 or MilkDrop 2 only — by the
version in the list, none of them flashing; «all, flashing too» — every preset of the
list, the flashing ones too), «Show FPS»: at the bottom left, no strip — frames drawn / the
browser's own frames a second (the second falls when the page can't keep up). Its menu is drawn
into the picture (WebGL), the version on its title's line (`milkviz 0.3.0`; the engine's after
a slash if a cached one is another); while the canvas has the focus `M` opens it, `N` / `B` next /
previous preset, `L` lock; «Reset to defaults» brings back the MilkDrop profile and everything else.
The mouse in it: a click on a row's text changes it, elsewhere in its box nothing, out of the
box closes it; `Shift+M` is left to the page. The player only picks and shows it (in its
window, as the page's background or full screen).

## Soft change

The next preset comes in over a few seconds, as in MilkDrop 2 (`blend.rs`, by its
`RandomizeBlendPattern`, `ComputeGridAlphaValues`, `WarpedBlit`, `ShowToUser`): both
presets play; their warp meshes are mixed vertex by vertex along a pattern picked at
random — a wipe in some direction, a plasma, a circle out or in — which also gives each
vertex the alpha the new preset's warp and composite shaders are drawn with over the
old one's; the composite's numbers are mixed by a cosine of the progress, its on/off
values change at MilkDrop's snap point. The new preset goes on from the picture there is.
Times as each program has them: MilkDrop 2.7 s by the time, 1.7 s on N / B
(`fBlendTimeAuto`, `fBlendTimeUser`), projectM 3 s; a hard cut on a beat stays a cut.
Unlike MilkDrop, the main wave, the borders and the motion vectors of both presets are
drawn, one fading out as the other fades in (MilkDrop mixes their values and draws them
once). `mv_load(…, blend)`, `mv_blending`, `mv_old_uniforms`; the mesh has a fifth
number a vertex, that alpha.

A change does not stall the page: `mv_translate` gives the new preset's shaders before it
starts, `milkviz.js` hands them to the driver and asks nothing back until they are compiled
(`KHR_parallel_shader_compile`; without it a few frames later) and their pictures have come,
the old preset playing on meanwhile; only then `mv_load`.

## Next

Comparison with a reference: the presets that still differ (several effects at once),
per-frame values (zoom, q1…q32, the mesh), MilkDrop 2 shaders; the archives on
the server (the chart's Job, as for SoundFonts) and the credits linked from the player;
presets from the server.
