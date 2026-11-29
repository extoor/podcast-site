[English](dev.md) | **Русский**

# Окружение для разработки

Разработка идёт в dev-контейнере (`.devcontainer/`) на Linux-хосте, к которому VS Code
подключается по Remote-SSH. Хост монтирует медиатеки через rclone; контейнер видит их
только на чтение и запускает генератор и оба сервера. В продакшене всё работает в
Kubernetes ([deploy.ru.md](deploy.ru.md)); хост — только для разработки.

## Что есть в контейнере

- образ Rust (`mcr.microsoft.com/devcontainers/rust`) с целями musl и
  `wasm32-unknown-unknown`, `cargo-audit` и `cargo-deny`;
- Caddy из официального репозитория с плагином лога (`caddy add-package`);
- Chromium, Node.js, GPG (коммиты подписываются через проброшенный агент), GitHub CLI;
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

`.devcontainer/devcontainer.json` пробрасывает три каталога только на чтение с
`bind-propagation=rslave`: монтирование, сделанное на хосте после старта контейнера, тоже
появится в нём. Сами каталоги должны существовать к старту контейнера (их создаёт шаг
выше). После правки `devcontainer.json` контейнер пересобирают (Dev Containers: Rebuild
Container); рабочая копия не теряется.

## Запуск сайта

```sh
cargo build --release -p audiocore --target wasm32-unknown-unknown
cargo run --release -p sitegen -- --scan --base-url http://<host>:8080 \
  --gopher-host <host> --engine target/wasm32-unknown-unknown/release/audiocore.wasm
cargo run --release -p gopherd -- --listen 0.0.0.0:7070
caddy run --config caddy/Caddyfile --adapter caddyfile
```

`sitegen --scan` сканирует все три медиатеки (`--media`, `--modules`, `--ay` меняют пути) и
собирает сайт в `build/`; `--engine` кладёт на него движок плеера на WebAssembly (без него
MP3 играет через `<audio>`, а модули не играют вовсе). Движок пересобирается при каждой
правке `audiocore` или worklet. У gopherd и Caddy те же пути по умолчанию
(`/media/podcasts`, `/media/trackers`, `/media/ay`).

## Тесты на настоящих файлах

Аудио в репозитории нет; тесты движка берут ваши файлы:

```sh
AUDIOCORE_MP3=<a.mp3>:<b.mp3> cargo test --release -p audiocore --test mp3_stream
AUDIOCORE_MODS=<a.mod>:<b.xm> cargo test --release -p audiocore --test tracker -- --nocapture
AUDIOCORE_AY=<a.pt3>:<b.pt3> cargo test --release -p audiocore --test ay -- --nocapture
```

Что проверяет каждый — в [README движка](../audiocore/README.ru.md).
