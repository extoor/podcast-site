[English](README.md) | **Українська** | [Русский](README.ru.md)

<p align="center"><picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/banner.svg">
  <img src="docs/banner-transparent.svg" alt="QUASAR RADIO" width="760">
</picture></p>

<p align="center">
  <a href="https://github.com/extoor/podcast-site/actions/workflows/ci.yml?query=branch%3Amain"><img src="https://github.com/extoor/podcast-site/actions/workflows/ci.yml/badge.svg?branch=main" alt="Перевірки"></a>
  <a href="https://github.com/extoor/podcast-site/actions/workflows/images.yml?query=branch%3Amain"><img src="https://github.com/extoor/podcast-site/actions/workflows/images.yml/badge.svg?branch=main" alt="Docker-образи"></a>
  <a href="https://github.com/extoor/podcast-site/actions/workflows/audit.yml?query=branch%3Amain"><img src="https://github.com/extoor/podcast-site/actions/workflows/audit.yml/badge.svg?branch=main" alt="Перевірка вразливостей"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="Ліцензія: MIT"></a>
  <img src="https://img.shields.io/badge/Rust-stable-orange?logo=rust" alt="Rust">
  <img src="https://img.shields.io/badge/protocols-Gopher%20%7C%20HTTPS-8a2be2" alt="Gopher | HTTPS">
</p>

Невеликий каталог подкастів і музики, доступний одразу двома протоколами: **Gopher** і **HTTP(S)**.
Він будується з тек із файлами, на диску або в S3: подкасти (MP3), трекерні модулі (MOD, XM, S3M, IT), музика ZX
Spectrum, альбоми (FLAC, DSD та інше); крім них — онлайн-сервіс аудіо й радіо DAB+. Сканування дає меню, сторінки й
плейлисти M3U8. Для відкритих розділів досить статичного сайту з них; із застосунком сайту є ще вхід,
закриті розділи, обране, адмінка й API.

- **Веб:** сторінки в ретростилі, намальовані лише текстовими символами (піксельний
  банер із `█`, рамки із символів псевдографіки, без картинок), аудіоплеєр у стилі DOS
  просто на сторінці, повне керування з клавіатури.
- **Gopher:** той самий каталог у вигляді меню з тим самим банером; епізоди й плейлисти
  (`.m3u`) завантажуються через Gopher. У тексті меню лише символи CP866, тому він
  правильно показується й у Gopher-браузерах на ZX Spectrum.
- **Плейлисти:** M3U8 на кожен подкаст, кожну теку й усі епізоди разом — для VLC,
  foobar2000, mpv та подібних.
- **Після входу:** розділи для вибраних людей, обране, що слухали й де зупинилися, непотрібні розділи можна
  сховати.
- **Поза браузером:** звук біт у біт на ЦАП через
  [quasar-sink](https://github.com/extoor/audiocore/tree/main/sink) і застосунок для Android, Quasar Player, через [API](docs/api.uk.md) сайту.

## Як це влаштовано

<a href="docs/architecture.svg"><img src="docs/architecture.svg" alt="Як працює сайт: джерела, збирання, віддача, прослуховування, доставка" width="100%"></a>

<sub>Клік по картинці відкриє її окремо, збільшуйте масштабом браузера (вона векторна, чітка за будь-якого розміру). Те саме в кластері: [docs/cluster.svg](docs/cluster.svg).</sub>

Одні дані — два виводи. Сторінки, меню й плейлисти збираються під час сканування, а не на кожен запит. Без
застосунку сервери лише читають файли; із ним nginx питає siteapp про кожну сторінку й кожен
файл, а музику віддає siteapp.

| Частина | Що робить |
|-------|------------|
| [`podscan`](podscan/) | Сканує медіатеки. Читає лише теги й заголовки (в MP3 — тег ID3 і перший MPEG-фрейм, у FLAC — STREAMINFO, також DSD, WAV, Ogg, AAC, VGM, MIDI; маленькі модулі й файли ZX — цілком), і лише нових та змінених файлів. Якщо тегів немає, виконавець і назва розбираються з імені файлу. Пише `catalog.json` і плейлисти. |
| [`store`](store/) | Де лежить медіатека: тека або S3, яке читається напряму (підпис AWS v4, діапазони, `crypt` від rclone), з лічильниками, як відповідає сервер. |
| [`podcasts.toml`](podcasts.toml) | Правила, за якими епізоди потрапляють у подкасти (шоу): варіанти написання тегу альбому й префікси імен файлів. |
| [`sitegen`](sitegen/) | Будує з `catalog.json` меню Gopher і HTML-сторінки. |
| [`siteapp`](siteapp/) | Сайт як застосунок (axum): збирає сайт, як `sitegen --scan`, далі за розкладом і за SIGHUP, пише сторінки на том сайту й відповідає nginx (`PAGES=app`): кому можна сторінку чи файл, файли з S3, вхід (Google, passkey), адмінка, обране й нещодавнє, API, онлайн-сервіс аудіо й радіо. Його дані — в PostgreSQL. |
| [`gopherd`](gopherd/) | Gopher-сервер лише для читання (Rust, tokio). |
| [`qlog`](qlog/) | Рядки журналу програм вище: час в UTC, знак (`·` новина, `!` попередження, `✗` помилка), повідомлення; кольорові, `NO_COLOR` вимикає кольори. |
| [`nginx`](nginx/) | Конфіг вебсервера (nginx): сторінки, плейлисти, аудіо з Range-запитами (перемотування), заголовки, ліміти. |
| [`caddy/Caddyfile`](caddy/Caddyfile) | Те саме на Caddy, яким було 07.12.2026: більше не підтримується й не збирається, залишене на випадок повернення. |
| [`web/textplayer`](web/textplayer/) | Аудіоплеєр у стилі DOS; окремий модуль без залежностей, годиться й для інших проєктів. |
| [`audiocore`](https://github.com/extoor/audiocore/tree/main/audiocore) | Звуковий рушій плеєра (Rust → WebAssembly), безшовно, файли завантажуються шматками (маленькі файли чипів і модулів — цілком): MP3, FLAC, WAV, DSD (DSF, DFF, DST), Ogg Vorbis і Opus, AAC (LC, HE-AAC v1 і v2); трекерні модулі (MOD, XM, S3M, IT, на xmrsplayer), AY-музика ZX Spectrum (PT3 і TurboSound, PT2, PT1, STC, ST3, ST1, STP, SQT, ASC, AS0, `.ay` з його кодом Z80, дампи PSG, YM, VTX, AYC), TFC, E-Tracker (SAA1099), VGM для чипів OPL, MIDI на SoundFont; звірений з еталонними декодерами й плеєрами ([результати](https://github.com/extoor/audiocore/blob/main/audiocore/RESULTS.uk.md)); sitegen кладе його на сайт як `player/audiocore.<геш>.wasm`. (власний репозиторій, [extoor/audiocore](https://github.com/extoor/audiocore)) |
| [`milkviz`](milkviz/README.uk.md) | Візуалізатор, що грає пресети MilkDrop (Rust → WebAssembly), для панелі плеєра; пресети MilkDrop 1 і 2 (шейдери перекладаються в GLSL), плавна зміна пресетів, наші пресети; у плеєрі — плагін `M` (у вікні, тлом сторінки чи на весь екран, `Shift+M`). |
| [`quasar-sink`](https://github.com/extoor/audiocore/tree/main/sink) | Звук плеєра прямо на ЦАП, біт у біт (Rust; Linux, macOS, Windows): PCM на частоті й розрядності джерела, DSD — native або DoP; на цьому комп'ютері або на Raspberry Pi в мережі, вибирається в налаштуваннях плеєра ([як налаштувати](docs/user/quasar-sink.uk.md)). (власний репозиторій, [extoor/audiocore](https://github.com/extoor/audiocore)) |
| [`radiod`](https://github.com/extoor/dab-radiod) | Радіо DAB+: один мультиплекс із донгла RTL-SDR за `rtl_tcp`, кожна станція — живий потік для розділу сайту «QUASAR / LIVE». (з 0.6.0 — власний репозиторій, [extoor/dab-radiod](https://github.com/extoor/dab-radiod); [`radiod/`](radiod/) тут — попередня копія) |
| [`web/keynav`](web/keynav/) | Навігація сторінками з клавіатури: ↑↓ — вибір, Enter — відкрити або грати, Backspace — назад. |
| [`web/mine`](web/mine/) | Власні сторінки користувача, обране й нещодавнє (TypeScript, Svelte), Node.js збирає їх в один скрипт. |

Терміни: **подкаст** — шоу (наприклад, Zebra), **тека** — каталог у медіатеці (наприклад,
KissFM). В одній теці можуть лежати епізоди багатьох подкастів.

## Адреси

У вебі й у Gopher шляхи однакові:

| Шлях | Веб | Gopher |
|------|-----|--------|
| `/` | головна | кореневе меню |
| `/podcast/<slug>/` | епізоди подкасту | меню |
| `/dir/<slug>/` | епізоди теки | меню |
| `/trackers/…` | те саме для трекерних модулів (MOD, XM, S3M, IT): окремий розділ, перемикач під банером (`MP3 \| TRACKER \| ZX \| LOCAL`) | те саме, посилання в кореневому меню |
| `/zx/…` | те саме для музики ZX Spectrum (AY: PT3, зокрема TurboSound, PT2, PT1, STC із компіляцією ST3 і версією 1.x ST1, STP, SQT, ASC (і 0.x AS0), дампи регістрів PSG, файли `.ay` з власним плеєром на Z80, дампи регістрів YM, VTX і AYC) , музики TurboFM (TFC: два YM2203) і E-Tracker для SAM Coupé (SAA: SAA1099) | те саме |
| `/local/` | тека з комп'ютера відвідувача, грає в браузері (нічого не завантажується; Chrome і Edge її запам'ятовують): [web/localfiles](web/localfiles/) | — |
| `/favourites/`, `/recent/` | обране користувача після входу і що він слухав, з місцем, де зупинився (із застосунком сайту): [web/mine](web/mine/README.uk.md) | — |
| `/docs/` | довідка для слухачів, намальована з [docs/user/](docs/user/README.uk.md) | — |
| `/account`, `/admin` | профіль користувача; [адмінка](docs/admin.uk.md) (із застосунком сайту) | — |
| `/api/v1/…` | [API](docs/api.uk.md) застосунку сайту (із застосунком сайту) | — |
| `/lang/en`, `uk`, `ru` | мова: у кожної сторінки одна адреса для всіх трьох, показується мовою, вибраною перемикачем у її куті (запам'ятовується в cookie), інакше мовою браузера, інакше англійською (перемикач без скриптів: `/lang/<код>` запам'ятовує її й повертає на сторінку; жодна адреса сайту не має query); старі `/ru/…` і `/ua/…` ведуть на ту саму сторінку | — |
| `/playlists/…` | M3U8, завантажується файлом | M3U8 (тип 9) |
| `/media/<шлях>` | MP3 і модулі (лише `*.mp3`, `*.mod`, `*.xm`, `*.s3m`, `*.it`, `*.pt3`) | те саме (тип 9) |
| `/modules/<шлях>` | те саме з другої медіатеки — трекерних модулів (`--modules`, типово `/media/trackers`) | те саме (тип 9) |
| `/ay/<шлях>` | те саме з третьої — музики ZX Spectrum (AY) (`--ay`, типово `/media/ay`) | те саме (тип 9) |
| `/lib/<id>/<шлях>` | файли доданих медіатек (альбоми: FLAC, DSD, MP3; треки онлайн-сервісу аудіо: перенаправлення до його сховища, медіа браузер завантажує сам, їхні зображення — через застосунок; `lib/live/<SId>.loas` — станція DAB+ наживо від radiod, потоком через застосунок) через застосунок, лише тим, хто бачить їхній розділ (інакше 404, без входу 401) | — |
| `/<розділ>/search/<слова>/` | пошук треків онлайн-сервісу аудіо в розділі з ними (поле пошуку — на його сторінці; слова — частина шляху, сторінка створюється на запит) | — |

Сторінки, файли плеєра й плейлисти збираються разом із копіями в gzip (`<файл>.gz`); nginx
віддає їх як є (`gzip_static`), а не стискає кожну відповідь.

## Запуск

Розробка йде в dev-контейнері (`.devcontainer/`, образ Rust, зі своїм Docker для nginx):
він публікує на хості порти 7070 (Gopher) і 8080 (HTTP). Медіатеки — монтування rclone на
хості (`/media/podcasts`, `/media/trackers`, `/media/ay`), у контейнері — лише для читання:
як налаштувати їх користувацькими юнітами systemd і все оточення — у
[docs/dev.uk.md](docs/dev.uk.md).

```bash
# 1. скануємо медіатеку; базова адреса потрапляє в плейлисти
cargo run --release -p podscan -- --base-url http://<хост>:8080

# 2. будуємо меню й сторінки; хост і порт Gopher потрапляють у кожен рядок меню
cargo run --release -p sitegen -- --gopher-host <хост> --gopher-port 7070

# 3. сервери
cargo run --release -p gopherd -- --listen 0.0.0.0:7070
docker run --rm --network host -e SITE_ADDRESS=:8080 -e BUILD_DIR="$PWD/build" \
  -v "$PWD/build:$PWD/build:ro" -v /media:/media:ro -v "$PWD/nginx:/etc/nginx/site:ro" \
  nginx:alpine sh /etc/nginx/site/entrypoint.sh
```

Далі: `http://<хост>:8080/` у браузері й `gopher://<хост>:7070/` у Gopher-клієнті
(або `curl gopher://<хост>:7070/1/`). Параметри кожної програми — через `--help`.

Налаштування nginx бере з оточення (`SITE_ADDRESS`, `BUILD_DIR`, `MEDIA_DIR`,
`MODULES_DIR`, `AY_DIR` та інші — [docs/dev.uk.md](docs/dev.uk.md)); він говорить звичайним
HTTP, TLS — у того, хто стоїть попереду (у Kubernetes — Ingress).

## Образи контейнерів

У продакшені все працює в Kubernetes (dev-сервер — лише для розробки).
`docker/Dockerfile` збирає три образи, кожен під `linux/amd64` і `linux/arm64` з одним тегом:

| Ціль | Що це | Як запускається |
|------|---------|-----------------|
| `generator` | `sitegen --scan`: просканувати медіатеку й зібрати сайт однією командою; також `siteapp`, сайт як застосунок | CronJob; `siteapp` — Deployment (`app.enabled`) |
| `gopherd` | Gopher-сервер | Deployment |
| `web-nginx` | nginx з `nginx/`, звичайний HTTP на 8080 (TLS — на Ingress) | Deployment |

```bash
docker buildx build --pull --platform linux/amd64,linux/arm64 -f docker/Dockerfile \
  --target gopherd -t <registry>/podcast-site/gopherd:<tag> --push .
```

Усі образи rootless: працюють від UID/GID 65532 (числом — щоб `runAsNonRoot` у Kubernetes
міг це перевірити), без capabilities і без запису в кореневу ФС. Образ `web-nginx` бере останній
nginx mainline на момент збирання (`nginx:alpine` з `--pull`; CI перезбирає його щотижня).
У Dockerfile лишилася ціль Caddy `web` (Caddy з `caddy/Caddyfile`) — з 07.12.2026 її ніхто
не збирає.

Бінарники Rust крос-компілюються на рідній архітектурі машини збирання в статичні
musl-файли через `cargo-zigbuild` (Zig компілює й лінкує C-частини — SQLite і криптографію TLS
у siteapp — для обох цілей; Zig і cargo-zigbuild закріплені за sha256) — без емуляції. Розподільник пам'яті в програм свій
(dlmalloc, на Rust), не з libc: musl, який лінкує Zig, тримав на скані у 2,5 раза більше пам'яті. Наші образи — `distroless/static:nonroot`: без shell, не від root,
кілька мегабайтів. Генератор налаштовується змінними `PODCAST_BASE_URL`, `GOPHER_HOST`,
`GOPHER_PORT`; `gopherd --check <адреса>` — перевірка живості.

## Kubernetes

Усе розгортає Helm-чарт `deploy/helm/podcast-site`: застосунок сайту (або, для статичного сайту,
генератор як CronJob), nginx за Traefik із сертифікатом cert-manager, gopherd на своїй адресі (Multus),
SoundFont'и й пресети MilkDrop — усе без root, Pod Security «restricted». Медіатеки читаються прямо
з S3 (і з-під rclone crypt); PostgreSQL, потрібний для входу, ви створюєте самі (в інструкції —
CloudNativePG). Ставиться через Helm або ArgoCD.

- Покроково (значення поза git, Secret із rclone.conf, встановлення, мережа, оновлення, ArgoCD):
  [docs/deploy.uk.md](docs/deploy.uk.md).
- Адмінка (користувачі, журнал входів, розділи, плеєр, клавіші): [docs/admin.uk.md](docs/admin.uk.md).
- Як плеєр завантажує і буферизує, зі схемами за форматами і для quasar-sink: [docs/buffering.uk.md](docs/buffering.uk.md).
- Довідка для слухачів (quasar-sink і його розширення на кожній системі, клавіші, режими й налаштування плеєра, сайт): [docs/user/](docs/user/README.uk.md); sitegen малює ці самі файли сторінками сайту `/docs/` (посилання — внизу кожної сторінки).
- Якщо щось не працює: [docs/troubleshooting.uk.md](docs/troubleshooting.uk.md).

## Безперервна інтеграція

GitHub Actions (`.github/workflows/`):

- `ci.yml` на кожен push і pull request: `cargo fmt`, `clippy -D warnings`, тести,
  `cargo audit`, `cargo deny`, вбудовувані JS-модулі, конфіг nginx з останнім nginx
  (статичні сторінки й застосунок сайту) і
  gitleaks по всій історії (у публічному репозиторії не має бути секретів) і Helm-чарт
  (`helm lint`, kubeconform зі схемами cert-manager і Traefik).
- `radiod.yml`: образ [radiod](radiod/README.uk.md) (радіо DAB+), `ghcr.io/<owner>/<repo>/radiod`,
  лише коли змінився він або workspace: зміна сайту не перезапускає приймач.
- `images.yml`: три образи під amd64 + arm64 у
  `ghcr.io/<owner>/<repo>/{generator,gopherd,web-nginx}`
  з `main` і тегів `v*` (для pull request — лише збирання); раз на тиждень образи
  перезбираються з останнім nginx і свіжими базовими образами. Push у `main`, де змінилися
  лише документація, чарт або `deploy/`, образи не збирає — робочий сайт не зачіпається.
  Останній коміт, що змінював вихідний код образів, передається як `GIT_COMMIT` і слугує версією
  сайту: `rev <короткий геш>` унизу кожної сторінки (посилання
  на коміт) і в кореневому меню Gopher. Локальне збирання бере його з git (`-dirty` за
  незакомічених змін). Під ним — час збирання каталогу (`ДД.ММ.РРРР ГГ:ХХ`) у часовому
  поясі відвідувача (без JS — в UTC).
- `milkdrop.yml` на тег `milkdrop-<n>`: архіви пресетів і текстур плагіна MilkDrop, публікуються
  релізом, лише якщо їхні суми — ті, що в чарті (`milkdrop.archives`).
- `packages.yml`, його викликають workflow, що збирають, і щодня `audit.yml`: кожен пакет із
  lock-файлів спершу проходить через [Socket Firewall Free](https://github.com/SocketDev/sfw-free), який
  відмовляє у версії, відомій як шкідлива; доки він не пропустить, нічого не збирається.
- Dependabot оновлює actions, crates і базові образи: версія береться, коли їй тиждень,
  виправлення відомої вразливості — одразу.

## Безпека

- `gopherd` перевіряє кожен селектор до звернення до диска (жодних `..`, прихованих
  файлів, абсолютних шляхів, NUL і керівних байтів), розв'язує шлях разом із симлінками
  й віддає файл, лише якщо він усередині свого кореня. Довжина запиту, тайм-аути на читання й
  запис і кількість з'єднань обмежені. Сервер лише читає файли. За проксі адресу клієнта
  він бере із заголовка протоколу PROXY (v1, v2) лише з адрес самого проксі (`--proxy-from`):
  від них заголовок обов'язковий, з обмеженням розміру й часу; від решти його не шукають. Атаки покрито
  інтеграційними тестами (`gopherd/tests/server.rs`).
- nginx віддає з медіатек лише аудіофайли (модулі — завжди як
  `application/octet-stream`, не за вмістом) і надсилає Content Security Policy, яка
  дозволяє лише файли самого сайту (шрифти теж: без CDN): вбудовані скрипти не виконуються
  (дані сторінки — JSON-блок, його читає скрипт сайту), вбудованими можуть бути лише стилі. Адреса
  відвідувача (`X-Real-IP`) приймається лише від довірених проксі (`TRUSTED_PROXIES`, у чарті
  `web.trustedProxies`, типово `private_ranges`) і стоїть першою в рядку журналу доступу.
  Журнал — у форматі Combined. Кожне налаштування перевіряється, перш ніж потрапити в конфіг
  (`nginx/entrypoint.sh`); заголовок `Server` — `nginx` без версії (прибрати його nginx не вміє).
- Запити обмежено для кожної адреси відвідувача (`limit_req`): 600 на хвилину
  загалом і 20 на хвилину на вхід, зокрема застосунку ([API](docs/api.uk.md)) (`RATE_LIMIT`, `RATE_LIMIT_SIGN_IN`; у чарті
  `web.rateLimit`), понад це — 429. Це зупиняє одного клієнта, що засипає сайт запитами чи
  підбирає вхід, але не потік трафіку: від нього захищає мережа перед сайтом.
- У перевірок свої адреси, доступні лише з Kubernetes: nginx відповідає на `GET /health`
  на порту 8081, якого немає ні в Service, ні в Ingress (200, коли сайт зібрано, до того 503);
  gopherd відповідає на селектор `/health` (кореневим меню) лише з loopback пода, звідки
  приходять його exec-проби, для решти це неіснуючий шлях. Перевірки не журналюються;
  `web.logProbes` і `gopher.logProbes` у чарті це вмикають.
- Усе, що береться з тегів та імен файлів, у HTML екранується, а в меню Gopher
  очищується від табуляцій і переведень рядка.
- Без `unsafe`; `cargo audit` і `cargo deny` — перед кожним комітом.

## Стан

Працює, у продакшені: веб через HTTPS і Gopher на порту 70 власної адреси, в Kubernetes;
застосунок сайту з входом, закритими розділами, обраним, нещодавнім і адмінкою; медіатеки
з S3, онлайн-сервіс аудіо, радіо DAB+; плеєр із власним рушієм, MilkDrop і quasar-sink; API й застосунок для
Android.

## Ліцензія

[MIT](LICENSE).
