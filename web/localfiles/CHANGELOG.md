# Changelog

All notable changes to localfiles, a folder of the visitor's computer as a playlist.
Versions follow [Semantic Versioning](https://semver.org/). The version lives in one
place, `VERSION` in `localfiles.js`; CI checks that every change to the file raises it
and that this file starts with it.

## 0.10.0

- A folder's header: `▶` closed, `▼` open (were `▸` `▾`), in a span of their own (`lf-tri`,
  `lf-tri-h` / `lf-tri-v`) for the page to draw as its other triangles.

## 0.9.0

- Options `use` (a player there is already: a site that keeps it from page to page) and
  `made` (told the player this one made). A folder's list goes to that player beside the one
  it plays (`adopt`): the music goes on until a track of the folder is clicked; a list in place
  of one of this folder's files (another folder, "close") stops it, as before.
- Attached again (the page shown again without loading it): the last attach's listeners, file
  input and reading stop; its files stay readable while the player may play one of them, and
  are let go at the next folder shown.

## 0.8.0

- Opus in Ogg (`.opus`): in the list (column `OPUS`), played by the engine; the format, the
  tags (`OpusTags`) and the length (the last page less the pre-skip), as Ogg Vorbis.
- A chained Ogg file (another stream at its end): no length in the list rather than the
  last page's of another stream (the player guesses it from the bitrate).
- DST-compressed DSDIFF: the length from `FRTE` (not from the compressed size), and the
  tags after the `DSTI` index.
- PSG register dumps (`.psg`) are in the list (column `PSG`).
- `.ay` files (ZXAYEMUL) are in the list (column `AY`): the first song's title and the
  file's author.
- YM, VTX and AYC register dumps are in the list (VTX: the title and author), and Sound
  Tracker 1.x (`.st1`) and ASC Sound Master 0.x (`.as0`) modules.

## 0.7.0

- AAC (`.aac`, `.m4a`, `.m4b`, `.mp4`): in the list, played by the engine. ADTS: the
  profile, rate and channels from the first frame's header, the bitrate from the first 64
  frames, the length from it, the tags from an ID3v2 tag before the frames. MP4: the
  `moov` box wherever it is (only box headers are read before it): the length from
  `mvhd`, the rate and channels from the sample entry, the title, artist, album and year
  from iTunes' `ilst`.
- A file's link gets `data-duration` (seconds) once its length is read: the player knows
  from it how many bytes a few seconds of it are before the first byte comes.

## 0.6.0

- Ogg Vorbis (`.ogg`, `.oga`): in the list, played by the engine; the format and bitrate
  from the identification header, the title and artist from the Vorbis comment, the
  length from the last page's granule position (the head and the last 64 KB are read).

## 0.5.0

- DSD (`.dsf`, `.dff`): in the list, played by the engine; the format, length and bitrate
  from the head, the title and artist from the tags after the samples (DSF: ID3v2,
  DSDIFF: DIIN or an ID3 chunk); the samples are not read.

## 0.4.0

- E-Tracker music of the SAM Coupé (`.saa`): in the list, played by the engine; the length
  from the engine.
- TurboFM music (`.tfc`): in the list, played by the engine; the name and the author from
  its header, the length from the engine.
- PT1, STP, ST3, SQT and ASC files are listed (the list of playable files had only the
  older formats: such files did not show).
- ASC Sound Master (`.asc`): in the list, played by the engine; the name and the author
  of a KSA compilation from its header, the length from the engine.
- SQ-Tracker (`.sqt`, TurboSound too): in the list, played by the engine; the length
  from the engine.
- Pro Tracker 1 (`.pt1`): in the list, played by the engine; the name from its header,
  the length from the engine.
- Sound Tracker 3 (`.st3`): in the list, played by the engine; the name of a KSA
  compilation from its header, the length from the engine.
- Sound Tracker Pro (`.stp`): in the list, played by the engine; the name of a KSA
  compilation from its header, the length from the engine.
- WAV (`.wav`): in the list, played by the engine; its format, rate, bits, channels and
  length from the `fmt ` and `data` chunks (the samples not read), its tags from LIST
  INFO or an `id3 ` chunk.
- VGM (`.vgm`, `.vgz`): in the list, played by the engine; its length and chips from the
  header, its tags from GD3 (a `.vgz` unpacked in the worker).
- MIDI (`.mid`, `.midi`, `.kar`): in the list (played when the page gives SoundFonts);
  title and copyright from the first tracks, the length from the engine.

## 0.3.0

- A row's columns (date, length, bitrate or format, size) each a span of its own
  (`m-date`, `m-dur`, `m-col`, `m-size`), as on the site's pages: a phone shows the last two.
- The columns unpadded, each as wide as its longest value so far (`--w-date`, `--w-dur`,
  `--w-col`, `--w-size` on the list, as the site's pages set them): one space apart on a
  phone. A row keeps a blank column's place.

## 0.2.0

- Each file is given to the player itself (`TextPlayer.files`), to read it straight from
  the file: fetching its blob: URL fails in Chrome for a folder picked with the File
  System Access API; let go with the folder.
- FLAC: its tags from the Vorbis comment, its rate, bits, channels and length from
  STREAMINFO (a picture block is skipped, not read).

## 0.1.0

- A folder of the visitor's computer, read in the browser (nothing is uploaded): the File
  System Access API in Chromium browsers (the folder remembered in IndexedDB), else a
  folder input or a folder dropped on the page. "Another folder", "Close the folder"
  (stops, empties the list, forgets the folder); the page's notes hidden while a folder
  is open.
- A tree of folders, closed by default (a click or Enter; → ← with keynav), the folder's
  own files first; the tracks numbered and played in the tree's order, a closed folder
  opened when the player goes on into it.
- Tags and lengths as podscan reads them (ID3v2 or ID3v1 and the first MPEG frame of an
  MP3; a module's header, its length from the audiocore engine), in a Web Worker made
  from the module's own code, the rows updated in batches.
- Each file a `blob:` URL with its name after `#`, given to textplayer (`setLinks`).
