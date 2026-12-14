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
 *   await viz.load(presetText);              // a .milk file's text; the one before plays
 *                                            // on until its shaders are compiled and the
 *                                            // pictures it reads there (5 s at most): it
 *                                            // resolves when the new one starts
 *   viz.render(seconds, left, right);        // each frame: the last 576 samples of each
 *                                            // channel (Float32Array, −1..1)
 *   viz.destroy();
 *
 * This file may be inlined into a page: it must never contain a closing script tag.
 */
(function (global) {
  "use strict";

  // the module's version (semver); every change raises it, see CHANGELOG.md
  const VERSION = "0.7.0";

  // the frame drawn into is this many pixels a side (the canvas shows it scaled), and the
  // cells of the warp mesh across and down, unless the options say otherwise
  const SIZE = 512;
  const MESH = 48;
  // samples a channel the engine takes
  const SAMPLES = 576;
  // draw flags (milkviz::engine)
  const ADDITIVE = 1, TEXTURED = 2, BEFORE_WARP = 4, SMOOTH = 8;

  const WARP_VS = `#version 300 es
in vec2 pos; in vec2 uv; in float alpha;
out vec2 vUv; out float vA;
void main() { vUv = uv; vA = alpha; gl_Position = vec4(pos, 0.0, 1.0); }`;

  // the previous frame where the mesh says, darkened by decay
  // a triangle projectM's warp leaves NaN (marked by the engine with a huge u, NAN_UV): Mesa
  // reads a NaN coordinate at the frame's corner — the four corners blended when the frame
  // wraps, the bottom right one when it is clamped
  const WARP_FS = `#version 300 es
precision highp float;
uniform sampler2D prev; uniform float decay; uniform bool keepAlpha;
in vec2 vUv; in float vA; out vec4 color;
void main() {
  vec2 t = abs(vUv.x) > 1.0e20 ? vec2(1.0, 0.0) : vUv;
  vec4 c = texture(prev, t);
  // projectM's warp: (decay, decay, decay, 1) times the frame, so its alpha stays
  color = vec4(c.rgb * decay, keepAlpha ? vA * c.a : vA);
}`;

  const DRAW_VS = `#version 300 es
in vec2 pos; in vec4 rgba; in vec2 uv;
uniform float pointSize;
out vec4 vColor; out vec2 vUv;
void main() { vColor = rgba; vUv = uv; gl_PointSize = pointSize; gl_Position = vec4(pos, 0.0, 1.0); }`;

  // shapes, waves, borders: their color, times the previous frame for textured shapes
  const DRAW_FS = `#version 300 es
precision mediump float;
uniform sampler2D prev; uniform bool textured, texAlpha, smoothLine;
in vec4 vColor; in vec2 vUv; out vec4 color;
void main() {
  // projectM's smooth lines (the engine's SMOOTH): u across in pixels, v the reach
  if (smoothLine) { color = vec4(vColor.rgb, vColor.a * clamp(vUv.y - abs(vUv.x), 0.0, 1.0)); return; }
  // MilkDrop: the alpha the vertex's only; projectM: times the frame's (texAlpha)
  vec4 t = texture(prev, vUv);
  color = textured ? vec4(t.rgb * vColor.rgb, vColor.a * (texAlpha ? t.a : 1.0)) : vColor;
}`;

  // MilkDrop 1 shows the frame on a quad a pixel larger than the window all round, its uv 0
  // to 1 (ShowToUser_NoShaders), so with Direct3D 9's pixel centres pixel x of a width w
  // reads the frame at (x + 0.5) / (w + 1) from the left, y the same from the top: the
  // picture a little smaller, read between texels. squeeze: that uv as a scale and offset
  // of the window's own.
  const COMP_VS = `#version 300 es
in vec2 pos;
uniform vec4 squeeze;
out vec2 vUv;
void main() { vUv = (pos * 0.5 + 0.5) * squeeze.xy + squeeze.zw; gl_Position = vec4(pos, 0.0, 1.0); }`;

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
in vec2 pos; in vec2 uv; in float alpha;
uniform vec2 u_aspect; uniform float u_seam;
out vec4 v_diffuse; out vec4 v_uv; out vec2 v_rad_ang;
void main() {
  vec2 p = pos * u_aspect;
  float ang = pos == vec2(0.0) ? 0.0 : atan(p.y, p.x);
  // the left half of the middle row: -pi for the bottom half, pi for the top
  if (pos.y == 0.0 && pos.x < 0.0) ang = u_seam;
  // its alpha: the new preset's share in a soft change (MilkDrop: _vDiffuse.w)
  v_diffuse = vec4(1.0, 1.0, 1.0, alpha);
  v_uv = vec4(uv.x, 1.0 - uv.y, pos.x * 0.5 + 0.5, 0.5 - pos.y * 0.5);
  v_rad_ang = vec2(length(p), ang);
  gl_Position = vec4(pos, 0.0, 1.0);
}`;

  // the hue of the corners, mixed for each vertex of the composite grid
  const SH_COMP_VS = `#version 300 es
in vec2 pos; in vec2 uv; in vec2 ra; in float alpha;
uniform vec3 u_shade[4];
out vec4 v_diffuse; out vec2 v_uv; out vec2 v_rad_ang;
void main() {
  float x = pos.x * 0.5 + 0.5, y = pos.y * 0.5 + 0.5;
  v_diffuse = vec4(u_shade[0] * x * y + u_shade[1] * (1.0 - x) * y
    + u_shade[2] * x * (1.0 - y) + u_shade[3] * (1.0 - x) * (1.0 - y), alpha);
  v_uv = uv; v_rad_ang = ra;
  gl_Position = vec4(pos, 0.0, 1.0);
}`;

  const BLUR_VS = `#version 300 es
in vec2 pos;
void main() { gl_Position = vec4(pos, 0.0, 1.0); }`;

  // MilkDrop 2's blur passes (data/blur1_ps.fx, blur2_ps.fx: Nullsoft, BSD-3-Clause):
  // a long horizontal pass, then a short vertical one. uv as Direct3D 9 gave it: a
  // pixel's corner, v up the screen (MilkDrop draws the quad upside down, so each pass
  // turns the picture over, and two passes put it back). pm 1 and 2: as projectM's
  // (Blur1/Blur2FragmentShaderGlsl330): uv in GL, a pixel's centre, the vertical pass not
  // moved a texel to the right; its first pass turns the picture over and the rest work on
  // it upside down (its composite reads the levels so), so in our frame the horizontal
  // passes move a texel up (1, the first) or down (2, the rest).
  const BLUR_HEAD = `#version 300 es
precision highp float;
uniform sampler2D src; uniform vec4 srctexsize; uniform vec2 dst; uniform int pm;
out vec4 color;
vec3 at(vec2 uv) { return texture(src, pm == 0 ? vec2(uv.x, 1.0 - uv.y) : uv).rgb; }
vec2 corner() {
  if (pm == 0) return vec2((gl_FragCoord.x - 0.5) / dst.x, (gl_FragCoord.y + 0.5) / dst.y);
  return gl_FragCoord.xy / dst;
}
`;
  const BLUR1_FS = BLUR_HEAD + `
uniform vec4 w; uniform vec4 d; uniform vec3 sbw;
void main() {
  vec2 uv2 = corner() + srctexsize.zw * vec2(1.0, pm == 2 ? -1.0 : 1.0);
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
  vec2 uv2 = uv + srctexsize.zw * vec2(pm == 0 ? 1.0 : 0.0, 0.0);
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
    U_SHADE = 391, U_ROT_COMP = 403, U_LEN = 451;
  const ROT = ["s", "d", "f", "vf", "uf", "rand"].flatMap((k) => [1, 2, 3, 4].map((n) => `rot_${k}${n}`));

  // A program in two steps: begin() hands the sources to the driver and asks nothing back
  // (any question waits for the compiler: the page stalls), finish() reads the result. In
  // between the driver compiles on its own (KHR_parallel_shader_compile says when it's done).
  function begin(gl, vs, fs) {
    const p = gl.createProgram(), parts = [];
    for (const [type, src] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) {
      const s = gl.createShader(type);
      gl.shaderSource(s, src);
      gl.compileShader(s);
      gl.attachShader(p, s);
      parts.push(s);
    }
    // the same places in every program: one vertex array serves several
    for (const [i, name] of ["pos", "uv", "ra", "alpha"].entries()) gl.bindAttribLocation(p, i, name);
    gl.linkProgram(p);
    return { p, parts };
  }
  function abandon(gl, job) {
    for (const s of job.parts) gl.deleteShader(s);
    gl.deleteProgram(job.p);
  }
  function finish(gl, { p, parts }) {
    try {
      for (const s of parts) if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
      if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
    } catch (e) {
      gl.deleteProgram(p);
      throw e;
    } finally {
      for (const s of parts) gl.deleteShader(s);
    }
    const u = {};
    const n = gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS);
    for (let i = 0; i < n; i++) {
      const name = gl.getActiveUniform(p, i).name.replace(/\[0\]$/, "");
      u[name] = gl.getUniformLocation(p, name);
    }
    return { p, u, a: (name) => gl.getAttribLocation(p, name) };
  }
  const compile = (gl, vs, fs) => finish(gl, begin(gl, vs, fs));

  // a frame: a texture to draw into and read from
  function target(gl, w, h) {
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

  // Options: wasm, seed, textures, and what setup() changes later: width, height (the
  // frame's pixels: any shape, the engine and the shaders take its aspect; `size` both),
  // meshX, meshY (cells; meshY even), profile ("milkdrop" or "projectm": whose drawing, see
  // milkviz::engine::Profile).
  async function create(canvas, options) {
    const o = Object.assign({ wasm: "milkviz.wasm", seed: (Math.random() * 2 ** 32) >>> 0,
      size: SIZE, meshX: MESH, meshY: MESH, profile: "milkdrop" }, options);
    if (!o.width) o.width = o.size;
    if (!o.height) o.height = o.size;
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
    const blur1 = compile(gl, BLUR_VS, BLUR1_FS);
    const blur2 = compile(gl, BLUR_VS, BLUR2_FS);
    // what depends on the size and the mesh: made by setup()
    let fw = 0, fh = 0, meshX = 0, meshY = 0, frames = [], blurs = [], gridIdx = [];
    // both frames to black, their alpha a
    function clearFrames(a) {
      gl.clearColor(0, 0, 0, a);
      for (const t of frames) {
        gl.bindFramebuffer(gl.FRAMEBUFFER, t.fb);
        gl.clear(gl.COLOR_BUFFER_BIT);
      }
      gl.clearColor(0, 0, 0, 1);
    }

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

    // the composite grid (MilkDrop 2) and the mesh's triangles: by setup()
    const gridBuf = gl.createBuffer(), gridIdxBuf = gl.createBuffer();
    const gridVao = gl.createVertexArray();
    gl.bindVertexArray(gridVao);
    gl.bindBuffer(gl.ARRAY_BUFFER, gridBuf);
    for (const [i, n, off] of [[0, 2, 0], [1, 2, 8], [2, 2, 16]]) {
      gl.enableVertexAttribArray(i);
      gl.vertexAttribPointer(i, n, gl.FLOAT, false, 24, off);
    }
    // each vertex's alpha, its own buffer: 1, but in a soft change
    const gridAlphaBuf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, gridAlphaBuf);
    gl.enableVertexAttribArray(3);
    gl.vertexAttribPointer(3, 1, gl.FLOAT, false, 4, 0);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gridIdxBuf);
    gl.bindVertexArray(null);
    let gridVerts = new Float32Array(0), gridAlpha = new Float32Array(0), gridBlended = false, gridProfile = null;

    // the mesh: vertices change each frame, the triangles only with its size
    const meshBuf = gl.createBuffer(), meshIdx = gl.createBuffer();
    const meshVao = gl.createVertexArray();
    gl.bindVertexArray(meshVao);
    gl.bindBuffer(gl.ARRAY_BUFFER, meshBuf);
    for (const [i, n, off] of [[0, 2, 0], [1, 2, 8], [3, 1, 16]]) {
      gl.enableVertexAttribArray(i);
      gl.vertexAttribPointer(i, n, gl.FLOAT, false, 20, off);
    }
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, meshIdx);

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
    // one (whose name starts with the prefix, if any), the same for a slot in both shaders;
    // the random ones of the last preset loaded — `picked()`, { "00": file, … }
    let picked = {};
    function pickFiles(set) {
      let r = (o.seed ^ Math.imul(++loads, 0x9e3779b1)) >>> 0;
      const rand = () => ((r = (Math.imul(r ^ (r >>> 15), 0x2c1b3c6d) + 0x6d2b79f5) >>> 0) / 2 ** 32);
      const slots = new Map();
      for (const sh of set) {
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
      picked = Object.fromEntries([...slots].filter(([, v]) => v));
    }

    let loaded = false;
    // the preset's own shaders (MilkDrop 2): { warp, comp } programs with what they read
    // and in a soft change the preset before's, until it is over
    const NONE = { warp: null, comp: null, passes: 0 };
    let shaders = NONE, oldShaders = NONE;

    function drop(set) {
      for (const k of ["warp", "comp"]) if (set[k]) gl.deleteProgram(set[k].prog.p);
    }
    function dropShaders() {
      drop(shaders);
      drop(oldShaders);
      shaders = oldShaders = NONE;
    }

    // the description of a pass's shader (mv_shader: 0 warp, 1 composite; 2 and 3 those of
    // the preset translated ahead), null without one
    function describe(stage) {
      const len = x.mv_shader(stage);
      if (!len) return null;
      return JSON.parse(new TextDecoder().decode(new Uint8Array(x.memory.buffer, x.mv_out(), len)));
    }
    const vertexOf = (stage) => (stage % 2 ? SH_COMP_VS : SH_WARP_VS);
    // a pass's shader, compiled (from `job`, begun ahead, if there is one); null without one
    // or when GL refuses it (then that pass is drawn as in MilkDrop 1)
    function shader(stage, d, job) {
      if (!d) return null;
      const name = stage % 2 ? "comp" : "warp";
      if (d.error) console.warn(`milkviz: ${name}: ${d.error}`);
      try {
        return { prog: job ? finish(gl, job) : compile(gl, vertexOf(stage), d.glsl), samplers: d.samplers };
      } catch (e) {
        console.warn(`milkviz: ${name}: GLSL: ${e.message}`);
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
      if (name === "main") return { tex: prev.tex, w: fw, h: fh, vol: false };
      const b = /^blur([1-3])$/.exec(name);
      if (b) return { ...blurs[b[1] * 2 - 1], vol: false };
      return noise[name] || null;
    }

    // a shader's uniforms and textures for this frame
    // comp: the composite shader — its rot_rand1…4 are its own (MilkDrop draws them for
    // each shader it hands values to)
    // `wrap`: the warp pass's bTexWrap (the projectM profile's unit-0 sampler)
    function apply(sh, u, prev, comp, wrap) {
      const unit0 = wrap === undefined ? null
        : ["sampler_main", ...sh.samplers.filter((sm) => sm.tex === "main").map((sm) => sm.name)]
          .map((n) => [n.replace(/^sampler_/, ""), n]).sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0))[0][1];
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
        const at = comp && i >= 20 ? U_ROT_COMP + (i - 20) * 12 : U_ROT + i * 12;
        if (loc[name]) gl.uniformMatrix4x3fv(loc[name], false, u.subarray(at, at + 12));
      }
      if (loc.u_shade) gl.uniform3fv(loc.u_shade, u.subarray(U_SHADE, U_SHADE + 12));
      // as the engine's mesh: the shorter side's share of the longer
      if (loc.u_aspect) gl.uniform2f(loc.u_aspect, fh > fw ? fw / fh : 1, fw > fh ? fh / fw : 1);
      for (const [unit, sm] of sh.samplers.entries()) {
        const t = texture(sm, prev) || (sm.dim === 3 ? blank3 : blank2);
        gl.activeTexture(gl.TEXTURE0 + unit);
        gl.bindTexture(t.vol ? gl.TEXTURE_3D : gl.TEXTURE_2D, t.tex);
        // projectM loads picture files without their mip levels; its warp pass binds its own
        // sampler on unit 0 (the first of the frame's samplers by name, "main" counted
        // always): wrapping by bTexWrap, bilinear
        const pm = o.profile === "projectm";
        const mip = t.mip && !pm ? "m" : "";
        if (pm && wrap !== undefined && sm.name === unit0) gl.bindSampler(unit, samplers[`${!!wrap}true`]);
        else gl.bindSampler(unit, samplers[`${mip}${sm.wrap}${sm.bilinear}`]);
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
        const src = i === 0 ? { tex: prev.tex, w: fw, h: fh } : blurs[i - 1], dst = blurs[i];
        const level = i >> 1;
        const pr = i % 2 === 0 ? blur1 : blur2;
        gl.bindFramebuffer(gl.FRAMEBUFFER, dst.fb);
        gl.viewport(0, 0, dst.w, dst.h);
        gl.useProgram(pr.p);
        gl.bindTexture(gl.TEXTURE_2D, src.tex);
        gl.uniform1i(pr.u.src, 0);
        gl.uniform4f(pr.u.srctexsize, src.w, src.h, 1 / src.w, 1 / src.h);
        gl.uniform2f(pr.u.dst, dst.w, dst.h);
        gl.uniform1i(pr.u.pm, o.profile !== "projectm" ? 0 : i === 0 ? 1 : 2);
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

    // The frame's size, the mesh and the profile (each optional); the frames start black.
    // Takes effect for the next load(): the engine is made for them there.
    function setup(opts = {}) {
      if (opts.size !== undefined && opts.width === undefined) opts = { ...opts, width: opts.size, height: opts.size };
      for (const k of ["width", "height", "meshX", "meshY", "profile", "seed"]) if (opts[k] !== undefined) o[k] = opts[k];
      const w = Math.max(16, Math.min(4096, o.width | 0)), h = Math.max(16, Math.min(4096, o.height | 0));
      const mx = Math.max(8, Math.min(192, o.meshX | 0)), my = Math.max(8, Math.min(144, (o.meshY | 0) & ~1));
      if (w !== fw || h !== fh || gridProfile !== o.profile) {
        for (const t of [...frames, ...blurs]) {
          gl.deleteTexture(t.tex);
          gl.deleteFramebuffer(t.fb);
        }
        fw = w;
        fh = h;
        frames = [target(gl, fw, fh), target(gl, fw, fh)];
        // projectM's frame starts as a new texture: all 0, its alpha too (textured shapes
        // multiply by it)
        if (o.profile === "projectm") clearFrames(0);
        blurs = blurSizes(fw, fh).map(([bw, bh]) => target(gl, bw, bh));
        const n = x.mv_comp_grid(fw, fh);
        gridVerts = new Float32Array(x.memory.buffer, x.mv_out(), n).slice();
        // projectM keeps the Direct3D 9 half texel in its composite grid's u/v (in GL it
        // moves a point-sampled picture by a pixel)
        if (o.profile === "projectm") {
          for (let i = 0; i < n; i += 6) {
            gridVerts[i + 2] += 0.5 / fw;
            gridVerts[i + 3] += 0.5 / fh;
          }
        }
        gridProfile = o.profile;
        gridAlpha = new Float32Array(n / 6).fill(1);
        gridBlended = false;
        gl.bindBuffer(gl.ARRAY_BUFFER, gridAlphaBuf);
        gl.bufferData(gl.ARRAY_BUFFER, gridAlpha, gl.DYNAMIC_DRAW);
        gridIdx = new Uint16Array(x.memory.buffer, x.mv_comp_index(), x.mv_comp_index_len()).slice();
        gl.bindVertexArray(null);
        gl.bindBuffer(gl.ARRAY_BUFFER, gridBuf);
        gl.bufferData(gl.ARRAY_BUFFER, gridVerts, gl.STATIC_DRAW);
        gl.bindVertexArray(gridVao);
        gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, gridIdx, gl.STATIC_DRAW);
        gl.bindVertexArray(null);
      }
      if (mx !== meshX || my !== meshY) {
        meshX = mx;
        meshY = my;
        const idx = new Uint16Array(meshX * meshY * 6);
        let k = 0;
        for (let y = 0; y < meshY; y++) {
          for (let xx = 0; xx < meshX; xx++) {
            const i = y * (meshX + 1) + xx;
            idx.set([i, i + 1, i + meshX + 1, i + meshX + 1, i + 1, i + meshX + 2], k);
            k += 6;
          }
        }
        gl.bindVertexArray(meshVao);
        gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, idx, gl.STATIC_DRAW);
        gl.bindVertexArray(null);
      }
    }
    setup();

    // the pictures the samplers read (pickFiles first), or 5 s: a slow one shows black until
    // it comes, as a missing one does
    function pictures(list) {
      const wait = list.filter((sm) => sm.file).map((sm) => image(sm.file).ready);
      return Promise.race([Promise.all(wait), new Promise((r) => setTimeout(r, 5000))]);
    }
    const samplersOf = (...sets) => sets.flatMap((sh) => (sh ? sh.samplers : []));

    function put(bytes) {
      // the address first: asking for room may grow the memory (and detach older views)
      const at = x.mv_text(bytes.length);
      new Uint8Array(x.memory.buffer, at, bytes.length).set(bytes);
    }

    // the preset starts: the engine, its shaders (descriptions `d` and programs `jobs` begun
    // ahead, or now)
    function start(bytes, blend, keep, d, jobs) {
      put(bytes);
      const soft = loaded && blend > 0;
      x.mv_load(bytes.length, fw, fh, meshX, meshY, o.seed, o.profile === "projectm" ? 1 : 0, soft ? blend : 0);
      if (soft) {
        // the shaders of the preset playing now stay for the change (one changing before: gone)
        drop(oldShaders);
        oldShaders = shaders;
      } else dropShaders();
      d = d || [describe(0), describe(1)];
      shaders = { warp: shader(0, d[0], jobs && jobs[0]), comp: shader(1, d[1], jobs && jobs[1]), passes: x.mv_blur_passes() };
      if (!keep && !soft) clearFrames(o.profile === "projectm" ? 0 : 1);
      loaded = true;
    }

    // A preset: its text; `blend` seconds of a soft change from the one before (0: cut),
    // `keep`: go on from the picture there is (MilkDrop does), not from black. The one
    // playing goes on until the new one is ready — its shaders compiled (the driver does it
    // on its own while frames are drawn), the pictures they read there (5 s at most) — and
    // the promise resolves when it starts; a later load() makes an earlier one give up.
    // `now`: at once, compiling in this call (a change of size or mesh needs it so).
    let ticket = 0;
    const parallel = gl.getExtension("KHR_parallel_shader_compile");
    async function load(text, { blend = 0, keep = false, now = false } = {}) {
      const my = ++ticket;
      const bytes = typeof text === "string" ? new TextEncoder().encode(text) : new Uint8Array(text);
      if (now || !loaded) {
        start(bytes, blend, keep);
        if (!base) return;
        pickFiles([shaders.warp, shaders.comp]);
        return pictures(samplersOf(shaders.warp, shaders.comp, oldShaders.warp, oldShaders.comp));
      }
      put(bytes);
      x.mv_translate(bytes.length, o.profile === "projectm" ? 1 : 0);
      const d = [describe(2), describe(3)];
      const jobs = d.map((sd, stage) => (sd ? begin(gl, vertexOf(stage), sd.glsl) : null));
      const pics = base ? (pickFiles(d), pictures(samplersOf(...d))) : null;
      // asked once a frame or so; without the extension the driver gets a few frames (the
      // question then waits for whatever is left); a lost context answers nothing: 5 s
      await new Promise((resolve) => {
        let n = 0;
        const done = (j) => !j || (parallel ? gl.getProgramParameter(j.p, parallel.COMPLETION_STATUS_KHR) : n > 3);
        const tick = () => {
          if (my !== ticket || jobs.every(done) || ++n > 300) resolve();
          else setTimeout(tick, 16);
        };
        tick();
      });
      if (pics) await pics;
      if (my !== ticket) {
        for (const j of jobs) if (j) abandon(gl, j);
        return;
      }
      start(bytes, blend, keep, d, jobs);
    }

    // the draws of the engine with the given flag (BEFORE_WARP or not); before the warp they
    // go into the previous frame itself, which then can't be bound to read from: WebGL
    // refuses such a draw (a feedback loop) even if the shader never reads it
    // textured shapes read the frame as the stage the warp and blur left in MilkDrop:
    // bilinear, wrapping by bTexWrap after the warp without shader (WarpedBlit_NoShaders),
    // always after a warp shader (RestoreShaderParams), clamped after blur (BlurPasses);
    // projectM's: wrapping, by the nearest texel
    function draws(list, before, prev, wrap) {
      gl.useProgram(draw.p);
      gl.bindVertexArray(drawVao);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, before ? blank2.tex : prev.tex);
      gl.bindSampler(0, o.profile === "projectm" ? samplers.truefalse : samplers[`${!!wrap}true`]);
      gl.uniform1i(draw.u.prev, 0);
      gl.enable(gl.BLEND);
      for (let i = 0; i < list.length; i += 5) {
        const flags = list[i + 1];
        if (!(flags & BEFORE_WARP) !== !before) continue;
        gl.blendFunc(gl.SRC_ALPHA, flags & ADDITIVE ? gl.ONE : gl.ONE_MINUS_SRC_ALPHA);
        gl.uniform1i(draw.u.textured, flags & TEXTURED ? 1 : 0);
        gl.uniform1i(draw.u.smoothLine, flags & SMOOTH ? 1 : 0);
        gl.uniform1i(draw.u.texAlpha, o.profile === "projectm" ? 1 : 0);
        gl.uniform1f(draw.u.pointSize, new Float32Array(new Uint32Array([list[i + 4]]).buffer)[0]);
        gl.drawArrays(list[i], list[i + 2], list[i + 3]);
      }
      gl.disable(gl.BLEND);
      gl.bindSampler(0, null);
    }

    // the composite grid's alphas in a change: the warp mesh's at the same place
    // (MilkDrop takes them from there too), bilinear between its vertices
    function gridAlphas(mesh) {
      const across = meshX + 1;
      for (let i = 0; i < gridAlpha.length; i++) {
        const gx = Math.min(Math.max((gridVerts[i * 6] * 0.5 + 0.5) * meshX, 0), meshX);
        const gy = Math.min(Math.max((gridVerts[i * 6 + 1] * 0.5 + 0.5) * meshY, 0), meshY);
        const x0 = Math.min(Math.floor(gx), meshX - 1), y0 = Math.min(Math.floor(gy), meshY - 1);
        const dx = gx - x0, dy = gy - y0;
        const a = (xx, yy) => mesh[((y0 + yy) * across + x0 + xx) * 5 + 4];
        gridAlpha[i] = a(0, 0) * (1 - dx) * (1 - dy) + a(1, 0) * dx * (1 - dy) + a(0, 1) * (1 - dx) * dy + a(1, 1) * dx * dy;
      }
      gl.bindBuffer(gl.ARRAY_BUFFER, gridAlphaBuf);
      gl.bufferSubData(gl.ARRAY_BUFFER, 0, gridAlpha);
      gridBlended = true;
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
      // a soft change goes on: the old preset's shaders drawn too; over: theirs go
      const blending = !!x.mv_blending();
      if (!blending && (oldShaders.warp || oldShaders.comp)) {
        drop(oldShaders);
        oldShaders = NONE;
      }
      const old = blending ? oldShaders : NONE;
      // copied before the views below: asking for room may move the memory
      const u = shaders.warp || shaders.comp || shaders.passes ? f32(x.mv_uniforms(), U_LEN).slice() : null;
      const ou = old.warp || old.comp || old.passes ? f32(x.mv_old_uniforms(), U_LEN).slice() : null;
      const mesh = f32(x.mv_mesh(), x.mv_mesh_len());
      const verts = f32(x.mv_verts(), x.mv_verts_len());
      const list = u32(x.mv_draws(), x.mv_draws_len() * 5).slice();
      const c = f32(x.mv_comp(), 22).slice();
      const [prev, next] = frames;

      gl.viewport(0, 0, fw, fh);
      gl.bindBuffer(gl.ARRAY_BUFFER, drawBuf);
      gl.bufferData(gl.ARRAY_BUFFER, verts, gl.STREAM_DRAW);
      // motion vectors go into the previous frame, before it is warped
      gl.bindFramebuffer(gl.FRAMEBUFFER, prev.fb);
      draws(list, true, prev);

      // the warp; in a change with a shader on either side, as MilkDrop draws it: the old
      // preset's pass, then the new one's over it by the alpha of each vertex (both through
      // the mixed mesh); without shaders the mixed mesh alone does it
      gl.bindFramebuffer(gl.FRAMEBUFFER, next.fb);
      gl.bindVertexArray(meshVao);
      gl.bindBuffer(gl.ARRAY_BUFFER, meshBuf);
      gl.bufferData(gl.ARRAY_BUFFER, mesh, gl.STREAM_DRAW);
      const half = meshX * meshY * 3;
      const warpPass = (sh, uu) => {
        if (sh) {
          apply(sh, uu, prev, false, o.profile === "projectm" ? !!c[1] : undefined);
          // in two halves, for the angle's seam along the left of the middle row
          gl.uniform1f(sh.prog.u.u_seam, -Math.PI);
          gl.drawElements(gl.TRIANGLES, half, gl.UNSIGNED_SHORT, 0);
          gl.uniform1f(sh.prog.u.u_seam, Math.PI);
          gl.drawElements(gl.TRIANGLES, half, gl.UNSIGNED_SHORT, half * 2);
          release(sh);
        } else {
          gl.useProgram(warp.p);
          gl.activeTexture(gl.TEXTURE0);
          gl.bindTexture(gl.TEXTURE_2D, prev.tex);
          const wrap = c[1] ? gl.REPEAT : gl.CLAMP_TO_EDGE;
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, wrap);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, wrap);
          gl.uniform1i(warp.u.prev, 0);
          gl.uniform1f(warp.u.decay, c[0]);
          gl.uniform1i(warp.u.keepAlpha, o.profile === "projectm" && !blending ? 1 : 0);
          gl.drawElements(gl.TRIANGLES, meshX * meshY * 6, gl.UNSIGNED_SHORT, 0);
        }
      };
      // over what is there by the source's alpha (or its inverse), the target's alpha kept
      const over = (flip) => {
        gl.enable(gl.BLEND);
        if (flip) gl.blendFuncSeparate(gl.ONE_MINUS_SRC_ALPHA, gl.SRC_ALPHA, gl.ZERO, gl.ONE);
        else gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ZERO, gl.ONE);
      };
      if (blending && (old.warp || shaders.warp)) {
        warpPass(old.warp, ou);
        over(false);
        warpPass(shaders.warp, u);
        gl.disable(gl.BLEND);
      } else warpPass(shaders.warp, u);

      // the blur levels, from the frame before the warp, as MilkDrop 2 takes them (for
      // the shaders of both presets in a change)
      const passes = Math.max(shaders.passes, old.passes);
      if (passes && (u || ou)) {
        blurPasses(passes, u || ou, prev);
        gl.bindFramebuffer(gl.FRAMEBUFFER, next.fb);
        gl.viewport(0, 0, fw, fh);
      }

      // shapes, waves, borders
      draws(list, false, prev, !(passes && (u || ou)) && (shaders.warp ? true : !!c[1]));

      // shown on the canvas; in a change as MilkDrop: both composite shaders — the old
      // one's, the new one's over it by the vertices' alpha; only the new preset has one —
      // the plain composite, then it over that; only the old one — the plain composite,
      // then the old shader over it by the inverse alpha
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.viewport(0, 0, canvas.width, canvas.height);
      if (blending) gridAlphas(mesh);
      else if (gridBlended) {
        gridAlpha.fill(1);
        gl.bindBuffer(gl.ARRAY_BUFFER, gridAlphaBuf);
        gl.bufferSubData(gl.ARRAY_BUFFER, 0, gridAlpha);
        gridBlended = false;
      }
      const compPass = (sh, uu) => {
        if (sh) {
          // MilkDrop 2's composite reads the frame before this one's warp (m_lpVS[0]), with
          // this frame's motion vectors in it; projectM's reads the frame just drawn
          apply(sh, uu, o.profile === "projectm" ? next : prev, true);
          gl.bindVertexArray(gridVao);
          gl.drawElements(gl.TRIANGLES, gridIdx.length, gl.UNSIGNED_SHORT, 0);
          release(sh);
        } else {
          gl.useProgram(comp.p);
          gl.bindVertexArray(quadVao);
          gl.activeTexture(gl.TEXTURE0);
          gl.bindTexture(gl.TEXTURE_2D, next.tex);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
          gl.uniform1i(comp.u.frame, 0);
          {
            const w = canvas.width, h = canvas.height, kx = w / (w + 1), ky = h / (h + 1);
            // projectM: the same quad with GL's pixel centres, half a pixel in on each side
            if (o.profile === "projectm") gl.uniform4f(comp.u.squeeze, kx, ky, 0.5 / (w + 1), 0.5 / (h + 1));
            else gl.uniform4f(comp.u.squeeze, kx, ky, 0, 1 / (h + 1));
          }
          gl.uniform1f(comp.u.gamma, c[2]);
          gl.uniform1f(comp.u.echoZoom, c[3]);
          gl.uniform1f(comp.u.echoAlpha, c[4]);
          gl.uniform1i(comp.u.echoOrient, c[5]);
          gl.uniform4i(comp.u.effects, c[6], c[7], c[8], c[9]);
          gl.uniform3fv(comp.u.shade, c.subarray(10, 22));
          gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
        }
      };
      if (blending && (old.comp || shaders.comp)) {
        compPass(old.comp && shaders.comp ? old.comp : null, ou);
        over(!shaders.comp);
        if (shaders.comp) compPass(shaders.comp, u);
        else compPass(old.comp, ou);
        gl.disable(gl.BLEND);
      } else compPass(shaders.comp, u);
      gl.bindVertexArray(null);
      frames = [next, prev];
    }

    function destroy() {
      ticket++;
      dropShaders();
      for (const t of [...frames, ...blurs]) {
        gl.deleteTexture(t.tex);
        gl.deleteFramebuffer(t.fb);
      }
      for (const t of [...Object.values(noise), ...images.values(), blank2, blank3]) if (t.tex) gl.deleteTexture(t.tex);
      images.clear();
      for (const sm of Object.values(samplers)) gl.deleteSampler(sm);
      for (const b of [meshBuf, meshIdx, drawBuf, quadBuf, gridBuf, gridIdxBuf, gridAlphaBuf]) gl.deleteBuffer(b);
      for (const v of [meshVao, drawVao, quadVao, gridVao]) gl.deleteVertexArray(v);
      for (const p of [warp, draw, comp, blur1, blur2]) gl.deleteProgram(p.p);
      loaded = false;
    }

    // the last frame's sound levels: [bass, mid, treb, bass_att, mid_att, treb_att]
    const levels = () => Array.from(f32(x.mv_levels(), 6));

    return { load, render, destroy, setup, levels, gl, picked: () => ({ ...picked }), version: () => x.mv_version(),
      // the engine's memory, bytes (a player's debug page)
      memory: () => x.memory.buffer.byteLength };
  }

  // --- the plugin: presets in turn, settings and their menu over the picture --------------

  // What each profile starts from (the programs' own defaults, from their sources):
  // MilkDrop 2 (plugin.cpp: 16 s and up to 10 more at random, a random order, hard cuts
  // off at 2.5, a 48×36 mesh, 30 frames a second, the frame as big as the window: "auto"), projectM
  // 4 (ProjectM.hpp: 30 s give or take 1 at random, hard cuts off at 2.0 and not before 20
  // s, a 32×24 mesh, 35 frames a second).
  const PROFILES = {
    milkdrop: { time: 16, rand: 10, blend: 2.7, order: "random", cuts: false, cutLevel: 2.5, mesh: "48x36", size: 0, fps: 30, name: "off" },
    projectm: { time: 30, rand: 1, blend: 3, order: "random", cuts: false, cutLevel: 2, mesh: "32x24", size: 0, fps: 35, name: "off" },
  };
  // settings of the plugin itself, not a profile's (a profile changed: kept)
  const VIEW = { kind: "all", showFps: false };
  // the values each setting takes, in the menu's order
  const CHOICES = {
    profile: ["milkdrop", "projectm"],
    time: [5, 8, 10, 12, 16, 20, 25, 30, 45, 60, 90, 120],
    rand: [0, 1, 2, 3, 5, 10, 15, 20],
    // a soft change's seconds (0: a cut)
    blend: [0, 1, 1.7, 2.7, 3, 5, 8],
    order: ["random", "sequential"],
    cuts: [false, true],
    cutLevel: [1.5, 2, 2.5, 3, 3.5, 4, 5],
    mesh: ["24x18", "32x24", "48x36", "64x48", "96x72", "128x96"],
    // the frame's height (its width by the canvas's shape), at most the canvas's; 0: the
    // canvas's own pixels
    size: [0, 1080, 720, 480, 360, 240],
    fps: [24, 30, 35, 60, 0],
    name: ["off", "change", "always"],
    // all: but the flashing ones; every: those too (shown only when asked for)
    kind: ["all", "1", "2", "every"],
    showFps: [false, true],
  };
  // a projectM hard cut waits this long after a preset starts (m_hardCutDuration)
  const PM_CUT_WAIT = 20;
  // MilkDrop's hard cut threshold falls back with this half-life, s (m_fHardCutHalflife)
  const MD_CUT_HALFLIFE = 60;

  const TEXT = {
    en: {
      title: "MilkDrop settings", profile: "Profile", time: "Preset time", rand: "Random extra",
      blend: "Soft change", dot: ".",
      order: "Order", random: "random", sequential: "in turn", cuts: "Cut on loud beats",
      cutLevel: "Loudness to cut", mesh: "Mesh", size: "Resolution", auto: "the window's",
      fps: "Frames a second", unlimited: "as the screen", showFps: "Show FPS", name: "Preset name", off: "off",
      change: "on a change", always: "always", on: "on", next: "Next preset", prev: "Previous preset",
      lock: "Lock preset", locked: "preset locked", unlocked: "preset unlocked",
      reset: "Reset to defaults", wasReset: "settings reset", kind: "Presets", all: "all", every: "all, flashing too",
      keys: "↑↓ choose  ←→ Enter change  Esc close", hint: "M or a click — menu",
      none: "no presets", s: "s",
    },
    ru: {
      title: "Настройки MilkDrop", profile: "Профиль", time: "Время пресета", rand: "Случайная добавка",
      blend: "Плавный переход", dot: ",",
      order: "Порядок", random: "случайный", sequential: "по очереди", cuts: "Смена на громких битах",
      cutLevel: "Громкость для смены", mesh: "Сетка", size: "Разрешение", auto: "как окно",
      fps: "Кадров в секунду", unlimited: "как экран", showFps: "Показывать FPS", name: "Название пресета", off: "нет",
      change: "при смене", always: "всегда", on: "да", next: "Следующий пресет", prev: "Предыдущий пресет",
      lock: "Закрепить пресет", locked: "пресет закреплён", unlocked: "пресет откреплён",
      reset: "Сбросить по умолчанию", wasReset: "настройки сброшены", kind: "Пресеты", all: "все", every: "все, с мигающими",
      keys: "↑↓ выбор  ←→ Enter изменить  Esc закрыть", hint: "M или щелчок — меню",
      none: "нет пресетов", s: "с",
    },
    uk: {
      title: "Налаштування MilkDrop", profile: "Профіль", time: "Час пресета", rand: "Випадкова додача",
      blend: "Плавний перехід", dot: ",",
      order: "Порядок", random: "випадковий", sequential: "по черзі", cuts: "Зміна на гучних бітах",
      cutLevel: "Гучність для зміни", mesh: "Сітка", size: "Роздільність", auto: "як вікно",
      fps: "Кадрів на секунду", unlimited: "як екран", showFps: "Показувати FPS", name: "Назва пресета", off: "ні",
      change: "при зміні", always: "завжди", on: "так", next: "Наступний пресет", prev: "Попередній пресет",
      lock: "Закріпити пресет", locked: "пресет закріплено", unlocked: "пресет відкріплено",
      reset: "Скинути до типових", wasReset: "налаштування скинуто", kind: "Пресети", all: "усі", every: "усі, з блимаючими",
      keys: "↑↓ вибір  ←→ Enter змінити  Esc закрити", hint: "M або клацання — меню",
      none: "немає пресетів", s: "с",
    },
  };

  const OVERLAY_VS = `#version 300 es
in vec2 pos;
out vec2 vUv;
void main() { vUv = pos * 0.5 + 0.5; gl_Position = vec4(pos, 0.0, 1.0); }`;
  const OVERLAY_FS = `#version 300 es
precision mediump float;
uniform sampler2D text;
in vec2 vUv; out vec4 color;
void main() { color = texture(text, vUv); }`;

  // The plugin on a canvas, on its own: it picks and changes the presets, keeps its
  // settings (localStorage), draws its menu over the picture and takes its keys and
  // clicks when the canvas has the focus. The page only gives it the sound each frame.
  //
  //   const viz = await MilkViz.attach(canvas, {
  //     wasm, textures,                 // as create()
  //     presets: "/milkdrop/presets/",  // where the presets are
  //     list: "starter.txt",            // their paths there, a line each (or an array)
  //     first: "own/a.milk\t2",         // optional: the preset to start with (a line as in
  //                                     // the list; added to it if it is not there) when
  //                                     // none played before (the last one is kept)
  //     lang: "ru",                     // en, ru, uk
  //     font: "monospace",              // the menu's font (CSS)
  //     storage: "milkviz" });          // the localStorage key of the settings
  //   viz.frame(seconds, left, right);  // each animation frame
  //   viz.stats();                      // { frames, fps, ticks, memory }: for a debug page
  //   viz.destroy();
  async function attach(canvas, options) {
    const o = Object.assign({ presets: "", list: [], lang: "en", font: "monospace", storage: "milkviz" }, options);
    const T = TEXT[o.lang] || TEXT.en;
    const win = canvas.ownerDocument.defaultView || global;

    // the settings: the profile's, with what the visitor changed
    const S = (() => {
      let saved = {};
      try { saved = JSON.parse(win.localStorage.getItem(o.storage) || "{}") || {}; } catch { /* none */ }
      const profile = CHOICES.profile.includes(saved.profile) ? saved.profile : "milkdrop";
      const out = { profile, ...VIEW, ...PROFILES[profile] };
      for (const k of [...Object.keys(PROFILES.milkdrop), ...Object.keys(VIEW)]) if (CHOICES[k].includes(saved[k])) out[k] = saved[k];
      return out;
    })();
    const save = () => { try { win.localStorage.setItem(o.storage, JSON.stringify(S)); } catch { /* private mode */ } };
    const mesh = () => S.mesh.split("x").map(Number);

    const viz = await create(canvas, { wasm: o.wasm, textures: o.textures, seed: o.seed, width: SIZE, height: SIZE,
      meshX: mesh()[0], meshY: mesh()[1], profile: S.profile });
    const gl = viz.gl;

    const base = o.presets ? String(o.presets).replace(/\/?$/, "/") : "";
    // every preset of the list: its path and version (a tab and 1 or 2 after the path:
    // MilkDrop 2 shaders or not; none — unknown, shown whatever the filter), then `flash`
    // for a preset that flashes the picture several times a second (a danger to people
    // with photosensitive epilepsy): shown only when the filter is "every"
    let lines = Array.isArray(o.list) ? o.list.slice() : [];
    if (!Array.isArray(o.list)) {
      try {
        const r = await fetch(new URL(o.list, new URL(base || "./", win.location.href)));
        if (r.ok) lines = (await r.text()).split("\n");
      } catch (e) {
        console.warn(`milkviz: список пресетов: ${e.message}`);
      }
    }
    const line = (l) => {
      const [p, v, f] = String(l).trim().split("\t");
      return { p: p.trim(), v: Number(v) || 0, flash: (f || "").trim() === "flash" };
    };
    const every = lines.map((l) => String(l).trim()).filter((l) => l && !l.startsWith("#")).map(line);
    // the preset to start with: once, when the plugin opens (if the filter lets it through),
    // the one that played last before it, kept in localStorage (`<storage>.last`); none —
    // `first`, then one in turn
    const first = o.first ? line(o.first) : null;
    const LAST = `${o.storage}.last`;
    let last = "";
    try { last = win.localStorage.getItem(LAST) || ""; } catch { /* none */ }
    if (first && first.p && !every.some((x) => x.p === first.p)) every.unshift(first);
    // the presets the filter lets through (the setting "kind": all, 1, 2 — none of them
    // flashing — or every)
    const filtered = () => every.filter((x) => S.kind === "every"
      || (!x.flash && (S.kind === "all" || !x.v || String(x.v) === S.kind))).map((x) => x.p);
    let list = filtered();
    const url = (p) => base + p.split("/").map(encodeURIComponent).join("/");
    const title = (p) => (p ? p.split("/").pop().replace(/\.milk$/i, "") : "");

    // --- presets in turn -------------------------------------------------------------
    let at = -1, text = null, history = [], loading = false, failed = 0, locked = false;
    let drawn = 0, ticks = 0, drawnAt = 0, fpsText = "", fpsDrawn = 0, fpsTicks = 0;
    let t0 = null, now = 0, startAt = 0, nextAt = 0, frames = 0;
    let mdThresh = S.cutLevel * 2, pmVolPrev = 0;
    let rnd = (o.seed ?? (Math.random() * 2 ** 32)) >>> 0 || 1;
    const random = () => { rnd ^= rnd << 13; rnd >>>= 0; rnd ^= rnd >>> 17; rnd ^= rnd << 5; rnd >>>= 0; return rnd / 2 ** 32; };
    // a normal deviate (projectM's random preset time)
    const gauss = () => Math.sqrt(-2 * Math.log(1 - random())) * Math.cos(2 * Math.PI * random());
    function schedule() {
      startAt = now;
      const extra = S.profile === "projectm" ? S.rand * gauss() : S.rand * random();
      nextAt = now + Math.max(1, S.time + extra);
      // MilkDrop makes a hard cut soon after a change less likely
      mdThresh *= 2;
    }
    // the preset at i (of the list, round), the old one playing until it is there; one
    // that does not come — the next one, five times at most (no endless round of misses)
    // `blend`: seconds of a soft change (0: a cut; the first preset: from black)
    async function go(i, remember = true, blend = 0) {
      if (!list.length || loading) return;
      loading = true;
      try {
        for (let k = (i % list.length + list.length) % list.length; failed < 5; k = pick(k)) {
          const p = list[k];
          try {
            const r = await fetch(url(p));
            if (!r.ok) throw new Error(`${r.status}`);
            const body = await r.arrayBuffer();
            if (remember && at >= 0) history = [...history.slice(-49), at];
            at = k;
            text = body;
            failed = 0;
            if (p !== last) {
              last = p;
              try { win.localStorage.setItem(LAST, p); } catch { /* private mode */ }
            }
            await viz.load(text, { blend, keep: true });
            schedule();
            if (S.name === "change") flash(title(p), 3);
            return;
          } catch (e) {
            console.warn(`milkviz: ${p}: ${e.message}`);
            failed++;
          }
        }
      } finally {
        loading = false;
        dirty = true;
      }
    }
    // the one after `from`: the next in the list, or another at random
    const pick = (from = at) => (S.order === "sequential" || list.length < 2 ? (from + 1) % list.length
      : (from + 1 + Math.floor(random() * (list.length - 1))) % list.length);
    // asked for (a key, the menu, the time): five more tries after misses
    // the change's seconds: by the time — the setting; asked for (N, B, the menu) —
    // MilkDrop's shorter user blend, 1.7 s (m_fBlendTimeUser), at most the setting
    const userBlend = () => (S.profile === "projectm" ? S.blend : Math.min(S.blend, 1.7));
    const next = (blend = userBlend()) => { failed = 0; return go(pick(), true, blend); };
    const prev = () => {
      failed = 0;
      return history.length ? go(history.pop(), false, userBlend())
        : S.order === "sequential" ? go(at - 1, false, userBlend()) : null;
    };

    // a hard cut on a loud beat, as each program decides it
    function cut(lv) {
      if (!S.cuts || locked || loading) return false;
      if (S.profile === "projectm") {
        const vol = (lv[0] + lv[1] + lv[2]) * 0.333;
        const hit = frames > 50 && vol - pmVolPrev > S.cutLevel && now - startAt > PM_CUT_WAIT;
        pmVolPrev = vol;
        return hit;
      }
      if (lv[0] + lv[1] + lv[2] > mdThresh * 3) return true;
      const fps = S.fps || 60;
      mdThresh = (mdThresh - S.cutLevel) * Math.exp(-1.3863 / (MD_CUT_HALFLIFE * fps)) + S.cutLevel;
      return false;
    }

    // --- the settings' effects -------------------------------------------------------
    // The frame's pixels: the canvas's own (its shape whatever it is; drawn 1:1, nothing
    // stretched), or fewer of the same shape — the setting's height, the width by the
    // shape; 2048 at most a side, even numbers
    function frameDims() {
      const cw = canvas.width, ch = canvas.height;
      let h = S.size ? Math.min(S.size, ch) : ch, w = h * cw / ch;
      const k = Math.min(1, 2048 / Math.max(w, h));
      return [Math.max(16, Math.round(w * k / 2) * 2), Math.max(16, Math.round(h * k / 2) * 2)];
    }
    let built = "";
    function rebuild() {
      const [w, h] = frameDims(), [mx, my] = mesh();
      built = `${w}x${h}`;
      viz.setup({ width: w, height: h, meshX: mx, meshY: my, profile: S.profile });
      if (text) viz.load(text, { now: true });
    }

    // --- the overlay: the menu, the preset's name, short notes ----------------------
    const paper = canvas.ownerDocument.createElement("canvas");
    const pen = paper.getContext("2d");
    const overlay = compile(gl, OVERLAY_VS, OVERLAY_FS);
    const overlayTex = gl.createTexture();
    const quad = gl.createBuffer(), quadVao = gl.createVertexArray();
    gl.bindVertexArray(quadVao);
    gl.bindBuffer(gl.ARRAY_BUFFER, quad);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 8, 0);
    gl.bindVertexArray(null);
    let dirty = true, shown = false, menu = false, sel = 0, note = "", noteUntil = 0, rows = [];
    // the menu's box on the canvas (its pixels), as last drawn: a click out of it closes it
    let box = null;

    function flash(t, seconds = 2) {
      note = t;
      noteUntil = now + seconds;
      dirty = true;
    }
    const secs = (v) => `${v} ${T.s}`;
    // the menu's rows: a setting (key) or an action (act)
    const ITEMS = [
      { key: "profile", show: (v) => (v === "projectm" ? "projectM" : "MilkDrop") },
      { key: "time", show: secs },
      { key: "rand", show: (v) => (S.profile === "projectm" ? `± ${secs(v)}` : `+ 0…${secs(v)}`) },
      { key: "blend", show: (v) => (v ? secs(String(v).replace(".", T.dot)) : T.off) },
      { key: "order", show: (v) => T[v] },
      { key: "cuts", show: (v) => (v ? T.on : T.off) },
      { key: "cutLevel", show: (v) => String(v) },
      { key: "mesh", show: (v) => v.replace("x", "×") },
      { key: "size", show: (v) => `${v ? `${v}p` : T.auto} (${frameDims().join("×")})` },
      { key: "fps", show: (v) => (v ? String(v) : T.unlimited) },
      { key: "name", show: (v) => T[v] },
      { key: "kind", show: (v) => (v === "all" || v === "every" ? T[v] : `MilkDrop ${v}`) },
      { key: "showFps", show: (v) => (v ? T.on : T.off) },
      { act: "next", label: T.next, show: () => "N" },
      { act: "prev", label: T.prev, show: () => "B" },
      { act: "lock", label: T.lock, show: () => `${locked ? T.on : T.off}  L` },
      { act: "reset", label: T.reset, show: () => "" },
    ];
    function change(item, back) {
      if (item.act === "next") return next();
      if (item.act === "prev") return prev();
      if (item.act === "lock") return lock();
      if (item.act === "reset") return reset();
      if (item.key === "kind") {
        const k = CHOICES.kind, n = k.length;
        return refilter(k[(k.indexOf(S.kind) + (back ? n - 1 : 1)) % n]);
      }
      const c = CHOICES[item.key], i = c.indexOf(S[item.key]);
      const v = c[(i + (back ? c.length - 1 : 1)) % c.length];
      if (item.key === "profile") {
        // a profile brings its own values with it
        Object.assign(S, { profile: v }, PROFILES[v]);
        rebuild();
      } else {
        S[item.key] = v;
        if (["mesh", "size"].includes(item.key)) rebuild();
        if (["time", "rand"].includes(item.key)) schedule();
        if (item.key === "cutLevel") mdThresh = S.cutLevel * 2;
      }
      save();
      dirty = true;
    }
    // everything back as it comes: the MilkDrop profile with its values, the plugin's own
    // settings off
    function reset() {
      const kind = S.kind;
      Object.assign(S, { profile: "milkdrop" }, VIEW, PROFILES.milkdrop);
      if (S.kind !== kind) { const k = S.kind; S.kind = kind; refilter(k); }
      rebuild();
      schedule();
      mdThresh = S.cutLevel * 2;
      save();
      flash(T.wasReset);
    }
    // another filter: the list again, the history gone (its places were of the old list);
    // the preset playing stays if it passes, otherwise the next one that does
    function refilter(kind) {
      const playing = at >= 0 ? list[at] : null;
      S.kind = kind;
      save();
      list = filtered();
      history = [];
      at = playing ? list.indexOf(playing) : -1;
      dirty = true;
      if (at < 0 && list.length) next();
    }
    function lock() {
      locked = !locked;
      flash(locked ? T.locked : T.unlocked);
    }

    // the overlay's picture: drawn again only when something in it changes
    function paint() {
      const w = canvas.width, h = canvas.height;
      if (paper.width !== w || paper.height !== h) Object.assign(paper, { width: w, height: h });
      pen.clearRect(0, 0, w, h);
      const px = Math.max(10, Math.round(Math.min(w, h) / 30)), lh = Math.round(px * 1.35), m = Math.round(px * 0.8);
      pen.font = `${px}px ${o.font}`;
      pen.textBaseline = "top";
      // letters with a dark outline: readable on any picture without a strip under them
      const outlined = (s, x, y, color, align = "left") => {
        pen.textAlign = align;
        pen.lineJoin = "round";
        pen.lineWidth = Math.max(2, px / 5);
        pen.strokeStyle = "rgba(0,0,0,0.9)";
        pen.strokeText(s, x, y);
        pen.fillStyle = color;
        pen.fillText(s, x, y);
      };
      const shadowed = (s, x, y, color, align = "left") => {
        pen.textAlign = align;
        pen.fillStyle = "rgba(0,0,0,0.85)";
        pen.fillText(s, x + 1, y + 1);
        pen.fillStyle = color;
        pen.fillText(s, x, y);
      };
      rows = [];
      if (menu) {
        const items = ITEMS.map((it) => ({ label: it.label || T[it.key], value: it.show(it.key ? S[it.key] : null) }));
        const lw = Math.max(...items.map((i) => pen.measureText(i.label).width));
        const vw = Math.max(...items.map((i) => pen.measureText(`‹ ${i.value} ›`).width));
        const kw = pen.measureText(T.keys).width;
        // the version on the title's line, on the right: the script's, and the module's if
        // it isn't the same (a cached one)
        const wv = viz.version(), wasmV = `${Math.floor(wv / 10000)}.${Math.floor(wv / 100) % 100}.${wv % 100}`;
        const ver = `milkviz ${VERSION}${wasmV === VERSION ? "" : ` / ${wasmV}`}`;
        const tw = pen.measureText(T.title).width + px * 3 + pen.measureText(ver).width;
        const bw = Math.min(w - 2 * m, Math.max(lw + px * 3 + vw, kw, tw) + 2 * m), bh = (items.length + 3) * lh + 2 * m;
        pen.fillStyle = "rgba(0,0,0,0.6)";
        pen.fillRect(m, m, bw, bh);
        box = { x: m, y: m, w: bw, h: bh };
        let y = 2 * m;
        shadowed(T.title, 2 * m, y, "#8ab4ff");
        shadowed(ver, bw - pen.measureText(ver).width, y, "#9aa0aa");
        y += lh * 1.5;
        items.forEach((it, i) => {
          const on = i === sel, color = on ? "#ffd23f" : "#ffffff";
          const value = ITEMS[i].act ? it.value : on ? `‹ ${it.value} ›` : it.value;
          // the row's text, for a click: from its label to the end of its value
          const vx = 2 * m + lw + px * 3;
          const end = it.value ? vx + pen.measureText(value).width : 2 * m + pen.measureText(`  ${it.label}`).width;
          rows.push({ x: 2 * m, w: end - 2 * m, y, h: lh, i });
          shadowed("  " + it.label, 2 * m, y, color);
          // the picked row's mark: a solid equilateral triangle drawn, not a font's ► (long
          // and flat in some), as the player's play mark; the width of "► ", the letters' height
          if (on) {
            const sp = pen.measureText("  ").width, th = px * 0.62, tw = th * 0.866, ty = y + (lh - th) / 2 - (lh - px) / 2;
            const tx = 2 * m + (sp / 2 - tw) / 2;
            for (const [dx, dy, c] of [[1, 1, "rgba(0,0,0,0.85)"], [0, 0, color]]) {
              pen.beginPath();
              pen.moveTo(tx + dx, ty + dy);
              pen.lineTo(tx + dx + tw, ty + dy + th / 2);
              pen.lineTo(tx + dx, ty + dy + th);
              pen.closePath();
              pen.fillStyle = c;
              pen.fill();
            }
          }
          shadowed(value, vx, y, on ? color : "#cfd8e3");
          y += lh;
        });
        y += lh * 0.5;
        shadowed(T.keys, 2 * m, y, "#9aa0aa");
      }
      const name = list.length ? title(list[at]) : T.none;
      // the preset's name at the top right (MilkDrop shows it there), a note under it; no
      // strip under them, the letters outlined (the menu has its own strip); a long one in as
      // many lines as it takes (by words, a word too long for a line by letters). Gives
      // where the next one goes.
      const lines = (t, room) => {
        const out = [];
        let cur = "";
        for (const word of t.split(/\s+/).filter(Boolean)) {
          const tryLine = cur ? `${cur} ${word}` : word;
          if (pen.measureText(tryLine).width <= room) { cur = tryLine; continue; }
          if (cur) out.push(cur);
          cur = "";
          for (const ch of word) {
            if (cur && pen.measureText(cur + ch).width > room) { out.push(cur); cur = ""; }
            cur += ch;
          }
        }
        if (cur) out.push(cur);
        return out;
      };
      const corner = (t, y, color) => {
        for (const l of lines(t, w - 3 * m)) {
          outlined(l, w - m, y, color, "right");
          y += lh;
        }
        return y;
      };
      const noting = note && noteUntil > now && !menu;
      let y = m;
      if (S.name === "always" || (noting && note === name)) y = corner(name, y, "#ffffff");
      if (noting && note !== name) corner(note, y, "#ffd23f");
      // frames a second at the bottom left, away from the name and the notes: the digits
      // only, outlined, no strip (the menu covers it)
      if (S.showFps && fpsText && !menu) outlined(fpsText, m, h - m - lh, "#ffffff");
      shown = menu || S.name === "always" || noting || (S.showFps && !!fpsText);
      if (shown) {
        gl.bindTexture(gl.TEXTURE_2D, overlayTex);
        gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true);
        gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, paper);
        gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
        gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
      }
      dirty = false;
    }
    function drawOverlay() {
      if (note && noteUntil <= now) { note = ""; dirty = true; }
      if (dirty) paint();
      if (!shown) return;
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.useProgram(overlay.p);
      gl.bindVertexArray(quadVao);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, overlayTex);
      gl.uniform1i(overlay.u.text, 0);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      gl.disable(gl.BLEND);
      gl.bindVertexArray(null);
    }

    // --- keys and clicks: the plugin's own, while the canvas has the focus -------------
    if (!canvas.hasAttribute("tabindex")) canvas.tabIndex = 0;
    function onKey(e) {
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      // Shift+M is the page's (the player: where the plugin shows)
      if (e.shiftKey && e.code === "KeyM") return;
      let done = true;
      if (menu) {
        const n = ITEMS.length;
        if (e.code === "ArrowUp") sel = (sel + n - 1) % n;
        else if (e.code === "ArrowDown") sel = (sel + 1) % n;
        else if (["ArrowLeft", "ArrowRight", "Enter", "NumpadEnter", "Space"].includes(e.code)) change(ITEMS[sel], e.code === "ArrowLeft" || e.shiftKey);
        else if (e.code === "Escape" || e.code === "KeyM") menu = false;
        else done = false;
      } else if (e.code === "KeyM") { menu = true; note = ""; }
      else if (e.code === "KeyN") next();
      else if (e.code === "KeyB") prev();
      else if (e.code === "KeyL") lock();
      else done = false;
      if (!done) return;
      e.preventDefault();
      e.stopPropagation();
      dirty = true;
    }
    function onPointer(e) {
      if (e.button) return;
      const r = canvas.getBoundingClientRect();
      const x = (e.clientX - r.left) * (canvas.width / r.width);
      const y = (e.clientY - r.top) * (canvas.height / r.height);
      if (menu) {
        // a row's text changes it; the box elsewhere does nothing; out of the box: closed
        const row = rows.find((o) => x >= o.x && x < o.x + o.w && y >= o.y && y < o.y + o.h);
        const inBox = box && x >= box.x && x < box.x + box.w && y >= box.y && y < box.y + box.h;
        if (row) {
          sel = row.i;
          change(ITEMS[sel], e.shiftKey);
        } else if (!inBox) menu = false;
        else return;
      } else if (canvas.ownerDocument.activeElement === canvas) { menu = true; note = ""; }
      else flash(T.hint);
      dirty = true;
    }
    // the hint on getting the focus, for a few seconds; not when the focus comes straight
    // back: a page that moves the canvas (its window drawn again) takes it away and gives
    // it back in a moment (a moved element may lose the focus without a blur event: the
    // frames note when it had it, too)
    let blurredAt = -Infinity, focusedAt = -Infinity;
    const onBlur = () => { blurredAt = win.performance.now(); };
    const onFocus = () => {
      const t = win.performance.now();
      if (menu || t - blurredAt < 1000 || t - focusedAt < 1000) return;
      flash(T.hint, 3);
    };
    canvas.addEventListener("keydown", onKey);
    canvas.addEventListener("pointerdown", onPointer);
    canvas.addEventListener("focus", onFocus);
    canvas.addEventListener("blur", onBlur);

    // --- each frame --------------------------------------------------------------------
    let lastDraw = -1;
    function frame(seconds, left, right) {
      if (t0 === null) t0 = seconds;
      now = seconds - t0;
      if (canvas.ownerDocument.activeElement === canvas) focusedAt = win.performance.now();
      // the canvas in the screen's pixels; not on the screen: nothing to draw
      if (!canvas.clientWidth || !canvas.clientHeight) return;
      const dpr = win.devicePixelRatio || 1;
      const cw = Math.max(1, Math.round(canvas.clientWidth * dpr)), ch = Math.max(1, Math.round(canvas.clientHeight * dpr));
      if (canvas.width !== cw || canvas.height !== ch) {
        canvas.width = cw;
        canvas.height = ch;
        dirty = true;
      }
      if (built !== frameDims().join("x")) rebuild();
      // the first preset (not again and again when none comes)
      if (at < 0 && !loading && list.length && failed < 5) {
        const start = failed ? "" : [last, first && first.p].find((x) => x && list.includes(x));
        go(start ? list.indexOf(start) : pick());
      }
      // the FPS corner: frames drawn / the browser's own frames (each call is one of its
      // animation frames: it falls when the page can't keep up), over the last second
      ticks++;
      if (now - drawnAt >= 1) {
        const span = now - drawnAt;
        fpsDrawn = drawn / span;
        fpsTicks = ticks / span;
        const v = `${Math.round(fpsDrawn)} / ${Math.round(fpsTicks)} fps`;
        if (S.showFps && v !== fpsText) dirty = true;
        fpsText = v;
        drawn = 0;
        ticks = 0;
        drawnAt = now;
      }
      if (S.fps && lastDraw >= 0 && now - lastDraw < 1 / S.fps - 0.002) return;
      lastDraw = now;
      frames++;
      drawn++;
      viz.render(now, left, right, nextAt > startAt ? Math.min(1, (now - startAt) / (nextAt - startAt)) : 0);
      // a hard cut on a beat: no blend; the time: the setting's
      if (text && !locked && !loading) {
        if (cut(viz.levels())) next(0);
        else if (now >= nextAt) next(S.blend);
      }
      drawOverlay();
    }

    function destroy() {
      canvas.removeEventListener("keydown", onKey);
      canvas.removeEventListener("pointerdown", onPointer);
      canvas.removeEventListener("focus", onFocus);
      canvas.removeEventListener("blur", onBlur);
      gl.deleteTexture(overlayTex);
      gl.deleteBuffer(quad);
      gl.deleteVertexArray(quadVao);
      gl.deleteProgram(overlay.p);
      viz.destroy();
    }

    return {
      frame, destroy, next, prev, lock,
      menu: (on = !menu) => { menu = on; dirty = true; },
      settings: () => ({ ...S }),
      preset: () => (at >= 0 ? list[at] : null),
      version: viz.version,
      // for a debug page: the frames drawn so far, the last second's frames drawn and the
      // browser's frames a second (the FPS corner's two), the engine's memory in bytes
      stats: () => ({ frames, fps: fpsDrawn, ticks: fpsTicks, memory: viz.memory() }),
    };
  }

  global.MilkViz = { create, attach, profiles: PROFILES, version: VERSION };
})(typeof window !== "undefined" ? window : globalThis);
