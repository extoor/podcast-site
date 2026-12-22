//! The WebAssembly interface, for the page (`web/milkviz`). Plain exported functions, no
//! generated glue: one engine at a time; the preset's text and the sound pass through
//! buffers in the module's memory, the frame comes back the same way. Addresses are asked
//! for before each use (memory moves when it grows).
//!
//! 1. `mv_text(len)` → where to put the preset's bytes; `mv_load(len, w, h, mx, my, seed,
//!    profile, blend)`: `blend` seconds of a soft change from the preset before ([`crate::blend`];
//!    0: a hard cut);
//! 2. each frame: the last 576 samples of each channel at `mv_audio()` (left, then right),
//!    `mv_render(time, fps, progress)`;
//! 3. read the frame: `mv_mesh()` (`mv_mesh_len()` floats, 5 a vertex: x, y, s, t and the
//!    alpha of the new preset's passes, 1 but in a change), `mv_verts()` (`mv_verts_len()`
//!    floats), `mv_draws()` (`mv_draws_len()` draws of 5 words: mode, flags, first, count,
//!    point size as f32 bits), `mv_comp()` ([`stage::COMP`] floats, see [`comp`]).
//!
//! MilkDrop 2 presets also have pixel shaders:
//!
//! - after `mv_load`: `mv_shader(0)` (warp) and `mv_shader(1)` (composite) put a JSON
//!   description at `mv_out()` and return its length (0: that pass has no shader):
//!   `{"glsl": …, "samplers": [{"name", "dim", "tex", "wrap", "bilinear"}], "texsizes":
//!   […], "error": … or null}`; `tex` is `main`, `blur1`…`blur3`, a noise texture's name,
//!   `rand03:prefix` or `file:name`; `mv_blur_passes()` — how many blur passes to draw;
//! - before `mv_load`, with the text at `mv_text`: `mv_translate(len, profile)` translates the
//!   shaders of that preset alone (`profile` as in `mv_load`), the one playing goes on; `mv_shader(2)` and
//!   `mv_shader(3)` describe them (the page compiles them while the old preset plays and
//!   changes when they are ready: the same text gives the same shaders after `mv_load`);
//! - each frame after `mv_render`: `mv_uniforms()`, [`stage::UNIFORMS`] floats;
//! - once: `mv_noise(i)` puts noise texture `i` (of `md2::NOISE`) at `mv_out()` and
//!   returns its bytes; `mv_comp_grid(w, h)` the composite grid's vertices at `mv_out()`
//!   (6 floats each) and returns their floats, `mv_comp_index()` its triangles (u16,
//!   `mv_comp_index_len()`).
//!
//! The passes that are the same for every preset (the warp and the composite without shaders, the
//! draws, the vertex shaders, the blur) are drawn by `mv_pass(i)` and `mv_blur(w, h)`.
//!
//! In a soft change `mv_blending()` is 1 after `mv_render`: the old preset's shaders (the
//! page keeps them from before) take `mv_old_uniforms()`; the mesh's fifth number is the
//! new preset's alpha.

// Exports need #[unsafe(no_mangle)]; nothing else here is unsafe.
#![allow(unsafe_code)]

use crate::engine::Profile;
use crate::hlsl::{Glsl, Texture};
use crate::md2;
use crate::passes;
use crate::stage::{self, Play, Stage};
use std::sync::Mutex;

struct State {
    stage: Stage,
    text: Vec<u8>,
    out: Vec<u8>,
    index: Vec<u16>,
}

static STATE: Mutex<State> = Mutex::new(State {
    stage: Stage::new(),
    text: Vec::new(),
    out: Vec::new(),
    index: Vec::new(),
});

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

/// `mv_load`'s and `mv_translate`'s `profile`.
fn profile_of(n: u32) -> Profile {
    if n == 1 {
        Profile::ProjectM
    } else {
        Profile::MilkDrop
    }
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
/// (1, [`Profile`]); with `blend` > 0 the preset before plays on for that many seconds,
/// mixed into it ([`crate::blend`]; one already changing is dropped). Never fails: a
/// broken preset plays what it can.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn mv_load(
    len: u32,
    w: u32,
    h: u32,
    mx: u32,
    my: u32,
    seed: u32,
    profile: u32,
    blend: f64,
) {
    with(|st| {
        let text = std::mem::take(&mut st.text);
        let play = Play {
            width: w,
            height: h,
            mesh_x: mx as usize,
            mesh_y: my as usize,
            seed,
            profile: profile_of(profile),
            blend,
        };
        st.stage.load(&text[..(len as usize).min(text.len())], play);
    })
}

/// Translates the shaders of the preset put at `mv_text` (`len` bytes; `profile` 1: as
/// projectM's translator) without starting it:
/// `mv_shader(2)` and `mv_shader(3)` describe them; the text stays for `mv_load`.
#[unsafe(no_mangle)]
pub extern "C" fn mv_translate(len: u32, profile: u32) {
    with(|st| {
        let len = (len as usize).min(st.text.len());
        st.stage.translate(&st.text[..len], profile_of(profile));
    })
}

/// Where the sound goes: 576 samples of the left channel, then 576 of the right, −1..1.
#[unsafe(no_mangle)]
pub extern "C" fn mv_audio() -> *mut f32 {
    with(|st| st.stage.audio().as_mut_ptr())
}

/// Runs a frame; the number of draw calls (0 without a preset).
#[unsafe(no_mangle)]
pub extern "C" fn mv_render(time: f64, fps: f64, progress: f64) -> u32 {
    with(|st| st.stage.render(time, fps, progress))
}

/// The last frame's sound levels: bass, mid, treb, bass_att, mid_att, treb_att (the page
/// cuts to another preset on a loud beat).
#[unsafe(no_mangle)]
pub extern "C" fn mv_levels() -> *const f32 {
    with(|st| st.stage.levels().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn mv_mesh() -> *const f32 {
    with(|st| st.stage.mesh().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn mv_mesh_len() -> u32 {
    with(|st| st.stage.mesh().len() as u32)
}

#[unsafe(no_mangle)]
pub extern "C" fn mv_verts() -> *const f32 {
    with(|st| st.stage.verts().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn mv_verts_len() -> u32 {
    with(|st| st.stage.verts().len() as u32)
}

/// 1 while a soft change goes on (after `mv_render`).
#[unsafe(no_mangle)]
pub extern "C" fn mv_blending() -> u32 {
    with(|st| st.stage.blending() as u32)
}

/// The old preset's shader values in a change (as `mv_uniforms`).
#[unsafe(no_mangle)]
pub extern "C" fn mv_old_uniforms() -> *const f32 {
    with(|st| st.stage.old_uniforms().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn mv_draws() -> *const u32 {
    with(|st| st.stage.draws().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn mv_draws_len() -> u32 {
    with(|st| (st.stage.draws().len() / 5) as u32)
}

#[unsafe(no_mangle)]
pub extern "C" fn mv_comp() -> *const f32 {
    with(|st| st.stage.comp().as_ptr())
}

/// The description of the warp (0) or composite (1) shader at `mv_out()`; its length, 0
/// when the pass has no shader. 2 and 3: the same of the preset `mv_translate` read.
#[unsafe(no_mangle)]
pub extern "C" fn mv_shader(stage: u32) -> u32 {
    with(|st| {
        let s = if stage >= 2 {
            st.stage.ahead()
        } else {
            st.stage.shaders()
        };
        let d = s
            .and_then(|s| stage::pass(s, stage % 2 == 1))
            .map(|(g, error)| describe(g, error));
        st.out = d.unwrap_or_default().into_bytes();
        st.out.len() as u32
    })
}

/// How many blur passes the preset's shaders need (0–6).
#[unsafe(no_mangle)]
pub extern "C" fn mv_blur_passes() -> u32 {
    with(|st| st.stage.blur_passes())
}

/// The bytes put at `mv_out()` by the last call that filled it.
#[unsafe(no_mangle)]
pub extern "C" fn mv_out() -> *const u8 {
    with(|st| st.out.as_ptr())
}

/// The shaders' values of the last frame (see [`uniforms`]).
#[unsafe(no_mangle)]
pub extern "C" fn mv_uniforms() -> *const f32 {
    with(|st| st.stage.uniforms().as_ptr())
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

/// The shaders of our own passes, the same for every preset ([`passes::SOURCES`]): the text of
/// number `i` at `mv_out()`; its length (0: no such).
#[unsafe(no_mangle)]
pub extern "C" fn mv_pass(i: u32) -> u32 {
    with(|st| {
        st.out = passes::SOURCES
            .get(i as usize)
            .map_or(Vec::new(), |(_, text)| text.as_bytes().to_vec());
        st.out.len() as u32
    })
}

/// What the blur passes are drawn with, at `mv_out()`, as f32 ([`passes::Blur`]): the first
/// kind's weights and offsets (4 each) and scale, the second's (2, 2, 1), then the sizes of
/// the six levels for a picture of `w`×`h`; how many.
#[unsafe(no_mangle)]
pub extern "C" fn mv_blur(w: u32, h: u32) -> u32 {
    with(|st| {
        let b = passes::Blur::new();
        let sizes = passes::blur_sizes(w, h);
        let all: Vec<f32> =
            b.w1.iter()
                .chain(&b.d1)
                .chain(&[b.scale1])
                .chain(&b.w2)
                .chain(&b.d2)
                .chain(&[b.scale2])
                .copied()
                .chain(sizes.iter().flat_map(|s| [s.0 as f32, s.1 as f32]))
                .collect();
        st.out = all.iter().flat_map(|f| f.to_le_bytes()).collect();
        all.len() as u32
    })
}
