**English** | [Українська](README.uk.md) | [Русский](README.ru.md)

<p align="center"><picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/banner.svg">
  <img src="docs/banner-transparent.svg" alt="QUASAR RADIO" width="760">
</picture></p>

<p align="center">
  <a href="https://github.com/extoor/podcast-site/actions/workflows/ci.yml?query=branch%3Amain"><img src="https://github.com/extoor/podcast-site/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="https://github.com/extoor/podcast-site/actions/workflows/images.yml?query=branch%3Amain"><img src="https://github.com/extoor/podcast-site/actions/workflows/images.yml/badge.svg?branch=main" alt="Docker images"></a>
  <a href="https://github.com/extoor/podcast-site/actions/workflows/audit.yml?query=branch%3Amain"><img src="https://github.com/extoor/podcast-site/actions/workflows/audit.yml/badge.svg?branch=main" alt="Security audit"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/Rust-stable-orange?logo=rust" alt="Rust">
  <img src="https://img.shields.io/badge/protocols-Gopher%20%7C%20HTTPS-8a2be2" alt="Gopher | HTTPS">
</p>

A small catalog of podcasts and music served over two protocols at once, **Gopher** and **HTTP(S)**.
It is built from folders of files, on disk or in S3: podcasts (MP3), tracker modules (MOD, XM, S3M, IT), ZX
Spectrum music, albums (FLAC, DSD and more); besides them an online audio service and DAB+ radio. A scan makes menus,
pages and M3U8 playlists. A static site of them is enough for the open sections; with the site
application there are also sign-in, closed sections, favourites, the admin pages and an API.

- **Web:** retro pages drawn with text characters only (a pixel banner made of `█`,
  box-drawing frames, no images), a DOS-style audio player in the page, full keyboard
  control.
- **Gopher:** the same catalog as menus with the same banner; episodes and playlists
  (`.m3u`) are downloaded over Gopher. Menu text uses only characters of CP866, so it
  shows correctly in Gopher browsers on the ZX Spectrum.
- **Playlists:** M3U8 for every podcast, every folder and all episodes, for VLC,
  foobar2000, mpv and the like.
- **Signed in:** sections for chosen people, favourites, what was played and where it was left, the
  sections one does not need hidden.
- **Beyond the browser:** the sound bit for bit on a DAC through
  [quasar-sink](https://github.com/extoor/audiocore/tree/main/sink), and an Android app, Quasar Player, by the site's [API](docs/api.md).

## How it works

<a href="docs/architecture.svg"><img src="docs/architecture.svg" alt="How the site works: sources, build, serving, listening, delivery" width="100%"></a>

<sub>Click the picture to open it alone and zoom with the browser (it is vector, sharp at any size). The same in the cluster: [docs/cluster.svg](docs/cluster.svg).</sub>

One set of data, two outputs. The pages, menus and playlists are built at a scan, not per request. Without
the application the servers only read files; with it nginx asks siteapp about every page and
file, and siteapp sends the music.

| Part | What it does |
|------|--------------|
| [`podscan`](podscan/) | Scans the libraries. Reads only tags and headers (an MP3's ID3 tag and first MPEG frame, FLAC's STREAMINFO, DSD, WAV, Ogg, AAC, VGM, MIDI; the small modules and ZX files whole), and only of new and changed files. Without tags, artist and title are parsed from the file name. Writes `catalog.json` and the playlists. |
| [`store`](store/) | Where a library is: a folder, or S3 read directly (AWS signature v4, ranges, rclone's `crypt`), with counters of how the server does. |
| [`podcasts.toml`](podcasts.toml) | Rules that assign episodes to podcasts (shows): spellings of the album tag and file name prefixes. |
| [`sitegen`](sitegen/) | Builds the Gopher menus and the HTML pages from `catalog.json`. |
| [`siteapp`](siteapp/) | The site as an application (axum): builds the site as `sitegen --scan` does, again on a schedule and on SIGHUP, writes the pages to the site volume and answers nginx (`PAGES=app`): who may have a page or a file, the files from S3, sign-in (Google, passkeys), the admin pages, favourites and recent, the API, the online audio service and the radio. Its data is in PostgreSQL. |
| [`gopherd`](gopherd/) | Read-only Gopher server (Rust, tokio). |
| [`qlog`](qlog/) | Log lines of the programs above: UTC time, a sign (`·` news, `!` warning, `✗` error), the message; in colour, `NO_COLOR` turns it off. |
| [`nginx`](nginx/) | Web server config (nginx): pages, playlists, audio with Range requests (seeking), headers, limits. |
| [`caddy/Caddyfile`](caddy/Caddyfile) | The same on Caddy, as it was on 07.12.2026: no longer maintained or built, kept for a possible return. |
| [`web/textplayer`](web/textplayer/) | The DOS-style audio player; a standalone module with no dependencies, usable in other projects. |
| [`audiocore`](https://github.com/extoor/audiocore/tree/main/audiocore) | The player's audio engine (Rust → WebAssembly), gapless, files downloaded in chunks (the small ones of chips and modules whole): MP3, FLAC, WAV, DSD (DSF, DFF, DST), Ogg Vorbis and Opus, AAC (LC, HE-AAC v1 and v2); tracker modules (MOD, XM, S3M, IT, on xmrsplayer), AY music of the ZX Spectrum (PT3 and TurboSound, PT2, PT1, STC, ST3, ST1, STP, SQT, ASC, AS0, `.ay` with its Z80 code, the dumps PSG, YM, VTX, AYC), TFC, E-Tracker (SAA1099), VGM of the OPL chips, MIDI on a SoundFont; checked against reference decoders and players ([results](https://github.com/extoor/audiocore/blob/main/audiocore/RESULTS.md)); sitegen puts it on the site as `player/audiocore.<hash>.wasm`. (its own repository, [extoor/audiocore](https://github.com/extoor/audiocore)) |
| [`milkviz`](milkviz/) | A visualizer that plays MilkDrop presets (Rust → WebAssembly) for the player's panel; MilkDrop 1 and 2 presets (the shaders translated to GLSL), soft preset changes, our own presets; in the player as the plugin `M` (in its window, as the page's background or full screen, `Shift+M`). |
| [`quasar-sink`](https://github.com/extoor/audiocore/tree/main/sink) | The player's sound straight to a DAC, bit for bit (Rust; Linux, macOS, Windows): PCM at the source's rate and depth, DSD native or DoP; on this computer or on a Raspberry Pi in the network, chosen in the player's options ([how to set it up](docs/user/quasar-sink.md)). (its own repository, [extoor/audiocore](https://github.com/extoor/audiocore)) |
| [`radiod`](https://github.com/extoor/dab-radiod) | DAB+ radio: one ensemble from an RTL-SDR dongle behind `rtl_tcp`, every station as a live stream for the site's section «QUASAR / LIVE». (its own repository since 0.6.0, [extoor/dab-radiod](https://github.com/extoor/dab-radiod); [`radiod/`](radiod/) here is the copy of before) |
| [`web/keynav`](web/keynav/) | Keyboard navigation for the pages: ↑↓ to select, Enter to open or play, Backspace to go back. |
| [`web/mine`](web/mine/) | The user's own pages, favourites and recent (TypeScript, Svelte), built by Node.js into one script. |

Terms: a **podcast** is a show (e.g. Zebra), a **folder** is a directory in the media
library (e.g. KissFM). A folder can hold episodes of many podcasts.

## Addresses

The web and Gopher use the same paths:

| Path | Web | Gopher |
|------|-----|--------|
| `/` | index | root menu |
| `/podcast/<slug>/` | episodes of a podcast | menu |
| `/dir/<slug>/` | episodes of a folder | menu |
| `/trackers/…` | the same for tracker modules (MOD, XM, S3M, IT): a section of its own, switched under the banner (`MP3 \| TRACKER \| ZX \| LOCAL`) | the same, a link in the root menu |
| `/zx/…` | the same for ZX Spectrum (AY) music (PT3, TurboSound too, PT2, PT1, STC with its ST3 compilation and version 1.x ST1, STP, SQT, ASC (and 0.x AS0), PSG register dumps, `.ay` files with their own Z80 player, register dumps YM, VTX and AYC) TurboFM music (TFC: two YM2203) and the SAM Coupé's E-Tracker music (SAA: the SAA1099) | the same |
| `/local/` | a folder of the visitor's own computer, played in the browser (nothing is uploaded; Chrome and Edge remember it): [web/localfiles](web/localfiles/) | — |
| `/favourites/`, `/recent/` | a signed-in user's favourites, and what they played with the place it was left at (with the site application): [web/mine](web/mine/) | — |
| `/docs/` | help for listeners, drawn from [docs/user/](docs/user/README.md) | — |
| `/account`, `/admin` | the user's profile; the [admin pages](docs/admin.md) (with the site application) | — |
| `/api/v1/…` | the [API](docs/api.md) of the site's app (with the site application) | — |
| `/lang/en`, `uk`, `ru` | the language: every page has one URL in all three, shown in the language chosen with the switcher in its corner (kept in a cookie), else in the browser's, else in English (the switcher without scripts: `/lang/<code>` keeps it and comes back to the page; no URL of the site has a query); the old `/ru/…` and `/ua/…` lead to the same page | — |
| `/playlists/…` | M3U8, downloaded as a file | M3U8 (type 9) |
| `/media/<path>` | MP3 and modules (only `*.mp3`, `*.mod`, `*.xm`, `*.s3m`, `*.it`, `*.pt3`) | the same (type 9) |
| `/modules/<path>` | the same from the second library, the tracker modules (`--modules`, default `/media/trackers`) | the same (type 9) |
| `/ay/<path>` | the same from the third, ZX Spectrum (AY) music (`--ay`, default `/media/ay`) | the same (type 9) |
| `/lib/<id>/<path>` | the files of the added libraries (albums: FLAC, DSD, MP3; tracks of an online audio service: a redirect to its storage, the browser fetches the media itself, their pictures come through the application; `lib/live/<SId>.loas` — a DAB+ station live from radiod, streamed through the application) through the application, only to those who see their section (else 404, signed out 401) | — |
| `/<section>/search/<words>/` | a search of the online audio service's tracks, in the section that has them (its page has the box; the words are part of the path, the page is made when asked for) | — |

The pages, the player's files and the playlists are built with gzip copies next to them
(`<file>.gz`); nginx sends those as they are (`gzip_static`) instead of compressing
every response.

## Running it

Development happens in the dev container (`.devcontainer/`, Rust image, with its own
Docker for nginx); it publishes ports 7070 (Gopher) and 8080 (HTTP) on the host. The audio
libraries are rclone mounts on the host (`/media/podcasts`, `/media/trackers`,
`/media/ay`), read-only in the container: how to set them up as systemd user units, and the whole environment, is
in [docs/dev.md](docs/dev.md).

```bash
# 1. scan the library; the base URL goes into the playlists
cargo run --release -p podscan -- --base-url http://<host>:8080

# 2. build menus and pages; the Gopher host and port go into every menu line
cargo run --release -p sitegen -- --gopher-host <host> --gopher-port 7070

# 3. servers
cargo run --release -p gopherd -- --listen 0.0.0.0:7070
docker run --rm --network host -e SITE_ADDRESS=:8080 -e BUILD_DIR="$PWD/build" \
  -v "$PWD/build:$PWD/build:ro" -v /media:/media:ro -v "$PWD/nginx:/etc/nginx/site:ro" \
  nginx:alpine sh /etc/nginx/site/entrypoint.sh
```

Then open `http://<host>:8080/` in a browser and `gopher://<host>:7070/` in a Gopher
client (or `curl gopher://<host>:7070/1/`). Each tool prints its options with `--help`.

nginx takes its settings from the environment (`SITE_ADDRESS`, `BUILD_DIR`, `MEDIA_DIR`,
`MODULES_DIR`, `AY_DIR` and the rest: [docs/dev.md](docs/dev.md)); it speaks plain HTTP,
TLS is for whatever is in front (the Ingress in Kubernetes).

## Container images

Production runs in Kubernetes (the dev server only develops). `docker/Dockerfile` builds
three images, each for `linux/amd64` and `linux/arm64` under one tag:

| Target | What it is | Runs as |
|--------|------------|---------|
| `generator` | `sitegen --scan`: scan the library and build the site in one command; also `siteapp`, the site as an application | CronJob; `siteapp` a Deployment (`app.enabled`) |
| `gopherd` | the Gopher server | Deployment |
| `web-nginx` | nginx with `nginx/`, plain HTTP on 8080 (TLS at the Ingress) | Deployment |

```bash
docker buildx build --pull --platform linux/amd64,linux/arm64 -f docker/Dockerfile \
  --target gopherd -t <registry>/podcast-site/gopherd:<tag> --push .
```

All images are rootless: they run as UID/GID 65532 (numeric, so Kubernetes' `runAsNonRoot`
can verify it), need no capabilities and no writable root filesystem. The `web-nginx`
image takes the newest nginx mainline at build time (`nginx:alpine` with `--pull`; CI
rebuilds it weekly). The Dockerfile still has the Caddy target `web` (Caddy with
`caddy/Caddyfile`), which nothing builds since 07.12.2026.

The Rust binaries are cross-compiled on the build machine's own architecture into static
musl executables with `cargo-zigbuild` (Zig compiles and links the C parts, siteapp's
SQLite and TLS crypto, for both targets; Zig and cargo-zigbuild are pinned by sha256), so
there is no emulation. The programs bring their own memory allocator (dlmalloc, in Rust),
not the libc's: the musl Zig links kept 2.5 times the memory on a scan. Our images are
`distroless/static:nonroot`: no shell, a non-root user, a few megabytes. The generator is
configured by `PODCAST_BASE_URL`, `GOPHER_HOST`, `GOPHER_PORT`; `gopherd --check <addr>`
is its health check.

## Kubernetes

The Helm chart `deploy/helm/podcast-site` deploys everything: the site application (or, for a static
site, a generator as a CronJob), nginx behind Traefik with a cert-manager certificate, gopherd on its
own address (Multus), the SoundFonts and MilkDrop's presets, all rootless under Pod Security
"restricted". The libraries are read straight from S3 (rclone's crypt too); PostgreSQL, for sign-in, is
yours to make (CloudNativePG in the guide). It installs with Helm or ArgoCD.

- Step by step (values outside git, the Secret with rclone.conf, install, network, updates, ArgoCD):
  [docs/deploy.md](docs/deploy.md).
- The admin pages (users, sign-in log, sections, player, keys): [docs/admin.md](docs/admin.md).
- How the player downloads and buffers, with diagrams per format and for quasar-sink: [docs/buffering.md](docs/buffering.md).
- Help for listeners (quasar-sink and its extension on each system, the player's keys, modes and options, the site): [docs/user/](docs/user/README.md); sitegen draws the same files as the site's pages `/docs/` (linked at the bottom of every page).
- When something doesn't work: [docs/troubleshooting.md](docs/troubleshooting.md).

## Continuous integration

GitHub Actions (`.github/workflows/`):

- `ci.yml` on every push and pull request: `cargo fmt`, `clippy -D warnings`, tests,
  `cargo audit`, `cargo deny`, the inlined JavaScript modules, the nginx configuration with the newest nginx (static pages and the site
  application), gitleaks over the whole history (no secrets in this public repository), and
  the Helm chart (`helm lint`, kubeconform with the cert-manager and Traefik schemas).
- `radiod.yml`: the image of [radiod](radiod/README.md) (DAB+ radio), `ghcr.io/<owner>/<repo>/radiod`,
  only when it or the workspace changes: a change to the site does not restart the receiver.
- `images.yml`: the three images for amd64 + arm64, pushed to
  `ghcr.io/<owner>/<repo>/{generator,gopherd,web-nginx}` from `main` and `v*` tags (pull requests
  only build them); a weekly run rebuilds them with the newest nginx and base images.
  A push to `main` that changes only docs, the chart or `deploy/` builds nothing, so the
  running site is left alone. The last commit that changed the images' sources goes in as
  `GIT_COMMIT` and is the site's version: `rev <short hash>` at the
  bottom of every page (a link to the commit) and in the Gopher root menu. A local build
  takes it from git (`-dirty` with uncommitted changes). Under it is the time the catalog
  was built (`DD.MM.YYYY HH:MM`), in the visitor's own time zone (UTC without JS).
- `milkdrop.yml` on a tag `milkdrop-<n>`: the MilkDrop plugin's preset and texture archives,
  published as a release only if their sums are the chart's (`milkdrop.archives`).
- `packages.yml`, called by the workflows that build and every day by `audit.yml`: every package of
  the lock files goes through [Socket Firewall Free](https://github.com/SocketDev/sfw-free) first, which
  refuses a version known as malware; nothing is built until it passes.
- Dependabot keeps the actions, crates and base images up to date: a version is taken when it is a
  week old, a fix of a known vulnerability at once.

## Security

- `gopherd` validates every selector before touching the disk (no `..`, hidden
  files, absolute paths, NUL or control bytes), resolves every path including symlinks
  and serves it only if it stays inside its root. Request length, read and write
  timeouts and the number of connections are limited. It only reads files. Behind a
  proxy it takes the client's address from a PROXY protocol header (v1, v2) only from the
  proxy's own addresses (`--proxy-from`): from them the header is required, size- and
  time-limited; from anyone else it is never looked for.
  Attacks are covered by integration tests (`gopherd/tests/server.rs`).
- nginx serves only audio files from the media libraries (modules always as
  `application/octet-stream`, never by their contents) and sends a Content Security Policy
  that allows only the site's own files (the fonts too: no CDN): no inline script runs (a
  page's data is a JSON block read by the site's script), only styles may be inline. The visitor's address (`X-Real-IP`) is believed only from trusted proxies
  (`TRUSTED_PROXIES`, in the chart `web.trustedProxies`, default `private_ranges`) and
  goes first in the access log line. The log is in the Combined Log Format. Every setting
  is checked before it goes into the configuration (`nginx/entrypoint.sh`); the `Server`
  header says `nginx` without a version (nginx can't drop it).
- Requests are limited per visitor's address (`limit_req`): 600 a minute
  in all and 20 a minute to sign in, the app's ([API](docs/api.md)) too (`RATE_LIMIT`, `RATE_LIMIT_SIGN_IN`; in the chart
  `web.rateLimit`), past them 429. It stops one client hammering the site or guessing
  sign-ins, not a flood of traffic: that is for the network in front.
- Health checks have their own endpoints, reachable only from Kubernetes: nginx answers
  `GET /health` on port 8081, which is in neither the Service nor the Ingress (200 once the
  site is built, 503 before); gopherd answers the `/health` selector (with the root menu)
  only from the pod's loopback address, where its exec probes come from, and for anyone else
  it's a missing path. The checks are not logged; `web.logProbes` and `gopher.logProbes`
  in the chart turn that on.
- Everything taken from tags and file names is escaped in HTML and cleaned of tabs
  and line breaks in Gopher menus.
- No `unsafe` code; `cargo audit` and `cargo deny` run before every commit.

## Status

Working, in production: the web over HTTPS and Gopher on port 70 of its own address, in Kubernetes;
the site application with sign-in, closed sections, favourites, recent and the admin pages; the libraries
from S3, an online audio service, DAB+ radio; the player with its own engine, MilkDrop and quasar-sink; the API and the
Android app.

## License

[MIT](LICENSE).
