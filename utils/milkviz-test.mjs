#!/usr/bin/env node
// A test page of the MilkDrop visualizer (milkviz) for development: a preset played on a
// sound file. The sound is not played but read: frame n takes the 576 samples before
// n / 60 s, so the pictures are the same each run (and comparable with a reference
// renderer fed the same way). Builds the engine (cargo, wasm32), serves web/milkviz as is.
// Not for production.
//
//   node utils/milkviz-test.mjs <presets folder> <sound file> [--port 8097] [--host 127.0.0.1]
//       [--textures <folder>]   pictures for the shaders (with index.json, as
//                               utils/milkviz-textures.sh makes them)
//     then open http://127.0.0.1:8097/ — the list of presets; a preset plays at
//       /#<preset path in the folder>, ← → the previous and next one, Esc the list
//       (#…&frames=300: stop after 300 frames; without it, plays on, a frame per refresh)
//     http://127.0.0.1:8097/plugin — the whole plugin (MilkViz.attach): presets of a list
//       (--starter <file>, by default milkviz/presets/starter.txt) in turn, its settings
//       and their menu (M, or a click on the picture), the sound read as it plays
//   node utils/milkviz-test.mjs <presets folder> <sound file> --shots <out-dir>
//       [--list <file of preset paths>] [--frames 300] [--profile projectm] [--fps 30]
//       [--flicker] [--size 128]
//     a picture of the last frame of each preset (headless Chromium, $CHROMIUM); with
//     --profile, drawn as that profile draws it (milkdrop by default); --fps: the time
//     steps of a plugin drawing that many frames a second (60); --size: the canvas's
//     pixels (512; the picture stays 512 on the page); --flicker: next to each
//     picture <name>.flick, each frame's 8×8 grid of relative luminance then of the share
//     of saturated red (128 little-endian float32 a frame), for utils/milkviz-flicker.mjs.

import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import { spawn, spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const args = process.argv.slice(2);
const opt = (name, def) => {
  const at = args.indexOf(name);
  return at >= 0 ? args.splice(at, 2)[1] : def;
};
const port = Number(opt("--port", 8097));
const host = opt("--host", "127.0.0.1");
const shots = opt("--shots", null);
const list = opt("--list", null);
const textures = opt("--textures", null);
const frames = Number(opt("--frames", 300));
const profile = opt("--profile", "milkdrop");
const shotFps = Number(opt("--fps", 60));
const shotSize = Number(opt("--size", 0));
const flicker = args.includes("--flicker") ? (args.splice(args.indexOf("--flicker"), 1), true) : false;
const starter = path.resolve(opt("--starter", path.join(root, "milkviz/presets/starter.txt")));
const [presets, sound] = args.map((a) => path.resolve(a));
if (!presets || !sound || !fs.existsSync(presets) || !fs.existsSync(sound)) {
  console.error("использование: milkviz-test.mjs <папка пресетов> <звуковой файл> [--port N] [--shots папка]");
  process.exit(2);
}

console.log("Сборка движка (milkviz, wasm32)...");
const built = spawnSync("cargo", ["build", "--release", "-p", "milkviz", "--target", "wasm32-unknown-unknown"],
  { cwd: root, stdio: "inherit" });
if (built.status !== 0) process.exit(built.status || 1);
const wasm = path.join(root, "target/wasm32-unknown-unknown/release/milkviz.wasm");

const page = `<!DOCTYPE html>
<html><head><meta charset="utf-8"><title>milkviz</title>
<style>body{margin:0;background:#000;color:#aaa;font:12px monospace}canvas{display:block;width:512px;height:512px}
a{color:#8cf;display:block;text-decoration:none;padding:1px 8px}a:hover,a:focus{background:#234}
input{margin:8px;width:480px;background:#111;color:#ddd;border:1px solid #444;font:inherit;padding:4px}
#s{white-space:nowrap;overflow:hidden;text-overflow:ellipsis;width:512px}</style>
</head><body><canvas id="c" width="512" height="512"></canvas><div id="s"></div>
<script src="/milkviz.js"></script>
<script>
(async () => {
  const status = document.getElementById("s");
  addEventListener("hashchange", () => location.reload());
  const names = await (await fetch("/list")).json();
  if (!location.hash.slice(1)) {
    // no preset: the list of them, with a filter
    document.getElementById("c").remove();
    const filter = document.createElement("input");
    filter.placeholder = names.length + " пресетов — фильтр";
    const box = document.createElement("div");
    const draw = () => {
      const words = filter.value.toLowerCase().split(/\s+/).filter(Boolean);
      box.replaceChildren(...names.filter((n) => words.every((w) => n.toLowerCase().includes(w))).slice(0, 500)
        .map((n) => Object.assign(document.createElement("a"), { href: "#" + encodeURIComponent(n), textContent: n })));
    };
    filter.oninput = draw;
    document.body.prepend(filter, box);
    draw();
    filter.focus();
    return;
  }
  try {
    // split first: a preset's name may hold "&" (encoded in the hash)
    const hash = location.hash.slice(1).split("&").map(decodeURIComponent);
    const preset = hash[0];
    const stop = Number((hash.find((h) => h.startsWith("frames=")) || "").slice(7)) || 0;
    // fps=30: the time steps of a plugin drawing 30 frames a second (60 by default);
    // flicker=1: each frame's 8×8 grid of relative luminance and red share kept (window.flicker)
    const fps = Number((hash.find((h) => h.startsWith("fps=")) || "").slice(4)) || 60;
    const flick = hash.includes("flicker=1") ? [] : null;
    // size=128: the canvas's pixels (512 by default; a measure needs fewer, and is faster)
    const size = Number((hash.find((h) => h.startsWith("size=")) || "").slice(5)) || 0;
    if (size) Object.assign(document.getElementById("c"), { width: size, height: size });
    addEventListener("keydown", (e) => {
      const at = names.indexOf(preset);
      const go = (n) => { location.hash = n ? encodeURIComponent(n) : ""; };
      if (e.key === "ArrowRight") go(names[(at + 1) % names.length]);
      if (e.key === "ArrowLeft") go(names[(at - 1 + names.length) % names.length]);
      if (e.key === "Escape") go("");
    });
    const viz = await MilkViz.create(document.getElementById("c"), { wasm: "/milkviz.wasm", seed: 1,
      textures: ${textures ? '"/textures/"' : "null"}, profile: ${JSON.stringify(profile)} });
    const got = await fetch("/preset/" + encodeURIComponent(preset));
    if (!got.ok) throw new Error("пресет не найден: " + preset);
    const text = await got.arrayBuffer();
    await viz.load(text);
    window.picked = viz.picked();
    const ctx = new OfflineAudioContext(2, 1, 44100);
    const audio = await ctx.decodeAudioData(await (await fetch("/sound")).arrayBuffer());
    const L = audio.getChannelData(0), R = audio.getChannelData(audio.numberOfChannels > 1 ? 1 : 0);
    const rate = audio.sampleRate;
    let n = 0;
    const gl = viz.gl, px = flick && new Uint8Array(gl.drawingBufferWidth * gl.drawingBufferHeight * 4);
    const lin = (c) => { c /= 255; return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; };
    const LIN = Array.from({ length: 256 }, (_, c) => lin(c));
    // the frame just drawn, read back before the browser shows it: per cell of an 8×8 grid
    // its mean relative luminance (WCAG) and the share of saturated red (R / (R+G+B) ≥ 0.8)
    const grid = () => {
      const w = gl.drawingBufferWidth, h = gl.drawingBufferHeight;
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px);
      const lum = new Float32Array(64), red = new Float32Array(64), cnt = new Float32Array(64);
      for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
        const i = (y * w + x) * 4, c = (Math.floor(y * 8 / h)) * 8 + Math.floor(x * 8 / w);
        const r = px[i], g = px[i + 1], b = px[i + 2];
        lum[c] += 0.2126 * LIN[r] + 0.7152 * LIN[g] + 0.0722 * LIN[b];
        if (r + g + b > 0 && r / (r + g + b) >= 0.8) red[c]++;
        cnt[c]++;
      }
      for (let c = 0; c < 64; c++) { lum[c] /= cnt[c]; red[c] /= cnt[c]; }
      flick.push(...lum, ...red);
    };
    const frame = () => {
      const t = n / fps;
      const end = Math.max(576, Math.min(L.length, Math.round(t * rate)));
      viz.render(t, L.subarray(end - 576, end), R.subarray(end - 576, end));
      if (flick) grid();
      n++;
      status.textContent = preset + " — кадр " + n + "   (← → другой пресет, Esc — список)";
    };
    // exactly stop frames, ten at a time (the page stays responsive), then "done"
    const batch = () => {
      for (let k = 0; k < 10 && n < stop; k++) frame();
      if (n >= stop) { if (flick) window.flicker = flick; document.title = "done"; }
      else setTimeout(batch, 0);
    };
    const live = () => { frame(); requestAnimationFrame(live); };
    stop ? setTimeout(batch, 0) : requestAnimationFrame(live);
  } catch (e) {
    status.textContent = "ошибка: " + e.message;
    document.title = "error: " + e.message;
  }
})();
</script></body></html>`;

// the plugin as a page shows it: presets of the starter list, the sound read as it plays
const plugin = `<!DOCTYPE html>
<html lang="ru"><head><meta charset="utf-8"><title>milkviz plugin</title>
<style>body{margin:0;background:#000;color:#aaa;font:12px monospace}
canvas{display:block;width:512px;height:512px;outline:none}</style>
</head><body><canvas id="c"></canvas>
<script src="/milkviz.js"></script>
<script>
(async () => {
  const canvas = document.getElementById("c");
  const viz = await MilkViz.attach(canvas, { wasm: "/milkviz.wasm", presets: "/preset/", list: "/starter",
    textures: ${textures ? '"/textures/"' : "null"}, lang: "ru", storage: "milkviz-test", seed: 1 });
  const ctx = new OfflineAudioContext(2, 1, 44100);
  const audio = await ctx.decodeAudioData(await (await fetch("/sound")).arrayBuffer());
  const L = audio.getChannelData(0), R = audio.getChannelData(audio.numberOfChannels > 1 ? 1 : 0);
  const rate = audio.sampleRate;
  window.viz = viz;
  const tick = (ms) => {
    const t = ms / 1000;
    const end = Math.max(576, Math.round(t * rate) % L.length);
    viz.frame(t, L.subarray(end - 576, end), R.subarray(end - 576, end));
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
  canvas.focus();
})();
</script></body></html>`;

// every preset in the folder, as paths in it
const all = () => {
  const out = [];
  const walk = (dir) => {
    for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
      if (e.name.startsWith(".")) continue;
      const p = path.join(dir, e.name);
      if (e.isDirectory()) walk(p);
      else if (/\.milk$/i.test(e.name)) out.push(path.relative(presets, p));
    }
  };
  walk(presets);
  return out.sort();
};

const server = http.createServer((req, res) => {
  const url = decodeURIComponent(new URL(req.url, "http://x").pathname);
  const send = (type, body) => { res.writeHead(200, { "Content-Type": type }); res.end(body); };
  if (url === "/") return send("text/html; charset=utf-8", page);
  if (url === "/plugin") return send("text/html; charset=utf-8", plugin);
  if (url === "/starter") return send("text/plain; charset=utf-8", fs.readFileSync(starter));
  if (url === "/milkviz.js") return send("text/javascript", fs.readFileSync(path.join(root, "web/milkviz/milkviz.js")));
  if (url === "/milkviz.wasm") return send("application/wasm", fs.readFileSync(wasm));
  if (url === "/list") return send("application/json", JSON.stringify(all()));
  if (url === "/sound") return send("application/octet-stream", fs.readFileSync(sound));
  if (textures && url.startsWith("/textures/")) {
    const dir = path.resolve(textures);
    const file = path.resolve(dir, url.slice(10));
    const type = /\.png$/i.test(file) ? "image/png" : /\.json$/i.test(file) ? "application/json" : "image/jpeg";
    if (file.startsWith(dir + path.sep) && fs.existsSync(file)) return send(type, fs.readFileSync(file));
  }
  if (url.startsWith("/preset/")) {
    const file = path.resolve(presets, url.slice(8));
    if (file.startsWith(presets + path.sep) && fs.existsSync(file)) return send("text/plain", fs.readFileSync(file));
  }
  res.writeHead(404);
  res.end();
});
server.listen(port, host, () => console.log(`http://${host}:${port}/ — список пресетов`));

if (shots) {
  const out = path.resolve(shots);
  fs.mkdirSync(out, { recursive: true });
  const names = list
    ? fs.readFileSync(list, "utf8").split("\n").map((l) => l.split("\t")[0].trim()).filter((l) => l && !l.startsWith("#"))
    : fs.readdirSync(presets).filter((f) => f.endsWith(".milk"));
  // WebGL2 through SwiftShader (no GPU); without DISPLAY, or ANGLE tries an X server and
  // gives up on WebGL (VS Code sets DISPLAY=:0)
  const env = { ...process.env };
  delete env.DISPLAY;
  delete env.WAYLAND_DISPLAY;
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  // a fresh browser: at the start, and after a preset that hung it
  async function browser() {
    // its own debugging port and profile: several runs side by side (utils/milkviz-ref.sh)
    const dbg = 10000 + (port % 1000) * 10 + Math.floor(Math.random() * 10);
    const chrome = spawn(process.env.CHROMIUM || "chromium", ["--headless=new", "--no-sandbox", "--use-angle=swiftshader",
      "--enable-unsafe-swiftshader", `--remote-debugging-port=${dbg}`, "--remote-allow-origins=*",
      "--window-size=520,560", `--user-data-dir=${path.join(out, `.profile-${port}`)}`,
      // gently: one renderer, one raster thread, a small JS heap (a long run once hung the machine)
      "--renderer-process-limit=1", "--num-raster-threads=1", "--js-flags=--max-old-space-size=512",
      "about:blank"], { stdio: "ignore", env });
    let target;
    for (let i = 0; i < 50 && !target; i++) {
      await sleep(200);
      try { target = (await (await fetch(`http://127.0.0.1:${dbg}/json`)).json()).find((t) => t.type === "page"); } catch { /* not up yet */ }
    }
    if (!target) { console.error("Chromium не запустился"); process.exit(1); }
    const ws = new WebSocket(target.webSocketDebuggerUrl);
    let id = 0;
    const waiting = new Map();
    ws.onmessage = (e) => {
      const m = JSON.parse(e.data);
      if (waiting.has(m.id)) { waiting.get(m.id)(m); waiting.delete(m.id); }
      // the page's warnings and errors (a shader GL refused, …)
      if (m.method === "Runtime.consoleAPICalled" && /warn|error/.test(m.params.type)) {
        console.log("    " + m.params.args.map((a) => a.value ?? a.description).join(" ").slice(0, 400));
      }
    };
    await new Promise((r) => { ws.onopen = r; });
    // every call with a time limit: a page stuck in a preset answers nothing
    const call = (method, params = {}, ms = 20000) => new Promise((resolve, reject) => {
      const i = ++id;
      const timer = setTimeout(() => { waiting.delete(i); reject(new Error("hang")); }, ms);
      waiting.set(i, (m) => { clearTimeout(timer); m.error ? reject(new Error(m.error.message)) : resolve(m.result); });
      ws.send(JSON.stringify({ id: i, method, params }));
    });
    await call("Runtime.enable");
    // the viewport exactly as big as the page: no scroll bars over the picture
    await call("Emulation.setDeviceMetricsOverride", { width: 512, height: 540, deviceScaleFactor: 1, mobile: false });
    return { chrome, ws, call };
  }
  let b = await browser();
  // the pictures the preset took for its random samplers, as soon as it has loaded, next to
  // the shot: "<file>.rand", a line "randNN <name>" each (name: lower case, no extension) —
  // utils/milkviz-ref.sh gives the reference the same ones; written whole (a rename)
  const tell = async (file, anyway = false) => {
    const got = (await b.call("Runtime.evaluate", { expression: "window.picked", returnByValue: true })).result.value;
    if (!got && !anyway) return false;
    const lines = Object.entries(got || {}).map(([k, v]) => `rand${k} ${v.replace(/\.[^.]+$/, "").toLowerCase()}\n`);
    const to = file.replace(/\.png$/, ".rand");
    fs.writeFileSync(to + ".part", lines.join(""));
    fs.renameSync(to + ".part", to);
    return true;
  };
  const title = async () => (await b.call("Runtime.evaluate", { expression: "document.title", returnByValue: true })).result.value;
  for (const name of names) {
    const file = path.join(out, name.replace(/[\\/]/g, "__").replace(/\.milk$/i, "") + ".png");
    try {
      await b.call("Page.navigate", { url: "about:blank" });
      await b.call("Page.navigate", { url: `http://127.0.0.1:${port}/#${encodeURIComponent(name)}&frames=${frames}&fps=${shotFps}${shotSize ? `&size=${shotSize}` : ""}${flicker ? "&flicker=1" : ""}` });
      let t = "", told = false;
      for (let i = 0; i < 600 && !/^(done|error)/.test(t); i++) {
        await sleep(100);
        t = await title();
        if (!told) told = await tell(file);
      }
      if (!told) await tell(file, true);
      const { data } = await b.call("Page.captureScreenshot", { format: "png", clip: { x: 0, y: 0, width: 512, height: 512, scale: 1 } });
      fs.writeFileSync(file, Buffer.from(data, "base64"));
      if (flicker && t === "done") {
        const got = (await b.call("Runtime.evaluate", { expression: "window.flicker", returnByValue: true }, 60000)).result.value;
        fs.writeFileSync(file.replace(/\.png$/, ".flick"), Buffer.from(new Float32Array(got).buffer));
      }
      console.log(`${t === "done" ? "  " : "! "}${file}${t === "done" ? "" : "  " + t}`);
    } catch (e) {
      // the page hung (or the browser went): no picture, a new browser for the next
      console.log(`! ${file}  ${e.message}`);
      b.ws.close();
      b.chrome.kill("SIGKILL");
      await sleep(1000);
      b = await browser();
    }
  }
  b.chrome.kill();
  server.close();
  process.exit(0);
}
