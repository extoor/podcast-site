**English** | [Українська](buffering.uk.md) | [Русский](buffering.ru.md)

# How the player buffers

What the player's engine downloads, when it downloads it, where the bytes wait and when you
hear them. The code is the `Buffering` class and `pump()` in
[`web/textplayer/textplayer.js`](../web/textplayer/textplayer.js), the worklet's
`prime`/`hold` in [`web/textplayer/worklet.js`](../web/textplayer/worklet.js) and, on an
output device, quasar-sink's `serve.rs` (in the audiocore repository).
The numbers below are the defaults. The site can change them per kind of file: admin
pages, tab "4 Player".

There are three schemes:

1. **Streamed** (MP3, FLAC, WAV, DSD, Ogg/Opus, AAC, VGM): downloaded in pieces as the
   sound plays. Most of this page is about them.
2. **Whole file** (tracker modules, AY music, TFC, SAA, MIDI): one request for the file
   ([below](#whole-files)).
3. **On a quasar-sink device**: the same streamed scheme, but the bytes go to the device.
   The device can download them itself ([below](#on-a-quasar-sink-device)).

## Where the bytes are

```mermaid
flowchart LR
    S[("Site<br/>(HTTP Range)")]
    subgraph Tab["Browser tab"]
        P["Page: pump()<br/>decides when and how much<br/>to download"]
        W["Worklet (audio thread)<br/>bytes not decoded yet<br/>+ audiocore decoder"]
    end
    O(["Sound card"])
    S -- "range requests<br/>(one at a time)" --> P
    P -- "data: each piece<br/>(handed over, not copied)" --> W
    W -- "PCM" --> O
    W -. "time: position and bytes<br/>still in, ~10 a second" .-> P
```

- The bytes live **only in the worklet's memory**: what is not decoded yet. Played bytes are
  dropped. Nothing goes to the browser's HTTP cache (`cache: "no-store"`) or to disk.
- The page holds no connection open. It makes one short range request, then waits until the
  worklet runs low. A seek asks again from the new byte.
- "Ahead" is the bytes in the worklet, counted in seconds of the stream (bytes ÷ the
  stream's bytes a second). The bitrate comes from the decoder. Until then it is a guess
  from the link's `data-size` and `data-duration`.

## The download loop

```mermaid
flowchart TD
    A(["Start of a track or a seek"]) --> H{"A seek in FLAC, WAV,<br/>DSD or Ogg?"}
    H -- yes --> HD["Request the file's head<br/>(FLAC: only STREAMINFO, 42 bytes)"]
    H -- no --> F
    HD --> F["First request: first = 4 s of the stream<br/>(within 256 KB … 4 MB)"]
    F --> G["Hand the piece to the worklet"]
    G --> E{"End of the file?"}
    E -- yes --> END(["end → worklet;<br/>the next track starts downloading (gapless)"])
    E -- no --> C{"ahead ≥ goal<br/>or bytes ahead ≥ maxMb (32 MB)?"}
    C -- "yes: enough" --> T["Wait for the worklet's next report<br/>(~0.1 s)"]
    T --> C
    C -- "no, or the worklet ran dry" --> R["Next request: chunk = min(20 s, goal)<br/>(within 256 KB … 4 MB)"]
    R --> G
    R -. "error" .-> X["Retry after 1, 2, 4 … 15 s<br/>(401/403/404/410/429: refusal, see the player's README)"]
    X -.-> R
```

`goal` is how many seconds to keep ahead **now**:

> goal = min(reserve, max(initial, growth × played since the start or the seek))
> = min(120 s, max(8 s, 2 × played))

So right after a start or a seek only 8 s are downloaded. If you click through a track, each
click costs a few seconds of download, not minutes. If you keep listening, the reserve grows
to twice what has played, up to 2 minutes. `maxMb` caps it in bytes. For heavy formats that
cap comes first (see [the table](#what-the-defaults-mean-per-format)).

```mermaid
xychart-beta
    title "Seconds kept ahead (goal) against seconds played"
    x-axis "played since the start or a seek, s" [0, 4, 8, 15, 30, 45, 60, 75, 90]
    y-axis "seconds ahead" 0 --> 125
    line "MP3, FLAC 16/44.1: up to the reserve, 120 s" [8, 8, 16, 30, 60, 90, 120, 120, 120]
    line "DSD64: 32 MB = 47.6 s" [8, 8, 16, 30, 47.6, 47.6, 47.6, 47.6, 47.6]
    line "DSD512 in the browser: 32 MB = 5.9 s" [5.9, 5.9, 5.9, 5.9, 5.9, 5.9, 5.9, 5.9, 5.9]
```

The top line is MP3 and FLAC 16/44.1. The middle one is DSD64, capped by `maxMb`. The flat
bottom one is DSD512 in the browser: 32 MB is less than the 8 s of `initial`.

## When you hear it

```mermaid
stateDiagram-v2
    [*] --> Holding: start, seek
    Holding --> Playing: prime = 3 s of the stream in,<br/>or the whole file
    Playing --> Holding: the bytes ran out (a slow line)
    Playing --> Playing: gapless change to the next track<br/>(no wait)
    Playing --> [*]: end of the track
    note right of Holding
        "waiting": the player shows it.
        The page downloads at once,
        whatever the goal says.
    end note
```

- `wait` (on by default) holds the sound until `prime` seconds are in. Without it the sound
  starts with the first piece. On a slow line a heavy file then stutters: a moment of sound,
  a stop, a moment of sound.
- The bytes of those 3 s are counted from the bitrate. Before the decoder tells the bitrate,
  the guess from the link is used, else 100 KB.
- The next track (gapless) is opened in the same worklet after the current file is all in.
  It gets `initial` (8 s) ahead and plays on the very next sample. It does not wait for
  `prime`.

## The "Buf" bar

`Buf` in the player's window is **seconds ahead ÷ a full reserve**. A full reserve is
`reserve` (120 s) or as many seconds as `maxMb` holds, whichever is less. So the bar is full
at 120 s for MP3, at 47.6 s for DSD64 and at 5.9 s for DSD512 in the browser. It also fills
long before the goal is that high: right after a start the goal is 8 s, so the bar sits at a
fraction for a while and grows as you listen.

## What a seek downloads, per format

```mermaid
flowchart LR
    S(["Seek to a time"]) --> K{"Format"}
    K -- "MP3, AAC in ADTS" --> M["The byte by the bitrate,<br/>no head (ADTS: by the mean bitrate)"]
    K -- FLAC --> FL["STREAMINFO (42 bytes)<br/>+ bytes from the frame of the time"]
    K -- WAV --> WV["Head<br/>+ bytes from the frame of the time"]
    K -- "DSD (DSF, DFF, DST)" --> DS["Head + bytes from a seek unit<br/>a little before the time;<br/>the engine drops the filters' warm-up"]
    K -- "Ogg Vorbis, Opus" --> OG["Head + bytes from ~4 s before<br/>(a page lies there; Opus needs<br/>a warm-up); dropped up to the time"]
    K -- "AAC in MP4" --> MP["The engine asks itself (want → jump):<br/>moov, then the sample before the time<br/>(HE-AAC: 48 frames earlier)"]
    K -- VGM --> VG["The file again from the start:<br/>commands up to the time without sound"]
    M & FL & WV & DS & OG & MP & VG --> L(["Then the same loop:<br/>first = 4 s, goal from 8 s"])
```

The DSD tags (and the DST index) sit after the sound. They are one more request to the tail
of the file (at most 1 MB), made once the head says where. Ogg reads its length the same
way: 64 KB of the tail.

## What the defaults mean, per format

Bytes a second, the size of a request, and how many seconds the 32 MB cap holds. 1 MB here
is 2²⁰ bytes, as in `maxMb`.

| Stream | Bytes/s | First request (4 s) | Later request (20 s) | Full reserve ("Buf" full) | 3 s before the sound |
|---|---|---|---|---|---|
| MP3 128 kbps | 16 KB | 256 KB (16 s, the minimum) | 320 KB | 120 s | in the first request |
| MP3 320 kbps | 40 KB | 256 KB (6.4 s) | 800 KB | 120 s | in the first request |
| FLAC 16/44.1 | ~110 KB | ~440 KB | ~2.2 MB | 120 s | in the first request |
| WAV 16/44.1 | 172 KB | 689 KB | 3.4 MB | 120 s | in the first request |
| FLAC 24/96 | ~340 KB | ~1.4 MB | 4 MB (~12 s) | ~96 s | in the first request |
| WAV 24/96 | 563 KB | 2.2 MB | 4 MB (7.3 s) | 58 s | in the first request |
| FLAC 24/192 | ~690 KB | ~2.7 MB | 4 MB (~6 s) | ~48 s | in the first request |
| DSD64 | 689 KB | 2.7 MB | 4 MB (5.9 s) | 47.6 s | in the first request |
| DSD128 | 1.35 MB | 4 MB (3 s) | 4 MB (3 s) | 23.8 s | 1–2 requests |
| DSD256 | 2.7 MB | 4 MB (1.5 s) | 4 MB (1.5 s) | 11.9 s | 2–3 requests |
| DSD512 | 5.4 MB | 4 MB (0.74 s) | 4 MB (0.74 s) | 5.9 s | ~5 requests |

FLAC's rate depends on the music: these are typical values. The later request is shorter
while the goal is small: right after a start it is `min(20 s, 8 s)`.

## A live stream

A station of the site's radio (`.loas`) is one request without a range, as long as it plays:
the air comes as fast as it plays, so what is ahead is what was in when the sound started. It
has buffering of its own, `live` in the admin pages: it waits for a second by default,
whatever all types do (their `wait` may be off for clicking through a track; the air has no
seek). radiod gives a new listener the last 2.4 s of the air of a station it decodes already:
the sound starts at once, with them ahead. A pause closes the stream; playing again takes the
air from then.

## Whole files

```mermaid
flowchart LR
    A(["Start"]) --> B["One request: the whole file<br/>(kept: a replay downloads nothing)"]
    B --> C["Worklet: loads it, renders the sound"]
    C --> D(["A seek: inside the engine,<br/>nothing is downloaded"])
    B -. "MIDI" .-> SF["The engine asks for parts of the SoundFont<br/>(need → Range → give);<br/>the page keeps them for the next tracks"]
    SF -.-> C
```

Tracker modules (MOD, XM, S3M, IT), AY music (PT3 and the rest), TFC, SAA and MIDI are small,
and their songs jump back. None of the parameters above apply to them.

## On a quasar-sink device

The player sends the stream to the device (a Raspberry Pi, a Mac, a PC) through the browser
extension, or without it through quasar-sink on this computer. There are two ways to get the bytes
there: the "Files to the device" option in O → Output.

### "through the browser"

The download loop above runs on the page unchanged, with the same goal and the same 32 MB.
Each piece goes over the WebSocket to the device instead of to the worklet. On the device
the stream holds `prime` (3 s) before it is heard, as the worklet does.

### "downloads itself" (the default)

```mermaid
sequenceDiagram
    autonumber
    participant P as Page (player)
    participant X as Extension
    participant D as quasar-sink (device)
    participant S as Site
    P->>X: hello (the site)
    X->>D: hello
    D-->>P: fetch: true, version
    P->>S: first request (4 s): tags and cover
    S-->>P: bytes
    P->>D: data (these bytes)
    P->>S: POST /auth/link
    S-->>P: signed link (15 min)
    loop while the goal is not reached
        P->>D: fetch {from, to: up to 16 MB, pace}
        D->>S: GET (Range), the next piece's head opened ahead
        S-->>D: bytes (decoded on the device)
        D-->>P: got {n}
    end
    Note over P,D: The page only counts the bytes and decides when to ask.<br/>The device holds them: up to 128 MB ahead (its cap: 192 MB).
```

What changes against the browser:

- **Reserve in bytes:** 128 MB instead of 32 MB. These are the device's bytes, not the
  page's. For DSD512 that is 23.8 s instead of 5.9 s.
- **Request size:** up to 16 MB, not 4 MB. Each request costs a round trip and the server's
  start. At DSD512, 4 MB pieces arrived barely faster than they played.
- **Speed:** once 20 s are ahead (or half the full reserve, if that is less), the device
  downloads at 1.5 × the sound's rate (`pace`) rather than at the line's. At line speed the
  site's pages opened slowly while DSD512 played.
- **What the page still downloads itself:** the first request of a track (tags, cover), the
  head of a seek, the DSD tail, and everything if the device has no link or fails a request
  (then the page switches to "through the browser" for the track).

### On the device, down to the DAC

```mermaid
flowchart LR
    N["Network<br/>(fetch threads)"] --> Q["Stream: bytes not decoded yet<br/>up to 192 MB, pieces as they came;<br/>the decoder holds 8 MB of them<br/>(page: up to 32 MB / 128 MB)"]
    Q -- "after prime = 3 s<br/>(and after a stall)" --> A["Audio thread: decoder<br/>(audiocore, native)"]
    A --> R["Ring buffer<br/>~0.5 s"]
    R --> W["Writer thread<br/>(real-time priority)"]
    W --> DAC["DAC buffer<br/>(Pi I2S: 40 ms)"]
    A -. "analyzer sound<br/>(only while it is drawn)" .-> V["vis → page"]
```

The page's reserve (seconds of the stream ahead) covers a slow network. The ~0.5 s ring
covers the audio thread's own pauses (it also takes the network's messages and decodes).
The DAC's buffer is the hardware's. A stall on the network shows up in the device's log
(`звук снова через …`). An empty DAC shows up as `ЦАП опустел`.

### Per format on the device

| Stream | Request | Full reserve | Paced from |
|---|---|---|---|
| MP3, FLAC 16/44.1 | as in the browser (20 s, ≤ 16 MB) | 120 s | 20 s ahead |
| DSD64 | 13.5 MB (20 s) | 120 s | 20 s ahead |
| DSD256 | 16 MB (5.9 s) | 47.6 s | 20 s ahead |
| DSD512 | 16 MB (3 s) | 23.8 s | 11.9 s ahead |
