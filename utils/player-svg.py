#!/usr/bin/env python3
"""Render a text-mode drawing of the player (web/textplayer/player.txt) as an SVG.

The README used to show the drawing as a code block, and its right edge drifted wherever
the reader's monospace font lacked some of its characters (block elements, arrows, the
ellipsis): the browser takes those from another font, with another width. Here every
character sits in its own grid cell, so the picture is the same everywhere:

- the frame (╔═╗║╟─╢╚╝) and the bars (█ ░) are drawn as lines and rectangles;
- every other character is a separate glyph centred in its cell, in bold, as in the player;
- the top border is made here, as the player makes it: the title "Browser Player v<VERSION>"
  (VERSION read from web/textplayer/textplayer.js) centred, "[⚙]" on the left, "[↗][▼][×]" on the right;
- under the progress line comes the LED spectrum analyzer of the player: 23 bars of thin
  segments with held peaks, in the Rainbow theme (sample levels, the same every run);
- the picture is the window alone, as in the player (the frame with padding around it), with
  nothing outside it; --palette picks the colours: "window" (the player's grey window, the
  default), "midnight" (the player's Midnight look, opaque: an image has nothing to blur) or
  "page" (no background, colours that read on a white page and on GitHub's dark one).

GitHub shows an SVG through <img>, where web fonts don't load: the text uses the player's
font stack, and any monospace font that has the glyph works. Python 3 standard library only.

    utils/player-svg.py                         # web/textplayer/player.txt -> player.svg
    utils/player-svg.py --check                 # exit 1 if player.svg is out of date (CI)
    utils/player-svg.py drawing.txt -o drawing.svg --no-spectrum
"""
import argparse
import re
import sys
from pathlib import Path
from xml.sax.saxutils import escape

CW, RH = 8.4, 18.0  # cell width (0.6em of 14px) and row height
FONT_SIZE = 14
PAD_X, PAD_Y = CW, RH / 2  # the window's padding: 1ch and half a line
D = 1.6  # half the gap between the strokes of a double line
STROKE = 1.2
FONT = "'DejaVu Sans Mono', Menlo, Consolas, 'Liberation Mono', monospace"
# Colours: "window" is the player's own (--tp-* in textplayer.js): a grey window, white
# frame, blue labels, yellow values; "midnight" is its Midnight look (.tp-look-midnight),
# here opaque, the edge's translucent colour over it;
# "page" has no background and reads on a white page and on GitHub's dark one alike.
PALETTES = {
    "midnight": dict(BG="#120a24", LABEL="#8ab4ff", VALUE="#ffd23f", FRAME="#4f2a8c", TITLE_BG="#4f2a8c",
                     TITLE="#0b0d14", HELP="#9aa0aa"),
    "page": dict(BG=None, LABEL="#36c", VALUE="#b8860b", FRAME="#888", TITLE_BG="#888", TITLE="#fff",
                 HELP="#808080"),
    "window": dict(BG="#aaa", LABEL="#00a", VALUE="#ff5", FRAME="#fff", TITLE_BG="#fff", TITLE="#555",
                   HELP="#000"),
}
BG = LABEL = VALUE = FRAME = TITLE_BG = TITLE = HELP = None


def use_palette(name):
    globals().update(PALETTES[name])


use_palette("window")
BOX = set("╔═╗║╟─╢╚╝")
LABEL_RE = re.compile(r"[A-Z][a-z]+:")
VERSION_RE = re.compile(r'^  const VERSION = "(\d+\.\d+\.\d+)";$', re.M)  # the line CI reads too

# The analyzer, as textplayer.js draws it: spectrumRows thin lines of 0.42em, a gap of
# 0.05em above and 0.35em below; a segment is "▂▂" (two cells, a quarter of a cell high,
# at the bottom of its line), bars one cell apart; row t (from the bottom) is coloured
# by the theme at t/rows.
SPEC_ROWS = 18
SPEC_LINE, SPEC_GAP_TOP, SPEC_GAP_BOTTOM = 0.42 * FONT_SIZE, 0.05 * FONT_SIZE, 0.35 * FONT_SIZE
SPEC_SEG = 0.29 * FONT_SIZE  # the height of "▂" in the player's font
SPEC_H = SPEC_GAP_TOP + SPEC_ROWS * SPEC_LINE + SPEC_GAP_BOTTOM
# sample levels and held peaks (0..SPEC_ROWS) of the 23 bands: loud bass, falling highs
LEVELS = [14, 16, 15, 12, 13, 11, 9, 10, 12, 9, 8, 9, 7, 8, 6, 7, 5, 6, 4, 4, 3, 2, 1]
PEAKS = [17, 18, 17, 15, 14, 13, 12, 12, 13, 11, 10, 10, 9, 9, 8, 8, 7, 7, 6, 5, 5, 3, 2]


def num(v):
    """A coordinate for the SVG: two decimals at most, no trailing zeros."""
    return f"{v:.2f}".rstrip("0").rstrip(".")


def rainbow(f):
    """The Rainbow theme of the analyzer: violet at the bottom, red at the top."""
    return f"hsl({round(270 * (1 - f))},90%,45%)"


def box_lines(ch, x, y, rh=RH):
    """Line segments (x1, y1, x2, y2) of a box-drawing character in the cell at x, y."""
    l, r, t, b = x, x + CW, y, y + rh
    cx, cy = x + CW / 2, y + rh / 2
    h = lambda yy, x1=l, x2=r: (x1, yy, x2, yy)
    v = lambda xx, y1=t, y2=b: (xx, y1, xx, y2)
    return {
        "═": [h(cy - D), h(cy + D)],
        "─": [h(cy)],
        "║": [v(cx - D), v(cx + D)],
        "╟": [v(cx - D), v(cx + D), h(cy, cx + D, r)],
        "╢": [v(cx - D), v(cx + D), h(cy, l, cx - D)],
        "╔": [h(cy - D, cx - D, r), v(cx - D, cy - D, b), h(cy + D, cx + D, r), v(cx + D, cy + D, b)],
        "╗": [h(cy - D, l, cx + D), v(cx + D, cy - D, b), h(cy + D, l, cx - D), v(cx - D, cy + D, b)],
        "╚": [v(cx - D, t, cy + D), h(cy + D, cx - D, r), v(cx + D, t, cy - D), h(cy - D, cx + D, r)],
        "╝": [v(cx + D, t, cy + D), h(cy + D, l, cx + D), v(cx - D, t, cy - D), h(cy - D, l, cx - D)],
    }[ch]


def top_border(width, version):
    """The top border as the player draws it: "╔═[⚙]" on the left, the title centred, "[↗][▼][×]═╗" on the right."""
    w = width - 2
    title = f" Browser Player v{version} "
    left = max(5, min((w - len(title)) // 2, w - len(title) - 11))
    return "╔═[⚙]" + "═" * (left - 4) + title + "═" * (w - left - len(title) - 10) + "[↗][▼][×]═╗", left + 1, len(title)


def colours(row, kind):
    """Colour of every character of a row: frame, label, value, progress line or key help."""
    out = [FRAME if c in BOX else VALUE for c in row]
    if kind == "border":
        return [FRAME] * len(row)
    if kind == "progress":  # "▶ 00:25 ░░░… 59:59": all of it in the label colour
        return [FRAME if c in BOX else LABEL for c in row]
    if kind == "help":  # the keys in black, the " | " between them in the frame colour
        return [FRAME if c in BOX or c == "|" else HELP for c in row]
    for m in LABEL_RE.finditer(row):
        for i in range(m.start(), m.end()):
            out[i] = LABEL
    return out


def kind_of(n, row, rows):
    if n == 0 or n == len(rows) - 1 or row.lstrip().startswith("╟"):
        return "border"
    if "►" in row or "▶" in row or "║ ║ " in row[:4]:
        return "progress"
    if "Spc:" in row:
        return "help"
    return "text"


def spectrum(x0, y0, cols):
    """Rectangles of the LED spectrum between the frame's columns, its top at y0."""
    rects = []
    bands = (cols - 1) // 3
    for b in range(bands):
        level, peak = LEVELS[b % len(LEVELS)], PEAKS[b % len(PEAKS)]
        x = x0 + (1 + 3 * b) * CW
        for t in range(1, SPEC_ROWS + 1):
            if level >= t or (peak == t and peak > level):
                y = y0 + SPEC_GAP_TOP + (SPEC_ROWS - t + 1) * SPEC_LINE - SPEC_SEG
                rects.append((x, y, 2 * CW, SPEC_SEG, rainbow(t / SPEC_ROWS)))
    return rects


def render(rows, version, with_spectrum=True):
    width = len(rows[0])
    rows = list(rows)
    title_at = None
    if version:
        rows[0], left, n = top_border(width, version)
        title_at = (left, left + n)
    heights = [RH] * len(rows)
    lines, rects, glyphs = [], [], []
    y = PAD_Y
    for n, row in enumerate(rows):
        kind = kind_of(n, row, rows)
        cols = colours(row, kind)
        if n == 0:  # the title's background
            if title_at:
                a, b = title_at
            else:
                idx = [i for i, c in enumerate(row) if c not in BOX]
                a, b = (idx[0], idx[-1] + 1) if idx else (0, 0)
            if b > a:
                rects.append((PAD_X + a * CW, y + 1, (b - a) * CW, RH - 2, TITLE_BG))
            for i in range(len(row)):
                if title_at and a <= i < b:
                    cols[i] = TITLE
        for i, c in enumerate(row):
            x = PAD_X + i * CW
            if c in BOX:
                lines += box_lines(c, x, y)
            elif c == "█":
                rects.append((x, y + 2, CW, RH - 4, LABEL))
            elif c == "░":  # light shade: a dot pattern, like the glyph
                rects.append((x, y + 2, CW, RH - 4, "url(#shade)"))
            elif c != " ":
                glyphs.append((x + CW / 2, y + RH * 0.73, c, cols[i]))
        y += heights[n]
        if with_spectrum and kind == "progress":  # the analyzer under the progress line
            lines += box_lines("║", PAD_X, y, SPEC_H) + box_lines("║", PAD_X + (width - 1) * CW, y, SPEC_H)
            rects += spectrum(PAD_X + CW, y, width - 2)
            y += SPEC_H
    # the picture is the player's window and nothing else: its background (with the padding
    # around the frame, as in the player) fills the whole picture; around it is the page
    w, h = num(width * CW + 2 * PAD_X), num(y + PAD_Y)
    out = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" '
           f'role="img" aria-label="Browser Player">',
           f'<defs><pattern id="shade" width="2.8" height="2.8" patternUnits="userSpaceOnUse">'
           f'<rect width="1.4" height="1.4" fill="{LABEL}"/></pattern></defs>',
           *([f'<rect width="{w}" height="{h}" fill="{BG}"/>'] if BG else [])]
    out += [f'<rect x="{num(x)}" y="{num(y)}" width="{num(rw)}" height="{num(rh)}" fill="{f}"/>'
            for x, y, rw, rh, f in rects]
    path = "".join(f"M{num(x1)} {num(y1)}H{num(x2)}" if y1 == y2 else f"M{num(x1)} {num(y1)}V{num(y2)}"
                   for x1, y1, x2, y2 in lines)
    out.append(f'<path d="{path}" stroke="{FRAME}" stroke-width="{STROKE}" fill="none"/>')
    out.append(f'<g font-family="{FONT}" font-size="{FONT_SIZE}" font-weight="bold" text-anchor="middle">')
    by_colour = {}
    for x, y, c, col in glyphs:
        if c == "⚙":  # as text, not a colour emoji (U+FE0E): a text of its own, the x's of a
            # line's text go one per character
            out.append(f'<text fill="{col}" y="{num(y)}" x="{num(x)}">⚙\ufe0e</text>')
            continue
        by_colour.setdefault((col, y), []).append((x, c))
    for (col, y), items in by_colour.items():
        xs = " ".join(num(x) for x, _ in items)
        text = escape("".join(c for _, c in items))
        out.append(f'<text fill="{col}" y="{num(y)}" x="{xs}">{text}</text>')
    out.append("</g></svg>")
    return "\n".join(out) + "\n"


def main():
    root = Path(__file__).resolve().parent.parent
    p = argparse.ArgumentParser(description="Рисунок плеера в SVG: каждый символ в своей клетке, рамки и полосы — линиями.")
    p.add_argument("input", nargs="?", default=root / "web/textplayer/player.txt", type=Path,
                   help="текстовый рисунок (по умолчанию web/textplayer/player.txt)")
    p.add_argument("-o", "--output", type=Path, help="куда писать (по умолчанию рядом, .svg)")
    p.add_argument("--version", help="версия в заголовке (по умолчанию VERSION из web/textplayer/textplayer.js); "
                                     "пустая строка — оставить верхнюю рамку рисунка как есть")
    p.add_argument("--no-spectrum", action="store_true", help="без анализатора под строкой прогресса")
    p.add_argument("--palette", choices=sorted(PALETTES), default="window",
                   help="цвета: window — серое окно плеера (по умолчанию), night — его ночной вид, "
                        "page — без фона, для белой и тёмной страницы")
    p.add_argument("--check", action="store_true", help="ничего не писать; код 1, если файл SVG устарел")
    a = p.parse_args()
    if not a.input.is_file():
        sys.exit(f"ошибка: нет файла {a.input}")
    rows = a.input.read_text(encoding="utf-8").rstrip("\n").split("\n")
    if len({len(r) for r in rows}) != 1:
        sys.exit(f"ошибка: строки рисунка разной длины: {sorted({len(r) for r in rows})}")
    version = a.version
    if version is None:
        js = root / "web/textplayer/textplayer.js"
        m = VERSION_RE.search(js.read_text(encoding="utf-8")) if js.is_file() else None
        if not m:
            sys.exit(f"ошибка: не нашёл VERSION в {js}")
        version = m.group(1)
    use_palette(a.palette)
    svg = render(rows, version, not a.no_spectrum)
    out = a.output or a.input.with_suffix(".svg")
    if a.check:
        if not out.is_file() or out.read_text(encoding="utf-8") != svg:
            sys.exit(f"ошибка: {out} устарел (v{version}): запустите utils/player-svg.py и закоммитьте результат")
        print(f"{out} в порядке (v{version})")
        return
    out.write_text(svg, encoding="utf-8")
    print(f"записан {out} (v{version})")


if __name__ == "__main__":
    main()
