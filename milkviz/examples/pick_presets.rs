//! Picks the starter set of presets from the two packs and prints it, one preset a line as
//! `<pack>/<path in it>`, a tab and its version (1, or 2: it has MilkDrop 2 shaders, so a
//! player can show only one kind): first our own (`presets/quasar/`, as `quasar/…`), then
//! MilkDrop's own presets rated 4 or 5, and from every subcategory
//! of "Cream of the Crop" a few different ones (variants of one preset — `… 2`, `… nz+`,
//! `… mix` — count once), spread over the subcategory. Presets whose equations don't
//! all read are left out, and those showing a brand (`Preset::branded`, or one in the
//! file's name), the subcategory "! Transition" (fades to black, made to go between two
//! presets), those of `milkviz/presets/excluded.txt` (they draw nothing worth
//! showing; a line each, `<start>*` for all that start so, `#` a comment) and those whose
//! name has `#`, `?`, `%`, `;` or `\` (the site's ingress refuses them encoded in a path).
//! Those of `milkviz/presets/flashing.txt` (the same lines) stay, with a third column
//! `flash`: they flash the whole picture several times a second (a danger to people with
//! photosensitive epilepsy, utils/milkviz-flicker.mjs finds them), and the plugin shows them
//! only when asked for all presets. The same packs give the same list.
//!
//!   cargo run --release -p milkviz --example pick_presets -- <original> <cream> [per subcategory]

use milkviz::eel::{Scope, compile};
use milkviz::preset::Preset;
use std::collections::{BTreeMap, BTreeSet};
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

fn read(path: &Path) -> Option<Preset> {
    let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
    if milkviz::preset::BRANDS.iter().any(|b| name.contains(b)) {
        return None;
    }
    let p = Preset::parse(&std::fs::read(path).ok()?);
    if p.branded() {
        return None;
    }
    let mut programs = vec![&p.per_frame_init, &p.per_frame, &p.per_pixel];
    for w in &p.waves {
        programs.extend([&w.init, &w.per_frame, &w.per_point]);
    }
    for s in &p.shapes {
        programs.extend([&s.init, &s.per_frame]);
    }
    programs
        .iter()
        .all(|src| compile(src, &mut Scope::new()).is_ok())
        .then_some(p)
}

/// The name without what makes variants of one preset: numbers, punctuation and the
/// usual suffixes.
fn stem(path: &Path) -> String {
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let words: Vec<String> = name
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty())
        .filter(|w| {
            !matches!(
                *w,
                "nz" | "mix"
                    | "remix"
                    | "edit"
                    | "ii"
                    | "iii"
                    | "iv"
                    | "v"
                    | "b"
                    | "c"
                    | "d"
                    | "xfr"
                    | "fix"
                    | "wp"
                    | "mashup"
                    | "mash"
                    | "up"
                    | "ft"
                    | "and"
            )
        })
        .map(str::to_owned)
        .collect();
    words.join(" ")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(original), Some(cream)) = (args.first(), args.get(1)) else {
        eprintln!("нужно: <original> <cream> [сколько из подкатегории]");
        std::process::exit(2);
    };
    let per: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(4);
    // a line each: a preset, or `<start>*` for every preset whose name starts so
    let names = |file: &str| -> Vec<String> {
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(file))
            .unwrap_or_default()
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(String::from)
            .collect()
    };
    let listed = |list: &[String], name: &str| {
        list.iter().any(|e| match e.strip_suffix('*') {
            Some(start) => name.starts_with(start),
            None => e == name,
        })
    };
    let (excluded, flashing) = (names("presets/excluded.txt"), names("presets/flashing.txt"));
    // also names the site can't serve: `#`, `?`, `%`, `;` or `\` encoded in a path are refused
    // by the ingress in front of it (400), so such a preset could never load
    let excluded =
        |name: &str| name.contains(['#', '?', '%', ';', '\\']) || listed(&excluded, name);
    // `<pack>/<path>` and the preset's version
    let mut out: Vec<(String, u32)> = Vec::new();
    let version = |p: &Preset| if p.has_shaders() { 2 } else { 1 };

    // our own presets first (`quasar/`, made by presets/quasar/cubes.py), as they are
    let own = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/presets/quasar"));
    let mut files = Vec::new();
    walk(own, &mut files);
    files.sort();
    for f in &files {
        if let Some(p) = read(f) {
            let name = format!("quasar/{}", f.strip_prefix(own).unwrap_or(f).display());
            out.push((name, version(&p)));
        }
    }
    let ours = out.len();

    let mut files = Vec::new();
    walk(Path::new(original), &mut files);
    files.sort();
    for f in &files {
        let name = format!(
            "original/{}",
            f.strip_prefix(original).unwrap_or(f).display()
        );
        if excluded(&name) {
            continue;
        }
        if let Some(p) = read(f).filter(|p| p.value("frating", 0.0) >= 4.0) {
            out.push((name, version(&p)));
        }
    }
    let from_original = out.len() - ours;

    let mut files = Vec::new();
    walk(Path::new(cream), &mut files);
    // by subcategory: the folder a preset is in
    let mut groups: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
    for f in files {
        groups
            .entry(f.parent().map(Path::to_path_buf).unwrap_or_default())
            .or_default()
            .push(f);
    }
    for (dir, mut list) in groups {
        // "! Transition": presets made to take the picture to black between two others
        if dir
            .components()
            .any(|c| c.as_os_str().to_string_lossy().starts_with("! Transition"))
        {
            continue;
        }
        list.sort();
        // one of each stem, in order, then spread evenly over them
        let mut seen = BTreeSet::new();
        let distinct: Vec<&PathBuf> = list.iter().filter(|f| seen.insert(stem(f))).collect();
        let mut taken = 0;
        let n = distinct.len();
        for k in 0..n {
            if taken == per {
                break;
            }
            // evenly: the k-th of `per` points over the list, then the rest in order
            let i = if k < per { (k * n) / per.min(n) } else { k };
            let Some(f) = distinct.get(i) else { continue };
            let name = format!("cream/{}", f.strip_prefix(cream).unwrap_or(f).display());
            if let Some(p) = read(f).filter(|_| !excluded(&name)) {
                out.push((name, version(&p)));
                taken += 1;
            }
        }
    }
    out.dedup();
    let mut flash = 0;
    for (name, v) in &out {
        if listed(&flashing, name) {
            println!("{name}\t{v}\tflash");
            flash += 1;
        } else {
            println!("{name}\t{v}");
        }
    }
    eprintln!(
        "выбрано {}: своих {ours}, оригинальных {from_original}, из Cream of the Crop {}; мигающих {flash}",
        out.len(),
        out.len() - ours - from_original
    );
}
