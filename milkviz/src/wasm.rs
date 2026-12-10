//! The WebAssembly interface, for the page (`web/milkviz`). Plain exported functions, no
//! generated glue: one engine at a time; the preset's text and the sound pass through
//! buffers in the module's memory, the frame comes back the same way. Addresses are asked
//! for before each use (memory moves when it grows).
//!
//! 1. `mv_text(len)` → where to put the preset's bytes; `mv_load(len, w, h, mx, my, seed)`;
//! 2. each frame: the last 576 samples of each channel at `mv_audio()` (left, then right),
//!    `mv_render(time, fps, progress)`;
//! 3. read the frame: `mv_mesh()` (`mv_mesh_len()` floats), `mv_verts()` (`mv_verts_len()`
//!    floats), `mv_draws()` (`mv_draws_len()` draws of 5 words: mode, flags, first, count,
//!    point size as f32 bits), `mv_comp()` ([`COMP`] floats, see [`comp`]).
//!
//! MilkDrop 2 presets also have pixel shaders:
//!
//! - after `mv_load`: `mv_shader(0)` (warp) and `mv_shader(1)` (composite) put a JSON
//!   description at `mv_out()` and return its length (0: that pass has no shader):
//!   `{"glsl": …, "samplers": [{"name", "dim", "tex", "wrap", "bilinear"}], "texsizes":
//!   […], "error": … or null}`; `tex` is `main`, `blur1`…`blur3`, a noise texture's name,
//!   `rand03:prefix` or `file:name`; `mv_blur_passes()` — how many blur passes to draw;
//! - each frame after `mv_render`: `mv_uniforms()`, [`UNIFORMS`] floats (see
//!   [`uniforms`]);
//! - once: `mv_noise(i)` puts noise texture `i` (of `md2::NOISE`) at `mv_out()` and
//!   returns its bytes; `mv_comp_grid(w, h)` the composite grid's vertices at `mv_out()`
//!   (6 floats each) and returns their floats, `mv_comp_index()` its triangles (u16,
//!   `mv_comp_index_len()`).

// Exports need #[unsafe(no_mangle)]; nothing else here is unsafe.
#![allow(unsafe_code)]

use crate::engine::{Engine, Frame, Options, Profile};
use crate::hlsl::{Glsl, Texture};
use crate::md2::{self, Uniforms};
use crate::preset::Preset;
use crate::sound::SAMPLES;
use std::sync::Mutex;

/// Floats of `mv_comp`.
pub const COMP: usize = 22;
/// Floats of `mv_uniforms`.
pub const UNIFORMS: usize = 56 + 32 + 4 + 4 + 24 * 12 + 7 + 12;

struct State {
    engine: Option<Engine>,
    text: Vec<u8>,
    audio: Vec<f32>,
    draws: Vec<u32>,
    comp: [f32; COMP],
    levels: [f32; 6],
    uniforms: Vec<f32>,
    out: Vec<u8>,
    index: Vec<u16>,
}

static STATE: Mutex<State> = Mutex::new(State {
    engine: None,
    text: Vec::new(),
    audio: Vec::new(),
    draws: Vec::new(),
    comp: [0.0; COMP],
    levels: [0.0; 6],
    uniforms: Vec::new(),
    out: Vec::new(),
    index: Vec::new(),
});

/// The shaders' values in the order of `mv_uniforms`: `_c0`…`_c13` (4 each), q1…q32,
/// rand_frame, rand_preset, `rot_s1`…`rot_rand4` (12 each: an HLSL float4x3 row by row,
/// the columns of the GLSL mat4x3), the blur passes' scale and bias of levels 1–3 and the
/// edge darkening, the composite corners' hue (4 × rgb, see `md2::Uniforms::shade`).
fn uniforms(u: &Uniforms, out: &mut Vec<f32>) {
    out.clear();
    for c in &u.c {
        out.extend_from_slice(c);
    }
    out.extend_from_slice(&u.q);
    out.extend_from_slice(&u.rand_frame);
    out.extend_from_slice(&u.rand_preset);
    for r in &u.rot {
        out.extend_from_slice(r);
    }
    out.extend_from_slice(&u.blur);
    for s in &u.shade {
        out.extend_from_slice(s);
    }
}

fn json_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c if (c as u32) < 0x20 || c == '<' => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn describe(g: &Glsl, error: &Option<String>) -> String {
    let samplers: Vec<String> = g
        .samplers
        .iter()
        .map(|s| {
            let tex = match &s.texture {
                Texture::Main => "main".to_string(),
                Texture::Blur(n) => format!("blur{n}"),
                Texture::Noise(n) => n.clone(),
                Texture::Rand(k, p) => format!("rand{k:02}:{p}"),
                Texture::File(f) => format!("file:{f}"),
            };
            format!(
                "{{\"name\":{},\"dim\":{},\"tex\":{},\"wrap\":{},\"bilinear\":{}}}",
                json_str(&s.name),
                s.dim,
                json_str(&tex),
                s.wrap,
                s.bilinear
            )
        })
        .collect();
    let sizes: Vec<String> = g.texsizes.iter().map(|t| json_str(t)).collect();
    format!(
        "{{\"glsl\":{},\"samplers\":[{}],\"texsizes\":[{}],\"error\":{}}}",
        json_str(&g.text),
        samplers.join(","),
        sizes.join(","),
        error.as_deref().map_or("null".to_string(), json_str)
    )
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    f(&mut STATE.lock().unwrap_or_else(|e| e.into_inner()))
}

/// The composite's values in the order of `mv_comp`: decay, wrap, gamma, echo zoom, echo
/// alpha, echo orientation, brighten, darken, solarize, invert, then the hue of the four
/// corners (top left, top right, bottom left, bottom right), r g b each.
fn comp(f: &Frame) -> [f32; COMP] {
    let c = &f.comp;
    let b = |x: bool| x as u8 as f32;
    let mut out = [0.0; COMP];
    out[..10].copy_from_slice(&[
        c.decay,
        b(c.wrap),
        c.gamma,
        c.echo_zoom,
        c.echo_alpha,
        c.echo_orient as f32,
        b(c.brighten),
        b(c.darken),
        b(c.solarize),
        b(c.invert),
    ]);
    for (i, s) in c.shade.iter().enumerate() {
        out[10 + i * 3..13 + i * 3].copy_from_slice(s);
    }
    out
}

/// Room for `len` bytes of a preset's text.
#[unsafe(no_mangle)]
pub extern "C" fn mv_text(len: u32) -> *mut u8 {
    with(|st| {
        st.text.clear();
        st.text.resize(len as usize, 0);
        st.text.as_mut_ptr()
    })
}

/// Starts the preset put at `mv_text` (`len` bytes): a picture of `w`×`h` pixels, a warp
/// mesh of `mx`×`my` cells, drawn as MilkDrop draws it (`profile` 0) or as projectM does
/// (1, [`Profile`]). Never fails: a broken preset plays what it can.
#[unsafe(no_mangle)]
pub extern "C" fn mv_load(len: u32, w: u32, h: u32, mx: u32, my: u32, seed: u32, profile: u32) {
    with(|st| {
        let len = (len as usize).min(st.text.len());
        let preset = Preset::parse(&st.text[..len]);
        let opts = Options {
            width: w.clamp(16, 4096),
            height: h.clamp(16, 4096),
            mesh_x: (mx as usize).clamp(8, 192),
            mesh_y: (my as usize).clamp(8, 144),
            profile: if profile == 1 {
                Profile::ProjectM
            } else {
                Profile::MilkDrop
            },
        };
        // the sound and the frame count go on from the preset before (MilkDrop's are the
        // plugin's)
        st.engine = Some(match st.engine.take() {
            Some(prev) => Engine::next(&preset, opts, seed as u64, prev),
            None => Engine::new(&preset, opts, seed as u64),
        });
        st.text = Vec::new();
    })
}

/// Where the sound goes: 576 samples of the left channel, then 576 of the right, −1..1.
#[unsafe(no_mangle)]
pub extern "C" fn mv_audio() -> *mut f32 {
    with(|st| {
        st.audio.resize(SAMPLES * 2, 0.0);
        st.audio.as_mut_ptr()
    })
}

/// Runs a frame; the number of draw calls (0 without a preset).
#[unsafe(no_mangle)]
pub extern "C" fn mv_render(time: f64, fps: f64, progress: f64) -> u32 {
    with(|st| {
        let State {
            engine,
            audio,
            draws,
            comp: c,
            levels,
            uniforms: un,
            ..
        } = st;
        let Some(e) = engine else { return 0 };
        audio.resize(SAMPLES * 2, 0.0);
        e.progress = progress.clamp(0.0, 1.0);
        let f = e.render(time, fps, &audio[..SAMPLES], &audio[SAMPLES..]);
        draws.clear();
        for d in &f.draws {
            draws.extend_from_slice(&[
                d.mode as u32,
                d.flags,
                d.first,
                d.count,
                d.point_size.to_bits(),
            ]);
        }
        *c = comp(f);
        if let Some(u) = &f.uniforms {
            uniforms(u, un);
        }
        let n = f.draws.len() as u32;
        let s = e.sound();
        levels[..3].copy_from_slice(&s.imm_rel);
        levels[3..].copy_from_slice(&s.avg_rel);
        n
    })
}

/// The last frame's sound levels: bass, mid, treb, bass_att, mid_att, treb_att (the page
/// cuts to another preset on a loud beat).
#[unsafe(no_mangle)]
pub extern "C" fn mv_levels() -> *const f32 {
    with(|st| st.levels.as_ptr())
}

fn frame<R>(default: R, f: impl FnOnce(&Frame) -> R) -> R {
    with(|st| match &st.engine {
        Some(e) => f(e.frame()),
        None => default,
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn mv_mesh() -> *const f32 {
    frame(std::ptr::null(), |f| f.mesh.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn mv_mesh_len() -> u32 {
    frame(0, |f| f.mesh.len() as u32)
}

#[unsafe(no_mangle)]
pub extern "C" fn mv_verts() -> *const f32 {
    frame(std::ptr::null(), |f| f.verts.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn mv_verts_len() -> u32 {
    frame(0, |f| f.verts.len() as u32)
}

#[unsafe(no_mangle)]
pub extern "C" fn mv_draws() -> *const u32 {
    with(|st| st.draws.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn mv_draws_len() -> u32 {
    with(|st| (st.draws.len() / 5) as u32)
}

#[unsafe(no_mangle)]
pub extern "C" fn mv_comp() -> *const f32 {
    with(|st| st.comp.as_ptr())
}

/// The description of the warp (0) or composite (1) shader at `mv_out()`; its length, 0
/// when the pass has no shader.
#[unsafe(no_mangle)]
pub extern "C" fn mv_shader(stage: u32) -> u32 {
    with(|st| {
        let Some(e) = &st.engine else { return 0 };
        let s = e.shaders();
        let d = match stage {
            0 => s.warp.as_ref().map(|g| describe(g, &s.warp_error)),
            _ => s.comp.as_ref().map(|g| describe(g, &s.comp_error)),
        };
        st.out = d.unwrap_or_default().into_bytes();
        st.out.len() as u32
    })
}

/// How many blur passes the preset's shaders need (0–6).
#[unsafe(no_mangle)]
pub extern "C" fn mv_blur_passes() -> u32 {
    with(|st| st.engine.as_ref().map_or(0, |e| e.shaders().blur_passes()))
}

/// The bytes put at `mv_out()` by the last call that filled it.
#[unsafe(no_mangle)]
pub extern "C" fn mv_out() -> *const u8 {
    with(|st| st.out.as_ptr())
}

/// The shaders' values of the last frame (see [`uniforms`]).
#[unsafe(no_mangle)]
pub extern "C" fn mv_uniforms() -> *const f32 {
    with(|st| {
        st.uniforms.resize(UNIFORMS, 0.0);
        st.uniforms.as_ptr()
    })
}

/// Noise texture `i` of `md2::NOISE` (RGBA bytes) at `mv_out()`; its length.
#[unsafe(no_mangle)]
pub extern "C" fn mv_noise(i: u32, seed: u32) -> u32 {
    with(|st| {
        let Some(&(_, size, zoom, vol)) = md2::NOISE.get(i as usize) else {
            st.out.clear();
            return 0;
        };
        let seed = seed as u64 * 16 + i as u64;
        st.out = if vol {
            md2::noise_3d(size, zoom, seed)
        } else {
            md2::noise_2d(size, zoom, seed)
        };
        st.out.len() as u32
    })
}

/// The composite grid of a `w`×`h` picture at `mv_out()` (f32, 6 per vertex); its floats.
#[unsafe(no_mangle)]
pub extern "C" fn mv_comp_grid(w: u32, h: u32) -> u32 {
    with(|st| {
        let (v, idx) = md2::comp_grid(w, h);
        st.out = v.iter().flat_map(|f| f.to_le_bytes()).collect();
        st.index = idx;
        v.len() as u32
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn mv_comp_index() -> *const u16 {
    with(|st| st.index.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn mv_comp_index_len() -> u32 {
    with(|st| st.index.len() as u32)
}

/// The version of milkviz, as a number: major × 10000 + minor × 100 + patch.
#[unsafe(no_mangle)]
pub extern "C" fn mv_version() -> u32 {
    let v: Vec<u32> = env!("CARGO_PKG_VERSION")
        .split('.')
        .map(|p| p.parse().unwrap_or(0))
        .collect();
    v.first().copied().unwrap_or(0) * 10000
        + v.get(1).copied().unwrap_or(0) * 100
        + v.get(2).copied().unwrap_or(0)
}
