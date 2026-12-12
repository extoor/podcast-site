#!/usr/bin/env node
// Flashing presets: which of the pictures utils/milkviz-test.mjs drew with --flicker flash
// more than three times a second over a quarter of the picture or more — the general and
// red flash thresholds of WCAG 2.3.1, a danger to people with photosensitive epilepsy.
// Not for production.
//
//   node utils/milkviz-test.mjs <presets> <sound> --shots <dir> --list <list> \
//       --frames 240 --fps 30 --flicker
//   node utils/milkviz-flicker.mjs <dir> [--fps 30] [--skip 30] [--all]
//
// Each <name>.flick holds, a frame after another, an 8×8 grid of relative luminance and one
// of the share of saturated red (128 float32). A change, per cell: a turn of 0.1 relative
// luminance or more with the darker side under 0.8 (red: of 0.2 or more in the share of
// saturated red). A transition of the picture: a quarter of the cells (16) or more changing
// the same way at once (within two frames); a flash is two transitions. A preset flashes when
// some second has more than 3 flashes. The first --skip frames (the preset starting) are left
// out. Prints "flashes  red-flashes  largest-area  name", the flashing ones ("!") only; --all
// prints every preset.

import fs from "node:fs";
import path from "node:path";

const args = process.argv.slice(2);
const opt = (name, def) => {
  const at = args.indexOf(name);
  return at >= 0 ? args.splice(at, 2)[1] : def;
};
const fps = Number(opt("--fps", 30));
const skip = Number(opt("--skip", 30));
const all = args.includes("--all");
const dir = args.find((a) => !a.startsWith("--"));
if (!dir || !fs.existsSync(dir)) {
  console.error("использование: milkviz-flicker.mjs <папка с .flick> [--fps 30] [--skip 30] [--all]");
  process.exit(2);
}

// the changes of a series: followed from extreme to extreme, a turn of `big` or more (its
// darker side under `dark`) is a change — [frame, +1 or -1]
function changes(series, big, dark) {
  const at = [];
  let ref = series[0], dir = 0;
  for (let i = 1; i < series.length; i++) {
    const v = series[i], d = v - ref;
    if (Math.abs(d) >= big && Math.min(v, ref) < dark) {
      const now = Math.sign(d);
      if (now !== dir) at.push([i, now]);
      dir = now;
      ref = v;
    } else if ((dir > 0 && v > ref) || (dir < 0 && v < ref)) {
      ref = v;                      // still going the same way: the extreme moves on
    }
  }
  return at;
}

// the picture's transitions: a frame where a quarter of the cells or more change the same
// way (within that frame and the one before) — the area of a flash, all at once; then the
// most transitions in any one second, and the largest share of cells changing together
function measure(cells, frames) {
  const up = new Float32Array(frames), down = new Float32Array(frames);
  for (const c of cells) {
    const seen = new Set();
    for (const [f, d] of c) for (const g of [f, f + 1]) {
      if (g >= frames || seen.has(g * 2 + (d > 0))) continue;
      seen.add(g * 2 + (d > 0));
      (d > 0 ? up : down)[g] += 1 / cells.length;
    }
  }
  const marks = [];
  let dir = 0, area = 0;
  for (let f = 0; f < frames; f++) {
    area = Math.max(area, up[f], down[f]);
    const d = up[f] >= 0.25 && up[f] >= down[f] ? 1 : down[f] >= 0.25 ? -1 : 0;
    if (d && d !== dir) { marks.push(f); dir = d; }
  }
  let most = 0;
  for (let from = 0; from < frames; from++) {
    const n = marks.filter((f) => f >= from && f < from + fps).length;
    most = Math.max(most, n);
  }
  // a flash: two transitions
  return { flashes: Math.floor(most / 2), area };
}

const rows = [];
for (const f of fs.readdirSync(dir).filter((f) => f.endsWith(".flick")).sort()) {
  const buf = fs.readFileSync(path.join(dir, f));
  const v = new Float32Array(buf.buffer, buf.byteOffset, buf.byteLength / 4);
  const frames = v.length / 128 - skip;
  if (frames < fps) continue;
  const lum = [], red = [];
  for (let c = 0; c < 64; c++) {
    const l = [], r = [];
    for (let k = skip; k < frames + skip; k++) { l.push(v[k * 128 + c]); r.push(v[k * 128 + 64 + c]); }
    lum.push(changes(l, 0.1, 0.8));
    red.push(changes(r, 0.2, Infinity));
  }
  const L = measure(lum, frames), R = measure(red, frames);
  rows.push({ name: f.replace(/\.flick$/, "").replace(/__/g, "/") + ".milk", most: L.flashes, area: L.area,
    red: R.flashes, bad: L.flashes > 3 || R.flashes > 3 });
}

rows.sort((a, b) => (b.bad - a.bad) || (Math.max(b.most, b.red) - Math.max(a.most, a.red)) || (b.area - a.area));
for (const r of rows) {
  if (!all && !r.bad) continue;
  console.log(`${r.bad ? "!" : " "} ${String(r.most).padStart(3)}  ${String(r.red).padStart(3)}  ${r.area.toFixed(2).padStart(5)}  ${r.name}`);
}
console.error(`${rows.filter((r) => r.bad).length} из ${rows.length} мигают`);
