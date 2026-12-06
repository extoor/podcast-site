# Quasar Radio

Имя проекта — **Quasar Radio** (баннер README — «QUASAR / RADIO», `docs/banner*.svg` из
`utils/banner-svg.py`); репозиторий пока называется `podcast-site` (переименование — отдельно:
пути образов GHCR, чарт, Argo CD, Image Updater).

Небольшой каталог подкастов, доступный по двум протоколам: **Gopher** и **HTTPS**.
Каталог состоит из M3U-плейлистов; сами аудиофайлы лежат на сервере.

## Окружение

- Сервер: Radxa на Intel N100 (x86_64), Linux.
- Окружение для разработки целиком (контейнер, медиатеки, user-юниты rclone, запуск) —
  `docs/dev.md` / `docs/dev.ru.md`.
- Разработка идёт в dev-контейнере (`.devcontainer/`, образ `mcr.microsoft.com/devcontainers/rust`),
  подключение из VS Code через Remote-SSH. Установка инструментов — `.devcontainer/post-create.sh`
  (Caddy из официального репозитория, Chromium, musl-цели Rust, cargo-audit/deny, GPG);
  свой Docker внутри — фича docker-in-docker (контейнер привилегированный).
- Аудио: три rclone-монтирования (`<remote>:<путь>`, настоящие имена — только в `deploy/local/`)
  → `/media/podcasts` (подкасты), `/media/trackers` (трекерные модули), `/media/ay` (музыка ZX
  Spectrum); на хосте — user-юниты systemd (см. `docs/dev.md`), все проброшены в контейнер
  **только на чтение**. Писать туда нельзя и не нужно.
- Порты в разработке: 7070 (Gopher), 8080 (HTTP). Порты <1024 в разработке не используем, root не нужен.
- Коммиты подписываются GPG-ключом `E1D456A80E71B7AF640F9B5A9D5A6C199F1B5404`. Секретный ключ —
  только на маке; агент пробрасывается мак → radxa (`RemoteForward` на `S.gpg-agent` и
  `S.gpg-agent.extra`) → контейнер (VS Code). Публичный ключ — `.devcontainer/signing-key.asc`,
  импортируется в `postCreateCommand`. Для разовых `ssh radxa` — `-o ClearAllForwardings=yes`,
  иначе проброс у сессии VS Code перехватывается.

- Репозиторий: https://github.com/extoor/podcast-site (публичный, remote `github`). Ветка `main`
  защищена ruleset'ом: только через pull request, подписанные коммиты, без force push, слияние
  squash/merge и только с зелёными проверками (`fmt, clippy, tests`, `cargo audit, cargo deny`,
  `inlined scripts, Caddyfile`, `no secrets in git`, `helm chart`, `generator`, `gopherd`, `web`,
  `pull request from beta`). В `main` — только PR из `beta` (проверка `pull request from beta`
  в `ci.yml`; Dependabot шлёт PR в `beta`). Порядок работы: рабочая ветка → слияние в `beta`
  (напрямую, это выпуск на beta) → PR `beta` → `main`: `gh pr create --base main --head beta`,
  `gh pr merge --merge --auto` (merge, не squash: иначе история `beta` и `main` разойдётся).
  Перед PR — влить `main` в `beta` (`git fetch github`, `git merge github/main`, push `beta`):
  каждое слияние PR оставляет в `main` merge-коммит от GitHub (committer `GitHub`, его подпись),
  которого нет в `beta`, а ruleset требует актуальную ветку (strict) — без этого PR висит
  в `BEHIND` и автослияние не срабатывает. Файлы такое слияние не меняет.
  В настройках репозитория «Automatically delete head branches» выключено: иначе GitHub
  удаляет `beta` после слияния PR, и Argo CD беты теряет ветку (`revision not found`).
  Коммиты — редко, связанные правки одним коммитом, и только после вопроса «сделать коммит?»;
  push (а с ним PR и слияние) — только после отдельного вопроса «сделать push?».
  Remote один — `github`.

## Архитектура

Принцип: **одни данные — два вывода**. Каталог строится один раз генератором,
серверы отдают уже готовые файлы.

1. **podscan** (Rust, CLI) — сканирует `/media/podcasts`:
   - одна папка = один подкаст;
   - читает ID3-теги (название, исполнитель, альбом, длительность); если тегов нет —
     название берётся из имени файла;
   - вторая медиатека — модули (`--modules`, по умолчанию `/media/trackers`, в подах `/modules`;
     нет папки — пропускается): то же устройство (папка = автор, у эпизода без исполнителя
     исполнитель — имя папки), ссылки `/modules/…`; `Episode.path` — путь на сайте с корнем
     (`media/KissFM/a.mp3`, `modules/HOFFMAN/b.mod`); в Caddy — сниппет `audio_library` для обоих
     корней (`MODULES_DIR`), в gopherd — `Root::Modules` (`--modules`, необязательный), в чарте —
     `modules.enabled` (второй PV rclone, Secret от `media`); третья — музыка ZX Spectrum
     (`--ay`, по умолчанию `/media/ay`, в подах `/ay`, ссылки `/ay/…`, `AY_DIR`, `Root::Ay`,
     в чарте `ay.enabled`), так же: папка = автор; remote и путь у всех трёх томов чарта
     обязательны (`volumeAttributes.remote`/`remotePath`, без значений по умолчанию —
     настоящие имена только в `deploy/local/`);
   - трекерные модули (`.mod/.xm/.s3m/.it`, `podscan/src/tracker.rs`) читаются целиком через
     xmrs (модель данных плеера): название — из заголовка модуля (иначе из имени файла),
     длительность — по таймлайну первой песни, как в xmrsplayer; в `catalog.json` — `module`
     (формат, каналы) вместо `audio`; подкаст — только по правилам имён файлов;
   - пишет плейлисты M3U8 (UTF-8) со ссылками вида
     `https://<домен>/media/<путь-в-percent-encoding>`:
     `build/playlists/all.m3u8` (все эпизоды), `build/playlists/dir/<slug>.m3u8` (по папкам),
     `build/playlists/podcast/<slug>.m3u8` (по подкастам/шоу, `bez-podkasta.m3u8` — без подкаста);
     каждый плейлист пишется дважды с одним текстом: `.m3u8` (ссылки в вебе) и `.m3u` (ссылки
     в Gopher: клиенты и плееры на Спектруме знают только `.m3u`);
   - термины: **подкаст** (`Podcast`) — шоу, например Zebra; **папка** (`Folder`) — каталог
     в `/media/podcasts`, например KissFM; **раздел** (`Section`) — файлы одного вида:
     `mp3` (корень сайта), `trackers` (`trackers/`: модули) и `zx` (`zx/`: музыка ZX Spectrum,
     `.pt3` из любой медиатеки — `tracker::is_zx`) — виды файлов `KINDS`; раздел задаётся
     `SectionDef` (`podscan/src/catalog.rs`: id, путь, подпись, две строки баннера, виды,
     медиатеки, папки `<медиатека>/<папка>`, подкасты, видимость, `local`), предустановка —
     `presets()` (mp3, trackers, zx, local), проверки — `SectionDef::check`/`check_sections`
     (`RESERVED` — занятые сайтом пути); в siteapp разделы — из базы и админки. Скан делится
     на `scan_folders` (файлы) и `assemble` (разделы, плейлисты, `catalog.json`; плейлисты
     удалённых разделов убираются). В `catalog.json` (формат 4): `sections` (с `label`,
     `banner`, `local`), в каждом `podcasts`,
     `folders`, `all_playlist`; у эпизода — `podcast`. Папка с MP3 и модулями — в обоих
     разделах, плейлисты раздела — под `playlists/<путь раздела>`; у разделов трекеров и ZX
     подкастов нет (`podcasts` пуст, у эпизодов `podcast` — `null`): только папки;
   - эпизоды одного подкаста приводятся к единому виду: псевдонимы исполнителей из
     `[[artist]]` в `podcasts.toml` (опечатки), неверная граница исполнитель/название
     («MORDAX» + «Bastards ZEBRA») заменяется самой частой парой, регистр и пунктуация —
     к самому частому написанию;
   - тег названия без тега исполнителя не считается тегом (там бывают коды станции вроде
     `2015-075 PARTYFON RADIO`): исполнитель и название тогда берутся из имени файла;
   - подкаст = тег альбома (TALB), исправленный правилами из `podcasts.toml` (варианты
     написания и префиксы имён файлов; префикс файла важнее тега). Названия, отличающиеся
     только регистром/пунктуацией, сливаются автоматически;
   - пишет `build/catalog.json` — источник для генерации страниц.
   - файлы целиком не читаем (через rclone это означает скачивание): за одно открытие
     читается ID3-тег и 16 КБ после него (`podscan/src/mpeg.rs`). Из первого MPEG-фрейма —
     версия, layer, битрейт, CBR/VBR, частота, каналы (`audio` в `catalog.json`);
     длительность — из Xing/Info/VBRI или по размеру для CBR, иначе из TLEN.
2. **Генератор `sitegen`** (Rust) — из `catalog.json` строит `build/gopher/**/gophermap`
   и `build/www/**/index.html` (`index.html`, `podcast/<slug>/` — по подкастам,
   `dir/<slug>/` — по папкам; те же пути, что в Gopher; раздел трекеров — то же под `trackers/`:
   баннер «TRACKER / MUSIC» вместо «KISS FM / PODCASTS», у раздела ZX — `zx/` и «ZX / SPECTRUM»;
   под баннером переключатель разделов `MP3 | TRACKER | ZX` шрифтом заголовков (Press Start 2P), в Gopher — пункт «> Раздел …»
   в корневом меню раздела; подпись и баннер — из раздела каталога, баннер рисуется один раз
   на сборку (`Layout::set_sections`); пиксельный шрифт баннера — `banner::CHARSET`:
   A–Z, 0–9, `- . !`). Языки: английский — основной (корень),
   русский и украинский — под `/ru/` и `/ua/`; тексты — таблица `LANGS` в `sitegen/src/html.rs`,
   переключатель `EN | UA | RU` (справа в строке «◄ all podcasts») ведёт на ту же страницу
   и запоминает выбор в cookie `lang` (на год): страница другого языка сразу переходит на
   выбранный (скрипт в `<head>`, `location.replace`);
   `lang="uk"` (ISO-код языка), путь и подпись — `ua`; Gopher — на русском.
   Caddy: `Referrer-Policy same-origin` — по referrer keynav выделяет подкаст, из которого
   вернулись. Ссылки в HTML относительные
   (`/media/…`, `/playlists/…`), страницы работают на любом хосте.
   HTML в ретро-стиле: всё оформление — только текстовыми символами (без картинок и SVG).
   Заголовок «KISS FM / PODCASTS» — пиксельный шрифт из блоков `█` с контурами из
   box-drawing символов и радужным градиентом (в Gopher — тот же баннер без цвета).
   Внешних ресурсов нет: всё отдаёт сам сайт (CDN не используем). Шрифты (Press Start 2P,
   JetBrains Mono, Noto Sans Symbols 2; OFL) — в `sitegen/fonts/`, как их отдаёт Google Fonts
   (по диапазонам Unicode; рамки, блоки и стрелки JetBrains Mono — отдельным семейством
   «JetBrains Mono Box» из запроса `text=`: в диапазонах Google их нет, а на Android нет DejaVu/
   Menlo); символы баннера — подмножество DejaVu Sans Mono «DejaVu Sans Mono Banner»
   (`dejavu-sans-mono-banner.ttf`, лицензия Bitstream Vera — `LICENSE-dejavu.txt`), первым в
   шрифтах баннера: его `█` уменьшен справа и снизу (зазор вшит в глиф), «кирпичики» видны в
   любом браузере (целые `█` смыкаются или нет в зависимости от растеризации); sitegen кладёт `fonts/<имя>.<хеш>.woff2` (`.ttf`) и `fonts/fonts.<хеш>.css`
   (`sitegen/src/fonts.rs`, у CSS — копия `.gz`); стили сайта, плеер, keynav и localfiles —
   файлы `player/<имя>.<хеш>.{js,css}` (`sitegen/src/assets.rs`; решено 05.12.2026: страница
   весит единицы КБ, а не сотни), inline в странице — только её данные и вызовы `attach`.
   Кэш браузера: файлы с хешем в имени (`/player/*`, `/fonts/*`) — год, `immutable`; страницы
   и плейлисты — `no-cache` (сверка по ETag, 304); аудио, иконки, robots.txt — сутки. Так же — движок
   плеера: `sitegen --engine <audiocore.wasm>` (или `$AUDIOCORE_WASM`, в образе generator задан)
   кладёт `player/audiocore.<хеш>.wasm`, `player/worklet.<хеш>.js` и `player/silence.<хеш>.wav`
   (беззвучный WAV 6 с: без играющего медиаэлемента у Web Audio нет медиасессии, и не работают
   мультимедийные клавиши; плеер регистрирует Media Session) — имя из FNV-1a
   содержимого (`sitegen/src/engine.rs`); Caddy отдаёт `/player/*` с `immutable` на год,
   страницы — с `no-cache`, так что новый модуль подхватывается сразу.
   **audiocore** (Rust → wasm32-unknown-unknown, без wasm-bindgen, MIT; nanomp3, xmrs,
   xmrsplayer, claxon (FLAC) и lewton (Vorbis) — из своих копий `github.com/extoor/*` через `[patch.crates-io]` в
   корневом `Cargo.toml`, закреплены на коммитах выпусков; синхронизация — `docs/dev.md`.
   Правило: каждая новая библиотека движка сразу копируется в аккаунт (форк или перенос
   истории) и подключается из копии, не с crates.io): потоковый MP3 на
   `nanomp3` (порт minimp3, MIT/Apache; symphonia не берём — MPL-2.0 нет в deny.toml),
   ленивое декодирование, gapless по LAME-тегу (как `nanomp3::decode_all`; хвостовые теги
   срезаются в `finish`, иначе теряется последний кадр), после перемотки — `trim_end(padding)`.
   Тест `audiocore/tests/mp3_stream.rs` сверяет побитово с `decode_all` (реальные файлы —
   через `AUDIOCORE_MP3`). WAV — свой разбор RIFF (`audiocore/src/wav.rs`: PCM 8–32 бит, float),
   потоково, как FLAC (`wav_new`, дальше `flac_*`), перемотка — заголовок и байты с кадра;
   DSD (DSF, DSDIFF; DST — нет) — `audiocore/src/dsd.rs`, так же (`dsd_new`, дальше `flac_*`):
   биты → PCM 88,2 кГц (96 кГц у семейства 48 кГц) своими линейно-фазовыми фильтрами
   (÷8 по таблицам байтов, дальше полуполосные ÷2, 120 дБ, ровно до 40 кГц), дальше
   `resample`; не 352,8 кГц — `Resampler` оттуда до 48 кГц слишком дорог; перемотка —
   заголовок и байты с единицы перемотки (DSF — группа блоков, DFF — кадр) чуть раньше
   времени, разгон фильтров движок отбрасывает (`dsd_granule`, `dsd_warmup`), побитово как
   с начала; плеер держит вперёд не больше 32 МБ; сверка — `examples/dsd_compare.rs`
   (точный эталон f64, FFmpeg, mpv; тестовые файлы — `examples/dsd_encode.rs`);
   Ogg Vorbis (`.ogg`, `.oga`) — `audiocore/src/ogg.rs`: свой разбор страниц Ogg (CRC,
   пакеты через страницы, поиск страницы после перемотки) и пакетный декодер lewton (без
   крейта `ogg`), так же (`ogg_new`, дальше `flac_*`); бесшовно по granule; длительность —
   granule последней страницы (страница читает хвост файла, 64 КБ); перемотка — заголовок и
   байты за ~2 с до времени, место — по granule, до сэмпла (lewton отдаёт длинный блок перед
   коротким до начала короткого окна — сдвиг считается по флагам режимов из setup-заголовка);
   сцепленный файл — только первый поток, Opus — нет; сверка — `examples/ffmpeg_compare.rs`
   (FFmpeg и libvorbis через `$VORBIS_REF`: 131 дБ);
   AAC-LC — свой декодер (`audiocore/src/aac.rs`, без библиотек; кодовые книги Хаффмана —
   данными из таблиц PacketVideo, Apache-2.0, уведомление в `aac_tables.rs`): ADTS и MP4
   (`audiocore/src/mp4.rs`: первая дорожка AAC, таблица сэмплов, edit list — бесшовно и
   длительность), так же (`aac_new`, дальше `flac_*`); MP4 просит байты из другого места
   файла (`aac_want` → страница `jump`: `moov` после сэмплов, сэмпл перемотки), перемотка
   MP4 — до сэмпла побитово (кроме шума PNS), ADTS — по среднему битрейту; нет SBR/PS
   (HE-AAC — только ядро), Main/LTP, 960, CCE; сверка — `ffmpeg_compare` (136,8–138 дБ),
   тест `audiocore/tests/aac.rs` (`AUDIOCORE_AAC`); работа — в ветке `aac-decoder`;
   форматы движка — features Cargo (`mp3`, `flac`, `wav`, `dsd`, `ogg`, `aac`, `modules`,
   `ay`, `vgm`, `tfc`, `saa`, `midi`; по умолчанию все; в образе — `--build-arg
   AUDIOCORE_FEATURES=…`): без формата нет его кода, библиотек и экспортов, worklet
   отвечает `unsupported`, плеер переходит на `<audio>`; новый формат движка — сразу своей
   feature (потоки в `wasm.rs` — трейты `Push`/`Piece`), CI собирает каждую отдельно;
   файлы целиком в память не грузим — только подкачка кусками (правило для всех форматов
   движка, и будущих тоже; исключения — AY-музыка и трекерные модули, они грузятся целиком). Плеер с `engine` играет через AudioWorklet (`web/textplayer/worklet.js`); аудиоконтекст — на родной частоте устройства, поток с другой частотой пересчитывается один раз движком (`audiocore/src/resample.rs`: оконный sinc, Кайзер, полифазный; ровно до 90% Найквиста, дальше −120 дБ; `rs_*` в wasm), не линейно и не ещё раз браузером;
   качает сам с ограничением ~2 мин вперёд, перемотка — Range; опция `gapless` (по умолчанию
   вкл.): следующий трек качается заранее и начинается со следующего сэмпла. Без движка,
   при ошибке загрузки или в старом браузере — `<audio>`. Трекерные модули (MOD/XM/S3M/IT) —
   `audiocore/src/tracker.rs` на xmrsplayer (выбран вместо libopenmpt): файл целиком, один проход
   песни (конец ищем сами: строка началась на записи таймлайна не дальше прошлой, или чуть позже
   длины; `max_loop_count` выключен — он обрывал песню на задержке паттерна EEx),
   первый subsong; `mod_*` в wasm, в worklet — поток `kind: "mod"`, перемотка внутри модуля;
   тест — `audiocore/tests/tracker.rs` (файлы через `AUDIOCORE_MODS`, через `:`).
   Анализатор для трекеров и AY: режимы `pattern` и `channels` (`only: ["tracker", "ay"]` в
   `VISUALIZERS`), у AY ещё `piano` и `registers` (`only: ["ay"]`, по регистрам чипов каждого
   кадра — события `REGS`); у каждого вида музыки свой выбор режима — cookie
   `tp_visualizer_tracker` (по умолчанию `channels`), `tp_visualizer_ay` (`piano`), у MP3 —
   `tp_visualizer`. Паттерны AY — `audiocore/src/aypattern.rs` (как в Vortex Tracker; PT3 —
   из потоков каналов, как их читает плеер, PT2/STC/ST3/STP — из `rows`; kind 3 в байтах для
   страницы). Паттерны —
   свой разбор MOD/XM с исходными кодами эффектов (`audiocore/src/pattern.rs`: xmrs хранит
   эффекты типизированными), события строк и тиков — наблюдатель xmrsplayer (`Recorder` в
   `tracker.rs`); worklet шлёт `patterns` и `rows`, страница применяет их через выходную
   задержку (`audio.tracker()`). Тест `rows_match_the_patterns` сверяет номера паттернов.
   AY-музыка: PT3 и TurboSound (`02TS`/`03TS` и вариант Vortex с байтом 98) —
   `audiocore/src/pt3.rs` (порт C-версии Volutar плеера Бульбы, MIT, уведомление в файле;
   сдвиг огибающей сэмпла — как в оригинале Бульбы, не по приоритетам C) и `ay.rs` (чипы —
   `audiocore/src/psg/` — крейт psg, порт Ayumi, MIT, взят в проект и подогнан по замерам
   эталонных рендеров: таблицы громкости AY/YM, стерео ABC — A и C целиком на своей
   стороне, B по 60% на обе, — и резонансный НЧ-фильтр 9,65 кГц, Q 1 на 8× частоте до
   децимации); машина — `ay::Machine`: Spectrum 128 (50 Гц, 1,7734 МГц, по умолчанию)
   или Pentagon (48,83 Гц, AY 1,75 МГц), в плеере — опция «AY machine»
   (cookie `tp_ay_machine`), в wasm — `ay_machine`; чип `ay::Chip` (AY-3-8910 / YM2149, опция
   «AY chip», `tp_ay_chip`, `ay_chip`) и стерео `ay::Stereo` (ABC, ACB, моно; «AY stereo»,
   `tp_ay_stereo`, `ay_stereo`) меняются на лету, и у играющего трека; `mod_new` пробует PT3 первым (xmrs
   принимает почти всё за MOD). Тест `audiocore/tests/ay.rs` (`AUDIOCORE_AY`, длительности
   zxart.ee: 12 файлов, 6 TurboSound — до сотой секунды). podscan: `.pt3`, название и
   автор из заголовка, длительность на Spectrum 128, формат `PT3` / `PT3 TS`. PT2, PT1, STC (с ST3) и STP —
   `audiocore/src/pt2.rs`, `pt1.rs`, `stc.rs`, `stp.rs` на общей построчной части `rows.rs` (свои, по описаниям
   форматов: ZXTune — LGPL, код не берём); формат — по расширению (`ay::Format`, в wasm —
   `ay_format`, в worklet — `format` в `open`): у них нет подписи, а xmrs принимает всё за MOD;
   длительности 16 файлов zxart — до сотой; `.ts` — тоже PT3. Сверка AY-форматов — покадрово
   по регистрам с дампами ZXTune (`zxtune123 --convert mode=psg`; тест `matches_psg_dumps`,
   `AUDIOCORE_AY_PSG` — список или папка с `<файл>.psg` рядом; наши регистры — пример `ay_regs`):
   STP, PT2, PT1, ST3, SQT, ASC — все файлы медиатеки совпадают, PT3 — 447 из 452, STC — 145 из 146; новый формат готов, когда совпадает так же. STP (KSA) — по описанию формата и
   дизассемблеру плеера KSA; команда орнамента и сэмпла начинает его заново. PT1 — по
   дизассемблеру плеера (своя таблица нот: у STC одна нота другая). SQT —
   `audiocore/src/sqt.rs` (свой проигрыватель: абсолютные адреса, паттерны читаются по ходу
   песни; TurboSound — `ay::turbosound_parts`, общий с PT3; вид паттернов — из прочитанных
   строк; в podscan — `SQT` / `SQT TS`; TurboSound для дампа делится на модули). ASC (Sound Master 1.x) —
   `audiocore/src/asc.rs` по плееру Бульбы из Ay_Emul (исходники — свободно со ссылкой на
   автора, она в файле и в README); название и автор компиляции KSA. В документации, коде и
   changelog не пишем, что что-то сделано «как у ZXTune»: только что сверено с эталоном. Медиатеки: папка без файлов, но
   с подпапками (сборник) — каждая подпапка отдельной папкой сайта, без исполнителя.
   VGM для OPL/OPL2/OPL3 — `audiocore/src/vgm.rs` на `src/fm/` (перенос ymfm на Rust, BSD-3-Clause,
   копия `extoor/ymfm`; побитово как C++ ymfm — тест `matches_ymfm_bit_for_bit`,
   `AUDIOCORE_VGM_REF`): потоково, как FLAC (`vgm_new`, дальше `flac_*`; команды — по мере
   загрузки, блоки данных пропускаются), на частоте чипа; перемотка — файл заново с начала,
   команды до момента — без синтеза; `.vgz` плеер распаковывает на лету через
   `DecompressionStream`; теги — GD3. Записи в регистры — по одной на сэмпл чипа (все сразу —
   key off/on в одном сэмпле не перезапускал ноту), время — по точной частоте чипа
   (clock/делитель), выход — половина шкалы без обрезки (по замеру эталонного рендера; эталон звука для всех
   форматов движка — ZXTune: сверка рендеров, его код — LGPL, не берём).
   TFC (TurboFM, TFM Music Maker, `TFMcom1.1`) — `audiocore/src/tfc.rs` (свой плеер — по тому,
   как плеер Alone Coder читает песню) на `src/fm/opn.rs` (OPN/YM2203 из ymfm), два чипа, шесть
   каналов; файл целиком (как AY: маленький, песня прыгает назад), через `mod_*` по подписи,
   на частоте чипов (`mod_rate`), записи — по одной на сэмпл чипа; перемотка — с начала без
   звука; виды анализатора — как у MP3; сверка — `examples/tfc_render.rs` с эталонным рендером
   (длительность до кадра, громкость до 1%, огибающая 0,99); в podscan — `TFC`, раздел ZX.
   E-Tracker (SAM Coupé, скомпилированные модули `.saa`) — `audiocore/src/etracker.rs` (свой плеер
   по дизассемблированию плеера ESI, причуды сохранены) на `src/saa.rs` (свой SAA1099 по поведению
   SAASound, BSD-3-Clause, уведомление в файле; копия — `extoor/SAASound`, сверено с коммитом
   `3d92322`): тик 250 кГц, выход 31 250 Гц, ФВЧ 5 Гц; через `mod_*` по примечанию «ETracker» в
   модуле или `ay_format(8)` (по расширению); как TFC; сверка — `examples/saa_render.rs`
   (длительность до кадра, высоты нот, огибающая 0,96); в podscan — `SAA`, раздел ZX.
   MIDI — `audiocore/src/midi.rs` (свой разбор SMF 0/1, карта темпа, перемотка без нот) на
   rustysynth (копия `extoor/rustysynth`), через `mod_*`: файл целиком (маленький; дорожки
   формата 1 идут подряд), а SoundFont — частями: `midi_need` просит диапазоны (заголовок,
   `pdta`, сэмплы регионов нот — `audiocore/src/sf2.rs` повторяет выбор пресета и региона
   rustysynth), страница качает (Range) и хранит для следующих треков, `midi_give` отдаёт,
   из них собирается маленький SoundFont; опция «MIDI SoundFont» (`engine.soundfonts`,
   cookie `tp_soundfont`); сверено с FluidSynth (огибающая 0,98–0,99, октавы ~1 дБ).
   Дальше в ветке `trackers`: другие AY-форматы (по плану).
   Исключение — иконки сайта: `sitegen` сам рисует «FM» шрифтом баннера с радугой и тенью
   (`sitegen/src/icon.rs`, свой PNG/ICO: построчные фильтры PNG и zlib через flate2, ~1 КБ на иконку): `favicon.ico` (16/32/48),
   `icon-192.png`, `apple-touch-icon.png` (180, с полями под скругление); CSP — `img-src 'self'`.
   На страницах подкастов и папок — текстовый плеер `web/textplayer/` (окно в стиле DOS
   по центру, рамки из box-drawing, анализатор спектра на Web Audio; клавиши Spc/P, ←→ — 10 с,
   ↑↓ — минута, S, +-, A — показать/спрятать анализатор (cookie `tp_spectrum`), V / Shift+V — режим анализатора
   (Spectrum, Bars, Scope — Брайль, VU, Stars; cookie
   `tp_visualizer`; все режимы высотой со спектр (межстрочный интервал подобран), сверху и снизу — строки-прокладки
   только с рамкой (padding давал разрывы в рамке); клетки Брайля шириной 1ch), T / Shift+T —
   цветовая тема анализатора (7 тем, `TextPlayer.themes`; cookie `tp_spectrum_theme`, название на
   секунду появляется в разделителе под анализатором), O — окно настроек на её месте (окно Grey / Night — cookie `tp_look`, класс `.tp-night`: тёмное
   полупрозрачное с `backdrop-filter: blur`; бесшовность — cookie `tp_gapless`, анализатор, тема; ↑↓ выбор,
   ←→/пробел/Enter изменить; в строке подсказок `O:opts` вместо `Esc:exit`), H — подробная
   справка вместо строки подсказок (en/ru/uk:
   sitegen передаёт `lang` из `LANGS` — тот же код, что в `<html lang>`; тест проверяет, что у
   плеера есть справка на каждом языке сайта; при открытой справке Esc/Backspace закрывают её; Shift+H или Shift+клик по H — на её месте
   описание текущего режима анализатора, `VIZ_HELP`, тест — у каждого языка обе справки;
   Ctrl+A или клик по заголовку окна — «О плеере» (`ABOUT`: версия, движок — версия из
   `audiocore_version` через worklet, библиотеки, лицензия);
   клик по анализатору — следующий режим, Shift+клик — тема; D или `[↗]` справа в верхней
   рамке — открепить плеер в окно поверх всех (Document Picture-in-Picture, Chrome/Edge;
   кнопка только там, где есть API; стили и шрифты копируются, окно всегда размером с плеер — `preferInitialWindowPlacement`,
   `resizeBy` по клавише/клику в окне, без масштабирования плеера,
   кадры анализатора — от этого окна, на `<html>` страницы `data-tp-detached` — keynav ждёт)),
   закрыть — Esc или Backspace; F — полный экран; на сенсорном экране (`pointer: coarse`) шрифт окна
   подгоняется под экран, первый трек открывает плеер на весь экран с поворотом в альбомную
   ориентацию — опция «Full screen on open», cookie `tp_fullscreen`; вместо `[↗]` там — кнопка F;
   на ПК всё как было). На узком экране (`max-width: 40rem`) эпизод — одна строка, из колонок
   (`m-date`, `m-dur`, `m-col`, `m-size`; в LOCAL так же) только битрейт или формат и размер. Это отдельный переиспользуемый модуль без зависимостей
   и без знания о сайте (см. его README); генератор кладёт его
   файлом `player/textplayer.<хеш>.js` и вызывает в странице `TextPlayer.attach(...)`. Без JS ссылки ведут прямо на MP3. Версия плеера — semver, единственная копия —
   `VERSION` в `textplayer.js` (заголовок окна, `TextPlayer.version`); любая правка файла
   поднимает её и добавляет запись в `web/textplayer/CHANGELOG.md` — CI проверяет.
   При каждой смене версии плеера (и при изменении вида окна) — заново рисовать его картинку
   для README: `utils/player-svg.py` (из `web/textplayer/player.txt`, версия берётся из
   `textplayer.js`) и коммитить `web/textplayer/player.svg` вместе с изменением; CI
   (`utils/player-svg.py --check`) падает, если картинка устарела. Скрипт описан в `utils/README`.
   Раздел `local/` (баннер «LOCAL / MUSIC», только в вебе, не в Gopher и не в каталоге):
   папка с компьютера посетителя — `web/localfiles/` (файлом, как плеер): File System Access API
   в Chromium (дескриптор в IndexedDB — папка запоминается), иначе выбор папки или
   перетаскивание; «Закрыть папку» — стоп, пустой список, папка забыта; подсказки и список
   форматов над списком прячутся, пока папка открыта; список — дерево, папки свёрнуты (`▸`/`▾`, клик, Enter, в keynav → ←;
   keynav ходит только по видимому, `aria-expanded`), играющий трек раскрывает свои папки;
   теги и длительности — как в podscan (ID3, MPEG-кадр; модули — заголовок,
   длительность — движком audiocore); файлы — `blob:`-адреса с именем после `#`, плеер
   читает их кусками (`getBytes`) и получает новый список через `setLinks`; теги читаются в Web Worker из кода самого модуля (страница и плеер не ждут);
   CSP — `blob:` в `connect-src`, `media-src` и `worker-src`. Тексты — `LocalText` в `LANGS`.
   Навигация с клавиатуры — `web/keynav/` (тоже файлом): ↑↓/Home/End — выбор в списке,
   Enter — открыть подкаст или запустить плеер, Backspace — на главную; пока открыт плеер,
   клавиши его.
3. **Gopher-сервер** — свой, на Rust (tokio). Отдаёт `build/gopher`,
   плейлисты и, при необходимости, аудио.
4. **HTTPS** — Caddy, конфиг `caddy/Caddyfile`: отдаёт `build/www`, плейлисты и аудио из
   `/media/podcasts` (под `/media/` — только `*.mp3` и модули `*.mod/*.xm/*.s3m/*.it`: в библиотеке есть чужой
   `index.html`; модулям — явный `Content-Type: application/octet-stream`, иначе тип угадывается
   по содержимому).
   CSP разрешает inline-скрипты/стили, свои файлы (шрифты: `font-src 'self'`) и движок плеера (`script-src 'self'
   'wasm-unsafe-eval'`, `connect-src 'self'`); админ-API выключен.
   Реальный IP посетителя — из `X-Real-IP`/`X-Forwarded-For` только от `TRUSTED_PROXIES`
   (чарт: `web.trustedProxies`, по умолчанию `private_ranges`), в логе — `client_ip`.
   Лог доступа — Combined Log Format через плагин `caddyserver/transform-encoder` (закреплён на
   коммите в `docker/Dockerfile`, этап `caddy` — xcaddy; им же CI проверяет Caddyfile; в
   dev-контейнере — `caddy add-package`, после apt-обновления Caddy повторить); проверки
   — только на своих адресах и только из Kubernetes (правило для всех сервисов: публичного
   доступа к проверкам нет): Caddy — `GET /health` на отдельном порту `HEALTH_ADDRESS` (:8081;
   его нет в Service/Ingress, NetworkPolicy пускает Traefik только на 8080), 200 при собранном
   сайте, иначе 503; лог проверок — только при `LOG_PROBES=true` (`web.logProbes`). gopherd:
   `--check` запрашивает селектор `/health`, сервер отвечает на него корневым меню только с
   loopback (exec-пробы идут из пода), для остальных — обычный несуществующий путь; в лог не
   пишется, кроме ошибок; `--log-probes` (`gopher.logProbes: true`) пишет и их. Свои сообщения Caddy
   (старт, ошибки) — встроенный `format console` с `level_format upper` (без ANSI-цветов).
   Обязательно поддержка Range-запросов (перемотка в плеерах).
   Ошибки (404 и пр., в том числе не-аудио в медиатеке — `error`, не `respond`) — через
   `handle_errors`: страница в стиле сайта `errors/<lang>/<код>.html` (sitegen,
   `html::error_pages`, коды — `ERROR_CODES`, тексты — `errors` в `LANGS`: баннер — сам код,
   заголовок и строка — шрифтом Press Start 2P, без скриптов), язык — по пути `/ua/`, `/ru/`,
   иначе по cookie `lang`, иначе английский; кода без страницы — строка текста; 404 приложения (админка не админу) и его ответы с заголовком `X-Error-Page` (вход заблокированного — 403, `routes::error_page`) Caddy заменяет той же страницей (`handle_response`); с
   `Cache-Control: no-store` и теми же защитными заголовками (сниппет
   `security_headers`): иначе ошибка получала срок файла (аудио — сутки, `/player/`, `/fonts/`
   — год) и могла застрять в браузере (01.12.2026: модуль не играл в одном профиле Chrome).
   Сжатие заранее: sitegen и podscan кладут рядом со страницами, файлами плеера и плейлистами
   копии `.gz` (`podscan/src/gz.rs`, flate2 на чистом Rust; PNG и аудио не сжимаются), Caddy
   отдаёт их через `file_server { precompressed gzip }`; `encode zstd gzip` — для остального.
   Плейлисты `/playlists/*.m3u8` — с `Content-Disposition: attachment`: иначе Chrome и Safari
   открывают их встроенным HLS-плеером вместо скачивания (на страницах — атрибут `download`).

Версия сайта — короткий коммит, из которого собран `sitegen` (`sitegen/build.rs`: `GIT_COMMIT`
из CI через build-arg образа — последний коммит, менявший исходники образов, не `github.sha`, локально — `git`, `-dirty` при правках): `rev <хеш>` внизу
страниц (ссылка на коммит на GitHub) и строка «Версия:» в корневом меню Gopher. Под `rev` —
«каталог собран», строкой ниже — `ДД.ММ.ГГГГ ЧЧ:ММ` (`generated_at`, подпись — `built` в `LANGS`): в HTML — UTC
в `<time datetime>`, скрипт показывает время в часовом поясе браузера, без JS — `… UTC`.

Сайт не для поисковиков: `sitegen` кладёт `robots.txt` (`Disallow: /`) в корень веба и Gopher,
в каждой странице — `<meta name="robots" content="noindex, nofollow, noarchive, ...">`, Caddy
шлёт тот же `X-Robots-Tag` на все ответы (MP3 и плейлисты тоже).

Генератор запускается по команде или по расписанию, не на каждый запрос.

## Требования к безопасности Gopher-сервера

Цель — отсутствие известных уязвимостей. Обязательно:

- селектор нормализуется и проверяется: никакого выхода за пределы корня
  (`..`, абсолютные пути, симлинки наружу, NUL-байты, управляющие символы);
- ограничение длины запроса (селектор ≤ 255 байт по RFC 1436), таймауты на чтение и запись;
- ограничение числа одновременных соединений;
- сервер только читает файлы, ничего не исполняет и не пишет;
- в продакшене — контейнер без root, read-only файловая система;
- `#![forbid(unsafe_code)]`, `cargo audit` и `cargo deny` перед каждым коммитом;
  минимум зависимостей.

## Gopher: напоминания

- Строка меню: `<тип><текст>\t<селектор>\t<хост>\t<порт>\r\n`, конец меню — `.\r\n`.
- Типы: `1` — меню, `0` — текст, `9` — бинарный файл, `i` — информационная строка,
  `h` — внешняя ссылка с селектором `URL:https://...`.
- Строки меню держим ≤ 70 символов, кодировка UTF-8, но только символы, которые есть в CP866
  (браузеры на Спектруме переводят текст в CP866, остальное показывают как `?`): `fit()` в
  `sitegen/src/gopher.rs` заменяет `—` → `-`, `…` → `...`, `◄` → `<` и т. п.

## Секреты: репозиторий публичный

- В git **никогда** не попадают пароли, ключи, токены, сертификаты с закрытым ключом,
  конфиги rclone (в них ключи шифрования `crypt:`), kubeconfig, `.env` и т. п. — ни в коде,
  ни в примерах, ни в тестах, ни в истории. Секреты живут вне репозитория: GitHub Actions
  secrets, Kubernetes Secret (создаётся отдельно, в чарте — только ссылка на него).
- `.gitignore` закрывает типичные файлы с секретами; публичный ключ подписи
  `.devcontainer/signing-key.asc` — исключение, он нужен.
- В CI работает gitleaks по всей истории; в настройках GitHub включить secret scanning и
  push protection (бесплатно для публичных репозиториев).
- Если секрет всё же попал в коммит — **сначала отозвать/сменить его**, потом чистить историю:
  удаление из истории не помогает, если коммит уже был запушен.
- Перед коммитом смотреть `git diff --cached` на предмет секретов; в примерах — заглушки
  (`<token>`, `example.org`).
- Устройство своей инфраструктуры тоже не описываем: никаких реальных IP-адресов и подсетей,
  имён хостов, VLAN, интерфейсов, NAD, названий сетевых зон (DMZ и т. п.), имён S3-remote/бакетов —
  ни в документации, ни в чарте, ни в комментариях. Только заглушки (`<pod-address>`, `192.0.2.x`,
  `<nad>`) и нейтральные формулировки; настоящие значения — в `deploy/local/`.

## Соглашения

- Rust stable, `cargo fmt` и `cargo clippy -- -D warnings` без предупреждений.
- Ошибки — `anyhow` в бинарниках; паники в серверном коде недопустимы.
- Комментарии в коде и сообщения коммитов — **на английском**.
- Документация (README, `docs/`, README модулей) — на трёх языках, всегда в порядке
  английский → украинский → русский: `X.md` на английском (основной), рядом `X.uk.md`
  на украинском (ISO-код `uk`, как `lang="uk"` на сайте) и `X.ru.md` на русском.
  Вверху каждого — переключатель в том же порядке, текущий язык жирным, без ссылки:
  `**English** | [Українська](README.uk.md) | [Русский](README.ru.md)`,
  `[English](README.md) | **Українська** | [Русский](README.ru.md)`,
  `[English](README.md) | [Українська](README.uk.md) | **Русский**`.
  Версии держим синхронными: правка одной — правка всех трёх; ссылки из украинской
  версии ведут на украинские версии других документов. CHANGELOG — только на английском.
- Сообщения программ пользователю (вывод CLI, ошибки) — на русском.
- Модули с версией ведут changelog по semver: `web/textplayer/`, `web/keynav/`,
  `web/localfiles/` (`CHANGELOG.md`, версия — `VERSION` в `<модуль>.js`), `audiocore/`
  (версия — `Cargo.toml`). Любая правка модуля — запись в его changelog. Версия поднимается
  при каждом выпуске — слиянии в beta или в main (beta тоже выпуск: у каждой сборки там своя
  версия); пока правки не ушли ни туда, ни туда, они дописываются в текущую запись. CI
  проверяет верхнюю запись и подъём версии в PR. Документация модуля (`*.md`, README) — не
  правка модуля: версию не поднимает (CI её тоже не требует).
- Время людям — всегда в часовом поясе браузера (это пояс компьютера посетителя): в HTML —
  UTC в `<time datetime="…Z">`, без JS видно `ДД.ММ.ГГГГ ЧЧ:ММ UTC`, скрипт переводит в местное
  время (на сайте — `built_time` в `sitegen/src/html.rs`, в приложении — `ui::time` и
  `/admin/admin.js`: свой файл, CSP без inline-скриптов). Хранится и передаётся время в UTC
  (Unix-секунды), в логах — UTC.
- `/target` и `/build` в `.gitignore`.
- Размеры — как можно меньше: сжатые копии (`.gz` и др.), которые отдаёт сайт, — самым сильным
  сжатием, wasm-модуль движка — сборкой на размер (opt-level, lto, strip, wasm-opt); после такой
  правки — замер скорости движка (он рендерит в аудиопотоке в реальном времени) и размеров до/после.

## Дорожная карта

1. [x] Dev-контейнер.
2. [x] podscan: сканирование, ID3, M3U8, catalog.json. Проверено на реальных файлах
       (KissFM, 291 MP3): читается ~9 КБ на файл, скан ~8 с через rclone.
3. [x] Генератор `sitegen`: gophermap и HTML (`cargo run -p sitegen -- --gopher-host <dev-host>`;
       хост и порт Gopher — `--gopher-host`, `--gopher-port`).
   Dev-запуск в контейнере (порты 7070 и 8080 опубликованы и на radxa, `appPort`):
   `cargo run -p podscan -- --base-url http://<dev-host>:8080`, затем sitegen, затем
   `cargo run -p gopherd -- --listen 0.0.0.0:7070` и `caddy run --config caddy/Caddyfile --adapter caddyfile`.
4. [x] Gopher-сервер `gopherd` (tokio): селекторы `/`, `/podcast/<slug>/`, `/dir/<slug>/`,
       `/playlists/…`, `/media/…`, `/modules/…`; запуск: `cargo run -p gopherd -- --listen 127.0.0.1:7070`.
       Тесты атак — `gopherd/tests/server.rs`.
   CI — GitHub Actions (`.github/workflows/`): `ci.yml` — fmt, clippy, тесты, cargo audit/deny,
   JS-модули, Caddyfile, gitleaks; `images.yml` — образы amd64+arm64 в GHCR
   (`ghcr.io/<owner>/<repo>/{generator,gopherd,web}`) из main и тегов `v*`, PR — только сборка,
   еженедельная пересборка (свежий Caddy); push в main собирает образы, только если менялись
   их исходники (`paths` без `*.md`: документация, чарт, `deploy/` приложение не перезапускают;
   для PR фильтра нет — проверки обязательные). Dependabot — actions, cargo, базовые образы.
   Docker в dev-контейнере — для локальной проверки сборки.
5. [x] HTTPS через Caddy с Range-запросами: `caddy/Caddyfile` готов и проверен в dev (Range,
       attachment для плейлистов, CSP); в кластере TLS делают Traefik и cert-manager.
       Caddy всегда последней версии: в dev-контейнере — из официального apt-репозитория Caddy,
       в образе `web` — `caddy:2-alpine` с нашим бинарником (xcaddy на `caddy:2-builder-alpine`,
       плагин лога), сборка с `--pull` и регулярная пересборка.
6. [x] Docker-образы (GitHub Actions + GHCR, см. выше): `docker/Dockerfile`, цели `generator` (`sitegen --scan`), `gopherd`, `web`
       (Caddy с плагином + `caddy/Caddyfile`; у нашего бинарника нет file capability, как у
       официального, — иначе не стартует при drop ALL);
       multi-arch amd64 + arm64: Rust-этап на `$BUILDPLATFORM` кросс-компилирует статический
       musl через `cargo-zigbuild` (Zig — C-компилятор и линкер для обеих целей: у siteapp SQLite
       и aws-lc — C; решено 05.12.2026; Zig и cargo-zigbuild — загрузки с версией и sha256 в
       Dockerfile), рантайм `distroless/static:nonroot`.
       Все образы rootless: UID/GID 65532 числом (иначе runAsNonRoot в Kubernetes не проверит),
       без capabilities, корневая ФС только на чтение. В dev-контейнере свой Docker
       (фича docker-in-docker) для `docker buildx`. Проверка живости — `gopherd --check <адрес>`.
7. [x] Kubernetes (radxa — только разработка, работает всё в кластере). Helm-чарт
       `deploy/helm/podcast-site` (проверка в CI — job `helm chart`: lint + kubeconform);
       развёрнут 27.11.2026: веб по HTTPS, Gopher снаружи, аудио из S3 через rclone. Решено:
       - бета-окружение: постоянная ветка `beta` (main + проверяемые фичи; коммиты без PR, CI
         проверяет push), образы с тегом `beta` (images.yml), приложение `podcast-site-beta`
         (`deploy/argocd/application-beta.yaml`, неймспейс `podcasts-beta`, без Gopher, свой
         `media.csi.volumeHandle`), вторая запись в `image-updater.yaml`; домен и прочие настоящие
         значения — в `deploy/local/`;
       - новые образы: сам ArgoCD их не видит (тег `latest`, манифесты те же) — Argo CD Image
         Updater v1.x (`deploy/argocd/image-updater.yaml`, ресурс `ImageUpdater`, стратегия
         `digest`) ставит параметр `image.tags.<образ>` = `latest@sha256:…` через API ArgoCD,
         без записи в git; чарт берёт `image.tags.<образ>`, иначе `image.tag`;
       - деплой — Helm-чарт в репозитории, ArgoCD (`deploy/argocd/application.yaml`), по желанию
         kustomize поверх чарта (`deploy/kustomize/`, `--enable-helm`); образы — GHCR;
       - домен — только `domain` в values (+ `extraDomains`): из него Certificate, IngressRoute,
         base URL плейлистов и `gopher.host` по умолчанию; нигде не дублируется;
       - аудио — rclone CSI-драйвер veloxpack (`rclone.csi.veloxpack.io`, проверен в кластере):
         PV `<remote>:<путь>` (в values), ReadOnlyMany, конфиг — Secret с ключом `configData` (именно
         так, не `rclone.conf`): секции `[crypt]` и S3 под ней; fsGroup read-only тома kubelet
         драйверу не передаёт — чарт сам добавляет `allow-other`, `uid`/`gid` из podSecurityContext;
         кэш только в памяти: чарт последней опцией ставит `vfs-cache-mode=off` (на диск ноды
         rclone ничего не пишет, mountOptions это не перебивают);
         у подов web и gopherd аннотация `checksum/storage` (хеш отрендеренного `storage.yaml`):
         опции монтирования меняются — поды перекатываются сами (Helm и ArgoCD);
         Job `generator-init` — хук Helm post-install/upgrade и хук ArgoCD `Sync` (не PostSync:
         тот ждёт здоровья подов, а они здоровы только с собранным сайтом — на пустом томе
         синхронизация зависала);
         `templates/checks.yaml` (lookup) при install/upgrade останавливает установку без Secret
         или без `configData` (в template/lint/ArgoCD проверка пропускается);
       - собранный сайт — PVC RWO, `site.storageClass` (по умолчанию `openebs-hostpath`) —
         одна нода: generator, gopherd и web на ней. С RWO чарт сам добавляет всем подам
         `podAffinity` друг к другу по hostname (иначе на реплицируемом классе — Mayastor, Ceph
         RBD — поды разъедутся и получат Multi-Attach); с Mayastor группа при падении ноды
         переезжает целиком; ноды для группы ограничивает `nodeSelector` (Gopher'у нужен
         интерфейс `gopher.network.master`);
       - веб — Service + Traefik IngressRoute (`web` — порт 80, только
         middleware redirect-scheme из ns traefik; `websecure` — без middleware)
         + cert-manager Certificate (ClusterIssuer
         zerossl-production), Caddy внутри на 8080;
       - Gopher — Multus macvlan со своим IP: `gopher.network` (master — интерфейс ноды,
         интерфейс `net1`) — чарт создаёт NetworkAttachmentDefinition и аннотацию пода; через
         шлюз — маршруты `0.0.0.0/1` и `128.0.0.0/1`: `default-route` Multus с k3s/flannel не
         заменил маршрут по умолчанию на `eth0`, и ответы клиентам уходили в сеть кластера
         (проверено в кластере); gopherd слушает 70 без root через sysctl
         `net.ipv4.ip_unprivileged_port_start=0`; в меню — то же имя, что у веба, порт 70:
         маршрутизатор переадресует 70 публичного адреса на IP пода;
       - домен — `fm.tuhu.io` (веб и Gopher). Реальные значения (IP пода и т. п.) — не в git:
         `deploy/local/` в `.gitignore`;
       - Pod Security «restricted»: runAsNonRoot, readOnlyRootFilesystem, drop ALL, seccomp.
       - NetworkPolicy — запрет по умолчанию (`networkPolicy.enabled: true`,
         `templates/networkpolicy.yaml`): все поды релиза без входящих и исходящих, кроме
         web ← Traefik (8080), gopherd ← все (порт Gopher), Job SoundFont'ов → DNS
         (`networkPolicy.dns`) и 443 на публичные адреса (частные диапазоны исключены);
         пробы kubelet идут с ноды и политике не подчиняются; новое исключение — только
         отдельной политикой на конкретный под и порт.
       - инструкция по деплою (Helm, ArgoCD и его CLI, сеть, обновление) — `docs/deploy.md` /
         `docs/deploy.ru.md`, в README — только краткий абзац со ссылкой; что проверять, если не
         работает, — `docs/troubleshooting.md` / `.ru.md` (все три языка, правим все версии).
8. [ ] Новые форматы движка (порядок решён): WAV [x] → VGM/OPL3 на порте ymfm [x] → MIDI
       (rustysynth, копия `extoor/rustysynth`; SoundFont — отдельный файл, грузится только
       при открытии MIDI, по возможности частями через Range; какой SoundFont и где он
       лежит — решить) → TFC (OPN из ymfm) [x] → SAA (свой SAA1099 и плеер E-Tracker) [x] →
       MWM (отложено 05.12.2026: песни MoonBlaster с набором `NONE` играют встроенным ПЗУ
       OPL4 — Yamaha YRW801, несвободное, в репозиторий нельзя; замена — SoundFont, не точно). Звук сверяем с ZXTune; потоком всё, кроме AY и модулей.
       Потом (TODO, по мере появления файлов в медиатеке; решено 05.12.2026): `.ay` (контейнер
       с кодом Z80 — нужен эмулятор Z80); VGM для YM2203/OPN (чип уже есть — `fm::opn`) и других
       чипов ymfm (YM2612, YM2151, YM2608, YM2610); прочие ZX-трекеры: Global Tracker (GTR), Fast
       Tracker (FTC), Chip Tracker (CHI), Pro Sound Maker (PSM), Pro Sound Creator (PSC), Digital
       Music Maker (DMM), Sample Tracker (STR) и т. п.; `.psg` (дамп регистров AY).
       Итог (TODO, решено 06.12.2026: когда все форматы движка добавлены): полная сверка
       всех форматов с эталонами — одной командой (пример или скрипт), на наборе тестовых
       файлов каждого формата (MP3, FLAC, WAV, DSD, Ogg, VGM, MIDI, модули, AY, TFC, SAA, …):
       эталоны — FFmpeg, mpv, libvorbis, ymfm, FluidSynth, ZXTune (рендеры и дампы
       регистров); меряется длина, сдвиг, SNR, наибольшая разница, доля побитовых
       совпадений, перемотки, скорость. Результаты — в файл в репозитории (например,
       `audiocore/RESULTS.md` — заведён 06.12.2026, на английском: таблица по форматам с
       цифрами, версией audiocore и датой прогона, пока заполняется вручную; команда его
       перезаписывает); где лежат тестовые файлы — решить.
       SoundFont'ы — на выбор посетителя (опция плеера): GeneralUser GS v2.0 (32 МБ, своя
       лицензия: можно использовать и менять в программах) и FluidR3_GM 3.1 (148 МБ, MIT,
       из исходников Debian, sha256 `74594e8f…bc1cb0`). Хранение (решено): ассеты релиза в
       нашем репозитории на GitHub; при деплое чарт создаёт том, Job качает туда по списку
       «имя, URL, sha256» — есть и сумма сходится — не трогает, иначе обновляет; Caddy
       отдаёт их с тома (Range). Сделано: релиз `soundfonts-1` (не latest, тег не `v*` — образы
       не собирает; ассеты — два `.sf2` и их лицензии); чарт — `soundfonts.*` (PVC RWO, `soundfonts.storageClass`, по умолчанию `openebs-hostpath`, — того же вида, что у сайта; ConfigMap
       со списком и `files/soundfonts-sync.sh`, Job-хук как `generator-init` на образе web:
       busybox `wget` + `sha256sum`, файл ставится через `.part` только с верной суммой,
       лишние `.sf2` удаляются; список проверяет `ps.soundfontList`); web монтирует том
       только на чтение в `/soundfonts` (`SOUNDFONTS_DIR`), Caddy — `/soundfonts/*`, только
       `*.sf2` прямо в папке; generator получает `$SOUNDFONTS` (`ФАЙЛ=НАЗВАНИЕ` по строке;
       или `sitegen --soundfont`), sitegen пишет `engine.soundfonts` (`engine::Soundfont`,
       имя проверяется, `<` в JSON — `\u003c`). Потом (TODO): загрузчик на Rust вместо
       shell-скрипта (HTTPS — `ureq` + `rustls`, в образе generator).
9. [ ] Админка, авторизация и динамический сайт (решено 05.12.2026: динамика — axum + SQLite,
       HTML рисует сервер, без SPA; webauthn-rs разрешён — MPL-2.0 добавить в `deny.toml`
       вместе с ним; работа в ветке `dynamic`, по этапам: 1 — приложение вместо статики без
       входа, 2 — вход Google и админка разделов, 3 — passkey, 4 — закрытые/скрытые разделы
       и подписанные ссылки, 5 — чарт: Secret, проверки, NetworkPolicy). Вход — любой
       Google-аккаунт (решено 05.12.2026); OAuth-клиент в Google Cloud создаёт владелец.
       Этап 1 [x]: `siteapp` (axum, в образе generator) — сборка из `sitegen::site`
       (`Settings::parse` — общие параметры с sitegen, `build`/`render`/`write`), при запуске
       (сначала страницы из прошлого `catalog.json`, потом скан), каждые `--rescan` часов и по
       SIGHUP; пишет те же файлы, что sitegen, страницы тоже — на диск (решено 05.12.2026:
       не держать страницы в памяти; Caddy отдаёт их файлами с ETag и gzip-копиями);
       `--listen` 8082, `--health` 8083 (`/health` — 200 после первой сборки). Caddy:
       `PAGES=app` — `import pages_app` (вход и админка — reverse_proxy на `APP_UPSTREAM`,
       остальное — файлы), иначе `pages_static`. Закрытые разделы (этап 4, предложено):
       их страницы — в отдельной папке без прямого маршрута, Caddy спрашивает приложение,
       оно отвечает `X-Accel-Redirect` на внутренний путь (как для файлов медиатеки). Чарт: `app.enabled` (по умолчанию выкл.) — Deployment `app` (Recreate,
       один писатель тома) вместо CronJob и Job генератора, Service 8082, NetworkPolicy
       web → app (и DNS), app ← web.
       Этап 2 (идёт): вход Google — `siteapp/src/auth.rs` (код + PKCE, `state` ещё и в cookie
       `__Host-login`, ID-токен прямо с token endpoint по TLS — проверяются iss, aud, exp, nonce,
       `email_verified`; сессия — 32 случайных байта в `__Host-session`, в базе только SHA-256;
       CSRF у сессии + проверка Origin/Referer), база — SQLite (`db.rs`, миграции по
       `user_version`; users, sessions, logins — не больше 10 000 начатых входов; `login_log` —
       журнал входов: вошёл, отказ блокированному, не удался (с причиной), вышел; IP — из
       `X-Real-IP`, его Caddy ставит из `client_ip`; 180 дней, не больше 10 000 записей), страницы —
       `ui.rs`/`routes.rs` в виде текстовой программы (рамки с заголовком в линии, строка
       состояния, строка меню — «◄ на сайт», 1 Пользователи, 2 Журнал входов, 3 Разделы (пока
       серым), строка клавиш — кликабельна; `EN | UA | RU` — тексты `ui::TEXTS`, выбор — `?lang=`
       и cookie `lang`, общая с сайтом; ↑↓/B/цифры/Q — `admin.js`; не админу — 404, не вошедшему
       — вход); на сайте — кнопки в строке навигации слева от языков (`account_script` в
       `sitegen/src/html.rs`, тексты `account` в `LANGS`): скрипт спрашивает `/auth/me`
       (`{name, admin, csrf}` или 401; 404 — статический сайт, кнопок нет): `[☺ войти]`, после
       входа `[☺ имя ▸]` (меню: админка, выйти — POST через fetch) и у админа `[⚙]`; клавиши L
       и G; админы — `SITE_ADMINS`, в чарте — `app.auth.admins` (обязателен при входе, рендер иначе
       падает; вход никого не делает админом); профиль `/account` — ник (`users.nick`, уникален без
       учёта регистра — `nick_key`), его же меняет админ в карточке; на сайте показывается ник,
       иначе имя Google; Caddy — CSP с `form-action 'self'`
       только для `/auth/*`, `/admin*` (матчеры `csp_matchers`); чарт — `app.auth` (Secret
       `podcast-site-auth`, проверка в `checks.yaml`, NetworkPolicy app → DNS и 443 наружу).
       Этап 3 [x] passkey (решено 05.12.2026: без webauthn-rs — он тянет OpenSSL и MPL;
       проверка своя, `siteapp/src/passkey.rs`, подписи — aws-lc-rs, он уже есть через rustls:
       ES256, Ed25519, RS256; attestation `none`, ключ — из `getPublicKey()` (SPKI), CBOR не
       читаем; проверяются тип, вызов и origin в clientData, хеш RP ID, флаг UP, ID ключа в
       authenticatorData, подпись, рост счётчика): маршруты — `siteapp/src/webauthn.rs`
       (`/auth/passkey/options`, `/login`, `/register/options`, `/register`,
       `/account/passkeys/delete`, `/auth/blocked` — 403-страница), вызов — в таблице
       `challenges` (5 мин, один раз, cookie `passkey`), ключи — `passkeys`, user handle —
       `users.webauthn_id` (16 случайных байт; миграция 5); добавить — только вошедшему
       (профиль, `admin.js`; не больше 10, имя — браузер и система), вход — меню кнопки
       входа на сайте «через Google / с passkey» (QR для телефона показывает браузер); в
       журнале входов — `passkey <имя>`; CSP своих страниц — `connect-src 'self'`.
       Ошибки на сайте и в админке (вход, passkey) — окном плеера в теме посетителя:
       `TextPlayer.message` (плеер подгружается, если его нет на странице; путь —
       `Published::player_js` у siteapp, `player` в текстах меню на сайте).
       Разделы в админке [x]: вкладка «3 Разделы» (`siteapp/src/sections.rs`): список (▲▼,
       удалить), форма раздела (путь, подпись, баннер, видимость, источник — медиатеки или
       папка посетителя, виды, медиатеки, папки последнего скана, подкасты), блок «Медиатеки»
       с кнопкой «Пересканировать»; таблица `sections` (миграция 4, пусто — предустановка);
       сохранение — `App::resplit`: сборка заново из папок последнего скана без чтения
       файлов; скан — `App::rescan`. Видимость «только вошедшим» — на этапе 4.
       Дальше (предложено): инкрементальный скан (размер и mtime файла), каталог — файлом
       на диске, не в SQLite.
       Исходный план (до решения):
       - вход через Google (OpenID Connect) и passkey (WebAuthn): passkey привязывается к
         учётке после первого входа и дальше заменяет Google;
       - разделы задаются в админке, а не в коде (`SECTIONS`, `look()`): администратор сам
         добавляет раздел — имя и путь, строки баннера, источник (смонтированная медиатека,
         её папки, виды файлов), порядок в переключателе, видимость: всем / только вошедшим /
         скрыт; новая медиатека (том rclone) — по-прежнему в чарте, дальше всё в админке;
       - нынешние разделы (mp3, trackers, zx, local) — предустановка: есть по умолчанию,
         их можно скрыть, изменить или удалить, как добавленные;
       - предложение (не решено): уйти от статического сайта к одному приложению на Rust
         (axum): каталог в памяти, страницы рисуются по запросу функциями sitegen, ставшими
         библиотекой (те же страницы, ETag и 304), скан podscan — фоном по расписанию и по
         кнопке в админке; в том же приложении вход, сессии (cookie `HttpOnly`, `Secure`,
         `SameSite=Lax`), админка, настройки и учётки в SQLite (PVC); раздел из админки и смена
         видимости — сразу, без пересборки. Caddy остаётся спереди: аудио с Range, шрифты,
         движок плеера; закрытые разделы — `forward_auth` к приложению, включая сами файлы
         (`/media/…`, `/modules/…`, `/ay/…`), иначе они скачиваются по прямой ссылке.
         Альтернатива — остаться статическими: два варианта сайта (гости / вошедшие) и
         пересборка после каждой правки в админке;
       - файлы скрытых и закрытых разделов не отдаются по прямой ссылке: каждый запрос к
         `/media/…`, `/modules/…`, `/ay/…`, `/playlists/…` проверяется (раздел файла — по
         каталогу): плеер на странице шлёт cookie сессии сам (fetch того же сайта), а внешним
         плеерам (M3U, VLC) cookie не передать — в их плейлистах ссылки с подписью: HMAC от
         пути, пользователя и срока (`?exp=…&sig=…`), проверяет то же приложение; срок и
         отзыв ключа — решить; скрытый раздел — 404, а не 403 (не выдавать, что он есть);
         способ (предложен, как X-Accel-Redirect в nginx): Caddy проксирует запрос файла в
         приложение, оно проверяет доступ и отвечает заголовком `X-Accel-Redirect` с внутренним
         путём, Caddy в `reverse_proxy { handle_response @accel { rewrite * {rp.header.X-Accel-Redirect};
         file_server } }` отдаёт файл сам (Range, кэш); медиатека смонтирована только там, прямого
         маршрута к ней нет; ссылки — непрозрачные (id или токен), устройство медиатеки не видно;
         проверить в dev, что Range клиента доходит до `file_server`; альтернатива — `forward_auth`;
         ссылки на файлы закрытых разделов живут недолго и меняются: id файла + срок (минуты) +
         HMAC от id, пользователя, сессии и срока; в HTML постоянных ссылок нет — плеер при запуске
         трека берёт свежую у приложения, на 403 после срока молча берёт новую и докачивает с того
         же байта; выход, отзыв доступа или блокировка в админке гасят все ссылки пользователя
         сразу; внешним плеерам (M3U) — срок на длину плейлиста с запасом, плейлист только
         вошедшему, ссылка тоже привязана к пользователю (утечка видна в логе, отзывается);
         привязка к IP — не по умолчанию (на телефоне IP меняется), возможно опцией;
       - Gopher входа не умеет: в нём только разделы «всем», меню — по тем же настройкам;
       - секреты (client secret Google, ключ подписи сессий) — Kubernetes Secret; проверки
         приложения — только изнутри кластера; вход Google — переход на его страницу, не скрипт;
       - решить: кого пускать (любой Google-аккаунт или список), администраторы (список вне
         git), крейт WebAuthn (webauthn-rs — MPL-2.0, в deny.toml нет: разрешить или другой),
         динамика или статика.
10. [ ] Раздел Audius (audius.co — децентрализованная музыкальная платформа, открытый API):
       отдельный раздел сайта (свой баннер, в переключателе разделов), его треки играет наш
       плеер — движок, как MP3 (Audius отдаёт MP3), с анализатором, бесшовностью, клавишами.
       План, ничего не сделано:
       - звук — через наш сайт: плеер качает только со своего адреса (Range, CSP `connect-src
         'self'`), поэтому `/audius/stream/<id>` проксируется (Caddy `reverse_proxy` к узлу
         Audius или приложение с X-Accel) с Range; внешних запросов из браузера нет;
       - каталог раздела — из API Audius (треки, плейлисты, авторы): в динамическом
         приложении (п. 9) — по запросу с кэшем, иначе генератор по расписанию в catalog.json;
       - решить: что в разделе (подборки, поиск, конкретные авторы, трендовое), видимость
         (как у прочих разделов, через админку), Gopher (ссылки на поток или нет), app name /
         ключ API — в Secret, условия API Audius (атрибуция, ограничения).
11. [ ] TODO (06.12.2026, по желанию владельца): только плеер — отдельным ядром («коркой»)
       для проекта Karabas Go, без сайта. Ничего не сделано; что именно входит (движок
       audiocore, форматы, вид плеера), на чём ядро и как оно связано с этим репозиторием —
       решить.
12. [ ] План на 06.12.2026, после перерыва (решено ночью 06.12.2026): скрытый раздел с
       большой коллекцией DSD и FLAC. Порядок:
       - этап 4 п. 9 — раньше выкладки: закрытые/скрытые разделы, файлы через
         X-Accel-Redirect, подписанные ссылки, скрытый — 404; иначе файлы доступны по прямой
         ссылке;
       - инкрементальный скан (размер и mtime файла, п. 9 «Дальше»): с огромной коллекцией
         полный скан каждый раз читает всё через rclone;
       - новая медиатека — том rclone в чарте (как `ay`; `<remote>:<путь>` — в `deploy/local/`),
         Caddy и gopherd — её корень; в Gopher скрытого раздела нет;
       - podscan: FLAC (STREAMINFO, Vorbis comment; читается только начало файла), DSF
         (заголовок; ID3 — в конце файла, отдельным чтением хвоста), DFF (несжатый; DST — нет);
         новый вид файлов в `KINDS` — имя решить;
       - [x] движок и плеер (06.12.2026): DSF и DFF → PCM своими фильтрами (по таблицам ÷8,
         полуполосные ÷2 до 88,2/96 кГц, дальше `resample`), потоково, как WAV (`flac_*`),
         перемотка точная, теги из хвоста файла, LOCAL; сверка — `dsd_compare` (эталон f64,
         FFmpeg, mpv: 122–124 дБ против эталона, у FFmpeg 107–110);
       - Caddy: `*.flac`, `*.dsf`, `*.dff` в медиатеке (`Content-Type`, Range);
       - [x] объём: DSD64 стерео ~700 КБ/с: запас плеера — 2 мин, но не больше 32 МБ, запрос —
         ~20 с файла (от 512 КБ до 4 МБ);
       - ответы владельца: раздел скрытый, доступ — избранным: в админке у раздела выбираются
         пользователи, кому он виден (таблица доступа раздел ↔ пользователь; админ видит всё;
         остальным раздел и его файлы — 404, в переключателе его нет); коллекция ~300 ГБ,
         тоже через rclone (remote и путь — в `deploy/local/`).

## Открытые вопросы

- ~~Домен сайта~~ — `fm.tuhu.io`, один для веба и Gopher.
- ~~Есть ли в каталоге не-MP3 файлы~~ — нет (только MP3 и один `index.html`), остаёмся на `id3`.
- ~~Длительность~~ — у файлов KissFM TLEN мусорный (≈ 27 ч у всех), теперь она берётся из
  MPEG-заголовка: известна у всех 291 файла (все MPEG-1 Layer III CBR, 192–320 кбит/с).
  Скан ~10 с через rclone.
- 191 из 291 файла без тега названия — исполнитель и название разбираются из имени файла
  (`podscan/src/filename.rs`): подкаст ищется в словах имени, остальное — исполнитель,
  написание исполнителя уточняется по тегам других файлов. Открыто: добавлять ли дату
  выпуска в название (сейчас в плейлисте подкаста много одинаковых строк).
- ~~Аудио по Gopher~~ — по Gopher (тип 9, `/media/…`); ссылок на HTTPS у эпизодов в меню нет
  (в корневом меню осталась одна `h`-ссылка «Веб-версия»).
