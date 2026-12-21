#!/usr/bin/env node
// A test page of the text player for development: every file of a folder in a list, the
// ones the player plays as links, played through the engine (audiocore) as on the site.
// Builds the engine (cargo, wasm32), serves the player straight from web/textplayer, so
// a change shows on reload; Range requests as nginx answers them. The site's fonts come
// from sitegen/fonts (the player brings none: without them the analyzer's Braille is the
// system's, hollow dots on a Mac). Not for production.
//
//   node utils/player-test.mjs [folder] [--port 8088] [--milkdrop <presets folder>]
//       [--textures <folder>] [--list <file>] [--first <preset>] [--live <radiod URL>]
//
// --milkdrop: the MilkDrop plugin too (milkviz, built here): presets of that folder (its
// starter list milkviz/presets/starter.txt names them original/… and cream/…: a folder
// with those two, as links to the unpacked sets), M in the player shows it. --textures:
// the pictures its shaders read (with index.json, as utils/milkviz-textures.sh makes
// them; by default build/milkviz-textures/set/textures if it is there): without them
// presets that draw with pictures stay black. --live: the stations of a radiod
// (http://<host>:<port>, `radiod serve`) as live links too, its streams and how each comes
// in (`<SId>.json`) passed on.

import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const args = process.argv.slice(2);
const portAt = args.indexOf("--port");
const port = portAt >= 0 ? Number(args.splice(portAt, 2)[1]) : 8088;
const mdAt = args.indexOf("--milkdrop");
const milkdrop = mdAt >= 0 ? path.resolve(args.splice(mdAt, 2)[1]) : null;
const texAt = args.indexOf("--textures");
const texDir = texAt >= 0 ? path.resolve(args.splice(texAt, 2)[1]) : path.join(root, "build/milkviz-textures/set/textures");
const textures = milkdrop && fs.existsSync(path.join(texDir, "index.json")) ? texDir : null;
// --list <file>: the plugin's presets (as milkviz/presets/starter.txt, which it is by default)
const listAt = args.indexOf("--list");
const presetList = listAt >= 0 ? path.resolve(args.splice(listAt, 2)[1]) : path.join(root, "milkviz/presets/starter.txt");
// --first <preset path in the folder>[\t<version>]: the plugin starts with it
const firstAt = args.indexOf("--first");
const first = firstAt >= 0 ? args.splice(firstAt, 2)[1] : null;
// --live <radiod URL>: its stations listed (asked once, at the start) and streamed on
const liveAt = args.indexOf("--live");
const radiod = liveAt >= 0 ? args.splice(liveAt, 2)[1].replace(/\/$/, "") : null;
const stations = radiod
  ? (await (await fetch(`${radiod}/stations`)).json()).stations.filter((s) => s.dab_plus && /^[0-9A-F]{4,8}$/.test(s.id))
  : [];
const dir = path.resolve(args[0] || path.join(root, "build/test-media"));
if (!fs.existsSync(dir)) {
  console.error(`Нет папки ${dir}: укажите папку с файлами первым аргументом.`);
  process.exit(1);
}

console.log("Сборка движка (audiocore, wasm32)...");
const built = spawnSync("cargo", ["build", "--release", "-p", "audiocore", "--target", "wasm32-unknown-unknown"],
  { cwd: root, stdio: "inherit" });
if (built.status !== 0) process.exit(built.status || 1);
const wasm = path.join(root, "target/wasm32-unknown-unknown/release/audiocore.wasm");
if (milkdrop) {
  console.log("Сборка плагина (milkviz, wasm32)...");
  const mv = spawnSync("cargo", ["build", "--release", "-p", "milkviz", "--target", "wasm32-unknown-unknown"],
    { cwd: root, stdio: "inherit" });
  if (mv.status !== 0) process.exit(mv.status || 1);
}
const plugins = milkdrop ? { milkdrop: { script: "/milkviz.js", wasm: "/milkviz.wasm", presets: "/milkdrop/presets/",
  list: "/milkdrop/starter.txt", textures: textures ? "/milkdrop/textures/" : null,
  first: first || null } } : null;

// what the player plays (textplayer.js: MP3, FLAC, WAV, DSD, Ogg, AAC and the engine's modules)
const PLAYABLE = /\.(mp3|flac|wav|dsf|dff|ogg|oga|opus|aac|m4a|m4b|mp4|mod|xm|s3m|it|pt3|ts|pt2|pt1|stc|stp|st3|sqt|asc|psg|ay|ym|vtx|ayc|st1|as0|tfc|saa|vgm|vgz|mid|midi|kar)$/i;
const TYPES = { html: "text/html; charset=utf-8", js: "text/javascript", wasm: "application/wasm", mp3: "audio/mpeg",
  css: "text/css", woff2: "font/woff2", ttf: "font/ttf" };
const fontsDir = path.join(root, "sitegen/fonts");
// SoundFonts for MIDI: build/soundfonts/*.sf2 (not in git: see utils/README.md), the
// player asks for their parts by Range
const sfDir = path.join(root, "build/soundfonts");
const soundfonts = () => (fs.existsSync(sfDir) ? fs.readdirSync(sfDir).filter((n) => /\.sf2$/i.test(n)).sort() : [])
  .map((n) => ({ id: n.replace(/\.sf2$/i, ""), name: n.replace(/\.sf2$/i, ""), url: `/soundfonts/${encodeURIComponent(n)}` }));
// sitegen's stylesheet: `url(<name>)` is a file of sitegen/fonts (.woff2, or .ttf)
const fontsCss = () => fs.readFileSync(path.join(fontsDir, "fonts.css"), "utf8").replace(/url\(([\w-]+)\)/g,
  (_, n) => `url(/fonts/${fs.existsSync(path.join(fontsDir, `${n}.woff2`)) ? `${n}.woff2` : `${n}.ttf`})`);

const esc = (s) => s.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`);
const size = (n) => (n >= 1 << 20 ? `${(n / (1 << 20)).toFixed(1)} MB` : `${Math.ceil(n / 1024)} KB`);

function page() {
  const names = fs.readdirSync(dir).filter((n) => fs.statSync(path.join(dir, n)).isFile()).sort();
  const rows = names.map((n) => {
    const s = size(fs.statSync(path.join(dir, n)).size).padStart(9);
    return PLAYABLE.test(n)
      ? `<li><a href="/files/${encodeURIComponent(n)}">${esc(n)}</a>${s}`
      : `<li class="no">${esc(n)}${s}  (not played yet)`;
  }).join("\n") + stations.map((st) =>
    `\n<li><a href="/live/${st.id}.loas" data-title="${esc(st.label || st.id)}">${esc(st.label || st.id)}</a>  (live)`).join("");
  return `<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>player test</title>
<link rel="stylesheet" href="/fonts.css">
<style>
  /* the player's font, as on the site */
  :root { --tp-font: "DejaVu Sans Mono", Menlo, Consolas, "Liberation Mono", "JetBrains Mono", "JetBrains Mono Box", monospace; }
  body { background: #000; color: #bbb; font: 16px/1.5 monospace; margin: 2rem; }
  a { color: #5cf; } li.no { color: #666; } li.playing a { color: #ff5; }
  ul { list-style: none; padding: 0; white-space: pre; }
</style>
<h1>player test</h1>
<p>${esc(dir)} · textplayer from web/textplayer · audiocore built just now</p>
<ul>
${rows}
</ul>
<script src="/textplayer.js"></script>
<script>
  // the help's language from the address's #: /#ru, /#uk (default: English)
  TextPlayer.attach({ links: "li a", lang: location.hash.slice(1), engine: { wasm: "/audiocore.wasm", worklet: "/worklet.js", soundfonts: ${JSON.stringify(soundfonts())} },
    plugins: ${JSON.stringify(plugins)} });
</script>`;
}

function send(req, res, file, type) {
  const total = fs.statSync(file).size;
  const head = { "Content-Type": type || "application/octet-stream", "Accept-Ranges": "bytes", "Cache-Control": "no-store" };
  const m = /^bytes=(\d+)-(\d*)$/.exec(req.headers.range || "");
  if (!m) {
    res.writeHead(200, { ...head, "Content-Length": total });
    fs.createReadStream(file).pipe(res);
    return;
  }
  const from = Number(m[1]), to = Math.min(total - 1, m[2] ? Number(m[2]) : total - 1);
  if (from >= total) {
    res.writeHead(416, { "Content-Range": `bytes */${total}` });
    res.end();
    return;
  }
  res.writeHead(206, { ...head, "Content-Range": `bytes ${from}-${to}/${total}`, "Content-Length": to - from + 1 });
  fs.createReadStream(file, { start: from, end: to }).pipe(res);
}

http.createServer((req, res) => {
  const p = decodeURIComponent(new URL(req.url, "http://x").pathname);
  if (p === "/") {
    res.writeHead(200, { "Content-Type": TYPES.html, "Cache-Control": "no-store" });
    res.end(page());
  } else if (p === "/fonts.css") {
    res.writeHead(200, { "Content-Type": TYPES.css, "Cache-Control": "no-store" });
    res.end(fontsCss());
  } else if (/^\/fonts\/[\w-]+\.(woff2|ttf)$/.test(p) && fs.existsSync(path.join(fontsDir, p.slice(7)))) {
    send(req, res, path.join(fontsDir, p.slice(7)), TYPES[p.split(".").pop()]);
  } else if (p === "/textplayer.js" || p === "/worklet.js") {
    send(req, res, path.join(root, "web/textplayer", p), TYPES.js);
  } else if (p.startsWith("/soundfonts/") && /^[\w.-]+\.sf2$/i.test(p.slice(12)) && fs.existsSync(path.join(sfDir, p.slice(12)))) {
    send(req, res, path.join(sfDir, p.slice(12)));
  } else if (milkdrop && p === "/milkviz.js") {
    send(req, res, path.join(root, "web/milkviz/milkviz.js"), TYPES.js);
  } else if (milkdrop && p === "/milkviz.wasm") {
    send(req, res, path.join(root, "target/wasm32-unknown-unknown/release/milkviz.wasm"), TYPES.wasm);
  } else if (milkdrop && p === "/milkdrop/starter.txt") {
    send(req, res, presetList, "text/plain; charset=utf-8");
  } else if (milkdrop && p.startsWith("/milkdrop/presets/") && /\.milk$/i.test(p)
      && path.resolve(milkdrop, p.slice(18)).startsWith(milkdrop + path.sep) && fs.existsSync(path.resolve(milkdrop, p.slice(18)))) {
    send(req, res, path.resolve(milkdrop, p.slice(18)), "text/plain; charset=utf-8");
  } else if (textures && p.startsWith("/milkdrop/textures/") && /^[\w.-]+\.(png|jpe?g|json)$/i.test(p.slice(19))
      && fs.existsSync(path.join(textures, p.slice(19)))) {
    const ext = p.split(".").pop().toLowerCase();
    send(req, res, path.join(textures, p.slice(19)), ext === "png" ? "image/png" : ext === "json" ? "application/json" : "image/jpeg");
  } else if (radiod && /^\/live\/[0-9A-F]{4,8}\.json$/.test(p)) {
    // how it comes in (the player's signal bars): radiod's answer as it is
    http.get(`${radiod}/stations/${p.slice(6)}`, (r) => {
      res.writeHead(r.statusCode, { "Content-Type": "application/json", "Cache-Control": "no-store" });
      r.pipe(res);
    }).on("error", () => { res.writeHead(502); res.end(); });
  } else if (radiod && /^\/live\/[0-9A-F]{4,8}\.loas$/.test(p)) {
    // a station: radiod's stream as it comes, until the page lets it go
    const up = http.get(`${radiod}/stations/${p.slice(6)}`, (r) => {
      res.writeHead(r.statusCode, { "Content-Type": "audio/aac", "Cache-Control": "no-store" });
      r.pipe(res);
    });
    up.on("error", () => { if (!res.headersSent) res.writeHead(502); res.end(); });
    res.on("close", () => up.destroy());
  } else if (p === "/audiocore.wasm") {
    send(req, res, wasm, TYPES.wasm);
  } else if (p.startsWith("/files/") && !p.slice(7).includes("/") && fs.existsSync(path.join(dir, p.slice(7)))) {
    const name = p.slice(7);
    send(req, res, path.join(dir, name), TYPES[name.split(".").pop().toLowerCase()]);
  } else {
    res.writeHead(404);
    res.end();
  }
}).listen(port, () => console.log(`Тестовая страница плеера: http://localhost:${port}/ (папка ${dir})`));
