//! Tracker modules (MOD, XM, S3M, IT) and AY music (PT3, TurboSound too): what the
//! catalog needs from one.
//!
//! Modules are small, so the file is read whole (unlike MP3, where only the head is).
//! The data model is xmrs's, the one the player's engine (audiocore, xmrsplayer) plays,
//! so the duration here is the one the player shows.

use crate::catalog::ModuleInfo;
use xmrs::prelude::Module;
use xmrs::tracker::format::ModuleFormat;

/// Larger files are not taken for modules (the largest IT/XM files are a few tens of MB).
pub const MAX_SIZE: u64 = 64 << 20;

/// Extensions of the module formats (lowercase).
pub const EXT: &[&str] = &[
    "mod", "xm", "s3m", "it", "pt3", "ts", "pt2", "stc", "stp", "st3", "pt1", "sqt", "asc", "psg",
    "ay", "ym", "vtx", "ayc", "st1", "as0", "tfc", "saa",
];

/// ZX Spectrum music among them (AY — and the AY's dumps of other machines: YM of the
/// Atari ST, AYC of the Amstrad CPC —, TurboFM's TFC, and the SAM Coupé's E-Tracker on
/// the SAA1099): the site's ZX section.
/// (`.ts`: PT3 TurboSound files are often named so.)
pub const ZX_EXT: &[&str] = &[
    "pt3", "ts", "pt2", "stc", "stp", "st3", "pt1", "sqt", "asc", "psg", "ay", "ym", "vtx", "ayc",
    "st1", "as0", "tfc", "saa",
];

pub fn is_zx(name: &str) -> bool {
    std::path::Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ZX_EXT.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

pub fn is_module(name: &str) -> bool {
    std::path::Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXT.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// What a module says about itself.
pub struct Probe {
    /// The song name from the module's header (may be empty or junk).
    pub name: String,
    /// Its author, where the format has one (PT3).
    pub author: Option<String>,
    pub duration_secs: Option<u64>,
    pub info: ModuleInfo,
}

/// Reads a module from its bytes (`name`: the file's, whose extension tells the AY
/// formats that don't say what they are); `None` if it is not one the player can play.
pub fn probe(bytes: &[u8], name: &str) -> Option<Probe> {
    if let Some(p) = pt3(bytes).or_else(|| tfc(bytes)) {
        return Some(p);
    }
    let ext = std::path::Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    if ext.eq_ignore_ascii_case("saa") || audiocore::etracker::signed(bytes) {
        return etracker(bytes);
    }
    if let Some(f) = audiocore::ay::Format::from_extension(ext)
        && f != audiocore::ay::Format::Pt3
    {
        return ay(bytes, f);
    }
    let module = Module::load(bytes).ok()?;
    let format = match module.origin {
        Some(ModuleFormat::Mod) => "MOD",
        Some(ModuleFormat::Xm) => "XM",
        Some(ModuleFormat::S3m) => "S3M",
        Some(ModuleFormat::It) => "IT",
        _ => return None,
    };
    // The first song (the player plays that one): its rows at their own speed and
    // tempo, as xmrsplayer's `duration_seconds` sums them.
    let secs: f64 = module
        .timeline_map
        .entries
        .iter()
        .filter(|e| e.song == 0)
        .map(|e| f64::from(e.speed_at_row) * 2.5 / f64::from(e.bpm_at_row.max(1)))
        .sum();
    Some(Probe {
        name: module.name.clone(),
        author: None,
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a few hours at most
        duration_secs: (secs >= 0.5).then(|| secs.round() as u64),
        info: ModuleInfo {
            format: format.to_owned(),
            channels: u32::try_from(module.get_num_channels()).unwrap_or(u32::MAX),
        },
    })
}

/// AY music: a PT3 module (two in one with TurboSound), its length as the player plays
/// it on its default machine (the Spectrum 128).
fn pt3(bytes: &[u8]) -> Option<Probe> {
    use audiocore::ay::Machine;
    let pt3 = audiocore::pt3::Pt3::parse(bytes)?;
    let (name, author) = audiocore::pt3::Pt3::title_author(bytes);
    #[allow(clippy::cast_precision_loss)] // hours at most
    let secs = pt3.frames() as f64 / Machine::default().frame_rate();
    let chips = pt3.songs.len();
    Some(Probe {
        name,
        author: Some(author).filter(|a| !a.is_empty()),
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a few hours at most
        duration_secs: (secs >= 0.5).then(|| secs.round() as u64),
        info: ModuleInfo {
            format: if chips > 1 { "PT3 TS" } else { "PT3" }.to_owned(),
            channels: u32::try_from(3 * chips).unwrap_or(3),
        },
    })
}

/// TurboFM music (TFC: two YM2203, six FM channels): name and author from its header,
/// the length of one pass.
fn tfc(bytes: &[u8]) -> Option<Probe> {
    let song = audiocore::tfc::Song::parse(bytes)?;
    let (name, author) = audiocore::tfc::title_author(bytes);
    #[allow(clippy::cast_precision_loss)] // hours at most
    let secs = song.frames() as f64 / 50.0;
    Some(Probe {
        name,
        author: Some(author).filter(|a| !a.is_empty()),
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a few hours at most
        duration_secs: (secs >= 0.5).then(|| secs.round() as u64),
        info: ModuleInfo {
            format: "TFC".to_owned(),
            channels: 6,
        },
    })
}

/// E-Tracker music (the SAM Coupé's SAA1099, six channels): no name in the module, the
/// length of one pass.
fn etracker(bytes: &[u8]) -> Option<Probe> {
    let song = audiocore::etracker::Song::parse(bytes)?;
    #[allow(clippy::cast_precision_loss)] // hours at most
    let secs = song.frames() as f64 / audiocore::etracker::FRAME_RATE;
    Some(Probe {
        name: String::new(),
        author: None,
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a few hours at most
        duration_secs: (secs >= 0.5).then(|| secs.round() as u64),
        info: ModuleInfo {
            format: "SAA".to_owned(),
            channels: 6,
        },
    })
}

/// AY music of the formats without a header that says so (PT2, PT1, STC, STP, ST3, SQT, ASC;
/// SQT also TurboSound): its length on the default machine; the name, where the format has
/// one (PT2, PT1, STP, ST3 and ASC compiled by KSA; ASC's also the author; `.ay` files: the
/// first song's name and the file's author; YM5/YM6 and VTX: name and author).
fn ay(bytes: &[u8], format: audiocore::ay::Format) -> Option<Probe> {
    use audiocore::ay::Machine;
    let (tunes, frames) = audiocore::ay::load(bytes, format)?;
    let chips = tunes.len();
    // a dump's own frame rate (YM, VTX, AYC), else the default machine's
    let rate = tunes
        .first()
        .and_then(|t| t.machine())
        .map_or(Machine::default().frame_rate(), |m| m.1);
    #[allow(clippy::cast_precision_loss)] // hours at most
    let secs = frames as f64 / rate;
    Some(Probe {
        name: format.title(bytes),
        author: Some(format.author(bytes)).filter(|a| !a.is_empty()),
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a few hours at most
        duration_secs: (secs >= 0.5).then(|| secs.round() as u64),
        info: ModuleInfo {
            format: if chips > 1 {
                format!("{} TS", format.label())
            } else {
                format.label().to_owned()
            },
            channels: u32::try_from(3 * chips).unwrap_or(3),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions() {
        assert!(is_module("a.xm"));
        assert!(is_module("A.MOD"));
        assert!(is_module("x.s3m"));
        assert!(is_module("y.It"));
        assert!(is_module("z.PT3"));
        for ext in ZX_EXT {
            assert!(is_module(&format!("a.{ext}")), "{ext}");
            assert!(is_zx(&format!("a.{ext}")), "{ext}");
        }
        assert!(!is_module("a.mp3"));
        assert!(!is_module("mod"));
    }

    #[test]
    fn garbage_is_not_a_module() {
        assert!(probe(b"", "a.mod").is_none());
        assert!(probe(&[0x55; 100], "a.mod").is_none());
        assert!(probe(&[0x55; 100], "a.pt2").is_none());
        assert!(probe(&[0x55; 100], "a.stc").is_none());
        assert!(probe(&[0x55; 100], "a.stp").is_none());
        assert!(probe(&[0x55; 300], "a.st3").is_none());
        assert!(probe(&[0xFF; 300], "a.pt1").is_none());
        assert!(probe(&[0x00; 300], "a.sqt").is_none());
        assert!(probe(&[0x00; 300], "a.asc").is_none());
        assert!(probe(&[0x00; 300], "a.psg").is_none());
    }

    #[test]
    fn a_psg_dump() {
        // 500 frames: one with writes, then 0xFE 125 (the 499 after it, one with writes)
        let mut b = b"PSG\x1a\x0a\x32".to_vec();
        b.resize(16, 0);
        b.extend_from_slice(&[0xFF, 8, 15, 0xFE, 125, 8, 0, 0xFD]);
        let p = probe(&b, "a.psg").unwrap();
        assert_eq!((p.info.format.as_str(), p.info.channels), ("PSG", 3));
        assert_eq!(p.duration_secs, Some(10));
    }

    #[test]
    fn an_ay_file() {
        // ZXAYEMUL: big-endian pointers relative to where they stand
        let mut b = b"ZXAYEMUL".to_vec();
        b.extend_from_slice(&[0, 0, 0, 0]); // versions, special player
        b.extend_from_slice(&[0, 8, 0, 0, 0, 0]); // author → 20, misc, one song, the first
        b.extend_from_slice(&[0, 6]); // the songs → 24
        b.extend_from_slice(b"Me\0\0");
        b.extend_from_slice(&[0, 4, 0, 8]); // its name → 28, its data → 34
        b.extend_from_slice(b"Tune\0\0");
        // channels, 100 frames, no fade, HiReg, LoReg, points → 48, blocks → 54
        b.extend_from_slice(&[0, 1, 2, 3, 0, 100, 0, 0, 0, 0, 0, 4, 0, 8]);
        b.extend_from_slice(&[0xF0, 0, 0x80, 0, 0, 0]); // stack, INIT, no interrupt
        b.extend_from_slice(&[0x80, 0, 0, 1, 0, 4, 0, 0]); // one byte at 0x8000 ← 62
        b.push(0x76); // HALT
        let p = probe(&b, "a.ay").unwrap();
        assert_eq!((p.info.format.as_str(), p.info.channels), ("AY", 3));
        assert_eq!((p.name.as_str(), p.author.as_deref()), ("Tune", Some("Me")));
        assert_eq!(p.duration_secs, Some(2));
    }

    #[test]
    fn a_ym_dump_at_its_own_rate() {
        // YM5: 100 frames at 25 Hz (4 s), name and author; frame by frame, 16 registers
        let mut b = b"YM5!LeOnArD!".to_vec();
        b.extend_from_slice(&100u32.to_be_bytes());
        b.extend_from_slice(&0u32.to_be_bytes()); // not interleaved
        b.extend_from_slice(&0u16.to_be_bytes()); // no digidrums
        b.extend_from_slice(&2_000_000u32.to_be_bytes());
        b.extend_from_slice(&25u16.to_be_bytes());
        b.extend_from_slice(&0u32.to_be_bytes()); // loop
        b.extend_from_slice(&0u16.to_be_bytes()); // no extra
        b.extend_from_slice(b"Song\0Someone\0\0");
        b.resize(b.len() + 16 * 100, 0);
        b.extend_from_slice(b"End!");
        let p = probe(&b, "a.ym").unwrap();
        assert_eq!((p.info.format.as_str(), p.info.channels), ("YM", 3));
        assert_eq!(
            (p.name.as_str(), p.author.as_deref()),
            ("Song", Some("Someone"))
        );
        assert_eq!(p.duration_secs, Some(4));
    }
}
