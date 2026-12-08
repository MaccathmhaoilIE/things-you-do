//! Patch memory: the firmware's flash image (fm1core.h ABI 2: the core keeps its flash in RAM, the host saves it
//! and boots from it). RemoteFM1 keeps the image, its safety copies and named states; Things you do decides what it
//! means: 48 patch slots (32 before format 4) and the sound being edited.
//!
//! The image, little-endian, `FLASH` bytes, 0xFF past the end of the record:
//!
//! | Offset | Size | What |
//! | --- | --- | --- |
//! | 0 | 4 | magic `MDEE` |
//! | 4 | 2 | format, 4 (format 3, 0.5.0 to 0.8.0's 8 KiB image with 32 slots, is read; formats 1 and 2 are not) |
//! | 6 | 2 | parameters a patch holds, n (107 from 0.8.0, 106 before it: a patch without PLAY reads as MONO, and the
//! factory's newer sounds go into the slots still empty; a later firmware reads what it knows) |
//! | 8 | 1 | the slot loaded last (0..31) |
//! | 9 | 1 | flags: bit 0 = the edit differs from that slot |
//! | 10 | 1 | MAX VOICES, 1..10 (0, as 0.5.0 left it: 1) |
//! | 11 | 1 | flags: bit 0 = the CPU meter on, bits 1-2 = QUALITY (0 FULL, 1 LITE, 2 ECO) |
//! | 12 | p | the sound being edited: a patch, p = 2 n + 8 + 14 bytes: n parameter steps (u16), AUTO GAIN's curve (4 x i16, hundredths of a dB), the name (14 bytes ASCII) |
//! | 12 + p | 48 x (2 + p) | each slot: 1 if stored, then a patch (32 in format 3) |
//! | after | 4 | CRC-32 (IEEE) of everything before it |

use crate::engine::{MAX_VOICES, Quality};
use crate::factory;
use crate::params::{N, NAME_LEN, PARAMS, Patch};

pub const FLASH: usize = 16384;
pub const SLOTS: usize = 48;
/// Format 3's slots.
const SLOTS_3: usize = 32;
const MAGIC: &[u8; 4] = b"MDEE";
const FORMAT: u16 = 4;

#[derive(Clone, PartialEq, Debug)]
pub struct Store {
    pub edit: Patch,
    pub slots: [Option<Patch>; SLOTS],
    pub current: usize,
    /// The unit's settings, not a patch's: MAX VOICES (the most voices running at once, a DOUBLE note's two), QUALITY
    /// and the CPU meter.
    pub voices: u8,
    pub quality: Quality,
    pub meter: bool,
}

impl Default for Store {
    /// A fresh unit: the factory bank from slot 1 (the CA-72's presets), INIT in the last slot, the rest empty;
    /// slot 1 loaded.
    fn default() -> Store {
        let mut slots = [None; SLOTS];
        for (k, s) in slots.iter_mut().enumerate().take(factory::FACTORY.len().min(SLOTS)) {
            *s = Some(factory::patch(k));
        }
        slots[SLOTS - 1] = Some(Patch::default());
        let edit = slots[0].unwrap_or_default();
        Store { edit, slots, current: 0, voices: 4, quality: Quality::Lite, meter: false }
    }
}

impl Store {
    /// The voices the edit plays and their QUALITY: a POLY patch its VOICES, as many as MAX VOICES allows (a DOUBLE
    /// note two of them), at the unit's QUALITY; a MONO patch one voice, FULL without DOUBLE (one FULL voice fits
    /// where 2 do not, as on an iPhone 12), at the unit's QUALITY with it.
    pub fn voicing(&self) -> (usize, Quality) {
        let max = usize::from(self.voices.clamp(1, MAX_VOICES as u8));
        let doubled = self.edit.double().is_some();
        if self.edit.poly() {
            let room = if doubled { (max / 2).max(1) } else { max };
            (self.edit.voices().min(room), self.quality)
        } else if doubled {
            (1, self.quality)
        } else {
            (1, Quality::Full)
        }
    }

    /// Whether the edit differs from the slot it came from.
    pub fn edited(&self) -> bool {
        self.slots[self.current] != Some(self.edit)
    }

    /// The image of this store (the record, then 0xFF to the end, as erased flash).
    pub fn encode(&self, img: &mut [u8; FLASH]) {
        img.fill(0xFF);
        let mut w = 0;
        let mut put = |b: &[u8]| {
            img[w..w + b.len()].copy_from_slice(b);
            w += b.len();
        };
        put(MAGIC);
        put(&FORMAT.to_le_bytes());
        put(&(N as u16).to_le_bytes());
        put(&[
            self.current as u8,
            u8::from(self.edited()),
            self.voices.clamp(1, MAX_VOICES as u8),
            u8::from(self.meter) | (self.quality.index() as u8) << 1,
        ]);
        let patch = |p: &Patch, put: &mut dyn FnMut(&[u8])| {
            for v in p.v {
                put(&v.to_le_bytes());
            }
            for c in p.curve {
                put(&c.to_le_bytes());
            }
            put(&p.name);
        };
        patch(&self.edit, &mut put);
        for s in &self.slots {
            put(&u16::from(s.is_some()).to_le_bytes());
            patch(&s.unwrap_or_default(), &mut put);
        }
        let crc = crc32(&img[..w]);
        img[w..w + 4].copy_from_slice(&crc.to_le_bytes());
    }

    /// The store an image holds, or None (erased, another firmware's, damaged: the CRC fails).
    pub fn decode(img: &[u8]) -> Option<Store> {
        if img.len() < 12 || &img[..4] != MAGIC {
            return None;
        }
        let rd = |at: usize| u16::from_le_bytes([img[at], img[at + 1]]);
        let slots = match rd(4) {
            FORMAT => SLOTS,
            3 => SLOTS_3,
            _ => return None,
        };
        let n = usize::from(rd(6));
        let size = 2 * n + 8 + NAME_LEN;
        let end = 12 + size + slots * (2 + size);
        if n == 0 || end + 4 > img.len() {
            return None;
        }
        let crc = u32::from_le_bytes([img[end], img[end + 1], img[end + 2], img[end + 3]]);
        if crc != crc32(&img[..end]) {
            return None;
        }
        // a patch of n steps: the parameters this firmware knows, each clamped; the rest at their defaults
        let patch = |at: usize| {
            let mut p = Patch::default();
            for (i, v) in p.v.iter_mut().enumerate().take(n.min(N)) {
                *v = rd(at + 2 * i).min(PARAMS[i].max());
            }
            for (i, c) in p.curve.iter_mut().enumerate() {
                *c = rd(at + 2 * n + 2 * i) as i16;
            }
            let name = &img[at + 2 * n + 8..at + 2 * n + 8 + NAME_LEN];
            for (d, &c) in p.name.iter_mut().zip(name) {
                *d = if c.is_ascii_graphic() || c == b' ' { c } else { b' ' };
            }
            p
        };
        let mut s = Store {
            edit: patch(12),
            slots: [None; SLOTS],
            current: usize::from(img[8]).min(slots - 1),
            voices: img[10].clamp(1, MAX_VOICES as u8),
            quality: Quality::from_index(usize::from(img[11] >> 1 & 3)),
            meter: img[11] & 1 == 1,
        };
        for k in 0..slots {
            let at = 12 + size + k * (2 + size);
            if rd(at) == 1 {
                s.slots[k] = Some(patch(at + 2));
            }
        }
        if n < N {
            // (a patch saved before the parameters past its n: a factory sound in its own slot, by its name, takes the
            // factory's values for them, so that its DOUBLE, ENTROPY and the rest come back; the rest keep defaults)
            let fill = |p: &mut Patch, k: usize| {
                if k < factory::FACTORY.len() {
                    let f = factory::patch(k);
                    if f.name == p.name {
                        p.v[n.min(N)..].copy_from_slice(&f.v[n.min(N)..]);
                    }
                }
            };
            for (k, slot) in s.slots.iter_mut().enumerate() {
                if let Some(p) = slot.as_mut() {
                    fill(p, k);
                }
            }
            fill(&mut s.edit, s.current);
        }
        if n < N || slots < SLOTS {
            // (an older firmware's image: the factory sounds it did not have, in their slots if still empty, and INIT)
            for (k, slot) in s.slots.iter_mut().enumerate().take(factory::FACTORY.len().min(SLOTS - 1)) {
                if slot.is_none() {
                    *slot = Some(factory::patch(k));
                }
            }
            if s.slots[SLOTS - 1].is_none() {
                s.slots[SLOTS - 1] = Some(Patch::default());
            }
        }
        Some(s)
    }

    /// The next stored slot from `from` in direction `dir` (+1 / -1), wrapping; None if none is stored.
    pub fn next_stored(&self, from: usize, dir: i32) -> Option<usize> {
        (1..=SLOTS as i32)
            .map(|k| (from as i32 + dir.signum() * k).rem_euclid(SLOTS as i32) as usize)
            .find(|&k| self.slots[k].is_some())
    }
}

/// CRC-32 (IEEE 802.3, reflected, as zip's), bitwise: a few kilobytes at boot and save.
pub fn crc32(b: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &x in b {
        c ^= u32::from(x);
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::id;

    #[test]
    fn the_image_fits() {
        let size = 2 * N + 8 + NAME_LEN;
        assert!(12 + size + SLOTS * (2 + size) + 4 <= FLASH);
    }

    #[test]
    fn crc_known_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn round_trip() {
        let mut s = Store::default();
        s.edit.nudge(id::CUTOFF, 20);
        let mut p = Patch::default();
        p.nudge(id::EMPH, 50);
        p.name = *b"MY SOUND      ";
        s.slots[5] = Some(p);
        s.slots[6] = None;
        s.voices = 7;
        s.meter = true;
        s.quality = Quality::Eco;
        s.current = 5;
        let mut img = [0u8; FLASH];
        s.encode(&mut img);
        assert_eq!(Store::decode(&img), Some(s.clone()));
        assert!(s.edited());
        assert_eq!(img[9], 1);
    }

    #[test]
    fn erased_damaged_and_foreign_images_are_refused() {
        assert_eq!(Store::decode(&[0xFF; FLASH]), None);
        assert_eq!(Store::decode(&[]), None);
        let mut img = [0u8; FLASH];
        Store::default().encode(&mut img);
        img[20] ^= 1;
        assert_eq!(Store::decode(&img), None);
    }

    /// 0.7.0's image (format 3: 32 slots, 106 parameters a patch): its patches come back MONO, the newer factory
    /// sounds fill the empty slots, not the stored ones, and its VOICES and LITE stay.
    #[test]
    fn an_older_image_reads_mono_and_gains_the_poly_presets() {
        let old = 106;
        let mut s = Store::default();
        for k in 19..SLOTS_3 - 1 {
            s.slots[k] = None;
        }
        s.slots[SLOTS_3 - 1] = Some(Patch::default());
        let mut mine = Patch::default();
        mine.name = *b"MINE          ";
        s.slots[20] = Some(mine);
        s.voices = 4;
        let mut img = vec![0xFFu8; FLASH];
        let mut w = Vec::new();
        w.extend_from_slice(MAGIC);
        w.extend_from_slice(&3u16.to_le_bytes());
        w.extend_from_slice(&(old as u16).to_le_bytes());
        w.extend_from_slice(&[0, 0, 4, 2]);
        let put = |w: &mut Vec<u8>, p: &Patch| {
            for v in &p.v[..old] {
                w.extend_from_slice(&v.to_le_bytes());
            }
            for c in p.curve {
                w.extend_from_slice(&c.to_le_bytes());
            }
            w.extend_from_slice(&p.name);
        };
        put(&mut w, &s.edit);
        for slot in &s.slots[..SLOTS_3] {
            w.extend_from_slice(&u16::from(slot.is_some()).to_le_bytes());
            put(&mut w, &slot.unwrap_or_default());
        }
        let crc = crc32(&w);
        w.extend_from_slice(&crc.to_le_bytes());
        img[..w.len()].copy_from_slice(&w);
        let d = Store::decode(&img).expect("0.7.0's image reads");
        assert!(!d.edit.poly() && !d.slots[0].unwrap().poly());
        assert_eq!(d.slots[20].unwrap().name(), b"MINE");
        assert_eq!(d.slots[19].unwrap().name(), b"HORN BLOOM");
        assert!(d.slots[19].unwrap().poly());
        // a factory sound saved before 0.9.0 takes its newer parameters back (DOUBLE, ENTROPY ...)
        assert_eq!(d.slots[10], Some(factory::patch(10)));
        assert_eq!(d.slots[SLOTS - 1].unwrap().name(), b"INIT");
        assert_eq!(d.slots[SLOTS_3 - 1].unwrap().name(), b"INIT");
        assert_eq!((d.voices, d.quality), (4, Quality::Lite));
    }

    #[test]
    fn next_stored_skips_empty() {
        let mut s = Store::default();
        s.slots = [None; SLOTS];
        s.slots[0] = Some(Patch::default());
        s.slots[3] = Some(Patch::default());
        assert_eq!(s.next_stored(0, 1), Some(3));
        assert_eq!(s.next_stored(3, 1), Some(0));
        assert_eq!(s.next_stored(0, -1), Some(3));
    }

    #[test]
    fn a_fresh_unit_has_the_factory_bank() {
        let s = Store::default();
        assert_eq!(s.slots[0].unwrap().name(), b"FELT BASS");
        assert_eq!(s.slots[SLOTS - 1].unwrap().name(), b"INIT");
        assert_eq!(s.slots.iter().filter(|p| p.is_some()).count(), factory::FACTORY.len() + 1);
        assert!(!s.edited());
        let mut img = [0u8; FLASH];
        s.encode(&mut img);
        assert_eq!(Store::decode(&img), Some(s));
    }
}
