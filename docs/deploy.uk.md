[English](deploy.md) | **Українська** | [Русский](deploy.ru.md)

# Розгортання в Kubernetes

<a href="cluster.svg"><img src="cluster.svg" alt="Реліз у кластері: простори імен, поди, томи, мережеві політики" width="100%"></a>

<sub>Клік відкриє її окремо, збільшуйте масштабом браузера.</sub>

Усе розгортає Helm-чарт `deploy/helm/podcast-site`:

- домен пишеться один раз — `domain` (і за бажання `extraDomains`); з нього беруться
  `Certificate` cert-manager, обидва `IngressRoute` Traefik (`web`, порт 80, перенаправляє на
  HTTPS через middleware `redirect-scheme`; у `websecure` middleware немає) і базова адреса
  в плейлистах;
- вебсервер — nginx (`web.server: nginx`, образ `web-nginx`), під час збирання образ бере
  останній nginx (щонайменше щотижня). `web.server: caddy` (образ `web`,
  `caddy/Caddyfile`) ще працює, але з 07.12.2026 не збирається й не звіряється з nginx:
  його образ — останній надісланий;
- `app.enabled: true` (типово вимкнено) замінює генератор застосунком сайту `siteapp` (в
  образі generator): Deployment, що збирає сайт під час запуску й кожні `app.rescanHours` і
  пише його в том сайту (сторінки віддає веб), з розділами зі своєї бази (адмінка); веб
  передає йому вхід і сторінки адмінки; база (користувачі, сесії, розділи, ліміти, журнали)
  — ваш власний PostgreSQL (див. [База](#база));
- з `app.auth.enabled: true` застосунок пускає через Google (будь-який акаунт Google) і
  віддає сторінки адмінки (`/admin`: користувачі, журнал входів, розділи, плеєр; див. [admin.uk.md](admin.uk.md)) адресам з `app.auth.admins`
  (хоча б одна, інакше чарт не рендериться; вхід нікого не робить адміністратором).
  OAuth-клієнт (Google Cloud Console, «Web application», redirect URI
  `https://<domain>/auth/google/callback`) — у Secret, створеному поза чартом
  (`app.auth.secretName`, ключі `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`; без нього
  `helm install`/`upgrade` зупиняється); застосунок тоді ходить до Google по HTTPS
  (його NetworkPolicy дозволяє 443 на публічні адреси);
- без `app.enabled` (статичний сайт) `generator` — CronJob (`generator.schedule`) і Job після кожного встановлення/оновлення;
  завершений Job генератора видаляється через `generator.ttlSecondsAfterFinished` (типово
  доба), щоб одне невдале виконання не залишало алерт про Job, що впав, на кілька днів;
  зібраний сайт лежить на PVC ReadWriteOnce (`site.storageClass`, типово
  `openebs-hostpath`), тому чарт тримає всі поди релізу на одній ноді (`podAffinity`).
  З локальним класом сайт лежить, поки лежить ця нода; з реплікованим (OpenEBS Mayastor,
  наприклад `mayastor-thin-r3`, Ceph RBD) поди разом переїжджають на іншу. Gopher'у на цій
  ноді потрібен його мережевий інтерфейс — обмежте ноди через `nodeSelector`. Змінений
  `nodeSelector`, що виключає ноду, на якій поди працюють, зупиняє викатку: нові поди мають
  бути поруч зі старими, а тим там лишатися не можна — старі ReplicaSet'и зменште до нуля (або
  видаліть) вручну, сайт лежить хвилину. М'яке правило в `affinity` (скажімо,
  `podAntiAffinity`, що тримає поди подалі від нод навантаженого сховища) працюючі поди саме не
  переносить: нові йдуть за старими по `podAffinity`. Щоб перенести, закрийте ноду (`cordon`),
  видаліть старі ReplicaSet'и й відкрийте її. Сайт лежить, поки нова нода не завантажить образи
  (кілька хвилин);
- медіатеки читаються з S3 напряму, і лише застосунком сайту (`app.enabled`): ні томів, ні rclone
  в кластері. Місце медіатеки, `at`, пишеться, як у rclone, — `<remote>:<бакет>/<шлях>`; самі
  remote'и — адреса сервера, ключі та, в зашифрованого, паролі rclone crypt — у `rclone.conf`,
  ключ `configData` Secret'ів зі списку `storage.secrets` (створюються поза чартом; без них
  `helm install`/`upgrade` зупиняється). Вони є лише в поді застосунку, тільки для читання, і
  читаються під час його запуску: змінили Secret — перезапустіть його. Файли він віддає сам, у
  міру надходження (слухач коштує кілька сотень кілобайтів, хоч який файл), і тільки читає:
  ключам S3 теж вистачить прав на читання. Вихід йому відкриває мережева політика: HTTPS на
  публічні адреси (`storage.public`) і S3 усередині кластера, названі в `storage.inCluster`.
  gopherd бере файли відкритих розділів у застосунку через сокет у томі сайту, тож у пода Gopher
  немає ні ключів, ні шляху до сховища. Поки сховище недоступне, сторінки працюють, скан
  зупиняється й повторюється, а попередня збірка лишається. Або медіатека — тека: свій claim із
  `type: existingClaim` (NFS, SMB тощо) — єдиний спосіб для статичного сайту, без `app.enabled`;
- трекерні модулі (MOD, XM, S3M, IT) можуть лежати в другій медіатеці з тим самим устроєм
  (за текою, наприклад, на автора): `modules.enabled: true` і свій `at`; сайт віддає її під
  `/modules/…`, а її файли потрапляють у розділ трекерів; так само `ay.enabled: true` додає
  музику ZX Spectrum (AY), вона віддається під `/ay/…`, а її файли PT3 становлять розділ ZX;
- медіатеки альбомів (FLAC, DSD; тека з файлами — альбом, тека з теками — виконавець)
  додаються списком `libraries` (потрібен `app.enabled`): у кожного запису `id` і свій `at`; її
  файли віддаються під `/lib/<id>/…` через застосунок, який перевіряє, кому їх можна;
  нова медіатека після першого сканування отримує свій розділ, закритий (його ніхто не
  бачить, доки в адмінці не відмічено користувачів);
- Audius (audius.co, відкрита музична платформа) — ще одна медіатека, `audius`, з
  `app.audius.appName` (ім'я, яке отримує його API; потрібен `app.enabled`): його чарти
  (тренди тижня, місяця, за весь час, underground), чарт для кожного з кількох жанрів,
  трендові плейлисти тижня й перші виконавці чартів стають теками при кожному скануванні,
  кожна група під своїм заголовком; список, який не відповів, запитується ще раз, а якщо
  мовчить і далі, лишається таким, як був минулого разу (не довше тижня); на сторінці розділу є пошук треків Audius
  (`/audius/search/<слова>/`, створюється на запит). Застосунок перевіряє кожен запит
  треку (`/lib/audius/<id>.mp3`), як для будь-якої медіатеки (розділ, ліміти, журнал), і
  перенаправляє браузер до сховища Audius: відвідувачі завантажують медіа самі, а не всі
  через одну адресу сервера (каталог, пошук і перевірки лишаються на сервері). Сторінки
  дозволяють плеєру це сховище (`app.audius.mediaSources`, `MEDIA_SOURCES` у web: CSP
  `connect-src`, `media-src`); інше сховище передається далі через застосунок. Його
  розділ, `/audius/`, з'являється після першого сканування, закритий; застосунку тоді
  потрібен HTTPS назовні (мережева політика чарту це дозволяє);
- `gopherd` отримує свою адресу через Multus (`gopher.network`) і слухає порт 70
  без root (sysctl пода `net.ipv4.ip_unprivileged_port_start=0`); меню посилаються на
  `gopher.host` (типово `domain` — те саме ім'я, що й у вебу); за проксі, що пересилає
  порт Gopher (крайова машина, HAProxy `send-proxy-v2` або `send-proxy`), його адреси —
  у `gopher.proxyProtocol.trustedSources`: з'єднання з них мусять починатися із заголовка
  протоколу PROXY (v1 або v2; без нього чи з битим — закриваються), і в журналі — адреса
  клієнта з нього; решту обслуговують як раніше, тож прямі клієнти працюють, поки триває
  переїзд;
- том даних: ще один PVC ReadWriteOnce, `<release>-data` (`data.*`; клас —
  `data.storageClass`, порожньо — як у сайту; локальний на вузлі тримав би поди на своєму
  вузлі), для того, що сканування не перебудовує: SoundFont'и й
  MilkDrop — у своїх теках (`soundfonts/`, `milkdrop/`). Веб і Job'и монтують лише свою
  теку (subPath, веб — лише на читання), а прибирання Job'а не виходить
  за його теку; теки заздалегідь створює init-контейнер. Том переживає реліз (у його корені лишається попередня база SQLite): `helm
  uninstall` і видалений або прибраний (prune) застосунок Argo CD його лишають (`data.keep`;
  видаляйте вручну); на новому томі Job'и завантажують свої файли знову;
- SoundFont'и для MIDI (опція плеєра «MIDI SoundFont») лежать у теці `soundfonts/` тому
  даних (`soundfonts.*`): після кожного встановлення/оновлення Job завантажує
  файли зі `soundfonts.list` (ассети релізу
  [`soundfonts-1`](https://github.com/extoor/podcast-site/releases/tag/soundfonts-1) цього
  репозиторію: GeneralUser GS і FluidR3_GM, близько 180 МБ) і перевіряє їхній sha256; файл,
  який уже є і має правильну суму, не завантажується знову, файл, якого більше немає в
  списку, видаляється. Веб-под віддає їх під `/soundfonts/` (Range: плеєр завантажує лише ті
  частини, що потрібні пісні), генератор вписує список у сторінки (перший — типовий).
  `soundfonts.enabled: false` вимикає це (тоді MIDI без SoundFont);
- плагін MilkDrop у плеєрі (`M`) — його пресети й текстури — так само в теці `milkdrop/`
  тому даних (`milkdrop.*`): після кожного install/upgrade Job
  завантажує архіви `milkdrop.archives` (ассети релізу `milkdrop-<n>` цього репозиторію:
  оригінальні пресети MilkDrop, Cream of the Crop і наш набір текстур, близько 14 МБ),
  перевіряє їхній sha256 і розпаковує кожен у теку з його назвою; той, що вже є з правильною
  сумою, не завантажується вдруге. Веб-под віддає їх під `/milkdrop/` (лише пресети й
  картинки текстур), генератор вмикає плагін у плеєрі (`MILKDROP_WASM`; рушій, стартовий
  список і наші пресети — в образі генератора). `milkdrop.enabled: false` вимикає це. Новий
  реліз: `.github/workflows/milkdrop.yml` збирає архіви на тег `milkdrop-<n>` і публікує їх,
  лише якщо їхні суми — ті, що в `milkdrop.archives` для цього тегу, — тож спершу нові
  адреси й суми у values (скрипти `utils/milkviz-presets.sh` і `utils/milkviz-textures.sh`
  дають у dev-контейнері ті самі архіви), потім push тегу, потім деплой: доки релізу немає,
  Job падає, а з ним і синхронізація;
- як працюють сервери S3, рахує застосунок (чекання першого байта, збої, байти; за сервером і
  призначенням), а показує сторінка адмінки «Сховища» ([admin.uk.md](admin.uk.md#5-сховища)); історію
  зберігає Prometheus. `app.metrics.enabled` створює PodMonitor (у кластері має бути CRD Prometheus
  Operator; `labels` — те, що вимагає його `podMonitorSelector`) і пускає Prometheus до `/metrics` на
  порту перевірок, якого немає в жодному Service; `app.metrics.prometheus` — `url` його Service, його
  `namespace` і `podLabels` (для мережевої політики). Один Prometheus може мати кілька сайтів: кожен
  питає лише ряди свого простору імен;
- усі поди проходять Pod Security «restricted»; NetworkPolicy — заборона за замовчуванням
  (`networkPolicy.enabled`, увімкнено), а кожен відкритий шлях — окрема політика: веб від Traefik
  (порт 8080) і до застосунку (8082); застосунок — до DNS, HTTPS на публічних адресах, S3 (`storage.*`),
  своєї бази, radiod (`app.live`) і від Prometheus (`app.metrics`); gopherd — від будь-кого на його порт;
  Job'и SoundFont'ів і MilkDrop — до DNS і HTTPS на публічних адресах.

## Що потрібно в кластері

- Traefik із CRD (`traefik.io/v1alpha1`), точками входу `web` і `websecure` та middleware
  `redirect-scheme` у неймспейсі `traefik` (`ingressRoute.*` у values);
- cert-manager і видавець сертифікатів (`certificate.issuerRef`, типово ClusterIssuer
  `zerossl-production`);
- медіатеки в S3 (будь-який сервер із його API), доступному з подів, або своїми томами;
- StorageClass для зібраного сайту (`site.storageClass`, типово `openebs-hostpath`; том
  даних бере його, якщо не задано `data.storageClass`);
- для Gopher — Multus із CNI-плагінами macvlan і static (NetworkAttachmentDefinition створює
  чарт), або `gopher.enabled: false`;
- CNI, що виконує NetworkPolicy (k3s — так, вбудованим kube-router; сам flannel — ні);
  поди DNS з мітками, як у `networkPolicy.dns` (типово CoreDNS у `kube-system`,
  `k8s-app: kube-dns`); Traefik у `networkPolicy.traefikNamespace`;
- для входу (`app.auth`): PostgreSQL, наприклад від CloudNativePG ([База](#база));
- для SoundFont'ів і архівів MilkDrop — HTTPS із кластера до github.com (і його хоста
  завантажень `release-assets.githubusercontent.com`).

## 1. Свої значення — поза git

Репозиторій публічний: справжній домен і внутрішні адреси кладуться в `deploy/local/`,
він у `.gitignore`. Наприклад, `deploy/local/values.yaml`:

```yaml
domain: podcasts.example.org
gopher:
  network:                 # the pod's own address (Multus macvlan)
    enabled: true
    master: eth0.100       # інтерфейс ноди (тут VLAN 100 на eth0)
    address: 192.0.2.41/24
    gateway: 192.0.2.1
  proxyProtocol:           # необов'язково: проксі перед портом Gopher
    trustedSources: [198.51.100.7/32]
web:
  server: nginx            # типово (образ web-nginx)
  trustedProxies: [<traefik-pod-cidr>]   # типово private_ranges
storage:
  secrets: [podcast-site-rclone]   # Secret'и з rclone.conf (крок 2)
  inCluster:               # за бажанням: S3 усередині кластера
    - { namespace: <namespace>, podLabels: { app: <s3> }, port: 9000 }
media:                     # обов'язково: місце медіатеки в S3
  at: <remote>:<bucket>/<path/to/podcasts>
modules:                   # за бажанням: трекерні модулі
  enabled: true
  at: <remote>:<bucket>/<path/to/trackers>
ay:                        # за бажанням: музика ZX Spectrum (AY)
  enabled: true
  at: <remote>:<bucket>/<path/to/ay>
libraries:                 # за бажанням: медіатеки альбомів
  - { id: albums, at: "<remote>:<bucket>/<path/to/albums>" }
app:
  enabled: true            # медіатекам у S3 потрібен застосунок
  auth:                    # вхід через Google; його Secret створюється вручну
    enabled: true
    secretName: podcast-site-auth
    admins: [admin@example.org]
  database:                # разом із входом: нижче, «База»
    urlSecret: { name: podcast-site-db-app }
    caSecret: { name: podcast-site-db-ca }
    podLabels: { cnpg.io/cluster: podcast-site-db }
  audius:
    appName: <app-name>    # за бажання: Audius медіатекою "audius"
  live:                    # за бажання: нижче, «Радіо DAB+»
    url: http://radiod.radio:8090
    namespace: radio
```

Усі параметри з коментарями — у `deploy/helm/podcast-site/values.yaml`.

## 2. Secret із rclone.conf

Застосунок читає ключ `configData` — увесь `rclone.conf` із remote'ами медіатек (S3 і `crypt` над
ними; лише їх, без інших ваших remote'ів). З crypt він читає стандартне шифрування імен з іменами в
base32 і незашифровані імена; що не може прочитати правильно — відхиляє під час запуску. Якщо
конфігурацію зашифровано паролем, вивантажте незашифровану копію через `rclone config show`. Паролі
в ній лише замасковані, а не зашифровані: секрет — увесь файл. Кілька Secret'ів читаються разом
(`storage.secrets`), ім'я remote'а — лише в одному з них.

```sh
kubectl create namespace podcasts
kubectl -n podcasts create secret generic podcast-site-rclone --from-file=configData=rclone.conf
```

### Користувач S3 лише для читання

Не кладіть у Secret свій ключ (тим паче адміністратора сховища): сайт лише читає, тож
дайте йому окремого користувача, який читає лише медіатеки сайту.
Тоді й викрадений Secret не дасть більше від цього.
Політику й конфіг із ключем цього користувача тримайте в `deploy/local/` (у `.gitignore`),
наприклад `deploy/local/s3-read-policy.json` і `deploy/local/rclone.conf`.

**1. Префікси в бакеті.** З `crypt` і `directory_name_encryption = true` імена в бакеті
зашифровано. Стандартне шифрування імен детерміноване, тому зашифровані префікси
обчислюються без мережі, тими самими ключами:

```sh
rclone cryptdecode --reverse crypt: <path>/Podcasts <path>/Trackers <path>/AY
# <path>/Podcasts    <enc-path>/<enc-podcasts>
# ...
```

Ключі в S3 — ці префікси всередині `remote` секції `crypt`
(`remote = <s3-remote>:<bucket>` → бакет `<bucket>`; за `<s3-remote>:<bucket>/<dir>` спереду
додайте `<dir>/`). Без `crypt` беріть звичайні шляхи.

**2. Політика** (`deploy/local/s3-read-policy.json`): список і читання лише під цими
префіксами, більше нічого. По парі на медіатеку (сам префікс — rclone перевіряє його
запитом HEAD — і все під ним):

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

Перевірка, що JSON розбирається: `python3 -m json.tool deploy/local/s3-read-policy.json`.

**3. Користувач** (MinIO, `mc` з ключем адміністратора; `<alias>` — alias сховища).
У старих `mc` (2020) дві команди пишуться інакше — праворуч:

```sh
umask 077
SECRET=$(openssl rand -base64 48 | tr -dc 'A-Za-z0-9' | cut -c1-40)
mc admin policy create <alias> podcast-site-read deploy/local/s3-read-policy.json   # old: policy add
mc admin user add <alias> podcast-site "$SECRET"
mc admin policy attach <alias> podcast-site-read --user podcast-site               # old: policy set ... user=podcast-site
mc admin user info <alias> podcast-site
```

Ключ адміністратора передавайте через `mc alias set` / `mc config host add` (старий), а не
URL у `MC_HOST_<alias>`: секрет із `+` або `/` в URL ламається. Інші S3-сховища приймають
той самий JSON політики (AWS IAM, Ceph RGW; у Garage свої ключі на бакет).

**4. Конфіг для Secret** (`deploy/local/rclone.conf`): ваша секція `crypt` як є і
S3-remote з новим ключем:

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
password = <як у вашому конфігу>
password2 = <як у вашому конфігу>
```

**5. Перевірка до кластера** — читання працює, решту заборонено:

```sh
R="rclone --config deploy/local/rclone.conf --retries 1 --low-level-retries 1"
$R lsf -R --files-only crypt:<path>/Podcasts | wc -l   # стільки ж, скільки зі своїм ключем
$R lsf crypt:<path>                                     # AccessDenied
$R lsf <s3-remote>:                                     # AccessDenied (немає списку бакетів)
```

(У zsh команда в змінній не ділиться на слова: використовуйте масив, `R=(rclone --config …)`
і `"${R[@]}"`.)

**6. Замініть Secret і перезапустіть застосунок** (на беті — те саме з `-n podcasts-beta`):

```sh
kubectl -n podcasts create secret generic podcast-site-rclone \
  --from-file=configData=deploy/local/rclone.conf --dry-run=client -o yaml | kubectl apply -f -
kubectl -n podcasts rollout restart deploy/podcast-site-app
kubectl -n podcasts logs -f deploy/podcast-site-app
```

Скан має знайти стільки ж файлів, скільки раніше. Якщо до цього сайт ходив із ключем
адміністратора, змініть цей ключ: він лежав у Secret'ах кластера.

## 3. Встановлення

```sh
helm upgrade --install podcast-site deploy/helm/podcast-site -n podcasts -f deploy/local/values.yaml
kubectl -n podcasts get pods -w
```

З `app.enabled` сайт збирає застосунок, коли стартує (його журнал: `kubectl -n podcasts logs
deploy/podcast-site-app`); його база має бути створена раніше. Без нього — Job
(`podcast-site-generator-init`). Поди вебу й Gopher стають готовими, коли сайт зібрано. Перевірка:

```sh
kubectl -n podcasts get pods,certificate,ingressroute
kubectl -n podcasts exec deploy/podcast-site-gopherd -- /usr/local/bin/gopherd --check 127.0.0.1:70
kubectl -n podcasts logs deploy/podcast-site-web | tail -3
```

## Мережа

- DNS-ім'я `domain` вказує на публічну адресу; порти 80 і 443 ведуть на Traefik (перевірці
  HTTP-01 у cert-manager потрібен порт 80).
- Порт 70 публічної адреси переадресовується на власну адресу пода Gopher. Відповіді мають
  іти через той самий інтерфейс, інакше з'єднання не встановиться. З `gopher.network.gateway`
  чарт ставить через шлюз маршрути `0.0.0.0/1` і `128.0.0.0/1`: вони точніші за типовий маршрут
  на `eth0`, який `default-route` Multus замінює не завжди (з k3s/flannel — ні). Мережа
  кластера залишається на `eth0`. SNAT на маршрутизаторі теж розв'язує задачу. Зазирнути в
  distroless-под: `kubectl debug -it <под> --image=nicolaka/netshoot --profile=netadmin -- ip route`.
- NetworkPolicy (`networkPolicy`): проби kubelet ідуть із самого вузла, політика їх не
  обмежує; трафік на власному macvlan-інтерфейсі gopherd минає правила вузла (порт Gopher
  і так публічний). Якщо Job SoundFont'ів не може знайти чи досягти GitHub, спершу перевірте
  `networkPolicy.dns`: простір імен і мітки ваших подів DNS.
- Адреса відвідувача потрапляє в журнал доступу (перше поле), лише якщо її бачить Traefik
  (`externalTrafficPolicy: Local` у його Service, без SNAT перед ним), а поди Traefik входять у
  `web.trustedProxies`.

## База

Зі входом застосунок тримає користувачів, сесії, passkey, пристрої застосунку, розділи, ліміти, журнали й
постійні номери файлів каталогу в PostgreSQL. Чарт її не створює: підійде будь-який сервер версії 18 або новішої (номери
видає він, `uuidv7()`) у просторі імен релізу. З
[CloudNativePG](https://cloudnative-pg.io) це `Cluster`; оператор сам робить Secret'и, яких просить чарт
(`<ім'я>-app` з адресою, `<ім'я>-ca` з центром його сертифіката):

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

Три екземпляри переживуть відмову вузла; для проби досить одного. Якщо простір імен типово забороняє трафік,
екземплярам потрібні ще вони самі (5432, 8000), оператор (8000) і API Kubernetes. Один сайт — одна база: прод і
бета свою не ділять. Резервні копії — справа оператора (`ScheduledBackup`): застосунок їх не робить.

- З'єднання — TLS 1.3 з перевіркою сертифіката сервера та його імені; без нього — лише з `?sslmode=disable` в
  адресі й без `caSecret`. Оновлений центр береться із Secret сам; після зміни пароля застосунок треба
  перезапустити.
- Таблиці створює і змінює сам застосунок під час запуску. База, новіша за програму (образ відкотили), не
  використовується: вхід лишається вимкненим, причина — в журналі.
- **Із SQLite.** До 0.10.0 базою був `/data/siteapp.db` на томі даних. Під час першого запуску на порожній базі
  дані переносяться самі, усе або нічого; журнал рахує рядки. Її перед тим мав хоч раз відкрити siteapp 0.9. Файл
  лишається як був: попередній образ із цим файлом — шлях назад, без того, що сталося відтоді.
- **Поки бази немає**, відкриті розділи, їхні файли, Gopher і плеєр працюють; вхід, закриті розділи й адмінка
  відповідають 503 і повертаються самі. Застосунок може навіть запуститися без неї: розділи він пам'ятає в
  `sections.json` на томі сайту.

## Радіо DAB+ (radiod)

[radiod](https://github.com/extoor/dab-radiod) бере один мультиплекс DAB+ з донгла RTL-SDR за `rtl_tcp` і
віддає його станції сайтам. `rtl_tcp` приймає одного клієнта за раз, тому radiod — одне
розгортання власного чарту, у своєму просторі імен, а кожен сайт — і прод, і
бета — його клієнт по HTTP: станція декодується один раз, скільки б її не слухали. З 0.6.0
(23.12.2026) це окремий проєкт: чарт, образ і приклад Application — там; `radiod/` і
`deploy/helm/radiod` тут — попередня копія, вона більше не розвивається. Його значення:

```yaml
rtl: 192.0.2.10:1234      # rtl_tcp; для імені хоста потрібен ще rtlCidr
channel: 11D              # канал мультиплексу в діапазоні III
gain: "29.7"              # дБ або auto
avoidNodes: |             # вузли, які не бачать мережу брелока
  <node-1>
  <node-2>
clients:                  # хто може слухати: простір імен → мітки його подів
  podcasts: { app.kubernetes.io/name: podcast-site, app.kubernetes.io/component: app }
  podcasts-beta: { app.kubernetes.io/name: podcast-site, app.kubernetes.io/component: app }
```

а у значеннях кожного сайту (з `app.enabled`):

```yaml
app:
  live:
    url: http://radiod.radio:8090   # Service radiod
    namespace: radio                # для мережевої політики app → radiod
```

- У `rtl_tcp` немає автентифікації: мережева політика radiod пускає його лише до `rtl_tcp`
  (адреса й порт з `rtl` або `rtlCidr`), а до нього — лише `clients` (порт 8090). Закрийте порт
  брелока на його хості для всіх, крім вузлів, де може працювати radiod.
- `avoidNodes` (імена хостів, по одному в рядку) не пускає radiod на вузли, які не бачать
  брелок; `nodeSelector`, `tolerations` і `affinity` — його власні.
- Застосунок сайту додає радіо медіатекою `live`: станції мультиплексу — однією текою, кожна
  грає наживо через застосунок (`/lib/live/<SId>.loas`, nginx передає потік без буферизації).
  Її розділ «QUASAR / LIVE» (`live/`) створюється після першого сканування закритим:
  відмітьте слухачів в адмінці (права на ретрансляцію: тримайте його закритим).
- Образ: `ghcr.io/extoor/dab-radiod`; його версії й оновлення описані в його репозиторії.
- Перевірка: `kubectl -n radio port-forward deploy/radiod 8090` і `curl localhost:8090/stations`
  — мультиплекс, його станції й стан приймача.

## Оновлення

Образи — `latest` з `pullPolicy: Always`, перезбираються з `main` і раз на тиждень. Підтягнути їх
і одразу перезібрати сайт (інакше він перезбереться за розкладом):

```sh
helm upgrade --install podcast-site deploy/helm/podcast-site -n podcasts -f deploy/local/values.yaml
kubectl -n podcasts rollout restart deploy/podcast-site-app deploy/podcast-site-web deploy/podcast-site-gopherd
```

Застосунок перезбирає сайт, коли стартує. Без `app.enabled` приберіть `deploy/podcast-site-app` і запустіть
генератор: `kubectl -n podcasts create job --from=cronjob/podcast-site-generator podcast-site-build-now`.

З ArgoCD перша команда — `argocd app sync podcast-site` (або дочекайтеся автосинхронізації).
Сам Argo CD нового образу не помічає: тег залишається `latest`, маніфести не змінюються. З Image
Updater (нижче) нові образи викочуються самі.

Вебсервер викочується без перерви: новий под готовий раніше, ніж іде старий
(`maxUnavailable: 0`), а старий ще `web.drainSeconds` (5) секунд відповідає після того, як його
прибрали з Service, і потім доробляє розпочате (nginx зупиняється за SIGQUIT). Прямий ефір при
цьому все одно обривається; плеєр підхоплює його за секунду. Застосунок так не може (том сайту
пише один: `Recreate`), тому новий образ app — кілька секунд без сторінок.

## ArgoCD

`deploy/argocd/application.yaml` — приклад; свою копію зі справжніми значеннями тримайте в
`deploy/local/` (ті самі значення, що в `deploy/local/values.yaml`). Застосунок стежить за `main`:
спершу зміни мають потрапити туди. Якщо раніше ставили Helm'ом — видаліть лише запис про
реліз Helm, ArgoCD підхопить робочі об'єкти. `helm uninstall` не робіть: він видалить PVC із
зібраним сайтом.

```sh
kubectl -n podcasts delete secret -l owner=helm,name=podcast-site
```

Потім створіть застосунок — через `kubectl`:

```sh
kubectl apply -f deploy/local/argocd-application.yaml
kubectl -n argocd get application podcast-site -w
```

або через CLI `argocd`:

```sh
argocd login <адреса-argocd>
argocd app create -f deploy/local/argocd-application.yaml
argocd app wait podcast-site --health --sync --timeout 600
argocd app get podcast-site
```

У файлі ввімкнено автосинхронізацію — ArgoCD одразу все застосує. Щоб спершу подивитися
diff, створіть застосунок із `--sync-policy none` (прапорці перекривають файл):

```sh
argocd app create -f deploy/local/argocd-application.yaml --sync-policy none
argocd app diff podcast-site
argocd app sync podcast-site
argocd app set podcast-site --sync-policy automated --self-heal --auto-prune
```

У роботі:

```sh
argocd app get podcast-site --refresh
argocd app diff podcast-site
argocd app sync podcast-site
argocd app history podcast-site
```

- Новий коміт у `main` ArgoCD помічає приблизно за 3 хвилини; `--refresh` — одразу.
- Без `app.enabled` Job `generator-init` — хук фази Sync (не PostSync: той чекав би подів, які здорові лише
  із зібраним сайтом): кожна синхронізація перезбирає сайт.
- Перевірка Secret (`templates/checks.yaml`) потребує живого кластера й в ArgoCD пропускається.
- Поди перекочуються самі коли змінюються медіатеки чи їхнє місце (`checksum/storage`), але не під час
  перезбирання каталогу.
- За ввімкненого `selfHeal` ручні зміни й `argocd app rollback` повертаються до того, що в `main`.

`deploy/kustomize/` — той самий чарт через kustomize (`kustomize build --enable-helm`) для своїх
патчів.

## Нові образи без ручних перезапусків: Argo CD Image Updater

[Argo CD Image Updater](https://github.com/argoproj-labs/argocd-image-updater) (v1.x)
стежить за тегом `latest` образів у GHCR. Коли CI викладає нове збирання, він ставить
Helm-параметр Application `image.tags.<образ>` у `latest@sha256:<digest>`: маніфести
змінюються, Argo CD синхронізує, поди переходять на нові образи, а сайт
перезбирається: новим застосунком, коли він стартує, або хуком `generator-init`. У git нічого не пишеться (запис через API Argo CD).
Образи публічні, облікові дані реєстру не потрібні.

Установіть контролер Helm-чартом у неймспейс Argo CD (чарт ставить і CRD `ImageUpdater`),
потім його налаштування — `deploy/argocd/image-updater.yaml` (ресурс `ImageUpdater`: три образи,
стратегія `digest`, платформи amd64 і arm64; у генератора — `forceUpdate: true`: без
`app.enabled` він працює лише з CronJob і hook-джоби синхронізації, яка видаляється після
успіху, тому його образу немає серед образів Application, і без цього прапорця Image Updater
його пропускає — сайт збирав би старий генератор). У чарті 1.5.0 — v1.5.0; `image.tag` бере
збирання v1.5.1 (той самий CRD; новіший Go через CVE-2026-78659 і Argo CD 3.6.2), поки не вийшов
чарт із ним:

```sh
helm repo add argo https://argoproj.github.io/argo-helm
helm repo update argo
helm upgrade --install argocd-image-updater argo/argocd-image-updater -n argocd --version 1.5.0 --set image.tag=v1.5.1
kubectl apply -n argocd -f deploy/argocd/image-updater.yaml
```

Реєстр перевіряється раз на 2 хвилини. Що він зробив:

```sh
kubectl -n argocd logs deploy/argocd-image-updater-controller --since 10m | grep podcast-site
argocd app get podcast-site --show-params
```

Параметри живуть в Application, не в git: повторний `kubectl apply` вашого
`deploy/local/argocd-application.yaml` їх скидає, і Image Updater ставить їх знову за
кілька хвилин.

## Бета-оточення

Нові можливості спершу перевіряються на бета-сайті, який розгортається так само, як
продакшен: постійна гілка `beta` (`main` плюс фічі на перевірці, влиті в неї) → CI на
кожен push у неї збирає образи з тегом `beta` → застосунок Argo CD `podcast-site-beta`
ставить чарт із цієї гілки в неймспейс `podcasts-beta`, а Image Updater викочує кожне
нове збирання `beta` (другий запис у `deploy/argocd/image-updater.yaml`). У беті немає Gopher
(`gopher.enabled: false`; сторінки посилаються на Gopher продакшену), у неї свої домен,
сертифікат, томи й база.

`deploy/argocd/application-beta.yaml` — приклад; ваша копія зі справжнім доменом лежить у
`deploy/local/`. Беті потрібні своя копія Secret'а з rclone.conf, для входу — своя база і свій Secret клієнта Google ([База](#база)), і DNS-запис її домену (на той
самий Traefik, що й у продакшену):

```sh
kubectl create namespace podcasts-beta
kubectl -n podcasts-beta create secret generic podcast-site-rclone --from-file=configData=rclone.conf
kubectl apply -f deploy/local/argocd-application-beta.yaml
kubectl apply -n argocd -f deploy/argocd/image-updater.yaml
```

Перевірити фічу: влити її гілку в `beta` і запушити (у бету коміти йдуть без pull request;
CI перевіряє кожен push). Коли все добре, гілка фічі йде в `main` через pull request,
як звичайно; `beta` наздоганяє `main` злиттям `main` у неї.

## Якщо щось не працює

Див. [troubleshooting.uk.md](troubleshooting.uk.md): Helm, генератор, медіатеки в S3, веб і мережа Gopher
покроково.
