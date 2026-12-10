# utils

[English](README.md) | **Українська** | [Русский](README.ru.md)

Невеликі допоміжні скрипти проєкту. До збирання сайту вони не входять.

## player-test.mjs: тестова сторінка плеєра

Лише для розробки. Віддає сторінку з усіма файлами теки: ті, що плеєр уміє
грати, — посилання, грають через рушій, як на сайті; решта — сірим. Перед стартом
збирає audiocore під wasm32 і віддає `web/textplayer` як є, тож правку плеєра
чи рушія видно після перезапуску й перезавантаження сторінки. Range-запити працюють
(перемотування).

```sh
node utils/player-test.mjs                      # build/test-media, порт 8088
node utils/player-test.mjs path/to/folder --port 8090
node utils/player-test.mjs path/to/folder --milkdrop build/milkviz-test/served
```

`--milkdrop <папка>`: ще й плагін MilkDrop (milkviz збирається під wasm32), `M` у плеєрі
показує його; стартовий список (`milkviz/presets/starter.txt`) називає пресети
`original/…`, `cream/…` і наші `quasar/…`, тож у папці — ці три (посилання на розпаковані
набори й на `milkviz/presets/quasar`).
`--textures <папка>`: картинки, які читають шейдери (з `index.json`, як їх робить
`utils/milkviz-textures.sh`; типово `build/milkviz-textures/set/textures`, якщо є): без них
пресети, що малюють картинками, лишаються чорними. `--list <файл>`: інший список замість
стартового (порівняти кілька пресетів); `--first <пресет>`: плагін починає з нього (рядок
списку).

Відкрити `http://localhost:8088/`; у VS Code (Remote-SSH, dev-контейнер) порт сам
прокидається на мак (вкладка Ports). Рушію потрібен захищений контекст: `localhost` —
такий, а простий `http://<хост>:8088` — ні, там плеєр відкотиться на `<audio>`.

MIDI потрібні SoundFont'и: файли `.sf2` — у `build/soundfonts/` (не в git), сторінка
пропонує кожен у налаштуваннях плеєра. Два, які бере сайт: GeneralUser GS
(github.com/mrbumpy409/GeneralUser-GS, `GeneralUser-GS.sf2`) і FluidR3_GM (у
`fluid-soundfont_3.1.orig.tar.gz` із пулу Debian, `pool/main/f/fluid-soundfont/`);
обидва є й серед ассетів релізу
[`soundfonts-1`](https://github.com/extoor/podcast-site/releases/tag/soundfonts-1). Для
dev-сайту (nginx віддає `build/soundfonts/` під `/soundfonts/`) передайте їх sitegen:
`--soundfont GeneralUser-GS.sf2="GeneralUser GS 2.0"`, по разу на файл.

Мова довідки: `#ru` або `#uk` у кінці адреси (`http://localhost:8088/#ru`), без нього —
англійська.

## player-shots.mjs: знімки всіх панелей плеєра

Після будь-якої правки плеєра: знімки вікна під час відтворення, налаштувань (`O`), довідки
(`H`), довідки аналізатора (`Shift+H`) і «Про плеєр» (`Ctrl+A`), а з плагіном на сторінці — і
його панелі (`M`) та його власного меню, щоб переглянути кожен
(рамки замкнені, колонки рівні, нічого не обрізано). Керує headless Chromium на запущеній
сторінці `player-test.mjs`; відкривається перший файл із широкими символами в імені
(`山本剛.mp3`), якщо такий є в папці. PNG — у `build/player-shots/`.

```sh
node utils/player-test.mjs path/to/folder --port 8088 &
node utils/player-shots.mjs http://127.0.0.1:8088/ build/player-shots --lang ru
```

## banner-svg.py: банер сайту в SVG

Малює банер піксельним шрифтом сайту («QUASAR / RADIO», «TRACKER / MUSIC» та інші)
картинкою SVG: для README або будь-де, де потрібна картинка. Виглядає так само, як банер на сайті: «цеглинки» з `█`,
два контури із символів box-drawing і райдужний градієнт.

Картинка складається лише з векторних фігур, без шрифтів, тому всюди показується
однаково, зокрема на GitHub (SVG у README показується через `<img>`, а там шрифти
не завантажуються). Літери беруться з `sitegen/src/banner.rs`: якщо змінити шрифт банера,
скрипт намалює вже нові літери. Розмір і місце «цеглинки» в клітинці — із самого шрифту
банера (`sitegen/fonts/dejavu-sans-mono-banner.ttf`, його `█` і метрики рядка), тому
зазори між «цеглинками» такі самі, як на сайті (`--ttf` — інший файл шрифту).

### Що потрібно

Python 3.8 або новіший, більше нічого (лише стандартна бібліотека). На macOS і в Linux
він уже є. На Windows Python ставиться з python.org, а скрипт запускається так:
`python utils\banner-svg.py`.

### Як запускати

З будь-якого місця репозиторію: файл шрифту скрипт знаходить сам, відносно себе.

```sh
utils/banner-svg.py                                  # QUASAR / RADIO -> banner.svg
utils/banner-svg.py "TRACKER/MUSIC" -o trackers.svg
utils/banner-svg.py "ZX/SPECTRUM" -o zx.svg
utils/banner-svg.py --transparent -o banner-transparent.svg
utils/banner-svg.py --help
```

| Аргумент | Що означає |
|---|---|
| `text` | Рядки банера через `/`, типово `QUASAR/RADIO`. Літери переводяться у верхній регістр. |
| `-o`, `--output` | Куди писати, типово `banner.svg` у поточному каталозі. |
| `--font` | Файл із гліфами банера, типово `sitegen/src/banner.rs`. |
| `--ttf` | Шрифт банера, його `█` задає розмір «цеглинок», типово `sitegen/fonts/dejavu-sans-mono-banner.ttf`. |
| `-t`, `--transparent` | Прозоре тло замість чорного. |

Доступні лише літери шрифту банера: `A C D E F I K L M O P Q R S T U X Z` і пробіл.
На будь-якому іншому символі скрипт зупиняється з помилкою й називає цей символ. Щоб
додати літеру, допишіть її гліф у `glyph()` у `sitegen/src/banner.rs`.

### У README

```html
<p align="center"><img src="docs/banner.svg" alt="QUASAR RADIO" width="720"></p>
```

Типово тло картинки чорне із заокругленими кутами, тому у світлій і темній
темі GitHub вона виглядає однаково. З `--transparent` під картинкою тло сторінки: на
темному все добре, а на білому жовті й світло-зелені літери бліді. `width` змінює
розмір без втрати якості.

У README проєкту — прозорий банер, а чорний підставляється лише для світлої теми
(`<source media="(prefers-color-scheme: light)">`): Forgejo викидає `<source>` зі
сторінки й показує те, що в `<img>`.

Подивитися результат у PNG (потрібен `librsvg`: `apt install librsvg2-bin`,
`brew install librsvg`):

```sh
rsvg-convert -z 2 banner.svg -o banner.png
```

## player-svg.py: плеєр у SVG

Малює вікно плеєра для [README текстового плеєра](../web/textplayer/README.uk.md) як
`web/textplayer/player.svg` з текстового малюнка `web/textplayer/player.txt`. Блок коду з
малюнком «пливе» там, де в моноширинному шрифті читача немає якихось його символів
(`█░►←↑→↓…` беруться з іншого шрифту з іншою шириною); у SVG кожен символ має свою
клітинку, а рамка й смуги — лінії та прямокутники.

Що скрипт додає до малюнка так, як це малює плеєр:

- верхню рамку: заголовок `Browser Player v<VERSION>` (`VERSION` з
  `web/textplayer/textplayer.js`) по центру, `[↗]` праворуч;
- під рядком прогресу — LED-аналізатор спектра (23 стовпчики, 18 сегментів, утримувані
  піки, тема Rainbow) зі сталими зразковими рівнями;
- лише вікно, як у плеєрі (рамка з відступами навколо), нічого за ним, у кольорах плеєра
  та його жирним моноширинним шрифтом (`--palette` вибирає інші кольори).

Python 3.8 або новіший, лише стандартна бібліотека.

```sh
utils/player-svg.py                  # web/textplayer/player.txt -> player.svg
utils/player-svg.py --check          # код 1, якщо player.svg застарів
utils/player-svg.py --help
```

| Аргумент | Що означає |
|---|---|
| `input` | Текстовий малюнок, типово `web/textplayer/player.txt`. Усі рядки однакової довжини. |
| `-o`, `--output` | Вихідний файл, типово вхідний із `.svg`. |
| `--version` | Версія в заголовку замість тієї, що в `textplayer.js`; `""` залишає верхню рамку малюнка. |
| `--palette` | Кольори: `window` (сіре вікно плеєра, типово), `midnight` (його вигляд Midnight, непрозорий: зображенню нічого розмивати) або `page` (без тла; читається і на білій, і на темній сторінці). |
| `--no-spectrum` | Без аналізатора під рядком прогресу. |
| `--check` | Нічого не писати; код 1, якщо вихідний файл відрізняється від того, що було б записано. |

**Коли змінюється версія плеєра, перемалюйте малюнок** (`utils/player-svg.py`) і
закомітьте `player.svg` разом зі зміною: CI (`textplayer picture is up to date`) запускає
`--check` і інакше падає. Щоб змінити те, що показує вікно (поля, значення), правте
`player.txt` і перемалюйте.

## milkviz-test.mjs, milkviz-textures.sh, milkviz-presets.sh, milkviz-ref.sh: візуалізатор MilkDrop

- `milkviz-test.mjs` — тестова сторінка візуалізатора: пресети з папки грають на звуковому
  файлі, кадр n — на 576 відліках до n/60 с (щоразу ті самі картинки); з `--shots` — знімок
  кожного пресета (headless Chromium), з `--textures <папка>` — картинки для шейдерів, з
  `--profile projectm` — так, як малює цей профіль; `/plugin` — плагін цілком
  (`MilkViz.attach`: стартовий список по черзі, його налаштування й меню). Див.
  [`milkviz`](../milkviz/README.uk.md).
- `milkviz-textures.sh <папка>` — набір картинок одним архівом для релізу,
  `milkdrop-textures.tar.gz`: картинки, намальовані програмою
  (`milkviz/examples/make_textures.rs`), і фотографії та мапи з
  `milkviz/textures/sources.tsv` (CC0, суспільне надбання, CC BY; завантажуються,
  перевіряються за sha256, обрізаються, змінюється розмір), із `CREDITS.md` і
  `textures/index.json`. `--pin` записує sha256 нового джерела до списку.
- `milkviz-presets.sh <original> <cream> <папка>` — набори пресетів архівами,
  `milkdrop-presets-original.tar.gz` і `milkdrop-presets-cream.tar.gz`, із клонів
  репозиторіїв projectM; пресети з брендом (Winamp) не беруться, `SOURCE.md` називає коміт
  і що не взято.

Обидва з тих самих джерел дають той самий архів, байт у байт (на тому самому Debian:
dev-контейнера, як у workflow релізу). Потрібні ImageMagick (`magick`) і `unzip`. Пресети
лежать у корені архіву так, як їх називає стартовий список (`original/<файл>`,
`cream/<категорія>/…`). Реліз збирає GitHub: `.github/workflows/milkdrop.yml` запускає обидва
на тег `milkdrop-<n>` і публікує архіви, лише якщо їхні sha256 — ті, що в
`milkdrop.archives` чарта для цього тегу; тож суми, які друкують ці скрипти, спершу йдуть у
`deploy/helm/podcast-site/values.yaml`, потім тег.

- `milkviz-ref.sh build` — еталон для візуалізатора: libprojectM 4 як інструмент, клон і
  збирання в `build/milkviz-ref/` з локальними патчами: час кадру за його номером
  (`PM_FRAME_STEP`), рівні звуку (`PM_AUDIO_LOG`) і будь-які значення кадру
  (`PM_VALUES_LOG=zoom,q1,…`, як їх друкує приклад milkviz `frame_values`) кожного кадру в
  лог, сталий випадковий старт відтінку (`PM_RAND_START`); а де projectM розходиться з
  кодом самого MilkDrop — як у MilkDrop: y хвиль деформації, степінь від’ємного zoom,
  відтінок без шейдера композиту, ехо, гамма й чотири фільтри з рівнянь кадру, режим
  основної хвилі і її прапорці additive, thick і dots — теж з них, decay і кольори рамок та векторів руху — байтом, що переповнюється за 1, вектори
  руху (прості лінії, щонайменше тексель, деформація — у точці самого вектора), альфа
  текстурованої фігури, `%` без знака, старт на його idle-пресеті. І обв’язка
  `milkviz-ref.c` (малює пресет без вікна, EGL; код projectM у проєкт не береться).
- `milkviz-ref.sh compare <пресети> <список> <звук> <кадр> <папка> [картинки]` — цей кадр
  кожного пресета списку в обох, на тому самому звуку й часі, що `milkviz-test.mjs`: PSNR і
  SSIM, картинки поруч (наша ліворуч). projectM — не сам MilkDrop (bass, mid і treb він рахує
  інакше): різниця вирішується за сирцями MilkDrop; на тиші рівні звуку в обох — 1, і
  порівнюється лише малювання. Обережно, за розміром машини: пресети пачками (`MILKVIZ_BATCH`; 20, від 32 ГБ
  пам’яті — 40), для кожної — свіжий Chromium; еталонні кадри й PSNR/SSIM — паралельно
  (`MILKVIZ_JOBS`, чверть ядер), по два потоки для програмного GL і ImageMagick, а водночас —
  наші кадри пачки (`MILKVIZ_VIEWS` Chromium, від 16 ядер — два, на вільних портах); кожен крок — з найнижчим пріоритетом і обмеженням часу, і зупинка, коли
  вільної пам’яті менше `MILKVIZ_MIN_FREE_MB` (восьма частина пам’яті, щонайменше 1500):
  довгий прогін одного разу підвісив меншу машину. Результат від `MILKVIZ_JOBS` і `MILKVIZ_VIEWS` не залежить. З `MILKVIZ_PROFILE=projectm` (`build`, потім
  `compare`) еталон — projectM як він є (пропатчено лише потрібне інструменту, збирається
  окремо, `milkviz-ref-asis`) проти наших кадрів у профілі projectM. Потрібні cmake,
  заголовки EGL і GL, glm, ffmpeg.
