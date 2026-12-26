#!/bin/sh
# Runs once when the dev container is created (postCreateCommand).
set -eu

# Volumes are created by root: hand them to the user.
sudo chown -R vscode:vscode /home/vscode/.claude /usr/local/cargo/registry /home/vscode/.config/gh

# Caddy from its official Debian repository (always the current release; the Debian
# package is far behind), as https://caddyserver.com/docs/install#debian-ubuntu-raspbian
# describes. Chromium: browser checks of the pages (headless).
sudo apt-get update -q
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -q debian-keyring debian-archive-keyring apt-transport-https curl gnupg
curl -1sLf https://dl.cloudsmith.io/public/caddy/stable/gpg.key \
  | sudo gpg --batch --yes --dearmor -o /usr/share/keyrings/caddy-stable-archive-keyring.gpg
curl -1sLf https://dl.cloudsmith.io/public/caddy/stable/debian.deb.txt \
  | sudo tee /etc/apt/sources.list.d/caddy-stable.list >/dev/null
sudo chmod o+r /usr/share/keyrings/caddy-stable-archive-keyring.gpg /etc/apt/sources.list.d/caddy-stable.list
sudo apt-get update -q
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -q caddy chromium
# The MilkDrop visualizer: glslang checks the shaders translated to GLSL
# (milkviz example translate_presets), ImageMagick and unzip build the texture archive
# (utils/milkviz-textures.sh).
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -q glslang-tools imagemagick unzip
# Its check against a reference (utils/milkviz-ref.sh): libprojectM built from source as a
# tool, drawn without a window (EGL), the sound decoded by ffmpeg.
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -q cmake libegl-dev libgl-dev libglm-dev ffmpeg
# The audio engine's check against reference players (utils/audiocore-results.sh): mpv
# (DSD) and FluidSynth (MIDI); ffmpeg is above.
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -q mpv fluidsynth
# quasar-sink (the audiocore repository): its TLS (ring) has a C part, built by clang for
# the static musl programs, aarch64 too (sink/README.md there)
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -q clang llvm
# The access log's Combined format needs the transform-encoder plugin, the rate limits
# caddy-ratelimit (the web image builds Caddy with both, see docker/Dockerfile). An apt
# upgrade of caddy drops them again: run this line once more after one.
sudo caddy add-package github.com/caddyserver/transform-encoder github.com/mholt/caddy-ratelimit

# A new version of a crate is taken when it is a week old (docs/dev.md, "New packages"): for
# every repository here and for `cargo install` below. In cargo's home, not in a repository's
# .cargo/config.toml: Dependabot reads that one, and would hold the security fixes back too.
cat > "${CARGO_HOME:-$HOME/.cargo}/config.toml" <<'EOF'
[registry]
global-min-publish-age = "7 days"
EOF

# Rust: musl targets for the static binaries of the images (amd64 and arm64), wasm32 for
# the player engine (audiocore);
# audit and license checks run before every commit.
rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl wasm32-unknown-unknown
cargo install cargo-audit cargo-deny --locked

# Release downloads, pinned by version and the sha256 from the release's checksums file:
# gitleaks (run over the history before every push; the same version as the gitleaks job in
# .github/workflows/ci.yml) and GoReleaser (every release goes through it, checked here first;
# the same version as the release workflows of the audiocore repository).
fetch() { # <url> <sha256> <file in the archive>
  tmp=$(mktemp -d)
  curl -fsSL -o "$tmp/a.tar.gz" "$1"
  echo "$2  $tmp/a.tar.gz" | sha256sum -c -
  tar -xzf "$tmp/a.tar.gz" -C "$tmp" "$3"
  sudo install -m 755 "$tmp/$3" /usr/local/bin/
  rm -rf "$tmp"
}
fetch https://github.com/gitleaks/gitleaks/releases/download/v8.30.1/gitleaks_8.30.1_linux_x64.tar.gz \
  551f6fc83ea457d62a0d98237cbad105af8d557003051f41f3e7ca7b3f2470eb gitleaks
fetch https://github.com/goreleaser/goreleaser/releases/download/v2.20.6/goreleaser_Linux_x86_64.tar.gz \
  73322553fcadde34cb79b8f889d97f08065d9eb33d54aa99a14500fd3c3def02 goreleaser

# The Android tools of the site's app (Quasar Player): JDK, SDK, emulator (android.sh).
sh .devcontainer/android.sh

# Commit signing: the container's own SSH key (signing.sh). The public GPG key is for the commits
# signed before 24.12.2026. No GPG agent of the container's own: it would take the place of one
# forwarded from outside.
sh .devcontainer/signing.sh
mkdir -p -m 700 ~/.gnupg
grep -qxs no-autostart ~/.gnupg/gpg.conf || echo no-autostart >> ~/.gnupg/gpg.conf
gpg --import .devcontainer/signing-key.asc
echo 'E1D456A80E71B7AF640F9B5A9D5A6C199F1B5404:6:' | gpg --import-ownertrust
