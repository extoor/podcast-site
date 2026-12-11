//! The sound of each frame as the engine sees it, for a reference to draw with in place of
//! its own analysis (utils/milkviz-ref.sh, PM_SOUND_FRAMES): fed the way
//! utils/milkviz-test.mjs feeds the engine (frame n: the 576 samples before n / 60 s).
//!
//!   cargo run --release -p milkviz --example sound_frames -- <sound.f32> <frames> <out>
//!
//! sound.f32 — 32-bit float stereo LRLR at 44.1 kHz. Writes, for each frame from 0, 2183
//! little-endian f32: bass, mid, treb, bass_att, mid_att, treb_att, the treble's own level
//! (not relative), the aligned waveform left and right (all 576 samples each, ±128: the 480
//! drawn first), the spectrum left and right (512 each).

use milkviz::sound::{SAMPLES, Sound};
use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 {
        eprintln!("использование: sound_frames <звук.f32> <кадров> <файл>");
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
    let mut out = Vec::new();
    for n in 0..frames {
        let t = n as f64 / 60.0;
        let end = ((t * 44100.0).round() as usize).clamp(SAMPLES, total);
        sound.update(
            &left[end - SAMPLES..end],
            &right[end - SAMPLES..end],
            n as u64,
            60.0,
            false,
        );
        let (i, a) = (sound.imm_rel, sound.avg_rel);
        let levels = [i[0], i[1], i[2], a[0], a[1], a[2], sound.imm[2]];
        let data = levels
            .iter()
            .chain(&sound.wave[0])
            .chain(&sound.wave[1])
            .chain(&sound.spectrum[0])
            .chain(&sound.spectrum[1]);
        for x in data {
            out.extend_from_slice(&x.to_le_bytes());
        }
    }
    if let Err(e) = std::fs::File::create(&args[3]).and_then(|mut f| f.write_all(&out)) {
        eprintln!("файл не записан: {e}");
        std::process::exit(1);
    }
}
