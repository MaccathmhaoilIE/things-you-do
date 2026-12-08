//! The FM-1 as Things you do's panel: buttons choose a page, K1..K4 turn its four parameters, SELECT steps through
//! the pages, PRESETS loads the stored patches, MASTER is the volume, OCT-/OCT+ shift the keys. The FM-1's knobs
//! are endless encoders: a detent is a step, a quick turn a bigger one.
//!
//! | Button | Page |
//! | --- | --- |
//! | FX (OSC) | OSC 1, again OSC 2, OSC 3 |
//! | SEL (MIX) | MIXER, again MODULATE |
//! | ENV | FILTER ENV, again LOUD ENV |
//! | LFO | the LFO's pages, again the next: LFOn, SHAPE, DEST, DEST2; ALGO picks the LFO (1..4) |
//! | EDIT (FILT) | FILTER, again FILTER 2 (DRIVE, FEEDBACK, MODE, POLES) |
//! | FX | OSC 1, OSC1 SHAPE (WAVE MODE, SHAPE, MOD), OSC 2, OSC2 SHAPE (and SYNC), OSC 3, OSC3 SHAPE (and SYNC) |
//! | ARP | ARP (ON, RATE, ORDER, OCTAVES), again ARP 2 (GATE, SWING, HOLD) |
//! | GLO | GLOBAL (GLIDE, PRIORITY, BEND, TEMPO), again OUTPUT (VOLUME, LEVEL), POLY (PLAY, VOICES, DOUBLE, DETUNE), CHARACTER (ENTROPY, SPREAD, INNER, PLACE), SETUP (the unit's MAX VOICES, QUALITY and CPU meter) |
//! | HOME (PATCH) | PATCHES: the 16 slots; K1 picks where SAVE stores; HOME there twice: the factory bank back |
//! | SAVE | once: SAVE TO (K1's slot)?; again within 5 s: stored |
//!
//! The sound being edited is kept in the flash 1.5 s after the last change, so it comes back after a restart.

use crate::abi::btn;
use crate::engine::{MAX_VOICES, Quality};
use crate::params::{ARP_PAGE, CHAR_PAGE, LFO_PAGE0, LFOS, PAGES, PARAMS, POLY_PAGE, Patch, SHAPE_PAGE0};
use crate::store::{SLOTS, Store};

/// Live labels (FM1VST docs/DYNAMIC-LABELS.md): 49 slots of 10 characters and a NUL.
pub const LABELS: usize = 49;
const LBL_KNOB0: usize = 0;
/// The OUTPUT page: K1 VOLUME and K2 LEVEL (the patch's).
pub const OUTPUT_PAGE: usize = 10;
/// The PATCHES page, after the parameter pages.
pub const PATCH_PAGE: usize = PAGES.len();
/// The SETUP page, last: the unit's settings, not a patch's: K1 MAX VOICES (1..10: the most voices running at once,
/// a DOUBLE note's two), K2 QUALITY (FULL, LITE, ECO), K3 the CPU meter.
pub const VOICES_PAGE: usize = PAGES.len() + 1;
pub const NPAGES: usize = PAGES.len() + 2;
/// A detent within this many device ms of the last on the same knob counts as part of a quick turn.
const QUICK_MS: u32 = 40;
/// The edit is written to the flash this long after its last change.
const KEEP_MS: u32 = 1500;
/// SAVE's second press counts within this long of its first.
const ARM_MS: u32 = 5000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Msg {
    None,
    Armed(usize),
    Saved(usize),
    Loaded(usize),
    NoneStored,
    FactoryArmed,
    Factory,
}

pub struct Ui {
    pub store: Store,
    pub page: usize,
    /// The slot SAVE stores to (K1 on the PATCHES page).
    pub cursor: usize,
    pub msg: Msg,
    /// The patch changed since the engine last took it; the screen needs a full redraw; the flash image needs
    /// writing.
    pub patch_dirty: bool,
    /// VOICES changed since the engine last took it.
    pub voices_dirty: bool,
    pub screen_dirty: bool,
    pub flash_write: bool,
    pub labels_epoch: u32,
    pub labels: [[u8; 11]; LABELS],
    last_turn: [u32; 4],
    /// The LFO the LFO button and ALGO are on (0..3).
    pub lfo: usize,
    /// The CPU meter's last reading: average and peak, % of the audio's time; whether the footer shows it yet.
    pub cpu: (u32, u32),
    pub cpu_dirty: bool,
    keep_at: Option<u32>,
    armed_at: Option<u32>,
    factory_at: Option<u32>,
    ms: u32,
}

impl Ui {
    pub fn new(store: Store) -> Ui {
        let mut u = Ui {
            cursor: store.current,
            store,
            page: 0,
            msg: Msg::None,
            patch_dirty: true,
            voices_dirty: true,
            screen_dirty: true,
            flash_write: false,
            labels_epoch: 0,
            labels: [[0; 11]; LABELS],
            last_turn: [0; 4],
            lfo: 0,
            cpu: (0, 0),
            cpu_dirty: false,
            keep_at: None,
            armed_at: None,
            factory_at: None,
            ms: 0,
        };
        u.relabel();
        u
    }

    pub fn patch(&self) -> &Patch {
        &self.store.edit
    }

    /// The device clock: the edit kept once quiet, SAVE disarmed once its time is up.
    pub fn tick(&mut self, ms: u32) {
        self.ms = ms;
        if self.keep_at.is_some_and(|at| ms.wrapping_sub(at) < u32::MAX / 2) {
            self.keep_at = None;
            self.flash_write = true;
        }
        if self.armed_at.is_some_and(|at| ms.wrapping_sub(at) >= ARM_MS)
            || self.factory_at.is_some_and(|at| ms.wrapping_sub(at) >= ARM_MS)
        {
            self.disarm();
        }
    }

    /// Write the edit now if it is waiting (flash_sync).
    pub fn keep_now(&mut self) {
        if self.keep_at.take().is_some() {
            self.flash_write = true;
        }
    }

    fn disarm(&mut self) {
        let a = self.armed_at.take().is_some();
        let f = self.factory_at.take().is_some();
        if a || f {
            self.msg = Msg::None;
            self.screen_dirty = true;
        }
    }

    /// HOME on the PATCHES page: the first press asks, the second puts the factory bank back in every slot (the
    /// sound being edited stays as it is).
    fn factory(&mut self) {
        if self.factory_at.take().is_some() {
            let fresh = Store::default();
            self.store.slots = fresh.slots;
            self.msg = Msg::Factory;
            self.keep_at = None;
            self.flash_write = true;
        } else {
            self.armed_at = None;
            self.factory_at = Some(self.ms);
            self.msg = Msg::FactoryArmed;
        }
        self.screen_dirty = true;
    }

    pub fn set_page(&mut self, page: usize) {
        let page = page % NPAGES;
        if (LFO_PAGE0..LFO_PAGE0 + 4 * LFOS).contains(&page) {
            self.lfo = (page - LFO_PAGE0) / 4;
        }
        if page != self.page {
            self.page = page;
            self.screen_dirty = true;
            self.relabel();
        }
    }

    /// A button pressed, by its label (FM1P_B_*).
    pub fn button(&mut self, label: usize) {
        if label == btn::HOME && self.page == PATCH_PAGE {
            return self.factory();
        }
        if label != btn::SAVE {
            self.disarm();
        }
        let p = self.page;
        let to = match label {
            // OSC 1, its SHAPE page, OSC 2, its, OSC 3, its
            btn::FX => match p {
                0..=2 => SHAPE_PAGE0 + p,
                _ if (SHAPE_PAGE0..SHAPE_PAGE0 + 3).contains(&p) => (p - SHAPE_PAGE0 + 1) % 3,
                _ => 0,
            },
            btn::ARP => {
                if p == ARP_PAGE {
                    ARP_PAGE + 1
                } else {
                    ARP_PAGE
                }
            }
            btn::SEL => {
                if p == 3 {
                    4
                } else {
                    3
                }
            }
            btn::ENV => {
                if p == 7 {
                    8
                } else {
                    7
                }
            }
            btn::LFO => {
                if (LFO_PAGE0..LFO_PAGE0 + 4 * LFOS).contains(&p) {
                    let q = p - LFO_PAGE0;
                    LFO_PAGE0 + q / 4 * 4 + (q % 4 + 1) % 4
                } else {
                    LFO_PAGE0 + 4 * self.lfo
                }
            }
            btn::EDIT => {
                if p == 5 {
                    6
                } else {
                    5
                }
            }
            btn::GLO => match p {
                9 => OUTPUT_PAGE,
                OUTPUT_PAGE => POLY_PAGE,
                POLY_PAGE => CHAR_PAGE,
                CHAR_PAGE => VOICES_PAGE,
                _ => 9,
            },
            btn::HOME => PATCH_PAGE,
            btn::SAVE => return self.save(),
            _ => return,
        };
        self.set_page(to);
    }

    /// SAVE: the first press asks (on the PATCHES page), the second stores the edit in the cursor's slot.
    fn save(&mut self) {
        self.factory_at = None;
        if self.armed_at.is_some() {
            self.armed_at = None;
            self.store.slots[self.cursor] = Some(self.store.edit);
            self.store.current = self.cursor;
            self.msg = Msg::Saved(self.cursor);
            self.keep_at = None;
            self.flash_write = true;
        } else {
            self.armed_at = Some(self.ms);
            self.msg = Msg::Armed(self.cursor);
            self.set_page(PATCH_PAGE);
        }
        self.screen_dirty = true;
    }

    /// SELECT's detents: the previous or next page.
    pub fn select(&mut self, detents: i32) {
        if detents != 0 {
            self.disarm();
            self.set_page((self.page as i32 + detents).rem_euclid(NPAGES as i32) as usize);
        }
    }

    /// ALGO's detents: the next or previous LFO, on the same page of it (on an LFO page; elsewhere it picks which
    /// LFO the LFO button opens).
    pub fn algo(&mut self, detents: i32) {
        if detents == 0 {
            return;
        }
        self.lfo = (self.lfo as i32 + detents).rem_euclid(LFOS as i32) as usize;
        if (LFO_PAGE0..LFO_PAGE0 + 4 * LFOS).contains(&self.page) {
            let sub = (self.page - LFO_PAGE0) % 4;
            self.set_page(LFO_PAGE0 + 4 * self.lfo + sub);
        }
    }

    /// PRESETS's detents: load the next (or previous) stored patch, shown on the PATCHES page.
    pub fn presets(&mut self, detents: i32) {
        if detents == 0 {
            return;
        }
        self.disarm();
        let mut at = self.store.current;
        for _ in 0..detents.unsigned_abs().min(SLOTS as u32) {
            match self.store.next_stored(at, detents) {
                Some(k) => at = k,
                None => {
                    self.msg = Msg::NoneStored;
                    self.set_page(PATCH_PAGE);
                    self.screen_dirty = true;
                    return;
                }
            }
        }
        self.load(at);
    }

    /// Load slot `k` into the edit (if it holds a patch).
    pub fn load(&mut self, k: usize) {
        let Some(p) = self.store.slots[k] else { return };
        self.store.edit = p;
        self.store.current = k;
        self.cursor = k;
        self.msg = Msg::Loaded(k);
        self.patch_dirty = true;
        self.screen_dirty = true;
        self.keep_at = Some(self.ms.wrapping_add(KEEP_MS));
        self.set_page(PATCH_PAGE);
    }

    /// K1..K4 (`k` 0..3) turned `detents` at device ms `ms`.
    pub fn knob(&mut self, k: usize, detents: i32, ms: u32) {
        if detents == 0 || k > 3 {
            return;
        }
        if self.page == VOICES_PAGE {
            match k {
                0 => {
                    let v = (i32::from(self.store.voices) + detents).clamp(1, MAX_VOICES as i32) as u8;
                    if v != self.store.voices {
                        self.store.voices = v;
                        self.voices_dirty = true;
                    }
                }
                1 => {
                    let q = Quality::from_index((self.store.quality.index() as i32 + detents).clamp(0, 2) as usize);
                    if q != self.store.quality {
                        self.store.quality = q;
                        self.voices_dirty = true;
                    }
                }
                2 => self.store.meter = detents > 0,
                _ => return,
            }
            self.screen_dirty = true;
            self.keep_at = Some(ms.wrapping_add(KEEP_MS));
            return;
        }
        if self.page != PATCH_PAGE && k >= PAGES[self.page].count {
            return;
        }
        if self.page == PATCH_PAGE {
            if k == 0 {
                self.cursor = (self.cursor as i32 + detents).rem_euclid(SLOTS as i32) as usize;
                if let Some(at) = self.armed_at.as_mut() {
                    *at = ms;
                    self.msg = Msg::Armed(self.cursor);
                }
                self.screen_dirty = true;
            }
            return;
        }
        let i = PAGES[self.page].first + k;
        let quick = detents.abs() >= 2 || ms.wrapping_sub(self.last_turn[k]) < QUICK_MS;
        self.last_turn[k] = ms;
        if self.store.edit.nudge(i, detents * PARAMS[i].detent(quick)) {
            self.patch_dirty = true;
            self.screen_dirty = true;
            self.keep_at = Some(ms.wrapping_add(KEEP_MS));
        }
    }

    /// The knobs' live labels for this page; the buttons keep their names (the descriptor's).
    fn relabel(&mut self) {
        self.labels = [[0; 11]; LABELS];
        put(&mut self.labels[LBL_KNOB0], "PAGE");
        put(&mut self.labels[LBL_KNOB0 + 1], "LFO");
        put(&mut self.labels[LBL_KNOB0 + 2], "PATCH");
        if self.page == PATCH_PAGE {
            put(&mut self.labels[LBL_KNOB0 + 3], "SLOT");
        } else if self.page == VOICES_PAGE {
            put(&mut self.labels[LBL_KNOB0 + 3], "MAX VOICES");
            put(&mut self.labels[LBL_KNOB0 + 4], "QUALITY");
            put(&mut self.labels[LBL_KNOB0 + 5], "CPU METER");
        } else {
            let pg = &PAGES[self.page];
            for k in 0..pg.count {
                put(&mut self.labels[LBL_KNOB0 + 3 + k], PARAMS[pg.first + k].name);
            }
        }
        put(&mut self.labels[LBL_KNOB0 + 7], "VOLUME");
        self.labels_epoch = self.labels_epoch.wrapping_add(1).max(1);
    }
}

fn put(slot: &mut [u8; 11], s: &str) {
    for (d, c) in slot.iter_mut().zip(s.bytes().take(10)) {
        *d = c.to_ascii_uppercase();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::id;

    #[test]
    fn buttons_and_select_move_pages() {
        let mut u = Ui::new(Store::default());
        u.button(btn::FX);
        assert_eq!(u.page, SHAPE_PAGE0);
        u.button(btn::FX);
        assert_eq!(u.page, 1);
        for _ in 0..4 {
            u.button(btn::FX);
        }
        assert_eq!(u.page, 0);
        u.button(btn::ARP);
        assert_eq!(u.page, ARP_PAGE);
        u.button(btn::ARP);
        assert_eq!(u.page, ARP_PAGE + 1);
        u.button(btn::FX);
        u.button(btn::ENV);
        assert_eq!(u.page, 7);
        u.button(btn::ENV);
        assert_eq!(u.page, 8);
        u.button(btn::EDIT);
        u.button(btn::EDIT);
        assert_eq!(u.page, 6);
        u.select(-8);
        assert_eq!(u.page, PATCH_PAGE);
        u.select(1);
        assert_eq!(u.page, VOICES_PAGE);
        u.select(1);
        assert_eq!(u.page, 0);
        u.button(btn::LFO);
        assert_eq!(u.page, LFO_PAGE0);
        u.button(btn::LFO);
        assert_eq!(u.page, LFO_PAGE0 + 1);
        u.algo(2);
        assert_eq!((u.lfo, u.page), (2, LFO_PAGE0 + 9));
        u.button(btn::LFO);
        u.button(btn::LFO);
        u.button(btn::LFO);
        assert_eq!(u.page, LFO_PAGE0 + 8);
        u.button(btn::GLO);
        u.button(btn::GLO);
        assert_eq!(u.page, OUTPUT_PAGE);
        u.button(btn::GLO);
        assert_eq!(u.page, POLY_PAGE);
        u.button(btn::GLO);
        assert_eq!(u.page, CHAR_PAGE);
        u.button(btn::GLO);
        assert_eq!(u.page, VOICES_PAGE);
        u.button(btn::GLO);
        assert_eq!(u.page, 9);
        u.button(btn::HOME);
        assert_eq!(u.page, PATCH_PAGE);
    }

    #[test]
    fn knobs_step_and_accelerate() {
        let mut u = Ui::new(Store::default());
        u.button(btn::EDIT);
        let c = u.patch().v[id::CUTOFF];
        u.knob(0, 1, 1000);
        assert_eq!(u.patch().v[id::CUTOFF], c + 10);
        u.knob(0, 1, 1010);
        assert_eq!(u.patch().v[id::CUTOFF], c + 60);
        let k = u.patch().v[id::KBD];
        u.knob(3, 1, 2000);
        assert_eq!(u.patch().v[id::KBD], k + 1);
        assert!(u.patch_dirty);
        assert_eq!(&u.labels[3][..6], b"CUTOFF");
    }

    #[test]
    fn edit_is_kept_after_a_quiet_spell() {
        let mut u = Ui::new(Store::default());
        u.button(btn::EDIT);
        u.tick(1000);
        u.knob(0, 1, 1000);
        u.tick(2000);
        assert!(!u.flash_write);
        u.tick(2500);
        assert!(u.flash_write);
        assert!(u.store.edited());
    }

    #[test]
    fn save_twice_stores_and_presets_load() {
        let mut u = Ui::new(Store::default());
        u.tick(100);
        u.button(btn::EDIT);
        u.knob(1, 1, 100);
        u.button(btn::SAVE);
        assert_eq!(u.page, PATCH_PAGE);
        u.knob(0, 2, 200);
        assert_eq!(u.msg, Msg::Armed(2));
        u.button(btn::SAVE);
        assert_eq!(u.msg, Msg::Saved(2));
        assert_eq!(u.store.slots[2], Some(u.store.edit));
        assert!(!u.store.edited() && u.flash_write);
        u.presets(1);
        assert_eq!(u.store.current, 3);
        u.presets(-1);
        assert_eq!(u.store.current, 2);
        u.presets(-2);
        assert_eq!(u.store.current, 0);
        assert_eq!(u.store.edit.name(), b"FELT BASS");
        let _ = Patch::default();
    }

    #[test]
    fn home_twice_on_patches_restores_the_factory_bank() {
        let mut u = Ui::new(Store::default());
        u.tick(100);
        u.button(btn::EDIT);
        u.knob(0, 3, 100);
        u.button(btn::SAVE);
        u.button(btn::SAVE);
        assert_ne!(u.store.slots[0], Store::default().slots[0]);
        assert_eq!(u.page, PATCH_PAGE);
        u.button(btn::HOME);
        assert_eq!(u.msg, Msg::FactoryArmed);
        u.button(btn::HOME);
        assert_eq!(u.msg, Msg::Factory);
        assert_eq!(u.store.slots, Store::default().slots);
        assert!(u.flash_write);
    }

    #[test]
    fn voices_page_sets_voices_quality_and_the_meter() {
        let mut u = Ui::new(Store::default());
        u.set_page(VOICES_PAGE);
        u.knob(0, 1, 100);
        u.knob(0, 1, 300);
        u.knob(0, 9, 500);
        assert_eq!(u.store.voices, 10);
        assert!(u.voices_dirty);
        u.voices_dirty = false;
        u.knob(1, 1, 550);
        assert!(u.store.quality == Quality::Eco && u.voices_dirty);
        u.knob(2, 1, 600);
        assert!(u.store.meter);
        u.knob(2, -1, 700);
        assert!(!u.store.meter);
        assert_eq!(&u.labels[3][..10], b"MAX VOICES");
        assert_eq!(&u.labels[4][..7], b"QUALITY");
        // the patch's PLAY, VOICES and DOUBLE on the POLY page decide the voices
        u.set_page(POLY_PAGE);
        u.patch_dirty = false;
        u.knob(0, 1, 750);
        assert!(u.patch().poly() && u.patch_dirty);
        assert_eq!(u.store.voicing(), (4, Quality::Eco));
        u.knob(1, 4, 760);
        assert_eq!(u.store.voicing(), (8, Quality::Eco));
        u.knob(2, 1, 770);
        assert_eq!(u.store.voicing(), (5, Quality::Eco));
        u.knob(0, -1, 780);
        assert_eq!(u.store.voicing(), (1, Quality::Eco));
        u.knob(2, -1, 790);
        assert_eq!(u.store.voicing(), (1, Quality::Full));
    }

    #[test]
    fn save_disarms_after_its_time() {
        let mut u = Ui::new(Store::default());
        u.tick(100);
        u.button(btn::SAVE);
        u.tick(5200);
        assert_eq!(u.msg, Msg::None);
        u.button(btn::SAVE);
        assert_eq!(u.msg, Msg::Armed(0));
    }
}
