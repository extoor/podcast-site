/*!
 * milkviz — plays MilkDrop presets (.milk) on a <canvas> with WebGL2.
 *   The engine (milkviz.wasm, Rust) runs the preset's equations each frame and says what
 *   to draw; this file draws it: the previous frame warped through a mesh and darkened,
 *   shapes, waves and borders on top, then shown with gamma, echo and the color effects.
 * No dependencies. MIT License.
 *
 * Usage:
 *   const viz = await MilkViz.create(canvas, { wasm: "/player/milkviz.<hash>.wasm" });
 *   viz.load(presetText);                    // a .milk file's text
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

  function compile(gl, vs, fs) {
    const p = gl.createProgram();
    for (const [type, src] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) {
      const s = gl.createShader(type);
      gl.shaderSource(s, src);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
      gl.attachShader(p, s);
    }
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
  function target(gl) {
    const tex = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, SIZE, SIZE, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    const fb = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
    gl.clearColor(0, 0, 0, 1);
    gl.clear(gl.COLOR_BUFFER_BIT);
    return { tex, fb };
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

    let loaded = false;

    function load(text) {
      const bytes = typeof text === "string" ? new TextEncoder().encode(text) : new Uint8Array(text);
      // the address first: asking for room may grow the memory (and detach older views)
      const at = x.mv_text(bytes.length);
      new Uint8Array(x.memory.buffer, at, bytes.length).set(bytes);
      x.mv_load(bytes.length, SIZE, SIZE, MESH, MESH, o.seed);
      for (const t of frames) {
        gl.bindFramebuffer(gl.FRAMEBUFFER, t.fb);
        gl.clear(gl.COLOR_BUFFER_BIT);
      }
      loaded = true;
    }

    // the draws of the engine with the given flag (BEFORE_WARP or not)
    function draws(list, before, prev) {
      gl.useProgram(draw.p);
      gl.bindVertexArray(drawVao);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, prev.tex);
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
      gl.useProgram(warp.p);
      gl.bindVertexArray(meshVao);
      gl.bindBuffer(gl.ARRAY_BUFFER, meshBuf);
      gl.bufferData(gl.ARRAY_BUFFER, mesh, gl.STREAM_DRAW);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, prev.tex);
      const wrap = c[1] ? gl.REPEAT : gl.CLAMP_TO_EDGE;
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, wrap);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, wrap);
      gl.uniform1i(warp.u.prev, 0);
      gl.uniform1f(warp.u.decay, c[0]);
      gl.drawElements(gl.TRIANGLES, MESH * MESH * 6, gl.UNSIGNED_SHORT, 0);

      // shapes, waves, borders
      draws(list, false, prev);

      // shown on the canvas
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.useProgram(comp.p);
      gl.bindVertexArray(quadVao);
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
      gl.bindVertexArray(null);
      frames = [next, prev];
    }

    function destroy() {
      for (const t of frames) {
        gl.deleteTexture(t.tex);
        gl.deleteFramebuffer(t.fb);
      }
      for (const b of [meshBuf, meshIdx, drawBuf, quadBuf]) gl.deleteBuffer(b);
      for (const v of [meshVao, drawVao, quadVao]) gl.deleteVertexArray(v);
      for (const p of [warp, draw, comp]) gl.deleteProgram(p.p);
      loaded = false;
    }

    return { load, render, destroy, version: () => x.mv_version() };
  }

  global.MilkViz = { create, version: VERSION };
})(typeof window !== "undefined" ? window : globalThis);
