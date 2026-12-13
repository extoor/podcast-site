//! What MilkDrop 2 adds to a frame for its pixel shaders: which shaders a preset runs
//! (its own, the ones MilkDrop writes for it, or the fallbacks when they do not compile),
//! the values the shaders read each frame (`_c0`…`_c13`, the q variables, random vectors
//! and rotation matrices, the blur ranges), the grid of the composite pass and the noise
//! textures. All of it follows MilkDrop 2's source (`plugin.cpp`, `milkdropfs.cpp`,
//! `state.cpp`; Nullsoft, BSD-3-Clause, the notice is in `engine.rs`).

use crate::hlsl::{self, Glsl, Stage, Texture};
use crate::preset::Preset;
use std::f32::consts::PI;

/// The shaders a preset runs, each `None` when that pass has none (a MilkDrop 1 pass).
#[derive(Debug, Clone, Default)]
pub struct Shaders {
    pub warp: Option<Glsl>,
    pub comp: Option<Glsl>,
    /// Why the preset's own shader was replaced by the fallback, if it was.
    pub warp_error: Option<String>,
    pub comp_error: Option<String>,
}

/// `data/warp_ps.fx` and `data/comp_ps.fx`: what runs when a preset's shader fails.
const FALLBACK_WARP: &str =
    "shader_body {\n    ret = tex2D( sampler_main, uv ).xyz;\n    ret -= 0.004;\n}\n";
const FALLBACK_COMP: &str = "shader_body {\n    ret = tex2D(sampler_main, uv).xyz;\n}\n";

impl Shaders {
    /// The shaders of a preset (`CState::Import`: a pass with a shader version above 0
    /// runs a shader, its text or, if it has none, the one MilkDrop writes from the
    /// preset's values).
    pub fn of(p: &Preset) -> Shaders {
        Shaders::of_as(p, false)
    }

    /// The same, `projectm`: translated as projectM's translator writes them.
    pub fn of_as(p: &Preset, projectm: bool) -> Shaders {
        let (warp_v, comp_v) = p.shader_versions();
        let v = |k: &str, d: f64| p.value(k, d);
        let flag = |k: &str| v(k, 0.0).trunc() != 0.0;
        let mut s = Shaders::default();
        if warp_v > 0 {
            let text = if p.warp.trim().is_empty() {
                hlsl::default_warp(v("fdecay", 0.98), flag("btexwrap"))
            } else {
                p.warp.clone()
            };
            s.warp = Some(match hlsl::translate_as(&text, Stage::Warp, projectm) {
                Ok(g) => g,
                Err(e) => {
                    s.warp_error = Some(e);
                    hlsl::translate(FALLBACK_WARP, Stage::Warp).expect("the fallback translates")
                }
            });
        }
        if comp_v > 0 {
            let text = if p.comp.trim().is_empty() {
                hlsl::default_comp(
                    v("fgammaadj", 2.0),
                    v("fvideoechoalpha", 0.0),
                    v("fvideoechozoom", 2.0),
                    v("nvideoechoorientation", 0.0) as i32,
                    v("fshader", 0.0),
                    flag("bbrighten"),
                    flag("bdarken"),
                    flag("bsolarize"),
                    flag("binvert"),
                )
            } else {
                p.comp.clone()
            };
            s.comp = Some(match hlsl::translate_as(&text, Stage::Comp, projectm) {
                Ok(g) => g,
                Err(e) => {
                    s.comp_error = Some(e);
                    hlsl::translate(FALLBACK_COMP, Stage::Comp).expect("the fallback translates")
                }
            });
        }
        s
    }

    /// How many blur passes the shaders need: two per level, up to the highest level
    /// they read (`BlurPasses`).
    pub fn blur_passes(&self) -> u32 {
        let level = [&self.warp, &self.comp]
            .into_iter()
            .flatten()
            .flat_map(|g| &g.samplers)
            .filter_map(|s| match s.texture {
                Texture::Blur(n) => Some(n as u32),
                _ => None,
            })
            .max()
            .unwrap_or(0);
        (level * 2).min(6)
    }
}

/// A small random generator (the noise and the random vectors are random in MilkDrop too).
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }
    pub fn bits(&mut self) -> u32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 32) as u32
    }
    /// 0..1, as MilkDrop's FRAND.
    pub fn frand(&mut self) -> f32 {
        (self.bits() >> 8) as f32 / (1u32 << 24) as f32
    }
}

/// The values the shaders read in a frame, in the order the page sets them.
#[derive(Debug, Clone, Default)]
pub struct Uniforms {
    /// `_c0`…`_c13`
    pub c: [[f32; 4]; 14],
    /// q1…q32 (`_qa`…`_qh`)
    pub q: [f32; 32],
    pub rand_frame: [f32; 4],
    pub rand_preset: [f32; 4],
    /// `rot_s1`…`rot_rand4`: each an HLSL float4x3, row by row (the GLSL mat4x3's
    /// columns).
    pub rot: [[f32; 12]; 24],
    /// The composite shader's own `rot_rand1`…`rot_rand4`: MilkDrop draws the last four
    /// anew each time it hands a shader its values (`ApplyShaderParams`), so the warp
    /// shader's and the composite's differ; `rot` holds the warp's.
    pub rot_comp: [[f32; 12]; 4],
    /// For the blur passes: scale and bias of levels 1–3, then how much the first one
    /// darkens the edges.
    pub blur: [f32; 7],
    /// The hue of the composite grid's corners (`ShowToUser_Shaders`): weights
    /// x·y, (1−x)·y, x·(1−y), (1−x)·(1−y) with x, y from 0 to 1, y up.
    pub shade: [[f32; 3]; 4],
}

/// What a preset keeps for its shaders' values: its random vector and its 20 rotations
/// (`CState::RandomizePresetVars`).
#[derive(Debug, Clone)]
pub struct State {
    rng: Rng,
    rand_preset: [f32; 4],
    /// translation, base angles, speed of angles, for each of the 20 rotations
    rot: [[[f32; 3]; 3]; 20],
}

/// The inputs of a frame's values that come from the engine.
pub struct FrameIn<'a> {
    pub time: f32,
    pub fps: f32,
    pub frame: f32,
    pub progress: f32,
    pub imm_rel: [f32; 3],
    pub avg_rel: [f32; 3],
    /// blur1_min, blur1_max, blur2_min, blur2_max, blur3_min, blur3_max, blur1_edge_darken
    pub blur: [f32; 7],
    pub q: &'a [f64],
    pub width: f32,
    pub height: f32,
    pub rand_start: [f32; 4],
}

fn mat_mul(a: &[[f32; 4]; 4], b: &[[f32; 4]; 4]) -> [[f32; 4]; 4] {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..4).map(|k| a[i][k] * b[k][j]).sum()))
}

/// D3DX's rotations and translation (row vectors: v·M).
fn rotation(axis: usize, a: f32) -> [[f32; 4]; 4] {
    let (s, c) = a.sin_cos();
    let mut m = [[0.0; 4]; 4];
    for (i, r) in m.iter_mut().enumerate() {
        r[i] = 1.0;
    }
    let (p, q) = match axis {
        0 => (1, 2),
        1 => (2, 0),
        _ => (0, 1),
    };
    m[p][p] = c;
    m[p][q] = s;
    m[q][p] = -s;
    m[q][q] = c;
    m
}

/// `Rx · T · Rz · Ry`, as `ApplyShaderParams` builds each matrix; its first 4×3.
fn rot_matrix(angles: [f32; 3], xlate: [f32; 3]) -> [f32; 12] {
    let mut t = [[0.0; 4]; 4];
    for (i, r) in t.iter_mut().enumerate() {
        r[i] = 1.0;
    }
    t[3][..3].copy_from_slice(&xlate);
    let m = mat_mul(&rotation(0, angles[0]), &t);
    let m = mat_mul(&m, &rotation(2, angles[2]));
    let m = mat_mul(&m, &rotation(1, angles[1]));
    std::array::from_fn(|k| m[k / 3][k % 3])
}

impl State {
    // 6.28: MilkDrop's own constant
    #[allow(clippy::approx_constant)]
    pub fn new(seed: u64) -> State {
        let mut rng = Rng::new(seed ^ 0x6d_6432);
        let rand_preset = std::array::from_fn(|_| rng.frand());
        let mut rot = [[[0.0; 3]; 3]; 20];
        for (k, r) in rot.iter_mut().enumerate() {
            let rot_mult = 0.9 * (k as f32 / 8.0).powf(3.2);
            r[0] = std::array::from_fn(|_| rng.frand() * 2.0 - 1.0);
            r[1] = std::array::from_fn(|_| rng.frand() * 6.28);
            r[2] = std::array::from_fn(|_| (rng.frand() * 2.0 - 1.0) * rot_mult);
        }
        State {
            rng,
            rand_preset,
            rot,
        }
    }

    /// The values of a frame (`ApplyShaderParams`, `GetSafeBlurMinMax`, `BlurPasses`).
    #[allow(clippy::approx_constant)]
    pub fn uniforms(&mut self, f: &FrameIn) -> Uniforms {
        let mut u = Uniforms::default();
        let (w, h) = (f.width.max(1.0), f.height.max(1.0));
        let (ax, ay) = if w > h { (1.0, h / w) } else { (w / h, 1.0) };
        let time = f.time;
        let wrapped = time - (time / 10000.0).trunc() * 10000.0;
        // MilkDrop writes 0.3333f*(a, b, c): the comma operator leaves 0.3333*c
        let vol = 0.3333 * f.imm_rel[2];
        let vol_att = 0.3333 * f.avg_rel[2];
        let (bmin, bmax) = safe_blur(&f.blur);
        let mip = w.ln() / 2f32.ln();
        let roam = |k: f32, a: f32, b: f32| (k, a, b);
        let fast = [
            roam(0.329, 1.2, 0.0),
            roam(1.293, 3.9, 0.0),
            roam(5.070, 2.5, 0.0),
            roam(20.051, 5.4, 0.0),
        ];
        let slow = [
            roam(0.0050, 2.7, 0.0),
            roam(0.0085, 5.3, 0.0),
            roam(0.0133, 4.5, 0.0),
            roam(0.0217, 3.8, 0.0),
        ];
        let wave = |set: &[(f32, f32, f32); 4], sin: bool| -> [f32; 4] {
            std::array::from_fn(|i| {
                let x = time * set[i].0 + set[i].1;
                0.5 + 0.5 * if sin { x.sin() } else { x.cos() }
            })
        };
        u.c = [
            [ax, ay, 1.0 / ax, 1.0 / ay],
            [0.0; 4],
            [wrapped, f.fps, f.frame, f.progress],
            [f.imm_rel[0], f.imm_rel[1], f.imm_rel[2], vol],
            [f.avg_rel[0], f.avg_rel[1], f.avg_rel[2], vol_att],
            [bmax[0] - bmin[0], bmin[0], bmax[1] - bmin[1], bmin[1]],
            [bmax[2] - bmin[2], bmin[2], bmin[0], bmax[0]],
            [w, h, 1.0 / w, 1.0 / h],
            wave(&fast, false),
            wave(&fast, true),
            wave(&slow, false),
            wave(&slow, true),
            // [sic]: both from the width
            [mip, mip, mip, 0.0],
            [bmin[1], bmax[1], bmin[2], bmax[2]],
        ];
        for (i, q) in u.q.iter_mut().enumerate() {
            *q = f.q.get(i).copied().unwrap_or(0.0) as f32;
        }
        u.rand_frame = std::array::from_fn(|_| self.rng.frand());
        u.rand_preset = self.rand_preset;
        for (i, r) in self.rot.iter().enumerate() {
            let a = std::array::from_fn(|k| r[1][k] + r[2][k] * time);
            u.rot[i] = rot_matrix(a, r[0]);
        }
        for r in u.rot.iter_mut().skip(20).chain(u.rot_comp.iter_mut()) {
            let a = std::array::from_fn(|_| self.rng.frand() * 6.28);
            let x = std::array::from_fn(|_| self.rng.frand());
            *r = rot_matrix(a, x);
        }
        // the blur passes go from one level's range to the next one's
        let s0 = 1.0 / (bmax[0] - bmin[0]);
        let b0 = -bmin[0] * s0;
        let (lo, hi) = (
            (bmin[1] - bmin[0]) / (bmax[0] - bmin[0]),
            (bmax[1] - bmin[0]) / (bmax[0] - bmin[0]),
        );
        let s1 = 1.0 / (hi - lo);
        let b1 = -lo * s1;
        let (lo, hi) = (
            (bmin[2] - bmin[1]) / (bmax[1] - bmin[1]),
            (bmax[2] - bmin[1]) / (bmax[1] - bmin[1]),
        );
        let s2 = 1.0 / (hi - lo);
        let b2 = -lo * s2;
        u.blur = [s0, b0, s1, b1, s2, b2, f.blur[6]];
        for (i, s) in u.shade.iter_mut().enumerate() {
            let i_ = i as f32;
            let rs = f.rand_start;
            *s = [
                0.6 + 0.3 * (time * 30.0 * 0.0143 + 3.0 + i_ * 21.0 + rs[3]).sin(),
                0.6 + 0.3 * (time * 30.0 * 0.0107 + 1.0 + i_ * 13.0 + rs[1]).sin(),
                0.6 + 0.3 * (time * 30.0 * 0.0129 + 6.0 + i_ * 9.0 + rs[2]).sin(),
            ];
            let max = s[0].max(s[1]).max(s[2]);
            for c in s.iter_mut() {
                *c = 0.5 + 0.5 * (*c / max);
            }
        }
        u
    }
}

/// The blur levels' ranges made usable (`GetSafeBlurMinMax`): each inside the one before,
/// at least 0.1 wide. When too narrow MilkDrop sets both ends to the lower one [sic].
fn safe_blur(b: &[f32; 7]) -> ([f32; 3], [f32; 3]) {
    let mut min = [b[0], b[2], b[4]];
    let mut max = [b[1], b[3], b[5]];
    const D: f32 = 0.1;
    for i in 0..3 {
        if i > 0 {
            max[i] = max[i - 1].min(max[i]);
            min[i] = min[i - 1].max(min[i]);
        }
        if max[i] - min[i] < D {
            let avg = (min[i] + max[i]) * 0.5;
            min[i] = avg - D * 0.5;
            max[i] = avg - D * 0.5;
        }
    }
    (min, max)
}

/// The sizes of the blur textures for a frame of `w`×`h` (`AllocateDX9Stuff`): the
/// passes of a level draw into the same size, halving from the frame.
pub fn blur_sizes(w: u32, h: u32) -> [(u32, u32); 6] {
    let (mut w, mut h) = (w, h);
    let mut out = [(0, 0); 6];
    for (i, o) in out.iter_mut().enumerate() {
        if i % 2 == 0 || i < 2 {
            w = (w / 2).max(16);
            h = (h / 2).max(16);
        }
        *o = ((w + 3) / 16 * 16, h.div_ceil(4) * 4);
    }
    out
}

/// Columns and rows of the composite grid.
pub const COMP_X: usize = 32;
pub const COMP_Y: usize = 24;

fn squish(x: f32, e: f32) -> f32 {
    if x > 0.5 {
        (x * 2.0 - 1.0).powf(e) * 0.5 + 0.5
    } else {
        (1.0 - (1.0 - x * 2.0).powf(e)) * 0.5
    }
}

/// The composite pass's grid (`AllocateDX9Stuff`): its vertices, 6 numbers each — x, y
/// (−1..1, y up), u, v (v down), rad, ang — and the triangles, in an order that
/// interpolates `ang` well. Denser at the center; the vertices along the middle lines are
/// doubled, so that `ang` jumps there without smearing.
pub fn comp_grid(w: u32, h: u32) -> (Vec<f32>, Vec<u16>) {
    let (wf, hf) = (w.max(1) as f32, h.max(1) as f32);
    let (ax, ay) = if wf > hf {
        (1.0, hf / wf)
    } else {
        (wf / hf, 1.0)
    };
    let div_x = 1.0 / (COMP_X - 2) as f32;
    let div_y = 1.0 / (COMP_Y - 2) as f32;
    let mut v = Vec::with_capacity(COMP_X * COMP_Y * 6);
    for j in 0..COMP_Y {
        let j2 = j - j / (COMP_Y / 2);
        let tv = squish(j2 as f32 * div_y, 3.0);
        // no D3D 9 half-pixel shift: a GL pixel's center already falls on its texel's
        let sy = -(tv * 2.0 - 1.0);
        for i in 0..COMP_X {
            let i2 = i - i / (COMP_X / 2);
            let tu = squish(i2 as f32 * div_x, 3.0);
            let sx = tu * 2.0 - 1.0;
            // UvToMathSpace
            let px = (tu * 2.0 - 1.0) * ax;
            let py = (tv * 2.0 - 1.0) * ay;
            let rad = (px * px + py * py).sqrt() / (ax * ax + ay * ay).sqrt();
            let mut ang = py.atan2(px);
            if ang < 0.0 {
                ang += 2.0 * PI;
            }
            let (cx, cy) = (COMP_X / 2, COMP_Y / 2);
            let k = |f: f32| PI * f;
            if i == cx - 1 {
                ang = k(if j + 1 < cy {
                    1.5
                } else if j + 1 == cy {
                    1.25
                } else if j == cy {
                    0.75
                } else {
                    0.5
                });
            } else if i == cx {
                ang = k(if j + 1 < cy {
                    1.5
                } else if j + 1 == cy {
                    1.75
                } else if j == cy {
                    0.25
                } else {
                    0.5
                });
            } else if j == cy - 1 {
                ang = k(if i + 1 < cx {
                    1.0
                } else if i + 1 == cx {
                    1.25
                } else if i == cx {
                    1.75
                } else {
                    2.0
                });
            } else if j == cy {
                ang = k(if i + 1 < cx {
                    1.0
                } else if i + 1 == cx {
                    0.75
                } else if i == cx {
                    0.25
                } else {
                    0.0
                });
            }
            v.extend_from_slice(&[sx, sy, tu, tv, rad, ang]);
        }
    }
    let mut idx = Vec::new();
    for y in 0..COMP_Y - 1 {
        if y == COMP_Y / 2 - 1 {
            continue;
        }
        for x in 0..COMP_X - 1 {
            if x == COMP_X / 2 - 1 {
                continue;
            }
            let left = x < COMP_X / 2;
            let top = y < COMP_Y / 2;
            let center = (x == COMP_X / 2 || x == COMP_X / 2 - 1)
                && (y == COMP_Y / 2 || y == COMP_Y / 2 - 1);
            let at = |x: usize, y: usize| (y * COMP_X + x) as u16;
            let quad = if (left as u8 + top as u8 + center as u8) % 2 == 1 {
                [
                    at(x, y),
                    at(x + 1, y),
                    at(x + 1, y + 1),
                    at(x + 1, y + 1),
                    at(x, y + 1),
                    at(x, y),
                ]
            } else {
                [
                    at(x, y + 1),
                    at(x, y),
                    at(x + 1, y),
                    at(x + 1, y),
                    at(x + 1, y + 1),
                    at(x, y + 1),
                ]
            };
            idx.extend_from_slice(&quad);
        }
    }
    (v, idx)
}

fn cubic(y: [f32; 4], t: f32) -> f32 {
    let t2 = t * t;
    let a0 = y[3] - y[2] - y[0] + y[1];
    let a1 = y[0] - y[1] - a0;
    let a2 = y[2] - y[0];
    let a3 = y[1];
    a0 * t * t2 + a1 * t2 + a2 * t + a3
}

/// Cubic interpolation of four 8-bit channels (`dwCubicInterpolate`).
fn cubic_px(p: [u32; 4], t: f32) -> u32 {
    let mut out = 0;
    for shift in [0, 8, 16, 24] {
        let ch = p.map(|d| ((d >> shift) & 0xff) as f32 / 255.0);
        let f = cubic(ch, t).clamp(0.0, 1.0);
        out |= ((f * 255.0) as u32) << shift;
    }
    out
}

/// A random pixel as MilkDrop makes it: four channels of RANGE/2 .. RANGE/2+RANGE, shifted
/// into place and or-ed together — values above 255 spill into the next channel [sic].
fn noise_px(rng: &mut Rng, range: u32) -> u32 {
    let mut ch = || rng.bits() % range + range / 2;
    (ch() << 24) | (ch() << 16) | (ch() << 8) | ch()
}

/// D3D's A8R8G8B8 to RGBA bytes.
fn rgba(px: &[u32]) -> Vec<u8> {
    px.iter()
        .flat_map(|d| [(d >> 16) as u8, (d >> 8) as u8, *d as u8, (d >> 24) as u8])
        .collect()
}

/// A 2D noise texture (`AddNoiseTex`): `size`² RGBA bytes; `zoom` 1 is plain noise, more
/// is smoothed by cubic interpolation between every `zoom`-th pixel.
pub fn noise_2d(size: usize, zoom: usize, seed: u64) -> Vec<u8> {
    let mut rng = Rng::new(seed);
    let range = if zoom > 1 { 216 } else { 256 };
    let mut d = vec![0u32; size * size];
    for y in 0..size {
        let row = &mut d[y * size..(y + 1) * size];
        for p in row.iter_mut() {
            *p = noise_px(&mut rng, range);
        }
        for _ in 0..size {
            let a = rng.bits() as usize % size;
            let b = rng.bits() as usize % size;
            row.swap(a, b);
        }
    }
    if zoom > 1 {
        let z = zoom;
        let at = |x: usize, y: usize| y * size + x;
        for y in (0..size).step_by(z) {
            for x in 0..size {
                if x % z != 0 {
                    let bx = x / z * z + size;
                    let p = [bx - z, bx, bx + z, bx + 2 * z].map(|k| d[at(k % size, y)]);
                    d[at(x, y)] = cubic_px(p, (x % z) as f32 / z as f32);
                }
            }
        }
        for x in 0..size {
            for y in 0..size {
                if y % z != 0 {
                    let by = y / z * z + size;
                    let p = [by - z, by, by + z, by + 2 * z].map(|k| d[at(x, k % size)]);
                    d[at(x, y)] = cubic_px(p, (y % z) as f32 / z as f32);
                }
            }
        }
    }
    rgba(&d)
}

/// A 3D noise texture (`AddNoiseVol`): `size`³ RGBA bytes, slices of rows.
pub fn noise_3d(size: usize, zoom: usize, seed: u64) -> Vec<u8> {
    let mut rng = Rng::new(seed);
    let range = if zoom > 1 { 216 } else { 256 };
    let mut d = vec![0u32; size * size * size];
    for row in d.chunks_mut(size) {
        for p in row.iter_mut() {
            *p = noise_px(&mut rng, range);
        }
        for _ in 0..size {
            let a = rng.bits() as usize % size;
            let b = rng.bits() as usize % size;
            row.swap(a, b);
        }
    }
    if zoom > 1 {
        let z = zoom;
        let at = |x: usize, y: usize, w: usize| (w * size + y) * size + x;
        for w in (0..size).step_by(z) {
            for y in (0..size).step_by(z) {
                for x in 0..size {
                    if x % z != 0 {
                        let bx = x / z * z + size;
                        let p = [bx - z, bx, bx + z, bx + 2 * z].map(|k| d[at(k % size, y, w)]);
                        d[at(x, y, w)] = cubic_px(p, (x % z) as f32 / z as f32);
                    }
                }
            }
        }
        for w in (0..size).step_by(z) {
            for x in 0..size {
                for y in 0..size {
                    if y % z != 0 {
                        let by = y / z * z + size;
                        let p = [by - z, by, by + z, by + 2 * z].map(|k| d[at(x, k % size, w)]);
                        d[at(x, y, w)] = cubic_px(p, (y % z) as f32 / z as f32);
                    }
                }
            }
        }
        for x in 0..size {
            for y in 0..size {
                for w in 0..size {
                    if w % z != 0 {
                        let bw = w / z * z + size;
                        let p = [bw - z, bw, bw + z, bw + 2 * z].map(|k| d[at(x, y, k % size)]);
                        d[at(x, y, w)] = cubic_px(p, (w % z) as f32 / z as f32);
                    }
                }
            }
        }
    }
    rgba(&d)
}

/// The noise textures: name, size, zoom, 3D.
pub const NOISE: [(&str, usize, usize, bool); 6] = [
    ("noise_lq", 256, 1, false),
    ("noise_lq_lite", 32, 1, false),
    ("noise_mq", 256, 4, false),
    ("noise_hq", 256, 8, false),
    ("noisevol_lq", 32, 1, true),
    ("noisevol_hq", 32, 4, true),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_get_their_shaders() {
        let md1 = Preset::parse(b"[preset00]\nzoom=1.01\n");
        let s = Shaders::of(&md1);
        assert!(s.warp.is_none() && s.comp.is_none());
        // a version 2 file without text (and without PSVERSION: 2): MilkDrop writes the
        // shaders from the values
        let md2 =
            Preset::parse(b"MILKDROP_PRESET_VERSION=201\n[preset00]\nfDecay=0.95\nfGammaAdj=1.5\n");
        let s = Shaders::of(&md2);
        assert!(
            s.warp.as_ref().unwrap().text.contains("* .95")
                || s.warp.as_ref().unwrap().text.contains("0.95")
        );
        assert!(s.comp.is_some() && s.warp_error.is_none());
        // a broken one: the fallback, and why
        let bad = Preset::parse(b"MILKDROP_PRESET_VERSION=200\nPSVERSION=2\n[preset00]\nwarp_1=`shader_body { ret = nope; }\n");
        let s = Shaders::of(&bad);
        assert!(s.warp_error.unwrap().contains("nope"));
        assert!(s.warp.unwrap().text.contains("0.004"));
    }

    #[test]
    fn blur_ranges_and_sizes() {
        let (min, max) = safe_blur(&[0.0, 1.0, 0.2, 0.9, 0.5, 0.52, 0.25]);
        assert_eq!(min[1], 0.2);
        assert_eq!(max[1], 0.9);
        // too narrow: both ends at the lower one
        assert!((min[2] - 0.46).abs() < 1e-6 && (max[2] - 0.46).abs() < 1e-6);
        assert_eq!(
            blur_sizes(512, 512),
            [
                (256, 256),
                (128, 128),
                (64, 64),
                (64, 64),
                (32, 32),
                (32, 32)
            ]
        );
    }

    #[test]
    fn the_composite_grid() {
        let (v, idx) = comp_grid(512, 512);
        assert_eq!(v.len(), COMP_X * COMP_Y * 6);
        assert_eq!(idx.len(), (COMP_X - 2) * (COMP_Y - 2) * 6);
        // corners at the corners, the doubled middle at the middle
        assert!((v[0] + 1.0).abs() < 0.01 && (v[1] - 1.0).abs() < 0.01);
        let mid = (COMP_Y / 2 * COMP_X + COMP_X / 2) * 6;
        assert!(v[mid].abs() < 0.01 && v[mid + 1].abs() < 0.01);
        assert!(idx.iter().all(|&i| (i as usize) < COMP_X * COMP_Y));
    }

    #[test]
    fn noise_is_smooth_when_zoomed() {
        let rough = noise_2d(64, 1, 1);
        let smooth = noise_2d(64, 8, 1);
        let jump = |d: &[u8]| -> f64 {
            (1..64)
                .map(|x| (d[x * 4] as f64 - d[(x - 1) * 4] as f64).abs())
                .sum::<f64>()
        };
        assert!(jump(&smooth) * 3.0 < jump(&rough));
        assert_eq!(noise_3d(8, 4, 1).len(), 8 * 8 * 8 * 4);
    }

    #[test]
    fn rotations_are_rotations() {
        let m = rot_matrix([0.3, 1.1, -0.7], [0.0; 3]);
        for r in 0..3 {
            let len: f32 = (0..3).map(|c| m[r * 3 + c].powi(2)).sum();
            assert!((len - 1.0).abs() < 1e-5);
        }
    }
}
