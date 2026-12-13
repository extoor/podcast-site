[English](dev.md) | **Українська** | [Русский](dev.ru.md)

# Оточення для розробки

Розробка йде в dev-контейнері (`.devcontainer/`) на Linux-хості, до якого VS Code
під'єднується через Remote-SSH. Хост монтує медіатеки через rclone; контейнер бачить їх
лише для читання й запускає генератор та обидва сервери. У продакшені все працює в
Kubernetes ([deploy.uk.md](deploy.uk.md)); хост — лише для розробки.

## Що є в контейнері

- образ Rust (`mcr.microsoft.com/devcontainers/rust`) із цілями musl і
  `wasm32-unknown-unknown`, `cargo-audit` і `cargo-deny`;
- Caddy з офіційного репозиторію — для попереднього перегляду в розмірі телефона (нижче; сам
  сайт працює на nginx; плагіни журналу й обмеження запитів додано `caddy add-package` для
  старого `caddy/Caddyfile`);
- Chromium, Node.js, GPG (коміти підписуються через проброшений агент), GitHub CLI;
- для візуалізатора MilkDrop: glslang (перевіряє шейдери, перекладені в GLSL), ImageMagick
  і unzip (архів картинок, `utils/milkviz-textures.sh`), cmake, заголовки EGL і GL, glm і
  ffmpeg (звірка з еталоном, `utils/milkviz-ref.sh`);
- для звірки звукового рушія з еталонними плеєрами (`utils/audiocore-results.sh`): ffmpeg,
  mpv і FluidSynth з його SoundFont General MIDI (zxtune123, еталон форматів чипів, збирається
  вручну в `build/zxtune/`: без нього ці частини пропускаються);
- власний Docker (docker-in-docker) для збирання образів через `docker buildx`.

Усе це ставить `.devcontainer/post-create.sh`. Порти 7070 (Gopher) і 8080 (HTTP)
публікуються й на хості — для клієнтів у локальній мережі.

## Медіатеки на хості

Три медіатеки, кожна — монтування rclone лише для читання:

| Точка монтування | Що | Сайт віддає як | Розділ |
|--------------------|-----|-----------------|--------|
| `/media/podcasts` | подкасти (MP3) | `/media/…` | MP3 |
| `/media/trackers` | трекерні модулі (MOD, XM, S3M, IT) | `/modules/…` | TRACKER |
| `/media/ay` | музика ZX Spectrum (AY: PT3) | `/ay/…` | ZX |

Кожна тека верхнього рівня медіатеки — тека на сайті (у медіатеках модулів і AY — автор);
файли лежать просто в ній, вкладені теки пропускаються. Медіатека, якої немає,
пропускається.

Монтування запускаються **користувацькими** юнітами systemd: без root, а з lingering —
під час завантаження, навіть якщо ніхто не ввійшов. Нижче `<remote>` — ваш remote rclone (із `crypt` —
шифрований), `<path/...>` — шляхи в ньому; конфігурація rclone — у вашого користувача,
`~/.config/rclone/rclone.conf`.

### Один раз: FUSE і точки монтування

`--allow-other` (потрібен: контейнер працює від іншого користувача) звичайному користувачеві
дозволяється лише через `/etc/fuse.conf`; точки монтування мають належати вам:

```sh
grep -q '^user_allow_other' /etc/fuse.conf || echo user_allow_other | sudo tee -a /etc/fuse.conf
sudo mkdir -p /media/podcasts /media/trackers /media/ay
sudo chown "$USER": /media/podcasts /media/trackers /media/ay
command -v rclone fusermount3 fusermount
```

Остання команда покаже, де `rclone` і `fusermount`; у юнітах нижче —
`/usr/bin/rclone` і `/usr/bin/fusermount3`.

### Юніти

По одному на медіатеку, у `~/.config/systemd/user/` (відрізняються три місця: ім'я, шлях у
remote і точка монтування):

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

Потім запустити й дозволити старт під час завантаження без входу:

```sh
systemctl --user daemon-reload
systemctl --user enable --now rclone-podcasts rclone-trackers rclone-ay
sudo loginctl enable-linger "$USER"
```

Перехід із монтувань вручну (`rclone mount ... --daemon`) або системними юнітами:
спершу відмонтувати їх (`fusermount3 -uz <точка>`; `sudo systemctl disable --now
<юніт>`), інакше нові не займуть каталоги.

Перевірка:

```sh
systemctl --user status rclone-podcasts rclone-trackers rclone-ay --no-pager
mount | grep rclone
```

Нотатки:

- `--vfs-cache-mode off`: на диск нічого не кешується (з `--read-only` писати й так
  нічого), як у кластері; списки каталогів тримаються в пам'яті `--dir-cache-time`, тож
  новий файл з'явиться протягом п'яти хвилин.
- Користувацькі юніти не вміють чекати мережу (`network-online.target` є лише в
  системного systemd): якщо під час завантаження мережі ще немає, rclone впаде й через 15 с
  перезапуститься сам.
- `Restart=always`, а не `on-failure`: монтування rclone, яке відмонтували ззовні,
  завершується з кодом 0, і systemd не вважає це збоєм; `systemctl --user stop` усе одно
  зупиняє його назовсім.
- Без lingering (`loginctl show-user "$USER" -p Linger`) юніти користувача
  зупиняються разом з останньою сесією: під час виходу із системи монтування зникають.

### Інші медіатеки

Медіатеки альбомів (`--library`, у «Запуск сайту») монтуються так само: ще один юніт на
кожну, зі своїм `<remote>:<path>` (будь-який remote: з `crypt` або звичайний S3) і своєю
точкою монтування під `/media`, наприклад `/media/<id>` (`mkdir` і `chown`, як вище).
Контейнер бачить її через той самий `/media`, без перезбирання; сайт отримує її через
`--library <id>=/media/<id>`. Які медіатеки й remote є на сервері, у репозиторії не пишемо:
цей список — у `deploy/local/`.

## Монтування в контейнері

`.devcontainer/devcontainer.json` пробрасує весь `/media` хоста лише для читання з
`bind-propagation=rslave`: видно всі медіатеки в ньому, а монтування, зроблене на хості
після старту контейнера, теж з'явиться в ньому. `/media` має існувати до старту
контейнера (його створює крок вище). Після зміни `devcontainer.json` контейнер перезбирають (Dev Containers: Rebuild
Container); робоча копія не втрачається.

## Підпис комітів

Коміти підписуються ключем GPG, секретна частина якого лишається на вашому комп’ютері: його
агент прокидається через SSH на хост, а VS Code прокидає його далі в контейнер, де є лише
публічний ключ (`.devcontainer/signing-key.asc`, імпортує `post-create.sh`). Один раз на хост:

- у `/etc/ssh/sshd_config` хоста: `StreamLocalBindUnlink yes`, потім `sudo systemctl reload
  ssh` (інакше лишається сокет від минулої сесії, і новий проброс тихо не працює);
- власний агент хоста не повинен займати цей сокет: `systemctl --user mask gpg-agent.socket
  gpg-agent-extra.socket`;
- у `~/.ssh/config` на вашому комп’ютері, для цього хоста: `RemoteForward` з `S.gpg-agent` і
  `S.gpg-agent.extra` хоста (`gpgconf --list-dirs agent-socket` на хості:
  `/run/user/<uid>/gnupg/…`, uid користувача хоста) на ваш локальний
  `gpgconf --list-dirs agent-extra-socket`.

Перевірка в контейнері: `echo test | gpg --clearsign`. Разовий `ssh` на хост, поки
підключено VS Code: `-o ClearAllForwardings=yes`, інакше він перехопить проброс у сесії VS Code.

## Другий dev-сервер

Середовище не прив’язане до одного хоста: другий сервер (запасний або переїзд) — те саме
налаштування ще раз.

1. На новому хості: Docker (контейнер привілейований: у ньому свій Docker), кроки з
   «Медіатеки на хості» і «Підпис комітів». `rclone.conf` і юніти копіюйте зі старого хоста
   через `scp`, ніколи через git: у конфігурації ключі `crypt`.
2. Клонуйте репозиторій і відкрийте його в контейнері (VS Code через Remote-SSH, потім
   «Dev Containers: Reopen in Container»).
3. Вручну скопіюйте те, чого немає в git: `deploy/local/` і, якщо треба, іменовані томи
   контейнера: `podcast-site-claude` (налаштування й пам’ять Claude Code) —
   `docker run --rm -v podcast-site-claude:/v -v "$PWD":/out alpine tar czf /out/claude.tgz -C /v .`
   на старому хості, `docker volume create podcast-site-claude` і те саме з
   `tar xzf /out/claude.tgz -C /v` на новому; `podcast-site-gh` простіше створити заново
   (`gh auth login`), `podcast-site-cargo` — лише кеш.
4. `build/` збирається сам: сайт (вище), еталон для milkviz (`utils/milkviz-ref.sh build`),
   тестові текстури й пресети (`utils/README.uk.md`).

Дві робочі копії сходяться лише через GitHub: push перед переходом на інший хост, fetch там.
Порти 7070 і 8080 опубліковані на хості: на хості з публічною адресою закрийте їх ззовні
(Docker обходить ufw: правило в ланцюжку `DOCKER-USER`) або приберіть `appPort` з
`devcontainer.json` і користуйтеся прокиданням портів VS Code.

## Запуск сайту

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

nginx (як в образі `web-nginx`, `nginx/`) запускається в Docker з мережею хоста (власний
Docker dev-контейнера), тека збирання, медіатеки й `nginx/` підключені лише для читання, як
в образі: UID 65532, корінь лише для читання. Налаштування — в оточенні
(`nginx/entrypoint.sh` перевіряє кожне): `SITE_ADDRESS`, `HEALTH_ADDRESS`, `BUILD_DIR`,
`MEDIA_DIR`, `MODULES_DIR`, `AY_DIR`, `SOUNDFONTS_DIR`, `MILKDROP_DIR`, `LIBRARIES_DIR`, `PAGES`,
`APP_UPSTREAM`, `MEDIA_SOURCES`, `TRUSTED_PROXIES`, `RATE_LIMIT`, `RATE_LIMIT_SIGN_IN`,
`LOG_PROBES`. Змінені файли `nginx/` — перезапуском
контейнера.

`sitegen --scan` сканує всі три медіатеки (`--media`, `--modules`, `--ay` змінюють шляхи) і
збирає сайт у `build/`; `--engine` кладе на нього рушій плеєра на WebAssembly (без нього
MP3 грає через `<audio>`, а модулі не грають зовсім). Рушій перезбирається після кожної
зміни `audiocore` або worklet. У gopherd і nginx ті самі типові шляхи
(`/media/podcasts`, `/media/trackers`, `/media/ay`). `--library <id>=<тека>` (можна кілька
разів або рядки `<id>=<тека>` у `$LIBRARIES`) додає медіатеку альбомів (MP3, FLAC, DSF, DFF і все,
що ще грає рушій: WAV, Ogg Vorbis і Opus, AAC і M4A, VGM, MIDI, модулі, музика ZX): тека
з файлами — альбом, теки `CD1`/`Disc 2` — його диски, тека з теками — виконавець; її файли —
за `/lib/<id>/…` і лише в розділах, де її вказано (адмінка).
`--audius <ім'я застосунку>` у siteapp (або `$AUDIUS_APP_NAME`) додає Audius медіатекою
`audius`: його чарти, жанри, плейлисти й виконавці — теками при кожному скануванні, пошук —
на сторінці його розділу, треки перевіряє застосунок (`/lib/audius/<id>.mp3`), а браузер
завантажує зі сховища Audius — запускайте nginx з
`MEDIA_SOURCES='https://*.r2.cloudflarestorage.com'`, інакше CSP сторінок зупинить плеєр.
Скан читає лише нові та змінені файли (розмір і час зміни), решта — з `build/scan-cache.json`;
щоб прочитати все заново, видаліть його. Медіатека порожня, хоча в кеші є її файли, більшість її
файлів не читається або її тека недоступна (не відсутня, а зламане монтування) — скан
зупиняється, попередня збірка й кеш лишаються; `--allow-empty` (podscan, sitegen, siteapp;
«Пересканувати» в адмінці) приймає таку медіатеку як є.

`--milkdrop <milkviz.wasm>` (з `--engine`; або `$MILKDROP_WASM`) додає на сайт плагін
MilkDrop у плеєрі: його скрипт, рушій, стартовий список і наші пресети; набори пресетів і
текстури — з `MILKDROP_DIR` у nginx (теки `original/`, `cream/`, `textures/` — розпаковані
архіви релізу, як це робить Job чарта).

Сайт як застосунок замість статичних сторінок: `cargo run --release -p siteapp -- --scan
--base-url http://<host>:8080 --gopher-host <host> --engine <wasm>` приймає параметри sitegen
і ще `--listen` (типово `127.0.0.1:8082`), `--health` (`127.0.0.1:8083`, `GET /health`) та
`--rescan <години>` (6; 0 — лише під час запуску); `kill -HUP` перезбирає одразу. Сторінки він
пише в теку збірки, як sitegen; nginx передає йому сторінки, вхід і сторінки адмінки з
`-e PAGES=app` (`APP_UPSTREAM`, типово `127.0.0.1:8082`). Те, що застосунок пропускає, йде
через `X-Accel-Redirect` на внутрішній шлях (`/_site/…`, `/_lib/…`, `/_error/<код>`), а
nginx зводить його до своїх файлів і сторінок помилок.

`caddy/Caddyfile` — той самий сайт на Caddy, яким він був 07.12.2026: з nginx більше не
звіряється й в образ не збирається. Щоб повернутися до нього, спершу привести його у
відповідність до `nginx/`.

Вхід у розробці: передайте `--public-url http://localhost:8080` (Google приймає звичайний HTTP
лише для `localhost`: відкривайте сайт через переадресацію порту, а не за іменем хоста) і
`GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`, `SITE_ADMINS` у змінних оточення, а
`http://localhost:8080/auth/google/callback` додайте до redirect URI OAuth-клієнта; база —
`build/siteapp.db` (`--db` змінює шлях; копії поруч — перед зміною схеми й щодоби).
`/admin` — сторінка адмінки; ліміти на файли доданих медіатек задаються там
(`--limit-files`, `--limit-gb` — типові).

### Попередній перегляд у розмірі телефона

```sh
caddy run --config dev/preview/Caddyfile --adapter caddyfile
```

На порту 8090 (VS Code його пробрасує): `http://localhost:8090/phone.html` — сайт у
рамці розміром із телефон (360×640, 390×844, 412×915, з поворотом), кнопки розділів і поле
для шляху; відкривається в браузері на своєму комп'ютері або у VS Code (Cmd/Ctrl+Shift+P →
«Simple Browser: Show» або глобус біля порту на вкладці Ports). Решта на порту 8090 —
dev-сайт із 8080 без заборони фреймів (`X-Frame-Options`, CSP `frame-ancestors`): у самого
сайту й на проді вона залишається. Верстка — телефонна (рамка така ж вузька), сенсорного вводу
й повного екрана немає.

## Тести на справжніх файлах

Аудіо в репозиторії немає; тести рушія беруть ваші файли:

```sh
AUDIOCORE_MP3=<a.mp3>:<b.mp3> cargo test --release -p audiocore --test mp3_stream
AUDIOCORE_MODS=<a.mod>:<b.xm> cargo test --release -p audiocore --test tracker -- --nocapture
AUDIOCORE_AY=<a.pt3>:<b.pt3> cargo test --release -p audiocore --test ay -- --nocapture
```

Що перевіряє кожен — у [README рушія](../audiocore/README.uk.md).

## Власні копії звукових бібліотек

Бібліотеки рушія беруться з копій у нашому акаунті GitHub, а не з crates.io (кореневий
`Cargo.toml`, `[patch.crates-io]`, кожна закріплена на коміті; `deny.toml` дозволяє
git-джерела лише цього акаунта):

| Бібліотека | Вихідна | Наша копія | Гілка |
|------------|----------|------------|-------|
| nanomp3 | github.com/robbie01/nanomp3 (форк на GitHub) | github.com/extoor/nanomp3 | `master` |
| xmrs | codeberg.org/sbechet/xmrs | github.com/extoor/xmrs | `podcast-site` |
| xmrsplayer | codeberg.org/sbechet/xmrsplayer | github.com/extoor/xmrsplayer | `podcast-site` |
| claxon (FLAC) | github.com/ruuda/claxon (форк на GitHub) | github.com/extoor/claxon | `master` (мітка `v0.4.3`) |
| ymfm (OPL) | github.com/aaronsgiles/ymfm (форк на GitHub) | github.com/extoor/ymfm | перенесено з `81aec25` |
| rustysynth (MIDI) | github.com/sinshu/rustysynth (форк на GitHub) | github.com/extoor/rustysynth | `main` (`8aa60af`, 1.3.8) |
| lewton (Ogg Vorbis) | github.com/RustAudio/lewton (форк на GitHub) | github.com/extoor/lewton | тег `0.10.2` (`9e377e1`) |
| opus-pure (Opus) | github.com/stephenberry/opus-pure (форк на GitHub) | github.com/extoor/opus-pure | 0.2.6 (`06c585e`) |

ymfm написано на C++: це не залежність, а перенесення на Rust в `audiocore/src/fm/`
(повідомлення — у `mod.rs`); копія зберігає вихідний код, за яким зроблено перенесення. Нова версія
ymfm переноситься вручну — різниця між двома комітами, потім побітовий тест
(`AUDIOCORE_VGM_REF`, README audiocore).

xmrs і xmrsplayer живуть на Codeberg, звідти GitHub форкнути не вміє: їхні копії — звичайні
репозиторії з історією вихідних. `podcast-site` в обох — `main` вихідної і наші коміти: у
xmrsplayer — xmrs за версією, а не за сусіднім шляхом `../xmrs`, якого в git-залежності немає
(у релізах на crates.io те саме робиться під час публікації), і утримувана нота XM, що
затухала на останній точці обвідної; у xmrs — `B00` з `D63` в одному рядку і рівні IT від
ModPlug Tracker і ChibiTracker (13.12.2026, знайдено повним прогоном, RESULTS audiocore), а також паттерни IT, обрізані
до використаних каналів під час завантаження, а сітка імпорту — лише паттерни зі списку позицій
і канали з даними (IT на 4,5 МБ займав 270 МБ, тепер 76; S3M на 40 КБ — 39,5 МБ, тепер 15,7).
Запропонувати їх вихідним — ще зробити.

Синхронізувати бібліотеку, коли потрібно (тут xmrsplayer, xmrs так само; в інших без rebase — їхня
гілка та сама, що й у вихідної):

```sh
git clone https://github.com/extoor/xmrsplayer && cd xmrsplayer
git remote add upstream https://codeberg.org/sbechet/xmrsplayer
git fetch upstream
git push origin upstream/main:main
git switch podcast-site && git rebase upstream/main && git push --force-with-lease
git rev-parse HEAD
```

Для nanomp3, claxon, rustysynth, lewton і opus-pure те саме робить `gh repo sync extoor/<ім'я>`. Нову бібліотеку рушія так само
спершу копіюють в акаунт і підключають із копії, ніколи просто з crates.io. Потім новий коміт — у `rev` у
кореневому `Cargo.toml`, `cargo update -p xmrsplayer` (`-p nanomp3`, `-p xmrs`) і перевірка,
як за будь-якого оновлення: тести, `cargo deny check`, `cargo audit`, рушій на сайті.
