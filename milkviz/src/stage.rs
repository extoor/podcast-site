//! A preset playing, whoever draws it (the page through `wasm`, the site's app by its own
//! OpenGL): loaded at once or in a soft change from the one before, run frame by frame into
//! plain numbers — the warp mesh, the draws, the composite's and the shaders' values.

use crate::blend::{self, Pattern};
use crate::engine::{Comp, Engine, Frame, Options, Profile};
use crate::hlsl::Glsl;
use crate::md2::{self, Uniforms};
use crate::preset::Preset;
use crate::sound::SAMPLES;

/// Floats of [`Stage::comp`].
pub const COMP: usize = 22;
/// Floats of [`Stage::uniforms`].
pub const UNIFORMS: usize = 56 + 32 + 4 + 4 + 24 * 12 + 7 + 12;

/// Where the values of [`Stage::uniforms`] start (see `uniforms` below).
pub mod at {
    /// `_c0`…`_c13`, q1…q32, `rand_frame`, `rand_preset`, `rot_s1`…, the blur's scales and
    /// the edge darkening, the corners' hue, the composite's own `rot_rand1`….
    pub const C: usize = 0;
    pub const Q: usize = 56;
    pub const RAND_FRAME: usize = 88;
    pub const RAND_PRESET: usize = 92;
    pub const ROT: usize = 96;
    pub const BLUR: usize = 384;
    pub const SHADE: usize = 391;
    pub const ROT_COMP: usize = 403;
}

/// A soft change under way: the preset before, playing on until it is over.
struct Blend {
    old: Engine,
    pattern: Pattern,
    seconds: f64,
    /// When it began (the first frame's time).
    start: Option<f64>,
}

/// How a preset is to be played.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Play {
    /// The picture's pixels and the warp mesh's cells (kept within what the engine takes).
    pub width: u32,
    pub height: u32,
    pub mesh_x: usize,
    pub mesh_y: usize,
    pub seed: u32,
    pub profile: Profile,
    /// Seconds of a soft change from the preset before (0: a hard cut).
    pub blend: f64,
}

/// The preset playing, and in a soft change the one before it.
pub struct Stage {
    engine: Option<Engine>,
    blend: Option<Blend>,
    /// The frame's warp mesh and draw vertices (both presets' in a change).
    mesh: Vec<f32>,
    verts: Vec<f32>,
    old_uniforms: Vec<f32>,
    blending: bool,
    /// The shaders of a preset not started yet ([`Stage::translate`]).
    ahead: Option<md2::Shaders>,
    audio: Vec<f32>,
    draws: Vec<u32>,
    comp: [f32; COMP],
    levels: [f32; 6],
    uniforms: Vec<f32>,
}

impl Default for Stage {
    fn default() -> Self {
        Self::new()
    }
}

impl Stage {
    pub const fn new() -> Self {
        Self {
            engine: None,
            blend: None,
            mesh: Vec::new(),
            verts: Vec::new(),
            old_uniforms: Vec::new(),
            blending: false,
            ahead: None,
            audio: Vec::new(),
            draws: Vec::new(),
            comp: [0.0; COMP],
            levels: [0.0; 6],
            uniforms: Vec::new(),
        }
    }

    /// Starts a preset (a `.milk` file's text). In a soft change the one before plays on,
    /// mixed into it ([`crate::blend`]; one already changing is dropped). Never fails: a
    /// broken preset plays what it can.
    pub fn load(&mut self, text: &[u8], play: Play) {
        let st = self;
        let Play {
            profile,
            seed,
            blend,
            ..
        } = play;
        let preset = Preset::parse_as(text, profile == Profile::ProjectM);
        let opts = Options {
            width: play.width.clamp(16, 4096),
            height: play.height.clamp(16, 4096),
            mesh_x: play.mesh_x.clamp(8, 192),
            mesh_y: play.mesh_y.clamp(8, 144),
            profile,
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
        st.ahead = None;
    }

    /// Translates the shaders of a preset without starting it ([`Stage::ahead`]): whoever
    /// draws compiles them while the old preset plays.
    pub fn translate(&mut self, text: &[u8], profile: Profile) {
        let pm = profile == Profile::ProjectM;
        self.ahead = Some(md2::Shaders::of_as(&Preset::parse_as(text, pm), pm));
    }

    /// The shaders of the preset playing, and of the one translated ahead.
    pub fn shaders(&self) -> Option<&md2::Shaders> {
        self.engine.as_ref().map(Engine::shaders)
    }
    pub fn ahead(&self) -> Option<&md2::Shaders> {
        self.ahead.as_ref()
    }

    /// Where the sound goes: 576 samples of the left channel, then 576 of the right, −1..1.
    pub fn audio(&mut self) -> &mut [f32] {
        self.audio.resize(SAMPLES * 2, 0.0);
        &mut self.audio
    }

    /// Runs a frame; the number of draws (0 without a preset).
    pub fn render(&mut self, time: f64, fps: f64, progress: f64) -> u32 {
        let Self {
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
        } = self;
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
    }

    /// The last frame's sound levels: bass, mid, treb, bass_att, mid_att, treb_att (a hard
    /// cut on a loud beat goes by them).
    pub fn levels(&self) -> &[f32; 6] {
        &self.levels
    }
    /// The warp mesh, 5 numbers a vertex: x, y, s, t and the alpha of the new preset's
    /// passes (1 but in a change).
    pub fn mesh(&self) -> &[f32] {
        &self.mesh
    }
    /// The draws' vertices (8 numbers each: x, y, r, g, b, a, u, v) and the draws, 5 words
    /// each: mode, flags, first, count, point size as f32 bits.
    pub fn verts(&self) -> &[f32] {
        &self.verts
    }
    pub fn draws(&self) -> &[u32] {
        &self.draws
    }
    pub fn comp(&self) -> &[f32; COMP] {
        &self.comp
    }
    /// The shaders' values ([`UNIFORMS`] of them), and in a change the old preset's.
    pub fn uniforms(&mut self) -> &[f32] {
        self.uniforms.resize(UNIFORMS, 0.0);
        &self.uniforms
    }
    pub fn old_uniforms(&mut self) -> &[f32] {
        self.old_uniforms.resize(UNIFORMS, 0.0);
        &self.old_uniforms
    }
    /// A soft change goes on (after `render`).
    pub fn blending(&self) -> bool {
        self.blending
    }
    /// How many blur passes the preset's shaders need (0–6).
    pub fn blur_passes(&self) -> u32 {
        self.shaders().map_or(0, md2::Shaders::blur_passes)
    }
}

/// A pass's shader and why the preset's own was not taken, if it was not.
pub fn pass(s: &md2::Shaders, composite: bool) -> Option<(&Glsl, &Option<String>)> {
    if composite {
        s.comp.as_ref().map(|g| (g, &s.comp_error))
    } else {
        s.warp.as_ref().map(|g| (g, &s.warp_error))
    }
}

/// The shaders' values in the order of [`Stage::uniforms`]: `_c0`…`_c13` (4 each), q1…q32,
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

/// The composite's values in the order of [`Stage::comp`]: decay, wrap, gamma, echo zoom, echo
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
