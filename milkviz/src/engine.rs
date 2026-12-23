//! The engine: runs a preset frame by frame and says what to draw (the page draws it with
//! WebGL2, see `web/milkviz`). A frame of MilkDrop is:
//!
//! 1. the per-frame equations: from the sound and the time to the frame's values (zoom,
//!    rotation, decay, the wave's color, …);
//! 2. the warp: the previous frame drawn again through a mesh whose every vertex says where
//!    its pixel comes from (the per-vertex equations), darkened by `decay`; motion vectors
//!    are drawn into the previous frame first;
//! 3. on top: the custom shapes, the custom waves, the main wave, the borders;
//! 4. the composite: the frame shown with gamma, video echo, hue and the color effects; it
//!    stays (without them) as the next frame's previous one.
//!
//! Coordinates in [`Frame`] are those of WebGL: x and y from −1 to 1, y up; texture
//! coordinates from 0 to 1, t up. Presets' own: x and y of the per-vertex equations from
//! 0 to 1 with y down; waves and shapes with y up.
//!
//! How each part works follows MilkDrop 2 (`milkdropfs.cpp`, `state.cpp`); its license:
//!
//! Copyright 2005-2013 Nullsoft, Inc. All rights reserved.
//!
//! Redistribution and use in source and binary forms, with or without modification, are
//! permitted provided that the following conditions are met:
//!
//! * Redistributions of source code must retain the above copyright notice, this list of
//!   conditions and the following disclaimer.
//! * Redistributions in binary form must reproduce the above copyright notice, this list of
//!   conditions and the following disclaimer in the documentation and/or other materials
//!   provided with the distribution.
//! * Neither the name of Nullsoft nor the names of its contributors may be used to endorse or
//!   promote products derived from this software without specific prior written permission.
//!
//! THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS
//! OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF
//! MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE
//! COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL,
//! EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
//! SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION)
//! HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR
//! TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
//! SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

use crate::eel::{self, Dialect, Env, Program, Scope};
use crate::md2::{self, Shaders, Uniforms};
use crate::preset::{CUSTOM, Custom, Preset};
use crate::sound::{SAMPLES, Sound};
use std::f32::consts::PI;

/// The q1…q32 variables: passed from the per-frame equations to all the others.
const Q: usize = 32;
/// The t1…t8 variables of each custom wave and shape.
const T: usize = 8;
/// Waveform samples the waves use (of the 576).
use crate::sound::DRAWN as WAVE_SAMPLES;
/// Loop steps of a whole frame, all programs together (the per-vertex ones run thousands of
/// times a frame: a budget per run would let one preset take seconds a frame).
const FRAME_BUDGET: u32 = 1 << 21;
/// The main wave's modes.
const WAVE_MODES: i64 = 8;
/// projectM's main wave modes: MilkDrop's 8, a spectrum line and seven of MilkDrop 2077's.
const PM_WAVE_MODES: i64 = 16;
/// projectM's main wave buffer (`WaveformMaxPoints`).
const PM_WAVE: usize = 512;
/// How far what the engine draws moves right and down, in clip units per pixel (two = a whole
/// pixel): half a pixel less a sixteenth (`Engine::push`)
const D3D9_SHIFT: f32 = 1.0 - 1.0 / 8.0;

/// A preset's variables, by name; each list is registered first in its scope, so a name's
/// slot is its place in the list.
macro_rules! vars {
    ($t:ident { $($v:ident = $s:literal),* $(,)? }) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[derive(Clone, Copy)]
        enum $t { $($v),* }
        impl $t {
            const NAMES: &'static [&'static str] = &[$($s),*];
            fn at(self) -> usize { self as usize }
        }
    };
}

vars!(Pf {
    zoom = "zoom", zoomexp = "zoomexp", rot = "rot", warp = "warp", cx = "cx", cy = "cy",
    dx = "dx", dy = "dy", sx = "sx", sy = "sy", time = "time", fps = "fps", bass = "bass",
    mid = "mid", treb = "treb", bass_att = "bass_att", mid_att = "mid_att",
    treb_att = "treb_att", frame = "frame", decay = "decay", wave_a = "wave_a",
    wave_r = "wave_r", wave_g = "wave_g", wave_b = "wave_b", wave_x = "wave_x",
    wave_y = "wave_y", wave_mystery = "wave_mystery", wave_mode = "wave_mode",
    progress = "progress", ob_size = "ob_size", ob_r = "ob_r", ob_g = "ob_g", ob_b = "ob_b",
    ob_a = "ob_a", ib_size = "ib_size", ib_r = "ib_r", ib_g = "ib_g", ib_b = "ib_b",
    ib_a = "ib_a", mv_x = "mv_x", mv_y = "mv_y", mv_dx = "mv_dx", mv_dy = "mv_dy",
    mv_l = "mv_l", mv_r = "mv_r", mv_g = "mv_g", mv_b = "mv_b", mv_a = "mv_a",
    monitor = "monitor", echo_zoom = "echo_zoom", echo_alpha = "echo_alpha",
    echo_orient = "echo_orient", wave_usedots = "wave_usedots", wave_thick = "wave_thick",
    wave_additive = "wave_additive", wave_brighten = "wave_brighten",
    darken_center = "darken_center", gamma = "gamma", wrap = "wrap", invert = "invert",
    brighten = "brighten", darken = "darken", solarize = "solarize", meshx = "meshx",
    meshy = "meshy", pixelsx = "pixelsx", pixelsy = "pixelsy", aspectx = "aspectx",
    aspecty = "aspecty", blur1_min = "blur1_min", blur2_min = "blur2_min",
    blur3_min = "blur3_min", blur1_max = "blur1_max", blur2_max = "blur2_max",
    blur3_max = "blur3_max", blur1_edge_darken = "blur1_edge_darken",
});

vars!(Pv {
    zoom = "zoom", zoomexp = "zoomexp", rot = "rot", warp = "warp", cx = "cx", cy = "cy",
    dx = "dx", dy = "dy", sx = "sx", sy = "sy", time = "time", fps = "fps", bass = "bass",
    mid = "mid", treb = "treb", bass_att = "bass_att", mid_att = "mid_att",
    treb_att = "treb_att", frame = "frame", x = "x", y = "y", rad = "rad", ang = "ang",
    progress = "progress", meshx = "meshx", meshy = "meshy", pixelsx = "pixelsx",
    pixelsy = "pixelsy", aspectx = "aspectx", aspecty = "aspecty",
});

vars!(Wf {
    time = "time", fps = "fps", frame = "frame", progress = "progress", bass = "bass",
    mid = "mid", treb = "treb", bass_att = "bass_att", mid_att = "mid_att",
    treb_att = "treb_att", r = "r", g = "g", b = "b", a = "a", samples = "samples",
});

vars!(Wp {
    time = "time", fps = "fps", frame = "frame", progress = "progress", bass = "bass",
    mid = "mid", treb = "treb", bass_att = "bass_att", mid_att = "mid_att",
    treb_att = "treb_att", sample = "sample", value1 = "value1", value2 = "value2", x = "x",
    y = "y", r = "r", g = "g", b = "b", a = "a",
});

vars!(Sf {
    time = "time", fps = "fps", frame = "frame", progress = "progress", bass = "bass",
    mid = "mid", treb = "treb", bass_att = "bass_att", mid_att = "mid_att",
    treb_att = "treb_att", x = "x", y = "y", rad = "rad", ang = "ang", tex_ang = "tex_ang",
    tex_zoom = "tex_zoom", sides = "sides", textured = "textured", instance = "instance",
    num_inst = "num_inst", additive = "additive", thick = "thick", r = "r", g = "g", b = "b",
    a = "a", r2 = "r2", g2 = "g2", b2 = "b2", a2 = "a2", border_r = "border_r",
    border_g = "border_g", border_b = "border_b", border_a = "border_a",
});

/// Variables shared by a group of programs, with their own `megabuf` (`id`).
struct Ctx {
    scope: Scope,
    vals: Vec<f64>,
    id: usize,
    /// Where q1 (and t1 after the 32 q) are.
    q: usize,
    /// How its programs read their operators (the profile's).
    dialect: Dialect,
}

impl Ctx {
    fn new(id: usize, names: &[&str], ts: bool, dialect: Dialect) -> Ctx {
        let mut scope = Scope::of(dialect);
        for (i, n) in names.iter().enumerate() {
            let s = scope.slot(n);
            debug_assert_eq!(s, i);
        }
        let q = names.len();
        for i in 1..=Q {
            scope.slot(&format!("q{i}"));
        }
        if ts {
            for i in 1..=T {
                scope.slot(&format!("t{i}"));
            }
        }
        Ctx {
            scope,
            vals: Vec::new(),
            id,
            q,
            dialect,
        }
    }

    /// Compiles a program here; one that can't be read is skipped (the rest plays).
    fn compile(&mut self, src: &str) -> Program {
        eel::compile_with(src, &mut self.scope, self.dialect).unwrap_or_else(|_| Program::empty())
    }

    /// Makes room for the variables of the programs compiled; call after the last one.
    fn ready(&mut self) {
        self.vals.resize(self.scope.len(), 0.0);
    }

    fn run(&mut self, p: &Program, env: &mut Env) {
        if !p.is_empty() {
            env.select(self.id);
            p.run(&mut self.vals, env);
        }
    }

    fn qs(&self) -> &[f64] {
        &self.vals[self.q..self.q + Q]
    }

    fn set_qs(&mut self, q: &[f64]) {
        self.vals[self.q..self.q + Q].copy_from_slice(q);
    }

    fn ts(&self) -> &[f64] {
        &self.vals[self.q + Q..self.q + Q + T]
    }

    fn set_ts(&mut self, t: &[f64]) {
        self.vals[self.q + Q..self.q + Q + T].copy_from_slice(t);
    }
}

/// A custom wave: its values from the file and its programs.
struct Wave {
    enabled: bool,
    samples: f64,
    sep: i64,
    spectrum: bool,
    dots: bool,
    thick: bool,
    additive: bool,
    scaling: f32,
    smoothing: f32,
    rgba: [f64; 4],
    pf: Ctx,
    pp: Ctx,
    per_frame: Program,
    per_point: Program,
    t_init: [f64; T],
}

/// A custom shape.
struct Shape {
    enabled: bool,
    /// The values its per-frame equations start from, in the order of [`Sf`] from `x`.
    start: Vec<(Sf, f64)>,
    pf: Ctx,
    per_frame: Program,
    t_init: [f64; T],
}

/// The values of a preset that its equations can't change.
struct Fixed {
    warp_anim_speed: f32,
    warp_scale: f32,
    wave_scale: f32,
    wave_smoothing: f32,
    mod_wave_alpha: bool,
    mod_wave_alpha_start: f32,
    mod_wave_alpha_end: f32,
    hue_shader: f32,
}

/// What a draw call draws, in WebGL's terms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Mode {
    Points = 0,
    Lines = 1,
    LineLoop = 2,
    LineStrip = 3,
    Triangles = 4,
    TriangleFan = 6,
}

/// Added to the frame instead of blended over it.
pub const ADDITIVE: u32 = 1;
/// Colored by the previous frame (as a texture) times the vertex color.
pub const TEXTURED: u32 = 2;
/// Drawn into the previous frame, before the warp.
pub const BEFORE_WARP: u32 = 4;
/// A line drawn smooth, as projectM's `GL_LINE_SMOOTH` on Mesa: triangles around it, u the
/// distance across from its middle in pixels, v how far the coverage reaches (its alpha times
/// v − |u|, from 0 to 1).
pub const SMOOTH: u32 = 8;

/// How far from its middle a smooth line of projectM's covers, in pixels.
const PM_LINE_REACH: f32 = 1.0;

/// The longest line projectM's smooth lines show on Mesa, in pixels: longer ones (motion
/// vectors with a huge `mv_l`) are not drawn at all — 2^15 fits the reference best (found by
/// measuring, not from Mesa's source).
const PM_LINE_MAX: f32 = 32768.0;

/// A draw call: `count` vertices of [`Frame::verts`] from `first`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Draw {
    pub mode: Mode,
    pub flags: u32,
    pub first: u32,
    pub count: u32,
    pub point_size: f32,
}

/// How the frame is shown.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Comp {
    pub decay: f32,
    pub wrap: bool,
    pub gamma: f32,
    pub echo_zoom: f32,
    pub echo_alpha: f32,
    pub echo_orient: u32,
    pub brighten: bool,
    pub darken: bool,
    pub solarize: bool,
    pub invert: bool,
    /// The hue of the corners: top left, top right, bottom left, bottom right.
    pub shade: [[f32; 3]; 4],
}

/// What to draw for a frame.
#[derive(Debug, Default)]
pub struct Frame {
    /// The warp mesh, a vertex of it per 4 numbers: x, y and where to take its color from
    /// the previous frame, s, t. Rows of `mesh_x + 1` vertices, `mesh_y + 1` rows, bottom
    /// row first.
    pub mesh: Vec<f32>,
    /// The vertices of the draw calls, 8 numbers each: x, y, r, g, b, a, s, t.
    pub verts: Vec<f32>,
    pub draws: Vec<Draw>,
    pub comp: Comp,
    /// What the shaders read (MilkDrop 2 presets, see [`Engine::shaders`]).
    pub uniforms: Option<Uniforms>,
}

/// Whose drawing a preset gets: MilkDrop's own (its source decides), or projectM's, where
/// projectM 4 departs from it (found by the check against it, `utils/milkviz-ref.sh`):
/// the sound's levels (`Sound::update`), `%` keeping its sign, the y of the warp's four
/// waves turned, the main wave's mode and flags and the composite's echo, gamma and
/// filters from the preset file only (not from the frame's equations), the hue without
/// shader on every preset (not mixed in by `fShader`), decay not cut to a byte, motion
/// vectors read from a half-float u/v texture of the warp, 1.25 texels long at least and
/// turned about the mirrored point, its main wave (16 modes, `main_wave_projectm`), custom
/// waves and outlines, a blurring preset's first frame without shapes and waves, a negative
/// zoom's power as Mesa's GLSL takes it (NaN), and its shader translation
/// (`hlsl::translate_as`), `rand` without x87, smooth outlines and motion vectors (`SMOOTH`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Profile {
    #[default]
    MilkDrop,
    ProjectM,
}

/// Size of the picture and of the mesh, and whose drawing.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// The frame's pixels (of the texture the frames are drawn in).
    pub width: u32,
    pub height: u32,
    /// Cells of the warp mesh across and down.
    pub mesh_x: usize,
    pub mesh_y: usize,
    pub profile: Profile,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            width: 512,
            height: 512,
            mesh_x: 48,
            mesh_y: 48,
            profile: Profile::MilkDrop,
        }
    }
}

/// A vertex of the mesh where the per-vertex equations see it.
struct MeshPoint {
    /// −1..1, y up
    x: f32,
    y: f32,
    rad: f32,
    ang: f32,
}

/// Plays a preset.
pub struct Engine {
    opts: Options,
    aspect_x: f32,
    aspect_y: f32,
    fixed: Fixed,
    /// The per-frame values the equations start from each frame.
    base: Vec<(Pf, f64)>,
    pf: Ctx,
    pv: Ctx,
    per_frame: Program,
    per_pixel: Program,
    q_init: [f64; Q],
    monitor_init: f64,
    waves: Vec<Wave>,
    shapes: Vec<Shape>,
    env: Env,
    sound: Sound,
    /// The main wave's samples, scaled and smoothed.
    wave: [[f32; SAMPLES]; 2],
    /// The projectM profile's main wave samples: projectM keeps 512 a preset, takes the 480
    /// of the waveform (the 512 of the spectrum in mode 8) in each frame and smooths them all,
    /// the 32 past 480 left from the frames before.
    pm_wave: [[f32; PM_WAVE]; 2],
    /// Frames this preset has drawn.
    own_frames: u64,
    mesh_points: Vec<MeshPoint>,
    /// The mesh's sample points, as the motion vectors need them: u, v from the top.
    uv: Vec<(f32, f32)>,
    frame_no: u64,
    /// How far into its time the preset is, 0..1 (the page knows when it changes presets).
    pub progress: f64,
    rand_start: [f32; 4],
    shaders: Shaders,
    md2: md2::State,
    out: Frame,
}

/// A color channel as MilkDrop puts it in a vertex: 8 bits, whole numbers wrapping around
/// (1.2 is 50/255: some presets count on it).
fn byte(v: f64) -> f32 {
    ((v * 255.0) as i64 & 0xff) as f32 / 255.0
}

/// A colour of a custom wave's point as projectM keeps it (`color_modulo`): a float that
/// wraps at 256/255, not cut to a byte.
fn pm_color(v: f64) -> f32 {
    let m = 256.0f32 / 255.0;
    ((v as f32 % m) + m) % m
}

/// A float kept as a half float (RG16F), rounded to nearest.
fn half(x: f32) -> f32 {
    if !x.is_finite() || x == 0.0 {
        return x;
    }
    // below 2^-14 the step is that of the smallest subnormal, 2^-24
    let e = x.abs().log2().floor().max(-14.0);
    let q = (e - 10.0).exp2();
    (x / q).round_ties_even() * q
}

/// GLSL's pow as Mesa computes it, exp2(y * log2(x)): NaN for a negative base.
fn glsl_pow(x: f32, y: f32) -> f32 {
    (y * x.log2()).exp2()
}

/// The u the page takes for a warp vertex projectM leaves NaN.
pub const NAN_UV: f32 = 1.0e30;

/// A color channel 0..1 as MilkDrop puts it in a vertex: 8 bits.
fn byte01(v: f32) -> f32 {
    (v.clamp(0.0, 1.0) * 255.0).trunc() / 255.0
}

/// MilkDrop's smoothing of a wave: a point between each two (better than linear).
fn smooth(points: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let n = points.len();
    if n < 2 {
        return points.to_vec();
    }
    let (c1, c2, c3, c4) = (-0.15f32, 1.15f32, 1.15f32, -0.15f32);
    let inv = 1.0 / (c1 + c2 + c3 + c4);
    let mut out = Vec::with_capacity(n * 2);
    let mut below = 0;
    let mut above2 = 1;
    for i in 0..n - 1 {
        let above = above2;
        above2 = (i + 2).min(n - 1);
        out.push(points[i]);
        let mut p = [0.0; 2];
        for k in 0..2 {
            p[k] = (c1 * points[below][k]
                + c2 * points[i][k]
                + c3 * points[above][k]
                + c4 * points[above2][k])
                * inv;
        }
        out.push(p);
        below = i;
    }
    out.push(points[n - 1]);
    out
}

/// The hue's random phases for a seed, as MilkDrop's `CPlugin::Randomize` would set
/// m_fRandStart ((rand() % 64841) * 0.01 and so on — hundreds of radians, the corners start
/// anywhere on the circle); only the projectM profile uses them.
fn rand_start(seed: u64) -> [f32; 4] {
    let mut rng = seed | 1;
    let mut next = || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };
    // a small seed's first values are small: let it run a few steps first
    for _ in 0..8 {
        next();
    }
    let mut rand_start = [0.0f32; 4];
    for (r, m) in rand_start.iter_mut().zip([64841u64, 53751, 42661, 31571]) {
        *r = ((next() >> 33) % m) as f32 * 0.01;
    }
    rand_start
}

impl Engine {
    /// Gets a preset ready; `seed` makes its random numbers (the hue, the shaders'; `rand` has
    /// its own fixed seed, as ns-eel's and projectM's). Starts as
    /// MilkDrop's first preset does: no sound yet (its levels 0 in the init code), frame 0.
    pub fn new(preset: &Preset, opts: Options, seed: u64) -> Engine {
        Engine::start(preset, opts, seed, Sound::default(), 0, Vec::new())
    }

    /// Gets the next preset ready after `prev`: the sound and the frame count go on, as in
    /// MilkDrop, where they belong to the plugin, not to a preset — the init code sees the
    /// levels of the sound playing, `frame` keeps counting; so does the mesh the motion
    /// vectors read (the last frame's u/v).
    pub fn next(preset: &Preset, opts: Options, seed: u64, prev: Engine) -> Engine {
        Engine::start(preset, opts, seed, prev.sound, prev.frame_no, prev.uv)
    }

    /// As [`Engine::next`], `prev` playing on beside it (a soft change, [`crate::blend`]).
    pub fn after(preset: &Preset, opts: Options, seed: u64, prev: &Engine) -> Engine {
        Engine::start(
            preset,
            opts,
            seed,
            prev.sound.clone(),
            prev.frame_no,
            prev.uv.clone(),
        )
    }

    fn start(
        preset: &Preset,
        opts: Options,
        seed: u64,
        sound: Sound,
        frame_no: u64,
        mut uv: Vec<(f32, f32)>,
    ) -> Engine {
        let (w, h) = (opts.width.max(1) as f32, opts.height.max(1) as f32);
        let aspect_x = if h > w { w / h } else { 1.0 };
        let aspect_y = if w > h { h / w } else { 1.0 };
        let v = |k: &str, d: f64| preset.value(k, d);
        let flag = |k: &str, d: bool| v(k, d as u8 as f64).trunc() != 0.0;
        let fixed = Fixed {
            warp_anim_speed: v("fwarpanimspeed", 1.0) as f32,
            warp_scale: v("fwarpscale", 1.0) as f32,
            wave_scale: v("fwavescale", 1.0) as f32,
            wave_smoothing: v("fwavesmoothing", 0.75) as f32,
            mod_wave_alpha: flag("bmodwavealphabyvolume", false),
            mod_wave_alpha_start: v("fmodwavealphastart", 0.75) as f32,
            mod_wave_alpha_end: v("fmodwavealphaend", 0.95) as f32,
            hue_shader: v("fshader", 0.0) as f32,
        };
        let int = |k: &str, d: f64| v(k, d).trunc();
        let b = |k: &str, d: bool| flag(k, d) as u8 as f64;
        // mv_a: bMotionVectorsOn in old files, mv_a in new ones
        let mv_on = if int("bmotionvectorson", 0.0) != 0.0 {
            1.0
        } else {
            0.0
        };
        let base = vec![
            (Pf::zoom, v("zoom", 1.0)),
            (Pf::zoomexp, v("fzoomexponent", 1.0)),
            (Pf::rot, v("rot", 0.0)),
            (Pf::warp, v("warp", 1.0)),
            (Pf::cx, v("cx", 0.5)),
            (Pf::cy, v("cy", 0.5)),
            (Pf::dx, v("dx", 0.0)),
            (Pf::dy, v("dy", 0.0)),
            (Pf::sx, v("sx", 1.0)),
            (Pf::sy, v("sy", 1.0)),
            (Pf::decay, v("fdecay", 0.98)),
            (Pf::wave_a, v("fwavealpha", 0.8)),
            // MilkDrop reads these with rot's value (0) as the default, not their own
            (Pf::wave_r, v("wave_r", 0.0)),
            (Pf::wave_g, v("wave_g", 0.0)),
            (Pf::wave_b, v("wave_b", 0.0)),
            (Pf::wave_x, v("wave_x", 0.0)),
            (Pf::wave_y, v("wave_y", 0.0)),
            (Pf::wave_mystery, v("fwaveparam", 0.0)),
            (Pf::wave_mode, int("nwavemode", 0.0)),
            (Pf::ob_size, v("ob_size", 0.01)),
            (Pf::ob_r, v("ob_r", 0.0)),
            (Pf::ob_g, v("ob_g", 0.0)),
            (Pf::ob_b, v("ob_b", 0.0)),
            (Pf::ob_a, v("ob_a", 0.0)),
            (Pf::ib_size, v("ib_size", 0.01)),
            (Pf::ib_r, v("ib_r", 0.25)),
            (Pf::ib_g, v("ib_g", 0.25)),
            (Pf::ib_b, v("ib_b", 0.25)),
            (Pf::ib_a, v("ib_a", 0.0)),
            (Pf::mv_x, v("nmotionvectorsx", 12.0)),
            (Pf::mv_y, v("nmotionvectorsy", 9.0)),
            (Pf::mv_dx, v("mv_dx", 0.0)),
            (Pf::mv_dy, v("mv_dy", 0.0)),
            (Pf::mv_l, v("mv_l", 0.9)),
            (Pf::mv_r, v("mv_r", 1.0)),
            (Pf::mv_g, v("mv_g", 1.0)),
            (Pf::mv_b, v("mv_b", 1.0)),
            (Pf::mv_a, v("mv_a", mv_on)),
            (Pf::echo_zoom, v("fvideoechozoom", 2.0)),
            (Pf::echo_alpha, v("fvideoechoalpha", 0.0)),
            (Pf::echo_orient, int("nvideoechoorientation", 0.0)),
            (Pf::wave_usedots, b("bwavedots", false)),
            (Pf::wave_thick, b("bwavethick", false)),
            (Pf::wave_additive, b("badditivewaves", false)),
            (Pf::wave_brighten, b("bmaximizewavecolor", true)),
            (Pf::darken_center, b("bdarkencenter", false)),
            (Pf::gamma, v("fgammaadj", 2.0)),
            (Pf::wrap, b("btexwrap", true)),
            (Pf::invert, b("binvert", false)),
            (Pf::brighten, b("bbrighten", false)),
            (Pf::darken, b("bdarken", false)),
            (Pf::solarize, b("bsolarize", false)),
            (Pf::blur1_min, v("b1n", 0.0)),
            (Pf::blur2_min, v("b2n", 0.0)),
            (Pf::blur3_min, v("b3n", 0.0)),
            (Pf::blur1_max, v("b1x", 1.0)),
            (Pf::blur2_max, v("b2x", 1.0)),
            (Pf::blur3_max, v("b3x", 1.0)),
            (Pf::blur1_edge_darken, v("b1ed", 0.25)),
        ];

        // contexts: 0 per frame (and its init), 1 per vertex, then two per wave, one per shape
        let dialect = match opts.profile {
            Profile::MilkDrop => Dialect::MilkDrop,
            Profile::ProjectM => Dialect::ProjectM,
        };
        let mut pf = Ctx::new(0, Pf::NAMES, false, dialect);
        let mut pv = Ctx::new(1, Pv::NAMES, false, dialect);
        let init = pf.compile(&preset.per_frame_init);
        let per_frame = pf.compile(&preset.per_frame);
        let per_pixel = pv.compile(&preset.per_pixel);
        pf.ready();
        pv.ready();

        let waves = preset
            .waves
            .iter()
            .enumerate()
            .map(|(i, c)| Self::wave(c, 2 + i * 2, dialect))
            .collect();
        let shapes = preset
            .shapes
            .iter()
            .enumerate()
            .map(|(i, c)| Self::shape(c, 2 + CUSTOM * 2 + i, dialect))
            .collect();

        // MilkDrop 2 never calls CPlugin::Randomize, the only place m_fRandStart is set, and the
        // plugin is a global: its hue phases are always 0; projectM draws them at random
        let rand_start = if opts.profile == Profile::ProjectM {
            rand_start(seed)
        } else {
            [0.0; 4]
        };

        let mut mesh_points = Vec::new();
        for y in 0..=opts.mesh_y {
            for x in 0..=opts.mesh_x {
                let fx = x as f32 / opts.mesh_x as f32 * 2.0 - 1.0;
                let fy = y as f32 / opts.mesh_y as f32 * 2.0 - 1.0;
                let rad = ((fx * aspect_x).powi(2) + (fy * aspect_y).powi(2)).sqrt();
                let ang = if y == opts.mesh_y / 2 && x == opts.mesh_x / 2 {
                    0.0
                } else {
                    (fy * aspect_y).atan2(fx * aspect_x)
                };
                mesh_points.push(MeshPoint {
                    x: fx,
                    y: fy,
                    rad,
                    ang,
                });
            }
        }

        let mut e = Engine {
            opts,
            aspect_x,
            aspect_y,
            fixed,
            base,
            pf,
            pv,
            per_frame,
            per_pixel,
            q_init: [0.0; Q],
            monitor_init: 0.0,
            waves,
            shapes,
            env: Env::new(),
            sound,
            wave: [[0.0; SAMPLES]; 2],
            pm_wave: [[0.0; PM_WAVE]; 2],
            own_frames: 0,
            uv: {
                // another mesh size: none of it fits
                if uv.len() != mesh_points.len() {
                    uv.clear();
                }
                uv
            },
            mesh_points,
            frame_no,
            progress: 0.0,
            rand_start,
            shaders: Shaders::of_as(preset, opts.profile == Profile::ProjectM),
            md2: md2::State::new(seed),
            out: Frame::default(),
        };
        e.env.signed_mod = opts.profile == Profile::ProjectM;
        // the init programs run once, with the values of the first frame: the sound of the
        // frame before (MilkDrop runs them at the load, before the frame's sound comes)
        e.env.budget = FRAME_BUDGET;
        e.load_per_frame(0.0, 30.0);
        e.pf.run(&init, &mut e.env);
        e.q_init.copy_from_slice(e.pf.qs());
        e.monitor_init = e.pf.vals[Pf::monitor.at()];
        for i in 0..CUSTOM {
            let c = &preset.waves[i];
            let w = &mut e.waves[i];
            let init = w.pf.compile(&c.init);
            w.pf.ready();
            e.load_wave(i);
            let w = &mut e.waves[i];
            w.pf.run(&init, &mut e.env);
            w.t_init.copy_from_slice(w.pf.ts());
        }
        for i in 0..CUSTOM {
            let c = &preset.shapes[i];
            let s = &mut e.shapes[i];
            let init = s.pf.compile(&c.init);
            s.pf.ready();
            e.load_shape(i, 0);
            let s = &mut e.shapes[i];
            s.pf.run(&init, &mut e.env);
            s.t_init.copy_from_slice(s.pf.ts());
        }
        e
    }

    fn wave(c: &Custom, id: usize, dialect: Dialect) -> Wave {
        let v = |k: &str, d: f64| c.values.get(k).copied().unwrap_or(d);
        let flag = |k: &str| v(k, 0.0).trunc() != 0.0;
        let mut pf = Ctx::new(id, Wf::NAMES, true, dialect);
        let mut pp = Ctx::new(id + 1, Wp::NAMES, true, dialect);
        let per_frame = pf.compile(&c.per_frame);
        let per_point = pp.compile(&c.per_point);
        pf.ready();
        pp.ready();
        Wave {
            enabled: c.enabled(),
            samples: v("samples", 512.0).trunc(),
            sep: v("sep", 0.0).trunc() as i64,
            spectrum: flag("bspectrum"),
            dots: flag("busedots"),
            thick: flag("bdrawthick"),
            additive: flag("badditive"),
            scaling: v("scaling", 1.0) as f32,
            smoothing: v("smoothing", 0.5) as f32,
            rgba: [v("r", 1.0), v("g", 1.0), v("b", 1.0), v("a", 1.0)],
            pf,
            pp,
            per_frame,
            per_point,
            t_init: [0.0; T],
        }
    }

    fn shape(c: &Custom, id: usize, dialect: Dialect) -> Shape {
        let v = |k: &str, d: f64| c.values.get(k).copied().unwrap_or(d);
        let int = |k: &str, d: f64| v(k, d).trunc();
        let start = vec![
            (Sf::x, v("x", 0.5)),
            (Sf::y, v("y", 0.5)),
            (Sf::rad, v("rad", 0.1)),
            (Sf::ang, v("ang", 0.0)),
            (Sf::tex_zoom, v("tex_zoom", 1.0)),
            (Sf::tex_ang, v("tex_ang", 0.0)),
            (Sf::sides, int("sides", 4.0)),
            (Sf::additive, int("additive", 0.0)),
            (Sf::textured, int("textured", 0.0)),
            (Sf::num_inst, int("num_inst", 1.0)),
            (Sf::thick, int("thickoutline", 0.0)),
            (Sf::r, v("r", 1.0)),
            (Sf::g, v("g", 0.0)),
            (Sf::b, v("b", 0.0)),
            (Sf::a, v("a", 1.0)),
            (Sf::r2, v("r2", 0.0)),
            (Sf::g2, v("g2", 1.0)),
            (Sf::b2, v("b2", 0.0)),
            (Sf::a2, v("a2", 0.0)),
            (Sf::border_r, v("border_r", 1.0)),
            (Sf::border_g, v("border_g", 1.0)),
            (Sf::border_b, v("border_b", 1.0)),
            (Sf::border_a, v("border_a", 0.1)),
        ];
        let mut pf = Ctx::new(id, Sf::NAMES, true, dialect);
        let per_frame = pf.compile(&c.per_frame);
        pf.ready();
        Shape {
            enabled: c.enabled(),
            start,
            pf,
            per_frame,
            t_init: [0.0; T],
        }
    }

    /// The sound values every program sees, in the order time, fps, frame, progress, bass,
    /// mid, treb, bass_att, mid_att, treb_att.
    /// What every program reads of the frame. Time, fps and progress are floats in MilkDrop
    /// (`(double)(GetTime() - m_fStartTime)`), and so in projectM: a test on the edge
    /// (`above(time, t0 + .2)` on frame 12 at 60 fps) goes as it goes there.
    fn common(&self, time: f64, fps: f64) -> [f64; 10] {
        let s = &self.sound;
        let float = |x: f64| x as f32 as f64;
        [
            float(time),
            float(fps),
            self.frame_no as f64,
            float(self.progress),
            s.imm_rel[0] as f64,
            s.imm_rel[1] as f64,
            s.imm_rel[2] as f64,
            s.avg_rel[0] as f64,
            s.avg_rel[1] as f64,
            s.avg_rel[2] as f64,
        ]
    }

    fn load_per_frame(&mut self, time: f64, fps: f64) {
        let c = self.common(time, fps);
        let v = &mut self.pf.vals;
        for &(k, x) in &self.base {
            v[k.at()] = x;
        }
        for (k, x) in [
            Pf::time,
            Pf::fps,
            Pf::frame,
            Pf::progress,
            Pf::bass,
            Pf::mid,
            Pf::treb,
            Pf::bass_att,
            Pf::mid_att,
            Pf::treb_att,
        ]
        .into_iter()
        .zip(c)
        {
            v[k.at()] = x;
        }
        v[Pf::meshx.at()] = self.opts.mesh_x as f64;
        v[Pf::meshy.at()] = self.opts.mesh_y as f64;
        v[Pf::pixelsx.at()] = self.opts.width as f64;
        v[Pf::pixelsy.at()] = self.opts.height as f64;
        v[Pf::aspectx.at()] = 1.0 / self.aspect_x as f64;
        v[Pf::aspecty.at()] = 1.0 / self.aspect_y as f64;
        v[Pf::monitor.at()] = self.monitor_init;
        let q = self.q_init;
        self.pf.set_qs(&q);
    }

    fn time_now(&self) -> (f64, f64) {
        let v = &self.pf.vals;
        (v[Pf::time.at()], v[Pf::fps.at()])
    }

    fn load_wave(&mut self, i: usize) {
        let (time, fps) = self.time_now();
        let c = self.common(time, fps);
        let q: [f64; Q] = self.pf.qs().try_into().unwrap_or([0.0; Q]);
        let w = &mut self.waves[i];
        for (k, x) in [
            Wf::time,
            Wf::fps,
            Wf::frame,
            Wf::progress,
            Wf::bass,
            Wf::mid,
            Wf::treb,
            Wf::bass_att,
            Wf::mid_att,
            Wf::treb_att,
        ]
        .into_iter()
        .zip(c)
        {
            w.pf.vals[k.at()] = x;
        }
        w.pf.set_qs(&q);
        let t = w.t_init;
        w.pf.set_ts(&t);
        for (k, x) in [Wf::r, Wf::g, Wf::b, Wf::a].into_iter().zip(w.rgba) {
            w.pf.vals[k.at()] = x;
        }
        w.pf.vals[Wf::samples.at()] = w.samples;
    }

    fn load_shape(&mut self, i: usize, instance: usize) {
        let (time, fps) = self.time_now();
        let c = self.common(time, fps);
        let q: [f64; Q] = self.pf.qs().try_into().unwrap_or([0.0; Q]);
        let s = &mut self.shapes[i];
        for (k, x) in [
            Sf::time,
            Sf::fps,
            Sf::frame,
            Sf::progress,
            Sf::bass,
            Sf::mid,
            Sf::treb,
            Sf::bass_att,
            Sf::mid_att,
            Sf::treb_att,
        ]
        .into_iter()
        .zip(c)
        {
            s.pf.vals[k.at()] = x;
        }
        s.pf.set_qs(&q);
        let t = s.t_init;
        s.pf.set_ts(&t);
        for &(k, x) in &s.start {
            s.pf.vals[k.at()] = x;
        }
        s.pf.vals[Sf::instance.at()] = instance as f64;
    }

    /// The per-frame values after this frame's equations (for checks and the page).
    pub fn value(&self, name: &str) -> Option<f64> {
        self.pf.scope.get(name).map(|i| self.pf.vals[i])
    }

    /// Runs a frame: `time` in seconds from the start, `fps` the frame rate, `left` and
    /// `right` the last samples of the sound (−1..1, up to 576).
    pub fn render(&mut self, time: f64, fps: f64, left: &[f32], right: &[f32]) -> &Frame {
        let fps = fps.max(1.0);
        let projectm = self.projectm();
        self.sound
            .update(left, right, self.frame_no, fps as f32, projectm);

        // the main wave's samples: scaled and smoothed
        let scale = self.fixed.wave_scale / 128.0;
        let mix2 = self.fixed.wave_smoothing;
        let mix1 = scale * (1.0 - mix2);
        for ch in 0..2 {
            let src = &self.sound.wave[ch];
            let dst = &mut self.wave[ch];
            dst[0] = src[0] * scale;
            for i in 1..SAMPLES {
                dst[i] = src[i] * mix1 + dst[i - 1] * mix2;
            }
        }

        self.env.budget = FRAME_BUDGET;
        self.load_per_frame(time, fps);
        let per_frame = std::mem::replace(&mut self.per_frame, Program::empty());
        self.pf.run(&per_frame, &mut self.env);
        self.per_frame = per_frame;
        self.monitor_init = self.pf.vals[Pf::monitor.at()];
        let v = &mut self.pf.vals;
        v[Pf::gamma.at()] = v[Pf::gamma.at()].clamp(0.0, 8.0);
        v[Pf::echo_zoom.at()] = v[Pf::echo_zoom.at()].clamp(0.001, 1000.0);

        self.out.verts.clear();
        self.out.draws.clear();
        // the vectors first: MilkDrop draws them (DrawMotionVectors) before it works out
        // this frame's mesh (ComputeGridAlphaValues), from the last frame's u/v
        self.motion_vectors();
        self.warp_mesh(time);
        // projectM makes a blurring preset's blur textures on its first frame and leaves the
        // screen bound after that: the shapes, waves and borders of that frame are drawn
        // (their code runs) but go to the screen, not into the frame
        let lost = self.projectm() && self.own_frames == 0 && self.shaders.blur_passes() > 0;
        let kept = (self.out.verts.len(), self.out.draws.len());
        self.custom_shapes();
        self.custom_waves();
        self.main_wave(time as f32);
        self.borders();
        if lost {
            self.out.verts.truncate(kept.0);
            self.out.draws.truncate(kept.1);
        }
        self.composite(time as f32);
        self.out.uniforms = if self.shaders.warp.is_some() || self.shaders.comp.is_some() {
            let s = &self.sound;
            let b = |k: Pf| self.pf(k) as f32;
            let input = md2::FrameIn {
                time: time as f32,
                fps: fps as f32,
                frame: self.frame_no as f32,
                progress: self.progress as f32,
                imm_rel: s.imm_rel,
                avg_rel: s.avg_rel,
                blur: [
                    b(Pf::blur1_min),
                    b(Pf::blur1_max),
                    b(Pf::blur2_min),
                    b(Pf::blur2_max),
                    b(Pf::blur3_min),
                    b(Pf::blur3_max),
                    b(Pf::blur1_edge_darken),
                ],
                q: self.pf.qs(),
                width: self.opts.width as f32,
                height: self.opts.height as f32,
                rand_start: self.rand_start,
            };
            Some(self.md2.uniforms(&input))
        } else {
            None
        };
        self.frame_no += 1;
        self.own_frames += 1;
        &self.out
    }

    fn pf(&self, k: Pf) -> f64 {
        self.pf.vals[k.at()]
    }

    /// A per-frame colour channel (borders, motion vectors) as the profile's program puts it
    /// in a vertex: MilkDrop's D3DCOLOR_RGBA_01 — a byte that wraps, not clamped (a rainbow
    /// of `ob_r = sin(…)` goes below 0 and comes out bright); projectM's float is clamped.
    fn color(&self, v: f64) -> f32 {
        if self.projectm() {
            v.clamp(0.0, 1.0) as f32
        } else {
            byte(v)
        }
    }

    fn projectm(&self) -> bool {
        self.opts.profile == Profile::ProjectM
    }

    /// A per-frame value as the preset file sets it (before the equations).
    fn file(&self, k: Pf) -> f64 {
        self.base
            .iter()
            .find(|(b, _)| b.at() == k.at())
            .map_or(0.0, |&(_, x)| x)
    }

    /// A per-frame value the main wave and the composite take: the equations' (MilkDrop),
    /// or the file's (projectM).
    fn drawn(&self, k: Pf) -> f64 {
        if self.projectm() {
            self.file(k)
        } else {
            self.pf(k)
        }
    }

    fn warp_mesh(&mut self, time: f64) {
        let t = time as f32 * self.fixed.warp_anim_speed;
        let scale_inv = 1.0 / self.fixed.warp_scale;
        let f = [
            11.68 + 4.0 * (t * 1.413 + 10.0).cos(),
            8.77 + 3.0 * (t * 1.113 + 7.0).cos(),
            10.54 + 3.0 * (t * 1.233 + 3.0).cos(),
            11.49 + 4.0 * (t * 0.933 + 5.0).cos(),
        ];
        // the per-vertex equations' read-only values, once a frame
        let motion = [
            Pv::zoom,
            Pv::zoomexp,
            Pv::rot,
            Pv::warp,
            Pv::cx,
            Pv::cy,
            Pv::dx,
            Pv::dy,
            Pv::sx,
            Pv::sy,
        ];
        let from = [
            Pf::zoom,
            Pf::zoomexp,
            Pf::rot,
            Pf::warp,
            Pf::cx,
            Pf::cy,
            Pf::dx,
            Pf::dy,
            Pf::sx,
            Pf::sy,
        ];
        let frame_motion: Vec<f64> = from.iter().map(|&k| self.pf(k)).collect();
        let has_pp = !self.per_pixel.is_empty();
        if has_pp {
            let pairs = [
                (Pv::time, Pf::time),
                (Pv::fps, Pf::fps),
                (Pv::frame, Pf::frame),
                (Pv::progress, Pf::progress),
                (Pv::bass, Pf::bass),
                (Pv::mid, Pf::mid),
                (Pv::treb, Pf::treb),
                (Pv::bass_att, Pf::bass_att),
                (Pv::mid_att, Pf::mid_att),
                (Pv::treb_att, Pf::treb_att),
                (Pv::meshx, Pf::meshx),
                (Pv::meshy, Pf::meshy),
                (Pv::pixelsx, Pf::pixelsx),
                (Pv::pixelsy, Pf::pixelsy),
                (Pv::aspectx, Pf::aspectx),
                (Pv::aspecty, Pf::aspecty),
            ];
            for (a, b) in pairs {
                self.pv.vals[a.at()] = self.pf.vals[b.at()];
            }
            let q: [f64; Q] = self.pf.qs().try_into().unwrap_or([0.0; Q]);
            self.pv.set_qs(&q);
        }
        let per_pixel = std::mem::replace(&mut self.per_pixel, Program::empty());
        self.out.mesh.clear();
        self.uv.clear();
        let (ax, ay) = (self.aspect_x, self.aspect_y);
        // projectM's frame stands the other way up, its warp waves' y not turned with it
        let projectm = self.projectm();
        let wy = if projectm { -1.0 } else { 1.0 };
        for p in &self.mesh_points {
            let m: [f32; 10] = if has_pp {
                let v = &mut self.pv.vals;
                v[Pv::x.at()] = (p.x * 0.5 * ax + 0.5) as f64;
                v[Pv::y.at()] = (p.y * -0.5 * ay + 0.5) as f64;
                v[Pv::rad.at()] = p.rad as f64;
                v[Pv::ang.at()] = p.ang as f64;
                for (k, &x) in motion.iter().zip(&frame_motion) {
                    v[k.at()] = x;
                }
                self.pv.run(&per_pixel, &mut self.env);
                let v = &self.pv.vals;
                std::array::from_fn(|i| v[motion[i].at()] as f32)
            } else {
                std::array::from_fn(|i| frame_motion[i] as f32)
            };
            let [zoom, zoomexp, rot, warp, cx, cy, dx, dy, sx, sy] = m;
            // MilkDrop takes the power on the CPU (a negative zoom to a whole power is a
            // number); projectM in its vertex shader, where Mesa's pow is exp2(y * log2(x)):
            // NaN for any negative base
            let zoom2 = if projectm {
                glsl_pow(zoom, glsl_pow(zoomexp, p.rad * 2.0 - 1.0))
            } else {
                zoom.powf(zoomexp.powf(p.rad * 2.0 - 1.0))
            };
            let zinv = 1.0 / zoom2;
            // u, v: where on the previous frame, from its top left
            let mut u = p.x * ax * 0.5 * zinv + 0.5;
            let mut v = -p.y * ay * 0.5 * zinv + 0.5;
            u = (u - cx) / sx + cx;
            v = (v - cy) / sy + cy;
            let w = warp * 0.0035;
            let py = p.y * wy;
            u += w * (t * 0.333 + scale_inv * (p.x * f[0] - py * f[3])).sin();
            v += w * (t * 0.375 - scale_inv * (p.x * f[2] + py * f[1])).cos();
            u += w * (t * 0.753 - scale_inv * (p.x * f[1] - py * f[2])).cos();
            v += w * (t * 0.825 + scale_inv * (p.x * f[0] + py * f[3])).sin();
            let (u2, v2) = (u - cx, v - cy);
            let (s, c) = rot.sin_cos();
            u = u2 * c - v2 * s + cx;
            v = u2 * s + v2 * c + cy;
            u -= dx;
            v -= dy;
            u = (u - 0.5) / ax + 0.5;
            v = (v - 0.5) / ay + 0.5;
            self.uv.push((u, v));
            // the per-vertex equations' y is 0 at the top: the row of p.y = −1 is the bottom.
            // A NaN u/v in projectM's warp makes the whole triangle NaN; the page draws such a
            // triangle as its GL does (milkviz.js, WARP_FS), marked by a huge u
            let (u, v) = if projectm && (u.is_nan() || v.is_nan()) {
                (NAN_UV, 0.0)
            } else {
                (u, v)
            };
            self.out.mesh.extend_from_slice(&[p.x, p.y, u, 1.0 - v]);
        }
        self.per_pixel = per_pixel;
    }

    fn push(&mut self, mode: Mode, flags: u32, point_size: f32, verts: &[[f32; 8]]) {
        if verts.is_empty() {
            return;
        }
        let first = (self.out.verts.len() / 8) as u32;
        // MilkDrop draws on Direct3D 9, whose pixel centres sit on whole screen coordinates:
        // a point or line lands half a pixel right of and below where GL puts it. The warp
        // and the composite make up for it themselves (a half-texel offset in their u/v), so
        // only what is drawn here moves; projectM draws on GL as it is. A sixteenth of a pixel
        // short of half: an edge right on a pixel centre then lets the pixel in at the top and
        // left and out at the bottom and right — Direct3D 9's top-left rule, whatever the GL
        // rasterizer does with a tie (a border at y = 1 covered the top row only so); a
        // sixteenth, as rasterizers snap vertices to that much at the coarsest
        let (sx, sy) = if self.projectm() {
            (0.0, 0.0)
        } else {
            (
                D3D9_SHIFT / self.opts.width as f32,
                -D3D9_SHIFT / self.opts.height as f32,
            )
        };
        for v in verts {
            self.out.verts.extend_from_slice(&[
                v[0] + sx,
                v[1] + sy,
                v[2],
                v[3],
                v[4],
                v[5],
                v[6],
                v[7],
            ]);
        }
        self.out.draws.push(Draw {
            mode,
            flags,
            first,
            count: verts.len() as u32,
            point_size,
        });
    }

    /// Lines or points, four times one texel apart when thick: right, then down, then left,
    /// as MilkDrop adds `x_inc` and `y_inc` — its y up in the vertices, but its projection
    /// (`D3DXMatrixOrthoLH(2, -2)`) turns them over, so the copies go down the screen.
    fn push_lines(&mut self, mode: Mode, flags: u32, size: f32, verts: &[[f32; 8]], fat: bool) {
        let (xi, yi) = (2.0 / self.opts.width as f32, -2.0 / self.opts.height as f32);
        self.push_offsets(mode, flags, size, verts, fat, xi, yi);
    }

    /// The same with the steps given: right by `xi`, then by `yi` (in clip space), then back.
    #[allow(clippy::too_many_arguments)]
    fn push_offsets(
        &mut self,
        mode: Mode,
        flags: u32,
        size: f32,
        verts: &[[f32; 8]],
        fat: bool,
        xi: f32,
        yi: f32,
    ) {
        let offsets: &[(f32, f32)] = if fat {
            &[(0.0, 0.0), (xi, 0.0), (xi, yi), (0.0, yi)]
        } else {
            &[(0.0, 0.0)]
        };
        for &(ox, oy) in offsets {
            let moved: Vec<[f32; 8]> = verts
                .iter()
                .map(|v| {
                    let mut v = *v;
                    v[0] += ox;
                    v[1] += oy;
                    v
                })
                .collect();
            if flags & SMOOTH != 0 {
                self.push_smooth(mode, flags, &moved);
            } else {
                self.push(mode, flags, size, &moved);
            }
        }
    }

    /// Lines (`Lines` or `LineStrip`) as projectM draws them with `GL_LINE_SMOOTH` on Mesa:
    /// each segment a quad reaching [`PM_LINE_REACH`] pixels to either side, ending where it
    /// ends (closer to the reference than reaching past them, short motion vectors most),
    /// its coverage falling off across it (see [`SMOOTH`]).
    fn push_smooth(&mut self, mode: Mode, flags: u32, verts: &[[f32; 8]]) {
        let (hw, hh) = (self.opts.width as f32 * 0.5, self.opts.height as f32 * 0.5);
        let reach = PM_LINE_REACH;
        let pairs: Vec<(usize, usize)> = match mode {
            Mode::Lines => (0..verts.len() / 2).map(|i| (2 * i, 2 * i + 1)).collect(),
            _ => (1..verts.len()).map(|i| (i - 1, i)).collect(),
        };
        let mut tris = Vec::with_capacity(pairs.len() * 6);
        for (i, j) in pairs {
            let (a, b) = (verts[i], verts[j]);
            // in pixels
            let (dx, dy) = ((b[0] - a[0]) * hw, (b[1] - a[1]) * hh);
            let len = (dx * dx + dy * dy).sqrt();
            let (tx, ty) = if len > 0.0 {
                (dx / len, dy / len)
            } else {
                (1.0, 0.0)
            };
            if len > PM_LINE_MAX {
                continue;
            }
            let (nx, ny) = (-ty, tx);
            let corner = |v: [f32; 8], side: f32| {
                let mut c = v;
                c[0] += nx * side * reach / hw;
                c[1] += ny * side * reach / hh;
                c[6] = side * reach;
                c[7] = reach;
                c
            };
            let (a0, a1) = (corner(a, -1.0), corner(a, 1.0));
            let (b0, b1) = (corner(b, -1.0), corner(b, 1.0));
            tris.extend_from_slice(&[a0, a1, b1, a0, b1, b0]);
        }
        self.push(Mode::Triangles, flags, 1.0, &tris);
    }

    /// The same as projectM finds it: from a texture of u/v (RG16F, the frame's size) that
    /// the last frame's warp drew — each texel the mesh's triangles interpolated at its
    /// centre (the diagonal from a cell's bottom right to its top left), kept as half
    /// floats — read bilinearly at the point (clamped at the edges). `fx`, `fy` as in
    /// [`Engine::source_of`]; the u and v it gives, not turned.
    fn source_pm(&self, fx: f32, fy: f32) -> Option<(f32, f32)> {
        let (gx, gy) = (self.opts.mesh_x, self.opts.mesh_y);
        if self.uv.len() != (gx + 1) * (gy + 1) {
            return None;
        }
        let (w, h) = (self.opts.width as usize, self.opts.height as usize);
        let at = |x: usize, y: usize| self.uv[y * (gx + 1) + x];
        let texel = |i: usize, j: usize| {
            let cx = (i as f32 + 0.5) / w as f32 * gx as f32;
            let cy = (j as f32 + 0.5) / h as f32 * gy as f32;
            let (x0, y0) = ((cx as usize).min(gx - 1), (cy as usize).min(gy - 1));
            let (dx, dy) = (cx - x0 as f32, cy - y0 as f32);
            let (a, b, c, d) = (
                at(x0, y0),
                at(x0 + 1, y0),
                at(x0, y0 + 1),
                at(x0 + 1, y0 + 1),
            );
            let (u, v) = if dx + dy <= 1.0 {
                (
                    a.0 + dx * (b.0 - a.0) + dy * (c.0 - a.0),
                    a.1 + dx * (b.1 - a.1) + dy * (c.1 - a.1),
                )
            } else {
                let (ex, ey) = (1.0 - dx, 1.0 - dy);
                (
                    d.0 + ex * (c.0 - d.0) + ey * (b.0 - d.0),
                    d.1 + ex * (c.1 - d.1) + ey * (b.1 - d.1),
                )
            };
            // stored as projectM has it: its v the other way
            (half(u), 1.0 - half(1.0 - v))
        };
        let (tx, ty) = (fx * w as f32 - 0.5, fy * h as f32 - 0.5);
        let (i0, j0) = (tx.floor(), ty.floor());
        let (ax, ay) = (tx - i0, ty - j0);
        let ci = |k: f32, n: usize| (k.max(0.0) as usize).min(n - 1);
        let (i0, i1) = (ci(i0, w), ci(i0 + 1.0, w));
        let (j0, j1) = (ci(j0, h), ci(j0 + 1.0, h));
        let mut u = 0.0;
        let mut v = 0.0;
        for (i, j, k) in [
            (i0, j0, (1.0 - ax) * (1.0 - ay)),
            (i1, j0, ax * (1.0 - ay)),
            (i0, j1, (1.0 - ax) * ay),
            (i1, j1, ax * ay),
        ] {
            let (a, b) = texel(i, j);
            u += a * k;
            v += b * k;
        }
        Some((u, 1.0 - v))
    }

    /// The point of the previous frame a point of this one comes from (the mesh, bilinear):
    /// both from the bottom left, 0..1, as in MilkDrop's ReversePropagatePoint — the mesh's
    /// rows go bottom to top, so `fy` picks the row as it is, and the source's v (from the
    /// top) is turned back.
    fn source_of(&self, fx: f32, fy: f32) -> Option<(f32, f32)> {
        let (gx, gy) = (self.opts.mesh_x, self.opts.mesh_y);
        let (x0, y0) = ((fx * gx as f32) as usize, (fy * gy as f32) as usize);
        let (dx, dy) = (fx * gx as f32 - x0 as f32, fy * gy as f32 - y0 as f32);
        if fx < 0.0 || fy < 0.0 || x0 + 1 > gx || y0 + 1 > gy {
            return None;
        }
        // no last frame's mesh yet (a preset's first frame): nothing to read
        if self.uv.len() != (gx + 1) * (gy + 1) {
            return None;
        }
        let at = |x: usize, y: usize| self.uv[y * (gx + 1) + x];
        let mut u = 0.0;
        let mut v = 0.0;
        for (x, y, w) in [
            (x0, y0, (1.0 - dx) * (1.0 - dy)),
            (x0 + 1, y0, dx * (1.0 - dy)),
            (x0, y0 + 1, (1.0 - dx) * dy),
            (x0 + 1, y0 + 1, dx * dy),
        ] {
            let (a, b) = at(x, y);
            u += a * w;
            v += b * w;
        }
        Some((u, 1.0 - v))
    }

    fn motion_vectors(&mut self) {
        let a = self.pf(Pf::mv_a) as f32;
        // the very first frame has none: MilkDrop draws them into the frame before and then,
        // on the first frame since a resize, clears that frame (m_nFramesSinceResize == 0);
        // projectM skips them then (m_isFirstFrame)
        if a < 0.001 || self.frame_no == 0 {
            return;
        }
        let mvx = self.pf(Pf::mv_x) as f32;
        let mvy = self.pf(Pf::mv_y) as f32;
        let (mut nx, mut ny) = (mvx.trunc() as i64, mvy.trunc() as i64);
        let (mut dx, mut dy) = (mvx - nx as f32, mvy - ny as f32);
        if nx > 64 {
            nx = 64;
            dx = 0.0;
        }
        if ny > 48 {
            ny = 48;
            dy = 0.0;
        }
        if nx <= 0 || ny <= 0 {
            return;
        }
        let (dx, dy) = (dx.clamp(0.0, 1.0), dy.clamp(0.0, 1.0));
        let dx2 = self.pf(Pf::mv_dx) as f32;
        let dy2 = self.pf(Pf::mv_dy) as f32;
        let len_mult = self.pf(Pf::mv_l) as f32;
        let projectm = self.projectm();
        // MilkDrop: a texel; projectM: the diagonal of 1.25 texels (its smoothed lines lose
        // the shortest otherwise)
        let min_len = if projectm {
            let (iw, ih) = (
                1.25 / self.opts.width as f32,
                1.25 / self.opts.height as f32,
            );
            (iw * iw + ih * ih).sqrt()
        } else {
            1.0 / self.opts.width as f32
        };
        let color = [Pf::mv_r, Pf::mv_g, Pf::mv_b, Pf::mv_a].map(|k| self.color(self.pf(k)));
        let mut verts = Vec::new();
        for y in 0..ny {
            let fy = (y as f32 + 0.25) / (ny as f32 + dy + 0.25 - 1.0) - dy2;
            if !(fy > 0.0001 && fy < 0.9999) {
                continue;
            }
            for x in 0..nx {
                let fx = (x as f32 + 0.25) / (nx as f32 + dx + 0.25 - 1.0) + dx2;
                if !(fx > 0.0001 && fx < 0.9999) {
                    continue;
                }
                // projectM reads the warp at the mirrored point and turns its v back
                let found = if projectm {
                    self.source_pm(fx, 1.0 - fy).map(|(u, v)| (u, 1.0 - v))
                } else {
                    self.source_of(fx, fy)
                };
                let Some((fx2, fy2)) = found else {
                    continue;
                };
                // projectM's NaN from a NaN warp: the line's vertex is NaN, nothing is drawn
                if projectm && (fx2.is_nan() || fy2.is_nan()) {
                    continue;
                }
                let (mut ddx, mut ddy) = ((fx2 - fx) * len_mult, (fy2 - fy) * len_mult);
                let len = (ddx * ddx + ddy * ddy).sqrt();
                // MilkDrop's order of tests: a NaN length (a warp gone NaN, as pow of a
                // negative zoomexp) fails both and takes the shortest trail
                if len > min_len {
                } else if len > 1e-8 {
                    ddx *= min_len / len;
                    ddy *= min_len / len;
                } else {
                    (ddx, ddy) = (min_len, min_len);
                }
                // MilkDrop puts these y the other way from shapes and waves (DrawMotionVectors:
                // fy * 2 - 1, through the same projection): fy from the top of the picture,
                // while the mesh row it read (ReversePropagatePoint) counts from the bottom — a
                // vector stands mirrored from the point it shows; projectM draws it there
                let sign = if projectm { 1.0 } else { -1.0 };
                for (px, py) in [(fx, fy), (fx + ddx, fy + ddy)] {
                    let [r, g, b, a] = color;
                    verts.push([
                        px * 2.0 - 1.0,
                        sign * (py * 2.0 - 1.0),
                        r,
                        g,
                        b,
                        a,
                        0.0,
                        0.0,
                    ]);
                }
            }
        }
        if self.projectm() {
            // projectM draws them smooth (GL_LINE_SMOOTH)
            self.push_smooth(Mode::Lines, BEFORE_WARP | SMOOTH, &verts);
        } else {
            self.push(Mode::Lines, BEFORE_WARP, 1.0, &verts);
        }
    }

    fn custom_shapes(&mut self) {
        // MilkDrop has only `m_fAspectY` here: a window taller than wide it never had in
        // mind, and there its round shapes were tall. The other way as for its waves
        // (1 in a wide or a square window: the same as MilkDrop's)
        let (ax, ay) = (self.aspect_x, self.aspect_y);
        for i in 0..self.shapes.len() {
            if !self.shapes[i].enabled {
                continue;
            }
            let instances = self.shapes[i]
                .start
                .iter()
                .find(|(k, _)| matches!(k, Sf::num_inst))
                .map_or(1.0, |&(_, x)| x)
                .clamp(0.0, 1024.0) as usize;
            for instance in 0..instances {
                self.load_shape(i, instance);
                let s = &mut self.shapes[i];
                let per_frame = std::mem::replace(&mut s.per_frame, Program::empty());
                s.pf.run(&per_frame, &mut self.env);
                s.per_frame = per_frame;
                let g = |k: Sf| s.pf.vals[k.at()];
                let sides = (g(Sf::sides) as i64).clamp(3, 100) as usize;
                let additive = g(Sf::additive) as i64 != 0;
                let textured = g(Sf::textured) as i64 != 0;
                let thick = g(Sf::thick) as i64 != 0;
                let (x, y) = (g(Sf::x) as f32 * 2.0 - 1.0, g(Sf::y) as f32 * -2.0 + 1.0);
                let (rad, ang) = (g(Sf::rad) as f32, g(Sf::ang) as f32);
                let (tex_ang, tex_zoom) = (g(Sf::tex_ang) as f32, g(Sf::tex_zoom) as f32);
                let inner = [
                    byte(g(Sf::r)),
                    byte(g(Sf::g)),
                    byte(g(Sf::b)),
                    byte(g(Sf::a)),
                ];
                let outer = [
                    byte(g(Sf::r2)),
                    byte(g(Sf::g2)),
                    byte(g(Sf::b2)),
                    byte(g(Sf::a2)),
                ];
                let border = [
                    byte(g(Sf::border_r)),
                    byte(g(Sf::border_g)),
                    byte(g(Sf::border_b)),
                    byte(g(Sf::border_a)),
                ];
                let border_a = g(Sf::border_a);
                // MilkDrop's y is down here; the picture is shown the other way up, so the
                // shapes' y goes up on the screen
                let mut fan = vec![[x, -y, inner[0], inner[1], inner[2], inner[3], 0.5, 0.5]];
                for j in 0..=sides {
                    let t = (j % sides) as f32 / sides as f32;
                    let a = t * PI * 2.0 + ang + PI * 0.25;
                    let ta = t * PI * 2.0 + tex_ang + PI * 0.25;
                    let px = x + rad * a.cos() * ay;
                    let py = y + rad * a.sin() * ax;
                    let tu = 0.5 + 0.5 * ta.cos() / tex_zoom * ay;
                    // MilkDrop's tv counts from the top row of the frame; ours is stored
                    // bottom row first
                    let tv = 0.5 + 0.5 * ta.sin() / tex_zoom * ax;
                    fan.push([
                        px,
                        -py,
                        outer[0],
                        outer[1],
                        outer[2],
                        outer[3],
                        tu,
                        1.0 - tv,
                    ]);
                }
                let flags =
                    if additive { ADDITIVE } else { 0 } | if textured { TEXTURED } else { 0 };
                self.push(Mode::TriangleFan, flags, 1.0, &fan);
                if border_a > 0.0 {
                    let line: Vec<[f32; 8]> = fan[1..]
                        .iter()
                        .map(|v| {
                            [
                                v[0], v[1], border[0], border[1], border[2], border[3], 0.0, 0.0,
                            ]
                        })
                        .collect();
                    // blended as the fill: MilkDrop (and projectM) leave the blend as it is
                    let flags = if additive { ADDITIVE } else { 0 };
                    if self.projectm() {
                        // projectM's thick outline: four times a pixel apart
                        let (xi, yi) =
                            (1.0 / self.opts.width as f32, -1.0 / self.opts.height as f32);
                        // drawn smooth (GL_LINE_SMOOTH)
                        self.push_offsets(
                            Mode::LineStrip,
                            flags | SMOOTH,
                            1.0,
                            &line,
                            thick,
                            xi,
                            yi,
                        );
                    } else {
                        self.push_lines(Mode::LineStrip, flags, 1.0, &line, thick);
                    }
                }
            }
        }
    }

    fn custom_waves(&mut self) {
        let wave_scale = self.fixed.wave_scale;
        let (iax, iay) = (1.0 / self.aspect_x, 1.0 / self.aspect_y);
        let big = self.opts.width >= 1024;
        let projectm = self.projectm();
        for i in 0..self.waves.len() {
            if !self.waves[i].enabled {
                continue;
            }
            self.load_wave(i);
            let (time, fps) = self.time_now();
            let c = self.common(time, fps);
            let w = &mut self.waves[i];
            let per_frame = std::mem::replace(&mut w.per_frame, Program::empty());
            w.pf.run(&per_frame, &mut self.env);
            w.per_frame = per_frame;
            for (k, x) in [
                Wp::time,
                Wp::fps,
                Wp::frame,
                Wp::progress,
                Wp::bass,
                Wp::mid,
                Wp::treb,
                Wp::bass_att,
                Wp::mid_att,
                Wp::treb_att,
            ]
            .into_iter()
            .zip(c)
            {
                w.pp.vals[k.at()] = x;
            }
            let q: [f64; Q] = w.pf.qs().try_into().unwrap_or([0.0; Q]);
            let t: [f64; T] = w.pf.ts().try_into().unwrap_or([0.0; T]);
            w.pp.set_qs(&q);
            w.pp.set_ts(&t);
            let n = (w.pf.vals[Wf::samples.at()] as i64).min(512);
            if !(n >= 2 || (w.dots && n >= 1)) {
                continue;
            }
            let n = n as usize;
            let max = if w.spectrum { 512 } else { WAVE_SAMPLES } as i64;
            let mult = if w.spectrum { 0.15 } else { 0.004 } * w.scaling * wave_scale;
            let sound = &self.sound;
            let (j0, j1, step) = if projectm {
                // projectM stretches its 480 samples (or the spectrum less sep) over the
                // wave from the start, and leaves sep out of a waveform
                let sep = w.sep.clamp(0, n as i64 - 1);
                let step = if w.spectrum {
                    (max - sep) as f32 / n as f32
                } else if n as i64 > max {
                    max as f32 / n as f32
                } else {
                    1.0
                };
                (0, 0, step)
            } else if w.spectrum {
                (0, 0, (max - w.sep) as f32 / n as f32)
            } else {
                let mid = (max - n as i64) / 2;
                (mid - w.sep / 2, mid + w.sep / 2, 1.0)
            };
            // MilkDrop reads past a channel's samples into what lies next to them in its sound
            // (left wave, right wave, left spectrum, right spectrum, one after the other): a
            // wave of 512 samples starts 16 before the 480 drawn, the right one in the left's
            // tail; before the left wave lie the shell's levels, taken as 0 here
            let at = |ch: usize, j: i64| -> f32 {
                let base = if w.spectrum {
                    2 * SAMPLES + ch * 512
                } else {
                    ch * SAMPLES
                };
                let Ok(k) = usize::try_from(base as i64 + j) else {
                    return 0.0;
                };
                match k {
                    k if k < 2 * SAMPLES => sound.wave[k / SAMPLES][k % SAMPLES],
                    k if k < 2 * SAMPLES + 1024 => {
                        let k = k - 2 * SAMPLES;
                        sound.spectrum[k / 512][k % 512]
                    }
                    _ => 0.0,
                }
            };
            let mix1 = (w.smoothing * 0.98).powf(0.5);
            let mix2 = 1.0 - mix1;
            let mut tmp = [vec![0.0f32; n], vec![0.0f32; n]];
            for (ch, base) in [(0, j0), (1, j1)] {
                tmp[ch][0] = at(ch, base);
                for j in 1..n {
                    tmp[ch][j] =
                        at(ch, (j as f32 * step) as i64 + base) * mix2 + tmp[ch][j - 1] * mix1;
                }
                for j in (0..n.saturating_sub(1)).rev() {
                    tmp[ch][j] = tmp[ch][j] * mix2 + tmp[ch][j + 1] * mix1;
                }
                for x in &mut tmp[ch] {
                    *x *= mult;
                }
            }
            let rgba: [f64; 4] =
                std::array::from_fn(|k| w.pf.vals[[Wf::r, Wf::g, Wf::b, Wf::a][k].at()]);
            let j_mult = 1.0 / (n as f32 - 1.0);
            let mut points = Vec::with_capacity(n);
            let mut colors = Vec::with_capacity(n);
            let per_point = std::mem::replace(&mut w.per_point, Program::empty());
            for j in 0..n {
                let (v1, v2) = (tmp[0][j], tmp[1][j]);
                let p = &mut w.pp.vals;
                p[Wp::sample.at()] = (j as f32 * j_mult) as f64;
                p[Wp::value1.at()] = v1 as f64;
                p[Wp::value2.at()] = v2 as f64;
                p[Wp::x.at()] = (0.5 + v1) as f64;
                p[Wp::y.at()] = (0.5 + v2) as f64;
                for (k, x) in [Wp::r, Wp::g, Wp::b, Wp::a].into_iter().zip(rgba) {
                    p[k.at()] = x;
                }
                w.pp.run(&per_point, &mut self.env);
                let p = &w.pp.vals;
                // y up on the screen (see the shapes)
                points.push([
                    (p[Wp::x.at()] as f32 * 2.0 - 1.0) * iax,
                    -((p[Wp::y.at()] as f32 * -2.0 + 1.0) * iay),
                ]);
                let c = |v: f64| if projectm { pm_color(v) } else { byte(v) };
                colors.push([
                    c(p[Wp::r.at()]),
                    c(p[Wp::g.at()]),
                    c(p[Wp::b.at()]),
                    c(p[Wp::a.at()]),
                ]);
            }
            w.per_point = per_point;
            let (dots, thick, additive) = (w.dots, w.thick, w.additive);
            let flags = if additive { ADDITIVE } else { 0 };
            // projectM smooths dots too
            let verts: Vec<[f32; 8]> = if dots && !projectm {
                points
                    .iter()
                    .zip(&colors)
                    .map(|(p, c)| [p[0], p[1], c[0], c[1], c[2], c[3], 0.0, 0.0])
                    .collect()
            } else {
                // smoothing doubles the points; each new one takes the color before it
                let sm = smooth(&points);
                sm.iter()
                    .enumerate()
                    .map(|(k, p)| {
                        let c = colors[(k / 2).min(n - 1)];
                        [p[0], p[1], c[0], c[1], c[2], c[3], 0.0, 0.0]
                    })
                    .collect()
            };
            if projectm {
                // projectM: dots once, 2 pixels when thick; thick lines four times a pixel
                // apart (its y step the width's too)
                let size = if thick { 2.0 } else { 1.0 };
                let step = 1.0 / self.opts.width as f32;
                let mode = if dots { Mode::Points } else { Mode::LineStrip };
                self.push_offsets(mode, flags, size, &verts, thick && !dots, step, -step);
            } else if dots {
                let size = if big { 2.0 } else { 1.0 } + if thick { 1.0 } else { 0.0 };
                self.push(Mode::Points, flags, size, &verts);
            } else {
                self.push_lines(Mode::LineStrip, flags, 1.0, &verts, thick);
            }
        }
    }

    // MilkDrop's own rounded constants (6.28, 3.1416, 1.57): the waves move as they did there
    #[allow(clippy::approx_constant)]
    fn main_wave(&mut self, time: f32) {
        if self.projectm() {
            self.main_wave_projectm(time);
            return;
        }
        let mut cr = (self.pf(Pf::wave_r) as f32).clamp(0.0, 1.0);
        let mut cg = (self.pf(Pf::wave_g) as f32).clamp(0.0, 1.0);
        let mut cb = (self.pf(Pf::wave_b) as f32).clamp(0.0, 1.0);
        if self.pf(Pf::wave_brighten) != 0.0 {
            let max = cr.max(cg).max(cb);
            if max > 0.01 {
                cr /= max;
                cg /= max;
                cb /= max;
            }
        }
        let pos_x = self.pf(Pf::wave_x) as f32 * 2.0 - 1.0;
        let pos_y = self.pf(Pf::wave_y) as f32 * 2.0 - 1.0;
        let param = self.pf(Pf::wave_mystery) as f32;
        let mode = (self.drawn(Pf::wave_mode) as i64) % WAVE_MODES;
        let (fl, fr) = (&self.wave[0], &self.wave[1]);
        let l = |i: usize| fl.get(i).copied().unwrap_or(0.0);
        let r = |i: usize| fr.get(i).copied().unwrap_or(0.0);
        let (ax, ay) = (self.aspect_x, self.aspect_y);
        let tex = self.opts.width;
        let mut param2 = param;
        if matches!(mode, 0 | 1 | 4) && !(-1.0..=1.0).contains(&param2) {
            param2 = param2 * 0.5 + 0.5;
            param2 -= param2.floor();
            param2 = param2.abs() * 2.0 - 1.0;
        }
        let s = &self.sound;
        let volume = (s.imm_rel[0] + s.imm_rel[1] + s.imm_rel[2]) * 0.333;
        let f = &self.fixed;
        let by_volume = |a: f32| {
            if f.mod_wave_alpha {
                a * (volume - f.mod_wave_alpha_start)
                    / (f.mod_wave_alpha_end - f.mod_wave_alpha_start)
            } else {
                a
            }
        };
        let by_size = |a: f32, k: [f32; 4]| match tex {
            256 => a * k[0],
            512 => a * k[1],
            1024 => a * k[2],
            2048 => a * k[3],
            _ => a,
        };
        let mut alpha = self.pf(Pf::wave_a) as f32;
        let mut pts: Vec<[f32; 2]> = Vec::new();
        let mut brk: Option<usize> = None;
        match mode {
            0 => {
                let n = WAVE_SAMPLES / 2;
                let off = (WAVE_SAMPLES - n) / 2;
                alpha = by_volume(alpha);
                let inv = 1.0 / (n as f32 - 1.0);
                for i in 0..n {
                    let mut rad = 0.5 + 0.4 * r(i + off) + param2;
                    let ang = i as f32 * inv * 6.28 + time * 0.2;
                    if i < n / 10 {
                        let mix = i as f32 / (n as f32 * 0.1);
                        let mix = 0.5 - 0.5 * (mix * 3.1416).cos();
                        let rad2 = 0.5 + 0.4 * r(i + n + off) + param2;
                        rad = rad2 * (1.0 - mix) + rad * mix;
                    }
                    pts.push([rad * ang.cos() * ay + pos_x, rad * ang.sin() * ax + pos_y]);
                }
                pts.push(pts[0]);
            }
            1 => {
                alpha = by_volume(alpha * 1.25);
                for i in 0..WAVE_SAMPLES / 2 {
                    let rad = 0.53 + 0.43 * r(i) + param2;
                    let ang = l(i + 32) * 1.57 + time * 2.3;
                    pts.push([rad * ang.cos() * ay + pos_x, rad * ang.sin() * ax + pos_y]);
                }
            }
            2 | 3 => {
                if mode == 2 {
                    alpha = by_size(alpha, [0.07, 0.09, 0.11, 0.13]);
                } else {
                    alpha = match tex {
                        256 => 0.075,
                        512 => 0.15,
                        1024 => 0.22,
                        2048 => 0.33,
                        _ => alpha,
                    };
                    alpha *= 1.3 * s.imm[2] * s.imm[2];
                }
                alpha = by_volume(alpha);
                for i in 0..WAVE_SAMPLES {
                    pts.push([r(i) * ay + pos_x, l(i + 32) * ax + pos_y]);
                }
            }
            4 => {
                let n = WAVE_SAMPLES.min(tex as usize / 3);
                let off = (WAVE_SAMPLES - n) / 2;
                alpha = by_volume(alpha);
                let w1 = 0.45 + 0.5 * (param2 * 0.5 + 0.5);
                let w2 = 1.0 - w1;
                let inv = 1.0 / n as f32;
                for i in 0..n {
                    let mut p = [
                        -1.0 + 2.0 * (i as f32 * inv) + pos_x + r(i + 25 + off) * 0.44,
                        l(i + off) * 0.47 + pos_y,
                    ];
                    if i > 1 {
                        for k in 0..2 {
                            p[k] = p[k] * w2 + w1 * (pts[i - 1][k] * 2.0 - pts[i - 2][k]);
                        }
                    }
                    pts.push(p);
                }
            }
            5 => {
                alpha = by_volume(by_size(alpha, [0.07, 0.09, 0.11, 0.13]));
                let (sr, cr_) = (time * 0.3).sin_cos();
                for i in 0..WAVE_SAMPLES {
                    let x0 = r(i) * l(i + 32) + l(i) * r(i + 32);
                    let y0 = r(i) * r(i) - l(i + 32) * l(i + 32);
                    pts.push([
                        (x0 * cr_ - y0 * sr) * ay + pos_x,
                        (x0 * sr + y0 * cr_) * ax + pos_y,
                    ]);
                }
            }
            6 | 7 => {
                let n = (WAVE_SAMPLES / 2).min(tex as usize / 3);
                let off = (WAVE_SAMPLES - n) / 2;
                alpha = by_volume(alpha);
                let ang = 1.57 * param2;
                let (dx, dy) = (ang.cos(), ang.sin());
                let a2 = ang + 1.57;
                let mut ex = [pos_x * a2.cos() - dx * 3.0, pos_x * a2.cos() + dx * 3.0];
                let mut ey = [pos_x * a2.sin() - dy * 3.0, pos_x * a2.sin() + dy * 3.0];
                for i in 0..2 {
                    for j in 0..4 {
                        let o = 1 - i;
                        let t = match j {
                            0 if ex[i] > 1.1 => Some((1.1 - ex[o]) / (ex[i] - ex[o])),
                            1 if ex[i] < -1.1 => Some((-1.1 - ex[o]) / (ex[i] - ex[o])),
                            2 if ey[i] > 1.1 => Some((1.1 - ey[o]) / (ey[i] - ey[o])),
                            3 if ey[i] < -1.1 => Some((-1.1 - ey[o]) / (ey[i] - ey[o])),
                            _ => None,
                        };
                        if let Some(t) = t {
                            let (ddx, ddy) = (ex[i] - ex[o], ey[i] - ey[o]);
                            ex[i] = ex[o] + ddx * t;
                            ey[i] = ey[o] + ddy * t;
                        }
                    }
                }
                let dx = (ex[1] - ex[0]) / n as f32;
                let dy = (ey[1] - ey[0]) / n as f32;
                let a3 = dy.atan2(dx) + 1.57;
                let (px, py) = (a3.cos(), a3.sin());
                if mode == 6 {
                    for i in 0..n {
                        let d = 0.25 * l(i + off);
                        pts.push([
                            ex[0] + dx * i as f32 + px * d,
                            ey[0] + dy * i as f32 + py * d,
                        ]);
                    }
                } else {
                    let sep = (pos_y * 0.5 + 0.5).powi(2);
                    for i in 0..n {
                        let d = 0.25 * l(i + off) + sep;
                        pts.push([
                            ex[0] + dx * i as f32 + px * d,
                            ey[0] + dy * i as f32 + py * d,
                        ]);
                    }
                    for i in 0..n {
                        let d = 0.25 * r(i + off) - sep;
                        pts.push([
                            ex[0] + dx * i as f32 + px * d,
                            ey[0] + dy * i as f32 + py * d,
                        ]);
                    }
                    brk = Some(n);
                }
            }
            // a negative mode: MilkDrop draws its zeroed points, all in the middle
            _ => pts = vec![[0.0, 0.0]; WAVE_SAMPLES],
        }
        let alpha = alpha.clamp(0.0, 1.0);
        if alpha < 0.004 || pts.is_empty() {
            return;
        }
        let color = [byte01(cr), byte01(cg), byte01(cb), byte01(alpha)];
        let parts: Vec<Vec<[f32; 2]>> = match brk {
            Some(b) => vec![smooth(&pts[..b]), smooth(&pts[b..])],
            None => vec![smooth(&pts)],
        };
        let dots = self.drawn(Pf::wave_usedots) != 0.0;
        let fat = (self.drawn(Pf::wave_thick) != 0.0 || dots) && tex >= 512;
        let flags = if self.drawn(Pf::wave_additive) != 0.0 {
            ADDITIVE
        } else {
            0
        };
        for part in parts {
            // y as computed is up on the screen (MilkDrop: "top == 1")
            let verts: Vec<[f32; 8]> = part
                .iter()
                .map(|p| [p[0], p[1], color[0], color[1], color[2], color[3], 0.0, 0.0])
                .collect();
            let mode = if dots { Mode::Points } else { Mode::LineStrip };
            self.push_lines(mode, flags, 1.0, &verts, fat);
        }
    }

    /// The main wave as projectM 4 draws it (its own waveform classes, checked against it):
    /// 16 modes; at most a third of the width in points only by cutting the count to a third
    /// (160 or 80 at 512); circles and spirals closed as line loops; the alpha of mode 3 by
    /// the relative treble, the alpha by volume in place of the mode's; colours as floats;
    /// thick lines and dots four times two pixels apart, the copies going up the screen.
    // projectM's own rounded constants, as MilkDrop's
    #[allow(clippy::approx_constant)]
    fn main_wave_projectm(&mut self, time: f32) {
        let mode = self.drawn(Pf::wave_mode) as i64 % PM_WAVE_MODES;
        // a negative mode: projectM has no waveform for it, nothing is drawn
        if mode < 0 {
            return;
        }
        let tex = self.opts.width.max(self.opts.height);
        // the samples: the waveform's 480 (the spectrum's 512 in mode 8), then all 512
        // scaled and smoothed in place, the rest from the last frame among them
        let scale = self.fixed.wave_scale / 128.0;
        let mix2 = self.fixed.wave_smoothing;
        let mix1 = scale * (1.0 - mix2);
        for ch in 0..2 {
            let buf = &mut self.pm_wave[ch];
            if mode == 8 {
                buf.copy_from_slice(&self.sound.spectrum[ch][..PM_WAVE]);
            } else {
                buf[..WAVE_SAMPLES].copy_from_slice(&self.sound.wave[ch][..WAVE_SAMPLES]);
            }
            buf[0] *= scale;
            for i in 1..PM_WAVE {
                buf[i] = buf[i] * mix1 + buf[i - 1] * mix2;
            }
        }
        let (fl, fr) = (&self.pm_wave[0], &self.pm_wave[1]);
        let l = |i: usize| fl.get(i).copied().unwrap_or(0.0);
        let r = |i: usize| fr.get(i).copied().unwrap_or(0.0);
        let (ax, ay) = (self.aspect_x, self.aspect_y);
        let mut param = self.pf(Pf::wave_mystery) as f32;
        if matches!(mode, 0 | 1 | 4) && !(-1.0..=1.0).contains(&param) {
            param = param * 0.5 + 0.5;
            param -= param.floor();
            param = param.abs() * 2.0 - 1.0;
        }
        let wx = self.pf(Pf::wave_x) as f32 * 2.0 - 1.0;
        let wy = self.pf(Pf::wave_y) as f32 * 2.0 - 1.0;
        let s = &self.sound;
        let volume = (s.imm_rel[0] + s.imm_rel[1] + s.imm_rel[2]) * 0.333;
        let wave_a = self.pf(Pf::wave_a) as f32;
        let f = &self.fixed;
        // a line's count: half the waveform (or all of it), a third of that past a third
        // of the width
        let cut = |n: usize| {
            if n > self.opts.width as usize / 3 {
                n / 3
            } else {
                n
            }
        };
        // the line modes' ends, clipped to ±1.1, and the step and the normal along it
        let line = |angle: f32, n: usize| {
            let (dx, dy) = (angle.cos(), angle.sin());
            let a2 = angle + 1.57;
            let mut ex = [wx * a2.cos() - dx * 3.0, wx * a2.cos() + dx * 3.0];
            let mut ey = [wx * a2.sin() - dy * 3.0, wx * a2.sin() + dy * 3.0];
            for i in 0..2 {
                for j in 0..4 {
                    let o = 1 - i;
                    let t = match j {
                        0 if ex[i] > 1.1 => Some((1.1 - ex[o]) / (ex[i] - ex[o])),
                        1 if ex[i] < -1.1 => Some((-1.1 - ex[o]) / (ex[i] - ex[o])),
                        2 if ey[i] > 1.1 => Some((1.1 - ey[o]) / (ey[i] - ey[o])),
                        3 if ey[i] < -1.1 => Some((-1.1 - ey[o]) / (ey[i] - ey[o])),
                        _ => None,
                    };
                    if let Some(t) = t {
                        let (ddx, ddy) = (ex[i] - ex[o], ey[i] - ey[o]);
                        ex[i] = ex[o] + ddx * t;
                        ey[i] = ey[o] + ddy * t;
                    }
                }
            }
            let (sx, sy) = ((ex[1] - ex[0]) / n as f32, (ey[1] - ey[0]) / n as f32);
            let a3 = sy.atan2(sx) + 1.57;
            (ex[0], ey[0], sx, sy, a3.cos(), a3.sin())
        };
        let half = WAVE_SAMPLES / 2;
        let mut w1: Vec<[f32; 2]> = Vec::new();
        let mut w2: Vec<[f32; 2]> = Vec::new();
        let mut alpha = wave_a;
        let looped = matches!(mode, 0 | 1 | 13 | 14);
        match mode {
            0 => {
                let n = half;
                let off = (WAVE_SAMPLES - n) / 2;
                let inv = 1.0 / n as f32;
                for i in 0..n {
                    let mut rad = 0.5 + 0.4 * r(i + off) + param;
                    let ang = i as f32 * inv * 6.28 + time * 0.2;
                    if i < n / 10 {
                        let mix = i as f32 / (n as f32 * 0.1);
                        let mix = 0.5 - 0.5 * (mix * 3.1416).cos();
                        let rad2 = 0.5 + 0.4 * r(i + n + off) + param;
                        rad = rad2 * (1.0 - mix) + rad * mix;
                    }
                    w1.push([rad * ang.cos() * ay + wx, rad * ang.sin() * ax + wy]);
                }
            }
            1 => {
                for i in 0..half {
                    let rad = 0.53 + 0.43 * r(i) + param;
                    let ang = l(i + 32) * 1.57 + time * 2.3;
                    w1.push([rad * ang.cos() * ay + wx, rad * ang.sin() * ax + wy]);
                }
            }
            2 | 3 => {
                for i in 0..WAVE_SAMPLES {
                    w1.push([r(i) * ay + wx, l(i + 32) * ax + wy]);
                }
            }
            4 => {
                let n = cut(WAVE_SAMPLES);
                let off = (WAVE_SAMPLES - n) / 2;
                let k1 = 0.45 + 0.5 * (param * 0.5 + 0.5);
                let k2 = 1.0 - k1;
                let inv = 1.0 / n as f32;
                for i in 0..n {
                    let mut p = [
                        -1.0 + 2.0 * (i as f32 * inv) + wx + r(i + 25 + off) * 0.44,
                        l(i + off) * 0.47 + wy,
                    ];
                    if i > 1 {
                        for k in 0..2 {
                            p[k] = p[k] * k2 + k1 * (w1[i - 1][k] * 2.0 - w1[i - 2][k]);
                        }
                    }
                    w1.push(p);
                }
            }
            5 => {
                let (sr, cr) = (time * 0.3).sin_cos();
                for i in 0..WAVE_SAMPLES {
                    let x0 = r(i) * l(i + 32) + l(i) * r(i + 32);
                    let y0 = r(i) * r(i) - l(i + 32) * l(i + 32);
                    w1.push([(x0 * cr - y0 * sr) * ay + wx, (x0 * sr + y0 * cr) * ax + wy]);
                }
            }
            6 | 7 | 9 | 11 => {
                let n = cut(half);
                let off = (WAVE_SAMPLES - n) / 2;
                let angle = if mode == 11 { 1.57 } else { 1.57 * param };
                let (ex, ey, sx, sy, px, py) = line(angle, n);
                let at = |i: usize, d: f32, shift: f32| {
                    [
                        ex + shift + sx * i as f32 + px * d,
                        ey + sy * i as f32 + py * d,
                    ]
                };
                match mode {
                    6 => w1 = (0..n).map(|i| at(i, 0.25 * l(i + off), 0.0)).collect(),
                    7 => {
                        let sep = (wy * 0.5 + 0.5).powi(2);
                        w1 = (0..n)
                            .map(|i| at(i, 0.25 * l(i + off) + sep, 0.0))
                            .collect();
                        w2 = (0..n)
                            .map(|i| at(i, 0.25 * r(i + off) - sep, 0.0))
                            .collect();
                    }
                    9 => {
                        w1 = (0..n).map(|i| at(i, 0.35 * l(i + off), 0.0)).collect();
                        // a second wave of n points, never set: all at the middle
                        w2 = vec![[0.0, 0.0]; n];
                    }
                    _ => {
                        w1 = (0..n).map(|i| at(i, 0.35 * l(i + off), -0.45)).collect();
                        w2 = (0..n).map(|i| at(i, 0.35 * r(i + off), 0.45)).collect();
                    }
                }
            }
            8 => {
                let n = 256;
                let (ex, ey, sx, sy, px, py) = line(1.57 * param, n);
                for i in 0..n {
                    let d = 0.1 * (l(i * 2) + l(i * 2 + 1)).ln();
                    w1.push([ex + sx * i as f32 + px * d, ey + sy * i as f32 + py * d]);
                }
            }
            10 => {
                let n = cut(half);
                let off = (WAVE_SAMPLES - n) / 2;
                for (k, a) in [-0.75f32, 0.75].into_iter().enumerate() {
                    let (ex, ey, sx, sy, px, py) = line(a + param * 3.15, n);
                    let ch = if k == 0 {
                        &l as &dyn Fn(usize) -> f32
                    } else {
                        &r
                    };
                    let pts: Vec<[f32; 2]> = (0..n)
                        .map(|i| {
                            let d = 0.35 * ch(i + off);
                            [ex + sx * i as f32 + px * d, ey + sy * i as f32 + py * d]
                        })
                        .collect();
                    if k == 0 {
                        w1 = pts;
                    } else {
                        w2 = pts;
                    }
                }
            }
            12 => {
                let mut a = wave_a * 1.25;
                if f.mod_wave_alpha {
                    a *= volume;
                }
                let a = a.clamp(0.0, 1.0);
                for i in 0..half {
                    let rad = 0.63 + 0.23 * r(i) + param;
                    let ang = l(i + 32) * 0.9 + time * 3.3;
                    w1.push([rad * (ang + a).cos() * ay + wx, rad * ang.sin() * ax + wy]);
                }
            }
            13 | 14 => {
                let n = half;
                let off = (WAVE_SAMPLES - n) / 2;
                let inv = 1.0 / (n as f32 - 1.0);
                let tenth = n as f32 * 0.1;
                let flower = mode == 14;
                let (k0, k1) = if flower { (0.7, 0.7) } else { (0.7, 0.4) };
                for i in 0..n {
                    let mut rad = k0 + k1 * r(i + off) + param;
                    let ang = i as f32 * inv * 6.28 + time * 0.2;
                    if (i as f32) < n as f32 / rad {
                        let mix = i as f32 / tenth;
                        let c = if flower { 0.7 } else { 0.5 };
                        let mix = c - c * (mix * 3.1416).cos();
                        let (b0, b1) = if flower { (0.7, 0.7) } else { (0.5, 0.4) };
                        let rad2 = b0 + b1 * r(i + n - off) + param;
                        rad = rad2 * (1.0 - mix) + rad * mix * if flower { 0.25 } else { 1.0 };
                    }
                    w1.push(if flower {
                        [
                            rad * (ang * 3.1416).cos() * ay / 1.5 + wx * 3.1416f32.cos(),
                            rad * (ang - time / 3.0).sin() * ax / 1.5 + wy * 3.1416f32.cos(),
                        ]
                    } else {
                        [rad * ang.cos() * ay + wx, rad * ang.sin() * ax + wy]
                    });
                }
            }
            _ => {
                for i in 0..half {
                    let ang = l(i + 32) * 1.57 + time * 2.0;
                    w1.push([
                        time.cos() / 2.0 + (ang * 2.0 + (time / ang).tan()).cos(),
                        time.sin() * 2.0 * (ang * 3.14).sin() * ax / 2.8 + wy,
                    ]);
                }
            }
        }
        // the alpha (MaximizeColors): the modes' factors by the frame's size, then by
        // volume in place of them, clamped
        let by_size = |k: [f32; 5]| match tex {
            ..=256 => k[0],
            257..=512 => k[1],
            513..=1024 => k[2],
            1025..=2048 => k[3],
            _ => k[4],
        };
        if matches!(mode, 2 | 5) {
            alpha *= by_size([0.07, 0.09, 0.11, 0.13, 0.15]);
        } else if mode == 3 {
            alpha *= by_size([0.075, 0.15, 0.22, 0.33, 0.44]) * 1.3 * s.imm_rel[2].powi(2);
        }
        if f.mod_wave_alpha {
            alpha = if volume <= f.mod_wave_alpha_start {
                0.0
            } else if volume >= f.mod_wave_alpha_end {
                wave_a
            } else {
                wave_a * (volume - f.mod_wave_alpha_start)
                    / (f.mod_wave_alpha_end - f.mod_wave_alpha_start)
            };
        }
        let alpha = alpha.clamp(0.0, 1.0);
        let (mut cr, mut cg, mut cb) = (
            self.pf(Pf::wave_r) as f32,
            self.pf(Pf::wave_g) as f32,
            self.pf(Pf::wave_b) as f32,
        );
        if self.pf(Pf::wave_brighten) > 0.0 {
            let max = cr.max(cg).max(cb);
            if max > 0.01 {
                cr /= max;
                cg /= max;
                cb /= max;
            }
        }
        let dots = self.drawn(Pf::wave_usedots) != 0.0;
        let fat = self.drawn(Pf::wave_thick) != 0.0 || dots;
        let flags = if self.drawn(Pf::wave_additive) != 0.0 {
            ADDITIVE
        } else {
            0
        };
        let draw = if dots {
            Mode::Points
        } else if looped {
            Mode::LineLoop
        } else {
            Mode::LineStrip
        };
        let (xi, yi) = (2.0 / self.opts.width as f32, 2.0 / self.opts.height as f32);
        let offsets: &[(f32, f32)] = if fat {
            &[(0.0, 0.0), (xi, 0.0), (xi, yi), (0.0, yi)]
        } else {
            &[(0.0, 0.0)]
        };
        for w in [w1, w2] {
            if w.is_empty() {
                continue;
            }
            let sm = smooth(&w);
            for &(ox, oy) in offsets {
                let verts: Vec<[f32; 8]> = sm
                    .iter()
                    .map(|p| [p[0] + ox, p[1] + oy, cr, cg, cb, alpha, 0.0, 0.0])
                    .collect();
                self.push(draw, flags, 1.0, &verts);
            }
        }
    }

    fn borders(&mut self) {
        if self.pf(Pf::darken_center) != 0.0 {
            let h = 0.05;
            // (upright windows: as the shapes)
            let (ax, ay) = (self.aspect_x, self.aspect_y);
            // MilkDrop's vertex colour is a byte, projectM's a float
            let a = 3.0 / 32.0;
            let c = [
                0.0,
                0.0,
                0.0,
                if self.projectm() { a } else { byte01(a) },
                0.0,
                0.0,
            ];
            let e = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
            let vert = |x: f32, y: f32, c: [f32; 6]| [x, y, c[0], c[1], c[2], c[3], 0.0, 0.0];
            let fan = [
                vert(0.0, 0.0, c),
                vert(-h * ay, 0.0, e),
                vert(0.0, -h * ax, e),
                vert(h * ay, 0.0, e),
                vert(0.0, h * ax, e),
                vert(-h * ay, 0.0, e),
            ];
            self.push(Mode::TriangleFan, 0, 1.0, &fan);
        }
        let ob = self.pf(Pf::ob_size) as f32;
        let ib = self.pf(Pf::ib_size) as f32;
        for it in 0..2 {
            let k = if it == 0 {
                [Pf::ob_r, Pf::ob_g, Pf::ob_b, Pf::ob_a]
            } else {
                [Pf::ib_r, Pf::ib_g, Pf::ib_b, Pf::ib_a]
            };
            if self.pf(k[3]) as f32 <= 0.001 {
                continue;
            }
            let c = k.map(|k| self.color(self.pf(k)));
            let (inner, outer) = if it == 0 {
                (1.0 - ob, 1.0)
            } else {
                (1.0 - ob - ib, 1.0 - ob)
            };
            let mut quad = [
                [inner, inner],
                [outer, outer],
                [outer, -outer],
                [inner, -inner],
            ];
            let mut tris = Vec::new();
            for _ in 0..4 {
                for idx in [0, 1, 2, 0, 2, 3] {
                    let [x, y] = quad[idx];
                    tris.push([x, y, c[0], c[1], c[2], c[3], 0.0, 0.0]);
                }
                for p in &mut quad {
                    // 90° counterclockwise
                    *p = [-p[1], p[0]];
                }
            }
            self.push(Mode::Triangles, 0, 1.0, &tris);
        }
    }

    fn composite(&mut self, time: f32) {
        let mut shade = [[1.0f32; 3]; 4];
        let amount = self.fixed.hue_shader;
        // projectM tints every preset, not mixing the hue in by fShader
        let projectm = self.projectm();
        if amount > 0.001 || projectm {
            let rs = self.rand_start;
            for (i, s) in shade.iter_mut().enumerate() {
                let i_ = i as f32;
                *s = [
                    0.6 + 0.3 * (time * 30.0 * 0.0143 + 3.0 + i_ * 21.0 + rs[3]).sin(),
                    0.6 + 0.3 * (time * 30.0 * 0.0107 + 1.0 + i_ * 13.0 + rs[1]).sin(),
                    0.6 + 0.3 * (time * 30.0 * 0.0129 + 6.0 + i_ * 9.0 + rs[2]).sin(),
                ];
                let max = s[0].max(s[1]).max(s[2]);
                for c in s.iter_mut() {
                    *c = 0.5 + 0.5 * (*c / max);
                    if !projectm {
                        *c = *c * amount + (1.0 - amount);
                    }
                }
            }
        }
        let decay = self.pf(Pf::decay) as f32;
        let d = |k: Pf| self.drawn(k);
        self.out.comp = Comp {
            // a vertex colour in MilkDrop, so a byte that wraps (D3DCOLOR_RGBA_01); projectM
            // passes the float on
            decay: if projectm {
                decay.min(1.0)
            } else {
                byte(decay as f64)
            },
            wrap: self.pf(Pf::wrap) > 0.5,
            gamma: d(Pf::gamma).clamp(0.0, 8.0) as f32,
            echo_zoom: d(Pf::echo_zoom).clamp(0.001, 1000.0) as f32,
            echo_alpha: d(Pf::echo_alpha) as f32,
            echo_orient: (d(Pf::echo_orient) as i64).rem_euclid(4) as u32,
            brighten: d(Pf::brighten) != 0.0,
            darken: d(Pf::darken) != 0.0,
            solarize: d(Pf::solarize) != 0.0,
            invert: d(Pf::invert) != 0.0,
            shade,
        };
    }

    /// The preset's pixel shaders (MilkDrop 2): a pass without one is drawn as MilkDrop 1
    /// draws it.
    pub fn shaders(&self) -> &Shaders {
        &self.shaders
    }

    /// The last frame [`Engine::render`] made.
    pub fn frame(&self) -> &Frame {
        &self.out
    }

    /// The options it was made with.
    pub fn options(&self) -> Options {
        self.opts
    }

    /// The sound of the last frame.
    pub fn sound(&self) -> &Sound {
        &self.sound
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine(text: &str) -> Engine {
        Engine::new(&Preset::parse(text.as_bytes()), Options::default(), 1)
    }

    fn silence() -> Vec<f32> {
        vec![0.0; SAMPLES]
    }

    #[test]
    fn a_still_preset_maps_the_frame_onto_itself() {
        let mut e = engine("[preset00]\nzoom=1\nwarp=0\nrot=0\n");
        let s = silence();
        let f = e.render(0.0, 60.0, &s, &s);
        let mesh = &f.mesh;
        assert_eq!(mesh.len(), 49 * 49 * 4);
        for v in mesh.chunks(4) {
            // s = (x + 1) / 2, t = (y + 1) / 2: the same place
            assert!((v[2] - (v[0] + 1.0) / 2.0).abs() < 1e-6, "{v:?}");
            assert!((v[3] - (v[1] + 1.0) / 2.0).abs() < 1e-6, "{v:?}");
        }
    }

    #[test]
    fn zoom_takes_from_nearer_the_center() {
        let mut e = engine("[preset00]\nzoom=2\nwarp=0\n");
        let s = silence();
        let f = e.render(0.0, 60.0, &s, &s);
        // the corner vertex (−1, −1 on the screen) takes from (0.25, 0.25)
        let v = &f.mesh[0..4];
        assert_eq!((v[0], v[1]), (-1.0, -1.0));
        assert!(
            (v[2] - 0.25).abs() < 1e-6 && (v[3] - 0.25).abs() < 1e-6,
            "{v:?}"
        );
    }

    #[test]
    fn equations_and_q_reach_every_context() {
        let text = "[preset00]\n\
            per_frame_init_1=q2 = 5;\n\
            per_frame_1=q1 = time * 2; zoom = 1 + q1; decay = 0.5;\n\
            per_frame_2=counter = counter + 1;\n\
            per_pixel_1=dx = q1 * 0.01;\n\
            shapecode_0_enabled=1\n\
            shape_0_per_frame1=x = q1; rad = q2 / 10;\n";
        let mut e = engine(text);
        let s = silence();
        e.render(0.5, 60.0, &s, &s);
        e.render(0.5, 60.0, &s, &s);
        assert_eq!(e.value("q1"), Some(1.0));
        assert_eq!(e.value("q2"), Some(5.0));
        assert_eq!(e.value("zoom"), Some(2.0));
        // user variables keep their values between frames
        assert_eq!(e.value("counter"), Some(2.0));
        let f = &e.out;
        assert!((f.comp.decay - 127.0 / 255.0).abs() < 1e-6);
        // the shape at x = 1: its center at the right edge, radius 0.5
        let d = f
            .draws
            .iter()
            .find(|d| d.mode == Mode::TriangleFan)
            .unwrap();
        let c = &f.verts[d.first as usize * 8..][..8];
        // half a pixel right, as on Direct3D 9 (Engine::push)
        assert_eq!(c[0], 1.0 + D3D9_SHIFT / e.opts.width as f32);
        let edge = &f.verts[(d.first as usize + 1) * 8..][..8];
        let r = ((edge[0] - c[0]).powi(2) + (edge[1] - c[1]).powi(2)).sqrt();
        assert!((r - 0.5).abs() < 1e-5, "{r}");
    }

    /// As many pixels across as down, whichever side of the window is the longer.
    #[test]
    fn a_shape_is_round_in_any_window() {
        for (width, height) in [(1080, 2408), (2408, 1080), (720, 720)] {
            let text =
                "[preset00]\nshapecode_0_enabled=1\nshapecode_0_sides=100\nshapecode_0_rad=0.3\n";
            let opts = Options {
                width,
                height,
                ..Options::default()
            };
            let mut e = Engine::new(&Preset::parse(text.as_bytes()), opts, 1);
            let s = silence();
            let f = e.render(0.0, 60.0, &s, &s);
            let d = f
                .draws
                .iter()
                .find(|d| d.mode == Mode::TriangleFan)
                .unwrap();
            let rim = &f.verts[(d.first as usize + 1) * 8..][..100 * 8];
            // the side of the picture drawn, and of the picture on it
            let across = |i: usize, side: u32| {
                let at = rim.chunks(8).map(|v| v[i]);
                let (lo, hi) = at.fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(x), h.max(x)));
                (hi - lo) * side as f32
            };
            let drawn = across(0, width) / across(1, height);
            let taken = across(6, width) / across(7, height);
            assert!((drawn - 1.0).abs() < 0.01, "{width}x{height}: {drawn}");
            assert!((taken - 1.0).abs() < 0.01, "{width}x{height}: {taken}");
        }
    }

    #[test]
    fn the_main_wave_draws_and_honors_its_alpha() {
        let mut e =
            engine("[preset00]\nnWaveMode=6\nfWaveAlpha=1\nwave_r=1\nwave_x=0.5\nwave_y=0.5\n");
        let tone: Vec<f32> = (0..SAMPLES).map(|i| (i as f32 * 0.1).sin() * 0.5).collect();
        let f = e.render(0.0, 60.0, &tone, &tone);
        let lines: Vec<_> = f
            .draws
            .iter()
            .filter(|d| d.mode == Mode::LineStrip)
            .collect();
        assert_eq!(lines.len(), 1);
        // min(240, 512 / 3) = 170 points, smoothed into 339
        assert_eq!(lines[0].count, 339);
        let mut quiet = engine("[preset00]\nnWaveMode=6\nfWaveAlpha=0\n");
        let f = quiet.render(0.0, 60.0, &tone, &tone);
        assert!(f.draws.iter().all(|d| d.mode != Mode::LineStrip));
    }

    #[test]
    fn broken_presets_still_play() {
        let mut e = engine("[preset00]\nper_frame_1=zoom = ;\nper_pixel_1=rot = (((\n");
        let s = silence();
        let f = e.render(0.0, 60.0, &s, &s);
        assert_eq!(f.mesh.len(), 49 * 49 * 4);
        let mut empty = Engine::new(&Preset::parse(b"not a preset"), Options::default(), 1);
        empty.render(0.0, 60.0, &s, &s);
    }

    #[test]
    fn heavy_loops_share_one_budget_a_frame() {
        // a loop of a billion steps in every vertex: the frame still ends at once
        let mut e = engine("[preset00]\nper_pixel_1=loop(1e9, n += 1);\nper_frame_1=while(1);\n");
        let s = silence();
        let start = std::time::Instant::now();
        e.render(0.0, 60.0, &s, &s);
        assert!(start.elapsed().as_secs_f64() < 2.0, "{:?}", start.elapsed());
    }

    #[test]
    fn colors_wrap_like_bytes() {
        assert_eq!(byte(1.2), 50.0 / 255.0);
        assert_eq!(byte(1.0), 1.0);
        assert_eq!(byte(-0.1), 231.0 / 255.0);
    }
}
