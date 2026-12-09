# Changelog

All notable changes to milkviz, the MilkDrop preset visualizer of the text player.
Versions follow [Semantic Versioning](https://semver.org/): MAJOR for incompatible changes
to the exported WebAssembly functions (`web/milkviz` depends on them), MINOR for new
features, PATCH for fixes. The version is the one in `Cargo.toml`; CI checks that this file
starts with it and that a change to the crate raises it.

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
