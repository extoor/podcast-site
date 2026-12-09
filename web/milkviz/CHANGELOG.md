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
