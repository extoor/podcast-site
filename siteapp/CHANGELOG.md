# Changelog

## 0.14.2 — 2026-12-28

- A list of Audius that does not answer at a scan (`429`, a fault, a timeout) is asked again, up to four times, as late as
  Audius asks (`Retry-After`, all requests wait then), three minutes a scan at most. Still silent, it stays on the site as it was
  the last time it answered, for a week at most (`build/audius.json`, a restart keeps it too); until now its folders went till the
  next scan and their files were marked as gone. The same with the playlists' list and the charts the artists are taken from. A
  list Audius no longer has (`404`) goes at once.
- Four requests to Audius at a time at a scan instead of eight.

## 0.14.1 — 2026-12-27

- The scan by the schedule is counted from the last full scan. Until now every change of the sections in the admin pages
  started the hours anew, so a site changed more often than that never scanned, and new files did not come up. The retries (a
  scan that failed, the radio without its stations) were put off the same way.

## 0.14.0 — 2026-12-27

- `GET /auth/cover/<id>`: a track's cover for the site's own pages, by the visitor's session — what another player plays on a
  quasar-sink is told by its number, and the player shows its picture. As the API's: to whoever may have the track.
- A cover is found by the number of any track of the album, not only of the one the picture is named after (the API too).

## 0.13.2 — 2026-12-27

- Libraries updated: tokio 1.54.2, rustls 0.23.49, aws-lc-rs 1.20.0 (aws-lc 5.16), getrandom 0.4.4. Nothing else changes.

## 0.13.1 — 2026-12-27

- Libraries updated: rusqlite 0.44 (reads the former SQLite file once), sha2 0.11, base64 0.23, getrandom 0.4, id3 1.17.6. One
  copy of each in the program now; nothing else changes.

## 0.13.0 — 2026-12-27

- A user chooses which sections stand in their lists: ticks in the profile (`/account`, «Sections»). One not needed is gone from
  the site's menu and from the app; it is a wish, not a right: its pages, files, the favourites and the history from it work as
  before, and nobody else is concerned. Kept with the user (`users.hidden`, the fifth step of the schema).
- The front page of one who has hidden its section leads to the first section of their list, except from that section's own
  pages (the way up).
- API: `sections` in `/api/v1/profile`, `POST /api/v1/profile/sections`; `/api/v1/sections` is without the hidden ones, so an
  older app does not show them either.

## 0.12.1 — 2026-12-26

- The database not answering the first try after the start is a warning in the log, not an error: a new pod asks before the
  network lets it out. It is an error if it does not answer the second try either, or goes away later.

## 0.12.0 — 2026-12-26

- Favourites: a signed-in user marks files and folders with a star in any list of the site; `/favourites/` lists them
  (`web/mine`, given by `--mine` or `$MINE_JS`; without it, or without sign-in, the site has none).
  Kept in the database by the lasting ids (tables `favourite_tracks`, `favourite_folders`, the third step of the
  schema), up to 5000 of each: a renamed or moved file stays marked, one that left the libraries is named and is back
  when the file is. A file of a section closed to the user since is neither listed nor named.
- Recent: the last 500 files a user listened to, when, where they were left and the list they were played from (table
  `listened`, the fourth step): `/recent/`, and an offer to go on over a section's lists. A user may clear the history or
  keep none (`users.history`).
- `/auth/favourites`, `/auth/recent` for the site's pages; `/api/v1/favourites`, `/api/v1/recent` for the app.
- What is somebody's favourite is never forgotten by the sweep of what is long gone from the catalog.

## 0.11.0 — 2026-12-26

- Every folder and file of the catalog has a lasting id in the database (UUID version 7; tables `folders` and `tracks`,
  the second step of the schema), for what users will keep: favourites, playlists. A renamed or moved file is known by
  its content (a hash of its size and of 64 KB from its middle, taken once per file by the scan), a replaced one by
  its place, a folder by most of its files. What is gone keeps its id and has it again when it comes back; Audius's
  tracks are forgotten 90 days after they left the lists.
- API: a track's `id` is the lasting one, a folder has an `id`. Covers' addresses with the ids of before work on. The
  pages' addresses, the playlists and Gopher are as they were.
- While the database is away the ids are those of the last catalog; new files have the id of their path until it is
  back, then the catalog is written again without a scan.

## 0.10.0 — 2026-12-26

- The database is PostgreSQL (`$DATABASE_URL`, needed for sign-in; tokio-postgres, all the SQL in `db`) instead of
  SQLite. TLS 1.3 with the server's certificate checked against its authority (`$DATABASE_CA`, read again for every new
  connection: it is renewed now and then); without TLS only by an explicit `sslmode=disable`. Four connections, every
  wait bounded, the limits kept by locks in the database.
- The SQLite file (`--db`) is taken over once, at the first start on an empty database: users, sessions, passkeys,
  the app's devices, sections, settings and the logs, under the same ids, all or nothing, the rows counted on both
  sides. The file is only read: it is the way back.
- While the database is away the open sections work, their files, Gopher, the player and the app without sign-in too:
  the sections with who sees them are kept in memory and in `sections.json` of the build folder. What depends on who
  asks answers 503 — not "signed out", not "not there": the phones stay signed in, nobody gets past a limit. Sections not
  known at all: nothing is shown (it used to be the presets, which are open).
- A change an administrator or a user makes that the database did not take is said to have failed; it was only logged.
- The daily copy beside the database and the copy before a schema change are gone: the server's backups are for that.

## 0.9.1 — 2026-12-26

- Phones whose sign-in has run out, and unused codes of the app's sign-in, go in the hourly sweep: until now only when
  somebody began a sign-in with a passkey, so an expired phone stayed in the profile's list (it could open nothing).
- Tests of everything the application relies on in its database, by its functions alone (`db/contract.rs`): the same
  tests are for the next database, PostgreSQL.

## 0.9.0 — 2026-12-23

- How the S3 servers do, measured where the site asks them (`store::stats`): the wait of every request for the first
  byte of its answer, how it ended, bytes, requests made again — by server, by purpose (listening, the scan,
  covers) and operation, never by file or user. `GET /metrics` on the checks' address gives it to Prometheus.
- The admin page "Storage" (5; the profile is 6 now): the median, p95 and the longest wait, the speed, failures and
  retries of each server, for an hour, a day or a week, with charts by uPlot 1.6.32 (`vendor/`, served by the site
  itself). The history is Prometheus' (`--prometheus`, `--metrics-namespace`): the application asks it, by queries of
  its own; no browser reaches it.

## 0.8.0 — 2026-12-23

- The libraries are read from S3 directly (the crate `store`): `--media`, `--modules`, `--ay` and `--library` take
  `<remote>:<bucket>/<path>` of rclone's configuration file (`--rclone-conf`, `$RCLONE_CONF`: a file, or a folder of
  them) as well as a folder. rclone's crypt over it is read too: names and bytes, every block checked by its seal.
- Their files are sent by the application itself (whole or a range), as they come: twenty listeners of DSD512 at once
  take the same 92 MB as none. A connection to the store that breaks is made again from the same byte, to the same
  version of the file. Files of folders still go through the web server (X-Accel-Redirect).
- `--files-socket`: the open sections' files for gopherd by a Unix socket in the volume both have; the Gopher server
  needs neither the libraries nor the store's keys.
- `$LIBRARIES`: a library a line (a path may have spaces).

## 0.7.0 — 2026-12-23

- The user's own profile in the API, for the site's app: `GET /api/v1/profile` — what `/account` shows (the
  nickname, the passkeys, the browsers and the apps signed in) — and its changes: the nickname, a passkey deleted,
  a browser or every browser signed out, another app revoked. A new passkey is still made on the site's page.
- A live station's text and picture (radiod 0.5.0): with how it comes in, `lib/live/<SId>.json`, and at
  `lib/live/<SId>/<name>`; the same in the API, `GET /api/v1/live/<SId>` and `…/<name>`. To whoever may have the
  station.

## 0.6.0 — 2026-12-22

- `GET /api/v1/soundfonts`: the SoundFonts the site's player offers for MIDI (`id`, `name`, `url`), for the app
  to play MIDI too.

## 0.5.0 — 2026-12-22

- `added` of every folder and podcast in the API: when its newest file came to the library (the file's own
  time, Unix seconds; `null` — not files of the libraries), to sort the albums by.
- The app's sign-in page has the passkey button also when the browser is signed in to the site already: it had
  only "continue as" and Google there.

## 0.4.0 — 2026-12-22

- Covers in the API: `cover` of every folder, podcast and track that may have one, and
  `GET /api/v1/covers/<id>` — the album's picture file next to the tracks (`cover`, `front`, `folder`, …,
  or the only picture there; for a disc's folder also in the album's), else the one inside the file (ID3 of
  MP3, DSF and DSDIFF, FLAC's PICTURE, MP4's `covr`). Read when asked for, three at once, 16 MB at most;
  nothing changes in the scan. An album of an added library has one cover for all its tracks. To whoever may
  have the track; not counted in the limits.

## 0.3.0 — 2026-12-22

- The site's app has a sign-in page of its own (`/app/allow/…`), in the app's look: Google or a passkey,
  or «continue» as who the browser is signed in as; then back to the app at once (a button for a browser
  that does not let a page open an app). It was a page inside the admin pages' frame, with their menu
  and the way to the site: easy to leave, and the way back to the app was lost.
- A sign-in with Google begun there ends in the app, not at a page of the site; given up or failed, it
  comes back to the same page, which says so. Only that page can begin one.
- «Sign in again» on the page of a failed sign-in no longer comes back to a step of the sign-in.

## 0.2.1 — 2026-12-21

- The app's sign-in page could not be sent: the site's CSP (nginx) had `form-action 'none'` on
  `/app/`. It now has its own policy: its form, and the redirect back to the site's apps by
  their own schemes (Chrome checks a form's redirect against `form-action` too); a test keeps
  the schemes there the same as the apps the site takes.

## 0.2.0 — 2026-12-21

- The API of the site's app (`/api/v1/`, docs/api.md): the sections, their folders and podcasts,
  the tracks a page of 500 at a time with their format, the player's buffering settings, the
  MilkDrop presets and how a live station comes in, by the same access rules as the pages (a
  hidden or foreign section is 404); `ETag` and 304 on every answer of the catalog, errors as
  `{"error": …}` with no details from inside; cookies are not read there (no CSRF), no CORS.
- The app signs in through the site in the phone's browser (`/app/allow/<app>/<challenge>/<state>`,
  RFC 8252, PKCE): the visitor allows it with a form of the site, the browser goes back to the app
  by its own scheme with a code good for 60 s, once, with the app's verifier only. Only the site's
  own apps (prod and beta) are taken.
- Its tokens are bound to a key of the phone (DPoP, RFC 9449, ES256): an access token for 10
  minutes, a refresh token for 30 days, replaced at every use; each request with a proof of the
  key for that request, good once. A refresh token used again after it was replaced (later than
  60 s, or by another key) revokes the device. Only hashes of the tokens are stored; at most 20
  devices a user, 600 requests a minute a device.
- Signed links to files for an app (`POST /api/v1/links`): `/sig/d<device>…`, made with the
  device's own key, checked as the user's own requests; they die with the device.
- The profile lists the user's apps with «revoke»; the sign-in log notes their sign-ins, sign-outs
  and a stolen refresh token.
- The paths `api`, `app`, `sig` and `milkdrop` are taken: no section can have them.

## 0.1.0

- The site application before this changelog: the pages from the catalog, sign-in (Google,
  passkeys), the admin pages, closed sections and their files, signed links for quasar-sink, Audius,
  the live radio.
