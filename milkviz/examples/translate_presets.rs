//! Translates the warp and composite shaders of the presets in the given folders into
//! GLSL (see `milkviz::hlsl`) and counts what fails, by reason. With `--out <folder>`
//! every result is written there as `<n>_<warp|comp>.frag` (and `index.tsv`: file and
//! preset), to check with a GLSL compiler:
//!
//!   cargo run --release -p milkviz --example translate_presets -- <folder>... [--out dir] [--projectm]
//!
//! `--projectm`: as projectM's translator writes them (`hlsl::translate_as`).
//!   glslangValidator <dir>/*.frag   (in batches; it reads `#version 300 es`)

use milkviz::hlsl::{Stage, translate_as};
use milkviz::preset::Preset;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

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
    let projectm = args.iter().any(|a| a == "--projectm");
    args.retain(|a| a != "--projectm");
    let out = args.iter().position(|a| a == "--out").map(|i| {
        let v = args.get(i + 1).cloned().unwrap_or_default();
        args.drain(i..(i + 2).min(args.len()));
        PathBuf::from(v)
    });
    if args.is_empty() {
        eprintln!("использование: translate_presets <папка>... [--out папка]");
        std::process::exit(2);
    }
    let mut files = Vec::new();
    for a in &args {
        walk(Path::new(a), &mut files);
    }
    files.sort();
    if let Some(o) = &out {
        std::fs::create_dir_all(o).expect("папка для результатов");
    }
    let mut index = out
        .as_ref()
        .map(|o| std::fs::File::create(o.join("index.tsv")).expect("index.tsv"));
    let (mut ok, mut n) = (0, 0);
    let mut reasons: BTreeMap<String, (u32, String)> = BTreeMap::new();
    for f in &files {
        let Ok(bytes) = std::fs::read(f) else {
            continue;
        };
        let p = Preset::parse(&bytes);
        for (stage, text) in [(Stage::Warp, &p.warp), (Stage::Comp, &p.comp)] {
            if text.trim().is_empty() {
                continue;
            }
            n += 1;
            match translate_as(text, stage, projectm) {
                Ok(g) => {
                    ok += 1;
                    if let (Some(o), Some(ix)) = (&out, index.as_mut()) {
                        let name = format!(
                            "{n:05}_{}.frag",
                            if stage == Stage::Warp { "warp" } else { "comp" }
                        );
                        std::fs::write(o.join(&name), &g.text).expect("запись");
                        let _ = writeln!(ix, "{name}\t{}", f.display());
                    }
                }
                Err(e) => {
                    // the reason without names, to count alike ones together
                    let key: String = e.split('«').next().unwrap_or(&e).to_string();
                    let r = reasons.entry(key).or_insert((0, String::new()));
                    r.0 += 1;
                    if r.1.is_empty() {
                        r.1 = format!("{e} — {}", f.display());
                    }
                }
            }
        }
    }
    println!("шейдеров: {n}, переведено: {ok}, не переведено: {}", n - ok);
    let mut v: Vec<_> = reasons.into_iter().collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1.0));
    for (_, (c, example)) in v.iter().take(30) {
        println!("{c:6}  {example}");
    }
}
