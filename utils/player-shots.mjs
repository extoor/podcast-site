#!/usr/bin/env node
// Screenshots of every panel of the text player, to look at after a change to it: the
// window playing, the options (O), the help (H), the analyzer's help (Shift+H) and About
// (Ctrl+A); with a plugin on the page (player-test.mjs --milkdrop), its panel (M) and the
// plugin's own menu (a click on it, then its M). Drives headless Chromium over the DevTools protocol (Node's own WebSocket)
// on a page of utils/player-test.mjs, already running. Not for production.
//
//   node utils/player-test.mjs <folder> --port 8088 &
//   node utils/player-shots.mjs [http://127.0.0.1:8088/] [out-dir] [--lang ru] [--scale 1.25]
//
// --scale: the screen's zoom (devicePixelRatio), e.g. 1.25 — Windows at 125%, where a CSS
// pixel is not a whole device pixel and outlines and symbols can shift.
//
// A folder with a file whose name has wide characters (山本剛.mp3) checks those too.

import fs from "node:fs";
import path from "node:path";
import { spawn } from "node:child_process";

const args = process.argv.slice(2);
const langAt = args.indexOf("--lang");
const lang = langAt >= 0 ? args.splice(langAt, 2)[1] : "";
const scaleAt = args.indexOf("--scale");
const scale = scaleAt >= 0 ? args.splice(scaleAt, 2)[1] : "1";
const url = args[0] || "http://127.0.0.1:8088/";
const out = path.resolve(args[1] || "build/player-shots");
fs.mkdirSync(out, { recursive: true });

const port = 9300 + Math.floor(Math.random() * 500);
const browser = process.env.CHROMIUM || "chromium";
// no --autoplay-policy flag: with it the page never finishes loading; clicks go with
// userGesture instead. Chromium's profile in out/ (a snap Chromium can't write to /tmp).
// WebGL2 for a plugin goes through SwiftShader (no GPU, no --disable-gpu); without DISPLAY, or
// ANGLE tries an X server and gives up on WebGL (VS Code sets DISPLAY=:0)
const env = { ...process.env };
delete env.DISPLAY;
delete env.WAYLAND_DISPLAY;
const chrome = spawn(browser, ["--headless", "--no-sandbox", `--remote-debugging-port=${port}`,
  "--remote-allow-origins=*", "--window-size=1280,1000", `--force-device-scale-factor=${scale}`,
  "--use-angle=swiftshader", "--enable-unsafe-swiftshader", `--user-data-dir=${path.join(out, ".profile")}`, "about:blank"],
  { stdio: "ignore", env });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const quit = (code) => { chrome.kill(); process.exit(code); };

let target;
for (let i = 0; i < 50 && !target; i++) {
  await sleep(200);
  try {
    target = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((t) => t.type === "page");
  } catch { /* not up yet */ }
}
if (!target) { console.error("Chromium не запустился"); quit(1); }

const ws = new WebSocket(target.webSocketDebuggerUrl);
let id = 0;
const waiting = new Map();
ws.onmessage = (e) => {
  const m = JSON.parse(e.data);
  if (waiting.has(m.id)) { waiting.get(m.id)(m); waiting.delete(m.id); }
};
await new Promise((r) => { ws.onopen = r; });
const call = (method, params = {}) => new Promise((resolve, reject) => {
  const i = ++id;
  waiting.set(i, (m) => (m.error ? reject(new Error(`${method}: ${m.error.message}`)) : resolve(m.result)));
  ws.send(JSON.stringify({ id: i, method, params }));
});
const run = async (expression) => {
  const r = await call("Runtime.evaluate", { expression, userGesture: true, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.text);
  return r.result.value;
};
// a key as the player sees it: e.code, with Shift (8) or Ctrl (2)
const key = async (code, keyName, modifiers = 0) => {
  for (const type of ["keyDown", "keyUp"]) await call("Input.dispatchKeyEvent", { type, code, key: keyName, modifiers });
  await sleep(500);
};
const shot = async (name) => {
  const { data } = await call("Page.captureScreenshot", { format: "png" });
  const file = path.join(out, `${name}.png`);
  fs.writeFileSync(file, Buffer.from(data, "base64"));
  console.log(file);
};

try {
  await call("Page.enable");
  // the language: the test page takes it from the address's # (utils/player-test.mjs)
  await call("Page.navigate", { url: lang ? `${url.split("#")[0]}#${lang}` : url });
  await sleep(2500);
  // the first link the player plays: one with wide characters in its name if there is
  const opened = await run(`(() => {
    const links = [...document.querySelectorAll("a[href]")].filter((a) => !a.href.endsWith("/"));
    const a = links.find((l) => /[\\u3000-\\u9fff\\uac00-\\ud7a3\\uff00-\\uff60]/.test(l.textContent)) || links[0];
    if (!a) return "";
    a.click();
    return a.textContent;
  })()`);
  if (!opened) { console.error("на странице нет ссылок на файлы"); quit(1); }
  await sleep(3000);
  await shot("1-window");
  // the analyzer's other modes (V), then back to the first
  for (const name of ["1b-bars", "1c-scope", "1d-vu", "1e-stars"]) {
    await key("KeyV", "v");
    await shot(name);
  }
  await key("KeyV", "v");
  await key("KeyO", "o");
  await shot("2-options");
  // a row's list of choices: Enter on the first row (the look), a step down; then a click
  // on the analyzer's mode (the longest list)
  await key("Enter", "Enter");
  await shot("2a-options-list");
  await key("ArrowDown", "ArrowDown");
  await shot("2b-options-list-moved");
  await key("Escape", "Escape");
  if (await run(`(() => {
    const r = [...document.querySelectorAll(".tp-win [data-opt]")].filter((e) => e.classList.contains("tp-va")).at(-1)
      && [...document.querySelectorAll(".tp-win [data-opt]")];
    const rows = [...new Set(r.map((e) => e.dataset.opt))];
    const at = rows.find((i) => /‹ (Spectrum|Bars|Scope|VU|Stars|Спектр|Полосы|Осциллограф)/.test(
      r.filter((e) => e.dataset.opt === i).map((e) => e.textContent).join("")));
    if (at === undefined) return false;
    const v = r.filter((e) => e.dataset.opt === at).at(-1), b = v.getBoundingClientRect();
    v.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0, clientX: b.left + 2, clientY: b.top + 2 }));
    return true;
  })()`)) {
    await sleep(500);
    await shot("2c-options-list-mode");
    await key("Escape", "Escape");
  }
  await key("KeyO", "o");
  await key("KeyH", "h");
  await shot("3-help");
  await key("KeyH", "h");
  await key("KeyH", "H", 8);
  await shot("4-analyzer-help");
  await key("KeyH", "H", 8);
  await key("KeyA", "a", 2);
  await shot("5-about");
  await key("KeyA", "a", 2);
  // the plugin, if the page has one: its panel, then its own menu over its picture
  await key("KeyM", "m");
  await sleep(4000);
  const at = await run(`(() => { const c = document.querySelector(".tp-plug");
    if (!c) return null; const r = c.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`);
  if (at) {
    await shot("6-plugin");
    for (const type of ["mousePressed", "mouseReleased"]) {
      await call("Input.dispatchMouseEvent", { type, x: at[0], y: at[1], button: "left", clickCount: 1 });
    }
    await key("KeyM", "m");
    await sleep(1000);
    await shot("7-plugin-menu");
    await key("KeyM", "m");
    // the plugin behind the page (Shift+M: panel → background), the page's outlines over it
    await key("KeyM", "M", 8);
    await sleep(2000);
    await shot("8-plugin-back");
    await key("KeyM", "M", 8);
    await sleep(500);
  }
  // the window folded into the bar at the bottom (Esc)
  await key("Escape", "Escape");
  await sleep(800);
  await shot("9-mini");
  quit(0);
} catch (e) {
  console.error(e.message);
  quit(1);
}
