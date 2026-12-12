//! A `.milk` preset file read into its parts: numeric values, equations and shaders.
//!
//! The file is text (`[preset00]`, then `key=value` lines), the same for both versions:
//! MilkDrop 1 presets have values and equations; MilkDrop 2 presets (version 200 and
//! later) add two pixel shaders, `warp` and `comp`, each line of them written as
//! `warp_N=` + a backtick + the text. Equations are lines `per_frame_N=`,
//! `per_frame_init_N=`, `per_pixel_N=`, and for the four custom waves and four custom
//! shapes `wave_K_init N`, `wave_K_per_frameN`, `wave_K_per_pointN`, `shape_K_initN`,
//! `shape_K_per_frameN` (with or without `_` before N); their values are
//! `wavecode_K_<name>` and `shapecode_K_<name>`. Lines of one program are joined in the
//! order of their numbers. Keys ignore case; lines that are none of these are skipped.

use std::collections::BTreeMap;

/// The custom waves and shapes a preset may have.
pub const CUSTOM: usize = 4;

/// One custom wave or shape: its values and its programs.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Custom {
    /// `wavecode_K_<name>` / `shapecode_K_<name>`, by `<name>` (lower case).
    pub values: BTreeMap<String, f64>,
    pub init: String,
    pub per_frame: String,
    /// Per point of a wave; shapes have none.
    pub per_point: String,
}

impl Custom {
    pub fn enabled(&self) -> bool {
        self.values.get("enabled").is_some_and(|v| *v != 0.0)
    }
}

/// A preset as its file has it.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Preset {
    /// The base values (`zoom`, `fdecay`, `nwavemode`, …), by key in lower case.
    pub values: BTreeMap<String, f64>,
    pub per_frame_init: String,
    pub per_frame: String,
    pub per_pixel: String,
    pub waves: [Custom; CUSTOM],
    pub shapes: [Custom; CUSTOM],
    /// The warp shader (MilkDrop 2), empty when there is none.
    pub warp: String,
    /// The composite shader (MilkDrop 2), empty when there is none.
    pub comp: String,
}

/// Brand names a preset must not show: its file is left out of what the site gives
/// (see [`Preset::branded`]).
pub const BRANDS: [&str; 2] = ["winamp", "nullsoft"];

impl Preset {
    /// Whether the preset shows a brand: a texture named after one in its shaders
    /// (`sampler_winamp_woofer`). Comments that mention one are not shown and don't count.
    pub fn branded(&self) -> bool {
        [&self.warp, &self.comp].iter().any(|src| {
            let low = src.to_ascii_lowercase();
            low.match_indices("sampler_").any(|(i, _)| {
                let name: String = low[i + 8..]
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                BRANDS.iter().any(|b| name.contains(b))
            })
        })
    }

    /// A value, or `default` when the file doesn't have it.
    pub fn value(&self, key: &str, default: f64) -> f64 {
        self.values.get(key).copied().unwrap_or(default)
    }

    /// `MILKDROP_PRESET_VERSION`: 100 for files that don't say (MilkDrop 1).
    pub fn version(&self) -> u32 {
        self.value("milkdrop_preset_version", 100.0) as u32
    }

    /// The shader models of the warp and the composite pass (0: none, MilkDrop 1), as
    /// `CState::Import` reads them: none before version 200, `PSVERSION` for both at 200,
    /// then `PSVERSION_WARP` and `PSVERSION_COMP`; a version 2 file that doesn't say — 2
    /// (it runs the shaders MilkDrop writes for it, even without shader text).
    pub fn shader_versions(&self) -> (u32, u32) {
        match self.version() {
            ..200 => (0, 0),
            200 => {
                let v = self.value("psversion", 2.0) as u32;
                (v, v)
            }
            _ => (
                self.value("psversion_warp", 2.0) as u32,
                self.value("psversion_comp", 2.0) as u32,
            ),
        }
    }

    /// The shader model the preset wants for its shaders (0: none, MilkDrop 1).
    pub fn shader_version(&self) -> u32 {
        let (warp, comp) = self.shader_versions();
        warp.max(comp)
    }

    /// Whether it needs the shaders of MilkDrop 2 to look as meant.
    pub fn has_shaders(&self) -> bool {
        self.shader_version() > 0 && (!self.warp.trim().is_empty() || !self.comp.trim().is_empty())
    }

    /// Reads a preset file. Never fails: a file of other text is a preset with nothing in
    /// it (the engine then plays the defaults); bytes that are not UTF-8 are read as
    /// Windows-1252, as the files were written on Windows.
    pub fn parse(bytes: &[u8]) -> Preset {
        Preset::parse_as(bytes, false)
    }

    /// [`Preset::parse`], or, with `projectm`, as projectM reads a file: a name ends at the
    /// first space or `=` (`per_frame_8 ` is an empty line of the program; `zoom =1` gives
    /// `zoom` the text `=1`, not a number), and a line starting with either is skipped.
    pub fn parse_as(bytes: &[u8], projectm: bool) -> Preset {
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        let text: String = match std::str::from_utf8(bytes) {
            Ok(s) => s.to_owned(),
            Err(_) => bytes.iter().map(|&b| cp1252(b)).collect(),
        };
        let mut p = Preset::default();
        // (program, number) → line; joined in number order at the end
        let mut lines: BTreeMap<(Prog, u32), String> = BTreeMap::new();
        // a name given twice: the first counts, as MilkDrop finds a line by its name from the
        // top of the file (unless the line after the last one read has it) — some files
        // carry a shape's block twice, enabled, then disabled
        for raw in text.lines() {
            let line = raw;
            let split = if projectm {
                match line.find([' ', '=']) {
                    Some(0) | None => None,
                    Some(i) => Some((&line[..i], &line[i + 1..])),
                }
            } else {
                line.split_once('=')
            };
            let Some((key, value)) = split else {
                continue;
            };
            let raw = key.trim();
            let key = raw.to_ascii_lowercase();
            if key.is_empty() || !as_milkdrop_spells(raw, &key) {
                continue;
            }
            if let Some((prog, n)) = program(&key) {
                let value = match prog {
                    // shader lines start with a backtick that is not part of the text
                    Prog::Warp | Prog::Comp => value.strip_prefix('`').unwrap_or(value),
                    _ => value,
                };
                lines
                    .entry((prog, n))
                    .or_insert_with(|| value.trim_end_matches('\r').to_owned());
                continue;
            }
            let Some(v) = number(value) else { continue };
            if let Some((k, name)) = custom_value(&key, "wavecode_") {
                p.waves[k].values.entry(name).or_insert(v);
            } else if let Some((k, name)) = custom_value(&key, "shapecode_") {
                p.shapes[k].values.entry(name).or_insert(v);
            } else {
                p.values.entry(key).or_insert(v);
            }
        }
        // a program's lines from 1 on, up to the first number missing: MilkDrop asks for
        // them one by one (ReadCode)
        let mut next: Option<(Prog, u32)> = None;
        lines.retain(|&(prog, n), _| {
            let take = n == 1 || next == Some((prog, n));
            if take {
                next = Some((prog, n + 1));
            }
            take
        });
        for ((prog, _), line) in lines {
            let (target, sep) = match prog {
                Prog::FrameInit => (&mut p.per_frame_init, ' '),
                Prog::Frame => (&mut p.per_frame, ' '),
                Prog::Pixel => (&mut p.per_pixel, ' '),
                Prog::WaveInit(k) => (&mut p.waves[k].init, ' '),
                Prog::WaveFrame(k) => (&mut p.waves[k].per_frame, ' '),
                Prog::WavePoint(k) => (&mut p.waves[k].per_point, ' '),
                Prog::ShapeInit(k) => (&mut p.shapes[k].init, ' '),
                Prog::ShapeFrame(k) => (&mut p.shapes[k].per_frame, ' '),
                Prog::Warp => (&mut p.warp, '\n'),
                Prog::Comp => (&mut p.comp, '\n'),
            };
            if !target.is_empty() {
                target.push(sep);
            }
            // an equation line ending in a `//` comment must not swallow the next line
            target.push_str(&line);
            if sep == ' ' && line.contains("//") {
                target.push('\n');
            }
        }
        p
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Prog {
    FrameInit,
    Frame,
    Pixel,
    WaveInit(usize),
    WaveFrame(usize),
    WavePoint(usize),
    ShapeInit(usize),
    ShapeFrame(usize),
    Warp,
    Comp,
}

/// `per_frame_12` → (Frame, 12) and the like.
fn program(key: &str) -> Option<(Prog, u32)> {
    let tail = |rest: &str| -> Option<u32> { rest.trim_start_matches('_').parse().ok() };
    for (prefix, prog) in [
        ("per_frame_init_", Prog::FrameInit),
        ("per_frame_", Prog::Frame),
        ("per_pixel_", Prog::Pixel),
        ("warp_", Prog::Warp),
        ("comp_", Prog::Comp),
    ] {
        if let Some(rest) = key.strip_prefix(prefix) {
            return tail(rest).map(|n| (prog, n));
        }
    }
    for (prefix, kinds) in [
        (
            "wave_",
            [("init", 0), ("per_frame", 1), ("per_point", 2)].as_slice(),
        ),
        ("shape_", [("init", 3), ("per_frame", 4)].as_slice()),
    ] {
        let Some(rest) = key.strip_prefix(prefix) else {
            continue;
        };
        let (k, rest) = rest.split_once('_')?;
        let k: usize = k.parse().ok().filter(|k| *k < CUSTOM)?;
        for (name, kind) in kinds {
            if let Some(n) = rest.strip_prefix(name).and_then(tail) {
                let prog = match kind {
                    0 => Prog::WaveInit(k),
                    1 => Prog::WaveFrame(k),
                    2 => Prog::WavePoint(k),
                    3 => Prog::ShapeInit(k),
                    _ => Prog::ShapeFrame(k),
                };
                return Some((prog, n));
            }
        }
        return None;
    }
    None
}

/// `wavecode_2_bspectrum` → (2, "bspectrum").
fn custom_value(key: &str, prefix: &str) -> Option<(usize, String)> {
    let (k, name) = key.strip_prefix(prefix)?.split_once('_')?;
    let k: usize = k.parse().ok().filter(|k| *k < CUSTOM)?;
    Some((k, name.to_owned()))
}

/// The names MilkDrop reads as it writes them (`state.cpp`): it finds a line by its name
/// with `strcmp`, so another spelling of one (`fwarpScale`) is not read.
const SPELLINGS: [&str; 78] = [
    "MILKDROP_PRESET_VERSION",
    "PSVERSION",
    "PSVERSION_COMP",
    "PSVERSION_WARP",
    "fRating",
    "fGammaAdj",
    "fDecay",
    "fVideoEchoZoom",
    "fVideoEchoAlpha",
    "nVideoEchoOrientation",
    "nWaveMode",
    "bAdditiveWaves",
    "bWaveDots",
    "bWaveThick",
    "bModWaveAlphaByVolume",
    "bMaximizeWaveColor",
    "bTexWrap",
    "bDarkenCenter",
    "bRedBlueStereo",
    "bBrighten",
    "bDarken",
    "bSolarize",
    "bInvert",
    "fWaveAlpha",
    "fWaveScale",
    "fWaveSmoothing",
    "fWaveParam",
    "fModWaveAlphaStart",
    "fModWaveAlphaEnd",
    "fWarpAnimSpeed",
    "fWarpScale",
    "fZoomExponent",
    "fShader",
    "zoom",
    "rot",
    "cx",
    "cy",
    "dx",
    "dy",
    "warp",
    "sx",
    "sy",
    "wave_r",
    "wave_g",
    "wave_b",
    "wave_x",
    "wave_y",
    "ob_size",
    "ob_r",
    "ob_g",
    "ob_b",
    "ob_a",
    "ib_size",
    "ib_r",
    "ib_g",
    "ib_b",
    "ib_a",
    "nMotionVectorsX",
    "nMotionVectorsY",
    "mv_dx",
    "mv_dy",
    "mv_l",
    "mv_r",
    "mv_g",
    "mv_b",
    "mv_a",
    "b1n",
    "b2n",
    "b3n",
    "b1x",
    "b2x",
    "b3x",
    "b1ed",
    "bMotionVectorsOn",
    "bAdditive",
    "bSpectrum",
    "bUseDots",
    "bDrawThick",
];
/// The names of a custom wave's or shape's values after `wavecode_<n>_`, `shapecode_<n>_`.
const CUSTOM_SPELLINGS: [&str; 6] = [
    "bSpectrum",
    "bUseDots",
    "bDrawThick",
    "bAdditive",
    "thickOutline",
    "num_inst",
];

/// Whether `raw` (`key` lowercased) is spelled as MilkDrop asks for it: a name it knows only
/// in its spelling, a program's lines only in lower case.
fn as_milkdrop_spells(raw: &str, key: &str) -> bool {
    if program(key).is_some() {
        return raw == key;
    }
    let known = |name: &str, list: &[&str]| -> bool {
        list.iter()
            .find(|s| s.eq_ignore_ascii_case(name))
            .is_none_or(|s| *s == name)
    };
    for prefix in ["wavecode_", "shapecode_"] {
        if key.starts_with(prefix) {
            let Some((_, name)) = raw[prefix.len()..].split_once('_') else {
                return false;
            };
            return raw.starts_with(prefix)
                && if CUSTOM_SPELLINGS
                    .iter()
                    .any(|s| s.eq_ignore_ascii_case(name))
                {
                    known(name, &CUSTOM_SPELLINGS)
                } else {
                    name == name.to_ascii_lowercase()
                };
        }
    }
    known(raw, &SPELLINGS)
}

/// A value as the files write it: a number, maybe with junk after it (`1.000000 `).
fn number(s: &str) -> Option<f64> {
    let s = s.trim();
    if let Ok(v) = s.parse::<f64>() {
        return v.is_finite().then_some(v);
    }
    let end = s
        .char_indices()
        .find(|&(i, c)| {
            !(c.is_ascii_digit()
                || c == '.'
                || ((c == '-' || c == '+') && i == 0)
                || c == 'e'
                || c == 'E')
        })
        .map_or(s.len(), |(i, _)| i);
    s[..end].parse::<f64>().ok().filter(|v| v.is_finite())
}

/// A byte of Windows-1252 as a character (the printable range differs from Latin-1 only
/// in 0x80–0x9F).
fn cp1252(b: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    match b {
        0x80..=0x9f => HIGH[(b - 0x80) as usize],
        _ => b as char,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // a small preset written for the tests (no file of anyone's)
    const MD1: &str = "[preset00]\r\nfRating=3.000000\r\nfDecay=0.980000\r\nzoom=1.010000\r\n\
        nWaveMode=2\r\nwavecode_0_enabled=1\r\nwavecode_0_samples=512\r\n\
        shapecode_1_sides=5\r\nper_frame_2=rot = rot + 0.01*bass;\r\n\
        per_frame_1=zoom = zoom + 0.1*sin(time); // breathe\r\nper_pixel_1=dx = 0.01*rad;\r\n\
        per_frame_init_1=q1 = 0;\r\nwave_0_per_point1=x = sample; y = 0.5;\r\n\
        wave_0_per_frame1=r = 1;\r\nshape_1_per_frame1=ang = time;\r\n";

    #[test]
    fn a_brand_shown_but_not_one_mentioned() {
        let mut p = Preset::parse(MD1.as_bytes());
        assert!(!p.branded());
        p.comp = "// a skin from the winamp forums\nshader_body { ret = 0; }".into();
        assert!(!p.branded());
        p.warp = "sampler sampler_fw_Winamp_woofer;\nshader_body { ret = 0; }".into();
        assert!(p.branded());
    }

    #[test]
    fn a_name_given_twice_counts_once_as_first() {
        let p = Preset::parse(
            b"fDecay=0.9\nshapecode_3_enabled=1\nshapecode_3_sides=3\nshape_1_per_frame1=x=1;\n\
              shape_1_per_frame1=x=2;\nshapecode_3_enabled=0\nshapecode_3_sides=4\nfDecay=1\n",
        );
        assert_eq!(p.value("fdecay", 0.0), 0.9);
        assert!(p.shapes[3].enabled());
        assert_eq!(p.shapes[3].values["sides"], 3.0);
        assert_eq!(p.shapes[1].per_frame, "x=1;");
    }

    #[test]
    fn names_are_read_as_milkdrop_spells_them() {
        let p = Preset::parse(
            b"fwarpScale=2\nfWarpAnimSpeed=0.5\nwavecode_0_bspectrum=1\nwavecode_1_bSpectrum=1\n\
              shapecode_0_Sides=7\nPer_Frame_1=x=1;\nper_frame_1=x=2;\n",
        );
        assert_eq!(p.value("fwarpscale", 1.0), 1.0);
        assert_eq!(p.value("fwarpanimspeed", 1.0), 0.5);
        assert!(!p.waves[0].values.contains_key("bspectrum"));
        assert_eq!(p.waves[1].values["bspectrum"], 1.0);
        assert!(!p.shapes[0].values.contains_key("sides"));
        assert_eq!(p.per_frame, "x=2;");
    }

    #[test]
    fn a_program_ends_at_its_first_missing_line() {
        let p = Preset::parse(
            b"per_frame_1=a=1;\nper_frame_2=b=2;\nper_frame_4=c=3;\nper_pixel_2=d=4;\n",
        );
        assert_eq!(p.per_frame, "a=1; b=2;");
        assert_eq!(p.per_pixel, "");
    }

    #[test]
    fn reads_values_and_joins_programs_in_order() {
        let p = Preset::parse(MD1.as_bytes());
        assert_eq!(p.value("fdecay", 0.0), 0.98);
        assert_eq!(p.value("nwavemode", 0.0), 2.0);
        assert_eq!(p.value("nothing", 7.0), 7.0);
        assert_eq!(
            p.per_frame,
            "zoom = zoom + 0.1*sin(time); // breathe\n rot = rot + 0.01*bass;"
        );
        assert_eq!(p.per_pixel, "dx = 0.01*rad;");
        assert_eq!(p.per_frame_init, "q1 = 0;");
        assert!(p.waves[0].enabled());
        assert_eq!(p.waves[0].values["samples"], 512.0);
        assert_eq!(p.waves[0].per_point, "x = sample; y = 0.5;");
        assert_eq!(p.waves[0].per_frame, "r = 1;");
        assert_eq!(p.shapes[1].values["sides"], 5.0);
        assert_eq!(p.shapes[1].per_frame, "ang = time;");
        assert_eq!(p.version(), 100);
        assert!(!p.has_shaders());
    }

    #[test]
    fn shader_versions_as_milkdrop_reads_them() {
        let of = |t: &str| Preset::parse(t.as_bytes()).shader_versions();
        assert_eq!(of("PSVERSION=3\n"), (0, 0));
        assert_eq!(of("MILKDROP_PRESET_VERSION=200\nPSVERSION=3\n"), (3, 3));
        assert_eq!(of("MILKDROP_PRESET_VERSION=200\n"), (2, 2));
        assert_eq!(of("MILKDROP_PRESET_VERSION=201\n"), (2, 2));
        assert_eq!(of("MILKDROP_PRESET_VERSION=201\nPSVERSION=3\n"), (2, 2));
        assert_eq!(
            of("MILKDROP_PRESET_VERSION=201\nPSVERSION_COMP=0\n"),
            (2, 0)
        );
    }

    #[test]
    fn the_programs_compile() {
        let p = Preset::parse(MD1.as_bytes());
        let mut scope = crate::eel::Scope::new();
        for src in [
            &p.per_frame,
            &p.per_pixel,
            &p.per_frame_init,
            &p.waves[0].per_point,
        ] {
            crate::eel::compile(src, &mut scope).unwrap_or_else(|e| panic!("{src}: {e}"));
        }
    }

    #[test]
    fn reads_the_shaders_of_version_2() {
        let text = "MILKDROP_PRESET_VERSION=201\nPSVERSION=2\nPSVERSION_WARP=2\nPSVERSION_COMP=3\n\
            [preset00]\nwarp_1=`shader_body\nwarp_2=`{\nwarp_3=`  ret = tex2D(sampler_main, uv).xyz;\n\
            warp_4=`}\ncomp_1=`shader_body { ret = 1; }\n";
        let p = Preset::parse(text.as_bytes());
        assert_eq!(p.version(), 201);
        assert_eq!(p.shader_version(), 3);
        assert!(p.has_shaders());
        assert_eq!(
            p.warp,
            "shader_body\n{\n  ret = tex2D(sampler_main, uv).xyz;\n}"
        );
        assert_eq!(p.comp, "shader_body { ret = 1; }");
    }

    #[test]
    fn odd_files() {
        let p = Preset::parse(b"not a preset at all\n=\nzoom=abc\nzoom2=1.5junk\n");
        assert_eq!(p.values.len(), 1);
        assert_eq!(p.value("zoom2", 0.0), 1.5);
        // Windows-1252, a BOM; a name in another case is not MilkDrop's
        let p = Preset::parse(b"\xef\xbb\xbfZOOM=2\nzoom=3\nper_frame_1=a = 1; // caf\xe9\n");
        assert_eq!(p.value("zoom", 0.0), 3.0);
        assert!(p.per_frame.contains("café"));
        // a wave or shape past the four is not one
        let p = Preset::parse(b"wavecode_7_enabled=1\nwave_9_per_frame1=r=1;\n");
        assert!(
            p.waves
                .iter()
                .all(|w| !w.enabled() && w.per_frame.is_empty())
        );
    }
}
