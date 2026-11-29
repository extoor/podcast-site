//! The text player's WebAssembly engine as site files: audiocore's module and the
//! worklet, under names made from their contents (`player/audiocore.<hash>.wasm`). A new
//! build of either gets a new name, so browsers may cache them for good (Caddy sends
//! `immutable`) and still never keep an old one: the pages, revalidated on every visit,
//! point at the new names.

/// The worklet that runs the module (web/textplayer/worklet.js).
const WORKLET_JS: &str = include_str!("../../web/textplayer/worklet.js");

/// Engine files and their URLs.
pub struct Engine {
    pub wasm_url: String,
    pub worklet_url: String,
    /// A silent WAV the player loops beside the engine: media keys and the system's
    /// "now playing" need a media element playing (Web Audio alone has no media session).
    pub silence_url: String,
    /// Path relative to the www root → contents.
    pub files: Vec<(String, Vec<u8>)>,
}

impl Engine {
    /// From the bytes of `audiocore.wasm`.
    pub fn new(wasm: Vec<u8>) -> Self {
        let wasm_path = content_name("player", "audiocore", "wasm", &wasm);
        let worklet_path = content_name("player", "worklet", "js", WORKLET_JS.as_bytes());
        let silence = silent_wav();
        let silence_path = content_name("player", "silence", "wav", &silence);
        Self {
            wasm_url: format!("/{wasm_path}"),
            worklet_url: format!("/{worklet_path}"),
            silence_url: format!("/{silence_path}"),
            files: vec![
                (wasm_path, wasm),
                (worklet_path, WORKLET_JS.as_bytes().to_vec()),
                (silence_path, silence),
            ],
        }
    }
}

/// Six seconds of silence: WAV, 8 kHz, mono, 8-bit (48 KB). Longer than 5 s, or Chrome
/// does not count it as a media player.
fn silent_wav() -> Vec<u8> {
    const RATE: u32 = 8000;
    let data = vec![0x80u8; (RATE * 6) as usize]; // 8-bit PCM is unsigned: 0x80 is zero
    let mut wav = Vec::with_capacity(44 + data.len());
    let len = |n: usize| (n as u32).to_le_bytes();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&len(36 + data.len()));
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&RATE.to_le_bytes()); // sample rate
    wav.extend_from_slice(&RATE.to_le_bytes()); // bytes per second
    wav.extend_from_slice(&1u16.to_le_bytes()); // block align
    wav.extend_from_slice(&8u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&len(data.len()));
    wav.extend_from_slice(&data);
    wav
}

/// `<dir>/<stem>.<hash>.<ext>`: 64-bit FNV-1a of the contents, in hex. Not a security
/// hash: it only has to change when the contents do.
pub(crate) fn content_name(dir: &str, stem: &str, ext: &str, bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    format!("{dir}/{stem}.{hash:016x}.{ext}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_contents() {
        let a = Engine::new(b"\0asm one".to_vec());
        let b = Engine::new(b"\0asm two".to_vec());
        assert!(a.wasm_url.starts_with("/player/audiocore.") && a.wasm_url.ends_with(".wasm"));
        assert_ne!(a.wasm_url, b.wasm_url, "another module, another name");
        assert_eq!(
            a.worklet_url, b.worklet_url,
            "the same worklet, the same name"
        );
        assert_eq!(a.files.len(), 3);
        assert!(a.silence_url.ends_with(".wav"));
        // the name is the URL without the leading slash
        assert_eq!(format!("/{}", a.files[0].0), a.wasm_url);
        // the silence: a valid RIFF/WAVE header, six seconds of 8 kHz 8-bit mono
        let wav = silent_wav();
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(
            u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize,
            wav.len() - 8
        );
        assert_eq!(wav.len(), 44 + 48_000);
        // FNV-1a test vector
        assert_eq!(
            content_name("player", "x", "y", b"a"),
            "player/x.af63dc4c8601ec8c.y"
        );
    }
}
