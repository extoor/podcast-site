# milkviz

**English** | [Українська](README.uk.md) | [Русский](README.ru.md)

A visualizer that plays MilkDrop presets (`.milk`), in Rust built to WebAssembly, for a
square panel of the [text player](../web/textplayer/) (where its help opens). Written from
the descriptions of the preset format and its expression language and checked against
reference renders; no code of other players is taken (projectM is LGPL, this project MIT).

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
  functions of the presets, `megabuf`/`gmegabuf`, `loop`/`while` within a budget of steps
  per run, whitespace ignored even inside names (presets count on that). A program that
  can't be read is skipped; the rest of the preset plays.

Checked on 10,347 presets (the projectM "Cream of the Crop" pack and MilkDrop's own):
10,340 read with every equation; the 7 others have broken code.

```sh
cargo test -p milkviz
cargo run --release -p milkviz --example check_presets -- <folder>...
```

## Starter set

The server keeps every preset; the player starts with a starter set,
[`presets/starter.txt`](presets/starter.txt) (one preset a line, `<pack>/<path in it>`),
made by the `pick_presets` example: MilkDrop's own presets rated 4 or 5 (170) and from
each subcategory of "Cream of the Crop" 4 different ones, variants of one preset counted
once (699); presets whose equations don't all read are left out. 869 presets, about 10 MB
(a preset is ~10 KB, 2–4 KB gzipped). How the rest are shown (the visitors' ratings,
categories) is for later.

```sh
cargo run --release -p milkviz --example pick_presets -- <original> <cream> > presets/starter.txt
```

## Next

The engine (the warp mesh, decay, waves, shapes, borders, motion vectors, blending of two
presets), drawing through WebGL2, the shaders of MilkDrop 2 (HLSL translated to GLSL), the
player's panel and presets from the server.
