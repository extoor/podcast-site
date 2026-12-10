//! Prints the presets in the given folders that show a brand (`Preset::branded`, or one
//! of `preset::BRANDS` in the file's name), one path a line: what the preset archives
//! leave out (`utils/milkviz-presets.sh`).
//!
//!   cargo run --release -p milkviz --example branded_presets -- <folder>...

use milkviz::preset::{BRANDS, Preset};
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
    let mut files = Vec::new();
    for a in std::env::args().skip(1) {
        walk(Path::new(&a), &mut files);
    }
    files.sort();
    for f in files {
        let name = f
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let branded = BRANDS.iter().any(|b| name.contains(b))
            || std::fs::read(&f).is_ok_and(|b| Preset::parse(&b).branded());
        if branded {
            println!("{}", f.display());
        }
    }
}
