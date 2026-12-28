**English** | [Українська](deploy.uk.md) | [Русский](deploy.ru.md)

# Deploying to Kubernetes

<a href="cluster.svg"><img src="cluster.svg" alt="The release in the cluster: namespaces, pods, volumes, network policies" width="100%"></a>

<sub>Click to open it alone and zoom with the browser.</sub>

The Helm chart `deploy/helm/podcast-site` deploys everything:

- the domain is written once, `domain` (plus optional `extraDomains`); the cert-manager
  `Certificate`, both Traefik `IngressRoute`s (`web`, port 80, redirects to HTTPS
  through the `redirect-scheme` middleware; `websecure` has none) and the playlists' base
  URL all come from it;
- the web server is nginx (`web.server: nginx`, the `web-nginx` image), which takes the
  newest nginx when it is built (weekly at least). `web.server: caddy` (the `web` image,
  `caddy/Caddyfile`) still works but is no longer built or kept in line since 07.12.2026:
  its image is the last one pushed;
- `app.enabled: true` (off by default) replaces the generator with the site application
  `siteapp` (in the generator image): a Deployment that builds the site on start and every
  `app.rescanHours` into the site volume (web serves the pages from there), with the
  sections from its database (the admin pages); web hands it sign-in and the admin pages;
  the database (users, sessions, sections, limits, the logs) is a PostgreSQL of your own
  (see [The database](#the-database));
- with `app.auth.enabled: true` the application signs people in with Google (any Google
  account) and serves the admin pages (`/admin`: the users, the sign-in log, sections, the player; see [admin.md](admin.md)) to the e-mails
  in `app.auth.admins` (at least one, or the chart does not render; signing in never makes
  anyone an administrator). The OAuth client (Google Cloud Console, "Web application",
  redirect URI `https://<domain>/auth/google/callback`) is in a Secret made outside the
  chart (`app.auth.secretName`, keys `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`;
  `helm install`/`upgrade` stops without it); the application then reaches
  Google over HTTPS (its NetworkPolicy allows 443 to public addresses);
- without `app.enabled` (a static site) `generator` is a CronJob (`generator.schedule`) plus a Job after every install/upgrade;
  a finished generator Job is deleted after `generator.ttlSecondsAfterFinished` (a day by
  default), so one failed run does not leave a failed-Job alert firing for days;
  the built site lives on a ReadWriteOnce PVC (`site.storageClass`, `openebs-hostpath` by
  default), so the chart keeps every pod of the release on one node (`podAffinity`). With a
  node-local class the site is down while that node is; with a replicated one (OpenEBS
  Mayastor such as `mayastor-thin-r3`, Ceph RBD) the pods move to another node together. Gopher
  needs its network interface on that node: limit the nodes with `nodeSelector`. A changed
  `nodeSelector` that leaves the node the pods run on stalls the rollout: the new pods must
  join the old ones, which may not stay — scale the old ReplicaSets to zero (or delete them)
  by hand, the site is down for a minute. A preferred rule in `affinity` (say, a
  `podAntiAffinity` keeping the pods off the nodes of a busy storage service) never moves
  running pods by itself: the new ones follow the old through `podAffinity`. To move them,
  cordon the node, delete the old ReplicaSets and uncordon it. The site is down until the
  new node has pulled the images (a few minutes);
- the libraries are read from S3 directly, by the site application only (`app.enabled`): no
  volumes and no rclone in the cluster. A library's place, `at`, is written as rclone writes it,
  `<remote>:<bucket>/<path>`; the remotes — the server's address, the keys and, for an encrypted
  one, the passwords of rclone's crypt — are in `rclone.conf`, the key `configData` of the Secrets
  listed in `storage.secrets` (made outside the chart; `helm install`/`upgrade` stops without
  them). Only the application's pod has them, read-only, and reads them at its start: restart it
  after changing one. It sends the files itself, as they come (a listener costs it a few
  hundred kilobytes, whatever the file), and only reads: S3's keys may be read-only too. Its way
  out is opened by the network policy: HTTPS to public addresses (`storage.public`) and the S3
  servers inside the cluster that `storage.inCluster` names. gopherd gets the open sections' files
  from the application by a socket in the site volume, so the Gopher pod has neither the keys nor
  a way to the store. While the store is away the pages stay up, a scan stops and is
  tried again, and the last build stays. Or a library is a folder: your own claim with
  `type: existingClaim` (NFS, SMB, …) — the only way for a static site, without `app.enabled`;
- the tracker modules (MOD, XM, S3M, IT) can come from a second library, laid out the same
  way (a folder each, e.g. by artist): `modules.enabled: true` and its own `at`; the site
  serves it under `/modules/…` and its files make the "trackers" section; the same way
  `ay.enabled: true` adds the ZX Spectrum (AY) music, served under `/ay/…`, its PT3 files making
  the "zx" section;
- album libraries (FLAC, DSD; a folder of files is an album, a folder of folders an
  artist) are added as a list, `libraries` (needs `app.enabled`): each entry has an `id` and its
  `at`; its files are served at `/lib/<id>/…` through the
  application, which checks who may have them; a new library gets a section of its own
  after its first scan, closed (nobody sees it until users are ticked in the admin pages);
- Audius (audius.co, an open music platform) is one more library, `audius`, with
  `app.audius.appName` (the name its API is told; needs `app.enabled`): its charts
  (trending of the week, the month, all time, underground), a chart for each of a few
  genres, the week's trending playlists and the charts' first artists become folders at
  every scan, each group under its heading; a list that does not answer is asked again and,
  still silent, stays as it was the last time (a week at most); the section's page has a search of Audius's
  tracks (`/audius/search/<words>/`, made when asked for). The application checks every
  request for a track (`/lib/audius/<id>.mp3`) as for any library (the section, the
  limits, the log) and redirects the browser to Audius's storage: the visitors fetch the
  media themselves, not all of them through the server's one address (the catalog, the
  search and the checks stay on the server). The pages allow the player that storage
  (`app.audius.mediaSources`, web's `MEDIA_SOURCES`: CSP `connect-src`, `media-src`);
  storage elsewhere is streamed on through the application. Its section, `/audius/`, is
  made after the first scan, closed; the application then needs HTTPS out (the chart's
  network policy allows it);
- `gopherd` gets its own address through Multus (`gopher.network`) and listens on
  port 70 without root (the pod sysctl `net.ipv4.ip_unprivileged_port_start=0`); menus
  point to `gopher.host` (default: `domain`, the same name as the web); behind a proxy
  that forwards the Gopher port (an edge machine, HAProxy `send-proxy-v2` or `send-proxy`)
  list its addresses in `gopher.proxyProtocol.trustedSources`: connections from them must
  start with a PROXY protocol header (v1 or v2; without one, or a broken one, they are
  closed), and the client's address from it is the one in the log; anyone else is served
  as before, so direct clients keep working while the move goes on;
- the data volume: one more ReadWriteOnce PVC, `<release>-data` (`data.*`; class
  `data.storageClass`, empty: the site's — a node-local one would keep the pods on its
  node), for what a scan does not rebuild: the SoundFonts and
  MilkDrop in folders of their own (`soundfonts/`, `milkdrop/`). web and the
  Jobs mount only their folder (subPath, web read-only), and a
  Job's clean-up can't reach past its folder; an init container makes the folders first. It
  outlives the release (the SQLite database of before is at its root): `helm uninstall` and a deleted or pruned Argo CD application leave
  it (`data.keep`; delete it by hand); on a new one the Jobs download their files again;
- the SoundFonts for MIDI (the player's "MIDI SoundFont" option) live in the data volume's
  `soundfonts/` (`soundfonts.*`): after every install/upgrade a Job downloads the
  files of `soundfonts.list` (assets of the release
  [`soundfonts-1`](https://github.com/extoor/podcast-site/releases/tag/soundfonts-1) of this
  repository: GeneralUser GS and FluidR3_GM, about 180 MB) and checks their sha256; a file
  already there with the right sum is not downloaded again, a file no longer listed is
  removed. The web pod serves them under `/soundfonts/` (Range: the player fetches only the
  parts a song needs), the generator puts the list in the pages (the first is the default).
  `soundfonts.enabled: false` turns it off (MIDI then has no SoundFont);
- the player's MilkDrop plugin (`M` in the player) — its presets and textures — lives in
  the data volume's `milkdrop/` the same way (`milkdrop.*`): after
  every install/upgrade a Job downloads the archives of `milkdrop.archives` (assets of a
  release `milkdrop-<n>` of this repository: MilkDrop's original presets, Cream of the
  Crop and our texture set, about 14 MB), checks their sha256 and unpacks each into a folder
  of its name; one already there with the right sum is not downloaded again. The web pod
  serves them under `/milkdrop/` (presets and the textures' pictures only), the generator
  puts the plugin into the player (`MILKDROP_WASM`; the engine, the starter list and our own
  presets come with the generator image). `milkdrop.enabled: false` turns it off. A new
  release: `.github/workflows/milkdrop.yml` builds the archives on a tag `milkdrop-<n>` and
  publishes them only if their sums are those of `milkdrop.archives` for that tag — so put
  the new URLs and sums in the values first (the scripts `utils/milkviz-presets.sh` and
  `utils/milkviz-textures.sh` give the same archives in the dev container), then push the
  tag, then deploy: the Job fails, and the sync with it, while the release isn't there;
- how the S3 servers do is counted by the application (the wait for the first byte, failures, bytes; by
  server and purpose) and shown on the admin page "Storage" ([admin.md](admin.md#5-storage)); the
  history is Prometheus'. `app.metrics.enabled` makes a PodMonitor (the Prometheus Operator's CRD must
  be in the cluster; `labels` — what its `podMonitorSelector` asks for) and lets Prometheus in to
  `/metrics` on the checks' port, which is in no Service; `app.metrics.prometheus` — its Service's
  `url`, its `namespace` and `podLabels` (for the network policy). One Prometheus may have several sites:
  each asks only for the series of its own namespace;
- every pod passes Pod Security "restricted"; NetworkPolicy is deny by default
  (`networkPolicy.enabled`, on), and every way that is open is a policy of its own: web from Traefik
  (port 8080) and to the application (8082); the application to DNS, HTTPS on public addresses, S3
  (`storage.*`), its database, radiod (`app.live`), and from Prometheus (`app.metrics`); gopherd from anyone
  on its port; the SoundFont and MilkDrop Jobs to DNS and to HTTPS on public addresses.

## What the cluster needs

- Traefik with its CRDs (`traefik.io/v1alpha1`), entry points `web` and `websecure`, and the
  `redirect-scheme` middleware in namespace `traefik` (`ingressRoute.*` in the values);
- cert-manager and an issuer (`certificate.issuerRef`, default ClusterIssuer
  `zerossl-production`);
- the libraries in S3 (any server that speaks its API), reachable from the pods, or as
  volumes of your own;
- a StorageClass for the built site (`site.storageClass`, default `openebs-hostpath`; the
  data volume takes it unless `data.storageClass` is set);
- for Gopher: Multus with the macvlan and static CNI plugins (the chart makes the
  NetworkAttachmentDefinition), or `gopher.enabled: false`;
- a CNI that enforces NetworkPolicy (k3s does, with its built-in kube-router; flannel
  alone does not); DNS pods labelled as in `networkPolicy.dns` (CoreDNS in `kube-system`,
  `k8s-app: kube-dns`, by default); Traefik in `networkPolicy.traefikNamespace`;
- for sign-in (`app.auth`): PostgreSQL, e.g. by CloudNativePG ([The database](#the-database));
- for the SoundFonts and the MilkDrop archives: HTTPS from the cluster to github.com (and its
  download host `release-assets.githubusercontent.com`).

## 1. Your values, outside git

The repository is public: the real domain and internal addresses go to `deploy/local/`,
which is in `.gitignore`. For example `deploy/local/values.yaml`:

```yaml
domain: podcasts.example.org
gopher:
  network:                 # the pod's own address (Multus macvlan)
    enabled: true
    master: eth0.100       # the node interface (here VLAN 100 on eth0)
    address: 192.0.2.41/24
    gateway: 192.0.2.1
  proxyProtocol:           # optional: the proxy in front of the Gopher port
    trustedSources: [198.51.100.7/32]
web:
  server: nginx            # the default (image web-nginx)
  trustedProxies: [<traefik-pod-cidr>]   # default private_ranges
storage:
  secrets: [podcast-site-rclone]   # the Secrets with rclone.conf (step 2)
  inCluster:               # optional: an S3 server inside the cluster
    - { namespace: <namespace>, podLabels: { app: <s3> }, port: 9000 }
media:                     # required: the libraries' place in S3
  at: <remote>:<bucket>/<path/to/podcasts>
modules:                   # optional: the tracker modules
  enabled: true
  at: <remote>:<bucket>/<path/to/trackers>
ay:                        # optional: ZX Spectrum (AY) music
  enabled: true
  at: <remote>:<bucket>/<path/to/ay>
libraries:                 # optional: album libraries
  - { id: albums, at: "<remote>:<bucket>/<path/to/albums>" }
app:
  enabled: true            # the libraries in S3 need the application
  auth:                    # sign-in with Google; its Secret is made by hand
    enabled: true
    secretName: podcast-site-auth
    admins: [admin@example.org]
  database:                # with sign-in: "The database" below
    urlSecret: { name: podcast-site-db-app }
    caSecret: { name: podcast-site-db-ca }
    podLabels: { cnpg.io/cluster: podcast-site-db }
  audius:
    appName: <app-name>    # optional: Audius as the library "audius"
  live:                    # optional: "DAB+ radio" below
    url: http://radiod.radio:8090
    namespace: radio
```

All settings with comments are in `deploy/helm/podcast-site/values.yaml`.

## 2. The Secret with rclone.conf

The application reads the key `configData`: a whole `rclone.conf` with the libraries' remotes (S3
ones, and `crypt` over them; only these, not your other remotes). Of crypt it reads the standard
name encryption with the names in base32, and names not encrypted; what it cannot read right it
refuses at its start. If the configuration is password-protected, export an unencrypted copy with
`rclone config show`. The passwords in it are only obscured, not encrypted: the whole file is a
secret. Several Secrets are read together (`storage.secrets`), a remote's name in one of them only.

```sh
kubectl create namespace podcasts
kubectl -n podcasts create secret generic podcast-site-rclone --from-file=configData=rclone.conf
```

### A read-only S3 user for the site

Don't give the Secret your own (or the storage's admin) key: the site only reads, so give it
a user of its own that can read just the site's libraries: then a leaked Secret gives no more
than that. Keep the policy and the config with that
user's key in `deploy/local/` (ignored by git), for example `deploy/local/s3-read-policy.json`
and `deploy/local/rclone.conf`.

**1. The prefixes in the bucket.** With `crypt` and `directory_name_encryption = true` the
names in the bucket are encrypted. Standard name encryption is deterministic, so the
encrypted prefixes can be computed offline with the same keys:

```sh
rclone cryptdecode --reverse crypt: <path>/Podcasts <path>/Trackers <path>/AY
# <path>/Podcasts    <enc-path>/<enc-podcasts>
# ...
```

The S3 keys are these prefixes under the `crypt` section's `remote`
(`remote = <s3-remote>:<bucket>` → bucket `<bucket>`; with `<s3-remote>:<bucket>/<dir>`,
put `<dir>/` in front). Without `crypt`, take the plain paths.

**2. The policy** (`deploy/local/s3-read-policy.json`): list and read only under these
prefixes, nothing else. One pair per library (the prefix itself, which rclone checks with
HEAD, and everything under it):

```json
{
  "Version": "2012-10-17",
  "Statement": [
    { "Effect": "Allow", "Action": ["s3:GetBucketLocation"],
      "Resource": ["arn:aws:s3:::<bucket>"] },
    { "Effect": "Allow", "Action": ["s3:ListBucket"],
      "Resource": ["arn:aws:s3:::<bucket>"],
      "Condition": { "StringLike": { "s3:prefix": [
        "<enc-path>/<enc-podcasts>", "<enc-path>/<enc-podcasts>/*",
        "<enc-path>/<enc-trackers>", "<enc-path>/<enc-trackers>/*",
        "<enc-path>/<enc-ay>",       "<enc-path>/<enc-ay>/*" ] } } },
    { "Effect": "Allow", "Action": ["s3:GetObject"],
      "Resource": [
        "arn:aws:s3:::<bucket>/<enc-path>/<enc-podcasts>", "arn:aws:s3:::<bucket>/<enc-path>/<enc-podcasts>/*",
        "arn:aws:s3:::<bucket>/<enc-path>/<enc-trackers>", "arn:aws:s3:::<bucket>/<enc-path>/<enc-trackers>/*",
        "arn:aws:s3:::<bucket>/<enc-path>/<enc-ay>",       "arn:aws:s3:::<bucket>/<enc-path>/<enc-ay>/*" ] }
  ]
}
```

Check it parses: `python3 -m json.tool deploy/local/s3-read-policy.json`.

**3. The user** (MinIO, `mc` with an admin key; `<alias>` — the storage's alias). Older
`mc` releases (2020) spell two commands differently, shown on the right:

```sh
umask 077
SECRET=$(openssl rand -base64 48 | tr -dc 'A-Za-z0-9' | cut -c1-40)
mc admin policy create <alias> podcast-site-read deploy/local/s3-read-policy.json   # old: policy add
mc admin user add <alias> podcast-site "$SECRET"
mc admin policy attach <alias> podcast-site-read --user podcast-site               # old: policy set ... user=podcast-site
mc admin user info <alias> podcast-site
```

Give the admin key to `mc alias set` / `mc config host add` (old) rather than an
`MC_HOST_<alias>` URL: a secret with `+` or `/` breaks in the URL. Other S3 storages take
the same policy JSON (AWS IAM, Ceph RGW, Garage has its own per-bucket keys).

**4. The config for the Secret** (`deploy/local/rclone.conf`): your `crypt` section as is,
and the S3 remote with the new key:

```ini
[<s3-remote>]
type = s3
provider = Minio
env_auth = false
access_key_id = podcast-site
secret_access_key = <secret>
endpoint = https://s3.example.org

[crypt]
type = crypt
remote = <s3-remote>:<bucket>
filename_encryption = standard
directory_name_encryption = true
password = <as in your config>
password2 = <as in your config>
```

**5. Check it before the cluster** — reads work, everything else is denied:

```sh
R="rclone --config deploy/local/rclone.conf --retries 1 --low-level-retries 1"
$R lsf -R --files-only crypt:<path>/Podcasts | wc -l   # the same count as with your own key
$R lsf crypt:<path>                                     # AccessDenied
$R lsf <s3-remote>:                                     # AccessDenied (no bucket list)
```

(In zsh a command in a variable isn't split into words: use an array, `R=(rclone --config …)`
and `"${R[@]}"`.)

**6. Replace the Secret and restart the application** (in beta — the same with `-n podcasts-beta`):

```sh
kubectl -n podcasts create secret generic podcast-site-rclone \
  --from-file=configData=deploy/local/rclone.conf --dry-run=client -o yaml | kubectl apply -f -
kubectl -n podcasts rollout restart deploy/podcast-site-app
kubectl -n podcasts logs -f deploy/podcast-site-app
```

The scan must find as many files as before. If the site used an admin key until now, rotate
that key afterwards: it has been in the cluster's Secrets.

## 3. Install

```sh
helm upgrade --install podcast-site deploy/helm/podcast-site -n podcasts -f deploy/local/values.yaml
kubectl -n podcasts get pods -w
```

With `app.enabled` the application builds the site at its start (its log: `kubectl -n podcasts logs
deploy/podcast-site-app`); its database must be there before. Without it a Job does
(`podcast-site-generator-init`). The web and Gopher pods become ready when the site is built. Check:

```sh
kubectl -n podcasts get pods,certificate,ingressroute
kubectl -n podcasts exec deploy/podcast-site-gopherd -- /usr/local/bin/gopherd --check 127.0.0.1:70
kubectl -n podcasts logs deploy/podcast-site-web | tail -3
```

## Network

- DNS of `domain` points to the public address; ports 80 and 443 go to Traefik (the HTTP-01
  check of cert-manager needs port 80).
- Port 70 of the public address is forwarded to the Gopher pod's own address. Its answers must
  leave through the same interface, or the connection never opens. With
  `gopher.network.gateway` the chart routes `0.0.0.0/1` and `128.0.0.0/1` through it: more
  specific than the pod's default route on `eth0`, which Multus' `default-route` does not
  always replace (it did not with k3s/flannel). The cluster network stays on `eth0`. SNAT on the
  router works too. To look inside the distroless pod:
  `kubectl debug -it <pod> --image=nicolaka/netshoot --profile=netadmin -- ip route`.
- NetworkPolicy (`networkPolicy`): the kubelet's probes come from the node and are not
  subject to it; traffic on gopherd's own macvlan interface bypasses the node's rules (the
  Gopher port is public anyway). If the SoundFont Job cannot resolve or reach GitHub, look
  at `networkPolicy.dns` first: your DNS pods' namespace and labels.
- The visitor's address reaches the access log (the first field) only if Traefik sees it
  (`externalTrafficPolicy: Local` on its Service, no SNAT before it) and its pods are in
  `web.trustedProxies`.

## The database

With sign-in the application keeps its users, sessions, passkeys, the app's devices, sections, limits,
logs and the lasting ids of the catalog's files in PostgreSQL. The chart does not make it: any server of version 18 or
newer will do (it makes the ids, `uuidv7()`), in the release's namespace. With
[CloudNativePG](https://cloudnative-pg.io) it is a `Cluster`; the operator makes the Secrets the chart asks for
(`<name>-app` with the address, `<name>-ca` with the authority of its certificate):

```yaml
apiVersion: postgresql.cnpg.io/v1
kind: Cluster
metadata: { name: podcast-site-db, namespace: podcasts }
spec:
  instances: 3
  imageName: ghcr.io/cloudnative-pg/postgresql:18.7-system-trixie
  storage: { storageClass: <class>, size: 2Gi }
  bootstrap:
    initdb: { database: site, owner: site }
---
apiVersion: networking.k8s.io/v1
kind: NetworkPolicy
metadata: { name: podcast-site-db-from-app, namespace: podcasts }
spec:
  podSelector: { matchLabels: { cnpg.io/cluster: podcast-site-db } }
  policyTypes: [Ingress]
  ingress:
    - from: [{ podSelector: { matchLabels: { app.kubernetes.io/component: app } } }]
      ports: [{ port: 5432, protocol: TCP }]
```

```yaml
app:
  database:
    urlSecret: { name: podcast-site-db-app }
    caSecret: { name: podcast-site-db-ca }
    podLabels: { cnpg.io/cluster: podcast-site-db }
```

Three instances outlive a node; one is enough for a trial. If the namespace denies traffic by default, the
instances also need each other (5432, 8000), the operator (8000) and the Kubernetes API. One site has one
database: production and beta do not share theirs. Its backups are the operator's (a `ScheduledBackup`): the
application makes none.

- The connection is TLS 1.3, the server's certificate and name checked; without it only with `?sslmode=disable` in
  the address and no `caSecret`. A renewed authority is taken from the Secret by itself; after a change of the
  password restart the application.
- The tables are made and changed by the application at its start. A database newer than the program (an image
  rolled back) is not used: sign-in stays off, the log says why.
- **From SQLite.** Before 0.10.0 the database was `/data/siteapp.db` on the data volume. At the first start on an
  empty database its data comes over by itself, all or nothing; the log counts the rows. It must have been opened by
  siteapp 0.9 once. The file stays as it was: the image before with this file is the way back, without what has
  happened since.
- **While it is away** the open sections, their files, Gopher and the player work; sign-in, the closed sections and the
  admin pages answer 503, and come back by themselves. The application may even start without it: it remembers the
  sections in `sections.json` on the site volume.

## DAB+ radio (radiod)

[radiod](https://github.com/extoor/dab-radiod) takes one DAB+ ensemble from an RTL-SDR dongle behind `rtl_tcp`
and gives its stations to the sites. `rtl_tcp` takes one client at a time, so radiod is one
deployment of its own chart, in its own namespace, and every site —
production and beta alike — is its client over HTTP: a station is decoded once, however many
listen. Since 0.6.0 (23.12.2026) it is a project of its own: the chart, the image and the example of the
Application are there; `radiod/` and `deploy/helm/radiod` here are the copy of before, not developed any
more. Its values:

```yaml
rtl: 192.0.2.10:1234      # rtl_tcp; a host name needs rtlCidr as well
channel: 11D              # the ensemble's Band III channel
gain: "29.7"              # dB, or auto
avoidNodes: |             # nodes that cannot reach the dongle's network
  <node-1>
  <node-2>
clients:                  # who may listen: namespace → the labels of its pods
  podcasts: { app.kubernetes.io/name: podcast-site, app.kubernetes.io/component: app }
  podcasts-beta: { app.kubernetes.io/name: podcast-site, app.kubernetes.io/component: app }
```

and in each site's values (with `app.enabled`):

```yaml
app:
  live:
    url: http://radiod.radio:8090   # radiod's Service
    namespace: radio                # for the network policy app → radiod
```

- `rtl_tcp` has no authentication: radiod's network policy lets it reach only `rtl_tcp`
  (`rtl`'s address and port, or `rtlCidr`) and only the `clients` reach it (port 8090). Close
  the dongle's port on its host to everyone but the nodes radiod may run on.
- `avoidNodes` (host names, one per line) keeps radiod off the nodes that cannot reach the
  dongle; `nodeSelector`, `tolerations` and `affinity` are its own.
- The site's application adds the radio as the library `live`: the ensemble's stations as
  one folder, each played live through the application (`/lib/live/<SId>.loas`, nginx passes
  the stream on unbuffered). Its section «QUASAR / LIVE» (`live/`) is made after the first
  scan, closed: tick its listeners in the admin pages (rebroadcast rights: keep it closed).
- Image: `ghcr.io/extoor/dab-radiod`; its versions and updates are described in its repository.
- Check: `kubectl -n radio port-forward deploy/radiod 8090` and `curl localhost:8090/stations`
  — the ensemble, its stations and the receiver's state.

## Updates

The images are `latest` with `pullPolicy: Always`, rebuilt from `main` and weekly. To take
them and rebuild the site at once (otherwise it is rebuilt on its schedule):

```sh
helm upgrade --install podcast-site deploy/helm/podcast-site -n podcasts -f deploy/local/values.yaml
kubectl -n podcasts rollout restart deploy/podcast-site-app deploy/podcast-site-web deploy/podcast-site-gopherd
```

The application rebuilds the site at its start. Without `app.enabled` leave `deploy/podcast-site-app` out and run
the generator: `kubectl -n podcasts create job --from=cronjob/podcast-site-generator podcast-site-build-now`.

With ArgoCD the first command is `argocd app sync podcast-site` (or wait for the automated
sync). Argo CD alone does not see a new image: the tag stays `latest`, the manifests don't
change. With Image Updater (below) new images roll out by themselves.

The web server rolls out without a gap: the new pod is ready before the old one goes
(`maxUnavailable: 0`), and the old one keeps serving `web.drainSeconds` (5) after it is taken
out of the Service, then finishes what it serves (nginx stops on SIGQUIT). A live stream is
cut then all the same; the player takes it again within a second. The application cannot do
the same (one writer of the site volume: `Recreate`), so a new app image is a few seconds without
pages.

## ArgoCD

`deploy/argocd/application.yaml` is an example; keep your copy with the real values in
`deploy/local/` (the same values as in `deploy/local/values.yaml`). The application follows
`main`: push the changes there first. Coming from a Helm install: delete only the Helm release
record, ArgoCD takes over the running objects. Do not `helm uninstall`, it deletes the PVC with
the built site.

```sh
kubectl -n podcasts delete secret -l owner=helm,name=podcast-site
```

Then create the application, either with `kubectl`:

```sh
kubectl apply -f deploy/local/argocd-application.yaml
kubectl -n argocd get application podcast-site -w
```

or with the `argocd` CLI:

```sh
argocd login <argocd-host>
argocd app create -f deploy/local/argocd-application.yaml
argocd app wait podcast-site --health --sync --timeout 600
argocd app get podcast-site
```

The file turns on automated sync, so ArgoCD applies everything at once. To look at the diff
first, create the application with `--sync-policy none` (flags override the file):

```sh
argocd app create -f deploy/local/argocd-application.yaml --sync-policy none
argocd app diff podcast-site
argocd app sync podcast-site
argocd app set podcast-site --sync-policy automated --self-heal --auto-prune
```

Day to day:

```sh
argocd app get podcast-site --refresh
argocd app diff podcast-site
argocd app sync podcast-site
argocd app history podcast-site
```

- ArgoCD notices a new commit in `main` within about 3 minutes; `--refresh` makes it look now.
- Without `app.enabled` the `generator-init` Job runs as a Sync hook (not PostSync, which would wait for pods that
  only get healthy once the site is built): every sync rebuilds the site.
- The Secret check (`templates/checks.yaml`) needs the live cluster and is skipped in ArgoCD.
- The pods roll by themselves when the libraries or their places change (`checksum/storage`), not when the
  catalog is rebuilt.
- With `selfHeal` on, a manual change or `argocd app rollback` is reverted to what `main` says.

`deploy/kustomize/` is the same chart through kustomize (`kustomize build --enable-helm`) for
your own patches.

## New images without restarts by hand: Argo CD Image Updater

[Argo CD Image Updater](https://github.com/argoproj-labs/argocd-image-updater) (v1.x)
follows the `latest` tag of the images in GHCR. When CI pushes a new build, it sets
the Application's Helm parameter `image.tags.<image>` to `latest@sha256:<digest>`: the
manifests change, Argo CD syncs, the pods roll onto the new images, and the
site is rebuilt: by the new application at its start, or by the `generator-init` hook. Nothing is written to git
(write-back through the Argo CD API). The images are public, so it needs no registry
credentials.

Install the controller with its Helm chart into the Argo CD namespace (the chart installs
the `ImageUpdater` CRD too), then its configuration, `deploy/argocd/image-updater.yaml` (an
`ImageUpdater` resource: the three images, strategy `digest`, platforms amd64 and arm64;
the generator's with `forceUpdate: true`: without `app.enabled` it runs only from the
CronJob and its Sync hook Job, which is deleted once done, so its image is not among the
Application's images, and without the flag the updater skips it — the site would be built
by the old generator).
Chart 1.5.0 ships v1.5.0; `image.tag` takes the v1.5.1 build (the same CRD; a newer Go
for CVE-2026-78659 and Argo CD 3.6.2) until a chart with it comes out:

```sh
helm repo add argo https://argoproj.github.io/argo-helm
helm repo update argo
helm upgrade --install argocd-image-updater argo/argocd-image-updater -n argocd --version 1.5.0 --set image.tag=v1.5.1
kubectl apply -n argocd -f deploy/argocd/image-updater.yaml
```

It checks the registry every 2 minutes. To see what it did:

```sh
kubectl -n argocd logs deploy/argocd-image-updater-controller --since 10m | grep podcast-site
argocd app get podcast-site --show-params
```

The parameters live in the Application, not in git: applying your
`deploy/local/argocd-application.yaml` again drops them, and Image Updater sets them anew
within a couple of minutes.

## Beta environment

New features are tried on a beta site first, deployed the same way as production: the
long-lived branch `beta` (`main` plus the features being tried, merged into it) →
CI builds the images with the tag `beta` from every push to it → the Argo CD application
`podcast-site-beta` installs the chart from that branch into the namespace
`podcasts-beta`, and Image Updater rolls out each new `beta` build (the second entry in
`deploy/argocd/image-updater.yaml`). Beta has no Gopher (`gopher.enabled: false`; the
pages link to production's Gopher), its own domain, certificate, volumes and
database.

`deploy/argocd/application-beta.yaml` is the example; your copy with the real domain goes
to `deploy/local/`. Beta needs its own copy of the Secret with rclone.conf, with sign-in a database and a Google client's Secret of its own ([The database](#the-database)), and a DNS record for its
domain (to the same Traefik as production):

```sh
kubectl create namespace podcasts-beta
kubectl -n podcasts-beta create secret generic podcast-site-rclone --from-file=configData=rclone.conf
kubectl apply -f deploy/local/argocd-application-beta.yaml
kubectl apply -n argocd -f deploy/argocd/image-updater.yaml
```

Trying a feature: merge its branch into `beta` and push (beta takes commits without pull
requests; CI checks every push). When it is good, the feature branch goes to `main`
through a pull request as usual; `beta` is brought up to `main` again by merging `main`
into it.

## When something goes wrong

See [troubleshooting.md](troubleshooting.md): Helm, the generator, the libraries in S3, the web and the
Gopher network, step by step.
