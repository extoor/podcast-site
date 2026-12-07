//! Site icons: the letters "FM" in the pixel font of the banner, rainbow colors,
//! a dark offset copy for depth. PNG and ICO are written here directly (scanlines
//! filtered as libpng does, then zlib), so no image crate is needed.

use crate::banner;
use anyhow::Result;

/// The banner gradient (see the `--rainbow` CSS variable), left to right.
const RAINBOW: [[u8; 3]; 8] = [
    [0xff, 0x3b, 0x30],
    [0xff, 0x9a, 0x3c],
    [0xff, 0xf3, 0x5c],
    [0x8d, 0xff, 0x5c],
    [0x5c, 0xff, 0xc8],
    [0x5c, 0xd8, 0xff],
    [0x3b, 0x6b, 0xff],
    [0x1a, 0x2c, 0xff],
];

/// Color of the gradient at `t` (0..=1).
fn rainbow(t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0) * (RAINBOW.len() - 1) as f32;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0..=7
    let i = (t.floor() as usize).min(RAINBOW.len() - 2);
    let f = t - i as f32;
    let (a, b) = (RAINBOW[i], RAINBOW[i + 1]);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // stays in 0..=255
    std::array::from_fn(|k| {
        (f32::from(a[k]) + (f32::from(b[k]) - f32::from(a[k])) * f).round() as u8
    })
}

/// RGBA pixels of a `size`×`size` icon: black background, the letters scaled by a
/// whole number (pixels stay sharp), centered, with a shadow from 32 px up.
pub fn render(size: usize) -> Result<Vec<u8>> {
    let bm = banner::bitmap("FM")?;
    let (gw, gh) = (bm[0].len(), bm.len()); // 15 × 8
    let mut px = vec![0u8; size * size * 4];
    for p in px.chunks_mut(4) {
        p.copy_from_slice(&[0, 0, 0, 255]);
    }
    // Pixels are square on screen, but the font is meant for 2:1 text cells: draw
    // each glyph pixel twice as high as wide, as the page does (`██` per pixel).
    // Touch icons get rounded corners: keep a margin there.
    let room = if size >= 128 {
        size - 2 * (size / 10)
    } else {
        size
    };
    let scale = (room / gw).min(room / (gh * 2)).max(1);
    let (w, h) = (gw * scale, gh * 2 * scale);
    let shadow = if size >= 32 { (scale / 2).max(1) } else { 0 };
    let x0 = size.saturating_sub(w + shadow) / 2;
    let y0 = size.saturating_sub(h + shadow) / 2;
    let mut put = |x: usize, y: usize, c: [u8; 3]| {
        if x < size && y < size {
            let i = (y * size + x) * 4;
            px[i..i + 3].copy_from_slice(&c);
        }
    };
    for pass in [true, false] {
        let off = if pass { shadow } else { 0 };
        if pass && shadow == 0 {
            continue;
        }
        for (gy, row) in bm.iter().enumerate() {
            for (gx, &on) in row.iter().enumerate() {
                if !on {
                    continue;
                }
                for dy in 0..2 * scale {
                    for dx in 0..scale {
                        let (x, y) = (x0 + gx * scale + dx, y0 + gy * 2 * scale + dy);
                        #[allow(clippy::cast_precision_loss)] // small sizes
                        let c = rainbow((x - x0) as f32 / w.max(2).saturating_sub(1) as f32);
                        // the shadow: the same color, dimmed, offset down-right
                        let c = if pass { c.map(|v| v / 3) } else { c };
                        put(x + off, y + off, c);
                    }
                }
            }
        }
    }
    Ok(px)
}

// --- PNG -------------------------------------------------------------------------

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    let len = u32::try_from(data.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&len.to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// The PNG filter byte of each scanline and the row filtered with it: the one of the five
/// filters with the smallest sum of absolute values (the heuristic libpng uses), which
/// leaves runs that compress well.
fn filtered(size: usize, rgba: &[u8]) -> Vec<u8> {
    const BPP: usize = 4;
    let stride = size * BPP;
    let mut out = Vec::with_capacity(size * (stride + 1));
    let zero = vec![0u8; stride];
    let mut prev: &[u8] = &zero;
    for row in rgba.chunks(stride) {
        let mut best: Option<(u64, u8, Vec<u8>)> = None;
        for f in 0..=4u8 {
            let line: Vec<u8> = (0..row.len())
                .map(|i| {
                    let a = if i >= BPP { row[i - BPP] } else { 0 };
                    let b = prev[i];
                    let c = if i >= BPP { prev[i - BPP] } else { 0 };
                    let pred = match f {
                        0 => 0,
                        1 => a,
                        2 => b,
                        #[allow(clippy::cast_possible_truncation)] // a mean of two bytes
                        3 => ((u16::from(a) + u16::from(b)) / 2) as u8,
                        _ => paeth(a, b, c),
                    };
                    row[i].wrapping_sub(pred)
                })
                .collect();
            // the bytes read as signed: small either way round is what compresses
            let cost = line
                .iter()
                .map(|&x| u64::from(x.min(x.wrapping_neg())))
                .sum();
            if best.as_ref().is_none_or(|(c, _, _)| cost < *c) {
                best = Some((cost, f, line));
            }
        }
        if let Some((_, f, line)) = best {
            out.push(f);
            out.extend_from_slice(&line);
        }
        prev = row;
    }
    out
}

/// The Paeth predictor of PNG: whichever of left, up and up-left is nearest to
/// left + up - up-left.
fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = i16::from(a) + i16::from(b) - i16::from(c);
    let (pa, pb, pc) = (
        (p - i16::from(a)).abs(),
        (p - i16::from(b)).abs(),
        (p - i16::from(c)).abs(),
    );
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// A zlib stream of `data` at the best compression.
fn zlib(data: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    // writing into a Vec cannot fail
    let _ = z.write_all(data);
    z.finish().unwrap_or_default()
}

/// A PNG of `size`×`size` RGBA pixels.
pub fn png(size: usize, rgba: &[u8]) -> Vec<u8> {
    let side = u32::try_from(size).unwrap_or(u32::MAX);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&side.to_be_bytes());
    ihdr.extend_from_slice(&side.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8 bit, RGBA, deflate, no filter, no interlace

    let z = zlib(&filtered(size, rgba));
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// An ICO holding PNG images (allowed since Windows Vista, read by all browsers).
pub fn ico(images: &[(usize, Vec<u8>)]) -> Vec<u8> {
    let count = u16::try_from(images.len()).unwrap_or(u16::MAX);
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&count.to_le_bytes());
    let mut offset = 6 + 16 * images.len();
    for (size, data) in images {
        let side = u8::try_from(*size).unwrap_or(0); // 0 means 256
        out.extend_from_slice(&[side, side, 0, 0, 1, 0, 32, 0]);
        out.extend_from_slice(&u32::try_from(data.len()).unwrap_or(u32::MAX).to_le_bytes());
        out.extend_from_slice(&u32::try_from(offset).unwrap_or(u32::MAX).to_le_bytes());
        offset += data.len();
    }
    for (_, data) in images {
        out.extend_from_slice(data);
    }
    out
}

/// The icons drawn once: each under its own name in the root (browsers ask for
/// `/favicon.ico` and `/apple-touch-icon.png` by themselves; kept a day) and a copy named
/// by its contents (`player/<name>.<hash>.<ext>`, kept for good), which the pages link to.
struct Icons {
    files: Vec<(String, Vec<u8>)>,
    urls: Urls,
}

/// Where the pages take the icons from.
pub struct Urls {
    pub favicon: String,
    pub icon_192: String,
    pub apple_touch: String,
}

fn icons() -> &'static Result<Icons, String> {
    static ICONS: std::sync::OnceLock<Result<Icons, String>> = std::sync::OnceLock::new();
    ICONS.get_or_init(|| draw().map_err(|e| format!("{e:#}")))
}

fn draw() -> Result<Icons> {
    let mut ico_images = Vec::new();
    for size in [16, 32, 48] {
        ico_images.push((size, png(size, &render(size)?)));
    }
    let root = [
        ("favicon", "ico", ico(&ico_images)),
        ("icon-192", "png", png(192, &render(192)?)),
        ("apple-touch-icon", "png", png(180, &render(180)?)),
    ];
    let mut files = Vec::new();
    let mut urls = Vec::new();
    for (stem, ext, data) in root {
        let named = crate::engine::content_name("player", stem, ext, &data);
        urls.push(format!("/{named}"));
        files.push((named, data.clone()));
        files.push((format!("{stem}.{ext}"), data));
    }
    let [favicon, icon_192, apple_touch] =
        <[String; 3]>::try_from(urls).map_err(|_| anyhow::anyhow!("иконок не три"))?;
    Ok(Icons {
        files,
        urls: Urls {
            favicon,
            icon_192,
            apple_touch,
        },
    })
}

/// All icon files: path relative to the www root → contents.
pub fn files() -> Result<Vec<(String, Vec<u8>)>> {
    match icons() {
        Ok(i) => Ok(i.files.clone()),
        Err(e) => Err(anyhow::anyhow!("не удалось нарисовать иконки: {e}")),
    }
}

/// The icons' addresses in the pages (the names in the root, should they not draw:
/// the build stops at [`files`] then anyway).
pub fn urls() -> Urls {
    match icons() {
        Ok(i) => Urls {
            favicon: i.urls.favicon.clone(),
            icon_192: i.urls.icon_192.clone(),
            apple_touch: i.urls.apple_touch.clone(),
        },
        Err(_) => Urls {
            favicon: "/favicon.ico".into(),
            icon_192: "/icon-192.png".into(),
            apple_touch: "/apple-touch-icon.png".into(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashed_copies_the_pages_link_to() {
        let files = files().unwrap();
        let u = urls();
        for (url, root) in [
            (&u.favicon, "favicon.ico"),
            (&u.icon_192, "icon-192.png"),
            (&u.apple_touch, "apple-touch-icon.png"),
        ] {
            assert!(url.starts_with("/player/"), "{url}");
            let copy = files.iter().find(|(p, _)| *p == url[1..]).unwrap();
            let plain = files.iter().find(|(p, _)| p == root).unwrap();
            assert_eq!(copy.1, plain.1);
        }
    }

    #[test]
    fn checksums() {
        assert_eq!(crc32(b"IEND"), 0xAE42_6082);
    }

    #[test]
    fn png_and_ico_headers() {
        let p = png(16, &render(16).unwrap());
        assert!(p.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(p.ends_with(&[0xAE, 0x42, 0x60, 0x82])); // IEND crc
        let i = ico(&[(16, p.clone())]);
        assert_eq!(&i[..6], &[0, 0, 1, 0, 1, 0]);
        assert_eq!(&i[22..], &p[..]);
    }

    /// The PNG data unpacked again (zlib, then each scanline's filter undone) gives the
    /// pixels back, and the icons are small now.
    #[test]
    fn png_round_trip() {
        use std::io::Read;
        for size in [16, 180, 192] {
            let rgba = render(size).unwrap();
            let p = png(size, &rgba);
            // IDAT: after the signature (8) and IHDR (25), its length and type
            let at = 8 + 25;
            let len = u32::from_be_bytes(p[at..at + 4].try_into().unwrap()) as usize;
            assert_eq!(&p[at + 4..at + 8], b"IDAT");
            let mut raw = Vec::new();
            flate2::read::ZlibDecoder::new(&p[at + 8..at + 8 + len])
                .read_to_end(&mut raw)
                .unwrap();
            let stride = size * 4;
            let mut out: Vec<u8> = Vec::with_capacity(rgba.len());
            for (y, line) in raw.chunks(stride + 1).enumerate() {
                let (f, line) = (line[0], &line[1..]);
                for i in 0..stride {
                    let a = if i >= 4 { out[y * stride + i - 4] } else { 0 };
                    let b = if y > 0 { out[(y - 1) * stride + i] } else { 0 };
                    let c = if y > 0 && i >= 4 {
                        out[(y - 1) * stride + i - 4]
                    } else {
                        0
                    };
                    let pred = match f {
                        0 => 0,
                        1 => a,
                        2 => b,
                        3 => ((u16::from(a) + u16::from(b)) / 2) as u8,
                        4 => paeth(a, b, c),
                        _ => panic!("filter {f}"),
                    };
                    out.push(line[i].wrapping_add(pred));
                }
            }
            assert_eq!(out, rgba, "{size} px: pixels back");
            // a tiny icon is mostly headers; the big ones shrink many times over
            let most = if size >= 128 {
                rgba.len() / 20
            } else {
                rgba.len() / 2
            };
            assert!(p.len() < most, "{size} px: {} bytes", p.len());
        }
    }

    #[test]
    fn letters_fill_16px() {
        // 15 × 8 pixels; at 16 px the glyphs are 1 wide and 2 high: 15 × 16
        let px = render(16).unwrap();
        let lit = px.chunks(4).filter(|p| p[..3] != [0, 0, 0]).count();
        let font = banner::bitmap("FM").unwrap();
        let on = font.iter().flatten().filter(|&&b| b).count();
        assert_eq!(lit, on * 2);
    }
}
