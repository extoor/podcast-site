//! Draws the pictures of the visualizer's texture set that are made by program, under the
//! names MilkDrop 2 presets ask for (`sampler_grad16` reads `grad16`): gradients, optical
//! illusions, flames, tiled noise, cells, worms. Our own drawings (MIT, as the project):
//! the names are MilkDrop's, the pictures are not copies of anyone's. Photographs and
//! maps come from free sources (see `milkviz/textures/sources.tsv`), not from here.
//!
//! Writes `<name>.pam` (RGB) into the folder; `utils/milkviz-textures.sh` turns them into
//! PNG and packs the set. The same run gives the same pictures.
//!
//!   cargo run --release -p milkviz --example make_textures -- <folder>

use std::f32::consts::{PI, TAU};
use std::path::Path;

/// A picture: width, height, RGB 0..1 by rows, top row first.
struct Pic {
    w: usize,
    h: usize,
    px: Vec<[f32; 3]>,
}

impl Pic {
    /// Each pixel from its center in 0..1 (u right, v down).
    fn uv(w: usize, h: usize, f: impl Fn(f32, f32) -> [f32; 3]) -> Pic {
        Pic::new(w, h, |u, v, _, _| f(u, v))
    }

    /// Each pixel from its column and row.
    fn xy(w: usize, h: usize, f: impl Fn(usize, usize) -> [f32; 3]) -> Pic {
        Pic::new(w, h, |_, _, x, y| f(x, y))
    }

    fn new(w: usize, h: usize, f: impl Fn(f32, f32, usize, usize) -> [f32; 3]) -> Pic {
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let u = (x as f32 + 0.5) / w as f32;
                let v = (y as f32 + 0.5) / h as f32;
                px.push(f(u, v, x, y));
            }
        }
        Pic { w, h, px }
    }

    fn save(&self, dir: &Path, name: &str) {
        let mut out = format!(
            "P7\nWIDTH {}\nHEIGHT {}\nDEPTH 3\nMAXVAL 255\nTUPLTYPE RGB\nENDHDR\n",
            self.w, self.h
        )
        .into_bytes();
        for p in &self.px {
            out.extend(p.map(|c| (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8));
        }
        std::fs::write(dir.join(format!("{name}.pam")), out).expect("запись картинки");
    }
}

/// HSV (h in turns) to RGB.
fn hsv(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h = h.rem_euclid(1.0) * 6.0;
    let f = h.fract();
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    match h as u32 {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A hash of a lattice point and a seed, 0..1.
fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0xff_ffff) as f32 / 0x100_0000 as f32
}

/// Value noise that repeats every `period` cells: tiles without a seam.
fn noise(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - xi as f32, y - yi as f32);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let at = |a: i32, b: i32| hash(a.rem_euclid(period), b.rem_euclid(period), seed);
    let top = at(xi, yi) + (at(xi + 1, yi) - at(xi, yi)) * sx;
    let bottom = at(xi, yi + 1) + (at(xi + 1, yi + 1) - at(xi, yi + 1)) * sx;
    top + (bottom - top) * sy
}

/// Fractal noise over the unit square, seamless: `base` cells across at the first octave.
fn fbm(u: f32, v: f32, base: i32, octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut norm, mut p) = (0.0, 1.0, 0.0, base);
    for o in 0..octaves {
        sum += amp * noise(u * p as f32, v * p as f32, p, seed + o);
        norm += amp;
        amp *= 0.5;
        p *= 2;
    }
    sum / norm
}

/// Distance to the nearest and second nearest point of a seamless cell pattern.
fn cells(u: f32, v: f32, n: i32, seed: u32) -> (f32, f32) {
    let (x, y) = (u * n as f32, v * n as f32);
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (mut d1, mut d2) = (9.0f32, 9.0f32);
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (cx, cy) = (xi + dx, yi + dy);
            let (wx, wy) = (cx.rem_euclid(n), cy.rem_euclid(n));
            let px = cx as f32 + hash(wx, wy, seed);
            let py = cy as f32 + hash(wx, wy, seed + 7);
            let d = ((px - x).powi(2) + (py - y).powi(2)).sqrt();
            if d < d1 {
                d2 = d1;
                d1 = d;
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    (d1, d2)
}

/// Light on a height field (a bump picture): the slope towards the upper left.
fn relief(h: impl Fn(f32, f32) -> f32, u: f32, v: f32, e: f32) -> f32 {
    let dx = h(u + e, v) - h(u - e, v);
    let dy = h(u, v + e) - h(u, v - e);
    (0.5 - (dx + dy) * 6.0).clamp(0.0, 1.0)
}

fn gray(g: f32) -> [f32; 3] {
    [g, g, g]
}

/// A flame: white at the bottom, licking up, ragged at its edges.
fn flame(u: f32, v: f32, width: f32, tongues: f32, seed: u32) -> [f32; 3] {
    let up = 1.0 - v;
    let n = fbm(u, v * 0.7, 6, 5, seed);
    let edge = width * (1.0 - up).powf(0.7) + 0.08 * (n - 0.5) + 0.04 * (u * tongues * TAU).sin();
    let core = smooth(edge + 0.05, edge - 0.05, (u - 0.5).abs());
    let top = smooth(1.0, 0.3, up + 0.4 * (n - 0.5));
    gray(core * top)
}

/// Cubes seen from a corner, in the colors of `light`, `mid` and `dark` faces.
fn cubes(x: f32, y: f32, size: f32, light: [f32; 3], mid: [f32; 3], dark: [f32; 3]) -> [f32; 3] {
    // a hexagonal tiling: each hexagon is a cube's three faces
    let s3 = 3f32.sqrt();
    let (q, r) = ((x * s3 / 3.0 - y / 3.0) / size, (y * 2.0 / 3.0) / size);
    let (mut rq, mut rr) = (q.round(), r.round());
    let rs = (-q - r).round();
    let (dq, dr, ds) = ((rq - q).abs(), (rr - r).abs(), (rs + q + r).abs());
    if dq > dr && dq > ds {
        rq = -rr - rs;
    } else if dr > ds {
        rr = -rq - rs;
    }
    let cx = size * s3 * (rq + rr / 2.0);
    let cy = size * 1.5 * rr;
    let (lx, ly) = (x - cx, y - cy);
    let a = ly.atan2(lx);
    let shade = (0.5 + 0.5 * (lx / size)).clamp(0.0, 1.0) * 0.3;
    let face = if (-PI / 6.0..PI / 2.0).contains(&a) {
        mid
    } else if a >= PI / 2.0 || a < -5.0 * PI / 6.0 {
        dark
    } else {
        light
    };
    mix(face, [1.0; 3], shade * 0.4)
}

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| {
        eprintln!("использование: make_textures <папка>");
        std::process::exit(2);
    });
    let dir = Path::new(&dir);
    std::fs::create_dir_all(dir).expect("папка для картинок");
    let save = |p: Pic, name: &str| p.save(dir, name);
    let polar = |u: f32, v: f32| {
        let (x, y) = (u - 0.5, v - 0.5);
        ((x * x + y * y).sqrt() * 2.0, y.atan2(x))
    };

    // gradients
    save(
        Pic::uv(256, 256, |u, v| hsv(polar(u, v).0 * 0.8, 1.0, 1.0)),
        "grad",
    );
    save(
        Pic::uv(256, 256, |u, v| hsv(0.66 - polar(u, v).0 * 0.75, 1.0, 1.0)),
        "grad2",
    );
    save(
        Pic::uv(256, 256, |u, v| hsv(u * 0.85, 0.9, 0.35 + 0.65 * (1.0 - v))),
        "grad3",
    );
    save(
        Pic::uv(512, 512, |u, v| {
            let r = polar(u, v).0;
            let ring = smooth(0.25, 0.4, (r * 8.0).fract()) * smooth(0.95, 0.75, (r * 8.0).fract());
            mix(
                [0.0; 3],
                hsv(r * 0.9, 1.0, 1.0),
                ring * smooth(1.0, 0.95, r),
            )
        }),
        "grad16",
    );
    save(
        Pic::uv(512, 512, |u, v| {
            let (r, a) = polar(u, v);
            hsv(a / TAU, smooth(0.0, 0.25, r), 1.0)
        }),
        "colors",
    );
    save(
        Pic::uv(256, 256, |u, v| {
            let n = fbm(u, v, 3, 3, 71);
            hsv(
                n * 1.5 + 0.6,
                0.6,
                0.35 * smooth(0.2, 0.8, fbm(u, v, 2, 2, 72)) + 0.05,
            )
        }),
        "colors7",
    );
    // |sin| over one row, for presets that read it as a table
    save(
        Pic::uv(1440, 1, |u, _| gray((u * PI).sin().abs())),
        "sin_lookup",
    );
    save(
        Pic::uv(1440, 1, |u, _| {
            let s = (u * PI).sin().abs();
            [s, 0.0, s]
        }),
        "sinl",
    );
    // masks: nearly black, a soft spot
    save(
        Pic::uv(500, 500, |u, v| {
            gray(smooth(0.35, 0.0, polar(u, v).0 * 0.5) * 0.9)
        }),
        "cartunemask1",
    );
    save(
        Pic::uv(256, 256, |u, v| {
            let n = fbm(u, v, 4, 2, 81);
            [0.067 * n, 0.0, 0.063 * n]
        }),
        "videoalpha",
    );

    // optical illusions
    save(
        Pic::uv(320, 320, |u, v| {
            let (cx, cy) = ((u * 4.0).fract() - 0.5, (v * 4.0).fract() - 0.5);
            let tilt = if ((u * 4.0) as i32 + (v * 4.0) as i32) % 2 == 0 {
                1.0
            } else {
                -1.0
            };
            let (a, b) = (cx + tilt * cy, cx - tilt * cy);
            let bean = (a * a / 0.09 + b * b / 0.02) < 1.0;
            let rim = (a * a / 0.11 + b * b / 0.03) < 1.0;
            if bean {
                [0.55, 0.1, 0.6]
            } else if rim {
                [0.95, 0.85, 1.0]
            } else {
                [0.55, 0.8, 0.15]
            }
        }),
        "OIbeans1",
    );
    save(
        Pic::xy(264, 154, |x, y| {
            let row = y / 22;
            let shift = [0, 6, 12, 6][row % 4];
            if y % 22 == 0 {
                gray(0.5)
            } else {
                gray(if ((x + shift) / 22) % 2 == 0 {
                    0.0
                } else {
                    1.0
                })
            }
        }),
        "OIcafewall",
    );
    save(
        Pic::xy(40, 646, |x, y| {
            let size = 3 + y / 60;
            gray(if (x / size + y / size) % 2 == 0 {
                0.0
            } else {
                1.0
            })
        }),
        "OIchess1",
    );
    save(
        Pic::uv(1, 943, |_, v| {
            let s = (v * 40.0 * PI).sin();
            if s > 0.0 { [1.0, 0.3, 0.3] } else { gray(0.0) }
        }),
        "OIcurved1",
    );
    save(
        Pic::uv(650, 200, |u, v| {
            let n = 4.0 + u * 28.0;
            let c = ((u * n) as i32 + (v * 6.0) as i32) % 2 == 0;
            mix(
                gray(1.0),
                [0.1, 0.15, 0.7],
                if c { 1.0 - u * 0.4 } else { u * 0.2 },
            )
        }),
        "OIcurved2",
    );
    save(
        Pic::uv(1, 650, |_, v| {
            gray(if (v * 30.0) as i32 % 2 == 0 { 0.0 } else { 1.0 })
        }),
        "OIcurved3",
    );
    save(
        Pic::uv(200, 943, |u, v| {
            let c = ((u * 4.0) as i32 + (v * (20.0 + 40.0 * v)) as i32) % 2 == 0;
            if c {
                mix([0.1, 0.15, 0.6], gray(1.0), u)
            } else {
                gray(1.0 - u * 0.2)
            }
        }),
        "OIcurved4",
    );
    let wavy_checker = |u: f32, v: f32, n: f32, bend: f32| {
        let (x, y) = (u - 0.5, v - 0.5);
        let r = (x * x + y * y).sqrt();
        let k = 1.0 + bend * (r * 9.0).sin();
        ((x * n * k).floor() as i32 + (y * n * k).floor() as i32).rem_euclid(2) == 0
    };
    save(
        Pic::uv(450, 456, |u, v| {
            if wavy_checker(u, v, 12.0, 0.15) {
                [0.95, 0.85, 0.1]
            } else {
                [0.55, 0.15, 0.55]
            }
        }),
        "OIkametanjo",
    );
    save(
        Pic::uv(497, 497, |u, v| {
            if wavy_checker(u, v, 16.0, -0.08) {
                [0.95, 0.8, 0.1]
            } else {
                [0.6, 0.1, 0.5]
            }
        }),
        "OIparallel1",
    );
    save(
        Pic::uv(524, 304, |u, v| {
            let band = (v * 6.0) as i32 % 2 == 1 && v > 1.0 / 6.0 && v < 5.0 / 6.0;
            let line = ((v - 0.1) - (u - 0.1) * 0.55).abs() < 0.006;
            if line {
                [0.8, 0.1, 0.1]
            } else if band {
                gray(0.0)
            } else {
                gray(1.0)
            }
        }),
        "OIpoggendo",
    );
    save(
        Pic::uv(312, 200, |u, v| {
            let (x, y) = ((u - 0.5) * 3.2, (v - 0.5) * 2.0);
            let (r, a) = ((x * x + y * y).sqrt(), y.atan2(x));
            let k = (a * 8.0).cos() * 0.3 + (r * 14.0 - a * 2.0).sin();
            hsv(0.45 + 0.25 * k, 0.8, 0.5 + 0.5 * (r * 20.0).sin().abs())
        }),
        "OctagonalRoach",
    );

    // cubes, pyramids, sticks
    let blue = ([0.85, 0.92, 1.0], [0.35, 0.6, 0.9], [0.05, 0.2, 0.45]);
    save(
        Pic::xy(312, 274, |x, y| {
            cubes(x as f32, y as f32, 40.0, blue.0, blue.1, blue.2)
        }),
        "PEcubes1",
    );
    save(
        Pic::xy(138, 112, |x, y| {
            cubes(x as f32, y as f32, 26.0, gray(0.95), gray(0.6), gray(0.15))
        }),
        "PEcubesBW",
    );
    save(
        Pic::uv(202, 200, |u, v| {
            let d = ((u + v) * 2.5).fract();
            mix(blue.2, blue.0, d)
        }),
        "PElosang1",
    );
    save(
        Pic::uv(224, 202, |u, v| {
            let (x, y) = ((u * 3.0).fract() - 0.5, (v * 3.0).fract() - 0.5);
            let face = if x.abs() > y.abs() {
                if x > 0.0 { blue.1 } else { blue.0 }
            } else if y > 0.0 {
                blue.2
            } else {
                mix(blue.0, blue.1, 0.5)
            };
            mix(face, gray(1.0), 0.3 * (1.0 - 2.0 * x.abs().max(y.abs())))
        }),
        "PEpyramid1",
    );
    let sticks = |u: f32, v: f32, n: f32| {
        let s = ((u * n + (v * 2.0 - 1.0).abs() * 2.0).fract() * 3.0) as i32;
        [blue.0, gray(0.95), blue.2][s as usize % 3]
    };
    save(Pic::uv(258, 234, |u, v| sticks(u, v, 5.0)), "PEsticks1");
    save(
        Pic::uv(468, 248, |u, v| {
            let x = ((u - 0.5) * 2.0 - (v - 0.5) * 3.0)
                .abs()
                .min(((u - 0.5) * 2.0 + (v - 0.5) * 3.0).abs());
            if x < 0.06 {
                mix(blue.1, gray(1.0), 1.0 - x / 0.06)
            } else {
                gray(0.0)
            }
        }),
        "PEsticks2",
    );
    save(
        Pic::uv(1024, 1024, |u, v| {
            let (x, y) = (u - 0.5, v - 0.5);
            let (r, a) = ((x * x + y * y).sqrt(), y.atan2(x));
            let ring = (r * 40.0).floor();
            let k = ((a * (6.0 + ring * 2.0) / PI + r * 20.0).floor() as i32 + ring as i32) % 2;
            gray(if k == 0 { 0.0 } else { 1.0 })
        }),
        "bw3",
    );
    save(
        Pic::uv(200, 200, |u, v| {
            let (x, y) = (u - 0.5, v - 0.5);
            let (r, a) = ((x * x + y * y).sqrt(), y.atan2(x));
            let near = |d: f32| d.abs() < 0.008;
            // circles, a seven-pointed star and a six-pointed one inside
            let star = |n: f32, k: f32, size: f32| {
                let s = PI / n;
                let b = (a.rem_euclid(2.0 * s) - s).abs();
                let inner = size * (k * s).cos() / ((k - 1.0) * s + b - s + s).cos().abs().max(0.2);
                near(r - inner.min(size))
            };
            if near(r - 0.46) || near(r - 0.42) {
                [0.9, 0.8, 0.1]
            } else if star(7.0, 2.0, 0.4) {
                [0.1, 0.8, 0.2]
            } else if star(6.0, 2.0, 0.2) || near(r - 0.08) {
                [0.9, 0.3, 0.1]
            } else {
                gray(0.0)
            }
        }),
        "VITRIOL",
    );

    // flames and fire
    for (name, width, tongues, seed) in [
        ("fire_alpha", 0.18, 0.0, 11),
        ("fire_alpha3", 0.42, 3.0, 12),
        ("fire_alpha4", 0.6, 9.0, 13),
        ("fire_alpha5", 0.7, 14.0, 14),
        ("fire_alpha8", 0.9, 0.0, 15),
    ] {
        save(
            Pic::uv(500, 400, |u, v| {
                if name == "fire_alpha8" {
                    gray(smooth(0.35, 1.0, v))
                } else {
                    flame(u, v, width, tongues, seed)
                }
            }),
            name,
        );
    }
    save(
        Pic::uv(500, 400, |u, v| {
            let n = fbm(u, v, 4, 5, 21);
            let heat = (n * 1.4 - 0.25 + (1.0 - v) * 0.2).clamp(0.0, 1.0);
            [heat.sqrt(), heat * heat * 0.8, heat.powi(4) * 0.3]
        }),
        "fire_base",
    );
    save(
        Pic::uv(500, 400, |u, v| {
            let n = fbm(u, v, 5, 5, 22);
            gray(smooth(0.45, 0.85, n) * 0.85)
        }),
        "fire_dis4",
    );
    save(
        Pic::uv(500, 400, |u, v| {
            let n = fbm(u * 0.25, v, 8, 5, 23);
            gray(smooth(0.5, 0.9, n + 0.15 * (u * 90.0).sin()))
        }),
        "fire_dis5",
    );

    // tiled noise and organic surfaces (all seamless)
    save(
        Pic::uv(256, 256, |u, v| {
            let h = |u: f32, v: f32| {
                let (d1, _) = cells(u, v, 7, 31);
                (1.0 - d1).powi(3)
            };
            let l = relief(h, u, v, 0.004);
            mix([0.25, 0.1, 0.35], [0.85, 0.6, 1.0], l * 0.9 + h(u, v) * 0.2)
        }),
        "Image415",
    );
    save(
        Pic::uv(256, 256, |u, v| {
            let n = fbm(u, v, 3, 4, 41);
            let m = fbm(u, v, 4, 4, 42);
            hsv(n * 2.0, 0.75, 0.55 + 0.45 * m)
        }),
        "smalltiled_colors3",
    );
    save(
        Pic::uv(256, 256, |u, v| {
            let n = fbm(u, v, 3, 5, 43);
            let glow = smooth(0.45, 0.75, n);
            mix(
                mix(gray(0.0), [0.6, 0.15, 0.35], glow),
                [0.3, 0.45, 1.0],
                smooth(0.6, 0.85, n),
            )
        }),
        "smalltiled_electric_nebula",
    );
    save(
        Pic::uv(256, 256, |u, v| {
            let n = fbm(u, v, 8, 4, 44);
            let s = (n * 30.0).sin() * 0.5 + 0.5;
            mix(
                [0.15, 0.17, 0.12],
                [0.55, 0.55, 0.62],
                s * fbm(u, v, 4, 3, 45),
            )
        }),
        "smalltiled_ensign_meat",
    );
    save(
        Pic::uv(256, 256, |u, v| {
            let (d1, d2) = cells(u, v, 9, 46);
            let edge = smooth(0.0, 0.12, d2 - d1);
            mix(
                [0.05, 0.25, 0.05],
                mix([0.2, 0.6, 0.1], [0.95, 0.9, 0.3], 1.0 - d1),
                edge,
            )
        }),
        "smalltiled_lizard_scales",
    );
    save(
        Pic::uv(256, 256, |u, v| {
            let (d1, d2) = cells(u, v, 6, 51);
            let edge = smooth(0.0, 0.08, d2 - d1);
            let n = fbm(u, v, 8, 3, 52);
            mix(
                [0.2, 0.12, 0.05],
                mix([0.75, 0.55, 0.3], [0.95, 0.85, 0.55], n),
                edge,
            )
        }),
        "cells",
    );
    save(
        Pic::uv(512, 512, |u, v| {
            let h = |u: f32, v: f32| {
                let n = fbm(u, v, 6, 4, 61);
                1.0 - ((n - 0.5) * 9.0).sin().abs()
            };
            let l = relief(h, u, v, 0.002);
            mix([0.3, 0.33, 0.3], [0.85, 0.88, 0.9], l)
        }),
        "worms",
    );

    // things
    save(
        Pic::uv(256, 256, |u, v| {
            let (x, y) = ((u - 0.5) * 3.0, (0.55 - v) * 3.0);
            let f = (x * x + y * y - 1.0).powi(3) - x * x * y.powi(3);
            let glow = (-f.abs() * 25.0).exp() + 0.25 * (f < 0.0) as u8 as f32;
            mix([0.08, 0.0, 0.02], [1.0, 0.45, 0.2], glow)
        }),
        "heart",
    );
    save(
        Pic::uv(320, 240, |u, v| {
            let (x, y) = ((u - 0.5) * 4.0 / 3.0, v - 0.5);
            let r = (x * x + y * y).sqrt();
            if r > 0.42 {
                return gray(0.0);
            }
            let ball = (1.0 - r / 0.42).sqrt();
            let iris = smooth(0.15, 0.13, r);
            let pupil = smooth(0.065, 0.05, r);
            let fiber = 0.8 + 0.2 * (y.atan2(x) * 40.0).sin();
            let c = mix(
                gray(0.4 + 0.6 * ball),
                [0.15 * fiber, 0.5 * fiber, 0.85 * fiber],
                iris,
            );
            mix(c, gray(0.02), pupil)
        }),
        "eyeball",
    );
    save(
        Pic::uv(420, 330, |u, v| {
            let (wx, wy) = ((u * 5.0).fract(), (v * 4.0).fract());
            let window = wx > 0.15 && wx < 0.85 && wy > 0.2 && wy < 0.8;
            let lit = hash((u * 5.0) as i32, (v * 4.0) as i32, 91) > 0.5;
            if window {
                if lit {
                    [0.95, 0.85, 0.55]
                } else {
                    [0.15, 0.18, 0.25]
                }
            } else {
                mix([0.45, 0.45, 0.5], [0.7, 0.7, 0.72], fbm(u, v, 16, 3, 92))
            }
        }),
        "facade01",
    );
    save(
        Pic::uv(190, 200, |u, v| {
            let (x, y) = (u - 0.5, v - 0.55);
            let r = (x * x + y * y).sqrt();
            let a = y.atan2(x);
            let star = ((a * 2.5).cos().abs() * 0.18 - r).abs() < 0.012 || (r - 0.2).abs() < 0.01;
            let glow = smooth(0.4, 0.0, r);
            if star {
                [1.0, 0.55, 0.1]
            } else {
                [0.35 * glow, 0.06 * glow, 0.02]
            }
        }),
        "devboxb",
    );
    save(
        Pic::uv(256, 256, |u, v| {
            let (x, y) = (u - 0.5, v - 0.55);
            let head = smooth(0.22, 0.12, (x * x + (y + 0.12).powi(2)).sqrt());
            let body = smooth(0.3, 0.15, (x * x * 0.6 + (y - 0.35).powi(2)).sqrt());
            let light = mix(gray(1.0), [0.95, 0.9, 0.85], v);
            mix(light, [0.75, 0.55, 0.4], head.max(body) * 0.8)
        }),
        "kaite",
    );
    eprintln!("картинки — в {}", dir.display());
}
