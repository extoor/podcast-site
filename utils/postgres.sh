#!/bin/sh
# A throwaway PostgreSQL for development and siteapp's tests, in Docker: the version the
# clusters run, TLS with a certificate authority of its own, its data in memory, reachable
# from this machine only. The address is .cargo/config.toml's (cargo gives it to the tests).
#
#   utils/postgres.sh          starts it (again: a new, empty one)
#   utils/postgres.sh stop     removes it
set -eu
cd "$(dirname "$0")/.."

NAME=quasar-postgres
IMAGE=postgres:18.7-alpine@sha256:8b91ad9fee480dd9c050dd82285299bd6922db2a7cf19afb00fdb936ec561ce5
USER_ID=70:70 # the image's postgres
DIR=build/postgres
PORT=$(sed -n 's|^TEST_DATABASE_URL = .*localhost:\([0-9]*\)/.*|\1|p' .cargo/config.toml)

docker rm -f "$NAME" >/dev/null 2>&1 || true
[ "${1:-}" != stop ] || exit 0

# a public image: asked for without an account (a login helper of the editor may be gone)
if ! docker image inspect "$IMAGE" >/dev/null 2>&1; then
  anonymous=$(mktemp -d)
  DOCKER_CONFIG="$anonymous" docker pull -q "$IMAGE" >/dev/null
  rmdir "$anonymous" 2>/dev/null || true
fi

mkdir -p "$DIR"
if [ ! -s "$DIR/server.crt" ] || ! openssl x509 -checkend 86400 -noout -in "$DIR/server.crt" >/dev/null; then
  ec="-newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 365"
  # shellcheck disable=SC2086
  openssl req -x509 $ec -subj /CN=quasar-dev-ca -keyout "$DIR/ca.key" -out "$DIR/ca.crt" 2>/dev/null
  # one that signed nothing here: a server under it must be refused
  # shellcheck disable=SC2086
  openssl req -x509 $ec -subj /CN=quasar-other-ca -keyout "$DIR/other.key" -out "$DIR/other.crt" 2>/dev/null
  # shellcheck disable=SC2086
  openssl req -x509 $ec -subj /CN=localhost -addext subjectAltName=DNS:localhost \
    -addext basicConstraints=critical,CA:FALSE -CA "$DIR/ca.crt" -CAkey "$DIR/ca.key" \
    -keyout "$DIR/server.key" -out "$DIR/server.crt" 2>/dev/null
fi

# no password: only this machine reaches the port, and there is nothing in it to keep
docker create --name "$NAME" --user "$USER_ID" --read-only --cap-drop ALL \
  --security-opt no-new-privileges --memory 1g --pids-limit 200 \
  --tmpfs /var/lib/postgresql:uid=70,gid=70,mode=0700,size=768m \
  --tmpfs /run/postgresql:uid=70,gid=70,size=1m --tmpfs /tmp:size=64m --tmpfs /tls:uid=70,gid=70,mode=0700,size=1m \
  -e POSTGRES_HOST_AUTH_METHOD=trust -e TLS_CRT="$(cat "$DIR/server.crt")" -e TLS_KEY="$(cat "$DIR/server.key")" \
  -p "127.0.0.1:$PORT:5432" --entrypoint sh "$IMAGE" -c '
    umask 077
    printf "%s\n" "$TLS_CRT" >/tls/server.crt
    printf "%s\n" "$TLS_KEY" >/tls/server.key
    unset TLS_CRT TLS_KEY
    exec docker-entrypoint.sh postgres -c ssl=on -c ssl_cert_file=/tls/server.crt -c ssl_key_file=/tls/server.key \
      -c ssl_min_protocol_version=TLSv1.3 -c fsync=off -c synchronous_commit=off -c full_page_writes=off \
      -c max_wal_size=128MB -c min_wal_size=32MB -c max_connections=300' >/dev/null
docker start "$NAME" >/dev/null

n=0
# over TCP: the entrypoint's own first server has only the socket
until docker exec "$NAME" pg_isready -q -h 127.0.0.1 -U postgres; do
  n=$((n + 1))
  if [ "$n" -gt 60 ]; then
    docker logs --tail 20 "$NAME" >&2
    echo "PostgreSQL не запустился за минуту" >&2
    exit 1
  fi
  sleep 1
done
echo "PostgreSQL: localhost:$PORT (контейнер $NAME)"
