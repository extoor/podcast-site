#!/usr/bin/env bash
# Checks the reading of libraries from S3 (store/) against rclone itself: copies a folder
# into S3 servers of this machine by rclone (its container), plain and under crypt made in
# several ways, and compares every name and byte with the folder (store/tests/remote.rs).
# Everything is made here for the run — keys, passwords, data — and removed after it.
#
#   utils/store-check.sh [folder with music]     # by default only the files made here
#
# Needs Docker (images rclone/rclone and versity/versitygw).
set -euo pipefail
cd "$(dirname "$0")/.."
RCLONE=rclone/rclone:1.76.1
GATEWAY=versity/versitygw:v1.12.0
tmp=$(mktemp -d)
names=(store-check-rclone store-check-gateway)
trap 'docker rm -f "${names[@]}" >/dev/null 2>&1 || true; docker run --rm -v "$tmp:/t" --entrypoint rm "$RCLONE" -rf /t/s3 /t/gw >/dev/null 2>&1 || true; rm -rf "$tmp"' EXIT
docker rm -f "${names[@]}" >/dev/null 2>&1 || true
key=$(head -c 12 /dev/urandom | base64 | tr -dc A-Za-z0-9) secret=$(head -c 30 /dev/urandom | base64 | tr -dc A-Za-z0-9)
mkdir -p "$tmp"/{data,s3/plain,gw/plain}

# sizes around a crypt block (64 KB) and an AES one, names that are hard in a URL
python3 - "$tmp/data" <<'P'
import os, random, sys
root = sys.argv[1]
r = random.Random(1)
def put(path, n):
    p = os.path.join(root, path)
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, "wb") as f:
        f.write(r.randbytes(n))
for n in (0, 1, 15, 16, 17, 65535, 65536, 65537, 131071, 131072, 131073, 5_000_001):
    put(f"sizes/{n}.bin", n)
for i, name in enumerate(["#1 & only?.flac", "100% + a=b;c.mp3", "Обійми.dsf", "日本語 тест.mod", "a'b\"c<d>.xm",
                          "sixteen bytes ok", "[x] {y} ~z`.pt3", "é.ogg", "x" * 100 + ".wav", "🎵.it", "a\\b.s3m", "sp  ace .ay"]):
    put(f"names #%?+/Ґанок & co/{name}", 100 + i)
for i in range(1203):
    put(f"many/{i:04}.mod", 3)
P
[ $# = 0 ] || cp -r "$1" "$tmp/data/given"

rclone() { docker run --rm --network host -u "$(id -u):$(id -g)" -v "$tmp:/t" "$RCLONE" --config /t/rclone.conf "$@"; }
docker run -d --name "${names[0]}" --network host -u "$(id -u):$(id -g)" -v "$tmp/s3:/s3" "$RCLONE" \
	serve s3 --addr 127.0.0.1:19001 --auth-key "$key,$secret" /s3 >/dev/null
docker run -d --name "${names[1]}" --network host -u "$(id -u):$(id -g)" -v "$tmp/gw:/gw" \
	-e ROOT_ACCESS_KEY="$key" -e ROOT_SECRET_KEY="$secret" "$GATEWAY" --port 127.0.0.1:19002 posix /gw >/dev/null
sleep 2

{
	for s in "rc 19001" "gw 19002"; do
		read -r name port <<<"$s"
		printf '[%s]\ntype = s3\nprovider = Other\nendpoint = http://127.0.0.1:%s\naccess_key_id = %s\nsecret_access_key = %s\nforce_path_style = true\nregion = us-east-1\n\n' \
			"$name" "$port" "$key" "$secret"
	done
} >"$tmp/rclone.conf"
chmod 600 "$tmp/rclone.conf"
crypt() { # name, remote, more settings
	rclone config create "$1" crypt remote="$2" password="p a ß $secret" "${@:3}" --obscure >/dev/null
}
crypt crypt-gw gw:plain/base/dir password2="$key"
crypt crypt-rc rc:plain/crypt
crypt crypt-names gw:plain/names filename_encryption=off directory_name_encryption=false

for at in rc:plain/open gw:plain/open crypt-gw:music crypt-rc:music/two crypt-names:music; do
	rclone copy /t/data "$at" --transfers 16
	STORE_CONF="$tmp/rclone.conf" STORE_AT="$at" STORE_DIR="$tmp/data" \
		cargo test -q --release -p store --test remote -- --nocapture 2>&1 | grep -vE '^$|^running|^test result: ok|^\.$'
done
