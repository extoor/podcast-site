//! What is random in a MilkDrop 2 preset's shaders, as milkviz draws it on the test page
//! (seed 1), written for a reference renderer to take in place of its own random values
//! (utils/milkviz-ref.sh: PM_NOISE_DIR, PM_SHADER_RANDOMS): the noise textures and, frame by
//! frame, rand_frame, rand_preset and the rotation matrices — on raw sound, the way
//! utils/milkviz-test.mjs feeds the engine (frame n: the 576 samples before n / 60 s).
//!
//!   cargo run --release -p milkviz --example shader_randoms -- <preset.milk> <sound.f32> <frames> <file>
//!     a line a frame into the file, from 0: rand_frame (4), rand_preset (4), then rot_s1 …
//!     rot_rand4 of the warp shader, then rot_rand1 … rot_rand4 of the composite (12 each: an
//!     HLSL float4x3 row by row); a frame without shaders — empty
//!   cargo run --release -p milkviz --example shader_randoms -- --noise <folder>
//!     the noise textures (the same for every preset): `2d-<size>-<zoom>.bgra` and
//!     `3d-<size>-<zoom>.bgra`, as MilkDrop's A8R8G8B8 words, little-endian (B, G, R, A),
//!     rows as MilkDrop fills them

use milkviz::engine::{Engine, Options, Profile};
use milkviz::md2;
use milkviz::preset::Preset;
use milkviz::sound::SAMPLES;
use std::fmt::Write as _;

/// The page's seed (utils/milkviz-test.mjs) and how the page asks for noise `i` with it
/// (`mv_noise`: seed · 16 + i).
const SEED: u64 = 1;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let write = |path: &std::path::Path, data: &[u8]| {
        std::fs::write(path, data).unwrap_or_else(|e| {
            eprintln!("{} не записан: {e}", path.display());
            std::process::exit(1);
        })
    };
    if args.len() == 3 && args[1] == "--noise" {
        let dir = std::path::Path::new(&args[2]);
        std::fs::create_dir_all(dir).unwrap_or_else(|e| {
            eprintln!("{} не создана: {e}", dir.display());
            std::process::exit(1);
        });
        noise(dir, &write);
        return;
    }
    if args.len() < 5 {
        eprintln!(
            "использование: shader_randoms <пресет.milk> <звук.f32> <кадров> <файл> | --noise <папка>"
        );
        std::process::exit(2);
    }
    let read = |p: &str| {
        std::fs::read(p).unwrap_or_else(|e| {
            eprintln!("{p} не прочитан: {e}");
            std::process::exit(1);
        })
    };
    let preset = Preset::parse(&read(&args[1]));
    let bytes = read(&args[2]);
    let frames: usize = args[3].parse().unwrap_or(0);
    let pcm: Vec<f32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect();
    let total = pcm.len() / 2;
    let left: Vec<f32> = pcm.iter().step_by(2).copied().collect();
    let right: Vec<f32> = pcm.iter().skip(1).step_by(2).copied().collect();
    let opts = Options {
        width: 512,
        height: 512,
        mesh_x: 48,
        mesh_y: 48,
        profile: Profile::MilkDrop,
    };
    let mut engine = Engine::new(&preset, opts, SEED);
    let mut text = String::new();
    for n in 0..frames {
        let t = n as f64 / 60.0;
        let end = ((t * 44100.0).round() as usize).clamp(SAMPLES, total);
        let frame = engine.render(
            t,
            60.0,
            &left[end - SAMPLES..end],
            &right[end - SAMPLES..end],
        );
        if let Some(u) = &frame.uniforms {
            let all = u
                .rand_frame
                .iter()
                .chain(&u.rand_preset)
                .chain(u.rot.iter().flatten())
                .chain(u.rot_comp.iter().flatten());
            for (k, v) in all.enumerate() {
                // the shortest text that reads back as the same f32 (a fixed 9 decimals lost bits
                // of small values: rand_frame * 64 showed it)
                let _ = write!(text, "{}{v}", if k > 0 { " " } else { "" });
            }
        }
        text.push('\n');
    }
    write(std::path::Path::new(&args[4]), text.as_bytes());
}

fn noise(dir: &std::path::Path, write: &dyn Fn(&std::path::Path, &[u8])) {
    for (i, &(_, size, zoom, vol)) in md2::NOISE.iter().enumerate() {
        let seed = SEED * 16 + i as u64;
        let rgba = if vol {
            md2::noise_3d(size, zoom, seed)
        } else {
            md2::noise_2d(size, zoom, seed)
        };
        let bgra: Vec<u8> = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[2], p[1], p[0], p[3]])
            .collect();
        let name = format!("{}-{size}-{zoom}.bgra", if vol { "3d" } else { "2d" });
        write(&dir.join(name), &bgra);
    }
}
