/*!
 * milkviz — plays MilkDrop presets (.milk) on a <canvas> with WebGL2.
 *   The engine (milkviz.wasm, Rust) runs the preset's equations each frame and says what
 *   to draw; this file draws it: the previous frame warped through a mesh and darkened,
 *   shapes, waves and borders on top, then shown with gamma, echo and the color effects.
 *   MilkDrop 2 presets bring pixel shaders: the engine translates them into GLSL, and
 *   this file draws the warp and the composite with them, the blur levels and the noise
 *   textures they read.
 * No dependencies. MIT License.
 *
 * Usage:
 *   const viz = await MilkViz.create(canvas, { wasm: "/player/milkviz.<hash>.wasm",
 *     textures: "/milkdrop/textures/" });   // optional: pictures for sampler_<name>
 *                                            // (index.json there lists them)
 *   await viz.load(presetText);              // a .milk file's text; resolves once the
 *                                            // pictures it reads are there (5 s at most)
 *   viz.render(seconds, left, right);        // each frame: the last 576 samples of each
 *                                            // channel (Float32Array, −1..1)
 *   viz.destroy();
 *
 * This file may be inlined into a page: it must never contain a closing script tag.
 */
(function (global) {
  "use strict";

  // the module's version (semver); every change raises it, see CHANGELOG.md
  const VERSION = "0.1.0";

  // the frame drawn into is this many pixels a side (the canvas shows it scaled)
  const SIZE = 512;
  // cells of the warp mesh across and down
  const MESH = 48;
  // samples a channel the engine takes
  const SAMPLES = 576;
  // draw flags (milkviz::engine)
  const ADDITIVE = 1, TEXTURED = 2, BEFORE_WARP = 4;

  const WARP_VS = `#version 300 es
in vec2 pos; in vec2 uv;
out vec2 vUv;
void main() { vUv = uv; gl_Position = vec4(pos, 0.0, 1.0); }`;

  // the previous frame where the mesh says, darkened by decay
  const WARP_FS = `#version 300 es
precision mediump float;
uniform sampler2D prev; uniform float decay;
in vec2 vUv; out vec4 color;
void main() { color = vec4(texture(prev, vUv).rgb * decay, 1.0); }`;

  const DRAW_VS = `#version 300 es
in vec2 pos; in vec4 rgba; in vec2 uv;
uniform float pointSize;
out vec4 vColor; out vec2 vUv;
void main() { vColor = rgba; vUv = uv; gl_PointSize = pointSize; gl_Position = vec4(pos, 0.0, 1.0); }`;

  // shapes, waves, borders: their color, times the previous frame for textured shapes
  const DRAW_FS = `#version 300 es
precision mediump float;
uniform sampler2D prev; uniform bool textured;
in vec4 vColor; in vec2 vUv; out vec4 color;
void main() {
  color = textured ? vec4(texture(prev, vUv).rgb * vColor.rgb, vColor.a) : vColor;
}`;

  const COMP_VS = `#version 300 es
in vec2 pos;
out vec2 vUv;
void main() { vUv = pos * 0.5 + 0.5; gl_Position = vec4(pos, 0.0, 1.0); }`;

  // the frame shown: echo, hue of the corners, gamma, then brighten, darken, solarize, invert
  const COMP_FS = `#version 300 es
precision mediump float;
uniform sampler2D frame;
uniform float gamma, echoZoom, echoAlpha; uniform int echoOrient;
uniform bvec4 effects;
uniform vec3 shade[4];
in vec2 vUv; out vec4 color;
void main() {
  vec3 c = texture(frame, vUv).rgb;
  if (echoAlpha > 0.001) {
    vec2 e = (vUv - 0.5) / echoZoom;
    if (echoOrient % 2 == 1) e.x = -e.x;
    if (echoOrient >= 2) e.y = -e.y;
    c = mix(c, texture(frame, e + 0.5).rgb, echoAlpha);
  }
  vec3 top = mix(shade[0], shade[1], vUv.x), bottom = mix(shade[2], shade[3], vUv.x);
  c = clamp(c * mix(bottom, top, vUv.y) * gamma, 0.0, 1.0);
  if (effects.x) c = 1.0 - (1.0 - c) * (1.0 - c);
  if (effects.y) c = c * c;
  if (effects.z) c = 2.0 * c * (1.0 - c);
  if (effects.w) c = 1.0 - c;
  color = vec4(c, 1.0);
}`;

  // MilkDrop 2: the vertex shaders of the preset's own warp and composite shaders. Their
  // fragment shaders (from the engine) take v_diffuse, v_uv, v_rad_ang with uv counted
  // from the top, as in Direct3D; pictures are kept bottom row first, as GL keeps them.
  const SH_WARP_VS = `#version 300 es
in vec2 pos; in vec2 uv;
uniform vec2 u_aspect; uniform float u_seam;
out vec4 v_diffuse; out vec4 v_uv; out vec2 v_rad_ang;
void main() {
  vec2 p = pos * u_aspect;
  float ang = pos == vec2(0.0) ? 0.0 : atan(p.y, p.x);
  // the left half of the middle row: -pi for the bottom half, pi for the top
  if (pos.y == 0.0 && pos.x < 0.0) ang = u_seam;
  v_diffuse = vec4(1.0);
  v_uv = vec4(uv.x, 1.0 - uv.y, pos.x * 0.5 + 0.5, 0.5 - pos.y * 0.5);
  v_rad_ang = vec2(length(p), ang);
  gl_Position = vec4(pos, 0.0, 1.0);
}`;

  // the hue of the corners, mixed for each vertex of the composite grid
  const SH_COMP_VS = `#version 300 es
in vec2 pos; in vec2 uv; in vec2 ra;
uniform vec3 u_shade[4];
out vec4 v_diffuse; out vec2 v_uv; out vec2 v_rad_ang;
void main() {
  float x = pos.x * 0.5 + 0.5, y = pos.y * 0.5 + 0.5;
  v_diffuse = vec4(u_shade[0] * x * y + u_shade[1] * (1.0 - x) * y
    + u_shade[2] * x * (1.0 - y) + u_shade[3] * (1.0 - x) * (1.0 - y), 1.0);
  v_uv = uv; v_rad_ang = ra;
  gl_Position = vec4(pos, 0.0, 1.0);
}`;

  const BLUR_VS = `#version 300 es
in vec2 pos;
void main() { gl_Position = vec4(pos, 0.0, 1.0); }`;

  // MilkDrop 2's blur passes (data/blur1_ps.fx, blur2_ps.fx: Nullsoft, BSD-3-Clause):
  // a long horizontal pass, then a short vertical one. uv as Direct3D 9 gave it: a
  // pixel's corner, v up the screen (MilkDrop draws the quad upside down, so each pass
  // turns the picture over, and two passes put it back).
  const BLUR_HEAD = `#version 300 es
precision highp float;
uniform sampler2D src; uniform vec4 srctexsize; uniform vec2 dst;
out vec4 color;
vec3 at(vec2 uv) { return texture(src, vec2(uv.x, 1.0 - uv.y)).rgb; }
vec2 corner() { return vec2((gl_FragCoord.x - 0.5) / dst.x, (gl_FragCoord.y + 0.5) / dst.y); }
`;
  const BLUR1_FS = BLUR_HEAD + `
uniform vec4 w; uniform vec4 d; uniform vec3 sbw;
void main() {
  vec2 uv2 = corner() + srctexsize.zw;
  vec2 s = vec2(srctexsize.z, 0.0);
  vec3 b = (at(uv2 + d.x * s) + at(uv2 - d.x * s)) * w.x
    + (at(uv2 + d.y * s) + at(uv2 - d.y * s)) * w.y
    + (at(uv2 + d.z * s) + at(uv2 - d.z * s)) * w.z
    + (at(uv2 + d.w * s) + at(uv2 - d.w * s)) * w.w;
  color = vec4(b * sbw.z * sbw.x + sbw.y, 1.0);
}`;
  const BLUR2_FS = BLUR_HEAD + `
uniform vec4 c5; uniform vec4 c6;
void main() {
  vec2 uv = corner();
  vec2 uv2 = uv + srctexsize.zw * vec2(1.0, 0.0);
  vec2 s = vec2(0.0, srctexsize.w);
  vec3 b = (at(uv2 + c5.z * s) + at(uv2 - c5.z * s)) * c5.x
    + (at(uv2 + c5.w * s) + at(uv2 - c5.w * s)) * c5.y;
  b *= c6.x;
  // darker at the edges (the first vertical pass only)
  float t = sqrt(min(min(uv.x, uv.y), 1.0 - max(uv.x, uv.y)));
  color = vec4(b * (c6.y + c6.z * clamp(t * c6.w, 0.0, 1.0)), 1.0);
}`;

  // the blur weights (BlurPasses)
  const BW = [4.0, 3.8, 3.5, 2.9, 1.9, 1.2, 0.7, 0.3];
  const B1 = [BW[0] + BW[1], BW[2] + BW[3], BW[4] + BW[5], BW[6] + BW[7]];
  const B1D = [2 * BW[1] / B1[0], 2 + 2 * BW[3] / B1[1], 4 + 2 * BW[5] / B1[2], 6 + 2 * BW[7] / B1[3]];
  const B1DIV = 0.5 / (B1[0] + B1[1] + B1[2] + B1[3]);
  const B2 = [B1[0] + B1[1], B1[2] + B1[3]];
  const B2D = [2 * (B1[1] / B2[0]), 2 + 2 * (B1[3] / B2[1])];
  const B2DIV = 1 / ((B2[0] + B2[1]) * 2);

  // the sizes of the six blur textures (AllocateDX9Stuff): halving, two passes a level
  function blurSizes(w, h) {
    const out = [];
    for (let i = 0; i < 6; i++) {
      if (i % 2 === 0 || i < 2) {
        w = Math.max(16, w >> 1);
        h = Math.max(16, h >> 1);
      }
      out.push([((w + 3) >> 4) << 4, ((h + 3) >> 2) << 2]);
    }
    return out;
  }

  // the noise textures, in the engine's order (milkviz::md2::NOISE): name, size, 3D
  const NOISE = [["noise_lq", 256, false], ["noise_lq_lite", 32, false], ["noise_mq", 256, false],
    ["noise_hq", 256, false], ["noisevol_lq", 32, true], ["noisevol_hq", 32, true]];
  // where the values of mv_uniforms start
  const U_C = 0, U_Q = 56, U_RAND_FRAME = 88, U_RAND_PRESET = 92, U_ROT = 96, U_BLUR = 384,
    U_SHADE = 391, U_LEN = 403;
  const ROT = ["s", "d", "f", "vf", "uf", "rand"].flatMap((k) => [1, 2, 3, 4].map((n) => `rot_${k}${n}`));

  function compile(gl, vs, fs) {
    const p = gl.createProgram();
    for (const [type, src] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) {
      const s = gl.createShader(type);
      gl.shaderSource(s, src);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
      gl.attachShader(p, s);
      gl.deleteShader(s);
    }
    // the same places in every program: one vertex array serves several
    for (const [i, name] of ["pos", "uv", "ra"].entries()) gl.bindAttribLocation(p, i, name);
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
    const u = {};
    const n = gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS);
    for (let i = 0; i < n; i++) {
      const name = gl.getActiveUniform(p, i).name.replace(/\[0\]$/, "");
      u[name] = gl.getUniformLocation(p, name);
    }
    return { p, u, a: (name) => gl.getAttribLocation(p, name) };
  }

  // a frame: a texture to draw into and read from
  function target(gl, w = SIZE, h = SIZE) {
    const tex = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    const fb = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
    gl.clearColor(0, 0, 0, 1);
    gl.clear(gl.COLOR_BUFFER_BIT);
    return { tex, fb, w, h };
  }

  async function create(canvas, options) {
    const o = Object.assign({ wasm: "milkviz.wasm", seed: (Math.random() * 2 ** 32) >>> 0 }, options);
    const gl = canvas.getContext("webgl2", { alpha: false, antialias: false, preserveDrawingBuffer: false });
    if (!gl) throw new Error("WebGL2 недоступен");
    const resp = await fetch(o.wasm);
    if (!resp.ok) throw new Error(`milkviz.wasm: ${resp.status}`);
    const { instance } = await WebAssembly.instantiate(await resp.arrayBuffer(), {});
    const x = instance.exports;
    const f32 = (ptr, len) => new Float32Array(x.memory.buffer, ptr, len);
    const u32 = (ptr, len) => new Uint32Array(x.memory.buffer, ptr, len);

    const warp = compile(gl, WARP_VS, WARP_FS);
    const draw = compile(gl, DRAW_VS, DRAW_FS);
    const comp = compile(gl, COMP_VS, COMP_FS);
    let frames = [target(gl), target(gl)];
    const blur1 = compile(gl, BLUR_VS, BLUR1_FS);
    const blur2 = compile(gl, BLUR_VS, BLUR2_FS);
    const blurs = blurSizes(SIZE, SIZE).map(([w, h]) => target(gl, w, h));

    // how the shaders read their textures: repeat or clamp, smooth or not; pictures from
    // files have mipmaps (as MilkDrop loads them), frames and noise don't
    const samplers = {};
    for (const mip of [false, true]) for (const wrap of [false, true]) {
      for (const bilinear of [false, true]) {
        const sm = gl.createSampler();
        const f = bilinear ? gl.LINEAR : gl.NEAREST, w = wrap ? gl.REPEAT : gl.CLAMP_TO_EDGE;
        const min = !mip ? f : bilinear ? gl.LINEAR_MIPMAP_LINEAR : gl.NEAREST_MIPMAP_NEAREST;
        gl.samplerParameteri(sm, gl.TEXTURE_MIN_FILTER, min);
        gl.samplerParameteri(sm, gl.TEXTURE_MAG_FILTER, f);
        for (const k of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T, gl.TEXTURE_WRAP_R]) gl.samplerParameteri(sm, k, w);
        samplers[`${mip ? "m" : ""}${wrap}${bilinear}`] = sm;
      }
    }

    // the noise textures; 2D ones bottom row first, as the frames
    const noise = {};
    for (const [i, [name, size, vol]] of NOISE.entries()) {
      const len = x.mv_noise(i, o.seed);
      const bytes = new Uint8Array(x.memory.buffer, x.mv_out(), len).slice();
      const tex = gl.createTexture();
      if (vol) {
        gl.bindTexture(gl.TEXTURE_3D, tex);
        gl.texImage3D(gl.TEXTURE_3D, 0, gl.RGBA8, size, size, size, 0, gl.RGBA, gl.UNSIGNED_BYTE, bytes);
      } else {
        const rows = new Uint8Array(len), row = size * 4;
        for (let y = 0; y < size; y++) rows.set(bytes.subarray(y * row, (y + 1) * row), (size - 1 - y) * row);
        gl.bindTexture(gl.TEXTURE_2D, tex);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, size, size, 0, gl.RGBA, gl.UNSIGNED_BYTE, rows);
      }
      gl.texParameteri(vol ? gl.TEXTURE_3D : gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
      noise[name] = { tex, w: size, h: size, vol };
    }
    // textures the player does not have yet (image files): black, as an empty slot in D3D
    const blank = (vol) => {
      const tex = gl.createTexture(), t = vol ? gl.TEXTURE_3D : gl.TEXTURE_2D;
      gl.bindTexture(t, tex);
      const px = new Uint8Array([0, 0, 0, 255]);
      if (vol) gl.texImage3D(t, 0, gl.RGBA8, 1, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, px);
      else gl.texImage2D(t, 0, gl.RGBA8, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, px);
      gl.texParameteri(t, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
      return { tex, w: 1, h: 1, vol };
    };
    const blank2 = blank(false), blank3 = blank(true);

    // the composite grid (MilkDrop 2): fixed
    const n = x.mv_comp_grid(SIZE, SIZE);
    const gridVerts = new Float32Array(x.memory.buffer, x.mv_out(), n).slice();
    const gridIdx = new Uint16Array(x.memory.buffer, x.mv_comp_index(), x.mv_comp_index_len()).slice();
    const gridBuf = gl.createBuffer(), gridIdxBuf = gl.createBuffer();
    const gridVao = gl.createVertexArray();
    gl.bindVertexArray(gridVao);
    gl.bindBuffer(gl.ARRAY_BUFFER, gridBuf);
    gl.bufferData(gl.ARRAY_BUFFER, gridVerts, gl.STATIC_DRAW);
    for (const [i, size, off] of [[0, 2, 0], [1, 2, 8], [2, 2, 16]]) {
      gl.enableVertexAttribArray(i);
      gl.vertexAttribPointer(i, size, gl.FLOAT, false, 24, off);
    }
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gridIdxBuf);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, gridIdx, gl.STATIC_DRAW);
    gl.bindVertexArray(null);

    // the mesh: vertices change each frame, the triangles never
    const meshBuf = gl.createBuffer(), meshIdx = gl.createBuffer();
    const idx = [];
    for (let y = 0; y < MESH; y++) {
      for (let x = 0; x < MESH; x++) {
        const i = y * (MESH + 1) + x;
        idx.push(i, i + 1, i + MESH + 1, i + MESH + 1, i + 1, i + MESH + 2);
      }
    }
    const meshVao = gl.createVertexArray();
    gl.bindVertexArray(meshVao);
    gl.bindBuffer(gl.ARRAY_BUFFER, meshBuf);
    gl.enableVertexAttribArray(warp.a("pos"));
    gl.vertexAttribPointer(warp.a("pos"), 2, gl.FLOAT, false, 16, 0);
    gl.enableVertexAttribArray(warp.a("uv"));
    gl.vertexAttribPointer(warp.a("uv"), 2, gl.FLOAT, false, 16, 8);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, meshIdx);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint16Array(idx), gl.STATIC_DRAW);

    const drawBuf = gl.createBuffer();
    const drawVao = gl.createVertexArray();
    gl.bindVertexArray(drawVao);
    gl.bindBuffer(gl.ARRAY_BUFFER, drawBuf);
    for (const [name, size, off] of [["pos", 2, 0], ["rgba", 4, 8], ["uv", 2, 24]]) {
      gl.enableVertexAttribArray(draw.a(name));
      gl.vertexAttribPointer(draw.a(name), size, gl.FLOAT, false, 32, off);
    }

    const quadBuf = gl.createBuffer();
    const quadVao = gl.createVertexArray();
    gl.bindVertexArray(quadVao);
    gl.bindBuffer(gl.ARRAY_BUFFER, quadBuf);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(comp.a("pos"));
    gl.vertexAttribPointer(comp.a("pos"), 2, gl.FLOAT, false, 8, 0);
    gl.bindVertexArray(null);

    // pictures: the files there are (index.json), loaded ones by file name
    const base = o.textures ? String(o.textures).replace(/\/?$/, "/") : null;
    let files = [];
    if (base) {
      try {
        const r = await fetch(base + "index.json");
        if (r.ok) files = (await r.json()).filter((f) => typeof f === "string" && /^[\w.-]+\.(png|jpe?g)$/i.test(f));
      } catch (e) {
        console.warn(`milkviz: картинки: ${e.message}`);
      }
    }
    const byName = new Map(files.map((f) => [f.replace(/\.[^.]+$/, "").toLowerCase(), f]));
    const images = new Map();
    let loads = 0;

    // a picture file as a texture, bottom row first as the frames; its promise
    function image(file) {
      if (!images.has(file)) {
        const entry = { tex: null, w: 1, h: 1, vol: false, mip: true };
        entry.ready = fetch(base + file)
          .then((r) => (r.ok ? r.blob() : Promise.reject(new Error(`${file}: ${r.status}`))))
          .then((b) => createImageBitmap(b, { imageOrientation: "flipY" }))
          .then((bmp) => {
            const tex = gl.createTexture();
            gl.bindTexture(gl.TEXTURE_2D, tex);
            gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, bmp);
            gl.generateMipmap(gl.TEXTURE_2D);
            Object.assign(entry, { tex, w: bmp.width, h: bmp.height });
            bmp.close();
          })
          .catch((e) => console.warn(`milkviz: картинка ${e.message}`));
        images.set(file, entry);
      }
      return images.get(file);
    }

    // which file each sampler of the preset reads: sampler_<name> its own; randNN a random
    // one (whose name starts with the prefix, if any), the same for a slot in both shaders
    function pickFiles() {
      let r = (o.seed ^ Math.imul(++loads, 0x9e3779b1)) >>> 0;
      const rand = () => ((r = (Math.imul(r ^ (r >>> 15), 0x2c1b3c6d) + 0x6d2b79f5) >>> 0) / 2 ** 32);
      const slots = new Map();
      for (const sh of [shaders.warp, shaders.comp]) {
        if (!sh) continue;
        for (const sm of sh.samplers) {
          const f = /^file:(.+)$/.exec(sm.tex), rd = /^rand(\d\d):(.*)$/.exec(sm.tex);
          if (f) sm.file = byName.get(f[1].toLowerCase()) || null;
          else if (rd) {
            if (!slots.has(rd[1])) {
              const pre = rd[2].toLowerCase();
              const pool = [...byName.entries()].filter(([n]) => n.startsWith(pre)).map(([, v]) => v);
              slots.set(rd[1], pool.length ? pool[Math.floor(rand() * pool.length)] : null);
            }
            sm.file = slots.get(rd[1]);
          }
        }
      }
    }

    let loaded = false;
    // the preset's own shaders (MilkDrop 2): { warp, comp } programs with what they read
    let shaders = { warp: null, comp: null, passes: 0 };

    function dropShaders() {
      for (const k of ["warp", "comp"]) if (shaders[k]) gl.deleteProgram(shaders[k].prog.p);
      shaders = { warp: null, comp: null, passes: 0 };
    }

    // a pass's shader from the engine, compiled; null without one or when GL refuses it
    // (then that pass is drawn as in MilkDrop 1)
    function shader(stage) {
      const len = x.mv_shader(stage);
      if (!len) return null;
      const d = JSON.parse(new TextDecoder().decode(new Uint8Array(x.memory.buffer, x.mv_out(), len)));
      if (d.error) console.warn(`milkviz: ${stage ? "comp" : "warp"}: ${d.error}`);
      try {
        return { prog: compile(gl, stage ? SH_COMP_VS : SH_WARP_VS, d.glsl), samplers: d.samplers };
      } catch (e) {
        console.warn(`milkviz: ${stage ? "comp" : "warp"}: GLSL: ${e.message}`);
        return null;
      }
    }

    // what a sampler shows
    function texture(sm, prev) {
      if (sm.file) {
        const t = images.get(sm.file);
        return t && t.tex ? t : null;
      }
      const name = sm.tex;
      if (name === "main") return { tex: prev.tex, w: SIZE, h: SIZE, vol: false };
      const b = /^blur([1-3])$/.exec(name);
      if (b) return { ...blurs[b[1] * 2 - 1], vol: false };
      return noise[name] || null;
    }

    // a shader's uniforms and textures for this frame
    function apply(sh, u, prev) {
      const { p, u: loc } = sh.prog;
      gl.useProgram(p);
      for (let i = 0; i < 14; i++) if (loc[`_c${i}`]) gl.uniform4fv(loc[`_c${i}`], u.subarray(U_C + i * 4, U_C + i * 4 + 4));
      for (let i = 0; i < 8; i++) {
        const l = loc[`_q${"abcdefgh"[i]}`];
        if (l) gl.uniform4fv(l, u.subarray(U_Q + i * 4, U_Q + i * 4 + 4));
      }
      if (loc.rand_frame) gl.uniform4fv(loc.rand_frame, u.subarray(U_RAND_FRAME, U_RAND_FRAME + 4));
      if (loc.rand_preset) gl.uniform4fv(loc.rand_preset, u.subarray(U_RAND_PRESET, U_RAND_PRESET + 4));
      for (const [i, name] of ROT.entries()) {
        if (loc[name]) gl.uniformMatrix4x3fv(loc[name], false, u.subarray(U_ROT + i * 12, U_ROT + i * 12 + 12));
      }
      if (loc.u_shade) gl.uniform3fv(loc.u_shade, u.subarray(U_SHADE, U_SHADE + 12));
      if (loc.u_aspect) gl.uniform2f(loc.u_aspect, 1, 1);
      for (const [unit, sm] of sh.samplers.entries()) {
        const t = texture(sm, prev) || (sm.dim === 3 ? blank3 : blank2);
        gl.activeTexture(gl.TEXTURE0 + unit);
        gl.bindTexture(t.vol ? gl.TEXTURE_3D : gl.TEXTURE_2D, t.tex);
        gl.bindSampler(unit, samplers[`${t.mip ? "m" : ""}${sm.wrap}${sm.bilinear}`]);
        gl.uniform1i(loc[sm.name], unit);
        // texsize_<name>: of a texture the shader names by its file
        const size = loc[`texsize_${sm.name.replace(/^sampler_/, "").replace(/^(fw|fc|pw|pc)_/i, "")}`];
        if (size) gl.uniform4f(size, t.w, t.h, 1 / t.w, 1 / t.h);
      }
      for (const [name, t] of Object.entries(noise)) {
        const l = loc[`texsize_${name}`];
        if (l) gl.uniform4f(l, t.w, t.h, 1 / t.w, 1 / t.h);
      }
    }

    // the texture units back as MilkDrop 1's passes expect them
    function release(sh) {
      for (const unit of sh.samplers.keys()) {
        gl.bindSampler(unit, null);
        gl.activeTexture(gl.TEXTURE0 + unit);
        gl.bindTexture(gl.TEXTURE_2D, null);
        gl.bindTexture(gl.TEXTURE_3D, null);
      }
      gl.activeTexture(gl.TEXTURE0);
    }

    // the blur levels, from the frame before the warp (BlurPasses)
    function blurPasses(passes, u, prev) {
      gl.bindVertexArray(quadVao);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindSampler(0, samplers.falsetrue);
      for (let i = 0; i < passes; i++) {
        const src = i === 0 ? { tex: prev.tex, w: SIZE, h: SIZE } : blurs[i - 1], dst = blurs[i];
        const level = i >> 1;
        const pr = i % 2 === 0 ? blur1 : blur2;
        gl.bindFramebuffer(gl.FRAMEBUFFER, dst.fb);
        gl.viewport(0, 0, dst.w, dst.h);
        gl.useProgram(pr.p);
        gl.bindTexture(gl.TEXTURE_2D, src.tex);
        gl.uniform1i(pr.u.src, 0);
        gl.uniform4f(pr.u.srctexsize, src.w, src.h, 1 / src.w, 1 / src.h);
        gl.uniform2f(pr.u.dst, dst.w, dst.h);
        if (i % 2 === 0) {
          gl.uniform4fv(pr.u.w, B1);
          gl.uniform4fv(pr.u.d, B1D);
          gl.uniform3f(pr.u.sbw, u[U_BLUR + level * 2], u[U_BLUR + level * 2 + 1], B1DIV);
        } else {
          gl.uniform4f(pr.u.c5, B2[0], B2[1], B2D[0], B2D[1]);
          const ed = i === 1 ? u[U_BLUR + 6] : 0;
          gl.uniform4f(pr.u.c6, B2DIV, 1 - ed, ed, 5);
        }
        gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      }
      gl.bindSampler(0, null);
    }

    function load(text) {
      const bytes = typeof text === "string" ? new TextEncoder().encode(text) : new Uint8Array(text);
      // the address first: asking for room may grow the memory (and detach older views)
      const at = x.mv_text(bytes.length);
      new Uint8Array(x.memory.buffer, at, bytes.length).set(bytes);
      x.mv_load(bytes.length, SIZE, SIZE, MESH, MESH, o.seed);
      dropShaders();
      shaders = { warp: shader(0), comp: shader(1), passes: x.mv_blur_passes() };
      for (const t of frames) {
        gl.bindFramebuffer(gl.FRAMEBUFFER, t.fb);
        gl.clear(gl.COLOR_BUFFER_BIT);
      }
      loaded = true;
      if (!base) return Promise.resolve();
      pickFiles();
      const wait = [shaders.warp, shaders.comp]
        .flatMap((sh) => (sh ? sh.samplers : []))
        .filter((sm) => sm.file)
        .map((sm) => image(sm.file).ready);
      // a slow picture shows black until it comes, as a missing one does
      return Promise.race([Promise.all(wait), new Promise((r) => setTimeout(r, 5000))]);
    }

    // the draws of the engine with the given flag (BEFORE_WARP or not); before the warp they
    // go into the previous frame itself, which then can't be bound to read from: WebGL
    // refuses such a draw (a feedback loop) even if the shader never reads it
    function draws(list, before, prev) {
      gl.useProgram(draw.p);
      gl.bindVertexArray(drawVao);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, before ? blank2.tex : prev.tex);
      gl.uniform1i(draw.u.prev, 0);
      gl.enable(gl.BLEND);
      for (let i = 0; i < list.length; i += 5) {
        const flags = list[i + 1];
        if (!(flags & BEFORE_WARP) !== !before) continue;
        gl.blendFunc(gl.SRC_ALPHA, flags & ADDITIVE ? gl.ONE : gl.ONE_MINUS_SRC_ALPHA);
        gl.uniform1i(draw.u.textured, flags & TEXTURED ? 1 : 0);
        gl.uniform1f(draw.u.pointSize, new Float32Array(new Uint32Array([list[i + 4]]).buffer)[0]);
        gl.drawArrays(list[i], list[i + 2], list[i + 3]);
      }
      gl.disable(gl.BLEND);
    }

    let lastTime = null, fps = 60;

    function render(time, left, right, progress) {
      if (!loaded) return;
      if (lastTime !== null && time > lastTime) fps = fps * 0.9 + 0.1 / (time - lastTime);
      lastTime = time;
      const audio = f32(x.mv_audio(), SAMPLES * 2);
      audio.fill(0);
      if (left) audio.set(left.subarray(Math.max(0, left.length - SAMPLES)), 0);
      if (right) audio.set(right.subarray(Math.max(0, right.length - SAMPLES)), SAMPLES);
      x.mv_render(time, fps, progress || 0);
      // copied before the views below: asking for room may move the memory
      const u = shaders.warp || shaders.comp ? f32(x.mv_uniforms(), U_LEN).slice() : null;
      const mesh = f32(x.mv_mesh(), x.mv_mesh_len());
      const verts = f32(x.mv_verts(), x.mv_verts_len());
      const list = u32(x.mv_draws(), x.mv_draws_len() * 5).slice();
      const c = f32(x.mv_comp(), 22).slice();
      const [prev, next] = frames;

      gl.viewport(0, 0, SIZE, SIZE);
      gl.bindBuffer(gl.ARRAY_BUFFER, drawBuf);
      gl.bufferData(gl.ARRAY_BUFFER, verts, gl.STREAM_DRAW);
      // motion vectors go into the previous frame, before it is warped
      gl.bindFramebuffer(gl.FRAMEBUFFER, prev.fb);
      draws(list, true, prev);

      // the warp
      gl.bindFramebuffer(gl.FRAMEBUFFER, next.fb);
      gl.bindVertexArray(meshVao);
      gl.bindBuffer(gl.ARRAY_BUFFER, meshBuf);
      gl.bufferData(gl.ARRAY_BUFFER, mesh, gl.STREAM_DRAW);
      const half = MESH * MESH * 3;
      if (shaders.warp) {
        apply(shaders.warp, u, prev);
        // in two halves, for the angle's seam along the left of the middle row
        gl.uniform1f(shaders.warp.prog.u.u_seam, -Math.PI);
        gl.drawElements(gl.TRIANGLES, half, gl.UNSIGNED_SHORT, 0);
        gl.uniform1f(shaders.warp.prog.u.u_seam, Math.PI);
        gl.drawElements(gl.TRIANGLES, half, gl.UNSIGNED_SHORT, half * 2);
        release(shaders.warp);
      } else {
        gl.useProgram(warp.p);
        gl.activeTexture(gl.TEXTURE0);
        gl.bindTexture(gl.TEXTURE_2D, prev.tex);
        const wrap = c[1] ? gl.REPEAT : gl.CLAMP_TO_EDGE;
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, wrap);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, wrap);
        gl.uniform1i(warp.u.prev, 0);
        gl.uniform1f(warp.u.decay, c[0]);
        gl.drawElements(gl.TRIANGLES, MESH * MESH * 6, gl.UNSIGNED_SHORT, 0);
      }

      // the blur levels, from the frame before the warp, as MilkDrop 2 takes them
      if (shaders.passes && u) {
        blurPasses(shaders.passes, u, prev);
        gl.bindFramebuffer(gl.FRAMEBUFFER, next.fb);
        gl.viewport(0, 0, SIZE, SIZE);
      }

      // shapes, waves, borders
      draws(list, false, prev);

      // shown on the canvas
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.viewport(0, 0, canvas.width, canvas.height);
      if (shaders.comp) {
        // MilkDrop 2's composite reads the frame before this one's warp (m_lpVS[0])
        apply(shaders.comp, u, prev);
        gl.bindVertexArray(gridVao);
        gl.drawElements(gl.TRIANGLES, gridIdx.length, gl.UNSIGNED_SHORT, 0);
        release(shaders.comp);
      } else {
        gl.useProgram(comp.p);
        gl.bindVertexArray(quadVao);
        gl.activeTexture(gl.TEXTURE0);
        gl.bindTexture(gl.TEXTURE_2D, next.tex);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
        gl.uniform1i(comp.u.frame, 0);
        gl.uniform1f(comp.u.gamma, c[2]);
        gl.uniform1f(comp.u.echoZoom, c[3]);
        gl.uniform1f(comp.u.echoAlpha, c[4]);
        gl.uniform1i(comp.u.echoOrient, c[5]);
        gl.uniform4i(comp.u.effects, c[6], c[7], c[8], c[9]);
        gl.uniform3fv(comp.u.shade, c.subarray(10, 22));
        gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      }
      gl.bindVertexArray(null);
      frames = [next, prev];
    }

    function destroy() {
      dropShaders();
      for (const t of [...frames, ...blurs]) {
        gl.deleteTexture(t.tex);
        gl.deleteFramebuffer(t.fb);
      }
      for (const t of [...Object.values(noise), ...images.values(), blank2, blank3]) if (t.tex) gl.deleteTexture(t.tex);
      images.clear();
      for (const sm of Object.values(samplers)) gl.deleteSampler(sm);
      for (const b of [meshBuf, meshIdx, drawBuf, quadBuf, gridBuf, gridIdxBuf]) gl.deleteBuffer(b);
      for (const v of [meshVao, drawVao, quadVao, gridVao]) gl.deleteVertexArray(v);
      for (const p of [warp, draw, comp, blur1, blur2]) gl.deleteProgram(p.p);
      loaded = false;
    }

    return { load, render, destroy, version: () => x.mv_version() };
  }

  global.MilkViz = { create, version: VERSION };
})(typeof window !== "undefined" ? window : globalThis);
