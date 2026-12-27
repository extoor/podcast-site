[English](README.md) | [Українська](README.uk.md) | **Русский**

<p align="center"><picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/banner.svg">
  <img src="docs/banner-transparent.svg" alt="QUASAR RADIO" width="760">
</picture></p>

<p align="center">
  <a href="https://github.com/extoor/podcast-site/actions/workflows/ci.yml?query=branch%3Amain"><img src="https://github.com/extoor/podcast-site/actions/workflows/ci.yml/badge.svg?branch=main" alt="Проверки"></a>
  <a href="https://github.com/extoor/podcast-site/actions/workflows/images.yml?query=branch%3Amain"><img src="https://github.com/extoor/podcast-site/actions/workflows/images.yml/badge.svg?branch=main" alt="Docker-образы"></a>
  <a href="https://github.com/extoor/podcast-site/actions/workflows/audit.yml?query=branch%3Amain"><img src="https://github.com/extoor/podcast-site/actions/workflows/audit.yml/badge.svg?branch=main" alt="Проверка уязвимостей"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="Лицензия: MIT"></a>
  <img src="https://img.shields.io/badge/Rust-stable-orange?logo=rust" alt="Rust">
  <img src="https://img.shields.io/badge/protocols-Gopher%20%7C%20HTTPS-8a2be2" alt="Gopher | HTTPS">
</p>

Небольшой каталог подкастов и музыки, доступный сразу по двум протоколам: **Gopher** и **HTTP(S)**.
Он строится из папок с файлами, на диске или в S3: подкасты (MP3), трекерные модули (MOD, XM, S3M, IT), музыка ZX
Spectrum, альбомы (FLAC, DSD и другое); кроме них — онлайн-сервис аудио и радио DAB+. Скан даёт меню, страницы и
плейлисты M3U8. Для открытых разделов достаточно статического сайта из них; с приложением сайта есть ещё вход,
закрытые разделы, «Избранное», админка и API.

- **Веб:** страницы в ретро-стиле, нарисованные только текстовыми символами (пиксельный
  баннер из `█`, рамки из символов псевдографики, без картинок), аудиоплеер в стиле DOS
  прямо на странице, полное управление с клавиатуры.
- **Gopher:** тот же каталог в виде меню с тем же баннером; эпизоды и плейлисты
  (`.m3u`) скачиваются по Gopher. В тексте меню только символы CP866, поэтому он
  правильно показывается и в Gopher-браузерах на ZX Spectrum.
- **Плейлисты:** M3U8 на каждый подкаст, каждую папку и все эпизоды сразу — для VLC,
  foobar2000, mpv и подобных.
- **После входа:** разделы для выбранных людей, «Избранное», что слушали и где остановились, ненужные разделы можно
  скрыть.
- **Вне браузера:** звук бит в бит на ЦАП через
  [quasar-sink](https://github.com/extoor/audiocore/tree/main/sink) и приложение для Android, Quasar Player, через [API](docs/api.ru.md) сайта.

## Как это устроено

<a href="docs/architecture.svg"><img src="docs/architecture.svg" alt="Как работает сайт: источники, сборка, отдача, прослушивание, доставка" width="100%"></a>

<sub>Клик по картинке откроет её отдельно, увеличивайте масштабом браузера (она векторная, чёткая при любом размере). То же в кластере: [docs/cluster.svg](docs/cluster.svg).</sub>

Одни данные — два вывода. Страницы, меню и плейлисты собираются при скане, а не на каждый запрос. Без
приложения серверы только читают файлы; с ним nginx спрашивает siteapp о каждой странице и каждом
файле, а музыку отдаёт siteapp.

| Часть | Что делает |
|-------|------------|
| [`podscan`](podscan/) | Сканирует медиатеки. Читает только теги и заголовки (у MP3 — тег ID3 и первый MPEG-фрейм, у FLAC — STREAMINFO, также DSD, WAV, Ogg, AAC, VGM, MIDI; маленькие модули и файлы ZX — целиком), и только новых и изменённых файлов. Если тегов нет, исполнитель и название разбираются из имени файла. Пишет `catalog.json` и плейлисты. |
| [`store`](store/) | Где лежит медиатека: папка или S3, которое читается напрямую (подпись AWS v4, диапазоны, `crypt` от rclone), со счётчиками, как отвечает сервер. |
| [`podcasts.toml`](podcasts.toml) | Правила, по которым эпизоды попадают в подкасты (шоу): варианты написания тега альбома и префиксы имён файлов. |
| [`sitegen`](sitegen/) | Строит из `catalog.json` меню Gopher и HTML-страницы. |
| [`siteapp`](siteapp/) | Сайт как приложение (axum): собирает сайт, как `sitegen --scan`, дальше по расписанию и по SIGHUP, пишет страницы на том сайта и отвечает nginx (`PAGES=app`): кому можно страницу или файл, файлы из S3, вход (Google, passkey), админка, «Избранное» и «Недавнее», API, онлайн-сервис аудио и радио. Его данные — в PostgreSQL. |
| [`gopherd`](gopherd/) | Gopher-сервер только на чтение (Rust, tokio). |
| [`qlog`](qlog/) | Строки лога программ выше: время в UTC, знак (`·` новость, `!` предупреждение, `✗` ошибка), сообщение; в цвете, `NO_COLOR` выключает цвета. |
| [`nginx`](nginx/) | Конфиг веб-сервера (nginx): страницы, плейлисты, аудио с Range-запросами (перемотка), заголовки, лимиты. |
| [`caddy/Caddyfile`](caddy/Caddyfile) | То же на Caddy, каким было 07.12.2026: больше не поддерживается и не собирается, оставлено на случай возврата. |
| [`web/textplayer`](web/textplayer/) | Аудиоплеер в стиле DOS; отдельный модуль без зависимостей, годится и для других проектов. |
| [`audiocore`](https://github.com/extoor/audiocore/tree/main/audiocore) | Звуковой движок плеера (Rust → WebAssembly), бесшовно, файлы качаются кусками (маленькие файлы чипов и модулей — целиком): MP3, FLAC, WAV, DSD (DSF, DFF, DST), Ogg Vorbis и Opus, AAC (LC, HE-AAC v1 и v2); трекерные модули (MOD, XM, S3M, IT, на xmrsplayer), AY-музыка ZX Spectrum (PT3 и TurboSound, PT2, PT1, STC, ST3, ST1, STP, SQT, ASC, AS0, `.ay` с его кодом Z80, дампы PSG, YM, VTX, AYC), TFC, E-Tracker (SAA1099), VGM для чипов OPL, MIDI на SoundFont; сверен с эталонными декодерами и плеерами ([результаты](https://github.com/extoor/audiocore/blob/main/audiocore/RESULTS.ru.md)); sitegen кладёт его на сайт как `player/audiocore.<хеш>.wasm`. (свой репозиторий, [extoor/audiocore](https://github.com/extoor/audiocore)) |
| [`milkviz`](milkviz/README.ru.md) | Визуализатор, играющий пресеты MilkDrop (Rust → WebAssembly), для панели плеера; пресеты MilkDrop 1 и 2 (шейдеры переводятся в GLSL), плавная смена пресетов, наши пресеты; в плеере — плагин `M` (в окне, фоном страницы или на весь экран, `Shift+M`). |
| [`quasar-sink`](https://github.com/extoor/audiocore/tree/main/sink) | Звук плеера прямо на ЦАП, бит в бит (Rust; Linux, macOS, Windows): PCM на частоте и разрядности источника, DSD — native или DoP; на этом компьютере или на Raspberry Pi в сети, выбирается в настройках плеера ([как настроить](docs/user/quasar-sink.ru.md)). (свой репозиторий, [extoor/audiocore](https://github.com/extoor/audiocore)) |
| [`radiod`](https://github.com/extoor/dab-radiod) | Радио DAB+: один мультиплекс с брелока RTL-SDR за `rtl_tcp`, каждая станция — живой поток для раздела сайта «QUASAR / LIVE». (с 0.6.0 — свой репозиторий, [extoor/dab-radiod](https://github.com/extoor/dab-radiod); [`radiod/`](radiod/) здесь — прежняя копия) |
| [`web/keynav`](web/keynav/) | Навигация по страницам с клавиатуры: ↑↓ — выбор, Enter — открыть или играть, Backspace — назад. |
| [`web/mine`](web/mine/) | Собственные страницы пользователя, «Избранное» и «Недавнее» (TypeScript, Svelte), Node.js собирает их в один скрипт. |

Термины: **подкаст** — шоу (например, Zebra), **папка** — каталог в медиатеке (например,
KissFM). В одной папке могут лежать эпизоды многих подкастов.

## Адреса

В вебе и в Gopher пути одинаковые:

| Путь | Веб | Gopher |
|------|-----|--------|
| `/` | главная | корневое меню |
| `/podcast/<slug>/` | эпизоды подкаста | меню |
| `/dir/<slug>/` | эпизоды папки | меню |
| `/trackers/…` | то же для трекерных модулей (MOD, XM, S3M, IT): отдельный раздел, переключатель под баннером (`MP3 \| TRACKER \| ZX \| LOCAL`) | то же, ссылка в корневом меню |
| `/zx/…` | то же для музыки ZX Spectrum (AY: PT3, в том числе TurboSound, PT2, PT1, STC с компиляцией ST3 и версией 1.x ST1, STP, SQT, ASC (и 0.x AS0), дампы регистров PSG, файлы `.ay` со своим плеером на Z80, дампы регистров YM, VTX и AYC) , музыки TurboFM (TFC: два YM2203) и E-Tracker для SAM Coupé (SAA: SAA1099) | то же |
| `/local/` | папка с компьютера посетителя, играет в браузере (ничего не загружается; Chrome и Edge её запоминают): [web/localfiles](web/localfiles/) | — |
| `/favourites/`, `/recent/` | избранное пользователя после входа и что он слушал, с местом, где остановился (с приложением сайта): [web/mine](web/mine/README.ru.md) | — |
| `/docs/` | справка для слушателей, нарисованная из [docs/user/](docs/user/README.ru.md) | — |
| `/account`, `/admin` | профиль пользователя; [админка](docs/admin.ru.md) (с приложением сайта) | — |
| `/api/v1/…` | [API](docs/api.ru.md) приложения сайта (с приложением сайта) | — |
| `/lang/en`, `uk`, `ru` | язык: у каждой страницы один адрес на всех трёх, показывается на языке, выбранном переключателем в её углу (запоминается в cookie), иначе на языке браузера, иначе на английском (переключатель без скриптов: `/lang/<код>` запоминает его и возвращает на страницу; ни у одного адреса сайта нет query); старые `/ru/…` и `/ua/…` ведут на ту же страницу | — |
| `/playlists/…` | M3U8, скачивается файлом | M3U8 (тип 9) |
| `/media/<путь>` | MP3 и модули (только `*.mp3`, `*.mod`, `*.xm`, `*.s3m`, `*.it`, `*.pt3`) | то же (тип 9) |
| `/modules/<путь>` | то же из второй медиатеки — трекерных модулей (`--modules`, по умолчанию `/media/trackers`) | то же (тип 9) |
| `/ay/<путь>` | то же из третьей — музыки ZX Spectrum (AY) (`--ay`, по умолчанию `/media/ay`) | то же (тип 9) |
| `/lib/<id>/<путь>` | файлы добавленных медиатек (альбомы: FLAC, DSD, MP3; треки онлайн-сервиса аудио: перенаправление в его хранилище, медиа браузер скачивает сам, их картинки — через приложение; `lib/live/<SId>.loas` — станция DAB+ вживую от radiod, потоком через приложение) через приложение, только тем, кто видит их раздел (иначе 404, без входа 401) | — |
| `/<раздел>/search/<слова>/` | поиск треков онлайн-сервиса аудио в разделе с ними (поле поиска — на его странице; слова — часть пути, страница создаётся по запросу) | — |

Страницы, файлы плеера и плейлисты собираются вместе с копиями в gzip (`<файл>.gz`); nginx
отдаёт их как есть (`gzip_static`), а не сжимает каждый ответ.

## Запуск

Разработка идёт в dev-контейнере (`.devcontainer/`, образ Rust, со своим Docker для nginx):
он публикует на хосте порты 7070 (Gopher) и 8080 (HTTP). Медиатеки — монтирования rclone на
хосте (`/media/podcasts`, `/media/trackers`, `/media/ay`), в контейнере — только на чтение:
как настроить их пользовательскими юнитами systemd и всё окружение — в
[docs/dev.ru.md](docs/dev.ru.md).

```bash
# 1. сканируем медиатеку; базовый адрес попадает в плейлисты
cargo run --release -p podscan -- --base-url http://<хост>:8080

# 2. строим меню и страницы; хост и порт Gopher попадают в каждую строку меню
cargo run --release -p sitegen -- --gopher-host <хост> --gopher-port 7070

# 3. серверы
cargo run --release -p gopherd -- --listen 0.0.0.0:7070
docker run --rm --network host -e SITE_ADDRESS=:8080 -e BUILD_DIR="$PWD/build" \
  -v "$PWD/build:$PWD/build:ro" -v /media:/media:ro -v "$PWD/nginx:/etc/nginx/site:ro" \
  nginx:alpine sh /etc/nginx/site/entrypoint.sh
```

Дальше: `http://<хост>:8080/` в браузере и `gopher://<хост>:7070/` в Gopher-клиенте
(или `curl gopher://<хост>:7070/1/`). Параметры каждой программы — по `--help`.

Настройки nginx берёт из окружения (`SITE_ADDRESS`, `BUILD_DIR`, `MEDIA_DIR`,
`MODULES_DIR`, `AY_DIR` и другие — [docs/dev.ru.md](docs/dev.ru.md)); он говорит обычным HTTP,
TLS — у того, кто стоит впереди (в Kubernetes — Ingress).

## Образы контейнеров

В продакшене всё работает в Kubernetes (dev-сервер — только для разработки).
`docker/Dockerfile` собирает три образа, каждый под `linux/amd64` и `linux/arm64` с одним тегом:

| Цель | Что это | Как запускается |
|------|---------|-----------------|
| `generator` | `sitegen --scan`: просканировать медиатеку и собрать сайт одной командой; также `siteapp`, сайт как приложение | CronJob; `siteapp` — Deployment (`app.enabled`) |
| `gopherd` | Gopher-сервер | Deployment |
| `web-nginx` | nginx с `nginx/`, обычный HTTP на 8080 (TLS — на Ingress) | Deployment |

```bash
docker buildx build --pull --platform linux/amd64,linux/arm64 -f docker/Dockerfile \
  --target gopherd -t <registry>/podcast-site/gopherd:<tag> --push .
```

Все образы rootless: работают от UID/GID 65532 (числом — чтобы `runAsNonRoot` в Kubernetes
мог это проверить), без capabilities и без записи в корневую ФС. Образ `web-nginx` берёт последний
nginx mainline на момент сборки (`nginx:alpine` с `--pull`; CI пересобирает его каждую
неделю). В Dockerfile осталась цель Caddy `web` (Caddy с `caddy/Caddyfile`) — с 07.12.2026
её никто не собирает.

Бинарники Rust кросс-компилируются на родной архитектуре машины сборки в статические
musl-файлы через `cargo-zigbuild` (Zig компилирует и линкует C-части — SQLite и криптографию
TLS в siteapp — для обеих целей; Zig и cargo-zigbuild закреплены по sha256) — без эмуляции. Распределитель памяти у программ свой
(dlmalloc, на Rust), не из libc: musl, который линкует Zig, держал на скане в 2,5 раза больше памяти. Наши образы — `distroless/static:nonroot`: без shell, не от root,
несколько мегабайт. Генератор настраивается переменными `PODCAST_BASE_URL`, `GOPHER_HOST`,
`GOPHER_PORT`; `gopherd --check <адрес>` — проверка живости.

## Kubernetes

Всё разворачивает Helm-чарт `deploy/helm/podcast-site`: приложение сайта (или, для статического сайта,
генератор как CronJob), nginx за Traefik с сертификатом cert-manager, gopherd на своём адресе (Multus),
SoundFont'ы и пресеты MilkDrop — всё без root, Pod Security «restricted». Медиатеки читаются прямо
из S3 (и из-под rclone crypt); PostgreSQL, нужный для входа, вы заводите сами (в инструкции —
CloudNativePG). Ставится через Helm или ArgoCD.

- По шагам (значения вне git, Secret с rclone.conf, установка, сеть, обновление, ArgoCD):
  [docs/deploy.ru.md](docs/deploy.ru.md).
- Админка (пользователи, журнал входов, разделы, плеер, клавиши): [docs/admin.ru.md](docs/admin.ru.md).
- Как плеер качает и буферизует, со схемами по форматам и для quasar-sink: [docs/buffering.ru.md](docs/buffering.ru.md).
- Справка для слушателей (quasar-sink и его расширение на каждой системе, клавиши, режимы и настройки плеера, сайт): [docs/user/](docs/user/README.ru.md); sitegen рисует эти же файлы страницами сайта `/docs/` (ссылка — внизу каждой страницы).
- Если что-то не работает: [docs/troubleshooting.ru.md](docs/troubleshooting.ru.md).

## Непрерывная интеграция

GitHub Actions (`.github/workflows/`):

- `ci.yml` на каждый push и pull request: `cargo fmt`, `clippy -D warnings`, тесты,
  `cargo audit`, `cargo deny`, встраиваемые JS-модули, конфиг nginx с последним nginx
  (статические страницы и приложение сайта) и
  gitleaks по всей истории (в публичном репозитории не должно быть секретов) и Helm-чарт
  (`helm lint`, kubeconform со схемами cert-manager и Traefik).
- `radiod.yml`: образ [radiod](radiod/README.ru.md) (радио DAB+), `ghcr.io/<owner>/<repo>/radiod`,
  только когда менялся он или workspace: правка сайта не перезапускает приёмник.
- `images.yml`: три образа под amd64 + arm64 в
  `ghcr.io/<owner>/<repo>/{generator,gopherd,web-nginx}`
  из `main` и тегов `v*` (для pull request — только сборка); раз в неделю образы
  пересобираются с последним nginx и свежими базовыми образами. Push в `main`, где поменялись
  только документация, чарт или `deploy/`, образы не собирает — работающий сайт не трогается.
  Последний коммит, менявший исходники образов, передаётся как `GIT_COMMIT` и служит версией
  сайта: `rev <короткий хеш>` внизу каждой страницы (ссылка
  на коммит) и в корневом меню Gopher. Локальная сборка берёт его из git (`-dirty` при
  незакоммиченных правках). Под ним — время сборки каталога (`ДД.ММ.ГГГГ ЧЧ:ММ`) в часовом
  поясе посетителя (без JS — в UTC).
- `milkdrop.yml` по тегу `milkdrop-<n>`: архивы пресетов и текстур плагина MilkDrop, публикуются
  релизом, только если их суммы — те, что в чарте (`milkdrop.archives`).
- `packages.yml`, его вызывают workflow, которые собирают, и каждый день `audit.yml`: каждый пакет из
  lock-файлов сначала проходит через [Socket Firewall Free](https://github.com/SocketDev/sfw-free), который
  отказывает в версии, известной как вредоносная; пока он не пропустит, ничего не собирается.
- Dependabot обновляет actions, crates и базовые образы: версия берётся, когда ей неделя,
  исправление известной уязвимости — сразу.

## Безопасность

- `gopherd` проверяет каждый селектор до обращения к диску (никаких `..`, скрытых
  файлов, абсолютных путей, NUL и управляющих байтов), разрешает путь вместе с симлинками
  и отдаёт файл, только если он внутри своего корня. Длина запроса, таймауты на чтение и
  запись и число соединений ограничены. Сервер только читает файлы. За прокси адрес клиента
  он берёт из заголовка протокола PROXY (v1, v2) только с адресов самого прокси
  (`--proxy-from`): от них заголовок обязателен, с ограничением размера и времени; от
  остальных его не ищут. Атаки покрыты
  интеграционными тестами (`gopherd/tests/server.rs`).
- nginx отдаёт из медиатек только аудиофайлы (модули — всегда как
  `application/octet-stream`, не по содержимому) и присылает Content Security Policy, которая
  разрешает лишь файлы самого сайта (шрифты тоже: без CDN): встроенные скрипты не исполняются
  (данные страницы — JSON-блок, его читает скрипт сайта), встроенными могут быть только стили. Адрес
  посетителя (`X-Real-IP`) принимается только от доверенных прокси (`TRUSTED_PROXIES`, в чарте
  `web.trustedProxies`, по умолчанию `private_ranges`) и стоит первым в строке лога доступа.
  Лог — в формате Combined. Каждая настройка проверяется, прежде чем попасть в конфиг
  (`nginx/entrypoint.sh`); заголовок `Server` — `nginx` без версии (убрать его nginx не умеет).
- Запросы ограничены для каждого адреса посетителя (`limit_req`): 600 в минуту
  всего и 20 в минуту на вход, в том числе приложения ([API](docs/api.ru.md)) (`RATE_LIMIT`, `RATE_LIMIT_SIGN_IN`; в чарте
  `web.rateLimit`), сверх — 429. Это останавливает одного клиента, который засыпает сайт
  запросами или подбирает вход, но не поток трафика: от него защищает сеть перед сайтом.
- У проверок свои адреса, доступные только из Kubernetes: nginx отвечает на `GET /health`
  на порту 8081, которого нет ни в Service, ни в Ingress (200, когда сайт собран, до того 503);
  gopherd отвечает на селектор `/health` (корневым меню) только с loopback пода, откуда
  приходят его exec-пробы, для остальных это несуществующий путь. Проверки не логируются;
  `web.logProbes` и `gopher.logProbes` в чарте это включают.
- Всё, что берётся из тегов и имён файлов, в HTML экранируется, а в меню Gopher
  очищается от табуляций и переводов строк.
- Без `unsafe`; `cargo audit` и `cargo deny` — перед каждым коммитом.

## Состояние

Работает, в продакшене: веб по HTTPS и Gopher на порту 70 собственного адреса, в Kubernetes;
приложение сайта с входом, закрытыми разделами, «Избранным», «Недавним» и админкой; медиатеки
из S3, онлайн-сервис аудио, радио DAB+; плеер со своим движком, MilkDrop и quasar-sink; API и приложение для
Android.

## Лицензия

[MIT](LICENSE).
