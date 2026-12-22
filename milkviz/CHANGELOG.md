# Changelog

All notable changes to milkviz, the MilkDrop preset visualizer of the text player.
Versions follow [Semantic Versioning](https://semver.org/): MAJOR for incompatible changes
to the exported WebAssembly functions (`web/milkviz` depends on them), MINOR for new
features, PATCH for fixes. The version is the one in `Cargo.toml`; CI checks that this file
starts with it and that a change to the crate raises it.

## 0.5.1

- In a picture taller than wide (a phone upright) the shapes and the dark centre keep their proportions: MilkDrop
  corrects them for a wide window only, and they came out tall (more than twice on a 9:20 screen). A wide or a square
  picture is the same as before.

## 0.5.0

- `stage::Stage`: a preset playing and changing into another, for whoever draws it — the site's app too, by its own
  OpenGL ES. It was inside the WebAssembly functions, which use it now and are the same.
- `passes`: the shaders of our own passes (the warp and the composite of MilkDrop 1, the draws, the blur) moved here
  from `web/milkviz/milkviz.js`, one text for the page and the app: `mv_pass(i)`, `mv_blur(w, h)`.

## 0.4.0

- `mv_translate(len, profile)`: the profile, as `mv_load` takes it (incompatible: the page
  passes it). The projectM profile translates the shaders as projectM's translator writes
  them (`hlsl::translate_as`): `/` plain, `%` and `fmod` as GL's `mod`, `atan2` as `atan`,
  `pow(x, 1)` as x and other powers of `abs(x)` without Direct3D 9's zeros, `asin` and `acos`
  past ±1 on its curve, `*=` plain; a warp vertex it leaves NaN reads the frame's corner.
- The projectM profile draws more as projectM 4 does (checked frame by frame against it,
  `MILKVIZ_PROFILE=projectm utils/milkviz-ref.sh`):
  - the main wave: its 16 modes (MilkDrop's 8, a spectrum line, seven of MilkDrop 2077's),
    512 samples a preset smoothed in place (the 32 past the waveform's 480 left from the
    frames before), a third of the points only past a third of the width, circles and
    spirals as line loops, mode 3's alpha by the relative treble, the alpha by volume in
    place of the mode's, colours as floats, thick lines and dots four times two pixels up;
  - custom waves: dots smoothed too and drawn once (2 pixels when thick), thick lines a
    pixel apart, colours as floats wrapping at 256/255; shapes' thick outlines a pixel apart;
  - a blurring preset's first frame without its shapes, waves and borders (projectM leaves
    the screen bound after making the blur textures);
  - a negative zoom's power as Mesa's GLSL takes it (NaN): such warp triangles read the
    frame's corners — the four blended when it wraps, the bottom right one when clamped;
  - motion vectors from a u/v texture of the last warp (the mesh's triangles at texel
    centres, half floats, read bilinearly), none where it is NaN, 1.25 texels long at least;
  - the darkened centre's alpha as a float;
  - `rand(n)` from the same Mersenne Twister and seed as MilkDrop's (projectM's expression
    library draws the same numbers), multiplied in double — not a whole number of its own;
    the values of 61 frames now match projectM's in every preset with `rand` checked;
  - shapes' outlines and motion vectors smooth, as `GL_LINE_SMOOTH` on Mesa: a pixel's reach
    to either side, the coverage falling off across (the `SMOOTH` draw flag), ending where
    the line ends (closer to the reference than half a pixel past: short motion vectors);
    lines longer than 2^15 pixels not drawn, as projectM's on Mesa leaves them out (motion
    vectors with a huge `mv_l`: Alpha Conflict +21.5 dB, A Million Miles From Earth (Fog Of
    Time Mix) +10.6 at frame 2, +16.9 at 60); the limit found by measuring;
  - the sound's spectrum with projectM's arithmetic (`MilkdropFFT`: the magnitude by
    `hypot`, the window and the equalization as it writes them): the bands' last bits
    differ, and presets that raise them to high powers drift (Dark Ritual's `q8`);
  - the file read as projectM reads it (`Preset::parse_as`): a name ends at the first space
    or `=` (Blackwidow's `per_frame_8 ` is an empty line, so its own `per_frame_8` later in
    the file does not count: +5.7 dB at frame 60).
  The values of 61 frames now match projectM's in every checked preset (201 MD1, 111 MD2;
  the two left differ only in a gamma projectM logs before it clamps it).
  Against projectM as it is (201 MilkDrop 1 and 117 MilkDrop 2 presets; bit-exact / 30 dB
  or more / 15–30 / below 15, median): frame 2 — MD1 15 / 141 / 39 / 6, 42.7 dB → 15 / 176 /
  10 / 0, 47.4; MD2 5 / 59 / 49 / 4, 31.6 → 7 / 107 / 3 / 0, 51.1; frame 60 (sound) — MD1
  1 / 66 / 113 / 21, 26.9 → 1 / 131 / 67 / 2, 32.0; MD2 5 / 18 / 59 / 35, 19.9 → 6 / 50 / 51
  / 10, 29.1 (the blur levels as projectM's passes: `web/milkviz`). Worse by more than 5 dB: none.
- The example `shader_randoms` writes each value as the shortest text that reads back as the
  same f32 (nine decimals lost bits of small values).

## 0.3.0

- `rot_rand1`…`rot_rand4` of the composite shader are its own, as MilkDrop 2 draws them anew
  for each shader it hands values to (`ApplyShaderParams`): `md2::Uniforms::rot_comp`, after
  the rest in `mv_uniforms`. No preset of either set reads them.
- `band(a, b)` and `bor(a, b)` evaluate both sides, as functions of ns-eel ("these differ from
  _and/_or, they always evaluate both"); `&&` and `||` still skip the second. The rates of
  the sound's averages — two powers, as `AdjustRateToFPS` (a second's, then a frame's), and
  the FFT's window from `1/n · 6.2831853`, as `InitEnvelopeTable` writes them. Checked on the
  stand frame by frame (`utils/milkdrop-wine/values.sh`): of the 863 presets of the starter
  set, all values of 61 frames match in 802.
- `rand(n)` as ns-eel's: the Mersenne Twister of `nseel-cfunc.c` with its fixed seed
  0x4141f00d (real MilkDrop 2 draws the same numbers every run), a fraction from 0 to
  floor(n), at least 1, in x87's 24 bits — MilkDrop is built without NSEEL_EEL1_COMPAT_MODE,
  so it is not a whole number below `n`. Presets with `rand()` can now be checked against the
  stand ("cyanred" at frame 3: 40.8 dB → the same bits). The projectM profile keeps a whole
  number.
- A shader body may end in a comma: MilkDrop puts its last line in place of the text's last
  `}` (and drops what follows), so the comma joins that line; `hlsl` does the same, and now
  translates every shader of both sets (16 378 of 16 378; "Royal - Mashup (287)" against real
  MilkDrop 2: 7.6 → 33.6 dB at frame 10).
- The sound's levels as real MilkDrop 2 measures them, frame for frame (600 frames, to float
  precision): Winamp's 8-bit sample is the 16-bit sample's high byte — a shift, down, not
  toward 0 — so the faintest negative sample is −1 and a quiet start is already sound (the
  test sound's started 7 frames late); `bass`, `mid`, `treb` come from the waveform after it
  is aligned with the last frame's (`DoCustomSoundAnalysis` runs after `AlignWaves`), not
  before. "Temporal singularities": 8.7 → 26.8 dB at frame 10, 2 → 17.4 at frame 60.
- The hue's phases (`m_fRandStart`) are 0 in the MilkDrop profile: MilkDrop 2 never calls
  `CPlugin::Randomize`, the only place they are set, and the plugin is a global, so its hue
  corners always start from 0 — found on the stand of real MilkDrop 2, where milkviz's random
  phases changed nothing. The projectM profile keeps them random, as projectM does.
- "spectrum cubes glow" asks for `ps_3_0` (`PSVERSION=4`) and reads the heights with
  `tex2Dlod`: as `ps_2_0` neither shader compiled with Microsoft's compiler (the warp
  shader's trace is a loop that breaks, the composite 73 instructions of 64), and MilkDrop 2
  drew it with its default shaders; now real MilkDrop 2 draws the preset as milkviz does. Found with the stand of real MilkDrop 2
  under Wine, `utils/milkdrop-wine`.
- Starter set: a third column `flash` marks the 145 presets that flash — more than three
  times in some second over a quarter of the picture or more, the light turns or the picture
  goes to saturated red and back (WCAG 2.3.1, a danger to people with photosensitive
  epilepsy); the list is `presets/flashing.txt`, `examples/pick_presets.rs` reads it, the
  plugin shows them only when asked for (`web/milkviz` 0.3.0). Found by
  `utils/milkviz-flicker.mjs` on what `utils/milkviz-test.mjs --flicker` measured.
- "spectrum cubes" (MilkDrop 1) says `PSVERSION_WARP=0` and `PSVERSION_COMP=0`: a version
  201 file that doesn't say gets 2, and real MilkDrop 2 drew it with its own warp shader — which
  doesn't compile without wrapping (`sampler__main`, a slip in `GenWarpPShaderText`), so with
  its fallback, trails over the picture.
- What the engine draws moves half a pixel less a sixteenth right and down (it was half): an
  edge right on a pixel centre lets the pixel in at the top and left and out at the bottom and
  right, Direct3D 9's top-left rule, whatever GL does with the tie. A border at the top edge
  covered one row of two, and presets that zoom out from the edges spread it inward
  ("Airhandler (Last Breath …)" against real MilkDrop 2: 8.3 → 29.8 dB at frame 60).
- Motion vectors stand where MilkDrop draws them: `fy * 2 - 1` in `DrawMotionVectors` puts
  them from the top of the picture, while the mesh row each reads counts from the bottom — a
  vector stands mirrored from the point it shows; they stood on that point (preset "333": 11.1
  → 20.2 dB at frame 3 against real MilkDrop 2). The projectM profile keeps them on it.
- Shaders: `sqrt`, `rsqrt`, `log`, `log2`, `log10` and `pow` of the absolute value, as shader
  models 2 and 3 do them (`rsq` and `log` take it; `pow` is `exp(y * log(|x|))`, 0 to the 0 is
  1): `sqrt(-0.5)` is 0.7, not NaN ("fume": a red ground that was black).
- Expressions: `=` stores 0 for an infinity, a NaN or a denormal, as ns-eel's
  `nseel_asm_assign` does (`+=` and the like don't): "Psychedelic Flower Kung Fu (Corrupt)"
  divides by a name it never sets, `instance_counter` became NaN and its shape wasn't drawn;
  in MilkDrop it is 0, and the 22 instances meet in one circle. A variable is its first 16
  letters, as ns-eel keeps names (`NSEEL_MAX_VARIABLE_NAMELEN`). The projectM profile keeps
  names whole and stores what it gets.

## 0.2.1

- Starter set: "EoS - glowsticks v2 05 … madhatter_v4 abdomen claw" left out (its picture
  is mostly the texture pictures it mixes in, ours not MilkDrop's: grey blotches);
  "EoS - matrix cube F" from the same subcategory instead.
- Example `shader_randoms`: what is random in a preset's shaders as the test page draws it
  (the noise textures; rand_frame, rand_preset and the rotations of each frame), for the
  reference to take in place of its own.
- Border, motion-vector and decay colours wrap around past 0..1, as MilkDrop's
  `D3DCOLOR_RGBA_01` does (a rainbow of `ob_r = ib_r - 0.5` below 0 comes out bright); they
  were clamped. The projectM profile still clamps them, as projectM does.
- Shader versions as MilkDrop reads them: none before preset version 200, `PSVERSION` at
  200, `PSVERSION_WARP` and `PSVERSION_COMP` after it; a version 2 file that doesn't say
  gets 2 (and the shaders MilkDrop writes for it), not 0.
- No motion vectors on the very first frame: MilkDrop clears the frame they are drawn into
  on the first frame since a resize, projectM skips them.
- A custom shape's border is blended as its fill: added for an additive shape (MilkDrop and
  projectM leave the blend as it is); it was always blended by alpha.
- `eel`: operators grouped as MilkDrop's ns-eel groups them — it rewrites comparisons,
  `%` and `^` into calls as text before parsing: comparisons from the right, under `&` and
  `|` (`treb>1.1&mid<=1&bass<=1` is `_above(treb, _beleq(1.1&mid, _beleq(1&bass, 1)))`,
  it was `((treb > 1.1&mid) <= 1&bass) <= 1`), `%` and `^` one level from the left, each
  taking only the operand next to it (`-7%3` is -1, `2^3^2` is 64), `&` over `|`. The
  projectM profile reads them as projectM's own parser does (`eel::Dialect`,
  `compile_with`): as C, `-2^2` is 4. Nesting too deep for the stack is an error.
- A motion vector whose length comes out NaN (a warp gone NaN) is the shortest trail, as in
  MilkDrop's order of tests; it kept the NaN.
- Motion vectors read the last frame's warp mesh, as in MilkDrop (`DrawMotionVectors` comes
  before `ComputeGridAlphaValues`); they read this frame's. The mesh goes on to the next
  preset with the sound and the frame count (MilkDrop's belongs to the plugin); a preset's
  first frame without one draws none.
- What is drawn into the frame (waves, shapes, borders, motion vectors, darken center) lands
  half a pixel right and down, where MilkDrop's lands on Direct3D 9, whose pixel centres are
  on whole numbers (GL's are half a pixel off them); the warp and the composite keep their
  place, as MilkDrop shifts their texture coordinates by half a texel to match. A row of dots
  on the frame's top edge (Temporal singularities) is drawn now, as in MilkDrop. The projectM
  profile draws as GL does.
- Thick lines and dots (custom waves and shapes, the main wave) take their copies right,
  then down, then left, as MilkDrop does: it adds to the vertices' y, but its projection
  (`D3DXMatrixOrthoLH(2, -2)`) turns y over; the copies went up.
- `hlsl`: `atan2(0, 0)` is 0, as on Direct3D 9 (its `atan2` is min/max times a reciprocal,
  and 0 times infinity is 0): `_atan2`. GL leaves `atan(0, 0)` undefined, and drivers differ
  ("Royal - Mashup (30)" masks its warp by it).
- `eel`: `%` in 32 bits, as ns-eel's `fistp dword`: past 2^31, or NaN, the x87 "integer
  indefinite" 2^31 (braggadocio's `(sample*0983624912364)%10000000` is one value for all
  samples, not a scatter of stars); `|` and `&` in 64 bits, as its `fistp qword`. They were
  64 bits, saturating. The projectM profile reads whole numbers in the code as projectM
  does, with `atoi` (32 bits, wrapping: `0983624912364` is 77401580).
- `sound`: the waveform aligned with the last frame's, as MilkDrop's `AlignWaves` does it
  (projectM too): of the 576 samples, the 480 drawn (`DRAWN`) start where they best match
  the last frame's, so a steady tone stands still; they jumped from frame to frame. The
  spectra are taken before, as in MilkDrop.
- A custom wave reads past a channel's samples what MilkDrop reads there, the next thing in
  its sound (left wave, right wave, left spectrum, right spectrum): a wave of 512 samples
  starts 16 before the 480 drawn, the right one in the left's tail. That was 0.
- `preset`: a name given twice counts as first given, as MilkDrop finds a line by its name
  from the top of the file (projectM keeps the first too); the last counted. 12 files of the
  two sets carry a shape's block twice, enabled, then disabled ("BrainStain-re entry": its
  shapes drawn now).
- `preset`: names as MilkDrop spells them — it finds a line with `strcmp`, so a value it
  knows in another case (`fwarpScale`, `PSVERSION_comp`, `ZOOM`) is not read, nor a program's
  line in capitals; and a program's lines from 1 on up to the first number missing, as its
  `ReadCode` asks for them one by one ("Illusion & Rovastar - Clouded Bottle" skips 12: its
  lines 13 to 17 were run, and the equations went further than MilkDrop's).
- The projectM profile takes its spectra of the first 480 samples, as projectM's FFT is
  made (`MilkdropFFT{WaveformSamples, …}`; MilkDrop's takes all 576): its levels now agree
  with projectM's to the sixth digit; and stretches the 480 samples over a custom wave from
  the start, leaving `sep` out, as projectM does.
- Example `sound_frames`: the sound of each frame (levels, aligned waveform, spectrum), for
  the reference to draw with in place of its own analysis (`PM_SOUND_FRAMES`).
- `time`, `fps` and `progress` as floats, as MilkDrop (and projectM) hand them to the
  equations: a preset that compares or wraps the time no longer drifts from MilkDrop's
  after minutes.
- `eel`: arithmetic as the x87 does it under MilkDrop: Direct3D 9 sets it to 24-bit
  precision and ns-eel to truncation, and every result is stored, so `+ - * /`, their
  assignments, `sqr` and `sqrt` come out with a 24-bit mantissa cut toward zero (`1/3` is
  a little under the float `1/3`); `sin`, `pow` and the other library functions keep full
  precision, as they do there. Division is a plain `fdiv` with the exception masked: `x/0`
  is infinity, `0/0` NaN; it was 0. The projectM profile divides as projectm-eval does:
  0 for a divisor under 0.00001, full precision.

## 0.2.0

- `mv_translate(len)`: the shaders of the preset at `mv_text`, translated without starting
  it (`mv_shader(2)`, `mv_shader(3)` describe them); the page compiles them while the
  preset before plays on, and `mv_load` of the same text then gives the same shaders.

## 0.1.0

- `preset`: a `.milk` file read into its values, equations (per frame, per vertex, custom
  waves and shapes) and the shaders of MilkDrop 2; UTF-8 or Windows-1252.
- `eel`: the presets' expression language: operators and functions, `megabuf` (one per
  context) and `gmegabuf`, the shared registers `reg00`…`reg99`; loops within one budget
  of steps a frame for all programs, so no preset can hang a frame.
- `sound`: the waveform (576 samples a channel), the spectrum and the bass, mid and treble
  relative to the last seconds, as MilkDrop 2 measures them.
- `engine`: a MilkDrop 1 preset frame by frame — per-frame and per-vertex equations, the
  warp mesh, decay, motion vectors, custom shapes (textured too, instances), custom waves,
  the main wave's 8 modes, borders, darken center, video echo, gamma, hue, brighten,
  darken, solarize, invert; following MilkDrop 2's own source (BSD-3-Clause, Nullsoft).
- `wasm`: `mv_*` functions for the page; the frame as a mesh, vertices and draw calls.
- `hlsl`: MilkDrop 2's warp and composite pixel shaders (HLSL, shader models 2 and 3)
  translated into GLSL ES 3.00 — wrapped as MilkDrop wraps them (`include.fx`, the
  stage's defines), preprocessed, parsed, typed and written out with HLSL's conversions,
  matrices, `mul`, intrinsics and sampler names (wrap/clamp, smooth/point, noise, blur,
  texture files); lookups take Direct3D's v (from the top). 16 379 of 16 380 shaders of
  both preset sets translate and compile (the one left has a syntax error).
- `md2`: what MilkDrop 2's shaders read each frame (`ApplyShaderParams`: time, sound,
  blur ranges, roaming values, q1…q32, random vectors, the 24 rotation matrices), the
  default and fallback shaders, the blur passes and sizes, the composite grid, the noise
  textures.
- `wasm`: `mv_shader`, `mv_blur_passes`, `mv_uniforms`, `mv_noise`, `mv_comp_grid`,
  `mv_comp_index`, `mv_out`.
- `preset::Preset::branded`, `BRANDS`: a preset that shows a brand (a `sampler_winamp…`
  picture) — left out of the starter set (`pick_presets`) and of the preset archives
  (example `branded_presets`).
- Example `make_textures`: the pictures of the texture set made by program, under the
  names presets ask for; `textures/sources.tsv`: the photographs and maps of the set
  (CC0, public domain, CC BY) with source, author, license and sha256.
- Textured shapes read the previous frame the right way up: MilkDrop's `tv` counts from
  the frame's top row, ours is stored bottom row first (found by the check against a
  reference, `utils/milkviz-ref.sh`).
- Example `sound_levels`: bass, mid, treble and their `_att` of each frame on raw sound,
  for a check against a reference.
- The hue's random start (`m_fRandStart`) covers MilkDrop's range: `rand() % 64841` …
  `% 31571` times 0.01 — hundreds of radians, the corners start anywhere on the circle.
- Motion vectors count y from the bottom, as MilkDrop's `DrawMotionVectors` and
  `ReversePropagatePoint` do: the rows of a fractional count and `mv_dy` were mirrored.
- The sound and the frame count belong to the visualizer, not to a preset (`Engine::next`,
  `mv_load` after a preset): the init code of the next preset sees the levels of the sound
  playing, `frame` keeps counting; before any sound the levels are 0, as MilkDrop's zeroed
  sound (init code such as `mtime = 150 + bass_att*1000`).
- `%` takes both sides without their sign, as ns-eel does (`fabs`, `fistp`, unsigned
  division): `-7 % 3` is 1.
- Example `frame_values`: the per-frame values of a preset after each frame's equations,
  any variable by name, for a check against a reference's values.
- Profiles (`engine::Profile`, `Options::profile`; `mv_load`'s last argument, 0 or 1):
  MilkDrop's own drawing, or projectM 4's where it departs from it — the sound's levels
  (samples not cut to 8 bits, the bands on the damped spectrum), `%` keeping the left
  side's sign (`eel::Env::signed_mod`), the warp waves' y turned, the main wave's mode and
  flags and the composite's echo, gamma and filters from the preset file only, the hue on
  every preset without shader, decay not cut to a byte, motion vectors a texel's diagonal
  long at least and read at the mirrored point. Checked against projectM as it is
  (`MILKVIZ_PROFILE=projectm utils/milkviz-ref.sh`): the projectM profile is
  closer to it than the MilkDrop one by 6–12 dB on 8 of 10 presets.
- `mv_levels`: the last frame's bass, mid, treb and their `_att` (the page's hard cuts).
- Examples `sound_levels` and `frame_values` take `--projectm`.
- Example `pick_presets` writes each preset's version after a tab (1, or 2 with MilkDrop 2
  shaders) and leaves out those of `presets/excluded.txt` (a line a preset, or `<start>*` for
  a whole family) and the subcategory «! Transition», and puts our own presets
  (`presets/quasar/`) first; names with `#`, `?`, `%`, `;` or `\` are left out too (the
  ingress in front of the site refuses them encoded in a path). The starter set, checked by
  a run of all its presets: 863 — our 2, 167 original, 694 from Cream of the Crop; 12 left out as black, 9 as hanging the page,
  and the 4 of «! Transition»; others from the same subcategories in their place, checked
  too.
- `hlsl`: floats multiply and divide as on Direct3D 9 (`_mul`, `_div`): 0 times anything,
  infinity too, is 0, so 0 / 0 is 0. In GL these were NaN, and whole frames black: the
  "Blendin to myself … glassball dance" and "if it's good enough … re-m flx" families and 6
  other presets draw now, and are back in the starter set. A literal factor or divisor
  other than 0 stays a plain product or quotient.
- `presets/quasar/`: our own presets, by extoor and Claude (MIT), written by `cubes.py`:
  "spectrum cubes", a 3D spectrum analyzer of cubes, in MilkDrop 1 and, as "spectrum cubes
  glow", MilkDrop 2 (a ray traced field, a camera turning round it, smoke, glow).
- `blend`: a soft change of preset as MilkDrop 2 makes it — both presets play, their
  meshes mixed vertex by vertex along a random pattern (wipe, plasma, circle) that also
  gives the new preset's passes their alpha, the composite's values mixed by a cosine and
  switched at the snap point; `mv_load(…, blend)`, `mv_blending`, `mv_old_uniforms`, the
  mesh five numbers a vertex (the alpha).
