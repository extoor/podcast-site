# utils

**English** | [Українська](README.uk.md) | [Русский](README.ru.md)

Small helper scripts for the project. They are not part of the site build.

## banner-svg.py: the site banner as SVG

Draws a banner in the pixel font of the site («COSMIC / RADIO», «TRACKER / MUSIC» and
so on) as an SVG image, for the README or anywhere else a picture is needed. It looks
like the banner on the site: bricks made of `█`, two box-drawing outlines and the
rainbow gradient.

The image is plain vector shapes with no fonts, so it shows the same everywhere,
GitHub included (an SVG in a README is shown through `<img>`, where fonts don't load).
The letters come from `sitegen/src/banner.rs`, so after a change to the banner font
the script draws the new letters.

### Requirements

Python 3.8 or later, nothing else (standard library only). macOS and Linux already
have it. On Windows, install Python from python.org and run the script as
`python utils\banner-svg.py`.

### Usage

Run it from anywhere in the repository; the font file is found relative to the script.

```sh
utils/banner-svg.py                                  # COSMIC / RADIO -> banner.svg
utils/banner-svg.py "TRACKER/MUSIC" -o trackers.svg
utils/banner-svg.py "ZX/SPECTRUM" -o zx.svg
utils/banner-svg.py --transparent -o banner-transparent.svg
utils/banner-svg.py --help
```

| Argument | Meaning |
|---|---|
| `text` | Banner lines separated by `/`, default `COSMIC/RADIO`. Letters are made upper case. |
| `-o`, `--output` | Output file, default `banner.svg` in the current directory. |
| `--font` | The file with the banner glyphs, default `sitegen/src/banner.rs`. |
| `-t`, `--transparent` | Transparent background instead of the black one. |

Only the letters of the banner font are available: `A C D E F I K L M O P R S T U X Z`
and the space. For any other character the script stops with an error naming it. To add
a letter, add its glyph to `glyph()` in `sitegen/src/banner.rs`.

### In a README

```html
<p align="center"><img src="docs/banner.svg" alt="COSMIC RADIO" width="720"></p>
```

By default the picture has a black background with rounded corners, so it looks the
same in the light and the dark GitHub theme. With `--transparent` it takes the page's
background: fine on a dark one, but on a white one the yellow and light-green letters
are pale. `width` scales it without any loss of quality.

The project READMEs show the transparent banner and switch to the black one only for
the light theme (`<source media="(prefers-color-scheme: light)">`): Forgejo drops
`<source>` from the page, so whatever is in `<img>` is what it shows.

To look at the result as a PNG (needs `librsvg`: `apt install librsvg2-bin`,
`brew install librsvg`):

```sh
rsvg-convert -z 2 banner.svg -o banner.png
```
