[English](deploy.md) | [Українська](deploy.uk.md) | **Русский**

# Развёртывание в Kubernetes

<a href="cluster.svg"><img src="cluster.svg" alt="Релиз в кластере: пространства имён, поды, тома, сетевые политики" width="100%"></a>

<sub>Клик откроет её отдельно, увеличивайте масштабом браузера.</sub>

Всё разворачивает Helm-чарт `deploy/helm/podcast-site`:

- домен пишется один раз — `domain` (и при желании `extraDomains`); из него берутся
  `Certificate` cert-manager, оба `IngressRoute` Traefik (`web`, порт 80, перенаправляет на
  HTTPS через middleware `redirect-scheme`; у `websecure` middleware нет) и базовый адрес
  в плейлистах;
- веб-сервер — nginx (`web.server: nginx`, образ `web-nginx`), при сборке образ берёт
  последний nginx (не реже раза в неделю). `web.server: caddy` (образ `web`,
  `caddy/Caddyfile`) ещё работает, но с 07.12.2026 не собирается и не сверяется с nginx:
  его образ — последний отправленный;
- `app.enabled: true` (по умолчанию выключено) заменяет генератор приложением сайта
  `siteapp` (в образе generator): Deployment, который собирает сайт при запуске и каждые
  `app.rescanHours` и пишет его в том сайта (страницы отдаёт веб), с разделами из своей базы
  (админка); веб передаёт ему вход и страницы админки; база (пользователи, сессии, разделы,
  лимиты, журналы) — ваш собственный PostgreSQL (см. [База](#база));
- с `app.auth.enabled: true` приложение пускает через Google (любой аккаунт Google) и
  отдаёт страницы админки (`/admin`: пользователи, журнал входов, разделы, плеер; см. [admin.ru.md](admin.ru.md)) адресам из `app.auth.admins`
  (хотя бы один, иначе чарт не рендерится; вход никого не делает администратором).
  OAuth-клиент (Google Cloud Console, «Web application», redirect URI
  `https://<domain>/auth/google/callback`) — в Secret, созданном вне чарта
  (`app.auth.secretName`, ключи `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`; без него
  `helm install`/`upgrade` останавливается); приложение тогда ходит к Google по HTTPS
  (его NetworkPolicy разрешает 443 на публичные адреса);
- без `app.enabled` (статический сайт) `generator` — CronJob (`generator.schedule`) и Job после каждой установки/обновления;
  законченный Job генератора удаляется через `generator.ttlSecondsAfterFinished` (по умолчанию
  сутки), чтобы одно неудачное выполнение не оставляло алерт об упавшем Job на несколько дней;
  собранный сайт лежит на PVC ReadWriteOnce (`site.storageClass`, по умолчанию
  `openebs-hostpath`), поэтому чарт держит все поды релиза на одной ноде (`podAffinity`).
  С локальным классом сайт лежит, пока лежит эта нода; с реплицируемым (OpenEBS Mayastor,
  например `mayastor-thin-r3`, Ceph RBD) поды вместе переезжают на другую. Gopher'у на этой
  ноде нужен его сетевой интерфейс — ограничьте ноды через `nodeSelector`. Изменённый
  `nodeSelector`, исключающий ноду, на которой поды работают, останавливает выкатку: новые поды
  должны быть рядом со старыми, а тем там оставаться нельзя — старые ReplicaSet'ы уменьшите до
  нуля (или удалите) вручную, сайт лежит минуту. Мягкое правило в `affinity` (скажем,
  `podAntiAffinity`, держащее поды подальше от нод нагруженного хранилища) работающие поды само
  не переносит: новые идут за старыми по `podAffinity`. Чтобы перенести, закройте ноду
  (`cordon`), удалите старые ReplicaSet'ы и откройте её. Сайт лежит, пока новая нода не скачает
  образы (несколько минут);
- медиатеки читаются из S3 напрямую, и только приложением сайта (`app.enabled`): ни томов, ни
  rclone в кластере. Место медиатеки, `at`, пишется, как у rclone, — `<remote>:<бакет>/<путь>`; сами
  remote'ы — адрес сервера, ключи и, у зашифрованного, пароли rclone crypt — в `rclone.conf`,
  ключ `configData` Secret'ов из списка `storage.secrets` (создаются вне чарта; без них
  `helm install`/`upgrade` останавливается). Они есть только в поде приложения, только на чтение,
  и читаются при его запуске: сменили Secret — перезапустите его. Файлы оно отдаёт само, по мере
  поступления (слушатель стоит несколько сотен килобайт, каким бы ни был файл), и только читает:
  ключам S3 тоже хватит прав на чтение. Выход ему открывает сетевая политика: HTTPS на публичные
  адреса (`storage.public`) и S3 внутри кластера, названные в `storage.inCluster`. gopherd берёт
  файлы открытых разделов у приложения через сокет в томе сайта, так что у пода Gopher нет ни
  ключей, ни дороги к хранилищу. Пока хранилище недоступно, страницы работают, скан
  останавливается и повторяется, а прошлая сборка остаётся. Либо медиатека — папка: свой claim с
  `type: existingClaim` (NFS, SMB и т. п.) — единственный способ для статического сайта, без
  `app.enabled`;
- трекерные модули (MOD, XM, S3M, IT) могут лежать во второй медиатеке с тем же устройством
  (по папке, например, на автора): `modules.enabled: true` и свой `at`; сайт отдаёт её под
  `/modules/…`, а её файлы попадают в раздел трекеров; так же `ay.enabled: true` добавляет
  музыку ZX Spectrum (AY), она отдаётся под `/ay/…`, а её файлы PT3 составляют раздел ZX;
- медиатеки альбомов (FLAC, DSD; папка с файлами — альбом, папка из папок — исполнитель)
  добавляются списком `libraries` (нужен `app.enabled`): у каждой записи `id` и свой `at`; её
  файлы отдаются под `/lib/<id>/…` через приложение, которое проверяет, кому их можно;
  новая медиатека после первого скана получает свой раздел, закрытый (его никто не
  видит, пока в админке не отмечены пользователи);
- Audius (audius.co, открытая музыкальная платформа) — ещё одна медиатека, `audius`, с
  `app.audius.appName` (имя, которое получает его API; нужен `app.enabled`): его чарты
  (тренды недели, месяца, за всё время, underground), чарт для каждого из нескольких
  жанров, трендовые плейлисты недели и первые исполнители чартов становятся папками при
  каждом скане, каждая группа под своим заголовком; список, который не ответил,
  запрашивается ещё раз, а если молчит и дальше, остаётся таким, как был в прошлый раз
  (не дольше недели); на странице раздела есть поиск треков
  Audius (`/audius/search/<слова>/`, создаётся по запросу). Приложение проверяет каждый
  запрос трека (`/lib/audius/<id>.mp3`), как для любой медиатеки (раздел, лимиты,
  журнал), и перенаправляет браузер в хранилище Audius: посетители скачивают медиа сами,
  а не все через один адрес сервера (каталог, поиск и проверки остаются на сервере).
  Страницы разрешают плееру это хранилище (`app.audius.mediaSources`, `MEDIA_SOURCES` у
  web: CSP `connect-src`, `media-src`); другое хранилище передаётся дальше через
  приложение. Его раздел, `/audius/`, появляется после первого скана, закрытый;
  приложению тогда нужен HTTPS наружу (сетевая политика чарта это разрешает);
- `gopherd` получает свой адрес через Multus (`gopher.network`) и слушает порт 70
  без root (sysctl пода `net.ipv4.ip_unprivileged_port_start=0`); меню ссылаются на
  `gopher.host` (по умолчанию `domain` — то же имя, что у веба); за прокси, который
  пересылает порт Gopher (пограничная машина, HAProxy `send-proxy-v2` или `send-proxy`),
  его адреса — в `gopher.proxyProtocol.trustedSources`: соединения с них обязаны
  начинаться с заголовка протокола PROXY (v1 или v2; без него или с битым — закрываются),
  и в журнале — адрес клиента из него; остальных обслуживают как раньше, так что прямые
  клиенты работают, пока идёт переезд;
- том данных: ещё один PVC ReadWriteOnce, `<release>-data` (`data.*`; класс —
  `data.storageClass`, пусто — как у сайта; локальный на ноде держал бы поды на своей ноде),
  для того, что скан не пересобирает: SoundFont'ы и MilkDrop — в
  своих папках (`soundfonts/`, `milkdrop/`). Веб и Job'ы монтируют только свою папку
  (subPath, веб — только на чтение), а уборка Job'а не выходит за его
  папку; папки заранее создаёт init-контейнер. Том переживает релиз (в его корне остаётся прежняя база SQLite): `helm uninstall` и
  удалённое или убранное (prune) приложение Argo CD его оставляют (`data.keep`; удаляйте
  вручную); на новом томе Job'ы качают свои файлы заново;
- SoundFont'ы для MIDI (опция плеера «MIDI SoundFont») лежат в папке `soundfonts/` тома
  данных (`soundfonts.*`): после каждой установки/обновления Job качает файлы
  из `soundfonts.list` (ассеты релиза
  [`soundfonts-1`](https://github.com/extoor/podcast-site/releases/tag/soundfonts-1) этого
  репозитория: GeneralUser GS и FluidR3_GM, около 180 МБ) и проверяет их sha256; файл, который
  уже есть и с верной суммой, заново не качается, файл, которого больше нет в списке,
  удаляется. Веб-под отдаёт их под `/soundfonts/` (Range: плеер качает только нужные песне
  части), генератор вписывает список в страницы (первый — по умолчанию).
  `soundfonts.enabled: false` выключает это (тогда MIDI без SoundFont);
- плагин MilkDrop в плеере (`M`) — его пресеты и текстуры — так же в папке `milkdrop/`
  тома данных (`milkdrop.*`): после каждого install/upgrade Job
  скачивает архивы `milkdrop.archives` (ассеты релиза `milkdrop-<n>` этого репозитория:
  оригинальные пресеты MilkDrop, Cream of the Crop и наш набор текстур, около 14 МБ),
  проверяет их sha256 и распаковывает каждый в папку с его именем; уже лежащий с верной
  суммой повторно не скачивается. Веб-под отдаёт их под `/milkdrop/` (только пресеты и
  картинки текстур), генератор включает плагин в плеере (`MILKDROP_WASM`; движок, стартовый
  список и наши пресеты — в образе генератора). `milkdrop.enabled: false` выключает это. Новый
  релиз: `.github/workflows/milkdrop.yml` собирает архивы по тегу `milkdrop-<n>` и публикует
  их, только если их суммы — те, что в `milkdrop.archives` для этого тега, — так что сначала
  новые адреса и суммы в values (скрипты `utils/milkviz-presets.sh` и
  `utils/milkviz-textures.sh` дают в dev-контейнере те же архивы), потом push тега, потом
  деплой: пока релиза нет, Job падает, а с ним и синхронизация;
- как работают серверы S3, считает приложение (ожидание первого байта, сбои, байты; по серверу и
  назначению), а показывает страница админки «Хранилища» ([admin.ru.md](admin.ru.md#5-хранилища)); историю
  хранит Prometheus. `app.metrics.enabled` создаёт PodMonitor (в кластере должен быть CRD Prometheus
  Operator; `labels` — то, чего требует его `podMonitorSelector`) и пускает Prometheus к `/metrics` на
  порту проверок, которого нет ни в одном Service; `app.metrics.prometheus` — `url` его Service, его
  `namespace` и `podLabels` (для сетевой политики). У одного Prometheus может быть несколько сайтов:
  каждый спрашивает только ряды своего пространства имён;
- все поды проходят Pod Security «restricted»; NetworkPolicy — запрет по умолчанию
  (`networkPolicy.enabled`, включено), а каждый открытый путь — отдельная политика: веб от Traefik
  (порт 8080) и к приложению (8082); приложение — к DNS, HTTPS на публичных адресах, S3 (`storage.*`),
  своей базе, radiod (`app.live`) и от Prometheus (`app.metrics`); gopherd — от кого угодно на его порт;
  Job'ы SoundFont'ов и MilkDrop — к DNS и HTTPS на публичных адресах.

## Что нужно в кластере

- Traefik с CRD (`traefik.io/v1alpha1`), точками входа `web` и `websecure` и middleware
  `redirect-scheme` в неймспейсе `traefik` (`ingressRoute.*` в values);
- cert-manager и издатель сертификатов (`certificate.issuerRef`, по умолчанию ClusterIssuer
  `zerossl-production`);
- медиатеки в S3 (любой сервер с его API), доступном из подов, либо своими томами;
- StorageClass для собранного сайта (`site.storageClass`, по умолчанию `openebs-hostpath`;
  том данных берёт его, если не задан `data.storageClass`);
- для Gopher — Multus с CNI-плагинами macvlan и static (NetworkAttachmentDefinition создаёт
  чарт), или `gopher.enabled: false`;
- CNI, который выполняет NetworkPolicy (k3s — да, встроенным kube-router; один flannel —
  нет); поды DNS с метками, как в `networkPolicy.dns` (по умолчанию CoreDNS в `kube-system`,
  `k8s-app: kube-dns`); Traefik в `networkPolicy.traefikNamespace`;
- для входа (`app.auth`): PostgreSQL, например от CloudNativePG ([База](#база));
- для SoundFont'ов и архивов MilkDrop — HTTPS из кластера к github.com (и его хосту
  загрузок `release-assets.githubusercontent.com`).

## 1. Свои значения — вне git

Репозиторий публичный: настоящий домен и внутренние адреса кладутся в `deploy/local/`,
он в `.gitignore`. Например, `deploy/local/values.yaml`:

```yaml
domain: podcasts.example.org
gopher:
  network:                 # the pod's own address (Multus macvlan)
    enabled: true
    master: eth0.100       # интерфейс ноды (здесь VLAN 100 на eth0)
    address: 192.0.2.41/24
    gateway: 192.0.2.1
  proxyProtocol:           # необязательно: прокси перед портом Gopher
    trustedSources: [198.51.100.7/32]
web:
  server: nginx            # по умолчанию (образ web-nginx)
  trustedProxies: [<traefik-pod-cidr>]   # по умолчанию private_ranges
storage:
  secrets: [podcast-site-rclone]   # Secret'ы с rclone.conf (шаг 2)
  inCluster:               # по желанию: S3 внутри кластера
    - { namespace: <namespace>, podLabels: { app: <s3> }, port: 9000 }
media:                     # обязательно: место медиатеки в S3
  at: <remote>:<bucket>/<path/to/podcasts>
modules:                   # по желанию: трекерные модули
  enabled: true
  at: <remote>:<bucket>/<path/to/trackers>
ay:                        # по желанию: музыка ZX Spectrum (AY)
  enabled: true
  at: <remote>:<bucket>/<path/to/ay>
libraries:                 # по желанию: медиатеки альбомов
  - { id: albums, at: "<remote>:<bucket>/<path/to/albums>" }
app:
  enabled: true            # медиатекам в S3 нужно приложение
  auth:                    # вход через Google; его Secret создаётся вручную
    enabled: true
    secretName: podcast-site-auth
    admins: [admin@example.org]
  database:                # вместе с входом: ниже, «База»
    urlSecret: { name: podcast-site-db-app }
    caSecret: { name: podcast-site-db-ca }
    podLabels: { cnpg.io/cluster: podcast-site-db }
  audius:
    appName: <app-name>    # по желанию: Audius медиатекой "audius"
  live:                    # по желанию: ниже, «Радио DAB+»
    url: http://radiod.radio:8090
    namespace: radio
```

Все параметры с комментариями — в `deploy/helm/podcast-site/values.yaml`.

## 2. Secret с rclone.conf

Приложение читает ключ `configData` — весь `rclone.conf` с remote'ами медиатек (S3 и `crypt` над
ними; только их, без других ваших remote'ов). Из crypt оно читает стандартное шифрование имён с
именами в base32 и незашифрованные имена; что не может прочитать правильно — отвергает при запуске.
Если конфигурация зашифрована паролем, выгрузите незашифрованную копию через `rclone config show`.
Пароли в ней только замаскированы, а не зашифрованы: секрет — весь файл. Несколько Secret'ов читаются
вместе (`storage.secrets`), имя remote'а — только в одном из них.

```sh
kubectl create namespace podcasts
kubectl -n podcasts create secret generic podcast-site-rclone --from-file=configData=rclone.conf
```

### Пользователь S3 только для чтения

Не кладите в Secret свой ключ (тем более администратора хранилища): сайт только читает, так
что дайте ему отдельного пользователя, который читает только медиатеки сайта.
Тогда и утёкший Secret не даст больше этого.
Политику и конфиг с ключом этого пользователя держите в `deploy/local/` (в `.gitignore`),
например `deploy/local/s3-read-policy.json` и `deploy/local/rclone.conf`.

**1. Префиксы в бакете.** С `crypt` и `directory_name_encryption = true` имена в бакете
зашифрованы. Стандартное шифрование имён детерминировано, поэтому зашифрованные префиксы
считаются без сети, теми же ключами:

```sh
rclone cryptdecode --reverse crypt: <path>/Podcasts <path>/Trackers <path>/AY
# <path>/Podcasts    <enc-path>/<enc-podcasts>
# ...
```

Ключи в S3 — эти префиксы внутри `remote` секции `crypt`
(`remote = <s3-remote>:<bucket>` → бакет `<bucket>`; при `<s3-remote>:<bucket>/<dir>` спереди
добавьте `<dir>/`). Без `crypt` берите обычные пути.

**2. Политика** (`deploy/local/s3-read-policy.json`): список и чтение только под этими
префиксами, больше ничего. По паре на медиатеку (сам префикс — rclone проверяет его
запросом HEAD — и всё под ним):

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

Проверка, что JSON разбирается: `python3 -m json.tool deploy/local/s3-read-policy.json`.

**3. Пользователь** (MinIO, `mc` с ключом администратора; `<alias>` — alias хранилища).
В старых `mc` (2020) две команды пишутся иначе — справа:

```sh
umask 077
SECRET=$(openssl rand -base64 48 | tr -dc 'A-Za-z0-9' | cut -c1-40)
mc admin policy create <alias> podcast-site-read deploy/local/s3-read-policy.json   # old: policy add
mc admin user add <alias> podcast-site "$SECRET"
mc admin policy attach <alias> podcast-site-read --user podcast-site               # old: policy set ... user=podcast-site
mc admin user info <alias> podcast-site
```

Ключ администратора передавайте через `mc alias set` / `mc config host add` (старый), а не
URL в `MC_HOST_<alias>`: секрет с `+` или `/` в URL ломается. Другие S3-хранилища принимают
тот же JSON политики (AWS IAM, Ceph RGW; у Garage свои ключи на бакет).

**4. Конфиг для Secret** (`deploy/local/rclone.conf`): ваша секция `crypt` как есть и
S3-remote с новым ключом:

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
password = <как в вашем конфиге>
password2 = <как в вашем конфиге>
```

**5. Проверка до кластера** — чтение работает, остальное запрещено:

```sh
R="rclone --config deploy/local/rclone.conf --retries 1 --low-level-retries 1"
$R lsf -R --files-only crypt:<path>/Podcasts | wc -l   # столько же, сколько со своим ключом
$R lsf crypt:<path>                                     # AccessDenied
$R lsf <s3-remote>:                                     # AccessDenied (нет списка бакетов)
```

(В zsh команда в переменной не делится на слова: используйте массив, `R=(rclone --config …)`
и `"${R[@]}"`.)

**6. Замените Secret и перезапустите приложение** (на бете — то же с `-n podcasts-beta`):

```sh
kubectl -n podcasts create secret generic podcast-site-rclone \
  --from-file=configData=deploy/local/rclone.conf --dry-run=client -o yaml | kubectl apply -f -
kubectl -n podcasts rollout restart deploy/podcast-site-app
kubectl -n podcasts logs -f deploy/podcast-site-app
```

Скан должен найти столько же файлов, сколько раньше. Если до этого сайт ходил с ключом
администратора, смените этот ключ: он лежал в Secret'ах кластера.

## 3. Установка

```sh
helm upgrade --install podcast-site deploy/helm/podcast-site -n podcasts -f deploy/local/values.yaml
kubectl -n podcasts get pods -w
```

С `app.enabled` сайт собирает приложение при запуске (его лог: `kubectl -n podcasts logs
deploy/podcast-site-app`); его база должна быть создана раньше. Без него — Job
(`podcast-site-generator-init`). Поды веба и Gopher становятся готовыми, когда сайт собран. Проверка:

```sh
kubectl -n podcasts get pods,certificate,ingressroute
kubectl -n podcasts exec deploy/podcast-site-gopherd -- /usr/local/bin/gopherd --check 127.0.0.1:70
kubectl -n podcasts logs deploy/podcast-site-web | tail -3
```

## Сеть

- DNS-имя `domain` указывает на публичный адрес; порты 80 и 443 ведут на Traefik (проверке
  HTTP-01 у cert-manager нужен порт 80).
- Порт 70 публичного адреса переадресуется на собственный адрес пода Gopher. Ответы должны
  уходить через тот же интерфейс, иначе соединение не установится. С `gopher.network.gateway`
  чарт ставит через шлюз маршруты `0.0.0.0/1` и `128.0.0.0/1`: они точнее маршрута по умолчанию
  на `eth0`, который `default-route` Multus заменяет не всегда (с k3s/flannel — нет). Сеть
  кластера остаётся на `eth0`. SNAT на маршрутизаторе тоже решает задачу. Заглянуть в
  distroless-под: `kubectl debug -it <под> --image=nicolaka/netshoot --profile=netadmin -- ip route`.
- NetworkPolicy (`networkPolicy`): пробы kubelet идут с самой ноды, политика их не
  ограничивает; трафик на собственном macvlan-интерфейсе gopherd идёт мимо правил ноды (порт
  Gopher и так публичный). Если Job SoundFont'ов не может найти или достать GitHub, сначала
  проверьте `networkPolicy.dns`: неймспейс и метки ваших подов DNS.
- Адрес посетителя попадает в лог доступа (первое поле), только если его видит Traefik
  (`externalTrafficPolicy: Local` у его Service, без SNAT перед ним), а поды Traefik входят в
  `web.trustedProxies`.

## База

Со входом приложение держит пользователей, сессии, passkey, устройства приложения, разделы, лимиты, журналы и
постоянные номера файлов каталога в PostgreSQL. Чарт её не создаёт: подойдёт любой сервер версии 18 или новее (номера
выдаёт он, `uuidv7()`) в пространстве имён релиза. С
[CloudNativePG](https://cloudnative-pg.io) это `Cluster`; оператор сам делает Secret'ы, которых просит чарт
(`<имя>-app` с адресом, `<имя>-ca` с центром его сертификата):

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

Три экземпляра переживут отказ узла; для пробы хватит одного. Если пространство имён по умолчанию запрещает трафик,
экземплярам нужны ещё они сами (5432, 8000), оператор (8000) и API Kubernetes. Один сайт — одна база: прод и бета
свою не делят. Резервные копии — дело оператора (`ScheduledBackup`): приложение их не делает.

- Соединение — TLS 1.3 с проверкой сертификата сервера и его имени; без него — только с `?sslmode=disable` в адресе и
  без `caSecret`. Обновлённый центр берётся из Secret сам; после смены пароля приложение надо перезапустить.
- Таблицы создаёт и меняет само приложение при запуске. База новее программы (образ откатили) не используется: вход
  остаётся выключенным, причина — в журнале.
- **Из SQLite.** До 0.10.0 базой был `/data/siteapp.db` на томе данных. При первом запуске на пустой базе данные
  переносятся сами, всё или ничего; журнал считает строки. Её перед этим должен был хоть раз открыть siteapp 0.9.
  Файл остаётся как был: прежний образ с этим файлом — путь назад, без того, что случилось с тех пор.
- **Пока базы нет**, открытые разделы, их файлы, Gopher и плеер работают; вход, закрытые разделы и админка отвечают
  503 и возвращаются сами. Приложение может даже запуститься без неё: разделы оно помнит в `sections.json` на томе
  сайта.

## Радио DAB+ (radiod)

[radiod](https://github.com/extoor/dab-radiod) берёт один мультиплекс DAB+ с брелока RTL-SDR за `rtl_tcp` и
отдаёт его станции сайтам. `rtl_tcp` принимает одного клиента за раз, поэтому radiod — одно
развёртывание своего чарта, в своём пространстве имён, а каждый сайт — и
прод, и бета — его клиент по HTTP: станция декодируется один раз, сколько бы её ни слушали. С 0.6.0
(23.12.2026) это отдельный проект: чарт, образ и пример Application — там; `radiod/` и
`deploy/helm/radiod` здесь — прежняя копия, она больше не развивается. Его значения:

```yaml
rtl: 192.0.2.10:1234      # rtl_tcp; для имени хоста нужен ещё rtlCidr
channel: 11D              # канал мультиплекса в диапазоне III
gain: "29.7"              # дБ или auto
avoidNodes: |             # узлы, которые не видят сеть брелока
  <node-1>
  <node-2>
clients:                  # кто может слушать: пространство имён → метки его подов
  podcasts: { app.kubernetes.io/name: podcast-site, app.kubernetes.io/component: app }
  podcasts-beta: { app.kubernetes.io/name: podcast-site, app.kubernetes.io/component: app }
```

а в значениях каждого сайта (с `app.enabled`):

```yaml
app:
  live:
    url: http://radiod.radio:8090   # Service radiod
    namespace: radio                # для сетевой политики app → radiod
```

- У `rtl_tcp` нет аутентификации: сетевая политика radiod пускает его только к `rtl_tcp`
  (адрес и порт из `rtl` или `rtlCidr`), а к нему — только `clients` (порт 8090). Закройте порт
  брелока на его хосте для всех, кроме узлов, где может работать radiod.
- `avoidNodes` (имена хостов, по одному в строке) не пускает radiod на узлы, которые не видят
  брелок; `nodeSelector`, `tolerations` и `affinity` — его собственные.
- Приложение сайта добавляет радио медиатекой `live`: станции мультиплекса — одной папкой,
  каждая играет вживую через приложение (`/lib/live/<SId>.loas`, nginx передаёт поток без
  буферизации). Её раздел «QUASAR / LIVE» (`live/`) заводится после первого скана закрытым:
  отметьте слушателей в админке (права на ретрансляцию: держите его закрытым).
- Образ: `ghcr.io/extoor/dab-radiod`; его версии и обновления описаны в его репозитории.
- Проверка: `kubectl -n radio port-forward deploy/radiod 8090` и `curl localhost:8090/stations`
  — мультиплекс, его станции и состояние приёмника.

## Обновление

Образы — `latest` с `pullPolicy: Always`, пересобираются из `main` и раз в неделю. Подтянуть их
и сразу пересобрать сайт (иначе он пересоберётся по расписанию):

```sh
helm upgrade --install podcast-site deploy/helm/podcast-site -n podcasts -f deploy/local/values.yaml
kubectl -n podcasts rollout restart deploy/podcast-site-app deploy/podcast-site-web deploy/podcast-site-gopherd
```

Приложение пересобирает сайт при запуске. Без `app.enabled` уберите `deploy/podcast-site-app` и запустите
генератор: `kubectl -n podcasts create job --from=cronjob/podcast-site-generator podcast-site-build-now`.

С ArgoCD первая команда — `argocd app sync podcast-site` (или дождитесь автосинхронизации).
Сам Argo CD нового образа не замечает: тег остаётся `latest`, манифесты не меняются. С Image
Updater (ниже) новые образы выкатываются сами.

Веб-сервер выкатывается без перерыва: новый под готов раньше, чем уходит старый
(`maxUnavailable: 0`), а старый ещё `web.drainSeconds` (5) секунд отвечает после того, как его
убрали из Service, и потом доделывает начатое (nginx останавливается по SIGQUIT). Прямой эфир
при этом всё равно обрывается; плеер подхватывает его за секунду. Приложение так не может (том
сайта пишет один: `Recreate`), поэтому новый образ app — несколько секунд без страниц.

## ArgoCD

`deploy/argocd/application.yaml` — пример; свою копию с настоящими значениями держите в
`deploy/local/` (те же значения, что в `deploy/local/values.yaml`). Приложение следит за `main`:
сначала изменения должны попасть туда. Если раньше ставили Helm'ом — удалите только запись о
релизе Helm, ArgoCD подхватит работающие объекты. `helm uninstall` не делайте: он удалит PVC с
собранным сайтом.

```sh
kubectl -n podcasts delete secret -l owner=helm,name=podcast-site
```

Потом создайте приложение — через `kubectl`:

```sh
kubectl apply -f deploy/local/argocd-application.yaml
kubectl -n argocd get application podcast-site -w
```

или через CLI `argocd`:

```sh
argocd login <адрес-argocd>
argocd app create -f deploy/local/argocd-application.yaml
argocd app wait podcast-site --health --sync --timeout 600
argocd app get podcast-site
```

В файле включена автосинхронизация — ArgoCD сразу всё применит. Чтобы сначала посмотреть
diff, создайте приложение с `--sync-policy none` (флаги перекрывают файл):

```sh
argocd app create -f deploy/local/argocd-application.yaml --sync-policy none
argocd app diff podcast-site
argocd app sync podcast-site
argocd app set podcast-site --sync-policy automated --self-heal --auto-prune
```

В работе:

```sh
argocd app get podcast-site --refresh
argocd app diff podcast-site
argocd app sync podcast-site
argocd app history podcast-site
```

- Новый коммит в `main` ArgoCD замечает примерно за 3 минуты; `--refresh` — сразу.
- Без `app.enabled` Job `generator-init` — хук фазы Sync (не PostSync: тот ждал бы подов, которые здоровы только
  с собранным сайтом): каждая синхронизация пересобирает сайт.
- Проверка Secret (`templates/checks.yaml`) требует живого кластера и в ArgoCD пропускается.
- Поды перекатываются сами при смене медиатек или их места (`checksum/storage`), но не при
  пересборке каталога.
- При включённом `selfHeal` ручные правки и `argocd app rollback` возвращаются к тому, что в `main`.

`deploy/kustomize/` — тот же чарт через kustomize (`kustomize build --enable-helm`) для своих
патчей.

## Новые образы без ручных перезапусков: Argo CD Image Updater

[Argo CD Image Updater](https://github.com/argoproj-labs/argocd-image-updater) (v1.x)
следит за тегом `latest` образов в GHCR. Когда CI выкладывает новую сборку, он ставит
Helm-параметр Application `image.tags.<образ>` в `latest@sha256:<digest>`: манифесты
меняются, Argo CD синхронизирует, поды переходят на новые образы, а сайт
пересобирается: новым приложением при запуске или хуком `generator-init`. В git ничего не пишется (запись через API Argo CD).
Образы публичные, учётные данные реестра не нужны.

Установите контроллер Helm-чартом в неймспейс Argo CD (чарт ставит и CRD `ImageUpdater`),
затем его настройку — `deploy/argocd/image-updater.yaml` (ресурс `ImageUpdater`: три образа,
стратегия `digest`, платформы amd64 и arm64; у генератора — `forceUpdate: true`: без
`app.enabled` он работает только из CronJob и hook-джобы синхронизации, которая удаляется после
успеха, поэтому его образа нет среди образов Application, и без этого флага Image Updater его
пропускает — сайт собирал бы старый генератор). В чарте 1.5.0 — v1.5.0; `image.tag` берёт
сборку v1.5.1 (тот же CRD; новее Go из-за CVE-2026-78659 и Argo CD 3.6.2), пока не вышел
чарт с ней:

```sh
helm repo add argo https://argoproj.github.io/argo-helm
helm repo update argo
helm upgrade --install argocd-image-updater argo/argocd-image-updater -n argocd --version 1.5.0 --set image.tag=v1.5.1
kubectl apply -n argocd -f deploy/argocd/image-updater.yaml
```

Реестр проверяется раз в 2 минуты. Что он сделал:

```sh
kubectl -n argocd logs deploy/argocd-image-updater-controller --since 10m | grep podcast-site
argocd app get podcast-site --show-params
```

Параметры живут в Application, не в git: повторный `kubectl apply` вашего
`deploy/local/argocd-application.yaml` их сбрасывает, и Image Updater ставит их заново за
пару минут.

## Бета-окружение

Новые возможности сначала проверяются на бета-сайте, который разворачивается так же, как
продакшен: постоянная ветка `beta` (`main` плюс проверяемые фичи, влитые в неё) → CI на
каждый push в неё собирает образы с тегом `beta` → приложение Argo CD `podcast-site-beta`
ставит чарт из этой ветки в неймспейс `podcasts-beta`, а Image Updater выкатывает каждую
новую сборку `beta` (вторая запись в `deploy/argocd/image-updater.yaml`). В бете нет Gopher
(`gopher.enabled: false`; страницы ссылаются на Gopher продакшена), у неё свои домен,
сертификат, тома и база.

`deploy/argocd/application-beta.yaml` — пример; ваша копия с настоящим доменом лежит в
`deploy/local/`. Бете нужны своя копия Secret'а с rclone.conf, для входа — своя база и свой Secret клиента Google ([База](#база)), и DNS-запись её домена (на тот же
Traefik, что у продакшена):

```sh
kubectl create namespace podcasts-beta
kubectl -n podcasts-beta create secret generic podcast-site-rclone --from-file=configData=rclone.conf
kubectl apply -f deploy/local/argocd-application-beta.yaml
kubectl apply -n argocd -f deploy/argocd/image-updater.yaml
```

Проверить фичу: влить её ветку в `beta` и запушить (в бету коммиты идут без pull request;
CI проверяет каждый push). Когда всё хорошо, ветка фичи идёт в `main` через pull request,
как обычно; `beta` догоняет `main` слиянием `main` в неё.

## Если что-то не работает

См. [troubleshooting.ru.md](troubleshooting.ru.md): Helm, генератор, медиатеки в S3, веб и сеть Gopher
по шагам.
