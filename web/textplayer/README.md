# textplayer

**English** | [Українська](README.uk.md) | [Русский](README.ru.md)

A DOS-style text-mode audio player for plain links to audio files. The window appears
centered over the page and is drawn entirely with characters: `╔═╗` frames, `█░` bars.
One file, no dependencies; it adds its own styles.

<p align="center"><img src="player.svg" alt="Browser Player" width="640"></p>

The picture is drawn by [`utils/player-svg.py`](../../utils/README.md#player-svgpy-the-player-as-svg) from
[`player.txt`](player.txt), with the version from `textplayer.js`; CI fails when it is out of date.

## Usage

```html
<ol>
  <li><a href="/media/a.mp3" data-title="ZEBRA" data-artist="MORDAX Bastards">…</a></li>
  <li><a href="/media/b.mp3">…</a></li>
</ol>
<script src="textplayer.js"></script>
<script>
  TextPlayer.attach({ links: "ol a[href$='.mp3']" });
</script>
```

The file can also be inlined into a `<script>` on the page. That is why `textplayer.js`
must never contain a closing script tag: the browser would end the script there.

If the repository is public, the file can be loaded from jsDelivr:
`https://cdn.jsdelivr.net/gh/<user>/<repo>@<tag>/web/textplayer/textplayer.js`
(pin a tag, not a branch).

Without JavaScript the links work as usual and open the file.
Ctrl-, Cmd- and Shift-click keep working too: the file opens in a new tab or window.

## Episode data

Taken from the link's `data-*` attributes. All of them are optional.

| attribute      | window line  | if missing                    |
|----------------|--------------|-------------------------------|
| `data-file`    | File         | file name from `href`         |
| `data-title`   | Title        | the file's tag, else link text |
| `data-artist`  | Artist       | the file's tag, else empty    |
| `data-podcast` | Podcast      | the file's album tag, else empty |
| `data-date`    | Date         | the file's tag, else empty    |
| `data-size`    | Size (bytes) | empty                         |
| `data-duration` | — (seconds; with the size, how many bytes a few seconds are before the first byte comes) | empty |
| `data-format`  | Codec        | read from the file, else bitrate estimated from size and duration |
| `data-cover`   | the cover    | a picture's URL on the same site, for a file without its own (it wins over the file's) |

`data-format` is a ready-made string such as `MPEG-1 Layer III  192 kbps CBR  44.1 kHz  Stereo`
(in podcast-site `podscan` makes it, module `mpeg.rs`).

What the page leaves out the player reads from the file itself, from the first bytes it
downloads anyway (a module: the whole file), and sets on the link: ID3v2 and the first
MPEG frame of MP3, STREAMINFO and the Vorbis comment of FLAC, `fmt ` and LIST INFO (or
an `id3 ` chunk) of WAV, the head of DSD (its tags after the samples: one more request), the Vorbis comment of Ogg Vorbis and Opus (its length from the last page: one more request), the ADTS header or the MP4 sample entry and iTunes' `ilst` of AAC (a `moov` at the end: one more request), the GD3 tag of VGM, the header of a module or an AY piece. The page's attributes
always win. Behind `<audio>` (no engine) the player asks for the file's first 64 KB
itself, same origin only.

**The cover.** With the engine, the picture the file carries — the front cover of an ID3v2
tag (`APIC`, `PIC`; MP3, and DSF's tag after the samples) or FLAC's `PICTURE` block, else
its first picture — or a link's `data-cover` (a picture on the same site, fetched when the
track plays; it wins over the file's) is shown at the analyzer's left, square, with the
same space on its four sides (the progress line, the separator, the frame, the analyzer
squeezed into the columns beside it; the analyzer hidden: the cover alone). It is drawn on
a canvas in the screen's own pixels: the browser decodes the picture from the bytes in
memory (`createImageBitmap`: no address is loaded, so the page's CSP needs nothing for
it), the player keeps its middle square at up to 1024 pixels (a bigger one scaled down,
never up) and scales that to the size shown, with Lanczos-3 in linear light. The player
keeps the file's metadata as the bytes pass (an ID3 tag, FLAC's blocks: downloaded anyway
before the sound; at most 16 MB), with nothing asked for twice. On by default; "Cover" in
the options (`O`) turns it off (then no metadata is kept).

## `attach` options

| option         | default                 | meaning |
|----------------|-------------------------|---------|
| `links`        | `"a[data-tp]"`          | CSS selector or an array of `<a>` elements |
| `title`        | `"Browser Player v<version>"` | title in the top frame |
| `lang`         | `""`                    | language of the `H` help: `en`, `ru` or `uk` (`ua` works too); empty — the page's `<html lang>`, else English |
| `item`         | `"li"`                  | closest ancestor of the link that gets `playingClass` (the link itself if there is none) |
| `playingClass` | `"tp-playing"`          | class of the current track, to highlight it in the list |
| `width`        | `70`                    | inner width of the window, in characters |
| `bufferTarget` | `60`                    | seconds buffered ahead of the playhead shown as a full `Buf` bar (`<audio>`; with the engine the full bar is its reserve) |
| `signer`       | `null`                  | with quasar-sink: a URL that signs a link to a file of the site (`POST {"path": "/lib/…"}`, `/media/…`, `/modules/…`, `/ay/…` → `{"url": "/sig/…", "until": <Unix seconds>}`; 401 — not signed in: the file's own address) for the device to download a closed section's file itself |
| `art`          | `null`                  | the picture of a track another player plays on a quasar-sink: `art(link)` → its address on the page's own site (`link.dataset.track` — the track's number there) or `""` |
| `star`         | `null`                  | the page's favourites: `{ state(link), toggle(link), label(on), watch(fn) }` — `state` says whether the link's track is one (`true`, `false`; `null` — it cannot be: no button), `toggle` changes it, `label` is the button's name, `watch` is given a function to call when a state changed. A button `[☆]` in the window's top border and in the bar's, the key `*` in the window, a row in the help |
| `listened`     | `null`                  | told how a track is listened to: `({ link, list, at, ended, first })` — `at` seconds from its start, `list` the path of the page it plays from, `first` — of this listening for the first time. After half a minute of music (half of a short track), then every minute of it, on a pause, at the end and on leaving |
| `closed`       | `null`                  | told when the visitor closes the player: `(link)`, the track it had (0.64.0) |
| `home`         | `null`                  | where to go when the site refuses a track and the list's page is gone too (a closed section no longer the visitor's; see "When the site says no" below); `null` — stay |
| `buffering`    | `null`                  | with the engine: a URL of the site's download settings (JSON `{ all: {...}, flac: {...}, ... }`, the `Buffering` class in `textplayer.js` describes every parameter: reserve, first request, request size, waiting before the sound — per kind of file); without it, or until it comes, the defaults (2 min ahead at most, 32 MB, 8 s after a start or a seek, a 4 s first request, 3 s waited for); a live stream has its own `live` (by default it waits for a second whatever every kind does: the air has no seek). Diagrams: [docs/buffering.md](../../docs/buffering.md). |
| `spectrum`     | `true`                  | spectrum analyzer under the progress line: LED-style bars of `▂▂` segments, from 50 Hz to 16 kHz (Web Audio) |
| `spectrumRows` | `18`                    | segments per bar (a segment takes about a third of a line) |
| `spectrumCookie` | `"tp_spectrum"`      | cookie that keeps the `A` key choice for a year (`1` shown, `0` hidden) |
| `spectrumTheme` | `"classic"`            | the analyzer's color theme until the visitor picks one with `T` (see below) |
| `spectrumThemeCookie` | `"tp_spectrum_theme"` | cookie that keeps the `T` key choice for a year (the theme id) |
| `spectrumFps` | `30` | the analyzer's frames a second until the visitor picks others in the options: `20`, `30`, `60`, or `0` — each frame of the screen (120 on some) |
| `spectrumFpsCookie` | `"tp_spectrum_fps"` | cookie that keeps the choice made in the options (`O`) |
| `visualizer`   | `"spectrum"`            | the analyzer's mode until the visitor picks one with `V`: `spectrum`, `bars`, `scope`, `vu`, `stars` |
| `visualizerCookie` | `"tp_visualizer"`   | cookie that keeps the `V` key choice for a year (the mode id) |
| `trackerVisualizer` | `"channels"`       | the same for tracker modules (with the engine), chosen apart from MP3: any mode, `pattern` and `channels` too |
| `trackerVisualizerCookie` | `"tp_visualizer_tracker"` | cookie that keeps the `V` key choice made while a module plays |
| `ayVisualizer`      | `"piano"`          | the same for AY music (with the engine), chosen apart: any mode, `piano` and `registers` too |
| `ayVisualizerCookie` | `"tp_visualizer_ay"` | cookie that keeps the `V` key choice made while AY music plays |
| `ayMachine` | `"spectrum128"` | with the engine: the machine AY music plays as, `pentagon` or `spectrum128` |
| `ayMachineCookie` | `"tp_ay_machine"` | cookie that keeps the choice made in the options (`O`) |
| `ayChip` | `"ay"` | with the engine: the chip AY music plays on, `ay` (AY-3-8910) or `ym` (YM2149: a 32-step envelope) |
| `ayChipCookie` | `"tp_ay_chip"` | cookie that keeps the choice made in the options |
| `ayStereo` | `"abc"` | the channels' places, left / middle / right: `abc`, `acb`, or `mono` |
| `ayStereoCookie` | `"tp_ay_stereo"` | cookie that keeps the choice made in the options |
| `engine`       | `null`                  | `{ wasm, worklet, silence, soundfonts }`: URLs of `audiocore.wasm`, `worklet.js` and a silent audio file of at least 5 s — the WebAssembly engine (see below); `soundfonts`: `[{ id, name, url }]`, the SoundFonts MIDI may play on (the server must answer Range requests) |
| `soundfont` | `""` | with the engine: the SoundFont MIDI plays on, an `id` of `engine.soundfonts` (`""`: the first) |
| `soundfontCookie` | `"tp_soundfont"` | cookie that keeps the choice made in the options |
| `keys`         | `"mpv"`                 | the key layout: `"mpv"` (Space pauses) or `"classic"` (Space: the next track); the visitor picks it in the options |
| `keysCookie`   | `"tp_keys"`             | cookie that keeps that choice |
| `gapless`      | `true`                  | with the engine: the next track follows the current one without a gap |
| `gaplessCookie` | `"tp_gapless"`         | cookie that keeps the choice made in the options (`O`) for a year; it wins over `gapless` |
| `artwork`      | `""`                    | image URL shown with the track in the system's "now playing" |
| `fullscreen`   | `true`                  | on a touch screen (phone, tablet): the first track opens the player full screen, turned sideways where the browser can |
| `fullscreenCookie` | `"tp_fullscreen"`   | cookie that keeps the choice made in the options; it wins over `fullscreen` |
| `look`         | `"grey"`                | the window: `"grey"` (the DOS window) or a dark neon look: `"synthwave"`, `"cyberpunk"`, `"acid"`, `"sunset"`, `"midnight"`, `"edge"` (tinted dark glass, the page blurred behind it; `"night"` is taken for `"midnight"`) |
| `lookCookie`   | `"tp_look"`             | cookie that keeps the choice made in the options (`O`); it wins over `look` |
| `cover`        | `true`                  | with the engine: the picture the file carries beside the analyzer (see below) |
| `coverCookie`  | `"tp_cover"`            | cookie that keeps the choice made in the options (`O`); it wins over `cover` |
| `outputCookie` | `"tp_output"`           | cookie that keeps the audio output picked in the options (a device id; none: the system's; no cookie yet: quasar-sink on this computer once it answers, else the system's) |
| `sinkFetchCookie` | `"tp_sink_fetch"` | quasar-sink: `"0"` — the page sends the device the files' bytes, though it can download them itself |
| `sinkVisCookie` | `"tp_sink_vis_from"` | quasar-sink: the analyzer's sound — `"device"` (its sound back) or `"local"` (decoded in the browser); none: as the files go |
| `sinkDsdCookie` | `"tp_sink_dsd"` | quasar-sink: how DSD goes out, by output (JSON `{ output: "<mode>[@<×88.2 kHz, 0: max>[@<filter>]]" }`) |
| `resampleCookie` | `"tp_resample"` | a stream at another rate than the output's: the resampler's quality, `"high"` or `"fast"` (none: `"best"`), or `"never"` — a quasar-sink output plays only what it takes bit for bit |
| `plugins`      | `null`                  | visualizer plugins by id, `{ milkdrop: { script, wasm, presets, list, textures, first } }`: URLs of `milkviz.js`, its engine, the presets' folder, their list, the shaders' pictures (see below); `first` — the preset to start with |
| `plugin`       | `"milkdrop"`            | the plugin picked until the visitor picks another in the options (`""`: none) |
| `pluginCookie` | `"tp_plugin"`           | cookie that keeps the plugin picked in the options (`-`: none) |
| `pluginShownCookie` | `"tp_plugin_shown"` | cookie that keeps whether its panel is shown (`M`; hidden at first) |
| `pluginViewCookie` | `"tp_plugin_view"` | cookie that keeps where it shows (`Shift+M`): `panel` or `back`; full screen is not kept |
| `pluginSpectrumCookie` | `"tp_spectrum_plug"` | the analyzer shown (`1`) while the plugin is the background or full screen; hidden by default there, the window keeps `spectrumCookie` |
| `pluginCoverCookie` | `"tp_cover_plug"` | the same for the cover (`coverCookie` in the window) |
| `mini`         | `true`                  | `Esc`, Backspace or a click beside the window fold it into the bar at the bottom (see below) and the music goes on; `false` — they close it |

`attach` returns `{ open(index), close(), fold(), unfold(), audio, active, current,
setLinks(links), adopt(links), setLang(code), snapshot(), resume(s), offer(t) }`, or `null` if there are no links. `close` stops the music and closes the
player, `fold` / `unfold` — the bar and back; `active` — a track in the window or the bar, `current` — its address (`""` none); `setLang(code)` — the texts in another language, the music going on.
`snapshot()` — what plays, to be taken up after another load of the page (`{ href, at, playing, folded,
list }`: the track, its time, whether it played, in the bar, the path of the page whose list plays; `null` —
nothing, or a local file); `resume(s)` — takes it up on the new page: that track from that time, in the
window or the bar, playing if it played (a paused one is fetched only on ▶; the time is shown meanwhile);
`false` if the page has no such track. Nothing runs between the two.
`offer({ href, at, links, page })` — the player folded, paused on a track to go on with at `at` seconds, nothing
of it fetched before ▶ (0.64.0): `links` — the list it is in, if not the player's own, `page` — the path of that
list's page; `false` if there is a track already, or not that one.
`adopt` gives the tracks of a page shown without loading it (a site that keeps its player
from page to page): the list played stays until one of them is clicked, the same tracks
again (back on that page) take its place at once. `setLinks` gives the player another list (a selector or an array of links; a page
that builds its list, as [localfiles](../localfiles/) does): the window closes, the new
links play from the next click. A link may be a `blob:` URL of a local file with the
file's name after `#` (`blob:…#song.mp3`): the player knows its kind from the name and
reads it by slices, not by Range requests. The page that made such a URL may also put the
`File` itself into `TextPlayer.files` (a `Map`: the URL without `#…` → the file): the player
then slices the file directly (Chrome can't fetch a `blob:` URL of a file picked through the
File System Access API).
`TextPlayer.themes` lists the analyzer themes as `{ id, name }`.

`TextPlayer.message({ title, text, ok })` shows a message in a window of the player's look
(the visitor's, from the look cookie), without a player on the page: the text wrapped by
words, `[ OK ]` under it; Enter, Space, Esc, the button or a click outside close it. It
returns a Promise resolved then.

### Analyzer modes

`V` switches to the next mode, `Shift+V` to the previous one (or the options, `O`):

| id | name | what it shows |
|---|---|---|
| `spectrum`  | Spectrum  | 23 bands from 50 Hz to 16 kHz as LED segments with peak hold |
| `bars`      | Bars      | the same bands as solid bars in a smooth gradient of the theme, their tops exact to the pixel |
| `scope`     | Scope     | an oscilloscope: the wave (about 23 ms) as a thin line of Braille dots in the theme's darker colors, steady on a rising zero crossing |
| `vu`        | VU        | left and right levels with peak hold, on a dB scale |
| `stars`     | Stars     | a starfield, faster when louder |
| `pattern`   | Pattern   | tracker modules and AY music only: the pattern playing, as its tracker shows it |
| `channels`  | Channels  | tracker modules and AY music only: a bar per channel with its note and instrument |
| `piano`     | Piano     | AY music only: each channel's note on an 8-octave keyboard |
| `registers` | Registers | AY music only: the chip's 14 registers, each channel's note, period, volume and mixer |

Every mode uses the color theme and is as high as the spectrum: switching does not move
the window. Braille
cells are kept one column wide, whatever font the browser takes them from.

### Analyzer themes

`T` switches to the next theme, `Shift+T` to the previous one; for a second the separator under
the analyzer names the new one (`─ Fire ─`). Each colors the segments by their height, bottom to top:

| id | name | colors |
|---|---|---|
| `classic`   | Classic   | green, yellow, red bands, as on hi-fi LED meters (CSS variables below) |
| `fire`      | Fire      | dark red, red, orange, yellow |
| `ice`       | Ice       | navy, blue, sky blue, cyan |
| `rainbow`   | Rainbow   | violet, blue, green, yellow, red |
| `matrix`    | Matrix    | dark to bright green |
| `amber`     | Amber     | brown to amber, like an amber CRT |
| `synthwave` | Synthwave | violet, magenta, pink, cyan |

## WebAssembly engine

With the `engine` option MP3 plays through Web Audio instead of an `<audio>` element. The
page downloads the file itself, in range requests of about 20 s of it (512 KB to 4 MB) as
needed to stay about two minutes ahead, 32 MB at most (a failed request is retried), and an AudioWorklet
(`worklet.js`) decodes it with [audiocore](https://github.com/extoor/audiocore) — Rust built to WebAssembly,
bit-exact with minimp3. What it adds:

- **gapless playback** (`gapless: true`): the encoder delay and padding are cut off (from
  the LAME tag), the next track is downloaded once the current one is, and it starts on
  the very next sample; with `gapless: false` it starts when the current one has ended;
- seeking is a new range request from the byte for that time (constant bitrate), and the
  end of the track stays exact after it;
- the audio context runs at the device's own rate: a file at another rate is converted
  once, by the engine's windowed-sinc filter (flat to 19.8 kHz at 44.1 kHz, aliasing down
  by about 120 dB), not again by the browser; at the device's rate it plays bit for bit (the
  window's codec line says which: see [Output and casting](#output-and-casting)).

The engine also plays **tracker modules** — MOD, XM, S3M, IT (xmrsplayer inside audiocore):
a module is downloaded whole in one request and rendered at the audio context's rate; a
seek lands on a row start within the module, without a new download; gapless works as
with MP3. `<audio>` can't play modules, so they need the engine.

And **AY music** of the ZX Spectrum: Pro Tracker 3 modules (`.pt3`, `.ts`), TurboSound
(two AY chips) too, Pro Tracker 2 (`.pt2`), Pro Tracker 1 (`.pt1`), Sound Tracker (`.stc`, its KSA compilation `.st3` and version 1.x `.st1`), Sound Tracker Pro (`.stp`), SQ-Tracker (`.sqt`, TurboSound too), Sound Master (`.asc`, and 0.x `.as0`), `.ay` files (their own Z80 player, run by the engine) and the register dumps PSG, YM, VTX and AYC (`.psg`, `.ym`, `.vtx`, `.ayc`; the chip's and the frames' rates from the file), on emulated AY-3-8910s with ABC stereo, played the same way. A module does
not say which machine it was written for: the option "AY machine" (`O`, the page ZX Spectrum) picks the
Pentagon (48.83 Hz, AY at 1.75 MHz) or the Spectrum 128 (50 Hz, 1.7734 MHz; the default),
which changes the tempo by 2.4 % and the pitch by a quarter of a semitone. "AY chip"
picks the AY-3-8910 or the YM2149 (its envelope has 32 steps: smoother), "AY stereo" the
channels' places (ABC, ACB, mono); both change as it plays.

And **MIDI** (`.mid`, `.midi`, `.kar`) on a SoundFont the visitor picks in the options:
the file is downloaded whole (it is small), and of the SoundFont (tens or hundreds of MB)
only the parts its notes need — the head, the preset tables, then the samples — by
Range, kept for the next pieces. Without `engine.soundfonts` a MIDI file is skipped.

**DSD** (`.dsf`, `.dff`, DST-compressed DSDIFF too) plays as it downloads too, in chunks
like WAV: audiocore turns the bits into PCM at 88.2 kHz (96 kHz) with its own filters,
then the worklet converts that to the device's rate. A seek asks for the head and the
bytes from a seek unit a little before the time; the engine drops the frames up to it, so
it lands on the sample. DSD64 is 5.6 Mbit/s: the 32 MB ahead are about 45 s of it. DST
frames differ in size: the length is from the file's `FRTE`, a seek takes the frame's
place from its index (`DSTI`, asked for with the tags: one request of 12 bytes a seek),
and without one guesses it from the average frame (near the time, not to the sample).

**Ogg Vorbis and Opus** (`.ogg`, `.oga`, `.opus`) play as they download, gapless (the
granule positions cut the encoder's lead-in, Opus' pre-skip and the tail exactly). A seek
asks for the head and the bytes from about 4 s before the time at the average bitrate (a
page may last 2 s, and an Opus decoder settles on what it decodes before the time); the
engine finds its place by the pages' granules and drops the frames up to it, exact to the
sample. A chained file (streams one after another) plays through; its length is guessed
from the bitrate (the last page is another stream's) and a seek in it starts from the
file's start.

**AAC** (`.aac`, `.m4a`, `.m4b`, `.mp4`; AAC-LC, HE-AAC and HE-AAC v2, audiocore's own
decoder) plays as it downloads, gapless (an MP4 file by its edit list). The engine may ask
for bytes elsewhere in the file: the `moov` box of an MP4 file that has it after the
samples, the sample a seek starts from; the worklet posts `want`, the page answers `jump`
and downloads on from there. A seek in MP4 is exact to the sample; ADTS has no index, so it
takes the bytes at the average bitrate (with SBR the engine asks for some before them too).
A stream that does not say it is HE-AAC (ADTS, an MP4 file without the extension) gets its
format line put right once the engine finds SBR or parametric stereo (the worklet posts
`tools`).

**Live** streams (`.loas`: AAC in LOAS, as the site relays a DAB+ station): one request
without a range, its bytes to the engine as they come, for as long as it plays. No length
(the window says `LIVE` instead) and no seek; a pause closes the stream, and playing again
opens it anew, where the air is then (nothing piles up meanwhile, and the sound is not
late). Until decoding says its bitrate, the seconds the worklet waits for are counted at
64 kbit/s (DAB+'s common rate); a full `Buf` bar is those seconds. A live stream is never
fetched ahead for a gapless change; one that breaks off is asked for again after 0.25, 0.5,
1 s, then every 2 s. On a quasar-sink device it plays when the device says it can (quasar-sink
0.17.0+), else in the browser. Its signal (player 0.59.0): `<stream without .loas>.json` beside
it (the site: `lib/live/<SId>.json`, radiod's `level` 0–5, `synced`, `snr_db`, `window_s`,
`errors`), asked every 3 s while it plays and the window or the bar is seen, shows as bars
`[▂▃▄▆█]` on the left of the window's top border, after the buttons there, and after `LIVE` in the bar — the lit ones in one
colour by the level (`--tp-sig-1` … `--tp-sig-5`), the rest dim (`--tp-sig-dim`, in the dark
looks `--tp-sig-dim-dark`); no sync or a pause — all dim, no sync — "no signal" in the codec
line (0.59.1); the details on
hover and in Options › Output › Reception. No answer — no bars. The same answer may say what is
on the air (0.60.0): `text` (`text`, and `title`, `artist`, `album` where the station names them) —
the line `On air:`, the bar's title, the system's "now playing" — and `picture`, an address beside
it (`<SId>/<16 hex digits>.png` or `.jpg`): the cover, whole, not its middle square. While neither
the window nor the bar is seen it is asked every 15 s, for the system's "now playing".

And **VGM** of the OPL chips (`.vgm`, `.vgz`): YMF262 (OPL3), YM3812 (OPL2), YM3526
(OPL), on audiocore's port of ymfm, played as it downloads, in chunks like FLAC (a `.vgz`
unpacked on the way by the browser's `DecompressionStream`). A seek downloads the file
again from its start: the chips' state at a time is what the commands before it made.

And two FM and tone chips of the ZX Spectrum and the SAM Coupé: **TurboFM** music (`.tfc`,
TFM Music Maker: two YM2203 on the same ymfm port, six FM channels) and **E-Tracker** music
(`.saa`, compiled modules of the SAM Coupé: the SAA1099). Both are small and downloaded
whole, like AY music; a seek plays the piece from its start without sound up to the time.

For tracker modules the analyzer has two more modes (`V`), only while a module plays: the
**pattern** as its tracker shows it (note, instrument, the XM volume column, the effect
with its original code; MOD and XM) and the **channels** (a bar per channel with its
volume, last note and instrument; a new note flashes its bar). AY music has them too (its patterns as Vortex
Tracker shows them: per row the envelope period and the noise, per channel the note,
sample, envelope, ornament, volume and effect; the channels named A, B, C with the note
and volume of their registers), and two more, from the chips' registers of every frame:
the **piano** (8 octaves, each channel's note lit in a color of its own,
brighter the louder; an envelope's "buzzer" at the note of its cycle) and the
**registers** (R0..RD, the ones just changed bright; per channel the note, tone period,
volume, mixer, a new note flashing the bar; the noise and the envelope; TurboSound a block a chip). Each kind of music
keeps its own choice of mode. The engine gives their data through `audio.tracker()`;
`TextPlayer.visualizers` marks such modes with the kinds of music they are for:
`only: ["tracker", "ay"]`, `only: ["ay"]`.

While the engine plays, the `Decoder:` field reads `audiocore`; with `<audio>` it names the
browser.

Media keys (play/pause, next, previous) and the system's "now playing" go through the
Media Session API in both modes. Web Audio alone has no media session, so with the engine
the player loops `engine.silence` beside it; serve it from the page's own site (sitegen
writes a 6-second silent WAV as `player/silence.<hash>.wav`).

The engine is used only when the links are on the page's own site and end in `.mp3` (or
`.mod`, `.xm`, `.s3m`, `.it`), and
the browser has AudioWorklet and WebAssembly; if it fails to load, the player falls back
to `<audio>` and goes on with the same track. Serve both files with a name that changes
with their contents (sitegen: `player/audiocore.<hash>.wasm`) and a long cache; the
Content-Security-Policy needs `script-src 'self' 'wasm-unsafe-eval'` and `connect-src 'self'`.
The music itself the engine fetches with `cache: "no-store"`: never into the browser's cache
(it would only swell it; the bytes are kept in memory while needed), whatever the server
says; a SoundFont is cached as usual.

## Controls

- Keys in two layouts (options › **Keys**, option `keys`): **mpv**, the default — Space, `P` and `S` pause and play,
  `<` `>` the previous / next track, `←` `→` seek 5 seconds (`Shift` — 1), `↑` `↓` a minute, `9` `0` (and `-` `+`) the volume,
  `M` the sound off and on, `Q` closes the player, `K` the plugin; **classic** — Space the next track, `P` the previous,
  `<` `>` or `←` `→` seek 10 seconds, `↑` `↓` a minute, `S` pause, `+` `-` the volume, `M` the plugin. In both: `A` — show / hide the spectrum analyzer (the window
  resizes to fit, the choice is kept in a cookie), `V` / `Shift+V` — next / previous analyzer mode (see below), `T` / `Shift+T` — next / previous analyzer
  theme (kept in a cookie too; shows a hidden analyzer), `H` — a detailed help in place of
  the key line (every key and the mouse, in the page's language), `Ctrl+A` (or a click on
the window's title) — about the player: its version, the engine and its version, the
libraries, the license, with a visualizer plugin on the page a line on it (milkviz, its
version once loaded, where the textures' authors are listed), `I` — debug, in the help's
place: a row for each module the player uses (textplayer, audiocore, the analyzer, milkviz,
quasar-sink) with its thread's CPU, its time a frame or a block and its memory, now (the last
second) and at most (since the page opened; `R` resets), then the sound (dropouts, output
latency), the reserve, the network, frames a second, the device's traffic, the page's long
tasks (some readings only in Chromium), `D` — detach the
player into a small window over all others (Chrome, Edge 116+: Document Picture-in-Picture;
also `[↗]` on the right of the top border, shown only where the browser can; `D`, `[↙]` or
closing that window brings it back; the window is always the player's size: it opens so,
follows the player, and is put back at the next key or click after a resize by hand), `F` — full
screen and back (where the browser can put an element full screen: not on an iPhone; on a
touch screen the `[↗]` in the top border is this button, as a phone can't detach; leaving it
keeps the player open), `Shift+H` — in the same
place, what the analyzer's current mode shows (its own text for each mode; it follows a
change of mode), `O` — the options in its
  place: the window (Grey or a dark neon look: Synthwave, Cyberpunk, Acid, Sunset, Midnight, Black edge), **Output** — a page of its own (the device, quasar-sink's ways, casting; see below), gapless playback, the cover, the analyzer, its mode, theme and frame rate, the plugin and its panel (`M`, see below), the MIDI SoundFont, **ZX Spectrum** — a page of its own (the AY machine, chip and stereo; see the engine above), full screen on open (touch screens only) (`↑↓` pick, `←→` / Space
  change, `Enter` or a click lists a row's choices in a frame under it (`↑↓` and the mouse
  move, `Enter` or a click picks, `Esc` or a click elsewhere closes the list), on a page's
  row: open it; each choice is kept in a cookie; a page goes back to the
  main options by its first row `◄ Options`, `Esc` or Backspace), `Esc` or
  Backspace — fold the player into the bar (with the help open: close the help). Keys are matched by `e.code`, so they
  work in any keyboard layout. Back to the browser (from another app or tab), the focus is
  on the player again, not on the page under it.
- Mouse: click or drag on the progress and volume bars; a click outside the window folds it, as does `[▼]` on the right of the top border (with `mini`); `[×]` next to it closes the player and stops the music (0.47.0); `[⚙]` on the left opens the options (as `O`, lit while they are open), `[☆]` beside it is the option `star`.
- **What plays elsewhere**: what another player (a guest's phone, another tab) plays on a quasar-sink the page knows stands in this
  one as if it were played here — the bar, the window, the cover (`art`), the star, the keys — unless this page plays, or has
  started its own later. The orders go to the device, nothing is taken over; `[×]` stops it there. No analyzer: its sound is not
  here. An older player there is only paused, let go on and stopped. quasar-sink 0.22.0, the extension 0.8.0 or none.
- **The bar** (option `mini`): the folded player at the bottom of the browser's window, the
  music going on and the page in use; it stays in place while the page scrolls under it.
  As wide as `--tp-mini-width` (a site sets its column of text) in `--tp-mini-font-size`,
  in the window's look. Three lines: the track (title — artist) in the top frame with `[▲]`
  (the window again) and `[×]` (close: the music stops), then `◄◄ ▌▌ ►►` (drawn shapes, the same in every font), the progress and
  the volume (click or drag). Narrower than 60 columns (a phone) the buttons get a line of
  their own, each wider and taller under a finger than its glyphs. Only glyphs, no key names;
  every button and slider is named for a screen reader. `Esc` does nothing there; the layout's keys of pause and of the
  next / previous track work (not while typing in a field), the other keys are the page's; the next track plays in the bar, a click on a track opens the window. While
  it is shown `<html>` has `data-tp-mini` and `--tp-mini-h` (its height): the page's
  `<body>` gets as much room below its end (`padding-bottom`, `scroll-padding-bottom`). It is
  built once for its width, then only what changed is written: the time once a second. The
  plugin as the page's background goes on behind the page while the player is folded.
- **When the site says no** (the engine; a site that checks who may have a file, as this
  one's application does): 401 (the session ended) — a message, the download keeps trying,
  and signing in again (here or in another tab) lets the track go on by itself; 429 (a
  limit) — paused, a message; 403, 404, 410 — the player asks for the list's page again:
  gone for the visitor too (their section closed) — the player closes, says so and goes to
  `home`; else the file is gone — a message and the next track. Three tracks in a row
  refused without one played — it stops with a message; it never goes round the list. A
  track ahead (gapless) is only dropped, asked again when its turn comes. Before, every
  failure was retried for ever.
- Touch screens (phones, tablets): taps are clicks; the window's font is fitted to the
  screen, and the first track opens it full screen, sideways (Android; an iPhone has no
  full screen for a page, the window fills the screen instead), off in the options.
  The key hints in the bottom line are buttons that do what their keys do (in `←→↑↓` and
  `+-` each sign is a button of its own); a click on the title of the help or the options
  closes them, a click on an option changes it; Shift+click on `H` is `Shift+H`. A click
  on the analyzer does nothing (its modes and themes: `V`, `T`, the options).

## Visualizer plugins

With `plugins`, `M` (`K` with mpv's keys) shows a plugin's panel in the analyzer's place: MilkDrop presets
([milkviz](../../milkviz/README.md)). The analyzer and the cover are not drawn while it is
shown, nor the key line (`H` and `O` open in the panel's place). The panel has no title
line: it sits in the playback section, as the analyzer does, and the plugin's name shows at
the right of the bottom frame for two seconds after `M` or picking it. The panel reaches the
window's frame; its canvas is sized in whole screen pixels and
the plugin draws exactly those (any shape, nothing stretched by the browser). The player
only picks the plugin (options: «Plugin», «Plugin panel»), shows or hides it and gives it
the sound of each frame (the channels' analysers, as the VU meter); the plugin keeps its
own settings (profiles MilkDrop and projectM, preset time, mesh, resolution, …) in
`localStorage` and draws its own menu into its picture. A click on the picture gives it the
keys: `M` its menu, `N` / `B` the next / previous preset, `L` lock the preset; other keys
stay the player's. Its script and engine load when it is first shown; one that fails says
so in the panel. It needs Web Audio, as the analyzer (same-origin files).

`Shift+M` (or the options' «Plugin view») moves it: in the analyzer's place (the panel, as
above), the page's background, full screen, in turn. The background: the picture behind the
page over the whole viewport, dimmed (`--tp-plug-back-dim`) and everything the page draws
outlined in black (`--tp-plug-back-outline`: a `drop-shadow` filter on the body's children,
the player's own elements left out) so the page reads over it, the
window's backdrop clear; the analyzer and the cover in the window are hidden while the plugin
is the background or full screen, `A` and the options turn them on there (their own cookies,
`pluginSpectrumCookie`, `pluginCoverCookie`); it takes no clicks or keys
(its menu closes). Full screen: the picture alone, with the keys and the menu its own (the mouse pointer
hides after 2 s still);
leaving full screen (`Esc`) goes back to where it was. The panel or the background is kept
in a cookie; full screen is not (a browser enters it on a key or a click only). Detached
(`D`), the panel only. Closing the player or hiding the plugin takes it off the page.

## Output and casting

**Output** (in the options, `O`, a page of its own: the row **Device**): the sound goes to the system's default output, or to one
the visitor picks — a USB DAC, headphones, HDMI (`setSinkId`: Chrome, Edge, Firefox; kept
in the `outputCookie` cookie). A browser names its outputs only to a page allowed to: in
Firefox, Enter on the option opens the browser's own dialog to pick one; in Chrome and Edge
it asks once for the microphone, which the player closes at once (it records nothing), and
the outputs are listed from then on. With the engine, another output makes the audio
context again on that device, so that its rate is the device's (the track goes on where it
was). The sound still goes through the system's mixer: not exclusive, not bit for bit (a
page can't do that: it takes a native player).

**Bit for bit: quasar-sink.** With the engine and the browser extension of
[quasar-sink](https://github.com/extoor/audiocore/tree/main/sink) (a program that plays on a
DAC exclusively, bit for bit: a Raspberry Pi in the home network, say), the output also lists
the devices the extension knows, by the names given there (`‹ Pi ›`), kept in the same cookie
(`qs:<id>`). Without the extension (player 0.49.0; since 0.51.0 with quasar-sink 0.16.0), quasar-sink on this very computer still can be the output: the Output page's row **quasar-sink here** › *connect* opens `ws://127.0.0.1:7700` from the page itself (no mixed content; Chrome asks the visitor once whether the site may reach apps on this device — the page never knocks by itself unless the browser already lets it, or every visitor would be asked) and asks for this site's own key (`token`); quasar-sink gives it only to a site the visitor allowed on quasar-sink's own page — not yet, and the player goes there (`http://127.0.0.1:7700/allow/<this page>`; first the cancelable event `quasar-sink-connect` on `window`, its `detail` the address: the page around may take the way, keeping what plays) and the visitor comes back allowed. The key is kept in the site's `localStorage` (`quasar-sink`; a key the page around took is picked up on `quasar-sink-paired`); the device is then `qs:here` and the page carries the worklet's protocol over the WebSocket itself, as the extension's link does. *connected* › forgets it; a key the device no longer takes (the site removed on quasar-sink's page) is forgotten with a word and the event `quasar-sink-ask`. The site's CSP has to allow `connect-src ws://127.0.0.1:7700`. Devices in the network (quasar-sink 0.14.0 here and there, player 0.50.0) are found on quasar-sink's page (since 0.51.0; before — **Devices in the network** › *find* here); each comes into the device list by its name (`qs:lan:<id>`), and the page plays there through quasar-sink here, which carries the connection on (`to` in `hello` and `outputs`). A program that lists its outputs (quasar-sink 0.6.0, extension 0.4.0) adds each of them under its own name (`‹ Mac: USB HIFI Audio ›`, cookie `qs:<id>/<output>`), asked each time the Output page opens without taking the device from whoever plays there; `‹ Mac: auto ›` is the device's own choice (a USB DAC, else the system's output). While a device on this very computer lists them, the browser's own outputs are left out (`system default` stays). A file the device doesn't play goes, in the browser, to the browser's output of the same name, when the browser names its outputs. Below the device, `DSD` (quasar-sink 0.7.0) says how DSD goes out on the output picked, among the modes it can do (with its outputs): `‹ auto ›` (the device's own choice: native, else DoP, else PCM), `‹ native ›`, `‹ DoP ›` (a DAC that does not decode DoP plays it as loud noise: pick it only for one known to), `‹ off (→ PCM) ›`; a rate the output takes neither way becomes PCM there (`Out: Mac DSD256→PCM 88.2 kHz`, not bit-perfect). `DSD → PCM` (quasar-sink 0.8.0): the rate it is made PCM at there — `‹ auto ›` (the device's own, 88.2 kHz unless set), 88.2 … 1411.2 kHz among those the output takes, or `‹ max ›`; the same sound at that rate, so the DAC's filters need not raise it. `DSD filter`, `DSD phase`, `DSD band` (quasar-sink 0.11.0, player 0.47.0): the filter there, three choices each on its own, `‹ auto ›` the device's own (`--dsd-filter`; sharp, linear, normal unless set) — the top of the band `‹ sharp ›` (flat to 40 kHz, nothing from 48.2) or `‹ soft roll-off ›` (flat to 22.05 kHz, ringing three times shorter); the phase `‹ linear ›` or `‹ minimum ›` (no ringing before a sound); the band `‹ normal ›` or `‹ wide ›` (at 176.4 kHz and up, from DSD128: DSD256 and faster flat to 80 kHz, DSD128 to 50). The codec line adds what differs from sharp, linear, normal (`wide soft min-phase`) when it fits. While DSD plays there, each `‹ auto ›` says what is at work (player 0.48.0): `‹ auto › (DoP)`, `‹ auto › (352.8 kHz)`, `‹ auto › (sharp)`, or `(not in use)` when the DSD is not made PCM. All kept by output in the cookie `tp_sink_dsd` (`<mode>@<rate>@<filter>`, the filter as words with `-` between: `soft-minimum`). `Resampler` (player 0.56.0; audiocore 0.21.0, quasar-sink 0.18.0), for every output: the quality a track at another rate than the output's is converted at — `‹ best ›` (the default: 170 dB, flat to 95% of the lower Nyquist frequency), `‹ high ›` (120 dB, 90%; a third of the CPU), `‹ fast ›` (90 dB, 80%), and on a quasar-sink device `‹ off ›`: only the rates it takes, bit for bit (another plays nowhere, with a message). In the browser the engine converts to the context's rate (`rs_quality`, for the tracks from then on); a device converts a rate its output does not take to one it does, and that is not bit-perfect: the row says what goes on (`‹ best › (48→44.1 kHz)`, 0.59.1 or `(bit-perfect)`), the codec line `Out: →44.1 kHz` (the arrow says it; player 0.59.0) (from the device's `out`: `from`, `resample`). Cookie `tp_resample` (`best`, `high`, `fast`, `never`). The page talks to the program by the worklet's protocol; a program that can
(quasar-sink 0.4.0) downloads the files itself, each range the page asks for, from the
site's link of the file — signed by the site for a closed section's file (the `signer`
option; the link dies with the visitor's session) — so a track goes from the site to the
device once; the page still fetches a track's first request, its picture and the small
parts it reads (the tags and the cover are shown as before), and a local file, an older
program or a link refused and it hands the program the bytes itself. The program decodes
them with the same engine natively and plays each track at its own rate, PCM as it is, DSD natively or as DoP,
no volume of its own (the DAC's). MP3, FLAC, WAV, DSD, Ogg and AAC go there; the other files
(modules, AY music, VGM, MIDI) play here, in the browser, and the next one goes back; gapless
playback stays within each side. The extension opens the connection itself (a page on HTTPS
may not reach into the local network) and gives the page only the names of the devices, not
their addresses or tokens. A device that doesn't answer or refuses the token: a message, and
the track goes on here from where it was (picking the device again retries). A connection that
breaks (the computer slept) while the track plays on this computer is first taken up again
there; on a pause nothing is said, playing connects again. A closed player holds no connection.
The DAC taken by
another player: the device's own words (`ЦАП занят: mpd`) and a pause. The codec line says
what the DAC got: `Out: Pi 96 kHz bit-perfect` (FLAC, WAV: the file's samples), `Out: Pi
44.1 kHz direct` (decoded: MP3, Ogg, AAC), `Out: Pi DSD64 DoP`, `Out: Pi DSD256 native`.
The analyzer and the plugin show the device's sound: a program that can (quasar-sink 0.4.0,
its hello says `vis`) sends back what the DAC got, at most 48 kHz (DSD through the engine's
filters), while they are shown, and the page plays it silently into its analysers at the
moment it is heard (by the program's position reports; the DAC's buffer ahead); an older
program — the sound decoded here (below). Two options of the Output page, while a device is the output, choose the way:
**Files to the device** — `‹ it downloads ›` (as above) or `‹ via the browser ›` (the page
fetches everything and sends it the bytes; cookie `tp_sink_fetch`), and **Analyzer sound** —
`‹ as the files ›` (0.43.0, the default: from the device while it downloads the track, in the browser
while the page sends its bytes — via the browser, and always for a LOCAL file; the row says which, in brackets), `‹ from the device ›` (as
above) or `‹ in the browser ›` (cookie `tp_sink_vis_from`, `device` / `local`): a second,
silent worklet on the page decodes the very bytes it sends the device and plays into the
analyzer and the plugin, held to where the device is heard (it waits when ahead and drops
frames when behind — within ~20 ms); it needs the bytes to pass the page, so with `‹ it
downloads ›` it shows nothing (the option says so: `(empty: files go direct)`). Both change
at once, also for the track playing.

The codec line says whether the rate is converted: `Out: 44.1→48 kHz` — the track's rate to
the device's, once, by the engine; `Out: 48 kHz direct` — the same rate, not converted. Beside
a long codec the shorter forms: `Out: →48 kHz` and `Out: direct` (the track's own rate is
in the codec).

**Play on** (the options): the browser's own picker of Chromecast and AirPlay devices
(Remote Playback API: Chrome on Android, Safari; where the browser can't, the option says
so). The device fetches the file itself by its address, so it plays only what it can (MP3,
FLAC, WAV, Ogg, AAC: not modules, AY music, DSD, VGM or MIDI) and only files open to all (a
device can't sign in). While casting the window shows `Out: cast` and no analyzer (the
sound is not here); the next file the device can't play plays here again. Letting the
device go (the browser's cast menu) brings the sound back here, where the device was.

**Seeking requires the server to support Range requests (status 206).** Without them the
browser cannot jump to a position in the file.

## Styling

Colors and font are set with CSS variables on `:root` or `.tp-overlay`. They are the
colors of the grey window; the dark neon looks (`look`, the option "Window") have their own,
set on `.tp-overlay.tp-dark` and `.tp-overlay.tp-look-<id>`: a tint over a translucent dark
window (`backdrop-filter: blur`), the frame and the title bar in the look's edge colour (opaque,
mixed into the dark), a glow around the window (`--tp-glow`), light blue labels, yellow
values.

| variable          | default      | |
|-------------------|--------------|-|
| `--tp-bg`         | `#aaa`       | window background |
| `--tp-label`      | `#00a`       | labels and bars |
| `--tp-value`      | `#ff5`       | values |
| `--tp-frame`      | `#fff`       | frames |
| `--tp-title-bg`, `--tp-title` | `#fff`, `#555` | title |
| `--tp-help`       | `#000`       | key help |
| `--tp-blur`       | `6px`        | how much a dark window blurs the page behind it |
| `--tp-backdrop`   | `rgb(0 0 0 / .55)` | page dimming |
| `--tp-screen`     | `#000`              | around the window full screen and on a touch screen |
| `--tp-font`       | `"DejaVu Sans Mono", Menlo, Consolas, "Liberation Mono", monospace` | font |
| `--tp-font-size`  | `min(16px, calc((100vw - 2rem) / 44))` | font size: the window fits a phone screen |
| `--tp-z`          | `1000`       | z-index |
| `--tp-mini-width` | `min(50rem, calc(100vw - 2rem))` | the bar's width (the page's column of text) |
| `--tp-mini-font-size` | `15px`   | the bar's font size |
| `--tp-mini-line`  | `normal`     | the bar's line height |
| `--tp-plug-back-dim` | `.6`      | the plugin as the page's background: its opacity over black |
| `--tp-plug-back-outline` | `#000` | the plugin as the page's background: the outline around everything the page draws |
| `--tp-plug-back-z` | `-1`        | its z-index (behind the page's content; a page whose content has an opaque background of its own needs another) |
| `--tp-spec-low`, `--tp-spec-mid`, `--tp-spec-high` | `#1a1`, `#cc0`, `#d22` | analyzer segments in the Classic theme: bottom, middle, top |
| `--tp-mark-font` | `"JetBrains Mono Box", "JetBrains Mono", "DejaVu Sans Mono", monospace` | font of the play/pause mark (▶, ▌▐) and of every other triangle of the window (◄ ► ▲ ▼, drawn as an equilateral ◀ ▶ ▲ ▼): one the page loads, so that the mark is the same in every system (JetBrains Mono's box drawing and shapes; the site loads them as "JetBrains Mono Box"); the waiting snake takes `--tp-braille-font` |
| `--tp-braille-font` | `"Noto Sans Symbols 2", "DejaVu Sans Mono", "DejaVu Sans", sans-serif` | font of the Scope's Braille dots: one that draws the raised dots only (macOS's own Braille font draws the others as rings); load Noto Sans Symbols 2 from Google Fonts for it |

How the analyzer works: as many bands as fit the window edge to edge (23 at the default width),
spaced evenly on a log scale from 50 Hz to 16 kHz; a band
shows its average power (not its loudest bin), with a tilt of +4.5 dB per octave around 1 kHz,
because music loses energy towards the highs and without the tilt the right half stays low.
Bars rise at once and fall at a fixed rate in seconds (the same on 60 and 120 Hz screens);
a peak segment hangs above each bar for 0.8 s, then sinks slowly. The scale (-80..-36 dB after
the tilt) was measured on the podcasts of this site: a typical level fills about half a bar,
loud moments reach the yellow and red segments.

What it costs is the browser's, per frame: the styles, layout and painting of its lines. So it
draws 30 frames a second by default (the options: 20, 30, 60 or each of the screen's), its
box has its size set and contained (what its lines change is laid out and painted there, not
in the whole window), a line the same as on the last frame is not written, and the window
itself is drawn again only when its text changes (the clock reports a dozen times a second,
the text changes about once). The tab playing an MP3 in headless Chromium: 53.5% of a core with
the spectrum and 84.4% with Scope in 0.31.0 (60 frames), now 19.5% and 20.8% at 30 frames,
21.4% and 18.7% at 60. Closed, the player costs nothing: its audio contexts sleep till
something plays again.

The analyzer runs only when every link is on the same site as the page: an element routed
through Web Audio plays audio from another origin (without CORS) as silence. Otherwise the
player works as before, without the bars.

The font must be monospaced and include box-drawing (`╔═║`) and block (`█░`) characters,
otherwise the frames fall apart.

## Versions

[Semantic Versioning](https://semver.org/): MAJOR for incompatible changes to options, the
API or the CSS variables, MINOR for features, PATCH for fixes. The version is `VERSION` at
the top of `textplayer.js`, its only copy: the default title and `TextPlayer.version` show it. Every change to the file raises it and gets an entry in
[CHANGELOG.md](CHANGELOG.md); CI fails a pull request that changes the file without a new
version, or whose changelog doesn't start with it.

## License

MIT, see [LICENSE](../../LICENSE).
