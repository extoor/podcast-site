//! Runs the presets in the given folders for a while on a made-up sound: none may panic,
//! and how long a frame takes (the equations, without drawing) is printed — the slowest
//! presets too, they decide whether the panel keeps up — with the memory the run took.
//! In batches (the presets sorted by path): run a few hundred at a time, gently.
//!
//!   nice -n 19 cargo run --release -p milkviz --example run_presets -- <folder>...
//!       [--frames 60] [--skip 0] [--limit 200]

use milkviz::engine::{Engine, Options};
use milkviz::preset::Preset;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if p
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("milk"))
        {
            out.push(p);
        }
    }
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut opt = |name: &str, default: usize| -> usize {
        match args.iter().position(|a| a == name) {
            Some(i) => {
                let v = args
                    .get(i + 1)
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(default);
                args.drain(i..(i + 2).min(args.len()));
                v
            }
            None => default,
        }
    };
    let frames = opt("--frames", 60);
    let skip = opt("--skip", 0);
    let limit = opt("--limit", 200);
    if args.is_empty() {
        eprintln!("использование: run_presets <папка>... [--frames N]");
        std::process::exit(2);
    }
    let mut files = Vec::new();
    for a in &args {
        walk(Path::new(a), &mut files);
    }
    files.sort();
    let all = files.len();
    let files: Vec<PathBuf> = files.into_iter().skip(skip).take(limit).collect();
    let mut times: Vec<(f64, PathBuf)> = Vec::new();
    let mut panics = 0;
    let total = Instant::now();
    for f in &files {
        let Ok(bytes) = std::fs::read(f) else {
            continue;
        };
        let preset = Preset::parse(&bytes);
        let r = std::panic::catch_unwind(|| {
            let mut e = Engine::new(&preset, Options::default(), 7);
            let start = Instant::now();
            for n in 0..frames {
                let t = n as f32 / 60.0;
                // a beat every half second over a tone
                let beat = if n % 30 < 4 { 1.0 } else { 0.3 };
                let l: Vec<f32> = (0..576)
                    .map(|i| beat * (i as f32 * 0.05 + t * 9.0).sin() * 0.7)
                    .collect();
                let r: Vec<f32> = (0..576)
                    .map(|i| beat * (i as f32 * 0.21 + t * 5.0).cos() * 0.5)
                    .collect();
                e.render(t as f64, 60.0, &l, &r);
            }
            start.elapsed().as_secs_f64() / frames as f64
        });
        match r {
            Ok(t) => times.push((t, f.clone())),
            Err(_) => {
                panics += 1;
                eprintln!("паника: {}", f.display());
            }
        }
    }
    times.sort_by(|a, b| b.0.total_cmp(&a.0));
    let n = times.len().max(1);
    let mean = times.iter().map(|t| t.0).sum::<f64>() / n as f64;
    let median = times.get(n / 2).map_or(0.0, |t| t.0);
    let p99 = times.get(n / 100).map_or(0.0, |t| t.0);
    // the most memory the process took (Linux)
    let peak = std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmHWM:"))
                .map(|l| l[6..].trim().to_string())
        })
        .unwrap_or_default();
    println!(
        "пресеты {}–{} из {all}, паник: {panics}, кадр: среднее {:.2} мс, медиана {:.2} мс, 1% худших от {:.2} мс; всего {:.0} с, память до {peak}",
        skip + 1,
        skip + files.len(),
        mean * 1e3,
        median * 1e3,
        p99 * 1e3,
        total.elapsed().as_secs_f64()
    );
    println!("самые медленные:");
    for (t, f) in times.iter().take(10) {
        println!("  {:7.2} мс  {}", t * 1e3, f.display());
    }
}
