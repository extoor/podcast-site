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

Небольшой каталог подкастов, доступный сразу по двум протоколам: **Gopher** и **HTTP(S)**.
Каталог строится из папки с MP3-файлами (и трекерными модулями: MOD, XM, S3M, IT):
один раз сканируем, получаем готовые меню,
страницы и плейлисты M3U8, а серверы их только отдают.

- **Веб:** страницы в ретро-стиле, нарисованные только текстовыми символами (пиксельный
  баннер из `█`, рамки из символов псевдографики, без картинок), аудиоплеер в стиле DOS
  прямо на странице, полное управление с клавиатуры.
- **Gopher:** тот же каталог в виде меню с тем же баннером; эпизоды и плейлисты
  (`.m3u`) скачиваются по Gopher. В тексте меню только символы CP866, поэтому он
  правильно показывается и в Gopher-браузерах на ZX Spectrum.
- **Плейлисты:** M3U8 на каждый подкаст, каждую папку и все эпизоды сразу — для VLC,
  foobar2000, mpv и подобных.

## Как это устроено

<a href="docs/architecture.svg"><img src="docs/architecture.svg" alt="Как работает сайт: источники, сборка, отдача, прослушивание, доставка" width="100%"></a>

<sub>Клик по картинке откроет её отдельно, увеличивайте масштабом браузера (она векторная, чёткая при любом размере). То же в кластере: [docs/cluster.svg](docs/cluster.svg).</sub>

Одни данные — два вывода. Генераторы запускаются по команде или по расписанию, а не на
каждый запрос; серверы только читают файлы.

| Часть | Что делает |
|-------|------------|
| [`podscan`](podscan/) | Сканирует медиатеку. За одно небольшое чтение берёт из каждого файла ID3-тег и первый MPEG-фрейм (версия, битрейт, CBR/VBR, частота, каналы, длительность) — файл целиком не скачивается. Если тегов нет, исполнитель и название разбираются из имени файла. Пишет `catalog.json` и плейлисты. |
| [`podcasts.toml`](podcasts.toml) | Правила, по которым эпизоды попадают в подкасты (шоу): варианты написания тега альбома и префиксы имён файлов. |
| [`sitegen`](sitegen/) | Строит из `catalog.json` меню Gopher и HTML-страницы. |
| [`siteapp`](siteapp/) | Сайт как приложение (axum): собирает сайт, как `sitegen --scan`, дальше по расписанию и по SIGHUP, и пишет страницы на том сайта, а Caddy отдаёт их файлами (ETag, gzip); Caddy передаёт ему вход и админку (`PAGES=app`). Основа динамического сайта. |
| [`gopherd`](gopherd/) | Gopher-сервер только на чтение (Rust, tokio). |
| [`caddy/Caddyfile`](caddy/Caddyfile) | Конфиг веб-сервера: страницы, плейлисты, аудио с Range-запросами (перемотка). |
| [`nginx`](nginx/) | Тот же веб-сервер на nginx вместо Caddy (`web.server` в чарте): тот же сайт, настройки и заголовки. |
| [`web/textplayer`](web/textplayer/) | Аудиоплеер в стиле DOS; отдельный модуль без зависимостей, годится и для других проектов. |
| [`audiocore`](audiocore/) | Звуковой движок плеера (Rust → WebAssembly): потоковый MP3 с бесшовным воспроизведением, трекерные модули (MOD, XM, S3M, IT, на xmrsplayer) и AY-музыка (PT3, в том числе TurboSound); sitegen кладёт его на сайт как `player/audiocore.<хеш>.wasm`. |
| [`web/keynav`](web/keynav/) | Навигация по страницам с клавиатуры: ↑↓ — выбор, Enter — открыть или играть, Backspace — назад. |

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
| `/zx/…` | то же для музыки ZX Spectrum (AY: PT3, в том числе TurboSound, PT2, PT1, STC и его компиляция ST3, STP, SQT, ASC) , музыки TurboFM (TFC: два YM2203) и E-Tracker для SAM Coupé (SAA: SAA1099) | то же |
| `/local/` | папка с компьютера посетителя, играет в браузере (ничего не загружается; Chrome и Edge её запоминают): [web/localfiles](web/localfiles/) | — |
| `/lang/en`, `uk`, `ru` | язык: у каждой страницы один адрес на всех трёх, показывается на языке, выбранном переключателем в её углу (запоминается в cookie), иначе на языке браузера, иначе на английском (переключатель без скриптов: `/lang/<код>` запоминает его и возвращает на страницу; ни у одного адреса сайта нет query); старые `/ru/…` и `/ua/…` ведут на ту же страницу | — |
| `/playlists/…` | M3U8, скачивается файлом | M3U8 (тип 9) |
| `/media/<путь>` | MP3 и модули (только `*.mp3`, `*.mod`, `*.xm`, `*.s3m`, `*.it`, `*.pt3`) | то же (тип 9) |
| `/modules/<путь>` | то же из второй медиатеки — трекерных модулей (`--modules`, по умолчанию `/media/trackers`) | то же (тип 9) |
| `/ay/<путь>` | то же из третьей — музыки ZX Spectrum (AY) (`--ay`, по умолчанию `/media/ay`) | то же (тип 9) |
| `/lib/<id>/<путь>` | файлы добавленных медиатек (альбомы: FLAC, DSD, MP3; `lib/audius/<id>.mp3` — треки Audius: перенаправление в хранилище Audius, медиа браузер скачивает сам; `lib/audius/<id>.jpg` — его картинка, через приложение) через приложение, только тем, кто видит их раздел (иначе 404, без входа 401) | — |
| `/<раздел>/search/<слова>/` | поиск треков Audius в разделе с ними (поле поиска — на его странице; слова — часть пути, страница создаётся по запросу) | — |

Страницы, файлы плеера и плейлисты собираются вместе с копиями в gzip (`<файл>.gz`); Caddy
отдаёт их как есть (`precompressed gzip`), а не сжимает каждый ответ.

## Запуск

Разработка идёт в dev-контейнере (`.devcontainer/`, образ Rust): он ставит Caddy и
публикует на хосте порты 7070 (Gopher) и 8080 (HTTP). Медиатеки — монтирования rclone на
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
caddy run --config caddy/Caddyfile --adapter caddyfile
```

Дальше: `http://<хост>:8080/` в браузере и `gopher://<хост>:7070/` в Gopher-клиенте
(или `curl gopher://<хост>:7070/1/`). Параметры каждой программы — по `--help`.

В продакшене Caddy берёт из окружения `SITE_ADDRESS` (домен; сертификат он получит сам),
`BUILD_DIR`, `MEDIA_DIR`, `MODULES_DIR` и `AY_DIR`. Тот же сайт на nginx (те же
настройки; обычный HTTP, TLS — впереди), через Docker:

```bash
docker run --rm --network host -e SITE_ADDRESS=:8080 -e BUILD_DIR="$PWD/build" \
  -v "$PWD/build:$PWD/build:ro" -v "$PWD/nginx:/etc/nginx/site:ro" \
  nginx:alpine sh /etc/nginx/site/entrypoint.sh
```

## Образы контейнеров

В продакшене всё работает в Kubernetes (dev-сервер — только для разработки).
`docker/Dockerfile` собирает четыре образа, каждый под `linux/amd64` и `linux/arm64` с одним тегом:

| Цель | Что это | Как запускается |
|------|---------|-----------------|
| `generator` | `sitegen --scan`: просканировать медиатеку и собрать сайт одной командой; также `siteapp`, сайт как приложение | CronJob; `siteapp` — Deployment (`app.enabled`) |
| `gopherd` | Gopher-сервер | Deployment |
| `web` | Caddy с `caddy/Caddyfile`, обычный HTTP на 8080 (TLS — на Ingress) | Deployment |
| `web-nginx` | то же на nginx (`nginx/`), вместо `web`: `web.server: nginx` в чарте | Deployment |

```bash
docker buildx build --pull --platform linux/amd64,linux/arm64 -f docker/Dockerfile \
  --target gopherd -t <registry>/podcast-site/gopherd:<tag> --push .
```

Все образы rootless: работают от UID/GID 65532 (числом — чтобы `runAsNonRoot` в Kubernetes
мог это проверить), без capabilities и без записи в корневую ФС. Образ `web` берёт последний
Caddy 2.x на момент сборки (`caddy:2-builder-alpine` и `caddy:2-alpine` с `--pull`), собранный
с плагином [transform-encoder](https://github.com/caddyserver/transform-encoder) для лога
доступа, — его нужно регулярно пересобирать. Образ `web-nginx` так же берёт последний
nginx mainline (`nginx:alpine` с `--pull`).

Бинарники Rust кросс-компилируются на родной архитектуре машины сборки в статические
musl-файлы через `cargo-zigbuild` (Zig компилирует и линкует C-части — SQLite и криптографию
TLS в siteapp — для обеих целей; Zig и cargo-zigbuild закреплены по sha256) — без эмуляции. Наши образы — `distroless/static:nonroot`: без shell, не от root,
несколько мегабайт. Генератор настраивается переменными `PODCAST_BASE_URL`, `GOPHER_HOST`,
`GOPHER_PORT`; `gopherd --check <адрес>` — проверка живости.

## Kubernetes

Всё разворачивает Helm-чарт `deploy/helm/podcast-site`: генератор (CronJob), Caddy за Traefik с
сертификатом cert-manager, gopherd на своём адресе (Multus) и аудио через rclone CSI-драйвер —
всё без root, Pod Security «restricted». Ставится через Helm или ArgoCD.

- По шагам (значения вне git, Secret для rclone, установка, сеть, обновление, ArgoCD):
  [docs/deploy.ru.md](docs/deploy.ru.md).
- Админка (пользователи, журнал входов, разделы, плеер, клавиши): [docs/admin.ru.md](docs/admin.ru.md).
- Если что-то не работает: [docs/troubleshooting.ru.md](docs/troubleshooting.ru.md).

## Непрерывная интеграция

GitHub Actions (`.github/workflows/`):

- `ci.yml` на каждый push и pull request: `cargo fmt`, `clippy -D warnings`, тесты,
  `cargo audit`, `cargo deny`, встраиваемые JS-модули, `Caddyfile` с последним Caddy, конфиг nginx с последним nginx
  (статические страницы и приложение сайта) и
  gitleaks по всей истории (в публичном репозитории не должно быть секретов) и Helm-чарт
  (`helm lint`, kubeconform со схемами cert-manager и Traefik).
- `images.yml`: четыре образа под amd64 + arm64 в
  `ghcr.io/<owner>/<repo>/{generator,gopherd,web,web-nginx}`
  из `main` и тегов `v*` (для pull request — только сборка); раз в неделю образы
  пересобираются с последними Caddy, nginx и свежими базовыми образами. Push в `main`, где поменялись
  только документация, чарт или `deploy/`, образы не собирает — работающий сайт не трогается.
  Последний коммит, менявший исходники образов, передаётся как `GIT_COMMIT` и служит версией
  сайта: `rev <короткий хеш>` внизу каждой страницы (ссылка
  на коммит) и в корневом меню Gopher. Локальная сборка берёт его из git (`-dirty` при
  незакоммиченных правках). Под ним — время сборки каталога (`ДД.ММ.ГГГГ ЧЧ:ММ`) в часовом
  поясе посетителя (без JS — в UTC).
- Dependabot обновляет actions, crates и базовые образы.

## Безопасность

- `gopherd` проверяет каждый селектор до обращения к диску (никаких `..`, скрытых
  файлов, абсолютных путей, NUL и управляющих байтов), разрешает путь вместе с симлинками
  и отдаёт файл, только если он внутри своего корня. Длина запроса, таймауты на чтение и
  запись и число соединений ограничены. Сервер только читает файлы. Атаки покрыты
  интеграционными тестами (`gopherd/tests/server.rs`).
- Caddy отдаёт из медиатеки только MP3 и трекерные модули (модули — всегда как
  `application/octet-stream`, не по содержимому), присылает Content Security Policy, которая
  разрешает лишь файлы самого сайта (шрифты тоже: без CDN) и встроенный код страниц, и
  работает с
  выключенным админ-API. Адрес посетителя (`X-Real-IP`, `X-Forwarded-For`) принимается только
  от доверенных прокси (`TRUSTED_PROXIES`, в чарте `web.trustedProxies`, по умолчанию
  `private_ranges`) и стоит первым в строке лога доступа. Лог — в формате Combined (как у Apache
  и nginx).
- Запросы ограничены для каждого адреса посетителя (плагин caddy-ratelimit): 600 в минуту
  всего и 20 в минуту на вход (`RATE_LIMIT`, `RATE_LIMIT_SIGN_IN`; в чарте
  `web.rateLimit`), сверх — 429. Это останавливает одного клиента, который засыпает сайт
  запросами или подбирает вход, но не поток трафика: от него защищает сеть перед сайтом.
- У проверок свои адреса, доступные только из Kubernetes: Caddy отвечает на `GET /health`
  на порту 8081, которого нет ни в Service, ни в Ingress (200, когда сайт собран, до того 503);
  gopherd отвечает на селектор `/health` (корневым меню) только с loopback пода, откуда
  приходят его exec-пробы, для остальных это несуществующий путь. Проверки не логируются;
  `web.logProbes` и `gopher.logProbes` в чарте это включают.
- С `web.server: nginx` (образ `web-nginx`) всё сказанное выше действует и на nginx: те же
  медиатеки, заголовки и CSP, адрес посетителя из `X-Real-IP` только от доверенных прокси
  (`real_ip`), те же лимиты (`limit_req`, 429), порт проверок; каждая настройка
  проверяется, прежде чем попасть в конфиг (`nginx/entrypoint.sh`). Его заголовок
  `Server` — `nginx` без версии (убрать его nginx не умеет).
- Всё, что берётся из тегов и имён файлов, в HTML экранируется, а в меню Gopher
  очищается от табуляций и переводов строк.
- Без `unsafe`; `cargo audit` и `cargo deny` — перед каждым коммитом.

## Состояние

Работает: сканирование, плейлисты, меню и сервер Gopher, HTML-страницы, плеер, Caddy
в разработке, multi-arch rootless-образы в GHCR, Helm-чарт. Сайт работает в Kubernetes:
веб по HTTPS и Gopher на порту 70 собственного адреса.

## Лицензия

[MIT](LICENSE).
