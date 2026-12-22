#!/bin/sh
# Starts nginx with the site's configuration (nginx/*.conf): puts the settings in from the
# environment (the same names and defaults as caddy/Caddyfile's), checks them, writes the
# result to /tmp/nginx/ (the root filesystem stays read-only) and runs nginx in the
# foreground. Every value goes into the configuration, so each is checked to be what it
# should be (a path, a number, an address): nothing else can get in.
# With -t: only checks the configuration nginx gets (CI).
set -eu

here=${NGINX_TEMPLATES:-$(dirname "$0")}
out=/tmp/nginx

fail() {
	echo "nginx: $*" >&2
	exit 1
}

# a folder: absolute (nginx takes a relative one from its own prefix), plain characters
folder() {
	case "$2" in
	/*) dir=$2 ;;
	*) dir=$(pwd)/$2 ;;
	esac
	printf '%s' "$dir" | grep -Eq '^/[A-Za-z0-9._/-]*$' || fail "$1: недопустимый путь «$2»"
	printf '%s' "${dir%/}"
}

# an address to listen on: ":8080", "8080", "127.0.0.1:8080" or "[::1]:8080"
address() {
	printf '%s' "$2" | grep -Eq '^(:|[0-9.]+:|\[[0-9a-fA-F:]+\]:)?[0-9]{1,5}$' || fail "$1: недопустимый адрес «$2»"
	printf '%s' "${2#:}"
}

number() {
	printf '%s' "$2" | grep -Eq '^[1-9][0-9]{0,6}$' || fail "$1: нужно целое число больше 0, а не «$2»"
	printf '%s' "$2"
}

SITE_LISTEN=$(address SITE_ADDRESS "${SITE_ADDRESS:-:8080}")
HEALTH_LISTEN=$(address HEALTH_ADDRESS "${HEALTH_ADDRESS:-:8081}")
BUILD_DIR=$(folder BUILD_DIR "${BUILD_DIR:-build}")
MEDIA_DIR=$(folder MEDIA_DIR "${MEDIA_DIR:-/media/podcasts}")
MODULES_DIR=$(folder MODULES_DIR "${MODULES_DIR:-/media/trackers}")
AY_DIR=$(folder AY_DIR "${AY_DIR:-/media/ay}")
SOUNDFONTS_DIR=$(folder SOUNDFONTS_DIR "${SOUNDFONTS_DIR:-build/soundfonts}")
MILKDROP_DIR=$(folder MILKDROP_DIR "${MILKDROP_DIR:-build/milkdrop}")
LIBRARIES_DIR=$(folder LIBRARIES_DIR "${LIBRARIES_DIR:-/libraries}")
RATE_LIMIT=$(number RATE_LIMIT "${RATE_LIMIT:-600}")
RATE_LIMIT_SIGN_IN=$(number RATE_LIMIT_SIGN_IN "${RATE_LIMIT_SIGN_IN:-20}")

PAGES=${PAGES:-static}
case "$PAGES" in
static | app) ;;
*) fail "PAGES: static или app, а не «$PAGES»" ;;
esac
APP_UPSTREAM=${APP_UPSTREAM:-127.0.0.1:8082}
printf '%s' "$APP_UPSTREAM" | grep -Eq '^[A-Za-z0-9.-]+:[0-9]{1,5}$' || fail "APP_UPSTREAM: нужно <хост>:<порт>, а не «$APP_UPSTREAM»"

# where else the player may fetch audio from: https://<host> or https://*.<host>
MEDIA_SOURCES=${MEDIA_SOURCES:-}
for s in $MEDIA_SOURCES; do
	printf '%s' "$s" | grep -Eq '^https://(\*\.)?[A-Za-z0-9.-]+$' || fail "MEDIA_SOURCES: «$s» — нужен https://<хост> или https://*.<хост>"
done
MEDIA_SOURCES=$(echo $MEDIA_SOURCES)

# trusted proxies: CIDRs or addresses; private_ranges — the private ranges, as Caddy's
REAL_IP=""
for p in ${TRUSTED_PROXIES:-private_ranges}; do
	if [ "$p" = private_ranges ]; then
		p="192.168.0.0/16 172.16.0.0/12 10.0.0.0/8 127.0.0.0/8 fd00::/8 ::1"
	fi
	for c in $p; do
		printf '%s' "$c" | grep -Eq '^[0-9a-fA-F.:]+(/[0-9]{1,3})?$' || fail "TRUSTED_PROXIES: недопустимый адрес «$c»"
		REAL_IP="$REAL_IP set_real_ip_from $c;"
	done
done

if [ "${LOG_PROBES:-false}" = true ]; then
	PROBE_LOG="/dev/stderr combined"
else
	PROBE_LOG=off
fi

export SITE_LISTEN HEALTH_LISTEN BUILD_DIR MEDIA_DIR MODULES_DIR AY_DIR SOUNDFONTS_DIR MILKDROP_DIR \
	LIBRARIES_DIR RATE_LIMIT RATE_LIMIT_SIGN_IN APP_UPSTREAM MEDIA_SOURCES REAL_IP PROBE_LOG
vars='$SITE_LISTEN $HEALTH_LISTEN $BUILD_DIR $MEDIA_DIR $MODULES_DIR $AY_DIR $SOUNDFONTS_DIR $MILKDROP_DIR $LIBRARIES_DIR $RATE_LIMIT $RATE_LIMIT_SIGN_IN $APP_UPSTREAM $MEDIA_SOURCES $REAL_IP $PROBE_LOG'

mkdir -p "$out"
for f in nginx security audio errors app-errors upstream-headers proxy api milkdrop; do
	envsubst "$vars" <"$here/$f.conf" >"$out/$f.conf"
done
envsubst "$vars" <"$here/pages-$PAGES.conf" >"$out/pages.conf"
envsubst "$vars" <"$here/upstream-$PAGES.conf" >"$out/upstream.conf"

# -t: only check the configuration (CI)
if [ "${1:-}" = -t ]; then
	exec nginx -t -c "$out/nginx.conf"
fi
exec nginx -c "$out/nginx.conf" -g 'daemon off;'
