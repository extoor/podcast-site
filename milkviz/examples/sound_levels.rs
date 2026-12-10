//! The sound levels of each frame — bass, mid, treb and their _att — on raw sound, the
//! way utils/milkviz-test.mjs feeds the engine (frame n: the 576 samples before n / 60 s),
//! for a check against a reference's levels (utils/milkviz-ref.sh).
//!
//!   cargo run --release -p milkviz --example sound_levels -- <sound.f32> <frames> [--projectm]
//!
//! `--projectm`: measured as in the projectM profile (`Sound::update`).
//! sound.f32 — 32-bit float stereo LRLR at 44.1 kHz. Prints `AUDIO <n> <dt> <bass> <mid>
//! <treb> <bass_att> <mid_att> <treb_att>` a line, n from 0.

use milkviz::sound::{SAMPLES, Sound};

fn main() {
    let mut args: Vec<String> = std::env::args().collect();
    let projectm = args.iter().any(|a| a == "--projectm");
    args.retain(|a| a != "--projectm");
    if args.len() < 3 {
        eprintln!("использование: sound_levels <звук.f32> <кадров> [--projectm]");
        std::process::exit(2);
    }
    let bytes = std::fs::read(&args[1]).unwrap_or_else(|e| {
        eprintln!("звук не прочитан: {e}");
        std::process::exit(1);
    });
    let frames: usize = args[2].parse().unwrap_or(0);
    let pcm: Vec<f32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect();
    let total = pcm.len() / 2;
    let left: Vec<f32> = pcm.iter().step_by(2).copied().collect();
    let right: Vec<f32> = pcm.iter().skip(1).step_by(2).copied().collect();
    let mut sound = Sound::default();
    for n in 0..frames {
        let t = n as f64 / 60.0;
        let end = ((t * 44100.0).round() as usize).clamp(SAMPLES, total);
        sound.update(
            &left[end - SAMPLES..end],
            &right[end - SAMPLES..end],
            n as u64,
            60.0,
            projectm,
        );
        let (i, a) = (sound.imm_rel, sound.avg_rel);
        println!(
            "AUDIO {n} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6}",
            1.0 / 60.0,
            i[0],
            i[1],
            i[2],
            a[0],
            a[1],
            a[2]
        );
    }
}
