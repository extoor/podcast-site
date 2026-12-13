# utils

**English** | [Українська](README.uk.md) | [Русский](README.ru.md)

Small helper scripts for the project. They are not part of the site build.

## audiocore-results.sh: every engine format against its reference

The full check of audiocore by one command, for `audiocore/RESULTS.md`:

```sh
utils/audiocore-results.sh [<music> [<out>]]    # PARTS="decoders dsd ay chips modules midi"
```

From 30 s of `<music>` (any file FFmpeg reads; default `build/test-media/sound.mp3`) it makes
test files with FFmpeg's encoders (WAV, FLAC, MP3 MPEG-1/2/2.5 CBR and VBR, Vorbis, Opus
SILK/hybrid/CELT, AAC in MP4 and ADTS; 5.1 but for MP3) and `dsd_encode` (DSF, DSDIFF), then runs
`ffmpeg_compare` (FFmpeg, libvorbis, libopus; the ISO/IEC 14496-26 AAC streams against their
reference waveforms and FFmpeg's FATE samples, if they are in `build/test-media/iso/`,
`fate/`), `dsd_compare` (exact filter, FFmpeg, mpv), `dst_compare` (the ISO DST streams), the
AY test `matches_psg_dumps` on the reference player's register dumps of every AY file of
`$AY_DIR` (`/media/ay`) and of the reference's test files, and the `render` example against
the reference's renders (`$ZXTUNE`, zxtune123): its AY test files, VGM, TFC and E-Tracker
samples, every module of `$MOD_DIR` (`/media/trackers`), and a generated MIDI piece against
FluidSynth on the same SoundFont (`$SF2`, FluidR3_GM); the VGM also against C++ ymfm
(`ymfm-ref.sh`). Files from elsewhere join in where they
are (downloaded by hand, never in git): `build/test-media/modarchive/` (S3M, IT, XM),
`vgm-opl/` (OPL3 VGM), `midi/` (MIDI pieces). Logs go to `<out>/logs/`, the numbers
to `<out>/summary.md` (default `build/audiocore-results/<date>/`). A part without its files
or tools is skipped. An hour or more: run it from `build/queue/`.

## ymfm-ref.sh: VGM against C++ ymfm, bit for bit

```sh
utils/ymfm-ref.sh a.vgm b.vgz …    # OUT=<folder> for the raw files (default build/ymfm/raw)
```

Clones our copy of ymfm (`github.com/extoor/ymfm`, at the commit audiocore's port `src/fm/`
follows) into `build/ymfm/`, builds `utils/ymfm-ref.cpp` with it — a VGM of the OPL chips
played as audiocore plays it: at the chip's rate, a command once the chip's time reaches
it, one register write a chip sample — writes each file's chip samples (16-bit stereo) and
runs the test `matches_ymfm_bit_for_bit` on them. `audiocore-results.sh` runs it on its VGM.

## player-test.mjs: a test page of the player

For development only. Serves a page with every file of a folder: the ones the player
plays are links, played through the engine as on the site; the rest are listed greyed.
It builds audiocore for wasm32 first and serves `web/textplayer` as it is, so a change
to the player or the engine shows after a restart and a reload. Range requests work
(seeking).

```sh
node utils/player-test.mjs                      # build/test-media, port 8088
node utils/player-test.mjs path/to/folder --port 8090
node utils/player-test.mjs path/to/folder --milkdrop build/milkviz-test/served
```

`--milkdrop <folder>`: the MilkDrop plugin too (milkviz built for wasm32), `M` in the player
shows it; its starter list (`milkviz/presets/starter.txt`) names the presets
`original/…`, `cream/…` and our own `quasar/…`, so the folder holds those three (links to
the unpacked sets and to `milkviz/presets/quasar`).
`--textures <folder>`: the pictures the shaders read (with `index.json`, as
`utils/milkviz-textures.sh` makes them; by default `build/milkviz-textures/set/textures`, if
there): without them presets that draw with pictures stay black. `--list <file>`: another
list instead of the starter one (to compare a few presets); `--first <preset>`: the
plugin starts with this one (a line of the list).

Open `http://localhost:8088/`; in VS Code (Remote-SSH, the dev container) the port is
forwarded to the Mac by itself (the Ports tab). The engine needs a secure context:
`localhost` is one, a plain `http://<host>:8088` is not, and there the player falls
back to `<audio>`.

MIDI needs SoundFonts: put `.sf2` files into `build/soundfonts/` (not in git), the page
offers each one in the player's options. The two the site uses: GeneralUser GS
(github.com/mrbumpy409/GeneralUser-GS, `GeneralUser-GS.sf2`) and FluidR3_GM (in
`fluid-soundfont_3.1.orig.tar.gz` from Debian's pool, `pool/main/f/fluid-soundfont/`);
both are also assets of the release
[`soundfonts-1`](https://github.com/extoor/podcast-site/releases/tag/soundfonts-1). For the
dev site (nginx serves `build/soundfonts/` under `/soundfonts/`) give them to sitegen:
`--soundfont GeneralUser-GS.sf2="GeneralUser GS 2.0"`, once per file.

The help's language: `#ru` or `#uk` at the end of the address (`http://localhost:8088/#ru`),
English without it.

## player-shots.mjs: screenshots of every panel of the player

After any change to the player: screenshots of the window playing, the options (`O`), the
help (`H`), the analyzer's help (`Shift+H`) and About (`Ctrl+A`) — with a plugin on the page
also its panel (`M`) and its own menu —, to look at each one
(frames closed, columns aligned, nothing cut). Drives headless Chromium on a running
`player-test.mjs` page; the first file whose name has wide characters (`山本剛.mp3`) is the
one opened, if the folder has one. PNG files into `build/player-shots/`.

```sh
node utils/player-test.mjs path/to/folder --port 8088 &
node utils/player-shots.mjs http://127.0.0.1:8088/ build/player-shots --lang ru
```

## banner-svg.py: the site banner as SVG

Draws a banner in the pixel font of the site («QUASAR / RADIO», «TRACKER / MUSIC» and
so on) as an SVG image, for the README or anywhere else a picture is needed. It looks
like the banner on the site: bricks made of `█`, two box-drawing outlines and the
rainbow gradient.

The image is plain vector shapes with no fonts, so it shows the same everywhere,
GitHub included (an SVG in a README is shown through `<img>`, where fonts don't load).
The letters come from `sitegen/src/banner.rs`, so after a change to the banner font
the script draws the new letters. The size and place of a brick in its cell come from
the banner font itself (`sitegen/fonts/dejavu-sans-mono-banner.ttf`, its `█` and line
metrics), so the gaps between the bricks are those on the site (`--ttf` for another
font file).

### Requirements

Python 3.8 or later, nothing else (standard library only). macOS and Linux already
have it. On Windows, install Python from python.org and run the script as
`python utils\banner-svg.py`.

### Usage

Run it from anywhere in the repository; the font file is found relative to the script.

```sh
utils/banner-svg.py                                  # QUASAR / RADIO -> banner.svg
utils/banner-svg.py "TRACKER/MUSIC" -o trackers.svg
utils/banner-svg.py "ZX/SPECTRUM" -o zx.svg
utils/banner-svg.py --transparent -o banner-transparent.svg
utils/banner-svg.py --help
```

| Argument | Meaning |
|---|---|
| `text` | Banner lines separated by `/`, default `QUASAR/RADIO`. Letters are made upper case. |
| `-o`, `--output` | Output file, default `banner.svg` in the current directory. |
| `--font` | The file with the banner glyphs, default `sitegen/src/banner.rs`. |
| `--ttf` | The banner font, its `█` gives the bricks' size, default `sitegen/fonts/dejavu-sans-mono-banner.ttf`. |
| `-t`, `--transparent` | Transparent background instead of the black one. |

Only the letters of the banner font are available: `A C D E F I K L M O P Q R S T U X Z`
and the space. For any other character the script stops with an error naming it. To add
a letter, add its glyph to `glyph()` in `sitegen/src/banner.rs`.

### In a README

```html
<p align="center"><img src="docs/banner.svg" alt="QUASAR RADIO" width="720"></p>
```

By default the picture has a black background with rounded corners, so it looks the
same in the light and the dark GitHub theme. With `--transparent` it takes the page's
background: fine on a dark one, but on a white one the yellow and light-green letters
are pale. `width` scales it without any loss of quality.

The project READMEs show the transparent banner and switch to the black one only for
the light theme (`<source media="(prefers-color-scheme: light)">`): Forgejo drops
`<source>` from the page, so whatever is in `<img>` is what it shows.

To look at the result as a PNG (needs `librsvg`: `apt install librsvg2-bin`,
`brew install librsvg`):

```sh
rsvg-convert -z 2 banner.svg -o banner.png
```

## player-svg.py: the player as SVG

Draws the player window for the [textplayer README](../web/textplayer/README.md) as
`web/textplayer/player.svg`, from the text drawing `web/textplayer/player.txt`. A code
block with the drawing drifts wherever the reader's monospace font lacks some of its
characters (`█░►←↑→↓…` come from another font with another width); in the SVG every
character has its own cell, and the frame and the bars are lines and rectangles.

What the script adds to the drawing, as the player draws it:

- the top border: the title `Browser Player v<VERSION>` (`VERSION` from
  `web/textplayer/textplayer.js`) centred, `[↗]` on the right;
- under the progress line, the LED spectrum analyzer (23 bars, 18 segments, held peaks,
  the Rainbow theme) with fixed sample levels;
- the window alone, as in the player (the frame with padding around it), nothing outside it,
  in the player's colours and its bold monospace font (`--palette` picks other colours).

Python 3.8 or later, standard library only.

```sh
utils/player-svg.py                  # web/textplayer/player.txt -> player.svg
utils/player-svg.py --check          # exit 1 if player.svg is out of date
utils/player-svg.py --help
```

| Argument | Meaning |
|---|---|
| `input` | The text drawing, default `web/textplayer/player.txt`. All lines the same length. |
| `-o`, `--output` | Output file, default the input with `.svg`. |
| `--version` | Version in the title instead of the one in `textplayer.js`; `""` keeps the drawing's top border. |
| `--palette` | Colours: `window` (the player's grey window, the default), `midnight` (its Midnight look, opaque: an image has nothing to blur) or `page` (no background; reads on a white page and on a dark one). |
| `--no-spectrum` | No analyzer under the progress line. |
| `--check` | Write nothing; exit 1 if the output file differs from what would be written. |

**When the player's version changes, redraw the picture** (`utils/player-svg.py`) and
commit `player.svg` with the change: CI (`textplayer picture is up to date`) runs
`--check` and fails otherwise. To change what the window shows (fields, values), edit
`player.txt` and redraw.

## milkviz-test.mjs, milkviz-flicker.mjs, milkviz-textures.sh, milkviz-presets.sh, milkviz-ref.sh: the MilkDrop visualizer

- `milkviz-test.mjs` — a test page of the visualizer: presets of a folder played on a
  sound file, frame n on the 576 samples before n/60 s (the same pictures each run); with
  `--shots` a picture of each preset (headless Chromium), with `--textures <folder>` the
  pictures for the shaders, with `--profile projectm` drawn as that profile draws; `/plugin` —
  the whole plugin (`MilkViz.attach`: the starter list in turn, its settings and menu). See
  [`milkviz`](../milkviz/README.md). `--fps 30` steps the time as a plugin drawing 30 frames
  a second, `--size 128` draws on a smaller canvas (faster), `--flicker` keeps each frame's
  8×8 grid of luminance and saturated red next to the picture (`<name>.flick`).
- `milkviz-flicker.mjs <folder>` — the flashing presets among those `.flick`: more than 3
  flashes a second over a quarter of the picture or more (the general and red flash
  thresholds of WCAG 2.3.1 — a danger to people with photosensitive epilepsy). Its list goes
  to `milkviz/presets/flashing.txt`; the plugin shows them only when asked for all presets.
- `milkviz-textures.sh <out>` — the texture set as one archive for a release,
  `milkdrop-textures.tar.gz`: the pictures made by program
  (`milkviz/examples/make_textures.rs`) and the photographs and maps of
  `milkviz/textures/sources.tsv` (CC0, public domain, CC BY; downloaded, checked by
  sha256, cropped, resized), with `CREDITS.md` and `textures/index.json`. `--pin` writes
  the sha256 of a new source into the list.
- `milkviz-presets.sh <original> <cream> <out>` — the preset sets as archives,
  `milkdrop-presets-original.tar.gz` and `milkdrop-presets-cream.tar.gz`, from clones of
  projectM's repositories; presets that show a brand (Winamp) are left out, `SOURCE.md`
  names the commit and what was left out.

Both give the same archive from the same sources, byte for byte (on the same Debian: the
dev container's, as the release workflow's). Needs ImageMagick (`magick`) and `unzip`. The
presets are at each archive's root as the starter list names them (`original/<file>`,
`cream/<category>/…`). The release is built by GitHub: `.github/workflows/milkdrop.yml`
runs both on a tag `milkdrop-<n>` and publishes the archives only if their sha256 are those
of the chart's `milkdrop.archives` for that tag; so the sums these scripts print go into
`deploy/helm/podcast-site/values.yaml` first, then the tag.

- `milkviz-ref.sh build` — the reference for the visualizer: libprojectM 4 as a tool, cloned
  and built in `build/milkviz-ref/` with local patches: frame time from the frame number
  (`PM_FRAME_STEP`), the sound levels (`PM_AUDIO_LOG`) and any per-frame values
  (`PM_VALUES_LOG=zoom,q1,…`, as milkviz's example `frame_values` prints them) of each frame
  in the log, the hue's random start fixed (`PM_RAND_START`); and where projectM departs from
  MilkDrop's own code, as MilkDrop does it — the y of the warp waves, a negative zoom's
  power, the hue without a composite shader, echo, gamma and the four filters from the
  frame's equations, the main wave's mode, additive, thick and dots flags from them too,
  decay and the colours of borders and motion vectors as bytes that wrap past 1, motion vectors (plain lines, one texel at least, the warp read at the
  vector's own point), a textured shape's alpha, `%` without sign and in 32 bits, `|` and `&` in 64 (as the x87
  converts), whole numbers in the code read as doubles (projectm-eval took them with `atoi`),
  arithmetic with a 24-bit mantissa cut toward zero and `x/0` infinity (MilkDrop's x87; projectm-eval
  gave 0 for a divisor under 0.00001),
  texture files with all their mip levels, sampled through them (MilkDrop's MIPFILTER), a composite shader reading the frame
  before the warp, a warp shader's samplers reading past the edge by their names (not by
  `bTexWrap`), a custom wave of dots not smoothed, everything drawn half a pixel right and down (Direct3D 9's
  pixel centres; video echo and gamma too, on their quad a pixel past the window), textured
  shapes read bilinearly, wrapping as the warp and blur leave MilkDrop's sampler, thick lines a whole pixel right and
  down, motion vectors far past the screen cut short at a box a frame wider (as Direct3D 9
  clips them; llvmpipe filled wedges), the main wave's modes 4, 6 and 7 a third of the width
  in points, a blurring preset's first frame drawn into the frame (projectM's blur textures,
  made then, left the screen bound), `atan2(0, 0)` as 0 (Direct3D 9's; GL leaves it
  undefined, Mesa's is not 0), a motion vector's trail from the last frame's u/v of the four
  mesh vertices round its point, bilinearly, as MilkDrop's `ReversePropagatePoint` (projectM
  read a half-float frame of u/v the warp's triangles drew), the start on its idle
  preset. And the harness `milkviz-ref.c` (draws a preset without a window, EGL, with the dot
  sizes projectM's shaders set — `GL_PROGRAM_POINT_SIZE`, thick waves' dots 2 px; projectM's
  code is not taken into the project). The reference takes what is random in a preset from
  milkviz (`compare` hands it over): the noise textures (`PM_NOISE_DIR`), `rand_frame`,
  `rand_preset` and the rotations of each frame (`PM_SHADER_RANDOMS`, from the example
  `shader_randoms`) and the pictures of the random samplers (`PM_RAND_TEXTURES`, written by
  `milkviz-test.mjs` next to our frame).
- `milkviz-ref.sh compare <presets> <list> <sound> <frame> <out> [textures]` — that frame of
  each preset of the list in both, on the same sound and time as `milkviz-test.mjs`: PSNR
  and SSIM, the pictures side by side (ours on the left). projectM is not MilkDrop itself
  (its bass, mid and treble are measured differently): a difference is judged by
  MilkDrop's source; on silence the sound levels of both are 1 and only the drawing is
  compared, and with sound the reference draws with milkviz's sound of each frame — levels,
  aligned waveform (all 576 samples), spectrum (`PM_SOUND_FRAMES`, from the example
  `sound_frames`), custom waves sampled as in MilkDrop's `DrawCustomWaves`. Gently, sized to the machine: presets in batches (`MILKVIZ_BATCH`; 20, 40 from 32 GB of
  memory) with a fresh Chromium each; the reference frames and PSNR/SSIM side by side
  (`MILKVIZ_JOBS`, a quarter of the cores), two threads each for the software GL and
  ImageMagick, and at the same time our frames of the batch (`MILKVIZ_VIEWS` Chromiums, two
  from 16 cores, on free ports); each step at the lowest priority with a time limit,
  and stopped when free memory falls below `MILKVIZ_MIN_FREE_MB` (an eighth of the memory,
  1500 at least): a long run once hung a smaller machine. The result does not depend on
  `MILKVIZ_JOBS` or `MILKVIZ_VIEWS`. With `MILKVIZ_PROFILE=projectm` (`build`, then `compare`) the reference is
  projectM as it is — only what the tool needs patched, built apart (`milkviz-ref-asis`) —
  against our frames in the projectM profile. Needs cmake, the EGL and GL headers, glm, ffmpeg.

## milkdrop-wine/: real MilkDrop 2 under Wine

A second reference for the visualizer, beside projectM: MilkDrop 2 itself (`vis_milk2.dll`
from Nullsoft's sources, BSD-3-Clause) built with mingw-w64 and run under Wine on a virtual X
screen by a small Winamp stand-in (`mdhost.c`). Not for production; everything it makes goes
to `build/milkdrop-wine/`.

- `setup.sh [sound]` — from nothing, again after the dev container is rebuilt: the packages
  (Wine with i386, mingw-w64, Xvfb, i386 Mesa), MilkDrop 2's sources and its `data/*.fx` (from
  MilkDrop3's copy; both at a pinned commit), Microsoft's HLSL compiler `d3dcompiler_47.dll`
  (32-bit, from Electron's release, sha256 checked: Wine's own compiler has no `if` in
  `ps_2_0` and no effect syntax), a Wine prefix, the sound as raw float32, then `build.sh`.
- `build.sh` — a fresh copy of the sources, `patches.py`, `fixcase.py` (include spellings on a
  case-sensitive disk), `forscope.py` (MSVC 6's `for` scope), compiled; `stubs.cpp`,
  `compat.h`, `mdw_lang.h` stand in for what Winamp gave. Files compile side by side on half the
  cores (about 2 min).
- `run.sh <preset.milk> <out> <frames> [fps]` — one preset from frame 0, time = frame / fps
  (60), Winamp's 576 samples a frame (8 bits, the 16-bit sample's high byte, as Winamp gives
  them) from the sound (`MDW_SOUND`: another one, e.g. `stage/silence.f32`), the frames asked
  for as `<out>/<frame>.ppm`; MilkDrop's messages (a shader that won't compile) to stderr.
  About 3 s a preset. Two runs give the same pictures bit for bit: `patches.py` takes the
  clock out of the noise textures (MilkDrop seeded and shuffled them by
  `QueryPerformanceCounter`), clears the blur textures before their first use and draws every
  frame given; the host's random numbers are a fixed sequence. Each run gets a folder of its
  own (MilkDrop keeps `milk2.ini` next to the plugin), so runs go side by side. What is random
  in the shaders can be milkviz's instead (absolute paths): `MDW_NOISE_DIR` — the noise
  textures, `MDW_SHADER_RANDOMS` — rand_frame, rand_preset and the rotations of each frame (both
  from the example `shader_randoms`), `MDW_RAND_TEXTURES` — the pictures for `sampler_randNN`
  (the `.rand` the test page writes). `MDW_VALUES_LOG` — a file that gets each frame's time,
  fps and sound levels as the preset sees them (`VALUES <frame> <time> <fps> <bass> <mid>
  <treb> <bass_att> <mid_att> <treb_att>`), for a check against the example `frame_values`;
  `MDW_FRAME_LOG` — each frame's values after its equations and MilkDrop's range checks (the
  motion, colours, borders, motion vectors, q1…q32: `FRAME <frame> <name>=<value> …`).
- `values.sh <presets> <list> <sound> <frames> <out>` — milkviz's values against MilkDrop's,
  frame by frame (those two logs against the example `frame_values` on the same sound): a line
  a preset — `same`, or the first frame where a value differs (relatively more than 1e-5) and
  which; all the cores, under `nice`; the starter set — about 10 minutes. Most of what
  differs comes from the first frame with sound, where bass, mid and treb are equal but for
  the last bit: on the stand that bit comes from Wine's `sinf` (the FFT's window), not from
  MilkDrop's code, and presets that compare the bands with each other blow it up.
- `compare.sh <presets> <list> <sound> <frames> <out>` — milkviz against MilkDrop: one frame
  of each preset of the list on the same sound, time and random values (ours from
  `utils/milkviz-test.mjs` with the stand's textures), PSNR and SSIM, the pictures side by side
  in `<out>/pairs/` (ours on the left); `!` — MilkDrop couldn't compile a shader
  (`<out>/ref/<name>.log`). Half the cores for MilkDrop (`MDW_JOBS`), two Chromiums for ours
  (`MDW_VIEWS`), under `nice`; the 863 presets of the starter set — about an hour.
- Not quite MilkDrop on Windows: shaders are compiled by `d3dcompiler_47` through Wine's
  `d3dx9`, not by the legacy compiler MilkDrop asked for (`D3DXSHADER_USE_LEGACY_D3DX9_31_DLL`,
  gone with the DirectX redistributable of June 2010), and drawn by Wine's Direct3D 9 on
  Mesa's software GL. The newer compiler is stricter: 47 of the 703 MilkDrop 2 presets of the
  starter set don't compile on the stand (32 over the instruction limit of `ps_2_0`/`ps_2_a`,
  others a variable used before it is set, `pow` as a name, `double`) and are drawn with the
  default shaders — those can't be compared here. `MDW_SHADER_FLAGS` hands the compiler
  `D3DCOMPILE_*` flags (none by default; optimisation levels change none of the 47).
- Mip levels of picture files: MilkDrop loads them with all levels and D3DX's default filter
  (box on Windows); Wine's `d3dx9` builds them by point sampling, so a preset that shrinks a
  picture a lot (polar coordinates: «Op illusions», «Planet escher») differs from the stand
  at level 1 and below — at level 0 the same (`tex2Dlod`: 16.5 → 37.9 dB). milkviz keeps
  averaged levels, as Windows does.
