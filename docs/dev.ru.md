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
- Chromium, Node.js, GPG (коммиты подписываются через проброшенный агент), GitHub CLI;
- для визуализатора MilkDrop: glslang (проверяет шейдеры, переведённые в GLSL), ImageMagick
  и unzip (архив картинок, `utils/milkviz-textures.sh`), cmake, заголовки EGL и GL, glm и
  ffmpeg (сверка с эталоном, `utils/milkviz-ref.sh`);
- свой Docker (docker-in-docker) для сборки образов через `docker buildx`.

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

## Монтирования в контейнере

`.devcontainer/devcontainer.json` пробрасывает весь `/media` хоста только на чтение с
`bind-propagation=rslave`: видны все медиатеки в нём, а монтирование, сделанное на хосте
после старта контейнера, тоже появится в нём. `/media` должен существовать к старту
контейнера (его создаёт шаг выше). После правки `devcontainer.json` контейнер пересобирают (Dev Containers: Rebuild
Container); рабочая копия не теряется.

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
`MEDIA_DIR`, `MODULES_DIR`, `AY_DIR`, `SOUNDFONTS_DIR`, `LIBRARIES_DIR`, `PAGES`,
`APP_UPSTREAM`, `MEDIA_SOURCES`, `TRUSTED_PROXIES`, `RATE_LIMIT`, `RATE_LIMIT_SIGN_IN`,
`LOG_PROBES`. Изменённые файлы `nginx/` — перезапуском контейнера.

`sitegen --scan` сканирует все три медиатеки (`--media`, `--modules`, `--ay` меняют пути) и
собирает сайт в `build/`; `--engine` кладёт на него движок плеера на WebAssembly (без него
MP3 играет через `<audio>`, а модули не играют вовсе). Движок пересобирается при каждой
правке `audiocore` или worklet. У gopherd и nginx те же пути по умолчанию
(`/media/podcasts`, `/media/trackers`, `/media/ay`). `--library <id>=<папка>` (можно несколько
раз или строки `<id>=<папка>` в `$LIBRARIES`) добавляет медиатеку альбомов (FLAC, DSF, MP3):
папка с файлами — альбом, папки `CD1`/`Disc 2` — его диски, папка с папками — исполнитель; её
файлы — по `/lib/<id>/…` и только в разделах, где она указана (админка).
`--audius <имя приложения>` у siteapp (или `$AUDIUS_APP_NAME`) добавляет Audius медиатекой
`audius`: его чарты, жанры, плейлисты и исполнители — папками при каждом скане, поиск — на
странице его раздела, треки проверяет приложение (`/lib/audius/<id>.mp3`), а браузер
скачивает из хранилища Audius — запускайте nginx с
`MEDIA_SOURCES='https://*.r2.cloudflarestorage.com'`, иначе CSP страниц остановит плеер.
Скан читает только новые и изменённые файлы (размер и время изменения), остальное — из
`build/scan-cache.json`; чтобы прочитать всё заново, удалите его.

Сайт как приложение вместо статических страниц: `cargo run --release -p siteapp -- --scan
--base-url http://<host>:8080 --gopher-host <host> --engine <wasm>` принимает параметры sitegen
и ещё `--listen` (по умолчанию `127.0.0.1:8082`), `--health` (`127.0.0.1:8083`, `GET /health`)
и `--rescan <часы>` (6; 0 — только при запуске); `kill -HUP` пересобирает сразу. Страницы он
пишет в папку сборки, как sitegen; nginx передаёт ему страницы, вход и страницы админки
с `-e PAGES=app` (`APP_UPSTREAM`, по умолчанию `127.0.0.1:8082`). То, что приложение
пропускает, идёт через `X-Accel-Redirect` на внутренний путь (`/_site/…`, `/_lib/…`,
`/_error/<код>`), а nginx сводит его к своим файлам и страницам ошибок.

`caddy/Caddyfile` — тот же сайт на Caddy, каким он был 07.12.2026: с nginx больше не
сверяется и в образ не собирается. Чтобы вернуться к нему, сначала привести его в
соответствие с `nginx/`.

Вход в разработке: передайте `--public-url http://localhost:8080` (Google принимает обычный HTTP
только для `localhost`: открывайте сайт через проброс порта, а не по имени хоста) и
`GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`, `SITE_ADMINS` в переменных окружения, а
`http://localhost:8080/auth/google/callback` добавьте в redirect URI OAuth-клиента; база —
`build/siteapp.db` (`--db` меняет путь; копии рядом — перед изменением схемы и раз в сутки).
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

## Тесты на настоящих файлах

Аудио в репозитории нет; тесты движка берут ваши файлы:

```sh
AUDIOCORE_MP3=<a.mp3>:<b.mp3> cargo test --release -p audiocore --test mp3_stream
AUDIOCORE_MODS=<a.mod>:<b.xm> cargo test --release -p audiocore --test tracker -- --nocapture
AUDIOCORE_AY=<a.pt3>:<b.pt3> cargo test --release -p audiocore --test ay -- --nocapture
```

Что проверяет каждый — в [README движка](../audiocore/README.ru.md).

## Свои копии звуковых библиотек

Библиотеки движка берутся из копий в нашем аккаунте GitHub, а не с crates.io (корневой
`Cargo.toml`, `[patch.crates-io]`, каждая закреплена на коммите; `deny.toml` разрешает
git-источники только этого аккаунта):

| Библиотека | Исходная | Наша копия | Ветка |
|------------|----------|------------|-------|
| nanomp3 | github.com/robbie01/nanomp3 (форк на GitHub) | github.com/extoor/nanomp3 | `master` |
| xmrs | codeberg.org/sbechet/xmrs | github.com/extoor/xmrs | `main` |
| xmrsplayer | codeberg.org/sbechet/xmrsplayer | github.com/extoor/xmrsplayer | `podcast-site` |
| claxon (FLAC) | github.com/ruuda/claxon (форк на GitHub) | github.com/extoor/claxon | `master` (метка `v0.4.3`) |
| ymfm (OPL) | github.com/aaronsgiles/ymfm (форк на GitHub) | github.com/extoor/ymfm | перенесён с `81aec25` |
| rustysynth (MIDI) | github.com/sinshu/rustysynth (форк на GitHub) | github.com/extoor/rustysynth | `main` (`8aa60af`, 1.3.8) |
| lewton (Ogg Vorbis) | github.com/RustAudio/lewton (форк на GitHub) | github.com/extoor/lewton | тег `0.10.2` (`9e377e1`) |

ymfm написан на C++: это не зависимость, а перенос на Rust в `audiocore/src/fm/`
(уведомление — в `mod.rs`); копия хранит исходник, по которому сделан перенос. Новая версия
ymfm переносится вручную — разница между двумя коммитами, потом побитовый тест
(`AUDIOCORE_VGM_REF`, README audiocore).

xmrs и xmrsplayer живут на Codeberg, оттуда GitHub форкнуть не умеет: их копии — обычные
репозитории с историей исходных. `podcast-site` в xmrsplayer — его `main` и ещё один
коммит: xmrs по версии, а не по соседнему пути `../xmrs`, которого у git-зависимости нет
(в релизах на crates.io то же самое делается при публикации).

Синхронизировать библиотеку, когда нужно (здесь xmrsplayer; у остальных без rebase — их
ветка та же, что у исходной):

```sh
git clone https://github.com/extoor/xmrsplayer && cd xmrsplayer
git remote add upstream https://codeberg.org/sbechet/xmrsplayer
git fetch upstream
git push origin upstream/main:main
git switch podcast-site && git rebase upstream/main && git push --force-with-lease
git rev-parse HEAD
```

Для nanomp3, claxon, rustysynth и lewton то же делает `gh repo sync extoor/<имя>`. Новая библиотека движка так же
сначала копируется в аккаунт и подключается из копии, никогда прямо с crates.io. Затем новый коммит — в `rev` в
корневом `Cargo.toml`, `cargo update -p xmrsplayer` (`-p nanomp3`, `-p xmrs`) и проверка,
как при любом обновлении: тесты, `cargo deny check`, `cargo audit`, движок на сайте.
