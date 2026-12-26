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
- Chromium, Node.js, GPG (перевіряє коміти, підписані до 24.12.2026), GitHub CLI;
- gitleaks (історія перед push) і GoReleaser (випуски перевіряються тут до тегу) —
  завантаження випусків із закріпленою версією і sha256;
- для візуалізатора MilkDrop: glslang (перевіряє шейдери, перекладені в GLSL), ImageMagick
  і unzip (архів картинок, `utils/milkviz-textures.sh`), cmake, заголовки EGL і GL, glm і
  ffmpeg (звірка з еталоном, `utils/milkviz-ref.sh`);
- для звірки звукового рушія з еталонними плеєрами (`utils/audiocore-results.sh`): ffmpeg,
  mpv і FluidSynth з його SoundFont General MIDI (zxtune123, еталон форматів чипів, збирається
  вручну в `build/zxtune/`: без нього ці частини пропускаються);
- власний Docker (docker-in-docker) для збирання образів через `docker buildx`;
- для застосунку сайту (Quasar Player, власний репозиторій): JDK 21, fonttools (урізані шрифти
  застосунку), Android SDK в `/opt/android-sdk` (власний том, переживає перезбирання),
  NDK тієї версії, яку називає застосунок (з його клону поруч), емулятор з Android 37.2 (Google APIs,
  x86_64) і тестовий пристрій `quasar-test` — `.devcontainer/android.sh`. Емулятор працює з KVM
  (ACL на `/dev/kvm` для користувача контейнера), без вікна: `emulator -avd quasar-test -no-window
  -no-audio -no-snapshot -no-metrics -gpu swangle_indirect`, далі `adb` (зі звичайним SwiftShader
  знімки застосунку лишаються чорними). Android CLI (`android`, за ним `sdkmanager`)
  надсилає дані про використання, якщо не дати йому `--no-metrics`: його додає `android` у
  `/usr/local/bin`. Інструменти — у `PATH` кожної оболонки (`/etc/profile.d/android-sdk.sh`, його
  читає й `/etc/zsh/zshenv`). Після роботи емулятор зупинити
  (`adb emu kill`): він займає кілька ядер.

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

### Або прямо з S3

Як і в кластері, програми читають медіатеку з S3 самі, без монтування: дайте її місце, як у
rclone, і конфігурацію з її remote'ом:

```sh
cargo run --release -p siteapp -- --scan --rclone-conf deploy/local/rclone.conf \
  --media "<remote>:<bucket>/<path>" --library "albums=<remote>:<bucket>/<path>" …
```

(podscan і `sitegen --scan` приймають те саме.) Файли такої медіатеки віддає siteapp, тож потрібен
`PAGES=app`; gopherd теж бере їх у siteapp: там `--files-socket build/run/files.sock`, тут
`--files build/run/files.sock`. `utils/store-check.sh` звіряє це читання з самим rclone, на серверах
S3 цієї ж машини.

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

Коміти й теги підписуються власним SSH-ключем контейнера, тож від вашого комп’ютера для цього
нічого не потрібно. `.devcontainer/signing.sh` (його запускає `post-create.sh`) один раз створює
ключ, `~/.config/gh/git-signing` — у томі, де зберігається вхід `gh`, тому він переживає
перезбирання, — і налаштовує git у цьому репозиторії, у рушії та застосунку, якщо їх клоновано;
після пізнішого клонування запустіть його ще раз.

Новий ключ показується один раз: додайте його на GitHub, **Settings › SSH and GPG keys › New SSH
key**, тип **Signing Key** (не Authentication: він нічого не відкриває). До того коміти з ним —
Unverified.

Ключ без пароля: хто дістанеться контейнера, зможе ним підписувати, так само як і надсилати з
токеном `gh`, що лежить там же. Загублений чи сумнівний: видаліть його на GitHub і в томі та
запустіть скрипт знову.

Перевірка: `git log -1 --show-signature`. Коміти до 24.12.2026 підписані ключем GPG
`.devcontainer/signing-key.asc` (його імпортує `post-create.sh`).

## Нові пакети

Заражену версію пакета зазвичай виявляють і прибирають за кілька днів, тому тут версія береться,
коли їй тиждень: `post-create.sh` записує `global-min-publish-age` у домашню папку cargo, для всіх
репозиторіїв контейнера (cargo 1.100 або новіший). `cargo add` і `cargo update` кажуть, які новіші версії
вони пропустили; те, що вже є в `Cargo.lock`, береться як є. Виправлення, яке не може чекати
тиждень, — по одному крейту:

```sh
CARGO_REGISTRY_GLOBAL_MIN_PUBLISH_AGE=0 cargo update <crate> --precise <version>
```

Проєкту npm потрібні `package-lock.json` і `.npmrc` з `ignore-scripts=true` та
`min-release-age=7` поруч із його `package.json`: без них CI (`.github/workflows/packages.yml`)
його не пропустить. Там кожен пакет іде ще й через Socket Firewall Free; це закрита програма, тому в
контейнері, поруч із ключами, її немає.

## Другий dev-сервер

Середовище не прив’язане до одного хоста: другий сервер (запасний або переїзд) — те саме
налаштування ще раз.

1. На новому хості: Docker (контейнер привілейований: у ньому свій Docker), кроки з
   «Медіатеки на хості» і «Підпис комітів». `rclone.conf` і юніти копіюйте зі старого хоста
   через `scp`, ніколи через git: у конфігурації ключі `crypt`.
2. Клонуйте репозиторій, а поруч (у ту саму батьківську теку) — репозиторій рушія,
   `git clone https://github.com/extoor/audiocore.git`: контейнер монтує його як
   `/workspaces/audiocore` і без нього не запуститься; так само для застосунку сайту (приватний
   репозиторій: досить теки `quasar-player` там, клонують його вже в контейнері через свій вхід
   `gh`), він монтується як `/workspaces/quasar-player`; потім відкрийте його в контейнері (VS Code через Remote-SSH, потім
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
`--live <radiod>` (або `$LIVE_URL`; `http://<хост>:<порт>` для `radiod serve`) додає радіо
медіатекою `live`: при кожному скануванні станції DAB+ мультиплексу — однією текою (radiod не
відповів або станцій ще немає — жодної, і наступне сканування за 2 хвилини), станція — епізод
`lib/live/<SId>.loas`, який застосунок передає від radiod потоком, щойно байти приходять, тим,
хто бачить його розділ (`live/`, «QUASAR / LIVE», створюється закритим після першого
сканування). Без брелока `radiod serve` бере запис через заглушку `utils/rtl-replay.py` (`utils/README.uk.md`);
`node utils/player-test.mjs <тека> --live http://<хост>:8090` показує станції на тестовій
сторінці плеєра.
Скан читає лише нові та змінені файли (розмір і час зміни), решта — з `build/scan-cache.json`;
щоб прочитати все заново, видаліть його. Медіатека порожня, хоча в кеші є її файли, більшість її
файлів не читається або її тека недоступна (не відсутня, а зламане монтування) — скан
зупиняється, попередня збірка й кеш лишаються; `--allow-empty` (podscan, sitegen, siteapp;
«Пересканувати» в адмінці) приймає таку медіатеку як є.

Зі входом siteapp дає кожній теці й файлу постійний номер у своїй базі (таблиці `folders`, `tracks`;
`siteapp/src/db/catalog.rs`): після кожного скану файл упізнається за шляхом і вмістом, інакше — лише за вмістом
(перенесено, перейменовано), інакше — лише за шляхом (замінено). Вміст упізнається за відбитком — хешем розміру та
64 КБ із середини: один-два запити на файл, один раз (перший скан 0.11 знімає всі). Зниклий файл лишає свій рядок і,
повернувшись, стає собою. Номери є й у `catalog.json`: без бази сайт знає ті, що були, нові файли дістають свої, коли
вона повернеться.

Сторінку обраного (`web/favourites`, TypeScript і Svelte) збирає Node.js: `npm ci && npm run build` у її папці, далі siteapp
з `--favourites web/favourites/dist/favourites.js` (або `$FAVOURITES_JS`) і входом; без нього обраного на сайті немає. В образі її
збирає стадія `docker/Dockerfile`; самого Node.js в образі немає.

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
через `X-Accel-Redirect` на внутрішній шлях (`/_site/…`, `/_lib/…`, `/_media/…`,
`/_modules/…`, `/_ay/…`, `/_error/<код>`), а nginx зводить його до своїх файлів і сторінок
помилок; із ним файли вбудованих медіатек (`/media/…`, `/modules/…`, `/ay/…`) теж
питаються в нього (закритого розділу — лише тим, хто його бачить). Підписані посилання
(`/sig/<сесія>.<до>.<підпис>/lib/…`, для quasar-sink: він качає файл закритого розділу без
cookie відвідувача) теж ідуть до застосунку; плеєр бере їх із `POST /auth/link` (siteapp
`links`).

`caddy/Caddyfile` — той самий сайт на Caddy, яким він був 07.12.2026: з nginx більше не
звіряється й в образ не збирається. Щоб повернутися до нього, спершу привести його у
відповідність до `nginx/`.

Вхід у розробці: передайте `--public-url http://localhost:8080` (Google приймає звичайний HTTP
лише для `localhost`: відкривайте сайт через переадресацію порту, а не за іменем хоста) і
`GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`, `SITE_ADMINS` у змінних оточення, а
`http://localhost:8080/auth/google/callback` додайте до redirect URI OAuth-клієнта; ще йому
потрібен PostgreSQL: `utils/postgres.sh` запускає його в Docker, далі
`docker exec quasar-postgres createdb -U postgres site`, `DATABASE_URL=postgresql://postgres@localhost:54329/site`
і `DATABASE_CA=build/postgres/ca.crt`. Дані — в пам'яті: новий запуск — порожня база, що заповнюється з
`build/siteapp.db`, якщо цей файл SQLite лишився (`--db` — інший).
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

## Аудіорушій

Рушій плеєра (audiocore) і quasar-sink живуть у власному репозиторії,
[extoor/audiocore](https://github.com/extoor/audiocore): його тести на справжніх файлах і
наші копії звукових бібліотек описані там (`docs/dev.uk.md`). Сайт бере його git-залежністю,
закріпленою на коміті (`podscan/Cargo.toml`); кореневий `Cargo.toml` тримає той самий
`[patch.crates-io]`, що й у рушія (patch діє лише з кореня; CI їх порівнює).
