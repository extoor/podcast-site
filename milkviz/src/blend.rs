//! A soft change of preset, as MilkDrop 2 makes it (`plugin.cpp`, `milkdropfs.cpp`:
//! Nullsoft, BSD-3-Clause, see the notice in `engine.rs`): for a few seconds both presets
//! play; the warp mesh of each is worked out and the two meshes are mixed vertex by vertex
//! along a pattern (`RandomizeBlendPattern`: a wipe in some direction, a plasma or a
//! circle), which also gives each vertex the alpha the new preset's passes are drawn over
//! the old one's with; the composite's values are mixed by a cosine of the progress, the
//! on/off ones change at a snap point (`m_fSnapPoint`).
//!
//! Where milkviz differs: MilkDrop mixes the main wave's, the borders' and the motion
//! vectors' values and draws them once; here both presets draw theirs, the old one's
//! fading out as the new one's fade in (as MilkDrop draws custom shapes and waves).

use crate::engine::Comp;

/// MilkDrop's `CosineInterp`: 0 → 0, 1 → 1, slow at both ends.
pub fn cosine(x: f32) -> f32 {
    0.5 - 0.5 * (x * std::f32::consts::PI).cos()
}

/// xorshift, for the pattern's random numbers (`FRAND`).
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// How the change spreads over the mesh: a vertex's mix at progress `p` is
/// `a * p + c`, cut to 0..1 (0: all old, 1: all new).
#[derive(Debug, Clone, PartialEq)]
pub struct Pattern {
    pub a: Vec<f32>,
    pub c: Vec<f32>,
    /// Vertices across (`mesh_x + 1`).
    pub across: usize,
}

impl Pattern {
    /// One of MilkDrop's three patterns at random (its first, a uniform mix, it leaves out:
    /// both shaders would run on every pixel): a wipe in a random direction, a plasma,
    /// a circle out or in. `aspect_x`, `aspect_y` as the engine's (≤ 1).
    pub fn new(mesh_x: usize, mesh_y: usize, aspect_x: f32, aspect_y: f32, seed: u64) -> Pattern {
        let mut r = Rng::new(seed);
        let (nx, ny) = (mesh_x + 1, mesh_y + 1);
        let mut p = Pattern {
            a: vec![1.0; nx * ny],
            c: vec![0.0; nx * ny],
            across: nx,
        };
        let kind = 1 + (r.next() * 3.0) as u32 % 3;
        // a value 0..1 for each vertex, and how wide the moving edge is
        let mut t = vec![0.0f32; nx * ny];
        let band = match kind {
            1 => {
                // MilkDrop's own 6.28, not 2π
                #[allow(clippy::approx_constant)]
                let ang = r.next() * 6.28;
                let (vx, vy) = (ang.cos(), ang.sin());
                let band = 0.1 + 0.2 * r.next();
                for y in 0..ny {
                    let fy = (y as f32 / mesh_y as f32) * aspect_y;
                    for x in 0..nx {
                        let fx = (x as f32 / mesh_x as f32) * aspect_x;
                        let v = (fx - 0.5) * vx + (fy - 0.5) * vy + 0.5;
                        t[y * nx + x] = (v - 0.5) / 2f32.sqrt() + 0.5;
                    }
                }
                band
            }
            2 => {
                let band = 0.12 + 0.13 * r.next();
                for i in [0, mesh_x, mesh_y * nx, mesh_y * nx + mesh_x] {
                    t[i] = r.next();
                }
                plasma(
                    &mut t,
                    nx,
                    (0, mesh_x, 0, mesh_y),
                    0.25,
                    (aspect_x, aspect_y),
                    &mut r,
                );
                let (lo, hi) = t
                    .iter()
                    .fold((f32::MAX, f32::MIN), |(l, h), &v| (l.min(v), h.max(v)));
                let k = if hi > lo { 1.0 / (hi - lo) } else { 0.0 };
                for v in &mut t {
                    *v = (*v - lo) * k;
                }
                band
            }
            _ => {
                let band = 0.02 + 0.14 * r.next() + 0.34 * r.next();
                let inward = r.next() < 0.5;
                for y in 0..ny {
                    let dy = (y as f32 / mesh_y as f32 - 0.5) * aspect_y;
                    for x in 0..nx {
                        let dx = (x as f32 / mesh_x as f32 - 0.5) * aspect_x;
                        let v = (dx * dx + dy * dy).sqrt() * std::f32::consts::SQRT_2;
                        t[y * nx + x] = if inward { 1.0 - v } else { v };
                    }
                }
                band
            }
        };
        let inv = 1.0 / band;
        for (i, v) in t.iter().enumerate() {
            p.a[i] = inv * (1.0 + band);
            p.c[i] = -inv + inv * v;
        }
        p
    }

    /// The mix of vertex `i` at progress `p`.
    pub fn at(&self, i: usize, p: f32) -> f32 {
        (self.a[i] * p + self.c[i]).clamp(0.0, 1.0)
    }
}

/// MilkDrop's `GenPlasma`: midpoints of a square, a random step smaller each level.
fn plasma(
    t: &mut [f32],
    nx: usize,
    (x0, x1, y0, y1): (usize, usize, usize, usize),
    dt: f32,
    (ax, ay): (f32, f32),
    r: &mut Rng,
) {
    let (mx, my) = ((x0 + x1) / 2, (y0 + y1) / 2);
    let at = |x: usize, y: usize| y * nx + x;
    let (t00, t01, t10, t11) = (t[at(x0, y0)], t[at(x1, y0)], t[at(x0, y1)], t[at(x1, y1)]);
    if y1 - y0 >= 2 {
        if x0 == 0 {
            t[at(x0, my)] = 0.5 * (t00 + t10) + (r.next() * 2.0 - 1.0) * dt * ay;
        }
        t[at(x1, my)] = 0.5 * (t01 + t11) + (r.next() * 2.0 - 1.0) * dt * ay;
    }
    if x1 - x0 >= 2 {
        if y0 == 0 {
            t[at(mx, y0)] = 0.5 * (t00 + t01) + (r.next() * 2.0 - 1.0) * dt * ax;
        }
        t[at(mx, y1)] = 0.5 * (t10 + t11) + (r.next() * 2.0 - 1.0) * dt * ax;
    }
    if y1 - y0 >= 2 && x1 - x0 >= 2 {
        let s = t[at(x0, my)] + t[at(x1, my)] + t[at(mx, y0)] + t[at(mx, y1)];
        t[at(mx, my)] = 0.25 * s + (r.next() * 2.0 - 1.0) * dt;
        let h = dt * 0.5;
        plasma(t, nx, (x0, mx, y0, my), h, (ax, ay), r);
        plasma(t, nx, (mx, x1, y0, my), h, (ax, ay), r);
        plasma(t, nx, (x0, mx, my, y1), h, (ax, ay), r);
        plasma(t, nx, (mx, x1, my, y1), h, (ax, ay), r);
    }
}

/// The warp mesh of the change: the vertices of the new preset's (`x, y, s, t`), each
/// one's `s, t` mixed with the old preset's by the pattern, and that mix as a fifth
/// number, the alpha the new preset's passes are drawn with.
pub fn mesh(new: &[f32], old: &[f32], pattern: &Pattern, progress: f32, out: &mut Vec<f32>) {
    out.clear();
    for (i, (n, o)) in new
        .as_chunks::<4>()
        .0
        .iter()
        .zip(old.as_chunks::<4>().0)
        .enumerate()
    {
        let m = pattern.at(i, progress);
        out.extend_from_slice(&[
            n[0],
            n[1],
            n[2] * m + o[2] * (1.0 - m),
            n[3] * m + o[3] * (1.0 - m),
            m,
        ]);
    }
}

/// Where on/off values change during the change (`m_fSnapPoint`): halfway, or — when only
/// one of the two presets has a composite shader — at once to the new preset's (only the
/// old one has it) or at the end (only the new one).
pub fn snap_point(old_comp_shader: bool, new_comp_shader: bool) -> f32 {
    match (old_comp_shader, new_comp_shader) {
        (true, false) => -0.01,
        (false, true) => 1.01,
        _ => 0.5,
    }
}

/// The composite's values of the change: numbers mixed by `mix` (the cosine of the
/// progress), on/off ones from the old preset until `mix` reaches the snap point.
pub fn comp(new: &Comp, old: &Comp, mix: f32, snap: f32) -> Comp {
    let f = |n: f32, o: f32| n * mix + o * (1.0 - mix);
    let old_side = mix < snap;
    let b = |n: bool, o: bool| if old_side { o } else { n };
    let mut c = *new;
    c.decay = f(new.decay, old.decay);
    c.gamma = f(new.gamma, old.gamma);
    c.echo_zoom = f(new.echo_zoom, old.echo_zoom);
    c.echo_alpha = f(new.echo_alpha, old.echo_alpha);
    c.echo_orient = if old_side {
        old.echo_orient
    } else {
        new.echo_orient
    };
    c.wrap = b(new.wrap, old.wrap);
    c.brighten = b(new.brighten, old.brighten);
    c.darken = b(new.darken, old.darken);
    c.solarize = b(new.solarize, old.solarize);
    c.invert = b(new.invert, old.invert);
    for (s, (n, o)) in c.shade.iter_mut().zip(new.shade.iter().zip(&old.shade)) {
        for k in 0..3 {
            s[k] = f(n[k], o[k]);
        }
    }
    c
}

/// Vertices of draw calls (8 numbers each, alpha the sixth) appended to `out` with their
/// alpha times `k`.
pub fn fade(verts: &[f32], k: f32, out: &mut Vec<f32>) {
    let from = out.len();
    out.extend_from_slice(verts);
    for v in out[from..].as_chunks_mut::<8>().0 {
        v[5] *= k;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pattern_runs_from_old_to_new() {
        for seed in 0..30 {
            let p = Pattern::new(48, 36, 1.0, 0.75, seed);
            assert_eq!(p.a.len(), 49 * 37);
            for i in 0..p.a.len() {
                assert_eq!(p.at(i, 0.0), 0.0, "seed {seed}: all old at the start");
                assert!(p.at(i, 1.0) > 0.9999, "seed {seed}: all new at the end");
            }
            // halfway, some of each (the edge passes over the mesh)
            let mid: Vec<f32> = (0..p.a.len()).map(|i| p.at(i, 0.5)).collect();
            assert!(
                mid.iter().any(|&m| m < 1.0) && mid.iter().any(|&m| m > 0.0),
                "seed {seed}"
            );
        }
    }

    #[test]
    fn the_mesh_mixes_where_the_pattern_says() {
        let p = Pattern {
            a: vec![1.0, 1.0],
            c: vec![0.0, -1.0],
            across: 2,
        };
        let new = [0.0, 0.0, 1.0, 1.0, 1.0, 0.0, 1.0, 1.0];
        let old = [0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];
        let mut out = Vec::new();
        mesh(&new, &old, &p, 0.5, &mut out);
        assert_eq!(out, vec![0.0, 0.0, 0.5, 0.5, 0.5, 1.0, 0.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn on_off_values_change_at_the_snap_point() {
        let old = Comp {
            invert: true,
            decay: 0.9,
            ..Comp::default()
        };
        let new = Comp {
            invert: false,
            decay: 1.0,
            ..Comp::default()
        };
        assert!(comp(&new, &old, 0.4, 0.5).invert);
        assert!(!comp(&new, &old, 0.6, 0.5).invert);
        assert!(!comp(&new, &old, 0.0, snap_point(true, false)).invert);
        assert!(comp(&new, &old, 1.0, snap_point(false, true)).invert);
        assert!((comp(&new, &old, 0.5, 0.5).decay - 0.95).abs() < 1e-6);
        assert_eq!(cosine(0.0), 0.0);
        assert!((cosine(1.0) - 1.0).abs() < 1e-6);
    }
}
