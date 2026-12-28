# Changelog

All notable changes to textplayer. Versions follow [Semantic Versioning](https://semver.org/):
MAJOR for incompatible changes to options, the API or the CSS variables, MINOR for new
features, PATCH for fixes. The version lives in one place, `VERSION` in `textplayer.js`;
CI checks that every change to the file bumps it and that this file has an entry for it.

## 0.65.0

- What another player plays on a quasar-sink the page knows (a guest's phone, another tab) stands in the player as if it were
  played here: the same bar and window, its cover, its star, the same keys and buttons; the orders go to the device and nothing is
  taken over (quasar-sink 0.22.0, its extension 0.8.0). Of that and the page's own track, the one started last is shown; what
  plays here goes before. `[×]` stops it there. The analyzer stands still: its sound is not here.
- What plays here on a quasar-sink is seen by its other players, and does what they ask. Stopped by one of them, it says so;
  another's music in its place just shows.
- The option `art`: the picture of such a track, by its number.

## 0.64.0

- `offer`: the player folded into the bar, paused on a track to go on with where it was left; nothing of it is fetched and no
  sound asked for before ▶. The list may be another page's.
- The option `closed`: told when the visitor closes the player.

## 0.63.0

- The options, the track's star and a live station's signal are on the left of the window's top border, in this order; on the
  right are the detach, fold and close buttons.

## 0.62.0

- The option `listened`: the page is told how a track is listened to — where it is, whether it came to its end, the list it plays
  from — after half a minute of it, then every minute, on a pause and on leaving.
- `resume` finds the track in the list of the page shown too, while another list plays.

## 0.61.0

- The option `star`: the page's favourites. A button `[☆]` (`[★]` lit once marked) in the window's top border and in the bar's,
  the key `*` in the window, a row in the help; none for a track that cannot be one, nor without the option.

## 0.60.3

- `adopt` with links it has had before (a list filtered or put in another order on the same page): a click on one
  opened its track as many times as the list had come.

## 0.60.2

- quasar-sink taken by another player: this one stopped without a word; it says so now, and
  how to take the device back. (With quasar-sink 0.20.0 the device changes hands only when
  the other one plays: a page opened or a track on a pause no longer stops the music.)

## 0.60.1

- quasar-sink 0.19.0: another page that starts to play there quiets this one (it took the
  device back, once, and then played on in the browser: two sounds at a time); a DAC that
  does not answer is said, and the sound goes on where the device says; the Output page
  names the output it plays on as soon as that changes (a DAC plugged in or out).

## 0.60.0

- A live station's text and picture (DAB+: its dynamic label and slideshow, radiod 0.5.0): what
  is on the air in the window — `On air:`, on two lines when it is long — and after the
  station's name in the bar, its picture as the cover, changing with it; both in the system's
  "now playing" too (the piece and its artist where the station names them, else the whole
  text). They come with the signal (`lib/live/<SId>.json`): every 3 s while the player is
  seen, every 15 s while only the system shows it.

## 0.59.2

- A closed player stays closed (a Mac's sleep, the owner's report): closed, it kept its
  connection to quasar-sink; the sleep broke it, and the player opened by itself with "is not
  answering". The connection now ends with the player ([×], a page left), one being made too;
  another output or a device that comes or goes no longer opens a closed player either.
- A connection broken on a pause says nothing: the track waits where it was and is connected
  again when it is played. Broken while it plays on this computer — taken up once more first
  (after a sleep the service is there again); only then the message and the sound here.

## 0.59.1

- No sync: the signal bars all dim, and "no signal" in the codec line instead of after them
  (the owner's wish: no sync — no sound and no codec); the details stay on hover and in
  Options › Output.
- The Output page's resampling row says only the rates, `(48→44.1 kHz)`: resampled is not
  bit-perfect anyway (the owner's wish); `(bit-perfect)` when it is not resampled stays.
- On a pause all bars go dim (the last answer is not fresh, nothing is asked), lit again when
  it plays.

## 0.59.0

- A live station's signal, as the site's relay (radiod 0.4.0) receives it: bars `[▂▃▄▆█]` in
  the window's top border left of its buttons and after `LIVE` in the bar — the lower blocks of
  the marks' font, each in its cell narrowed to leave a small gap, as tall as the brackets (the
  `bar` kind of `inkFit`); the lit ones in one colour by the level, warm and muted (red to
  olive; `--tp-sig-1` … `--tp-sig-5`), the others dim (`--tp-sig-dim`, `--tp-sig-dim-dark`);
  no sync — no bar lit and "no signal" in the window. The level, the SNR and the errors of the
  last 10 s on hover and in Options › Output ("Reception"). Asked every 3 s
  (`lib/live/<SId>.json` beside the stream, the same access) only while the station plays and
  the window or the bar is seen. A title that leaves the buttons no room is moved left.
- A broken live stream is asked again after 0.25, 0.5, 1 s, then every 2 s (was up to 15 s).
- The codec line says a resampled rate by its arrow alone: `Out: Mac 48→44.1 kHz`, no "not
  bit-perfect" (the Output page still says it).

## 0.58.2

- A quasar-sink device's short name changed on that device (its page, its settings, a device
  in the network) shows by itself: while the Output page is seen (the window open, the tab
  visible), the devices' outputs are asked again every 15 s (`sinkOutsKeep`), and the alias
  that `outputs` says now (quasar-sink 0.18.4) replaces the kept one; nothing is asked once
  the page is left, the window closed or the tab hidden.
- A live station on a quasar-sink device: the analyzer's sound "as the files" is decoded here,
  not asked of the device — the station's bytes go through the page anyway, and the device's
  sound back was ~1.2 Mbit/s (18.8 MB in two minutes, the check on the Mac, 21.12.2026) for
  a 64 kbit/s station; its bytes now reach the analyzers' worklet here (before, none: "in the
  browser" stayed empty for a station).

## 0.58.1

- The analyzer's line height is a whole number of the screen's pixels too (`--tp-spec-line`,
  set by `snapCell`; `SPEC_LINE` em before it): at 0.42em a line was 6.97 pixels at 100%
  and 8.4 at 125%, and the gaps between the segments of a column came out by turns a pixel
  wider and narrower (at 125% steps of 9 and 8 pixels). Now one step and one segment height
  in every column at 100%, 125%, 150% and 200%; the other modes fill the same height.

## 0.58.0

- A quasar-sink device goes by its short name (`--alias`, or set on its own page:
  quasar-sink 0.18.3): "Pi" instead of `gentooplayer` in the Output page and the codec
  line. It comes with the device's key, in the list of the devices in the network and on
  every connection (`hello`), and is kept in `localStorage` (`quasar-sink-names`) for the
  next page; a device without one keeps its name.
- Key layouts, chosen in the options (O › Keys, cookie `tp_keys`, option `keys`): "mpv",
  now the default — Space, P and S pause and play, `<` `>` the previous / next track,
  ← → 5 seconds (Shift: 1 second), ↑ ↓ a minute, 9 0 the volume (+ − too), M the sound
  off and on, Q closes the player, K (Shift+K) the plugin —, and "classic", the keys as
  they were (Space the next track, P the previous, S pause, ← → and `<` `>` 10 seconds,
  M the plugin). One table (`KEYMAPS`) gives the keys, the help, the key line at the
  bottom and the keys of the bar; the options keep Space for changing a row.
- The window's character cell is a whole number of the screen's pixels (`snapCell`: the
  font size a little up or down, down where it was fitted to the room, measured on the
  window's own font, again when the fonts arrive): at 16px a cell was 9.6 pixels, and the
  gaps between the analyzer's bars came out 28 and 29 pixels by turns. The browser's advance
  moves in steps (at 125%: 0.009 of a pixel), the rest goes by the letter spacing: all the
  same at 100%, 125%, 150% and 200%.

## 0.57.1

- The codec line of a track resampled on a quasar-sink device keeps `→44.1 kHz, not
  bit-perfect` at the shortest: with a long codec (a DAB+ station's) it showed only `not
  bit-perfect`; the codec is cut instead (its own rate is in it).

## 0.57.0

- A live stream has buffering of its own, `live` (`Buffering.LIVE`, the site's settings
  `live`): it waits for a second by default whatever every kind does. Every kind's `wait`
  may be off (clicking through a track: the site's own setting), and the air then played
  hand to mouth — on a quasar-sink device it ran dry several times a second. radiod 0.3.0
  gives a new listener the last seconds of the air, so it starts at once all the same.

## 0.56.0

- `Resampler` on the Output page, for every output: the quality a track at another rate
  than the output's is converted at — best (the default), high, fast — and, on a
  quasar-sink device, off (only the rates it takes, bit for bit; another stops with the
  device's message). Kept in the cookie `tp_resample`; the browser's engine is told with
  `{ t: "resample", mode }` (audiocore 0.21.0's `rs_quality`: an older engine keeps its
  own), the device with the same message (quasar-sink 0.18.0; an older one ignores it).
- A track the device resamples (its output does not take the rate: a Bluetooth speaker at
  44.1 kHz, a DAB+ station at 48) says so: `out`'s `from` and `resample` give the codec
  line `Out: <device> 48→44.1 kHz, not bit-perfect` (shorter forms keep "not
  bit-perfect" to the last), and the Resampler row `(48→44.1 kHz, not bit-perfect)`, or
  `(bit-perfect)` when it is not resampled; in the browser `(44.1→48 kHz)`.

## 0.55.0

- A live stream plays on a quasar-sink device again, when the device says it can (`live`
  in its hello, quasar-sink 0.17.0+): the radio's bytes go there through the page, as the
  air comes. A device that doesn't say so gets none: the station plays in the browser at
  once, with a word why.

## 0.54.1

- A live stream always plays in the browser, also with a quasar-sink device as the output:
  the device's releases have no LOAS, and it was sent there first — the first station
  started only after the device's connection gave up (6 s), with a "not answering" message,
  and the rest of the session stayed in the browser. The files after it go to the device as
  before.

## 0.54.0

- Live streams: a `.loas` link (AAC in LOAS, a DAB+ station the site relays) plays from one
  request without a range, its bytes to the engine as they come. No length (`LIVE` where the
  length is shown, in the window and the bar) and no seek; a pause closes the stream and
  playing again opens it where the air is then; one that breaks off is asked for again. Its
  bitrate is guessed at 64 kbit/s until decoding says it (else the worklet waited for 100 KB,
  12 s of the air), a full `Buf` bar is the seconds it waits for, and it is never fetched
  ahead for a gapless change.
- The codec line of a LOAS stream: the format, rate and channels from the mux config of its
  first frame (the AudioSpecificConfig parsing shared with MP4's).

## 0.53.1

- The title buttons' glyphs (`[⚙] [↗] [▼] [×]` of the window, `[▲] [×]` of the bar) line
  up on every system: they come from different fonts and fallbacks, and the fixed nudges
  of each fitted Linux's only (on a Mac they differed in size and height). Now each glyph,
  the brackets too, is measured as the system draws it (a canvas in the element's own
  font) and placed by a transform in em: its ink centred on the border's double line and
  in its cell, the glyphs between the brackets of one size, the triangles equilateral;
  measured again when a font arrives. The gear in the help text the same way.

## 0.53.0

- `[⚙]` in the top border, left of `[↗]`, `[▼]` and `[×]`: opens and closes the options
  (as `O`), lit while they are open. The gear comes from the symbols' font as a line
  drawing (text presentation: a Mac's own font has it as a colour emoji), let out over
  its cell's sides; the cells keep the window's column width. The help names it (`O`
  line); a `⚙` in the window's text is drawn the same way, centred in one cell.

## 0.52.1

- The analyzer's side frame (`║`) crawled down on the first open of a page: its column,
  stretched to the analyzer, was measured line by line and grew one line a drawing (once
  a second while a file loads). The window's line height is taken from its frame: the
  column is whole at once.

## 0.52.0

- Back from quasar-sink's page with a track playing there, the track waited for nothing:
  the player took it up before the site had its new key, connected without one and fell
  back to the browser ("not answering"). The site now takes the key first and the player
  picks it up (`quasar-sink-paired`) before the track goes on; a device here without a key
  is a refusal (as a key not taken), not "not answering".
- "connect" while Chrome asks the visitor whether the site may reach this computer: the
  socket fails meanwhile, so once the visitor allows it the key is asked again (within a
  minute) instead of "did not answer".
- A key the page around dropped (quasar-sink no longer takes it: `quasar-sink-ask`) is
  dropped here too.
- Chrome blocking the site from this computer (it may do so without asking, in Incognito
  too): "connect" says so and where to allow it (the icon left of the address), not "did
  not answer".
- The options: `Enter` or a click on a row of choices (the look, the output and its
  device's ways, the analyzer's mode, theme and frame rate, the plugin and its view, the
  SoundFont, the ZX Spectrum's machine, chip and stereo; on/off rows too) lists them all in
  a frame under the row, as the site's sign-in menu: `↑↓`, `Home`/`End`, `PgUp`/`PgDn`,
  the wheel and the mouse move, `Enter`, Space or a click pick, `Esc`, Backspace, `←→` or a
  click elsewhere close it. `←→` and Space still step through the choices; the key line
  says `Enter list`. The browser's outputs not named yet: "the browser's devices…" in the
  list asks for them.

## 0.51.0

- quasar-sink on this computer without the extension is connected by the site, not by the
  pairing window (quasar-sink 0.16.0): Options › Output › “quasar-sink here › connect” asks
  for this site's own key; not allowed yet — the player goes to quasar-sink's page
  (`http://127.0.0.1:7700/allow/<this page>`), where the visitor allows the site, and comes
  back (the page around may take the way first: the cancelable `quasar-sink-connect` event,
  its `detail` the address — the site keeps what plays). A key no longer taken (the site
  removed there) is forgotten and the page told so (`quasar-sink-ask`).
- “Devices in the network › find” is gone: the devices are found and forgotten on
  quasar-sink's page (its icon › “Sites and devices…”); the player still lists them.

## 0.50.2

- With quasar-sink the analysers' silent context is opened on no device
  (`sinkId: { type: "none" }`): on the system's output, often the very DAC
  quasar-sink holds exclusively, it broke off with "an error from the audio
  device" and the analysers stopped (Windows).

## 0.50.1

- Connecting to quasar-sink here without the extension tells the page
  (`quasar-sink-paired` on `window`): the site hides its hint about quasar-sink.

## 0.50.0

- Without the extension, devices in the network too (quasar-sink 0.14.0 on this computer
  and there): "Devices in the network" › find asks quasar-sink here to look for them and
  pair; they come into Device by their names, and play through quasar-sink here, which
  carries the connection on (a page may not open ws:// into the network).

## 0.49.0

- quasar-sink on this very computer without the extension (quasar-sink 0.13.0): the Output
  page's row "quasar-sink here" › connect opens ws://127.0.0.1:7700 from the page (Chrome
  asks once whether the site may reach apps on this device; never knocked by itself),
  takes the device's key while it pairs, keeps it in localStorage and plays there as
  through the extension (`qs:here`). Refused — a word why (pairing closed: the tray icon's
  "Pair a browser" or a restart opens it again); "connected" › forgets it.

## 0.48.4

- Every "auto" on the Output page says in brackets what it means, not only while DSD
  plays there: the device's "auto" — its output (the only one, when the device names
  none: a Mac without its DAC, its speakers held by quasar-sink, has no default output);
  DSD — what the output would take it as (native, else DoP, else PCM); DSD → PCM ("auto",
  "max") and the filter's three — what works while DSD plays, else "not in use".

## 0.48.3

- The analyzer's side frame is a column of ║ at the window's own line height, cut at the
  block's end, as every other line's frame runs: the one ║ stretched by a transform was
  antialiased grey (not the screen's subpixels) and left a pixel's gap at its top at 125%.

## 0.48.2

- The analyzer's side frame drew a ║ on each of its tight lines, each overlapping the next:
  at 125% their antialiased edges added up to a brighter frame with a coloured fringe, and
  a dashed one in the modes with fewer lines. Now one ║ each side, stretched over the
  analyzer's block, its strokes where every other line's are.
- A bar's filled part is exactly its line high: in fonts taller than their line (Windows)
  the bar at the bottom reached a pixel into the title's line above.

## 0.48.1

- At a zoom that isn't whole (Windows at 125%) a bar's filled part (time, Buf, Vol, and in
  the bar at the bottom) showed light seams between its █ cells and a step in its top edge:
  the run of █ now lies over a background of its colour, one rectangle. Seen at 100% too.
- The plugin behind the page: the page's black outline is one screen pixel each way
  (`--tp-dpx`), not one CSS pixel — at 125% that was a pixel on one side and two on the
  other.

## 0.48.0

- quasar-sink's Output page: while DSD plays on the device, each `‹ auto ›` of the DSD rows
  says what is at work there, from the device's `out`: the mode (`(DoP)`, `(native)`,
  `(PCM)`), the PCM rate (`(352.8 kHz)`) and each filter choice (`(sharp)`, `(linear)`,
  `(normal)`), or `(not in use)` when the DSD goes out as DSD.

## 0.47.0

- The window's top border has `[▼]` (fold into the bar, as `Esc`; with `mini`) and `[×]`
  (close the player and stop the music) on the right, as the bar's `[▲][×]`: the music
  could be closed only from the bar. All of them, `[↗]` and the bar's `[▲][×]` too, are
  drawn alike: three one-column cells, the brackets level with the border's double line,
  the glyph of one weight and size centred between them (within a quarter pixel; the
  bar's ▲ was larger and its × thinner than the rest), the triangles equilateral.
- quasar-sink (0.11.0): the DSD filter is three choices, three rows on the Output page —
  `DSD filter` (sharp, soft roll-off), `DSD phase` (linear, minimum), `DSD band` (normal,
  wide: at 176.4 kHz and up, from DSD128, flat to 80 kHz, DSD128 to 50), each `auto` (the
  device's own). `tp_sink_dsd` keeps them as words (`<mode>@<rate>@soft-minimum`), the
  device takes a choice not named as it is set there; 0.46.0's values read as they were.
  The codec line names what differs from sharp, linear, normal (`wide soft min-phase`).

## 0.46.0

- quasar-sink (0.11.0): the Output page has `DSD filter` under `DSD → PCM` — how DSD made
  PCM on the device rolls off at the top of the band: `auto` (the device's own, sharp unless
  set), `sharp` (flat to 40 kHz), `soft roll-off` (flat to 22.05 kHz, ringing three times
  shorter) or `minimum phase` (no ringing before a sound). Kept by output with the DSD mode
  and rate in `tp_sink_dsd` (`<mode>@<rate>@<filter>`), said to the device in `dsd`
  (`filter`); the codec line says `soft` or `min-phase` after `DSD64→PCM 88.2 kHz` when it
  fits.

## 0.45.0

- quasar-sink on this computer is the output by itself: with no output picked yet (no
  `tp_output` cookie), once the device the extension marks `local` answers (lists its
  outputs), the player plays there. That is not remembered, so the visitor's own pick
  wins, the browser's output too. A device that leaves the extension's list gives the
  output back to the browser; one that doesn't answer was never taken.

## 0.44.0

- quasar-sink: the device is asked for its sound back (the analyzer's) only while the
  analyzer or the plugin is drawn — the window open, the page seen; the mini player, a
  closed window or a hidden tab let it stop (new `look(on)` of the engine's audio). At
  DSD512 that sound costs a Raspberry Pi half a core.
- quasar-sink downloading itself: its requests are up to half of `maxMb` (16 MB at most)
  instead of `chunkMaxKb` — the bytes don't pass the page, and at DSD512 (5.6 MB/s) pieces
  of 4 MB, each with its round trip and the server's start, came barely faster than they
  played: the device ran dry for 2–3 s at a time.
- quasar-sink downloading itself: from quasar-sink 0.10.0 it holds up to 128 MB ahead
  (`maxMb` is the page's own bytes): 23 s of DSD512 instead of 5.7; with 20 s ahead (or half
  of what it may hold) at 1.5 times the sound's rate (`pace` of its `fetch`), not at the
  line's — DSD512 is 45 Mbit/s, and the visitor's own requests to the site (a section
  opened) waited behind it.
- "Analyzer sound" `‹ as the files ›`: the device's sound is asked for as soon as the device
  says it downloads by itself, not only at the next track or option change (the first
  track's analyzer stood still).

## 0.43.1

- "Analyzer sound" `‹ as the files ›` looks at the track playing, not at the option: a LOCAL
  file (the device can't reach it, the page sends its bytes even with "it downloads") is
  decoded in the browser too, and the device is not asked for its sound back then.

## 0.43.0

- Output: "Analyzer sound" gets `‹ as the files ›`, the default — the device's sound back while
  it downloads the files itself, decoded in the browser while the files go via the browser
  (the row says which, in brackets). Before, the device's sound was taken unless chosen
  otherwise, also with the bytes passing the page. The choice is kept in a new cookie,
  `tp_sink_vis_from` (`device`, `local`, none); the old `tp_sink_vis` is no longer read.
- A page playing on a quasar-sink device that is left (another site, or kept frozen in the
  back/forward cache) pauses and lets the device go at once; back to the page, the track
  waits there, paused, where it was. The device had played on for nobody.

## 0.42.0

- Output: `DSD → PCM` for a quasar-sink output (quasar-sink 0.8.0) — the rate DSD the output
  takes neither way (or with DSD off) is made PCM at: auto (the device's own), 88.2, 176.4,
  352.8, 705.6, 1411.2 kHz (those the output takes) or max; kept with the DSD mode in
  `tp_sink_dsd` (`<mode>@<rate>`).

## 0.41.0

- Output: `DSD` for a quasar-sink output (quasar-sink 0.7.0) — auto, native, DoP or off (→ PCM),
  only the modes the output says it can do; kept by output (`tp_sink_dsd`), told to the device
  on connecting and at once on a change (a DSD track playing goes on that way). DSD the device
  made PCM shows so: `Out: Mac DSD256→PCM 88.2 kHz`.


- Output: a quasar-sink device lists its outputs (quasar-sink 0.6.0, extension 0.4.0), each a
  choice of its own (`Mac: USB HIFI Audio`, kept as `qs:<id>/<output>`), besides the device's
  own choice (`Mac: auto`). They are asked each time the Output page opens, by a connection
  that doesn't take the device over (`peek`); the engine says the output picked first thing
  on connecting (`{ t: "output", id }`), and an output gone (unplugged) is told in a message
  and plays on the device's own choice.
- With a device on this very computer listing its outputs, the browser's own outputs are left
  out of the list (the device has them all, bit for bit); "system default" stays.
- A file the device doesn't play (modules, AY, VGM, MIDI) plays in the browser on the
  browser's output of the same name as the device's output picked, when the browser names
  its outputs; else on the system's.

## 0.39.1

- `resume` into the bar starts the plugin as the page's background, as folding does (it
  stayed dark after coming back from the admin pages).

## 0.39.0

- `snapshot()` and `resume(s)`: what plays (the track, its time, playing or paused, the
  window or the bar) kept before the page is left for another load and taken up there — the
  site keeps it while the visitor is on its admin pages or profile and goes on with it on
  their way back. A paused one is fetched only on ▶; the window and the bar show its time
  meanwhile. Nothing runs in between.

## 0.38.0

- The site's "no" for a track (the engine): 401 — a message, the download keeps trying (a
  sign-in, in another tab too, lets it go on); 429 — paused, a message; 403/404/410 — the
  list's page asked again: gone too (the section closed to the visitor) — closed, a message,
  then the new option `home`; else the file is gone — a message, the next track. Three
  refused in a row without one played — stopped; never round the list. A refused track
  ahead (gapless) is dropped. Before, every failure was retried for ever. The engine's
  `refusal` and its event `refused`.
- The music is fetched with `cache: "no-store"`: never into the browser's cache (the site
  sends it `no-store` as well); a SoundFont, a static file of the site, as before.
- `signer` signs the built-in libraries' files too (`/media/`, `/modules/`, `/ay/`): a
  closed section may take its folders from them.

## 0.37.0

- The bar (the folded player) takes the window's track keys: S pauses and resumes, Space and
  P play the next and the previous track; the other keys stay the page's. Not while typing
  in a field; Space on a focused button presses it. The help's Esc row says so (en/ru/uk).

## 0.36.0

- `setLang(code)`: the window's and the bar's texts in another language, the music going on
  (the site's language switcher while the player plays).

## 0.35.0

- Every triangle of the window and the bar (`◄ ►` of the options and their pages, the patterns'
  row marks, `[▲]`) drawn as the play mark: the solid `◀ ▶ ▲ ▼` of the mark font
  (`--tp-mark-font`), narrowed to an equilateral triangle; the bar's `◄◄ ► ►►` the play mark's
  size and shape.
- The bar's line height `normal` (was 1.35), as the window's: its frame has no gaps at the sides.
- The bar's `◄◄ ▌▌ ►►` are drawn shapes (CSS), not a font's glyphs — solid triangles as ◀ ▶, all
  the same, the doubled ones tip to base: the same on every system,
  each centred in a box two cells wide, the gaps equal; a hover changes the colours only (the
  play sign was a glyph and a space, at the left of its box).
- The plugin as the page's background (MilkDrop, `Shift+M`) goes on behind the page while
  the player is folded into the bar, and the pages shown without loading them; `[▲]` brings
  the window back over it, `[×]` takes it away. The bar is not outlined as the page is.

## 0.34.0

- `current`: the address of the track in the window or the bar (`""` none) — localfiles
  knows from it whether the music plays one of its folder's files.

## 0.33.0

- The mini player (option `mini`, on by default): Esc, Backspace or a click beside the window
  fold it into a bar at the bottom of the browser's window, and the music goes on while the
  page is used. The bar stays in place while the page scrolls under it; it is as wide as
  `--tp-mini-width` (the page's column of text) in `--tp-mini-font-size`, in the window's
  look. Three lines: the track (title — artist) in the top frame with `[▲]` (the window
  again) and `[×]` (close: the music stops), then `◄◄ ▌▌ ►►`, the progress and the volume
  (both sliders). Narrower than 60 columns (a phone) the buttons get a line of their own,
  each wider and taller under a finger than its glyphs. Only glyphs, no key names; every
  button and slider has its name for a screen reader (en, ru, uk). Esc does nothing in the
  bar; the page's own keys work. The track ends: the next one plays in the bar. A click on
  a track opens the window. The page gets room below its end for the bar (`padding-bottom`
  of `<body>`, `scroll-padding-bottom`, while `data-tp-mini` is on `<html>`).
- The bar costs little: built once for its width, then only the parts that changed are
  written — the time once a second, a cell of the progress now and then (headless
  Chromium: the main thread 1.7% while it plays, one layout a second).
- `adopt(list)`: a page shown without loading it (the site keeps its player from page to
  page) gives its tracks; the list played stays until one of them is clicked, the same
  tracks (back on that page) take its place at once. `active`: a track in the window or the
  bar. `fold()`, `unfold()`.

## 0.32.1

- The player closed, its audio contexts sleep (`suspend`): a paused one still ran its audio
  thread — the worklet, the device's callbacks — on the page for nothing (headless Chromium:
  the tab 3.3% of a core after `Esc`, now 0.1%). They wake when something plays again (a
  click on a track, a media key).

## 0.32.0

- The analyzer costs much less: the tab playing an MP3 took 53.5% of a core with the spectrum
  and 84.4% with Scope (headless Chromium, 60 frames a second, as 0.30.0 and 0.31.0), now 19.5%
  and 20.8% at 30 frames, 21.4% and 18.7% at 60; the GPU's share a tenth of what it was. Its
  box has its size set and contained (`contain: size layout style`, `--tp-spec-w`,
  `--tp-spec-h`): what its lines change on each frame is laid out and painted there, not the
  whole window. Its frame rate is an option (`O`: 20, 30, 60 or each frame of the screen — 120
  on some; `spectrumFps`, `tp_spectrum_fps`), 30 by default (it was each of the screen's). A
  line the same as on the last frame is not written again, and its lines are found once after
  the window is drawn, not on each frame.
- The window is drawn again only when its text changes: the engine's clock (a dozen reports a
  second) redrew all of it, the analyzer's lines too, though its text changes about once a
  second; the analyzer's lines go in as it drew them last.
- The debug panel's meters cost nothing measurable (the same CPU as 0.30.0 with the panel
  closed); the panel open, about a tenth of a core more while it is shown.

## 0.31.0

- **Debug** (`I`, in the help's place; `R` resets the maxima): a row for each module the player
  uses — textplayer (drawing the window, the page's JS memory), audiocore (its audio thread,
  its longest render quantum, its memory; with quasar-sink the analyzer's copy, or the
  device's), the analyzer, milkviz (milkviz.js 0.6.0 `stats()`: its frame and memory),
  quasar-sink (its version from `hello`, how often it reports) — with its thread's CPU, its
  time a frame or a block and its memory, now (the last second) and at most (since the page
  opened or the reset); then the sound (dropouts and output latency: Chromium's
  `AudioPlaybackStats`), the waits for bytes, the reserve, the network (speed and time of a
  request, requests and bytes), frames a second, the device's traffic (sent to it, downloaded
  by it, its sound's pieces, the analyzer copy's offset and skips), the page's long tasks
  (Chromium), and the other modules on the page (keynav, localfiles). The worklet measures
  its thread with `Date.now()`, the only clock it has, and sends `load`, `worst` and `mem` in
  `time`. Modules not there are left out; the readings cost a few additions each, kept always.

## 0.30.0

- quasar-sink: **Analyzer sound** (was "Analyzer from the device", on/off) chooses where the
  analyzer's and the plugin's sound comes from: `‹ from the device ›` (what the DAC got, sent
  back) or `‹ in the browser ›` — a second, silent worklet decodes the very bytes the page
  sends the device, held to where the device is heard: it waits when ahead and drops frames
  when behind (the worklet's new `{t: "skip", id, frames}`), within ~20 ms; off, the analyzer
  stood still. With the device downloading the files itself the page has no bytes: the option
  says `(empty: files go direct)`. A device too old to send its sound uses it too.

## 0.29.0

- A FLAC seek asks for 42 bytes of the file's head — `fLaC` and STREAMINFO, made the last
  block — not for the whole of it: the decoder needs nothing else, and the rest (a picture
  of a few MB, tags) was downloaded again at each seek, and on quasar-sink waited for
  before a sound (a seek there took seconds with a large cover). A head that doesn't look
  so is asked for whole, as before. Checked: the same sound bit for bit after either head.

## 0.28.0

- The options (O) have pages: **Output** (the device, quasar-sink's "Files to the device"
  and "Analyzer from the device", cast) and **ZX Spectrum** (the AY machine, chip and
  stereo) open in place of the list, the main row showing what is picked (`Pi ►`,
  `Spectrum 128, AY-3-8910, ABC ►`); a page's title is `Options › Output`, its first row
  `◄ Options` goes back, as do Esc and Backspace (on the main page they close the options,
  as before); the options open again on the main page.

## 0.27.0

- Two options while a quasar-sink device is the output, to pick the way that works:
  "Files to the device" — the device downloads them itself (the default, as in 0.26.0) or
  the page fetches everything and sends it the bytes (cookie `tp_sink_fetch`, `"0"`), and
  "Analyzer from the device" — its sound back for the analyzer and the plugin, or none
  (`{t: "vis", on: false}`; cookie `tp_sink_vis`, `"0"`). Both take effect at once, for the
  track playing too.

## 0.26.0

- quasar-sink downloads the files itself: a device that can (its hello says `fetch`) is
  handed the file's link and fetches each range from the site, so a track goes from the
  site to the device once, not through the computer. The page still fetches a track's
  first request and its picture (the tags and the cover are read here) and the small parts
  it reads itself (a seek's head, DSD and Ogg tails); it paces the device's requests as
  its own. A closed section's file gets a link the site signs (the new `signer` option: a
  URL, `POST {path}` → `{url, until}`; asked anew before its time is past, and once more
  when the site refuses it); any other file of the site its own address; a local file,
  or a link refused, and the page fetches the rest itself, as before.
- The analyzer and the plugin show the sound a quasar-sink device plays: one that can (its
  hello says `vis`) is asked for it while they are shown (`{t: "vis", on: true}`) and sends
  back what its DAC got, at most 48 kHz; the page plays each piece silently into its
  analysers at the moment it is heard there — by the device's position (`time`) and the
  time since, one piece right after the other unless that drifts more than 80 ms — and
  drops what waits on a pause, a seek or another track.

## 0.25.0

- Bit for bit on a DAC: the output (Options, `O`) also lists the devices of the quasar-sink
  browser extension (`‹ Pi ›`, kept as `qs:<id>` in the output cookie). The page still
  downloads the files and hands their bytes to the device by the worklet's protocol, through
  a MessagePort the extension gives it (a page on HTTPS can't open `ws://` into the local
  network); the device decodes them with the same engine and plays them at their own rate.
  MP3, FLAC, WAV, DSD, Ogg and AAC go there, other files play in the browser (the engine is
  made again per track when the side changes; gapless within a side). A device that doesn't
  answer or refuses its token: a message and the track goes on here from where it was; its
  own errors (the DAC busy: who has it) as messages, with a pause. The codec line: `Out: Pi
  96 kHz bit-perfect`, `Out: Pi 44.1 kHz direct`, `Out: Pi DSD64 DoP`, `Out: Pi DSD256
  native`. No volume there (the DAC's) and no analyzer (the sound is not in the page).

## 0.24.1

- About (Ctrl+A) names every format the engine plays: DST, ST1, AS0, AY files (their own
  Z80 code), the register dumps YM, VTX, AYC and PSG, VGZ.

## 0.24.0

- Opus in Ogg (`.opus`, and `.ogg`/`.oga` with an Opus stream) through the engine, as Ogg
  Vorbis: the format line (`Ogg Opus  48 kHz  stereo`), the tags (`OpusTags`), the length
  from the last page less the pre-skip, seeks the same way.
- Ogg seeks ask for the bytes from 4 s before the time, not 2: a page may last 2 s, and an
  Opus decoder settles on what it decodes before the time (a 5.1 file's seek landed 6 ms
  early and was off for half a second).
- Chained Ogg files (one stream after another, Vorbis or Opus) play through; such a file
  has no length from its last page (it is guessed from the bitrate) and seeks from its
  start (the engine drops up to the time).
- DST-compressed DSDIFF plays (the engine decodes it): seeks take the frame's place from
  the file's `DSTI` index (read after the samples, before the tags; one request of 12
  bytes a seek), without one from the average frame; the tags after the index.
- PSG register dumps (`.psg`) play through the engine as AY music (format `PSG (AY)`).
- `.ay` files (ZXAYEMUL, with their own Z80 player) play through the engine as AY music
  (format `AY (Z80)`; `ay_format` 10): the title of the first song and the author from the
  file.
- Register dumps YM (`.ym`), VTX (`.vtx`, the title and author from its header) and AYC
  (`.ayc`) play through the engine as AY music (`ay_format` 11, 12, 13); so do Sound
  Tracker 1.x (`.st1`, 14) and ASC Sound Master 0.x (`.as0`, 15).

## 0.23.1

- About (Ctrl+A): a line on the visualizer where there is one — milkviz, its version once
  loaded, where its code comes from (MilkDrop 2 by Nullsoft, BSD-3-Clause) and where the
  textures' authors are listed.

## 0.23.0

- The plugin full screen: the mouse pointer hides after 2 s without a move; a move, a click
  or the wheel brings it back.

## 0.22.0

- Where the plugin shows (Shift+M, the options' "Plugin view"): in the analyzer's place as
  before, the page's background (behind the page, over the whole viewport, dimmed —
  `--tp-plug-back-dim`, `--tp-plug-back-z`; the window's backdrop clear, the analyzer back
  in the window; everything the page draws outlined, `--tp-plug-back-outline`, so it reads) or full screen (the picture alone, its keys and menu its own; leaving full
  screen goes back to where it was). Cookie `tp_plugin_view` (option `pluginViewCookie`)
  keeps the panel or the background; full screen is not kept (the browser wants a key or a
  click for it). Detached (D): the panel only. Closing the player or hiding the plugin
  takes it off the page.
- With the plugin as the background or full screen the analyzer and the cover are hidden by
  default; A and the options turn them on there, kept apart from the window's own choice
  (cookies `tp_spectrum_plug`, `tp_cover_plug`; options `pluginSpectrumCookie`,
  `pluginCoverCookie`).

## 0.21.0

- Visualizer plugins: option `plugins` (`{ milkdrop: { script, wasm, presets, list,
  textures, first } }`) — MilkDrop (milkviz) in a panel in the analyzer's place, as wide as the
  window, its picture at the panel's own screen pixels (nothing stretched). The player
  only picks the plugin (options: «Plugin», «Plugin panel»; cookie `tp_plugin`), shows or
  hides it (M; cookie `tp_plugin_shown`) and gives it the sound of each frame; the
  analyzer, the cover and the key line are not drawn while it is shown (H and O open in
  the panel's place, the window keeps its height), nor a title line: the panel sits in the playback section, its picture reaches
  down to the frame, and its name shows at the right of the bottom frame for two seconds
  after M or picking it. The plugin keeps its own
  settings and menu; a click on it gives it the keys (its M, N, B, L), and it keeps the
  focus while the window is drawn again. Loaded when first shown; one that fails says so
  in its panel.

## 0.20.2

- The options (`O`) are aligned again: 0.20.1's column measure was shadowed by another
  function of the same name inside the player, the column width became NaN, and every
  label and value was cut with `…`.

## 0.20.1

- Wide characters (Chinese, Japanese, Korean, fullwidth forms, pictographs) take two
  columns: the lines are measured and cut by columns, not characters, and each such
  character is drawn exactly two columns wide, so an artist like `山本剛` no longer pushes
  the frame's right edge out. Combining marks take none.
- The help (`H`) and About (`Ctrl+A`) say everything there is: the options row names all of
  them (the cover, the analyzer's mode, the MIDI SoundFont, AY machine, chip and stereo), the
  mouse row no longer calls the analyzer a button (a click on it does nothing) and adds
  Shift+click on `H`; About names HE-AAC v1 and v2, the ASC player after Ay_Emul and the AAC
  code tables from PacketVideo's decoder (Apache-2.0).

## 0.20.0

- The output, in the options (`O`): the system's default or a device the visitor picks (a
  USB DAC, headphones, HDMI), kept in a cookie (`outputCookie`, `tp_output`). The browser
  names its outputs only when allowed: Firefox's own dialog (`selectAudioOutput`), else the
  microphone asked for once and closed at once (nothing is recorded), and the list from
  then on, following devices plugged in and out. With the engine, another output makes the
  audio context again on that device (`sinkId`), so that its rate is the device's, and the
  track goes on where it was; an element (and the analyser's context behind it) is sent
  there with `setSinkId`.
- The codec line says whether the rate is converted: `Out: 44.1→48 kHz` (the track's rate
  to the device's, by the engine) or `Out: 48 kHz direct`; beside a long codec, which keeps
  its text, `Out: →48 kHz` or `Out: direct` (the track's own rate is in the codec).
- Play on, in the options: the browser's Chromecast / AirPlay picker (Remote Playback API)
  for the track playing, when a device can play it (MP3, FLAC, WAV, Ogg, AAC: not the
  engine's own formats). Connected, the element on the device is the player's audio (the
  engine closed, no analyzer, `Out: cast`); a file the device can't play plays here again,
  with a message; the device let go, the engine takes over where the device was. A device
  that can't fetch a file (a closed section: no sign-in on it) gets a message.
- The engine's `sourceRate`: the rate of the track's samples.
- Option values longer than the window are cut with `…`.

## 0.19.0

- The cover: the picture the file carries (the front cover of an ID3v2 tag, `APIC` or
  `PIC`, in MP3 and in DSF's tag after the samples; FLAC's `PICTURE` block), or the one
  the page gives for its link (`data-cover`, from the page's own site, over the file's
  own: a file without one, as Audius's tracks), at the analyzer's left, square, the same
  space on its four sides (the progress line, the separator, the frame's inner line, the
  analyzer); the analyzer is squeezed into the columns beside it (`scaleX`), and with the
  analyzer hidden the cover shows alone. Drawn on a canvas in the screen's own pixels (its
  size times `devicePixelRatio`): the browser decodes the picture from the bytes in memory
  (`createImageBitmap`: no address loaded, nothing for the CSP), the player keeps its
  middle square at up to 1024 pixels (a bigger one scaled down, never up) and scales that
  to the size shown, both with Lanczos-3 in linear light. The file's metadata is kept as
  its bytes pass (at most 16 MB), nothing is asked for twice (DSF: its tail request takes
  the whole tag). With the engine; "Cover" in the options (`O`), options `cover` and
  `coverCookie` (`tp_cover`), on by default.
- A seek in a file whose size the page may not read (another origin's `Content-Range`, as
  after a redirect to a storage) went to the start: the byte now comes from the length
  and the bitrate.
- No "Size:" in the window when the size is not known.
- A click on the analyzer does nothing any more (it was the next mode, Shift+click the
  next theme): its modes and themes are `V`, `T` and the options.
- Back to the browser (from another app, another tab, a minimised window) with the player
  open, the focus is on the player again, not on the page under it (not while it is
  detached, nor taken from a text field).

## 0.18.2

- The codec line shows, on the right (under it "Vol:" starts in the same column), the rate the sound leaves the browser at
  ("Out: 48 kHz": the device's, every stream converted to it once by the engine), with
  the engine only (`<audio>` does not say it). Short of room, the codec's fields come one
  space apart, not two, and, still short (a long MP3 line), "Out:" moves to the end.

## 0.18.1

- A FLAC seek no longer hangs with a few seconds in "Buf" and no sound. Three causes,
  each fixed: the bitrate is now the file's average (size and length), not the engine's
  of the first frames decoded (a quiet start said a fifth of it, so a few hundred
  kilobytes looked like ten seconds and the download stopped); the page takes the
  worklet's count of the bytes it holds during a seek too (a FLAC seek starts at a seek
  point up to ten seconds before the time and drops those before any sound); and the
  worklet says it waits once per stream, not once per stall (after a stall before the
  seek, the new stream's wait went unsaid and nothing more was fetched).
- The snake sits in the middle of the digits whatever fonts the browser took (on macOS
  the window's digits are Menlo and the cell came a row of dots low): the ink of a full
  Braille cell and of a digit is measured once and the snake moved by the difference
  (`--tp-sn-dy`).

## 0.18.0

- The engine's download ahead grows instead of filling at once: 8 seconds after a start
  or a seek, then twice what has played since, up to the reserve (2 min), still at most
  32 MB. Clicking through a track and moving on fetches a few seconds a click, not two
  minutes. The first request after a start or a seek is small (4 s of the stream), so the
  sound starts as soon as it is in; later ones about 20 s (less while the reserve is
  smaller), from 256 KB to 4 MB.
- All of that is the `Buffering` class: every parameter described in it, one set for
  every kind of file and per kind (`mp3`, `flac`, `wav`, `dsd`, `ogg`, `aac`, `vgm`) what
  differs. The site gives its own (option `buffering`: a URL of the JSON; the site
  application's admin pages, "Player"); there is no choice in the options window. Waiting
  for a few seconds before the sound can be turned off per kind (`wait`): the worklet's
  `prime` message carries the seconds, 0 for none.
- A stream is heard only once about 3 seconds of it are in: at its start, after a seek and
  when the bytes ran out (the worklet holds it silent, `prime`: the bytes the page
  guesses from the link's size and `data-duration`, then by the stream's bitrate). Before,
  a heavy stream (DSD) on a slow line played on every piece that came: a stutter. A
  gapless change goes on at once. While the worklet waits, the page downloads on, whatever
  its guess said.
- While the player should play and no music plays (a start, a seek, the bytes ran out;
  the engine or `<audio>`), the play/pause mark is a snake of three dots running round the
  square of a Braille cell. It is told by the time alone: still for 0.4 s while not paused
  (events say less: the engine tells "waiting" once per stall).
- The play/pause mark is ▶ (an even triangle) and ▌▐ (two bars as high as it), solid, on
  the digits' baseline and in fonts the page loads (new CSS variable `--tp-mark-font`;
  the snake takes `--tp-braille-font`), not in the system's: on macOS Menlo drew ► low,
  and Braille with rings for the unlit dots.
- The `Buf` bar is full at the engine's reserve for the stream (its seconds, or as many as
  its megabytes are), not at `bufferTarget` (60 s): a DSD128 stream (32 MB: about 24 s)
  showed a full reserve as 40%.

- AAC (`.aac`, `.m4a`, `.m4b`, `.mp4`) plays through the engine, as it downloads
  (`kind: "aac"`), gapless (MP4: by the edit list). The engine may ask for bytes elsewhere
  in the file (an MP4 file's `moov` after the samples, the sample a seek starts from): the
  worklet posts `want` with the offset, the page sends `jump` and goes on downloading from
  there; responses of the old place are dropped. A seek in MP4 is exact to the sample, in
  ADTS the bytes at the average bitrate. The format line (`AAC LC  128 kbps  44.1 kHz
  Stereo`) from the ADTS header or the MP4 sample entry; the title, artist, album and year
  from iTunes' `ilst` (an MP4 file with `moov` at the end: one request for it) or an ID3v2
  tag before ADTS. About lists AAC.
- HE-AAC and HE-AAC v2 too (the engine decodes SBR and parametric stereo). After a seek
  in ADTS the worklet is told the offset its bytes start at (`at` in `open`), and the
  engine may ask for earlier ones with `want` (SBR needs the frames before). The MP4
  format line reads SBR and PS signalled in the AudioSpecificConfig, before the core's
  config or after it (a sync extension), and gives the output's rate; a stream that does
  not say so (ADTS, MP4 without the extension: `AAC LC` at the core's rate by the header)
  is put right once the engine finds them: the worklet posts `tools`, the line becomes
  `HE-AAC v2  32 kbps  32 kHz  Stereo`. An ADTS header with channel configuration 0 (the
  channels in a PCE) shows no channel count instead of `0 channels`.
- An engine built without a format (audiocore's Cargo features): the worklet answers
  `unsupported` instead of making a stream (it used to make an MP3 one), and the player
  goes on with the browser's `<audio>`. `attach(...).audio` is the element in use now,
  also after such a switch (it stayed the engine's).

## 0.17.0

- Ogg Vorbis (`.ogg`, `.oga`) plays through the engine, as it downloads (`kind: "ogg"`),
  gapless; the length from the last page's granule position (one request for the file's
  last 64 KB once the head is in); a seek asks for the head and the bytes from about 2 s
  before the time at the average bitrate, the engine finds its place by the granules,
  exact to the sample. The format line (`Ogg Vorbis  160 kbps  44.1 kHz  Stereo`), the
  title and artist from the Vorbis comment. About lists Ogg Vorbis and lewton.

## 0.16.0

- DSD (`.dsf`, `.dff`) plays through the engine, as it downloads (`kind: "dsd"`); a seek
  asks for the file's head and the bytes from a seek unit a little before the time (the
  engine drops the frames up to it), exact to the sample. The format line from the head
  (`DSF  DSD64  2.8224 MHz  Stereo`), the title and artist from the tags after the
  samples (DSF: ID3v2, DSDIFF: DIIN or an ID3 chunk): one request for them once the head
  is in. About lists DSD among the engine's formats.
- The download keeps at most 32 MB ahead, besides the two minutes (DSD64 is 5.6 Mbit/s:
  two minutes of it were 85 MB in the worklet's memory, more for hi-res FLAC too); a
  request asks for about 20 s of the file, at least 512 KB and at most 4 MB (it was
  always 512 KB: a tenth of a second of DSD512).

## 0.15.0

- The audio context runs at the device's own rate (it was 44.1 kHz): a stream at another
  rate is converted once, by the engine's windowed-sinc converter (`rs_*`), instead of
  linear interpolation in the worklet (treble lost, everything above the new Nyquist
  folded back into the band) followed by the browser's own conversion to the device.
  The first frames of a stream, decoded before its rate is known, are converted too.

## 0.14.0

- `TextPlayer.message({ title, text, ok })`: a message in a window of the player's look
  (the visitor's from the look cookie), the text wrapped by words, closed by Enter, Space,
  Esc, its button or a click outside; a Promise.
- The dark looks' glass a little less transparent (the dark under the tint +10%): the
  page behind showed through too much.

## 0.13.0

- E-Tracker music of the SAM Coupé (`.saa`, the SAA1099) through the engine, as TFC;
  "About" credits SAASound.
- TurboFM music (`.tfc`, two YM2203) through the engine, the file whole as AY music, the
  analyzer's views those of MP3; the name and the author from its header.
- The night look gives way to six dark neon looks (option "Window", `look`, cookie
  `tp_look`): Synthwave, Cyberpunk, Acid, Sunset, Midnight and Black edge, each a tint over
  translucent dark glass (the page blurred behind, `--tp-blur` `6px`, the page around dimmed less), the frame and the
  title bar in its edge colour (opaque, mixed into the dark: translucent, the overlapping
  box-drawing glyphs showed darker spots), a glow around the window. A kept `night`
  opens Midnight. Detached, a look's tint is over an opaque dark.
- ASC Sound Master (`.asc`) through the engine, as the other AY music; the name and the
  author of a KSA compilation from its header.
- SQ-Tracker (`.sqt`, TurboSound too) through the engine, as the other AY music.
- Pro Tracker 1 (`.pt1`) through the engine, as the other AY music; the name from its
  header.
- Sound Tracker 3 (`.st3`) through the engine, as the other AY music; the name of a KSA
  compilation from its header.
- Sound Tracker Pro (`.stp`) through the engine, as the other AY music: the format told
  by the name, the name of a KSA compilation from its header.
- WAV through the engine, the FLAC way: downloaded in chunks a few minutes ahead (never
  the whole file at once), playing from the first one, the next file fetched ahead
  (gapless); a seek asks for the file's head and the bytes from that very frame.
- VGM of the OPL chips (`.vgm`, `.vgz`) through the engine, as it downloads (in chunks,
  paced as FLAC); a `.vgz` unpacked on the way by the browser (`DecompressionStream`). A
  seek downloads the file again from its start: the engine runs the commands before the
  time without sound (the files are small). Its tags from GD3
  (track, author, game as the podcast, date), the chips in the format line.
- MIDI (`.mid`, `.midi`, `.kar`) through the engine on a SoundFont: `engine.soundfonts`
  lists them, the option "MIDI SoundFont" (`soundfont`, cookie `tp_soundfont`) picks one,
  and a piece playing goes on on the new one from where it was. The file whole; of the
  SoundFont only the parts the engine asks for (head, preset tables, the samples its
  notes sound), by Range, kept for the next pieces. Tags: the first track's name, the
  copyright. Without a SoundFont a MIDI file is skipped.
- About: WAV, VGM and MIDI in the engine's formats; ymfm, rustysynth and the SoundFonts.
- No click on a switch, a seek, a pause or a stall: where the sound breaks off, the
  worklet takes its last level down to zero over 256 frames (~5 ms) and brings what
  follows up from zero over as many. A gapless change of tracks stays sample-exact.
- Tags from the file itself: what a link's `data-*` leaves out (title, artist, album as
  the podcast, date, the format line) is read from the file's first bytes, the ones the
  engine downloads anyway (a module: all of it; behind `<audio>` the first 64 KB are
  asked for): ID3v2 and the first MPEG frame, FLAC's STREAMINFO and Vorbis comment,
  WAV's `fmt ` and LIST INFO or `id3 ` chunk, a module's or AY piece's header. The
  page's attributes always win.

## 0.12.0

- The window has a night look: dark translucent glass with the page blurred behind it
  (`backdrop-filter`), light blue labels, yellow values. The option "Window" (`O`, first in
  the list) switches Grey and Night; the choice is kept in the cookie `tp_look`, the `look`
  option sets the default (`"grey"`), `--tp-blur` how much it blurs (`6px`). Detached
  (`D`) the night window is opaque.
- The part-filled cells of the Bars mode and the envelope stripes of the AY registers are
  cut with a CSS mask instead of the window's background painted over them (it showed
  through the translucent night window).
- The help (`H`) is shorter, a line per key in en, ru and uk (pairs of keys share one: Space
  and P, H and Shift+H; the list of analyzer modes and the mouse's details are left to
  Shift+H and the README): it was taller than the screen with the analyzer shown.

## 0.11.1

- The pattern view of many channels (TurboSound's six, a module's many), drawn in a
  smaller font, is as high as the other modes: each shrunk line exactly a line high (it
  was a little taller, and the window grew by a line on switching to it).

## 0.11.0

- Phones and tablets: on a touch screen the window's font is fitted to the screen (and
  again when it turns or the window grows), and the first track opens the player full
  screen, turned sideways (Fullscreen API, where a page's element can be: Android, not an
  iPhone); the option "Full screen on open" (cookie `tp_fullscreen`, the `fullscreen`
  option) turns it off. `F` puts the window full screen and back anywhere; where the
  player can't detach, the `[↗]` in the top border is that button.
- Full screen and on a touch screen the window stands on black (`--tp-screen`); the
  browser's own text enlarging (`text-size-adjust`) is off in the window.
- AY music plays as on the Spectrum 128 by default (the `ayMachine` option; the
  Pentagon in the options, a choice kept in `tp_ay_machine` stays).

## 0.10.0

- FLAC streams as MP3 does (audiocore 0.6.0): downloaded in chunks as it plays, a few
  minutes ahead, playing from the first chunk, the next file fetched ahead (gapless: it
  starts on the very next sample). A seek asks for the bytes from the last seek point
  before the time (its SEEKTABLE) after the file's head, the samples between dropped:
  to the sample, without downloading the rest; without a seek table the byte is guessed
  and the worklet says where the next frame starts.

## 0.9.0

- About (`Ctrl+A`, or a click on the window's title): the player's version, the engine
  and its version (from the worklet: audiocore 0.5.0's `audiocore_version`) or the
  browser's `<audio>`, the formats, the libraries inside, the license and where the
  source is; in place of the key line, as the help, in its languages (`ABOUT`). Ctrl+A
  is taken only while the window is open.

## 0.8.0

- FLAC through the engine (audiocore 0.4.0): downloaded whole as a module is, played at
  the file's own rate (the worklet's resampler, as for MP3; reset on a seek); its views
  are the ones of MP3. The worklet asks the engine for the rate (`mod_rate`).
- Local files are read straight from the file the page gives (`TextPlayer.files`: blob:
  URL to file), not by fetching the blob: URL: Chrome fails that fetch ("Failed to
  fetch") for a file picked through the File System Access API.

## 0.7.0

- AY music (audiocore 0.3.0): PT3 modules (TurboSound too; `.pt3`, `.ts`), Pro Tracker 2 (`.pt2`) and
  Sound Tracker (`.stc`) play through the engine as tracker music does (the format from
  the file's extension, the `format` of the worklet's `open`); the tracker views (Pattern,
  Channels) stay with tracker modules; AY music has two modes of its own, from the chips'
  registers of every frame (audiocore's `REGS` events): Piano (8 octaves, each channel's
  note lit in its color, brighter the louder, an envelope's "buzzer" at the note of its
  cycle; the channels' notes above) and Registers (R0..RD, the ones just changed bright;
  per channel the note, tone period, volume bar, mixer; the noise and the envelope;
  TurboSound a block a chip), chosen apart (`ayVisualizer`, default `piano`, cookie
  `tp_visualizer_ay`). Pattern and Channels for AY music too: its patterns as Vortex
  Tracker shows them (the engine's kind 3: per row and chip the envelope period and
  noise, per channel note, sample, envelope, ornament, volume, effect; TurboSound's
  chips side by side, the font smaller as needed), the channels named A, B, C with the
  note and volume of their registers. In Channels and Registers a new note flashes its channel's bar
  (150 ms, falling fast: notes a tenth of a second apart still pulse), trackers and AY alike: a channel held at one level (an envelope's
  "buzzer" bass) still shows its notes. The volume bars of Registers in one smooth
  gradient of the theme. `TextPlayer.visualizers` lists the kinds of music a mode is
  for in `only` (`["tracker", "ay"]`, `["ay"]`) instead of `tracker: true`. An option "AY machine"
  (`O`): the Pentagon (the default) or the Spectrum 128, kept in the `tp_ay_machine`
  cookie (options `ayMachine`, `ayMachineCookie`); a change starts the piece playing
  again on the new machine at the same place in the song. "AY chip": the AY-3-8910 or
  the YM2149 (`tp_ay_chip`; `ayChip`, `ayChipCookie`), "AY stereo": ABC, ACB or mono (`tp_ay_stereo`; `ayStereo`, `ayStereoCookie`), both at once as it
  plays.
- `D` (or `[↗]` on the right of the top border, shown where the browser can): the
  player detached into a small window over all others (Document Picture-in-Picture,
  Chrome and Edge 116+). The same window is moved there with the page's styles and
  fonts, at its size on the page: the window opens just that size (not the size it
  last had: `preferInitialWindowPlacement`, Chrome 130+), follows the player as it grows
  or shrinks (options, help, the analyzer), and after its user resized it is put back
  at the next key or click in it (a page may resize such a window only then); the player
  is never zoomed, only shrunk while the window is smaller than it; the keys work there,
  the analyzer draws on that window's frames (timed by the page's clock: that window's
  own starts at zero); the sound stays with the page. `D`, `[↙]`
  or closing that window brings the player back. While it is detached the page has
  `data-tp-detached` on `<html>` (keynav waits).
- Local files: a link may be a `blob:` URL with the file's name after `#` (its kind comes
  from the name); such a file is read by slices (`getBytes`), not by Range requests.
  `setLinks(links)` on the controller gives the player another list (web/localfiles).
- `Shift+H` (or Shift+click on the `H` hint): what the analyzer's current mode shows, in
  place of the key line, a text of its own for each mode in the help's languages
  (`VIZ_HELP`; it follows a change of mode). A click on a panel's title closes it as Esc
  does.
- The VU meter's bars thicker (1.7 lines instead of 1.35).
- The mouse on the analyzer: a click is its next mode, Shift+click its next theme (was
  Ctrl+click, Cmd+click; the previous mode and theme are Shift+V and Shift+T); the help
  says so.

## 0.6.0

- The mouse: the key hints in the bottom line are buttons doing what their keys do (each
  of `←→↑↓` and `+-` a button of its own); the title of the help or the options closes
  them; a click on an option changes it, as ←→ do. Under the mouse a hint's key is lit
  as the picked option is (its label stays as it is). A click on the analyzer is its
  next mode, Ctrl+click (Cmd+click) its next theme, with Shift the previous one (no
  context menu there); the help says so. The keyboard and the mouse share
  one table of actions.
- Tracker modules (MOD, XM, S3M, IT) with the WebAssembly engine (audiocore 0.2.0): the
  file is downloaded whole in one request (and kept: playing it again downloads nothing),
  the worklet renders it at the context's rate; a seek stays within the module, without
  a new download. Gapless as with MP3: the next track is fetched ahead. Without the
  engine there is no fallback for modules (`<audio>` can't play them).
- The worklet: streams have a `kind` (`"mod"`), new messages `seek`, `seeked`, `error`,
  `patterns` and `rows` (the module's patterns and the rows and ticks it plays).
- Two analyzer modes for tracker music, in the `V` cycle only while a module plays.
  Tracker music has its own choice of mode, the channels by default (options
  `trackerVisualizer`, `trackerVisualizerCookie`: `tp_visualizer_tracker`); MP3 keeps
  its own:
  - Pattern: the pattern playing as its tracker shows it, the current row in the
    middle: note, instrument, the XM volume column and the effect with its original
    code (`A0F`, `C20`), as many columns as fit the channels in a font made smaller
    down to 60 % (8 channels of MOD keep their effects; MOD and XM; S3M and IT show
    the channels); above and below it, dimmed, the end of the pattern before and
    the start of the one after in the song's order list, so the box is never empty;
  - Channels: a bar per channel like the VU meter's (the dotted track, the level in one
    smooth gradient of the theme, the held peak): the channel's peak on a dB scale, its
    last note and instrument beside it (dimmed once the channel is silent), a flash on
    each new note. The bars share the
    box's height evenly with a gap between, thinner the more channels there are (8 are
    a line each); with thin bars the labels get smaller, then only the number.
- Size: under a megabyte in KB (modules), not "0 MB".
- The engine: `audio.tracker()` gives the module's state, applied the output latency
  after it was rendered, so the views keep time with the sound.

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
