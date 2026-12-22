//! The picture of a track: the album's picture file next to it (`cover.jpg`, `front.png`, …;
//! for a disc's folder also in the album's), else the one inside the file — an ID3 tag's
//! (MP3, DSF, DSDIFF), FLAC's `PICTURE`, MP4's `covr`.
//!
//! Read when asked for, never by the scan: a picture is hundreds of kilobytes, through
//! rclone a request or two. The sound is never read.

use crate::lossless::{dsf_tag, flac_blocks, skip};
use crate::scan::disc_number;
use anyhow::{Context, Result};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// A picture (or a tag with one in it) larger than this is left out.
pub const MAX: u64 = 16 << 20;
/// Entries of a folder looked at for its picture, at most.
const MAX_ENTRIES: usize = 2000;
/// The names an album's picture goes by, the best first.
const NAMES: [&str; 5] = ["cover", "front", "folder", "albumart", "album"];
const FRONT: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// By its first bytes, not by what the file says: one of those a browser and a phone show.
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

impl Picture {
    fn of(bytes: Vec<u8>) -> Option<Self> {
        let mime = match &bytes[..] {
            [0xff, 0xd8, 0xff, ..] => "image/jpeg",
            [0x89, b'P', b'N', b'G', ..] => "image/png",
            b if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") => "image/webp",
            _ => return None,
        };
        Some(Self { mime, bytes })
    }
}

/// Whether tracks of a kind (`catalog::KINDS`) may have a picture.
pub fn kind_has(kind: &str) -> bool {
    matches!(kind, "mp3" | "flac" | "dsd" | "aac" | "wav" | "ogg")
}

/// The picture of the track `file`, somewhere under `root` (its library): nothing outside
/// it is looked at. `None`: it has none.
pub fn of(root: &Path, file: &Path) -> Result<Option<Picture>> {
    if let Some(dir) = file.parent().filter(|d| *d != root) {
        if let Some(p) = in_folder(dir)? {
            return Ok(Some(p));
        }
        // `Album/CD1/01.flac`: the album's own
        let disc = dir
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(disc_number);
        if let Some(album) = dir.parent().filter(|a| disc.is_some() && *a != root)
            && let Some(p) = in_folder(album)?
        {
            return Ok(Some(p));
        }
    }
    let mut f = File::open(file).context("файл не открыт")?;
    let kind = file.to_str().and_then(crate::catalog::kind_of);
    let bytes = match kind {
        Some("mp3") => id3_at(&mut f)?,
        Some("flac") => flac(&mut f)?,
        Some("dsd") => dsd(&mut f)?,
        Some("aac") => {
            let size = f.metadata()?.len();
            crate::stream::mp4_cover(&mut f, size, MAX)?
        }
        _ => None,
    };
    Ok(bytes.and_then(Picture::of))
}

/// A folder's picture: a file by one of [`NAMES`], or the only picture there.
fn in_folder(dir: &Path) -> Result<Option<Picture>> {
    let mut best: Option<(usize, std::path::PathBuf)> = None;
    let mut pictures = 0;
    for e in dir
        .read_dir()
        .context("папка не открыта")?
        .take(MAX_ENTRIES)
    {
        let e = e?;
        let name = e.file_name();
        let Some((stem, ext)) = name.to_str().and_then(|n| n.rsplit_once('.')) else {
            continue;
        };
        if !["jpg", "jpeg", "png", "webp"]
            .iter()
            .any(|x| ext.eq_ignore_ascii_case(x))
            || stem.starts_with('.')
            // a link could lead out of the library
            || !e.file_type()?.is_file()
        {
            continue;
        }
        pictures += 1;
        let rank = NAMES
            .iter()
            .position(|n| stem.eq_ignore_ascii_case(n))
            .unwrap_or(NAMES.len());
        if best.as_ref().is_none_or(|(r, _)| rank < *r) {
            best = Some((rank, e.path()));
        }
    }
    let Some((rank, path)) = best else {
        return Ok(None);
    };
    // several, none of them named as the cover: a booklet's pages, anyone's guess
    if rank == NAMES.len() && pictures > 1 {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    File::open(&path)
        .context("картинка не открыта")?
        .take(MAX + 1)
        .read_to_end(&mut bytes)?;
    Ok((bytes.len() as u64 <= MAX)
        .then(|| Picture::of(bytes))
        .flatten())
}

/// The front cover of an ID3 tag, else its first picture.
fn id3_picture(tag: &[u8]) -> Option<Vec<u8>> {
    let tag = id3::Tag::read_from2(std::io::Cursor::new(tag))
        .or_else(|e| e.partial_tag.ok_or(()))
        .ok()?;
    let front = tag
        .pictures()
        .find(|p| p.picture_type == id3::frame::PictureType::CoverFront);
    let p = front.or_else(|| tag.pictures().next())?;
    Some(p.data.clone())
}

/// The picture of the ID3 tag a file starts with.
fn id3_at(f: &mut (impl Read + Seek)) -> Result<Option<Vec<u8>>> {
    let mut head = [0u8; 10];
    if f.read_exact(&mut head).is_err() || &head[..3] != b"ID3" {
        return Ok(None);
    }
    let size = 10
        + head[6..]
            .iter()
            .fold(0u64, |s, &b| s << 7 | u64::from(b & 0x7f));
    if size > MAX {
        return Ok(None);
    }
    let mut tag = head.to_vec();
    f.take(size - 10).read_to_end(&mut tag)?;
    Ok(id3_picture(&tag))
}

fn flac(f: &mut (impl Read + Seek)) -> Result<Option<Vec<u8>>> {
    let mut first = None;
    flac_blocks(f, |f, kind, len| {
        // the type, then what is known of its size: a picture of its own length
        if kind != 6 || !(32..=MAX).contains(&len) {
            skip(f, len)?;
            return Ok(true);
        }
        let mut b = vec![0u8; len as usize];
        f.read_exact(&mut b).context("оборван блок PICTURE")?;
        let Some((kind, data)) = flac_picture(&b) else {
            return Ok(true);
        };
        if first.is_none() || kind == FRONT {
            first = Some(data.to_vec());
        }
        Ok(kind != FRONT)
    })?;
    Ok(first)
}

/// A `PICTURE` block: the picture's type and its bytes.
fn flac_picture(b: &[u8]) -> Option<(u32, &[u8])> {
    let mut at = 0usize;
    let number = |at: &mut usize| -> Option<u32> {
        let n = u32::from_be_bytes(b.get(*at..at.checked_add(4)?)?.try_into().ok()?);
        *at += 4;
        Some(n)
    };
    let kind = number(&mut at)?;
    // its MIME type and description, then width, height, depth, colours
    for _ in 0..2 {
        let len = number(&mut at)? as usize;
        at = at.checked_add(len)?;
    }
    at = at.checked_add(16)?;
    let len = number(&mut at)? as usize;
    Some((kind, b.get(at..at.checked_add(len)?)?))
}

/// DSF: the ID3 tag at the end its header points at; DSDIFF: its `ID3 ` chunk.
fn dsd(f: &mut (impl Read + Seek)) -> Result<Option<Vec<u8>>> {
    let mut head = [0u8; 28];
    f.read_exact(&mut head).context("короткий файл")?;
    let tag = if &head[..4] == b"DSD " {
        let u64_at = |i: usize| u64::from_le_bytes(head[i..i + 8].try_into().unwrap_or_default());
        dsf_tag(f, u64_at(12), u64_at(20), MAX)?
    } else if &head[..4] == b"FRM8" {
        dff_tag(f)?
    } else {
        None
    };
    Ok(tag.as_deref().and_then(id3_picture))
}

fn dff_tag(f: &mut (impl Read + Seek)) -> Result<Option<Vec<u8>>> {
    let mut at = 16u64;
    for _ in 0..crate::lossless::MAX_CHUNKS {
        f.seek(SeekFrom::Start(at))?;
        let mut c = [0u8; 12];
        if f.read_exact(&mut c).is_err() {
            break;
        }
        let len = u64::from_be_bytes(c[4..12].try_into()?);
        if &c[..4] == b"ID3 " {
            if len > MAX {
                break;
            }
            let mut tag = Vec::new();
            f.take(len).read_to_end(&mut tag)?;
            return Ok(Some(tag));
        }
        let Some(next) = len
            .checked_add(12 + (len & 1))
            .and_then(|n| at.checked_add(n))
        else {
            break;
        };
        at = next;
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const JPEG: &[u8] = &[0xff, 0xd8, 0xff, 0xe0, 1, 2, 3, 4];
    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 9, 9, 9, 9];

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("picture-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn picture_block(kind: u32, data: &[u8]) -> Vec<u8> {
        let mut b = kind.to_be_bytes().to_vec();
        b.extend_from_slice(&10u32.to_be_bytes());
        b.extend_from_slice(b"image/jpeg");
        b.extend_from_slice(&0u32.to_be_bytes());
        b.extend_from_slice(&[0; 16]);
        b.extend_from_slice(&(data.len() as u32).to_be_bytes());
        b.extend_from_slice(data);
        b
    }

    fn flac_file(pictures: &[(u32, &[u8])]) -> Vec<u8> {
        let mut b = b"fLaC".to_vec();
        b.extend_from_slice(&[if pictures.is_empty() { 0x80 } else { 0 }, 0, 0, 34]);
        b.extend_from_slice(&[0; 34]);
        for (i, (kind, data)) in pictures.iter().enumerate() {
            let block = picture_block(*kind, data);
            let last = if i + 1 == pictures.len() { 0x80 } else { 0 };
            b.push(last | 6);
            b.extend_from_slice(&(block.len() as u32).to_be_bytes()[1..]);
            b.extend_from_slice(&block);
        }
        b
    }

    fn id3_tag(pictures: &[(id3::frame::PictureType, &[u8])]) -> Vec<u8> {
        use id3::TagLike;
        let mut tag = id3::Tag::new();
        for (i, (kind, data)) in pictures.iter().enumerate() {
            tag.add_frame(id3::frame::Picture {
                mime_type: "image/jpeg".into(),
                picture_type: *kind,
                description: i.to_string(),
                data: data.to_vec(),
            });
        }
        let mut b = Vec::new();
        tag.write_to(&mut b, id3::Version::Id3v23).unwrap();
        b
    }

    #[test]
    fn the_albums_file_first_then_the_tracks_own() {
        let root = dir("order");
        let album = root.join("Artist/Album/CD2");
        fs::create_dir_all(&album).unwrap();
        let track = album.join("01.flac");
        fs::write(&track, flac_file(&[(4, PNG), (3, JPEG)])).unwrap();
        // the front cover, not the first picture
        assert_eq!(of(&root, &track).unwrap().unwrap().bytes, JPEG);
        // the album's, for its disc
        fs::write(root.join("Artist/Album/Folder.PNG"), PNG).unwrap();
        assert_eq!(of(&root, &track).unwrap().unwrap().mime, "image/png");
        // the disc's own first, by the best of the names
        let own = [JPEG, &[5]].concat();
        fs::write(album.join("back.jpg"), PNG).unwrap();
        fs::write(album.join("COVER.jpg"), &own).unwrap();
        assert_eq!(of(&root, &track).unwrap().unwrap().bytes, own);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_folder_of_a_booklet_is_no_cover() {
        let root = dir("booklet");
        let album = root.join("Album");
        fs::create_dir_all(&album).unwrap();
        let track = album.join("01.flac");
        fs::write(&track, flac_file(&[(0, b"not a picture")])).unwrap();
        assert_eq!(of(&root, &track).unwrap(), None, "neither has one");
        fs::write(album.join("ABC0001.jpg"), JPEG).unwrap();
        assert_eq!(of(&root, &track).unwrap().unwrap().bytes, JPEG, "the only");
        fs::write(album.join("page2.jpg"), PNG).unwrap();
        assert_eq!(of(&root, &track).unwrap(), None, "which one?");
        // a link out of the library, a text named as a picture
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc/hostname", album.join("cover.jpg")).unwrap();
        assert_eq!(of(&root, &track).unwrap(), None);
        fs::write(album.join("front.jpg"), b"<html>").unwrap();
        assert_eq!(of(&root, &track).unwrap(), None);
        // a track right in the library's root: the root's pictures are nobody's
        fs::write(root.join("cover.jpg"), JPEG).unwrap();
        fs::write(root.join("a.flac"), flac_file(&[])).unwrap();
        assert_eq!(of(&root, &root.join("a.flac")).unwrap(), None);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn inside_the_other_formats() {
        use id3::frame::PictureType::{CoverBack, CoverFront};
        let root = dir("formats");
        let tag = id3_tag(&[(CoverBack, PNG), (CoverFront, JPEG)]);
        let mp3 = root.join("a.mp3");
        fs::write(&mp3, [&tag[..], &[0xff, 0xfb]].concat()).unwrap();
        // DSF: where the tag is, in the header
        let mut dsf = b"DSD ".to_vec();
        dsf.extend_from_slice(&28u64.to_le_bytes());
        let size = 28 + 64 + tag.len() as u64;
        dsf.extend_from_slice(&size.to_le_bytes());
        dsf.extend_from_slice(&92u64.to_le_bytes());
        dsf.extend_from_slice(&[0; 64]);
        dsf.extend_from_slice(&tag);
        let dsf_path = root.join("a.dsf");
        fs::write(&dsf_path, dsf).unwrap();
        // DSDIFF: a chunk after the sound (an odd one: padded)
        let mut dff = b"FRM8".to_vec();
        dff.extend_from_slice(&0u64.to_be_bytes());
        dff.extend_from_slice(b"DSD ");
        for (id, body) in [(b"DSD ", &[1u8, 2, 3][..]), (b"ID3 ", &tag[..])] {
            dff.extend_from_slice(id);
            dff.extend_from_slice(&(body.len() as u64).to_be_bytes());
            dff.extend_from_slice(body);
            if body.len() % 2 == 1 {
                dff.push(0);
            }
        }
        let dff_path = root.join("a.dff");
        fs::write(&dff_path, dff).unwrap();
        for p in [&mp3, &dsf_path, &dff_path] {
            let got = of(&root, p).unwrap().map(|p| p.bytes);
            assert_eq!(got.as_deref(), Some(JPEG), "{p:?}");
        }
        // cut short, or not what it says: no picture, no panic
        for p in [&mp3, &dsf_path, &dff_path] {
            let whole = fs::read(p).unwrap();
            for n in [0, 5, 30, whole.len() / 2] {
                fs::write(p, &whole[..n.min(whole.len())]).unwrap();
                let _ = of(&root, p);
            }
        }
        fs::remove_dir_all(&root).unwrap();
    }

    /// Pictures of a real library: `PICTURE_ROOT=<folder> cargo test -p podscan --release real_library -- --ignored --nocapture`.
    #[test]
    #[ignore = "a real library"]
    fn real_library() {
        let root = std::path::PathBuf::from(std::env::var("PICTURE_ROOT").unwrap());
        let mut dirs = vec![root.clone()];
        let (mut albums, mut with, mut most, mut slow) = (0, 0, 0, 0u128);
        while let Some(d) = dirs.pop() {
            let mut track = None;
            for e in d.read_dir().unwrap().flatten() {
                let p = e.path();
                if e.file_type().unwrap().is_dir() {
                    dirs.push(p);
                } else if p
                    .to_str()
                    .and_then(crate::catalog::kind_of)
                    .is_some_and(kind_has)
                {
                    track = Some(p);
                }
            }
            let Some(track) = track else { continue };
            albums += 1;
            let t = std::time::Instant::now();
            match of(&root, &track) {
                Ok(Some(p)) => {
                    with += 1;
                    most = most.max(p.bytes.len());
                }
                Ok(None) => println!("нет: {}", track.display()),
                Err(e) => println!("ошибка: {}: {e:#}", track.display()),
            }
            slow = slow.max(t.elapsed().as_millis());
        }
        println!(
            "альбомов {albums}, с обложкой {with}, наибольшая {} КБ, дольше всего {slow} мс",
            most >> 10
        );
    }
}
