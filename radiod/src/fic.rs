//! The fast information channel: its soft bits → FIBs (depuncturing, Viterbi, energy
//! dispersal, CRC), and the FIGs that describe the ensemble: its name, the services and
//! their labels, the subchannels and their protection.

use crate::tables::{self, FIC_BLOCKS, FIC_SYMBOLS, SYMBOL_BITS};
use crate::viterbi::Viterbi;
use std::collections::BTreeMap;

/// A subchannel of the MSC (FIG 0/1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Subchannel {
    pub id: u8,
    /// Its start and size in capacity units.
    pub start: u16,
    pub size: u16,
    pub protection: Protection,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protection {
    /// Equal error protection: profile A (false) or B (true), level 1..=4.
    Eep { b: bool, level: u8 },
    /// Unequal error protection: the index of table 8.
    Uep { index: u8 },
}

impl Subchannel {
    /// The bit rate (kbit/s), where the protection says it.
    pub fn bitrate(&self) -> Option<u32> {
        let size = self.size as u32;
        match self.protection {
            Protection::Eep { b: false, level } => {
                let per = [12, 8, 6, 4][level as usize - 1];
                size.is_multiple_of(per).then(|| size / per * 8)
            }
            Protection::Eep { b: true, level } => {
                let per = [27, 21, 18, 15][level as usize - 1];
                size.is_multiple_of(per).then(|| size / per * 32)
            }
            Protection::Uep { .. } => None,
        }
    }
}

/// A service and its audio component (FIG 0/2, 1/1).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Service {
    pub id: u32,
    pub label: Option<String>,
    /// The primary audio component's subchannel, and whether it is DAB+ (ASCTy 63).
    pub subchannel: Option<u8>,
    pub dab_plus: bool,
}

/// What the FIC has told so far.
#[derive(Clone, Debug, Default)]
pub struct Ensemble {
    pub id: Option<u16>,
    pub label: Option<String>,
    pub services: BTreeMap<u32, Service>,
    pub subchannels: BTreeMap<u8, Subchannel>,
    /// FIBs decoded and how many failed their CRC.
    pub fibs: u64,
    pub fib_errors: u64,
}

impl Ensemble {
    /// Every service has a label and a known subchannel.
    pub fn complete(&self) -> bool {
        self.label.is_some()
            && !self.services.is_empty()
            && self.services.values().all(|s| {
                s.label.is_some()
                    && s.subchannel
                        .is_some_and(|id| self.subchannels.contains_key(&id))
            })
    }
}

pub struct Fic {
    mask: Vec<bool>,
    prbs: Vec<u8>,
    viterbi: Viterbi,
    soft: Vec<i8>,
    bits: Vec<u8>,
}

impl Default for Fic {
    fn default() -> Self {
        Fic::new()
    }
}

impl Fic {
    pub fn new() -> Fic {
        let mask = tables::puncturing(&[(21, 16), (3, 15)]);
        Fic {
            prbs: tables::prbs(768),
            mask,
            viterbi: Viterbi::new(),
            soft: Vec::new(),
            bits: Vec::new(),
        }
    }

    /// Decodes one frame's FIC soft bits into `ensemble`.
    pub fn frame(&mut self, soft: &[i8], ensemble: &mut Ensemble) {
        debug_assert_eq!(soft.len(), FIC_SYMBOLS * SYMBOL_BITS);
        let block = soft.len() / FIC_BLOCKS;
        for b in soft.chunks_exact(block) {
            self.soft.clear();
            let mut it = b.iter();
            for &sent in &self.mask {
                self.soft
                    .push(if sent { *it.next().unwrap_or(&0) } else { 0 });
            }
            self.bits.clear();
            self.viterbi.decode(&self.soft, &mut self.bits);
            let mut bytes = [0u8; 96];
            for (i, (&bit, &p)) in self.bits.iter().zip(&self.prbs).enumerate() {
                bytes[i / 8] |= (bit ^ p) << (7 - i % 8);
            }
            for fib in bytes.as_chunks::<32>().0 {
                ensemble.fibs += 1;
                if tables::crc16_ok(fib) {
                    figs(&fib[..30], ensemble);
                } else {
                    ensemble.fib_errors += 1;
                }
            }
        }
    }
}

/// The FIGs of one FIB's 30 data bytes.
fn figs(mut data: &[u8], e: &mut Ensemble) {
    while let Some((&head, rest)) = data.split_first() {
        if head == 0xff {
            return;
        }
        let kind = head >> 5;
        let len = (head & 0x1f) as usize;
        if len > rest.len() {
            return;
        }
        let body = &rest[..len];
        match kind {
            0 => fig0(body, e),
            1 => fig1(body, e),
            _ => {}
        }
        data = &rest[len..];
    }
}

fn fig0(body: &[u8], e: &mut Ensemble) {
    let Some((&head, d)) = body.split_first() else {
        return;
    };
    let pd = head & 0x20 != 0;
    match head & 0x1f {
        0 if d.len() >= 2 => e.id = Some(u16::from_be_bytes([d[0], d[1]])),
        1 => {
            let mut d = d;
            while d.len() >= 3 {
                let id = d[0] >> 2;
                let start = (((d[0] & 3) as u16) << 8) | d[1] as u16;
                let long = d[2] & 0x80 != 0;
                if long {
                    if d.len() < 4 {
                        return;
                    }
                    let option = (d[2] >> 4) & 7;
                    let level = ((d[2] >> 2) & 3) + 1;
                    let size = (((d[2] & 3) as u16) << 8) | d[3] as u16;
                    if option <= 1 {
                        let protection = Protection::Eep {
                            b: option == 1,
                            level,
                        };
                        e.subchannels.insert(
                            id,
                            Subchannel {
                                id,
                                start,
                                size,
                                protection,
                            },
                        );
                    }
                    d = &d[4..];
                } else {
                    let index = d[2] & 0x3f;
                    let size = UEP_SIZES.get(index as usize).copied().unwrap_or(0);
                    e.subchannels.insert(
                        id,
                        Subchannel {
                            id,
                            start,
                            size,
                            protection: Protection::Uep { index },
                        },
                    );
                    d = &d[3..];
                }
            }
        }
        2 => {
            let mut d = d;
            let id_len = if pd { 4 } else { 2 };
            while d.len() > id_len {
                let id = d[..id_len].iter().fold(0u32, |a, &b| (a << 8) | b as u32);
                let count = (d[id_len] & 0x0f) as usize;
                let comps = &d[id_len + 1..];
                if comps.len() < 2 * count {
                    return;
                }
                let service = e.services.entry(id).or_insert_with(|| Service {
                    id,
                    ..Service::default()
                });
                for c in comps[..2 * count].as_chunks::<2>().0 {
                    let tmid = c[0] >> 6;
                    let primary = c[1] & 0x02 != 0;
                    if tmid == 0 && (primary || service.subchannel.is_none()) {
                        service.dab_plus = c[0] & 0x3f == 63;
                        service.subchannel = Some(c[1] >> 2);
                    }
                }
                d = &comps[2 * count..];
            }
        }
        _ => {}
    }
}

fn fig1(body: &[u8], e: &mut Ensemble) {
    let Some((&head, d)) = body.split_first() else {
        return;
    };
    let charset = head >> 4;
    match head & 7 {
        0 if d.len() >= 18 => e.label = Some(label(&d[2..18], charset)),
        1 if d.len() >= 18 => {
            let id = u16::from_be_bytes([d[0], d[1]]) as u32;
            let s = e.services.entry(id).or_insert_with(|| Service {
                id,
                ..Service::default()
            });
            s.label = Some(label(&d[2..18], charset));
        }
        _ => {}
    }
}

/// A 16-character label: EBU Latin (charset 0, ASCII in its lower half) or UTF-8 (15);
/// control bytes (stations pad with NULs) dropped.
fn label(bytes: &[u8], charset: u8) -> String {
    let text: String = if charset == 15 {
        String::from_utf8_lossy(bytes)
            .chars()
            .filter(|c| !c.is_control())
            .collect()
    } else {
        bytes
            .iter()
            .filter(|&&b| b >= 0x20)
            .map(|&b| {
                if b.is_ascii() {
                    b as char
                } else {
                    ebu_latin(b)
                }
            })
            .collect()
    };
    text.trim_end().to_string()
}

/// The upper half of the EBU Latin set (ETSI TS 101 756, table 1): the commonest letters.
fn ebu_latin(b: u8) -> char {
    match b {
        0x80 => 'á',
        0x81 => 'à',
        0x82 => 'é',
        0x83 => 'è',
        0x84 => 'í',
        0x85 => 'ì',
        0x86 => 'ó',
        0x87 => 'ò',
        0x88 => 'ú',
        0x89 => 'ù',
        0x8a => 'Ñ',
        0x8b => 'Ç',
        0x8c => 'Ş',
        0x8d => 'β',
        0x8e => '¡',
        0x8f => 'Ĳ',
        0x90 => 'â',
        0x91 => 'ä',
        0x92 => 'ê',
        0x93 => 'ë',
        0x94 => 'î',
        0x95 => 'ï',
        0x96 => 'ô',
        0x97 => 'ö',
        0x98 => 'û',
        0x99 => 'ü',
        0x9a => 'ñ',
        0x9b => 'ç',
        0x9c => 'ş',
        0x9d => 'ğ',
        0x9e => 'ı',
        0x9f => 'ĳ',
        _ => '?',
    }
}

/// Sizes (CUs) of the UEP table's 64 entries (table 8).
const UEP_SIZES: [u16; 64] = [
    16, 21, 24, 29, 35, 24, 29, 35, 42, 52, 29, 35, 42, 52, 32, 42, 48, 58, 70, 40, 52, 58, 70, 84,
    48, 58, 70, 84, 104, 58, 70, 84, 104, 64, 84, 96, 116, 140, 80, 104, 116, 140, 168, 96, 116,
    140, 168, 208, 116, 140, 168, 208, 232, 128, 168, 192, 232, 280, 160, 208, 280, 192, 280, 416,
];
