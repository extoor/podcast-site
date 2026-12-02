# utils

[English](README.md) | **Русский**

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
`fluid-soundfont_3.1.orig.tar.gz` из пула Debian, `pool/main/f/fluid-soundfont/`).

## banner-svg.py: баннер сайта в SVG

Рисует баннер пиксельным шрифтом сайта («COSMIC / RADIO», «TRACKER / MUSIC» и другие)
картинкой SVG: для README или везде, где нужна картинка. Выглядит так же, как баннер на сайте: «кирпичики» из `█`,
два контура из box-drawing символов и радужный градиент.

Картинка состоит только из векторных фигур, без шрифтов, поэтому везде показывается
одинаково, в том числе на GitHub (SVG в README показывается через `<img>`, а там шрифты
не загружаются). Буквы берутся из `sitegen/src/banner.rs`: если поменять шрифт баннера,
скрипт нарисует уже новые буквы.

### Что нужно

Python 3.8 или новее, больше ничего (только стандартная библиотека). На macOS и в Linux
он уже есть. На Windows Python ставится с python.org, а скрипт запускается так:
`python utils\banner-svg.py`.

### Как запускать

Из любого места репозитория: файл шрифта скрипт находит сам, относительно себя.

```sh
utils/banner-svg.py                                  # COSMIC / RADIO -> banner.svg
utils/banner-svg.py "TRACKER/MUSIC" -o trackers.svg
utils/banner-svg.py "ZX/SPECTRUM" -o zx.svg
utils/banner-svg.py --transparent -o banner-transparent.svg
utils/banner-svg.py --help
```

| Аргумент | Что значит |
|---|---|
| `text` | Строки баннера через `/`, по умолчанию `COSMIC/RADIO`. Буквы переводятся в верхний регистр. |
| `-o`, `--output` | Куда писать, по умолчанию `banner.svg` в текущем каталоге. |
| `--font` | Файл с глифами баннера, по умолчанию `sitegen/src/banner.rs`. |
| `-t`, `--transparent` | Прозрачный фон вместо чёрного. |

Доступны только буквы шрифта баннера: `A C D E F I K L M O P R S T U X Z` и пробел.
На любом другом символе скрипт останавливается с ошибкой и называет этот символ. Чтобы
добавить букву, допишите её глиф в `glyph()` в `sitegen/src/banner.rs`.

### В README

```html
<p align="center"><img src="docs/banner.svg" alt="COSMIC RADIO" width="720"></p>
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
