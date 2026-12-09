# utils

[English](README.md) | [Українська](README.uk.md) | **Русский**

Небольшие вспомогательные скрипты проекта. В сборку сайта они не входят.

## player-test.mjs: тестовая страница плеера

Только для разработки. Отдаёт страницу со всеми файлами папки: те, что плеер умеет
играть, — ссылки, играют через движок, как на сайте; остальные — серым. Перед стартом
собирает audiocore под wasm32 и отдаёт `web/textplayer` как есть, так что правка плеера
или движка видна после перезапуска и перезагрузки страницы. Range-запросы работают
(перемотка).

```sh
node utils/player-test.mjs                      # build/test-media, порт 8088
node utils/player-test.mjs path/to/folder --port 8090
```

Открыть `http://localhost:8088/`; в VS Code (Remote-SSH, dev-контейнер) порт сам
пробрасывается на мак (вкладка Ports). Движку нужен защищённый контекст: `localhost` —
такой, а простой `http://<хост>:8088` — нет, там плеер откатится на `<audio>`.

MIDI нужны SoundFont'ы: файлы `.sf2` — в `build/soundfonts/` (не в git), страница
предлагает каждый в настройках плеера. Два, что берёт сайт: GeneralUser GS
(github.com/mrbumpy409/GeneralUser-GS, `GeneralUser-GS.sf2`) и FluidR3_GM (в
`fluid-soundfont_3.1.orig.tar.gz` из пула Debian, `pool/main/f/fluid-soundfont/`);
оба есть и среди ассетов релиза
[`soundfonts-1`](https://github.com/extoor/podcast-site/releases/tag/soundfonts-1). Для
dev-сайта (nginx отдаёт `build/soundfonts/` под `/soundfonts/`) передайте их sitegen:
`--soundfont GeneralUser-GS.sf2="GeneralUser GS 2.0"`, по разу на файл.

Язык справки: `#ru` или `#uk` в конце адреса (`http://localhost:8088/#ru`), без него —
английский.

## player-shots.mjs: снимки всех панелей плеера

После любой правки плеера: снимки окна во время воспроизведения, настроек (`O`), справки
(`H`), справки анализатора (`Shift+H`) и «О плеере» (`Ctrl+A`), чтобы просмотреть каждый
(рамки замкнуты, колонки ровные, ничего не обрезано). Управляет headless Chromium на
запущенной странице `player-test.mjs`; открывается первый файл с широкими символами в имени
(`山本剛.mp3`), если такой есть в папке. PNG — в `build/player-shots/`.

```sh
node utils/player-test.mjs path/to/folder --port 8088 &
node utils/player-shots.mjs http://127.0.0.1:8088/ build/player-shots --lang ru
```

## banner-svg.py: баннер сайта в SVG

Рисует баннер пиксельным шрифтом сайта («QUASAR / RADIO», «TRACKER / MUSIC» и другие)
картинкой SVG: для README или везде, где нужна картинка. Выглядит так же, как баннер на сайте: «кирпичики» из `█`,
два контура из box-drawing символов и радужный градиент.

Картинка состоит только из векторных фигур, без шрифтов, поэтому везде показывается
одинаково, в том числе на GitHub (SVG в README показывается через `<img>`, а там шрифты
не загружаются). Буквы берутся из `sitegen/src/banner.rs`: если поменять шрифт баннера,
скрипт нарисует уже новые буквы. Размер и место «кирпичика» в клетке — из самого шрифта
баннера (`sitegen/fonts/dejavu-sans-mono-banner.ttf`, его `█` и метрики строки), поэтому
зазоры между «кирпичиками» такие же, как на сайте (`--ttf` — другой файл шрифта).

### Что нужно

Python 3.8 или новее, больше ничего (только стандартная библиотека). На macOS и в Linux
он уже есть. На Windows Python ставится с python.org, а скрипт запускается так:
`python utils\banner-svg.py`.

### Как запускать

Из любого места репозитория: файл шрифта скрипт находит сам, относительно себя.

```sh
utils/banner-svg.py                                  # QUASAR / RADIO -> banner.svg
utils/banner-svg.py "TRACKER/MUSIC" -o trackers.svg
utils/banner-svg.py "ZX/SPECTRUM" -o zx.svg
utils/banner-svg.py --transparent -o banner-transparent.svg
utils/banner-svg.py --help
```

| Аргумент | Что значит |
|---|---|
| `text` | Строки баннера через `/`, по умолчанию `QUASAR/RADIO`. Буквы переводятся в верхний регистр. |
| `-o`, `--output` | Куда писать, по умолчанию `banner.svg` в текущем каталоге. |
| `--font` | Файл с глифами баннера, по умолчанию `sitegen/src/banner.rs`. |
| `--ttf` | Шрифт баннера, его `█` задаёт размер «кирпичиков», по умолчанию `sitegen/fonts/dejavu-sans-mono-banner.ttf`. |
| `-t`, `--transparent` | Прозрачный фон вместо чёрного. |

Доступны только буквы шрифта баннера: `A C D E F I K L M O P Q R S T U X Z` и пробел.
На любом другом символе скрипт останавливается с ошибкой и называет этот символ. Чтобы
добавить букву, допишите её глиф в `glyph()` в `sitegen/src/banner.rs`.

### В README

```html
<p align="center"><img src="docs/banner.svg" alt="QUASAR RADIO" width="720"></p>
```

По умолчанию фон у картинки чёрный со скруглёнными углами, поэтому в светлой и тёмной
теме GitHub она выглядит одинаково. С `--transparent` под картинкой фон страницы: на
тёмном всё хорошо, а на белом жёлтые и светло-зелёные буквы бледные. `width` меняет
размер без потери качества.

В README проекта — прозрачный баннер, а чёрный подставляется только для светлой темы
(`<source media="(prefers-color-scheme: light)">`): Forgejo выбрасывает `<source>` из
страницы и показывает то, что в `<img>`.

Посмотреть результат в PNG (нужен `librsvg`: `apt install librsvg2-bin`,
`brew install librsvg`):

```sh
rsvg-convert -z 2 banner.svg -o banner.png
```

## player-svg.py: плеер в SVG

Рисует окно плеера для [README текстового плеера](../web/textplayer/README.ru.md) как
`web/textplayer/player.svg` из текстового рисунка `web/textplayer/player.txt`. Блок кода с
рисунком «плывёт» там, где в моноширинном шрифте читателя нет каких-то его символов
(`█░►←↑→↓…` берутся из другого шрифта с другой шириной); в SVG у каждого символа своя
клетка, а рамка и полосы — линии и прямоугольники.

Что скрипт добавляет к рисунку так, как это рисует плеер:

- верхнюю рамку: заголовок `Browser Player v<VERSION>` (`VERSION` из
  `web/textplayer/textplayer.js`) по центру, `[↗]` справа;
- под строкой прогресса — LED-анализатор спектра (23 столбика, 18 сегментов, удерживаемые
  пики, тема Rainbow) с постоянными образцовыми уровнями;
- только окно, как в плеере (рамка с отступами вокруг), ничего за ним, в цветах плеера
  и его жирным моноширинным шрифтом (`--palette` выбирает другие цвета).

Python 3.8 или новее, только стандартная библиотека.

```sh
utils/player-svg.py                  # web/textplayer/player.txt -> player.svg
utils/player-svg.py --check          # код 1, если player.svg устарел
utils/player-svg.py --help
```

| Аргумент | Что значит |
|---|---|
| `input` | Текстовый рисунок, по умолчанию `web/textplayer/player.txt`. Все строки одной длины. |
| `-o`, `--output` | Выходной файл, по умолчанию входной с `.svg`. |
| `--version` | Версия в заголовке вместо той, что в `textplayer.js`; `""` оставляет верхнюю рамку рисунка. |
| `--palette` | Цвета: `window` (серое окно плеера, по умолчанию), `midnight` (его вид Midnight, непрозрачный: изображению нечего размывать) или `page` (без фона; читается и на белой, и на тёмной странице). |
| `--no-spectrum` | Без анализатора под строкой прогресса. |
| `--check` | Ничего не писать; код 1, если выходной файл отличается от того, что было бы записано. |

**Когда меняется версия плеера, перерисуйте рисунок** (`utils/player-svg.py`) и
закоммитьте `player.svg` вместе с изменением: CI (`textplayer picture is up to date`) запускает
`--check` и иначе падает. Чтобы изменить то, что показывает окно (поля, значения), правьте
`player.txt` и перерисуйте.

## milkviz-test.mjs, milkviz-textures.sh, milkviz-presets.sh, milkviz-ref.sh: визуализатор MilkDrop

- `milkviz-test.mjs` — тестовая страница визуализатора: пресеты из папки играют на
  звуковом файле, кадр n — на 576 отсчётах до n/60 с (каждый раз те же картинки); с
  `--shots` — снимок каждого пресета (headless Chromium), с `--textures <папка>` — картинки
  для шейдеров. См. [`milkviz`](../milkviz/README.ru.md).
- `milkviz-textures.sh <папка>` — набор картинок одним архивом для релиза,
  `milkdrop-textures.tar.gz`: картинки, нарисованные программой
  (`milkviz/examples/make_textures.rs`), и фотографии и карты из
  `milkviz/textures/sources.tsv` (CC0, общественное достояние, CC BY; скачиваются,
  проверяются по sha256, обрезаются, меняется размер), с `CREDITS.md` и
  `textures/index.json`. `--pin` записывает sha256 нового источника в список.
- `milkviz-presets.sh <original> <cream> <папка>` — наборы пресетов архивами,
  `milkdrop-presets-original.tar.gz` и `milkdrop-presets-cream.tar.gz`, из клонов
  репозиториев projectM; пресеты с брендом (Winamp) не берутся, `SOURCE.md` называет коммит
  и что не взято.

Оба из тех же источников дают тот же архив, байт в байт. Нужны ImageMagick (`magick`) и
`unzip`.

- `milkviz-ref.sh build` — эталон для визуализатора: libprojectM 4 как инструмент, клон и
  сборка в `build/milkviz-ref/` с локальными патчами (время кадра по его номеру, уровни
  звука каждого кадра в лог; где он расходится с кодом самого MilkDrop — y волн
  деформации, оттенок без шейдера композита, старт на его idle-пресете — как в MilkDrop), и
  обвязка `milkviz-ref.c` (рисует пресет без окна, EGL; код projectM в проект не берётся).
- `milkviz-ref.sh compare <пресеты> <список> <звук> <кадр> <папка> [картинки]` — этот кадр
  каждого пресета списка в обоих, на том же звуке и времени, что `milkviz-test.mjs`: PSNR и
  SSIM, картинки рядом (наша слева). projectM — не сам MilkDrop (bass, mid и treb он считает
  иначе): разница решается по исходнику MilkDrop; на тишине уровни звука у обоих — 1, и
  сравнивается только рисование. Нужны cmake, заголовки EGL и GL, glm, ffmpeg.
