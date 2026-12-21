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
  лимиты, журналы) — в корне тома данных (ниже). Перед
  изменением схемы и раз в сутки приложение копирует базу рядом (`siteapp.db.v<N>.bak`,
  `siteapp.db.daily.bak`); база новее программы (образ откатили) останавливает её с
  ошибкой, а не используется. База с тома сайта, что была раньше, копируется при первом
  запуске;
- с `app.auth.enabled: true` приложение пускает через Google (любой аккаунт Google) и
  отдаёт страницы админки (`/admin`: пользователи, журнал входов, разделы, плеер; см. [admin.ru.md](admin.ru.md)) адресам из `app.auth.admins`
  (хотя бы один, иначе чарт не рендерится; вход никого не делает администратором).
  OAuth-клиент (Google Cloud Console, «Web application», redirect URI
  `https://<domain>/auth/google/callback`) — в Secret, созданном вне чарта
  (`app.auth.secretName`, ключи `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`; без него
  `helm install`/`upgrade` останавливается); приложение тогда ходит к Google по HTTPS
  (его NetworkPolicy разрешает 443 на публичные адреса);
- `generator` — CronJob (`generator.schedule`) и Job после каждой установки/обновления;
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
- аудио — PV rclone CSI-драйвера только на чтение
  ([veloxpack/csi-driver-rclone](https://github.com/veloxpack/csi-driver-rclone),
  `<remote>:<путь>`, оба задаются в своих values); его конфигурация (ключ `configData`, весь `rclone.conf`) —
  Secret, создаваемый вне чарта (`media.csi.nodePublishSecretRef`), либо свой claim через
  `media.type: existingClaim`. `helm install`/`upgrade` останавливается, если Secret нет или в
  нём нет ключа `configData`. Чарт сам задаёт rclone `read-only` (не полагаясь на
  драйвер), и на диск ноды ничего не кэшируется: `vfs-cache-mode=off`, в памяти остаются
  только списки каталогов и буферы чтения;
  буфер чтения уменьшен до `buffer-size=1M` на открытый файл (у rclone по умолчанию 16M;
  все монтирования ноды — в одном процессе rclone драйвера, и большие буферы
  складываются; переопределяется в `mountOptions`);
  `volumeAttributes` идут драйверу как есть: кроме `remote` и `remotePath` — его собственные,
  например `mount_type: mount2` (способ монтирования драйвера; в логе его узлового пода
  тогда `Using mount method: mount2`). Атрибуты PersistentVolume изменить нельзя: чтобы их
  поменять, удалите claim и том (файлы остаются где были) и синхронизируйте заново, выключив
  на это время автосинхронизацию Argo CD (иначе selfHeal вернёт старые) и включив её потом.
  Claim удаляется, только когда его не использует ни один под, в том числе под завершённого
  Job: сначала опустите Deployment'ы до 0, поставьте CronJob генератора на паузу
  (`suspend: true`) и удалите его Job'ы; синхронизация вернёт их (чарт явно пишет `replicas` и
  `suspend: false`);
- трекерные модули (MOD, XM, S3M, IT) могут лежать во второй медиатеке с тем же устройством
  (по папке, например, на автора): `modules.enabled: true` монтирует её только на чтение в
  `/modules` во всех подах (свой `<remote>:<путь>`, тот же Secret, что у `media`);
  сайт отдаёт её под `/modules/…`, а её файлы попадают в раздел трекеров; так же
  `ay.enabled: true` монтирует музыку ZX Spectrum (AY) в `/ay` (свой
  `<remote>:<путь>`), сайт отдаёт её под `/ay/…`, а её файлы PT3 составляют раздел ZX;
- медиатеки альбомов (FLAC, DSD; папка с файлами — альбом, папка из папок — исполнитель)
  добавляются списком `libraries` (нужен `app.enabled`): у каждой записи `id` и ключи
  `media`, свой `<remote>:<путь>` и, если нужно, свой Secret (`csi.nodePublishSecretRef`);
  каждая монтируется только на чтение в `/libraries/<id>` лишь в приложении и в вебе, а её
  файлы отдаются под `/lib/<id>/…` через приложение, которое проверяет, кому их можно;
  новая медиатека после первого скана получает свой раздел, закрытый (его никто не
  видит, пока в админке не отмечены пользователи);
- Audius (audius.co, открытая музыкальная платформа) — ещё одна медиатека, `audius`, с
  `app.audius.appName` (имя, которое получает его API; нужен `app.enabled`): его чарты
  (тренды недели, месяца, за всё время, underground), чарт для каждого из нескольких
  жанров, трендовые плейлисты недели и первые исполнители чартов становятся папками при
  каждом скане, каждая группа под своим заголовком; на странице раздела есть поиск треков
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
  для того, что скан не пересобирает: база приложения в корне, SoundFont'ы и MilkDrop — в
  своих папках (`soundfonts/`, `milkdrop/`). Веб и Job'ы монтируют только свою папку
  (subPath, веб — только на чтение): базу они не видят, а уборка Job'а не выходит за его
  папку; папки заранее создаёт init-контейнер. Том переживает релиз: `helm uninstall` и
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
- все поды проходят Pod Security «restricted»; NetworkPolicy — запрет по умолчанию
  (`networkPolicy.enabled`, включено): ни один под не принимает и не открывает соединений,
  кроме веб-пода от Traefik (порт 8080), gopherd от кого угодно на его порт и Job'ов
  SoundFont'ов и MilkDrop к DNS и к HTTPS на публичные адреса.

## Что нужно в кластере

- Traefik с CRD (`traefik.io/v1alpha1`), точками входа `web` и `websecure` и middleware
  `redirect-scheme` в неймспейсе `traefik` (`ingressRoute.*` в values);
- cert-manager и издатель сертификатов (`certificate.issuerRef`, по умолчанию ClusterIssuer
  `zerossl-production`);
- rclone CSI-драйвер [veloxpack/csi-driver-rclone](https://github.com/veloxpack/csi-driver-rclone);
- StorageClass для собранного сайта (`site.storageClass`, по умолчанию `openebs-hostpath`;
  том данных берёт его, если не задан `data.storageClass`);
- для Gopher — Multus с CNI-плагинами macvlan и static (NetworkAttachmentDefinition создаёт
  чарт), или `gopher.enabled: false`;
- CNI, который выполняет NetworkPolicy (k3s — да, встроенным kube-router; один flannel —
  нет); поды DNS с метками, как в `networkPolicy.dns` (по умолчанию CoreDNS в `kube-system`,
  `k8s-app: kube-dns`); Traefik в `networkPolicy.traefikNamespace`;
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
media:
  csi:
    volumeAttributes:      # обязательно: remote rclone и путь в нём
      remote: <remote>
      remotePath: <path/to/podcasts>
modules:                   # по желанию: трекерные модули
  enabled: true
  csi:
    volumeAttributes: { remote: <remote>, remotePath: <path/to/trackers> }
ay:                        # по желанию: музыка ZX Spectrum (AY)
  enabled: true
  csi:
    volumeAttributes: { remote: <remote>, remotePath: <path/to/ay> }
libraries:                 # по желанию: медиатеки альбомов (нужен app.enabled)
  - id: albums
    csi:
      volumeAttributes: { remote: <remote>, remotePath: <path/to/albums> }
      nodePublishSecretRef: { name: <secret> }   # по желанию: иначе Secret от media
app:
  audius:
    appName: <app-name>    # по желанию: Audius медиатекой "audius"
```

Все параметры с комментариями — в `deploy/helm/podcast-site/values.yaml`.

## 2. Secret для rclone

Драйвер читает только ключ `configData` — весь `rclone.conf` с секцией `crypt` и remote под
ней (только эти две, без остальных ваших remote). Если конфигурация защищена паролем,
выгрузите незашифрованную копию через `rclone config show`.

```sh
kubectl create namespace podcasts
kubectl -n podcasts create secret generic podcast-site-rclone --from-file=configData=rclone.conf
```

### Пользователь S3 только для чтения

Не кладите в Secret свой ключ (тем более администратора хранилища): сайт только читает, так
что дайте ему отдельного пользователя, который читает только монтируемые медиатеки.
Монтирование только на чтение защищает под, политика — ещё и на случай утечки Secret.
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

**6. Замена Secret и перемонтирование.** Драйвер читает Secret только при монтировании,
поэтому перезапустите поды, использующие тома (в бете — то же с `-n podcasts-beta`, без
gopherd):

```sh
kubectl -n podcasts create secret generic podcast-site-rclone \
  --from-file=configData=deploy/local/rclone.conf --dry-run=client -o yaml | kubectl apply -f -
kubectl -n podcasts rollout restart deploy/podcast-site-web deploy/podcast-site-gopherd
kubectl -n podcasts create job --from=cronjob/podcast-site-generator podcast-site-build-now
kubectl -n podcasts logs -f job/podcast-site-build-now
```

Скан должен найти столько же файлов, сколько раньше. Если до этого сайт ходил с ключом
администратора, смените этот ключ: он лежал в Secret'ах кластера.

## 3. Установка

```sh
helm upgrade --install podcast-site deploy/helm/podcast-site -n podcasts -f deploy/local/values.yaml
kubectl -n podcasts get pods -w
```

Сразу после установки Job (`podcast-site-generator-init`) собирает сайт; поды веба и Gopher
становятся готовыми, когда он закончит. Проверка:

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

## Радио DAB+ (radiod)

[radiod](../radiod/README.ru.md) берёт один мультиплекс DAB+ с брелока RTL-SDR за `rtl_tcp` и
отдаёт его станции сайтам. `rtl_tcp` принимает одного клиента за раз, поэтому radiod — одно
развёртывание своего чарта (`deploy/helm/radiod`, своё пространство имён), а каждый сайт — и
прод, и бета — его клиент по HTTP: станция декодируется один раз, сколько бы её ни слушали. Его
Application (`deploy/argocd/radiod.yaml`; настоящий — в `deploy/local/`):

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
- Образ: `ghcr.io/<owner>/<repo>/radiod`, его собирает свой workflow (`radiod.yml`); с Image
  Updater — как в `deploy/argocd/image-updater.yaml` (`image.tag` у Application `radiod`).
  Пример следит за `radiod:latest` (radiod на main); пока его Application на ветке beta (тег
  образа `beta`), запись должна следить за `radiod:beta` — без записи новая сборка не
  выкатывается никогда.
- Проверка: `kubectl -n radio port-forward deploy/radiod 8090` и `curl localhost:8090/stations`
  — мультиплекс, его станции и состояние приёмника.

## Обновление

Образы — `latest` с `pullPolicy: Always`, пересобираются из `main` и раз в неделю. Подтянуть их
и сразу пересобрать сайт (иначе он пересоберётся по `generator.schedule`):

```sh
helm upgrade --install podcast-site deploy/helm/podcast-site -n podcasts -f deploy/local/values.yaml
kubectl -n podcasts rollout restart deploy/podcast-site-web deploy/podcast-site-gopherd
kubectl -n podcasts create job --from=cronjob/podcast-site-generator podcast-site-build-now
```

С ArgoCD первая команда — `argocd app sync podcast-site` (или дождитесь автосинхронизации).
Сам Argo CD нового образа не замечает: тег остаётся `latest`, манифесты не меняются. С Image
Updater (ниже) новые образы выкатываются сами.

Веб-сервер выкатывается без перерыва: новый под готов раньше, чем уходит старый
(`maxUnavailable: 0`), а старый ещё `web.drainSeconds` (5) секунд отвечает после того, как его
убрали из Service, и потом доделывает начатое (nginx останавливается по SIGQUIT). Прямой эфир
при этом всё равно обрывается; плеер подхватывает его за секунду. Приложение так не может (у его
базы один писатель: `Recreate`), поэтому новый образ app — несколько секунд без страниц.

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
- Job `generator-init` — хук фазы Sync (не PostSync: тот ждал бы подов, которые здоровы только
  с собранным сайтом): каждая синхронизация пересобирает сайт.
- Проверка Secret (`templates/checks.yaml`) требует живого кластера и в ArgoCD пропускается.
- Поды перекатываются сами при смене монтирования аудио (`checksum/storage`), но не при
  пересборке каталога.
- При включённом `selfHeal` ручные правки и `argocd app rollback` возвращаются к тому, что в `main`.

`deploy/kustomize/` — тот же чарт через kustomize (`kustomize build --enable-helm`) для своих
патчей.

## Новые образы без ручных перезапусков: Argo CD Image Updater

[Argo CD Image Updater](https://github.com/argoproj-labs/argocd-image-updater) (v1.x)
следит за тегом `latest` образов в GHCR. Когда CI выкладывает новую сборку, он ставит
Helm-параметр Application `image.tags.<образ>` в `latest@sha256:<digest>`: манифесты
меняются, Argo CD синхронизирует, поды переходят на новые образы, а хук `generator-init`
сразу пересобирает сайт новым генератором. В git ничего не пишется (запись через API Argo CD).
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
(`gopher.enabled: false`; страницы ссылаются на Gopher продакшена), у неё свой домен,
сертификат и том сайта.

`deploy/argocd/application-beta.yaml` — пример; копия с настоящим доменом — в
`deploy/local/`. Бете нужны свой Secret для rclone, DNS-запись её домена (на тот же Traefik,
что у продакшена) и свой `media.csi.volumeHandle`:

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

См. [troubleshooting.ru.md](troubleshooting.ru.md): Helm, генератор, rclone, веб и сеть Gopher
по шагам.
