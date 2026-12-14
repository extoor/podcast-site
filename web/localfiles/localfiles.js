/*!
 * localfiles — a folder of the visitor's own computer as a playlist for textplayer.
 * The folder is read in the browser: nothing is uploaded. Chromium browsers (the File
 * System Access API) remember the folder, so the next visit opens it with one click;
 * elsewhere it is picked (or dropped on the page) on each visit.
 * Tags and lengths are read as the site's scanner reads them: ID3 and the first MPEG
 * frame of an MP3, the header of a module; a module's length from the player's own
 * engine (audiocore), when the page gives it.
 * No dependencies. MIT License.
 *
 * Usage: load textplayer, keynav and this file, then call
 *   LocalFiles.attach({ list: "ol.episodes", pick: "#lf-pick", other: "#lf-other",
 *                       status: "#lf-status", text: {...}, player: {...} });
 *
 * This file may be inlined into a page: it must never contain a closing script tag.
 */
(function (global) {
  "use strict";

  // the module's version (semver); every change raises it, see CHANGELOG.md
  const VERSION = "0.10.0";

  // what the player plays
  const PLAYABLE = /\.(mp3|flac|wav|dsf|dff|ogg|oga|opus|aac|m4a|m4b|mp4|mod|xm|s3m|it|pt3|ts|pt2|pt1|stc|stp|st3|sqt|asc|psg|ay|ym|vtx|ayc|st1|as0|tfc|saa|vgm|vgz|mid|midi|kar)$/i;

  // --- the remembered folder (IndexedDB keeps a directory handle) -------------------
  const DB = "localfiles", STORE = "folders", KEY = "folder";
  function db() {
    return new Promise((ok, fail) => {
      const req = global.indexedDB.open(DB, 1);
      req.onupgradeneeded = () => req.result.createObjectStore(STORE);
      req.onsuccess = () => ok(req.result);
      req.onerror = () => fail(req.error);
    });
  }
  async function remembered() {
    try {
      const d = await db();
      return await new Promise((ok) => {
        const r = d.transaction(STORE).objectStore(STORE).get(KEY);
        r.onsuccess = () => ok(r.result || null);
        r.onerror = () => ok(null);
      });
    } catch { return null; }
  }
  async function remember(handle) {
    try {
      const d = await db();
      d.transaction(STORE, "readwrite").objectStore(STORE).put(handle, KEY);
    } catch { /* private mode: not remembered */ }
  }
  async function forget() {
    try {
      const d = await db();
      d.transaction(STORE, "readwrite").objectStore(STORE).delete(KEY);
    } catch { /* nothing kept */ }
  }

  // --- the files of a folder, with their paths in it ---------------------------------
  async function walkHandle(dir, prefix, out) {
    for await (const [name, h] of dir.entries()) {
      if (name.startsWith(".")) continue;
      if (h.kind === "directory") await walkHandle(h, `${prefix}${name}/`, out);
      else if (PLAYABLE.test(name)) out.push({ path: prefix + name, file: await h.getFile() });
    }
  }
  // a dropped folder (the older entries API: every browser)
  async function walkEntry(entry, prefix, out) {
    if (entry.name.startsWith(".")) return;
    if (entry.isFile) {
      if (PLAYABLE.test(entry.name)) out.push({ path: prefix + entry.name, file: await new Promise((ok, no) => entry.file(ok, no)) });
      return;
    }
    const reader = entry.createReader();
    for (;;) {
      const batch = await new Promise((ok, no) => reader.readEntries(ok, no));
      if (!batch.length) break;
      for (const e of batch) await walkEntry(e, `${prefix}${entry.name}/`, out);
    }
  }

  // --- tags and lengths ----------------------------------------------------------------
  // Self-contained (no outer names): it runs in a Web Worker, built from its own source,
  // so reading a big folder never holds up the page or the player; where a worker can't
  // start, on the page itself.
  function scanner() {
    const MODULE = /\.(mod|xm|s3m|it)$/i;
    const AY = /\.(pt3|ts|pt2|pt1|stc|stp|st3|sqt|asc|psg|ay|ym|vtx|ayc|st1|as0)$/i;
    const TFC = /\.tfc$/i;                 // TurboFM: two YM2203
    const SAA = /\.saa$/i;                 // E-Tracker: the SAM Coupé's SAA1099
    // modules are small: read whole up to this (an MP3 only its head and tail)
    const MODULE_MAX = 8 << 20;
    const ascii = (b, from, to) => {
      let s = "";
      for (let i = from; i < Math.min(to, b.length); i++) s += String.fromCharCode(b[i] || 32);
      return s;
    };
    // text in an 8-bit code page: tags here are mostly Windows-1251 when not Unicode
    const cp1251 = new TextDecoder("windows-1251");
    const clean = (s) => s.replace(/[\u0000-\u001f]+/g, " ").replace(/\s+/g, " ").trim();
    const text8 = (b, from, to) => clean(cp1251.decode(b.subarray(from, Math.min(to, b.length))));

    // ID3v2 text frames: title, artist, album, date
    function id3v2(b) {
      if (ascii(b, 0, 3) !== "ID3") return null;
      const v = b[3], size = ((b[6] & 127) << 21) | ((b[7] & 127) << 14) | ((b[8] & 127) << 7) | (b[9] & 127);
      const end = Math.min(b.length, 10 + size), tags = {};
      const want = v === 2 ? { TT2: "title", TP1: "artist", TAL: "album", TYE: "date" }
        : { TIT2: "title", TPE1: "artist", TALB: "album", TDRC: "date", TYER: "date" };
      let at = 10;
      if (v > 2 && b[5] & 0x40) at += v === 4 ? (((b[10] & 127) << 21) | ((b[11] & 127) << 14) | ((b[12] & 127) << 7) | (b[13] & 127)) : 4 + ((b[10] << 24) | (b[11] << 16) | (b[12] << 8) | b[13]);
      while (at + (v === 2 ? 6 : 10) <= end) {
        const id = ascii(b, at, at + (v === 2 ? 3 : 4));
        if (!/^[A-Z0-9]+$/.test(id)) break;
        const len = v === 2 ? (b[at + 3] << 16) | (b[at + 4] << 8) | b[at + 5]
          : v === 4 ? ((b[at + 4] & 127) << 21) | ((b[at + 5] & 127) << 14) | ((b[at + 6] & 127) << 7) | (b[at + 7] & 127)
          : (b[at + 4] << 24) | (b[at + 5] << 16) | (b[at + 6] << 8) | b[at + 7];
        const body = at + (v === 2 ? 6 : 10);
        if (want[id] && len > 1 && body + len <= end) {
          const enc = b[body], data = b.subarray(body + 1, body + len);
          const t = enc === 1 || enc === 2
            ? new TextDecoder(enc === 2 ? "utf-16be" : data[0] === 0xfe ? "utf-16be" : "utf-16le").decode(data[0] === 0xfe || data[0] === 0xff ? data.subarray(2) : data)
            : enc === 3 ? new TextDecoder().decode(data) : cp1251.decode(data);
          const value = clean(t.split("\u0000")[0]);
          if (value && !tags[want[id]]) tags[want[id]] = value;
        }
        at = body + len;
      }
      return { tags, end: 10 + size + (b[5] & 0x10 ? 10 : 0) };
    }
    function id3v1(b) {
      if (b.length < 128 || ascii(b, 0, 3) !== "TAG") return {};
      const t = { title: text8(b, 3, 33), artist: text8(b, 33, 63), album: text8(b, 63, 93), date: text8(b, 93, 97) };
      for (const k of Object.keys(t)) if (!t[k]) delete t[k];
      return t;
    }
    // The first MPEG frame (confirmed by the next): version, layer, bitrate, rate, mode;
    // the length from a Xing/Info or VBRI header, else by the size for constant bitrate.
    // As podscan does it (podscan/src/mpeg.rs).
    const RATES = {
      "1,1": [0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448],
      "1,2": [0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384],
      "1,3": [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320],
      "2,1": [0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256],
      "2,x": [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
    };
    function header(b, i) {
      if (b[i] !== 0xff || (b[i + 1] & 0xe0) !== 0xe0) return null;
      const ver = [2.5, 0, 2, 1][(b[i + 1] >> 3) & 3], layer = [0, 3, 2, 1][(b[i + 1] >> 1) & 3];
      if (!ver || !layer) return null;
      const table = ver === 1 ? RATES[`1,${layer}`] : layer === 1 ? RATES["2,1"] : RATES["2,x"];
      const kbps = table[b[i + 2] >> 4], base = [44100, 48000, 32000][(b[i + 2] >> 2) & 3];
      if (!kbps || !base) return null;
      const rate = ver === 1 ? base : ver === 2 ? base / 2 : base / 4, pad = (b[i + 2] >> 1) & 1, mode = b[i + 3] >> 6;
      const len = layer === 1 ? (Math.floor(12 * kbps * 1000 / rate) + pad) * 4
        : layer === 3 && ver !== 1 ? Math.floor(72 * kbps * 1000 / rate) + pad : Math.floor(144 * kbps * 1000 / rate) + pad;
      const spf = layer === 1 ? 384 : layer === 3 && ver !== 1 ? 576 : 1152;
      return { ver, layer, kbps, rate, mode, len, spf };
    }
    function mpeg(b, start, size) {
      let at = -1, h = null;
      for (let i = 0; i + 4 < b.length; i++) {
        const x = header(b, i);
        if (!x) continue;
        const n = header(b, i + x.len);
        if ((n && n.ver === x.ver && n.layer === x.layer && n.rate === x.rate) || i + x.len + 4 > b.length) { at = i; h = x; break; }
      }
      if (!h) return null;
      const be32 = (k) => ((b[k] << 24) | (b[k + 1] << 16) | (b[k + 2] << 8) | b[k + 3]) >>> 0;
      const xo = at + (h.ver === 1 ? (h.mode === 3 ? 21 : 36) : (h.mode === 3 ? 13 : 21));
      let frames = null, vbr = null;
      const tag = ascii(b, xo, xo + 4);
      if (tag === "Xing" || tag === "Info") {
        if (be32(xo + 4) & 1) frames = be32(xo + 8);
        vbr = tag === "Xing";
      } else if (ascii(b, at + 36, at + 40) === "VBRI") { frames = be32(at + 36 + 14); vbr = true; }
      if (vbr === null) {
        vbr = false;
        for (let i = at, n = 0; n < 50; n++) {
          const x = header(b, i);
          if (!x || x.ver !== h.ver || x.layer !== h.layer || x.rate !== h.rate) break;
          if (x.kbps !== h.kbps) { vbr = true; break; }
          i += x.len;
        }
      }
      const bits = Math.max(0, size - (start + at)) * 8;
      const secs = frames ? Math.floor(frames * h.spf / h.rate) : !vbr ? Math.floor(bits / (h.kbps * 1000)) : null;
      const kbps = vbr && secs ? Math.floor(bits / secs / 1000) : h.kbps;
      const ver = h.ver === 1 ? "MPEG-1" : h.ver === 2 ? "MPEG-2" : "MPEG-2.5";
      return {
        secs, column: `${kbps}k`,
        format: `${ver} Layer ${["", "I", "II", "III"][h.layer]}  ${kbps} kbps ${vbr ? "VBR" : "CBR"}  ${h.rate / 1000} kHz  ${["Stereo", "Joint Stereo", "Dual Channel", "Mono"][h.mode]}`,
      };
    }
    async function readMp3(file) {
      const head = new Uint8Array(await file.slice(0, 64 << 10).arrayBuffer());
      let info = {}, start = 0;
      const v2 = id3v2(head);
      if (v2) {
        start = v2.end;
        // a big tag (pictures): read it whole for the text frames that may follow them
        const tag = start > head.length ? id3v2(new Uint8Array(await file.slice(0, Math.min(start, 16 << 20)).arrayBuffer())) : v2;
        info = tag.tags;
      }
      if (!info.title) info = Object.assign(id3v1(new Uint8Array(await file.slice(file.size - 128).arrayBuffer())), info);
      const frame = start + 4 <= head.length - 16384 ? head.subarray(start) : new Uint8Array(await file.slice(start, start + (16 << 10)).arrayBuffer());
      // a title tag without an artist is no title (station codes): the file's name tells
      if (info.title && !info.artist) delete info.title;
      return Object.assign(info, mpeg(frame, start, file.size) || {});
    }
    // A module's title and channels from its header (the length from the engine).
    function moduleHead(b, name) {
      const ext = name.split(".").pop().toLowerCase();
      if (ascii(b, 0, 17) === "Extended Module: ") return { title: text8(b, 17, 37), format: "XM", channels: b[68] | (b[69] << 8) };
      if (ascii(b, 44, 48) === "SCRM") {
        let ch = 0;
        for (let i = 0; i < 32; i++) if (b[64 + i] < 16) ch++;
        return { title: text8(b, 0, 28), format: "S3M", channels: ch };
      }
      if (ascii(b, 0, 4) === "IMPM") {
        let ch = 0;
        for (let i = 0; i < 64; i++) if (b[64 + i] <= 64 || b[64 + i] === 100) ch++;
        return { title: text8(b, 4, 30), format: "IT", channels: ch };
      }
      if (/^(ProTracker 3|Vortex Tracker II)/.test(ascii(b, 0, 18))) {
        const ts = ascii(b, b.length - 4, b.length), turbo = ts === "02TS" || ts === "03TS" || b[98] !== 0x20;
        const chips = ts === "03TS" ? 3 : turbo ? 2 : 1;
        return { title: text8(b, 0x1e, 0x3e), artist: text8(b, 0x42, 0x62), format: turbo ? "PT3 TS" : "PT3", channels: 3 * chips };
      }
      if (ascii(b, 0, 9) === "TFMcom1.1") {
        // NUL-terminated strings after the head, up to the first channel's stream: title, author
        const s = ascii(b, 34, b[10] | (b[11] << 8)).split("\u0000");
        return { title: text8(b, 34, 34 + s[0].length), artist: text8(b, 35 + s[0].length, 35 + s[0].length + (s[1] || "").length), format: "TFC", channels: 6 };
      }
      if (ext === "saa") return { format: "SAA", channels: 6 };
      if (ext === "pt2") return { title: text8(b, 101, 131), format: "PT2", channels: 3 };
      if (ext === "stc") return { format: "STC", channels: 3 };
      if (ext === "stp") return { title: ascii(b, 10, 38) === "KSA SOFTWARE COMPILATION OF " ? text8(b, 38, 63) : "", format: "STP", channels: 3 };
      if (ext === "st3") return { title: ascii(b, 9, 37) === "KSA SOFTWARE COMPILATION OF " ? text8(b, 37, 64) : "", format: "ST3", channels: 3 };
      if (ext === "pt1") return { title: text8(b, 0x45, 0x63), format: "PT1", channels: 3 };
      if (ext === "asc") {
        const n = b[8], at = 9 + n + 19, ksa = ascii(b, 9 + n, at) === "ASM COMPILATION OF ";
        return { title: ksa ? text8(b, at, at + 20) : "", artist: ksa && ascii(b, at + 20, at + 24) === " BY " ? text8(b, at + 24, at + 44) : "", format: "ASC", channels: 3 };
      }
      if (ext === "psg") return { format: "PSG", channels: 3 };
      if (["ym", "ayc", "st1", "as0"].includes(ext)) return { format: ext.toUpperCase(), channels: 3 };
      if (ext === "vtx") {
        // the title and the author after the header (16 bytes, 14 in the old one: capitals)
        let at = /^(ay|ym)/.test(ascii(b, 0, 2)) ? 16 : 14;
        const str = () => { const s = at; while (at < b.length && b[at]) at++; return text8(b, s, Math.min(at++, s + 254)); };
        const title = str();
        return { title, artist: str(), format: "VTX", channels: 3 };
      }
      if (ext === "ay" && ascii(b, 0, 8) === "ZXAYEMUL") {
        // big-endian pointers relative to where they stand: the first song's name, the author
        const rel = (at) => (at + 1 < b.length ? at + (((b[at] << 8) | b[at + 1]) << 16 >> 16) : -1);
        const str = (at) => { if (at < 0 || at >= b.length) return ""; let e = at; while (e < b.length && b[e]) e++; return text8(b, at, Math.min(e, at + 256)); };
        const songs = rel(18);
        return { title: songs >= 0 ? str(rel(songs + 4 * Math.min(b[17], b[16]))) : "", artist: str(rel(12)), format: "AY", channels: 3 };
      }
      if (ext === "sqt") {
        const turbo = ascii(b, b.length - 4, b.length) === "02TS";
        return { format: turbo ? "SQT TS" : "SQT", channels: turbo ? 6 : 3 };
      }
      const magic = ascii(b, 1080, 1084);
      const ch = /^\d\dCH$/.test(magic) ? Number(magic.slice(0, 2)) : /^\dCHN$/.test(magic) ? Number(magic[0]) : 4;
      return { title: text8(b, 0, 20), format: "MOD", channels: ch };
    }
    // The engine's module length (seconds), the same code the player plays with.
    function engineLength(engine) {
      let w = null, failed = false;
      return async (bytes, name) => {
        if (failed) return null;
        try {
          if (!w) w = (await globalThis.WebAssembly.instantiate(await (await globalThis.fetch(engine.wasm)).arrayBuffer(), {})).instance.exports;
          const ext = name.split(".").pop().toLowerCase();
          w.ay_machine(0);
          w.ay_format({ pt2: 1, stc: 2, stp: 3, st3: 4, pt1: 5, sqt: 6, asc: 7, saa: 8, psg: 9, ay: 10, ym: 11, vtx: 12, ayc: 13, st1: 14, as0: 15 }[ext] || 0);
          // the address first: asking for it may grow the memory (a new buffer)
          const at = w.input_buffer(bytes.length);
          new Uint8Array(w.memory.buffer, at, bytes.length).set(bytes);
          const h = w.mod_new(bytes.length, 44100);
          if (h === 0xffffffff || h === -1) return null;
          const secs = w.mod_duration(h);
          w.mod_free(h);
          return Number.isFinite(secs) ? Math.floor(secs) : null;   // whole seconds, as the site
        } catch { failed = true; return null; }
      };
    }
    async function readModule(file, length) {
      if (file.size > MODULE_MAX) return {};
      const b = new Uint8Array(await file.arrayBuffer());
      const info = moduleHead(b, file.name);
      if (!info.title) delete info.title;
      if (!info.artist) delete info.artist;
      const secs = length ? await length(b, file.name) : null;
      const f = info.format;
      return Object.assign(info, {
        secs,
        column: f === "PT3 TS" ? "TS" : f,
        format: f === "PT3 TS" ? `PT3 TurboSound (2 AY)  ${info.channels} channels`
          : AY.test(file.name) ? `${f} (AY)  ${info.channels} channels`
            : TFC.test(file.name) ? `TFC TurboFM (2 YM2203)  ${info.channels} channels`
            : SAA.test(file.name) ? `E-Tracker (SAA1099)  ${info.channels} channels` : `${f} module  ${info.channels} channels`,
      });
    }
    // FLAC: STREAMINFO (rate, bits, channels, length) and the Vorbis comment (tags), the
    // metadata blocks read one by one (a picture skipped, not read)
    async function readFlac(file) {
      const get = async (at, len) => new Uint8Array(await file.slice(at, at + len).arrayBuffer());
      if (ascii(await get(0, 4), 0, 4) !== "fLaC") return {};
      const info = {};
      let at = 4;
      for (let k = 0; k < 64; k++) {
        const h = await get(at, 4);
        if (h.length < 4) break;
        const last = h[0] & 0x80, kind = h[0] & 0x7f, len = (h[1] << 16) | (h[2] << 8) | h[3];
        if (kind === 0) {
          const b = await get(at + 4, 18);
          const rate = (b[10] << 12) | (b[11] << 4) | (b[12] >> 4);
          const channels = ((b[12] >> 1) & 7) + 1, bits = (((b[12] & 1) << 4) | (b[13] >> 4)) + 1;
          const samples = (b[13] & 15) * 2 ** 32 + ((b[14] << 24) >>> 0) + (b[15] << 16) + (b[16] << 8) + b[17];
          if (rate) {
            info.secs = samples ? Math.floor(samples / rate) : null;
            const kbps = info.secs ? Math.round(file.size * 8 / info.secs / 1000) : 0;
            info.format = `FLAC  ${bits} bit  ${rate / 1000} kHz  ${channels === 1 ? "Mono" : channels === 2 ? "Stereo" : `${channels} channels`}${kbps ? `  ${kbps} kbps` : ""}`;
          }
        } else if (kind === 4 && len < (16 << 20)) {
          // little-endian lengths: the vendor, the count, then "KEY=value" in UTF-8
          const b = await get(at + 4, len), dv = new DataView(b.buffer);
          let p = 4 + dv.getUint32(0, true);
          const n = dv.getUint32(p, true), utf8 = new TextDecoder();
          p += 4;
          const want = { TITLE: "title", ARTIST: "artist", ALBUM: "album", DATE: "date" };
          for (let i = 0; i < n && p + 4 <= b.length; i++) {
            const l = dv.getUint32(p, true), c = utf8.decode(b.subarray(p + 4, p + 4 + l));
            p += 4 + l;
            const eq = c.indexOf("="), key = want[c.slice(0, eq).toUpperCase()];
            if (key && !info[key]) info[key] = clean(c.slice(eq + 1));
          }
        }
        at += 4 + len;
        if (last) break;
      }
      info.column = "FLAC";
      return info;
    }
    // WAV: the chunks walked by their headers (the samples skipped, not read): `fmt `
    // (format, rate, channels, bits), `data` (the length), LIST INFO and an `id3 ` tag
    async function readWav(file) {
      const get = async (at, len) => new Uint8Array(await file.slice(at, at + len).arrayBuffer());
      const head = await get(0, 12);
      if (ascii(head, 0, 4) !== "RIFF" || ascii(head, 8, 12) !== "WAVE") return {};
      const info = { column: "WAV" };
      let at = 12, fmt = null, data = 0;
      for (let k = 0; k < 64 && at + 8 <= file.size; k++) {
        const h = await get(at, 8), id = ascii(h, 0, 4);
        const len = (h[4] | (h[5] << 8) | (h[6] << 16)) + h[7] * 2 ** 24;
        if (id === "fmt " && len >= 16) {
          const b = await get(at + 8, Math.min(len, 40));
          let tag = b[0] | (b[1] << 8);
          if (tag === 0xfffe && b.length >= 26) tag = b[24] | (b[25] << 8);
          fmt = { tag, channels: b[2] | (b[3] << 8), rate: (b[4] | (b[5] << 8) | (b[6] << 16)) + b[7] * 2 ** 24,
            block: b[12] | (b[13] << 8), bits: b[14] | (b[15] << 8) };
        } else if (id === "data") {
          // 0 or 0xFFFFFFFF: written as it streamed, the data runs to the file's end
          data = len && len !== 0xffffffff ? Math.min(len, file.size - at - 8) : file.size - at - 8;
        } else if (id === "LIST" && len < (1 << 20)) {
          const b = await get(at + 8, len);
          if (ascii(b, 0, 4) === "INFO") {
            const want = { INAM: "title", IART: "artist", IPRD: "album", ICRD: "date" };
            for (let p = 4; p + 8 <= b.length;) {
              const key = want[ascii(b, p, p + 4)], l = b[p + 4] | (b[p + 5] << 8) | (b[p + 6] << 16);
              const v = text8(b, p + 8, p + 8 + l).split("\u0000")[0];
              if (key && v && !info[key]) info[key] = v;
              p += 8 + l + (l & 1);
            }
          }
        } else if ((id === "id3 " || id === "ID3 ") && len < (16 << 20)) {
          const tag = id3v2(await get(at + 8, len));
          if (tag) for (const [key, v] of Object.entries(tag.tags)) if (!info[key]) info[key] = v;
        }
        at += 8 + len + (len & 1);
      }
      if (fmt && fmt.rate && fmt.block) {
        const kbps = Math.round(fmt.rate * fmt.block * 8 / 1000);
        info.secs = Math.floor(data / fmt.block / fmt.rate);
        const ch = fmt.channels === 1 ? "Mono" : fmt.channels === 2 ? "Stereo" : `${fmt.channels} channels`;
        info.format = `WAV  ${fmt.tag === 3 ? "float" : "PCM"} ${fmt.bits} bit  ${fmt.rate / 1000} kHz  ${ch}  ${kbps} kbps`;
      }
      // a title tag without an artist is no title (as MP3): the file's name tells
      if (info.title && !info.artist) delete info.title;
      return info;
    }
    // DSD: DSF (little-endian; ID3v2 at the end, where the head points) and DSDIFF
    // (big-endian IFF; DIIN with DITI and DIAR, or an ID3 chunk, after the samples; DST:
    // the length from `FRTE`, its index skipped): the head and the tail read, the samples
    // skipped
    async function readDsd(file) {
      const get = async (at, len) => new Uint8Array(await file.slice(at, at + len).arrayBuffer());
      const b = await get(0, 64 << 10);
      const u32 = (i, be) => (be ? ((b[i] << 24) >>> 0) + (b[i + 1] << 16) + (b[i + 2] << 8) + b[i + 3]
        : (b[i] | (b[i + 1] << 8) | (b[i + 2] << 16)) + b[i + 3] * 2 ** 24);
      const u64 = (i, be) => (be ? u32(i, true) * 2 ** 32 + u32(i + 4, true) : u32(i) + u32(i + 4) * 2 ** 32);
      let dff = false, rate = 0, channels = 0, samples = 0, tags = 0, dst = false;
      if (ascii(b, 0, 4) === "DSD ") {
        const at = u64(4);
        if (ascii(b, at, at + 4) !== "fmt ") return {};
        channels = u32(at + 24); rate = u32(at + 28); samples = u64(at + 36); tags = u64(20);
      } else if (ascii(b, 0, 4) === "FRM8" && ascii(b, 12, 16) === "DSD ") {
        dff = true;
        for (let at = 16; at + 12 <= b.length;) {
          const id = ascii(b, at, at + 4), len = u64(at + 4, true), body = at + 12;
          if (id === "PROP") {
            for (let p = body + 4; p + 12 <= Math.min(b.length, body + len);) {
              const sid = ascii(b, p, p + 4), l = u64(p + 4, true);
              if (sid === "FS  ") rate = u32(p + 12, true);
              else if (sid === "CHNL") channels = (b[p + 12] << 8) | b[p + 13];
              else if (sid === "CMPR") dst = ascii(b, p + 12, p + 16) !== "DSD ";
              p += 12 + l + (l & 1);
            }
          } else if (id === "DSD " || id === "DST ") {
            // DST: the frames (1/75 s each) in its first chunk, `FRTE`
            samples = id === "DST " ? (ascii(b, body, body + 4) === "FRTE" ? u32(body + 12, true) * rate / 75 : 0)
              : channels ? Math.floor(len / channels) * 8 : 0;
            tags = body + len + (len & 1);
            break;
          }
          at = body + len + (len & 1);
        }
      } else return {};
      if (!rate || !channels) return {};
      const ch = channels === 1 ? "Mono" : channels === 2 ? "Stereo" : `${channels} channels`;
      const name = rate % 44100 === 0 ? `DSD${rate / 44100}` : `DSD${rate / 48000} (48 kHz)`;
      const info = { column: name, secs: Math.floor(samples / rate),
        format: `${dff ? "DFF" : "DSF"}  ${name}  ${rate / 1e6} MHz  ${ch}${dst ? "  DST" : ""}  ${Math.round(rate * channels / 1000)} kbps` };
      // DST: its index (`DSTI`, 12 bytes a frame) before the tags
      if (dst && tags && tags + 12 <= file.size) {
        const c = await get(tags, 12);
        if (ascii(c, 0, 4) === "DSTI") {
          const len = (((c[4] << 24) >>> 0) + (c[5] << 16) + (c[6] << 8) + c[7]) * 2 ** 32
            + ((c[8] << 24) >>> 0) + (c[9] << 16) + (c[10] << 8) + c[11];
          tags += 12 + len + (len % 2);
        }
      }
      if (tags && tags < file.size) {
        const t = await get(tags, Math.min(file.size - tags, 1 << 20));
        const id3 = (body) => {
          const tag = id3v2(body);
          if (tag) for (const [key, v] of Object.entries(tag.tags)) if (!info[key]) info[key] = v;
        };
        if (!dff) id3(t);
        else {
          const be32 = (x, i) => ((x[i] << 24) >>> 0) + (x[i + 1] << 16) + (x[i + 2] << 8) + x[i + 3];
          const be64 = (x, i) => be32(x, i) * 2 ** 32 + be32(x, i + 4);
          for (let at = 0, k = 0; k < 64 && at + 12 <= t.length; k++) {
            const id = ascii(t, at, at + 4), len = be64(t, at + 4), body = t.subarray(at + 12, at + 12 + len);
            if (id === "DIIN") {
              const want = { DITI: "title", DIAR: "artist" };
              for (let p = 0; p + 16 <= body.length;) {
                const key = want[ascii(body, p, p + 4)], l = be64(body, p + 4);
                if (key && !info[key]) info[key] = text8(body, p + 16, p + 16 + be32(body, p + 12)).split("\u0000")[0];
                p += 12 + l + (l & 1);
              }
            } else if (id === "ID3 ") id3(body);
            at += 12 + len + (len & 1);
          }
        }
      }
      return info;
    }
    // Ogg Vorbis and Opus: the identification and comment headers from the first pages
    // (format, tags), the length from the last page of the stream (its granule position,
    // Opus' pre-skip off; a chained file — another stream at the end — by the bitrate)
    async function readOgg(file) {
      const get = async (at, len) => new Uint8Array(await file.slice(at, at + len).arrayBuffer());
      const b = await get(0, 256 << 10);
      const u32 = (x, i) => (x[i] | (x[i + 1] << 8) | (x[i + 2] << 16)) + x[i + 3] * 2 ** 24;
      if (ascii(b, 0, 4) !== "OggS") return {};
      // the first stream's first two packets (identification, comment)
      const packets = [];
      let serial = null, cur = [], len = 0;
      for (let at = 0; at + 27 <= b.length && packets.length < 2 && ascii(b, at, at + 4) === "OggS";) {
        const n = b[at + 26], body = at + 27 + n, s = u32(b, at + 14);
        if (serial === null && b[at + 5] & 2 && (ascii(b, body + 1, body + 7) === "vorbis" || ascii(b, body, body + 8) === "OpusHead")) serial = s;
        let p = body;
        for (let i = 0; i < n && packets.length < 2; i++) {
          const lace = b[at + 27 + i];
          if (s === serial && len < (1 << 20)) { cur.push(b.subarray(p, Math.min(b.length, p + lace))); len += lace; }
          p += lace;
          if (s === serial && lace < 255) {
            const pk = new Uint8Array(len);
            let o = 0;
            for (const c of cur) { pk.set(c, o); o += c.length; }
            packets.push(pk);
            cur = []; len = 0;
          }
        }
        at = p;
      }
      const [ident, comment] = packets;
      if (!ident) return {};
      const opus = ident.length >= 19 && ascii(ident, 0, 8) === "OpusHead";
      if (!opus && (ident.length < 30 || ascii(ident, 1, 7) !== "vorbis")) return {};
      // Opus always decodes at 48 kHz (its header's rate is the input's)
      const channels = opus ? ident[9] : ident[11], rate = opus ? 48000 : u32(ident, 12);
      const nominal = opus ? 0 : u32(ident, 20) | 0, skip = opus ? ident[10] | ident[11] << 8 : 0;
      const info = { column: opus ? "OPUS" : "OGG" };
      const tags = comment && (opus ? ascii(comment, 0, 8) === "OpusTags" : ascii(comment, 1, 7) === "vorbis");
      if (tags) {
        const body = comment.subarray(opus ? 8 : 7), utf8 = new TextDecoder();
        const want = { TITLE: "title", ARTIST: "artist", ALBUM: "album", DATE: "date" };
        let p = 4 + u32(body, 0);
        const n = u32(body, p);
        p += 4;
        for (let i = 0; i < n && p + 4 <= body.length; i++) {
          const l = u32(body, p), c = utf8.decode(body.subarray(p + 4, p + 4 + l));
          p += 4 + l;
          const eq = c.indexOf("="), key = want[c.slice(0, eq).toUpperCase()];
          if (key && !info[key]) info[key] = clean(c.slice(eq + 1));
        }
      }
      // the length: the last page of the stream, in the file's last 64 KB
      const tail = await get(Math.max(0, file.size - (64 << 10)), 64 << 10);
      for (let at = tail.length - 27; at >= 0; at--) {
        if (tail[at] !== 0x4f || ascii(tail, at, at + 4) !== "OggS") continue;
        if (u32(tail, at + 14) !== serial) break;
        const g = u32(tail, at + 6) + u32(tail, at + 10) * 2 ** 32;
        if (g > skip && u32(tail, at + 10) < 0x80000000) { info.secs = Math.floor((g - skip) / rate); break; }
      }
      const kbps = info.secs ? Math.round(file.size * 8 / info.secs / 1000) : Math.round(nominal / 1000);
      const ch = channels === 1 ? "Mono" : channels === 2 ? "Stereo" : `${channels} channels`;
      info.format = `Ogg ${opus ? "Opus" : "Vorbis"}  ${rate / 1000} kHz  ${ch}${kbps > 0 ? `  ${kbps} kbps` : ""}`;
      return info;
    }
    // AAC: ADTS (the format and bitrate from the first frames' headers, the length from
    // the bitrate, the tags from an ID3v2 tag before them) or MP4 (its `moov` box, read
    // wherever it is: the length, the format from the sample entry, iTunes' tags)
    const AAC_RATES = [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000];
    const chName = (n) => (n === 1 ? "Mono" : n === 2 ? "Stereo" : `${n} channels`);
    async function readAac(file) {
      const get = async (at, len) => new Uint8Array(await file.slice(at, at + len).arrayBuffer());
      const be32 = (x, i) => ((x[i] << 24) >>> 0) + (x[i + 1] << 16) + (x[i + 2] << 8) + x[i + 3];
      const head = await get(0, 64 << 10);
      if (ascii(head, 4, 8) !== "ftyp") {
        const v2 = id3v2(head), info = v2 ? v2.tags : {};
        let at = v2 ? v2.end : 0;
        const b = at + 4096 <= head.length ? head : await get(at, 64 << 10);
        if (b !== head) at = 0;
        if (!(b[at] === 0xff && (b[at + 1] & 0xf6) === 0xf0)) return info;
        const profile = (b[at + 2] >> 6) + 1, rate = AAC_RATES[(b[at + 2] >> 2) & 15], ch = ((b[at + 2] & 1) << 2) | (b[at + 3] >> 6);
        let n = 0, bytes = 0;
        for (let p = at; n < 64 && p + 7 <= b.length && b[p] === 0xff && (b[p + 1] & 0xf6) === 0xf0; n++) {
          const len = ((b[p + 3] & 3) << 11) | (b[p + 4] << 3) | (b[p + 5] >> 5);
          if (len < 7) break;
          bytes += len;
          p += len;
        }
        if (!rate || !n) return info;
        const kbps = Math.round(bytes * 8 * rate / (n * 1024) / 1000);
        return Object.assign(info, { column: "AAC", secs: Math.floor(file.size * 8 / (kbps * 1000)),
          format: `${profile === 2 ? "AAC LC" : `AAC (${profile})`}  ${kbps} kbps  ${rate / 1000} kHz  ${chName(ch)}` });
      }
      // the boxes at the top, by their headers, up to `moov`
      let moov = null;
      for (let at = 0, k = 0; at + 8 <= file.size && k < 64; k++) {
        const h = at === 0 ? head : await get(at, 16);
        let len = be32(h, 0), kind = ascii(h, 4, 8), body = 8;
        if (len === 1) { len = be32(h, 8) * 2 ** 32 + be32(h, 12); body = 16; }
        if (len === 0) len = file.size - at;
        if (len < body) break;
        if (kind === "moov") { if (len <= 16 << 20) moov = await get(at + body, len - body); break; }
        at += len;
      }
      if (!moov) return {};
      const boxes = (from, to) => {
        const out = [];
        for (let at = from; at + 8 <= to && out.length < 1024;) {
          const len = be32(moov, at);
          if (len < 8) break;
          out.push([ascii(moov, at + 4, at + 8), at + 8, Math.min(to, at + len)]);
          at += len;
        }
        return out;
      };
      const child = (box, kind) => box && boxes(box[1], box[2]).find((x) => x[0] === kind);
      const root = [null, 0, moov.length], info = { column: "AAC" };
      const mvhd = child(root, "mvhd");
      if (mvhd) {
        const v1 = moov[mvhd[1]] === 1, ts = be32(moov, mvhd[1] + (v1 ? 20 : 12));
        const d = v1 ? be32(moov, mvhd[1] + 24) * 2 ** 32 + be32(moov, mvhd[1] + 28) : be32(moov, mvhd[1] + 16);
        if (ts) info.secs = Math.floor(d / ts);
      }
      for (const trak of boxes(0, moov.length).filter((x) => x[0] === "trak")) {
        const mdia = child(trak, "mdia"), hdlr = child(mdia, "hdlr");
        if (!hdlr || ascii(moov, hdlr[1] + 8, hdlr[1] + 12) !== "soun") continue;
        const stsd = child(child(child(mdia, "minf"), "stbl"), "stsd");
        const entry = stsd && boxes(stsd[1] + 8, stsd[2])[0];
        if (entry && entry[0] === "mp4a") {
          const ch = (moov[entry[1] + 16] << 8) | moov[entry[1] + 17], rate = be32(moov, entry[1] + 24) >>> 16;
          const kbps = info.secs ? Math.round(file.size * 8 / info.secs / 1000) : 0;
          info.format = `AAC  ${kbps ? `${kbps} kbps  ` : ""}${rate / 1000} kHz  ${chName(ch)}`;
        }
        break;
      }
      const meta = child(child(root, "udta"), "meta"), ilst = meta && child([null, meta[1] + 4, meta[2]], "ilst");
      const want = { "\u00a9nam": "title", "\u00a9ART": "artist", "\u00a9alb": "album", "\u00a9day": "date" };
      for (const item of ilst ? boxes(ilst[1], ilst[2]) : []) {
        const key = want[item[0]], data = child(item, "data");
        if (key && data && !info[key]) info[key] = clean(new TextDecoder().decode(moov.subarray(data[1] + 8, data[2])));
      }
      return info;
    }
    // VGM: the length (44.1 kHz samples) and the chips from the header, the tags from GD3
    // (UTF-16LE: track, game, system, author, each English then Japanese, then the date);
    // a .vgz is gzipped: unpacked whole (VGM files are small)
    const VGM_CHIPS = [[0x5c, "OPL3"], [0x50, "OPL2"], [0x54, "OPL"], [0x58, "Y8950"], [0x0c, "SN76489"],
      [0x10, "YM2413"], [0x2c, "YM2612"], [0x30, "YM2151"], [0x44, "YM2203"], [0x48, "YM2608"], [0x74, "AY"]];
    async function readVgm(file) {
      if (file.size > MODULE_MAX) return {};
      let buf = await file.arrayBuffer();
      const z = new Uint8Array(buf, 0, Math.min(2, buf.byteLength));
      if (z[0] === 0x1f && z[1] === 0x8b && globalThis.DecompressionStream) {
        buf = await new Response(new Blob([buf]).stream().pipeThrough(new globalThis.DecompressionStream("gzip"))).arrayBuffer();
      }
      const b = new Uint8Array(buf);
      if (b.length < 0x40 || ascii(b, 0, 4) !== "Vgm ") return {};
      const le32 = (i) => (i + 4 <= b.length ? (b[i] | (b[i + 1] << 8) | (b[i + 2] << 16)) + b[i + 3] * 2 ** 24 : 0);
      const ver = le32(8), start = ver >= 0x150 && le32(0x34) ? 0x34 + le32(0x34) : 0x40;
      const chips = VGM_CHIPS.filter(([at]) => at + 4 <= start && le32(at) & 0x3fffffff).map(([, n]) => n);
      const info = { secs: Math.floor(le32(0x18) / 44100), column: "VGM", format: `VGM  ${chips.join(" + ")}` };
      const g = le32(0x14) ? 0x14 + le32(0x14) : 0;
      if (g && ascii(b, g, g + 4) === "Gd3 ") {
        const body = b.subarray(g + 12, g + 12 + le32(g + 8));
        const s = new TextDecoder("utf-16le").decode(body.subarray(0, body.length & ~1)).split("\u0000").map(clean);
        const pick = (i) => s[i] || s[i + 1] || "";
        for (const [k, v] of [["title", pick(0)], ["album", pick(2)], ["artist", pick(6)], ["date", s[8]]]) if (v) info[k] = v;
      }
      return info;
    }
    // MIDI: read whole (small); the title from the first track's name, the artist from
    // the copyright, the length from the engine (its tempo map)
    async function readMidi(file, length) {
      if (file.size > MODULE_MAX) return {};
      const b = new Uint8Array(await file.arrayBuffer());
      if (ascii(b, 0, 4) !== "MThd") return {};
      const be = (i, n) => { let v = 0; for (let k = 0; k < n; k++) v = v * 256 + (b[i + k] || 0); return v; };
      const tracks = be(10, 2), info = { column: "MIDI", format: `MIDI  format ${be(8, 2)}  ${tracks} track${tracks === 1 ? "" : "s"}` };
      let at = 8 + be(4, 4);
      for (let t = 0; t < Math.min(tracks, 2) && ascii(b, at, at + 4) === "MTrk"; t++) {
        const end = Math.min(b.length, at + 8 + be(at + 4, 4));
        let p = at + 8, status = 0;
        const vlq = () => { let v = 0; for (let k = 0; k < 4 && p < end; k++) { const c = b[p++]; v = v * 128 + (c & 127); if (!(c & 128)) break; } return v; };
        while (p < end) {
          vlq();
          const c = b[p];
          if (c === 0xff) {
            const kind = b[p + 1]; p += 2;
            const n = vlq(), s = text8(b, p, p + n).split("\u0000")[0];
            if (kind === 3 && t === 0 && !info.title && s) info.title = s;
            if (kind === 2 && !info.artist && s) info.artist = s;
            p += n;
            if (kind === 0x2f) break;
          } else if (c === 0xf0 || c === 0xf7) { p++; p += vlq(); }
          else { if (c & 0x80) { status = c; p++; } p += (status & 0xe0) === 0xc0 ? 1 : 2; }
        }
        at = end;
      }
      info.secs = length ? await length(b, file.name) : null;
      return info;
    }
    let length = null;
    // A file's tags, length and format; `wasm`: the engine's URL (module lengths).
    async function read(file, wasm) {
      if (wasm && !length) length = engineLength({ wasm });
      if (/\.flac$/i.test(file.name)) return readFlac(file);
      if (/\.wav$/i.test(file.name)) return readWav(file);
      if (/\.(dsf|dff)$/i.test(file.name)) return readDsd(file);
      if (/\.(ogg|oga|opus)$/i.test(file.name)) return readOgg(file);
      if (/\.(aac|m4a|m4b|mp4)$/i.test(file.name)) return readAac(file);
      if (/\.vg[mz]$/i.test(file.name)) return readVgm(file);
      if (/\.(mid|midi|kar)$/i.test(file.name)) return readMidi(file, length);
      return MODULE.test(file.name) || AY.test(file.name) || TFC.test(file.name) || SAA.test(file.name) ? readModule(file, length) : readMp3(file);
    }
    return { read };
  }
  // the scanner as a worker: files in, one answer per file out
  function scanWorker() {
    const src = `const S = (${scanner})();
self.onmessage = async (e) => {
  const { files, wasm } = e.data;
  for (let i = 0; i < files.length; i++) {
    let info = {};
    try { info = await S.read(files[i], wasm); } catch { info = {}; }
    self.postMessage({ i, info });
  }
  self.postMessage({ done: true });
};`;
    try {
      const url = global.URL.createObjectURL(new Blob([src], { type: "text/javascript" }));
      const w = new global.Worker(url);
      global.URL.revokeObjectURL(url);
      return w;
    } catch { return null; }
  }

  // --- the page ----------------------------------------------------------------------
  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;" })[c]);
  const hms = (s) => `${Math.floor(s / 3600)}:${String(Math.floor(s / 60) % 60).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`;
  const sizeOf = (n) => (n < 1e6 ? `${Math.min(999, Math.max(1, Math.round(n / 1000)))} KB` : `${Math.round(n / 1e6)} MB`);
  const showDate = (d) => { const m = /^(\d{4})-(\d\d)-(\d\d)/.exec(d || ""); return m ? `${m[3]}.${m[2]}.${m[1]}` : d || ""; };

  /**
   * options:
   *   list   — the <ol> the tracks go into (selector or element);
   *   pick   — the button that opens a folder (the remembered one, if there is);
   *   other  — the button that opens another folder (shown once one is open);
   *   close  — the button that closes the folder (and forgets it);
   *   hints  — what to hide while a folder is open (selector or elements);
   *   status — where the progress and the count are written;
   *   drop   — the element a folder can be dropped on (default: the page);
   *   text   — { open, reopen ("{name}"), other, reading ("{n}", "{of}"), found ("{n}"),
   *              none, denied };
   *   player — the options of TextPlayer.attach (lang, engine, artwork, ...): it is
   *            attached to the first list and given every next one;
   *   use    — a player there is already (a site that keeps it from page to page): the
   *            lists go to it, the music it plays going on until a track of the folder is
   *            clicked; made — function(player), told the player this made.
   * Attached again (the site showed this page again without loading it), the last one's
   * listeners, file input and reading stop; its files stay readable while the player may
   * play them (let go at the next folder shown).
   */
  let last = null;                      // stops the last attach (its listeners, input, reading)
  const stale = new Set();              // blob: URLs of an earlier attach, not yet let go
  function attach(options) {
    if (last) last();
    const doc = global.document, o = options;
    const stop = global.AbortController ? new AbortController() : null;
    const on = stop ? { signal: stop.signal } : undefined;
    const $ = (x) => (typeof x === "string" ? doc.querySelector(x) : x);
    const list = $(o.list), pick = $(o.pick), other = $(o.other), status = $(o.status), shut = $(o.close);
    // the notes over an empty list (what the section is, its formats): gone with a folder
    const hints = typeof o.hints === "string" ? [...doc.querySelectorAll(o.hints)] : o.hints || [];
    const drop = $(o.drop) || doc.documentElement, t = o.text;
    const canHandle = typeof global.showDirectoryPicker === "function";
    let handle = null, player = o.use || null, urls = [], run = 0, worker = null;
    // the player plays one of this folder's files (it can't go on once they are let go)
    const ours = () => {
      const now = player && player.current;
      return !!now && urls.includes(now.split("#")[0]);
    };
    // another list for the player: in place of the one it plays if that is this folder's
    // (or none plays), else beside it (adopt: the music goes on until a click)
    const give = (links) => {
      if (!player) return;
      if (ours() || !player.adopt) player.setLinks(links);
      else player.adopt(links);
    };
    const say = (s) => { if (status) status.textContent = s; };
    // the folder's blob: URLs and the player's files behind them, let go
    const letGo = (u) => {
      global.URL.revokeObjectURL(u);
      if (global.TextPlayer && global.TextPlayer.files) global.TextPlayer.files.delete(u);
    };
    const forgetFiles = () => {
      urls.forEach(letGo);
      urls = [];
      // an earlier attach's: all but the one playing
      const now = player && player.current ? player.current.split("#")[0] : "";
      for (const u of stale) if (u !== now) { letGo(u); stale.delete(u); }
    };
    // a folder's header opens and closes it (a click, Enter; → and ← with keynav)
    // its sign: ▶ closed, ▼ open, in a span of its own (lf-tri, lf-tri-h / lf-tri-v: the page
    // draws it as its other triangles)
    const sign = (head, open) => {
      const t = doc.createElement("span");
      t.className = `lf-tri lf-tri-${open ? "v" : "h"}`;
      t.textContent = open ? "▼" : "▶";
      head.replaceChildren(t, ` ${head.dataset.name}`);
    };
    const toggle = (head, open = head.getAttribute("aria-expanded") !== "true") => {
      head.setAttribute("aria-expanded", String(open));
      sign(head, open);
      head.nextElementSibling.hidden = !open;
    };
    list.addEventListener("click", (e) => {
      const head = e.target.closest("a.lf-dir");
      if (!head) return;
      e.preventDefault();
      toggle(head);
    });
    // the track playing is shown: its folders open (the player goes on into closed ones)
    const watch = new global.MutationObserver((changes) => {
      for (const c of changes) {
        if (!c.target.classList || !c.target.classList.contains("tp-playing")) continue;
        for (let li = c.target.parentElement && c.target.parentElement.closest("li.dir"); li; li = li.parentElement.closest("li.dir")) {
          const head = li.querySelector(":scope > a.lf-dir");
          if (head.getAttribute("aria-expanded") !== "true") toggle(head, true);
        }
      }
    });
    watch.observe(list, { subtree: true, attributes: true, attributeFilter: ["class"] });

    // a folder's tracks into the list, then their tags one by one
    async function show(files) {
      const me = ++run;
      hints.forEach((h) => { h.hidden = true; });
      // a folder open: "another folder" and "close" in place of "open"
      pick.hidden = true;
      other.hidden = false;
      if (shut) shut.hidden = false;
      forgetFiles();
      // A tree: at each level the folder's own files first, then its subfolders, each in
      // name order; the tracks are numbered (and played) in that order.
      const cmp = (x, y) => x.localeCompare(y, undefined, { numeric: true, sensitivity: "base" });
      files.sort((a, b) => {
        const p = a.path.split("/"), q = b.path.split("/");
        for (let k = 0; ; k++) {
          const fileP = k === p.length - 1, fileQ = k === q.length - 1;
          if (fileP !== fileQ) return fileP ? -1 : 1;           // a file before a folder
          const c = cmp(p[k], q[k]);
          if (c || fileP) return c;
        }
      });
      list.textContent = "";
      // each column as wide as its longest value so far (--w-*, as on the site's pages)
      const widths = {};
      const widen = (c, x) => {
        if (x.length <= (widths[c] || 0)) return;
        widths[c] = x.length;
        list.style.setProperty(`--w-${c}`, `${x.length}ch`);
      };
      for (const c of ["date", "dur", "col", "size"]) list.style.removeProperty(`--w-${c}`);
      if (!files.length) { say(t.none); return; }
      const width = String(files.length).length, links = [];
      // the folders, each a closed header (▶ NAME (count)) over its own list
      const count = (dir) => files.filter((f) => f.path.startsWith(dir)).length;
      const lists = new Map([["", list]]);
      const folder = (dir) => {
        if (lists.has(dir)) return lists.get(dir);
        const parent = folder(dir.replace(/[^/]*\/$/, ""));
        const name = dir.slice(0, -1).split("/").pop();
        const li = doc.createElement("li");
        li.className = "dir";
        const head = doc.createElement("a");
        head.href = "#";
        head.className = "lf-dir";
        head.setAttribute("aria-expanded", "false");
        head.dataset.name = `${name.toUpperCase()}/ (${count(dir)})`;
        sign(head, false);
        const sub = doc.createElement("ol");
        sub.hidden = true;
        li.append(head, sub);
        parent.append(li);
        lists.set(dir, sub);
        return sub;
      };
      files.forEach((f, i) => {
        const dir = f.path.replace(/[^/]*$/, ""), name = f.path.slice(dir.length);
        const url = `${global.URL.createObjectURL(f.file)}#${encodeURIComponent(name)}`;
        urls.push(url.split("#")[0]);
        // the player reads the file itself (a fetch of its blob: URL may fail)
        if (global.TextPlayer && global.TextPlayer.files) global.TextPlayer.files.set(url.split("#")[0], f.file);
        const li = doc.createElement("li");
        li.innerHTML = `<span class="num">${String(i + 1).padStart(width, "0")}. </span><a></a><span class="dots"></span><span class="meta"></span>`;
        const a = li.querySelector("a");
        a.href = url;
        a.title = f.path;
        Object.assign(a.dataset, { file: name, title: name.replace(/\.[^.]*$/, ""), artist: "", podcast: "", date: "", size: f.file.size, format: "" });
        a.textContent = a.dataset.title;
        li.querySelector(".meta").innerHTML = `<span class="m-size">${sizeOf(f.file.size)}</span>`;
        widen("size", sizeOf(f.file.size));
        folder(dir).append(li);
        links.push(a);
        f.link = a;
        f.dir = dir;
      });
      if (player) give(links);
      else if (global.TextPlayer) {
        player = global.TextPlayer.attach(Object.assign({}, o.player, { links }));
        if (player && o.made) o.made(player);
      }
      // The tags, read in a worker (on the page where none starts); the rows are updated
      // in batches, a few times a second, so neither the page nor the player waits.
      const infos = new Array(files.length);
      let dated = false, done = 0, queued = [], timer = 0;
      // a span per column, unpadded, as the site's pages have them (a phone shows the
      // last two); a blank one keeps its place
      const meta = (f, i) => [
        ...(dated ? [["date", showDate(i.date)]] : []),
        ["dur", i.secs != null ? hms(i.secs) : ""],
        ["col", i.column || ""],
        ["size", sizeOf(f.file.size)],
      ].map(([c, x]) => { widen(c, x); return `<span class="m-${c}">${esc(x)}</span>`; }).join("");
      const apply = (k, info) => {
        const f = files[k], a = f.link, d = a.dataset;
        infos[k] = info;
        if (info.title) d.title = info.title;
        d.artist = info.artist || "";
        d.podcast = info.album || "";
        d.date = showDate(info.date);
        d.format = info.format || "";
        // the length: the player knows from it how many bytes a few seconds are
        d.duration = info.secs > 0 ? String(Math.round(info.secs)) : "";
        a.innerHTML = (d.artist ? `<span class="artist">${esc(d.artist)} — </span>` : "") + esc(d.title);
        // the first date: every row read so far gets the date column
        if (info.date && !dated) {
          dated = true;
          infos.forEach((x, j) => { if (x && j !== k) files[j].link.parentNode.querySelector(".meta").innerHTML = meta(files[j], x); });
        }
        a.parentNode.querySelector(".meta").innerHTML = meta(f, info);
      };
      const flush = () => {
        timer = 0;
        if (me !== run) return;
        for (const [k, info] of queued.splice(0)) apply(k, info);
        say(done < files.length ? t.reading.replace("{n}", done).replace("{of}", files.length) : t.found.replace("{n}", files.length));
      };
      const got = (k, info) => {
        done++;
        queued.push([k, info]);
        if (!timer) timer = global.setTimeout(flush, 250);
      };
      const wasm = o.player && o.player.engine ? new URL(o.player.engine.wasm, global.location.href).href : null;
      if (worker) worker.terminate();
      worker = scanWorker();
      if (worker) {
        await new Promise((ok) => {
          worker.onmessage = (e) => { if (e.data.done) ok(); else got(e.data.i, e.data.info || {}); };
          worker.onerror = () => ok();
          worker.postMessage({ files: files.map((f) => f.file), wasm });
        });
      } else {
        // no worker: on the page, one file at a time, letting the page breathe between
        const S = scanner();
        for (let k = 0; k < files.length; k++) {
          if (me !== run) return;
          let info = {};
          try { info = await S.read(files[k].file, wasm); } catch { info = {}; }
          got(k, info);
          await new Promise((r) => global.setTimeout(r, 0));
        }
      }
      if (me !== run) return;
      global.clearTimeout(timer);
      flush();
    }

    async function openHandle(h) {
      say(t.reading.replace("{n}", 0).replace("{of}", "…"));
      const files = [];
      await walkHandle(h, "", files);
      show(files);
    }
    async function askAndOpen(h) {
      try {
        if ((await h.requestPermission({ mode: "read" })) !== "granted") { say(t.denied); return; }
        await openHandle(h);
      } catch { say(t.denied); }
    }
    function shown(name) {
      pick.textContent = t.reopen.replace("{name}", name);
      other.hidden = false;
    }
    // Close the folder: the player stops, the list empties, the folder is forgotten (the
    // next visit does not open it); the notes come back.
    async function closeFolder() {
      run++;
      if (worker) { worker.terminate(); worker = null; }
      give([]);
      forgetFiles();
      list.textContent = "";
      handle = null;
      await forget();
      pick.textContent = t.open;
      pick.hidden = false;
      other.hidden = true;
      if (shut) shut.hidden = true;
      hints.forEach((h) => { h.hidden = false; });
      say("");
      pick.focus({ preventScroll: true });
    }
    // a new folder: the Chromium picker (remembered), else the file input
    const input = doc.createElement("input");
    input.type = "file";
    input.webkitdirectory = true;
    input.multiple = true;
    input.hidden = true;
    doc.body.append(input);
    input.addEventListener("change", () => {
      const files = [...input.files].filter((f) => PLAYABLE.test(f.name))
        .map((f) => ({ file: f, path: (f.webkitRelativePath || f.name).split("/").slice(1).join("/") || f.name }));
      const top = (input.files[0] && input.files[0].webkitRelativePath.split("/")[0]) || "";
      if (top) shown(top);
      input.value = "";
      show(files);
    });
    async function choose() {
      if (!canHandle) { input.click(); return; }
      try {
        const h = await global.showDirectoryPicker({ id: "localfiles", mode: "read" });
        handle = h;
        await remember(h);
        shown(h.name);
        await openHandle(h);
      } catch (e) { if (e && e.name !== "AbortError") say(t.denied); }
    }
    pick.addEventListener("click", () => (handle ? askAndOpen(handle) : choose()));
    other.addEventListener("click", choose);
    if (shut) shut.addEventListener("click", closeFolder);

    // a folder dropped on the page (a handle, remembered, where the browser gives one)
    drop.addEventListener("dragover", (e) => { e.preventDefault(); drop.classList.add("lf-drop"); }, on);
    drop.addEventListener("dragleave", (e) => { if (e.target === drop) drop.classList.remove("lf-drop"); }, on);
    drop.addEventListener("drop", async (e) => {
      e.preventDefault();
      drop.classList.remove("lf-drop");
      const item = [...e.dataTransfer.items].find((i) => i.kind === "file");
      if (!item) return;
      if (item.getAsFileSystemHandle) {
        const h = await item.getAsFileSystemHandle();
        if (h && h.kind === "directory") {
          handle = h;
          await remember(h);
          shown(h.name);
          return openHandle(h);
        }
      }
      const entry = item.webkitGetAsEntry && item.webkitGetAsEntry();
      if (!entry) return;
      const files = [];
      if (entry.isDirectory) {
        shown(entry.name);
        const reader = entry.createReader();
        for (;;) {
          const batch = await new Promise((ok, no) => reader.readEntries(ok, no));
          if (!batch.length) break;
          for (const x of batch) await walkEntry(x, "", files);
        }
      } else await walkEntry(entry, "", files);
      show(files);
    }, on);
    last = () => {
      run++;
      if (stop) stop.abort();
      watch.disconnect();
      input.remove();
      if (worker) { worker.terminate(); worker = null; }
      urls.forEach((u) => stale.add(u));
      urls = [];
    };

    // the remembered folder: at once if the browser still lets us read it, else a click
    pick.textContent = t.open;
    other.hidden = true;
    if (shut) shut.hidden = true;
    if (canHandle) {
      remembered().then(async (h) => {
        if (!h) return;
        handle = h;
        shown(h.name);
        try { if ((await h.queryPermission({ mode: "read" })) === "granted") await openHandle(h); } catch { /* a click asks */ }
      });
    }
    return { show };
  }

  global.LocalFiles = { attach, version: VERSION };
})(typeof window !== "undefined" ? window : globalThis);
