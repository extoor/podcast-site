# Changelog

All notable changes to milkviz.js, which draws MilkDrop presets with WebGL2 (the engine is
`milkviz.wasm`, crate `milkviz`). Versions follow [Semantic Versioning](https://semver.org/).
The version lives in one place, `VERSION` in `milkviz.js`; CI checks that every change to
the file raises it and that this file starts with it.

## 0.8.0

- The shaders of our own passes and the blur's numbers come from the module (milkviz 0.5.0: `mv_pass`, `mv_blur`),
  where the site's app takes them too. The pictures are the same, bit for bit (24 presets, 200 frames).

## 0.7.0

- The menu's mark of the picked row is a drawn solid equilateral triangle, as the player's
  play mark, not the font's `►` (long and flat in some fonts).

## 0.6.0

- `attach` gives `stats()`: the frames drawn so far, the last second's frames drawn and the
  browser's frames a second (the FPS corner's two), and the engine's memory; `create` gives
  `memory()`. For the player's debug page.

## 0.5.0

- The plugin starts with the preset that played last (kept in localStorage, `<storage>.last`),
  not with `first` every time: `first` only when none played before, or the last one is no
  longer in the list or the filter hides it.

## 0.4.0

- The projectM profile as projectM 4 draws: picture files without mip levels; the warp
  shader's unit-0 sampler (the first of the frame's samplers by name) wrapping by bTexWrap,
  bilinear; the composite grid's u/v half a texel on; a warp triangle the engine marks NaN
  reads the frame's corner (the four blended when it wraps). `mv_translate` gets the profile.
- The projectM profile's frame alpha as projectM's: the frames start at alpha 0 (a new
  texture), and the warp keeps the last frame's alpha (it multiplies the frame by decay,
  decay, decay, 1) — textured shapes multiply by it. Smooth lines (the engine's `SMOOTH`
  flag): the alpha times the coverage across.
- The projectM profile's blur levels as projectM's passes (`Blur1/Blur2FragmentShaderGlsl330`):
  a pixel's centre in GL, the vertical pass not moved a texel to the right, and the
  horizontal passes a texel up (the first) or down (the rest, which projectM runs on the
  picture upside down). blur1 and blur3 of a test preset: 31 → 47 dB and 44 → 49 dB.

## 0.3.0

- The composite shader gets its own `rot_rand1`…`rot_rand4` (the engine's `mv_uniforms`
  carries them last), as MilkDrop 2 draws them for each shader.
- Presets that flash (marked `flash` in the list, a third column) are not shown by default:
  the filter "Presets" — all (but the flashing), MilkDrop 1, MilkDrop 2, and a fourth choice,
  "all, flashing too", which alone shows them. Broken presets stay out in every choice (they
  are not in the list at all).

## 0.2.1

- The menu shows the version on its title's line, on the right: `milkviz 0.2.1`, and the
  engine's after a slash if a cached `milkviz.wasm` is another.
- `picked()` of the driver (`MilkViz.create`): the pictures the last preset loaded took for
  its random samplers (`sampler_randNN`), `{ "00": file, … }` — for a reference renderer to
  take the same (utils/milkviz-ref.sh).
- The projectM profile: a composite shader reads the frame just drawn, as projectM's does
  (MilkDrop's — the frame before the warp, as before).
- The composite without shader shows the frame as MilkDrop 1 does on Direct3D 9: on a quad
  a pixel past the window all round, uv 0 to 1, so the picture comes out a little smaller and
  read between texels (anchored at the left and the top); the projectM profile on the same
  quad with GL's pixel centres.
- Textured shapes read the frame bilinear, wrapping as MilkDrop's warp and blur leave the
  sampler: by `bTexWrap` after a warp without shader, always after a warp shader, clamped
  after blur; they took whatever the frame's texture was left with. The projectM profile:
  always wrapping, by the nearest texel.

## 0.2.0

- The menu and the mouse: a click on a row's text (its label or value) changes it, a click
  in the menu's box elsewhere does nothing, a click out of the box closes the menu (before,
  a click anywhere at a row's height changed it).
- Shift+M is left to the page (the player switches where the plugin shows with it).
- A preset change no longer stalls the page: `load()` translates the new preset's shaders
  (`mv_translate`) and hands them to the driver without waiting, the preset playing goes on
  while they compile (`KHR_parallel_shader_compile` says when; without it a few frames) and
  the pictures they read come, then the new one starts; a later `load()` makes an earlier
  one give up. `load(text, { now: true })` starts at once (a change of size or mesh).

## 0.1.0

- `MilkViz.create(canvas, { wasm })`, `load(text)`, `render(seconds, left, right)`,
  `destroy()`: two frames of 512×512 drawn into in turn — motion vectors into the previous
  one, the warp through a 48×48 mesh with decay, shapes, waves and borders on top, then the
  frame shown with echo, hue, gamma and the color effects.
- MilkDrop 2 presets: the preset's own warp shader over the mesh (in two halves, for the
  angle's seam), the blur levels (six passes at most, from the frame before the warp),
  the composite shader over its grid with the corners' hue, the six noise textures, the
  shaders' values each frame; a shader GL refuses — that pass as in MilkDrop 1, with a
  warning. Texture files are not there yet: black.
- Pictures for the shaders: option `textures` (a folder with `index.json`); a preset's
  pictures load when it starts (`load` returns a promise: ready, or 5 s), with mipmaps,
  bottom row first as the frames; `randNN` picks one at random (from those whose name
  starts with the prefix), the same for a slot in both shaders; `texsize_<name>` from the
  picture.
- Motion vectors are drawn: they go into the previous frame, which was also bound as the
  draws' texture — a feedback loop WebGL refuses, so not one was drawn (found by the check
  against a reference, `utils/milkviz-ref.sh`).
- The frame's size, the mesh and the profile set by `create`'s options and `setup()`
  (`width`, `height` — any shape, the shaders get its aspect —, `meshX`, `meshY`,
  `profile`); `levels()`; with the projectM profile a textured shape's alpha takes the
  frame's, as projectM does.
- `MilkViz.attach(canvas, { wasm, textures, presets, list, first, lang, font, storage })`: the
  plugin on its own — presets of a list in turn (by time, random or in order, a hard cut on
  a loud beat as MilkDrop or projectM decides it, back, lock), its settings with the
  profiles' defaults (MilkDrop 2: 16 + 0…10 s, 48×36, 30 fps; projectM 4: 30 ± 1 s,
  32×24, 35 fps) kept in `localStorage`, the frame at the canvas's own pixels or a lower
  resolution of the same shape, and its menu drawn into the picture (WebGL) in English,
  Russian and Ukrainian; its keys (M menu, N, B, L) and clicks while the canvas has the
  focus. The page gives it only the sound: `frame(seconds, left, right)`.
  «Show FPS»: frames drawn / the browser's frames a second at the bottom left, digits
  only; the menu hint on getting the focus fades after 3 s and doesn't come
  when the focus comes straight back (the player gives it back on every redraw). «Presets»: all, MilkDrop 1
  or MilkDrop 2 only (the list's lines may carry the version after a tab). «Reset to
  defaults» in the menu.
- `attach`'s `first`: the preset to start with (a list's line; added to the list if it
  isn't there), then as the settings say: a page can open with its own preset.
- Soft change: `load(text, { blend, keep })` keeps the old preset's shaders for the change
  and draws the warp and composite as MilkDrop does (the old pass, the new one over it by
  the vertices' alpha); the plugin blends by the time (MilkDrop 2.7 s, projectM 3 s,
  «Soft change» in the menu) and on N / B (1.7 s), cuts on a beat, and goes on from the
  picture there is instead of black.
- The preset's name (and the notes under it) in as many lines as it takes, without a
  dark strip (the letters outlined); the FPS at the bottom left, clear of them.
