[English](player.md) | [Українська](player.uk.md) | [Русский](player.ru.md)

# The player

Click a track and the player opens over the page: a window in the style of an old DOS
program, with the track, its format, the time, the progress and volume bars and the
spectrum analyzer. It plays MP3, FLAC, WAV, DSD (DSF, DFF), Ogg Vorbis and Opus, AAC,
tracker modules (MOD, XM, S3M, IT), ZX Spectrum music (PT3 and many more), VGM and MIDI,
with its own engine: each track at its own quality, the next one starting without a gap.

## Keys

| Key | What it does |
|---|---|
| Space, P, S | pause and play |
| < > | the previous / next track |
| ← → | 5 seconds back / forward (with Shift: 1 second) |
| ↑ ↓ | a minute back / forward |
| 9 0 (or − +) | volume |
| M | sound off and on |
| Q | close the player |
| A | show or hide the analyzer |
| V, Shift+V | the next / previous analyzer mode |
| T, Shift+T | the next / previous color theme |
| K, Shift+K | show MilkDrop; where it is shown |
| * | a favourite: add / remove (signed in) |
| O | the options |
| H | help: every key and the mouse |
| Shift+H | what the analyzer's mode shows |
| I | debug: what each part of the player costs |
| Ctrl+A | about the player (or a click on its title) |
| D | detach into a small window over all others (Chrome, Edge) |
| F | full screen |
| Esc, Backspace | fold the player into the bar at the bottom |

These are the keys as in mpv, the default. Prefer the player's earlier ones — Space the next
track, P the previous, S pause, ← → 10 seconds, M MilkDrop? Choose **Keys** › *classic* in the
options (O); the help (H) and the line at the bottom show the keys of the layout chosen.
The keys work in any keyboard layout. With the mouse: click or drag on the progress and
volume bars; the line of key hints at the bottom is clickable too; at the right of the top
border `[▼]` folds the player, `[×]` closes it and stops the music; on the left `[⚙]` opens the
options (as O), and for the signed in `[☆]` marks the track as a favourite (as `*`).

## The bar at the bottom

Folded (Esc, a click outside the window, `[▼]`), the player becomes a bar at the bottom of
the browser's window: the music goes on, and you can scroll, read and go to other pages of
the site — the music doesn't stop. In it: the track, `◄◄ ▌▌ ►►`, the progress and the
volume; `[▲]` opens the window again, `[×]` closes the player. The keys of pause and of the
next and previous track work there too.

## The analyzer

**V** goes through its modes:

- **Spectrum** — 23 bands from 50 Hz to 16 kHz as LED segments with peaks;
- **Bars** — the same bands as solid bars;
- **Scope** — the wave, as an oscilloscope;
- **VU** — left and right levels on a dB scale;
- **Stars** — a starfield, faster when louder;
- for tracker modules and ZX Spectrum music also **Pattern** (the pattern as its tracker
  shows it) and **Channels** (a bar for each channel with its note); for ZX Spectrum music
  **Piano** (each channel's note on a keyboard) and **Registers** (the sound chip's
  registers).

Each kind of music remembers its own mode. **T** changes the colors: Classic, Fire, Ice,
Rainbow, Matrix, Amber, Synthwave.

## MilkDrop

**K** (**M** with the classic keys) shows MilkDrop presets — music visualizations, thousands of them — in the analyzer's
place; **Shift+K** moves them behind the whole page or to full screen. Click the picture to
give it the keys: **M** its menu (how long a preset plays, which ones, the quality), **N** /
**B** the next / previous preset, **L** keeps the current one. The presets that flash fast
are left out unless you choose them in the menu.

## The options (O)

↑ ↓ choose a row, ← → or Space change it; Enter or a click lists all its choices — pick one
with ↑ ↓ and Enter or a click, Esc or a click elsewhere closes the list. Each choice is
remembered in this browser.

- **Keys** — *mpv* (Space pauses) or *classic* (Space plays the next track), above.
- **Window** — its look: Grey, or dark and translucent (Synthwave, Cyberpunk, Acid, Sunset,
  Midnight, Black edge).
- **Output** — a page of its own: where the sound goes. A USB DAC, headphones, HDMI —
  through the system's mixer (the browser asks once to list the outputs); a quasar-sink
  device — bit for bit ([how to set it up](quasar-sink.md#in-the-player)); **Play on** —
  Chromecast or AirPlay, where the browser can. **Resampler** there — how well a track at
  another rate than the output's is converted: *best* (the default), *high* or *fast* (a slow
  computer takes less of its processor); beside it, what happens now (`48→44.1 kHz`).
- **Gapless playback** — the next track starts at the very next sample (on by default).
- **Cover** — the picture of the album beside the analyzer, from the file or the site.
- **Analyzer**, its **mode**, **theme** and **frame rate** (20, 30, 60 a second or the screen's: a
  lower one spares the computer).
- **Plugin** and **Plugin view** — MilkDrop and where it is shown.
- **MIDI SoundFont** — the instruments MIDI music plays with: GeneralUser GS (smaller) or
  FluidR3 (fuller).
- **ZX Spectrum** — a page of its own: **AY machine** (Spectrum 128 or Pentagon), **AY
  chip** (AY-3-8910 or YM2149) and **AY stereo** (ABC, ACB, mono) — they change the sound at once.
- **Full screen on open** — on phones and tablets.

## Live radio

A station of the site's radio plays live: `LIVE` instead of its length, no seeking; a pause
stops it, and playing again takes it from where the air is now. A break in it is picked up
again within a second or two. The bars `[▂▃▄▆█]` beside the buttons at the top (and after
`LIVE` in the bar at the bottom) show how the site's receiver gets it: five — clean, one — the
sound breaks up, none — not received at all ("no signal" where the codec is); on a pause all
are dim. Their colour goes with
them, from olive to red. The mouse over them, or **Output › Reception** in the options, tells the details:
the signal-to-noise ratio and the errors of the last ten seconds.

A station that sends its text with the air (DAB+) has it at `On air:` — mostly the piece and its
artist — and after its name in the bar; its picture stands where a cover does and changes with
the air. The system's own "now playing" shows both. Not every station sends them.

## On a phone

The window fits the screen and the first track opens it full screen, sideways; the key
hints are buttons. Folded, the bar has big buttons for the fingers.

## When something is refused

A track of a section you have no access to any more: the player says so and stops; your
session ended: sign in again (in any tab) and the track goes on by itself; a file gone from
the library: a message and the next track.
