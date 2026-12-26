# syntax=docker/dockerfile:1
#
# Images of podcast-site, multi-arch (linux/amd64 + linux/arm64), one target each:
#   generator  sitegen --scan: scans the media library and builds the site (a CronJob);
#              also siteapp, the site as an application (the chart's app.enabled)
#   gopherd    the Gopher server
#   web-nginx  nginx with nginx/: pages, playlists, audio (the chart's web server)
#   web        the same on Caddy (caddy/Caddyfile); not built by CI since 07.12.2026 and
#              not kept in line with nginx/, kept for a possible return
#   caddy      only Caddy with the log plugin (/out/caddy), for the web target
#
# Build and push (from the repository root):
#   docker buildx build --pull --platform linux/amd64,linux/arm64 -f docker/Dockerfile \
#     --target gopherd -t <registry>/podcast-site/gopherd:<tag> --push .
#
# Rootless: every image runs as UID/GID 65532 (numeric, so that Kubernetes'
# runAsNonRoot can check it) and needs no capabilities and no writable root filesystem.
#
# The Rust stage runs on the build machine's own architecture and cross-compiles static
# musl binaries for the target with cargo-zigbuild: Zig is the C compiler and linker for
# both targets (siteapp's SQLite and TLS crypto are C), so no emulation is needed. Zig and
# cargo-zigbuild are release downloads pinned by version and sha256.

# Base images are written out in FROM lines (not ARGs) so Dependabot can update them.
# nginx is the floating nginx:alpine (the newest mainline at build time; CI builds with
# --pull and rebuilds weekly), Caddy likewise caddy:2-alpine / caddy:2-builder-alpine.

# --- caddy: Caddy with the transform-encoder log plugin and rate limits ----------------
# The access log is in the Combined Log Format, which only this plugin (from the Caddy
# project) can write; caddy-ratelimit limits requests per visitor (caddy/Caddyfile).
# xcaddy builds the builder image's Caddy version; Go cross-compiles, so this stage runs
# on the build machine. The plugins have no fitting releases: pinned to commits.
FROM --platform=$BUILDPLATFORM docker.io/library/caddy:2-builder-alpine AS caddy
ARG TARGETOS TARGETARCH
ARG TRANSFORM_ENCODER=github.com/caddyserver/transform-encoder@ba4124974830222da7f12a091cf11ddf4d49363f
ARG RATELIMIT=github.com/mholt/caddy-ratelimit@5625512f24f6f59d6f64fb3aafe5eecff0b286db
# XCADDY_SETCAP=0: the builder image would give the binary cap_net_bind_service, and a
# binary with file capabilities can't start once every capability is dropped
RUN GOOS=$TARGETOS GOARCH=$TARGETARCH CGO_ENABLED=0 XCADDY_SETCAP=0 \
    xcaddy build --output /out/caddy --with "$TRANSFORM_ENCODER" --with "$RATELIMIT"

# --- build -----------------------------------------------------------------------------
FROM --platform=$BUILDPLATFORM docker.io/library/rust:1.100.1-slim-bookworm AS toolchain
ARG TARGETARCH BUILDARCH
ARG ZIG_VERSION=0.17.1 CARGO_ZIGBUILD_VERSION=0.24.1
# xz to unpack the downloads; perl, make and cmake for C libraries' build scripts
RUN apt-get update \
 && apt-get install -y --no-install-recommends curl ca-certificates xz-utils perl make cmake \
 && rm -rf /var/lib/apt/lists/*
RUN case "$BUILDARCH" in \
      amd64) a=x86_64 \
        zig_sum=3581863e3cbcfd0fce0efc682ce7e9e93da96668a977791d356a26d2a7e9b17a \
        czb_sum=32581c8e13f27a807bb244aaaac870522f5b51263c766cf77b1a99771ce9fa5c ;; \
      arm64) a=aarch64 \
        zig_sum=a1546d5646eb184437918d6635ca6b762a0e889eac09cef720ee7a1ed3fe7795 \
        czb_sum=70bb4c9cc71a6d16211b9079996e3cd588671053312adeff4d043499ed887601 ;; \
      *) echo "unsupported build architecture: $BUILDARCH" >&2; exit 1 ;; \
    esac \
 && curl -fsSLo /tmp/zig.tar.xz "https://ziglang.org/download/$ZIG_VERSION/zig-$a-linux-$ZIG_VERSION.tar.xz" \
 && echo "$zig_sum  /tmp/zig.tar.xz" | sha256sum -c - \
 && mkdir /opt/zig && tar -xJf /tmp/zig.tar.xz -C /opt/zig --strip-components=1 \
 && curl -fsSLo /tmp/czb.tar.xz "https://github.com/rust-cross/cargo-zigbuild/releases/download/v$CARGO_ZIGBUILD_VERSION/cargo-zigbuild-$a-unknown-linux-gnu.tar.xz" \
 && echo "$czb_sum  /tmp/czb.tar.xz" | sha256sum -c - \
 && tar -xJf /tmp/czb.tar.xz -C /usr/local/bin --strip-components=1 \
 && rm /tmp/zig.tar.xz /tmp/czb.tar.xz
ENV PATH=/opt/zig:$PATH
WORKDIR /src
RUN case "$TARGETARCH" in \
      amd64) t=x86_64-unknown-linux-musl ;; \
      arm64) t=aarch64-unknown-linux-musl ;; \
      *) echo "unsupported architecture: $TARGETARCH" >&2; exit 1 ;; \
    esac \
 && echo "$t" > /rust-target \
 && rustup target add "$t" wasm32-unknown-unknown

# --- the web modules made by Node.js (web/favourites): ready files, no Node.js in an image ----
# npm ci: what the lock file names, checked by its hashes, no package's script run (.npmrc)
FROM --platform=$BUILDPLATFORM docker.io/library/node:26-alpine AS web-modules
WORKDIR /src
COPY web/favourites ./
RUN npm ci --no-audit --no-fund && npm run build

# --- the site's programs and WebAssembly modules ----------------------------------------
FROM toolchain AS build
ARG TARGETARCH
# the commit shown on the site as its version (sitegen/build.rs); there is no .git here
ARG GIT_COMMIT=""
COPY Cargo.toml Cargo.lock ./
COPY qlog qlog
COPY store store
COPY podscan podscan
COPY sitegen sitegen
COPY siteapp siteapp
COPY gopherd gopherd
COPY milkviz milkviz
# a workspace member: cargo reads every member's manifest (not built here)
COPY radiod radiod
# inlined into the pages at compile time (include_str!)
COPY web web
# the documentation's pages (/docs/), drawn by sitegen from its Markdown (include_str!)
COPY docs/user docs/user
# The crate download caches (crates.io and the git copies of the audio libraries) are
# shared by the amd64 and arm64 builds running side by side: locked, or they unpack the
# same crates at once ("File exists").
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/usr/local/cargo/git,sharing=locked \
    --mount=type=cache,target=/src/target,id=podcast-site-target-${TARGETARCH} \
    t="$(cat /rust-target)" \
 && cargo zigbuild --release --locked --target "$t" -p sitegen -p siteapp -p gopherd \
 && mkdir -p /out/site \
 && cp "target/$t/release/sitegen" "target/$t/release/siteapp" "target/$t/release/gopherd" /out/
# The player's engine (audiocore, WebAssembly; its own repository, github.com/extoor/audiocore,
# at the commit Cargo.lock pins): the same file for every architecture. Built in the engine's
# own workspace (its Cargo.lock, patches and profile — what its CI checks), from the checkout
# cargo made of it; plain cargo, Zig is not needed for wasm32. AUDIOCORE_FEATURES: empty —
# every format; else the formats (audiocore's Cargo features), e.g.
# --build-arg AUDIOCORE_FEATURES=mp3,flac,aac: the player gives the others to <audio>.
ARG AUDIOCORE_FEATURES=""
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/usr/local/cargo/git,sharing=locked \
    --mount=type=cache,target=/src/target,id=podcast-site-target-${TARGETARCH} \
    m="$(cargo metadata --locked --format-version 1 \
          | grep -o '"manifest_path":"[^"]*/audiocore/Cargo.toml"' | head -1 | cut -d'"' -f4)" \
 && [ -n "$m" ] \
 && cargo build --release --locked --manifest-path "$m" --target-dir target/audiocore \
      --target wasm32-unknown-unknown \
      ${AUDIOCORE_FEATURES:+--no-default-features --features "$AUDIOCORE_FEATURES"} \
 && cp target/audiocore/wasm32-unknown-unknown/release/audiocore.wasm /out/
# The MilkDrop visualizer's engine (milkviz, WebAssembly), the player's plugin: sitegen puts
# it in the site when the chart turns MilkDrop on (MILKDROP_WASM, below).
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/usr/local/cargo/git,sharing=locked \
    --mount=type=cache,target=/src/target,id=podcast-site-target-${TARGETARCH} \
    cargo build --release --locked --target wasm32-unknown-unknown -p milkviz \
 && cp target/wasm32-unknown-unknown/release/milkviz.wasm /out/

# --- radiod: its own image and workflow (radiod.yml), not built with the site's ----------
# Only its sources and the workspace's manifests matter; the other members are copied
# because cargo reads every member of the workspace.
FROM toolchain AS radiod-build
ARG TARGETARCH
COPY Cargo.toml Cargo.lock ./
COPY qlog qlog
COPY store store
COPY podscan podscan
COPY sitegen sitegen
COPY siteapp siteapp
COPY gopherd gopherd
COPY milkviz milkviz
COPY radiod radiod
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/usr/local/cargo/git,sharing=locked \
    --mount=type=cache,target=/src/target,id=radiod-target-${TARGETARCH} \
    t="$(cat /rust-target)" \
 && cargo zigbuild --release --locked --target "$t" -p radiod \
 && mkdir -p /out && cp "target/$t/release/radiod" /out/

# Needs: rtl_tcp reachable (RADIOD_RTL) and the channel (RADIOD_CHANNEL); no volumes, no
# writes. Listens on 8090 (stations) and 8091 (health).
FROM gcr.io/distroless/static-debian12:nonroot AS radiod
COPY --from=radiod-build /out/radiod /usr/local/bin/radiod
USER 65532:65532
EXPOSE 8090 8091
ENTRYPOINT ["/usr/local/bin/radiod"]
CMD ["serve"]
HEALTHCHECK --interval=30s --timeout=5s \
  CMD ["/usr/local/bin/radiod", "health", "127.0.0.1:8091"]

# --- generator: CronJob ----------------------------------------------------------------
# Needs: /media (read-only), /site (writable); /modules and /ay (read-only), the tracker
# module and ZX Spectrum music libraries, if there are. Settings by environment:
#   PODCAST_BASE_URL  site URL for the playlists, e.g. https://podcasts.example.org
#   GOPHER_HOST, GOPHER_PORT  where the Gopher menus point (the public name and port)
FROM gcr.io/distroless/static-debian12:nonroot AS generator
COPY --from=build /out/sitegen /usr/local/bin/sitegen
# the same build as a long-running application (the chart runs it with its own command)
COPY --from=build /out/siteapp /usr/local/bin/siteapp
# the player's WebAssembly engine: sitegen puts it on the site under a content name
COPY --from=build /out/audiocore.wasm /usr/share/podcast-site/audiocore.wasm
ENV AUDIOCORE_WASM=/usr/share/podcast-site/audiocore.wasm
# not in ENV: the plugin needs the presets and textures on the server, so the chart sets
# MILKDROP_WASM to this file only with milkdrop.enabled
COPY --from=build /out/milkviz.wasm /usr/share/podcast-site/milkviz.wasm
# the favourites' page (siteapp with sign-in takes it; the static site has no use for it)
COPY --from=web-modules /src/dist/favourites.js /usr/share/podcast-site/favourites.js
ENV FAVOURITES_JS=/usr/share/podcast-site/favourites.js
# /site owned by the image user: a fresh volume mounted there inherits it (in Kubernetes
# the pod sets fsGroup: 65532 as well)
COPY --from=build --chown=65532:65532 /out/site /site
COPY podcasts.toml /etc/podcast-site/podcasts.toml
USER 65532:65532
ENTRYPOINT ["/usr/local/bin/sitegen", "--scan"]
CMD ["--media", "/media", "--modules", "/modules", "--ay", "/ay", "--build", "/site", "--rules", "/etc/podcast-site/podcasts.toml"]

# --- gopherd: Deployment ---------------------------------------------------------------
# Needs: /media and /site (both read-only), /modules and /ay if those libraries are there.
# Listens on 7070 by default; to listen on 70
# without root, give the pod the sysctl net.ipv4.ip_unprivileged_port_start=0.
FROM gcr.io/distroless/static-debian12:nonroot AS gopherd
COPY --from=build /out/gopherd /usr/local/bin/gopherd
COPY --from=build --chown=65532:65532 /out/site /site
USER 65532:65532
EXPOSE 7070
ENTRYPOINT ["/usr/local/bin/gopherd"]
CMD ["--listen", "0.0.0.0:7070", "--build", "/site", "--media", "/media", "--modules", "/modules", "--ay", "/ay"]
HEALTHCHECK --interval=30s --timeout=5s \
  CMD ["/usr/local/bin/gopherd", "--check", "127.0.0.1:7070"]

# --- web: Caddy instead of nginx (not built by CI, see above) ------------------------
# Caddy on 8080 (plain HTTP: TLS is the Ingress's job), BUILD_DIR=/site, MEDIA_DIR=/media,
# MODULES_DIR=/modules, AY_DIR=/ay, SOUNDFONTS_DIR=/soundfonts.
# The official binary is replaced with ours (with the log plugin). It has no file
# capabilities, unlike the official one with cap_net_bind_service (see XCADDY_SETCAP
# above): with all capabilities dropped (Pod Security "restricted") such a binary cannot
# even start, and we do not need low ports.
FROM docker.io/library/caddy:2-alpine AS web
COPY --from=caddy /out/caddy /usr/bin/caddy
RUN caddy version \
 && caddy list-modules | grep -qx caddy.logging.encoders.transform
COPY caddy/Caddyfile /etc/caddy/Caddyfile
COPY --from=build --chown=65532:65532 /out/site /site
ENV SITE_ADDRESS=:8080 HEALTH_ADDRESS=:8081 BUILD_DIR=/site MEDIA_DIR=/media \
    MODULES_DIR=/modules AY_DIR=/ay SOUNDFONTS_DIR=/soundfonts \
    XDG_DATA_HOME=/tmp/caddy-data XDG_CONFIG_HOME=/tmp/caddy-config
USER 65532:65532
EXPOSE 8080
CMD ["caddy", "run", "--config", "/etc/caddy/Caddyfile", "--adapter", "caddyfile"]

# --- web-nginx: Deployment (web.server: nginx) -----------------------------------------
# The same site as `web` on nginx: nginx/entrypoint.sh writes the configuration from
# nginx/*.conf and the same settings (SITE_ADDRESS, BUILD_DIR, PAGES …) to /tmp/nginx and
# runs nginx in the foreground, so the root filesystem stays read-only; /tmp is an
# emptyDir in Kubernetes. The official image's own entrypoint (it writes to /etc/nginx)
# is not used. nginx:alpine is the newest mainline at build time (CI builds with --pull
# and rebuilds weekly); its busybox has wget and sha256sum for the SoundFonts Job.
FROM docker.io/library/nginx:alpine AS web-nginx
RUN rm -f /etc/nginx/conf.d/default.conf \
 && nginx -v
COPY nginx/ /etc/nginx/site/
COPY --from=build --chown=65532:65532 /out/site /site
ENV SITE_ADDRESS=:8080 HEALTH_ADDRESS=:8081 BUILD_DIR=/site MEDIA_DIR=/media \
    MODULES_DIR=/modules AY_DIR=/ay SOUNDFONTS_DIR=/soundfonts MILKDROP_DIR=/milkdrop \
    LIBRARIES_DIR=/libraries
USER 65532:65532
EXPOSE 8080
STOPSIGNAL SIGQUIT
ENTRYPOINT ["/bin/sh", "/etc/nginx/site/entrypoint.sh"]
