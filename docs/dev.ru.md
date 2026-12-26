[English](dev.md) | [Українська](dev.uk.md) | **Русский**

# Окружение для разработки

Разработка идёт в dev-контейнере (`.devcontainer/`) на Linux-хосте, к которому VS Code
подключается по Remote-SSH. Хост монтирует медиатеки через rclone; контейнер видит их
только на чтение и запускает генератор и оба сервера. В продакшене всё работает в
Kubernetes ([deploy.ru.md](deploy.ru.md)); хост — только для разработки.

## Что есть в контейнере

- образ Rust (`mcr.microsoft.com/devcontainers/rust`) с целями musl и
  `wasm32-unknown-unknown`, `cargo-audit` и `cargo-deny`;
- Caddy из официального репозитория — для предпросмотра в размере телефона (ниже; сам сайт
  работает на nginx; плагины лога и ограничения запросов добавлены `caddy add-package` для
  старого `caddy/Caddyfile`);
- Chromium, Node.js, GPG (проверяет коммиты, подписанные до 24.12.2026), GitHub CLI;
- gitleaks (история перед push) и GoReleaser (выпуски проверяются здесь до тега) —
  загрузки выпусков с закреплённой версией и sha256;
- для визуализатора MilkDrop: glslang (проверяет шейдеры, переведённые в GLSL), ImageMagick
  и unzip (архив картинок, `utils/milkviz-textures.sh`), cmake, заголовки EGL и GL, glm и
  ffmpeg (сверка с эталоном, `utils/milkviz-ref.sh`);
- для сверки звукового движка с эталонными плеерами (`utils/audiocore-results.sh`): ffmpeg,
  mpv и FluidSynth с его SoundFont General MIDI (zxtune123, эталон форматов чипов, собирается
  вручную в `build/zxtune/`: без него эти части пропускаются);
- свой Docker (docker-in-docker) для сборки образов через `docker buildx`;
- для приложения сайта (Quasar Player, свой репозиторий): JDK 21, fonttools (урезанные шрифты
  приложения), Android SDK в `/opt/android-sdk` (свой том, переживает пересборку),
  NDK той версии, которую называет приложение (из его клона рядом), эмулятор с Android 37.2 (Google APIs,
  x86_64) и тестовое устройство `quasar-test` — `.devcontainer/android.sh`. Эмулятор работает
  с KVM (ACL на `/dev/kvm` для пользователя контейнера), без окна: `emulator -avd quasar-test
  -no-window -no-audio -no-snapshot -no-metrics -gpu swangle_indirect`, дальше `adb` (с обычным
  SwiftShader снимки приложения остаются чёрными). Android CLI (`android`, за ним
  `sdkmanager`) отправляет данные об использовании, если не дать ему `--no-metrics`: его добавляет
  `android` в `/usr/local/bin`. Инструменты — в `PATH` каждой оболочки
  (`/etc/profile.d/android-sdk.sh`, его читает и `/etc/zsh/zshenv`). После работы
  эмулятор остановить (`adb emu kill`): он занимает несколько ядер.

Всё это ставит `.devcontainer/post-create.sh`. Порты 7070 (Gopher) и 8080 (HTTP)
публикуются и на хосте — для клиентов в локальной сети.

## Медиатеки на хосте

Три медиатеки, каждая — монтирование rclone только на чтение:

| Точка монтирования | Что | Сайт отдаёт как | Раздел |
|--------------------|-----|-----------------|--------|
| `/media/podcasts` | подкасты (MP3) | `/media/…` | MP3 |
| `/media/trackers` | трекерные модули (MOD, XM, S3M, IT) | `/modules/…` | TRACKER |
| `/media/ay` | музыка ZX Spectrum (AY: PT3) | `/ay/…` | ZX |

Каждая папка верхнего уровня медиатеки — папка на сайте (в медиатеках модулей и AY — автор);
файлы лежат прямо в ней, вложенные папки пропускаются. Медиатека, которой нет,
пропускается.

Монтирования запускаются **пользовательскими** юнитами systemd: без root, а с lingering —
при загрузке, даже если никто не вошёл. Ниже `<remote>` — ваш remote rclone (с `crypt` —
шифрованный), `<path/...>` — пути в нём; конфигурация rclone — у вашего пользователя,
`~/.config/rclone/rclone.conf`.

### Один раз: FUSE и точки монтирования

`--allow-other` (нужен: контейнер работает от другого пользователя) обычному пользователю
разрешается только через `/etc/fuse.conf`; точки монтирования должны принадлежать вам:

```sh
grep -q '^user_allow_other' /etc/fuse.conf || echo user_allow_other | sudo tee -a /etc/fuse.conf
sudo mkdir -p /media/podcasts /media/trackers /media/ay
sudo chown "$USER": /media/podcasts /media/trackers /media/ay
command -v rclone fusermount3 fusermount
```

Последняя команда покажет, где `rclone` и `fusermount`; в юнитах ниже —
`/usr/bin/rclone` и `/usr/bin/fusermount3`.

### Юниты

По одному на медиатеку, в `~/.config/systemd/user/` (отличаются три места: имя, путь в
remote и точка монтирования):

```sh
mkdir -p ~/.config/systemd/user

cat > ~/.config/systemd/user/rclone-podcasts.service <<'EOF'
[Unit]
Description=rclone mount: podcasts -> /media/podcasts

[Service]
Type=notify
ExecStart=/usr/bin/rclone mount <remote>:<path/to/podcasts> /media/podcasts --read-only --allow-other --vfs-cache-mode off --dir-cache-time 5m
ExecStop=/usr/bin/fusermount3 -uz /media/podcasts
Restart=always
RestartSec=15

[Install]
WantedBy=default.target
EOF

cat > ~/.config/systemd/user/rclone-trackers.service <<'EOF'
[Unit]
Description=rclone mount: tracker modules -> /media/trackers

[Service]
Type=notify
ExecStart=/usr/bin/rclone mount <remote>:<path/to/trackers> /media/trackers --read-only --allow-other --vfs-cache-mode off --dir-cache-time 5m
ExecStop=/usr/bin/fusermount3 -uz /media/trackers
Restart=always
RestartSec=15

[Install]
WantedBy=default.target
EOF

cat > ~/.config/systemd/user/rclone-ay.service <<'EOF'
[Unit]
Description=rclone mount: ZX Spectrum music -> /media/ay

[Service]
Type=notify
ExecStart=/usr/bin/rclone mount <remote>:<path/to/ay> /media/ay --read-only --allow-other --vfs-cache-mode off --dir-cache-time 5m
ExecStop=/usr/bin/fusermount3 -uz /media/ay
Restart=always
RestartSec=15

[Install]
WantedBy=default.target
EOF
```

Затем запустить и разрешить старт при загрузке без входа:

```sh
systemctl --user daemon-reload
systemctl --user enable --now rclone-podcasts rclone-trackers rclone-ay
sudo loginctl enable-linger "$USER"
```

Переход с монтирований вручную (`rclone mount ... --daemon`) или системными юнитами:
сначала отмонтировать их (`fusermount3 -uz <точка>`; `sudo systemctl disable --now
<юнит>`), иначе новые не займут каталоги.

Проверка:

```sh
systemctl --user status rclone-podcasts rclone-trackers rclone-ay --no-pager
mount | grep rclone
```

Заметки:

- `--vfs-cache-mode off`: на диск ничего не кэшируется (с `--read-only` писать и так
  нечего), как в кластере; списки каталогов держатся в памяти `--dir-cache-time`, так что
  новый файл появится в течение пяти минут.
- Пользовательские юниты не умеют ждать сеть (`network-online.target` есть только у
  системного systemd): если при загрузке сети ещё нет, rclone упадёт и через 15 с
  перезапустится сам.
- `Restart=always`, а не `on-failure`: монтирование rclone, которое отмонтировали снаружи,
  завершается с кодом 0, и systemd не считает это сбоем; `systemctl --user stop` всё равно
  останавливает его насовсем.
- Без lingering (`loginctl show-user "$USER" -p Linger`) юниты пользователя
  останавливаются вместе с последней сессией: при выходе из системы монтирования пропадают.

### Или прямо из S3

Как и в кластере, программы читают медиатеку из S3 сами, без монтирования: дайте её место, как у
rclone, и конфигурацию с её remote'ом:

```sh
cargo run --release -p siteapp -- --scan --rclone-conf deploy/local/rclone.conf \
  --media "<remote>:<bucket>/<path>" --library "albums=<remote>:<bucket>/<path>" …
```

(podscan и `sitegen --scan` принимают то же.) Файлы такой медиатеки отдаёт siteapp, поэтому нужен
`PAGES=app`; gopherd тоже берёт их у siteapp: там `--files-socket build/run/files.sock`, здесь
`--files build/run/files.sock`. `utils/store-check.sh` сверяет это чтение с самим rclone, на серверах
S3 этой же машины.

### Другие медиатеки

Медиатеки альбомов (`--library`, в «Запуск сайта») монтируются так же: ещё один юнит на
каждую, со своим `<remote>:<path>` (любой remote: с `crypt` или обычный S3) и своей точкой
монтирования под `/media`, например `/media/<id>` (`mkdir` и `chown`, как выше). Контейнер
видит её через тот же `/media`, без пересборки; сайт получает её через
`--library <id>=/media/<id>`. Какие медиатеки и remote есть на сервере, в репозитории не
пишем: этот список — в `deploy/local/`.

## Монтирования в контейнере

`.devcontainer/devcontainer.json` пробрасывает весь `/media` хоста только на чтение с
`bind-propagation=rslave`: видны все медиатеки в нём, а монтирование, сделанное на хосте
после старта контейнера, тоже появится в нём. `/media` должен существовать к старту
контейнера (его создаёт шаг выше). После правки `devcontainer.json` контейнер пересобирают (Dev Containers: Rebuild
Container); рабочая копия не теряется.

## Подпись коммитов

Коммиты и теги подписываются собственным SSH-ключом контейнера, поэтому от вашего компьютера для
этого ничего не нужно. `.devcontainer/signing.sh` (его запускает `post-create.sh`) один раз
создаёт ключ, `~/.config/gh/git-signing` — в томе, где хранится вход `gh`, поэтому он переживает
пересборку, — и настраивает git в этом репозитории, в движке и приложении, если они клонированы;
после более позднего клонирования запустите его ещё раз.

Новый ключ показывается один раз: добавьте его на GitHub, **Settings › SSH and GPG keys › New SSH
key**, тип **Signing Key** (не Authentication: он ничего не открывает). До этого коммиты с ним —
Unverified.

Ключ без пароля: кто попадёт в контейнер, сможет им подписывать, так же как и отправлять с
токеном `gh`, который лежит там же. Потерян или под сомнением: удалите его на GitHub и в томе и
запустите скрипт снова.

Проверка: `git log -1 --show-signature`. Коммиты до 24.12.2026 подписаны ключом GPG
`.devcontainer/signing-key.asc` (его импортирует `post-create.sh`).

## Новые пакеты

Заражённую версию пакета обычно находят и убирают за несколько дней, поэтому здесь версия берётся,
когда ей неделя: `post-create.sh` записывает `global-min-publish-age` в домашнюю папку cargo, для всех
репозиториев контейнера (cargo 1.100 или новее). `cargo add` и `cargo update` говорят, какие более новые
версии они пропустили; то, что уже есть в `Cargo.lock`, берётся как есть. Исправление, которое не
может ждать неделю, — по одному крейту:

```sh
CARGO_REGISTRY_GLOBAL_MIN_PUBLISH_AGE=0 cargo update <crate> --precise <version>
```

Проекту npm нужны `package-lock.json` и `.npmrc` с `ignore-scripts=true` и
`min-release-age=7` рядом с его `package.json`: без них CI (`.github/workflows/packages.yml`)
его не пропустит. Там каждый пакет идёт ещё и через Socket Firewall Free; это закрытая программа, поэтому в
контейнере, рядом с ключами, её нет.

## Второй dev-сервер

Окружение не привязано к одному хосту: второй сервер (запасной или переезд) — та же
настройка ещё раз.

1. На новом хосте: Docker (контейнер привилегированный: в нём свой Docker), шаги из
   «Медиатеки на хосте» и «Подпись коммитов». `rclone.conf` и юниты копируйте со старого
   хоста через `scp`, никогда через git: в конфигурации ключи `crypt`.
2. Клонируйте репозиторий, а рядом (в ту же родительскую папку) — репозиторий движка,
   `git clone https://github.com/extoor/audiocore.git`: контейнер монтирует его как
   `/workspaces/audiocore` и без него не запустится; так же для приложения сайта (приватный
   репозиторий: достаточно папки `quasar-player` там, клонируют его уже в контейнере через свой
   вход `gh`), он монтируется как `/workspaces/quasar-player`; затем откройте его в контейнере (VS Code через Remote-SSH, затем
   «Dev Containers: Reopen in Container»).
3. Вручную скопируйте то, чего нет в git: `deploy/local/` и, если нужно, именованные тома
   контейнера: `podcast-site-claude` (настройки и память Claude Code) —
   `docker run --rm -v podcast-site-claude:/v -v "$PWD":/out alpine tar czf /out/claude.tgz -C /v .`
   на старом хосте, `docker volume create podcast-site-claude` и то же с
   `tar xzf /out/claude.tgz -C /v` на новом; `podcast-site-gh` проще завести заново
   (`gh auth login`), `podcast-site-cargo` — только кэш.
4. `build/` собирается сам: сайт (выше), эталон для milkviz (`utils/milkviz-ref.sh build`),
   тестовые текстуры и пресеты (`utils/README.ru.md`).

Две рабочие копии сходятся только через GitHub: push перед переходом на другой хост, fetch
там. Порты 7070 и 8080 опубликованы на хосте: на хосте с публичным адресом закройте их
снаружи (Docker обходит ufw: правило в цепочке `DOCKER-USER`) или уберите `appPort` из
`devcontainer.json` и пользуйтесь пробросом портов VS Code.

## Запуск сайта

```sh
cargo build --release -p audiocore --target wasm32-unknown-unknown
cargo run --release -p sitegen -- --scan --base-url http://<host>:8080 \
  --gopher-host <host> --engine target/wasm32-unknown-unknown/release/audiocore.wasm
cargo run --release -p gopherd -- --listen 0.0.0.0:7070
docker run --rm --network host -u 65532:65532 --read-only --tmpfs /tmp \
  -e SITE_ADDRESS=:8080 -e HEALTH_ADDRESS=127.0.0.1:8081 -e BUILD_DIR="$PWD/build" \
  -v "$PWD/build:$PWD/build:ro" -v /media:/media:ro -v "$PWD/nginx:/etc/nginx/site:ro" \
  nginx:alpine sh /etc/nginx/site/entrypoint.sh
```

nginx (как в образе `web-nginx`, `nginx/`) запускается в Docker с сетью хоста (свой Docker
dev-контейнера), папка сборки, медиатеки и `nginx/` подключены только на чтение, как в
образе: UID 65532, корень только на чтение. Настройки — в окружении (`nginx/entrypoint.sh`
проверяет каждую): `SITE_ADDRESS`, `HEALTH_ADDRESS`, `BUILD_DIR`,
`MEDIA_DIR`, `MODULES_DIR`, `AY_DIR`, `SOUNDFONTS_DIR`, `MILKDROP_DIR`, `LIBRARIES_DIR`, `PAGES`,
`APP_UPSTREAM`, `MEDIA_SOURCES`, `TRUSTED_PROXIES`, `RATE_LIMIT`, `RATE_LIMIT_SIGN_IN`,
`LOG_PROBES`. Изменённые файлы `nginx/` — перезапуском контейнера.

`sitegen --scan` сканирует все три медиатеки (`--media`, `--modules`, `--ay` меняют пути) и
собирает сайт в `build/`; `--engine` кладёт на него движок плеера на WebAssembly (без него
MP3 играет через `<audio>`, а модули не играют вовсе). Движок пересобирается при каждой
правке `audiocore` или worklet. У gopherd и nginx те же пути по умолчанию
(`/media/podcasts`, `/media/trackers`, `/media/ay`). `--library <id>=<папка>` (можно несколько
раз или строки `<id>=<папка>` в `$LIBRARIES`) добавляет медиатеку альбомов (MP3, FLAC, DSF, DFF и всё,
что ещё играет движок: WAV, Ogg Vorbis и Opus, AAC и M4A, VGM, MIDI, модули, музыка ZX):
папка с файлами — альбом, папки `CD1`/`Disc 2` — его диски, папка с папками — исполнитель; её
файлы — по `/lib/<id>/…` и только в разделах, где она указана (админка).
`--audius <имя приложения>` у siteapp (или `$AUDIUS_APP_NAME`) добавляет Audius медиатекой
`audius`: его чарты, жанры, плейлисты и исполнители — папками при каждом скане, поиск — на
странице его раздела, треки проверяет приложение (`/lib/audius/<id>.mp3`), а браузер
скачивает из хранилища Audius — запускайте nginx с
`MEDIA_SOURCES='https://*.r2.cloudflarestorage.com'`, иначе CSP страниц остановит плеер.
`--live <radiod>` (или `$LIVE_URL`; `http://<хост>:<порт>` у `radiod serve`) добавляет радио
медиатекой `live`: при каждом скане станции DAB+ мультиплекса — одной папкой (radiod не ответил
или станций ещё нет — ни одной, и следующий скан через 2 минуты), станция — эпизод
`lib/live/<SId>.loas`, который приложение передаёт от radiod потоком, как только байты приходят,
тем, кто видит его раздел (`live/`, «QUASAR / LIVE», заводится закрытым после первого скана).
Без брелока `radiod serve` берёт запись через заглушку `utils/rtl-replay.py` (`utils/README.ru.md`);
`node utils/player-test.mjs <папка> --live http://<хост>:8090` показывает станции на тестовой
странице плеера.
Скан читает только новые и изменённые файлы (размер и время изменения), остальное — из
`build/scan-cache.json`; чтобы прочитать всё заново, удалите его. Медиатека пуста, хотя в
кэше есть её файлы, большая часть её файлов не читается или её папка недоступна (не
отсутствует, а сломанное монтирование) — скан останавливается, прошлая сборка и кэш
остаются; `--allow-empty` (podscan, sitegen, siteapp; «Пересканировать» в админке) принимает
такую медиатеку как есть.

Со входом siteapp даёт каждой папке и файлу постоянный номер в своей базе (таблицы `folders`, `tracks`;
`siteapp/src/db/catalog.rs`): после каждого скана файл узнаётся по пути и содержимому, иначе — только по содержимому
(перенесён, переименован), иначе — только по пути (заменён). Содержимое узнаётся по отпечатку — хешу размера и 64 КБ
из середины: один-два запроса на файл, один раз (первый скан 0.11 снимает все). Пропавший файл оставляет свою строку и,
вернувшись, становится собой. Номера есть и в `catalog.json`: без базы сайт знает те, что были, новые файлы получают
свои, когда она вернётся.

Страницу «Избранное» (`web/favourites`, TypeScript и Svelte) собирает Node.js: `npm ci && npm run build` в её папке, дальше siteapp
с `--favourites web/favourites/dist/favourites.js` (или `$FAVOURITES_JS`) и входом; без него избранного на сайте нет. В образе её
собирает стадия `docker/Dockerfile`; самого Node.js в образе нет.

`--milkdrop <milkviz.wasm>` (с `--engine`; или `$MILKDROP_WASM`) добавляет на сайт плагин
MilkDrop в плеере: его скрипт, движок, стартовый список и наши пресеты; наборы пресетов и
текстуры — из `MILKDROP_DIR` у nginx (папки `original/`, `cream/`, `textures/` —
распакованные архивы релиза, как это делает Job чарта).

Сайт как приложение вместо статических страниц: `cargo run --release -p siteapp -- --scan
--base-url http://<host>:8080 --gopher-host <host> --engine <wasm>` принимает параметры sitegen
и ещё `--listen` (по умолчанию `127.0.0.1:8082`), `--health` (`127.0.0.1:8083`, `GET /health`)
и `--rescan <часы>` (6; 0 — только при запуске); `kill -HUP` пересобирает сразу. Страницы он
пишет в папку сборки, как sitegen; nginx передаёт ему страницы, вход и страницы админки
с `-e PAGES=app` (`APP_UPSTREAM`, по умолчанию `127.0.0.1:8082`). То, что приложение
пропускает, идёт через `X-Accel-Redirect` на внутренний путь (`/_site/…`, `/_lib/…`,
`/_media/…`, `/_modules/…`, `/_ay/…`, `/_error/<код>`), а nginx сводит его к своим файлам и
страницам ошибок; с ним файлы встроенных медиатек (`/media/…`, `/modules/…`, `/ay/…`) тоже
спрашиваются у него (закрытого раздела — только тем, кто его видит). Подписанные ссылки
(`/sig/<сессия>.<до>.<подпись>/lib/…`, для quasar-sink: он качает файл закрытого раздела без
cookie посетителя) тоже идут к приложению; плеер берёт их из `POST /auth/link` (siteapp
`links`).

`caddy/Caddyfile` — тот же сайт на Caddy, каким он был 07.12.2026: с nginx больше не
сверяется и в образ не собирается. Чтобы вернуться к нему, сначала привести его в
соответствие с `nginx/`.

Вход в разработке: передайте `--public-url http://localhost:8080` (Google принимает обычный HTTP
только для `localhost`: открывайте сайт через проброс порта, а не по имени хоста) и
`GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`, `SITE_ADMINS` в переменных окружения, а
`http://localhost:8080/auth/google/callback` добавьте в redirect URI OAuth-клиента; ещё ему
нужен PostgreSQL: `utils/postgres.sh` запускает его в Docker, дальше
`docker exec quasar-postgres createdb -U postgres site`, `DATABASE_URL=postgresql://postgres@localhost:54329/site`
и `DATABASE_CA=build/postgres/ca.crt`. Данные — в памяти: новый запуск — пустая база, которая заполняется из
`build/siteapp.db`, если этот файл SQLite остался (`--db` — другой).
`/admin` — страница админки; лимиты на файлы добавленных медиатек задаются там
(`--limit-files`, `--limit-gb` — по умолчанию).

### Предпросмотр в размере телефона

```sh
caddy run --config dev/preview/Caddyfile --adapter caddyfile
```

На порту 8090 (VS Code его пробрасывает): `http://localhost:8090/phone.html` — сайт в
рамке размером с телефон (360×640, 390×844, 412×915, с поворотом), кнопки разделов и поле
для пути; открывается в браузере на своём компьютере или в VS Code (Cmd/Ctrl+Shift+P →
«Simple Browser: Show» или глобус у порта на вкладке Ports). Остальное на порту 8090 —
dev-сайт с 8080 без запрета фреймов (`X-Frame-Options`, CSP `frame-ancestors`): у самого
сайта и на проде он остаётся. Вёрстка — телефонная (рамка такая же узкая), сенсорного ввода
и полного экрана нет.

## Аудиодвижок

Движок плеера (audiocore) и quasar-sink живут в своём репозитории,
[extoor/audiocore](https://github.com/extoor/audiocore): его тесты на настоящих файлах и
наши копии звуковых библиотек описаны там (`docs/dev.ru.md`). Сайт берёт его git-зависимостью,
закреплённой на коммите (`podscan/Cargo.toml`); корневой `Cargo.toml` держит тот же
`[patch.crates-io]`, что у движка (patch действует только из корня; CI их сравнивает).
