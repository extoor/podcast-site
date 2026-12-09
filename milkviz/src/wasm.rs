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

// Exports need #[unsafe(no_mangle)]; nothing else here is unsafe.
#![allow(unsafe_code)]

use crate::engine::{Engine, Frame, Options};
use crate::preset::Preset;
use crate::sound::SAMPLES;
use std::sync::Mutex;

/// Floats of `mv_comp`.
pub const COMP: usize = 22;

struct State {
    engine: Option<Engine>,
    text: Vec<u8>,
    audio: Vec<f32>,
    draws: Vec<u32>,
    comp: [f32; COMP],
}

static STATE: Mutex<State> = Mutex::new(State {
    engine: None,
    text: Vec::new(),
    audio: Vec::new(),
    draws: Vec::new(),
    comp: [0.0; COMP],
});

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
/// mesh of `mx`×`my` cells. Never fails: a broken preset plays what it can.
#[unsafe(no_mangle)]
pub extern "C" fn mv_load(len: u32, w: u32, h: u32, mx: u32, my: u32, seed: u32) {
    with(|st| {
        let len = (len as usize).min(st.text.len());
        let preset = Preset::parse(&st.text[..len]);
        let opts = Options {
            width: w.clamp(16, 4096),
            height: h.clamp(16, 4096),
            mesh_x: (mx as usize).clamp(8, 192),
            mesh_y: (my as usize).clamp(8, 144),
        };
        st.engine = Some(Engine::new(&preset, opts, seed as u64));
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
        f.draws.len() as u32
    })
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
