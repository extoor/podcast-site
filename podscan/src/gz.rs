//! Gzip copies of the files the web serves (`page.html` → `page.html.gz`): Caddy sends
//! them as they are (`file_server { precompressed gzip }`) instead of compressing every
//! response on the fly.

use flate2::Compression;
use flate2::write::GzEncoder;
use std::io::Write;

/// Smaller files are not worth a copy: the gzip header alone is some 20 bytes.
const MIN_SIZE: usize = 256;

/// Extensions of files worth compressing; images and audio are compressed already.
const TEXT_LIKE: &[&str] = &[
    "html", "css", "js", "wasm", "txt", "wav", "ico", "m3u8", "m3u", "json",
];

/// The gzip copy of `bytes`, at the best compression; `None` if the file is too small or
/// does not get at least a tenth smaller.
pub fn gzip(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < MIN_SIZE {
        return None;
    }
    let mut enc = GzEncoder::new(Vec::with_capacity(bytes.len() / 3), Compression::best());
    enc.write_all(bytes).ok()?;
    let out = enc.finish().ok()?;
    (out.len() * 10 < bytes.len() * 9).then_some(out)
}

/// Whether a file of this name gets a gzip copy.
pub fn worth(name: &str) -> bool {
    std::path::Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| TEXT_LIKE.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// `files` with the gzip copies of those worth it added (`<path>.gz`).
pub fn with_copies(files: Vec<(String, Vec<u8>)>) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::with_capacity(files.len() * 2);
    for (path, bytes) in files {
        if worth(&path)
            && let Some(gz) = gzip(&bytes)
        {
            out.push((format!("{path}.gz"), gz));
        }
        out.push((path, bytes));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::GzDecoder;
    use std::io::Read;

    #[test]
    fn round_trip() {
        let text = "<p>hello</p>\n".repeat(100);
        let gz = gzip(text.as_bytes()).unwrap();
        assert!(gz.len() < text.len() / 5);
        let mut back = String::new();
        GzDecoder::new(&gz[..]).read_to_string(&mut back).unwrap();
        assert_eq!(back, text);
    }

    #[test]
    fn small_or_incompressible_files_get_none() {
        assert!(gzip(b"tiny").is_none());
        // noise does not get smaller
        let mut x = 0x1234_5678u32;
        let noise: Vec<u8> = (0..4096)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                x.to_le_bytes()[0]
            })
            .collect();
        assert!(gzip(&noise).is_none());
    }

    #[test]
    fn which_files() {
        assert!(worth("index.html"));
        assert!(worth("player/audiocore.0123.wasm"));
        assert!(worth("playlists/all.m3u8"));
        assert!(!worth("icon-192.png"));
        assert!(!worth("a.mp3"));
        let files = with_copies(vec![
            ("index.html".into(), "<p>x</p>".repeat(100).into_bytes()),
            ("icon.png".into(), vec![0; 1000]),
        ]);
        let names: Vec<&str> = files.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(names, ["index.html.gz", "index.html", "icon.png"]);
    }
}
