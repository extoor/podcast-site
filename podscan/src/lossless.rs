//! FLAC and DSF: the stream's parameters, its length and its tags, without reading the
//! audio. FLAC: the metadata blocks at the start (STREAMINFO, the Vorbis comment; a
//! picture or padding is skipped over); DSF: the header and the ID3v2 tag the header
//! points at, near the end of the file. Over rclone a skip is one more ranged read.

use crate::catalog::LosslessInfo;
use anyhow::{Context, Result, bail};
use id3::TagLike;
use std::io::{Read, Seek, SeekFrom};

/// A tag or comment block larger than this is not read.
const MAX_TAG: u64 = 1 << 20;
/// Metadata blocks looked at before the audio, at most.
const MAX_BLOCKS: usize = 64;

/// What the file's tags say.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Tags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    /// The track and disc numbers (`3`, of `3/12`).
    pub track: Option<u32>,
    pub disc: Option<u32>,
}

/// A FLAC or DSF file's stream, length and tags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    pub info: LosslessInfo,
    pub duration_secs: Option<u64>,
    pub tags: Tags,
}

/// The leading number of `3`, `03/12`.
fn number(v: &str) -> Option<u32> {
    let digits: String = v.trim().chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok().filter(|&n| n > 0)
}

fn some(v: &str) -> Option<String> {
    let v = v.trim();
    (!v.is_empty()).then(|| v.to_owned())
}

/// Reads a FLAC file's metadata blocks.
pub fn flac(f: &mut (impl Read + Seek)) -> Result<Probe> {
    let mut magic = [0u8; 10];
    f.read_exact(&mut magic[..4]).context("короткий файл")?;
    // an ID3v2 tag before the stream (some taggers put one there): skipped
    if &magic[..3] == b"ID3" {
        f.read_exact(&mut magic[4..10]).context("короткий файл")?;
        let size = magic[6..10]
            .iter()
            .fold(0u64, |s, &b| s << 7 | u64::from(b & 0x7f));
        let footer = if magic[5] & 0x10 != 0 { 10 } else { 0 };
        f.seek(SeekFrom::Start(10 + size + footer))?;
        f.read_exact(&mut magic[..4]).context("короткий файл")?;
    }
    if &magic[..4] != b"fLaC" {
        bail!("нет подписи fLaC");
    }
    let mut info = None;
    let mut tags = None;
    for _ in 0..MAX_BLOCKS {
        let mut head = [0u8; 4];
        f.read_exact(&mut head).context("оборван блок метаданных")?;
        let last = head[0] & 0x80 != 0;
        let len = u64::from(head[1]) << 16 | u64::from(head[2]) << 8 | u64::from(head[3]);
        match head[0] & 0x7f {
            0 if len >= 18 => {
                let mut s = [0u8; 18];
                f.read_exact(&mut s).context("оборван STREAMINFO")?;
                f.seek(SeekFrom::Current(len as i64 - 18))?;
                let rate = u32::from(s[10]) << 12 | u32::from(s[11]) << 4 | u32::from(s[12]) >> 4;
                let channels = (s[12] >> 1 & 7) + 1;
                let bits = ((s[12] & 1) << 4 | s[13] >> 4) + 1;
                let samples = u64::from(s[13] & 0x0f) << 32
                    | u64::from(u32::from_be_bytes([s[14], s[15], s[16], s[17]]));
                info = Some((rate, channels, bits, samples));
            }
            4 if len <= MAX_TAG => {
                let mut b = vec![0u8; len as usize];
                f.read_exact(&mut b).context("оборван комментарий Vorbis")?;
                tags = Some(vorbis_comment(&b));
            }
            _ => {
                f.seek(SeekFrom::Current(len as i64))?;
            }
        }
        // both read: the rest (a picture of hundreds of KB, padding) is another request
        // through rclone, not needed
        if last || (info.is_some() && tags.is_some()) {
            break;
        }
    }
    let tags = tags.unwrap_or_default();
    let Some((rate, channels, bits, samples)) = info else {
        bail!("нет блока STREAMINFO");
    };
    if rate == 0 {
        bail!("частота 0 в STREAMINFO");
    }
    Ok(Probe {
        info: LosslessInfo {
            format: "FLAC".into(),
            sample_rate_hz: rate,
            bits: bits.into(),
            channels: channels.into(),
        },
        // 0: the length is not known
        duration_secs: (samples > 0).then(|| (samples + u64::from(rate) / 2) / u64::from(rate)),
        tags,
    })
}

/// The fields of a Vorbis comment (`TITLE=…`; names in any case), the first of each.
fn vorbis_comment(b: &[u8]) -> Tags {
    let mut tags = Tags::default();
    let mut at = 0usize;
    let take = |at: &mut usize| -> Option<&[u8]> {
        let len = u32::from_le_bytes(b.get(*at..*at + 4)?.try_into().ok()?) as usize;
        let s = b.get(*at + 4..(*at + 4).checked_add(len)?)?;
        *at += 4 + len;
        Some(s)
    };
    let Some(_vendor) = take(&mut at) else {
        return tags;
    };
    let Some(count) = b.get(at..at + 4).and_then(|c| c.try_into().ok()) else {
        return tags;
    };
    at += 4;
    for _ in 0..u32::from_le_bytes(count) {
        let Some(field) = take(&mut at) else { break };
        let Ok(field) = std::str::from_utf8(field) else {
            continue;
        };
        let Some((key, value)) = field.split_once('=') else {
            continue;
        };
        let slot = match key.to_ascii_uppercase().as_str() {
            "TITLE" => &mut tags.title,
            "ARTIST" => &mut tags.artist,
            "ALBUM" => &mut tags.album,
            "ALBUMARTIST" | "ALBUM ARTIST" => &mut tags.album_artist,
            "TRACKNUMBER" => {
                tags.track = tags.track.or_else(|| number(value));
                continue;
            }
            "DISCNUMBER" => {
                tags.disc = tags.disc.or_else(|| number(value));
                continue;
            }
            _ => continue,
        };
        if slot.is_none() {
            *slot = some(value);
        }
    }
    tags
}

/// Reads a DSF file's header and its ID3v2 tag.
pub fn dsf(f: &mut (impl Read + Seek)) -> Result<Probe> {
    let mut h = [0u8; 80];
    f.read_exact(&mut h).context("короткий файл")?;
    let u32_at = |i: usize| u32::from_le_bytes([h[i], h[i + 1], h[i + 2], h[i + 3]]);
    let u64_at = |i: usize| u64::from(u32_at(i)) | u64::from(u32_at(i + 4)) << 32;
    if &h[..4] != b"DSD " || &h[28..32] != b"fmt " {
        bail!("нет заголовка DSF");
    }
    let file_size = u64_at(12);
    let meta = u64_at(20);
    let channels = u32_at(52);
    let rate = u32_at(56);
    let samples = u64_at(64);
    if rate == 0 || channels == 0 {
        bail!("нет частоты или каналов в заголовке DSF");
    }
    let mut tags = Tags::default();
    if meta > 0 && meta < file_size && file_size - meta <= MAX_TAG {
        f.seek(SeekFrom::Start(meta))?;
        // a cut file: whatever is there
        let mut b = Vec::new();
        f.take(file_size - meta).read_to_end(&mut b)?;
        if let Ok(tag) =
            id3::Tag::read_from2(std::io::Cursor::new(&b)).or_else(|e| e.partial_tag.ok_or(()))
        {
            tags = Tags {
                title: tag.title().and_then(some),
                artist: tag.artist().and_then(some),
                album: tag.album().and_then(some),
                album_artist: tag.album_artist().and_then(some),
                track: tag.track().filter(|&n| n > 0),
                disc: tag.disc().filter(|&n| n > 0),
            };
        }
    }
    // DSD64 is 64 × 44.1 kHz (the 48 kHz family: 64 × 48 kHz)
    let format = match (rate % 44_100, rate % 48_000) {
        (0, _) => format!("DSD{}", rate / 44_100),
        (_, 0) => format!("DSD{}", rate / 48_000),
        _ => "DSD".to_owned(),
    };
    Ok(Probe {
        info: LosslessInfo {
            format,
            sample_rate_hz: rate,
            bits: 1,
            channels,
        },
        duration_secs: (samples > 0).then(|| (samples + u64::from(rate) / 2) / u64::from(rate)),
        tags,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Cursor;

    /// A FLAC file of 44.1 kHz, 16-bit stereo, `secs` long, with the Vorbis comment `fields`.
    pub(crate) fn flac_file(secs: u64, fields: &[&str]) -> Vec<u8> {
        let mut f = b"fLaC".to_vec();
        f.extend(block(0, false, &streaminfo(44_100, 2, 16, secs * 44_100)));
        f.extend(block(4, true, &comment(fields)));
        f
    }

    fn block(kind: u8, last: bool, body: &[u8]) -> Vec<u8> {
        let len = body.len() as u32;
        let mut b = vec![kind | if last { 0x80 } else { 0 }];
        b.extend_from_slice(&len.to_be_bytes()[1..]);
        b.extend_from_slice(body);
        b
    }

    fn streaminfo(rate: u32, channels: u8, bits: u8, samples: u64) -> Vec<u8> {
        let mut s = vec![0u8; 34];
        s[10] = (rate >> 12) as u8;
        s[11] = (rate >> 4) as u8;
        s[12] = ((rate & 0xf) as u8) << 4 | (channels - 1) << 1 | (bits - 1) >> 4;
        s[13] = ((bits - 1) & 0xf) << 4 | (samples >> 32) as u8 & 0xf;
        s[14..18].copy_from_slice(&(samples as u32).to_be_bytes());
        s
    }

    fn comment(fields: &[&str]) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(b"enc");
        b.extend_from_slice(&(fields.len() as u32).to_le_bytes());
        for f in fields {
            b.extend_from_slice(&(f.len() as u32).to_le_bytes());
            b.extend_from_slice(f.as_bytes());
        }
        b
    }

    #[test]
    fn reads_a_flac_header() {
        let mut f = b"fLaC".to_vec();
        f.extend(block(0, false, &streaminfo(96_000, 2, 24, 96_000 * 245)));
        // a big picture before the comment is skipped
        f.extend(block(6, false, &vec![0xAA; 300_000]));
        f.extend(block(
            4,
            true,
            &comment(&[
                "title=Lone Machine",
                "ARTIST=Yotto",
                "ALBUM=Group Therapy",
                "AlbumArtist=Above & Beyond",
                "TRACKNUMBER=01/12",
                "DISCNUMBER=2",
                "TITLE=second",
            ]),
        ));
        f.extend_from_slice(&[0xff, 0xf8, 0, 0]);
        let p = flac(&mut Cursor::new(f)).unwrap();
        assert_eq!(p.info.format, "FLAC");
        assert_eq!(
            (p.info.sample_rate_hz, p.info.bits, p.info.channels),
            (96_000, 24, 2)
        );
        assert_eq!(p.duration_secs, Some(245));
        assert_eq!(p.tags.title.as_deref(), Some("Lone Machine"));
        assert_eq!(p.tags.artist.as_deref(), Some("Yotto"));
        assert_eq!(p.tags.album_artist.as_deref(), Some("Above & Beyond"));
        assert_eq!((p.tags.track, p.tags.disc), (Some(1), Some(2)));
    }

    #[test]
    fn a_flac_after_an_id3_tag() {
        let mut f = b"ID3\x04\x00\x00\x00\x00\x00\x05".to_vec();
        f.extend_from_slice(&[0; 5]);
        f.extend_from_slice(b"fLaC");
        f.extend(block(0, true, &streaminfo(44_100, 2, 16, 44_100)));
        assert_eq!(flac(&mut Cursor::new(f)).unwrap().duration_secs, Some(1));
    }

    #[test]
    fn broken_flac_files_are_errors() {
        assert!(flac(&mut Cursor::new(b"OggS".to_vec())).is_err());
        assert!(flac(&mut Cursor::new(b"fLaC\x00\x00".to_vec())).is_err());
        // no STREAMINFO
        let mut f = b"fLaC".to_vec();
        f.extend(block(4, true, &comment(&["TITLE=x"])));
        assert!(flac(&mut Cursor::new(f)).is_err());
        // a comment whose lengths run past its end: no tags, no panic
        let mut f = b"fLaC".to_vec();
        f.extend(block(0, false, &streaminfo(44_100, 2, 16, 0)));
        f.extend(block(4, true, &[0xff, 0xff, 0xff, 0x7f, 1, 2]));
        let p = flac(&mut Cursor::new(f)).unwrap();
        assert_eq!(p.tags, Tags::default());
        assert_eq!(p.duration_secs, None);
    }

    fn dsf_file(rate: u32, samples: u64, tag: Option<&[u8]>) -> Vec<u8> {
        let data = 4096 * 2;
        let meta = tag.map_or(0, |_| 28 + 52 + 12 + data as u64);
        let total = 28 + 52 + 12 + data as u64 + tag.map_or(0, |t| t.len() as u64);
        let mut f = b"DSD ".to_vec();
        f.extend_from_slice(&28u64.to_le_bytes());
        f.extend_from_slice(&total.to_le_bytes());
        f.extend_from_slice(&meta.to_le_bytes());
        f.extend_from_slice(b"fmt ");
        f.extend_from_slice(&52u64.to_le_bytes());
        for v in [1u32, 0, 2, 2, rate, 1] {
            f.extend_from_slice(&v.to_le_bytes());
        }
        f.extend_from_slice(&samples.to_le_bytes());
        f.extend_from_slice(&4096u32.to_le_bytes());
        f.extend_from_slice(&0u32.to_le_bytes());
        f.extend_from_slice(b"data");
        f.extend_from_slice(&(12 + data as u64).to_le_bytes());
        f.extend(vec![0x69; data]);
        if let Some(t) = tag {
            f.extend_from_slice(t);
        }
        f
    }

    #[test]
    fn reads_a_dsf_header_and_its_tag() {
        let mut tag = id3::Tag::new();
        tag.set_title("Worried Mind");
        tag.set_artist("Carmen Gomes Inc.");
        tag.set_album("Ray!");
        tag.set_track(1);
        let mut t = Vec::new();
        tag.write_to(&mut t, id3::Version::Id3v24).unwrap();
        let p = dsf(&mut Cursor::new(dsf_file(
            22_579_200,
            22_579_200 * 61,
            Some(&t),
        )))
        .unwrap();
        assert_eq!(p.info.format, "DSD512");
        assert_eq!((p.info.bits, p.info.channels), (1, 2));
        assert_eq!(p.duration_secs, Some(61));
        assert_eq!(p.tags.title.as_deref(), Some("Worried Mind"));
        assert_eq!(p.tags.album.as_deref(), Some("Ray!"));
        assert_eq!(p.tags.track, Some(1));
        let p = dsf(&mut Cursor::new(dsf_file(3_072_000, 3_072_000, None))).unwrap();
        assert_eq!(p.info.format, "DSD64");
        assert_eq!(p.tags, Tags::default());
    }

    #[test]
    fn broken_dsf_files_are_errors() {
        assert!(dsf(&mut Cursor::new(b"DSD ".to_vec())).is_err());
        let mut f = dsf_file(2_822_400, 1, None);
        f[56..60].copy_from_slice(&0u32.to_le_bytes());
        assert!(dsf(&mut Cursor::new(f)).is_err());
        // a tag pointer past the end: no tags
        let mut f = dsf_file(2_822_400, 2_822_400, None);
        f[20..28].copy_from_slice(&(1u64 << 40).to_le_bytes());
        assert_eq!(dsf(&mut Cursor::new(f)).unwrap().tags, Tags::default());
    }
}
