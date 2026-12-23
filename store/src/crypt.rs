//! rclone's crypt, reading only (its format: rclone.org/crypt, "File formats"): the names,
//! a segment each, by EME over AES-256 in base32; the bytes in blocks of 64 KB, each sealed
//! by XSalsa20-Poly1305 under a nonce that counts them from the file's own. A block that
//! was changed or cut does not open: an error, never wrong sound.

use aes::cipher::{BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};
use aes::{Aes256, Block};
use anyhow::{Result, anyhow};
use crypto_secretbox::aead::AeadInPlace;
use crypto_secretbox::{Nonce, Tag, XSalsa20Poly1305};
use std::io::{self, Read};

/// The file's header: `RCLONE\0\0` and its nonce.
pub const HEAD: usize = 32;
const MAGIC: &[u8; 8] = b"RCLONE\0\0";
/// A block's text, and what it takes in the store with its seal.
pub const BLOCK: usize = 64 << 10;
const SEAL: usize = 16;
pub const SEALED: usize = BLOCK + SEAL;

/// rclone's salt when there is no password2.
const SALT: [u8; 16] = [
    0xa8, 0x0d, 0xf4, 0x3a, 0x8f, 0xbd, 0x03, 0x08, 0xa7, 0xca, 0xb8, 0x3e, 0x58, 0x1f, 0x86, 0xb1,
];

pub enum Names {
    Encrypted,
    /// Names as they are, the files' with this at their end.
    Plain {
        suffix: String,
    },
}

pub struct Cipher {
    data: XSalsa20Poly1305,
    name: Aes256,
    tweak: [u8; 16],
    names: Names,
}

impl Cipher {
    pub fn new(password: &[u8], salt: &[u8], names: Names) -> Result<Self> {
        let mut key = [0u8; 80];
        let params = scrypt::Params::new(14, 8, 1).map_err(|e| anyhow!("scrypt: {e}"))?;
        let salt = if salt.is_empty() { &SALT } else { salt };
        scrypt::scrypt(password, salt, &params, &mut key).map_err(|e| anyhow!("scrypt: {e}"))?;
        let (data, rest) = key.split_at(32);
        let (name, tweak) = rest.split_at(32);
        Ok(Self {
            data: <XSalsa20Poly1305 as crypto_secretbox::KeyInit>::new_from_slice(data)
                .map_err(|e| anyhow!("ключ: {e}"))?,
            name: Aes256::new_from_slice(name).map_err(|e| anyhow!("ключ: {e}"))?,
            tweak: tweak.try_into()?,
            names,
        })
    }

    /// A folder's path as the store has it.
    pub fn path(&self, path: &str) -> String {
        match self.names {
            Names::Plain { .. } => path.to_owned(),
            Names::Encrypted => {
                let all: Vec<_> = path
                    .split('/')
                    .filter(|s| !s.is_empty())
                    .map(|s| self.seal_name(s))
                    .collect();
                all.join("/")
            }
        }
    }

    /// A file's path as the store has it.
    pub fn file(&self, path: &str) -> String {
        match &self.names {
            Names::Plain { suffix } => format!("{path}{suffix}"),
            Names::Encrypted => self.path(path),
        }
    }

    /// A name from the store; `None`: not one of this cipher's.
    pub fn open_name(&self, name: &str, folder: bool) -> Option<String> {
        match &self.names {
            Names::Plain { .. } if folder => Some(name.to_owned()),
            Names::Plain { suffix } => name.strip_suffix(suffix.as_str()).map(str::to_owned),
            Names::Encrypted => {
                let mut b = unbase32(name)?;
                if b.is_empty() || b.len() % 16 != 0 || b.len() > 2048 {
                    return None;
                }
                eme(&self.name, &self.tweak, &mut b, false);
                // PKCS#7
                let pad = usize::from(*b.last()?);
                let text = b
                    .len()
                    .checked_sub(pad)
                    .filter(|_| (1..=16).contains(&pad))?;
                if b[text..].iter().any(|&x| usize::from(x) != pad) {
                    return None;
                }
                b.truncate(text);
                String::from_utf8(b).ok().filter(|n| !n.is_empty())
            }
        }
    }

    fn seal_name(&self, name: &str) -> String {
        let mut b = name.as_bytes().to_vec();
        let pad = 16 - b.len() % 16;
        b.resize(b.len() + pad, pad as u8);
        eme(&self.name, &self.tweak, &mut b, true);
        base32(&b)
    }

    /// The nonce of a file by its header.
    pub fn nonce(head: &[u8]) -> io::Result<[u8; 24]> {
        head.strip_prefix(MAGIC)
            .and_then(|n| n.try_into().ok())
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "не файл rclone crypt"))
    }

    /// Opens block number `n` of a file in place: its text.
    fn open_block<'a>(&self, nonce: &[u8; 24], n: u64, b: &'a mut [u8]) -> io::Result<&'a [u8]> {
        let bad = |why| io::Error::new(io::ErrorKind::InvalidData, why);
        let (tag, text) = b
            .split_at_mut_checked(SEAL)
            .filter(|(_, t)| !t.is_empty())
            .ok_or_else(|| bad("блок обрезан"))?;
        let tag = Tag::clone_from_slice(tag);
        self.data
            .decrypt_in_place_detached(&Nonce::from(add(nonce, n)), b"", text, &tag)
            .map_err(|_| bad("блок не расшифрован: испорчен или другой пароль"))?;
        Ok(text)
    }
}

/// The size of a file's text by its size in the store.
pub fn text_size(stored: u64) -> Option<u64> {
    let body = stored.checked_sub(HEAD as u64)?;
    let (whole, rest) = (body / SEALED as u64, body % SEALED as u64);
    let last = match rest {
        0 => 0,
        r => r.checked_sub(SEAL as u64).filter(|&t| t > 0)?,
    };
    Some(whole * BLOCK as u64 + last)
}

/// Blocks from the store as their text, from block `n` on.
pub struct Opened<R> {
    from: R,
    cipher: std::sync::Arc<Cipher>,
    nonce: [u8; 24],
    n: u64,
    buf: Vec<u8>,
    /// What of `buf` is not handed on yet.
    ready: std::ops::Range<usize>,
}

impl<R: Read> Opened<R> {
    pub fn new(from: R, cipher: std::sync::Arc<Cipher>, nonce: [u8; 24], n: u64) -> Self {
        Self {
            from,
            cipher,
            nonce,
            n,
            buf: vec![0; SEALED],
            ready: 0..0,
        }
    }
}

impl<R: Read> Read for Opened<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.ready.is_empty() {
            let mut got = 0;
            while got < SEALED {
                match self.from.read(&mut self.buf[got..]) {
                    Ok(0) => break,
                    Ok(n) => got += n,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(e) => return Err(e),
                }
            }
            if got == 0 {
                return Ok(0);
            }
            let text = self
                .cipher
                .open_block(&self.nonce, self.n, &mut self.buf[..got])?
                .len();
            self.n += 1;
            self.ready = SEAL..SEAL + text;
        }
        let n = out.len().min(self.ready.len());
        out[..n].copy_from_slice(&self.buf[self.ready.start..self.ready.start + n]);
        self.ready.start += n;
        Ok(n)
    }
}

/// The nonce `n` blocks on: a little-endian number of 24 bytes.
fn add(nonce: &[u8; 24], n: u64) -> [u8; 24] {
    let mut out = *nonce;
    let mut carry = n;
    for b in &mut out {
        let sum = u64::from(*b) + (carry & 0xff);
        *b = sum as u8;
        carry = (carry >> 8) + (sum >> 8);
    }
    out
}

/// AES-256-CTR, the counter big-endian, as Go's.
pub fn ctr(key: &[u8; 32], mut counter: [u8; 16], text: &[u8]) -> Vec<u8> {
    let aes = Aes256::new(&(*key).into());
    let mut out = text.to_vec();
    for piece in out.chunks_mut(16) {
        let mut b = Block::from(counter);
        aes.encrypt_block(&mut b);
        piece.iter_mut().zip(&b).for_each(|(o, k)| *o ^= k);
        counter = u128::from_be_bytes(counter).wrapping_add(1).to_be_bytes();
    }
    out
}

/// EME (ECB-Mix-ECB, Halevi and Rogaway): a wide block cipher, so that names alike at the
/// start are not alike in the store.
fn eme(aes: &Aes256, tweak: &[u8; 16], data: &mut [u8], seal: bool) {
    let run = |b: &mut [u8; 16]| {
        let mut x = Block::from(*b);
        if seal {
            aes.encrypt_block(&mut x);
        } else {
            aes.decrypt_block(&mut x);
        }
        *b = x.into();
    };
    let xor = |a: &mut [u8; 16], b: &[u8; 16]| a.iter_mut().zip(b).for_each(|(a, b)| *a ^= b);
    // the masks come of encryption whichever way it goes
    let mut mask = Block::from([0u8; 16]);
    aes.encrypt_block(&mut mask);
    let mut mask: [u8; 16] = mask.into();
    let (blocks, _) = data.as_chunks_mut::<16>();
    let mut masks = Vec::with_capacity(blocks.len());
    for b in &mut *blocks {
        mask = double(mask);
        masks.push(mask);
        xor(b, &mask);
        run(b);
    }
    let mut mp = *tweak;
    blocks.iter().for_each(|b| xor(&mut mp, b));
    let mut mc = mp;
    run(&mut mc);
    let mut m = mp;
    xor(&mut m, &mc);
    let mut first = mc;
    xor(&mut first, tweak);
    for b in &mut blocks[1..] {
        m = double(m);
        xor(b, &m);
        xor(&mut first, b);
    }
    blocks[0] = first;
    for (b, mask) in blocks.iter_mut().zip(&masks) {
        run(b);
        xor(b, mask);
    }
}

/// Twice, in the field of 2^128, the lowest byte first.
fn double(b: [u8; 16]) -> [u8; 16] {
    let n = u128::from_le_bytes(b);
    ((n << 1) ^ if n >> 127 == 1 { 0x87 } else { 0 }).to_le_bytes()
}

const DIGITS: &[u8; 32] = b"0123456789abcdefghijklmnopqrstuv";

/// base32hex, lower case, no padding.
fn base32(b: &[u8]) -> String {
    let mut out = String::with_capacity(b.len() * 8 / 5 + 1);
    let (mut bits, mut n) = (0u32, 0);
    for &x in b {
        bits = bits << 8 | u32::from(x);
        n += 8;
        while n >= 5 {
            n -= 5;
            out.push(DIGITS[(bits >> n & 31) as usize].into());
        }
    }
    if n > 0 {
        out.push(DIGITS[(bits << (5 - n) & 31) as usize].into());
    }
    out
}

fn unbase32(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 5 / 8);
    let (mut bits, mut n) = (0u32, 0);
    for c in s.bytes() {
        let d = match c.to_ascii_lowercase() {
            c @ b'0'..=b'9' => c - b'0',
            c @ b'a'..=b'v' => c - b'a' + 10,
            _ => return None,
        };
        bits = bits << 5 | u32::from(d);
        n += 5;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(text_size(32), Some(0));
        assert_eq!(text_size(32 + 17), Some(1));
        assert_eq!(text_size(32 + SEALED as u64), Some(65536));
        assert_eq!(text_size(32 + SEALED as u64 + 17), Some(65537));
        // cut in the middle of a seal
        assert_eq!(text_size(32 + 16), None);
        assert_eq!(text_size(31), None);
    }

    #[test]
    fn nonces_carry() {
        let mut n = [0xff; 24];
        n[23] = 0;
        let mut want = [0; 24];
        want[23] = 1;
        assert_eq!(add(&n, 1), want);
        assert_eq!(add(&[0; 24], 0x1_02_03)[..4], [3, 2, 1, 0]);
    }

    #[test]
    fn names_there_and_back() {
        let c = Cipher::new(b"p", b"", Names::Encrypted).unwrap();
        for n in [
            "a",
            "Обложка.jpg",
            "sixteen bytes ok",
            &"длинное ".repeat(12),
        ] {
            let s = c.seal_name(n);
            assert!(s.bytes().all(|b| DIGITS.contains(&b)));
            assert_eq!(c.open_name(&s, false).as_deref(), Some(n));
        }
        assert_eq!(c.open_name("not-ours", false), None);
        assert_eq!(c.open_name(&base32(&[7; 16]), false), None);
    }
}
