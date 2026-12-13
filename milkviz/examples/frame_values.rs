//! The per-frame values of a preset after each frame's equations — zoom, q1, wave_mode, any
//! variable by name — on raw sound, the way utils/milkviz-test.mjs feeds the engine (frame
//! n: the 576 samples before n / 60 s), for a check against a reference's values
//! (utils/milkviz-ref.sh, PM_VALUES_LOG).
//!
//!   cargo run --release -p milkviz --example frame_values -- <preset.milk> <sound.f32> <frames> <names> [--projectm]
//!
//! `--projectm`: the projectM profile ([`Profile`]).
//! sound.f32 — 32-bit float stereo LRLR at 44.1 kHz; names — comma-separated. Prints
//! `VALUES <n> <value> …` a line, n from 0; a name the preset does not know prints nan.

use milkviz::engine::{Engine, Options, Profile};
use milkviz::preset::Preset;
use milkviz::sound::SAMPLES;

fn main() {
    let mut args: Vec<String> = std::env::args().collect();
    let projectm = args.iter().any(|a| a == "--projectm");
    args.retain(|a| a != "--projectm");
    if args.len() < 5 {
        eprintln!(
            "использование: frame_values <пресет.milk> <звук.f32> <кадров> <имена,через,запятую>"
        );
        std::process::exit(2);
    }
    let read = |p: &str| {
        std::fs::read(p).unwrap_or_else(|e| {
            eprintln!("{p} не прочитан: {e}");
            std::process::exit(1);
        })
    };
    let preset = Preset::parse_as(&read(&args[1]), projectm);
    let bytes = read(&args[2]);
    let frames: usize = args[3].parse().unwrap_or(0);
    let names: Vec<&str> = args[4].split(',').collect();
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
        profile: if projectm {
            Profile::ProjectM
        } else {
            Profile::MilkDrop
        },
    };
    let mut engine = Engine::new(&preset, opts, 1);
    for n in 0..frames {
        let t = n as f64 / 60.0;
        let end = ((t * 44100.0).round() as usize).clamp(SAMPLES, total);
        engine.render(
            t,
            60.0,
            &left[end - SAMPLES..end],
            &right[end - SAMPLES..end],
        );
        let values: Vec<String> = names
            .iter()
            .map(|k| format!("{:.8e}", engine.value(k).unwrap_or(f64::NAN)))
            .collect();
        println!("VALUES {n} {}", values.join(" "));
    }
}
