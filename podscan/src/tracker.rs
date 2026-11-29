//! Tracker modules (MOD, XM, S3M, IT): what the catalog needs from one.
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
pub const EXT: &[&str] = &["mod", "xm", "s3m", "it"];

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
    pub duration_secs: Option<u64>,
    pub info: ModuleInfo,
}

/// Reads a module from its bytes; `None` if it is not a module xmrs can load.
pub fn probe(bytes: &[u8]) -> Option<Probe> {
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
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a few hours at most
        duration_secs: (secs >= 0.5).then(|| secs.round() as u64),
        info: ModuleInfo {
            format: format.to_owned(),
            channels: u32::try_from(module.get_num_channels()).unwrap_or(u32::MAX),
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
        assert!(!is_module("a.mp3"));
        assert!(!is_module("mod"));
    }

    #[test]
    fn garbage_is_not_a_module() {
        assert!(probe(b"").is_none());
        assert!(probe(&[0x55; 100]).is_none());
    }
}
