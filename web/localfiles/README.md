**English** | [Українська](README.uk.md) | [Русский](README.ru.md)

# localfiles

A folder of the visitor's own computer as a playlist for the [text player](../textplayer/):
the site's `local/` section. The folder is read in the browser; nothing is uploaded.

- **Picking a folder.** In Chromium browsers (Chrome, Edge, Opera) through the File System
  Access API: the folder is remembered (IndexedDB keeps its handle), and the next visit
  opens it at once, or after one click if the browser asks again. Elsewhere (Firefox,
  Safari) a folder input or a folder dropped on the page, on each visit. "Another folder"
  opens a new one any time; "Close the folder" stops the player, empties the list and
  forgets the folder (the next visit doesn't open it). The page's notes (`hints`) are
  hidden while a folder is open.
- **The list**: every playable file of the folder and its subfolders (MP3, FLAC, WAV, DSF, DFF, OGG, OPUS, AAC, MOD, XM,
  S3M, IT, PT3/TS, PT2, PT1, STC, ST3, ST1, STP, SQT, ASC, AS0, PSG, AY, YM, VTX, AYC, TFC, SAA, VGM/VGZ, MIDI) as a tree: at each level the folder's own files first, then
  its subfolders, each a closed header (`▸ NAME/ (tracks)`) that a click or Enter opens
  (`▾`), → and ← with [keynav](../keynav/keynav.js) (it moves only through what is
  shown). The tracks are numbered and played in the tree's order; a closed folder opens
  when the player goes on into it. The rows look like the site's own lists.
- **Tags and lengths**, read as the site's scanner (podscan) reads them: an MP3's ID3v2
  (or ID3v1) and its first MPEG frame (Xing/Info, VBRI, or the size for a constant
  bitrate), only the head and the tail of the file; a module's title and channels from
  its header, its length from the player's own engine (audiocore, when the page gives
  it: the same code that plays it). A title tag without an artist tag counts for
  nothing, as on the site. All this runs in a Web Worker made from the module's own
  code, so a folder of thousands of files never holds up the page or the player; the
  rows are updated in batches a few times a second (where no worker starts: on the page,
  a file at a time).
- **Playing**: each file becomes a `blob:` URL with its name after `#` (the player knows
  the kind from it; a fetch leaves that part out). The player reads such a file by
  slices, not by Range requests (not every browser takes them on `blob:`); without the
  engine `<audio>` plays it. The page's CSP must allow `blob:` in `connect-src`,
  `media-src` and `worker-src`.

No dependencies. MIT License. The file may be inlined into a page: it never contains a
closing script tag.

## Usage

```html
<button id="lf-pick"></button> <button id="lf-other"></button> <button id="lf-close"></button>
<span id="lf-status"></span> <p class="lf-note">…</p>
<ol class="episodes"></ol>
<!-- textplayer.js, localfiles.js, keynav.js -->
<script>
  LocalFiles.attach({
    list: "ol.episodes", pick: "#lf-pick", other: "#lf-other", close: "#lf-close",
    hints: ".lf-note", status: "#lf-status",
    text: { open: "[ Open a folder ]", reopen: "[ Open {name} ]", other: "[ Another folder ]",
            reading: "reading {n} of {of}…", found: "{n} tracks",
            none: "No music in this folder.", denied: "The browser did not let the page read the folder." },
    player: { lang: "en", engine: { wasm: "…", worklet: "…", silence: "…" } },
  });
  KeyNav.attach({ items: "ol.episodes a[data-file], ol.episodes a.lf-dir" });
</script>
```

`player` is what `TextPlayer.attach` takes (but `links`): the player is attached to the
first list and given each next one (`setLinks`). `use` — a player there is already (a
site that keeps it from page to page, see textplayer's `adopt`): the folder's list goes to
it beside the one it plays, the music going on until a track of the folder is clicked;
`made(player)` is told the player localfiles made. Attached again (the page shown again
without loading it), the last attach stops: its listeners, file input and reading; its
files stay readable while the player may play one, let go at the next folder shown.
`drop` (default: the whole page) is where a folder can be dropped; while one is dragged
over it, it has the class `lf-drop`. A folder's header shows `▶` (closed) or `▼` (open) in a
`<span class="lf-tri lf-tri-h">` / `lf-tri-v` for the page to draw as its other triangles.
