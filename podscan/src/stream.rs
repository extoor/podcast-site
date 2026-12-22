//! The other files the player's engine plays: WAV, Ogg (Vorbis, Opus), AAC (ADTS, MP4),
//! VGM and MIDI — their stream, length and tags, read with the engine's own parsers
//! (`audiocore`). As for FLAC, the audio itself is not read: WAV and Ogg — their start
//! (and Ogg's last page, for the length), MP4 — its boxes up to `moov`; VGM and MIDI
//! are small and read whole (a `.vgz` unpacked).

use crate::catalog::{LosslessInfo, StreamInfo};
use crate::lossless::Tags;
use anyhow::{Context, Result, bail};
use std::io::{Read, Seek, SeekFrom};

/// What is read of a file's start; a WAV whose samples start later than this has no
/// length.
const HEAD: u64 = 256 << 10;
/// Ogg's last page is looked for in this much of the file's end.
const TAIL: u64 = 64 << 10;
/// A `moov` box larger than this is not read.
const MAX_MOOV: u64 = 32 << 20;
/// VGM and MIDI files (a `.vgz` once unpacked) larger than this are not read.
pub const MAX_SYNTH: u64 = 32 << 20;

/// A file's stream (one of the two), length and tags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    pub lossless: Option<LosslessInfo>,
    pub stream: Option<StreamInfo>,
    pub duration_secs: Option<u64>,
    pub tags: Tags,
}

fn read_at(f: &mut (impl Read + Seek), at: u64, len: u64) -> Result<Vec<u8>> {
    f.seek(SeekFrom::Start(at))?;
    let mut b = Vec::new();
    f.take(len).read_to_end(&mut b)?;
    Ok(b)
}

fn some(v: &str) -> Option<String> {
    let v = v.trim();
    (!v.is_empty()).then(|| v.to_owned())
}

fn secs(frames: u64, rate: u32) -> Option<u64> {
    (rate > 0).then(|| (frames + u64::from(rate) / 2) / u64::from(rate))
}

fn kbps(size: u64, secs: Option<u64>) -> u32 {
    secs.filter(|&s| s > 0)
        .map_or(0, |s| u32::try_from(size * 8 / s / 1000).unwrap_or(0))
}

/// A WAV file: its `fmt ` chunk, the length from its `data` chunk, the `LIST`/`INFO`
/// names before the samples.
pub fn wav(f: &mut (impl Read + Seek), size: u64) -> Result<Probe> {
    let head = read_at(f, 0, HEAD)?;
    let Some(info) = audiocore::wav::parse(&head) else {
        bail!("не WAV или заголовок длиннее {} КБ", HEAD >> 10);
    };
    let frames = if info.samples > 0 {
        info.samples
    } else {
        size.saturating_sub(info.start as u64) / u64::from(info.block.max(1))
    };
    Ok(Probe {
        lossless: Some(LosslessInfo {
            format: if info.float { "WAV float" } else { "WAV" }.to_owned(),
            sample_rate_hz: info.rate,
            bits: info.bits,
            channels: info.channels,
        }),
        stream: None,
        duration_secs: secs(frames, info.rate),
        tags: riff_info(&head[..info.start.min(head.len())]),
    })
}

/// `INAM`, `IART`, `IPRD` of a `LIST` chunk of type `INFO` among the RIFF chunks.
fn riff_info(b: &[u8]) -> Tags {
    let mut tags = Tags::default();
    let mut at = 12;
    while let Some(h) = b.get(at..at + 8) {
        let len = u32::from_le_bytes([h[4], h[5], h[6], h[7]]) as usize;
        let body = b.get(at + 8..(at + 8).saturating_add(len).min(b.len()));
        if &h[..4] == b"LIST"
            && let Some(body) = body
            && body.get(..4) == Some(b"INFO")
        {
            let mut i = 4;
            while let Some(s) = body.get(i..i + 8) {
                let n = u32::from_le_bytes([s[4], s[5], s[6], s[7]]) as usize;
                let v = body.get(i + 8..(i + 8).saturating_add(n).min(body.len()));
                let text = v.map(|v| {
                    String::from_utf8_lossy(v)
                        .trim_matches(['\0', ' '])
                        .to_owned()
                });
                match (&s[..4], text) {
                    (b"INAM", Some(t)) => tags.title = some(&t),
                    (b"IART", Some(t)) => tags.artist = some(&t),
                    (b"IPRD", Some(t)) => tags.album = some(&t),
                    _ => {}
                }
                i += 8 + n + (n & 1);
            }
        }
        at += 8 + len + (len & 1);
    }
    tags
}

/// An Ogg page at `at`: its granule position, its stream's serial number, its segments'
/// lengths and where its body starts; `None` if no page starts there.
fn page(b: &[u8], at: usize) -> Option<(i64, u32, &[u8], usize)> {
    let h = b.get(at..at + 27)?;
    if &h[..4] != b"OggS" || h[4] != 0 {
        return None;
    }
    let granule = i64::from_le_bytes(h[6..14].try_into().ok()?);
    let serial = u32::from_le_bytes(h[14..18].try_into().ok()?);
    let lacing = b.get(at + 27..at + 27 + usize::from(h[26]))?;
    Some((granule, serial, lacing, at + 27 + lacing.len()))
}

/// The first packets of the first stream of an Ogg file's start: its headers.
fn ogg_packets(b: &[u8], want: usize) -> (Option<u32>, Vec<Vec<u8>>) {
    let mut packets: Vec<Vec<u8>> = Vec::new();
    let mut open = false;
    let mut first = None;
    let mut at = 0;
    while packets.len() < want + usize::from(open) {
        let Some((_, serial, lacing, mut body)) = page(b, at) else {
            break;
        };
        if *first.get_or_insert(serial) == serial {
            for &l in lacing {
                let Some(seg) = b.get(body..body + usize::from(l)) else {
                    return (first, packets);
                };
                if !open {
                    packets.push(Vec::new());
                    open = true;
                }
                if let Some(p) = packets.last_mut() {
                    p.extend_from_slice(seg);
                }
                body += usize::from(l);
                if l < 255 {
                    open = false;
                }
            }
        } else {
            body += lacing.iter().map(|&l| usize::from(l)).sum::<usize>();
        }
        at = body;
    }
    if open {
        packets.pop();
    }
    (first, packets)
}

/// An Ogg Vorbis or Opus file: the identification and comment headers, the length from
/// the last page's granule position (a file whose last page is of another stream — a
/// chained one — has none).
pub fn ogg(f: &mut (impl Read + Seek), size: u64) -> Result<Probe> {
    let head = read_at(f, 0, HEAD)?;
    let (serial, packets) = ogg_packets(&head, 2);
    let (Some(serial), [id, comment, ..]) = (serial, packets.as_slice()) else {
        bail!("нет заголовков Ogg");
    };
    let (format, rate, channels, skip, comment) = if id.starts_with(b"\x01vorbis") && id.len() >= 30
    {
        let rate = u32::from_le_bytes(id[12..16].try_into()?);
        (
            "Vorbis",
            rate,
            u32::from(id[11]),
            0,
            comment.strip_prefix(b"\x03vorbis"),
        )
    } else if id.starts_with(b"OpusHead") && id.len() >= 19 {
        let skip = u16::from_le_bytes(id[10..12].try_into()?);
        (
            "Opus",
            48_000,
            u32::from(id[9]),
            i64::from(skip),
            comment.strip_prefix(b"OpusTags"),
        )
    } else {
        bail!("не Vorbis и не Opus");
    };
    let tail_at = size.saturating_sub(TAIL);
    let tail = read_at(f, tail_at, TAIL)?;
    let last = (0..tail.len().saturating_sub(27))
        .rev()
        .find_map(|at| page(&tail, at).filter(|&(g, ..)| g >= 0));
    let duration_secs = match last {
        Some((granule, s, ..)) if s == serial => secs(
            u64::try_from(granule.saturating_sub(skip)).unwrap_or(0),
            rate,
        ),
        _ => None,
    };
    Ok(Probe {
        lossless: None,
        stream: Some(StreamInfo {
            format: format.to_owned(),
            sample_rate_hz: rate,
            channels,
            bitrate_kbps: kbps(size, duration_secs),
            detail: None,
        }),
        duration_secs,
        tags: comment
            .map(crate::lossless::vorbis_comment)
            .unwrap_or_default(),
    })
}

/// An AAC file: ADTS (`.aac`: the length from the frames of its start, by their mean
/// size) or MP4 (`.m4a`: the first AAC track of `moov`, its tags in `udta`/`meta`/`ilst`).
pub fn aac(f: &mut (impl Read + Seek), size: u64) -> Result<Probe> {
    let head = read_at(f, 0, HEAD)?;
    if head.get(4..8) == Some(b"ftyp") {
        return mp4(f, size);
    }
    // ADTS, perhaps after an ID3 tag
    let mut at = if head.starts_with(b"ID3") && head.len() >= 10 {
        10 + head[6..10]
            .iter()
            .fold(0usize, |s, &b| s << 7 | usize::from(b & 0x7f))
    } else {
        0
    };
    let start = at;
    let mut cfg = None;
    let mut frames = 0u64;
    while let Some((len, _, blocks, c)) = head.get(at..).and_then(audiocore::aac::adts) {
        cfg.get_or_insert(c);
        frames += blocks as u64;
        at += len.max(7);
    }
    let Some(cfg) = cfg else {
        bail!("нет кадра ADTS");
    };
    let per: u64 = if cfg.short_frame { 960 } else { 1024 };
    let duration_secs = (at > start).then(|| {
        let bytes = size.saturating_sub(start as u64);
        u64::try_from(
            u128::from(bytes) * u128::from(frames) * u128::from(per) / (at - start) as u128,
        )
        .unwrap_or(u64::MAX)
    });
    let duration_secs = duration_secs.and_then(|n| secs(n, cfg.rate));
    Ok(aac_probe(cfg, size, duration_secs, Tags::default()))
}

fn aac_probe(
    cfg: audiocore::aac::Config,
    size: u64,
    duration_secs: Option<u64>,
    tags: Tags,
) -> Probe {
    let format = match (cfg.sbr, cfg.object) {
        (true, _) => "HE-AAC",
        (false, 1) => "AAC Main",
        (false, 4) => "AAC LTP",
        _ => "AAC",
    };
    Probe {
        lossless: None,
        stream: Some(StreamInfo {
            format: format.to_owned(),
            sample_rate_hz: if cfg.sbr { cfg.rate * 2 } else { cfg.rate },
            channels: match cfg.channels {
                7 => 8,
                n => u32::from(n),
            },
            bitrate_kbps: kbps(size, duration_secs),
            detail: None,
        }),
        duration_secs,
        tags,
    }
}

/// The boxes of an MP4 body: type and body.
fn boxes(mut b: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    std::iter::from_fn(move || {
        let (kind, head, len) = audiocore::mp4::header(b)?;
        let len = len
            .map_or(b.len(), |l| usize::try_from(l).unwrap_or(usize::MAX))
            .min(b.len());
        let body = b.get(head..len)?;
        b = &b[len..];
        Some((kind, body))
    })
}

fn child<'a>(b: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(b).find(|(k, _)| k == kind).map(|(_, body)| body)
}

/// The list of an MP4's tags.
fn mp4_ilst(moov: &[u8]) -> Option<&[u8]> {
    child(moov, b"udta")
        .and_then(|u| child(u, b"meta"))
        .and_then(|m| m.get(4..)) // a full box: version and flags
        .and_then(|m| child(m, b"ilst"))
}

/// The cover (`covr`) of an MP4 file, of `max` bytes at most; an ADTS stream has none.
pub(crate) fn mp4_cover(
    f: &mut (impl Read + Seek),
    size: u64,
    max: u64,
) -> Result<Option<Vec<u8>>> {
    let head = read_at(f, 0, 8)?;
    if head.get(4..8) != Some(b"ftyp") {
        return Ok(None);
    }
    let moov = mp4_moov(f, size)?;
    Ok(mp4_ilst(&moov)
        .and_then(|l| child(l, b"covr"))
        .and_then(|c| child(c, b"data"))
        .and_then(|d| d.get(8..))
        .filter(|d| d.len() as u64 <= max)
        .map(<[u8]>::to_vec))
}

/// `©nam`, `©ART`, `©alb`, `aART` of `moov`'s `udta`/`meta`/`ilst`.
fn mp4_tags(moov: &[u8]) -> Tags {
    let mut tags = Tags::default();
    let Some(ilst) = mp4_ilst(moov) else {
        return tags;
    };
    for (kind, item) in boxes(ilst) {
        let Some(text) = child(item, b"data")
            .and_then(|d| d.get(8..))
            .and_then(|v| std::str::from_utf8(v).ok())
            .and_then(some)
        else {
            continue;
        };
        match &kind {
            b"\xa9nam" => tags.title = Some(text),
            b"\xa9ART" => tags.artist = Some(text),
            b"\xa9alb" => tags.album = Some(text),
            b"aART" => tags.album_artist = Some(text),
            _ => {}
        }
    }
    tags
}

/// The body of an MP4 file's `moov`.
fn mp4_moov(f: &mut (impl Read + Seek), size: u64) -> Result<Vec<u8>> {
    // the top-level boxes, by their headers: `moov` before or after the samples
    let mut at = 0u64;
    loop {
        let h = read_at(f, at, 16)?;
        let Some((kind, head, len)) = audiocore::mp4::header(&h) else {
            bail!("нет блока moov");
        };
        let len = len.unwrap_or(size - at);
        if &kind == b"moov" {
            if len > MAX_MOOV {
                bail!("блок moov больше {} МБ", MAX_MOOV >> 20);
            }
            return read_at(f, at + head as u64, len - head as u64);
        }
        at = at
            .checked_add(len)
            .filter(|&a| a < size)
            .context("нет блока moov")?;
    }
}

fn mp4(f: &mut (impl Read + Seek), size: u64) -> Result<Probe> {
    let moov = mp4_moov(f, size)?;
    let track = audiocore::mp4::track(&moov).context("нет дорожки AAC")?;
    let cfg = audiocore::aac::Config::parse(&track.config).context("не AAC")?;
    let duration_secs = match track.edit {
        Some((_, len)) if len > 0 => secs(len, track.movie_timescale),
        _ => secs(track.duration(), track.timescale),
    };
    Ok(aac_probe(cfg, size, duration_secs, mp4_tags(&moov)))
}

/// A VGM file read whole (a `.vgz` unpacked): its length, its chip, the GD3 tag.
pub fn vgm(bytes: &[u8]) -> Result<Probe> {
    let h = audiocore::vgm::header(bytes).context("не VGM")?;
    let chip = if h.ymf262 > 0 {
        "YMF262 (OPL3)"
    } else if h.ym3812 > 0 {
        "YM3812 (OPL2)"
    } else if h.ym3526 > 0 {
        "YM3526 (OPL)"
    } else if h.y8950 > 0 {
        "Y8950 (MSX-AUDIO)"
    } else {
        bail!("VGM без чипа OPL: движок его не играет");
    };
    let tags = Tags {
        title: some(&h.tags.title),
        artist: some(&h.tags.author),
        album: some(&h.tags.game),
        ..Tags::default()
    };
    Ok(Probe {
        lossless: None,
        stream: Some(StreamInfo {
            format: "VGM".to_owned(),
            sample_rate_hz: 0,
            channels: 0,
            bitrate_kbps: 0,
            detail: Some(chip.to_owned()),
        }),
        duration_secs: secs(h.total, audiocore::vgm::VGM_RATE),
        tags,
    })
}

/// A `.vgz` unpacked, at most [`MAX_SYNTH`].
pub fn gunzip(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(bytes)
        .take(MAX_SYNTH + 1)
        .read_to_end(&mut out)
        .context("не распаковывается gzip")?;
    if out.len() as u64 > MAX_SYNTH {
        bail!("распакованный больше {} МБ", MAX_SYNTH >> 20);
    }
    Ok(out)
}

/// A MIDI file read whole: its length (the tempo map's), its format and tracks. No title:
/// the first track's name is mostly "Track 0" or "control track" — the file name says
/// more.
pub fn midi(bytes: &[u8]) -> Result<Probe> {
    let song = audiocore::midi::read(bytes).context("не MIDI")?;
    let format = bytes
        .get(8..10)
        .map_or(0, |b| u16::from_be_bytes([b[0], b[1]]));
    let tracks = bytes
        .get(10..12)
        .map_or(0, |b| u16::from_be_bytes([b[0], b[1]]));
    Ok(Probe {
        lossless: None,
        stream: Some(StreamInfo {
            format: "MIDI".to_owned(),
            sample_rate_hz: 0,
            channels: 0,
            bitrate_kbps: 0,
            detail: Some(format!("SMF {format}, {tracks} tr.")),
        }),
        duration_secs: Some(song.length.round() as u64),
        tags: Tags::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn wav_file(rate: u32, channels: u16, bits: u16, frames: u32) -> Vec<u8> {
        let block = u32::from(channels) * u32::from(bits / 8);
        let mut b = b"RIFF\0\0\0\0WAVE".to_vec();
        let info = b"INFOINAM\x05\0\0\0Song\0\0";
        b.extend(b"LIST");
        b.extend((info.len() as u32).to_le_bytes());
        b.extend(info);
        b.extend(b"fmt \x10\0\0\0\x01\0");
        b.extend(channels.to_le_bytes());
        b.extend(rate.to_le_bytes());
        b.extend((rate * block).to_le_bytes());
        b.extend((block as u16).to_le_bytes());
        b.extend(bits.to_le_bytes());
        b.extend(b"data");
        b.extend((frames * block).to_le_bytes());
        b.resize(b.len() + (frames * block) as usize, 0);
        b
    }

    #[test]
    fn a_wav_files_length_and_name() {
        let b = wav_file(48_000, 2, 24, 48_000 * 3);
        let p = wav(&mut Cursor::new(&b), b.len() as u64).unwrap();
        assert_eq!(p.duration_secs, Some(3));
        let l = p.lossless.unwrap();
        assert_eq!(
            (l.format.as_str(), l.sample_rate_hz, l.bits, l.channels),
            ("WAV", 48_000, 24, 2)
        );
        assert_eq!(p.tags.title.as_deref(), Some("Song"));
    }

    /// An Ogg page of one stream with these packets (each under 255 bytes).
    fn ogg_page(serial: u32, granule: i64, packets: &[&[u8]]) -> Vec<u8> {
        let mut b = b"OggS\0\0".to_vec();
        b.extend(granule.to_le_bytes());
        b.extend(serial.to_le_bytes());
        b.extend([0; 8]); // sequence and CRC: not checked here
        b.push(packets.len() as u8);
        b.extend(packets.iter().map(|p| p.len() as u8));
        for p in packets {
            b.extend(*p);
        }
        b
    }

    #[test]
    fn an_opus_files_length_without_the_pre_skip_and_its_tags() {
        let mut head = b"OpusHead\x01\x02".to_vec();
        head.extend(312u16.to_le_bytes());
        head.extend(44_100u32.to_le_bytes());
        head.extend([0, 0, 0]);
        let mut tags = b"OpusTags".to_vec();
        tags.extend(1u32.to_le_bytes());
        tags.push(b'x');
        tags.extend(1u32.to_le_bytes());
        tags.extend(9u32.to_le_bytes());
        tags.extend(b"TITLE=Abc");
        let mut b = ogg_page(7, 0, &[&head]);
        b.extend(ogg_page(7, 0, &[&tags]));
        b.extend(vec![0; 1000]);
        b.extend(ogg_page(7, 48_000 * 61 + 312, &[b"x"]));
        let p = ogg(&mut Cursor::new(&b), b.len() as u64).unwrap();
        assert_eq!(p.duration_secs, Some(61));
        let s = p.stream.unwrap();
        assert_eq!(
            (s.format.as_str(), s.sample_rate_hz, s.channels),
            ("Opus", 48_000, 2)
        );
        assert_eq!(p.tags.title.as_deref(), Some("Abc"));
    }

    #[test]
    fn a_chained_ogg_has_no_length() {
        let mut id = b"\x01vorbis\0\0\0\0\x02".to_vec();
        id.extend(44_100u32.to_le_bytes());
        id.resize(30, 0);
        let mut b = ogg_page(1, 0, &[&id, b"\x03vorbis"]);
        b.extend(ogg_page(2, 44_100 * 10, &[b"x"]));
        let p = ogg(&mut Cursor::new(&b), b.len() as u64).unwrap();
        assert_eq!(p.stream.unwrap().format, "Vorbis");
        assert_eq!(p.duration_secs, None);
    }

    #[test]
    fn an_adts_files_length_by_its_frames() {
        // LC, 44.1 kHz (index 4), stereo; frames of 200 bytes, 2 s worth
        let frame = |len: usize| {
            let mut f = vec![
                0xFF,
                0xF1,
                0x50,
                0x80 | (len >> 11) as u8,
                (len >> 3) as u8,
                ((len & 7) << 5) as u8 | 0x1F,
                0xFC,
            ];
            f.resize(len, 0);
            f
        };
        let n = 44_100 * 2 / 1024;
        let b: Vec<u8> = (0..n).flat_map(|_| frame(200)).collect();
        let p = aac(&mut Cursor::new(&b), b.len() as u64).unwrap();
        let s = p.stream.unwrap();
        assert_eq!(
            (s.format.as_str(), s.sample_rate_hz, s.channels),
            ("AAC", 44_100, 2)
        );
        assert_eq!(p.duration_secs, Some(2));
    }

    #[test]
    fn a_midi_files_length_from_its_tempo() {
        // format 0, 96 ticks a beat; tempo 500 000 µs (120 bpm); a note for 4 beats
        let mut t = Vec::new();
        t.extend([0x00, 0xFF, 0x03, 0x03]);
        t.extend(b"Tun");
        t.extend([0x00, 0xFF, 0x51, 0x03, 0x07, 0xA1, 0x20]);
        t.extend([0x00, 0x90, 60, 100]);
        t.extend([0x83, 0x00, 0x80, 60, 0]); // 384 ticks later
        t.extend([0x00, 0xFF, 0x2F, 0x00]);
        let mut b = b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk".to_vec();
        b.extend((t.len() as u32).to_be_bytes());
        b.extend(t);
        let p = midi(&b).unwrap();
        assert_eq!(p.duration_secs, Some(2));
        assert_eq!(p.tags.title, None);
        assert_eq!(p.stream.unwrap().detail.as_deref(), Some("SMF 0, 1 tr."));
    }
}
