//! Reads every `.milk` under the folders given and compiles all their equations: how
//! many presets read cleanly, how many have shaders (MilkDrop 2), and the first errors.
//!
//!   cargo run --release -p milkviz --example check_presets -- <folder>...

use milkviz::eel::{Scope, compile};
use milkviz::preset::Preset;
use std::path::{Path, PathBuf};

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(list) = std::fs::read_dir(dir) else {
        return;
    };
    for e in list.flatten() {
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
    let mut files = Vec::new();
    for d in std::env::args().skip(1) {
        walk(Path::new(&d), &mut files);
    }
    files.sort();
    let (mut ok, mut shaders, mut bad) = (0, 0, Vec::new());
    let mut programs = 0;
    for f in &files {
        let Ok(bytes) = std::fs::read(f) else {
            continue;
        };
        let p = Preset::parse(&bytes);
        if p.has_shaders() {
            shaders += 1;
        }
        let mut list = vec![
            ("per_frame_init", &p.per_frame_init),
            ("per_frame", &p.per_frame),
            ("per_pixel", &p.per_pixel),
        ];
        for w in &p.waves {
            list.extend([
                ("wave init", &w.init),
                ("wave per_frame", &w.per_frame),
                ("wave per_point", &w.per_point),
            ]);
        }
        for s in &p.shapes {
            list.extend([("shape init", &s.init), ("shape per_frame", &s.per_frame)]);
        }
        let mut fine = true;
        for (what, src) in list {
            if src.trim().is_empty() {
                continue;
            }
            programs += 1;
            if let Err(e) = compile(src, &mut Scope::new()) {
                if fine {
                    let near: String = src
                        .get(e.at.saturating_sub(30)..(e.at + 30).min(src.len()))
                        .unwrap_or("")
                        .to_owned();
                    bad.push(format!("{}: {what}: {e}: …{near}…", f.display()));
                }
                fine = false;
            }
        }
        if fine {
            ok += 1;
        }
    }
    println!(
        "пресетов {}, без ошибок {ok}, с шейдерами {shaders}, программ {programs}",
        files.len()
    );
    for b in bad.iter().take(25) {
        println!("  {b}");
    }
    if bad.len() > 25 {
        println!("  … ещё {}", bad.len() - 25);
    }
}
