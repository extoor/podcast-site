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
//!    point size as f32 bits), `mv_comp()` ([`COMP`] floats, see [`comp`]).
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
//! - each frame after `mv_render`: `mv_uniforms()`, [`UNIFORMS`] floats (see
//!   [`uniforms`]);
//! - once: `mv_noise(i)` puts noise texture `i` (of `md2::NOISE`) at `mv_out()` and
//!   returns its bytes; `mv_comp_grid(w, h)` the composite grid's vertices at `mv_out()`
//!   (6 floats each) and returns their floats, `mv_comp_index()` its triangles (u16,
//!   `mv_comp_index_len()`).
//!
//! In a soft change `mv_blending()` is 1 after `mv_render`: the old preset's shaders (the
//! page keeps them from before) take `mv_old_uniforms()`; the mesh's fifth number is the
//! new preset's alpha.

// Exports need #[unsafe(no_mangle)]; nothing else here is unsafe.
#![allow(unsafe_code)]

use crate::blend::{self, Pattern};
use crate::engine::{Comp, Engine, Frame, Options, Profile};
use crate::hlsl::{Glsl, Texture};
use crate::md2::{self, Uniforms};
use crate::preset::Preset;
use crate::sound::SAMPLES;
use std::sync::Mutex;

/// Floats of `mv_comp`.
pub const COMP: usize = 22;
/// Floats of `mv_uniforms`.
pub const UNIFORMS: usize = 56 + 32 + 4 + 4 + 24 * 12 + 7 + 12;

/// A soft change under way: the preset before, playing on until it is over.
struct Blend {
    old: Engine,
    pattern: Pattern,
    seconds: f64,
    /// When it began (the first frame's time).
    start: Option<f64>,
}

struct State {
    engine: Option<Engine>,
    blend: Option<Blend>,
    /// The frame's warp mesh and draw vertices (both presets' in a change).
    mesh: Vec<f32>,
    verts: Vec<f32>,
    old_uniforms: Vec<f32>,
    blending: bool,
    text: Vec<u8>,
    /// The shaders of a preset not started yet (`mv_translate`).
    ahead: Option<md2::Shaders>,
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
    blend: None,
    mesh: Vec::new(),
    verts: Vec::new(),
    old_uniforms: Vec::new(),
    blending: false,
    text: Vec::new(),
    ahead: None,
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
/// edge darkening, the composite corners' hue (4 × rgb, see `md2::Uniforms::shade`), then the
/// composite's own `rot_rand1`…`rot_rand4` (`md2::Uniforms::rot_comp`).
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
    for r in &u.rot_comp {
        out.extend_from_slice(r);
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
fn comp(c: &Comp) -> [f32; COMP] {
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
        let len = (len as usize).min(st.text.len());
        let preset = Preset::parse_as(&st.text[..len], profile == 1);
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
        st.blend = None;
        st.engine = Some(match st.engine.take() {
            Some(prev) if blend > 0.0 && blend.is_finite() => {
                let next = Engine::after(&preset, opts, seed as u64, &prev);
                let (fw, fh) = (opts.width as f32, opts.height as f32);
                let ax = if fh > fw { fw / fh } else { 1.0 };
                let ay = if fw > fh { fh / fw } else { 1.0 };
                st.blend = Some(Blend {
                    pattern: Pattern::new(opts.mesh_x, opts.mesh_y, ax, ay, seed as u64 ^ 0xB1E7D),
                    old: prev,
                    seconds: blend.min(60.0),
                    start: None,
                });
                next
            }
            Some(prev) => Engine::next(&preset, opts, seed as u64, prev),
            None => Engine::new(&preset, opts, seed as u64),
        });
        st.text = Vec::new();
        st.ahead = None;
    })
}

/// Translates the shaders of the preset put at `mv_text` (`len` bytes; `profile` 1: as
/// projectM's translator) without starting it:
/// `mv_shader(2)` and `mv_shader(3)` describe them; the text stays for `mv_load`.
#[unsafe(no_mangle)]
pub extern "C" fn mv_translate(len: u32, profile: u32) {
    with(|st| {
        let len = (len as usize).min(st.text.len());
        st.ahead = Some(md2::Shaders::of_as(
            &Preset::parse_as(&st.text[..len], profile == 1),
            profile == 1,
        ));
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
            blend: change,
            mesh,
            verts,
            old_uniforms,
            blending,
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
        let (l, r) = audio.split_at(SAMPLES);
        // how far the change is; over: the old preset goes
        let p = change.as_mut().map(|b| {
            let start = *b.start.get_or_insert(time);
            ((time - start) / b.seconds).clamp(0.0, 1.0) as f32
        });
        if p.is_some_and(|p| p >= 1.0) {
            *change = None;
        }
        *blending = change.is_some();
        let snap = change
            .as_ref()
            .map(|b| blend::snap_point(b.old.shaders().comp.is_some(), e.shaders().comp.is_some()));
        let progress = e.progress;
        let f = e.render(time, fps, l, r);
        let list = |f: &Frame, first: u32, out: &mut Vec<u32>| {
            for d in &f.draws {
                out.extend_from_slice(&[
                    d.mode as u32,
                    d.flags,
                    d.first + first,
                    d.count,
                    d.point_size.to_bits(),
                ]);
            }
        };
        draws.clear();
        verts.clear();
        mesh.clear();
        match (change.as_mut(), p, snap) {
            (Some(b), Some(p), Some(snap)) => {
                b.old.progress = progress;
                let o = b.old.render(time, fps, l, r);
                let mix = blend::cosine(p);
                // the new preset's draws fading in, the old one's out, after them
                blend::fade(&f.verts, p, verts);
                list(f, 0, draws);
                let first = (verts.len() / 8) as u32;
                blend::fade(&o.verts, 1.0 - p, verts);
                list(o, first, draws);
                blend::mesh(&f.mesh, &o.mesh, &b.pattern, p, mesh);
                *c = comp(&blend::comp(&f.comp, &o.comp, mix, snap));
                if let Some(u) = &o.uniforms {
                    uniforms(u, old_uniforms);
                }
            }
            _ => {
                verts.extend_from_slice(&f.verts);
                list(f, 0, draws);
                for v in f.mesh.as_chunks::<4>().0 {
                    mesh.extend_from_slice(v);
                    mesh.push(1.0);
                }
                *c = comp(&f.comp);
            }
        }
        let f = e.frame();
        if let Some(u) = &f.uniforms {
            uniforms(u, un);
        }
        let n = (draws.len() / 5) as u32;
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

#[unsafe(no_mangle)]
pub extern "C" fn mv_mesh() -> *const f32 {
    with(|st| st.mesh.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn mv_mesh_len() -> u32 {
    with(|st| st.mesh.len() as u32)
}

#[unsafe(no_mangle)]
pub extern "C" fn mv_verts() -> *const f32 {
    with(|st| st.verts.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn mv_verts_len() -> u32 {
    with(|st| st.verts.len() as u32)
}

/// 1 while a soft change goes on (after `mv_render`).
#[unsafe(no_mangle)]
pub extern "C" fn mv_blending() -> u32 {
    with(|st| st.blending as u32)
}

/// The old preset's shader values in a change (as `mv_uniforms`).
#[unsafe(no_mangle)]
pub extern "C" fn mv_old_uniforms() -> *const f32 {
    with(|st| {
        st.old_uniforms.resize(UNIFORMS, 0.0);
        st.old_uniforms.as_ptr()
    })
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
/// when the pass has no shader. 2 and 3: the same of the preset `mv_translate` read.
#[unsafe(no_mangle)]
pub extern "C" fn mv_shader(stage: u32) -> u32 {
    with(|st| {
        let s = if stage >= 2 {
            st.ahead.as_ref()
        } else {
            st.engine.as_ref().map(|e| e.shaders())
        };
        let Some(s) = s else { return 0 };
        let d = match stage % 2 {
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
