**English** | [Українська](troubleshooting.uk.md) | [Русский](troubleshooting.ru.md)

# When something doesn't work: what to check

A cheat sheet of the checks that helped during the first deployment. The commands assume
the release `podcast-site` in the namespace `podcasts`; change them if yours differ. There are
no comments inside the commands: in zsh without `interactive_comments` a `#` breaks the line.

Always start with the overall picture:

```sh
kubectl -n podcasts get pods,pvc,certificate,ingressroute
kubectl -n podcasts get events --sort-by=.lastTimestamp | tail -20
```

A pod stuck in `ContainerCreating` or `Pending`: `describe` shows the reason (volume, network,
scheduler):

```sh
kubectl -n podcasts describe pod -l app.kubernetes.io/component=gopherd | tail -20
```

## Helm

- `helm upgrade --install` fails with a message about the Secret or `configData`: that is the
  check in `templates/checks.yaml`; the error text contains the command that fixes it (see "The libraries in S3"
  below).
- Check that the chart renders with your values without touching the cluster:

```sh
helm template podcast-site deploy/helm/podcast-site -f deploy/local/values.yaml | less
```

## Site build

Web and Gopher become ready only after the site has been built at least once. With `app.enabled` the
application builds it, at its start and every `app.rescanHours`:

```sh
kubectl -n podcasts logs deploy/podcast-site-app | tail -40
```

Without it, the generator:

```sh
kubectl -n podcasts logs job/podcast-site-generator-init
kubectl -n podcasts get cronjob,job
kubectl -n podcasts create job --from=cronjob/podcast-site-generator podcast-site-build-now
kubectl -n podcasts logs -f job/podcast-site-build-now
```

Every line of the generator, the application and gopherd is the time in UTC, a sign and the message (in Russian):
`·` — news, `!` — a warning (the build goes on), `✗` — an error. In colour; `NO_COLOR=1` in the container's
environment turns the colours off.

```text
2026-12-07 21:15:03 UTC  ·  скан media: /media
2026-12-07 21:15:04 UTC  !  media/KissFM: пропущено не-аудио: 1
2026-12-07 21:15:19 UTC  !  Audius: Rock: ответ 429; остаётся прошлая, ей 6 ч
2026-12-07 21:15:20 UTC  ✗  радио: radiod /stations: ответ 503
```

The log ends with `Готово … страниц HTML …`. The version of the built site is at the bottom of
every page (`rev <commit>`) and in the Gopher root menu (`Версия:`): an old commit there means
the image wasn't updated (`rollout restart` and a rebuild, see "Updates" in [deploy.md](deploy.md)).

A finished generator Job is deleted after `generator.ttlSecondsAfterFinished` (a day by
default): read the log of a failed run within that time.

## The libraries in S3

The application's log says where each library is read from (the remote, the server, the bucket,
whether it is encrypted; never a key), and why one is not:

```sh
kubectl -n podcasts logs deploy/podcast-site-app | grep -E 'S3|скан|медиатека'
```

| In the log | What to do |
|---|---|
| `rclone.conf: нет remote "…"` | `at` names a remote that is in none of the Secrets of `storage.secrets`. |
| `remote …: … не поддерживается` | A setting of crypt the site does not read: see step 2 of [deploy.md](deploy.md). |
| `S3 не отвечает: …` | The server is not reachable from the pod: `storage.public`, `storage.inCluster` (namespace, labels, port), the endpoint. |
| `S3: список папки: 403 …` | The key may not list this prefix: the policy in step 2 of [deploy.md](deploy.md). `SignatureDoesNotMatch` — the secret key or the region. |
| `пропущено чужое имя` | A name that is not of this crypt: another password, or a file put past rclone. |
| `блок не расшифрован` | The file is damaged, or was written with another password. |
| `файлов нет, а в прошлый раз было …` | The path of `at` is wrong (S3 answers an empty list for a folder that is not there): the last build stays. |

The Secret's key must be exactly `configData` (names only, no values):

```sh
kubectl -n podcasts get secret podcast-site-rclone -o go-template='{{range $k,$v := .data}}{{$k}}{{"\n"}}{{end}}'
kubectl -n podcasts get secret podcast-site-rclone -o jsonpath='{.data.configData}' | base64 -d | grep -E '^\[|^type|^remote'
```

A changed Secret is read only at the start: `kubectl -n podcasts rollout restart deploy/podcast-site-app`.

## The database

Closed sections, sign-in or the admin pages answer 503 while the open sections work: the application does not
reach its PostgreSQL. Its log says why:

```sh
kubectl -n podcasts logs deploy/podcast-site-app | grep -E 'база|База'
```

| In the log | What to do |
|---|---|
| `Connection refused`, `не ответила вовремя` | The server is away or not reachable from the pod: its pods, `app.database.podLabels` and `port`, a policy on its side. One such line right after a start, then `База готова`, is normal: the network policy reaches a new pod a moment later. |
| `invalid peer certificate` | `caSecret` is not the authority of this server, or the address has a name its certificate has not. |
| `password authentication failed` | The password in `urlSecret` is not the server's now; restart the application after changing it. |
| `база новее программы` | An older image on a newer database: go back to the newer image. |
| `перенос базы SQLite …` | The old file did not come over, nothing was changed; the line says which table or version. |

## Web (HTTPS)

```sh
kubectl -n podcasts describe certificate
kubectl -n podcasts get challenge
curl -sI https://<domain>/
curl -sI -r 0-99 https://<domain>/media/<file>.mp3
curl -sI https://<domain>/playlists/all.m3u8
kubectl -n podcasts logs deploy/podcast-site-web | tail -5
kubectl -n podcasts exec deploy/podcast-site-web -- wget -qO- http://127.0.0.1:8081/health
```

The last one is the readiness check: `ok` once the site is built, an error (503) before. Port
8081 is internal, it isn't in the Service.

- The certificate isn't issued: almost always DNS, or port 80 doesn't reach Traefik (HTTP-01).
- A Range request must get `206 Partial Content` (otherwise seeking in players breaks); the
  playlist must have `Content-Disposition: attachment`.
- The first field of a web log line (nginx) is the visitor's address. If it shows Traefik or the router
  instead: Traefik's pods aren't in `web.trustedProxies`, or Traefik itself doesn't see the
  address (`externalTrafficPolicy: Local`, no SNAT in front of it).
- A file plays everywhere (a private window, another browser, beta) but not in one browser, and
  the log shows no error for it: that browser keeps an old error for the file. Errors are sent
  with `Cache-Control: no-store` (`nginx/errors.conf`), but one from before that
  could be kept as long as the file's own lifetime (audio a day, `/player/` and `/fonts/` a
  year). DevTools → Network → "Disable cache" and a reload, or clearing the site's data, gets
  rid of it.

## SoundFonts (MIDI) and NetworkPolicy

```sh
kubectl -n podcasts get job,pod -l app.kubernetes.io/component=soundfonts
kubectl -n podcasts logs job/podcast-site-soundfonts
kubectl -n podcasts get networkpolicy
curl -sI -r 0-11 https://<domain>/soundfonts/GeneralUser-GS.sf2
```

The Job runs after every install/upgrade and is deleted once it succeeds; its log names each
file: in place, downloaded, or failed. A file whose sum doesn't match is never put in place
(the old one stays).

- The Job fails with "не удалось загрузить": no DNS or no way out. Its egress is DNS to the
  pods of `networkPolicy.dns` (namespace and labels: compare with
  `kubectl -n kube-system get pods --show-labels | grep dns`) and HTTPS to public addresses.
  To see whether the policy is the cause, run the upgrade once with
  `--set networkPolicy.enabled=false`.
- The sum doesn't match: the file at the URL changed (a new release); update `sha256` in
  `soundfonts.list`.
- The web pod is unreachable after enabling NetworkPolicy: Traefik isn't in
  `networkPolicy.traefikNamespace` (the namespace is matched by its
  `kubernetes.io/metadata.name` label).
- `/soundfonts/…` answers 404 for a listed file: the Job hasn't finished yet, or it failed.

## MilkDrop (the plugin's presets and textures)

```sh
kubectl -n podcasts get job,pod -l app.kubernetes.io/component=milkdrop
kubectl -n podcasts logs job/podcast-site-milkdrop
curl -sI https://<domain>/milkdrop/textures/index.json
```

The Job works as the SoundFonts' one (above), for archives: each is unpacked into a folder
of its name, and an archive whose sum doesn't match is never unpacked (the old folder stays).

- The Job fails with "не удалось загрузить" and the release `milkdrop-<n>` of
  `milkdrop.archives` isn't published (GitHub → Releases): push the tag (the workflow
  `milkdrop assets` publishes it), then sync again. The workflow failed on the sums: the
  archives it built differ from `milkdrop.archives`; its log prints both.
- The plugin shows nothing, the browser's console has 404 for `/milkdrop/…`: the Job hasn't
  finished yet or failed; `MILKDROP_WASM` is set on the generator (or app) only with
  `milkdrop.enabled`.

## Gopher

**1. The server is alive** (the same check as the probes; it works only from inside the pod,
`/health` is a missing path from anywhere else):

```sh
kubectl -n podcasts exec deploy/podcast-site-gopherd -- /usr/local/bin/gopherd --check 127.0.0.1:70
kubectl -n podcasts logs -f deploy/podcast-site-gopherd
```

**2. From outside** (a machine outside the cluster). No answer while step 1 is fine means the
network.

```sh
curl -v --max-time 10 gopher://<domain>/1/
```

Or through the web gateway: `https://gopher.floodgap.com/gopher/gw?a=gopher%3A%2F%2F<domain>%2F`.

**3. The pod's second interface.** Multus writes the result to an annotation: there must be an
interface `net1` with your address:

```sh
kubectl -n podcasts get pod -l app.kubernetes.io/component=gopherd -o jsonpath='{.items[0].metadata.annotations.k8s\.v1\.cni\.cncf\.io/network-status}'
kubectl -n podcasts get network-attachment-definitions -o yaml
```

**4. Routes and packets.** The image is distroless, with no shell, so use a debug container:

```sh
POD=$(kubectl -n podcasts get pod -l app.kubernetes.io/component=gopherd -o name | head -1)
kubectl -n podcasts debug -it $POD --image=nicolaka/netshoot --profile=netadmin -- bash
```

Inside:

```sh
ip addr
ip route
ss -ltn
tcpdump -ni net1 tcp port 70
```

- `ip route`: there must be `0.0.0.0/1` and `128.0.0.0/1` via the `gopher.network.gateway` on `dev net1`. With
  only `default via … dev eth0` the replies go into the cluster network and the connection
  never completes: check `gopher.network.gateway`.
- `tcpdump` during a `curl` from outside: no incoming SYN means the router's port 70 forward or
  a firewall; SYN arrives but the SYN-ACK leaves the wrong way means the routes (above).
- `ss -ltn`: gopherd listens on `0.0.0.0:70`.
- Hairpin NAT: a check by the public name from inside the same network may fail even when the
  outside works; test from an outside machine or through the floodgap gateway.

## Locally (dev container)

```sh
curl -s gopher://localhost:7070/1/ | head
curl -sI -r 0-99 http://localhost:8080/media/<file>.mp3
# the nginx configuration as the web-nginx image writes it
docker run --rm -e PAGES=app -v "$PWD/nginx:/etc/nginx/site:ro" nginx:alpine sh /etc/nginx/site/entrypoint.sh -t
```

Pages and menus come from `build/`: after code changes run `cargo run -p sitegen -- --gopher-host <host>` again.
