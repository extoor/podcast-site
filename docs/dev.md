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
- Chromium, Node.js, GPG (commits are signed through the forwarded agent), the GitHub CLI;
- for the MilkDrop visualizer: glslang (checks the shaders translated to GLSL), ImageMagick
  and unzip (the texture archive, `utils/milkviz-textures.sh`), cmake, the EGL and GL
  headers, glm and ffmpeg (the check against a reference, `utils/milkviz-ref.sh`);
- for the audio engine's check against reference players (`utils/audiocore-results.sh`):
  ffmpeg, mpv and FluidSynth with its General MIDI SoundFont (zxtune123, the reference of the
  chip formats, is built by hand into `build/zxtune/`: without it those parts are skipped);
- Docker of its own (docker-in-docker), for building the images with `docker buildx`.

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

Commits are signed with a GPG key whose secret part stays on your own computer: its agent is
forwarded over SSH to the host, and VS Code forwards it on into the container, which holds
only the public key (`.devcontainer/signing-key.asc`, imported by `post-create.sh`). Once per
host:

- in the host's `/etc/ssh/sshd_config`: `StreamLocalBindUnlink yes`, then `sudo systemctl
  reload ssh` (otherwise the socket left by the last session stays, and the new forward
  silently fails);
- keep the host's own agent off that socket: `systemctl --user mask gpg-agent.socket
  gpg-agent-extra.socket`;
- in `~/.ssh/config` on your computer, for this host: `RemoteForward` from the host's
  `S.gpg-agent` and `S.gpg-agent.extra` (`gpgconf --list-dirs agent-socket` on the host:
  `/run/user/<uid>/gnupg/…`, the uid of the host's user) to your local
  `gpgconf --list-dirs agent-extra-socket`.

Check in the container: `echo test | gpg --clearsign`. A one-off `ssh` to the host while
VS Code is connected: `-o ClearAllForwardings=yes`, or it takes the forward over from the
VS Code session.

## A second dev server

Nothing ties the environment to one host: a second server (a spare one, or a move) is the
same setup again.

1. On the new host: Docker (the container is privileged: it runs a Docker of its own), the
   steps of “The audio libraries on the host” and “Commit signing”. Copy `rclone.conf` and
   the units from the old host with `scp`, never through git: the configuration holds the
   `crypt` keys.
2. Clone the repository and reopen it in the container (VS Code over Remote-SSH, then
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
A scan reads only new and changed files (size and time of change): the rest comes from
`build/scan-cache.json`; delete it to read everything again. A library found empty though
the cache has files of it, most of its files unreadable or its folder unreachable (not
missing: a broken mount) stop the scan, the last build and cache kept; `--allow-empty`
(podscan, sitegen, siteapp; the admin's Rescan) takes such a library as it is.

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
`/_lib/…`, `/_error/<code>`), which nginx maps to its files and error pages.

`caddy/Caddyfile` is the same site on Caddy as it was on 07.12.2026: no longer kept in line
with nginx or built into an image. Going back to it means bringing it in line with
`nginx/` first.

Sign-in in development: give it `--public-url http://localhost:8080` (Google accepts plain
HTTP only for `localhost`: open the site through a port forward, not by the host's name)
and `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`, `SITE_ADMINS` in the environment, with
`http://localhost:8080/auth/google/callback` among the OAuth client's redirect URIs; the
database is `build/siteapp.db` (`--db` moves it; copies beside it before a schema change
and daily). `/admin` is the admin page; the limits on the added libraries' files are set there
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

## Tests with real files

The repository has no audio; the engine's tests take your own files:

```sh
AUDIOCORE_MP3=<a.mp3>:<b.mp3> cargo test --release -p audiocore --test mp3_stream
AUDIOCORE_MODS=<a.mod>:<b.xm> cargo test --release -p audiocore --test tracker -- --nocapture
AUDIOCORE_AY=<a.pt3>:<b.pt3> cargo test --release -p audiocore --test ay -- --nocapture
```

See [audiocore's README](../audiocore/README.md) for what each checks.

## Our copies of the audio libraries

The engine's libraries come from copies under our GitHub account, not from crates.io
(the root `Cargo.toml`, `[patch.crates-io]`, each pinned to a commit; `deny.toml`
allows git sources of this account only):

| Library | Upstream | Our copy | Branch we use |
|---------|----------|----------|---------------|
| nanomp3 | github.com/robbie01/nanomp3 (a GitHub fork) | github.com/extoor/nanomp3 | `master` |
| xmrs | codeberg.org/sbechet/xmrs | github.com/extoor/xmrs | `podcast-site` |
| xmrsplayer | codeberg.org/sbechet/xmrsplayer | github.com/extoor/xmrsplayer | `podcast-site` |
| claxon (FLAC) | github.com/ruuda/claxon (a GitHub fork) | github.com/extoor/claxon | `master` (the tag `v0.4.3`) |
| ymfm (OPL) | github.com/aaronsgiles/ymfm (a GitHub fork) | github.com/extoor/ymfm | ported from `81aec25` |
| rustysynth (MIDI) | github.com/sinshu/rustysynth (a GitHub fork) | github.com/extoor/rustysynth | `main` (`8aa60af`, 1.3.8) |
| lewton (Ogg Vorbis) | github.com/RustAudio/lewton (a GitHub fork) | github.com/extoor/lewton | the tag `0.10.2` (`9e377e1`) |
| opus-pure (Opus) | github.com/stephenberry/opus-pure (a GitHub fork) | github.com/extoor/opus-pure | 0.2.6 (`06c585e`) |

ymfm is C++: not a dependency but ported to Rust in `audiocore/src/fm/` (its notice in
`mod.rs`); the copy keeps the source the port follows. A newer ymfm is brought in by
hand, the change between the two commits, then the bit-for-bit test
(`AUDIOCORE_VGM_REF`, audiocore's README).

xmrs and xmrsplayer live on Codeberg, which GitHub can't fork from: their copies are
plain repositories holding the upstream history. `podcast-site` in both is upstream's
`main` plus our commits: in xmrsplayer xmrs by version, not by the sibling path `../xmrs`,
which a git dependency doesn't have (crates.io releases get the same change when
published), and a held XM note that faded out on its envelope's last point; in xmrs `B00`
with `D63` on one row and ModPlug Tracker's and ChibiTracker's IT levels (13.12.2026,
found by the full run, audiocore's RESULTS), and loading that takes less memory (IT patterns cut
to their used channels, the import grid only for the patterns an order names and the
channels with data: a 4.5 MB IT took 270 MB, now 76; a 40 KB S3M 39.5 MB, now 15.7). Offering them upstream is still to do.

To sync a library when needed (here xmrsplayer, xmrs the same way; the others without the
rebase, their branch is upstream's own):

```sh
git clone https://github.com/extoor/xmrsplayer && cd xmrsplayer
git remote add upstream https://codeberg.org/sbechet/xmrsplayer
git fetch upstream
git push origin upstream/main:main
git switch podcast-site && git rebase upstream/main && git push --force-with-lease
git rev-parse HEAD
```

For nanomp3, claxon, rustysynth, lewton and opus-pure, `gh repo sync extoor/<name>` does the same. A new library of the
engine is copied the same way first, and used from the copy, never straight from crates.io. Then put the new commit into
`rev` in the root `Cargo.toml`, run `cargo update -p xmrsplayer` (`-p nanomp3`,
`-p xmrs`), and check as for any update: tests, `cargo deny check`, `cargo audit`, the
engine on the site.
