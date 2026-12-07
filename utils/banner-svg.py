#!/usr/bin/env python3
"""Render the site banner as a standalone SVG (for the README and the like).

The glyphs are read from sitegen/src/banner.rs, so the picture follows the font.
Geometry follows the page CSS: a pixel is "██" (two monospace cells, 0.6em each) on a
1.2em line, so with a cell of 6 units a pixel is 12x12 (1em is 10 units). Every cell
holds one brick: the banner font's shrunken full block, its size and place read from the
font file (sitegen/fonts/dejavu-sans-mono-banner.ttf), so the gaps between the bricks
are the page's (the glyph's box in the line: half the leading above it, as browsers lay
out a 1.2em line); the two outline layers are the pixel contour
drawn through the cell centers and shifted like .ol1/.ol2; everything is painted with
the rainbow gradient from each line's left edge, as wide as the widest line (on the
site: 126ch, the width of PODCASTS).

Pure vector shapes, no fonts: GitHub shows an SVG through <img>, where fonts don't load.
Python 3 standard library only.

    utils/banner-svg.py                          # QUASAR / RADIO -> banner.svg
    utils/banner-svg.py "TRACKER/MUSIC" -o trackers.svg
    utils/banner-svg.py --transparent -o banner-transparent.svg
"""
import argparse
import re
import struct
import sys
from pathlib import Path

CH, LH = 6.0, 12.0  # cell width, line height
EM = LH / 1.2  # the font size in units
GAP = 16.0  # between the banner lines (outlines hang ~8 below)
OVERHANG = 8.0  # outline below the last line
PAD = 22.0
STROKE = 0.9
RAINBOW = ["#ff3b30", "#ff9a3c", "#fff35c", "#8dff5c", "#5cffc8", "#5cd8ff", "#3b6bff", "#1a2cff"]


def brick(font):
    """The full block's box in a cell, from the font: (x, y, width, height) in units, y
    from the top of the line."""
    b = font.read_bytes()
    tables = {}
    for i in range(struct.unpack(">H", b[4:6])[0]):
        tag, _, off, _ = struct.unpack(">4sIII", b[12 + 16 * i : 28 + 16 * i])
        tables[tag] = off
    u16 = lambda o: struct.unpack(">H", b[o : o + 2])[0]
    i16 = lambda o: struct.unpack(">h", b[o : o + 2])[0]
    head, hhea, cmap = tables[b"head"], tables[b"hhea"], tables[b"cmap"]
    upem, long_loca = u16(head + 18), i16(head + 50) == 1
    ascent, descent = i16(hhea + 4), -i16(hhea + 6)
    glyph = None
    for k in range(u16(cmap + 2)):
        st = cmap + struct.unpack(">I", b[cmap + 8 + 8 * k : cmap + 12 + 8 * k])[0]
        if u16(st) != 4:
            continue
        n = u16(st + 6) // 2
        ends, starts = st + 14, st + 16 + 2 * n
        deltas, ranges = starts + 2 * n, starts + 4 * n
        for s in range(n):
            if u16(starts + 2 * s) <= 0x2588 <= u16(ends + 2 * s):
                r = u16(ranges + 2 * s)
                g = 0x2588 if r == 0 else u16(ranges + 2 * s + r + 2 * (0x2588 - u16(starts + 2 * s)))
                glyph = (g + i16(deltas + 2 * s)) & 0xFFFF
        if glyph is not None:
            break
    if glyph is None:
        sys.exit(f"ошибка: в шрифте {font} нет символа █")
    loca = tables[b"loca"]
    at = struct.unpack(">I", b[loca + 4 * glyph : loca + 4 * glyph + 4])[0] if long_loca else 2 * u16(loca + 2 * glyph)
    g = tables[b"glyf"] + at
    x_min, y_min, x_max, y_max = i16(g + 2), i16(g + 4), i16(g + 6), i16(g + 8)
    unit = EM / upem
    half_leading = (LH - (ascent + descent) * unit) / 2
    return x_min * unit, half_leading + (ascent - y_max) * unit, (x_max - x_min) * unit, (y_max - y_min) * unit


def load_glyphs(src):
    glyphs = {}
    for m in re.finditer(r"'(.)' => \[([^\]]*)\]", src.read_text(encoding="utf-8")):
        glyphs[m.group(1)] = re.findall(r'"([.#]+)"', m.group(2))
    return glyphs


def bitmap(glyphs, text):
    rows = [[] for _ in range(8)]
    for i, c in enumerate(text):
        if c not in glyphs:
            sys.exit(f"ошибка: в шрифте баннера нет символа {c!r}")
        for row, line in zip(rows, glyphs[c]):
            if i:
                row.append(False)
            row.extend(ch == "#" for ch in line)
    return rows


def contour(bm):
    """Unit edges of the lit region on the pixel-corner grid: (horizontal, vertical)."""
    h, w = len(bm), len(bm[0])

    def px(x, y):
        return 0 <= y < h and 0 <= x < w and bm[y][x]

    hor = [(x, y) for y in range(h + 1) for x in range(w) if px(x, y - 1) != px(x, y)]
    ver = [(x, y) for y in range(h) for x in range(w + 1) if px(x - 1, y) != px(x, y)]
    return hor, ver


def runs(points):
    """Group unit edges into runs: {fixed coordinate: [(start, end), ...]}."""
    by_line = {}
    for along, fixed in points:
        by_line.setdefault(fixed, []).append(along)
    out = {}
    for fixed, starts in by_line.items():
        starts.sort()
        segs, i = [], 0
        while i < len(starts):
            j = i
            while j + 1 < len(starts) and starts[j + 1] == starts[j] + 1:
                j += 1
            segs.append((starts[i], starts[j] + 1))
            i = j + 1
        out[fixed] = segs
    return out


def outline_path(edges, dx, dy, s):
    hor, ver = edges
    d = []
    for y, segs in runs(hor).items():
        d += [f"M{dx + a * s:g} {dy + y * s:g}H{dx + b * s:g}" for a, b in segs]
    for x, segs in runs([(y, x) for x, y in ver]).items():
        d += [f"M{dx + x * s:g} {dy + a * s:g}V{dy + b * s:g}" for a, b in segs]
    return "".join(d)


def render(glyphs, lines, block, transparent=False):
    bms = [bitmap(glyphs, t) for t in lines]
    widths = [len(b[0]) * 2 * CH + CH for b in bms]  # .banner width: (--w + 1) ch
    inner_w = max(widths)
    W = inner_w + 2 * PAD
    H = sum(len(b) * LH for b in bms) + GAP * (len(bms) - 1) + 2 * PAD + OVERHANG
    title = " ".join(lines)
    defs, layers = [], []
    y = PAD
    for n, (bm, w) in enumerate(zip(bms, widths)):
        x = PAD + (inner_w - w) / 2
        stops = "".join(
            f'<stop offset="{i / (len(RAINBOW) - 1):.4g}" stop-color="{c}"/>'
            for i, c in enumerate(RAINBOW)
        )
        defs.append(
            f'<linearGradient id="g{n}" gradientUnits="userSpaceOnUse" '
            f'x1="{x:g}" y1="0" x2="{x + inner_w:g}" y2="0">{stops}</linearGradient>'
        )
        bx, by, bw, bh = (round(v, 3) for v in block)
        bricks = "".join(
            f"M{x + (2 * c + half) * CH + bx:g} {y + r * LH + by:g}h{bw:g}v{bh:g}h{-bw:g}z"
            for r, row in enumerate(bm)
            for c, lit in enumerate(row)
            if lit
            for half in (0, 1)
        )
        edges = contour(bm)
        # box-drawing lines pass through the middle of their cell, then .ol1/.ol2 shifts
        ol1 = outline_path(edges, x + CH / 2 - 0.15 * CH, y + LH / 2 - 0.2 * LH, 2 * CH)
        ol2 = outline_path(edges, x + CH / 2 + 0.25 * CH, y + LH / 2 + 0.15 * LH, 2 * CH)
        layers.append(
            f'<g stroke="url(#g{n})" stroke-width="{STROKE}" fill="none" stroke-linecap="square">'
            f'<path opacity=".55" d="{ol2}"/><path opacity=".9" d="{ol1}"/></g>\n'
            f'<path fill="url(#g{n})" d="{bricks}"/>'
        )
        y += len(bm) * LH + GAP
    return "\n".join(
        [
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W:g} {H:g}" '
            f'width="{W:g}" height="{H:g}" role="img" aria-label="{title}">',
            f"<title>{title}</title>",
            "<defs>",
            *defs,
            "</defs>",
            *([] if transparent else [f'<rect width="{W:g}" height="{H:g}" rx="10" fill="#000"/>']),
            *layers,
            "</svg>",
            "",
        ]
    )


def main():
    root = Path(__file__).resolve().parent.parent
    p = argparse.ArgumentParser(description="Баннер сайта в SVG (глифы — из sitegen/src/banner.rs).")
    p.add_argument("text", nargs="?", default="QUASAR/RADIO",
                   help="строки баннера через «/» (по умолчанию «QUASAR/RADIO»)")
    p.add_argument("-o", "--output", default="banner.svg", help="куда писать (по умолчанию banner.svg)")
    p.add_argument("--font", type=Path, default=root / "sitegen/src/banner.rs",
                   help="файл со шрифтом баннера")
    p.add_argument("--ttf", type=Path, default=root / "sitegen/fonts/dejavu-sans-mono-banner.ttf",
                   help="шрифт баннера, из которого берётся «кирпичик» (█)")
    p.add_argument("-t", "--transparent", action="store_true",
                   help="прозрачный фон вместо чёрного")
    a = p.parse_args()
    if not a.font.is_file():
        sys.exit(f"ошибка: нет файла {a.font}")
    if not a.ttf.is_file():
        sys.exit(f"ошибка: нет файла {a.ttf}")
    glyphs = load_glyphs(a.font)
    svg = render(glyphs, a.text.upper().split("/"), brick(a.ttf), a.transparent)
    Path(a.output).write_text(svg, encoding="utf-8")
    print(f"записан {a.output}")


if __name__ == "__main__":
    main()
