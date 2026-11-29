# Changelog

All notable changes to textplayer. Versions follow [Semantic Versioning](https://semver.org/):
MAJOR for incompatible changes to options, the API or the CSS variables, MINOR for new
features, PATCH for fixes. The version lives in one place, `VERSION` in `textplayer.js`;
CI checks that every change to the file bumps it and that this file has an entry for it.

## 0.6.0

- Tracker modules (MOD, XM, S3M, IT) with the WebAssembly engine (audiocore 0.2.0): the
  file is downloaded whole in one request (and kept: playing it again downloads nothing),
  the worklet renders it at the context's rate; a seek stays within the module, without
  a new download. Gapless as with MP3: the next track is fetched ahead. Without the
  engine there is no fallback for modules (`<audio>` can't play them).
- The worklet: streams have a `kind` (`"mod"`), new messages `seek`, `seeked`, `error`.

## 0.5.0

- Five analyzer modes, `V` / `Shift+V` (and a row in the `O` options), kept in the
  `tp_visualizer` cookie (options `visualizer`, `visualizerCookie`; `TextPlayer.visualizers`):
  - Spectrum, as before;
  - Bars: the same bands as solid bars in one smooth gradient of the theme, their tops
    exact to the pixel;
  - Scope: an oscilloscope, one thin line of the wave in Braille dots (136 × 32) in the
    theme's darker colors, triggered on a rising zero crossing, auto-gain;
  - VU: left and right levels (RMS, a quick rise and a slower fall) with peak hold and a
    dB scale, in the middle of the box; the bars are boxes in the middle of their lines
    (level with the L/R labels and the dB figures), filled with the theme as a gradient;
  - Stars: a starfield driven by the music, faster when louder.
- All modes take the color theme and are as high as the spectrum, so switching does not
  move the window; a full-line mode's line height fills the same height. Frame-only gap
  lines above and below (padding left gaps in the frame), sized so the space above and
  below the drawing looks the same.
- `spectrumRows` is 18 by default (was 16): a taller analyzer. Braille cells are one column wide
  whatever font they come from, and drawn in their own font (`--tp-braille-font`, default
  "Noto Sans Symbols 2", then DejaVu): macOS's own Braille font also draws the unraised
  dots, as rings, which turned the scope's thin line into a band.
- The channels are analysed apart (a splitter and two analysers) for the VU meter.
- The `A` key and the options say "analyzer" instead of "spectrum analyzer".

## 0.4.0

- A WebAssembly engine for MP3 (option `engine: { wasm, worklet }`): the page downloads
  the file in range requests of 512 KB, only as needed to stay about two minutes ahead
  (no connection held open for minutes; a failed request is retried with a growing
  delay), and an AudioWorklet (`worklet.js`) decodes it with audiocore (Rust,
  minimp3-exact). It stands in for the `<audio>` element; without
  the option, in a browser without AudioWorklet or WebAssembly, or if the engine fails
  to load, the player uses the element as before.
- Gapless playback with the engine (option `gapless`, on by default): the encoder delay
  and padding are cut off, and the next track is downloaded ahead and starts on the very
  next sample. Off, the next track starts when the current one has ended.
- Seeking with the engine is a new range request; the end of the track stays exact.
- `Decoder:` shows `audiocore` while the engine plays, the browser's name with `<audio>`.
- Media keys and the system's "now playing" (Media Session): play/pause, next and
  previous track, seeking; title, artist, podcast and an image (option `artwork`). With
  the engine a silent file (`engine.silence`) loops beside it: Web Audio alone has no
  media session, so the media keys did nothing. With `<audio>` the next/previous keys
  now work too.
- `O` opens the options in place of the key line, like the `H` help: gapless playback,
  the analyzer (shown / hidden) and its theme. `↑↓` pick, `←→`, Space or Enter change, `O`
  or `Esc` close. Every choice is kept in a cookie: the new `tp_gapless` (option
  `gaplessCookie`; it wins over the page's `gapless`), and the analyzer's two. In English,
  Russian or Ukrainian, after `lang`. The key line ends with `O:opts | H:help` instead of `H:help | Esc:exit`
  (the help still lists Esc).
- The titles of the help and the options sit in the middle of the separator above them,
  next to a theme's name on the right; the panels start right with their rows.

## 0.3.0

- `H` opens a detailed help instead of the key line: every key and what it does, and the
  mouse. In English, Russian or Ukrainian, after `<html lang>` or the
  new `lang` option. `H` or `Esc` closes it; with the help open, `Esc` and Backspace close
  the help, not the player.
- The key line shows `H:help` instead of `A:spec`.
- One `VERSION` constant: the default title (`Browser Player v0.3.0`) and
  `TextPlayer.version` show it.

## 0.2.0

- Color themes of the spectrum analyzer: Classic, Fire, Ice, Rainbow, Matrix, Amber,
  Synthwave. `T` / `Shift+T` switch them, the choice is kept in the `tp_spectrum_theme`
  cookie; for a second the separator under the analyzer names the new theme. Options `spectrumTheme`,
  `spectrumThemeCookie`; `TextPlayer.themes`.
- The info line of the stream is labelled `Codec:` instead of `Type:`.

## 0.1.0

- First version: a DOS-style window for plain links to audio files, keyboard and mouse
  control, buffer and volume bars, the spectrum analyzer (`A`, `tp_spectrum` cookie).
