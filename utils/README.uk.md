# utils

[English](README.md) | **Українська** | [Русский](README.ru.md)

Невеликі допоміжні скрипти проєкту. До збирання сайту вони не входять.

## banner-svg.py: банер сайту в SVG

Малює банер піксельним шрифтом сайту («COSMIC / RADIO», «TRACKER / MUSIC» та інші)
картинкою SVG: для README або будь-де, де потрібна картинка. Виглядає так само, як банер на сайті: «цеглинки» з `█`,
два контури із символів box-drawing і райдужний градієнт.

Картинка складається лише з векторних фігур, без шрифтів, тому всюди показується
однаково, зокрема на GitHub (SVG у README показується через `<img>`, а там шрифти
не завантажуються). Літери беруться з `sitegen/src/banner.rs`: якщо змінити шрифт банера,
скрипт намалює вже нові літери.

### Що потрібно

Python 3.8 або новіший, більше нічого (лише стандартна бібліотека). На macOS і в Linux
він уже є. На Windows Python ставиться з python.org, а скрипт запускається так:
`python utils\banner-svg.py`.

### Як запускати

З будь-якого місця репозиторію: файл шрифту скрипт знаходить сам, відносно себе.

```sh
utils/banner-svg.py                                  # COSMIC / RADIO -> banner.svg
utils/banner-svg.py "TRACKER/MUSIC" -o trackers.svg
utils/banner-svg.py "ZX/SPECTRUM" -o zx.svg
utils/banner-svg.py --transparent -o banner-transparent.svg
utils/banner-svg.py --help
```

| Аргумент | Що означає |
|---|---|
| `text` | Рядки банера через `/`, типово `COSMIC/RADIO`. Літери переводяться у верхній регістр. |
| `-o`, `--output` | Куди писати, типово `banner.svg` у поточному каталозі. |
| `--font` | Файл із гліфами банера, типово `sitegen/src/banner.rs`. |
| `-t`, `--transparent` | Прозоре тло замість чорного. |

Доступні лише літери шрифту банера: `A C D E F I K L M O P R S T U X Z` і пробіл.
На будь-якому іншому символі скрипт зупиняється з помилкою й називає цей символ. Щоб
додати літеру, допишіть її гліф у `glyph()` у `sitegen/src/banner.rs`.

### У README

```html
<p align="center"><img src="docs/banner.svg" alt="COSMIC RADIO" width="720"></p>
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
