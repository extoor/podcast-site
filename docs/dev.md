**English** | [Українська](dev.uk.md) | [Русский](dev.ru.md)

# The development environment

Development happens in a dev container (`.devcontainer/`) on a Linux host, reached from
VS Code over Remote-SSH. The host mounts the audio libraries with rclone; the container
sees them read-only and runs the generator and both servers. Production runs in
Kubernetes ([deploy.md](deploy.md)); the host only develops.

## What the container has

- the Rust image (`mcr.microsoft.com/devcontainers/rust`), with the musl targets and
  `wasm32-unknown-unknown`, `cargo-audit` and `cargo-deny`;
- Caddy from its official repository, for the phone-sized preview below (the site itself runs on
  nginx; the log and rate-limit plugins are added with `caddy add-package` for the old
  `caddy/Caddyfile`);
- Chromium, Node.js, GPG (checks the commits signed before 24.12.2026), the GitHub CLI;
- gitleaks (the history before a push) and GoReleaser (releases are checked here before the
  tag), pinned release downloads with their sha256;
- for the MilkDrop visualizer: glslang (checks the shaders translated to GLSL), ImageMagick
  and unzip (the texture archive, `utils/milkviz-textures.sh`), cmake, the EGL and GL
  headers, glm and ffmpeg (the check against a reference, `utils/milkviz-ref.sh`);
- for the audio engine's check against reference players (`utils/audiocore-results.sh`):
  ffmpeg, mpv and FluidSynth with its General MIDI SoundFont (zxtune123, the reference of the
  chip formats, is built by hand into `build/zxtune/`: without it those parts are skipped);
- Docker of its own (docker-in-docker), for building the images with `docker buildx`;
- for the site's app (Quasar Player, its own repository): JDK 21, fonttools (the app's
  font subsets), the Android SDK in `/opt/android-sdk` (a volume of its own, kept over a rebuild),
  the NDK of the version the app names (from its clone beside this one), the emulator with Android 37.2
  (Google APIs, x86_64) and its test device `quasar-test` — `.devcontainer/android.sh`. The
  emulator runs with KVM (an ACL on `/dev/kvm` for the container's user), without a window:
  `emulator -avd quasar-test -no-window -no-audio -no-snapshot -no-metrics -gpu swangle_indirect`,
  then `adb` (with the default SwiftShader the app's screenshots stay black). The
  Android CLI (`android`, behind `sdkmanager`) sends usage data unless it gets `--no-metrics`:
  `android` in `/usr/local/bin` adds it. The tools are on `PATH` of every shell
  (`/etc/profile.d/android-sdk.sh`, read by `/etc/zsh/zshenv` too).
  Stop the emulator when done (`adb emu kill`): it keeps several cores busy.

`.devcontainer/post-create.sh` installs all that. Ports 7070 (Gopher) and 8080 (HTTP)
are published on the host as well, for clients in the LAN.

## The audio libraries on the host

Three libraries, each an rclone mount, read-only:

| Mount point | What | The site serves it as | Section |
|-------------|------|-----------------------|---------|
| `/media/podcasts` | podcasts (MP3) | `/media/…` | MP3 |
| `/media/trackers` | tracker modules (MOD, XM, S3M, IT) | `/modules/…` | TRACKER |
| `/media/ay` | ZX Spectrum (AY) music (PT3) | `/ay/…` | ZX |

Each top-level folder of a library is a folder on the site (in the module and AY
libraries, an artist); files lie right in it, subfolders are skipped. A library that is
not there is left out.

They run as systemd **user** units: no root, and with lingering they start at boot
without anyone logged in. Below `<remote>` is your rclone remote (with `crypt`, the
encrypted one) and `<path/...>` the paths in it; the rclone configuration is your user's
`~/.config/rclone/rclone.conf`.

### Once: FUSE and the mount points

`--allow-other` (needed: the container runs as another user) is allowed to ordinary users
only through `/etc/fuse.conf`; the mount points must be yours:

```sh
grep -q '^user_allow_other' /etc/fuse.conf || echo user_allow_other | sudo tee -a /etc/fuse.conf
sudo mkdir -p /media/podcasts /media/trackers /media/ay
sudo chown "$USER": /media/podcasts /media/trackers /media/ay
command -v rclone fusermount3 fusermount
```

The last command shows where `rclone` and `fusermount` are; the units below use
`/usr/bin/rclone` and `/usr/bin/fusermount3`.

### The units

One per library, in `~/.config/systemd/user/` (the same three lines differ: the name, the
remote path, the mount point):

```sh
mkdir -p ~/.config/systemd/user

cat > ~/.config/systemd/user/rclone-podcasts.service <<'EOF'
[Unit]
Description=rclone mount: podcasts -> /media/podcasts

[Service]
Type=notify
ExecStart=/usr/bin/rclone mount <remote>:<path/to/podcasts> /media/podcasts --read-only --allow-other --vfs-cache-mode off --dir-cache-time 5m
ExecStop=/usr/bin/fusermount3 -uz /media/podcasts
Restart=always
RestartSec=15

[Install]
WantedBy=default.target
EOF

cat > ~/.config/systemd/user/rclone-trackers.service <<'EOF'
[Unit]
Description=rclone mount: tracker modules -> /media/trackers

[Service]
Type=notify
ExecStart=/usr/bin/rclone mount <remote>:<path/to/trackers> /media/trackers --read-only --allow-other --vfs-cache-mode off --dir-cache-time 5m
ExecStop=/usr/bin/fusermount3 -uz /media/trackers
Restart=always
RestartSec=15

[Install]
WantedBy=default.target
EOF

cat > ~/.config/systemd/user/rclone-ay.service <<'EOF'
[Unit]
Description=rclone mount: ZX Spectrum music -> /media/ay

[Service]
Type=notify
ExecStart=/usr/bin/rclone mount <remote>:<path/to/ay> /media/ay --read-only --allow-other --vfs-cache-mode off --dir-cache-time 5m
ExecStop=/usr/bin/fusermount3 -uz /media/ay
Restart=always
RestartSec=15

[Install]
WantedBy=default.target
EOF
```

Then start them, and let them start at boot without a login:

```sh
systemctl --user daemon-reload
systemctl --user enable --now rclone-podcasts rclone-trackers rclone-ay
sudo loginctl enable-linger "$USER"
```

Switching from mounts made by hand (`rclone mount ... --daemon`) or by system units:
unmount those first (`fusermount3 -uz <mount point>`; `sudo systemctl disable --now
<unit>`), or the new ones can't take the directories.

Check:

```sh
systemctl --user status rclone-podcasts rclone-trackers rclone-ay --no-pager
mount | grep rclone
```

Notes:

- `--vfs-cache-mode off`: nothing is cached on disk (with `--read-only` there is nothing
  to write anyway), as in the cluster; directory listings stay in memory for
  `--dir-cache-time`, so a new file shows up within five minutes.
- User units can't wait for the network (`network-online.target` is the system
  manager's): if it is not up yet at boot, rclone fails and starts again 15 s later.
- `Restart=always`, not `on-failure`: an rclone mount that is unmounted from outside
  exits with status 0, which systemd does not count as a failure; `systemctl --user
  stop` still stops it for good.
- Without lingering (`loginctl show-user "$USER" -p Linger`) the user's units stop when
  the last session ends: the mounts vanish when you log out.

### Or straight from S3

As in the cluster, the programs read a library from S3 themselves, without a mount: give its
place as rclone writes it, and the configuration with its remote:

```sh
cargo run --release -p siteapp -- --scan --rclone-conf deploy/local/rclone.conf \
  --media "<remote>:<bucket>/<path>" --library "albums=<remote>:<bucket>/<path>" …
```

(podscan and `sitegen --scan` take the same.) The files of such a library are sent by siteapp, so
it needs `PAGES=app`; gopherd takes them from siteapp too: `--files-socket build/run/files.sock`
there, `--files build/run/files.sock` here. `utils/store-check.sh` checks that reading against
rclone itself, on S3 servers of this machine.

### More libraries

Album libraries (`--library`, under “Running the site”) are mounted the same way: one more
unit each, with its own `<remote>:<path>` (any remote: with `crypt` or a plain S3 one) and its
own mount point under `/media`, say `/media/<id>` (`mkdir` and `chown` as above). The
container sees it through the same `/media` bind, without a rebuild; the site gets it with
`--library <id>=/media/<id>`. Which libraries and remotes a server has is not written in the
repository: keep that list in `deploy/local/`.

## The mounts in the container

`.devcontainer/devcontainer.json` binds the host's whole `/media` read-only with
`bind-propagation=rslave`: every library under it is seen, and a mount made on the host
after the container started shows up in it too. `/media` must exist when the container
starts (the step above makes it). After changing `devcontainer.json`, rebuild the container (Dev
Containers: Rebuild Container); the work tree is not lost.

## Commit signing

Commits and tags are signed with an SSH key of the container's own, so nothing on your computer
is needed for it. `.devcontainer/signing.sh` (run by `post-create.sh`) makes the key once,
`~/.config/gh/git-signing` — in the volume that keeps the `gh` login, so it outlives a rebuild —
and sets git up in this repository, the engine's and the app's, if they are cloned; after cloning
one later, run it again.

A new key is shown once: add it on GitHub, **Settings › SSH and GPG keys › New SSH key**, type
**Signing Key** (not Authentication: it opens nothing). Until then its commits are Unverified.

The key has no passphrase: whoever gets into the container can sign with it, as they can push
with the `gh` token there. Lost or doubtful: delete it on GitHub and in the volume, run the
script again.

Check: `git log -1 --show-signature`. Commits before 24.12.2026 are signed with the GPG key
`.devcontainer/signing-key.asc` (`post-create.sh` imports it).

## New packages

A poisoned version of a package is usually found out and withdrawn within days, so a version is
taken here when it is a week old: `post-create.sh` writes `global-min-publish-age` into cargo's
home, for all the repositories in the container (cargo 1.100 or newer). `cargo add` and `cargo update` say which
newer versions they left out; what is in `Cargo.lock` already is taken as it is. A fix that can't
wait a week, one crate at a time:

```sh
CARGO_REGISTRY_GLOBAL_MIN_PUBLISH_AGE=0 cargo update <crate> --precise <version>
```

An npm project needs `package-lock.json` and an `.npmrc` with `ignore-scripts=true` and
`min-release-age=7` beside its `package.json`: CI (`.github/workflows/packages.yml`) refuses it
without them. There every package also goes through Socket Firewall Free; it is a closed
program, so it is not in the container, beside the keys.

## A second dev server

Nothing ties the environment to one host: a second server (a spare one, or a move) is the
same setup again.

1. On the new host: Docker (the container is privileged: it runs a Docker of its own), the
   steps of “The audio libraries on the host” and “Commit signing”. Copy `rclone.conf` and
   the units from the old host with `scp`, never through git: the configuration holds the
   `crypt` keys.
2. Clone the repository, and beside it (the same parent folder) the engine's,
   `git clone https://github.com/extoor/audiocore.git` — the container mounts it as
   `/workspaces/audiocore` and does not start without it; the same for the site's app (a private
   repository: a folder `quasar-player` there is enough, the container clones it with its own
   `gh` login), mounted as `/workspaces/quasar-player`; then reopen it in the container (VS Code over Remote-SSH, then
   “Dev Containers: Reopen in Container”).
3. Copy by hand what git does not carry: `deploy/local/`, and the container's named volumes
   if you need them: `podcast-site-claude` (Claude Code's settings and memory) —
   `docker run --rm -v podcast-site-claude:/v -v "$PWD":/out alpine tar czf /out/claude.tgz -C /v .`
   on the old host, `docker volume create podcast-site-claude` and the same with
   `tar xzf /out/claude.tgz -C /v` on the new one; `podcast-site-gh` is simpler to redo
   (`gh auth login`), `podcast-site-cargo` is only a cache.
4. `build/` rebuilds itself: the site (above), the reference for milkviz
   (`utils/milkviz-ref.sh build`), the test textures and presets (`utils/README.md`).

Two working copies meet only through GitHub: push before moving to the other host, fetch
there. Ports 7070 and 8080 are published on the host: on a host with a public address,
close them from outside (Docker bypasses ufw: a rule in the `DOCKER-USER` chain), or remove
`appPort` from `devcontainer.json` and use VS Code's port forwarding.

## Running the site

```sh
cargo build --release -p audiocore --target wasm32-unknown-unknown
cargo run --release -p sitegen -- --scan --base-url http://<host>:8080 \
  --gopher-host <host> --engine target/wasm32-unknown-unknown/release/audiocore.wasm
cargo run --release -p gopherd -- --listen 0.0.0.0:7070
docker run --rm --network host -u 65532:65532 --read-only --tmpfs /tmp \
  -e SITE_ADDRESS=:8080 -e HEALTH_ADDRESS=127.0.0.1:8081 -e BUILD_DIR="$PWD/build" \
  -v "$PWD/build:$PWD/build:ro" -v /media:/media:ro -v "$PWD/nginx:/etc/nginx/site:ro" \
  nginx:alpine sh /etc/nginx/site/entrypoint.sh
```

nginx (the `web-nginx` image's, `nginx/`) runs in Docker with the host's network (the dev
container's own Docker), the build folder, the libraries and `nginx/` mounted read-only,
as the image runs it: UID 65532, a read-only root. Its settings are in the environment
(`nginx/entrypoint.sh` checks each): `SITE_ADDRESS`, `HEALTH_ADDRESS`, `BUILD_DIR`,
`MEDIA_DIR`, `MODULES_DIR`, `AY_DIR`, `SOUNDFONTS_DIR`, `MILKDROP_DIR`, `LIBRARIES_DIR`, `PAGES`,
`APP_UPSTREAM`, `MEDIA_SOURCES`, `TRUSTED_PROXIES`, `RATE_LIMIT`, `RATE_LIMIT_SIGN_IN`,
`LOG_PROBES`. Changed files of `nginx/` take a restart of the container.

`sitegen --scan` scans all three libraries (`--media`, `--modules`, `--ay` move them) and
builds the site into `build/`; `--engine` puts the player's WebAssembly engine on it
(without it MP3 plays through `<audio>`, and modules not at all). Rebuild the engine
whenever `audiocore` or the worklet changes. gopherd and nginx take the same defaults
(`/media/podcasts`, `/media/trackers`, `/media/ay`). `--library <id>=<dir>` (repeatable,
or lines `<id>=<dir>` in `$LIBRARIES`) adds a library of albums (MP3, FLAC, DSF, DFF, and whatever else the engine plays: WAV,
Ogg Vorbis and Opus, AAC and M4A, VGM, MIDI, modules, ZX music): a folder
with files is an album, `CD1`/`Disc 2` folders are its discs, a folder of folders is an
artist; its files are at `/lib/<id>/…` and only in sections that name it (admin pages).
siteapp's `--audius <app name>` (or `$AUDIUS_APP_NAME`) adds Audius as the library
`audius`: its charts, genres, playlists and artists as folders at every scan, a search
on its section's page, its tracks checked by the application (`/lib/audius/<id>.mp3`)
and fetched by the browser from Audius's storage — run nginx with
`MEDIA_SOURCES='https://*.r2.cloudflarestorage.com'`, or the pages' CSP stops the player.
`--live <radiod>` (or `$LIVE_URL`; `http://<host>:<port>` of `radiod serve`) adds the radio
as the library `live`: at every scan the ensemble's DAB+ stations as one folder (radiod not
answering, or no stations yet: none, and the next scan in 2 minutes), a station an episode
`lib/live/<SId>.loas` that the application streams on from radiod as it comes, to those who
see its section (`live/`, «QUASAR / LIVE», made closed after the first scan). Without the
dongle, `radiod serve` takes a recording through `utils/rtl-replay.py` (`utils/README.md`);
`node utils/player-test.mjs <folder> --live http://<host>:8090` lists the stations on the
player's test page.
A scan reads only new and changed files (size and time of change): the rest comes from
`build/scan-cache.json`; delete it to read everything again. A library found empty though
the cache has files of it, most of its files unreadable or its folder unreachable (not
missing: a broken mount) stop the scan, the last build and cache kept; `--allow-empty`
(podscan, sitegen, siteapp; the admin's Rescan) takes such a library as it is.

With sign-in, siteapp gives every folder and file a lasting id in its database (tables `folders`, `tracks`;
`siteapp/src/db/catalog.rs`): after each scan a file is known by its path and content, else by its content alone
(moved, renamed), else by its path alone (replaced). The content is told by a print, a hash of the size and of 64 KB
from the middle: a request or two per file, once (the first scan of 0.11 takes them all). What is gone keeps its row and
is itself again when it comes back. The ids are in `catalog.json` too: without the database the site knows those it
had, new files get theirs when it is back.

The favourites' page (`web/favourites`, TypeScript and Svelte) is built by Node.js: `npm ci && npm run build` in its folder,
then siteapp with `--favourites web/favourites/dist/favourites.js` (or `$FAVOURITES_JS`) and sign-in; without it the site has no
favourites. In the image a stage of `docker/Dockerfile` builds it; Node.js itself is not in the image.

`--milkdrop <milkviz.wasm>` (with `--engine`; or `$MILKDROP_WASM`) puts the player's
MilkDrop plugin on the site: its script, engine, starter list and our own presets; the
preset packs and textures come from nginx's `MILKDROP_DIR` (folders `original/`, `cream/`,
`textures/` — the release archives unpacked, as the chart's Job does it).

The site as an application instead of the static pages: `cargo run --release -p siteapp -- --scan
--base-url http://<host>:8080 --gopher-host <host> --engine <wasm>` takes sitegen's options
plus `--listen` (default `127.0.0.1:8082`), `--health` (`127.0.0.1:8083`, `GET /health`)
and `--rescan <hours>` (6; 0: only on start); `kill -HUP` rebuilds at once. It writes the
pages into the build folder, as sitegen does; nginx hands it the pages, sign-in and the
admin pages with `-e PAGES=app` (`APP_UPSTREAM`, default `127.0.0.1:8082`). What the
application lets through goes by `X-Accel-Redirect` to an internal path (`/_site/…`,
`/_lib/…`, `/_media/…`, `/_modules/…`, `/_ay/…`, `/_error/<code>`), which nginx maps to its
files and error pages; with it the built-in libraries' files (`/media/…`, `/modules/…`,
`/ay/…`) are asked of it as well (a closed section's only to those who see it). Signed links
(`/sig/<session>.<until>.<signature>/lib/…`, for quasar-sink: it downloads a closed
section's file without the visitor's cookie) go to the application as well; the player
gets them from `POST /auth/link` (siteapp `links`).

`caddy/Caddyfile` is the same site on Caddy as it was on 07.12.2026: no longer kept in line
with nginx or built into an image. Going back to it means bringing it in line with
`nginx/` first.

Sign-in in development: give it `--public-url http://localhost:8080` (Google accepts plain
HTTP only for `localhost`: open the site through a port forward, not by the host's name)
and `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`, `SITE_ADMINS` in the environment, with
`http://localhost:8080/auth/google/callback` among the OAuth client's redirect URIs; it
also needs PostgreSQL: `utils/postgres.sh` starts one in Docker, then
`docker exec quasar-postgres createdb -U postgres site`, `DATABASE_URL=postgresql://postgres@localhost:54329/site`
and `DATABASE_CA=build/postgres/ca.crt`. Its data is in memory: a new start is an empty database, filled from
`build/siteapp.db` if that SQLite file of before is there (`--db`: another one). `/admin` is the admin page; the limits on the added libraries' files are set there
(`--limit-files`, `--limit-gb`: the defaults).

### The phone-sized preview

```sh
caddy run --config dev/preview/Caddyfile --adapter caddyfile
```

On port 8090 (forwarded by VS Code): `http://localhost:8090/phone.html` shows the site
in a phone-sized frame (360×640, 390×844, 412×915, turned sideways), with buttons for
the sections and a path to open; open it in a browser on your computer, or in VS Code
(Cmd/Ctrl+Shift+P → "Simple Browser: Show", or the globe on the port in the Ports view).
The rest of port 8090 is the dev site on 8080 without its frame ban
(`X-Frame-Options`, CSP `frame-ancestors`): the site itself, and production, keep it.
The layout is the phone's (the frame is as narrow); touch and full screen are not.

## The audio engine

The player's engine (audiocore) and quasar-sink live in their own repository,
[extoor/audiocore](https://github.com/extoor/audiocore): its tests with real files and
our copies of the audio libraries are described there (`docs/dev.md`). The site takes it
as a git dependency pinned to a commit (`podscan/Cargo.toml`); the root `Cargo.toml`
keeps the same `[patch.crates-io]` as the engine's (a patch applies only from the root;
CI compares the two).
