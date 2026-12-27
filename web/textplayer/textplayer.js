/*!
 * textplayer — a text-mode (DOS-style) audio player window for plain links to audio files.
 * No dependencies, no images: the window is drawn with box-drawing characters.
 * MIT License.
 *
 * Usage: load this file, then call
 *   TextPlayer.attach({ links: "a[href$='.mp3']" });
 * See README.md for data attributes, options and CSS variables.
 *
 * Without JavaScript the links keep working as plain links to the files.
 * This file may be inlined into a page: it must never contain a closing script tag.
 */
(function (global) {
  "use strict";

  // Semantic version of this module, its only copy: the title and TextPlayer.version
  // show it. Bump it with every change and add a CHANGELOG.md entry (CI checks).
  const VERSION = "0.65.0";

  const DEFAULTS = {
    links: "a[data-tp]",                 // CSS selector or an array of <a> elements
    title: `Browser Player v${VERSION}`, // shown in the top frame
    lang: "",                            // help language (en, ru, uk); default: <html lang>
    item: "li",                          // closest element that gets `playingClass`
    playingClass: "tp-playing",
    width: 70,                           // inner width of the window, in columns
    bufferTarget: 60,                    // seconds buffered ahead that count as a full "Buf" (<audio>)
    buffering: null,                     // with the engine: a URL of the site's Buffering settings (JSON), else the defaults
    signer: null,                        // with quasar-sink: a URL that signs a link to a file of the site (POST {path} →
                                         // {url, until}): the device downloads a closed section's file itself
    art: null,                           // the picture of a track another player plays on a quasar-sink: art(link) → its address, link.dataset.track its id
    star: null,                          // the page's favourites: { state(link) → true, false or null (it cannot be one),
                                         // toggle(link), label(on) → what the button does, watch(fn): fn called when a state
                                         // changed }: a button [☆] in the window and the bar, the key *
    listened: null,                      // told how a track is listened to: ({ link, list, at, ended, first }) — after half a
                                         // minute of it (or half of a short one), then every minute of music, on a pause, at its
                                         // end and on leaving; at: seconds from its start, list: the path of the page it plays from
    closed: null,                        // told when the visitor closes the player: (link) — the track it had
    home: null,                          // where to go when the site refuses a track and the page itself is gone
                                         // too (a closed section no longer the visitor's); null: stay
    spectrum: true,                      // spectrum analyzer under "Buf" (same-origin audio only)
    spectrumRows: 18,                    // segments per bar (a segment is about a third of a line)
    spectrumCookie: "tp_spectrum",       // cookie that keeps the A key choice (shown / hidden)
    spectrumTheme: "classic",            // analyzer colors: an id from TextPlayer.themes
    spectrumThemeCookie: "tp_spectrum_theme", // cookie that keeps the T key choice (theme id)
    spectrumFps: 30,                     // the analyzer's frames a second: 20, 30, 60, or 0 (each of the screen's)
    spectrumFpsCookie: "tp_spectrum_fps", // cookie that keeps the choice in the options
    visualizer: "spectrum",              // the analyzer's mode: an id from TextPlayer.visualizers
    visualizerCookie: "tp_visualizer",   // cookie that keeps the V key choice (mode id)
    trackerVisualizer: "channels",       // the same for tracker music, chosen apart from MP3
    trackerVisualizerCookie: "tp_visualizer_tracker",
    ayVisualizer: "piano",               // and for AY music
    ayVisualizerCookie: "tp_visualizer_ay",
    engine: null,                        // { wasm, worklet, silence, soundfonts }: URLs of the WebAssembly engine;
                                         // soundfonts: [{ id, name, url }] for MIDI, the visitor picks one
    soundfont: "",                       // with the engine: the SoundFont MIDI plays on (an id; "" the first)
    soundfontCookie: "tp_soundfont",
    keys: "mpv",                         // the key layout: "mpv" (Space pauses) or "classic" (Space: the next track)
    keysCookie: "tp_keys",               // cookie that keeps the choice in the options (O key)
    gapless: true,                       // with the engine: the next track follows without a gap
    gaplessCookie: "tp_gapless",         // cookie that keeps the choice in the options (O key)
    ayMachine: "spectrum128",            // with the engine: AY music (PT3) as on "spectrum128" or "pentagon"
    ayMachineCookie: "tp_ay_machine",    // cookie that keeps the choice in the options
    ayChip: "ay",                        // with the engine: AY music on the "ay" (AY-3-8910) or "ym" (YM2149)
    ayChipCookie: "tp_ay_chip",
    ayStereo: "abc",                     // its stereo: abc, acb or mono
    ayStereoCookie: "tp_ay_stereo",
    artwork: "",                         // image URL for the system's "now playing" (media session)
    fullscreen: true,                    // on a touch screen (phone, tablet): open full screen
    fullscreenCookie: "tp_fullscreen",   // cookie that keeps the choice in the options
    look: "grey",                        // the window: "grey" or a dark neon look ("synthwave", "cyberpunk", "acid", "sunset", "midnight", "edge")
    lookCookie: "tp_look",               // cookie that keeps the choice in the options
    cover: true,                         // with the engine: the file's own picture (ID3, FLAC) beside the analyzer
    coverCookie: "tp_cover",             // cookie that keeps the choice in the options
    outputCookie: "tp_output",           // the audio output picked in the options (a device id; none: the system's)
    sinkFetchCookie: "tp_sink_fetch",    // quasar-sink: "0" — the page sends it the files' bytes, though it can download them itself
    sinkDsdCookie: "tp_sink_dsd",        // quasar-sink: how DSD goes out, by output (JSON { output: "<mode>[@<×88.2 kHz, 0: max>[@<filter>]]" })
    resampleCookie: "tp_resample",       // a stream at another rate than the output: the resampler's quality ("high", "fast"; none: "best"), or "never" — a quasar-sink output plays only what it takes bit for bit
    sinkVisCookie: "tp_sink_vis_from",   // quasar-sink: the analyzer's sound — "device" (its sound back), "local" (the bytes decoded here); none: as the files go
    plugins: null,                       // visualizer plugins by id: { milkdrop: { script, wasm, presets, list, textures, first } }
                                         // (URLs: milkviz.js, its engine, the presets' folder, their list, pictures);
                                         // the plugin keeps its own settings, the player only picks and shows it
    plugin: "milkdrop",                  // the plugin picked unless the visitor picked another (or "" none)
    pluginCookie: "tp_plugin",           // cookie that keeps the choice in the options ("-": none)
    pluginShownCookie: "tp_plugin_shown",// cookie that keeps the M key choice (shown / hidden; hidden at first)
    pluginViewCookie: "tp_plugin_view",  // cookie that keeps where it shows: "panel" (the window) or "back" (the page's background)
    pluginSpectrumCookie: "tp_spectrum_plug", // the analyzer while the plugin is out of the window (background, full screen): hidden at first
    pluginCoverCookie: "tp_cover_plug",  // the cover then: hidden at first
    mini: true,                          // Esc, Backspace, a click beside the window: it folds into a bar at the
                                         // bottom of the browser's window and the music goes on (false: it closes)
  };

  // The bar's buttons and sliders, for a screen reader (the bar shows only glyphs).
  const MINI = {
    en: { bar: "Player", prev: "Previous track", play: "Play", pause: "Pause", next: "Next track",
      open: "Open the player", fold: "Fold the player into a bar", close: "Close the player", other: "another player", opts: "Options", seek: "Position", vol: "Volume" },
    ru: { bar: "Плеер", prev: "Предыдущий трек", play: "Играть", pause: "Пауза", next: "Следующий трек",
      open: "Развернуть плеер", fold: "Свернуть плеер в полосу", close: "Закрыть плеер", other: "играет другой плеер", opts: "Настройки", seek: "Позиция", vol: "Громкость" },
    uk: { bar: "Плеєр", prev: "Попередній трек", play: "Грати", pause: "Пауза", next: "Наступний трек",
      open: "Розгорнути плеєр", fold: "Згорнути плеєр у смугу", close: "Закрити плеєр", other: "грає інший плеєр", opts: "Налаштування", seek: "Позиція", vol: "Гучність" },
  };

  // Visualizer plugins the player knows: a script that defines `global` with
  // attach(canvas, options) → { frame(seconds, left, right), destroy() }; it draws at its
  // canvas's own pixels, whatever its shape.
  const PLUGINS = [{ id: "milkdrop", name: "MilkDrop", global: "MilkViz" }];
  // the plugin's panel: this many lines of the window, the picture over all of them
  const PLUG_ROWS = 22;
  // how far into the bottom frame's line the plugin's picture goes (its ═'s upper stroke)
  const PLUG_DOWN = 0.35;
  // the room above it, under the progress line's text, in lines
  const PLUG_TOP = 0.3;

  // The key layouts (O › Keys, cookie `tp_keys`): "mpv", the default — Space pauses, as in
  // most players —, and "classic", the player's own until 0.58.0 — Space the next track.
  // `keys`: a KeyboardEvent.code ("Shift+" in front where Shift makes it another key) →
  // what it does (ACTIONS in the player), over the keys both share (KEYS_COMMON); `help`:
  // the help's first rows ("{space}" — the word in the help's language, "{plugin}" — the
  // plugin's key); `line`: the key line at the bottom; `plugin`: the plugin's key.
  // The single source of the keys: the action map, the help, the key line and the bar's.
  // the analyzer's line height, of the font: a segment "▂" is a quarter of a cell, thick
  // segments with thin gaps
  const SPEC_LINE = 0.42;
  const KEYS_COMMON = {
    Equal: "louder", NumpadAdd: "louder", Minus: "quieter", NumpadSubtract: "quieter",
    KeyA: "spectrum", KeyT: "theme", KeyV: "viz", KeyH: "help", KeyO: "opts", KeyD: "detach",
    KeyF: "full", KeyI: "debug", Escape: "back", Backspace: "back",
  };
  const SEEK_KEYS = ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"];
  const KEYMAPS = {
    mpv: {
      keys: {
        Space: "pause", KeyP: "pause", KeyS: "pause", "Shift+Comma": "prev", "Shift+Period": "next",
        ArrowLeft: "back5", ArrowRight: "fwd5", "Shift+ArrowLeft": "back1", "Shift+ArrowRight": "fwd1",
        ArrowUp: "fwd60", ArrowDown: "back60", Digit9: "quieter", Digit0: "louder",
        KeyM: "mute", KeyK: "plugin", KeyQ: "close",
      },
      plugin: "K",
      help: [["{space} P S", "pause"], ["< >", "prevNext"], ["← →", "seek5"], ["Shift+← →", "seek1"],
        ["↑ ↓", "seek60"], ["9 0  - +", "vol"], ["M", "mute"], ["Q", "close"]],
      line: [["Spc", "pause", "Space"], ["<>", "track", ["Shift+Comma", "Shift+Period"]], ["←→↑↓", "seek", SEEK_KEYS],
        ["90", "vol", ["Digit9", "Digit0"]], ["M", "mute", "KeyM"]],
    },
    classic: {
      keys: {
        Space: "next", KeyP: "prev", KeyS: "pause", Comma: "back10", Period: "fwd10",
        ArrowLeft: "back10", ArrowRight: "fwd10", ArrowUp: "fwd60", ArrowDown: "back60", KeyM: "plugin",
      },
      plugin: "M",
      help: [["{space}  P", "nextPrev"], ["← →  < >", "seek10"], ["↑ ↓", "seek60"], ["S", "pause"], ["+ -", "vol"]],
      line: [["Spc", "next", "Space"], ["P", "prev", "KeyP"], ["←→↑↓", "seek", SEEK_KEYS], ["S", "pause", "KeyS"],
        ["+-", "vol", ["Equal", "Minus"]]],
    },
  };
  const KEYMAP_IDS = Object.keys(KEYMAPS);
  // what a key does in a layout: Shift+key as its own, else the key (its action gets the Shift)
  const keyOf = (map, code, shift) => (shift && map.keys[`Shift+${code}`]) || map.keys[code] || KEYS_COMMON[code];
  // after the layout's own rows, the help's: the keys they share
  const HELP_COMMON = [["A", "spectrum"], ["V  Shift+V", "viz"], ["T  Shift+T", "theme"], ["O", "opts"],
    ["{plugin}  Shift+{plugin}", "plugin"], ["*", "star"], ["H  Shift+H", "help"], ["Ctrl+A", "about"], ["I", "debug"],
    ["D", "detach"], ["F", "full"], ["Esc  Bksp", "back"], ["{mouse}", "mouse"]];

  // The H key help, in the page's language: what each row of the layout's and the shared
  // ones does (wrapped to the window). The short key line at the bottom stays English,
  // like the window.
  const HELP = {
    en: {
      title: "Keys", space: "Space", mouse: "Mouse",
      text: {
        pause: "pause / play",
        nextPrev: "next / previous track",
        prevNext: "previous / next track",
        seek10: "seek 10 seconds back / forward",
        seek5: "seek 5 seconds back / forward",
        seek1: "seek 1 second back / forward",
        seek60: "seek a minute forward / back",
        vol: "volume down / up",
        mute: "sound off / on",
        close: "close the player, the music stops",
        spectrum: "show / hide the analyzer",
        viz: "next / previous analyzer mode",
        theme: "next / previous analyzer theme",
        opts: "options: window, keys (mpv or classic), output (its own page: the device, cast), gapless, cover, analyzer, its mode and theme, plugin, MIDI SoundFont, ZX Spectrum (its own page: AY machine, chip and stereo); or [⚙] up right",
        plugin: "show / hide the plugin (MilkDrop) / where: in the analyzer's place, the page's background, full screen; a click on it gives it the keys: M its menu, N B next / previous preset, L lock the preset",
        help: "this help / what the analyzer mode shows",
        about: "about the player (or a click on the title)",
        star: "favourite: add / remove, or [☆] up right",
        debug: "debug: what each module of the player uses (CPU, time, memory), now and at most; R resets the maxima",
        detach: "detach into a small window over all others, or [↗]",
        full: "full screen and back",
        back: "fold the player into the bar at the bottom, or [▼] up right (the music goes on; there the keys of pause and of the next and previous track still work, the other keys are the page's); [×] up right, here or in the bar, closes it and stops the music",
        mouse: "the progress and volume bars, key hints, titles and options are buttons (Shift+click on H is Shift+H); a click outside the window folds it into the bar",
      },
    },
    ru: {
      title: "Клавиши", space: "Пробел", mouse: "Мышь",
      text: {
        pause: "пауза / играть",
        nextPrev: "следующий / предыдущий трек",
        prevNext: "предыдущий / следующий трек",
        seek10: "перемотка на 10 секунд назад / вперёд",
        seek5: "перемотка на 5 секунд назад / вперёд",
        seek1: "перемотка на 1 секунду назад / вперёд",
        seek60: "перемотка на минуту вперёд / назад",
        vol: "тише / громче",
        mute: "выключить / включить звук",
        close: "закрыть плеер, музыка останавливается",
        spectrum: "показать / спрятать анализатор",
        viz: "следующий / предыдущий режим анализатора",
        theme: "следующая / предыдущая тема анализатора",
        opts: "настройки: окно, клавиши (mpv или классические), выход (своя страница: устройство, трансляция), бесшовность, обложка, анализатор, его режим и тема, плагин, SoundFont для MIDI, ZX Spectrum (своя страница: машина, чип и стерео AY); или [⚙] справа вверху",
        plugin: "показать / спрятать плагин (MilkDrop) / где: вместо анализатора, фоном страницы, на весь экран; клик по нему отдаёт ему клавиши: M его меню, N B следующий / предыдущий пресет, L закрепить пресет",
        help: "эта справка / что показывает режим анализатора",
        about: "о плеере (или клик по заголовку окна)",
        star: "избранное: добавить / убрать, или [☆] справа вверху",
        debug: "отладка: что тратит каждый модуль плеера (ЦП, время, память), сейчас и в максимуме; R сбрасывает максимумы",
        detach: "открепить в маленькое окно поверх всех, или [↗]",
        full: "полный экран и обратно",
        back: "свернуть плеер в полосу внизу, или [▼] справа вверху (музыка играет дальше; в ней клавиши паузы и следующего и предыдущего трека работают, остальные клавиши — страницы); [×] справа вверху, здесь или в полосе, — закрыть и остановить музыку",
        mouse: "полосы перемотки и громкости, подсказки, заголовки и опции — кнопки (Shift+клик по H — это Shift+H); клик мимо окна сворачивает плеер в полосу",
      },
    },
    uk: {
      title: "Клавіші", space: "Пробіл", mouse: "Миша",
      text: {
        pause: "пауза / грати",
        nextPrev: "наступний / попередній трек",
        prevNext: "попередній / наступний трек",
        seek10: "перемотка на 10 секунд назад / вперед",
        seek5: "перемотка на 5 секунд назад / вперед",
        seek1: "перемотка на 1 секунду назад / вперед",
        seek60: "перемотка на хвилину вперед / назад",
        vol: "тихіше / гучніше",
        mute: "вимкнути / увімкнути звук",
        close: "закрити плеєр, музика зупиняється",
        spectrum: "показати / сховати аналізатор",
        viz: "наступний / попередній режим аналізатора",
        theme: "наступна / попередня тема аналізатора",
        opts: "налаштування: вікно, клавіші (mpv або класичні), вихід (своя сторінка: пристрій, трансляція), безшовність, обкладинка, аналізатор, його режим і тема, плагін, SoundFont для MIDI, ZX Spectrum (своя сторінка: машина, чип і стерео AY); або [⚙] праворуч угорі",
        plugin: "показати / сховати плагін (MilkDrop) / де: замість аналізатора, тлом сторінки, на весь екран; клік по ньому віддає йому клавіші: M його меню, N B наступний / попередній пресет, L закріпити пресет",
        help: "ця довідка / що показує режим аналізатора",
        about: "про плеєр (або клік по заголовку вікна)",
        star: "обране: додати / прибрати, або [☆] праворуч угорі",
        debug: "налагодження: що витрачає кожен модуль плеєра (ЦП, час, пам'ять), зараз і в максимумі; R скидає максимуми",
        detach: "відкріпити в маленьке вікно поверх усіх, або [↗]",
        full: "повний екран і назад",
        back: "згорнути плеєр у смугу внизу, або [▼] праворуч угорі (музика грає далі; у ній клавіші паузи та наступного й попереднього треку працюють, решта клавіш — сторінки); [×] праворуч угорі, тут або в смузі, — закрити й зупинити музику",
        mouse: "смуги перемотки й гучності, підказки, заголовки та опції — кнопки (Shift+клік по H — це Shift+H); клік поза вікном згортає плеєр у смугу",
      },
    },
  };

  // About the player (Ctrl+A, or a click on the window's title), in the help's languages.
  // `engine` is the engine's version, or "" when the browser plays.
  const HOME = "github.com/extoor/podcast-site";
  const ABOUT = {
    en: {
      title: "About",
      lines: (engine, browser, viz) => [
        `Browser Player ${VERSION}: a text-mode (DOS-style) audio player for web pages, with no dependencies.`,
        engine
          ? `Engine: audiocore ${engine} (Rust, WebAssembly): MP3 (gapless), FLAC, WAV, DSD (DSF, DFF, DST), Ogg Vorbis and Opus, AAC (LC, HE-AAC v1 and v2; ADTS, M4A), tracker modules MOD, XM, S3M, IT, ZX Spectrum AY music PT3 (TurboSound too), PT2, PT1, STC, ST3, ST1, STP, SQT, ASC, AS0, AY files (their own Z80 code), the register dumps YM, VTX, AYC and PSG, TurboFM music TFC (two YM2203), SAM Coupé E-Tracker music (SAA1099), VGM and VGZ of the OPL chips (OPL3, OPL2, OPL), MIDI on a SoundFont.`
          : `Engine: the browser's own <audio> (${browser}).`,
        "Inside: nanomp3 (minimp3), xmrs and xmrsplayer, claxon, lewton (Vorbis), opus-pure (Opus), psg (Ayumi by Peter Sovietov), the PT3 player after Sergey Bulba (Volutar's C version), the ASC player after Sergey Bulba's Ay_Emul, the AAC code tables from PacketVideo's decoder (Apache-2.0), ymfm by Aaron Giles (the FM chips, BSD-3-Clause), SAASound by Dave Hooper and Simon Owen (the SAA1099, BSD-3-Clause), rustysynth by Nobuaki Tanaka (MIDI). SoundFonts: GeneralUser GS by S. Christian Collins, FluidR3 GM by Frank Wen (MIT).",
        ...(viz == null ? [] : [`Visualizer (M): milkviz${viz ? ` ${viz}` : ""} (Rust, WebAssembly, WebGL2), MilkDrop 1 and 2 presets after MilkDrop 2's code by Nullsoft (BSD-3-Clause); the textures' authors: milkviz/textures/sources.tsv.`]),
        `License: MIT. Source: ${HOME}`,
        "Ctrl+A or a click on the title opens and closes this; Esc closes it.",
      ],
    },
    ru: {
      title: "О плеере",
      lines: (engine, browser, viz) => [
        `Browser Player ${VERSION}: текстовый аудиоплеер в стиле DOS для веб-страниц, без зависимостей.`,
        engine
          ? `Движок: audiocore ${engine} (Rust, WebAssembly): MP3 (бесшовно), FLAC, WAV, DSD (DSF, DFF, DST), Ogg Vorbis и Opus, AAC (LC, HE-AAC v1 и v2; ADTS, M4A), трекерные модули MOD, XM, S3M, IT, AY-музыка ZX Spectrum PT3 (в том числе TurboSound), PT2, PT1, STC, ST3, ST1, STP, SQT, ASC, AS0, файлы AY (их собственный код Z80), дампы регистров YM, VTX, AYC и PSG, музыка TurboFM TFC (два YM2203), музыка E-Tracker для SAM Coupé (SAA1099), VGM и VGZ для чипов OPL (OPL3, OPL2, OPL), MIDI на SoundFont.`
          : `Движок: встроенный <audio> браузера (${browser}).`,
        "Внутри: nanomp3 (minimp3), xmrs и xmrsplayer, claxon, lewton (Vorbis), opus-pure (Opus), psg (Ayumi Петра Советова), плеер PT3 по Сергею Бульбе (C-версия Volutar), плеер ASC по Ay_Emul Сергея Бульбы, кодовые таблицы AAC из декодера PacketVideo (Apache-2.0), ymfm Аарона Джайлса (FM-чипы, BSD-3-Clause), SAASound Дейва Хупера и Саймона Оуэна (SAA1099, BSD-3-Clause), rustysynth Нобуаки Танаки (MIDI). SoundFont: GeneralUser GS С. Кристиана Коллинза, FluidR3 GM Фрэнка Вена (MIT).",
        ...(viz == null ? [] : [`Визуализатор (M): milkviz${viz ? ` ${viz}` : ""} (Rust, WebAssembly, WebGL2), пресеты MilkDrop 1 и 2 по коду MilkDrop 2 от Nullsoft (BSD-3-Clause); авторы текстур — milkviz/textures/sources.tsv.`]),
        `Лицензия: MIT. Исходники: ${HOME}`,
        "Ctrl+A или клик по заголовку открывают и закрывают это окно; Esc закрывает.",
      ],
    },
    uk: {
      title: "Про плеєр",
      lines: (engine, browser, viz) => [
        `Browser Player ${VERSION}: текстовий аудіоплеєр у стилі DOS для вебсторінок, без залежностей.`,
        engine
          ? `Рушій: audiocore ${engine} (Rust, WebAssembly): MP3 (безшовно), FLAC, WAV, DSD (DSF, DFF, DST), Ogg Vorbis і Opus, AAC (LC, HE-AAC v1 і v2; ADTS, M4A), трекерні модулі MOD, XM, S3M, IT, AY-музика ZX Spectrum PT3 (зокрема TurboSound), PT2, PT1, STC, ST3, ST1, STP, SQT, ASC, AS0, файли AY (їхній власний код Z80), дампи регістрів YM, VTX, AYC і PSG, музика TurboFM TFC (два YM2203), музика E-Tracker для SAM Coupé (SAA1099), VGM і VGZ для чипів OPL (OPL3, OPL2, OPL), MIDI на SoundFont.`
          : `Рушій: вбудований <audio> браузера (${browser}).`,
        "Усередині: nanomp3 (minimp3), xmrs і xmrsplayer, claxon, lewton (Vorbis), opus-pure (Opus), psg (Ayumi Петра Совєтова), плеєр PT3 за Сергієм Бульбою (C-версія Volutar), плеєр ASC за Ay_Emul Сергія Бульби, кодові таблиці AAC із декодера PacketVideo (Apache-2.0), ymfm Аарона Джайлса (FM-чипи, BSD-3-Clause), SAASound Дейва Гупера і Саймона Оуена (SAA1099, BSD-3-Clause), rustysynth Нобуакі Танаки (MIDI). SoundFont: GeneralUser GS С. Крістіана Коллінза, FluidR3 GM Френка Вена (MIT).",
        ...(viz == null ? [] : [`Візуалізатор (M): milkviz${viz ? ` ${viz}` : ""} (Rust, WebAssembly, WebGL2), пресети MilkDrop 1 і 2 за кодом MilkDrop 2 від Nullsoft (BSD-3-Clause); автори текстур — milkviz/textures/sources.tsv.`]),
        `Ліцензія: MIT. Сирці: ${HOME}`,
        "Ctrl+A або клік по заголовку відкривають і закривають це вікно; Esc закриває.",
      ],
    },
  };

  // The debug panel (I): what each module of the player uses, now and at most.
  const DEBUG = {
    en: {
      title: "Debug", head: ["Module", "CPU now/most", "Time now/most", "Memory"],
      window: "window", block: "block", frame: "frame", report: "report", analyzer: "analyzer",
      hidden: "hidden", off: "off", loading: "loading", none: "not used: <audio> plays", copy: "(analyzer's copy)", device: "(the device)",
      sound: "Sound", dropouts: "dropouts", latency: "output latency", waits: "waited for bytes",
      reserve: "Reserve", net: "Network", req: "request", got: "downloaded", reqs: "req",
      fps: "Frames a second", drawn: "the browser's frames", long: "Long tasks", longest: "longest",
      dev: "Device", sent: "sent to it", itself: "downloaded itself", vis: "its sound", drift: "analyzer offset", skips: "skips",
      also: "Also on the page", reset: "reset the maxima", over: "over",
      note: "CPU: the share of its thread — audiocore's the audio thread, the others' the page's. Now: the last second; most: since the page opened or R.",
      ms: "ms", mb: "MB", s: "s", perS: "/s",
    },
    ru: {
      title: "Отладка", head: ["Модуль", "ЦП сейч/макс", "Время сейч/макс", "Память"],
      window: "окно", block: "блок", frame: "кадр", report: "отчёт", analyzer: "анализатор",
      hidden: "скрыт", off: "выключен", loading: "загружается", none: "не используется: играет <audio>", copy: "(копия анализатора)", device: "(устройство)",
      sound: "Звук", dropouts: "провалы", latency: "задержка вывода", waits: "ждал байты",
      reserve: "Запас", net: "Сеть", req: "запрос", got: "скачано", reqs: "запр.",
      fps: "Кадров в секунду", drawn: "кадров браузера", long: "Долгие задачи", longest: "самая долгая",
      dev: "Устройство", sent: "отправлено ему", itself: "скачало само", vis: "его звук", drift: "сдвиг анализатора", skips: "пропуски",
      also: "Ещё на странице", reset: "сбросить максимумы", over: "за",
      note: "ЦП — доля своего потока: у audiocore аудиопотока, у остальных — потока страницы. Сейчас — последняя секунда, макс — с открытия страницы или R.",
      ms: "мс", mb: "МБ", s: "с", perS: "/с",
    },
    uk: {
      title: "Налагодження", head: ["Модуль", "ЦП зар/макс", "Час зар/макс", "Пам'ять"],
      window: "вікно", block: "блок", frame: "кадр", report: "звіт", analyzer: "аналізатор",
      hidden: "сховано", off: "вимкнено", loading: "завантажується", none: "не використовується: грає <audio>", copy: "(копія аналізатора)", device: "(пристрій)",
      sound: "Звук", dropouts: "провали", latency: "затримка виводу", waits: "чекав байти",
      reserve: "Запас", net: "Мережа", req: "запит", got: "завантажено", reqs: "зап.",
      fps: "Кадрів за секунду", drawn: "кадрів браузера", long: "Довгі задачі", longest: "найдовша",
      dev: "Пристрій", sent: "надіслано йому", itself: "завантажив сам", vis: "його звук", drift: "зсув аналізатора", skips: "пропуски",
      also: "Ще на сторінці", reset: "скинути максимуми", over: "за",
      note: "ЦП — частка свого потоку: в audiocore аудіопотоку, в інших — потоку сторінки. Зараз — остання секунда, макс — від відкриття сторінки або R.",
      ms: "мс", mb: "МБ", s: "с", perS: "/с",
    },
  };

  // What each analyzer mode shows (Shift+H), in the languages of the help.
  const VIZ_HELP = {
    en: {
      title: "Analyzer",
      spectrum: "The sound split into frequency bands, the lowest on the left, the highest on the right, spaced as the ear hears pitch. A bar is the loudness of its band in decibels; a segment hangs a moment at its recent peak.",
      bars: "The same bands as the spectrum, as solid bars in one gradient of the theme: a bar is the loudness of its band, the low notes on the left, the high on the right.",
      scope: "An oscilloscope: the waveform of the sound (both channels together), drawn in Braille dots and held still at a rising zero crossing. Its height follows the loudness, so quiet passages show too.",
      vu: "A VU meter: the loudness of the left (L) and right (R) channels, as RMS in decibels with a needle's rise and fall; the thin mark is the recent peak. The scale is in dB below full scale.",
      stars: "A starfield flying with the music: faster when it is louder, kicked forward by the bass. For the mood.",
      pattern: "The pattern playing, as its tracker shows it: rows top to bottom, the current one in the middle, the channels side by side. MOD and XM: note, instrument, the XM volume column, the effect with its code (A0F). AY music, as Vortex Tracker shows it: per row the envelope period and the noise, per channel note, sample, envelope shape (F: off), ornament, volume, then the effect: number, delay, parameter.",
      channels: "A bar per channel: how loud it is (a tracker module: the channel's peak in decibels; AY music: its volume, 0 to 15, an envelope at a fixed high level), the thin mark the recent peak; a new note flashes the bar. Beside it the channel with its note and instrument (AY: the letter, the note and volume from the chip).",
      piano: "AY music on a keyboard of 8 octaves, C1 to B8: each channel's note lit in its own color, brighter the louder; an envelope played as a tone (a \"buzzer\" bass) lights the note of its cycle. Above, the channels' notes and volumes (E: the envelope); below, the octaves.",
      registers: "The AY chip's 14 registers in hex, the ones just changed bright: R0-R5 the tone periods of A, B, C, R6 the noise, R7 the mixer, R8-RA the volumes, RB-RC the envelope period, RD its shape. Per channel its note, tone period, volume (striped: the envelope), the mixer: T tone, N noise, E envelope; a new note flashes the bar. Below, the noise period and the envelope's period and shape.",
    },
    ru: {
      title: "Анализатор",
      spectrum: "Звук, разложенный на полосы частот: самые низкие слева, самые высокие справа, с шагом, как ухо слышит высоту. Столбик — громкость своей полосы в децибелах; сегмент над ним ненадолго задерживается на недавнем пике.",
      bars: "Те же полосы, что у спектра, сплошными столбиками в одном градиенте темы: столбик — громкость своей полосы, низкие ноты слева, высокие справа.",
      scope: "Осциллограф: форма звуковой волны (оба канала вместе) точками Брайля, остановленная на переходе через ноль вверх. Высота подстраивается под громкость, так что видно и тихие места.",
      vu: "VU-метр: громкость левого (L) и правого (R) каналов — среднеквадратичная, в децибелах, со стрелочной инерцией; тонкая метка — недавний пик. Шкала — в дБ ниже полной.",
      stars: "Звёздное поле, летящее под музыку: громче — быстрее, бас толкает вперёд. Для настроения.",
      pattern: "Играющий паттерн, как его показывает трекер: строки сверху вниз, текущая посередине, каналы рядом. MOD и XM: нота, инструмент, колонка громкости XM, эффект с исходным кодом (A0F). AY-музыка — как в Vortex Tracker: на строку период огибающей и шум, на канал нота, сэмпл, форма огибающей (F — выключена), орнамент, громкость, затем эффект: номер, задержка, параметр.",
      channels: "Полоса на канал: насколько он громкий (трекерный модуль — пик канала в децибелах; AY-музыка — громкость от 0 до 15, огибающая — постоянный высокий уровень), тонкая метка — недавний пик; новая нота подсвечивает полосу. Рядом канал с нотой и инструментом (у AY — буква, нота и громкость из чипа).",
      piano: "AY-музыка на клавиатуре в 8 октав, от C1 до B8: нота каждого канала горит своим цветом, ярче — громче; огибающая, звучащая как тон («бузер»-бас), подсвечивает ноту своего цикла. Сверху ноты и громкости каналов (E — огибающая), снизу октавы.",
      registers: "14 регистров чипа AY в шестнадцатеричном виде, только что изменённые — ярко: R0-R5 периоды тона A, B, C, R6 шум, R7 микшер, R8-RA громкости, RB-RC период огибающей, RD её форма. По каналам нота, период тона, громкость (штриховка — огибающая), микшер: T тон, N шум, E огибающая; новая нота подсвечивает полосу. Внизу период шума, период и форма огибающей.",
    },
    uk: {
      title: "Аналізатор",
      spectrum: "Звук, розкладений на смуги частот: найнижчі ліворуч, найвищі праворуч, з кроком, як вухо чує висоту. Стовпчик — гучність своєї смуги в децибелах; сегмент над ним ненадовго затримується на недавньому піку.",
      bars: "Ті самі смуги, що й у спектра, суцільними стовпчиками в одному градієнті теми: стовпчик — гучність своєї смуги, низькі ноти ліворуч, високі праворуч.",
      scope: "Осцилограф: форма звукової хвилі (обидва канали разом) точками Брайля, зупинена на переході через нуль угору. Висота підлаштовується під гучність, тож видно й тихі місця.",
      vu: "VU-метр: гучність лівого (L) і правого (R) каналів — середньоквадратична, у децибелах, зі стрілковою інерцією; тонка мітка — недавній пік. Шкала — в дБ нижче повної.",
      stars: "Зоряне поле, що летить під музику: гучніше — швидше, бас штовхає вперед. Для настрою.",
      pattern: "Патерн, що грає, як його показує трекер: рядки згори вниз, поточний посередині, канали поруч. MOD і XM: нота, інструмент, колонка гучності XM, ефект із вихідним кодом (A0F). AY-музика — як у Vortex Tracker: на рядок період обвідної і шум, на канал нота, семпл, форма обвідної (F — вимкнена), орнамент, гучність, далі ефект: номер, затримка, параметр.",
      channels: "Смуга на канал: наскільки він гучний (трекерний модуль — пік каналу в децибелах; AY-музика — гучність від 0 до 15, обвідна — постійний високий рівень), тонка мітка — недавній пік; нова нота підсвічує смугу. Поруч канал із нотою та інструментом (в AY — літера, нота і гучність із чипа).",
      piano: "AY-музика на клавіатурі у 8 октав, від C1 до B8: нота кожного каналу світиться своїм кольором, яскравіше — гучніше; обвідна, що звучить як тон («бузер»-бас), підсвічує ноту свого циклу. Згори ноти й гучності каналів (E — обвідна), знизу октави.",
      registers: "14 регістрів чипа AY у шістнадцятковому вигляді, щойно змінені — яскраво: R0-R5 періоди тону A, B, C, R6 шум, R7 мікшер, R8-RA гучності, RB-RC період обвідної, RD її форма. По каналах нота, період тону, гучність (штрихування — обвідна), мікшер: T тон, N шум, E обвідна; нова нота підсвічує смугу. Унизу період шуму, період і форма обвідної.",
    },
  };
  HELP.ua = HELP.uk;                    // the country code is a common mistake for the language
  // The O key options, in the page's language.
  const OPTIONS = {
    en: { title: "Options", font: "MIDI SoundFont", machine: "AY machine", chip: "AY chip", stereo: "AY stereo", gapless: "Gapless playback", spectrum: "Analyzer", mode: "Analyzer mode", theme: "Analyzer theme", fps: "Analyzer frame rate", fpsUnit: "fps", fpsScreen: "the screen's", fullscreen: "Full screen on open", look: "Window", cover: "Cover", keymap: "Keys", keymaps: { mpv: "mpv", classic: "classic" },
      output: "Output", outDevice: "Device", system: "system default", device: "a device", list: "Enter: list the devices", listAsk: "the browser's devices…", gone: "not connected",
      cast: "Play on", castPick: "Enter: Chromecast / AirPlay", casting: "the device", castNo: "not in this browser",
      castFail: "The device couldn't play this file. Files of closed sections need a sign-in, which a device can't do yet.",
      castSkip: "This file is for the player only (the device can't play it): it plays here.",
      sinkDsd: "DSD", dsdModes: { "": "auto", native: "native", dop: "DoP", pcm: "off (→ PCM)" },
      sinkPcm: "DSD → PCM", pcmMax: "max", sinkUnused: "not in use",
      resample: "Resampler", resamples: { best: "best", high: "high", fast: "fast", never: "off" },
      resampleList: { best: "best: 170 dB, flat to 95%", high: "high: 120 dB, 90% (a third of the CPU)", fast: "fast: 90 dB, 80% (a seventh)", never: "off: bit-perfect only" },
      resampleNone: "bit-perfect", resampleRates: "{from}→{to} kHz",
      signal: "Reception", noSignal: "no signal", signalOf: "{n} of 5, SNR {snr} dB", signalErr: "in {w} s {au} frames lost, {rs} not corrected", signalClean: "no errors in {w} s",
      sinkFilter: "DSD filter", dsdFilters: { "": "auto", sharp: "sharp", soft: "soft roll-off" },
      sinkPhase: "DSD phase", dsdPhases: { "": "auto", linear: "linear", minimum: "minimum" },
      sinkBand: "DSD band", dsdBands: { "": "auto", normal: "normal", wide: "wide (176.4 kHz+, DSD128+)" },
      sinkAuto: "auto", sinkOutGone: "{name}: the output picked is not there now: it plays where the device plays by itself.",
      sinkTaken: "{name}: another player plays there now. Press play to take it back.",
      sinkStopped: "{name}: stopped from another player. Press play to go on.",
      sinkLost: "{name} is not answering: the sound plays here, in the browser. Pick it in Options (O) again to retry.",
      goneTitle: "Playback",
      goneSignIn: "Your session has ended: sign in again (here or in another tab) and the track goes on by itself.",
      goneLimit: "The limit of files or data for now is reached: the player is paused. Try again later.",
      goneSection: "This section is no longer open to you: the player is closed.",
      goneFile: "The file of “{name}” is not on the site any more: the next track plays.",
      goneMany: "Three tracks in a row could not be had: the player stopped.",
      sinkDenied: "{name} refused the connection: its token in the quasar-sink extension is not the device's.",
      sinkLanDenied: "{name} no longer takes the key it gave: find it again on quasar-sink's page (its icon › “Sites and devices…”).",
      sinkHere: "quasar-sink here", sinkConnect: "connect", sinkConnected: "connected", sinkConnecting: "connecting…",
      sinkPairOk: "{name} is connected: the music plays there now (Options › Output).",
      sinkPairDown: "quasar-sink on this computer did not answer: it isn't running, it is older than 0.16.0, or the browser hasn't let this site reach apps on this computer (the icon left of the address).",
      sinkPairBlocked: "The browser blocks this site from apps on this computer: the icon left of the address › allow apps on this device, then connect again.",
      sinkDirectDenied: "{name} no longer takes this site's key (removed on quasar-sink's page?): connect again (Options › Output › quasar-sink here).",
      sinkSkip: "{name} doesn't play this kind of file: it plays here, in the browser.",
      sinkFetch: "Files to the device", sinkItself: "it downloads", sinkBrowser: "via the browser", sinkVis: "Analyzer sound", sinkVisAuto: "as the files", sinkVisDevice: "from the device", sinkVisLocal: "in the browser", sinkVisNone: "(empty: files go direct)",
      plugin: "Plugin", panel: "Plugin panel", view: "Plugin view", views: ["in the window", "page background", "full screen"], none: "none", plugFail: "the plugin did not start",
      on: "on", off: "off", shown: "shown", hidden: "hidden", na: "not available",
      keys: "↑↓ select   ←→ Space change   Enter list   O Esc close", keysSub: "↑↓ select   ←→ Space change   Enter list   Esc back", zx: "ZX Spectrum" },
    ru: { title: "Настройки", font: "SoundFont для MIDI", machine: "Машина для AY", chip: "Чип AY", stereo: "Стерео AY", gapless: "Бесшовное воспроизведение", spectrum: "Анализатор", mode: "Режим анализатора", theme: "Тема анализатора", fps: "Кадры анализатора", fpsUnit: "в секунду", fpsScreen: "как у экрана", fullscreen: "Открывать на весь экран", look: "Окно", cover: "Обложка", keymap: "Клавиши", keymaps: { mpv: "mpv", classic: "классические" },
      output: "Выход", outDevice: "Устройство", system: "по умолчанию в системе", device: "устройство", list: "Enter: список устройств", listAsk: "устройства браузера…", gone: "не подключено",
      cast: "Играть на", castPick: "Enter: Chromecast / AirPlay", casting: "устройстве", castNo: "нет в этом браузере",
      castFail: "Устройство не смогло сыграть этот файл. Файлам закрытых разделов нужен вход, а устройство пока так не умеет.",
      castSkip: "Этот файл играет только сам плеер (устройство его не сыграет): он звучит здесь.",
      sinkDsd: "DSD", dsdModes: { "": "авто", native: "native", dop: "DoP", pcm: "выкл. (→ PCM)" },
      sinkPcm: "DSD → PCM", pcmMax: "макс.", sinkUnused: "не используется",
      resample: "Пересчёт частоты", resamples: { best: "лучший", high: "высокий", fast: "быстрый", never: "выкл." },
      resampleList: { best: "лучший: 170 дБ, ровно до 95%", high: "высокий: 120 дБ, 90% (треть ЦП)", fast: "быстрый: 90 дБ, 80% (седьмая часть)", never: "выкл.: только бит в бит" },
      resampleNone: "бит в бит", resampleRates: "{from}→{to} кГц",
      signal: "Приём", noSignal: "нет сигнала", signalOf: "{n} из 5, SNR {snr} дБ", signalErr: "за {w} с потеряно кадров {au}, не исправлено {rs}", signalClean: "за {w} с без ошибок",
      sinkFilter: "DSD фильтр", dsdFilters: { "": "авто", sharp: "резкий", soft: "мягкий спад" },
      sinkPhase: "DSD фаза", dsdPhases: { "": "авто", linear: "линейная", minimum: "минимальная" },
      sinkBand: "DSD полоса", dsdBands: { "": "авто", normal: "обычная", wide: "широкая (от 176,4 кГц, DSD128+)" },
      sinkAuto: "авто", sinkOutGone: "{name}: выбранного выхода сейчас нет — играет там, где устройство играет само.",
      sinkTaken: "{name}: там теперь играет другой плеер. Чтобы вернуть, нажмите «играть».",
      sinkStopped: "{name}: остановлено с другого плеера. Чтобы продолжить, нажмите «играть».",
      sinkLost: "{name} не отвечает: звук играет здесь, в браузере. Чтобы попробовать снова, выберите его в настройках (O).",
      goneTitle: "Воспроизведение",
      goneSignIn: "Сессия закончилась: войдите снова (здесь или в другой вкладке), и трек продолжится сам.",
      goneLimit: "Лимит файлов или трафика на сейчас исчерпан: плеер на паузе. Попробуйте позже.",
      goneSection: "Этот раздел вам больше не доступен: плеер закрыт.",
      goneFile: "Файла «{name}» на сайте больше нет: играет следующий трек.",
      goneMany: "Три трека подряд не открылись: плеер остановлен.",
      sinkDenied: "{name} не пустил: токен в расширении quasar-sink не тот, что на устройстве.",
      sinkLanDenied: "{name} больше не принимает выданный ключ: найдите его снова на странице quasar-sink (его значок › «Сайты и устройства…»).",
      sinkHere: "quasar-sink здесь", sinkConnect: "подключить", sinkConnected: "подключён", sinkConnecting: "подключаю…",
      sinkPairOk: "{name} подключён: музыка теперь играет там (Настройки › Выход).",
      sinkPairDown: "quasar-sink на этом компьютере не ответил: он не запущен, старше 0.16.0, или браузер не разрешил сайту доступ к приложениям этого компьютера (значок слева от адреса).",
      sinkPairBlocked: "Браузер не пускает этот сайт к приложениям этого компьютера: значок слева от адреса › разрешить приложения на устройстве, потом подключите снова.",
      sinkDirectDenied: "{name} больше не принимает ключ этого сайта (убран на странице quasar-sink?): подключите снова (Настройки › Выход › quasar-sink здесь).",
      sinkSkip: "{name} не играет такие файлы: этот звучит здесь, в браузере.",
      sinkFetch: "Файлы на устройство", sinkItself: "качает само", sinkBrowser: "через браузер", sinkVis: "Звук анализатора", sinkVisAuto: "как файлы", sinkVisDevice: "с устройства", sinkVisLocal: "в браузере", sinkVisNone: "(пусто: файлы мимо)",
      plugin: "Плагин", panel: "Панель плагина", view: "Вид плагина", views: ["в окне", "фон страницы", "весь экран"], none: "нет", plugFail: "плагин не запустился",
      on: "вкл", off: "выкл", shown: "показан", hidden: "скрыт", na: "недоступно",
      keys: "↑↓ выбор   ←→ пробел изменить   Enter список   O Esc закрыть", keysSub: "↑↓ выбор   ←→ пробел изменить   Enter список   Esc назад", zx: "ZX Spectrum" },
    uk: { title: "Налаштування", font: "SoundFont для MIDI", machine: "Машина для AY", chip: "Чип AY", stereo: "Стерео AY", gapless: "Безшовне відтворення", spectrum: "Аналізатор", mode: "Режим аналізатора", theme: "Тема аналізатора", fps: "Кадри аналізатора", fpsUnit: "на секунду", fpsScreen: "як у екрана", fullscreen: "Відкривати на весь екран", look: "Вікно", cover: "Обкладинка", keymap: "Клавіші", keymaps: { mpv: "mpv", classic: "класичні" },
      output: "Вихід", outDevice: "Пристрій", system: "типовий у системі", device: "пристрій", list: "Enter: список пристроїв", listAsk: "пристрої браузера…", gone: "не підключено",
      cast: "Грати на", castPick: "Enter: Chromecast / AirPlay", casting: "пристрої", castNo: "немає в цьому браузері",
      castFail: "Пристрій не зміг зіграти цей файл. Файлам закритих розділів потрібен вхід, а пристрій поки так не вміє.",
      castSkip: "Цей файл грає лише сам плеєр (пристрій його не зіграє): він звучить тут.",
      sinkDsd: "DSD", dsdModes: { "": "авто", native: "native", dop: "DoP", pcm: "вимк. (→ PCM)" },
      sinkPcm: "DSD → PCM", pcmMax: "макс.", sinkUnused: "не використовується",
      resample: "Перерахунок частоти", resamples: { best: "найкращий", high: "високий", fast: "швидкий", never: "вимк." },
      resampleList: { best: "найкращий: 170 дБ, рівно до 95%", high: "високий: 120 дБ, 90% (третина ЦП)", fast: "швидкий: 90 дБ, 80% (сьома частина)", never: "вимк.: лише біт у біт" },
      resampleNone: "біт у біт", resampleRates: "{from}→{to} кГц",
      signal: "Прийом", noSignal: "немає сигналу", signalOf: "{n} з 5, SNR {snr} дБ", signalErr: "за {w} с втрачено кадрів {au}, не виправлено {rs}", signalClean: "за {w} с без помилок",
      sinkFilter: "DSD фільтр", dsdFilters: { "": "авто", sharp: "різкий", soft: "м'який спад" },
      sinkPhase: "DSD фаза", dsdPhases: { "": "авто", linear: "лінійна", minimum: "мінімальна" },
      sinkBand: "DSD смуга", dsdBands: { "": "авто", normal: "звичайна", wide: "широка (від 176,4 кГц, DSD128+)" },
      sinkAuto: "авто", sinkOutGone: "{name}: вибраного виходу зараз немає — грає там, де пристрій грає сам.",
      sinkTaken: "{name}: там тепер грає інший плеєр. Щоб повернути, натисніть «грати».",
      sinkStopped: "{name}: зупинено з іншого плеєра. Щоб продовжити, натисніть «грати».",
      sinkLost: "{name} не відповідає: звук грає тут, у браузері. Щоб спробувати знову, виберіть його в налаштуваннях (O).",
      goneTitle: "Відтворення",
      goneSignIn: "Сесія закінчилася: увійдіть знову (тут або в іншій вкладці), і трек продовжиться сам.",
      goneLimit: "Ліміт файлів або трафіку на зараз вичерпано: плеєр на паузі. Спробуйте пізніше.",
      goneSection: "Цей розділ вам більше не доступний: плеєр закрито.",
      goneFile: "Файлу «{name}» на сайті більше немає: грає наступний трек.",
      goneMany: "Три треки поспіль не відкрилися: плеєр зупинено.",
      sinkDenied: "{name} не пустив: токен у розширенні quasar-sink не той, що на пристрої.",
      sinkLanDenied: "{name} більше не приймає виданий ключ: знайдіть його знову на сторінці quasar-sink (його значок › «Сайти та пристрої…»).",
      sinkHere: "quasar-sink тут", sinkConnect: "підключити", sinkConnected: "підключено", sinkConnecting: "підключаю…",
      sinkPairOk: "{name} підключено: музика тепер грає там (Налаштування › Вихід).",
      sinkPairDown: "quasar-sink на цьому комп'ютері не відповів: його не запущено, він старший за 0.16.0, або браузер не дозволив сайту доступ до застосунків цього комп'ютера (значок ліворуч від адреси).",
      sinkPairBlocked: "Браузер не пускає цей сайт до застосунків цього комп'ютера: значок ліворуч від адреси › дозволити застосунки на пристрої, потім підключіть знову.",
      sinkDirectDenied: "{name} більше не приймає ключ цього сайту (прибрано на сторінці quasar-sink?): підключіть знову (Налаштування › Вихід › quasar-sink тут).",
      sinkSkip: "{name} не грає такі файли: цей звучить тут, у браузері.",
      sinkFetch: "Файли на пристрій", sinkItself: "качає сам", sinkBrowser: "через браузер", sinkVis: "Звук аналізатора", sinkVisAuto: "як файли", sinkVisDevice: "з пристрою", sinkVisLocal: "у браузері", sinkVisNone: "(порожньо: файли повз)",
      plugin: "Плагін", panel: "Панель плагіна", view: "Вид плагіна", views: ["у вікні", "тло сторінки", "весь екран"], none: "немає", plugFail: "плагін не запустився",
      on: "увімк", off: "вимк", shown: "показано", hidden: "приховано", na: "недоступно",
      keys: "↑↓ вибір   ←→ пробіл змінити   Enter список   O Esc закрити", keysSub: "↑↓ вибір   ←→ пробіл змінити   Enter список   Esc назад", zx: "ZX Spectrum" },
  };
  OPTIONS.ua = OPTIONS.uk;
  // The window's looks, switched in the options: the grey DOS window, or dark neon glass
  // over the page (blurred behind it): a tint over a translucent dark, the frame and the
  // title bar in the edge's colour (mixed into the dark: opaque, so where the box-drawing
  // glyphs overlap no darker spots show), a glow around the window (classes .tp-dark and
  // .tp-look-<id>, their CSS made from this list).
  const LOOKS = [
    { id: "grey", name: "Grey" },
    { id: "synthwave", name: "Synthwave", tint: "linear-gradient(135deg, rgb(255 43 214 / .14), rgb(123 43 255 / .14))",
      base: "8 0 20", alpha: .54, glow: "rgb(255 43 214 / .45)", edge: "255 43 214", edgeAlpha: .6 },
    { id: "cyberpunk", name: "Cyberpunk", tint: "linear-gradient(135deg, rgb(0 240 255 / .12), rgb(0 102 255 / .12))",
      base: "0 6 14", alpha: .56, glow: "rgb(0 240 255 / .45)", edge: "0 240 255", edgeAlpha: .6 },
    { id: "acid", name: "Acid", tint: "linear-gradient(rgb(57 255 20 / .08), rgb(57 255 20 / .08))",
      base: "0 10 4", alpha: .58, glow: "rgb(57 255 20 / .4)", edge: "57 255 20", edgeAlpha: .55 },
    { id: "sunset", name: "Sunset", tint: "linear-gradient(135deg, rgb(255 46 136 / .14), rgb(255 140 40 / .1))",
      base: "14 0 8", alpha: .56, glow: "rgb(255 94 58 / .45)", edge: "255 94 58", edgeAlpha: .6 },
    { id: "midnight", name: "Midnight", tint: "radial-gradient(circle at 50% 50%, rgb(140 60 255 / .18), transparent 70%)",
      base: "4 0 12", alpha: .62, glow: "rgb(140 60 255 / .35)", edge: "140 60 255", edgeAlpha: .5 },
    { id: "edge", name: "Black edge", tint: "", base: "0 0 0", alpha: .66,
      glow: "rgb(255 43 214 / .5)", edge: "255 43 214", edgeAlpha: .7 },
  ];
  // the analyzer's frame rates in the options (0: each frame of the screen)
  const FPS_STEPS = [20, 30, 60, 0];
  // the look that was "night" before the neon ones (a kept cookie or option)
  const LOOK_ALIASES = { night: "midnight" };
  const lookCss = LOOKS.filter((l) => l.base).map((l) => {
    const over = l.tint ? `${l.tint}, ` : "";
    const edge = `color-mix(in srgb, rgb(${l.edge}) ${Math.round(l.edgeAlpha * 100)}%, rgb(${l.base}))`;
    return `.tp-overlay.tp-look-${l.id}, .tp-mini.tp-look-${l.id} { --tp-bg: ${over}rgb(${l.base} / ${l.alpha}); --tp-solid: ${over}rgb(${l.base});
  --tp-frame: ${edge}; --tp-title-bg: ${edge}; --tp-glow: ${l.glow}; }`;
  }).join("\n");
  // Words of `text` in lines of at most `n` characters.
  const wrap = (text, n) => text.split(" ").reduce((lines, w) => {
    const last = lines[lines.length - 1];
    if (last && (last + " " + w).length <= n) lines[lines.length - 1] = last + " " + w;
    else lines.push(w.length > n ? fit(w, n) : w);
    return lines;
  }, []);

  // The analyzer's modes, switched with V (Shift+V back). All are as high as the
  // spectrum (its thin LED lines plus padding), so switching never moves the window. The
  // LED spectrum packs `spectrumRows` thin lines; the other modes draw `rows` full lines
  // with no padding, their line height made to fill the same box (about 0.92–1.05em,
  // within the frame's "║": taller lines would leave gaps in the frame).
  const VISUALIZERS = [
    { id: "spectrum", name: "Spectrum", rows: 0 },
    { id: "bars", name: "Bars", rows: 8 },
    { id: "scope", name: "Scope", rows: 8 },
    { id: "vu", name: "VU", rows: 8 },
    { id: "stars", name: "Stars", rows: 8 },
    // tracker modules (MOD, XM, S3M, IT) and AY music only, through the engine: what they
    // play, as a tracker shows it
    { id: "pattern", name: "Pattern", rows: 8, only: ["tracker", "ay"] },
    { id: "channels", name: "Channels", rows: 8, only: ["tracker", "ay"] },
    // AY music only: the chips' registers, frame by frame
    { id: "piano", name: "Piano", rows: 8, only: ["ay"] },
    { id: "registers", name: "Registers", rows: 8, only: ["ay"] },
  ];
  // whether a mode shows for this kind of music ("tracker", "ay", "" for the rest)
  const fits = (v, kind) => !v.only || v.only.includes(kind);

  // Color themes of the spectrum analyzer, switched with T (Shift+T back). A theme
  // colors each line of segments by its height f (0 at the bottom .. 1 at the top):
  // either stepped bands or a gradient through the given colors, bottom to top. The
  // window's gray background is the same in all of them, so no near-white tops.
  const gradient = (...stops) => (f) => {
    const rgb = stops.map((h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)));
    const x = f * (rgb.length - 1), i = Math.min(Math.floor(x), rgb.length - 2), k = x - i;
    return "#" + rgb[i].map((a, j) => Math.round(a + (rgb[i + 1][j] - a) * k)
      .toString(16).padStart(2, "0")).join("");
  };
  const THEMES = [
    // the LED meter of hi-fi decks and Winamp: green, yellow, red (CSS variables)
    { id: "classic", name: "Classic", color: (f) => f > 0.8 ? "var(--tp-spec-high, #d22)"
      : f > 0.5 ? "var(--tp-spec-mid, #cc0)" : "var(--tp-spec-low, #1a1)" },
    { id: "fire", name: "Fire", color: gradient("#770000", "#cc0000", "#ff4400", "#ff9900", "#ffee00") },
    { id: "ice", name: "Ice", color: gradient("#001155", "#0044aa", "#0088dd", "#00bbff", "#00eeee") },
    { id: "rainbow", name: "Rainbow", color: (f) => `hsl(${Math.round(270 * (1 - f))} 90% 45%)` },
    { id: "matrix", name: "Matrix", color: gradient("#003300", "#006600", "#00aa00", "#00dd00", "#22ff22") },
    { id: "amber", name: "Amber", color: gradient("#663300", "#994400", "#cc7700", "#ffaa00", "#ffcc00") },
    { id: "synthwave", name: "Synthwave", color: gradient("#330088", "#7700cc", "#cc00cc", "#ff0088", "#00dddd") },
  ];

  // A live station's signal (radiod's level, 0 to 5): the bars, and the colour of all its
  // lit ones by the level, warm and muted (--tp-sig-<level> to change them)
  const SIG_BARS = "▂▃▄▆█";
  const SIG_COLORS = ["", "#954B3A", "#A96534", "#B0853A", "#8F8C3A", "#6F8F45"];
  // how often it is asked while the station plays and is seen
  const SIG_EVERY = 3000;
  // … and while neither the window nor the bar is seen: only its text, for the system
  const SAID_EVERY = 15000;

  // Look of the window. Every color and the font can be changed with CSS variables
  // (--tp-*) on :root or on .tp-overlay, without touching this file.
  const CSS = `
.tp-overlay { position: fixed; inset: 0; z-index: var(--tp-z, 1000); display: flex;
  justify-content: center; align-items: center; padding: 1rem; background: var(--tp-backdrop, rgb(0 0 0 / .55));
  -webkit-text-size-adjust: 100%; text-size-adjust: 100%; }
/* author display:flex would otherwise override the hidden attribute */
.tp-overlay[hidden] { display: none; }
/* a touch screen: the window alone on a black screen, its font fitted to it; no
   double-tap zoom */
.tp-overlay.tp-touch { padding: .5rem; touch-action: manipulation; background: var(--tp-screen, #000); }
/* full screen (F): the window on black, clear of a notch */
.tp-overlay:fullscreen { padding: max(.5rem, env(safe-area-inset-top, 0)) max(.5rem, env(safe-area-inset-right, 0))
  max(.5rem, env(safe-area-inset-bottom, 0)) max(.5rem, env(safe-area-inset-left, 0)); background: var(--tp-screen, #000); }
/* detached (D): the window alone fills its own small window, the font fitted to it */
.tp-overlay.tp-pip { position: fixed; padding: 0; background: var(--tp-bg, #aaa); }
/* the dark looks: a translucent tinted window, the page blurred behind it, a glow around
   it; their own colours (they win over the page's --tp-* variables, which
   are for the grey window); each look's tint and edge below */
.tp-overlay.tp-dark, .tp-mini.tp-dark { --tp-backdrop: rgb(0 0 0 / .45); --tp-label: #8ab4ff; --tp-value: #ffd23f; --tp-title: #0b0d14; --tp-help: #9aa0aa; }
.tp-overlay.tp-dark .tp-win, .tp-mini.tp-dark .tp-win { -webkit-backdrop-filter: blur(var(--tp-blur, 6px)) saturate(1.3);
  backdrop-filter: blur(var(--tp-blur, 6px)) saturate(1.3);
  box-shadow: 0 0 24px var(--tp-glow); }
/* detached there is no page behind: the same tint over an opaque dark */
.tp-overlay.tp-dark.tp-pip, .tp-overlay.tp-dark.tp-pip .tp-win { background: var(--tp-solid); }
${lookCss}
.tp-win .tp-pipbtn { cursor: pointer; }
.tp-win .tp-cell { display: inline-block; width: 1ch; text-align: center; overflow: hidden; vertical-align: top; height: 1lh; }
/* the title buttons: three cells of one column each ([, the glyph, ]; the cell's ch is the
   window's, whatever font the glyph has); in each a point on the baseline at its middle,
   the glyph drawn from it and placed by inkFit (a transform in em) */
.tp-win .tp-bcell { display: inline-block; width: 1ch; text-align: center; }
.tp-win .tp-ink { display: inline-block; width: 0; line-height: 0; white-space: pre; text-align: left; transform-origin: 0 0; }
/* the triangle of the marks' font (solid, as the window's other marks); the gear of the
   symbols' font, a line drawing (no other font of the page has it; a system's may draw it
   as a colour emoji) */
.tp-win .tp-ink[data-ink="fold"] { font-family: var(--tp-mark-font, "JetBrains Mono Box", "JetBrains Mono", "DejaVu Sans Mono", monospace); }
.tp-win .tp-ink[data-ink="gear"], .tp-win .tp-ink[data-ink="star"] { font-family: var(--tp-braille-font, "Noto Sans Symbols 2", "DejaVu Sans Mono", "DejaVu Sans", sans-serif);
  font-weight: normal; }
/* a favourite: its star filled and lit (the hover's colours win) */
.tp-win .tp-starred:not(:hover) .tp-ink[data-ink="star"] { color: var(--tp-value, #ff5); }
/* a live station's signal: its bars of the marks' font (lower blocks), each in its cell,
   narrowed to leave a little gap and as tall as the brackets (inkFit); one colour for all
   lit bars by the level, warm and muted, the others dim */
.tp-win .tp-ink[data-ink="bar"] { font-family: var(--tp-mark-font, "JetBrains Mono Box", "JetBrains Mono", "DejaVu Sans Mono", monospace);
  color: var(--tp-sig-dim, #8c8c8c); }
.tp-dark .tp-win .tp-ink[data-ink="bar"] { color: var(--tp-sig-dim-dark, #4a4a4a); }
.tp-win .tp-sig .tp-ink.tp-lit { color: var(--tp-sig-now); }
.tp-win .tp-pipbtn:hover, .tp-win .tp-pipbtn.tp-on { background: var(--tp-title-bg, #fff); color: var(--tp-title, #555); }
.tp-win { margin: 0; padding: .5lh 1ch; background: var(--tp-bg, #aaa); color: var(--tp-label, #00a);
  user-select: none; font: bold var(--tp-font-size, min(16px, calc((100vw - 2rem) / 46))) / normal
  var(--tp-font, "DejaVu Sans Mono", Menlo, Consolas, "Liberation Mono", monospace); }
.tp-win:focus { outline: none; }
/* a row's choices listed (Enter, a click on the row): a frame over the window under the
   row, opaque in every look */
.tp-overlay .tp-win.tp-drop { position: absolute; z-index: 2; margin: 0; padding: 0;
  background: var(--tp-solid, var(--tp-bg, #aaa)); box-shadow: 0 .4rem 1.2rem rgb(0 0 0 / .6); }
.tp-drop .tp-dropi { cursor: pointer; color: var(--tp-value, #ff5); }
.tp-drop .tp-dropi.tp-at { background: var(--tp-title-bg, #fff); color: var(--tp-title, #555); }
/* a message's button */
.tp-win .tp-ok { color: var(--tp-value, #ff5); cursor: pointer; }
.tp-win .tp-ok:focus, .tp-win .tp-ok:hover { background: var(--tp-title-bg, #fff); color: var(--tp-title, #555); outline: none; }
/* a message is a few lines: its window as wide as its text, not the player's width */
.tp-overlay.tp-message { z-index: calc(var(--tp-z, 1000) + 1); }
.tp-win .tp-fr { color: var(--tp-frame, #fff); font-weight: normal; }
/* a wide character (CJK and the like): exactly two columns, so the frame stays put */
.tp-win .tp-w { display: inline-block; width: 2ch; text-align: center; }
.tp-win .tp-ttl { background: var(--tp-title-bg, #fff); color: var(--tp-title, #555); }
.tp-win .tp-va { color: var(--tp-value, #ff5); }
.tp-win .tp-help { color: var(--tp-help, #000); }
/* the key hints and the panels' titles and rows are buttons as well */
.tp-win [data-key], .tp-win [data-opt] { cursor: pointer; }
/* under the mouse a hint's key (not its label) is lit as the picked option is */
.tp-win [data-key]:hover .tp-k { background: var(--tp-title-bg, #fff); color: var(--tp-title, #555); }
.tp-win .tp-slider { cursor: pointer; touch-action: none; }
/* the state glyph may come from a fallback font with a taller line (Menlo lacks
   some of these): keep it out of the line height, or the window jumps on pause */
.tp-win .tp-st { line-height: 0; }
/* the play/pause mark: one column, out of the line height, on the digits' baseline (an
   inline block's baseline is its line's), drawn in fonts the page has, not the system's
   (Menlo drew ► low and Braille with rings for the unlit dots), solid (thin lines caught
   the eye): ▶ sits where the digits do, as wide as high: narrowed to an even (equilateral)
   triangle; the pause is "▌▐" (two bars, a cell between them) halved both ways into one
   column, about the middle of the line (the box of a line 0 high is there): the
   triangle's height; the snake in the analyzer's Braille font, raised dots only */
.tp-win .tp-mark { display: inline-block; width: 1ch; line-height: 0; }
.tp-win .tp-mark > span {
  font-family: var(--tp-mark-font, "JetBrains Mono Box", "JetBrains Mono", "DejaVu Sans Mono", monospace); }
.tp-win .tp-mark > .tp-pl { display: inline-block; transform: scaleX(0.866); }
/* every other triangle of the window and the bar as that one (tri() in the script) */
.tp-win .tp-tri { display: inline-block; width: 1ch; line-height: 0; text-align: center;
  font-family: var(--tp-mark-font, "JetBrains Mono Box", "JetBrains Mono", "DejaVu Sans Mono", monospace); }
.tp-win .tp-tri-h { transform: scaleX(0.866); }
.tp-win .tp-tri-v { transform: scaleY(0.866); }
.tp-win .tp-mark > .tp-pa {
  display: inline-block; margin-right: -1ch; transform: scale(0.5); transform-origin: 0 50%; }
.tp-win .tp-mark > .tp-sn {
  font-family: var(--tp-braille-font, "Noto Sans Symbols 2", "DejaVu Sans Mono", "DejaVu Sans", sans-serif);
  display: inline-block; transform: translateY(var(--tp-sn-dy, 0)); }  /* snake.align() */
/* spectrum analyzer: segments of LED bars. The whole analyzer is one inline block
   with its own, tight line height: a segment is "▂" (a quarter of a cell), so the
   segments come thick with thin gaps; the frame's "║" overlap and stay one line. */
.tp-win .tp-specbox { display: inline-block; vertical-align: top; line-height: 0;
  pointer-events: none; }  /* its text overflows its lines upwards, over the progress bar */
/* the drawing, and a frame-only gap line above and below it, each a block of its own
   line height (padding would leave the frame broken: the "║" overflow covers thin
   lines, not padding). The gaps differ: the separator below draws its line in the
   middle of its own line, so the space under the drawing looks larger than its gap. */
/* Its size is set (its lines' columns, its lines: the frame's ║ included) and contained, so
   what its lines change on each frame is laid out there alone, not the whole window (no
   paint containment: the spectrum's segments overflow their tight lines, on purpose) */
.tp-win .tp-specin { display: inline-block; vertical-align: top;
  width: var(--tp-spec-w); height: var(--tp-spec-h); contain: size layout style; }
/* the frame beside it: a column of ║ at the window's own line height, cut at the block's
   end (sideFit) — as the frame of every other line runs, the same glyphs, joins and
   antialiasing. A ║ on each of its tight lines overlapped the next, their antialiased edges
   added up (a brighter frame with a coloured fringe at 125%, dashed in some modes); one ║
   stretched (transform) was antialiased grey and left a pixel's gap at the top. */
.tp-win .tp-specbox { position: relative; }
.tp-win .tp-side { position: absolute; top: 0; height: 100%; overflow: hidden; line-height: normal; }
/* a file's cover at the analyzer's left, square, the same space on its four sides; its
   place and size set by coverFit, its pixels the screen's own (coverDraw); the
   analyzer's lines squeezed into the columns beside it */
.tp-win .tp-hascover { position: relative; }
/* a visualizer plugin's panel: frame-only lines, its canvas over them, inside the frame
   (plugFit) in whole screen pixels; the canvas keeps its WebGL context: moved into each new
   drawing of the window */
.tp-win .tp-plugbox { display: inline-block; vertical-align: top; position: relative; }
.tp-win .tp-plugname { position: relative; z-index: 1; background: var(--tp-bg, #aaa); cursor: pointer; }
.tp-win .tp-plug { position: absolute; display: block; outline: none; cursor: pointer; }
/* the plugin out of the window (Shift+M): behind the page, over the whole viewport, dimmed so
   the page reads over it (the window's backdrop clear then: the page as it is); or alone on
   the screen (full screen), the keys its own */
.tp-plughost { position: fixed; inset: 0; z-index: var(--tp-plug-back-z, -1); pointer-events: none;
  background: #000; }
.tp-plughost[hidden] { display: none; }
.tp-plughost .tp-plug { position: absolute; inset: 0; width: 100%; height: 100%; display: block; outline: none;
  opacity: var(--tp-plug-back-dim, .6); }
.tp-plughost:fullscreen { z-index: auto; pointer-events: auto; }
.tp-plughost:fullscreen .tp-plug { opacity: 1; cursor: pointer; }
.tp-plughost.tp-plug-idle, .tp-plughost.tp-plug-idle .tp-plug { cursor: none; }
.tp-overlay.tp-plugback { background: none; }
/* the page over it: everything it draws outlined in black (text, its banner, frames), else
   light text on a light picture can't be read; a filter, not text-shadow: a shadow would
   cover text drawn with a background through transparent letters (a gradient banner).
   One screen pixel each way (--tp-dpx, set with the class): a CSS pixel at a zoom of 125%
   is 1.25 of them, and the outline came out a pixel on one side and two on the other */
html.tp-plugback-page body > :not(.tp-overlay):not(.tp-plughost):not(.tp-mini) {
  filter: drop-shadow(var(--tp-dpx, 1px) 0 0 var(--tp-plug-back-outline, #000))
    drop-shadow(calc(-1 * var(--tp-dpx, 1px)) 0 0 var(--tp-plug-back-outline, #000))
    drop-shadow(0 var(--tp-dpx, 1px) 0 var(--tp-plug-back-outline, #000))
    drop-shadow(0 calc(-1 * var(--tp-dpx, 1px)) 0 var(--tp-plug-back-outline, #000)); }
.tp-win .tp-cover { position: absolute; left: 1ch; top: 0; display: block; }
.tp-win .tp-hascover .tp-spec { display: inline-block; vertical-align: top;
  transform: scaleX(var(--tp-cover-k, 1)); transform-origin: right; }
/* a pattern line in a smaller font (many channels): exactly a line high, as every other
   line of the analyzer (the small text on the line's baseline would make it taller and
   the window grow by a line over eight) */
.tp-win .tp-shrunk { display: inline-block; vertical-align: top; height: 1lh; overflow: hidden;
  text-align: center; white-space: pre; }
/* a filled cell of the bars: a box exactly one line high, so neighbouring lines neither
   overlap nor leave seams, as glyphs taller than these lines did */
.tp-win .tp-px { display: inline-block; vertical-align: top; height: 1lh; }
/* channel bars: a line's share of each bar laid over it at its own height */
.tp-win .tp-cb { display: inline-block; vertical-align: top; position: relative; height: 1lh; }
.tp-win .tp-cb > span { position: absolute; left: 0; }
/* the track of a channel bar: the VU meter's dots */
.tp-win .tp-cbt { background-image: radial-gradient(rgb(255 255 255 / .6) 40%, transparent 45%);
  background-size: .25em .25em; }
/* the labels beside them, each centred on its bar (smaller with thin bars) */
/* exactly its line, no taller: the font's box is taller than the line in some fonts
   (Windows' metrics), and it reached a pixel into the line above (the bar at the bottom:
   onto the title's plate); the glyphs themselves not drawn, the background is the bar */
.tp-full { display: inline-block; vertical-align: top; height: 1lh; background: currentColor;
  -webkit-text-fill-color: transparent; }
.tp-win .tp-cl { display: inline-block; vertical-align: top; position: relative; height: 1lh; }
.tp-win .tp-cl > span { position: absolute; left: 0; transform: translateY(-50%); white-space: pre;
  line-height: 1; }
/* VU bars: a dotted track (like ░) 1.35 lines high, centered on its line, level with the
   labels beside it (the negative margins keep its line one line high: it reaches into
   the blank lines around); the level and the held peak laid over it. The track itself
   never moves or resizes, so its dots stand still. */
.tp-win .tp-vu { display: inline-block; vertical-align: top; position: relative; height: 1.7lh;
  margin: -.35lh 0; background-image: radial-gradient(rgb(255 255 255 / .6) 40%, transparent 45%);
  background-size: .25em .25em; }
.tp-win .tp-vu > span { position: absolute; top: 0; bottom: 0; }
.tp-win .tp-gap { display: inline-block; vertical-align: top; line-height: var(--tp-gap, .3em); }
/* a Braille dot cell: fonts often take these from a fallback font of another width,
   which would push the frame out of line; a cell of exactly one column keeps it. Its
   own font: macOS's fallback (Apple Braille) draws every cell's unraised dots too, as
   rings, so a thin line looked like a band; Noto Sans Symbols 2 and DejaVu draw the
   raised dots only. The page loads the first (Google Fonts) if it wants it. */
.tp-win .tp-bc { display: inline-block; width: 1ch; height: 1lh; vertical-align: top; }
/* the dot itself in that font; the cell keeps the window's font, as 1ch is measured in
   the element's own font (in the Braille font it is another width), and is exactly one
   line high, as a font with taller ascenders would make the line taller */
.tp-win .tp-bc > span {
  font-family: var(--tp-braille-font, "Noto Sans Symbols 2", "DejaVu Sans Mono", "DejaVu Sans", sans-serif); }
/* the folded player: a bar at the bottom of the browser's window (it stays there while
   the page scrolls), as wide as --tp-mini-width (the page's column of text), in the
   window's look; the page gets room below its end for it */
.tp-mini { position: fixed; z-index: var(--tp-z, 1000); left: 50%; bottom: 0; transform: translateX(-50%);
  width: var(--tp-mini-width, min(50rem, calc(100vw - 2rem))); -webkit-text-size-adjust: 100%; text-size-adjust: 100%; }
.tp-mini[hidden] { display: none; }
.tp-mini .tp-win { display: block; padding: .25lh 0 max(.25lh, env(safe-area-inset-bottom, 0)); text-align: center;
  white-space: pre; overflow: hidden; font-size: var(--tp-mini-font-size, 15px); line-height: var(--tp-mini-line, normal); }
.tp-mini button { font: inherit; color: var(--tp-value, #ff5); background: none; border: 0; padding: 0; margin: 0;
  cursor: pointer; line-height: inherit; position: relative; }
.tp-mini button.tp-fr { color: var(--tp-frame, #fff); }
/* the transport buttons: drawn shapes, not glyphs (a font's ◄ ► ▌ differ in size and place
   from system to system), each in a box two cells wide and a line high, centred in it; a
   hover changes the colours only */
.tp-mini .tp-ctl { display: inline-block; width: 2ch; height: 1lh; vertical-align: top; }
.tp-mini .tp-cell .tp-ctl { width: 100%; }
.tp-mini .tp-ico { position: absolute; left: 50%; top: 50%; height: .625em; transform: translate(-50%, -50%);
  background: currentColor; pointer-events: none; }
/* solid equilateral triangles, as the window's play mark (▶ narrowed: .54em wide, .625em
   high), all the same; the doubled ones tip to base */
.tp-mini .tp-ico-prev, .tp-mini .tp-ico-next { width: 1.083em; }
.tp-mini .tp-ico-prev { clip-path: polygon(0 50%, 50% 0, 50% 50%, 100% 0, 100% 100%, 50% 50%, 50% 100%); }
.tp-mini .tp-ico-next { clip-path: polygon(0 0, 50% 50%, 50% 0, 100% 50%, 50% 100%, 50% 50%, 0 100%); }
.tp-mini .tp-ico-play { width: .541em; margin-left: .05em; clip-path: polygon(0 0, 100% 50%, 0 100%); }
.tp-mini .tp-ico-pause { width: .5em; background: linear-gradient(to right, currentColor 35%, transparent 35% 65%, currentColor 65%); }
.tp-mini button:hover, .tp-mini button:focus-visible { background: var(--tp-title-bg, #fff); color: var(--tp-title, #555); outline: none; }
/* a finger: each button takes a wider and taller spot than its glyphs (the line stays) */
.tp-mini.tp-touch button::after { content: ""; position: absolute; inset: -.5lh -.5ch; }
.tp-mini .tp-slider { cursor: pointer; touch-action: none; }
html[data-tp-mini] { scroll-padding-bottom: var(--tp-mini-h, 0px); }
html[data-tp-mini] body { padding-bottom: var(--tp-mini-h, 0px); }
`;

  // Browser name for the "Decoder:" line.
  function browserName() {
    const ua = global.navigator ? global.navigator.userAgent : "";
    const known = [[/Edg\//, "Edge"], [/OPR\/|Opera/, "Opera"], [/YaBrowser/, "Yandex"],
                   [/Firefox\//, "Firefox"], [/Chrome\/|Chromium\//, "Chrome"], [/Safari\//, "Safari"]];
    for (const [re, name] of known) if (re.test(ua)) return name;
    return "Browser";
  }

  // --- text helpers -----------------------------------------------------------
  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
  // Columns a character takes in the window: East Asian wide and fullwidth ones (CJK, kana,
  // Hangul, fullwidth forms) and pictographs two, combining marks and zero-width ones none,
  // the rest one. A wide one is drawn exactly two columns wide (.tp-w), whatever its font.
  const WIDE = "\\u1100-\\u115F\\u2E80-\\u303E\\u3041-\\u33FF\\u3400-\\u4DBF\\u4E00-\\u9FFF\\uA000-\\uA4CF\\uAC00-\\uD7A3" +
    "\\uF900-\\uFAFF\\uFE30-\\uFE4F\\uFF00-\\uFF60\\uFFE0-\\uFFE6\\u{1F300}-\\u{1F64F}\\u{1F900}-\\u{1F9FF}\\u{20000}-\\u{3FFFD}";
  const isWide = new RegExp(`[${WIDE}]`, "u"), wideAll = new RegExp(`[${WIDE}]`, "gu");
  const isZero = /[\p{Mn}\p{Me}\u200B-\u200F\u2060\uFEFF]/u;
  const cols = (c) => (isWide.test(c) ? 2 : isZero.test(c) ? 0 : 1);
  const textCols = (s) => { let n = 0; for (const c of String(s)) n += cols(c); return n; };
  const fit = (s, n) => {
    s = String(s ?? "");
    if (textCols(s) <= n) return s;
    let out = "", k = 0;
    for (const c of s) {
      if (k + cols(c) > n - 1) break;
      out += c; k += cols(c);
    }
    return out + "…";
  };
  // A segment of a row: text, CSS class, extra attributes, and its HTML when it is more
  // than the text (the text still gives its width).
  const seg = (t, cls = "", attrs = "", inner = null) => ({ t: String(t), cls, attrs, inner });
  // The triangles: ◄ ► ▲ ▼ in the text, drawn as the play mark is — the solid ◀ ▶ ▲ ▼ of
  // the page's own font (not the system's: Menlo's ◄ ► are long and flat), narrowed to an
  // even (equilateral) triangle; a cell wide, out of the line height.
  const TRI = /[◄►◀▶▲▼]/g;
  const triHtml = (c) => `<span class="tp-tri tp-tri-${"◄►◀▶".includes(c) ? "h" : "v"}">${c === "◄" ? "◀" : c === "►" ? "▶" : c}</span>`;
  // and the gear (the options' button, named in the help): as on the button, in one cell
  const GEAR = '<span class="tp-bcell"><span class="tp-ink" data-ink="gear">⚙\ufe0e</span></span>';
  const tri = (h) => h.replace(TRI, triHtml).replace(/⚙/g, GEAR);

  // The title buttons' glyphs (⚙ ↗ ↙ ▼ ▲ × and the brackets) come from different fonts, and
  // on another system from other fallbacks of other metrics (a Mac's are not Linux's): a
  // fixed nudge for each fits one system only. So each is measured as this system draws it
  // (a canvas, the element's own font) and placed by a transform in em (the same at any size
  // and zoom): its ink centred on the middle of the border's double line and in its cell;
  // the glyphs between the brackets of one size (an ink box's larger side; a triangle's
  // width, its height 0.866 of it: equilateral), the brackets as they are.
  const INK = { gear: [0.62], arrow: [0.54], fold: [0.58, 0.866], close: [0.5], star: [0.66] };
  // a signal bar: the full block narrowed to this share of its cell (the rest a gap), all
  // of them as tall as the brackets, their bottoms on the brackets' bottom
  const BAR_WIDTH = 0.8;
  const inkDocs = new WeakMap();      // document → { ctx, at: Map(key → transform), roots: Set }
  function inkFit(root) {
    const cells = root.querySelectorAll(".tp-ink");
    if (!cells.length) return;
    const doc = root.ownerDocument, view = doc.defaultView || global;
    let k = inkDocs.get(doc);
    if (!k) {
      const ctx = doc.createElement("canvas").getContext("2d");
      if (!ctx || !("actualBoundingBoxAscent" in ctx.measureText("x"))) return;
      inkDocs.set(doc, k = { ctx, at: new Map(), roots: new Set() });
      // a font arrived (the symbols' subset loads once the gear is shown): measured again
      if (doc.fonts && doc.fonts.addEventListener) doc.fonts.addEventListener("loadingdone", () => {
        k.at.clear();
        for (const r of k.roots) r.isConnected ? inkFit(r) : k.roots.delete(r);
      });
    }
    k.roots.add(root);
    const font = (el) => { const cs = view.getComputedStyle(el); return `${cs.fontStyle} ${cs.fontWeight} 100px ${cs.fontFamily}`; };
    for (const el of cells) {
      const kind = el.dataset.ink, glyph = el.textContent, cell = el.parentNode;
      const key = `${kind}|${glyph}|${font(el)}|${font(cell)}`;
      let t = k.at.get(key);
      if (t === undefined) {
        const { ctx } = k;
        ctx.font = font(cell);
        const ln = ctx.measureText("═");
        // the double line's middle, below the baseline
        const yl = (ln.actualBoundingBoxDescent - ln.actualBoundingBoxAscent) / 200;
        ctx.font = font(el);
        const m = ctx.measureText(glyph);
        const l = m.actualBoundingBoxLeft / 100, r = m.actualBoundingBoxRight / 100;
        const a = m.actualBoundingBoxAscent / 100, d = m.actualBoundingBoxDescent / 100;
        // the baseline below the top of the point (a line of no height: the middle of the
        // font's ascent and descent)
        const b = Number.isFinite(m.fontBoundingBoxAscent) ? (m.fontBoundingBoxAscent - m.fontBoundingBoxDescent) / 200 : 0.35;
        let cx = (r - l) / 2, cy = (d - a) / 2, w = r + l, h = a + d, want = INK[kind];
        let sx = 1, sy = 1, tx;
        if (kind === "bar") {
          // placed as the full block is (the lower ones share its bottom and sides): as tall
          // as a bracket of the cell's font, centred on the line as the brackets are, the
          // given share of the cell wide
          const f = ctx.measureText("█");
          const fl = f.actualBoundingBoxLeft / 100, fr = f.actualBoundingBoxRight / 100;
          const fa = f.actualBoundingBoxAscent / 100, fd = f.actualBoundingBoxDescent / 100;
          ctx.font = font(cell);
          const br = ctx.measureText("["), ch = ctx.measureText("0").width / 100;
          const bh = (br.actualBoundingBoxAscent + br.actualBoundingBoxDescent) / 100;
          if (fr + fl > 0 && fa + fd > 0 && bh > 0 && ch > 0) {
            cx = (fr - fl) / 2; cy = (fd - fa) / 2;
            sx = BAR_WIDTH * ch / (fr + fl); sy = bh / (fa + fd);
          }
          tx = -sx * cx;
        } else if (want && w > 0 && h > 0) {
          if (want[1]) { sx = want[0] / w; sy = want[0] * want[1] / h; } else sx = sy = want[0] / Math.max(w, h);
          tx = -sx * cx;
        } else tx = -m.width / 200;     // a bracket: where its cell puts it
        const ty = b + yl - sy * (b + cy);
        t = [tx, ty, sx, sy].every(Number.isFinite)
          ? `translate(${tx.toFixed(3)}em, ${ty.toFixed(3)}em)${sx === 1 && sy === 1 ? "" : ` scale(${sx.toFixed(3)}, ${sy.toFixed(3)})`}` : "";
        k.at.set(key, t);
      }
      if (el.style.transform !== t) el.style.transform = t;
    }
  }
  // a live station's signal in the top border: [▂▃▄▆█], the bars it has lit (no sync — none,
  // and "no signal" in the codec line); its columns and HTML
  const sigCells = (level, title) => {
    const lit = level > 0 ? `var(--tp-sig-${level}, ${SIG_COLORS[level]})` : "";
    const bars = [...SIG_BARS].map((g, i) => `<span class="tp-bcell"><span class="tp-ink${i < level ? " tp-lit" : ""}" data-ink="bar">${g}</span></span>`).join("");
    return {
      cols: SIG_BARS.length + 2,
      html: `<span class="tp-fr tp-sig" role="img" aria-label="${esc(title)}" title="${esc(title)}"${lit ? ` style="--tp-sig-now: ${lit}"` : ""}>`
        + `<span class="tp-bcell"><span class="tp-ink" data-ink="open">[</span></span>${bars}`
        + `<span class="tp-bcell"><span class="tp-ink" data-ink="shut">]</span></span></span>`,
    };
  };
  // a title button's three cells
  const inkCells = (kind, glyph) => `<span class="tp-bcell"><span class="tp-ink" data-ink="open">[</span></span>`
    + `<span class="tp-bcell"><span class="tp-ink" data-ink="${kind}">${glyph}</span></span>`
    + `<span class="tp-bcell"><span class="tp-ink" data-ink="shut">]</span></span>`;
  // a bar's run of █ over a background of its colour: glyph after glyph, their antialiased
  // edges left light seams between the cells (at 125%, and a step where a cell's top fell
  // on another pixel row); the background is one rectangle under them
  const fullHtml = (h) => h.replace(/█+/, (m) => `<span class="tp-full">${m}</span>`);
  const html = (s) => {
    const body = s.inner ?? tri((s.cls && s.t.includes("█") ? fullHtml(esc(s.t)) : esc(s.t)).replace(wideAll, (c) => `<span class="tp-w">${c}</span>`));
    return s.cls || s.attrs ? `<span class="${s.cls}" ${s.attrs}>${body}</span>` : body;
  };
  const width = (segs) => segs.reduce((n, s) => n + textCols(s.t), 0);
  const bar = (frac, n) => {
    const k = Math.round(Math.min(1, Math.max(0, frac || 0)) * n);
    return "█".repeat(k) + "░".repeat(n - k);
  };
  const time = (s) => {
    if (!isFinite(s)) return "--:--";
    s = Math.floor(s);
    const h = Math.floor(s / 3600), m = Math.floor(s / 60) % 60, x = String(s % 60).padStart(2, "0");
    return h ? `${h}:${String(m).padStart(2, "0")}:${x}` : `${String(m).padStart(2, "0")}:${x}`;
  };
  const fileName = (href) => {
    try { return decodeURIComponent(new URL(href, global.location.href).pathname.split("/").pop()); }
    catch { return href; }
  };

  // --- tags from the file itself --------------------------------------------------------
  // When a link doesn't say a track's title, artist, album, date or format (data-*), the
  // player reads them from the file's first bytes, the ones it downloads anyway (a module:
  // the whole file): ID3v2 and the first MPEG frame, FLAC's STREAMINFO and Vorbis
  // comment, WAV's `fmt ` and LIST INFO (or an `id3 ` chunk), a module's or AY piece's
  // header. The page's data always wins: only what is missing is filled in.
  const ascii = (b, from, to) => {
    let s = "";
    for (let i = from; i < Math.min(to, b.length); i++) s += String.fromCharCode(b[i] || 32);
    return s;
  };
  // 8-bit text: tags here are mostly Windows-1251 when not Unicode
  const cp1251 = (() => { try { return new TextDecoder("windows-1251"); } catch { return new TextDecoder(); } })();
  const clean = (s) => s.replace(/[\u0000-\u001f]+/g, " ").replace(/\s+/g, " ").trim();
  const text8 = (b, from, to) => clean(cp1251.decode(b.subarray(from, Math.min(to, b.length))).split("\u0000")[0]);
  const le32 = (b, i) => (b[i] | (b[i + 1] << 8) | (b[i + 2] << 16)) + b[i + 3] * 2 ** 24;
  const channelsName = (n) => (n === 1 ? "Mono" : n === 2 ? "Stereo" : `${n} channels`);
  function id3v2(b) {
    if (ascii(b, 0, 3) !== "ID3") return null;
    const v = b[3], size = ((b[6] & 127) << 21) | ((b[7] & 127) << 14) | ((b[8] & 127) << 7) | (b[9] & 127);
    const end = Math.min(b.length, 10 + size), tags = {};
    const want = v === 2 ? { TT2: "title", TP1: "artist", TAL: "podcast", TYE: "date" }
      : { TIT2: "title", TPE1: "artist", TALB: "podcast", TDRC: "date", TYER: "date" };
    let at = 10;
    if (v > 2 && b[5] & 0x40) at += v === 4 ? (((b[10] & 127) << 21) | ((b[11] & 127) << 14) | ((b[12] & 127) << 7) | (b[13] & 127)) : 4 + ((b[10] << 24) | (b[11] << 16) | (b[12] << 8) | b[13]);
    while (at + (v === 2 ? 6 : 10) <= end) {
      const id = ascii(b, at, at + (v === 2 ? 3 : 4));
      if (!/^[A-Z0-9]+$/.test(id)) break;
      const len = v === 2 ? (b[at + 3] << 16) | (b[at + 4] << 8) | b[at + 5]
        : v === 4 ? ((b[at + 4] & 127) << 21) | ((b[at + 5] & 127) << 14) | ((b[at + 6] & 127) << 7) | (b[at + 7] & 127)
        : (b[at + 4] << 24) | (b[at + 5] << 16) | (b[at + 6] << 8) | b[at + 7];
      const body = at + (v === 2 ? 6 : 10);
      if (want[id] && len > 1 && body + len <= end) {
        const enc = b[body], data = b.subarray(body + 1, body + len);
        const bom = data[0] === 0xfe || data[0] === 0xff;
        const t = enc === 1 || enc === 2
          ? new TextDecoder(enc === 2 || data[0] === 0xfe ? "utf-16be" : "utf-16le").decode(bom ? data.subarray(2) : data)
          : enc === 3 ? new TextDecoder().decode(data) : cp1251.decode(data);
        const value = clean(t.split("\u0000")[0]);
        if (value && !tags[want[id]]) tags[want[id]] = value;
      }
      at = body + len;
    }
    return { tags, end: 10 + size + (b[5] & 0x10 ? 10 : 0) };
  }
  // the first MPEG frame after `from` (confirmed by the next one): the format line
  const MPEG_RATES = {
    "1,1": [0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448],
    "1,2": [0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384],
    "1,3": [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320],
    "2,1": [0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256],
    "2,x": [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
  };
  function mpegHeader(b, i) {
    if (b[i] !== 0xff || (b[i + 1] & 0xe0) !== 0xe0) return null;
    const ver = [2.5, 0, 2, 1][(b[i + 1] >> 3) & 3], layer = [0, 3, 2, 1][(b[i + 1] >> 1) & 3];
    if (!ver || !layer) return null;
    const table = ver === 1 ? MPEG_RATES[`1,${layer}`] : layer === 1 ? MPEG_RATES["2,1"] : MPEG_RATES["2,x"];
    const kbps = table[b[i + 2] >> 4], base = [44100, 48000, 32000][(b[i + 2] >> 2) & 3];
    if (!kbps || !base) return null;
    const rate = ver === 1 ? base : ver === 2 ? base / 2 : base / 4, pad = (b[i + 2] >> 1) & 1, mode = b[i + 3] >> 6;
    const len = layer === 1 ? (Math.floor(12 * kbps * 1000 / rate) + pad) * 4
      : layer === 3 && ver !== 1 ? Math.floor(72 * kbps * 1000 / rate) + pad : Math.floor(144 * kbps * 1000 / rate) + pad;
    return { ver, layer, kbps, rate, mode, len };
  }
  function mpegFormat(b, from) {
    for (let i = from; i + 4 < b.length; i++) {
      const h = mpegHeader(b, i);
      if (!h) continue;
      const n = mpegHeader(b, i + h.len);
      if (!(n && n.ver === h.ver && n.layer === h.layer && n.rate === h.rate) && i + h.len + 4 <= b.length) continue;
      const xo = i + (h.ver === 1 ? (h.mode === 3 ? 21 : 36) : (h.mode === 3 ? 13 : 21));
      const vbr = ascii(b, xo, xo + 4) === "Xing" || ascii(b, i + 36, i + 40) === "VBRI";
      const ver = h.ver === 1 ? "MPEG-1" : h.ver === 2 ? "MPEG-2" : "MPEG-2.5";
      return `${ver} Layer ${["", "I", "II", "III"][h.layer]}  ${vbr ? "VBR" : `${h.kbps} kbps CBR`}  ${h.rate / 1000} kHz  ${["Stereo", "Joint Stereo", "Dual Channel", "Mono"][h.mode]}`;
    }
    return "";
  }
  function flacTags(b) {
    const info = {};
    for (let at = 4, k = 0; k < 64 && at + 4 <= b.length; k++) {
      const last = b[at] & 0x80, kind = b[at] & 0x7f, len = (b[at + 1] << 16) | (b[at + 2] << 8) | b[at + 3];
      const body = b.subarray(at + 4, at + 4 + len);
      if (kind === 0 && body.length >= 18) {
        const rate = (body[10] << 12) | (body[11] << 4) | (body[12] >> 4);
        const channels = ((body[12] >> 1) & 7) + 1, bits = (((body[12] & 1) << 4) | (body[13] >> 4)) + 1;
        if (rate) info.format = `FLAC  ${bits} bit  ${rate / 1000} kHz  ${channelsName(channels)}`;
      } else if (kind === 4 && body.length === len) {
        // little-endian lengths: the vendor, the count, then "KEY=value" in UTF-8
        const want = { TITLE: "title", ARTIST: "artist", ALBUM: "podcast", DATE: "date" }, utf8 = new TextDecoder();
        let p = 4 + le32(body, 0);
        const n = le32(body, p);
        p += 4;
        for (let i = 0; i < n && p + 4 <= body.length; i++) {
          const l = le32(body, p), c = utf8.decode(body.subarray(p + 4, p + 4 + l));
          p += 4 + l;
          const eq = c.indexOf("="), key = want[c.slice(0, eq).toUpperCase()];
          if (key && !info[key]) info[key] = clean(c.slice(eq + 1));
        }
      }
      at += 4 + len;
      if (last) break;
    }
    return info;
  }
  // --- covers: the picture a file carries (an ID3 tag's APIC or PIC, FLAC's PICTURE) ----
  // How many bytes from the file's start its metadata take (an ID3 tag, FLAC's blocks):
  // what must be in to find its picture. 0: none of those; -1: not known yet (more bytes).
  const COVER_MAX = 16 << 20;           // a tag bigger than this: its picture is left out
  function metaEnd(b) {
    if (b.length < 10) return -1;
    if (ascii(b, 0, 3) === "ID3") return 10 + syncsafe(b, 6) + (b[5] & 0x10 ? 10 : 0);
    if (ascii(b, 0, 4) !== "fLaC") return 0;
    for (let at = 4, k = 0; k < 128; k++) {
      if (at + 4 > b.length) return -1;
      const last = b[at] & 0x80;
      at += 4 + ((b[at + 1] << 16) | (b[at + 2] << 8) | b[at + 3]);
      if (last) return at;
    }
    return 0;
  }
  const syncsafe = (b, i) => ((b[i] & 127) << 21) | ((b[i + 1] & 127) << 14) | ((b[i + 2] & 127) << 7) | (b[i + 3] & 127);
  // ID3's unsynchronisation undone: every 0xFF 0x00 back to 0xFF
  function resync(b) {
    const out = new Uint8Array(b.length);
    let n = 0;
    for (let i = 0; i < b.length; i++) {
      out[n++] = b[i];
      if (b[i] === 0xff && b[i + 1] === 0) i++;
    }
    return out.subarray(0, n);
  }
  // The picture in `b` (the file's metadata, from its start; or a DSF's ID3 tail): the
  // front cover if there is one, else the first; { mime, data } or null. A link instead
  // of a picture ("-->") does not count.
  function pictureOf(b) {
    const found = [];                     // [picture type, MIME type, bytes]
    const add = (type, mime, data) => { if (data.length > 16 && mime !== "-->") found.push([type, mime, data]); };
    if (ascii(b, 0, 3) === "ID3") {
      const v = b[3];
      if (v < 2 || v > 4) return null;
      let tag = b.subarray(0, Math.min(b.length, 10 + syncsafe(b, 6)));
      // the whole tag unsynchronised (2.2, 2.3): undone first (2.4 says so per frame)
      if (v < 4 && b[5] & 0x80) tag = concat([tag.subarray(0, 10), resync(tag.subarray(10))]);
      let at = 10;
      if (v > 2 && tag[5] & 0x40) at += v === 4 ? syncsafe(tag, 10) : 4 + be32(tag, 10);
      const head = v === 2 ? 6 : 10;
      while (at + head <= tag.length) {
        const id = ascii(tag, at, at + (v === 2 ? 3 : 4));
        if (!/^[A-Z0-9]+$/.test(id)) break;
        const len = v === 2 ? (tag[at + 3] << 16) | (tag[at + 4] << 8) | tag[at + 5] : v === 4 ? syncsafe(tag, at + 4) : be32(tag, at + 4);
        const body = at + head, flags = v === 2 ? 0 : tag[at + 9];
        at = body + len;
        if ((id !== "APIC" && id !== "PIC") || at > tag.length) continue;
        // compressed or encrypted (2.3: 0x80 0x40; 2.4: 0x08 0x04): left out
        if (v === 3 ? flags & 0xc0 : v === 4 ? flags & 0x0c : 0) continue;
        let f = tag.subarray(body, at);
        if (v === 4 && flags & 0x01) f = f.subarray(4);           // its length in front
        if (v === 4 && flags & 0x02) f = resync(f);
        const enc = f[0];
        let p = 1, mime;
        if (id === "PIC") {
          mime = ascii(f, 1, 4).toUpperCase() === "PNG" ? "image/png" : "image/jpeg";
          p = 4;
        } else {
          const z = f.indexOf(0, 1);
          if (z < 0) continue;
          mime = ascii(f, 1, z).toLowerCase();
          p = z + 1;
        }
        const type = f[p++];
        // the description, ended by a zero (two in UTF-16)
        if (enc === 1 || enc === 2) { while (p + 1 < f.length && (f[p] || f[p + 1])) p += 2; p += 2; }
        else { while (p < f.length && f[p]) p++; p++; }
        if (p < f.length) add(type, mime, f.subarray(p));
      }
    } else if (ascii(b, 0, 4) === "fLaC") {
      for (let at = 4, k = 0; k < 128 && at + 4 <= b.length; k++) {
        const last = b[at] & 0x80, kind = b[at] & 0x7f, len = (b[at + 1] << 16) | (b[at + 2] << 8) | b[at + 3];
        const f = b.subarray(at + 4, at + 4 + len);
        if (kind === 6 && f.length === len && len > 32) {
          const ml = be32(f, 4), dl = be32(f, 8 + ml), p = 8 + ml + 4 + dl + 16;
          const size = be32(f, p);
          if (p + 4 + size <= f.length) add(be32(f, 0), ascii(f, 8, 8 + ml).toLowerCase(), f.subarray(p + 4, p + 4 + size));
        }
        at += 4 + len;
        if (last) break;
      }
    }
    const best = found.find((x) => x[0] === 3) || found[0];
    if (!best) return null;
    const mime = /^image\/[a-z0-9.+-]+$/.test(best[1]) ? best[1] : best[1] === "png" ? "image/png" : "image/jpeg";
    return { mime, data: best[2] };
  }
  function concat(parts) {
    const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
    let at = 0;
    for (const p of parts) { out.set(p, at); at += p.length; }
    return out;
  }
  // A picture as the window keeps it: its middle square decoded by the browser from the
  // bytes in memory (no address is loaded), at most COVER_SRC pixels a side (bigger:
  // scaled down here, never up); { px: RGBA, m: its side }. Drawn at the size it is shown
  // at, in the screen's own pixels, by coverDraw.
  const COVER_SRC = 1024;
  const COVER_DECODE = 4096;            // a picture bigger than this: halved by the browser first
  // `all`: a picture not square (a station's slide, its words to the edge) whole, on black
  // — not its middle square
  async function coverSource(pic, all = false) {
    const whole = await global.createImageBitmap(new Blob([pic.data], { type: pic.mime }));
    const side = Math[all ? "max" : "min"](whole.width, whole.height);
    if (!side) return null;
    const d = Math.min(side, COVER_DECODE);
    // (what is asked for past the picture's edge comes transparent)
    const bmp = await global.createImageBitmap(whole, (whole.width - side) >> 1, (whole.height - side) >> 1, side, side,
      d < side ? { resizeWidth: d, resizeHeight: d, resizeQuality: "high" } : {});
    if (whole.close) whole.close();
    const c = global.OffscreenCanvas ? new global.OffscreenCanvas(d, d)
      : Object.assign(global.document.createElement("canvas"), { width: d, height: d });
    const g = c.getContext("2d");
    if (all) g.fillRect(0, 0, d, d);
    g.drawImage(bmp, 0, 0);
    if (bmp.close) bmp.close();
    const px = g.getImageData(0, 0, d, d).data;
    const m = Math.min(d, COVER_SRC);
    return { px: m < d ? coverScale(px, d, m) : px, m };
  }
  // sRGB and linear light: the picture is averaged as light, not as its stored numbers
  // (fine dark and bright detail keeps its brightness, edges no dark fringes)
  const SRGB_LINEAR = Float32Array.from({ length: 256 }, (_, i) => {
    const c = i / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  const toSrgb = (v) => {
    const c = Math.min(1, Math.max(0, v));
    return Math.round(255 * (c <= 0.0031308 ? c * 12.92 : 1.055 * c ** (1 / 2.4) - 0.055));
  };
  // Lanczos, three lobes
  const lanczos3 = (x) => {
    if (x === 0) return 1;
    if (x <= -3 || x >= 3) return 0;
    const p = Math.PI * x;
    return (3 * Math.sin(p) * Math.sin(p / 3)) / (p * p);
  };
  // For each of `to` samples from `from` (fewer): its first source sample and weights,
  // the kernel stretched by the ratio (each output takes in all it stands for, no aliasing)
  function lanczosTaps(from, to) {
    const scale = from / to, reach = 3 * Math.max(1, scale), taps = [];
    for (let i = 0; i < to; i++) {
      const centre = (i + 0.5) * scale;
      const lo = Math.max(0, Math.floor(centre - reach)), hi = Math.min(from - 1, Math.ceil(centre + reach));
      const w = new Float32Array(hi - lo + 1);
      let sum = 0;
      for (let j = lo; j <= hi; j++) sum += w[j - lo] = lanczos3((j + 0.5 - centre) / Math.max(1, scale));
      for (let k = 0; k < w.length; k++) w[k] /= sum;
      taps.push([lo, w]);
    }
    return taps;
  }
  // A square RGBA picture of `m` × `m` scaled to `n` × `n`: separable Lanczos-3 in linear
  // light, back to sRGB; RGBA bytes
  function coverScale(px, m, n) {
    const lin = new Float32Array(m * m * 3);
    for (let i = 0; i < m * m; i++) for (let k = 0; k < 3; k++) lin[i * 3 + k] = SRGB_LINEAR[px[i * 4 + k]];
    const taps = lanczosTaps(m, n);
    const rows = new Float32Array(m * n * 3);           // each row across, `n` wide
    for (let y = 0; y < m; y++) {
      for (let x = 0; x < n; x++) {
        const [lo, w] = taps[x];
        let r = 0, g = 0, b = 0;
        for (let k = 0, at = (y * m + lo) * 3; k < w.length; k++, at += 3) {
          r += lin[at] * w[k]; g += lin[at + 1] * w[k]; b += lin[at + 2] * w[k];
        }
        const o = (y * n + x) * 3;
        rows[o] = r; rows[o + 1] = g; rows[o + 2] = b;
      }
    }
    const out = new Uint8ClampedArray(n * n * 4);
    for (let y = 0; y < n; y++) {
      const [lo, w] = taps[y];
      for (let x = 0; x < n; x++) {
        let r = 0, g = 0, b = 0;
        for (let k = 0, at = (lo * n + x) * 3; k < w.length; k++, at += n * 3) {
          r += rows[at] * w[k]; g += rows[at + 1] * w[k]; b += rows[at + 2] * w[k];
        }
        const o = (y * n + x) * 4;
        out[o] = toSrgb(r); out[o + 1] = toSrgb(g); out[o + 2] = toSrgb(b); out[o + 3] = 255;
      }
    }
    return out;
  }
  function wavTags(b) {
    const info = {};
    for (let at = 12, k = 0; k < 64 && at + 8 <= b.length; k++) {
      const id = ascii(b, at, at + 4), len = le32(b, at + 4), body = b.subarray(at + 8, at + 8 + len);
      if (id === "fmt " && body.length >= 16) {
        let tag = body[0] | (body[1] << 8);
        if (tag === 0xfffe && body.length >= 26) tag = body[24] | (body[25] << 8);
        const channels = body[2] | (body[3] << 8), rate = le32(body, 4), bits = body[14] | (body[15] << 8);
        info.format = `WAV  ${tag === 3 ? "float" : tag === 1 ? "PCM" : `format ${tag}`} ${bits} bit  ${rate / 1000} kHz  ${channelsName(channels)}`;
      } else if (id === "LIST" && ascii(body, 0, 4) === "INFO") {
        const want = { INAM: "title", IART: "artist", IPRD: "podcast", ICRD: "date" };
        for (let p = 4; p + 8 <= body.length;) {
          const key = want[ascii(body, p, p + 4)], l = le32(body, p + 4), v = text8(body, p + 8, p + 8 + l);
          if (key && v && !info[key]) info[key] = v;
          p += 8 + l + (l & 1);
        }
      } else if (id === "id3 " || id === "ID3 ") {
        const t = id3v2(body);
        if (t) for (const [key, v] of Object.entries(t.tags)) if (!info[key]) info[key] = v;
      } else if (id === "data") break;            // tags after the samples are not read
      at += 8 + len + (len & 1);
    }
    return info;
  }
  // a module's (or AY piece's) title, author and channels from its header
  // DSD: DSF (little-endian) and DSDIFF (big-endian, IFF), sizes of 8 bytes
  const le64 = (b, i) => le32(b, i) + le32(b, i + 4) * 2 ** 32;
  const be32 = (b, i) => ((b[i] << 24) >>> 0) + (b[i + 1] << 16) + (b[i + 2] << 8) + b[i + 3];
  const be64 = (b, i) => be32(b, i) * 2 ** 32 + be32(b, i + 4);
  const dsdName = (rate) => (rate % 44100 === 0 ? `DSD${rate / 44100}` : `DSD${rate / 48000} (48 kHz)`);
  // The head of a DSF or DSDIFF file: its format, and where its tags are (they come
  // after the samples: DSF's ID3v2 at the head's pointer, DSDIFF's chunks after `DSD `)
  function dsdHead(b) {
    if (ascii(b, 0, 4) === "DSD " && b.length >= 92) {
      const at = le64(b, 4);
      if (ascii(b, at, at + 4) !== "fmt " || b.length < at + 52) return null;
      const channels = le32(b, at + 24), rate = le32(b, at + 28);
      return { format: `DSF  ${dsdName(rate)}  ${rate / 1e6} MHz  ${channelsName(channels)}`,
        tags: le64(b, 20), end: le64(b, 12), dff: false };
    }
    if (ascii(b, 0, 4) !== "FRM8" || ascii(b, 12, 16) !== "DSD ") return null;
    let rate = 0, channels = 0, cmpr = "DSD ";
    for (let at = 16; at + 12 <= b.length;) {
      const id = ascii(b, at, at + 4), len = be64(b, at + 4), body = at + 12;
      if (id === "PROP") {
        for (let p = body + 4; p + 12 <= Math.min(b.length, body + len);) {
          const sid = ascii(b, p, p + 4), l = be64(b, p + 4);
          if (sid === "FS  ") rate = be32(b, p + 12);
          else if (sid === "CHNL") channels = (b[p + 12] << 8) | b[p + 13];
          else if (sid === "CMPR") cmpr = ascii(b, p + 12, p + 16);
          p += 12 + l + (l & 1);
        }
      } else if (id === "DSD " || id === "DST ") {
        return { format: `DFF  ${dsdName(rate)}  ${rate / 1e6} MHz  ${channelsName(channels)}${cmpr === "DSD " ? "" : "  DST"}`,
          tags: body + len + (len & 1), end: 12 + be64(b, 4), dff: true, dst: id === "DST " };
      }
      at = body + len + (len & 1);
    }
    return null;
  }
  // Ogg: a page body that starts a Vorbis or an Opus stream (its identification header)
  const oggStarts = (b, at) => ascii(b, at + 1, at + 7) === "vorbis" || ascii(b, at, at + 8) === "OpusHead";
  // the pages' packets of the first Vorbis or Opus stream, from the file's first bytes (at
  // most `max` of them, none longer than 1 MB)
  function oggPackets(b, max) {
    const out = [];
    let serial = null, cur = [], len = 0;
    for (let at = 0; at + 27 <= b.length && out.length < max;) {
      if (ascii(b, at, at + 4) !== "OggS") break;
      const n = b[at + 26], body = at + 27 + n;
      let p = body;
      const s = le32(b, at + 14);
      if (serial === null && b[at + 5] & 2 && oggStarts(b, body)) serial = s;
      for (let i = 0; i < n; i++) {
        const lace = b[at + 27 + i];
        if (s === serial && len < (1 << 20)) { cur.push(b.subarray(p, Math.min(b.length, p + lace))); len += lace; }
        p += lace;
        if (s === serial && lace < 255) {
          const pk = new Uint8Array(len);
          let o = 0;
          for (const c of cur) { pk.set(c, o); o += c.length; }
          out.push(pk);
          cur = []; len = 0;
          if (out.length >= max) break;
        }
      }
      at = p;
    }
    return out;
  }
  // the serial number of that stream, and the frames its start drops (Opus' pre-skip)
  const oggSerial = (b) => {
    for (let at = 0; at + 34 <= b.length;) {
      if (ascii(b, at, at + 4) !== "OggS") return null;
      const n = b[at + 26], body = at + 27 + n;
      if (b[at + 5] & 2 && oggStarts(b, body))
        return { serial: le32(b, at + 14), skip: b[body] === 0x4f ? b[body + 10] | b[body + 11] << 8 : 0 };
      let len = 0;
      for (let i = 0; i < n; i++) len += b[at + 27 + i];
      at = body + len;
    }
    return null;
  };
  // the granule position of the last page of stream `serial` in `b` (a file's tail); -1:
  // the file ends with another stream (a chained file: its links' lengths add up)
  function oggLastGranule(b, serial) {
    for (let at = b.length - 27; at >= 0; at--) {
      if (b[at] !== 0x4f || ascii(b, at, at + 4) !== "OggS") continue;
      if (le32(b, at + 14) !== serial) return -1;
      const g = le32(b, at + 6) + le32(b, at + 10) * 2 ** 32;
      if (g > 0 && g < 2 ** 53 && le32(b, at + 10) < 0x80000000) return g;
    }
    return 0;
  }
  // Ogg Vorbis and Opus: the format from the identification header, the tags from the
  // comment one (a Vorbis comment, as FLAC's, after its "\x03vorbis" or "OpusTags")
  function oggTags(b) {
    const info = {};
    const [ident, comment] = oggPackets(b, 2);
    if (ident && ident.length >= 30 && ascii(ident, 1, 7) === "vorbis") {
      const channels = ident[11], rate = le32(ident, 12), nominal = le32(ident, 20) | 0;
      info.format = `Ogg Vorbis  ${nominal > 0 ? `${Math.round(nominal / 1000)} kbps  ` : ""}${rate / 1000} kHz  ${channelsName(channels)}`;
    }
    // Opus always decodes at 48 kHz (the header's rate is the input's)
    if (ident && ident.length >= 19 && ascii(ident, 0, 8) === "OpusHead") info.format = `Ogg Opus  48 kHz  ${channelsName(ident[9])}`;
    const opus = comment && ascii(comment, 0, 8) === "OpusTags";
    if (comment && (opus || ascii(comment, 1, 7) === "vorbis")) {
      const body = comment.subarray(opus ? 8 : 7);
      const want = { TITLE: "title", ARTIST: "artist", ALBUM: "podcast", DATE: "date" }, utf8 = new TextDecoder();
      let p = 4 + le32(body, 0);
      const n = le32(body, p);
      p += 4;
      for (let i = 0; i < n && p + 4 <= body.length; i++) {
        const l = le32(body, p), c = utf8.decode(body.subarray(p + 4, p + 4 + l));
        p += 4 + l;
        const eq = c.indexOf("="), key = want[c.slice(0, eq).toUpperCase()];
        if (key && !info[key]) info[key] = clean(c.slice(eq + 1));
      }
    }
    return info;
  }
  // AAC's AudioSpecificConfig at bit `pos` of `d` (up to bit `end`): its format, rate (with
  // SBR the extension's) and channel configuration; `pos` after it in `.pos`
  function audioConfig(d, pos, end) {
    const bits = (n) => { let v = 0; for (let i = 0; i < n; i++, pos++) v = v * 2 + (pos < end ? (d[pos >> 3] >> (7 - (pos & 7))) & 1 : 0); return v; };
    const objectOf = () => { const o = bits(5); return o === 31 ? 32 + bits(6) : o; };
    const rateOf = () => { const i = bits(4); return i === 15 ? bits(24) : AAC_RATES[i] || 0; };
    // SBR and PS signalled before the core's config, or after it (a sync extension)
    let object = objectOf(), rate = rateOf();
    const config = bits(4);
    let sbr = object === 5 || object === 29, ps = object === 29;
    if (sbr) { rate = rateOf(); object = objectOf(); }
    else if (object === 2 && config) {
      bits(1); if (bits(1)) bits(14); bits(1);
      if (end - pos >= 16 && bits(11) === 0x2b7 && objectOf() === 5 && bits(1)) {
        sbr = true;
        rate = rateOf() || 2 * rate;
        if (end - pos >= 12 && bits(11) === 0x548) ps = bits(1) === 1;
      }
    }
    const format = sbr ? (ps ? "HE-AAC v2" : "HE-AAC") : object === 2 ? "AAC LC" : `AAC (${object})`;
    return { format, rate, config, pos };
  }
  // AAC in LOAS (a radio's stream): the format from the mux config of its first frame that
  // has one (StreamMuxConfig, version 0: one program, one layer)
  function loasFormat(b) {
    for (let at = 0; at + 3 <= b.length && ((b[at] << 3) | (b[at + 1] >> 5)) === 0x2b7;) {
      const len = ((b[at + 1] & 31) << 8) | b[at + 2];
      const end = Math.min(b.length, at + 3 + len) * 8;
      // useSameStreamMux 0, audioMuxVersion 0; allStreamsSameTimeFraming, numSubFrames,
      // numProgram 0, numLayer 0 (1 + 6 + 4 + 3 bits), then the config
      if (!(b[at + 3] & 0xc0) && end > (at + 3) * 8 + 16 && !(b[at + 3] & 0x0f) && !(b[at + 4] & 0xe0)) {
        const c = audioConfig(b, (at + 3) * 8 + 16, end);
        // (parametric stereo: a mono core, heard in stereo)
        const ch = c.format === "HE-AAC v2" ? 2 : c.config;
        if (c.rate) return `${c.format}  ${c.rate / 1000} kHz${ch === 1 || ch === 2 ? `  ${channelsName(ch)}` : ""}`;
      }
      at += 3 + len;
    }
    return "";
  }
  // AAC in ADTS: the format from the first frames' headers (the bitrate: their average)
  const AAC_RATES = [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000];
  function adtsFormat(b, from) {
    if (!(b[from] === 0xff && (b[from + 1] & 0xf6) === 0xf0)) return "";
    const profile = (b[from + 2] >> 6) + 1, rate = AAC_RATES[(b[from + 2] >> 2) & 15];
    const channels = ((b[from + 2] & 1) << 2) | (b[from + 3] >> 6);
    if (!rate) return "";
    let at = from, n = 0, bytes = 0;
    for (; n < 64 && at + 7 <= b.length && b[at] === 0xff && (b[at + 1] & 0xf6) === 0xf0; n++) {
      const len = ((b[at + 3] & 3) << 11) | (b[at + 4] << 3) | (b[at + 5] >> 5);
      if (len < 7) break;
      bytes += len;
      at += len;
    }
    const kbps = n ? Math.round(bytes * 8 * rate / (n * 1024) / 1000) : 0;
    // channel configuration 0: the channels are in a program config element
    return `${profile === 2 ? "AAC LC" : `AAC (${profile})`}  ${kbps ? `${kbps} kbps  ` : ""}${rate / 1000} kHz${channels ? `  ${channelsName(channels)}` : ""}`;
  }
  // MP4 boxes in b[from, to): [type, body start, body end] each, those that fit
  function mp4Boxes(b, from = 0, to = b.length) {
    const out = [];
    for (let at = from; at + 8 <= to && out.length < 4096;) {
      let len = be32(b, at), head = 8;
      if (len === 1 && at + 16 <= to) { len = be64(b, at + 8); head = 16; }
      else if (len === 0) len = to - at;
      if (len < head) break;
      out.push([ascii(b, at + 4, at + 8), at + head, Math.min(to, at + len), at + len]);
      at += len;
    }
    return out;
  }
  const mp4Child = (b, box, type) => box && mp4Boxes(b, box[1], box[2]).find((x) => x[0] === type);
  // The `moov` box at the top of an MP4 file's head: [its bytes], or where it is (after
  // the samples: its offset), or nothing
  function mp4Moov(b) {
    for (const box of mp4Boxes(b)) {
      if (box[0] === "moov") return box[3] <= b.length ? { moov: b.subarray(box[1], box[2]) } : {};
      if (box[3] > b.length) return box[0] === "mdat" ? { at: box[3] } : {};
    }
    return {};
  }
  // AAC in MP4: the format from its sample entry, the tags from iTunes' `ilst`
  function m4aTags(b, moovBody) {
    const info = {};
    const m = moovBody || mp4Moov(b).moov;
    if (!m) return info;
    const root = [null, 0, m.length];
    for (const trak of mp4Boxes(m).filter((x) => x[0] === "trak")) {
      const mdia = mp4Child(m, trak, "mdia");
      const hdlr = mp4Child(m, mdia, "hdlr");
      if (!hdlr || ascii(m, hdlr[1] + 8, hdlr[1] + 12) !== "soun") continue;
      const stsd = mp4Child(m, mp4Child(m, mp4Child(m, mdia, "minf"), "stbl"), "stsd");
      const entry = stsd && mp4Boxes(m, stsd[1] + 8, stsd[2])[0];
      if (!entry || entry[0] !== "mp4a") break;
      const channels = (m[entry[1] + 16] << 8) | m[entry[1] + 17];
      const esds = mp4Boxes(m, entry[1] + 28, entry[2]).find((x) => x[0] === "esds");
      let format = "AAC", rate = 0, kbps = 0;
      if (esds) {
        // ES descriptor > DecoderConfig (its average bitrate) > DecoderSpecificInfo
        const d = m.subarray(esds[1] + 4, esds[2]);
        const desc = (at) => { let len = 0, i = at + 1; for (let k = 0; k < 4; k++) { const v = d[i++]; len = (len << 7) | (v & 127); if (!(v & 128)) break; } return [d[at], i, len]; };
        let [, at] = desc(0);
        const flags = d[at + 2];
        at += 3 + (flags & 0x80 ? 2 : 0) + (flags & 0x40 ? 1 + d[at + 3 + (flags & 0x80 ? 2 : 0)] : 0) + (flags & 0x20 ? 2 : 0);
        const [tag, body] = desc(at);
        if (tag === 4) {
          kbps = Math.round(be32(d, body + 9) / 1000);
          const [t5, asc, ascLen] = desc(body + 13);
          if (t5 === 5) {
            ({ format, rate } = audioConfig(d, asc * 8, Math.min(d.length, asc + ascLen) * 8));
          }
        }
      }
      info.format = `${format}  ${kbps ? `${kbps} kbps  ` : ""}${rate ? `${rate / 1000} kHz  ` : ""}${channelsName(channels)}`;
      break;
    }
    // udta > meta (a full box: 4 bytes of version and flags first) > ilst
    const meta = mp4Child(m, mp4Child(m, root, "udta"), "meta");
    const ilst = meta && mp4Child(m, [null, meta[1] + 4, meta[2]], "ilst");
    const want = { "\u00a9nam": "title", "\u00a9ART": "artist", "\u00a9alb": "podcast", "\u00a9day": "date" };
    for (const item of ilst ? mp4Boxes(m, ilst[1], ilst[2]) : []) {
      const key = want[String.fromCharCode(m[item[1] - 4], m[item[1] - 3], m[item[1] - 2], m[item[1] - 1])];
      const data = mp4Child(m, item, "data");
      if (key && data && !info[key]) info[key] = clean(new TextDecoder().decode(m.subarray(data[1] + 8, data[2])));
    }
    return info;
  }
  // The tags after a DSD file's samples (`b` from where dsdHead says)
  function dsdTailTags(b, dff) {
    const info = {};
    const id3 = (body) => {
      const t = id3v2(body);
      if (t) for (const [key, v] of Object.entries(t.tags)) if (!info[key]) info[key] = v;
    };
    if (!dff) { id3(b); return info; }
    for (let at = 0, k = 0; k < 64 && at + 12 <= b.length; k++) {
      const id = ascii(b, at, at + 4), len = be64(b, at + 4), body = b.subarray(at + 12, at + 12 + len);
      if (id === "DIIN") {
        const want = { DITI: "title", DIAR: "artist" };
        for (let p = 0; p + 12 <= body.length;) {
          const key = want[ascii(body, p, p + 4)], l = be64(body, p + 4);
          if (key && !info[key]) info[key] = text8(body, p + 16, p + 16 + be32(body, p + 12));
          p += 12 + l + (l & 1);
        }
      } else if (id === "ID3 ") id3(body);
      at += 12 + len + (len & 1);
    }
    return info;
  }
  // .ay (ZXAYEMUL): big-endian pointers relative to where they stand; the first song's
  // name, the file's author
  function ayemulTags(b) {
    if (ascii(b, 0, 8) !== "ZXAYEMUL") return {};
    const rel = (at) => (at + 1 < b.length ? at + (((b[at] << 8) | b[at + 1]) << 16 >> 16) : -1);
    const str = (at) => { if (at < 0 || at >= b.length) return ""; let e = at; while (e < b.length && b[e]) e++; return text8(b, at, Math.min(e, at + 256)); };
    const songs = rel(18), first = Math.min(b[17], b[16]);
    return { title: songs >= 0 ? str(rel(songs + 4 * first)) : "", artist: str(rel(12)) };
  }
  // VTX: after the header (16 bytes, 14 in the old one: capitals, no year) the title and
  // the author, NUL-terminated
  function vtxTags(b) {
    let at = /^(ay|ym)/.test(ascii(b, 0, 2)) ? 16 : 14;
    const str = () => { const s = at; while (at < b.length && b[at]) at++; return text8(b, s, Math.min(at++, s + 254)); };
    const title = str();
    return { title, artist: str() };
  }
  function moduleTags(b, name) {
    const ext = name.split(".").pop().toLowerCase();
    let m;
    if (ascii(b, 0, 17) === "Extended Module: ") m = { title: text8(b, 17, 37), format: "XM", channels: b[68] | (b[69] << 8) };
    else if (ascii(b, 44, 48) === "SCRM") {
      let ch = 0;
      for (let i = 0; i < 32; i++) if (b[64 + i] < 16) ch++;
      m = { title: text8(b, 0, 28), format: "S3M", channels: ch };
    } else if (ascii(b, 0, 4) === "IMPM") {
      let ch = 0;
      for (let i = 0; i < 64; i++) if (b[64 + i] <= 64 || b[64 + i] === 100) ch++;
      m = { title: text8(b, 4, 30), format: "IT", channels: ch };
    } else if (/^(ProTracker 3|Vortex Tracker II)/.test(ascii(b, 0, 18))) {
      const ts = ascii(b, b.length - 4, b.length), turbo = ts === "02TS" || ts === "03TS" || b[98] !== 0x20;
      const chips = ts === "03TS" ? 3 : turbo ? 2 : 1;
      m = { title: text8(b, 0x1e, 0x3e), artist: text8(b, 0x42, 0x62), format: turbo ? "PT3 TurboSound" : "PT3", channels: 3 * chips, ay: true };
    } else if (ascii(b, 0, 9) === "TFMcom1.1") {
      // NUL-terminated strings after the head, up to the first channel's stream: title, author
      const s = ascii(b, 34, b[10] | (b[11] << 8)).split("\u0000"), at = 35 + s[0].length;
      m = { title: text8(b, 34, at), artist: text8(b, at, at + (s[1] || "").length), format: "TFC TurboFM (2 YM2203)", channels: 6, chip: true };
    } else if (ext === "saa") m = { format: "E-Tracker (SAA1099)", channels: 6, chip: true };
    else if (ext === "pt2") m = { title: text8(b, 101, 131), format: "PT2", channels: 3, ay: true };
    else if (ext === "stc") m = { format: "STC", channels: 3, ay: true };
    else if (ext === "stp") m = { title: ascii(b, 10, 38) === "KSA SOFTWARE COMPILATION OF " ? text8(b, 38, 63) : "", format: "STP", channels: 3, ay: true };
    else if (ext === "st3") m = { title: ascii(b, 9, 37) === "KSA SOFTWARE COMPILATION OF " ? text8(b, 37, 64) : "", format: "ST3", channels: 3, ay: true };
    else if (ext === "pt1") m = { title: text8(b, 0x45, 0x63), format: "PT1", channels: 3, ay: true };
    else if (ext === "asc") {
      const n = b[8], at = 9 + n + 19, ksa = ascii(b, 9 + n, at) === "ASM COMPILATION OF ";
      m = { title: ksa ? text8(b, at, at + 20) : "", artist: ksa && ascii(b, at + 20, at + 24) === " BY " ? text8(b, at + 24, at + 44) : "", format: "ASC", channels: 3, ay: true };
    } else if (ext === "psg") m = { format: "PSG", channels: 3, ay: true };
    else if (ext === "ay") m = { ...ayemulTags(b), format: "AY (Z80)", channels: 3, ay: true };
    else if (ext === "vtx") m = { ...vtxTags(b), format: /^ym/i.test(ascii(b, 0, 2)) ? "VTX (YM)" : "VTX", channels: 3, ay: true };
    else if (ext === "ym") m = { format: "YM", channels: 3, ay: true };
    else if (ext === "ayc") m = { format: "AYC", channels: 3, ay: true };
    else if (ext === "st1") m = { format: "ST1", channels: 3, ay: true };
    else if (ext === "as0") m = { format: "AS0", channels: 3, ay: true };
    else if (ext === "sqt") {
      const turbo = ascii(b, b.length - 4, b.length) === "02TS";
      m = { format: turbo ? "SQT TurboSound" : "SQT", channels: turbo ? 6 : 3, ay: true };
    }
    else {
      const magic = ascii(b, 1080, 1084);
      const ch = /^\d\dCH$/.test(magic) ? Number(magic.slice(0, 2)) : /^\dCHN$/.test(magic) ? Number(magic[0]) : 4;
      m = { title: text8(b, 0, 20), format: "MOD", channels: ch };
    }
    return { title: m.title, artist: m.artist, format: `${m.format}${m.ay ? " (AY)" : m.chip ? "" : " module"}  ${m.channels} channels` };
  }
  // VGM: the chips from the header, the GD3 tag (UTF-16LE strings: track, game, system,
  // author, each English then Japanese, then the date)
  const VGM_CHIPS = [[0x5c, "YMF262 (OPL3)"], [0x50, "YM3812 (OPL2)"], [0x54, "YM3526 (OPL)"], [0x58, "Y8950"],
    [0x0c, "SN76489"], [0x10, "YM2413"], [0x2c, "YM2612"], [0x30, "YM2151"], [0x44, "YM2203"], [0x48, "YM2608"], [0x74, "AY-3-8910"]];
  function vgmTags(b) {
    const ver = le32(b, 8), start = ver >= 0x150 && le32(b, 0x34) ? 0x34 + le32(b, 0x34) : 0x40, info = {};
    const chips = VGM_CHIPS.filter(([at]) => at + 4 <= start && le32(b, at) & 0x3fffffff)
      .map(([at, name]) => `${name} ${((le32(b, at) & 0x3fffffff) / 1e6).toFixed(2)} MHz`);
    info.format = `VGM ${(ver >> 8).toString(16)}.${(ver & 0xff).toString(16).padStart(2, "0")}  ${chips.join(" + ")}`;
    const g = le32(b, 0x14) ? 0x14 + le32(b, 0x14) : 0;
    return Object.assign(info, g ? gd3Tags(b.subarray(g)) : {});
  }
  // MIDI: the first track's name (meta 3) the title, the copyright (meta 2) the artist
  function midiTags(b) {
    const be = (i, n) => { let v = 0; for (let k = 0; k < n; k++) v = v * 256 + (b[i + k] || 0); return v; };
    const tracks = be(10, 2), info = { format: `MIDI  format ${be(8, 2)}  ${tracks} track${tracks === 1 ? "" : "s"}` };
    let at = 8 + be(4, 4);
    for (let t = 0; t < tracks && ascii(b, at, at + 4) === "MTrk"; t++) {
      const end = Math.min(b.length, at + 8 + be(at + 4, 4));
      let p = at + 8, status = 0;
      const vlq = () => { let v = 0; for (let k = 0; k < 4 && p < end; k++) { const c = b[p++]; v = v * 128 + (c & 127); if (!(c & 128)) break; } return v; };
      while (p < end) {
        if (vlq() > 0 && t === 0 && info.title) break;          // the head of a track is enough
        const c = b[p];
        if (c === 0xff) {
          const kind = b[p + 1]; p += 2;
          const n = vlq(), s = text8(b, p, p + n);
          if (kind === 3 && t === 0 && !info.title && s) info.title = s;
          if (kind === 2 && !info.artist && s) info.artist = s;
          p += n;
          if (kind === 0x2f) break;
        } else if (c === 0xf0 || c === 0xf7) { p++; p += vlq(); }
        else {
          if (c & 0x80) { status = c; p++; }
          p += (status & 0xe0) === 0xc0 ? 1 : 2;
        }
      }
      at = end;
      if (t >= 1) break;                                      // names live in the first tracks
    }
    return info;
  }
  // The GD3 tag (`b` from its start): track, author, game as the podcast, date
  function gd3Tags(b) {
    if (b.length < 12 || ascii(b, 0, 4) !== "Gd3 ") return {};
    const body = b.subarray(12, 12 + le32(b, 8));
    const s = new TextDecoder("utf-16le").decode(body.subarray(0, body.length & ~1)).split("\u0000").map(clean);
    const pick = (i) => s[i] || s[i + 1] || "";
    return { title: pick(0), podcast: pick(2), artist: pick(6), date: s[8] || "" };
  }
  // The tags of a file from its first bytes (`name`: its file name, for the kind)
  function tagsOf(b, name) {
    let info = {};
    try {
      if (ascii(b, 0, 4) === "fLaC") info = flacTags(b);
      else if (ascii(b, 0, 4) === "RIFF" && ascii(b, 8, 12) === "WAVE") info = wavTags(b);
      else if (ascii(b, 0, 4) === "Vgm ") info = vgmTags(b);
      else if (ascii(b, 0, 4) === "MThd") info = midiTags(b);
      else if (ascii(b, 0, 4) === "DSD " || ascii(b, 0, 4) === "FRM8") info = { format: (dsdHead(b) || {}).format };
      else if (ascii(b, 0, 4) === "OggS") info = oggTags(b);
      else if (ascii(b, 4, 8) === "ftyp") info = m4aTags(b);
      else if (/\.(mod|xm|s3m|it|pt3|ts|pt2|pt1|stc|stp|st3|sqt|asc|psg|ay|ym|vtx|ayc|st1|as0|tfc|saa)$/i.test(name)) info = moduleTags(b, name);
      else {
        const t = id3v2(b);
        info = Object.assign({}, t ? t.tags : {});
        const f = adtsFormat(b, t ? t.end : 0) || loasFormat(b) || mpegFormat(b, t ? t.end : 0);
        if (f) info.format = f;
      }
    } catch { /* a damaged head: what was read so far */ }
    for (const k of Object.keys(info)) if (!info[k]) delete info[k];
    return info;
  }

  function readCookie(name) {
    try {
      const m = global.document.cookie.match(new RegExp("(?:^|; )" + name.replace(/\W/g, "") + "=([^;]*)"));
      return m ? m[1] : null;
    } catch { return null; }
  }
  function writeCookie(name, value) {
    try {
      global.document.cookie = `${name.replace(/\W/g, "")}=${value}; path=/; max-age=31536000; SameSite=Lax`;
    } catch { /* cookies blocked: the choice lasts until the page is left */ }
  }

  function injectStyle(doc) {
    if (doc.getElementById("tp-style")) return;
    const style = doc.createElement("style");
    style.id = "tp-style";
    style.textContent = CSS;
    doc.head.append(style);
  }

  /**
   * Turns the links into a playlist played in the text-mode window.
   * Episode info comes from the links' data attributes (all optional):
   *   data-file, data-title, data-artist, data-podcast, data-date,
   *   data-size (bytes), data-format (e.g. "MPEG-1 Layer III  192 kbps CBR  44.1 kHz  Stereo").
   * Returns a controller or null if there are no links: open(index), close() (stops),
   * fold() / unfold() (the bar at the bottom and back), offer({ href, at, links, page })
   * (folded and paused on a track to go on with), setLinks(list) (another list,
   * closed), adopt(list) (another page's links, the music going on), audio, active
   * (a track in the window or the bar), current (its address), setLang(code) (another
   * language, the player going on).
   */
  // --- WebAssembly engine ---------------------------------------------------------
  // With options.engine ({ wasm, worklet }: URLs of audiocore's module and worklet.js),
  // MP3 plays through Web Audio instead of an <audio> element: the page downloads the
  // file (paced: about two minutes ahead), the worklet decodes it with audiocore. That
  // makes gapless playback possible: the next track is fetched ahead and starts on the
  // very next sample. The object below stands in for the <audio> element: the same
  // properties, methods and events the player uses.
  /**
   * How the engine downloads a stream and when it is heard: one set of parameters for every
   * kind of file (`all`), and per kind (`mp3`, `flac`, `wav`, `dsd`, `ogg`, `aac`, `vgm`) the
   * ones that differ. The site sets them (the `buffering` option: a URL of a JSON object
   * `{ all: {...}, flac: {...}, ... }`; the site application's admin pages, "Player"), else
   * the defaults below. Tracker modules, AY music, TFC, SAA and MIDI are downloaded whole:
   * none of this is for them.
   *
   * Where the bytes are kept: nowhere but in memory. The page fetches ranges of the file
   * (HTTP Range, `chunk` seconds of it each) and hands every one to the worklet, which keeps
   * what is not decoded yet and drops what was played. Nothing goes to the browser's HTTP
   * cache for later (each range is asked once; a seek asks again from its byte), nothing to
   * disk. The next track (gapless) is fetched the same way, `initial` seconds of it.
   *
   * - `reserve`  s   the most downloaded ahead of what plays (seconds of the stream);
   * - `initial`  s   ahead right after a start or a seek: the reserve grows from it…
   * - `growth`   ×   …to `growth` times what has played since (a listener who clicks through
   *                  a track fetches a few seconds a click, not minutes), up to `reserve`;
   * - `maxMb`    MB  and never more bytes ahead than this (DSD64 is 700 KB a second);
   * - `first`    s   the first request after a start or a seek: small, so the sound starts
   *                  as soon as it is in;
   * - `chunk`    s   each later request (less while the reserve is smaller)…
   * - `chunkMinKb`, `chunkMaxKb`  …within these sizes;
   * - `wait`         hold the sound until `prime` seconds are in (at a start, after a seek,
   *                  when the bytes ran out), rather than play each piece as it comes (a
   *                  stutter on a slow line); a gapless change goes on at once either way;
   * - `prime`    s   how many.
   */
  class Buffering {
    constructor() { this.sets = { all: { ...Buffering.DEFAULTS }, live: { ...Buffering.DEFAULTS, ...Buffering.LIVE } }; }
    // the site's settings over the defaults (unknown names and bad values are left out)
    set(json) {
      const clean = (o) => {
        const out = {};
        for (const [k, v] of Object.entries(o || {})) {
          if (!(k in Buffering.DEFAULTS)) continue;
          if (k === "wait" ? typeof v === "boolean" : Number.isFinite(v) && v >= 0) out[k] = v;
        }
        return out;
      };
      const all = { ...Buffering.DEFAULTS, ...clean(json && json.all) };
      this.sets = { all };
      for (const kind of Buffering.KINDS) {
        if (json && json[kind]) this.sets[kind] = { ...all, ...clean(json[kind]) };
      }
      // a live stream: its own defaults over every kind's (that `wait` is for clicking
      // through a track; the air has no seek), then its own settings
      this.sets.live = { ...all, ...Buffering.LIVE, ...clean(json && json.live) };
    }
    // the parameters of a kind of stream
    of(kind) { return this.sets[kind] || this.sets.all; }
  }
  Buffering.KINDS = ["mp3", "flac", "wav", "dsd", "ogg", "aac", "vgm", "live"];
  // a live stream waits by default whatever every kind does (a second: radiod gives a new
  // listener the last seconds of the air, so it starts at once and keeps them ahead)
  Buffering.LIVE = Object.freeze({ wait: true, prime: 1 });
  Buffering.DEFAULTS = Object.freeze({ reserve: 120, initial: 8, growth: 2, maxMb: 32, first: 4,
    chunk: 20, chunkMinKb: 256, chunkMaxKb: 4096, wait: true, prime: 3 });
  const CHUNK = 512 * 1024;             // bytes per range request before the rate is known
  // the stream's bytes a second: its bitrate once decoding says it, else a guess from the
  // link (size and length); 0 if neither
  const rateOf = (t) => (t.bitrate ? t.bitrate * 125 : t.guess);
  // tracker modules: small, downloaded whole, rendered by the engine (no <audio> fallback)
  const TRACKER = /\.(mod|xm|s3m|it|pt3|ts|pt2|pt1|stc|stp|st3|sqt|asc|psg|ay|ym|vtx|ayc|st1|as0)$/i;
  const AY = /\.(pt3|ts|pt2|pt1|stc|stp|st3|sqt|asc|psg|ay|ym|vtx|ayc|st1|as0)$/i;
  // TFC (TurboFM, two YM2203) and E-Tracker (the SAM Coupé's SAA1099): small, whole, as
  // AY music, rendered at the chips' own rate; no patterns or registers to show: their
  // views are the ones of MP3
  const TFC = /\.(tfc|saa)$/i;
  // FLAC: the engine decodes it as it downloads, as MP3 (its views are the ones of MP3)
  const FLAC = /\.flac$/i;
  // WAV: the same way (uncompressed: a seek asks for its head and the bytes from the frame)
  const WAV = /\.wav$/i;
  // DSD (DSF, DSDIFF): the same way, turned into PCM by the engine; a seek asks for its
  // head and the bytes from a seek unit a little before the time (the engine drops those)
  const DSD = /\.(dsf|dff)$/i;
  // Ogg Vorbis and Opus: the same way; a seek asks for its head and the bytes from a little before
  // the time (the engine finds a page there and drops up to the time); the length is the
  // last page's granule position, read from the file's tail
  const OGG = /\.(ogg|oga|opus)$/i;
  // VGM (OPL chips): a log of register writes, played as it downloads; a .vgz unpacked on
  // the way (DecompressionStream). A seek downloads it again from the start: the chips'
  // state at a time is what the commands before it made (the files are small)
  const VGM = /\.vg[mz]$/i;
  // AAC: ADTS (`.aac`) or MP4 (`.m4a`, `.m4b`, `.mp4`); an MP4 stream asks for the bytes
  // it needs (its `moov` box after the samples, the sample a seek starts before)
  const AAC = /\.(aac|m4a|m4b|mp4|loas)$/i;
  // a live stream (LOAS: a DAB+ station the site relays): one request without a range, as
  // long as it plays; no length, no seek; a pause closes it, playing again takes it live
  const LIVE = /\.loas$/i;
  // its bytes a second before decoding says (no size, no length on its link): DAB+ at
  // 64 kbit/s, the common rate (its stations have 32 to 128): the seconds the worklet waits
  // for are near what they say (else it waited for 100 KB — 12 s of the air)
  const LIVE_RATE = 8000;
  // the seconds of it ahead that are a full "Buf" bar when the site waits for none
  const PRIME_LIVE = 3;
  // a live stream that broke is asked again after 0.25, 0.5, 1 s, then every 2 s
  const LIVE_RETRY_FIRST = 250, LIVE_RETRY_MAX = 2000;
  const ADTS = /\.aac$/i;
  // MIDI: the whole file (small; a format 1 file's tracks follow each other), played on a
  // SoundFont of which the engine asks only the parts its notes need (see wasmAudio)
  const MIDI = /\.(mid|midi|kar)$/i;
  const whole = (url) => TRACKER.test(pathOf(url)) || TFC.test(pathOf(url)) || MIDI.test(pathOf(url));
  // the format the engine is told for AY music whose file doesn't say it (audiocore's ay::Format)
  const AY_FORMATS = { pt2: 1, stc: 2, stp: 3, st3: 4, pt1: 5, sqt: 6, asc: 7, saa: 8, psg: 9, ay: 10, ym: 11, vtx: 12, ayc: 13, st1: 14, as0: 15 };
  const ayFormat = (url) => AY_FORMATS[(pathOf(url).match(/\.(\w+)$/) || [])[1]?.toLowerCase()] || 0;                 // AY music: it depends on the machine it plays as
  // the machines AY music plays as (audiocore's ay::Machine, in its order)
  const MACHINES = [{ id: "pentagon", name: "Pentagon" }, { id: "spectrum128", name: "Spectrum 128" }];
  const MACHINES_RATE = [3500000 / 71680, 50];   // their frame rates: the songs' tempo
  // the chip and the stereo layout of AY music (audiocore's ay::Chip, ay::Stereo, in order)
  const CHIPS = [{ id: "ay", name: "AY-3-8910" }, { id: "ym", name: "YM2149" }];
  const STEREOS = ["abc", "acb", "mono"]
    .map((id) => ({ id, name: id === "mono" ? "Mono" : id.toUpperCase() }));
  // The path of a link's file: for a local file (a blob: URL, see LocalFiles) its name,
  // given after "#" (a fetch leaves that part out), so its kind is known by extension.
  const pathOf = (url) => {
    try {
      const u = new URL(url, global.location.href);
      return u.protocol === "blob:" ? decodeURIComponent(u.hash.slice(1)) : u.pathname;
    } catch { return ""; }
  };
  // The readings of the debug panel (I), for the whole page (a player, the engine
  // it has now and the ones before it): a gauge has its now — the mean of its samples over
  // about the last second; none for 2.5 s: unknown — and its most, the largest sample since
  // the page opened or the maxima were reset; a counter its total since then; a rate (tick)
  // is a gauge of events a second. Cheap enough to keep always: a few additions a sample.
  function meters() {
    const clock = () => global.performance.now();
    const gauges = new Map(), counts = new Map(), rates = new Map();
    let since = Date.now();
    const api = {
      add(k, v) {
        if (!Number.isFinite(v)) return;
        let x = gauges.get(k);
        if (!x) gauges.set(k, x = { sum: 0, n: 0, now: NaN, max: NaN, from: 0, seen: -1e9 });
        const t = clock();
        if (t - x.seen > 2500) { x.sum = 0; x.n = 0; x.now = NaN; x.from = t; }   // on again after a quiet time
        x.sum += v;
        x.n++;
        x.seen = t;
        if (!(v <= x.max)) x.max = v;
        if (t - x.from >= 1000) { x.now = x.sum / x.n; x.sum = 0; x.n = 0; x.from = t; }
      },
      // `v` more of something a second (time spent, frames): a gauge of its sum a second;
      // the first after a quiet time only starts the count
      spend(k, v) {
        let r = rates.get(k);
        const t = clock();
        if (!r || t - r.last > 2500) { rates.set(k, r = { sum: 0, from: t, last: t }); return; }
        r.sum += v;
        r.last = t;
        if (t - r.from >= 1000) { api.add(k, r.sum * 1000 / (t - r.from)); r.sum = 0; r.from = t; }
      },
      tick: (k) => api.spend(k, 1),
      bump(k, n = 1) { counts.set(k, (counts.get(k) || 0) + n); },
      now(k) {
        const x = gauges.get(k);
        if (!x || clock() - x.seen > 2500) return NaN;
        return Number.isNaN(x.now) ? x.sum / x.n : x.now;
      },
      max: (k) => (gauges.has(k) ? gauges.get(k).max : NaN),
      total: (k) => counts.get(k) || 0,
      // since when (Unix ms) the maxima and totals are
      get since() { return since; },
      reset() {
        for (const x of gauges.values()) x.max = NaN;
        counts.clear();
        since = Date.now();
      },
    };
    return api;
  }
  const DBG = meters();
  // the page's long tasks (over 50 ms of its own thread: the window and its keys wait),
  // where the browser tells them (Chromium)
  let longTasks = false;
  function watchLongTasks() {
    if (longTasks || !global.PerformanceObserver || !(global.PerformanceObserver.supportedEntryTypes || []).includes("longtask")) return;
    longTasks = true;
    try {
      new global.PerformanceObserver((list) => {
        for (const e of list.getEntries()) { DBG.bump("long"); DBG.add("long", e.duration); }
      }).observe({ type: "longtask" });
    } catch { /* not here */ }
  }
  // Bytes `from`..`to` of a file (both inclusive; `to` omitted: the rest) as a fetch
  // Response. A local file (blob:) is sliced as it is, not every browser takes Range
  // there; a file of the site is asked for with Range.
  // Local files by their blob: URL (without the "#name"), given by the page that made
  // them (LocalFiles): read straight from the file. Fetching a blob: URL fails in Chrome
  // for a file picked through the File System Access API; slicing the file does not.
  const files = new Map();
  const blobs = new Map();
  // The music itself never goes into the browser's cache (`no-store`: it would only swell
  // it; every byte comes from the server, kept in memory while it is needed); `cached` —
  // the site's static files (a SoundFont), the browser's cache as usual.
  async function getBytes(url, from, to, signal, cached = false) {
    if (url.startsWith("blob:")) {
      const key = url.split("#")[0];
      if (!blobs.has(key)) blobs.set(key, files.get(key) || await (await global.fetch(key, { signal })).blob());
      const b = blobs.get(key), end = to === undefined ? b.size : Math.min(b.size, to + 1);
      if (from >= b.size && b.size) return new Response(null, { status: 416 });
      return new Response(b.slice(from, end), {
        status: from || to !== undefined ? 206 : 200,
        headers: { "Content-Range": `bytes ${from}-${Math.max(from, end - 1)}/${b.size}` },
      });
    }
    const cache = cached ? "default" : "no-store";
    const res = await global.fetch(url, to === undefined && !from ? { signal, cache } : { signal, cache, headers: { Range: `bytes=${from}-${to ?? ""}` } });
    DBG.bump("net.req");
    DBG.bump("net.bytes", Number(res.headers.get("Content-Length")) || 0);
    return res;
  }
  // gzip unpacked as the pieces come: write() them, each unpacked piece goes to `out`;
  // close() once all are written, resolved when the last is out
  function inflater(out) {
    const ds = new global.DecompressionStream("gzip"), w = ds.writable.getWriter(), r = ds.readable.getReader();
    const reading = (async () => {
      try {
        for (;;) {
          const { done, value } = await r.read();
          if (done) break;
          out(value.buffer.byteLength === value.byteLength ? value.buffer : value.slice().buffer);
        }
      } catch (e) { global.console.warn(`textplayer: gzip: ${e.message}`); }
    })();
    return {
      write: (buf) => { w.write(new Uint8Array(buf)).catch(() => {}); },
      close: () => { w.close().catch(() => {}); return reading; },
      abort: () => { w.abort().catch(() => {}); },
    };
  }
  // quasar-sink: a program that plays on a DAC bit for bit (a Raspberry Pi in the home
  // network, see github.com/extoor/audiocore, sink/). It takes the worklet's messages and
  // bytes, so the engine below drives it as it drives its worklet. A page on HTTPS may not
  // open ws:// into the local network (mixed content): the browser extension of
  // quasar-sink does. Its content script marks the page (data-quasar-sink on <html>) and
  // answers window messages { quasarSink: ... } of the page's own origin: "devices" (the
  // names the visitor gave and whether the device is this computer, no addresses or
  // tokens), "connect" (a hidden frame of the
  // extension hands the page a MessagePort whose other end its service worker holds: the
  // worker opens the WebSocket and says the token — not a frame of the tab, or Chrome
  // marks the HTTPS page insecure), "close". The port carries the worklet's protocol both
  // ways; the extension says "hello" once in, "denied" for a wrong token, "gone" when the
  // connection ends. "connect" with peek (extension 0.4.0, quasar-sink 0.6.0): the device's
  // outputs only, without taking it over from whoever plays there.
  //
  // Without the extension (textplayer 0.49.0, quasar-sink 0.13.0): quasar-sink on this
  // computer, straight from the page — ws://127.0.0.1:7700 is no mixed content, and
  // Chrome asks the visitor once whether the site may reach apps on this computer. Only
  // when the visitor connects it (Options › Output): a page never knocks by itself, or
  // every visitor would be asked. The key comes as the extension's does (`token` while
  // the device pairs) and stays in this site's localStorage; the device is "here". The
  // page speaks the extension's link itself (its sink/extension/link.js): the worklet's
  // messages as JSON, a stream's bytes as binary frames (its id, 4 bytes little-endian,
  // then the bytes), the device's sound back as { t: "vis", buf }.
  const sinkBridge = (() => {
    const doc = global.document, KEY = "quasarSink";
    const HERE = "here", URL_HERE = "ws://127.0.0.1:7700", STORE = "quasar-sink", PIECE = 1 << 20;
    const ext = () => !!doc && doc.documentElement.hasAttribute("data-quasar-sink");
    // this page, to quasar-sink: what it plays there is its own when it looks (`look`)
    const ME = global.crypto && global.crypto.randomUUID ? global.crypto.randomUUID() : Math.random().toString(36).slice(2);
    // an extension before 0.8.0 knows no looking: it would take the device
    const looks = () => {
      if (!ext()) return !!direct;
      const [a, b] = doc.documentElement.getAttribute("data-quasar-sink").split(".").map(Number);
      return a > 0 || b >= 8;
    };
    const stored = () => {
      try {
        const v = JSON.parse(global.localStorage.getItem(STORE) || "null");
        return v && typeof v.token === "string" && v.token ? { token: v.token, name: typeof v.name === "string" && v.name ? v.name.slice(0, 40) : "quasar-sink" } : null;
      } catch { return null; }
    };
    let direct = stored();
    const there = () => ext() || !!direct;
    // the devices' short names (quasar-sink 0.18.3, `--alias` or its own page: "Pi" for
    // quasar-gentooplayer), by device id, as they said last: kept for the next page
    const ALIASES = "quasar-sink-names", ALIAS = /^[^<>"&\\\u0000-\u001f\u007f]{1,24}$/;
    let aliases = {};
    try {
      const v = JSON.parse(global.localStorage.getItem(ALIASES) || "{}");
      for (const [id, a] of Object.entries(v && typeof v === "object" ? v : {})) if (typeof a === "string" && ALIAS.test(a)) aliases[id] = a;
    } catch { /* none kept */ }
    // a device's alias as it says now (null: none); true when it changed
    const aliasSet = (id, a) => {
      const now = typeof a === "string" && ALIAS.test(a.trim()) ? a.trim() : null;
      if ((aliases[id] || null) === now) return false;
      if (now) aliases[id] = now; else delete aliases[id];
      try { global.localStorage.setItem(ALIASES, JSON.stringify(aliases)); } catch { /* this page only */ }
      return true;
    };
    const named = (d) => (aliases[d.id] ? { ...d, name: aliases[d.id] } : d);
    // the page around took the key (back from quasar-sink's page, 0.51.0): read again —
    // our own word after `pair` finds the same key and does nothing
    // the page around dropped a key quasar-sink no longer takes: dropped here too
    global.addEventListener("quasar-sink-ask", () => {
      if (direct && !stored()) { direct = null; lan = []; tell(); }
    });
    global.addEventListener("quasar-sink-paired", () => {
      const v = stored();
      if (!v || (direct && v.token === direct.token)) return;
      direct = v;
      tell();
      directAsk({ t: "devices" }).then(lanTake);
    });
    // and the devices in the network the device here carries the page to (quasar-sink
    // 0.14.0, `relay`): "lan:<its id>", named by its host
    let lan = [];
    const lanName = (id) => id.replace(/^quasar-/, "").slice(0, 40);
    const directList = () => (direct ? [{ id: HERE, name: direct.name, local: true },
      ...lan.map((id) => ({ id: `lan:${id}`, name: lanName(id), local: false }))].map(named) : []);
    // one question to the device here, its answer (null: none)
    function directAsk(q) {
      return new Promise((done) => {
        let ws, over = false;
        const end = (v) => {
          if (over) return;
          over = true;
          global.clearTimeout(timer);
          try { ws.close(); } catch { /* closed */ }
          done(v);
        };
        const timer = global.setTimeout(() => end(null), q.t === "find" ? 30000 : 8000);
        try { ws = new global.WebSocket(URL_HERE); } catch { end(null); return; }
        ws.onopen = () => ws.send(JSON.stringify(Object.assign({ token: direct ? direct.token : "" }, q)));
        ws.onmessage = (x) => {
          let v;
          try { v = JSON.parse(x.data); } catch { return; }
          if (v && typeof v.t === "string") end(v);
        };
        ws.onerror = ws.onclose = () => end(null);
      });
    }
    const lanTake = (v) => {
      if (!v || v.t !== "devices" || !Array.isArray(v.list)) return;
      lan = v.list.map((d) => d && d.id).filter((id) => typeof id === "string" && /^[a-z0-9-]{1,63}$/.test(id));
      for (const d of v.list) if (d && lan.includes(d.id)) aliasSet(`lan:${d.id}`, d.alias);
      tell();
    };
    // the WebSocket to the device here, carried over a MessagePort as the extension's link;
    // `to`: carried on by it to that device in the network
    function directLink(peek, to, look) {
      const ch = new global.MessageChannel(), port = ch.port2;
      let ws, open = false, done = false, keep = 0;
      const queue = [];
      const end = () => {
        if (done) return;
        done = true;
        global.clearInterval(keep);
        try { ws.close(); } catch { /* closed */ }
        port.postMessage({ t: "gone" });
        port.close();
      };
      try { ws = new global.WebSocket(URL_HERE); } catch { global.queueMicrotask(end); return ch.port1; }
      ws.binaryType = "arraybuffer";
      const send = (x) => (open ? ws.send(x) : queue.push(x));
      ws.onopen = () => {
        // no key (forgotten, or the site's data cleared): refused, as a key not taken
        if (!direct) {
          done = true;
          try { ws.close(); } catch { /* closed */ }
          port.postMessage({ t: "denied" });
          port.close();
          return;
        }
        const via = to ? { to } : {};
        if (peek) { ws.send(JSON.stringify(Object.assign({ t: "outputs", token: direct.token }, via))); return; }
        ws.send(JSON.stringify(Object.assign(look ? { t: "watch", token: direct.token, me: ME }
          : { t: "hello", token: direct.token, site: global.location.origin, me: ME }, via)));
        open = true;
        // one that only looks is taken for gone if it is silent
        if (look) keep = global.setInterval(() => ws.send('{"t":"keep"}'), 20000);
        for (const x of queue.splice(0)) ws.send(x);
      };
      ws.onmessage = (x) => {
        if (x.data instanceof ArrayBuffer) {
          if (x.data.byteLength > 24 && new Uint8Array(x.data, 0, 1)[0] === 1) port.postMessage({ t: "vis", buf: x.data }, [x.data]);
          return;
        }
        let v;
        try { v = JSON.parse(x.data); } catch { return; }
        if (v && typeof v.t === "string") port.postMessage(v);
      };
      ws.onclose = end;
      port.addEventListener("close", end);
      port.onmessage = (x) => {
        const v = x.data;
        if (!v || typeof v.t !== "string") return;
        if (v.t === "data" && v.buf instanceof ArrayBuffer) {
          const id = v.id >>> 0, all = new Uint8Array(v.buf);
          for (let at = 0; at < all.length; at += PIECE) {
            const piece = all.subarray(at, Math.min(all.length, at + PIECE));
            const frame = new Uint8Array(4 + piece.length);
            new DataView(frame.buffer).setUint32(0, id, true);
            frame.set(piece, 4);
            send(frame.buffer);
          }
        } else if (v.t === "close") end();
        else if (v.t !== "hello") send(JSON.stringify(v));
      };
      return ch.port1;
    }
    let list = [], asked = false, seq = 0;
    const watchers = new Set(), waiting = new Map();
    global.addEventListener("message", (e) => {
      const m = e.data;
      if (e.source !== global || e.origin !== global.location.origin || !m || typeof m[KEY] !== "string") return;
      if (m[KEY] === "devices" && Array.isArray(m.list)) {
        list = m.list.filter((d) => d && typeof d.id === "string" && typeof d.name === "string")
          .map((d) => ({ id: d.id, name: d.name.slice(0, 40), local: d.local === true }));
        watchers.forEach((f) => f(list.map(named)));
      } else if (m[KEY] === "port" && waiting.has(m.n)) {
        const w = waiting.get(m.n);
        waiting.delete(m.n);
        if (e.ports && e.ports[0]) w.ok(e.ports[0]); else w.no(new Error(String(m.error || "no port")));
      }
    });
    const ask = (what, extra) => global.postMessage(Object.assign({ [KEY]: what }, extra), global.location.origin);
    // Chrome's word on this site reaching this computer, after a socket failed: still asking
    // the visitor (a socket fails meanwhile) — waited for: "granted" | "denied"; blocked
    // (Chrome may block it without asking) — "denied"; else "" (no such permission, granted,
    // no answer within a minute)
    const chromeAsks = () => new Promise((done) => {
      const P = global.navigator && global.navigator.permissions;
      if (!P) { done(""); return; }
      const names = ["loopback-network", "local-network-access"];
      let left = names.length, over = false;
      const end = (v) => { if (!over) { over = true; global.clearTimeout(timer); done(v); } };
      const timer = global.setTimeout(() => end(""), 60000);
      for (const name of names) {
        P.query({ name }).then((st) => {
          if (st.state === "prompt") st.onchange = () => end(st.state === "granted" || st.state === "denied" ? st.state : "");
          else if (st.state === "denied") end("denied");
          else if (--left === 0) end("");
        }, () => { if (--left === 0) end(""); });
      }
    });
    // the device here asked for this site's key: { ok: true, name } or { why }
    const pairOnce = () => new Promise((done) => {
      let ws, over = false;
      const end = (v) => {
        if (over) return;
        over = true;
        global.clearTimeout(timer);
        try { ws.close(); } catch { /* closed */ }
        done(v);
      };
      const timer = global.setTimeout(() => end({ why: "down" }), 20000);  // Chrome's question waits for the visitor
      try { ws = new global.WebSocket(URL_HERE); } catch { end({ why: "down" }); return; }
      ws.onopen = () => ws.send(JSON.stringify({ t: "token" }));
      ws.onmessage = (x) => {
        let v;
        try { v = JSON.parse(x.data); } catch { return; }
        if (v && v.t === "token" && typeof v.token === "string" && v.token) {
          direct = { token: v.token, name: typeof v.name === "string" && v.name ? v.name.slice(0, 40) : "quasar-sink" };
          aliasSet(HERE, v.alias);
          try { global.localStorage.setItem(STORE, JSON.stringify(direct)); } catch { /* kept for this page only */ }
          tell();
          directAsk({ t: "devices" }).then(lanTake);
          // for the page: whatever asks for quasar-sink may stop asking
          try { global.dispatchEvent(new global.Event("quasar-sink-paired")); } catch { /* old browser */ }
          end({ ok: true, name: direct.name });
        } else if (v && v.t === "denied") end({ why: typeof v.why === "string" ? v.why : "paired" });
      };
      ws.onerror = ws.onclose = () => end({ why: "down" });
    });
    const tell = () => { if (!ext()) watchers.forEach((f) => f(directList())); };
    const tellAll = () => (ext() ? watchers.forEach((f) => f(list.map(named))) : tell());
    return {
      there,
      // the extension is on the page (it answers for the devices), or none: "here" only
      extension: ext,
      // a device's short name as it said on connecting (`hello`): the list again if new
      alias(id, a) { if (aliasSet(id, a)) tellAll(); },
      // the devices now, and each new list (the extension's options changed, the device
      // here connected or forgotten)
      watch(f) {
        watchers.add(f);
        if (!ext()) {
          global.queueMicrotask(() => f(directList()));
          if (direct && watchers.size === 1) directAsk({ t: "devices" }).then(lanTake);
        }
        else if (!asked) { asked = true; ask("devices"); } else global.queueMicrotask(() => f(list.map(named)));
      },
      // the device here: whether connected, connect it (its site's key, quasar-sink 0.16.0:
      // { ok: true, name }, or { why: "site" } — this site not allowed on its page yet —
      // or { why: "down" | … }), forget it (`ask`: and say so to the page — "quasar-sink-ask")
      paired: () => !!direct,
      pair() {
        // Chrome asking the visitor meanwhile fails the socket: asked again once allowed
        return pairOnce().then((r) => (r.why !== "down" ? r
          : chromeAsks().then((st) => (st === "granted" ? pairOnce() : st === "denied" ? { why: "blocked" } : r))));
      },
      forget(ask) {
        direct = null;
        lan = [];
        try { global.localStorage.removeItem(STORE); } catch { /* none */ }
        tell();
        if (ask) try { global.dispatchEvent(new global.Event("quasar-sink-ask")); } catch { /* old browser */ }
      },
      // where this site is allowed: quasar-sink's own page, back to this one after
      allowUrl: () => `http://127.0.0.1:7700/allow/${encodeURIComponent(global.location.origin + global.location.pathname)}`,
      // a connection to a device: { port, close() }
      connect(id, peek = false, look = false) {
        if ((id === HERE || id.startsWith("lan:")) && !ext()) {
          const port = directLink(peek, id.startsWith("lan:") ? id.slice(4) : null, look);
          return Promise.resolve({ port, close: () => { port.postMessage({ t: "close" }); global.setTimeout(() => port.close(), 0); } });
        }
        const n = ++seq;
        return new Promise((ok, no) => {
          waiting.set(n, { ok, no });
          ask("connect", { n, device: id, peek, look, me: ME });
          global.setTimeout(() => { if (waiting.delete(n)) no(new Error("the extension did not answer")); }, 5000);
        }).then((port) => ({ port, close: () => { port.close(); ask("close", { n }); } }));
      },
      // what plays on the device, whoever plays it (quasar-sink 0.22.0): `heard` gets each
      // `state`, then null when the connection is over (true: not to be tried again); the
      // answer: { say(message), close() }, or null — not from here
      look(id, heard) {
        if (!looks()) return null;
        let c = null, over = false;
        const end = (no) => { if (over) return; over = true; if (c) c.close(); heard(null, no); };
        this.connect(id, false, true).then((x) => {
          c = x;
          if (over) { c.close(); return; }
          c.port.onmessage = (e) => {
            const m = e.data || {};
            if (m.t === "state") { if (!over) heard(m); } else if (m.t === "gone" || m.t === "denied") end(m.t === "denied");
          };
        }, () => end(false));
        return {
          say: (m) => { if (c && !over) c.port.postMessage(m); },
          close: () => { if (over) return; over = true; if (c) c.close(); },
        };
      },
      // the device's outputs: { list: [{ id, name, usb, dsd, pcm }], auto } or null (an
      // older device or extension, no answer)
      outputs(id) {
        return this.connect(id, true).then((c) => new Promise((done) => {
          const end = (v) => { global.clearTimeout(timer); c.close(); done(v); };
          const timer = global.setTimeout(() => end(null), 4000);
          c.port.onmessage = (e) => {
            const m = e.data || {};
            if (m.t === "outputs" && Array.isArray(m.list)) {
              // its short name as it is now (quasar-sink 0.18.4; older: not said, kept as it was)
              if ("alias" in m) this.alias(id, m.alias);
              end({
                list: m.list.filter((x) => x && typeof x.id === "string" && typeof x.name === "string")
                  .map((x) => ({ id: x.id, name: x.name.slice(0, 60), usb: !!x.usb,
                    // the DSD modes it can do (quasar-sink 0.7.0; older: not said)
                    dsd: Array.isArray(x.dsd) ? x.dsd.filter((d) => typeof d === "string") : null,
                    // the rates it takes for DSD made PCM, 88.2 kHz times these (0.8.0)
                    pcm: Array.isArray(x.pcm) ? x.pcm.filter((k) => Number.isInteger(k)) : null })),
                auto: typeof m.auto === "string" ? m.auto : null,
              });
            } else if (m.t === "gone" || m.t === "denied") end(null);
          };
        })).catch(() => null);
      },
    };
  })();
  // "fLaC" and the STREAMINFO block (its 4-byte header and 34 bytes): a FLAC's seek head
  const FLAC_INFO = 42;
  // the resampler's qualities (audiocore's `resample::Quality`; the first is the default),
  // and "never": a quasar-sink output plays only the rates it takes, bit for bit
  const RESAMPLES = ["best", "high", "fast", "never"];
  // quasar-sink's `dsd`: "<mode>@<rate>@<filter>" (see sinkDsdOf) as the device takes it
  const dsdSay = (v) => {
    const [mode = "", rate = "", filter = ""] = String(v || "").split("@");
    return { t: "dsd", mode: mode || null, rate: rate === "" ? null : Number(rate), filter: filter || null };
  };
  // the files quasar-sink plays (the others play in the browser, by the engine there); a
  // live stream (LOAS) only on a device whose hello says `live` (0.17.0+; see message())
  const SINK_PLAYS = (url) => /\.mp3$/i.test(pathOf(url)) || FLAC.test(pathOf(url)) || WAV.test(pathOf(url))
    || DSD.test(pathOf(url)) || OGG.test(pathOf(url)) || AAC.test(pathOf(url));

  // cfg: { wasm, worklet, silence, gapless, buffering, machine, chip, stereo, sink, next(),
  // rate(url), fail(), head(url, bytes), cover(url, bytes), coverWanted(url), remote }; with
  // `remote` ({ connect(): Promise<{ port, close() }>, lost(why, text), notice(text),
  // link(url): Promise<{ url, until } | null> }) the worklet is quasar-sink's, through the
  // extension: no wasm here, the sound is on its DAC. A device that downloads (its hello
  // says `fetch`) gets the link of a file (`link`: signed for a closed section's) and
  // fetches each range itself (`fetch` → `got`), past the file's first request and its
  // picture, which the page still fetches (the tags and the cover are read here); a link
  // refused, or none, and the page fetches the rest itself, as before
  function wasmAudio(cfg) {
    const ev = new EventTarget();
    const fire = (type) => ev.dispatchEvent(new Event(type));
    const AC = global.AudioContext || global.webkitAudioContext;
    let ctx;
    // the device's own rate: a stream at another one is converted once, by the engine
    // (a windowed sinc), not again by the browser on its way to the device. An output
    // picked in the options (`sink`, a device id) is opened as the context's own, so
    // that its rate is that device's (setSinkId later would leave the old rate, and the
    // browser would convert again); one no longer there: the system's.
    // With quasar-sink (`remote`) the context only feeds the analysers, silently: on no
    // device at all (`sinkId` "none"), since the system's output is often the very DAC
    // quasar-sink holds exclusively, and a context there breaks off ("an error from the
    // audio device", Windows, 17.12.2026) and the analysers stop.
    const none = cfg.remote ? { latencyHint: "playback", sinkId: { type: "none" } } : null;
    for (const opts of [none, cfg.sink ? { latencyHint: "playback", sinkId: cfg.sink } : null, { latencyHint: "playback" }, undefined]) {
      if (opts === null) continue;
      try { ctx = new AC(opts); break; } catch { /* the next, plainer one */ }
    }
    const gain = ctx.createGain();
    gain.connect(ctx.destination);
    // Media keys and the system's "now playing" go to the page's media session, which
    // only exists while a media element plays: Web Audio alone has none. A silent file
    // (from the site, so media-src 'self' allows it) loops beside the engine for that.
    const keep = cfg.silence ? new Audio(cfg.silence) : null;
    if (keep) keep.loop = true;
    let node = null, port = null, dead = false;
    const remote = cfg.remote || null;
    let link = null, out = null;          // remote: the connection, and the DAC's format ("out")
    let fetches = false;                 // remote: the device downloads by a link (its hello says)
    let viaDevice = cfg.sinkFetch !== false;   // ... and the visitor lets it (else the page sends the bytes)
    // remote: the device's sound back (its `vis` pieces) for the analysers, played silently
    // on this context when it is heard; where the hearing is (its last `time`, on this clock)
    let shadow = null, visAsked = false, visId = 0, visNext = -1, visEnd = 0;
    // the device downloads the track itself: it can, the visitor lets it, and the file is the
    // site's own (a LOCAL file, a blob, it can't reach: the page sends those), and not a
    // live station (its one stream always goes through the page)
    const devGets = (t) => {
      if (!(fetches && viaDevice && t) || t.live) return false;
      try { const u = new URL(t.url, global.location.href); return /^https?:$/.test(u.protocol) && u.origin === global.location.origin; } catch { return false; }
    };
    // the visitor's choice of the analysers' sound: "device", "local" or "" — as the track's
    // bytes go (the device downloads them: its sound back; the page sends them: decoded here too)
    let visMode = cfg.sinkVis || "", visTapped = false;   // ...; an analyser listens
    let visLooked = true;                                  // ... and something draws it now (look)
    const visWanted = () => visMode === "device" || (visMode === "" && devGets(cur));
    const visSrcs = new Set();
    let heard = { id: 0, frames: 0, at: 0 }, heardAt = 0;
    let devVis = true, sinkVersion = "";                   // the device can send its sound back (its hello says)
    // remote: the analysers from here when the device's sound isn't wanted (or it can't send
    // it) and the page sends it the bytes: a second worklet decodes the same messages
    // silently into them, held back to where the device is heard (it starts as soon as it
    // has bytes, the device seconds later: it waits); not to the sample like the device's
    // own sound — up to a report (~0.1 s) behind
    let local = null, localPort = null, localOut = null, localRun = false, localWait = 0, localSkip = 0;
    let localHeard = { id: 0, frames: 0, at: 0 };
    const localQueue = [];
    const lpost = (m, transfer = []) => (localPort ? localPort.postMessage(m, transfer) : localQueue.push([m, transfer]));
    // the page is where the device's bytes come from (else the local worklet has none)
    const localFed = () => !devGets(cur);
    const localShown = () => visTapped && (!visWanted() || !devVis) && localFed();
    // the device's sound back asked or stopped by the choice, the decoding here with it
    function visApply() {
      if (!remote) return;
      const on = visWanted() && visTapped && visLooked;
      if (on && !visAsked) { visAsked = true; post({ t: "vis", on: true }); }
      if (!on && visAsked) { visAsked = false; post({ t: "vis", on: false }); visQuiet(); }
      localSync();
    }
    if (remote) {
      shadow = ctx.createGain();
      const mute = ctx.createGain();
      mute.gain.value = 0;
      shadow.connect(mute);
      mute.connect(ctx.destination);
    }
    const gets = new Map();              // remote: a range it fetches, by stream: what waits for its "got"
    const queue = [];                    // messages sent before the worklet is up
    const post = (m, transfer = []) => {
      // the same to the local worklet (its bytes copied: these go on), but its pause and
      // resume are its own (localSync), and what only the device does stays there
      if (local && m.t !== "pause" && m.t !== "resume" && m.t !== "vis" && m.t !== "fetch"
        && (m.t !== "data" || !devGets(byId(m.id)))) lpost(m.t === "data" ? Object.assign({}, m, { buf: m.buf.slice(0) }) : m);
      if (remote && m.t === "data") DBG.bump("sink.sent", m.buf.byteLength);
      if (port) port.postMessage(m, transfer); else queue.push([m, transfer]);
      if (m.t === "open") about(byId(m.id));
    };
    let shows = false;                   // remote: its hello says it shows what plays to its other players
    // remote: what a stream is, for the players that look at what plays there; a station
    // paused has no stream: its name alone
    function about(t) {
      if (!shows || !t) return;
      const d = duration(t), known = isFinite(d) && d > 0;
      const m = Object.assign({ t: "about" }, remote.about(t.url), { length: known ? d : 0, at: t.base || 0, live: !!t.live, seek: known && !t.live });
      if (!t.halted) m.id = t.id;
      const said = JSON.stringify(m);
      if (t.said === said) return;
      t.said = said;
      port.postMessage(m);
    }
    const taps = [];                     // analysers waiting for the node
    let engineVersion = "";              // what the worklet says (About)
    const ready = remote ? remote.connect().then((c) => {
      link = c;
      if (dead) { c.close(); return; }
      port = c.port;
      port.onmessage = (e) => message(e.data);
      // the output picked on the device, before anything plays (none: as it plays by itself)
      if (remote.output) port.postMessage({ t: "output", id: remote.output });
      // and how DSD goes out there (none: as the device does by itself)
      if (remote.dsd) port.postMessage(dsdSay(remote.dsd));
      for (const [m, t] of queue.splice(0)) port.postMessage(m, t);
    }) : (async () => {
      const res = await fetch(cfg.wasm);
      if (!res.ok) throw new Error(`${cfg.wasm}: ${res.status}`);
      const module = await WebAssembly.compile(await res.arrayBuffer());
      await ctx.audioWorklet.addModule(cfg.worklet);
      node = new global.AudioWorkletNode(ctx, "textplayer", {
        numberOfInputs: 0, outputChannelCount: [2], processorOptions: { module, gapless: cfg.gapless },
      });
      node.connect(gain);
      taps.splice(0).forEach((an) => node.connect(an));
      port = node.port;
      port.onmessage = (e) => message(e.data);
      for (const [m, t] of queue.splice(0)) port.postMessage(m, t);
    })();
    if (remote && cfg.wasm && cfg.worklet) {
      local = true;                      // its messages are kept from now on
      (async () => {
        const res = await fetch(cfg.wasm);
        if (!res.ok) throw new Error(`${cfg.wasm}: ${res.status}`);
        const module = await WebAssembly.compile(await res.arrayBuffer());
        await ctx.audioWorklet.addModule(cfg.worklet);
        if (dead) return;
        local = new global.AudioWorkletNode(ctx, "textplayer", {
          numberOfInputs: 0, outputChannelCount: [2], processorOptions: { module, gapless: cfg.gapless },
        });
        localOut = ctx.createGain();
        localOut.gain.value = 0;
        local.connect(localOut);
        localOut.connect(shadow);
        localPort = local.port;
        localPort.onmessage = (e) => {
          if (e.data && e.data.t === "time") {
            localHeard = { id: e.data.id, frames: e.data.frames, at: ctx.currentTime };
            engineStats(e.data);
            localSync();
          }
        };
        localPort.postMessage({ t: "pause" });
        for (const [m, t] of localQueue.splice(0)) localPort.postMessage(m, t);
        localSync();
      })().catch((e) => {
        global.console.warn(`textplayer: the local analyser: ${e && e.message}`);
        local = null;
        localQueue.length = 0;
      });
    }
    // the local worklet plays while the device is heard playing the same track, and waits
    // when it is ahead of it
    function localSync() {
      if (!localPort) return;
      localOut.gain.value = localShown() ? 1 : 0;
      global.clearTimeout(localWait);
      let run = false;
      if (!paused && cur && heard.id === cur.id && heard.frames > 0 && localShown()) {
        const now = ctx.currentTime;
        const dev = heard.frames / (cur.rate || 44100) + (now - heard.at);
        const own = localHeard.id === cur.id ? localHeard.frames / ctx.sampleRate + (localRun ? now - localHeard.at : 0) : 0;
        if (localRun) DBG.add("local.drift", Math.abs(own - dev) * 1000);
        if (own <= dev + 0.04) run = true;
        else localWait = global.setTimeout(localSync, Math.min(10000, (own - dev) * 1000));
        // behind (it starts on the device's first report; the device plays out its
        // buffer after a pause): the frames between dropped, once its last skip is done
        if (run && localRun && own < dev - 0.03 && now - localSkip > 0.5) {
          localSkip = now;
          DBG.bump("local.skips");
          localPort.postMessage({ t: "skip", id: cur.id, frames: Math.round((dev - own) * ctx.sampleRate) });
        }
      }
      if (run !== localRun) { localRun = run; localPort.postMessage({ t: run ? "resume" : "pause" }); }
    }
    // the debug page: a worklet here reports its thread's load, its longest quantum and its
    // memory (quasar-sink's reports have none of them)
    function engineStats(m) {
      if (m.load === undefined) return;
      DBG.add("engine.load", m.load * 100);
      DBG.add("engine.worst", m.worst);
      DBG.add("engine.mem", m.mem / 1048576);
    }
    ready.catch((e) => {
      if (dead) return;
      if (remote) remote.lost("gone", e && e.message);
      else { api.destroy(); cfg.fail(); }
    });
    // frames a second of `t`'s position: the context's (the engine converts every stream
    // to it), or quasar-sink's: it plays each stream at its own rate
    const fps = (t) => (remote ? (t && t.rate) || 44100 : ctx.sampleRate);

    // A track: one download of one file into one worklet stream. A seek is a new track
    // of the same file that starts at `base` seconds; it keeps the file's format.
    let seq = 0, cur = null, next = null, paused = true, ended = false;
    let refusal = null;                  // the site's last "no" for the playing track ({ status, url })
    let ticks = [];                      // downloads waiting for the next position report
    const tick = () => new Promise((r) => ticks.push(r));
    const byId = (id) => (cur && cur.id === id ? cur : next && next.id === id ? next : null);
    const duration = (t) => !t ? NaN : t.total > 0 ? t.total / t.rate
      : t.bitrate && t.size ? (t.size - t.start) * 8 / (t.bitrate * 1000) : NaN;
    const ahead = (t) => (rateOf(t) ? t.pending / rateOf(t) : t.pending / 2e5);
    // the bytes of sound after the head: from the size, else (a size not told: a file of
    // another origin whose Content-Range the page may not read, as a redirect to a
    // storage gives) from the length and the bitrate
    const body = (t) => (t.size > t.start ? t.size - t.start : rateOf(t) * duration(t) || 0);
    const params = (t) => cfg.buffering.of(t.live ? "live" : t.kind);
    // (a device that downloads itself, from quasar-sink 0.10.0, holds up to SINK_MB: the
    // bytes are its, not this page's — 23 s of DSD512 instead of 5.7)
    const maxBytes = (t) => (devGets(t) && sinkBig() ? Math.max(params(t).maxMb, SINK_MB) : params(t).maxMb) * 1048576;
    const sinkBig = () => {
      const [a, b] = sinkVersion.split(".").map(Number);
      return a > 0 || b >= 10;
    };
    // the seconds to have ahead now (see Buffering): only what plays grows it, so a track
    // fetched ahead for a gapless change gets `initial`
    const goal = (t) => {
      const p = params(t), played = t === cur && !t.seeking ? t.frames / fps(t) : 0;
      return Math.min(p.reserve, Math.max(p.initial, p.growth * played));
    };
    // the bytes of the next request: `first` seconds after a start or a seek, then `chunk`
    // (quasar-sink downloading itself: its bytes don't pass the page, and each request costs
    // a round trip and the server's start — at DSD512, 5.6 MB/s, pieces of 4 MB came barely
    // faster than they played: up to half the reserve a piece)
    const SINK_MB = 128, SINK_CHUNK = 16 << 20, SINK_EASY = 20, SINK_PACE = 1.5;
    const chunkOf = (t, device) => {
      const p = params(t), secs = t.asked ? Math.min(p.chunk, goal(t)) : p.first;
      if (!rateOf(t)) return CHUNK;
      const most = device ? Math.max(p.chunkMaxKb * 1024, Math.min(SINK_CHUNK, maxBytes(t) / 2)) : p.chunkMaxKb * 1024;
      return Math.min(most, Math.max(p.chunkMinKb * 1024, Math.round(rateOf(t) * secs)));
    };
    // the reserve full: `reserve` seconds, or as many as `maxMb` are
    // (live: what it keeps ahead is the seconds it waits for, the air comes no faster)
    const full = (t) => t.live ? params(t).prime || PRIME_LIVE : Math.min(params(t).reserve, rateOf(t) ? maxBytes(t) / rateOf(t) : params(t).reserve);

    function track(url, base, from) {
      const t = { id: ++seq, url, base, frames: 0, pending: 0, received: 0, done: false,
        rate: 0, total: -1, bitrate: 0, start: 0, padding: 0, size: 0, ctrl: null,
        kind: whole(url) ? "mod" : FLAC.test(pathOf(url)) ? "flac" : WAV.test(pathOf(url)) ? "wav"
          : DSD.test(pathOf(url)) ? "dsd" : OGG.test(pathOf(url)) ? "ogg" : AAC.test(pathOf(url)) ? "aac"
          : VGM.test(pathOf(url)) ? "vgm" : "mp3",
        file: null, seeking: false, view: null, seek: null, block: 0, granule: 0, warm: 0, head: 0,
        jump: -1, epoch: 0, asked: 0,        // range requests made (the first is `first` seconds)
        live: LIVE.test(pathOf(url)),
        guess: (cfg.rate && cfg.rate(url)) || (LIVE.test(pathOf(url)) ? LIVE_RATE : 0),   // bytes a second by the link (rateOf)
        starved: false };                      // the worklet waits for a few seconds of it
      if (from) Object.assign(t, { rate: from.rate, total: from.total, bitrate: from.bitrate,
        start: from.start, padding: from.padding, size: from.size, file: from.file, seek: from.seek, block: from.block,
        granule: from.granule, warm: from.warm, chained: from.chained, dsti: from.dsti });
      return t;
    }
    // quasar-sink: bytes `from`..`to` of `t`'s file, fetched by the device from the file's
    // link (asked anew when a third of its time is left); its "got" ({ status, size, n,
    // error, cancelled }); no link — { status: 0 } (the page fetches). With `SINK_EASY`
    // seconds ahead, at SINK_PACE times the sound's rate, not the line's (DSD512 is 45
    // Mbit/s: the page's own requests to the site waited behind it)
    async function sinkGet(t, from, to) {
      if (!t.link || t.link.until - Date.now() / 1000 < 300) {
        t.link = await remote.link(t.url).catch(() => null);
        if (!t.link) return { status: 0, error: "no link" };
      }
      if (t.ctrl.signal.aborted) return { cancelled: true };
      return new Promise((done) => {
        const end = (g) => { gets.delete(t.id); done(g); };
        gets.set(t.id, end);
        t.ctrl.signal.addEventListener("abort", () => end({ cancelled: true }), { once: true });
        const pace = rateOf(t) && ahead(t) >= Math.min(SINK_EASY, full(t) / 2) ? Math.round(rateOf(t) * SINK_PACE) : 0;
        post({ t: "fetch", id: t.id, url: t.link.url, from, to, pace });
      });
    }
    // quasar-sink: a piece of the sound the DAC got (see vis.rs there), played silently into
    // the analysers when it is heard: the device's position now is its last report and the
    // time since; a piece that follows the last one goes on right after it (no gaps or
    // overlaps from the report's jitter) unless that drifted more than 80 ms off; the next
    // track's first piece follows the last one of the track before (the device plays them
    // so)
    function visPiece(buf) {
      if (!shadow || paused || !(buf instanceof ArrayBuffer) || buf.byteLength < 28) return;
      const h = new DataView(buf);
      const id = h.getUint32(4, true), srate = h.getUint32(8, true), rate = h.getUint32(12, true);
      const pos = Number(h.getBigUint64(16, true)), n = (buf.byteLength - 24) >> 2;
      if (!byId(id) || !srate || rate < 3000 || rate > 384000 || !n) return;
      const now = ctx.currentTime;
      const on = heard.id === id ? now + (pos - heard.frames - (now - heard.at) * srate) / srate : now + 0.1;
      let when;
      if (id === visId && Math.abs(pos - visNext) <= 2) when = visEnd;
      else if (next && id === next.id && visId && pos < srate / 5) when = visEnd;
      else visQuiet();
      if (when === undefined || (heard.id === id && Math.abs(when - on) > 0.08)) when = on;
      const dur = n / rate;
      visId = id;
      visNext = pos + n * srate / rate;
      visEnd = when + dur;
      if (when + dur <= now) return;                      // heard already
      const ab = ctx.createBuffer(2, n, rate), s = new Int16Array(buf, 24, n * 2);
      const L = ab.getChannelData(0), R = ab.getChannelData(1);
      for (let i = 0; i < n; i++) { L[i] = s[2 * i] / 32768; R[i] = s[2 * i + 1] / 32768; }
      const src = ctx.createBufferSource();
      src.buffer = ab;
      src.connect(shadow);
      src.onended = () => visSrcs.delete(src);
      visSrcs.add(src);
      src.start(Math.max(when, now), Math.max(0, now - when));
    }
    // the pieces waiting to be heard dropped (a pause, a seek, another track)
    function visQuiet() {
      for (const src of visSrcs) { try { src.stop(); } catch { /* not started */ } }
      visSrcs.clear();
      visId = 0;
      visNext = -1;
    }
    function stop(t) {
      if (!t) return;
      if (shadow && t.id === visId) visQuiet();
      if (t.ctrl) t.ctrl.abort();
      post({ t: "drop", id: t.id });
    }
    // Downloads `t` from byte `offset` in chunks: one short range request each, made only
    // when the worklet runs low (see goal()). No connection is held open for minutes: a
    // paced long download got cut somewhere on the way (a proxy, a port forward) and the
    // player stalled. A failed request is retried with a growing delay while the track
    // is still wanted.
    // the debug page: a stream's range request, how long it took and how fast its bytes came
    // (the page's own, or the device's: "sink"); a local file's are no network's
    function netStats(t, t0, n, who = "net") {
      if (t.url.startsWith("blob:")) return;
      const ms = global.performance.now() - t0;
      DBG.add(`${who}.ms`, ms);
      if (n >= 65536 && ms > 0) DBG.add(`${who}.speed`, n / 1048576 / (ms / 1000));
    }
    // The site refused a file (see siteapp's private.rs): 401 — signed out (a session
    // ended): tried again as any failure (signing in, in another tab too, lets it go on),
    // told once; 403, 404, 410, 429 — not to be had (no access any more, no such file, a
    // limit reached): no more tries; told for the track playing, a track ahead is only
    // dropped (asked again when its turn comes). A local file is never refused.
    const REFUSED = new Set([401, 403, 404, 410, 429]);
    const httpError = (status) => Object.assign(new Error(`HTTP ${status}`), { status });
    function refused(t, status) {
      if (!REFUSED.has(status) || t.url.startsWith("blob:")) return false;
      if (status === 401) {
        if (!t.signedOut && t === cur) { t.signedOut = true; refusal = { status, url: t.url }; fire("refused"); }
        return false;
      }
      if (t === next) { stop(next); next = null; return true; }
      if (t === cur) { refusal = { status, url: t.url }; fire("refused"); }
      return true;
    }
    async function pump(t, offset) {
      const ctrl = t.ctrl = new AbortController();
      let pos = offset, tries = 0, out = offset, gz = null;
      // VGM: its GD3 tag is at the end; kept as the bytes pass (where: from the header)
      let gd3At = -1, gd3 = [];
      // to the worklet (the buffer is transferred: empty after); the file's first bytes
      // are its tags, for the player
      const deliver = (buf) => {
        if (out === 0 && cfg.head) cfg.head(t.url, new Uint8Array(buf.slice(0, 256 << 10)));
        // the picture: the file's metadata kept as it passes (copies: the buffer goes on),
        // until all of it is in (an ID3 tag, FLAC's blocks; at most COVER_MAX)
        if (out === 0 && cfg.cover && cfg.coverWanted(t.url)) t.meta = { parts: [], got: 0, need: -1 };
        if (t.meta && out === t.meta.got) {
          const m = t.meta;
          m.parts.push(new Uint8Array(buf.slice(0)));
          m.got += buf.byteLength;
          if (m.need < 0) { m.parts = [concat(m.parts)]; m.need = metaEnd(m.parts[0]); }
          if (m.need === 0 || m.need > COVER_MAX) t.meta = null;
          else if (m.need > 0 && m.got >= m.need) {
            t.meta = null;
            cfg.cover(t.url, concat(m.parts).subarray(0, m.need));
          }
        } else t.meta = null;
        // DSD: its tags are at the end (DSF: ID3v2, DSDIFF: DIIN or ID3 chunks; DST: its
        // index before them): asked for once, as soon as the head says where
        if (out === 0 && t.kind === "dsd") {
          const head = new Uint8Array(buf, 0, Math.min(buf.byteLength, 64 << 10));
          if (cfg.tags || (dsdHead(head) || {}).dst) dsdTail(t, head);
        }
        // Ogg: its length is at its end (the last page's granule position)
        if (out === 0 && t.kind === "ogg" && t.total <= 0) oggTail(t, new Uint8Array(buf, 0, Math.min(buf.byteLength, 64 << 10)));
        // MP4: its tags are in its `moov` box, which may be after the samples
        if (out === 0 && t.kind === "aac" && cfg.tags) m4aTail(t, new Uint8Array(buf.slice(0, 64 << 10)));
        if (t.kind === "vgm" && cfg.tags) {
          const b = new Uint8Array(buf);
          if (out === 0 && b.length >= 0x18 && le32(b, 0x14)) gd3At = 0x14 + le32(b, 0x14);
          const from = Math.max(0, gd3At - out), to = Math.min(b.length, gd3At + (64 << 10) - out);
          if (gd3At >= 0 && from < to) gd3.push(b.slice(from, to));
        }
        out += buf.byteLength;
        t.pending += buf.byteLength;
        post({ t: "data", id: t.id, buf }, [buf]);
      };
      // hands bytes on; returns how many came (a gzipped VGM: unpacked on the way, the
      // pace counted in the unpacked bytes the worklet holds)
      const give = (buf) => {
        const n = buf.byteLength;
        if (pos === 0 && t.kind === "vgm" && global.DecompressionStream) {
          const b = new Uint8Array(buf, 0, Math.min(2, n));
          if (b[0] === 0x1f && b[1] === 0x8b) {
            const z = gz = inflater(deliver);
            ctrl.signal.addEventListener("abort", () => z.abort());
          }
        }
        pos += n;
        t.received += n;
        if (gz) gz.write(buf);
        else deliver(buf);
        if (t === cur) fire("progress");
        return n;
      };
      // FLAC, WAV or DSD from the middle (a seek): the file's head first, the bytes from
      // `offset` on after it (not counted: the download goes on from `offset`)
      // A FLAC's head is only its STREAMINFO (the first block, 42 bytes with "fLaC"), made
      // the last one: the decoder needs nothing else, and the rest — a picture of a few MB,
      // tags — was fetched again at each seek (and sent on to quasar-sink, which waited
      // for all of it before a sound); a head that doesn't look so, as it is
      let short = t.kind === "flac" && t.head > FLAC_INFO;
      while ((t.kind === "flac" || t.kind === "wav" || t.kind === "dsd" || t.kind === "ogg") && t.head && !ctrl.signal.aborted) {
        try {
          const res = await getBytes(t.url, 0, (short ? FLAC_INFO : t.head) - 1, ctrl.signal);
          if (!res.ok) throw httpError(res.status);
          const buf = await res.arrayBuffer();
          if (short) {
            const b = new Uint8Array(buf);
            if (b.length === FLAC_INFO && b[0] === 0x66 && b[1] === 0x4c && b[2] === 0x61 && b[3] === 0x43
              && (b[4] & 0x7f) === 0 && b[5] === 0 && b[6] === 0 && b[7] === 34) b[4] |= 0x80;
            else { short = false; continue; }        // not as expected: the whole head
          }
          post({ t: "data", id: t.id, buf }, [buf]);
          break;
        } catch (e) {
          if (ctrl.signal.aborted) return;
          if (e.status && refused(t, e.status)) return;
          global.console.warn(`textplayer: ${t.url}: its head: ${e.message}; trying again`);
          await new Promise((r) => global.setTimeout(r, Math.min(15000, 1000 * 2 ** tries++)));
        }
      }
      // live: one request as long as it plays, its bytes on as they come (at the sound's
      // own pace: nothing to wait for); it ending (the relay restarted) — asked again
      while (t.live && !ctrl.signal.aborted) {
        try {
          const res = await global.fetch(t.url, { signal: ctrl.signal, cache: "no-store" });
          DBG.bump("net.req");
          if (!res.ok || !res.body) throw httpError(res.status);
          const r = res.body.getReader();
          for (;;) {
            const { done, value } = await r.read();
            if (done) break;
            tries = 0;
            t.signedOut = false;
            DBG.bump("net.bytes", value.byteLength);
            give(value.byteOffset || value.byteLength !== value.buffer.byteLength
              ? value.buffer.slice(value.byteOffset, value.byteOffset + value.byteLength) : value.buffer);
          }
          throw new Error("the live stream ended");
        } catch (e) {
          if (ctrl.signal.aborted) return;
          if (e.status && refused(t, e.status)) return;
          global.console.warn(`textplayer: ${t.url}: ${e.message}; trying again`);
          if (t === cur) fire("waiting");
          // the air goes on without us: soon again (a relay that restarted is back in a
          // second or two), at most every two seconds
          await new Promise((r) => global.setTimeout(r, Math.min(LIVE_RETRY_MAX, LIVE_RETRY_FIRST * 2 ** tries++)));
        }
      }
      if (t.live) return;
      // a module: the whole file at once (kept, so a replay needs no new download)
      while (t.kind === "mod" && !ctrl.signal.aborted) {
        try {
          if (!t.file) {
            const res = await getBytes(t.url, 0, undefined, ctrl.signal);
            if (!res.ok) throw httpError(res.status);
            t.file = await res.arrayBuffer();
            t.size = t.file.byteLength;
          }
          give(t.file.slice(0));
          break;
        } catch (e) {
          if (ctrl.signal.aborted) return;
          if (e.status && refused(t, e.status)) return;
          global.console.warn(`textplayer: ${t.url}: ${e.message}; trying again`);
          if (t === cur) fire("waiting");
          await new Promise((r) => global.setTimeout(r, Math.min(15000, 1000 * 2 ** tries++)));
        }
      }
      while (t.kind !== "mod" && !ctrl.signal.aborted) {
        // (a worklet waiting for its few seconds gets them, whatever the guess said)
        while (t.jump < 0 && !t.starved && (ahead(t) > (rateOf(t) ? goal(t) : 1) || t.pending > maxBytes(t)) && !ctrl.signal.aborted) await tick();
        if (ctrl.signal.aborted) return;
        // AAC in MP4: the bytes from where the engine asked (`want`); it was told (`jump`)
        if (t.jump >= 0) { pos = out = t.jump; t.jump = -1; }
        const epoch = t.epoch;
        // quasar-sink downloads the rest itself (see wasmAudio): past the first request and
        // the picture's bytes (a seek's from the start: no tags read there), by the file's link
        if (remote && fetches && viaDevice && !t.feed && (t.asked || offset) && !t.meta) {
          const t0 = global.performance.now();
          const g = await sinkGet(t, pos, pos + chunkOf(t, true) - 1);
          if (ctrl.signal.aborted) return;
          if (g.n) { DBG.bump("sink.fetch"); DBG.bump("sink.bytes", g.n); netStats(t, t0, g.n, "sink"); }
          if (g.cancelled) continue;                      // asked elsewhere meanwhile (`want`)
          if (g.status === 416) break;
          if (g.status === 206 || (g.status === 200 && !pos)) {
            t.asked++;
            if (g.size) t.size = g.size;
            const n = g.n || 0;
            pos += n; out += n; t.received += n; t.pending += n;
            tries = 0;
            if (t === cur) fire("progress");
            if (!n || (t.size && pos >= t.size)) break;
            continue;
          }
          // the link's time is past (or its session's): a new one, once; else the page
          // fetches the rest as before
          if (g.status === 403 && !t.relinked) { t.relinked = true; t.link = null; continue; }
          global.console.warn(`textplayer: quasar-sink: ${t.url} from byte ${pos}: ${g.error || `HTTP ${g.status}`}; fetched here`);
          t.feed = true;
          continue;
        }
        try {
          const t0 = global.performance.now();
          const res = await getBytes(t.url, pos, pos + chunkOf(t) - 1, ctrl.signal);
          t.asked++;
          // asked elsewhere meanwhile: these bytes are not wanted
          if (epoch !== t.epoch) { await res.arrayBuffer().catch(() => {}); continue; }
          if (res.status === 416) break;                  // asked past the end
          if (!res.ok) throw httpError(res.status);
          if (res.status !== 206) {
            // no range support: the whole file in one answer, usable only from the start
            if (pos) throw new Error("the server ignores Range");
            t.base = 0;
            give(await res.arrayBuffer());
            break;
          }
          const range = /\/(\d+)$/.exec(res.headers.get("Content-Range") || "");
          if (range) t.size = Number(range[1]);
          const body = await res.arrayBuffer();
          netStats(t, t0, body.byteLength);
          if (epoch !== t.epoch) continue;
          const n = give(body);
          tries = 0;
          t.signedOut = false;
          if (!n || (t.size && pos >= t.size)) break;
        } catch (e) {
          if (ctrl.signal.aborted) return;
          if (e.status && refused(t, e.status)) return;
          global.console.warn(`textplayer: ${t.url} from byte ${pos}: ${e.message}; trying again`);
          if (t === cur) fire("waiting");
          await new Promise((r) => global.setTimeout(r, Math.min(15000, 1000 * 2 ** tries++)));
        }
      }
      if (gz) await gz.close();
      if (gd3.length && !ctrl.signal.aborted) {
        const b = new Uint8Array(await new Blob(gd3).arrayBuffer());
        cfg.tags(t.url, gd3Tags(b));
      }
      if (ctrl.signal.aborted) return;
      t.done = true;
      post({ t: "end", id: t.id });
      if (t === cur) { fire("progress"); preload(); }
    }
    // DSD: the tags after the samples, one request (at most 1 MB; its picture wanted: the
    // whole tag) once the head is in
    async function dsdTail(t, b) {
      const h = dsdHead(b);
      if (!h || !h.tags || !h.end || h.tags >= h.end) return;
      try {
        let at = h.tags;
        // DST: its index first, if it has one (`DSTI`: where each frame's chunk is, for
        // exact seeks), the tags after it
        if (h.dst) {
          const res = await getBytes(t.url, at, at + 11, t.ctrl && t.ctrl.signal);
          if (!res.ok) return;
          const c = new Uint8Array(await res.arrayBuffer());
          if (c.length === 12 && ascii(c, 0, 4) === "DSTI") {
            const len = be64(c, 4);
            t.dsti = { at: at + 12, n: Math.floor(len / 12) };
            at += 12 + len + (len % 2);
          }
          if (!cfg.tags || at >= h.end) return;
        }
        // the whole tag if its picture is wanted (at most COVER_MAX), else 1 MB of it
        const most = cfg.cover && cfg.coverWanted(t.url) ? COVER_MAX : 1 << 20;
        const res = await getBytes(t.url, at, Math.min(h.end, at + most) - 1, t.ctrl && t.ctrl.signal);
        if (!res.ok) return;
        const tail = new Uint8Array(await res.arrayBuffer());
        cfg.tags(t.url, dsdTailTags(tail, h.dff));
        if (cfg.cover && ascii(tail, 0, 3) === "ID3") cfg.cover(t.url, tail);
      } catch { /* no tags: the file's name stays */ }
    }
    // Ogg: the length, from the last page of its Vorbis or Opus stream (one request for the file's
    // last 64 KB once its size is known)
    async function oggTail(t, b) {
      const head = oggSerial(b);
      if (head === null || !t.size) return;
      try {
        const from = Math.max(0, t.size - (64 << 10));
        const res = await getBytes(t.url, from, t.size - 1, t.ctrl && t.ctrl.signal);
        if (!res.ok) return;
        const g = oggLastGranule(new Uint8Array(await res.arrayBuffer()), head.serial);
        // a chained file: no length (guessed from the bitrate), seeks from its start
        if (g < 0) t.chained = true;
        if (g > head.skip && !(t.total > 0)) {
          t.total = g - head.skip;
          if (t === cur) fire("durationchange");
        }
      } catch { /* no length: it is guessed from the bitrate */ }
    }
    // AAC in MP4: the tags in its `moov` box; after the samples, one request for it
    async function m4aTail(t, b) {
      const where = mp4Moov(b);
      if (where.moov) { cfg.tags(t.url, m4aTags(null, where.moov)); return; }
      if (!where.at || !t.size || where.at >= t.size) return;
      try {
        const res = await getBytes(t.url, where.at, Math.min(t.size, where.at + (4 << 20)) - 1, t.ctrl && t.ctrl.signal);
        if (!res.ok) return;
        const m = mp4Moov(new Uint8Array(await res.arrayBuffer()));
        if (m.moov) cfg.tags(t.url, m4aTags(null, m.moov));
      } catch { /* no tags: the file's name stays */ }
    }
    // MIDI: the SoundFont's parts a piece asks for ([offset, length] each), downloaded
    // once and kept for the next pieces, handed to the worklet, then "fonted": it asks again
    const parts = new Map();
    async function fontParts(id, ranges) {
      const font = cfg.fonts[cfg.font];
      if (!font) { post({ t: "fail", id }); return; }       // no SoundFont: it can't play
      for (const [at, len] of ranges) {
        const key = `${cfg.font}:${at}:${len}`;
        let buf = parts.get(key);
        for (let tries = 0; !buf; tries++) {
          try {
            const res = await getBytes(font.url, at, at + len - 1, undefined, true);
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            buf = await res.arrayBuffer();
            parts.set(key, buf);
          } catch (e) {
            if (!byId(id) || tries >= 5) return;
            global.console.warn(`textplayer: ${font.url} from byte ${at}: ${e.message}; trying again`);
            await new Promise((r) => global.setTimeout(r, 1000 * 2 ** tries));
          }
        }
        if (!byId(id)) return;
        const copy = buf.slice(0);
        post({ t: "font", id, at, buf: copy }, [copy]);
      }
      post({ t: "fonted", id });
    }
    // gapless: once the current file is downloaded, fetch the next one ahead
    function preload() {
      if (!cfg.gapless || next || !cur || !cur.done) return;
      const url = cfg.next();
      // (a live stream is not taken ahead: its bytes would pile up, and play on late)
      if (!url || LIVE.test(pathOf(url))) return;
      next = track(url, 0);
      post({ t: "open", id: next.id, trim: 0, kind: next.kind, machine: cfg.machine, format: ayFormat(next.url), font: cfg.font });
      post({ t: "next", id: next.id });
      prime(next);
      pump(next, 0);
    }
    // --- tracker views: what a module plays, row by row ---
    // The worklet sends a module's patterns once and, as it renders, its rows and ticks
    // (audiocore's event words); they are applied as the sound leaves the speakers, the
    // output latency later, so the views keep time with what is heard.
    const ROW = 1, CHANNELS = 2, REGS = 3;    // event word tags (the top 4 bits)
    const viewOf = (t) => t.view || (t.view = {
      pat: null,                              // the patterns (MOD, XM), see patterns()
      pattern: -1, row: -1,                   // where the song is
      order: -1,                              // its position in the order list (a guess)
      channels: 0, vols: [], hits: [],        // per channel: volume 0..1, when (re)struck (ms)
      notes: [], instrs: [],                  // per channel: the last note and instrument
      chips: 0, regs: null,                   // AY music: the chips' registers 0..13 (14 a chip)
      changed: [], shapes: [], shaped: [],    // when each register last changed (ms); per chip
                                              // the envelope's last shape, when it was written
      queue: [],                              // [when (ms), words] not applied yet
    });
    // AY music (audiocore's aypattern::Patterns, kind 3): the same head, then per row and
    // chip 4 bytes (flags: 1 an envelope period, 2 a noise; the period, LE; the noise) and
    // its 3 cells of 8 bytes: note, sample, envelope, ornament, volume, effect, delay,
    // parameter.
    function ayPatterns(b, count, ch) {
      const chips = ch / 3, rowLen = chips * 28;
      const norders = b[4] | (b[5] << 8), orders = Array.from(b.subarray(6, 6 + norders));
      const rows = [], off = [];
      let at = 6 + norders;
      for (let p = 0; p < count && at + 2 <= b.length; p++) {
        const r = b[at] | (b[at + 1] << 8);
        rows.push(r);
        off.push(at + 2);
        at += 2 + r * rowLen;
      }
      const base = (p, r, chip) => off[p] + r * rowLen + chip * 28;
      return {
        kind: "ay", channels: ch, chips, rows, orders,
        cell: (p, r, c) => { const i = base(p, r, (c / 3) | 0) + 4 + (c % 3) * 8; return b.subarray(i, i + 8); },
        // the chip's envelope period and noise set on the row (null: not set)
        head: (p, r, chip) => {
          const i = base(p, r, chip);
          return { env: b[i] & 1 ? b[i + 1] | (b[i + 2] << 8) : null, noise: b[i] & 2 ? b[i + 3] : null };
        },
      };
    }
    // The byte form of audiocore's pattern::Patterns: kind, channels, count (u16), the
    // order list (u16 length, a byte each), then per pattern its rows (u16) and 5 bytes a
    // cell: note, instrument, volume, effect, parameter.
    function patterns(buf) {
      const b = new Uint8Array(buf), count = b[2] | (b[3] << 8), ch = b[1];
      if (b[0] === 3) return ayPatterns(b, count, ch);
      const norders = b[4] | (b[5] << 8), orders = Array.from(b.subarray(6, 6 + norders));
      const rows = [], off = [];
      let at = 6 + norders;
      for (let p = 0; p < count && at + 2 <= b.length; p++) {
        const r = b[at] | (b[at + 1] << 8);
        rows.push(r);
        off.push(at + 2);
        at += 2 + r * ch * 5;
      }
      return {
        kind: b[0] === 2 ? "xm" : "mod", channels: ch, rows, orders,
        cell: (p, r, c) => { const i = off[p] + (r * ch + c) * 5; return b.subarray(i, i + 5); },
      };
    }
    // applies the events that are due: the row and the channels' volumes
    function applyRows(v, now) {
      while (v.queue.length && v.queue[0][0] <= now) {
        const ev = v.queue.shift()[1];
        for (let i = 0; i < ev.length;) {
          const w = ev[i], tag = w >>> 28;
          if (tag === ROW) {
            const pattern = (w >>> 10) & 0x3ffff, row = w & 0x3ff;
            // a new pattern (or the same one again): its place in the order list, the next
            // one where it fits, else its first (jumps make this a guess)
            if (v.pat && (pattern !== v.pattern || row < v.row)) {
              const o = v.pat.orders;
              v.order = o[v.order + 1] === pattern ? v.order + 1
                : o.indexOf(pattern, v.order + 1) >= 0 ? o.indexOf(pattern, v.order + 1) : o.indexOf(pattern);
            }
            v.pattern = pattern;
            v.row = row;
            const p = v.pat;
            if (p && v.pattern < p.rows.length && v.row < p.rows[v.pattern]) {
              for (let c = 0; c < p.channels; c++) {
                const cell = p.cell(v.pattern, v.row, c);
                if (cell[0]) v.notes[c] = cell[0];
                if (cell[1]) v.instrs[c] = cell[1];
              }
            }
            i++;
          } else if (tag === CHANNELS) {
            const n = w & 0xffff;
            v.channels = n;
            for (let c = 0; c < n; c++) {
              const x = (ev[i + 1 + (c >> 2)] >>> (8 * (c & 3))) & 0xff;
              v.vols[c] = (x & 0x7f) / 127;      // the channel's peak, -48..0 dB
              if (x & 0x80) v.hits[c] = now;
            }
            i += 1 + Math.ceil(n / 4);
          } else if (tag === REGS) {
            // the AY chips' registers of a frame; 13 is 0xFF when the shape was not
            // written (a write restarts the envelope)
            const n = w & 0xff, len = 14 * n;
            if (v.chips !== n) Object.assign(v, { chips: n, regs: new Uint8Array(len), changed: [], shapes: [], shaped: [] });
            for (let k = 0; k < len; k++) {
              const x = (ev[i + 1 + (k >> 2)] >>> (8 * (k & 3))) & 0xff, r = k % 14, c = (k / 14) | 0;
              if (r === 13) {
                if (x !== 0xff) { v.shapes[c] = x; v.shaped[c] = now; v.changed[k] = now; }
                continue;
              }
              if (v.regs[k] !== x) v.changed[k] = now;
              v.regs[k] = x;
            }
            i += 1 + Math.ceil(len / 4);
          } else break;                        // unknown: the rest can't be read
        }
      }
    }
    function start(url, at) {
      if (!ended && at && cur && cur.url === url && cur.kind === "mod") {
        // a module seeks within its stream; the worklet says where it landed (a row start)
        if (cur.view) cur.view.queue = [];
        post({ t: "seek", id: cur.id, at });
        Object.assign(cur, { base: at, frames: 0, seeking: true });
        fire("timeupdate");
        return;
      }
      ended = false;
      if (!at && next && next.url === url) {           // already on its way: just switch
        stop(cur);
        cur = next;
        next = null;
        post({ t: "play", id: cur.id });
        visApply();
      } else {
        const from = cur && cur.url === url && cur.rate ? cur : null;
        stop(cur);
        stop(next);
        next = null;
        cur = track(url, at, from);
        visApply();
        // a seek: the byte for that time (constant bitrate), and the end cut kept exact
        let offset = at && from ? Math.floor(from.start + (at / duration(from)) * body(from)) : 0;
        if (cur.kind === "flac") {
          // FLAC: its head first, then the bytes from the last seek point before the time
          // (SEEKTABLE), the samples between dropped; without one, the byte guessed, and
          // the worklet says where the next frame really starts
          let skip = 0;
          if (offset && from.start > 0) {
            const target = Math.floor(at * from.rate);
            const p = (from.seek || []).filter(([s]) => s <= target).pop();
            if (p) { offset = from.start + p[1]; skip = target - p[0]; }
            cur.head = from.start;
            cur.seeking = true;
          } else offset = 0;
          post({ t: "open", id: cur.id, kind: "flac", skip, seek: !!offset });
          post({ t: "play", id: cur.id });
          pump(cur, offset);
        } else if (cur.kind === "wav") {
          // WAV: its head first, then the bytes from the very frame (its number times the
          // bytes per frame after the head)
          let first = 0;
          if (offset && from.start > 0 && from.block > 0) {
            first = Math.floor(at * from.rate);
            offset = from.start + first * from.block;
            cur.head = from.start;
            cur.seeking = true;
          } else offset = 0;
          post({ t: "open", id: cur.id, kind: "wav", first, seek: !!offset });
          post({ t: "play", id: cur.id });
          pump(cur, offset);
        } else if (cur.kind === "dsd") {
          // DSD: its head first, then the bytes from the seek unit (DSF: a group of blocks,
          // DSDIFF: a frame, DST: a DST frame) at least the filters' reach before the
          // time; the engine drops the frames up to the time. DST frames differ in size:
          // the frame's place from the file's index (one small request), else guessed
          // from the average size (the engine reads on to the next frame: near the time)
          let first = 0, skip = 0, unit = -1;
          if (offset && from.start > 0 && from.block > 0 && from.granule > 0) {
            const target = Math.floor(at * from.rate);
            first = Math.floor(Math.max(0, target - from.warm) / from.granule) * from.granule;
            skip = target - first;
            offset = from.start + (first / from.granule) * from.block;
            cur.head = from.start;
            cur.seeking = true;
            if (from.dsti && first / from.granule < from.dsti.n) unit = first / from.granule;
          } else offset = 0;
          const t = cur;
          const go = (o) => {
            if (cur !== t) return;
            post({ t: "open", id: t.id, kind: "dsd", first, skip, seek: !!o });
            post({ t: "play", id: t.id });
            pump(t, o);
          };
          if (unit < 0) go(offset);
          else {
            // an entry: the chunk's place (8 bytes), its length (4); from 12 bytes before
            // (the place may be the chunk's or its body's: the engine finds the chunk)
            const e = from.dsti.at + 12 * unit;
            getBytes(t.url, e, e + 11)
              .then((res) => (res.ok ? res.arrayBuffer() : null))
              .then((a) => {
                const b = a && new Uint8Array(a);
                const o = b && b.length === 12 ? be64(b, 0) - 12 : 0;
                go(o >= from.start && o < (from.size || Infinity) ? o : offset);
              }, () => go(offset));
          }
        } else if (cur.kind === "ogg") {
          // Ogg: its head first, then the bytes from about four seconds before the time (at
          // the average bitrate; a page may last two: an Opus decoder wants some of the
          // stream before the time to settle); the engine finds the next page, learns
          // where it is from its granule position and drops up to the time, and says
          // where it landed
          // (a chained file: from its start, the engine drops up to the time: its later
          // links' heads are not where a guess lands)
          let target = 0;
          if (offset && from.start > 0 && !from.chained) {
            target = Math.floor(at * from.rate);
            const d = duration(from);
            offset = Math.floor(from.start + Math.max(0, at - 4) / d * body(from));
            cur.head = from.start;
            cur.seeking = true;
          } else {
            if (offset && from.chained) target = Math.floor(at * from.rate);
            offset = 0;
          }
          post({ t: "open", id: cur.id, kind: "ogg", target, seek: !!offset || target > 0 });
          post({ t: "play", id: cur.id });
          pump(cur, offset);
        } else if (cur.kind === "aac") {
          // AAC: MP4 — from the file's start, the engine asks for the bytes of the sample
          // before the time (its sample table says where) and drops up to the time; ADTS —
          // the byte for the time at the average bitrate (no index), its first frame dropped
          // (with SBR the engine asks for bytes before it: the frames to its next header)
          let target = 0;
          if (at && from && from.rate) {
            target = Math.floor(at * from.rate);
            offset = ADTS.test(pathOf(url)) ? offset : 0;
            cur.seeking = true;
          } else offset = 0;
          post({ t: "open", id: cur.id, kind: "aac", target, at: offset, seek: !!target });
          post({ t: "play", id: cur.id });
          pump(cur, offset);
        } else if (cur.kind === "vgm") {
          // VGM: from the file's start again, the commands before the time run silently
          post({ t: "open", id: cur.id, kind: "vgm", at: at || 0, seek: !!at });
          if (at) cur.seeking = true;
          post({ t: "play", id: cur.id });
          pump(cur, 0);
        } else if (cur.kind === "mod") {
          post({ t: "open", id: cur.id, kind: "mod", machine: cfg.machine, format: ayFormat(cur.url), font: cfg.font });
          if (at) { post({ t: "seek", id: cur.id, at }); cur.seeking = true; }
          post({ t: "play", id: cur.id });
          pump(cur, 0);
        } else {
          post({ t: "open", id: cur.id, trim: offset ? from.padding : 0 });
          post({ t: "play", id: cur.id });
          pump(cur, offset);
        }
        prime(cur);
      }
      fire("durationchange");
      fire("timeupdate");
    }
    // tells the worklet how long `t` waits before it is heard (`prime` seconds, none without
    // `wait`) and how many bytes those seconds are by the link (0: unknown yet)
    function prime(t) {
      const p = params(t), seconds = p.wait ? p.prime : 0;
      post({ t: "prime", id: t.id, seconds, bytes: Math.round(rateOf(t) * seconds) });
    }
    function message(m) {
      switch (m.t) {
        case "hello":
          sinkVersion = typeof m.version === "string" ? m.version : "";
          fetches = !!m.fetch;
          devVis = !!m.vis;
          shows = !!m.remote;
          about(cur);
          about(next);
          if (remote && remote.alias) remote.alias(m.alias);
          visApply();                                      // "as the files": now it is known how they go
          // a device older than LOAS would take the radio's bytes as AAC and stay silent:
          // a live stream plays in the browser at once (one ahead is just not preloaded)
          if (remote && !m.live) {
            if (next && next.live) { stop(next); next = null; }
            if (cur && cur.live && !dead) remote.lost("unsupported");
          }
          break;
        case "vis":
          DBG.tick("sink.vis");
          visPiece(m.buf);
          break;
        case "got": {
          const end = gets.get(m.id);
          if (end) end(m);
          break;
        }
        case "engine":
          engineVersion = m.version || "";
          break;
        // asked by another player that looks at what plays there
        case "remote":
          if (remote && !dead) remote.asked(m.do, Number(m.at) || 0);
          break;
        case "format": {
          const t = byId(m.id);
          if (t && !t.rate) {
            // FLAC: the engine's bitrate is of the frames decoded so far (a quiet start
            // says a fifth of the file's): the file's average once its size and length are known
            const total = t.total > 0 ? t.total : m.total, size = t.size || 0;
            const bitrate = t.kind === "flac" && total > 0 && size > m.start && m.rate
              ? Math.round((size - m.start) * 8 * m.rate / total / 1000) : m.bitrate;
            Object.assign(t, { rate: m.rate, total, bitrate, start: m.start, padding: m.padding, seek: m.seek || null, block: m.block || 0,
              granule: m.granule || 0, warm: m.warm || 0 });
            if (t === cur) { fire("durationchange"); fire("loadedmetadata"); }
            about(t);
          }
          break;
        }
        case "tools": {
          // AAC: the tools of HE-AAC the engine found (the header may not say)
          const t = byId(m.id);
          if (t && cfg.heAac) cfg.heAac(t.url, m.tools, m.rate);
          break;
        }
        case "time":
          // during a module's seek, reports from before it are stale
          if (cur && m.id === cur.id && !cur.seeking) {
            if (m.frames > cur.frames) cur.starved = false;      // it plays again
            cur.frames = m.frames;
          }
          // the bytes it holds are its own, a seek or not: a FLAC seek decodes (and drops)
          // up to a seek point's distance before a sound, and the page must see them go
          if (cur && m.id === cur.id) {
            cur.pending = m.pending;
            DBG.add("buf.sec", ahead(cur));
            DBG.add("buf.mb", cur.pending / 1048576);
          }
          engineStats(m);
          if (remote) {
            // how often the device says where it is (a late report: the analyzer guesses longer)
            const t = global.performance.now();
            if (heardAt) DBG.add("sink.report", t - heardAt);
            heardAt = t;
            heard = { id: m.id, frames: m.frames, at: ctx.currentTime };
            localSync();
          }
          if (next && m.nextId === next.id) next.pending = m.nextPending;
          ticks.splice(0).forEach((r) => r());
          fire("timeupdate");
          break;
        case "waiting": {
          const t = byId(m.id);
          if (t) t.starved = true;
          DBG.bump("waits");
          ticks.splice(0).forEach((r) => r());
          fire("waiting");
          break;
        }
        case "patterns": {
          const t = byId(m.id);
          if (t) viewOf(t).pat = patterns(m.buf);
          break;
        }
        case "rows": {
          const t = byId(m.id);
          // heard the output latency after it was rendered
          const late = (ctx.outputLatency || ctx.baseLatency || 0.02) * 1000;
          if (t) viewOf(t).queue.push([global.performance.now() + late, m.ev]);
          break;
        }
        case "need":
          // MIDI: parts of its SoundFont, downloaded (or from those kept) and handed over
          if (byId(m.id)) fontParts(m.id, m.ranges);
          break;
        case "want": {
          // AAC in MP4: the download goes on from where the engine asks
          const t = byId(m.id);
          if (t) {
            t.epoch++;
            post({ t: "jump", id: t.id, at: m.at });
            if (t.done) { t.done = false; pump(t, m.at); }   // the download had ended: again
            else t.jump = m.at;
            ticks.splice(0).forEach((r) => r());
          }
          break;
        }
        case "seeked":
          if (cur && m.id === cur.id) { Object.assign(cur, { base: m.at, frames: 0, seeking: false }); fire("timeupdate"); }
          break;
        case "unsupported":
          // quasar-sink: not its format (a track ahead is just not preloaded); the one
          // playing plays in the browser
          if (remote) {
            if (next && m.id === next.id) { stop(next); next = null; } else if (!dead) remote.lost("unsupported");
            break;
          }
          // the engine was built without this format: the browser's <audio> plays it all
          global.console.warn(`textplayer: the engine has no ${m.kind}, playing with <audio>`);
          if (!dead) { api.destroy(); cfg.fail(); }
          break;
        case "error": {
          // quasar-sink: what went wrong, in its words (the DAC busy: who has it); it
          // stops there
          if (remote) {
            if (m.message) remote.notice(String(m.message));
            if (m.busy !== undefined || !byId(m.id) || byId(m.id) === cur) api.pause();
            break;
          }
          // a file the engine can't play: it ends at once (the next track follows)
          const t = byId(m.id);
          if (t) global.console.warn(`textplayer: ${t.url}: not a module the engine can play`);
          break;
        }
        // quasar-sink: the output picked is not there (unplugged): it plays on its own one
        case "output":
          if (remote && m.ok === false && remote.output) remote.notice(optsText.sinkOutGone);
          break;
        // quasar-sink: the DAC opened for the track (its format, rate, DoP); the connection
        // refused (the token) or ended
        case "out":
          out = { format: String(m.format || ""), rate: Number(m.rate) || 0, dop: !!m.dop, dsd: Number(m.dsd) || 0,
            filter: /^[a-z]+(-[a-z]+)*$/.test(m.filter || "") ? m.filter : "",
            // PCM resampled there (quasar-sink 0.18.0+): the stream's rate, and how well
            from: Number(m.from) || 0, resample: RESAMPLES.includes(m.resample) ? m.resample : "" };
          fire("timeupdate");
          // it may be another output than before (a DAC plugged in, or out)
          if (remote) remote.opened();
          break;
        // quasar-sink: something to know, the sound goes on (its DAC does not answer)
        case "notice":
          if (remote && m.message) remote.notice(String(m.message));
          break;
        // quasar-sink (0.19.0): another page plays there now
        case "taken":
        case "denied":
        case "gone":
          for (const end of [...gets.values()]) end({ cancelled: true });
          if (remote && !dead) remote.lost(m.t, m.why, shows);
          break;
        case "ended":
          if (!cur || m.id !== cur.id) break;
          if (m.next !== null && next && m.next === next.id) {
            cur = next;                                   // went on without a gap
            next = null;
            visApply();
            fire("advance");
            fire("durationchange");
            preload();
          } else {
            cur.frames = Math.round(((duration(cur) || 0) - cur.base) * fps(cur));
            ended = true;
            fire("ended");
          }
          break;
      }
    }

    const api = {
      NETWORK_IDLE: 1, HAVE_FUTURE_DATA: 3, preload: "auto",
      ctx,
      // the engine's version, once the worklet has said it
      get engineVersion() { return engineVersion; },
      // the site's last "no" for the playing track ("refused": { status, url })
      get refusal() { return refusal; },
      get src() { return cur ? cur.url : ""; },
      set src(url) { start(url, 0); },
      get paused() { return paused; },
      get ended() { return ended; },
      get duration() { return duration(cur); },
      get currentTime() { return cur ? cur.base + cur.frames / fps(cur) : 0; },
      set currentTime(t) {
        const d = duration(cur);
        if (cur && isFinite(d)) start(cur.url, Math.max(0, Math.min(d - 0.05, t)));
      },
      // quasar-sink keeps the samples as they are: the volume is the DAC's own
      get volume() { return remote ? 1 : gain.gain.value; },
      set volume(v) { if (!remote) gain.gain.value = v; fire("volumechange"); },
      get buffered() {
        const t = cur, end = t ? (t.done ? duration(t) : t.base + (t.bitrate ? t.received / (t.bitrate * 125) : 0)) : 0;
        return { length: t ? 1 : 0, start: () => (t ? t.base : 0), end: () => end || 0 };
      },
      get networkState() { return cur && !cur.done ? 2 : 1; },
      get readyState() { return cur && (cur.kind === "mod" ? cur.done : cur.pending > 0) ? 4 : 0; },
      // the site's Buffering settings came: downloads waiting go on by them
      buffering(json) { cfg.buffering.set(json); ticks.splice(0).forEach((r) => r()); },
      // the rate the browser plays at (the device's; the engine converts every stream to it)
      get outputRate() { return remote ? (out && out.rate) || 0 : ctx.sampleRate; },
      // quasar-sink: the track's name or length learnt since
      about() { about(cur); },
      // quasar-sink's: the DAC's format ({ format, rate, dop }, once a track opened it)
      get remote() { return remote ? { out, version: sinkVersion } : null; },
      // quasar-sink: whether it downloads the files itself (when it can; else the page
      // sends their bytes) and sends its sound back for the analyzer; both at once
      get sinkFetch() { return viaDevice; },
      set sinkFetch(on) { viaDevice = cfg.sinkFetch = !!on; visApply(); },
      // quasar-sink: how DSD goes out from now on (a DSD track playing goes on that way)
      get sinkDsd() { return remote ? remote.dsd || "" : ""; },
      set sinkDsd(mode) {
        if (!remote) return;
        remote.dsd = mode || "";
        if (port) port.postMessage(dsdSay(remote.dsd));
      },
      // where the analysers' sound comes from: "device", "local" (decoded here) or "" (none:
      // the device's own sound not wanted, and it downloads the files itself)
      get sinkVisFrom() {
        return !remote ? "" : visWanted() && devVis ? "device" : localFed() ? "local" : "";
      },
      get sinkVis() { return visMode; },
      set sinkVis(mode) {
        visMode = cfg.sinkVis = mode === "device" || mode === "local" ? mode : "";
        visApply();
      },
      // the rate the track's samples come at, once decoding says it (0 before): another
      // than outputRate is converted by the engine
      get sourceRate() { return cur ? cur.rate : 0; },
      // the seconds ahead that are a full reserve for what plays (the "Buf" bar's 100%)
      get bufferFull() { return cur ? full(cur) : cfg.buffering.of("mp3").reserve; },
      get gapless() { return cfg.gapless; },
      set gapless(on) {
        cfg.gapless = !!on;
        post({ t: "gapless", on: cfg.gapless });
        if (on) preload(); else { stop(next); next = null; }
      },
      // the machine AY music plays as (an index of MACHINES): a piece playing starts
      // again on the new one at the same place in the song (the tempo changes with it), a
      // preloaded one is loaded again
      // the chip and the stereo layout of AY music (indexes of CHIPS, STEREOS): at once
      get ayChip() { return cfg.chip; },
      set ayChip(c) { cfg.chip = c; post({ t: "ay", chip: cfg.chip, stereo: cfg.stereo }); },
      get ayStereo() { return cfg.stereo; },
      set ayStereo(s) { cfg.stereo = s; post({ t: "ay", chip: cfg.chip, stereo: cfg.stereo }); },
      // the resampler's quality (RESAMPLES), from the next stream on; "never": a device
      // plays only what it takes bit for bit (the browser's engine: the best)
      get resample() { return cfg.resample; },
      set resample(m) { cfg.resample = m; post({ t: "resample", mode: m }); },
      // the SoundFont MIDI plays on (an index of cfg.fonts): a piece playing starts again
      // on it at the same place, a preloaded one is loaded again
      get fonts() { return cfg.fonts; },
      get midiFont() { return cfg.font; },
      set midiFont(f) {
        cfg.font = f;
        if (next && MIDI.test(pathOf(next.url))) { stop(next); next = null; preload(); }
        if (cur && MIDI.test(pathOf(cur.url)) && !ended) {
          const at = cur.base + cur.frames / fps(cur), file = cur.file;
          stop(cur);
          cur = track(cur.url, at);
          cur.file = file;
          post({ t: "open", id: cur.id, kind: "mod", font: f });
          if (at) { post({ t: "seek", id: cur.id, at }); cur.seeking = true; }
          post({ t: "play", id: cur.id });
          pump(cur, 0);
          fire("durationchange");
          fire("timeupdate");
        }
      },
      get ayMachine() { return cfg.machine; },
      set ayMachine(m) {
        const old = MACHINES_RATE[cfg.machine];
        cfg.machine = m;
        if (next && AY.test(pathOf(next.url))) { stop(next); next = null; preload(); }
        if (cur && AY.test(pathOf(cur.url)) && !ended) {
          const at = (cur.base + cur.frames / fps(cur)) * old / MACHINES_RATE[m], file = cur.file;
          stop(cur);
          cur = track(cur.url, at);
          cur.file = file;                        // the bytes are kept: nothing to download
          post({ t: "open", id: cur.id, kind: "mod", machine: m, format: ayFormat(cur.url) });
          if (at) { post({ t: "seek", id: cur.id, at }); cur.seeking = true; }
          post({ t: "play", id: cur.id });
          pump(cur, 0);                            // (a pause stays: it is the worklet's own)
          fire("durationchange");
          fire("timeupdate");
        }
      },
      play() {
        if (ended && cur) start(cur.url, 0);
        // live, paused: its stream was closed — taken again where the air is now
        else if (cur && cur.halted) start(cur.url, 0);
        paused = false;
        post({ t: "resume" });
        localSync();
        if (keep) keep.play().catch(() => {});
        fire("play");
        return Promise.all([ctx.resume(), ready]).then(() => {});
      },
      pause() {
        paused = true;
        post({ t: "pause" });
        // live: nothing is kept while paused (the bytes would pile up, and play on late)
        if (cur && cur.live && !cur.halted) { stop(cur); cur.halted = true; about(cur); }
        if (shadow) visQuiet();
        localSync();
        if (keep) keep.pause();
        fire("pause");
      },
      // whether an analyser or the plugin is drawn now (the window open, the page seen):
      // quasar-sink computes its sound back only then (DSD512 — half a Raspberry Pi's core)
      look(on) {
        if (visLooked === !!on) return;
        visLooked = !!on;
        visApply();
      },
      // the analyser listens to the worklet's output (before the volume)
      tap(an) {
        // quasar-sink: the device's sound, once asked for (only while something shows it)
        if (shadow) {
          shadow.connect(an);
          visTapped = true;
          visApply();
        } else if (node) node.connect(an);
        else taps.push(an);
      },
      // what the module playing is at, for the tracker views; null for MP3
      tracker() {
        if (!cur || cur.kind !== "mod" || !cur.view) return null;
        applyRows(cur.view, global.performance.now());
        return cur.view;
      },
      destroy() {
        dead = true;
        global.clearTimeout(localWait);
        if (localPort) localPort.close();
        if (keep) { keep.pause(); keep.removeAttribute("src"); }
        stop(cur);
        stop(next);
        cur = next = null;
        if (link) link.close();
        ctx.close().catch(() => {});
      },
      addEventListener: (...a) => ev.addEventListener(...a),
      removeEventListener: (...a) => ev.removeEventListener(...a),
    };
    post({ t: "pause" });
    post({ t: "ay", chip: cfg.chip, stereo: cfg.stereo });
    post({ t: "resample", mode: cfg.resample });
    return api;
  }

  function attach(options) {
    const o = Object.assign({}, DEFAULTS, options);
    const doc = global.document;
    const links = typeof o.links === "string" ? [...doc.querySelectorAll(o.links)] : [...o.links];
    if (!links.length) return null;
    injectStyle(doc);
    watchLongTasks();

    const W = o.width;
    // the language and its texts (setLang: another one, the player going on)
    let lang = (o.lang || doc.documentElement.lang || "en").toLowerCase().split("-")[0];
    let help = HELP[lang] || HELP.en;
    let vizHelp = VIZ_HELP[lang] || VIZ_HELP.en;
    let about = ABOUT[lang] || ABOUT.en;
    let helpShown = false;                 // the H key: the help instead of the key line;
                                           // "viz": Shift+H, what the analyzer's mode shows
    let optsShown = false, optsAt = 0;     // the O key: the options instead of it, the row picked
    let optsPage = "", optsMainAt = 0;    // a page of them ("output", "zx"; "" the main one) and the main row to go back to
    const BROWSER = browserName();
    let cur = -1;
    // a time to be set once the track's length is known (resumeAt), and the time shown
    let held = null;
    // the track playing is a live stream (no length, no seek)
    const liveNow = () => (farA ? far.s.live : cur >= 0 && LIVE.test(pathOf(links[cur].href)));
    // The engine let go while nothing plays, its connection to quasar-sink with it: the
    // player closed, the page left, the connection broken on a pause. Where the track was
    // and how long it is (still shown, still sought in). Nobody holds the device then, no
    // timer and no socket is left to wake up after the computer's sleep; the engine is made
    // again by what plays next (engineBack, open).
    let rest = null;                       // { at, length }
    const letGo = () => {
      if (rest) return;
      rest = { at: position(), length: audio.duration };
      audio.pause();
      audio.destroy();
    };
    const length = () => (rest ? rest.length : audio.duration);
    // another player's on a quasar-sink, when that is what is shown (farShow): it, its track as a
    // link; and when this page's own was started last (0: never, or let go)
    let far = null, farA = null, ownStart = 0;
    const lead = () => farA || (cur >= 0 ? links[cur] : null);
    const lenNow = () => (farA ? far.s.length || NaN : length());
    const atNow = () => {
      if (!farA) return position();
      const at = far.s.at + (far.s.state === "playing" ? (global.performance.now() - far.since) / 1000 : 0);
      return far.s.length ? Math.min(far.s.length, at) : at;
    };
    const pausedNow = () => (farA ? far.s.state === "paused" : audio.paused);
    // a quasar-sink's volume is the DAC's own
    const volNow = () => (farA ? 1 : audio.volume);
    const position = () => (rest ? rest.at : held && held.a === audio && held.i === cur && !(audio.duration > 0) ? held.at : audio.currentTime);
    // closed (not folded into the bar): nothing playing to show; the links of a page the
    // site showed after the one the list played came from (adopt)
    let closed = true, shown = null;
    // the address of the page the list played came from (the site may show others meanwhile)
    let listPage = global.location.href;
    // detached (D): the Picture-in-Picture window the player is in, or null; the frames
    // of the analyzer come from the window it is shown in (a page in the background gets
    // none)
    const canDetach = !!global.documentPictureInPicture && global.isSecureContext !== false;
    // the player's font size there: its size on the page (base), and the one shown
    let pip = null, pipBase = 16, pipFont = 16;
    // F: the window full screen (where an element can be: not on an iPhone); on a touch
    // screen it opens so (the options), and there its font always fills the screen
    const touch = !!global.matchMedia && global.matchMedia("(pointer: coarse)").matches;
    const canFull = !!(doc.documentElement.requestFullscreen || doc.documentElement.webkitRequestFullscreen);
    let autoFull = readCookie(o.fullscreenCookie) ? readCookie(o.fullscreenCookie) === "1" : !!o.fullscreen;
    const frame = (f) => (pip || global).requestAnimationFrame(f);
    // Audio from another origin (without CORS) can't be fetched, nor read by Web Audio.
    const sameOrigin = links.every((a) => {
      try { return new URL(a.href, global.location.href).origin === global.location.origin; }
      catch { return false; }
    });
    // The WebAssembly engine when it is given and can run; else an <audio> element. If the
    // engine fails to load (old browser, blocked file), the element takes over.
    const canEngine = o.engine && o.engine.wasm && o.engine.worklet && sameOrigin
      && global.AudioWorkletNode && global.WebAssembly
      && links.every((a) => /\.mp3$/i.test(pathOf(a.href)) || FLAC.test(pathOf(a.href)) || WAV.test(pathOf(a.href)) || DSD.test(pathOf(a.href)) || OGG.test(pathOf(a.href)) || AAC.test(pathOf(a.href)) || VGM.test(pathOf(a.href)) || whole(a.href));
    // The audio output picked in the options (a device id; "": the system's): the
    // engine opens its context on it, an element is sent to it (setSinkId).
    let sink = readCookie(o.outputCookie) || "";
    // picked by the visitor (the cookie is there, the browser's own output too); not:
    // quasar-sink on this computer plays once it answers (sinkAuto)
    let sinkPicked = readCookie(o.outputCookie) !== null;
    // casting (below): the element on the device while connected; why it can't
    let cast = null, castNote = "";
    const engineCfg = {
      // the visitor's choice from the options (cookie) over the page's default
      wasm: o.engine.wasm, worklet: o.engine.worklet, silence: o.engine.silence,
      gapless: readCookie(o.gaplessCookie) ? readCookie(o.gaplessCookie) === "1" : o.gapless,
      sinkFetch: readCookie(o.sinkFetchCookie) !== "0",
      sinkVis: ["device", "local"].find((m) => m === readCookie(o.sinkVisCookie)) || "",
      resample: RESAMPLES.find((m) => m === readCookie(o.resampleCookie)) || RESAMPLES[0],
      buffering: new Buffering(),
      // a file's bytes a second by its link (size and length), before decoding says it
      rate: (url) => {
        const a = links.find((l) => l.href === url), size = Number(a && a.dataset.size), secs = Number(a && a.dataset.duration);
        return size > 0 && secs > 0 ? size / secs : 0;
      },
      machine: Math.max(0, MACHINES.findIndex((m) => m.id === (readCookie(o.ayMachineCookie) || o.ayMachine))),
      chip: Math.max(0, CHIPS.findIndex((c) => c.id === (readCookie(o.ayChipCookie) || o.ayChip))),
      stereo: Math.max(0, STEREOS.findIndex((x) => x.id === (readCookie(o.ayStereoCookie) || o.ayStereo))),
      fonts: (o.engine.soundfonts || []).filter((f) => f && f.url),
      font: Math.max(0, (o.engine.soundfonts || []).filter((f) => f && f.url)
        .findIndex((f) => f.id === (readCookie(o.soundfontCookie) || o.soundfont))),
      // the next track, fetched ahead for a gapless change: only one the same engine plays
      // (quasar-sink or this browser)
      next: () => {
        const u = cur + 1 < links.length ? links[cur + 1].href : null;
        return u && sinkWanted(u) === !!(audio && audio.remote) ? u : null;
      },
      head: (url, bytes) => learn(url, bytes),
      tags: (url, info) => learn(url, null, info),
      // the file's picture: its metadata, once, while the option shows covers
      coverWanted: (url) => coverOn() && !covers.has(url) && !coverLink(url),
      cover: (url, bytes) => coverLearn(url, bytes),
      heAac: (url, tools, rate) => {
        heAac.set(url, [tools, rate]);
        if (heAacFix(url) && cur >= 0 && links[cur].href === url) { render(); nowPlaying(); }
      },
      fail: () => {
        audio = new Audio();
        bind(audio);
        sinkElement();
        if (spec.an) Object.assign(spec, { an: null, ctx: null });   // rebuilt for the element
        if (cur >= 0 && (!overlay.hidden || miniOn())) open(cur);
      },
    };
    // The engine, on the output picked; made again for another output (its context's
    // rate is the device's), with the choices the old one had
    const makeEngine = (prev, url) => wasmAudio(Object.assign({}, engineCfg,
      url && sinkWanted(url) ? { sink: "", remote: sinkRemote(sinkOf(sink).dev, sinkOf(sink).out, sinkDsdOf(sink)) } : { sink: browserSink() },
      prev && "gapless" in prev ? { gapless: prev.gapless, machine: prev.ayMachine, chip: prev.ayChip,
        stereo: prev.ayStereo, font: "midiFont" in prev ? prev.midiFont : engineCfg.font,
        resample: "resample" in prev ? prev.resample : engineCfg.resample } : {}));
    // quasar-sink (see sinkBridge): an output "qs:<id>" of the devices the extension knows
    // (as the device plays by itself), or "qs:<id>/<its output>" (one the device lists,
    // URI-encoded); the files it plays go there, the others play here — on the browser's
    // output of the same name, when the browser names it. One that stopped answering is
    // left until picked again.
    let sinkDevices = [], sinkDown = "";
    let sinkAgain = 0;                   // when a broken connection was last taken up again
    const sinkDevice = (id) => /^qs:/.test(id);
    const sinkOf = (id) => {
      const [dev, out] = id.slice(3).split("/");
      let o = null;
      try { o = out ? decodeURIComponent(out) : null; } catch { /* not ours */ }
      return { dev, out: o };
    };
    const sinkRefused = new Set();       // files it said it doesn't play
    const sinkWanted = (url) => canEngine && sinkDevice(sink) && `qs:${sinkOf(sink).dev}` !== sinkDown
      && SINK_PLAYS(url) && !sinkRefused.has(url);
    const sinkLabel = (id) => {
      const d = sinkDevices.find((x) => x.id === sinkOf(id).dev);
      return d ? d.name : "quasar-sink";
    };
    // The devices' outputs (asked when the Output page shows): by device, { list, auto }.
    // A device on this computer that lists them: the browser's own outputs are left out
    // of the list (the device has them all, bit for bit), "system default" stays.
    const sinkOuts = new Map();
    let sinkAsking = false;
    function sinkOutsAsk() {
      if (sinkAsking || !sinkDevices.length) return;
      sinkAsking = true;
      Promise.all(sinkDevices.map((d) => sinkBridge.outputs(d.id).then((r) => {
        if (r) sinkOuts.set(d.id, r); else sinkOuts.delete(d.id);
      }))).then(() => {
        sinkAsking = false;
        sinkAuto();
        if (optsShown && !overlay.hidden) render();
      });
    }
    // How DSD goes out, by output (the Output page's "DSD"): "native", "dop" or "pcm" (each
    // falls back to PCM for a rate the output does not take that way), "" — as the device
    // does by itself; the modes an output can do come with its outputs (`dsd`)
    const sinkDsd = (() => {
      try { return JSON.parse(decodeURIComponent(readCookie(o.sinkDsdCookie) || "{}")) || {}; } catch { return {}; }
    })();
    // "<mode>@<rate>@<filter>": the mode ("" — the device's own), the rate DSD made PCM is
    // made at (88.2 kHz times 1, 2, 4, 8, 16; 0 — the most the output takes; none — the
    // device's own) and the filter making it: words with "-" between, one of each choice the
    // listener made — "sharp" or "soft", "linear" or "minimum", "normal" or "wide" (none:
    // the device's own; quasar-sink takes a choice not named as it is set there)
    const sinkDsdOf = (id) => (sinkDevice(id) && typeof sinkDsd[id] === "string" ? sinkDsd[id] : "");
    const dsdParts = (v) => {
      const [mode = "", rate = "", filter = ""] = String(v).split("@");
      return { mode, rate, filter };
    };
    // the DSD playing on a quasar-sink output, as it goes out (its `out`): "native", "dop" or
    // "pcm" (its rate, kHz, and the filter at work); none — no DSD there now
    const dsdNow = () => {
      const out = audio.tap && audio.remote && audio.remote.out;
      if (!out || !out.rate) return null;
      if (out.dsd) return { mode: "pcm", k: +(out.rate / 1000).toFixed(1), filter: out.filter || "" };
      return out.dop ? { mode: "dop" } : /^DSD_U/.test(out.format) ? { mode: "native" } : null;
    };
    // no DSD playing there: what auto would send it as, by what the output can (its `dsd`,
    // asked with its outputs: native first, then DoP, else PCM); unknown — nothing
    const dsdGuess = (id) => {
      const { dev, out } = sinkOf(id), r = sinkOuts.get(dev);
      const x = r && r.list.find((y) => y.id === (out || r.auto || (r.list.length === 1 ? r.list[0].id : "")));
      if (!x || !Array.isArray(x.dsd)) return null;
      const mode = ["native", "dop"].find((m) => x.dsd.includes(m)) || "pcm";
      return { mode };
    };
    // the filter's choices: the word picked of each ("" — the device's own), and set
    const FILTER_CHOICES = [["sharp", "soft"], ["linear", "minimum"], ["normal", "wide"]];
    const filterWord = (filter, c) => filter.split("-").find((w) => FILTER_CHOICES[c].includes(w)) || "";
    const filterWith = (filter, c, word) => FILTER_CHOICES.map((_, i) => (i === c ? word : filterWord(filter, i)))
      .filter(Boolean).join("-");
    function sinkDsdSet(id, mode, rate, filter) {
      const was = dsdParts(sinkDsdOf(id));
      if (mode === undefined) mode = was.mode;
      if (rate === undefined) rate = was.rate;
      if (filter === undefined) filter = was.filter;
      const v = filter !== "" ? `${mode}@${rate}@${filter}` : rate !== "" ? `${mode}@${rate}` : mode;
      mode = v;
      delete sinkDsd[id];
      if (v) sinkDsd[id] = v;
      for (const k of Object.keys(sinkDsd).slice(0, -8)) delete sinkDsd[k];   // the last 8 outputs
      writeCookie(o.sinkDsdCookie, encodeURIComponent(JSON.stringify(sinkDsd)));
      if ("sinkDsd" in audio && audio.remote) audio.sinkDsd = mode;
    }
    const sinkModes = (id) => {
      const { dev, out } = sinkOf(id), r = sinkOuts.get(dev);
      const x = r && r.list.find((y) => y.id === (out || r.auto));
      return x && Array.isArray(x.dsd) ? x.dsd.filter((m) => m in optsText.dsdModes) : ["native", "dop", "pcm"];
    };
    // the rates the output takes for DSD made PCM (multiples of 88.2 kHz), then "max"
    const sinkPcms = (id) => {
      const { dev, out } = sinkOf(id), r = sinkOuts.get(dev);
      const x = r && r.list.find((y) => y.id === (out || r.auto));
      const ups = x && Array.isArray(x.pcm) ? x.pcm.filter((k) => [1, 2, 4, 8, 16].includes(k)) : [1, 2, 4, 8, 16];
      return [...ups.map(String), "0"];
    };
    const sinkLocal = () => sinkDevices.some((d) => d.local && (sinkOuts.get(d.id) || { list: [] }).list.length);
    const outName = (dev, out) => {
      const r = sinkOuts.get(dev);
      const x = r && r.list.find((y) => y.id === (out || r.auto));
      return x ? x.name : "";
    };
    // where the browser plays a file the device doesn't (or an output of its own): with a
    // device's output picked, the browser's output of that name, if the browser names it
    function browserSink() {
      if (!sinkDevice(sink)) return sink;
      const { dev, out } = sinkOf(sink), name = outName(dev, out).toLowerCase();
      if (!name) return "";
      const s = sinks.find((x) => x.label && (x.label.toLowerCase().includes(name) || name.includes(x.label.toLowerCase())));
      return s ? s.id : "";
    }
    // the DAC's format for the codec line, longest first: "Pi 96 kHz bit-perfect" (FLAC,
    // WAV: the samples as in the file; other kinds "direct": decoded, at their own rate),
    // "Pi DSD64 DoP", "Pi DSD256 native", "Mac 48→44.1 kHz" (resampled
    // there: the output does not take the rate); before the DAC opened, the name alone
    const sinkOut = (out, name) => {
      if (!out || !out.rate) return [name];
      const k = +(out.rate / 1000).toFixed(1), bits = /^DSD_U(8|16|32)/.exec(out.format);
      // DSD the device takes neither way (or told so) made PCM there: not bit for bit
      if (out.dsd) {
        // the filter at work, what differs from sharp, linear, normal: " wide soft min-phase"
        const f = out.filter.split("-").map((w) => ({ wide: " wide", soft: " soft", minimum: " min-phase" })[w] || "").join("");
        return [`${name} DSD${Math.round(out.dsd / 44100)}→PCM ${k} kHz${f}`, `${name} DSD${Math.round(out.dsd / 44100)}→PCM ${k} kHz`,
          `${name} ${k} kHz`, name];
      }
      if (out.dop || bits) {
        const n = Math.round(out.rate * (out.dop ? 16 : Number(bits[1])) / 44100);
        return [`${name} DSD${n} ${out.dop ? "DoP" : "native"}`, `${name} DSD${n}`, name];
      }
      // a rate the output does not take: resampled there (the arrow says it: no
      // "bit-perfect"); the shortest form keeps the rate (a long codec, a station's, is
      // cut for it)
      if (out.from) {
        const f = +(out.from / 1000).toFixed(1);
        return [`${name} ${f}→${k} kHz`, `${f}→${k} kHz`, `→${k} kHz`];
      }
      const exact = farA ? /^(flac|wav)$/.test(far.s.sound.kind) : cur >= 0 && (FLAC.test(pathOf(links[cur].href)) || WAV.test(pathOf(links[cur].href)));
      return [`${name} ${k} kHz ${exact ? "bit-perfect" : "direct"}`, `${name} ${k} kHz`, name];
    };
    // what the engine of quasar-sink is given: the connection through the extension; when
    // it fails, the track goes on here (from where it was) with a word why
    const sinkRemote = (id, output, dsd) => ({
      output,
      dsd,
      connect: () => sinkBridge.connect(id),
      alias: (a) => sinkBridge.alias(id, a),
      // the track's name, for the other players that look at the device; what they ask for
      about: (url) => {
        const i = links.findIndex((a) => a.href === url), a = links[i];
        const x = (a && a.dataset) || {};
        return { title: a ? x.title || a.textContent.trim() : "", artist: x.artist || "", album: x.podcast || "", date: x.date || "", format: x.format || "",
          file: a ? x.file || fileName(a.href) : "", item: x.track || "", index: Math.max(0, i), count: links.length, next: i >= 0 && i < links.length - 1, prev: i > 0 };
      },
      asked: (what, to) => {
        if (cur < 0 || closed) return;
        ({ pause: () => audio.pause(), resume: () => { if (audio.paused) toggleOwn(); }, seek: () => seekOwn(Math.min(length(), to)),
          next: () => open(cur + 1), prev: () => open(cur - 1) })[what]?.();
      },
      lost: (why, how, shows) => {
        const at = position(), playing = !audio.paused, name = sinkLabel(`qs:${id}`);
        // the connection ended (the computer slept, the service was updated) while nothing
        // plays: no news to anybody, connected again when it is played
        if (why === "gone" && (closed || !playing)) { letGo(); return; }
        // another page (a tab, another computer) plays on it now: quiet here, or the two
        // would take it from each other; played again, it is taken back
        if (why === "taken") {
          letGo();
          ownStart = 0;
          if (lead()) render();
          farShow();
          // (one that shows what plays there: this player shows it now)
          if (playing && !closed && (how === "stop" || !shows)) message({ title: "quasar-sink", text: (how === "stop" ? optsText.sinkStopped : optsText.sinkTaken).replace("{name}", name), lookCookie: o.lookCookie });
          return;
        }
        // it played on this computer: once more before it is given up — after a sleep the
        // service is there, its old connection is not
        const dev = sinkDevices.find((d) => d.id === id);
        if (why === "gone" && dev && dev.local && audio.engineVersion && Date.now() - sinkAgain > 30000) {
          sinkAgain = Date.now();
          engineAgain(at, true);
          return;
        }
        if (why === "unsupported" && cur >= 0) sinkRefused.add(links[cur].href);
        else sinkDown = `qs:${id}`;
        // the device here without the extension no longer takes the page's key (a new
        // token there): forgotten, to be connected again
        const here = id === "here" && !sinkBridge.extension(), far = id.startsWith("lan:") && !sinkBridge.extension();
        if (here && why === "denied") sinkBridge.forget(true);
        const text = why === "unsupported" ? optsText.sinkSkip
          : why === "denied" ? (here ? optsText.sinkDirectDenied : far ? optsText.sinkLanDenied : optsText.sinkDenied) : optsText.sinkLost;
        message({ title: "quasar-sink", text: text.replace("{name}", name), lookCookie: o.lookCookie });
        engineAgain(at, playing);
      },
      opened: () => { if (sinkOutsSeen()) sinkOutsAsk(); },
      notice: (text) => message({ title: sinkLabel(`qs:${id}`), text: text.replace("{name}", sinkLabel(`qs:${id}`)), lookCookie: o.lookCookie }),
      link: sinkLink,
    });
    // the link of a file for quasar-sink to download: a closed section's signed by the site
    // (`signer`: the device has no session; the link dies with the visitor's), any other
    // file of the site as it is; null — a local file (blob:), another site's: the page
    // fetches it
    async function sinkLink(url) {
      let u;
      try { u = new URL(url, global.location.href); } catch { return null; }
      if (!/^https?:$/.test(u.protocol) || u.origin !== global.location.origin) return null;
      const plain = { url: u.href, until: Infinity };
      if (!o.signer || !/^\/(lib|media|modules|ay)\//.test(u.pathname)) return plain;
      const r = await global.fetch(o.signer, {
        method: "POST", credentials: "same-origin", cache: "no-store",
        headers: { "Content-Type": "application/json" }, body: JSON.stringify({ path: u.pathname }),
      });
      // not signed in: the file's own address (an open section's plays so); a site
      // without the application: the same
      if (r.status === 401 || r.status === 404) return plain;
      if (!r.ok) return null;
      const j = await r.json();
      return typeof j.url === "string" && j.url.startsWith("/") ? { url: new URL(j.url, global.location.href).href, until: Number(j.until) || 0 } : null;
    }
    // Nothing picked yet: quasar-sink on this computer is the output once it answers (it
    // lists its outputs) — installed, it is there to play (the owner's wish, 16.12.2026).
    // Not remembered: the visitor's own pick wins, the browser's output too, and a device
    // that leaves the extension's list gives the output back to the browser.
    function sinkAuto() {
      if (sinkPicked || cast || !canEngine) return;
      const here = sinkDevices.find((d) => d.local && (sinkOuts.get(d.id) || { list: [] }).list.length);
      const id = here ? `qs:${here.id}` : "";
      if (id !== sink && (here || !sinkDevices.some((d) => `qs:${d.id}` === sink))) sinkSet(id, false);
    }
    // quasar-sink here without the extension (Options › Output): connected — it is the
    // output; forgotten — the browser's again
    let sinkPairing = false;
    function sinkHereToggle() {
      if (sinkPairing) return;
      if (sinkBridge.paired()) {
        sinkBridge.forget();
        if (sinkOf(sink).dev === "here") sinkSet("", sinkPicked);
        render();
        return;
      }
      sinkPairing = true;
      render();
      sinkBridge.pair().then((r) => {
        sinkPairing = false;
        if (r.ok) {
          sinkSet("qs:here");
          message({ title: "quasar-sink", text: optsText.sinkPairOk.replace("{name}", r.name), lookCookie: o.lookCookie });
        } else if (r.why === "site") {
          // not allowed yet: quasar-sink's page asks the visitor, then comes back here; the
          // page around may take the way (keeping what plays) — "quasar-sink-connect"
          const url = sinkBridge.allowUrl(), go = new global.CustomEvent("quasar-sink-connect", { cancelable: true, detail: url });
          if (global.dispatchEvent(go)) global.location.href = url;
        } else message({ title: "quasar-sink", text: r.why === "blocked" ? optsText.sinkPairBlocked : optsText.sinkPairDown, lookCookie: o.lookCookie });
        if (optsShown && !overlay.hidden) render();
      });
    }
    sinkBridge.watch((list) => {
      sinkDevices = list;
      sinkAuto();
      sinkOutsAsk();
      if (optsShown && !overlay.hidden) render();
    });
    let audio = canEngine ? makeEngine() : new Audio();
    audio.preload = "auto";
    // the site's Buffering settings (the engine only): until they come, the defaults
    if (o.buffering && typeof audio.buffering === "function") {
      global.fetch(o.buffering, { credentials: "same-origin", cache: "no-store" })
        .then((r) => (r.ok ? r.json() : null))
        .then((j) => { if (j && typeof audio.buffering === "function") audio.buffering(j); })
        .catch(() => {});
    }

    const overlay = doc.createElement("div");
    overlay.className = touch ? "tp-overlay tp-touch" : "tp-overlay";
    // the folded player (o.mini): the bar at the bottom, built in miniBuild
    const bar0 = doc.createElement("div");
    bar0.className = touch ? "tp-mini tp-touch" : "tp-mini";
    bar0.hidden = true;
    // the window's look: the remembered one, else the option's, else grey
    // The covers: the picture each file carries, drawn as cells beside the analyzer (with
    // the engine: it has the file's first bytes). By link: its cells' HTML, or null (none,
    // or not readable); the last COVERS kept. The option (O) shows or hides them.
    const COVERS = 8;                   // a picture kept is up to 4 MB
    const covers = new Map();
    // The cover's and the analyzer's choice (O, A) is kept twice: for the window as it is,
    // and for when the plugin is out of it (the page's background, full screen), where the
    // picture is the plugin's and both start hidden. Which one counts: plugOutside, set
    // where the plugin is made.
    const cover = {
      panel: readCookie(o.coverCookie) ? readCookie(o.coverCookie) === "1" : o.cover,
      out: readCookie(o.pluginCoverCookie) === "1",
    };
    let plugOutside = () => false;
    const coverOn = () => (plugOutside() ? cover.out : cover.panel);
    function coverLearn(url, bytes) {
      if (covers.has(url)) return;
      covers.set(url, null);
      while (covers.size > COVERS) covers.delete(covers.keys().next().value);
      let pic = null;
      try { pic = pictureOf(bytes); } catch { /* a damaged tag: no picture */ }
      if (!pic || !global.createImageBitmap) return;
      coverSource(pic).then((src) => {
        if (!src || !covers.has(url)) return;
        covers.set(url, src);
        if (cur >= 0 && links[cur].href === url) render();
      }).catch(() => { /* not a picture the browser reads */ });
    }
    // A picture the page gives for a link (`data-cover`: a file without its own, as
    // Audius's tracks), fetched from the page's own site when the track plays: over the
    // file's own (then not looked for).
    const coverLink = (url) => {
      if (farA && farA.href === url) return (o.art && o.art(farA)) || "";
      const a = links.find((l) => l.href === url);
      // a live station's: the picture it shows now
      return (saidNow()?.href === url && said.pic) || (a && a.dataset.cover) || "";
    };
    let coverOf = "";          // the address of the last one asked for
    function coverFetch() {
      if (!coverOn() || !spec.on || !lead() || !global.createImageBitmap) return;
      const url = lead().href, src = coverLink(url);
      // a station's picture changes while it plays: the one before stays until the next is here
      if (!src || (covers.has(url) && src === coverOf)) return;
      if (covers.has(url) && src !== said?.pic) return;
      if (!covers.has(url)) covers.set(url, null);
      coverOf = src;
      while (covers.size > COVERS) covers.delete(covers.keys().next().value);
      let target;
      try { target = new URL(src, global.location.href); } catch { return; }
      if (target.origin !== global.location.origin) return;     // the page's own site only
      global.fetch(target.href, { credentials: "same-origin" })
        .then((r) => (r.ok && /^image\//.test(r.headers.get("Content-Type") || "") ? r.arrayBuffer().then((b) => [r.headers.get("Content-Type"), b]) : null))
        .then((got) => got && coverSource({ mime: got[0].split(";")[0], data: new Uint8Array(got[1]) }, src === said?.pic))
        .then((got) => {
          // (a station may show another by now)
          if (!got || !covers.has(url) || coverLink(url) !== src) return;
          covers.set(url, got);
          if (lead()?.href === url) render();
        })
        .catch(() => { /* no picture */ });
    }
    // the playing file's cover cells, if shown and it has one
    const coverNow = () => (coverOn() && spec.on && lead() && covers.get(lead().href)) || null;
    // the key layout (KEYMAPS), as chosen in the options
    let keymap = [readCookie(o.keysCookie), o.keys].find((id) => KEYMAPS[id]) || KEYMAP_IDS[0];
    let look = [readCookie(o.lookCookie), o.look]
      .map((id) => LOOKS.findIndex((l) => l.id === (LOOK_ALIASES[id] || id)))
      .find((i) => i >= 0) ?? 0;
    const applyLook = () => {
      for (const el of [overlay, bar0]) {
        for (const l of LOOKS) el.classList.toggle(`tp-look-${l.id}`, l === LOOKS[look]);
        el.classList.toggle("tp-dark", !!LOOKS[look].base);
      }
    };
    applyLook();
    overlay.hidden = true;
    overlay.innerHTML = '<pre class="tp-win" role="dialog" aria-modal="true" aria-label="Audio player"></pre>';
    doc.body.append(overlay);
    const win = overlay.querySelector(".tp-win");
    win.tabIndex = -1;                   // focusable, so focus can leave the clicked link

    const row = (...segs) => {
      const pad = Math.max(0, W - 2 - width(segs));
      return `<span class="tp-fr">║</span> ${segs.map(html).join("")}${" ".repeat(pad)} <span class="tp-fr">║</span>`;
    };
    // Groups of segments across the inner width: the spare columns go evenly between them.
    const spread = (...groups) => {
      const free = Math.max(0, W - 2 - groups.reduce((n, g) => n + width(g), 0));
      const gaps = groups.length - 1;
      return groups.flatMap((g, i) => i < gaps
        ? [...g, seg(" ".repeat(Math.floor(free / gaps) + (i < free % gaps ? 1 : 0)))]
        : g);
    };
    // the track's star: marked, not, or null — no button (no favourites here, or not for it)
    const starNow = () => { const s = o.star && lead() ? o.star.state(lead()) : null; return typeof s === "boolean" ? s : null; };
    const starTap = () => { if (starNow() !== null) o.star.toggle(lead()); };
    // what of the track was heard (o.listened): by the time that went on, not what was sought over
    let hear = null;                      // { link, list, heard, at, length, told, last, n }
    function hearSay(ended) {
      const h = hear;
      if (!h || h.heard < (h.length > 0 ? Math.min(30, h.length / 2) : 30)) return;
      if (!ended && h.n && Math.abs(h.at - h.last) < 1) return;
      h.told = h.heard;
      h.last = h.at;
      o.listened({ link: h.link, list: h.list, at: Math.floor(h.at), ended, first: h.n++ === 0 });
    }
    // done with it: another track, the player closed (the engine went on by itself: at its end)
    function hearDone(ended = !!hear && hear.length > 0 && hear.at >= hear.length - 2) {
      if (hear) hearSay(ended);
      hear = null;
    }
    function hearing() {
      if (!o.listened || cur < 0 || closed) return;
      const link = links[cur], at = position() || 0, len = length();
      if (!hear || hear.link !== link) {
        hearDone();
        hear = { link, list: new URL(listPage).pathname, heard: 0, at, length: 0, told: 0, last: 0, n: 0 };
        return;
      }
      const went = at - hear.at;
      hear.at = at;
      if (len > 0 && isFinite(len)) hear.length = len;
      if (went > 0 && went < 3) hear.heard += went;
      if (hear.heard - hear.told >= (hear.n ? 60 : 30)) hearSay(false);
    }
    const sep = () => `<span class="tp-fr">╟${"─".repeat(W)}╢</span>`;
    // gaps above and below the analyzer, em (see .tp-gap), measured to look the same:
    // the LED segments sit at the bottom of their thin lines, so the spectrum needs
    // more below; the full-line modes need more above (the separator's line is in the
    // middle of its own line, which already leaves space below)
    const gaps = () => (spec.viz.rows ? [0.4, 0] : [0.05, 0.35]);   // the same sum: the same height
    const gapLine = (em) => `<span class="tp-gap tp-fr" style="--tp-gap:${em}em">║${" ".repeat(W)}║</span>`;
    // the analyzer's: its frame drawn once beside the whole block (tp-side), not on each line
    const gapBlank = (em) => `<span class="tp-gap" style="--tp-gap:${em}em">${" ".repeat(W + 2)}</span>`;
    const SIDES = '<span class="tp-side tp-fr" style="left:0">║</span><span class="tp-side tp-fr" style="right:0">║</span>';
    let sideRows = 1;
    // A separator with labels: `center` in the middle (the open panel's title), `right`
    // near the right end (a theme's name): ╟──── Options ──────── Fire ─╢. Without
    // room for both, the right one is left out.
    const sepWith = (center, right, centerKey = "") => {
      const parts = [];
      if (center) parts.push([Math.floor((W - center.length - 2) / 2), center]);
      if (right) {
        const at = W - right.length - 3;
        if (!parts.length || at > parts[0][0] + parts[0][1].length + 2) parts.push([at, right]);
      }
      let out = `<span class="tp-fr">╟`, x = 0;
      for (const [at, text] of parts) {
        // the panel's title closes it on a click, as its key does
        const key = text === center && centerKey ? ` data-key="${centerKey}" title="${esc(centerKey.replace("Key", ""))}"` : "";
        const body = key ? `<span class="tp-k">${esc(text)}</span>` : esc(text);
        out += `${"─".repeat(at - x)} </span><span class="tp-help"${key}>${body}</span><span class="tp-fr"> `;
        x = at + text.length + 2;
      }
      return `${out}${"─".repeat(W - x)}╢</span>`;
    };
    const L = (s) => seg(s, "tp-lb"), V = (s) => seg(s, "tp-va");
    // Key help: [keys, label, code] items, each a button doing what its key does (`code`, a
    // KeyboardEvent.code); with a list of codes each key glyph is a button of its own
    // ("←→↑↓": four ways to seek).
    // "tp-st": arrow glyphs may come from a fallback font; keep them out of the line height
    // (`.tp-k`: the key, lit under the mouse)
    const kk = (t) => `<span class="tp-k">${esc(t)}</span>`;
    const keys = (...items) => items.map(([k, label, code]) => (Array.isArray(code)
      ? [...[...k].map((ch, i) => seg(ch, "tp-help tp-st", `data-key="${code[i]}"`, kk(ch))), seg(`:${label}`, "tp-help tp-st")]
      : [seg(`${k}:${label}`, "tp-help tp-st", `data-key="${code}"`, kk(k) + esc(`:${label}`))]))
      .flatMap((s, i) => (i ? [seg(" | ", "tp-fr"), ...s] : s));   // separators in the frame color
    const itemOf = (a) => (o.item && a.closest(o.item)) || a;

    // the window's text without the analyzer's lines as last drawn, and the mark where
    // those go (draw)
    let shell = "";
    const SPEC_AT = "\u0001";
    // the window drawn again; how long that takes (the debug panel)
    function render() {
      const t0 = global.performance.now();
      draw();
      const ms = global.performance.now() - t0;
      DBG.add("render", ms);
      DBG.spend("ui.cpu", ms / 10);           // ms a second / 10: percent
      if (global.performance.memory) DBG.add("heap", global.performance.memory.usedJSHeapSize / 1048576);
      dbgWatch();
      if (drop) dropDraw();
    }
    function draw() {
      const link = lead(), a = link.dataset;
      const dur = lenNow(), size = Number(a.size);
      const kbps = size > 0 && isFinite(dur) && dur > 0 ? Math.round((size * 8) / dur / 1000) : null;
      const db = volNow() > 0 ? Math.round(20 * Math.log10(volNow())) + "dB" : "mute";
      // Buffer health: audio buffered ahead of the playhead. Browsers do not download
      // the whole file, they keep a window ahead (Chrome: about 1.5 minutes), so the
      // share of the file loaded so far would only follow the playhead.
      const now = atNow();
      let ahead = farA ? far.s.ahead : 0;
      if (!farA) for (let i = 0; i < audio.buffered.length; i++) {
        if (audio.buffered.start(i) <= now + 0.5 && now <= audio.buffered.end(i)) {
          ahead = audio.buffered.end(i) - now;
        }
      }
      // Not downloading while it has enough to play: the browser holds all it wants
      // (it suspends at its own limit, and near the end there is nothing left to get).
      const idle = !farA && audio.networkState === audio.NETWORK_IDLE && audio.readyState >= audio.HAVE_FUTURE_DATA;
      // a full bar: the engine's reserve for this stream (the chosen seconds, or fewer when
      // they would be more than it keeps in bytes), the element's bufferTarget
      const target = (!farA && audio.bufferFull) || o.bufferTarget;
      const buf = idle ? 1 : Math.min(1, ahead / (target * 0.98));
      // Near the end browsers report little buffered ahead even when all of it is
      // there: with nothing left to download, what is ahead is the rest of the track.
      if (idle && isFinite(dur)) ahead = Math.max(ahead, Math.min(dur - now, target));

      // on the left of the top border, after "╔═": [⚙] the options (as O; lit while they are
      // open), [☆] the track's star (*), if the page has favourites and it can be one, a live
      // station's signal; on the right, before "═╗": [↗] where the browser can detach the
      // player (D), [▼] fold into the bar (as Esc; with the bar), [×] close (the music too);
      // all alike: three cells each of one column (a glyph may come from a fallback font of
      // another width), the glyph centred in its brackets, the brackets level with the
      // border's double line
      const tbtn = (key, hint, label, glyph, kind, on = false) => `<span class="tp-fr tp-pipbtn${on ? " tp-on" : ""}" data-key="${key}" role="button"`
        + `${hint ? ` title="${hint}"` : ""}${label ? ` aria-label="${esc(label)}"` : ""}>`
        + `${inkCells(kind, glyph)}</span>`;
      const st = starNow();
      const lbtns = [
        // the gear of the symbols' font as text, not an emoji (\ufe0e: a Mac's own font
        // has it in colour)
        tbtn("KeyO", "O", miniT.opts, "⚙\ufe0e", "gear", optsShown),
        ...(st === null ? [] : [tbtn("Star", "*", o.star.label(st), st ? "★" : "☆", "star").replace("tp-pipbtn", st ? "tp-pipbtn tp-starred" : "tp-pipbtn")]),
      ];
      const tbtns = [
        ...(canDetach || canFull ? [tbtn(canDetach ? "KeyD" : "KeyF", canDetach ? "D" : "F", "", pip || isFull() ? "↙" : "↗", "arrow")] : []),
        ...(o.mini ? [tbtn("Fold", "Esc", miniT.fold, "▼", "fold")] : []),
        tbtn("Close", "", miniT.close, "×", "close"),
      ];
      const sg = liveNow() && sigNow(), sigv = sg ? sigView(sg) : { cols: 0, html: "" };
      const lCols = 3 * lbtns.length + sigv.cols, rCols = 3 * tbtns.length;
      // the title centred when the buttons leave room for that, else moved off them; a "═" at
      // least on both sides of it
      const title = ` ${fit(o.title, Math.max(W - 6 - lCols - rCols, 4))} `;
      const left = Math.max(lCols + 2, Math.min(Math.floor((W - title.length) / 2), W - title.length - rCols - 2));
      const ct = time(atNow()), dt = liveNow() ? " LIVE" : time(dur);
      const pw = W - 2 - 2 - ct.length - 1 - 1 - dt.length;   // "► " time " " bar " " time

      let html = [
        // the title: a button for About (Ctrl+A)
        `<span class="tp-fr">╔═</span>${lbtns.join("")}${sigv.html}<span class="tp-fr">${"═".repeat(left - lCols - 1)}</span><span class="tp-ttl" data-key="About" title="Ctrl+A">${esc(title)}</span>` +
          `<span class="tp-fr">${"═".repeat(Math.max(0, W - left - title.length - rCols - 1))}</span>${tbtns.join("")}<span class="tp-fr">═╗</span>`,
        row(L("File:    "), V(fit(a.file || fileName(link.href), W - 11))),
        sep(),
        row(L("Title:   "), V(fit(a.title || link.textContent.trim(), W - 11))),
        // a live station that says what is on the air: that, on one line or two
        ...(() => {
          const air = airNow();
          if (!air) return [row(L("Artist:  "), V(fit(a.artist, W - 11))), row(L("Podcast: "), V(fit(a.podcast, W - 11)))];
          const [one, two] = inTwo(air.text, W - 11);
          return two ? [row(L("On air:  "), V(one)), row(L("         "), V(fit(two, W - 11)))]
            : [row(L("Artist:  "), V(fit(a.artist, W - 11))), row(L("On air:  "), V(one))];
        })(),
        row(L("Date:    "), V((a.date || "").padEnd(14)), L("Track: "), V((farA ? (far.s.count ? `${far.s.tags.index + 1}/${far.s.count}` : "—") : `${cur + 1}/${links.length}`).padEnd(10)),
            // no size told (a stream's track): no label either
            ...(size > 0 ? [L("Size: "), V(size >= 1e6 ? `${Math.round(size / 1e6)} MB` : `${Math.max(1, Math.round(size / 1e3))} KB`)] : [])),
        sep(),
        // stream info from the page (e.g. parsed from the MPEG header); else an estimate
        // and on the right, with the engine, the rate it all leaves the browser at
        ...(() => {
          // a live station the site's receiver has no sync on: "no signal" where its codec is
          // (no sync — no sound, no codec; the owner's wish)
          const g = liveNow() && sigNow();
          const codec = g && !g.synced ? optsText.noSignal : a.format || (kbps ? `${kbps} kbps` : "");
          const hz = farA ? (far.s.out || {}).rate || 0 : audio.tap && audio.outputRate, there = farA ? { out: far.s.out } : audio.tap && audio.remote;
          if (!hz && !cast && !there) return [row(L("Codec:   "), V(fit(codec, W - 11)))];
          // under "Vol:" (its label, a bar of 13, " " and 5 for the dB): the same column;
          // short of room, the fields one space apart, not two; still short, at the end.
          // The engine's rate, and whether the track's own is converted to it: "44.1→48
          // kHz" converted (once, by the engine), "48 kHz direct" not; casting: the device
          // A long codec keeps its text: the rate's shorter forms first ("→48 kHz" or
          // "direct": the track's own rate is in the codec), the codec cut only past them.
          const k = (x) => +(x / 1000).toFixed(1), from = hz && audio.sourceRate;
          const forms = cast && !farA ? ["cast"] : there ? sinkOut(there.out, sinkLabel(farA ? `qs:${far.id}` : sink).slice(0, 12))
            : from && from !== hz ? [`${k(from)}→${k(hz)} kHz`, `→${k(hz)} kHz`]
            : from ? [`${k(hz)} kHz direct`, "direct"] : [`${k(hz)} kHz`];
          const roomFor = (out) => W - 2 - 9 - 2 - 5 - out.length;
          const squeeze = (n) => (codec.length > n ? codec.replace(/ {2,}/g, " ") : codec);
          const fits = (out) => squeeze(roomFor(out)).length <= roomFor(out);
          let out = forms[0].padEnd(13 + 6);
          if (!fits(out)) out = forms.find(fits) || forms[forms.length - 1];
          const room = roomFor(out);
          return [row(...spread([L("Codec:   "), V(fit(squeeze(room), room))], [L("Out: "), V(out)]))];
        })(),
        // decoder left, buffer (time buffered ahead, as on the progress line) in the
        // middle, volume right: the free columns are shared out between them
        row(...spread(
          // who decodes: the WebAssembly engine, or the browser behind <audio>
          [L("Decoder: "), V(farA || audio.tap ? "audiocore" : BROWSER)],
          [L("Buf: "), seg(bar(buf, 13), "tp-lb"), V(" " + time(ahead))],
          [L("Vol: "), seg(bar(volNow(), 13), "tp-lb tp-slider", 'data-act="vol"'), V(" " + db.padStart(5))],
        )),
        // the playback section: progress (and the analyzer), between two separators
        sep(),
        row(seg(" ", "tp-lb tp-mark", "", snake.on ? snake.html()
              : pausedNow() ? '<span class="tp-pa">▌▐</span>' : '<span class="tp-pl">▶</span>'), L(" " + ct + " "),
            seg(bar(atNow() / dur, pw), "tp-lb tp-slider", 'data-act="seek"'), L(" " + dt)),
        // the analyzer belongs to the playback section: no separator above it
        // the analyzer: a gap line (frame only), the drawing, a gap line: the same space
        // above it as below
        // the cover at its left, the analyzer narrowed beside it (coverFit); the analyzer
        // hidden (A): the cover alone
        // (its lines' drawing put in below, SPEC_AT: see there)
        ...(spec.on && (spec.shown || coverNow()) && !plugPanel() ? [`<span class="tp-specbox${coverNow() ? " tp-hascover" : ""}">${coverNow() ? '<canvas class="tp-cover"></canvas>' : ""}${SIDES.replaceAll("║", Array(sideRows).fill("║").join("\n"))}${gapBlank(gaps()[0])}\n<span class="tp-specin" style="line-height:calc(var(--tp-spec-line, ${SPEC_LINE}em) * ${spec.lineHeight()});--tp-spec-w:${W + 2}ch;--tp-spec-h:${spec.lines()}lh">${SPEC_AT}</span>\n${gapBlank(gaps()[1])}</span>`] : []),
        // a plugin (M): its panel, in the playback section as the analyzer is (no title line:
        // its name shows for a while in the line below it, at the right)
        ...(plugVisible() ? [plugBox()] : []),
        // above the help or the options their title; for a second after T, the theme's name;
        // with a plugin shown and neither open, no key line (and no line above it): the
        // plugin's picture down to the frame
        ...(plugVisible() ? [] : [
        sepWith(helpShown === "viz" ? `${vizHelp.title}: ${spec.viz.name}` : helpShown === "about" ? about.title : helpShown === "debug" ? dbgT.title : helpShown ? help.title : optsShown ? optsPageTitle() : "",
          spec.on && spec.shown && spec.named ? spec.flash : "", helpShown || optsShown ? "Escape" : "")]),
        // Esc is in the help: the line has no room left for it next to O
        ...(helpShown ? helpRows() : optsShown ? optsRows() : plugVisible() ? [] : [row(...keys(...KEYMAPS[keymap].line,
          ["O", "opts", "KeyO"], ["H", "help", "KeyH"]))]),
        plugVisible() && plug.flash ? plugBottom() : `<span class="tp-fr">╚${"═".repeat(W)}╝</span>`,
      ].join("\n");
      // The window as it was (the clock ticks a dozen times a second, its text changes
      // about once): nothing to do — the analyzer draws its own lines (specTick). Else
      // the analyzer's lines put in as it drew them last (the window is not what moves it on).
      const plugFocus = !!plug.canvas && plug.canvas.ownerDocument.activeElement === plug.canvas;
      if (shell === html && win.firstChild) { plugFit(plugFocus); return; }
      shell = html;
      if (html.includes(SPEC_AT)) {
        const rows = !spec.shown ? Array.from({ length: spec.lines() }, () => " ".repeat(W - 2))
          : spec.els && spec.els[0] && spec.els[0].isConnected && spec.wrote.length === spec.lines() ? spec.wrote : spec.draw();
        html = html.replace(SPEC_AT, rows.map((l) =>
          `  <span class="tp-spec">${l}</span>  `).join("\n"));
      }
      win.innerHTML = html;
      inkFit(win);
      sideFit();
      coverFit();
      plugFit(plugFocus);
      lines = html.split("\n").length;
      if (pip) pipFollow();
      // a window of more or fewer lines: the font fitted again
      else if (fitting() && lines !== fitShape) fitFont();
    }

    // --- analyzer (visualizers) -----------------------------------------------------
    // Web Audio: the sound feeds an AnalyserNode (spectrum, the mono wave) and, through a
    // channel splitter, one per channel (the VU meter). Routing an element through Web
    // Audio is for good, and audio from another origin (without CORS) would then come
    // out silent, so it is used only when every link is on this site.
    //
    // Every mode draws into the same box (`spec.rows` lines of the spectrum's tight
    // height): modes drawn with Braille dots or text use fewer, taller lines that add up
    // to the same height, so switching modes never moves the window.
    const spec = {
      on: o.spectrum && sameOrigin && !!(global.AudioContext || global.webkitAudioContext),
      // frames a second (FPS_STEPS; 0: every frame of the screen, 120 on some)
      fps: ((v) => (FPS_STEPS.includes(v) ? v : FPS_STEPS.includes(o.spectrumFps) ? o.spectrumFps : 30))(Number(readCookie(o.spectrumFpsCookie) ?? NaN)),
      // the A key: shown unless turned off; with the plugin out of the window, hidden unless
      // turned on (spec.shown: the one that counts now)
      shownPanel: readCookie(o.spectrumCookie) !== "0",
      shownOut: readCookie(o.pluginSpectrumCookie) === "1",
      // the T key: the remembered theme, else the option's, else the first one
      theme: [readCookie(o.spectrumThemeCookie), o.spectrumTheme]
        .map((id) => THEMES.findIndex((t) => t.id === id)).find((i) => i >= 0) ?? 0,
      // the V key: the remembered mode, else the option's, else the spectrum; tracker
      // modules and AY music have choices of their own (the channels, the piano)
      modes: Object.fromEntries([["", o.visualizerCookie, o.visualizer],
        ["tracker", o.trackerVisualizerCookie, o.trackerVisualizer],
        ["ay", o.ayVisualizerCookie, o.ayVisualizer]].map(([kind, cookie, id]) => [kind,
        [readCookie(cookie), id].map((x) => VISUALIZERS.findIndex((v) => v.id === x && fits(v, kind)))
          .find((i) => i >= 0) ?? 0])),
      rows: o.spectrumRows,
      // a bar is 2 columns, bars 1 apart: as many as fit the inner width (23 at 70),
      // so the spectrum lines up with the text above it, edge to edge
      bands: Math.floor((W - 1) / 3),
      flash: "", named: 0,                  // a name shown for a second (T, V), its timer
      levels: null,                         // per band, 0..rows
      peaks: null, held: null,              // peak level per band, when it was reached
      bass: 0, loud: 0,                     // 0..1: the low bands, all bands (the starfield)
      vu: [{ rms: -96, peak: -96, held: 0 }, { rms: -96, peak: -96, held: 0 }],
      gain: { scope: 0.3 },                 // auto-gain of the scope, smoothed
      fx: { stars: null },                  // the starfield's stars
      dt: 0,                                // seconds since the last frame (0 before the first)
      ctx: null, an: null, anL: null, anR: null, data: null, wave: null, waveL: null, waveR: null,
      raf: 0, last: 0,
      // the choice for what plays; a mode only for some music never shows for the rest
      get viz() {
        const v = VISUALIZERS[this.modes[playing()]];
        return fits(v, playing()) ? v : VISUALIZERS[0];
      },
      lines() { return this.viz.rows || this.rows; },
      lead: Infinity,                       // blank columns left of the drawing (center), this mode
      // every mode fills the height of the spectrum's thin lines
      // the line height in the spectrum's lines (`SPEC_LINE` em, snapped by `snapCell`): a mode
      // of other rows fills the same height
      lineHeight() { return this.viz.rows ? this.rows / this.viz.rows : 1; },
      color(f) { return THEMES[this.theme].color(Math.min(1, Math.max(0, f))); },
      // the current mode as HTML lines of W - 2 columns
      draw() {
        const n = this.lines();
        if (this.viz.id !== this.leadOf) { this.lead = Infinity; this.leadOf = this.viz.id; }
        if (!this.an) return Array.from({ length: n }, () => " ".repeat(W - 2));
        return DRAW[this.viz.id](this, n);
      },
    };
    Object.defineProperty(spec, "shown", {
      get: () => (plugOutside() ? spec.shownOut : spec.shownPanel),
      set: (v) => { if (plugOutside()) spec.shownOut = v; else spec.shownPanel = v; },
    });
    const COLS = W - 2;
    const span = (color, text) => (text.trim() ? `<span style="color:${color}">${tri(esc(text))}</span>` : text);
    const center = (html, len) => {           // `len` visible columns centered in W - 2
      const left = Math.floor((COLS - len) / 2);
      spec.lead = Math.min(spec.lead, left);  // the drawing's blank columns on the left (coverFit)
      return " ".repeat(left) + html + " ".repeat(Math.max(0, COLS - len - left));
    };
    // A line of cells, each a character and a level 0..1 (its color from the theme):
    // runs of one color go into one span. Levels are rounded to 16 steps for that.
    function cells(list) {
      let html = "", run = "", q = -1;
      const flush = () => { if (run) html += q < 0 ? run : span(spec.color(q / 15), run); run = ""; };
      for (const [ch, v] of list) {
        const k = ch === " " ? -1 : Math.round(Math.min(1, Math.max(0, v)) * 15);
        if (k !== q) { flush(); q = k; }
        run += ch;
      }
      flush();
      return html;
    }
    // Braille: a grid of dots (2 × 4 per cell) as text lines; `color(row)` per line.
    // Each dot cell is kept one column wide (see .tp-bc).
    function braille(dots, cols, n, color) {
      const bit = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];
      const out = [];
      for (let r = 0; r < n; r++) {
        let line = "";
        for (let c = 0; c < cols; c++) {
          let v = 0;
          for (let y = 0; y < 4; y++) for (let x = 0; x < 2; x++) if (dots[(r * 4 + y) * cols * 2 + c * 2 + x]) v |= bit[y][x];
          line += v ? `<span class="tp-bc"><span>${String.fromCharCode(0x2800 + v)}</span></span>` : " ";
        }
        out.push(line.trim() ? `<span style="color:${color(r)}">${line}</span>` : line);
      }
      return out;
    }
    // what is playing through the engine, for the modes only some music has: "tracker"
    // (MOD, XM, S3M, IT), "ay" (AY music), else "" (MP3, or no engine)
    const playing = () => {
      if (!audio.tracker || farA || cur < 0) return "";
      const path = pathOf(links[cur].href);
      return AY.test(path) ? "ay" : TRACKER.test(path) ? "tracker" : "";
    };
    // A cell as its tracker shows it: note (C-0 is 1; 255 a key-off), instrument, the XM
    // volume column, the effect with its code.
    const NOTE = ["C-", "C#", "D-", "D#", "E-", "F-", "F#", "G-", "G#", "A-", "A#", "B-"];
    const hex2 = (x) => x.toString(16).toUpperCase().padStart(2, "0");
    const fmtNote = (n) => (!n ? "···" : n === 255 ? "===" : NOTE[(n - 1) % 12] + Math.floor((n - 1) / 12));
    const fmtInstr = (i) => (i ? hex2(i) : "··");
    const fmtVol = (v) => (!v ? "··" : v >= 0x10 && v <= 0x50 ? hex2(v - 0x10)
      : "······-+▼▲SVP◄►M"[v >> 4] + (v & 15).toString(16).toUpperCase());
    const fmtFx = (f, p) => (!f && !p ? "···" : (f < 10 ? String(f) : String.fromCharCode(55 + f)) + hex2(p));
    // the dim parts (empty cells, separators, row numbers) in the frame's color
    const dim = (t) => `<span class="tp-fr">${tri(esc(t))}</span>`;
    const blankLines = (n) => Array.from({ length: n }, () => " ".repeat(COLS));
    // AY music: notes are named for the Spectrum's AY clock (1.7734 MHz), the one the
    // trackers' note tables are made for, whatever machine plays them
    const AY_CLOCK = 1773400, LOW = 24;       // the keyboard from C1 (MIDI 24), 8 octaves
    const BLACK = [0, 1, 0, 1, 0, 0, 1, 0, 1, 0, 1, 0];
    const whiteAt = (m) => { let k = 0; for (let x = LOW; x < m; x++) if (!BLACK[x % 12]) k++; return k; };
    const midiOf = (hz) => (hz > 0 ? Math.round(69 + 12 * Math.log2(hz / 440)) : -1);
    const fmtMidi = (m) => (m < 0 ? "···" : NOTE[m % 12] + ((m / 12 | 0) - 1));
    // the envelope's 16 shapes as text (ASCII and Latin-1: one column in every font)
    const SHAPES = ["\\___", "\\___", "\\___", "\\___", "/___", "/___", "/___", "/___",
      "\\\\\\\\", "\\___", "\\/\\/", "\\¯¯¯", "////", "/¯¯¯", "/\\/\\", "/___"];
    // Every channel of the AY chips playing: its note (from the tone period), what the
    // mixer lets through, its volume or the envelope, the note of the envelope's cycle
    // when it repeats ("buzzer"), how loud it is (0..1), its color in the theme.
    function ayChannels(v) {
      const out = [], hues = v.chips > 1 ? [0.15, 0.5, 0.85, 0.32, 0.67, 1] : [0.3, 0.65, 1];
      for (let chip = 0; chip < v.chips; chip++) {
        const r = v.regs.subarray(14 * chip, 14 * chip + 14), shape = (v.shapes[chip] ?? 0) & 15;
        const ep = r[11] | (r[12] << 8);
        for (let c = 0; c < 3; c++) {
          const period = r[2 * c] | ((r[2 * c + 1] & 15) << 8);
          const tone = !((r[7] >> c) & 1), noise = !((r[7] >> (c + 3)) & 1);
          const vol = r[8 + c] & 15, env = !!(r[8 + c] & 16);
          // a repeating envelope is a tone of its own: a saw's cycle 256 periods of the
          // clock, a triangle's 512
          const cycle = [8, 12].includes(shape) ? 256 : [10, 14].includes(shape) ? 512 : 0;
          const buzz = env && cycle && ep ? midiOf(AY_CLOCK / (cycle * ep)) : -1;
          const sounds = (tone || noise || buzz >= 0) && (vol || env);
          out.push({
            name: "ABC"[c], tone: tone && sounds, noise, env, vol, period,
            note: tone && period ? midiOf(AY_CLOCK / (16 * period)) : -1, buzz: sounds ? buzz : -1,
            level: sounds ? (env ? 1 : vol / 15) : 0, hue: hues[3 * chip + c],
          });
        }
      }
      return out;
    }
    // An AY cell as Vortex Tracker shows it: the note (C-1 is 1, a rest R--), then the
    // sample (0-9A-V), envelope shape (F: off), ornament and volume, then the effect
    // (number, delay, parameter); "·" for nothing.
    const B32 = "0123456789ABCDEFGHIJKLMNOPQRSTUV";
    const ayNote = (x) => (!x ? "···" : x === 255 ? "R--" : NOTE[(x - 1) % 12] + (((x - 1) / 12 | 0) + 1));
    const ayCell = (c) => [ayNote(c[0]),
      (c[1] ? B32[(c[1] - 1) & 31] : "·") + (!c[2] ? "·" : c[2] === 16 ? "F" : c[2].toString(16).toUpperCase())
        + (c[3] ? ((c[3] - 1) & 15).toString(16).toUpperCase() : "·") + (c[4] ? c[4].toString(16).toUpperCase() : "·"),
      c[5] ? c[5].toString(16).toUpperCase() + (c[6] & 15).toString(16).toUpperCase() + hex2(c[7]) : "····"];
    // the pattern playing, as Vortex Tracker shows it: per row and chip the envelope
    // period and the noise set there, then its channels; as many columns as fit (in a
    // font made smaller down to 0.6), the current row in the middle, the neighbours in
    // the order list dimmed
    function ayPattern(s, n, v) {
      const p = v.pat, at = v.pattern, now = v.row;
      if (at < 0 || at >= p.rows.length) return blankLines(n);
      const forms = [(c) => ayCell(c), (c) => ayCell(c).slice(0, 2), (c) => ayCell(c).slice(0, 1)];
      const cellW = (f) => f(new Uint8Array(8)).join(" ").length;
      const need = (f) => 3 + p.chips * 8 + p.channels * (1 + cellW(f));
      const form = forms.find((f) => need(f) * 0.6 <= COLS) || forms[2];
      const scale = Math.min(1, COLS / need(form));
      const o = p.orders, valid = (q) => q !== undefined && q < p.rows.length;
      const before = v.order > 0 && valid(o[v.order - 1]) ? o[v.order - 1] : -1;
      const after = v.order >= 0 && valid(o[v.order + 1]) ? o[v.order + 1] : -1;
      const mid = Math.floor((n - 1) / 2), out = [];
      for (let l = 0; l < n; l++) {
        let r = now + l - mid, q = at;
        if (r < 0 && before >= 0) { q = before; r += p.rows[before]; }
        else if (r >= p.rows[at] && after >= 0) { r -= p.rows[at]; q = after; }
        if (r < 0 || r >= p.rows[q]) { out.push(" ".repeat(COLS)); continue; }
        const cur = q === at && r === now, near = q !== at, color = s.color(cur ? 1 : 0.5);
        const paint = (t) => (near || /^[·]+$/.test(t) ? dim(t) : span(color, t));
        let html = cur ? span(color, hex2(r) + "►") : dim(hex2(r) + " ");
        for (let chip = 0; chip < p.chips; chip++) {
          const h = p.head(q, r, chip);
          html += dim("│") + paint(h.env === null ? "····" : h.env.toString(16).toUpperCase().padStart(4, "0"))
            + " " + paint(h.noise === null ? "··" : hex2(h.noise));
          for (let c = 3 * chip; c < 3 * chip + 3; c++) html += dim("│") + form(p.cell(q, r, c)).map(paint).join(" ");
        }
        out.push(scale < 1
          ? `<span class="tp-shrunk" style="width:${COLS}ch"><span style="font-size:${(scale * 100).toFixed(1)}%">${html}</span></span>`
          : center(html, need(form)));
      }
      return out;
    }
    // A new note flashes its channel's bar (Channels, Registers): a channel at one level
    // (a held envelope, a "buzzer" bass) still shows its notes. Short and falling fast
    // (150 ms, squared), so notes a tenth of a second apart still pulse instead of
    // keeping the bar lit. The style for the bar's fill ("" when not lit).
    function noteFlash(v, c, t) {
      const k = Math.max(0, 1 - (t - (v.hits[c] ?? -1e9)) / 150) ** 2;
      return k > 0 ? `filter:brightness(${(1 + 0.8 * k).toFixed(2)}) saturate(${(1 - 0.4 * k).toFixed(2)});` : "";
    }
    // the theme across a bar, left to right (the filled part shows the colors of its place)
    const barGrad = (s) => `linear-gradient(to right, ${Array.from({ length: 9 }, (_, i) => s.color(i / 8)).join(", ")})`;
    // the channels' notes in a line, each in its color (a chip's channels apart)
    function ayLegend(s, chs) {
      let html = "", len = 0;
      chs.forEach((c, i) => {
        if (i) { const sep = i % 3 ? "  " : " │ "; html += dim(sep); len += sep.length; }
        const note = c.tone ? fmtMidi(c.note) : c.buzz >= 0 ? fmtMidi(c.buzz) : c.noise && c.level ? "nse" : "···";
        const text = `${note.padEnd(4)}${c.env ? "E" : c.vol.toString(16).toUpperCase()}`;
        html += span(s.color(c.hue), c.name) + " " + (c.level ? span(s.color(c.hue), text) : dim(text));
        len += 2 + text.length;
      });
      return center(html, len);
    }
    const DRAW = {
      // LED bars of "▂▂" segments with peak hold
      spectrum(s, n) {
        const out = [];
        for (let r = 0; r < n; r++) {
          const t = n - r;                    // the level this line lights at
          const row = [];
          for (let b = 0; b < s.bands; b++) {
            const level = Math.round(s.levels[b] / s.rows * n), peak = Math.round(s.peaks[b] / s.rows * n);
            // a bar up to its level, and above it the hanging peak segment
            row.push(level >= t || (peak === t && peak > level) ? "▂▂" : "  ");
          }
          const bars = row.join(" ");
          out.push(center(span(s.color(t / n), bars), bars.length));
        }
        return out;
      },
      // the same bands as solid bars: boxes with one vertical gradient of the theme over
      // the whole drawing (each line shifted to its place, so the color runs on smoothly
      // from line to line), the top cell filled only as far as the level reaches
      bars(s, n) {
        const grad = `linear-gradient(to top, ${Array.from({ length: 9 }, (_, i) => s.color(i / 8)).join(", ")})`;
        const out = [];
        for (let r = 0; r < n; r++) {
          const k = n - 1 - r;                // this line covers heights k..k+1
          let html = "";
          for (let b = 0; b < s.bands; b++) {
            const part = Math.max(0, Math.min(1, s.levels[b] / s.rows * n - k));
            if (b) html += " ";
            if (part < 0.04) { html += "  "; continue; }
            // a part-filled cell: its top masked off (a mask, not the window's background
            // painted over: the dark window is translucent)
            const g = part < 1 ? `linear-gradient(transparent ${((1 - part) * 100).toFixed(1)}%, #000 0)` : "";
            const mask = g ? `-webkit-mask-image:${g};mask-image:${g};` : "";
            html += `<span class="tp-px" style="width:2ch;background:${grad};background-size:100% ${n}lh;background-position:0 -${r}lh;${mask}"></span>`;
          }
          out.push(center(html, s.bands * 3 - 1));
        }
        return out;
      },
      // an oscilloscope: one thin line of the wave in Braille dots, steady on a rising
      // zero crossing; each column the mean of its samples (no aliasing)
      scope(s, n) {
        const w = COLS * 2, h = n * 4, d = s.wave, dots = new Uint8Array(w * h);
        let start = 0;
        for (let i = 1; i < d.length / 2; i++) if (d[i - 1] < 0 && d[i] >= 0) { start = i; break; }
        let peak = 0;
        for (let i = 0; i < d.length; i++) peak = Math.max(peak, Math.abs(d[i]));
        s.gain.scope += (Math.max(0.05, peak) - s.gain.scope) * 0.1;
        // zero on a row of dots (not between two): silence is one thin line, not a band
        // of two rows flickering with the faintest noise
        const len = Math.min(d.length - start, 1024), step = len / w, mid = Math.floor(h / 2);
        let prev = null;
        for (let x = 0; x < w; x++) {
          let sum = 0, k = 0;
          for (let i = Math.floor(x * step); i < Math.floor((x + 1) * step) || k === 0; i++, k++) sum += d[start + i];
          const y = Math.min(h - 1, Math.round(mid - Math.max(-1, Math.min(1, sum / k / s.gain.scope)) * (mid - 1)));
          // joined to the last point: a line, not scattered dots
          const [a, b] = prev === null ? [y, y] : [Math.min(prev, y), Math.max(prev, y)];
          for (let yy = a; yy <= b; yy++) dots[yy * w + x] = 1;
          prev = y;
        }
        // the darker half of the theme: a trace on a dark screen, brighter at its swings
        const half = (n - 1) / 2 || 1;
        return braille(dots, COLS, n, (r) => s.color(0.05 + 0.4 * Math.abs(r - half) / half));
      },
      // left and right levels (RMS, VU-like ballistics) with peak hold, and a dB scale
      vu(s, n) {
        const label = 3, tail = 7, bw = COLS - label - tail, lo = -48;   // "L  " … " -12dB"
        const pos = (db) => Math.round(Math.min(1, Math.max(0, (db - lo) / -lo)) * bw);
        // the theme across the whole bar: a filled part shows the colors of its place
        const grad = `linear-gradient(to right, ${Array.from({ length: 9 }, (_, i) => s.color(i / 8)).join(", ")})`;
        const bar = (ch, i) => {
          const v = s.vu[i], fill = pos(v.rms), pk = Math.min(bw, pos(v.peak));
          // the level over the track; the held peak half a column, in its place's color
          let html = `<span class="tp-vu" style="width:${bw}ch">`;
          if (fill > 0) html += `<span style="left:0;width:${fill}ch;background:${grad};background-size:${bw}ch 100%"></span>`;
          if (pk > fill) html += `<span style="left:${pk - 1}ch;width:.5ch;background:${s.color((pk - 1) / bw)}"></span>`;
          html += "</span>";
          const db = v.rms <= lo ? "  -∞" : String(Math.round(v.rms)).padStart(4);
          return `${ch}  ${html} ${esc(db)}dB`;
        };
        let scale = " ".repeat(bw);
        for (const db of [-40, -30, -20, -10, -6, -3, 0]) {
          const t = String(db), at = Math.min(bw - t.length, Math.max(0, pos(db) - Math.ceil(t.length / 2)));
          scale = scale.slice(0, at) + t + scale.slice(at + t.length);
        }
        // in the middle of the box: as far from the progress line as from the keys
        const blank = " ".repeat(COLS);
        // the scale a line under R, raised a third of a line towards the bars
        const lines = [bar("L", 0), blank, bar("R", 1), blank,
          `<span class="tp-fr" style="position:relative;top:-.35lh">${" ".repeat(label)}${esc(scale)}${" ".repeat(tail)}</span>`];
        // the odd spare line goes above: the separator below adds half a line of its own
        const top = Math.ceil((n - lines.length) / 2);
        return Array.from({ length: n }, (_, r) => lines[r - top] ?? blank);
      },
      // the pattern playing, as a tracker shows it: the current row in the middle,
      // channels side by side, as many columns of each cell as fit (note, instrument,
      // the XM volume, the effect); a format without patterns (S3M, IT) shows its channels
      pattern(s, n) {
        const v = audio.tracker();
        if (v && v.pat && v.pat.kind === "ay") return ayPattern(s, n, v);
        if (!v || !v.pat) return DRAW.channels(s, n);
        const p = v.pat, ch = p.channels, at = v.pattern, now = v.row;
        if (at < 0 || at >= p.rows.length) return blankLines(n);
        const rows = p.rows[at], rn = rows > 100 ? 3 : 2, xm = p.kind === "xm";
        const parts = [
          (c) => [fmtNote(c[0]), fmtInstr(c[1]), ...(xm ? [fmtVol(c[2])] : []), fmtFx(c[3], c[4])],
          (c) => [fmtNote(c[0]), fmtInstr(c[1]), fmtFx(c[3], c[4])],
          (c) => [fmtNote(c[0]), fmtInstr(c[1])],
          (c) => [fmtNote(c[0])],
        ];
        const width = (f) => f(new Uint8Array(5)).join(" ").length;
        // the richest form that fits every channel (each with a separator) in a font
        // made smaller as far as MIN_SCALE (8 channels of MOD keep their effects), or the
        // notes of as many as fit
        const MIN_SCALE = 0.6;
        const need = (f, k = ch) => rn + 1 + k * (width(f) + 1);
        const form = parts.find((f) => need(f) * MIN_SCALE <= COLS) || parts[3];
        // all channels, or (too many even for the notes) as many as fit at full size
        const shown = need(form) * MIN_SCALE <= COLS ? ch : Math.max(1, Math.floor((COLS - rn - 1) / (width(form) + 1)));
        const scale = Math.min(1, COLS / need(form, shown));
        const mid = Math.floor((n - 1) / 2);
        // around the pattern its neighbours in the order list, dimmed, as trackers show
        // them: the end of the one before, the start of the one after
        const o = p.orders, valid = (q) => q !== undefined && q < p.rows.length;
        const before = v.order > 0 && valid(o[v.order - 1]) ? o[v.order - 1] : -1;
        const after = v.order >= 0 && valid(o[v.order + 1]) ? o[v.order + 1] : -1;
        const out = [];
        for (let l = 0; l < n; l++) {
          let r = now + l - mid, q = at;
          if (r < 0 && before >= 0) { q = before; r += p.rows[before]; }
          else if (r >= rows && after >= 0) { r -= rows; q = after; }
          if (r < 0 || r >= p.rows[q]) { out.push(" ".repeat(COLS)); continue; }
          const cur = q === at && r === now, near = q !== at;
          // the playing row bright in the theme's top color, the others in its middle,
          // the neighbours' rows dimmed
          const color = s.color(cur ? 1 : 0.5);
          const paint = (t) => (near || /^[·]+$/.test(t) ? dim(t) : span(color, t));
          let html = cur ? span(color, String(r).padStart(rn, "0") + "►") : dim(String(r).padStart(rn, "0") + " ");
          for (let c = 0; c < shown; c++) {
            html += dim("│") + form(p.cell(q, r, c)).map(paint).join(" ");
          }
          // the line in its font size, centred in the box's width
          out.push(scale < 1
            ? `<span class="tp-shrunk" style="width:${COLS}ch"><span style="font-size:${(scale * 100).toFixed(1)}%">${html}</span></span>`
            : center(html, need(form, shown)));
        }
        return out;
      },
      // a bar per channel, like the VU meter's: the dotted track, the level (the
      // channel's peak, falling back smoothly) in one gradient of the theme, the held
      // peak; the bars share the box's height evenly, thinner the more channels there
      // are, with the channel, its last note and instrument beside each (smaller with
      // thin bars, only the number with very thin ones)
      channels(s, n) {
        const v = audio.tracker();
        if (!v || !v.channels) return blankLines(n);
        const ch = v.channels, fx = s.fx, t = global.performance.now();
        if (!fx.chv || fx.chv.length !== ch) {
          fx.chv = new Array(ch).fill(0);
          fx.chp = new Array(ch).fill(0);
          fx.cht = new Array(ch).fill(0);
        }
        for (let c = 0; c < ch; c++) {
          fx.chv[c] = Math.max(v.vols[c] || 0, fx.chv[c] - s.dt * 2.5);
          // the peak held for a while, then falling, as on the VU meter
          if (fx.chv[c] >= fx.chp[c]) { fx.chp[c] = fx.chv[c]; fx.cht[c] = t; }
          else if (t - fx.cht[c] > SPEC.HOLD * 1000) fx.chp[c] = Math.max(fx.chv[c], fx.chp[c] - s.dt * 0.5);
        }
        const struck = (c) => t - (v.hits[c] || -1e9) < 120;
        // AY music: the channel's letter (with the chip's number under TurboSound), its
        // note and volume from the registers; tracker modules: the number, the last note
        // and instrument
        const ay = v.chips ? ayChannels(v) : null;
        const nameOf = (c) => {
          if (ay && ay[c]) {
            const a = ay[c], note = a.tone ? fmtMidi(a.note) : a.buzz >= 0 ? fmtMidi(a.buzz) : a.noise && a.level ? "nse" : "···";
            return [(v.chips > 1 ? String((c / 3 | 0) + 1) : " ") + a.name, `${note.padEnd(4)}${a.env ? "E" : a.vol.toString(16).toUpperCase()} `];
          }
          return [String(c + 1).padStart(2, "0"), `${v.notes[c] ? fmtNote(v.notes[c]) : "···"} ${fmtInstr(v.instrs[c] || 0)}`];
        };
        const h = n / ch, gap = Math.min(0.35, h * 0.25);   // lines per channel, between bars
        // labels as big as the bars allow: whole ones from a line, the number alone when thin
        const scale = Math.min(1, h / 0.9), full = scale >= 0.75, label = full ? 10 : 3, bw = COLS - label;
        const grad = `linear-gradient(to right, ${Array.from({ length: 9 }, (_, i) => s.color(i / 8)).join(", ")})`;
        return Array.from({ length: n }, (_, l) => {
          let labels = "", bars = "";
          for (let c = 0; c < ch; c++) {
            const y0 = c * h + gap / 2, y1 = (c + 1) * h - gap / 2, mid = (y0 + y1) / 2;
            // the label on the line with the middle of its bar, centred on it
            if (Math.floor(mid) === l && scale >= 0.35) {
              const [head, rest] = nameOf(c);
              const text = full ? `${head} ${rest}` : head;
              // a silent channel (its last note played out) shows that note dimmed
              const quiet = fx.chv[c] < 0.02;
              const html = full
                ? (struck(c) ? span(s.color(1), head) : dim(head)) + (quiet ? dim(text.slice(2)) : span(s.color(0.6), text.slice(2)))
                : struck(c) ? span(s.color(1), text) : dim(text);
              labels += `<span style="top:${((mid - l) * 100).toFixed(1)}%;font-size:${(scale * 100).toFixed(0)}%">${html}</span>`;
            }
            // this line's share of the bar, as parts of the line
            const top = Math.max(0, y0 - l), bottom = Math.min(1, y1 - l);
            if (bottom <= top) continue;
            const box = `top:${(top * 100).toFixed(1)}%;height:${((bottom - top) * 100).toFixed(1)}%;`;
            // the dots keep their places across the lines a bar spans
            bars += `<span class="tp-cbt" style="${box}width:${bw}ch;background-position:0 ${(y0 - l - top).toFixed(3)}lh"></span>`;
            const fill = fx.chv[c] * bw, pk = Math.min(bw, fx.chp[c] * bw);
            const lit = noteFlash(v, c, t);
            if (fill > 0.02) bars += `<span style="${box}width:${fill.toFixed(2)}ch;background:${grad};background-size:${bw}ch 100%;${lit}"></span>`;
            if (pk > fill + 0.5) bars += `<span style="${box}left:${(pk - 0.5).toFixed(2)}ch;width:.5ch;background:${s.color(pk / bw)}"></span>`;
          }
          return `<span class="tp-cl" style="width:${label}ch">${labels}</span><span class="tp-cb" style="width:${bw}ch">${bars}</span>`;
        });
      },
      // AY music: a keyboard of the 8 octaves the trackers play (C1..B8), each channel's
      // note lit in a color of its own, brighter the louder it is (an envelope's "buzzer"
      // bass at the note of its cycle); a line of the channels' notes above, the octaves
      // below
      piano(s, n) {
        const v = audio.tracker();
        if (!v || !v.chips) return blankLines(n);
        const chs = ayChannels(v), whites = 56, kw = COLS / whites;
        // the key lit for each note, by the loudest channel on it
        const lit = new Map();
        for (const c of chs) {
          for (const m of [c.tone ? c.note : -1, c.buzz]) {
            if (m < LOW || m > LOW + 95 || !c.level) continue;
            if (!lit.has(m) || lit.get(m).level < c.level) lit.set(m, c);
          }
        }
        const fill = (m, base) => {
          const c = lit.get(m);
          return c ? `color-mix(in srgb, ${s.color(c.hue)} ${Math.round(40 + 60 * c.level)}%, ${base})` : base;
        };
        const key = (left, width, bg) => `<span style="top:0;height:100%;left:${left.toFixed(2)}ch;width:${width.toFixed(2)}ch;background:${bg}"></span>`;
        const keys = (black) => {
          let html = "";
          for (let m = LOW; m < LOW + 96; m++) {
            if (!BLACK[m % 12]) html += key(whiteAt(m) * kw + 0.06, kw - 0.12, fill(m, "#e8e8e8"));
          }
          if (black) {
            for (let m = LOW; m < LOW + 96; m++) {
              if (BLACK[m % 12]) html += key(whiteAt(m + 1) * kw - kw * 0.32, kw * 0.64, fill(m, "#181818"));
            }
          }
          return `<span class="tp-cb" style="width:${COLS}ch">${html}</span>`;
        };
        // the octaves under their C keys
        const oct = new Array(COLS).fill(" ");
        for (let m = LOW; m < LOW + 96; m += 12) oct[Math.min(COLS - 1, Math.round(whiteAt(m) * kw + kw / 2 - 0.5))] = String((m / 12 | 0) - 1);
        const out = [ayLegend(s, chs)];
        for (let l = 1; l < n - 1; l++) out.push(keys(l <= Math.round((n - 2) * 0.6)));
        out.push(dim(oct.join("")));
        return out;
      },
      // AY music: the chips' registers as the scene's tools show them, the ones just
      // changed bright; under them per channel its note, tone period, volume (a bar; an
      // envelope striped), the mixer (tone, noise, envelope); the noise, the envelope's
      // period and shape
      registers(s, n) {
        const v = audio.tracker();
        if (!v || !v.chips) return blankLines(n);
        const t = global.performance.now(), chs = ayChannels(v);
        const fresh = (k) => t - (v.changed[k] || -1e9) < 150;
        const hexLine = (chip, label) => {
          const r = v.regs.subarray(14 * chip, 14 * chip + 14);
          let html = dim(label);
          for (let k = 0; k < 14; k++) {
            const x = k === 13 ? (v.shapes[chip] ?? 0) : r[k];
            html += " " + span(s.color(fresh(14 * chip + k) ? 1 : 0.45), hex2(x));
          }
          return [html, label.length + 42];
        };
        // the noise period, the envelope's period and shape: 25 columns, or 14 short
        const envLine = (chip, short) => {
          const r = v.regs.subarray(14 * chip, 14 * chip + 14), sh = (v.shapes[chip] ?? 0) & 15;
          const ep = r[11] | (r[12] << 8), restarted = t - (v.shaped[chip] || -1e9) < 150;
          const [nl, el] = short ? ["N", " E"] : ["noise ", "  env "];
          return `${dim(nl)}${span(s.color(0.7), hex2(r[6] & 31))}${dim(el)}${span(s.color(0.7), ep.toString(16).toUpperCase().padStart(4, "0"))}`
            + ` ${span(s.color(restarted ? 1 : 0.6), SHAPES[sh])}` + (short ? "" : ` ${span(s.color(0.6), sh.toString(16).toUpperCase())}`);
        };
        const chLine = (c, bar) => {
          const lit = noteFlash(v, chs.indexOf(c), t);
          const quiet = !c.level;
          const note = c.tone ? fmtMidi(c.note) : c.buzz >= 0 ? fmtMidi(c.buzz) : "···";
          const flags = (c.tone ? "T" : "·") + (c.noise ? "N" : "·") + (c.env ? "E" : "·");
          // the volume as the channels' bars are drawn: the dotted track, the level in one
          // smooth gradient of the theme over the whole width; the envelope striped
          const fill = (c.env ? 1 : c.vol / 15) * bar, box = "top:22%;height:56%;";
          const stripe = "repeating-linear-gradient(90deg, #000 0 .4ch, transparent .4ch .55ch)";
          const stripes = c.env ? `-webkit-mask-image:${stripe};mask-image:${stripe};` : "";
          let cellsHtml = `<span class="tp-cb" style="width:${bar}ch"><span class="tp-cbt" style="${box}width:${bar}ch"></span>`;
          if (fill > 0) {
            cellsHtml += `<span style="${box}width:${fill.toFixed(2)}ch;background:${barGrad(s)};background-size:${bar}ch 100%;${stripes}${lit}"></span>`;
          }
          cellsHtml += "</span>";
          const head = span(s.color(c.hue), c.name) + " " + (quiet ? dim(note.padEnd(4)) : span(s.color(0.8), note.padEnd(4)));
          return head + dim(c.period.toString(16).toUpperCase().padStart(3, "0")) + " " + cellsHtml + " "
            + span(s.color(0.8), c.env ? "E" : c.vol.toString(16).toUpperCase()) + " " + span(s.color(0.6), flags);
        };
        const width = (bar) => 1 + 1 + 4 + 3 + 1 + bar + 1 + 1 + 1 + 3;
        const out = [];
        if (v.chips === 1) {
          const [hex, hl] = hexLine(0, "  ");
          let head = "  ";
          for (let k = 0; k < 14; k++) head += " R" + k.toString(16).toUpperCase();
          out.push(center(dim(head), hl), center(hex, hl), " ".repeat(COLS));
          for (const c of chs) out.push(center(chLine(c, 30), width(30)));
          out.push(" ".repeat(COLS), center(envLine(0), 25));
        } else if (v.chips === 2) {
          // TurboSound: a block of four lines a chip
          for (let chip = 0; chip < 2; chip++) {
            const [hex, hl] = hexLine(chip, `AY${chip + 1}`);
            out.push(center(hex + "  " + envLine(chip, true), hl + 2 + 14));
            for (const c of chs.slice(3 * chip, 3 * chip + 3)) out.push(center(chLine(c, 30), width(30)));
          }
        } else {
          for (let chip = 0; chip < v.chips; chip++) {
            const [hex, hl] = hexLine(chip, `AY${chip + 1}`);
            out.push(center(hex + "  " + envLine(chip, true), hl + 2 + 14));
          }
        }
        while (out.length < n) out.push(" ".repeat(COLS));
        return out.slice(0, n);
      },
      // a starfield driven by the music: faster when louder, kicked by the bass
      stars(s, n) {
        const fx = s.fx, count = 140;
        const spawn = (far) => ({ x: Math.random() * 2 - 1, y: Math.random() * 2 - 1, z: far ? 1 : Math.random() });
        if (!fx.stars) fx.stars = Array.from({ length: count }, () => spawn(false));
        const speed = 0.08 + 0.9 * s.loud * s.loud + 0.6 * s.bass;
        const grid = Array.from({ length: n }, () => new Array(COLS).fill(null));
        for (const st of fx.stars) {
          st.z -= speed * s.dt;
          // a cell is about twice as high as wide: x spreads twice as far
          const sx = Math.round(COLS / 2 + (st.x / st.z) * COLS / 4), sy = Math.round(n / 2 + (st.y / st.z) * n / 4);
          if (st.z <= 0.02 || sx < 0 || sx >= COLS || sy < 0 || sy >= n) { Object.assign(st, spawn(true)); continue; }
          const near = 1 - st.z;
          grid[sy][sx] = [near > 0.75 ? "*" : near > 0.45 ? "+" : near > 0.2 ? "·" : ".", near];
        }
        return grid.map((row) => cells(row.map((c) => c || [" ", 0])));
      },
    };
    // A: show / hide the analyzer, remembered in a cookie for a year. The window is
    // drawn anew, so it grows or shrinks to fit.
    // The cover: square, the same space on its four sides — from the progress line above,
    // from the separator's line below (half a line under the box), from the frame's inner
    // line on the left and from the analyzer on the right (its lines squeezed, scaleX from
    // the right, into the columns left) — drawn in the screen's own pixels (coverDraw).
    // the analyzer's frame (tp-side): enough window lines of ║ to cover the block (the
    // count kept: the window drawn again puts them in at once)
    function sideFit() {
      const box = win.querySelector(".tp-specbox"), sides = box ? box.querySelectorAll(".tp-side") : [];
      if (!sides.length) return;
      // a window line's height: the frame's top line (its own font and line height). Not
      // the column's own scrollHeight per line: stretched to the block, the column was never
      // shorter than it, so a few lines read as tall ones and it grew one line a drawing —
      // the frame crawled down on the first open of a page
      const fr = win.querySelector(".tp-fr"), one = fr ? fr.getBoundingClientRect().height : 0;
      const rows = one ? Math.max(1, Math.ceil(box.offsetHeight / one) + 1) : sideRows;
      sideRows = rows;
      const text = Array(rows).fill("║").join("\n");
      for (const s of sides) if (s.textContent !== text) s.textContent = text;
    }
    function coverFit() {
      const box = win.querySelector(".tp-hascover");
      if (!box) return;
      const cover = box.querySelector(".tp-cover"), line = box.querySelector(".tp-spec"), frame = win.querySelector(".tp-fr");
      if (!cover || !line || !frame || !box.offsetHeight || !line.offsetWidth) return;
      const lh = frame.offsetHeight, w = line.offsetWidth, ch = w / (W - 2);
      const margin = lh * 0.3, size = Math.max(lh, box.offsetHeight + lh / 2 - 2 * margin);
      // the frame's ║: its inner stroke about seven tenths of its cell
      const left = ch * 0.7 + margin;
      Object.assign(cover.style, { left: `${left.toFixed(1)}px`, top: `${margin.toFixed(1)}px`,
        width: `${size.toFixed(1)}px`, height: `${size.toFixed(1)}px` });
      // the analyzer's lines start two columns in: what they keep, after the cover's right
      // side and the same space again
      // a centred drawing's blank columns on the left (the spectrum) are left out of that
      // space: its first column, not its line, comes the same space after the cover (the
      // line starts two columns in; scaleX from the right moves a point x of it to
      // 2ch + w - (w - x) * k)
      const lead = Number.isFinite(spec.lead) && spec.shown ? spec.lead * ch : 0;
      const k = (2 * ch + w - left - size - margin) / (w - lead);
      box.style.setProperty("--tp-cover-k", Math.max(0.3, Math.min(1, k)).toFixed(4));
      coverDraw(cover, size);
    }
    // The playing file's picture at `size` CSS pixels, in the screen's pixels (Lanczos-3
    // from the kept square, scaled once per size: kept with it)
    function coverDraw(canvas, size) {
      const src = coverNow();
      if (!src) return;
      const view = canvas.ownerDocument.defaultView || global;
      const n = Math.max(1, Math.round(size * (view.devicePixelRatio || 1)));
      if (!src.shown || src.shown.n !== n) src.shown = { n, px: n === src.m ? src.px : coverScale(src.px, src.m, n) };
      canvas.width = canvas.height = n;
      const g = canvas.getContext("2d");
      if (g) g.putImageData(new ImageData(src.shown.px, n, n), 0, 0);
    }
    function specToggle() {
      if (!spec.on) return;
      spec.shown = !spec.shown;
      writeCookie(plugOutside() ? o.pluginSpectrumCookie : o.spectrumCookie, spec.shown ? "1" : "0");
      render();
      if (spec.shown) specStart();
    }
    // A name in the separator under the analyzer for a second; another starts it again.
    function specFlash(text) {
      spec.flash = text;
      global.clearTimeout(spec.named);
      spec.named = global.setTimeout(() => { spec.named = 0; spec.flash = ""; render(); }, 1000);
      if (!spec.shown) specToggle();
      else render();
    }
    // T / Shift+T: the next / previous color theme, remembered in a cookie for a year.
    function specTheme(back) {
      if (spec.on) specThemeSet((spec.theme + (back ? THEMES.length - 1 : 1)) % THEMES.length);
    }
    function specThemeSet(i) {
      spec.theme = i;
      writeCookie(o.spectrumThemeCookie, THEMES[spec.theme].id);
      specFlash(THEMES[spec.theme].name);
    }
    // V / Shift+V: the next / previous visualizer, remembered in a cookie for a year;
    // tracker modules and AY music apart (cookies of their own), their modes only there.
    function specMode(back) {
      if (!spec.on) return;
      const n = VISUALIZERS.length, kind = playing();
      let m = VISUALIZERS.indexOf(spec.viz);
      do m = (m + (back ? n - 1 : 1)) % n; while (!fits(VISUALIZERS[m], kind));
      specModeSet(m);
    }
    // the analyzer's mode for the kind of music playing (one that fits it)
    function specModeSet(m) {
      const kind = playing();
      spec.modes[kind] = m;
      writeCookie({ tracker: o.trackerVisualizerCookie, ay: o.ayVisualizerCookie }[kind] || o.visualizerCookie, spec.viz.id);
      specFlash(spec.viz.name);
    }
    // The analysers on the sound (Web Audio), made once: the analyzer's and the plugin's
    function specGraph() {
      if (spec.an) return true;
      if (!spec.on) return false;
      try {
        const AC = global.AudioContext || global.webkitAudioContext;
        // the engine has its own context and taps its output; an element is routed
        // through the analyser to the speakers
        spec.ctx = audio.ctx || new AC();
        spec.an = spec.ctx.createAnalyser();
        spec.an.fftSize = 4096;
        spec.an.smoothingTimeConstant = 0.5;
        // the channels apart, for the VU meter
        const split = spec.ctx.createChannelSplitter(2);
        spec.anL = spec.ctx.createAnalyser();
        spec.anR = spec.ctx.createAnalyser();
        for (const a of [spec.anL, spec.anR]) a.fftSize = 2048;
        split.connect(spec.anL, 0);
        split.connect(spec.anR, 1);
        if (audio.tap) { audio.tap(spec.an); audio.tap(split); }
        else {
          const src = spec.ctx.createMediaElementSource(audio);
          src.connect(spec.an);
          src.connect(split);
          spec.an.connect(spec.ctx.destination);
          if (sink && spec.ctx.setSinkId) spec.ctx.setSinkId(sink).catch(() => {});
        }
        spec.data = new Float32Array(spec.an.frequencyBinCount);
        spec.wave = new Float32Array(spec.an.fftSize);
        spec.waveL = new Float32Array(spec.anL.fftSize);
        spec.waveR = new Float32Array(spec.anR.fftSize);
        spec.levels = new Array(spec.bands).fill(0);
        spec.peaks = new Array(spec.bands).fill(0);
        spec.held = new Array(spec.bands).fill(0);
      } catch {
        spec.on = false;                  // the player still plays, without bars
        return false;
      }
      return true;
    }
    function specStart() {
      if (farA) return;                              // its sound is not here
      if (!spec.on || !spec.shown || cast) return;   // casting: the sound is on the device
      if (!specGraph()) return;
      if (spec.ctx.state === "suspended") spec.ctx.resume().catch(() => {});
      if (!spec.raf) spec.raf = frame(specTick);
      soundLook();
    }
    // the sound tells the engine whether anything draws it (the analyzer or the plugin
    // running, the page seen): checked at each of their frames and when they stop
    function soundLook() {
      const on = !!(spec.raf || plug.raf) && !doc.hidden;
      if (on !== spec.looked) {
        spec.looked = on;
        if (audio.look) audio.look(on);
      }
    }
    doc.addEventListener("visibilitychange", () => soundLook());

    // --- a visualizer plugin (M) ------------------------------------------------------
    // One of o.plugins (MilkDrop: milkviz) in a panel in the analyzer's place (the analyzer
    // and the cover are not drawn while it is shown). The player only picks it (the
    // options), shows or hides it (M) and gives it the sound of each frame (the channels'
    // analysers); the plugin keeps its own settings, menu and keys (a click on its picture
    // gives it the focus) and draws at the panel's own pixels. Loaded when first shown.
    const plugIds = PLUGINS.filter((x) => o.plugins && o.plugins[x.id]).map((x) => x.id);
    const plug = {
      id: (() => {
        const c = readCookie(o.pluginCookie);
        if (c === "-") return "";
        return plugIds.includes(c) ? c : plugIds.includes(o.plugin) ? o.plugin : "";
      })(),
      shown: readCookie(o.pluginShownCookie) === "1",
      // where it shows: "panel" (the analyzer's place), "back" (the page's background),
      // "full" (alone, full screen: not kept, the browser asks for a key or a click);
      // detached (D), the panel only
      view: readCookie(o.pluginViewCookie) === "back" ? "back" : "panel",
      host: null,                           // the element it is in out of the window
      canvas: null, api: null, loading: null, error: "", raf: 0,
      flash: "", named: 0,                  // its name shown for a while on showing it, the timer
    };
    // shown (M): the analyzer and the cover stay away; drawn: not while the help or the
    // options are open, they take its place (the window would grow off the screen)
    const plugOn = () => !!plug.id && plug.shown && spec.on && !cast;
    const plugView = () => (pip ? "panel" : plug.view);
    // in the analyzer's place (the panel): the analyzer and the cover away
    const plugPanel = () => plugOn() && plugView() === "panel";
    const plugVisible = () => plugPanel() && !helpShown && !optsShown;
    // drawn: in the panel as above, out of the window whatever the window shows
    const plugRuns = () => plugOn() && (plugView() !== "panel" || (!helpShown && !optsShown));
    plugOutside = () => plugOn() && plugView() !== "panel";
    // where it can be seen: with the window, and as the page's background with the bar too
    const plugShows = () => !overlay.hidden || (!bar0.hidden && plugOn() && plugView() === "back");
    const plugName = (id = plug.id) => (PLUGINS.find((x) => x.id === id) || {}).name || optsText.none;
    // A plugin's name for two seconds after showing or picking it; another starts it again.
    function plugFlash() {
      plug.flash = plugName();
      global.clearTimeout(plug.named);
      plug.named = global.setTimeout(() => { plug.named = 0; plug.flash = ""; render(); }, 2000);
    }
    // the bottom frame with the name at the right (over the picture's edge; a click hides it)
    function plugBottom() {
      const t = plug.flash, at = W - textCols(t) - 3;
      return `<span class="tp-fr">╚${"═".repeat(at)} </span><span class="tp-help tp-plugname" data-key="Plugin" title="${KEYMAPS[keymap].plugin}">${esc(t)}</span><span class="tp-fr"> ═╝</span>`;
    }
    // its lines: the frame only (the canvas over them), or what went wrong in the middle
    function plugBox() {
      const blank = `<span class="tp-fr">║</span>${" ".repeat(W)}<span class="tp-fr">║</span>`;
      const lines = Array.from({ length: PLUG_ROWS }, () => blank);
      if (plug.error) {
        const t = fit(plug.error, W - 2), pad = Math.floor((W - textCols(t)) / 2);
        lines[PLUG_ROWS >> 1] = `<span class="tp-fr">║</span>${" ".repeat(pad)}<span class="tp-help">${esc(t)}</span>${" ".repeat(W - pad - textCols(t))}<span class="tp-fr">║</span>`;
      }
      return `<span class="tp-plugbox">${lines.join("\n")}</span>`;
    }
    // the canvas into the window's new drawing: inside the frame, close to it on the four
    // sides, its size whole screen pixels (the plugin draws them one for one: nothing
    // stretched by the browser); the focus kept
    function plugFit(focused) {
      const back = plugOn() && plugView() === "back" && plugShows();
      overlay.classList.toggle("tp-plugback", back);
      doc.documentElement.classList.toggle("tp-plugback-page", back);
      if (back) doc.documentElement.style.setProperty("--tp-dpx", `${1 / ((doc.defaultView || global).devicePixelRatio || 1)}px`);
      if (plugOn() && plugView() !== "panel") return plugOut(focused);
      if (plug.host) plug.host.hidden = true;
      const box = win.querySelector(".tp-plugbox");
      if (!box || !plug.canvas || plug.error) return;
      box.append(plug.canvas);
      const view = box.ownerDocument.defaultView || global, dpr = view.devicePixelRatio || 1;
      // up to the frame: the ║'s inner stroke is about seven tenths into its cell, and a
      // couple of pixels off it; above, the progress line's text: a little room under it;
      // with the bottom frame right below (no key line), down into that line, to its ═'s
      // upper stroke
      const ch = box.offsetWidth / (W + 2), gap = 2, lh = box.offsetHeight / PLUG_ROWS;
      const down = lh * PLUG_DOWN;
      const px = (v) => Math.max(16, Math.floor(v * dpr)) / dpr;
      const top = Math.round(lh * PLUG_TOP * dpr) / dpr;
      const w = px(box.offsetWidth - 2 * (ch * 0.75 + gap)), h = px(box.offsetHeight + down - top - gap);
      Object.assign(plug.canvas.style, { left: `${(box.offsetWidth - w) / 2}px`, top: `${top}px`,
        width: `${w}px`, height: `${h}px` });
      if (focused) plug.canvas.focus({ preventScroll: true });
    }
    // out of the window: the canvas in its own element over the whole viewport, behind the
    // page, or full screen; hidden with the player
    function plugOut(focused) {
      if (!plug.host) {
        plug.host = doc.createElement("div");
        plug.host.className = "tp-plughost";
        plug.host.hidden = true;
        // full screen: the mouse pointer goes after 2 s still, a move or a click brings it back
        let still = 0;
        const awake = () => {
          clearTimeout(still);
          plug.host.classList.remove("tp-plug-idle");
          if (doc.fullscreenElement === plug.host) still = setTimeout(() => plug.host.classList.add("tp-plug-idle"), 2000);
        };
        for (const t of ["pointermove", "pointerdown", "wheel"]) plug.host.addEventListener(t, awake, { passive: true });
        // full screen left (Esc, the browser's own): back to where it was before
        plug.host.addEventListener("fullscreenchange", () => {
          awake();
          if (!doc.fullscreenElement && plug.view === "full") plugViewSet(plug.before || "panel", false);
        });
        doc.body.prepend(plug.host);
      }
      plug.host.hidden = !plugShows() || !plug.canvas || !!plug.error;
      if (plug.canvas && plug.canvas.parentNode !== plug.host) {
        plug.canvas.removeAttribute("style");
        plug.host.append(plug.canvas);
      }
      if (focused && plug.canvas && plugView() === "full") plug.canvas.focus({ preventScroll: true });
    }
    // Shift+M, the options: where it shows (back: the one before), kept unless full screen
    function plugViewSet(view, request = true) {
      const was = plug.view;
      if (view === "full" && was !== "full") plug.before = was;
      plug.view = view;
      if (view !== "full") writeCookie(o.pluginViewCookie, view);
      // behind the page nothing reaches it (no clicks, no keys): its menu closed
      if (view === "back" && plug.api && plug.api.menu) plug.api.menu(false);
      coverFetch();
      render();
      plugStart();
      specStart();
      if (view === "full" && request && plug.host && !plug.host.hidden) {
        const req = plug.host.requestFullscreen || plug.host.webkitRequestFullscreen;
        // no full screen here (not allowed, no API): where it was
        const back = () => { if (plug.view === "full") plugViewSet(plug.before || "panel", false); };
        if (!req) return back();
        Promise.resolve(req.call(plug.host, { navigationUI: "hide" }))
          .then(() => plug.canvas && plug.canvas.focus({ preventScroll: true }))
          .catch(back);
      } else if (view !== "full" && was === "full" && doc.fullscreenElement === plug.host) {
        Promise.resolve(doc.exitFullscreen()).catch(() => {});
      }
    }
    // the player closed, the plugin hidden: nothing of it left on the page (full screen: a
    // view that ends with it, the one before kept)
    function plugAway() {
      overlay.classList.remove("tp-plugback");
      doc.documentElement.classList.remove("tp-plugback-page");
      if (plug.host) plug.host.hidden = true;
      if (plug.view === "full") {
        plug.view = plug.before || "panel";
        if (doc.fullscreenElement === plug.host) Promise.resolve(doc.exitFullscreen()).catch(() => {});
      }
    }
    const PLUG_VIEWS = ["panel", "back", "full"];
    function plugViewNext(back) {
      if (!plugIds.length || !spec.on || pip) return;
      if (!plug.id) plug.id = plugIds[0];
      if (!plug.shown) { plug.shown = true; writeCookie(o.pluginShownCookie, "1"); }
      const i = PLUG_VIEWS.indexOf(plug.view);
      plugViewSet(PLUG_VIEWS[(i + (back ? PLUG_VIEWS.length - 1 : 1)) % PLUG_VIEWS.length]);
    }
    // a view picked from the options' list: as M would show it
    function plugViewPick(view) {
      if (!plugIds.length || !spec.on || pip) return;
      if (!plug.id) plug.id = plugIds[0];
      if (!plug.shown) { plug.shown = true; writeCookie(o.pluginShownCookie, "1"); }
      plugViewSet(view);
    }
    // the plugin's script, once (it defines its global)
    function plugScript(def, cfg) {
      if (global[def.global]) return Promise.resolve(global[def.global]);
      return new Promise((resolve, reject) => {
        const el = doc.createElement("script");
        el.src = cfg.script;
        el.onload = () => (global[def.global] ? resolve(global[def.global]) : reject(new Error(def.global)));
        el.onerror = () => reject(new Error(cfg.script));
        doc.head.append(el);
      });
    }
    function plugStart() {
      if (plug.host) plug.host.hidden = !plugShows() || !plugOn() || plugView() === "panel" || !plug.canvas || !!plug.error;
      if (!plugShows() || !plugRuns()) return;
      if (!specGraph()) { render(); return; }
      if (spec.ctx.state === "suspended") spec.ctx.resume().catch(() => {});
      if (!plug.canvas) {
        plug.canvas = doc.createElement("canvas");
        plug.canvas.className = "tp-plug";
        plug.canvas.setAttribute("aria-label", plugName());
        plugFit(false);
        if (plug.host) plug.host.hidden = !plugShows() || plugView() === "panel";
      }
      if (!plug.api && !plug.loading && !plug.error) {
        const id = plug.id, cfg = o.plugins[id], canvas = plug.canvas;
        plug.loading = plugScript(PLUGINS.find((x) => x.id === id), cfg)
          .then((mod) => mod.attach(canvas, { ...cfg, lang: lang === "ua" ? "uk" : lang,
            font: global.getComputedStyle(win).fontFamily }))
          .then((api) => { if (plug.canvas === canvas) plug.api = api; else api.destroy(); })
          .catch((e) => { if (plug.canvas === canvas) { plug.error = `${optsText.plugFail}: ${e.message}`; render(); } })
          .finally(() => { plug.loading = null; });
      }
      if (!plug.raf) plug.raf = frame(plugTick);
      soundLook();
    }
    function plugTick() {
      plug.raf = 0;
      if (!plugShows() || !plugRuns() || plug.error) { soundLook(); return; }
      if (plug.api && spec.anL) {
        spec.anL.getFloatTimeDomainData(spec.waveL);
        spec.anR.getFloatTimeDomainData(spec.waveR);
        try {
          // the time of a frame it drew (it skips some: its own frames a second)
          const t0 = global.performance.now(), n = plug.api.stats ? plug.api.stats().frames : -1;
          plug.api.frame(t0 / 1000, spec.waveL, spec.waveR);
          const ms = global.performance.now() - t0;
          DBG.spend("plug.cpu", ms / 10);
          if (n >= 0) {
            const st = plug.api.stats();
            if (st.frames !== n) DBG.add("plug.ms", ms);
            DBG.add("plug.mem", st.memory / 1048576);
            if (st.ticks) { DBG.add("plug.fps", st.fps); DBG.add("plug.ticks", st.ticks); }
          }
        } catch (e) {
          plugDrop();
          plug.error = `${optsText.plugFail}: ${e.message}`;
          render();
          soundLook();
          return;
        }
      }
      plug.raf = frame(plugTick);
      soundLook();
    }
    // the plugin gone (another picked): its canvas and its context with it
    function plugDrop() {
      if (plug.api) try { plug.api.destroy(); } catch { /* gone anyway */ }
      if (plug.canvas) plug.canvas.remove();
      if (plug.host) plug.host.hidden = true;
      Object.assign(plug, { api: null, canvas: null, error: "" });
    }
    // M: show / hide the panel (none picked yet: the first there is)
    function plugToggle() {
      if (!plugIds.length || !spec.on) return;
      if (!plug.id) plug.id = plugIds[0];
      plug.shown = !plug.shown;
      writeCookie(o.pluginShownCookie, plug.shown ? "1" : "0");
      if (plug.shown) plugFlash();
      else plugAway();
      render();
      plugStart();
      specStart();                          // hidden again: the analyzer back
    }
    // the options: the next plugin, or none
    function plugPick(back) {
      const ids = ["", ...plugIds], i = Math.max(0, ids.indexOf(plug.id));
      plugSet(ids[(i + (back ? ids.length - 1 : 1)) % ids.length]);
    }
    function plugSet(id) {
      plugDrop();
      plug.id = id;
      writeCookie(o.pluginCookie, plug.id || "-");
      if (plug.id) plugFlash();
      render();
      plugStart();
      specStart();
    }
    // Analyzer tuning. Levels are average band power in dB with a tilt of +4.5 dB per
    // octave around 1 kHz (music loses energy towards the highs; without the tilt the
    // right half stays low), mapped from FLOOR..CEIL onto the segments. Measured on the
    // podcasts: after the tilt the median is about -55 dB, 95% below -42, peaks -31.
    const SPEC = {
      FLOOR: -80, CEIL: -36,      // dB after the tilt: empty .. full bar
      TILT: 4.5,                  // dB per octave
      RELEASE: 1.6,               // bars fall this many full heights per second (rise at once)
      HOLD: 0.8,                  // seconds a peak stays put
      PEAK_FALL: 0.5,             // then it falls this many full heights per second
      VU_RISE: 0.06, VU_FALL: 0.3,  // VU time constants, s (a quick rise, a slower fall)
      VU_PEAK_FALL: 12,           // dB per second, after HOLD
    };
    function specTick() {
      spec.raf = 0;
      if (overlay.hidden || !spec.an || !spec.shown || plugPanel()) { spec.last = 0; soundLook(); return; }
      // the page's clock, not the frame's time: a detached window (D) counts its own time
      // from when it opened, and the levels would rise instead of falling
      const now = global.performance.now();
      // its frame rate: a frame of the screen skipped till its time (4 ms early is on time:
      // on a 60 Hz screen 30 a second are every second frame, not every third). The most
      // of its cost is the browser's, per frame: styles, layout and painting of its lines.
      if (spec.fps && spec.last && now - spec.last < 1000 / spec.fps - 4) { spec.raf = frame(specTick); return; }
      // time-based ballistics: the same on 60 and 120 Hz screens
      const dt = spec.last ? Math.min(0.1, Math.max(0, (now - spec.last) / 1000)) : 0;
      spec.last = now;
      const id = spec.viz.id;
      spec.dt = dt;
      // the bands feed the spectrum, the bars and the starfield
      if (!["scope", "vu", "pattern", "channels", "piano", "registers"].includes(id)) {
        specBands(now, dt);
        const lv = spec.levels.map((l) => l / spec.rows), low = lv.slice(0, 4);
        spec.bass += (low.reduce((a, b) => a + b, 0) / low.length - spec.bass) * Math.min(1, dt * 12);
        spec.loud += (lv.reduce((a, b) => a + b, 0) / lv.length - spec.loud) * Math.min(1, dt * 6);
      }
      if (id === "scope") spec.an.getFloatTimeDomainData(spec.wave);
      if (id === "vu") {
        spec.anL.getFloatTimeDomainData(spec.waveL);
        spec.anR.getFloatTimeDomainData(spec.waveR);
      }
      if (id === "vu") specVu(now, dt);
      const html = spec.draw();
      // the rows found once after the window was drawn again (it makes new ones), and a
      // row the same as on the last frame not written: no HTML parsed, no layout for it
      if (!spec.els || !spec.els.length || !spec.els[0].isConnected) {
        spec.els = [...win.querySelectorAll(".tp-spec")];
        spec.wrote = [];
        spec.cover = !!win.querySelector(".tp-hascover");
      }
      if (spec.cover && spec.leadFit !== spec.lead) { spec.leadFit = spec.lead; coverFit(); }
      spec.els.forEach((el, r) => {
        const h = html[r] ?? "";
        if (spec.wrote[r] !== h) { el.innerHTML = h; spec.wrote[r] = h; }
      });
      const ms = global.performance.now() - now;
      DBG.add("spec.ms", ms);
      DBG.spend("spec.cpu", ms / 10);
      DBG.tick("spec.fps");
      spec.raf = frame(specTick);
      soundLook();
    }
    // the spectrum bands (and their peaks) from the analyser
    function specBands(now, dt) {
      spec.an.getFloatFrequencyData(spec.data);
      // bands spaced evenly on a log scale, 50 Hz .. 16 kHz
      const nyquist = spec.ctx.sampleRate / 2, n = spec.data.length, rows = spec.rows;
      for (let b = 0; b < spec.bands; b++) {
        const f0 = 50 * Math.pow(320, b / spec.bands), f1 = 50 * Math.pow(320, (b + 1) / spec.bands);
        const i0 = Math.floor((f0 / nyquist) * n), i1 = Math.max(i0 + 1, Math.ceil((f1 / nyquist) * n));
        let power = 0, count = 0;
        for (let i = i0; i < i1 && i < n; i++) { power += Math.pow(10, spec.data[i] / 10); count++; }
        let db = count && power > 0 ? 10 * Math.log10(power / count) : -Infinity;
        db += SPEC.TILT * Math.log2(Math.sqrt(f0 * f1) / 1000);
        const target = Math.min(1, Math.max(0, (db - SPEC.FLOOR) / (SPEC.CEIL - SPEC.FLOOR))) * rows;
        spec.levels[b] = Math.max(target, spec.levels[b] - rows * SPEC.RELEASE * dt);
        // peak hold: jumps up with the bar, stays HOLD seconds, then falls slowly
        if (spec.levels[b] >= spec.peaks[b]) { spec.peaks[b] = spec.levels[b]; spec.held[b] = now; }
        else if (now - spec.held[b] > SPEC.HOLD * 1000) {
          spec.peaks[b] = Math.max(spec.levels[b], spec.peaks[b] - rows * SPEC.PEAK_FALL * dt);
        }
      }
    }
    // VU levels: RMS of each channel in dBFS, smoothed; the peak held, then falling
    function specVu(now, dt) {
      [spec.waveL, spec.waveR].forEach((d, i) => {
        let sum = 0;
        for (let k = 0; k < d.length; k++) sum += d[k] * d[k];
        const db = sum > 0 ? 10 * Math.log10(sum / d.length) + 3 : -96;   // +3: a sine's RMS reads 0 at full scale
        const v = spec.vu[i], tc = db > v.rms ? SPEC.VU_RISE : SPEC.VU_FALL;
        v.rms += (db - v.rms) * (dt ? 1 - Math.exp(-dt / tc) : 1);
        if (v.rms >= v.peak) { v.peak = v.rms; v.held = now; }
        else if (now - v.held > SPEC.HOLD * 1000) v.peak = Math.max(v.rms, v.peak - SPEC.VU_PEAK_FALL * dt);
      });
    }


    // HE-AAC signalled implicitly (ADTS, or MP4 without the extension): the header says
    // AAC LC at the core's rate, the engine knows better once it plays (`tools`: 1 SBR,
    // 2 parametric stereo; the output's rate); the format line learned is put right
    const heAac = new Map();
    function heAacFix(url) {
      const [tools, rate] = heAac.get(url) || [];
      if (!tools) return false;
      let changed = false;
      for (const a of links) {
        // parametric stereo may come after SBR: a line put right once is put right again
        if (a.href !== url || !/^(AAC LC|HE-AAC) /.test(a.dataset.format || "")) continue;
        const f = a.dataset.format.replace(/^(AAC LC|HE-AAC( v2)?)/, tools & 2 ? "HE-AAC v2" : "HE-AAC").replace(/[\d.]+ kHz/, `${rate / 1000} kHz`);
        a.dataset.format = tools & 2 ? `${f.replace(/\s+(Mono|Stereo|\d+ channels)$/, "")}  Stereo` : f;
        changed = true;
      }
      return changed;
    }

    // What a file's own tags say, for the links that don't say it (data-*): the engine
    // hands over the first bytes it downloads; behind <audio>, they are asked for here.
    const TAGS = ["title", "artist", "podcast", "date", "format"];
    const missing = (a) => TAGS.some((k) => !a.dataset[k]);
    function learn(url, bytes, tags) {
      const same = links.filter((a) => a.href === url && missing(a));
      if (!same.length) return;
      const info = tags || tagsOf(bytes, pathOf(url));
      for (const a of same) for (const k of TAGS) if (info[k] && !a.dataset[k]) a.dataset[k] = info[k];
      heAacFix(url);
      if (cur >= 0 && same.includes(links[cur])) { render(); nowPlaying(); }
    }
    // a track: in the window, or in the bar while the player is folded there (its buttons,
    // the next track, a media key; a click on a track opens the window)
    function open(i, stay = miniOn()) {
      if (i < 0 || i >= links.length) return;
      wake();
      // casting, a file the device can't play: it plays here again (the device idle)
      if (cast && !castable(links[i].href)) {
        castOff(false);
        message({ title: optsText.cast, text: optsText.castSkip, lookCookie: o.lookCookie });
      }
      // without the engine: the tags from the file's first 64 KB (same origin only)
      if (!audio.tap && sameOrigin && missing(links[i])) {
        const url = links[i].href;
        getBytes(url, 0, 65535).then((r) => (r.ok ? r.arrayBuffer() : null))
          .then((b) => b && learn(url, new Uint8Array(b))).catch(() => {});
      }
      // quasar-sink plays its files, the browser the others: the engine for this one
      if (rest || (audio.tap && sinkWanted(links[i].href) !== !!audio.remote)) engineFresh(links[i].href);
      cur = i;
      closed = false;
      far = farA = null;
      ownStart = global.performance.now();
      mark();
      audio.src = links[cur].href;
      audio.play().catch(() => {});
      nowPlaying();
      if (stay) { miniDraw(); return; }
      miniHide();
      // the first track from a tap on a touch screen: full screen (the tap allows it)
      if (overlay.hidden && touch && autoFull && !pip) fullscreen(true);
      overlay.hidden = false;
      specStart();                          // a click or a key: Web Audio may start now
      plugStart();
      // Otherwise the clicked link keeps focus and, after the first key press, its
      // :focus-visible highlight looks like a second playing track.
      win.focus({ preventScroll: true });
      render();
      fitFont();
    }
    // The help: a title line, then each key and what it does, the description wrapped
    // under itself. Without an analyzer its keys are left out.
    function helpRows() {
      // Shift+H: the analyzer's mode, what it shows (the text follows a change of mode)
      if (helpShown === "debug") return debugRows();
      if (helpShown === "viz") return wrap(vizHelp[spec.viz.id] || "", W - 2).map((t) => row(seg(t, "tp-help")));
      // Ctrl+A: about the player, a paragraph a line or more
      if (helpShown === "about") {
        // the visualizer: not there — null; its version once its script is loaded
        const viz = plugIds.length ? (global.MilkViz && global.MilkViz.version) || "" : null;
        return about.lines(audio.engineVersion || "", BROWSER, viz).flatMap((p) => wrap(p, W - 2)).map((t) => row(seg(t, "tp-help")));
      }
      const kw = 12, tw = W - 2 - kw;
      const lines = [];                                       // the title is in the separator
      const map = KEYMAPS[keymap];
      for (const [label, id] of [...map.help, ...HELP_COMMON]) {
        if (!spec.on && /^(spectrum|viz|theme)$/.test(id)) continue;
        if (!canDetach && id === "detach") continue;
        if (!o.star && id === "star") continue;
        const k = label.replace("{space}", help.space).replace("{mouse}", help.mouse).replaceAll("{plugin}", map.plugin);
        wrap(help.text[id] || "", tw).forEach((t, i) => lines.push(row(V((i ? "" : k).padEnd(kw)), seg(t, "tp-help"))));
      }
      return lines;
    }
    // --- the debug panel (I): what each module of the player uses (its thread's CPU, its
    // time a frame or a block, its memory), now and at most (DBG), and the rest it counts;
    // looked at again twice a second while it is open. A module not there is not listed.
    let dbgT = DEBUG[lang] || DEBUG.en;
    let dbgTimer = 0, dbgUnder = null;
    // the context's dropouts (Chromium: AudioPlaybackStats) count from its start; the
    // reset keeps where they were (another engine has a context of its own)
    const dbgStats = () => (audio.ctx && audio.ctx.playbackStats) || null;
    function dbgReset() {
      DBG.reset();
      const ps = dbgStats();
      dbgUnder = ps ? { ctx: audio.ctx, events: ps.underrunEvents, secs: ps.underrunDuration } : null;
      if (ps && ps.resetLatency) ps.resetLatency();
    }
    function dbgWatch() {
      if (dbgTimer || helpShown !== "debug") return;
      dbgTimer = global.setInterval(() => {
        if (helpShown === "debug" && !overlay.hidden) render();
        else { global.clearInterval(dbgTimer); dbgTimer = 0; }
      }, 500);
    }
    function debugRows() {
      const T = dbgT;
      const num = (v, d) => (Number.isFinite(v) ? v.toLocaleString(lang, { minimumFractionDigits: d, maximumFractionDigits: d }) : "—");
      const n1 = (v) => num(v, Math.abs(v) < 10 ? 1 : 0);
      // a reading's now / most, with its unit ("—" for none of them)
      const pair = (k, unit = "") => {
        const a = DBG.now(k), b = DBG.max(k);
        return Number.isFinite(a) || Number.isFinite(b) ? `${n1(a)} / ${n1(b)}${unit}` : "—";
      };
      const ms = ` ${T.ms}`, mb = ` ${T.mb}`;
      const sinkOn = !!audio.remote, ctxOn = canEngine && !!audio.ctx;
      const lines = [];
      // the modules: a row each
      const C = [19, 13, 20];
      // each column cut a column short of its width: one space between them at least
      const cols = (a, b, c, d) => [a, b, c].map((x, i) => fit(x, C[i] - 1).padEnd(C[i])).concat(d);
      const mod = (name, cpu, time, mem, status) => lines.push(status !== undefined
        ? row(L(fit(name, C[0] - 1).padEnd(C[0])), V(fit(status, W - 2 - C[0])))
        : row(...cols(name, cpu, time, mem).map((x, i) => (i ? V(x) : L(x)))));
      lines.push(row(...cols(...T.head).map((x) => seg(x, "tp-help"))));
      mod(`textplayer ${VERSION}`, pair("ui.cpu", "%"), `${pair("render", ms)} ${T.window}`, global.performance.memory ? `${pair("heap", mb)} JS` : "");
      const ev = audio.engineVersion || "";
      if (!ctxOn) mod("audiocore", "", "", "", T.none);
      else if (!sinkOn || audio.sinkVisFrom === "local") {
        mod(`audiocore ${ev}`, pair("engine.load", "%"), `${pair("engine.worst", ms)} ${T.block}`, pair("engine.mem", mb));
        if (sinkOn) mod("", "", "", "", T.copy);
      } else mod(`audiocore ${ev}`, "", "", "", T.device);
      if (spec.on) {
        if (!spec.shown || plugPanel()) mod(T.analyzer, "", "", "", `${spec.viz.name}: ${T.hidden}`);
        else mod(T.analyzer, pair("spec.cpu", "%"), `${pair("spec.ms", ms)} ${T.frame}`, "");
      }
      if (plugIds.length) {
        const v = (global.MilkViz && global.MilkViz.version) || "";
        if (plug.api && plug.api.stats) mod(`milkviz ${v}`, pair("plug.cpu", "%"), `${pair("plug.ms", ms)} ${T.frame}`, pair("plug.mem", mb));
        else mod(`milkviz ${v}`, "", "", "", plugOn() ? T.loading : T.off);
      }
      if (sinkOn) mod(`quasar-sink ${audio.remote.version || ""}`, "—", `${pair("sink.report", ms)} ${T.report}`, "");
      lines.push(row(seg("")));
      // the rest: "label: value", the value wrapped under itself
      const line = (label, value) => {
        const k = `${label}: `, w = W - 2 - textCols(k);
        wrap(value, w).forEach((t, i) => lines.push(row(i ? seg(" ".repeat(textCols(k))) : L(k), V(t))));
      };
      const ps = ctxOn && !sinkOn ? dbgStats() : null;
      if (ctxOn) {
        const parts = [];
        if (ps) {
          const base = dbgUnder && dbgUnder.ctx === audio.ctx ? dbgUnder : { events: 0, secs: 0 };
          parts.push(`${T.dropouts} ${ps.underrunEvents - base.events} (${n1((ps.underrunDuration - base.secs) * 1000)}${ms})`,
            `${T.latency} ${n1(ps.averageLatency * 1000)} / ${n1(ps.maximumLatency * 1000)}${ms}`);
        } else if (!sinkOn) parts.push(`${T.latency} ${n1(((audio.ctx.baseLatency || 0) + (audio.ctx.outputLatency || 0)) * 1000)}${ms}`);
        if (!sinkOn || audio.sinkVisFrom === "local") parts.push(`${T.block} ${num(128 / audio.ctx.sampleRate * 1000, 1)}${ms}`);
        parts.push(`${T.waits} ${DBG.total("waits")}`);
        line(T.sound, parts.join(", "));
        line(T.reserve, `${n1(DBG.now("buf.sec"))} / ${n1(DBG.max("buf.sec"))} ${T.s}, ${pair("buf.mb", mb)}`);
        line(T.net, `${pair("net.speed", `${mb}${T.perS}`)}, ${T.req} ${pair("net.ms", ms)}, ${T.got} ${DBG.total("net.req")} ${T.reqs}, ${n1(DBG.total("net.bytes") / 1048576)}${mb}`);
      }
      const fps = [];
      if (spec.on && spec.shown && !plugPanel()) fps.push(`${T.analyzer} ${pair("spec.fps")}`);
      if (plug.api && plug.api.stats) fps.push(`milkviz ${pair("plug.fps")} (${T.drawn} ${n1(DBG.now("plug.ticks"))})`);
      if (fps.length) line(T.fps, fps.join(", "));
      if (sinkOn) {
        const parts = [`${T.sent} ${n1(DBG.total("sink.sent") / 1048576)}${mb}`];
        if (audio.sinkFetch) parts.push(`${T.itself} ${DBG.total("sink.fetch")} ${T.reqs}, ${n1(DBG.total("sink.bytes") / 1048576)}${mb}, ${pair("sink.speed", `${mb}${T.perS}`)}`);
        if (audio.sinkVisFrom === "device") parts.push(`${T.vis} ${pair("sink.vis", T.perS)}`);
        if (audio.sinkVisFrom === "local") parts.push(`${T.drift} ${pair("local.drift", ms)}, ${T.skips} ${DBG.total("local.skips")}`);
        line(T.dev, parts.join("; "));
      }
      if (longTasks) line(T.long, `${DBG.total("long")}${DBG.total("long") ? `, ${T.longest} ${n1(DBG.max("long"))}${ms}` : ""}`);
      const others = [["keynav", global.KeyNav], ["localfiles", global.LocalFiles]].filter(([, m]) => m && m.version).map(([n, m]) => `${n} ${m.version}`);
      if (others.length) line(T.also, others.join(", "));
      lines.push(row(seg(`R:${T.reset}`, "tp-help", 'data-key="KeyR"', kk("R") + esc(`:${T.reset}`)), seg(` (${T.over} ${time((Date.now() - DBG.since) / 1000)})`, "tp-help")));
      lines.push(row(seg("")));
      wrap(T.note, W - 2).forEach((t) => lines.push(row(seg(t, "tp-help"))));
      return lines;
    }
    // H: the help; Shift+H: what the analyzer's mode shows (one closes the other)
    function helpToggle(on = !helpShown) {
      helpShown = on;
      if (on) optsShown = false;
      render();
      plugStart();                          // closed: the plugin's panel back
    }
    // The options: each with its current value; ←→ (or Space) change the one picked with
    // ↑↓, Enter (or a click) lists the choices of a row that has them. Every change is kept in a cookie, like the A and T keys.
    let optsText = OPTIONS[lang] || OPTIONS.en;
    // a row of choices: ←→ and Space step through them, Enter or a click lists them all
    // (`list`: their names, the one now, how to pick one)
    const choice = (label, can, names, at, set) => ({ label, can,
      value: () => `‹ ${names()[Math.max(0, at())]} ›`,
      change: (back) => { const n = names().length; set((Math.max(0, at()) + (back ? n - 1 : 1)) % n); },
      list: () => ({ names: names(), at: Math.max(0, at()), pick: set }) });
    // an on/off row listed too: its two words, the one now
    const twoWay = (r, on, yes, no) => ({ ...r, list: () => ({ names: [yes, no], at: on() ? 0 : 1,
      pick: (i) => { if ((i === 0) !== !!on()) r.change(); } }) });
    const optsMain = () => [
      choice(optsText.look, () => true, () => LOOKS.map((x) => x.name), () => look, (i) => {
        look = i;
        writeCookie(o.lookCookie, LOOKS[look].id);
        applyLook();
      }),
      ...(touch && canFull ? [twoWay({ label: optsText.fullscreen, can: () => true,
        value: () => (autoFull ? `[■] ${optsText.on}` : `[ ] ${optsText.off}`),
        change: () => {
          autoFull = !autoFull;
          writeCookie(o.fullscreenCookie, autoFull ? "1" : "0");
        } }, () => autoFull, optsText.on, optsText.off)] : []),
      // the output and all that goes with it: a page of its own
      ...(canSink || (canEngine && (sinkBridge.there() || !touch)) || canCast ? [{ label: optsText.output, sub: "output", can: () => true,
        value: () => (cast ? optsText.casting : sinkName()),
        change: () => optsOpen("output") }] : []),
      choice(optsText.keymap, () => true, () => KEYMAP_IDS.map((id) => optsText.keymaps[id]), () => KEYMAP_IDS.indexOf(keymap), (i) => {
        keymap = KEYMAP_IDS[i];
        writeCookie(o.keysCookie, keymap);
        render();
      }),
      twoWay({ label: optsText.gapless, can: () => "gapless" in audio,
        value: () => (audio.gapless ? `[■] ${optsText.on}` : `[ ] ${optsText.off}`),
        change: () => {
          audio.gapless = !audio.gapless;
          writeCookie(o.gaplessCookie, audio.gapless ? "1" : "0");
        } }, () => audio.gapless, optsText.on, optsText.off),
      twoWay({ label: optsText.cover, can: () => spec.on && !!audio.tap,
        value: () => (coverOn() ? `[■] ${optsText.shown}` : `[ ] ${optsText.hidden}`),
        change: () => {
          const out = plugOutside(), on = !coverOn();
          cover[out ? "out" : "panel"] = on;
          writeCookie(out ? o.pluginCoverCookie : o.coverCookie, on ? "1" : "0");
          coverFetch();
        } }, () => coverOn(), optsText.shown, optsText.hidden),
      twoWay({ label: optsText.spectrum, can: () => spec.on,
        value: () => (spec.shown ? `[■] ${optsText.shown}` : `[ ] ${optsText.hidden}`),
        change: () => specToggle() }, () => spec.shown, optsText.shown, optsText.hidden),
      { label: optsText.mode, can: () => spec.on,
        value: () => `‹ ${spec.viz.name} ›`,
        change: (back) => specMode(back),
        list: () => {
          const vs = VISUALIZERS.filter((v) => fits(v, playing()));
          return { names: vs.map((v) => v.name), at: Math.max(0, vs.indexOf(spec.viz)), pick: (i) => specModeSet(VISUALIZERS.indexOf(vs[i])) };
        } },
      { label: optsText.theme, can: () => spec.on,
        value: () => `‹ ${THEMES[spec.theme].name} ›`,
        change: (back) => specTheme(back),
        list: () => ({ names: THEMES.map((x) => x.name), at: spec.theme, pick: specThemeSet }) },
      choice(optsText.fps, () => spec.on, () => FPS_STEPS.map((f) => (f ? `${f} ${optsText.fpsUnit}` : optsText.fpsScreen)),
        () => FPS_STEPS.indexOf(spec.fps), (i) => {
          spec.fps = FPS_STEPS[i];
          writeCookie(o.spectrumFpsCookie, String(spec.fps));
        }),
      ...(plugIds.length ? [{ label: optsText.plugin, can: () => spec.on,
        value: () => `‹ ${plugName()} ›`,
        change: (back) => plugPick(back),
        list: () => {
          const ids = ["", ...plugIds];
          return { names: ids.map((id) => plugName(id)), at: Math.max(0, ids.indexOf(plug.id)), pick: (i) => plugSet(ids[i]) };
        } },
      twoWay({ label: optsText.panel, can: () => spec.on && !!plug.id,
        value: () => (plug.shown ? `[■] ${optsText.shown}` : `[ ] ${optsText.hidden}`),
        change: () => plugToggle() }, () => plug.shown, optsText.shown, optsText.hidden),
      { label: optsText.view, can: () => spec.on && !!plug.id && !pip,
        value: () => `‹ ${optsText.views[PLUG_VIEWS.indexOf(plugView())]} ›`,
        change: (back) => plugViewNext(back),
        list: () => ({ names: PLUG_VIEWS.map((v, i) => optsText.views[i]), at: Math.max(0, PLUG_VIEWS.indexOf(plugView())),
          pick: (i) => plugViewPick(PLUG_VIEWS[i]) }) }] : []),
      choice(optsText.font, () => "midiFont" in audio && audio.fonts.length > 0, () => audio.fonts.map((f) => f.name || f.id),
        () => audio.midiFont, (i) => {
          audio.midiFont = i;
          writeCookie(o.soundfontCookie, audio.fonts[audio.midiFont].id);
        }),
      // the music of the ZX Spectrum (AY): a page of its own
      { label: optsText.zx, sub: "zx", can: () => "ayMachine" in audio,
        value: () => `${MACHINES[audio.ayMachine].name}, ${CHIPS[audio.ayChip].name}, ${STEREOS[audio.ayStereo].name}`,
        change: () => optsOpen("zx") },
    ];
    // the options' pages: the output (the device, quasar-sink's ways, cast) and the ZX
    // Spectrum's (AY); the first row of each goes back to the main page
    // the outputs in the Output page's list: the system's; each device as it plays by
    // itself, then each of its outputs; the browser's own outputs only when no device on
    // this computer lists them ("?": ask the browser to name them)
    const outIds = () => {
      const own = !sinkLocal();
      return ["", ...sinkDevices.flatMap((x) => [`qs:${x.id}`,
        ...((sinkOuts.get(x.id) || { list: [] }).list.map((y) => `qs:${x.id}/${encodeURIComponent(y.id)}`))]),
      ...(own ? sinks.map((x) => x.id) : []), ...(own && canSink && !sinks.length ? ["?"] : [])];
    };
    const outPick = (id) => {
      if (id === "?") sinkAsk(); else if (id !== sink || sinkDevice(id) || !sinkPicked) sinkSet(id);
    };
    const pcmName = (r) => (r === "" ? optsText.dsdModes[""] : r === "0" ? optsText.pcmMax : `${+(88.2 * r).toFixed(1)} kHz`);
    const sinkVisSet = (m) => {
      engineCfg.sinkVis = m;
      if ("sinkVis" in audio) audio.sinkVis = engineCfg.sinkVis;
      writeCookie(o.sinkVisCookie, engineCfg.sinkVis);
    };
    // the resampler's choices for the output (off only on a quasar-sink device), and set
    const resampleIds = () => (sinkDevice(sink) ? RESAMPLES : RESAMPLES.slice(0, -1));
    const resampleSet = (m) => {
      engineCfg.resample = m;
      writeCookie(o.resampleCookie, m);
      if ("resample" in audio) audio.resample = m;
    };
    // what the track playing goes out as: on a device, resampled (not bit for bit) or
    // not, by its `out`; in the browser, converted to the context's rate or not
    const resampleNow = () => {
      if (!audio.tap) return "";
      const k = (x) => String(+(x / 1000).toFixed(1)), out = audio.remote && audio.remote.out;
      const say = (t, from, to) => ` (${t.replace("{from}", k(from)).replace("{to}", k(to))})`;
      if (audio.remote) {
        if (!out || !out.rate || out.dsd || out.dop || /^DSD_U/.test(out.format)) return "";
        return out.from ? say(optsText.resampleRates, out.from, out.rate) : ` (${optsText.resampleNone})`;
      }
      const from = audio.sourceRate, to = audio.outputRate;
      return from && to && from !== to ? say(optsText.resampleRates, from, to) : "";
    };
    const optsBackRow = () => ({ label: `◄ ${optsText.title}`, can: () => true, value: () => "", change: () => optsBack() });
    const optsOutput = () => [
      optsBackRow(),
      // the output: the system's or a device the browser names; none named yet, Enter
      // asks the browser for them
      // and the devices of quasar-sink the extension knows ("?": ask the browser for its own)
      ...(canSink || (canEngine && sinkBridge.there()) ? [{ label: optsText.outDevice, can: () => !cast,
        value: () => (sinks.length || sinkDevices.length || !canSink ? `‹ ${sinkName()} ›` : `${sinkName()} (${optsText.list})`),
        change: (back) => {
          const ids = outIds(), i = Math.max(0, ids.indexOf(sink));
          outPick(ids[(i + (back ? ids.length - 1 : 1)) % ids.length]);
        },
        list: () => {
          const ids = outIds();
          return { names: ids.map((id) => (id === "?" ? optsText.listAsk : sinkName(id))), at: Math.max(0, ids.indexOf(sink)),
            pick: (i) => outPick(ids[i]) };
        } },
      // the resampler: its quality (a slow computer takes a cheaper one), and on a
      // quasar-sink output "off" — only the rates it takes, bit for bit; beside it what
      // goes on now ("48→44.1 kHz" — resampled, so not bit for bit — or "bit-perfect")
      ...(canEngine ? [{ ...choice(optsText.resample, () => !cast, () => resampleIds().map((m) => optsText.resampleList[m]),
        () => resampleIds().indexOf(engineCfg.resample), (i) => resampleSet(resampleIds()[i])),
        value: () => `‹ ${optsText.resamples[engineCfg.resample]} ›${resampleNow()}` }] : []),
      // quasar-sink on this computer without the extension: connect it (Chrome asks once
      // whether the site may reach apps here), or forget it; with the extension it is there
      ...(canEngine && !touch && !sinkBridge.extension() ? [{ label: optsText.sinkHere, can: () => !cast,
        value: () => `‹ ${sinkPairing ? optsText.sinkConnecting : sinkBridge.paired() ? optsText.sinkConnected : optsText.sinkConnect} ›`,
        change: () => sinkHereToggle() }] : []),
      // quasar-sink picked: who downloads the files (the device itself, by their links, or
      // the page, sending it their bytes) and whether its sound comes back for the analyzer
      choice(optsText.sinkFetch, () => sinkDevice(sink), () => [optsText.sinkItself, optsText.sinkBrowser],
        () => (engineCfg.sinkFetch ? 0 : 1), (i) => {
          engineCfg.sinkFetch = i === 0;
          if ("sinkFetch" in audio) audio.sinkFetch = engineCfg.sinkFetch;
          writeCookie(o.sinkFetchCookie, engineCfg.sinkFetch ? "1" : "0");
        }),
      // how DSD goes out there: the modes the output can do (asked with its outputs); "auto"
      // says what the DSD playing there went out as
      { label: optsText.sinkDsd, can: () => sinkDevice(sink),
        value: () => {
          const m = dsdParts(sinkDsdOf(sink)).mode, now = dsdNow() || dsdGuess(sink);
          return `‹ ${optsText.dsdModes[m] || m} ›` + (m === "" && now ? ` (${now.mode === "pcm" ? "PCM" : optsText.dsdModes[now.mode]})` : "");
        },
        change: (back) => {
          const ids = ["", ...sinkModes(sink)], i = Math.max(0, ids.indexOf(dsdParts(sinkDsdOf(sink)).mode));
          sinkDsdSet(sink, ids[(i + (back ? ids.length - 1 : 1)) % ids.length]);
        },
        list: () => {
          const ids = ["", ...sinkModes(sink)];
          return { names: ids.map((m) => optsText.dsdModes[m] || m), at: Math.max(0, ids.indexOf(dsdParts(sinkDsdOf(sink)).mode)),
            pick: (i) => sinkDsdSet(sink, ids[i]) };
        } },
      // the rate DSD is made PCM at, where the output takes it neither way (or "off")
      { label: optsText.sinkPcm, can: () => sinkDevice(sink),
        value: () => {
          const r = dsdParts(sinkDsdOf(sink)).rate, now = dsdNow();
          return `‹ ${pcmName(r)} ›`
            + (r !== "" && r !== "0" ? "" : ` (${now && now.mode === "pcm" ? `${now.k} kHz` : optsText.sinkUnused})`);
        },
        change: (back) => {
          const ids = ["", ...sinkPcms(sink)], i = Math.max(0, ids.indexOf(dsdParts(sinkDsdOf(sink)).rate));
          sinkDsdSet(sink, undefined, ids[(i + (back ? ids.length - 1 : 1)) % ids.length]);
        },
        list: () => {
          const ids = ["", ...sinkPcms(sink)];
          return { names: ids.map(pcmName), at: Math.max(0, ids.indexOf(dsdParts(sinkDsdOf(sink)).rate)),
            pick: (i) => sinkDsdSet(sink, undefined, ids[i]) };
        } },
      // the filter making it PCM there, three choices each on its own: the top of the band
      // (sharp, a soft roll-off), the phase (linear; minimum: no ringing before a sound),
      // the band (normal; wide: to 80 kHz at 176.4 kHz and up)
      ...[[optsText.sinkFilter, optsText.dsdFilters], [optsText.sinkPhase, optsText.dsdPhases],
        [optsText.sinkBand, optsText.dsdBands]].map(([label, names], c) => ({ label, can: () => sinkDevice(sink),
        value: () => {
          const w = filterWord(dsdParts(sinkDsdOf(sink)).filter, c), now = dsdNow();
          return `‹ ${names[w]} ›` + (w !== "" ? ""
            : ` (${now && now.mode === "pcm" ? names[filterWord(now.filter, c) || FILTER_CHOICES[c][0]] : optsText.sinkUnused})`);
        },
        change: (back) => {
          const ids = Object.keys(names), f = dsdParts(sinkDsdOf(sink)).filter;
          const i = Math.max(0, ids.indexOf(filterWord(f, c)));
          sinkDsdSet(sink, undefined, undefined, filterWith(f, c, ids[(i + (back ? ids.length - 1 : 1)) % ids.length]));
        },
        list: () => {
          const ids = Object.keys(names), f = dsdParts(sinkDsdOf(sink)).filter;
          return { names: ids.map((w) => names[w]), at: Math.max(0, ids.indexOf(filterWord(f, c))),
            pick: (i) => sinkDsdSet(sink, undefined, undefined, filterWith(dsdParts(sinkDsdOf(sink)).filter, c, ids[i])) };
        } })),
      { label: optsText.sinkVis, can: () => sinkDevice(sink),
        value: () => {
          const m = engineCfg.sinkVis || "", from = audio.sinkVisFrom;
          const what = { "": optsText.sinkVisAuto, device: optsText.sinkVisDevice, local: optsText.sinkVisLocal }[m];
          // auto: what it is now; the browser's chosen with the device downloading: nothing
          return `‹ ${what} ›` + (m === "" && from ? ` (${from === "device" ? optsText.sinkVisDevice : optsText.sinkVisLocal})`
            : m === "local" && from === "" ? ` ${optsText.sinkVisNone}` : "");
        },
        change: (back) => {
          const ids = ["", "device", "local"], i = Math.max(0, ids.indexOf(engineCfg.sinkVis || ""));
          sinkVisSet(ids[(i + (back ? 2 : 1)) % 3]);
        },
        list: () => {
          const ids = ["", "device", "local"];
          return { names: [optsText.sinkVisAuto, optsText.sinkVisDevice, optsText.sinkVisLocal],
            at: Math.max(0, ids.indexOf(engineCfg.sinkVis || "")), pick: (i) => sinkVisSet(ids[i]) };
        } }] : []),
      // cast: the browser's device picker for the track playing (a file a device plays)
      ...(canCast ? [{ label: optsText.cast, can: () => !!cast || (cur >= 0 && castable(links[cur].href)),
        value: () => (cast ? `[■] ${optsText.casting}` : castNote || optsText.castPick),
        change: () => castStart() }] : []),
      // a live station: how it comes in (radiod's level, SNR, errors), nothing to change
      ...(liveNow() ? [{ label: optsText.signal, can: () => !!sigNow(), value: () => (sigNow() ? sigWords(sigNow()) : "…"),
        change: () => {} }] : []),
    ];
    const optsZx = () => [
      optsBackRow(),
      choice(optsText.machine, () => "ayMachine" in audio, () => MACHINES.map((x) => x.name), () => audio.ayMachine, (i) => {
        audio.ayMachine = i;
        writeCookie(o.ayMachineCookie, MACHINES[audio.ayMachine].id);
      }),
      choice(optsText.chip, () => "ayChip" in audio, () => CHIPS.map((x) => x.name), () => audio.ayChip, (i) => {
        audio.ayChip = i;
        writeCookie(o.ayChipCookie, CHIPS[audio.ayChip].id);
      }),
      choice(optsText.stereo, () => "ayStereo" in audio, () => STEREOS.map((x) => x.name), () => audio.ayStereo, (i) => {
        audio.ayStereo = i;
        writeCookie(o.ayStereoCookie, STEREOS[audio.ayStereo].id);
      }),
    ];
    const optsList = () => (optsPage === "output" ? optsOutput() : optsPage === "zx" ? optsZx() : optsMain());
    const optsPageTitle = () => {
      const x = optsMain().find((y) => y.sub === optsPage);
      return x ? `${optsText.title} › ${x.label}` : optsText.title;
    };
    function optsOpen(page) {
      optsMainAt = optsAt;
      optsPage = page;
      optsAt = 1;                         // the first option, past the way back
      if (page === "output") { sinkOutsAsk(); sinkOutsKeep(); }   // the devices' outputs as they are now
    }
    // While the Output page is seen, the devices asked again now and then: a device's name
    // changed there (its page, its settings) comes here by itself (the owner's wish,
    // 21.12.2026); nothing asked once the page is left, the window closed or the tab hidden.
    const SINK_OUTS_EVERY = 15000;
    let sinkOutsTimer = 0;
    const sinkOutsSeen = () => optsShown && optsPage === "output" && !overlay.hidden && doc.visibilityState === "visible";
    function sinkOutsKeep() {
      global.clearTimeout(sinkOutsTimer);
      sinkOutsTimer = global.setTimeout(() => {
        sinkOutsTimer = 0;
        if (!sinkOutsSeen()) return;
        sinkOutsAsk();
        sinkOutsKeep();
      }, SINK_OUTS_EVERY);
    }
    // the tab seen again on the Output page: asked at once, and on
    doc.addEventListener("visibilitychange", () => { if (!sinkOutsTimer && sinkOutsSeen()) { sinkOutsAsk(); sinkOutsKeep(); } });
    function optsBack() {
      optsPage = "";
      optsAt = optsMainAt;
    }
    function optsRows() {
      const list = optsList(), lw = Math.min(40, Math.max(...list.map((x) => textCols(x.label))));
      const lines = [], vw = W - 2 - 2 - lw - 3;
      if (optsAt >= list.length) optsAt = 0;
      list.forEach((x, i) => {
        // the picked row: a marker and the label highlighted; the value three columns on
        const mark = i === optsAt ? "► " : "  ";
        // a click on the row picks it and changes its value
        const at = `data-opt="${i}"`;
        lines.push(row(seg(mark, "tp-va", at), seg(fit(x.label, lw), i === optsAt ? "tp-ttl" : "tp-lb", at),
          seg(" ".repeat(lw - Math.min(lw, textCols(x.label)) + 3), "", at), seg(!x.can() ? fit(optsText.na, vw) : x.sub ? `${fit(x.value(), vw - 2)} ►` : fit(x.value(), vw), "tp-va", at)));
      });
      lines.push(row(seg("")), row(seg(optsPage ? optsText.keysSub : optsText.keys, "tp-help")));   // the keys, a line apart
      return lines;
    }
    function optsToggle(on = !optsShown) {
      optsShown = on;
      dropClose();
      if (optsPage) optsBack();           // opened again: on the main page
      if (on) helpShown = false;
      render();
      plugStart();
    }
    // The list of a row's choices (Enter or a click on the row): a frame under the row
    // (above it where there is no room), over the window; ↑↓ Home End PgUp PgDn, the
    // wheel and the mouse move, Enter / Space / a click pick, Esc, Backspace, ←→ or a
    // click elsewhere close it. Drawn again only when its text changes, placed again only
    // when it or the window does.
    let drop = null, dropEl = null, dropHtml = "";
    const DROP_ROWS = 12;
    const dropRow = () => {
      const x = drop && optsShown && !overlay.hidden && optsList()[drop.row];
      return x && x.list && x.can() ? x : null;
    };
    function dropOpen(i) {
      const x = optsList()[i];
      if (!x || !x.list || !x.can()) return;
      drop = { row: i, at: x.list().at, top: 0, rows: DROP_ROWS, shell: null };
      if (!dropEl) {
        dropEl = doc.createElement("pre");
        dropEl.className = "tp-win tp-drop";
        dropEl.setAttribute("role", "listbox");
        dropEl.addEventListener("pointermove", (e) => {
          const it = drop && e.target.closest("[data-drop]");
          if (it && Number(it.dataset.drop) !== drop.at) { drop.at = Number(it.dataset.drop); dropDraw(); }
        });
        dropEl.addEventListener("wheel", (e) => {
          e.preventDefault();
          if (drop && e.deltaY) { drop.at += Math.sign(e.deltaY); dropDraw(); }
        }, { passive: false });
      }
      overlay.append(dropEl);
      dropHtml = "";
    }
    function dropClose() {
      drop = null;
      if (dropEl) dropEl.remove();
    }
    function dropPick(i) {
      const x = dropRow();
      dropClose();
      if (x) x.list().pick(i);
      render();
    }
    function dropDraw() {
      const x = dropRow();
      if (!x) { dropClose(); return; }
      const l = x.list(), n = l.names.length;
      if (!n) { dropClose(); return; }
      const vis = Math.min(n, drop.rows);
      drop.at = Math.min(Math.max(0, drop.at), n - 1);
      if (drop.at < drop.top) drop.top = drop.at;
      else if (drop.at >= drop.top + vis) drop.top = drop.at - vis + 1;
      drop.top = Math.min(Math.max(0, drop.top), n - vis);
      // the names a column apart from the frame, after the mark of the one now
      const tw = Math.min(W - 8, Math.max(...l.names.map((y) => textCols(y))));
      const edge = (a, b, more, mark) => {
        const half = (tw + 4 - 1) >> 1;
        return `<span class="tp-fr">${a}${tri(more ? `${"─".repeat(half)}${mark}${"─".repeat(tw + 4 - 1 - half)}` : "─".repeat(tw + 4))}${b}</span>`;
      };
      const lines = [edge("┌", "┐", drop.top > 0, "▲")];
      for (let i = drop.top; i < drop.top + vis; i++) {
        const t = fit(l.names[i], tw);
        lines.push(`<span class="tp-fr">│</span><span class="tp-dropi${i === drop.at ? " tp-at" : ""}" data-drop="${i}" role="option" aria-selected="${i === l.at}"> ${
          i === l.at ? "•" : " "} ${tri(esc(t))}${" ".repeat(Math.max(0, tw - textCols(t)))} </span><span class="tp-fr">│</span>`);
      }
      lines.push(edge("└", "┘", drop.top + vis < n, "▼"));
      const html = lines.join("\n");
      if (html !== dropHtml) { dropHtml = html; dropEl.innerHTML = html; drop.shell = null; }
      if (drop.shell !== shell) { drop.shell = shell; dropPlace(n); }
    }
    // under the row's value, its names over the value's text; above where there is no
    // room; fewer rows (scrolled) where neither fits
    function dropPlace(n) {
      const segs = win.querySelectorAll(`[data-opt="${drop.row}"]`), v = segs[segs.length - 1];
      if (!v) return;
      dropEl.style.fontSize = global.getComputedStyle(win).fontSize;
      const box = overlay.getBoundingClientRect(), r = v.getBoundingClientRect(), d = dropEl.getBoundingClientRect();
      const lh = d.height / (Math.min(n, drop.rows) + 2), ch = d.width / (textCols(dropEl.textContent.split("\n")[0]) || 1);
      const room = Math.max(3, Math.floor(box.height / lh) - 2);
      if (room < Math.min(n, drop.rows)) { drop.rows = room; dropDraw(); return; }
      let top = r.bottom - box.top;
      if (top + d.height > box.height) top = r.top - box.top - d.height;
      if (top < 0) top = Math.max(0, box.height - d.height);
      const left = Math.min(Math.max(0, r.left - box.left - 2 * ch), Math.max(0, box.width - d.width));
      dropEl.style.left = `${Math.round(left)}px`;
      dropEl.style.top = `${Math.round(top)}px`;
    }
    // a key while the list is open: all keys are its
    function dropKey(code) {
      const x = dropRow();
      if (!x) { dropClose(); return false; }
      const n = x.list().names.length, page = Math.max(1, Math.min(n, drop.rows) - 1);
      const to = { ArrowUp: drop.at - 1, ArrowDown: drop.at + 1, Home: 0, End: n - 1, PageUp: drop.at - page, PageDown: drop.at + page }[code];
      if (to !== undefined) { drop.at = Math.min(Math.max(0, to), n - 1); dropDraw(); }
      else if (code === "Enter" || code === "NumpadEnter" || code === "Space") dropPick(drop.at);
      else if (["Escape", "Backspace", "ArrowLeft", "ArrowRight", "Tab"].includes(code)) { dropClose(); render(); }
      return true;
    }
    // a key while the options are open: true if it was theirs
    function optsKey(code, shift) {
      const list = optsList(), x = list[optsAt];
      if (code === "ArrowUp" || code === "ArrowDown") {
        optsAt = (optsAt + (code === "ArrowUp" ? list.length - 1 : 1)) % list.length;
      } else if ((code === "Enter" || code === "NumpadEnter") && x.list && x.can()) {
        dropOpen(optsAt);
      } else if (["ArrowLeft", "ArrowRight", "Space", "Enter", "NumpadEnter"].includes(code)) {
        if (x.can()) x.change(code === "ArrowLeft" || shift);
      } else {
        return false;
      }
      render();
      return true;
    }
    // The audio contexts (the engine's, the analyser's) asleep while the player is closed:
    // a paused one still runs its audio thread (the worklet, the device's callbacks) on
    // the page for nothing; awake again when something plays (a click, a media key)
    const contexts = () => [...new Set([audio.ctx, spec.ctx])].filter((c) => c && c.state !== "closed");
    const sleep = () => contexts().forEach((c) => { if (c.state === "running") c.suspend().catch(() => {}); });
    const wake = () => contexts().forEach((c) => { if (c.state === "suspended") c.resume().catch(() => {}); });
    // the window away (closed or folded): its panels shut, out of full screen and back
    // from its own window (D), the plugin's frames stopped
    function away() {
      snake.stop();
      helpShown = false;
      optsShown = false;
      dropClose();
      fullscreen(false);
      overlay.hidden = true;
      plugAway();
      if (pip) pip.close();                 // the player comes back into the page, hidden
    }
    function close() {
      // another player's: stopped there, as this one's own would be
      if (farA) { away(); miniHide(); farSay("stop"); return; }
      const had = cur >= 0 && !closed ? links[cur] : null;
      hearDone();
      away();
      audio.pause();
      sinkRest();
      sleep();
      closed = true;
      ownStart = 0;
      miniHide();
      mark();
      farShow();
      if (cur >= 0) links[cur].focus();
      if (had && o.closed) o.closed(had);
    }
    // Esc, Backspace, a click beside the window: folded into the bar while there is a track
    // (the music goes on, the page can be used), else closed
    function fold() {
      if (!o.mini || !lead()) { close(); return; }
      away();
      miniShow();
      plugBehind();
      sigKeep();
      if (cur >= 0 && !farA && links[cur].isConnected) links[cur].focus({ preventScroll: true });
    }
    // [▲] in the bar: the window again, as it was
    // with the bar: the plugin as the page's background goes on behind the page (full screen
    // left: the view before it, maybe that)
    function plugBehind() {
      if (plugOn() && plugView() === "back") { plugFit(false); plugStart(); }
    }
    function unfold() {
      if (!lead()) return;
      miniHide();
      overlay.hidden = false;
      specStart();
      plugStart();
      win.focus({ preventScroll: true });
      render();
      fitFont();
      sigKeep();
    }

    // --- the bar (the folded player) ----------------------------------------------------
    // ╔═ title — artist ═══════════[☆][▲][×]═╗
    // ║ ◄◄  ▌▌  ►► │ 00:25 ███░░░░░ 59:59 │ ♪ ██████░░ ║
    // ╚══════════════════════════════════════╝
    // As many columns as fit its width (the page's column of text); narrow (a phone) the
    // buttons get a line of their own under the progress. Built once for its width; while
    // it plays only the parts that change are written (a time a second, the bar's cells),
    // nothing when nothing did: the buttons stay the same elements (focus, a click).
    let miniT = MINI[lang] || MINI.en;
    bar0.setAttribute("role", "region");
    bar0.setAttribute("aria-label", miniT.bar);
    doc.body.append(bar0);
    let mini = null;                      // { cols, narrow, star (its button is there), parts: { name: element }, last: { name: text } }
    const miniOn = () => !bar0.hidden;
    // the columns of its width in its font: a probe of 40 glyphs, measured once a layout
    function miniCols() {
      const probe = doc.createElement("span");
      probe.textContent = "═".repeat(40);
      const pre = bar0.querySelector(".tp-win") || bar0.appendChild(doc.createElement("pre"));
      pre.className = "tp-win";
      pre.append(probe);
      const ch = probe.getBoundingClientRect().width / 40;
      probe.remove();
      return ch > 0 ? Math.max(30, Math.floor(bar0.clientWidth / ch)) : 60;
    }
    function miniBuild() {
      const N = miniCols(), narrow = N < 60, star = starNow() !== null;
      // [▲] [×]: as the window's [▼] [×] (cells, the glyph centred in its brackets)
      const tbtn = (act, label, glyph, kind) => `<button type="button" class="tp-fr tp-pipbtn" data-mini="${act}" aria-label="${esc(label)}">`
        + `${inkCells(kind, glyph)}</button>`;
      const part = (name, cls = "", attrs = "") => `<span data-m="${name}"${cls ? ` class="${cls}"` : ""}${attrs ? ` ${attrs}` : ""}></span>`;
      const fr = (t) => `<span class="tp-fr">${t}</span>`;
      const top = fr("╔═") + part("ttl", "tp-ttl") + part("fill", "tp-fr")
        + (star ? tbtn("star", o.star.label(starNow()), "☆", "star") : "") + tbtn("open", miniT.open, "▲", "fold") + tbtn("close", miniT.close, "×", "close") + fr("═╗");
      // the transport: shapes in boxes two cells wide (in equal cells on a narrow bar)
      const icon = (act, kind, label) => `<button type="button" class="tp-ctl" data-mini="${act}" aria-label="${esc(label)}"><span class="tp-ico tp-ico-${kind}"></span></button>`;
      const ctl = (w) => [icon("prev", "prev", miniT.prev), icon("pp", "pause", miniT.pause), icon("next", "next", miniT.next)]
        .map((b) => (w ? `<span class="tp-cell" style="display:inline-block;width:${w}ch;text-align:center">${b}</span>` : b));
      const prog = part("ct", "tp-va") + " " + part("seek", "tp-lb tp-slider", `data-act="seek" role="slider" aria-label="${esc(miniT.seek)}"`) + " " + part("dt", "tp-va") + part("sig");
      const vol = `<span class="tp-lb">♪ </span>` + part("vol", "tp-va tp-slider", `data-act="vol" role="slider" aria-label="${esc(miniT.vol)}"`);
      const rows = narrow
        ? [top, fr("║ ") + prog + fr(" ║"),
          // three buttons in equal cells, the volume (6) after them
          fr("║ ") + ctl(Math.floor((N - 4 - 7) / 3)).join("") + part("pad") + " " + vol + fr(" ║")]
        : [top, fr("║ ") + ctl(0).join("  ") + fr(" │ ") + prog + fr(" │ ") + vol + fr(" ║")];
      rows.push(fr(`╚${"═".repeat(N - 2)}╝`));
      const pre = bar0.querySelector(".tp-win");
      pre.innerHTML = rows.join("\n");
      inkFit(pre);
      const parts = {};
      for (const el of pre.querySelectorAll("[data-m], [data-mini]")) parts[el.dataset.m || el.dataset.mini] = el;
      mini = { cols: N, narrow, star, parts, last: {} };
      miniDraw();
      miniHeight();
    }
    // the page's room under its end: the bar's height (a CSS variable on <html>)
    function miniHeight() {
      doc.documentElement.style.setProperty("--tp-mini-h", `${bar0.offsetHeight}px`);
    }
    const miniSet = (name, text) => {
      if (mini.last[name] === text) return;
      mini.last[name] = text;
      if (text.includes("█")) mini.parts[name].innerHTML = fullHtml(esc(text));
      else mini.parts[name].textContent = text;
    };
    function miniDraw() {
      if (!mini || !lead()) return;
      const st = starNow();
      // the next track may have none (another page's list), or the visitor signed in
      if ((st !== null) !== mini.star) { miniBuild(); return; }
      const N = mini.cols, a = lead().dataset, btns = mini.star ? 9 : 6;
      if (mini.star && mini.last.star !== st) {
        mini.last.star = st;
        const b = mini.parts.star;
        b.classList.toggle("tp-starred", st);
        b.setAttribute("aria-label", o.star.label(st));
        b.querySelector('[data-ink="star"]').textContent = st ? "★" : "☆";
        inkFit(b);
      }
      const air = airNow();
      const name = [a.title || lead().textContent.trim(), air ? air.text : a.artist].filter(Boolean).join(" — ");
      const room = N - 2 - 2 - btns - 2 - 1;   // ╔═ " title " … [☆][▲][×] ═╗, one ═ at least
      const ttl = ` ${fit(name, room)} `;
      miniSet("ttl", ttl);
      miniSet("fill", "═".repeat(Math.max(1, N - 4 - textCols(ttl) - btns)));
      const ct = time(atNow()), dt = liveNow() ? " LIVE" : time(lenNow());
      // a live station: its signal after LIVE, the bars alone
      const sg = liveNow() && sigNow(), sigv = sg ? sigView(sg) : null;
      const sigW = sigv ? 1 + sigv.cols : 0;
      const volW = mini.narrow ? 4 : 8;
      // the progress bar: the rest of its line
      const pw = (mini.narrow ? N - 4 - ct.length - dt.length - 2
        : N - 4 - 10 - 3 - ct.length - dt.length - 2 - 3 - 2 - volW) - sigW;
      miniSet("ct", ct);
      miniSet("dt", dt);
      const sigHtml = sigv ? ` ${sigv.html}` : "";
      if (mini.last.sig !== sigHtml) {
        mini.last.sig = sigHtml;
        mini.parts.sig.innerHTML = sigHtml;
        inkFit(mini.parts.sig);
      }
      miniSet("seek", bar(atNow() / lenNow(), Math.max(4, pw)));
      miniSet("vol", bar(volNow(), volW));
      if (mini.narrow) miniSet("pad", " ".repeat(Math.max(0, N - 4 - 3 * Math.floor((N - 4 - 7) / 3) - 7)));
      const playing = !pausedNow();
      if (mini.last.pp !== playing) {
        mini.last.pp = playing;
        mini.parts.pp.firstChild.className = `tp-ico tp-ico-${playing ? "pause" : "play"}`;
        mini.parts.pp.setAttribute("aria-label", playing ? miniT.pause : miniT.play);
      }
    }
    function miniShow() {
      const was = miniOn();
      bar0.hidden = false;
      doc.documentElement.setAttribute("data-tp-mini", "");
      if (!was || !mini || miniCols() !== mini.cols) miniBuild(); else miniDraw();
    }
    function miniHide() {
      bar0.hidden = true;
      doc.documentElement.removeAttribute("data-tp-mini");
    }
    bar0.addEventListener("click", (e) => {
      const b = e.target.closest("[data-mini]");
      if (!b) return;
      ({
        prev: () => step(-1), next: () => step(1),
        pp: () => { wake(); toggle(); }, open: unfold, close, star: starTap,
      })[b.dataset.mini]?.();
    });
    // the sliders, as the window's (see applyDrag)
    bar0.addEventListener("pointerdown", (e) => {
      const t = e.button === 0 && e.target.closest("[data-act]");
      if (!t) return;
      e.preventDefault();
      const r = t.getBoundingClientRect();
      drag = { act: t.dataset.act, left: r.left, width: r.width };
      bar0.setPointerCapture(e.pointerId);
      applyDrag(e.clientX);
    });
    bar0.addEventListener("pointermove", (e) => { if (drag) applyDrag(e.clientX); });
    bar0.addEventListener("pointerup", () => { drag = null; });
    bar0.addEventListener("pointercancel", () => { drag = null; });
    // another width (a resize, the fonts loaded): built again for it
    let miniTimer = 0;
    const miniResize = () => {
      if (!miniOn() || miniTimer) return;
      miniTimer = global.setTimeout(() => {
        miniTimer = 0;
        if (miniOn() && miniCols() !== mini.cols) miniBuild(); else if (miniOn()) miniHeight();
      }, 100);
    };
    global.addEventListener("resize", miniResize);
    if (doc.fonts && doc.fonts.addEventListener) doc.fonts.addEventListener("loadingdone", miniResize);

    // --- what another player plays on a quasar-sink --------------------------------------
    // The devices the page knows are looked at while the page is seen (their `watch`: nothing
    // is taken over). What a guest, or another tab, plays there stands in the player as if it
    // were played here — the same bar, the same window, the orders go to the device — unless
    // this page plays, or has started its own later. `far`: the one shown; `farA`: its track as
    // a link of the list would be. The place goes by the clock between the device's words.
    const fars = new Map();              // a device's id → { link, s (its state), since, start, tries, timer }
    let farAll = [];                     // the devices' ids
    let farTick = 0;
    const farOwn = () => cur >= 0 && !closed;
    function farPick() {
      if (!o.mini || (farOwn() && !audio.paused)) return null;
      const all = [...fars].filter(([, f]) => f.s && (!farOwn() || f.start > ownStart))
        .sort(([, a], [, b]) => (a.s.state === "paused") - (b.s.state === "paused") || b.start - a.start);
      return all[0] || null;
    }
    function farLook(id, f) {
      const go = () => {
        f.link = sinkBridge.look(id, (m, no) => {
          if (fars.get(id) !== f || !f.link) return;
          if (m) {
            const num = (x) => (Number.isFinite(x) && x > 0 ? x : 0), str = (x) => (typeof x === "string" ? x : "");
            const was = f.s;
            f.tries = 0;
            f.since = global.performance.now();
            f.s = ["playing", "paused", "waiting"].includes(m.state) && !m.mine ? { state: m.state, track: m.track, at: num(m.at), length: num(m.length),
              ahead: num(m.ahead), live: !!m.live, seek: !!m.seek && num(m.length) > 0, count: num(m.count), out: m.out || null, sound: m.sound || {},
              tags: { title: str(m.title) || miniT.other, artist: str(m.artist), podcast: str(m.album), date: str(m.date), format: str(m.format) || str((m.sound || {}).kind).toUpperCase(),
                file: str(m.file), track: str(m.item), index: num(m.index) } } : null;
            if (f.s && f.s.state !== "paused" && (!was || was.state === "paused")) f.start = f.since;
          } else {
            f.s = null;
            // an older quasar-sink, or the key no longer taken: not asked again
            if (!no) f.timer = global.setTimeout(go, Math.min(60000, 5000 * 2 ** f.tries++));
          }
          farShow();
        });
      };
      go();
    }
    function farSync() {
      const seen = doc.visibilityState === "visible";
      for (const [id, f] of fars) {
        const gone = !farAll.includes(id);
        // not seen: nothing is held; what it showed stays till the page is back
        if ((gone || !seen) && f.link) { const l = f.link; f.link = null; l.close(); }
        if (gone || !seen) global.clearTimeout(f.timer);
        if (gone) fars.delete(id);
      }
      if (seen) for (const id of farAll) {
        if (!fars.has(id)) fars.set(id, { link: null, s: null, since: 0, start: 0, tries: 0, timer: 0 });
        const f = fars.get(id);
        if (!f.link) farLook(id, f);
      }
      farShow();
    }
    const farDraw = () => { if (!overlay.hidden) render(); else if (miniOn()) miniDraw(); };
    function farShow() {
      const had = farA, [id, f] = farPick() || [];
      global.clearTimeout(farTick);
      far = f || null;
      if (!f) {
        if (!had) return;
        farA = null;
        // the page's own again, if it has one
        if (farOwn()) { if (overlay.hidden) miniShow(); else render(); } else { away(); miniHide(); }
        return;
      }
      const href = `quasar-sink:#${id}/${f.s.track}`;
      if (!had || had.href !== href) farA = Object.assign(doc.createElement("a"), { href });
      far.id = id;
      for (const [k, v] of Object.entries(f.s.tags)) farA.dataset[k] = v;
      if (!had || had.href !== href) coverFetch();
      if (overlay.hidden && !miniOn()) miniShow(); else farDraw();
      if (f.s.state === "playing" && doc.visibilityState === "visible") farTick = global.setTimeout(farShow, 1000 - (atNow() * 1000) % 1000 + 10);
    }
    // said to the device; shown at once, its own word comes a moment later
    function farSay(what, at) {
      const s = far.s, now = at === undefined ? atNow() : at;
      if (!far.link) return;
      far.link.say(Object.assign({ t: "remote", do: what, track: s.track }, at === undefined ? {} : { at }));
      s.at = now;
      far.since = global.performance.now();
      if (what === "pause") s.state = "paused";
      if (what === "resume") { s.state = "waiting"; far.start = far.since; }
      if (what === "stop") far.s = null;
      farShow();
    }
    if (canEngine) {
      sinkBridge.watch((list) => { farAll = list.map((d) => d.id); farSync(); });
      doc.addEventListener("visibilitychange", farSync);
      // gone, or kept frozen for "back": nothing is held by it
      global.addEventListener("pagehide", () => { for (const f of fars.values()) if (f.link) { const l = f.link; f.link = null; l.close(); } });
      global.addEventListener("pageshow", (e) => { if (e.persisted) farSync(); });
    }

    // the track before, or after, by a button or a key
    const step = (n) => (farA ? farSay(n > 0 ? "next" : "prev") : open(cur + n));
    const seekTo = (at) => {
      const end = lenNow();
      if (!isFinite(end)) return;
      at = Math.max(0, Math.min(end, at));
      if (farA) { if (far.s.seek) farSay("seek", at); } else seekOwn(at);
    };
    const seekOwn = (at) => {
      if (!isFinite(length())) return;
      if (!rest) audio.currentTime = at;
      else { rest.at = at; if (!overlay.hidden) render(); else if (miniOn()) miniDraw(); }
    };
    const seekBy = (d) => seekTo(atNow() + d);
    const volBy = (d) => { if (farA) return; unmuted = 0; audio.volume = Math.max(0, Math.min(1, Math.round((audio.volume + d) * 16) / 16)); };
    // M (mpv's keys): the sound off, and back to the volume it had
    let unmuted = 0;
    const muteToggle = () => {
      if (farA) return;
      if (audio.volume > 0) { unmuted = audio.volume; audio.volume = 0; } else { audio.volume = unmuted || 1; unmuted = 0; }
    };
    const play = () => { if (!engineBack(true)) audio.play().catch(() => {}); };
    const toggleOwn = () => (audio.paused ? play() : audio.pause());
    const toggle = () => (farA ? farSay(pausedNow() ? "resume" : "pause") : toggleOwn());

    // a link plays its track (with a modifier key it stays a link: a new tab); a link of
    // a page shown after the one the list came from (adopt) makes its page's list the one
    // played
    const bound = new WeakSet();     // the links with the listener: a list may come again
    const bindLink = (a) => !bound.has(a) && bound.add(a) && a.addEventListener("click", (e) => {
      if (e.ctrlKey || e.metaKey || e.shiftKey || e.button) return;   // keep "open in new tab"
      let i = links.indexOf(a);
      if (i < 0 && shown && (i = shown.indexOf(a)) >= 0) {
        links.splice(0, links.length, ...shown);
        shown = null;
        listPage = global.location.href;
      }
      if (i < 0) return;
      e.preventDefault();
      open(i, false);
    });
    links.forEach(bindLink);
    // the playing track's item marked: in the list played, and on the page shown if it is
    // there too (while the player is closed: none)
    function mark() {
      const href = cur >= 0 && !closed ? links[cur].href : null;
      for (const a of shown ? [...links, ...shown] : links) itemOf(a).classList.toggle(o.playingClass, a.href === href);
    }
    // Another list of tracks (a page that builds it, as LocalFiles does): the player
    // closes, the new links play from the next click.
    function setLinks(list) {
      close();
      audio.pause();
      cur = -1;
      shown = null;
      listPage = global.location.href;
      links.splice(0, links.length, ...(typeof list === "string" ? doc.querySelectorAll(list) : list));
      links.forEach(bindLink);
      mark();
    }
    // The site showed another page without loading it (the player goes on): its tracks.
    // The list played stays until one of them is clicked; the same tracks again (back on
    // that page) take its place at once. Nothing playing: they are the list.
    function adopt(list) {
      const fresh = [...(typeof list === "string" ? doc.querySelectorAll(list) : list)];
      fresh.forEach(bindLink);
      if (cur < 0 || closed) {
        cur = -1;
        shown = null;
        listPage = global.location.href;
        links.splice(0, links.length, ...fresh);
      } else if (fresh.length === links.length && fresh.every((a, i) => a.href === links[i].href)) {
        links.splice(0, links.length, ...fresh);
        shown = null;
        listPage = global.location.href;
      } else {
        shown = fresh;
      }
      mark();
    }

    // While the player should play and no music plays (a start, a seek, the bytes ran out;
    // the engine or <audio>, whatever the reason), the play/pause mark is a snake of three
    // dots running round the square of a Braille cell. It is told by the time alone: it has
    // not moved for STILL ms while not paused (the engine reports it every ~85 ms); events
    // say less (the engine tells "waiting" once per stall, a seek moves the time at once).
    const snake = {
      STILL: 400,
      on: false, n: 0, timer: 0, last: -1, since: 0,
      // the cell's edge, clockwise from the top left: dots 1 4 5 6 8 7 3 2
      ring: [0x01, 0x08, 0x10, 0x20, 0x80, 0x40, 0x04, 0x02],
      frame() {
        const r = this.ring, i = this.n % r.length;
        return String.fromCharCode(0x2800 | r[i] | r[(i + 7) % 8] | r[(i + 6) % 8]);
      },
      html() { return `<span class="tp-sn">${this.frame()}</span>`; },
      // Where a font puts the dots differs (on macOS the cell came a row of dots below the
      // digits' baseline): the ink of a full cell and of a digit, as this browser draws them
      // in the fonts it took, are measured once a document, and the snake moves by the
      // difference of their middles (--tp-sn-dy, in em: the same at any font size).
      aligned: null,
      align() {
        const sn = overlay.querySelector(".tp-mark > .tp-sn");
        const doc = sn && sn.ownerDocument;
        if (!sn || this.aligned === doc) return;
        this.aligned = doc;
        const font = (el) => {
          const c = global.getComputedStyle(el);
          return `${c.fontStyle} ${c.fontWeight} ${c.fontSize} ${c.fontFamily}`;
        };
        const fs = font(sn), fd = font(sn.parentNode), size = parseFloat(global.getComputedStyle(sn).fontSize);
        const measure = () => {
          const ctx = doc.createElement("canvas").getContext("2d");
          if (!ctx || !size) return;
          const middle = (f, ch) => {
            ctx.font = f;
            const m = ctx.measureText(ch);
            return (m.actualBoundingBoxAscent - m.actualBoundingBoxDescent) / 2;
          };
          const dy = (middle(fs, "\u28FF") - middle(fd, "0")) / size;
          if (Number.isFinite(dy) && Math.abs(dy) < 0.5) {
            overlay.style.setProperty("--tp-sn-dy", `${dy.toFixed(3)}em`);
          }
        };
        const fonts = doc.fonts;
        if (fonts && fonts.load) {
          Promise.all([fonts.load(fs, "\u28FF"), fonts.load(fd, "0")]).then(measure, measure);
        } else measure();
      },
      // looks at the time while it should play
      watch() {
        if (this.timer) return;
        this.last = -1;
        this.timer = global.setInterval(() => this.tick(), 100);
      },
      tick() {
        if (audio.paused || overlay.hidden) return this.stop();
        const t = audio.currentTime, now = global.performance.now();
        if (t !== this.last) {
          this.last = t;
          this.since = now;
          if (this.on) { this.on = false; render(); }
        } else if (!this.on) {
          if (now - this.since >= this.STILL) { this.on = true; render(); }
        } else {
          this.n++;
          const el = overlay.querySelector(".tp-mark");
          if (el) el.innerHTML = this.html();
          this.align();
        }
      },
      stop() {
        global.clearInterval(this.timer);
        this.timer = 0;
        if (this.on) { this.on = false; if (!overlay.hidden) render(); }
      },
    };

    // The site said no to the playing track (the engine's "refused", see wasmAudio):
    // signed out — told once, the download goes on trying (signing in, here or in another
    // tab, lets it play on); a limit — paused, told; 403/404/410 — the page of the list
    // asked again: not there for them either (their section closed) — the player closed,
    // told, then `home`; else the file is gone — told, the next track. Three tracks in a row
    // refused without one played — stopped, told; never round the list.
    let refusedRow = 0;
    const trackName = (i) => links[i].dataset.title || links[i].textContent.trim();
    async function onRefused(r) {
      if (!r || cur < 0 || closed) return;
      const say = (text) => message({ title: optsText.goneTitle, text, lookCookie: o.lookCookie });
      if (r.status === 401) { say(optsText.goneSignIn); return; }
      if (r.status === 429) { audio.pause(); say(optsText.goneLimit); return; }
      const at = cur;
      const page = await global.fetch(listPage, { method: "HEAD", credentials: "same-origin", cache: "no-store" })
        .then((p) => p.status).catch(() => 0);
      if (at !== cur || closed) return;                 // another track meanwhile
      if (page === 401 || page === 404) {
        close();
        await say(optsText.goneSection);
        // home: from the list's page, or another page of the site that is gone for them too
        const here = global.location.href === listPage ? 404
          : await global.fetch(global.location.href, { method: "HEAD", credentials: "same-origin", cache: "no-store" })
            .then((p) => p.status).catch(() => 0);
        if (o.home && (here === 401 || here === 404)) global.location.assign(o.home);
        return;
      }
      if (++refusedRow >= 3 || cur + 1 >= links.length) {
        audio.pause();
        say(refusedRow >= 3 ? optsText.goneMany : optsText.goneFile.replace("{name}", trackName(cur)));
        return;
      }
      say(optsText.goneFile.replace("{name}", trackName(cur)));
      open(cur + 1);
    }
    // --- a live station's signal ----------------------------------------------------------
    // radiod's level for the station playing (lib/live/<SId>.json beside its stream, the
    // same access) and what the station says — its text, its picture; asked every SIG_EVERY
    // while it plays and the window or the bar is seen, every SAID_EVERY while neither is
    // (the system's "now playing" shows the text then); none (not answered, not a station)
    // — no bars
    let sig = null, sigTimer = 0, sigAsking = false;
    const sigSeen = () => doc.visibilityState === "visible" && (!overlay.hidden || miniOn());
    const sigWanted = () => liveNow() && !audio.paused && (sigSeen() || !!ms);
    // what the station playing said last (its text or none, its picture's address): an
    // answer missed changes nothing
    let said = null;
    const saidNow = () => (said && !farA && cur >= 0 && said.href === links[cur].href ? said : null);
    const airNow = () => saidNow()?.air || null;
    // the player's text in two lines of `n` columns, broken at a space
    const inTwo = (text, n) => {
      if (text.length <= n) return [text, ""];
      const at = text.lastIndexOf(" ", n);
      return at > 0 ? [text.slice(0, at), text.slice(at + 1)] : [text.slice(0, n), text.slice(n)];
    };
    function saidTake(href, j) {
      const words = (v) => (typeof v === "string" ? v.trim().slice(0, 256) : "");
      const text = words(j.text && j.text.text);
      const air = text ? { text, title: words(j.text.title), artist: words(j.text.artist), album: words(j.text.album) } : null;
      // beside the station's own address, on the same site
      const pic = typeof j.picture === "string" && /^[0-9A-F]{4,8}\/[0-9a-f]{16}\.(png|jpg)$/.test(j.picture)
        ? new URL(j.picture, new URL(href, global.location.href)).href : "";
      const was = saidNow();
      said = { href, air, pic: pic || (was && was.pic) || "" };
      if (JSON.stringify(said) === JSON.stringify(was)) return;
      nowPlaying();
      if (!overlay.hidden) render(); else if (miniOn()) miniDraw();
    }
    // the one of the station playing now
    const sigNow = () => (sig && !farA && cur >= 0 && sig.href === links[cur].href ? sig : null);
    const sigWords = (g) => {
      const t = optsText;
      if (!g.synced || !g.level) return t.noSignal;
      const e = g.errors, w = g.window_s || 10;
      const errs = !e ? "" : e.au || e.rs ? t.signalErr.replace("{w}", w).replace("{au}", e.au).replace("{rs}", e.rs)
        : t.signalClean.replace("{w}", w);
      return t.signalOf.replace("{n}", g.level).replace("{snr}", (+g.snr_db).toFixed(1)) + (errs ? `, ${errs}` : "");
    };
    // paused: the last answer is not fresh — all bars dim
    const sigView = (g) => sigCells(g.synced && !audio.paused ? g.level : 0, `${optsText.signal}: ${sigWords(g)}`);
    function sigKeep() {
      if (!sigTimer && !sigAsking && sigWanted()) sigAsk();
    }
    async function sigAsk() {
      const href = links[cur].href, u = new URL(href, global.location.href);
      u.pathname = u.pathname.replace(LIVE, ".json");
      u.hash = "";
      sigAsking = true;
      let got = null;
      try {
        const res = await global.fetch(u.href, { credentials: "same-origin", cache: "no-store" });
        const j = res.ok ? await res.json() : null;
        if (j && Number.isInteger(j.level) && j.level >= 0 && j.level <= 5) {
          got = { ...j, href };
          if (cur >= 0 && links[cur].href === href) saidTake(href, j);
        }
      } catch { /* none: no bars */ }
      sigAsking = false;
      const was = JSON.stringify(sig);
      sig = got;
      if (JSON.stringify(sig) !== was) { if (!overlay.hidden) render(); else if (miniOn()) miniDraw(); }
      if (sigWanted()) sigTimer = global.setTimeout(() => { sigTimer = 0; sigKeep(); }, sigSeen() ? SIG_EVERY : SAID_EVERY);
    }
    doc.addEventListener("visibilitychange", () => {
      // seen again: not after the long wait
      if (sigTimer && sigSeen()) { global.clearTimeout(sigTimer); sigTimer = 0; }
      sigKeep();
    });
    function bind(a) {
      a.addEventListener("play", () => { if (a === audio) { ownStart = global.performance.now(); wake(); farShow(); } });
      // (the engine's stream tells no "playing": its time going on starts it too; cheap)
      for (const ev of ["play", "playing", "timeupdate"]) a.addEventListener(ev, () => { if (a === audio) sigKeep(); });
      // paused, the bars go dim; playing again, lit
      for (const ev of ["play", "pause"]) {
        a.addEventListener(ev, () => { if (a === audio && sigNow()) { if (!overlay.hidden) render(); else if (miniOn()) miniDraw(); } });
      }
      // the snake looks at the time while it should play
      for (const ev of ["play", "playing", "waiting", "seeking", "timeupdate"]) {
        a.addEventListener(ev, () => { if (a === audio && !a.paused && !overlay.hidden) snake.watch(); });
      }
      for (const ev of ["pause", "ended", "emptied"]) {
        a.addEventListener(ev, () => { if (a === audio) snake.stop(); });
      }
      for (const ev of ["timeupdate", "progress", "suspend", "waiting", "volumechange", "play", "pause", "durationchange", "loadedmetadata"]) {
        a.addEventListener(ev, () => { if (a !== audio) return; if (!overlay.hidden) render(); else if (miniOn()) miniDraw(); });
      }
      a.addEventListener("timeupdate", () => { if (a === audio) hearing(); });
      a.addEventListener("pause", () => { if (a === audio) hearSay(false); });
      a.addEventListener("ended", () => { if (a === audio) hearDone(true); });
      a.addEventListener("ended", () => { if (a === audio && cur + 1 < links.length) open(cur + 1); });
      a.addEventListener("refused", () => { if (a === audio) onRefused(a.refusal); });
      // a track that plays: the run of refused ones ends
      a.addEventListener("timeupdate", () => { if (refusedRow && a === audio && a.currentTime > 1) refusedRow = 0; });
      for (const ev of ["play", "pause", "durationchange", "seeked", "timeupdate"]) {
        a.addEventListener(ev, () => { if (a === audio) sessionState(); });
      }
      // the engine went on to the next track by itself (gapless): follow it in the list
      a.addEventListener("advance", () => {
        if (a !== audio || cur + 1 >= links.length) return;
        cur += 1;
        mark();
        nowPlaying();
        if (!overlay.hidden) render();
        else if (miniOn()) miniDraw();
      });
    }
    bind(audio);

    // --- the audio output: which device the sound goes to ----------------------------
    // The options list the system's outputs (a USB DAC, headphones, HDMI) and send the
    // sound to the one picked, kept in a cookie. A browser names its outputs (and gives
    // their ids) only to a page allowed to: Firefox asks which output in its own dialog
    // (selectAudioOutput), Chrome only after the microphone was allowed once (the player
    // records nothing: it closes the microphone at once). The sound still goes through
    // the system's mixer: not exclusive, not bit for bit.
    const media = global.navigator && global.navigator.mediaDevices;
    const AC = global.AudioContext || global.webkitAudioContext;
    const canSink = !!(media && media.enumerateDevices) && ((canEngine && AC && "setSinkId" in AC.prototype)
      || (global.HTMLMediaElement && "setSinkId" in global.HTMLMediaElement.prototype));
    let sinks = [];                       // [{ id, label }]: the outputs the browser names
    function sinkList() {
      if (!canSink) return Promise.resolve();
      return media.enumerateDevices().then((all) => {
        sinks = all.filter((d) => d.kind === "audiooutput" && d.deviceId && d.deviceId !== "default" && d.deviceId !== "communications")
          .map((d) => ({ id: d.deviceId, label: d.label }));
        if (optsShown && !overlay.hidden) render();
      }).catch(() => {});
    }
    if (canSink) {
      sinkList();
      if (media.addEventListener) media.addEventListener("devicechange", sinkList);
    }
    // the outputs named: Firefox's dialog picks one at once; elsewhere the microphone,
    // allowed once, opens the list (and is closed again)
    function sinkAsk() {
      if (media.selectAudioOutput) {
        return media.selectAudioOutput().then((d) => sinkList().then(() => sinkSet(d.deviceId))).catch(() => {});
      }
      if (!media.getUserMedia) return Promise.resolve();
      return media.getUserMedia({ audio: true })
        .then((stream) => { stream.getTracks().forEach((t) => t.stop()); return sinkList(); })
        .catch(() => {});
    }
    // an element (no engine, or a cast ended) to the output; through the analyser too
    function sinkElement() {
      if (!canSink || audio.tap) return;
      const id = browserSink();
      if (audio.setSinkId) audio.setSinkId(id).catch(() => {});
      if (spec.ctx && spec.ctx.setSinkId) spec.ctx.setSinkId(id).catch(() => {});
    }
    // another output picked: the engine is made again on it (its rate the device's) and
    // goes on where it was; an element is just sent there
    function sinkSet(id, picked = true) {
      sink = id;
      sinkDown = "";                      // picked again: tried again
      if (picked) {
        sinkPicked = true;
        writeCookie(o.outputCookie, sink);
      }
      if (cast) return;                   // the cast's device plays it: the output waits
      if (!audio.tap) { sinkElement(); return; }
      engineAgain(position(), !audio.paused);
    }
    // the engine made again (another output; quasar-sink or this browser for the track),
    // the track going on where it was
    function engineAgain(at, playing) {
      // closed: nothing opens by itself, the new one is made when something plays
      if (closed) { letGo(); return; }
      engineFresh(cur >= 0 ? links[cur].href : null);
      if (cur >= 0) resumeAt(cur, at, playing);
    }
    // the track again where it was; false: nothing was let go
    function engineBack(playing) {
      if (!rest || cur < 0) return false;
      const { at } = rest;
      closed = false;
      engineAgain(at, playing);
      return true;
    }
    // quasar-sink: the page left (another site, or kept frozen in the back/forward cache,
    // its connection to the device still open) — the device stops at once instead of
    // playing on (it downloads by itself) for a page nobody sees; back to the page, the
    // track waits there, paused, where it was
    const sinkRest = () => { if (audio.remote) letGo(); };
    global.addEventListener("pagehide", sinkRest);
    global.addEventListener("pageshow", (e) => { if (e.persisted && !closed) engineBack(false); });
    function engineFresh(url) {
      rest = null;
      const prev = audio;
      prev.destroy();
      audio = makeEngine(prev, url);
      audio.preload = "auto";
      bind(audio);
      if (spec.an) Object.assign(spec, { an: null, ctx: null });   // rebuilt on the new context
    }
    // the track opened again at a time: the time is set once its length is known (paused,
    // nothing is fetched: then on ▶); till then the window and the bar show it (`held`)
    function resumeAt(i, at, playing, stay = miniOn()) {
      open(i, stay);
      if (!playing) audio.pause();
      if (!(at > 0.5)) return;
      const a = audio;
      held = { a, i, at };
      const go = () => {
        if (a !== audio || !(a.duration > 0)) return;
        a.removeEventListener("durationchange", go);
        a.removeEventListener("loadedmetadata", go);
        if (held && held.a === a) held = null;
        a.currentTime = Math.min(at, a.duration - 0.5);
      };
      a.addEventListener("durationchange", go);
      a.addEventListener("loadedmetadata", go);
      go();
    }
    const sinkName = (id = sink) => {
      if (!id) return optsText.system;
      if (sinkDevice(id)) {
        const { dev, out } = sinkOf(id), r = sinkOuts.get(dev);
        if (!sinkDevices.some((x) => x.id === dev)) return `quasar-sink: ${optsText.gone}`;
        if (`qs:${dev}` === sinkDown) return `${sinkLabel(id)}: ${optsText.gone}`;
        if (!out) {
          // what auto plays on: the device says it (`auto`); else its only output
          const now = outName(dev, null) || (r && r.list.length === 1 ? outName(dev, r.list[0].id) : "");
          return `${sinkLabel(id)}: ${optsText.sinkAuto}${now ? ` (${now})` : ""}`;
        }
        return `${sinkLabel(id)}: ${outName(dev, out) || (r ? optsText.gone : out)}`;
      }
      const s = sinks.find((x) => x.id === id);
      return s ? s.label || optsText.device : sinks.length ? optsText.gone : optsText.device;
    };

    // --- cast: the track on a Chromecast or AirPlay device (Remote Playback API) -------
    // The device fetches the file itself, by its address: only what it can play (not the
    // engine's own formats: modules, AY, DSD, VGM, MIDI), and only files open to all (a
    // device has no sign-in). An element is offered to the browser's own device picker;
    // once connected, it is the player's audio (no analyzer: the sound is not here), the
    // engine closed. The device let go (in the browser's cast menu): the engine again,
    // where the device was.
    const canCast = !!(global.HTMLMediaElement && "remote" in global.HTMLMediaElement.prototype);
    const castable = (url) => !whole(url) && !AY.test(pathOf(url)) && !DSD.test(pathOf(url)) && !VGM.test(pathOf(url));
    function castStart() {
      if (!canCast || cast || cur < 0 || !castable(links[cur].href)) return;
      const el = new Audio();
      el.preload = "auto";
      el.src = links[cur].href;
      try { el.currentTime = audio.currentTime; } catch { /* set once it plays */ }
      el.remote.addEventListener("connect", () => castOn(el));
      el.remote.addEventListener("disconnect", () => { if (cast === el) castOff(); });
      el.addEventListener("error", () => {
        if (cast !== el) return;
        message({ title: optsText.cast, text: optsText.castFail, lookCookie: o.lookCookie });
      });
      el.remote.prompt().catch((e) => {
        castNote = e && e.name === "NotSupportedError" ? optsText.castNo : "";
        if (!overlay.hidden) render();
      });
    }
    function castOn(el) {
      const at = position(), playing = !audio.paused;
      if (audio.destroy) audio.destroy(); else { audio.pause(); audio.removeAttribute("src"); }
      cast = el;
      audio = el;
      bind(el);
      if (spec.an) Object.assign(spec, { an: null, ctx: null });
      el.currentTime = at;
      if (playing) el.play().catch(() => {});
      render();
    }
    function castOff(resume = true) {
      const el = cast, at = el.currentTime, playing = !el.paused;
      cast = null;
      el.pause();
      audio = canEngine ? makeEngine() : new Audio();
      audio.preload = "auto";
      bind(audio);
      sinkElement();
      if (resume && cur >= 0) resumeAt(cur, at, playing);
      render();
    }

    // --- media session: media keys and the system's "now playing" -------------------
    // Play/pause, next/previous, seeking from the keyboard's media keys, headphones and
    // the OS; the track's title, artist and podcast shown there. With the WebAssembly
    // engine this is what makes the media keys work at all (it keeps a silent element
    // playing so that the page has a session).
    const ms = global.navigator && global.navigator.mediaSession;
    function nowPlaying() {
      coverFetch();
      if (audio.about) audio.about();
      if (!ms || cur < 0 || !global.MediaMetadata) return;
      const a = links[cur].dataset, name = a.title || links[cur].textContent.trim();
      // a live station: what is on the air first, then whose air it is
      const air = airNow(), art = saidNow()?.pic || o.artwork;
      try {
        ms.metadata = new global.MediaMetadata({
          title: air ? air.title || air.text : name, artist: air ? air.artist || name : a.artist || "", album: air ? name : a.podcast || "",
          artwork: art ? [{ src: art }] : [],
        });
      } catch { /* metadata is optional */ }
    }
    function sessionState() {
      if (!ms || cur < 0) return;
      ms.playbackState = audio.paused ? "paused" : "playing";
      const d = audio.duration;
      if (isFinite(d) && d > 0 && ms.setPositionState) {
        try { ms.setPositionState({ duration: d, playbackRate: 1, position: Math.min(d, Math.max(0, audio.currentTime)) }); }
        catch { /* position is optional */ }
      }
    }
    if (ms) {
      const on = (action, fn) => { try { ms.setActionHandler(action, fn); } catch { /* not supported */ } };
      // a key of the system's while the player is closed: the window again (folded: the bar stays)
      const show = () => { if (overlay.hidden && !miniOn() && cur >= 0) { closed = false; mark(); overlay.hidden = false; render(); } };
      on("play", () => { if (cur < 0) return; show(); play(); });
      on("pause", () => audio.pause());
      on("nexttrack", () => { if (cur >= 0) open(cur + 1); });
      on("previoustrack", () => { if (cur >= 0) open(cur - 1); });
      on("seekbackward", (d) => seekBy(-(d.seekOffset || 10)));
      on("seekforward", (d) => seekBy(d.seekOffset || 10));
      on("seekto", (d) => seekTo(d.seekTime));
    }

    // The mouse: the two sliders (progress and volume), the key hints (each does what its
    // key does), the panels' titles (close them) and the options' rows (change them).
    // The window is redrawn several times a second, so a "click" (down and up on the
    // same element) often never fires: act on pointerdown and keep dragging with the
    // slider geometry captured at that moment.
    let drag = null;                     // { act, left, width }
    const applyDrag = (x) => {
      const f = Math.min(1, Math.max(0, (x - drag.left) / drag.width));
      if (drag.act === "seek") {
        seekTo(f * lenNow());
      } else if (!farA) {
        audio.volume = Math.round(f * 16) / 16;
      }
    };
    overlay.addEventListener("pointerdown", (e) => {
      // the list of choices open: a click picks from it, anywhere else only closes it
      if (drop) {
        e.preventDefault();
        const it = e.target.closest("[data-drop]");
        if (it) dropPick(Number(it.dataset.drop));
        else if (!dropEl.contains(e.target)) { dropClose(); render(); }
        return;
      }
      if (e.target === overlay) return fold();
      if (e.button !== 0) return;
      const k = e.target.closest("[data-key]"), op = e.target.closest("[data-opt]");
      if (k || op) {
        e.preventDefault();
        if (k) action(k.dataset.key, e.shiftKey)?.();
        else {
          const x = optsList()[optsAt = Number(op.dataset.opt)];
          // a row of choices lists them (Shift+click: the one before, as ever)
          if (x && x.can()) { if (x.list && !e.shiftKey) dropOpen(optsAt); else x.change(e.shiftKey); }
          render();
        }
        return;
      }
      // a click on the analyzer does nothing (its modes and themes: V, T, the options)
      const t = e.target.closest("[data-act]");
      if (!t) return;
      e.preventDefault();
      const r = t.getBoundingClientRect();
      drag = { act: t.dataset.act, left: r.left, width: r.width };
      overlay.setPointerCapture(e.pointerId);
      applyDrag(e.clientX);
    });
    overlay.addEventListener("pointermove", (e) => { if (drag) applyDrag(e.clientX); });
    const endDrag = () => { drag = null; };
    overlay.addEventListener("pointerup", endDrag);
    overlay.addEventListener("pointercancel", endDrag);

    // What a key does (KeyboardEvent.code); the key hints run the same.
    // Esc / Backspace (`back`) close an open panel (help, options; a page of the options goes
    // back to the main one) first, then the player
    function action(code, shift) {
      // not keys: [▼] and [×] in the top border ([⚙] is KeyO), Ctrl+A, the plugin's name in
      // the bottom frame; R in the debug panel
      const own = { About: () => helpToggle(helpShown === "about" ? false : "about"), Fold: fold, Close: close, Star: starTap,
        Plugin: () => ACTIONS.plugin(shift), ...(helpShown === "debug" ? { KeyR: () => { dbgReset(); render(); } } : {}) }[code];
      if (own) return own;
      // a key hint's button says "Shift+Comma": the key with the Shift
      const shifted = code.startsWith("Shift+");
      const id = keyOf(KEYMAPS[keymap], shifted ? code.slice(6) : code, shift || shifted);
      return id && (() => ACTIONS[id](shift || shifted));
    }
    // what the keys do (KEYMAPS, KEYS_COMMON); each gets whether Shift was held
    const ACTIONS = {
      pause: () => toggle(), next: () => step(1), prev: () => step(-1),
      back1: () => seekBy(-1), fwd1: () => seekBy(1), back5: () => seekBy(-5), fwd5: () => seekBy(5),
      back10: () => seekBy(-10), fwd10: () => seekBy(10), back60: () => seekBy(-60), fwd60: () => seekBy(60),
      louder: () => volBy(1 / 16), quieter: () => volBy(-1 / 16), mute: () => muteToggle(), close: () => close(),
      spectrum: () => specToggle(), theme: (shift) => specTheme(shift), viz: (shift) => specMode(shift),
      help: (shift) => (shift ? spec.on && helpToggle(helpShown === "viz" ? false : "viz") : helpToggle(helpShown !== true)),
      opts: () => optsToggle(), plugin: (shift) => (shift ? plugViewNext() : plugToggle()),
      detach: () => detachToggle(), full: () => fullscreen(!isFull()),
      debug: () => helpToggle(helpShown === "debug" ? false : "debug"),
      back: () => (helpShown ? helpToggle(false) : optsShown && optsPage ? (optsBack(), render()) : optsShown ? optsToggle(false) : fold()),
    };
    const onKey = (e) => {
      // Ctrl+A: About, while the window is open (else the page's own select-all)
      if (!overlay.hidden && e.ctrlKey && !e.metaKey && !e.altKey && e.code === "KeyA") {
        e.preventDefault();
        action("About")();
        return;
      }
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      if (overlay.hidden) { if (miniOn()) miniKey(e); return; }
      // by what it types, not by its place: Shift+8, the digits' own *
      if (e.key === "*" && starNow() !== null) { e.preventDefault(); starTap(); return; }
      // e.code, so the keys work in any keyboard layout
      if (drop && dropKey(e.code)) { e.preventDefault(); return; }
      if (optsShown && optsKey(e.code, e.shiftKey)) { e.preventDefault(); return; }
      const act = action(e.code, e.shiftKey);
      if (act) { e.preventDefault(); act(); }
    };
    // The bar: the window's track keys (pause, the next and previous track, as the layout
    // has them), the rest stay the page's (keynav).
    // Not while the visitor types; Space on a button presses it, as the browser does.
    function miniKey(e) {
      const t = e.target;
      if (e.defaultPrevented || (t && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName)))) return;
      if (e.code === "Space" && t && t.closest && t.closest("button, summary, [role=button], [role=menuitem]")) return;
      const id = keyOf(KEYMAPS[keymap], e.code, e.shiftKey);
      if (id === "pause" || id === "next" || id === "prev") { e.preventDefault(); ACTIONS[id](); }
    }
    doc.addEventListener("keydown", onKey);
    // a star changed, here or in the page's list
    if (o.star && o.star.watch) o.star.watch(() => { if (cur < 0) return; if (miniOn()) miniDraw(); else if (!overlay.hidden) render(); });
    // Back to the browser (from another app, another tab, a minimised window): the focus
    // on the player again, not on the page under it (a link there showed as picked, as a
    // second playing track). Not while it is detached (D: its own window), nor away from
    // the player's own element or a field the visitor types in. A turn later: the browser
    // puts its own focus back first.
    const refocus = () => global.setTimeout(() => {
      if (overlay.hidden || pip || doc.visibilityState === "hidden") return;
      const a = doc.activeElement;
      if (a && a !== doc.body && (win.contains(a) || a.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(a.tagName))) return;
      win.focus({ preventScroll: true });
    }, 0);
    // left, or put away on a phone (it may not come back): said while there is time
    global.addEventListener("pagehide", () => hearSay(false));
    doc.addEventListener("visibilitychange", () => { if (doc.visibilityState === "hidden") hearSay(false); });
    global.addEventListener("focus", refocus);
    doc.addEventListener("visibilitychange", refocus);

    // D: the player detached into a window over all others (Document Picture-in-Picture,
    // Chrome and Edge 116+): the same window moved there with the page's styles and
    // fonts, its font fitted to that window; the sound stays with the page. D, the [↙]
    // or closing that window brings it back.
    async function detachToggle() {
      if (!canDetach) return;
      if (pip) { pip.close(); return; }
      // the window just the player's size, not the size it last had (Chrome 130+)
      const r = win.getBoundingClientRect();
      pipBase = pipFont = parseFloat(global.getComputedStyle(win).fontSize) || 16;
      let w;
      try {
        w = await global.documentPictureInPicture.requestWindow({
          width: Math.ceil(r.width), height: Math.ceil(r.height), preferInitialWindowPlacement: true,
        });
      } catch { return; }
      const d = w.document;
      for (const el of doc.head.querySelectorAll('style, link[rel="stylesheet"]')) d.head.append(el.cloneNode(true));
      injectStyle(d);
      d.documentElement.style.background = d.body.style.background = getComputedStyle(win).backgroundColor;
      d.body.style.margin = "0";
      pip = w;
      doc.documentElement.setAttribute("data-tp-detached", "");
      overlay.classList.add("tp-pip");
      d.body.append(overlay);
      d.addEventListener("keydown", onKey);
      // any key or click in it, after what it did: the moment the window may be put back
      // to the player's size
      d.addEventListener("keydown", () => pipFollow(true));
      d.addEventListener("pointerdown", () => pipFollow(true));
      // a resize the player asked for keeps the font; one by the window's user scales
      // the player to the new size
      w.addEventListener("resize", () => {
        const want = pipWant;
        pipWant = null;
        if (want && Math.abs(w.innerWidth - want.w) <= 3 && Math.abs(w.innerHeight - want.h) <= 3) return;
        pipFollow();                        // resized by its user: no zoom, put back later
      });
      w.addEventListener("pagehide", () => {
        // back into the page, as it was
        pip = null;
        doc.documentElement.removeAttribute("data-tp-detached");
        overlay.classList.remove("tp-pip");
        win.style.fontSize = "";
        doc.body.append(overlay);
        fitFont();
        spec.raf = 0;
        plug.raf = 0;
        if (!overlay.hidden) { render(); specStart(); plugStart(); }
      });
      spec.raf = 0;
      plug.raf = 0;
      render();
      specStart();
      plugStart();
      win.focus({ preventScroll: true });
    }
    // The window is the player's size, at the player's size on the page: when the player
    // grows or shrinks (options, help, the analyzer), and after its user resized it, at
    // the next key or click in it (a browser lets a page resize such a window only then).
    // Until then a window smaller than the player shrinks it, so nothing is cut off; the
    // player is never zoomed up.
    let pipWant = null;                     // the window size asked for
    function pipFollow(input) {
      if (!pip) return;
      // a resize uses up the key's or click's leave: once, after what they did
      const ua = input === true && pip.navigator.userActivation;
      win.style.fontSize = `${pipBase}px`;
      const w = win.offsetWidth, h = win.offsetHeight;
      const dw = w - pip.innerWidth, dh = h - pip.innerHeight;
      if (Math.abs(dw) < 2 && Math.abs(dh) < 2) { pipFont = pipBase; return; }
      if (ua && ua.isActive) {
        pipFont = pipBase;
        pipWant = { w, h };
        try { pip.resizeBy(dw, dh); return; } catch { /* not allowed after all */ }
      }
      pipFont = Math.min(pipBase, Math.floor(pipBase * Math.min(pip.innerWidth / w, pip.innerHeight / h) * 100) / 100);
      win.style.fontSize = `${pipFont}px`;
      snapCell(true, pip);
    }

    // F: the window full screen, on a phone turned sideways (it is wider than high);
    // leaving it (F, the button, the system's back) keeps the player open
    function isFull() {
      return (doc.fullscreenElement || doc.webkitFullscreenElement) === overlay;
    }
    function fullscreen(on) {
      if (pip || on === isFull()) return;
      try {
        if (on) {
          const req = overlay.requestFullscreen || overlay.webkitRequestFullscreen;
          if (!req) return;
          Promise.resolve(req.call(overlay, { navigationUI: "hide" })).then(() => {
            const so = global.screen && global.screen.orientation;
            if (touch && so && so.lock) so.lock("landscape").catch(() => {});
          }).catch(() => {});
        } else {
          Promise.resolve((doc.exitFullscreen || doc.webkitExitFullscreen).call(doc)).catch(() => {});
        }
      } catch { /* not allowed: the player stays as it is */ }
    }
    // The font that fills the screen (full screen, or any on a touch screen): measured
    // at 16px, scaled to the space there is, at most twice that.
    const fitting = () => !pip && !overlay.hidden && (touch || isFull());
    let lines = 0, fitShape = -1;           // the window's lines: now, and when last fitted
    function fitFont() {
      if (pip) return;
      if (!fitting()) {
        win.style.fontSize = "";
        fitShape = -1;
        // the nearest cell; one that makes the window wider than the room: the one below
        snapCell(false, global);
        if (win.offsetWidth > overlay.clientWidth) { win.style.fontSize = ""; snapCell(true, global); }
        coverFit();
        return;
      }
      win.style.fontSize = "16px";
      const cs = global.getComputedStyle(overlay);
      const ow = overlay.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight);
      const oh = overlay.clientHeight - parseFloat(cs.paddingTop) - parseFloat(cs.paddingBottom);
      const k = Math.min(ow / win.offsetWidth, oh / win.offsetHeight, 2);
      win.style.fontSize = `${Math.floor(16 * k * 100) / 100}px`;
      snapCell(true, global);               // fitted to the space: not past it
      fitShape = lines;
      coverFit();                           // the cover follows the font (the window may not be drawn again)
    }
    // The character cell a whole number of the screen's pixels wide: with a fraction (16px
    // JetBrains Mono: 9.6) the glyphs of a line sit on different fractions of a pixel, and
    // the gaps between the analyzer's bars came out a pixel wider or narrower by turns. The
    // font size as it is, a little bigger or smaller (`down`: smaller, the size was fitted
    // to the room there is) and what is left by the letter spacing; measured on a line of the
    // window's own font (`view`: the page's window, or the detached one's).
    let cellProbe = null;
    function snapCell(down, view) {
      if (!win.isConnected) return;
      if (!cellProbe) {
        cellProbe = doc.createElement("span");
        cellProbe.setAttribute("aria-hidden", "true");
        cellProbe.style.cssText = "position:absolute;visibility:hidden;white-space:pre;left:0;top:0";
        cellProbe.textContent = "0".repeat(100);
      }
      const dpr = view.devicePixelRatio || 1;
      win.style.letterSpacing = "";
      win.append(cellProbe);
      const cell = () => cellProbe.getBoundingClientRect().width / 100 * dpr;
      let at = cell(), want = 0;
      // the browser's advance is not quite in proportion to the size: a few steps to it
      for (let i = 0; i < 4 && at > 0; i++) {
        want ||= Math.max(1, down ? Math.floor(at + 0.01) : Math.round(at));
        if (Math.abs(at - want) < 0.001) break;
        win.style.fontSize = `${(parseFloat(view.getComputedStyle(win).fontSize) * want / at).toFixed(4)}px`;
        at = cell();
      }
      // the advance moves in steps (at 125%: 0.009 of a pixel): the rest by the letter
      // spacing, which goes in finer ones — then the cell is the pixels to the thousandth
      if (want && Math.abs(at - want) >= 0.001) win.style.letterSpacing = `${((want - at) / dpr).toFixed(5)}px`;
      cellProbe.remove();
      // the analyzer's line a whole number of pixels too: at 0.42em (6.97 pixels) its
      // segments sat on different fractions of a pixel, the gaps in a column 2 and 3 pixels
      const line = Math.max(1, (down ? Math.floor : Math.round)(parseFloat(view.getComputedStyle(win).fontSize) * SPEC_LINE * dpr + (down ? 0.01 : 0)));
      win.style.setProperty("--tp-spec-line", `${line / dpr}px`);
    }
    // the fonts arrive after the window is drawn: the cell measured again
    if (doc.fonts && doc.fonts.addEventListener) doc.fonts.addEventListener("loadingdone", () => { if (!overlay.hidden) (pip ? pipFollow() : fitFont()); });
    for (const t of ["fullscreenchange", "webkitfullscreenchange"]) doc.addEventListener(t, () => { if (!overlay.hidden) { render(); fitFont(); } });
    global.addEventListener("resize", () => { if (!overlay.hidden) fitFont(); });

    return {
      open, close, fold, unfold, setLinks, adopt,
      get audio() { return audio; },
      // a track in the window or the bar (the site keeps the page's player across pages then)
      get active() { return cur >= 0 && !closed; },
      // another language (the site's switcher without a reload): the texts of the window
      // and the bar redrawn; a plugin there is keeps its own till it is loaded again
      setLang(code) {
        const l = String(code || "en").toLowerCase().split("-")[0];
        if (l === lang) return;
        lang = l;
        help = HELP[l] || HELP.en;
        vizHelp = VIZ_HELP[l] || VIZ_HELP.en;
        about = ABOUT[l] || ABOUT.en;
        dbgT = DEBUG[l] || DEBUG.en;
        optsText = OPTIONS[l] || OPTIONS.en;
        miniT = MINI[l] || MINI.en;
        bar0.setAttribute("aria-label", miniT.bar);
        if (mini) mini.cols = 0;          // built again with the new labels
        if (miniOn()) miniShow();
        if (!overlay.hidden) render();
      },
      // the address of the track in the window or the bar ("" none)
      get current() { return cur >= 0 && !closed ? links[cur].href : ""; },
      // What plays, to be taken up on another load of a page (a site leaving for pages of
      // its own: its admin pages, a sign-in): { href, at, playing, folded, list } (list —
      // the path of the page whose list plays); null — nothing, or a file only this page
      // has (a local one, blob:).
      snapshot() {
        if (cur < 0 || closed || !/^https?:/.test(links[cur].href)) return null;
        return { href: links[cur].href, at: position() || 0, playing: !audio.paused, folded: miniOn(), list: new URL(listPage).pathname };
      },
      // Takes up a snapshot: the track of this list with that address, from where it was,
      // in the window or the bar as it was, playing if it was (a browser that wants a click
      // first keeps it paused there: ▶ plays). Whether the track is in the list.
      resume(s) {
        const find = (all) => (s && typeof s.href === "string" ? all.findIndex((a) => a.href === s.href) : -1);
        let i = find(links);
        // another list plays, the page's own has it: that one from now on, as by a click
        if (shown && find(shown) >= 0) {
          i = find(shown);
          links.splice(0, links.length, ...shown);
          shown = null;
          listPage = global.location.href;
        }
        if (i < 0) return false;
        const bar = !!s.folded && !!o.mini;
        resumeAt(i, Math.max(0, Number(s.at) || 0), !!s.playing, bar);
        if (bar) { miniShow(); plugBehind(); }
        return true;
      },
      // A track to go on with: the player folded, paused on it at `at` seconds, nothing of it
      // fetched and no sound asked for until ▶ (as when the engine is let go on a pause).
      // `links`: the list it is in, if not this player's own (that one then is as after
      // adopt); `page`: the path of the page that list is of. Not while there is a track.
      // Whether it is offered.
      offer({ href, at = 0, links: list = null, page = null }) {
        if (!o.mini || (cur >= 0 && !closed)) return false;
        const all = list ? [...list] : links, i = all.findIndex((a) => a.href === href);
        if (i < 0) return false;
        if (list) {
          shown = [...links];
          links.splice(0, links.length, ...all);
          links.forEach(bindLink);
        }
        if (page) listPage = new URL(page, global.location.href).href;
        at = Math.max(0, Number(at) || 0);
        if (audio.destroy) {
          letGo();
          cur = i;
          closed = false;
          rest = { at, length: Number(links[i].dataset.duration) || NaN };
          mark();
        } else resumeAt(i, at, false, true);      // the browser's own element
        miniShow();
        return true;
      },
    };
  }

  /**
   * A message in a window of the player's look (the visitor's, from the look cookie):
   *   TextPlayer.message({ title: "Passkey", text: "...", ok: "OK" }) → Promise, resolved
   * when it is closed (Enter, Space, Esc, the button or a click outside). The text is
   * wrapped by words; nothing in it is HTML.
   */
  function message(opts) {
    const o = Object.assign({ title: "", text: "", ok: "OK", lookCookie: DEFAULTS.lookCookie }, opts);
    const doc = global.document;
    injectStyle(doc);
    const look = [readCookie(o.lookCookie)]
      .map((id) => LOOKS.findIndex((l) => l.id === (LOOK_ALIASES[id] || id)))
      .find((i) => i >= 0) ?? 0;
    const esc = (t) => String(t).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
    const lines = [];
    for (const para of String(o.text).split("\n")) {
      let cur = "";
      for (const w of para.split(/\s+/).filter(Boolean)) {
        if (cur && [...cur].length + 1 + [...w].length > 44) { lines.push(cur); cur = w; }
        else cur = cur ? `${cur} ${w}` : w;
      }
      lines.push(cur);
    }
    const button = `[ ${o.ok} ]`;
    const title = o.title ? ` ${o.title} ` : "";
    const W = Math.max(24, [...title].length + 6, [...button].length + 4, ...lines.map((l) => [...l].length + 4));
    const fr = (t) => `<span class="tp-fr">${t}</span>`;
    const pad = (t, n) => t + " ".repeat(Math.max(0, n - [...t].length));
    const left = Math.floor((W - [...title].length) / 2);
    const top = fr(`╔${"═".repeat(left)}`) + (title ? `<span class="tp-ttl">${esc(title)}</span>` : "")
      + fr(`${"═".repeat(W - left - [...title].length)}╗`);
    const blank = fr(`║${" ".repeat(W)}║`);
    const body = lines.map((l) => `${fr("║")}  <span class="tp-va">${esc(pad(l, W - 4))}</span>  ${fr("║")}`);
    const bl = Math.floor((W - [...button].length) / 2);
    const okRow = `${fr("║")}${" ".repeat(bl)}<span class="tp-ok" data-ok role="button" tabindex="0">${esc(button)}</span>${" ".repeat(W - bl - [...button].length)}${fr("║")}`;
    const overlay = doc.createElement("div");
    overlay.className = `tp-overlay tp-message tp-look-${LOOKS[look].id}${LOOKS[look].base ? " tp-dark" : ""}`;
    overlay.innerHTML = `<pre class="tp-win" role="alertdialog" aria-modal="true" tabindex="-1">${
      [top, blank, ...body, blank, okRow, fr(`╚${"═".repeat(W)}╝`)].join("\n")}</pre>`;
    overlay.querySelector(".tp-win").setAttribute("aria-label", o.title || "Message");
    const before = doc.activeElement;
    doc.body.append(overlay);
    const ok = overlay.querySelector("[data-ok]");
    ok.focus({ preventScroll: true });
    return new Promise((resolve) => {
      const done = () => {
        doc.removeEventListener("keydown", key, true);
        overlay.remove();
        if (before && before.focus) before.focus({ preventScroll: true });
        resolve();
      };
      // its keys only while it is open: the page's (and the player's) wait
      const key = (e) => {
        if (["Escape", "Enter", " "].includes(e.key)) done();
        e.preventDefault();
        e.stopPropagation();
      };
      doc.addEventListener("keydown", key, true);
      overlay.addEventListener("click", (e) => { if (e.target === overlay || e.target === ok) done(); });
    });
  }

  global.TextPlayer = {
    attach, message, version: VERSION,
    themes: THEMES.map(({ id, name }) => ({ id, name })),
    visualizers: VISUALIZERS.map(({ id, name }) => ({ id, name })),
    // the local files behind blob: links, for the engine to read (see getBytes)
    files,
  };
})(typeof window !== "undefined" ? window : globalThis);
