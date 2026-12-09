# Changelog

All notable changes to milkviz.js, which draws MilkDrop presets with WebGL2 (the engine is
`milkviz.wasm`, crate `milkviz`). Versions follow [Semantic Versioning](https://semver.org/).
The version lives in one place, `VERSION` in `milkviz.js`; CI checks that every change to
the file raises it and that this file starts with it.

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
