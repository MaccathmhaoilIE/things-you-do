//! The instrument: CA-72 light voices (`ca72::light::Light`, QUALITY LO), played by the FM-1's keys and by MIDI,
//! rendered at the device's 44.1 kHz into stereo int16.
//!
//! PLAY MONO is the instrument as built: one voice whose own key priority picks the note. PLAY POLY is the CA-72's
//! POLY: each key its own voice (up to the patch's VOICES, capped by the unit's MAX VOICES), chosen as the CA-72
//! chooses (decisions.md R68). As the CA-72 plug-in plays them (its `engine.rs`): each voice has its own character
//! (ENTROPY: its tolerances and drifts, `character.rs`), its place in the stereo field (SPREAD, INNER, PLACE,
//! `place.rs`), and with DOUBLE a twin, the pair DETUNE apart, the output turned down by DOUBLE_TRIM. The LFOs are
//! shared by the voices (as the CA-72's MONO LFOs).
//!
//! Every voice of every QUALITY is built in `Engine::new`; nothing here allocates after it.

use crate::abi::{FS, NKEY, NOTE0};
use crate::arp::{self, Arp};
use crate::character::{Amounts, Character, ENTROPY_KNOBS, out_of_step, voice_seed};
use crate::lfo::{Lfos, STEP};
use crate::params::Patch;
use crate::place::{ALONE, DOUBLE_TRIM, Placement, glide_share, pair_gains, unison_trim, voice_gains};
use ca72::light::{CONTROL_EVERY, Light};
use ca72::tuning::Range;
use ca72::vco::Timed;
use ca72::modulation::{PITCH_WHEEL_SEMITONES, midi_wheel};
use ca72::voice::Panel;

/// The voices built of each QUALITY (POLY's VOICES' top, the CA-72's).
pub const MAX_VOICES: usize = 10;

/// QUALITY: the voice's filter at 8x the rate with CA-72's 79-tap resamplers (FULL), at 2x with 23-tap ones (LITE),
/// or at the rate itself (ECO, no resamplers).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quality {
    #[default]
    Full,
    Lite,
    Eco,
}

impl Quality {
    pub const NAMES: [&'static str; 3] = ["FULL", "LITE", "ECO"];

    pub fn from_index(i: usize) -> Quality {
        match i {
            1 => Quality::Lite,
            2 => Quality::Eco,
            _ => Quality::Full,
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    /// The filter's oversampling and its resamplers' long halfbands.
    fn filter(self) -> (usize, usize) {
        match self {
            Quality::Full => (8, 79),
            Quality::Lite => (2, 23),
            Quality::Eco => (1, 23),
        }
    }
}

/// The instance's seed: each voice's character, noise and oscillators' start drawn from it (the CA-72 draws one an
/// instance; Things you do's is fixed, so a unit plays alike each time).
const SEED: u64 = 0x1ADD_E7B0_0CA7_2D21;

/// A light voice of `q` made voice `k` (twins `MAX_VOICES` on): its noise seeded and its oscillators started where
/// the CA-72's `light_seeded` starts them.
fn light(rate: f64, seed: u64, k: usize, q: Quality) -> Light {
    let (os, taps) = q.filter();
    let mut l = if q == Quality::Full { Light::new(rate) } else { Light::with_filter(rate, os, taps) };
    l.set_seed(voice_seed(seed, k));
    if let Some(at) = out_of_step(k, seed) {
        l.start_oscillators_at(at);
    }
    l
}

/// A voice: its light model and its twin (DOUBLE's), their characters, the panel generation they have, and where
/// they sit.
struct Voice {
    light: Light,
    twin: Light,
    ch: Character,
    twin_ch: Character,
    era: u32,
    twin_era: u32,
    /// The twin plays this note (DOUBLE on at its start), and its keys are the voice's.
    twin_on: bool,
    /// The gains now (gliding to where SPREAD puts them), the voice's and the twin's.
    pan: (f32, f32),
    twin_pan: (f32, f32),
    /// Where they are to sit (worked out once a block or step, and at MONO's scatter's turn).
    to: (f32, f32),
    twin_to: (f32, f32),
    /// MONO's scatter: the trigger closed at the last sample, and its turn among VOICES's places.
    closed: bool,
    turn: Option<usize>,
    /// Samples to the next ENTROPY offsets (the voice takes them once a CONTROL_EVERY: they are drawn then).
    wobble_in: u8,
}

impl Voice {
    fn new(rate: f64, seed: u64, k: usize, q: Quality) -> Voice {
        let j = k + MAX_VOICES;
        Voice {
            light: light(rate, seed, k, q),
            twin: light(rate, seed, j, q),
            ch: Character::new(voice_seed(seed, k), 3, ENTROPY_KNOBS),
            twin_ch: Character::new(voice_seed(seed, j), 3, ENTROPY_KNOBS),
            era: u32::MAX,
            twin_era: u32::MAX,
            twin_on: false,
            pan: (1.0, 1.0),
            twin_pan: (0.0, 0.0),
            to: (1.0, 1.0),
            twin_to: (0.0, 0.0),
            closed: false,
            turn: None,
            wobble_in: 0,
        }
    }

    fn note(&mut self, key: i32, on: bool) {
        self.light.note(key, on);
        if self.twin_on {
            self.twin.note(key, on);
        }
    }

    fn release(&mut self) {
        for k in 0..128 {
            self.light.note(k, false);
            self.twin.note(k, false);
        }
    }
}

/// What a voice plays (POLY only): its key, whether held, and when its note began and was let go (the engine's
/// count of notes).
#[derive(Clone, Copy, Default)]
struct Slot {
    key: Option<i32>,
    held: bool,
    began: u64,
    let_go: u64,
    /// Played: from its note until it falls silent (its key up, its output under SILENT for SILENT_SPAN samples),
    /// as the CA-72's POLY voices; a silent voice is not run. Its output's peak since last reckoned.
    active: bool,
    heard: f32,
}

/// A POLY voice falls silent once its key is up and its output has stayed under this for SILENT_SPAN samples
/// (the CA-72 plug-in's engine.rs `SILENT`, `SILENT_SPAN`).
const SILENT: f32 = 1e-6;
const SILENT_SPAN: u32 = 32;

/// The voicing a patch asks for: ENTROPY's amounts, DOUBLE's half detune (cents), SPREAD, INNER, PLACE, VOICES.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Voicing {
    amounts: Amounts,
    half: Option<f64>,
    spread: f64,
    inner: f64,
    placement: Placement,
    voices: usize,
    /// UNISON: every voice an instrument on every key.
    unison: bool,
}

/// The CA-72 plug-in writes the voice's samples (1.0 = 5 V at the output) times its output gain straight to the
/// host; Things you do does the same, full scale 1.0, with a soft clip above half scale (int16 has no headroom).
pub struct Engine {
    /// Each QUALITY's voices, MAX_VOICES of them; `q` the one playing.
    pools: Vec<Vec<Voice>>,
    q: Quality,
    slots: [Slot; MAX_VOICES],
    /// The voices sounding (1 MONO, else POLY's), and the count of notes (POLY's ages).
    n: usize,
    count: u64,
    /// Samples since the voices' silence was last reckoned.
    span: u32,
    /// The voices' rate (the FM-1's 44.1 kHz; 48 kHz to compare with the CA-72's renders), and a place's glide.
    rate: f64,
    share: f32,
    lfos: Lfos,
    voicing: Voicing,
    /// DRIVE's gain and FEEDBACK's share as the voices have them.
    drive: f64,
    feedback: f64,
    /// The output's gain a step ago (its ramp's start, as the CA-72's engine ramps VOLUME across a step).
    gain_was: f32,
    /// The patch's panel, the panel the voices are to play (wheels and LFOs on it) and its generation.
    panel: Panel,
    base: Panel,
    era: u32,
    /// The panel needs making again (a patch, a wheel).
    dirty: bool,
    keys: u32,
    /// Semitones added to the FM-1's keys (OCT- / OCT+), in octaves.
    octave: i32,
    /// The sounding note of each FM-1 key (so a key let go after an octave change releases what it played).
    key_note: [i8; NKEY],
    /// MIDI: pitch bend -1..1, CC1 0..1, and the range of the bend in semitones.
    bend: f64,
    cc1: f64,
    bend_range: f64,
    /// MASTER, 0..1.
    pub master: f32,
    /// The patch's output gain (LEVEL and AUTO GAIN), and with DOUBLE's and UNISON's trims in it.
    base_gain: f64,
    gain: f32,
    /// The last block's peak (0..1 of full scale), for the screen.
    pub peak: f32,
    /// The arpeggiator (the CA-72's), its settings, TEMPO, and the keys played since the block began (taken at its
    /// start, through the arpeggiator while it is on).
    arp: Arp,
    arp_settings: arp::Settings,
    tempo: f64,
    queue: [(u8, bool); QUEUE],
    queued: usize,
    /// Oscillators 2's and 3's SYNC (their cycles, quarter notes) as the patch has them; the clock (quarter notes at
    /// the block's start, a sample) and the samples into the block.
    sync: [Option<f64>; 3],
    clock: (f64, f64),
    at: usize,
}

/// The keys a block takes at its start (more in one block go straight to the voices).
const QUEUE: usize = 64;

/// The notes the arpeggiator plays in a call, gathered to be played after it.
struct Played {
    e: [(u8, bool); 64],
    n: usize,
}

impl Played {
    fn new() -> Played {
        Played { e: [(0, false); 64], n: 0 }
    }

    fn push(&mut self, key: u8, on: bool) {
        if self.n < self.e.len() {
            self.e[self.n] = (key, on);
            self.n += 1;
        }
    }
}

impl Engine {
    pub fn new() -> Engine {
        Engine::at_rate(FS)
    }

    /// An engine at `rate` Hz, every QUALITY's MAX_VOICES voices built (one sounding, FULL).
    pub fn at_rate(rate: f64) -> Engine {
        Engine::seeded(rate, SEED)
    }

    /// An engine at `rate` Hz whose voices are drawn from `seed` (the CA-72's preset_levels renders take seed 1:
    /// examples/compare.rs draws the same voices).
    pub fn seeded(rate: f64, seed: u64) -> Engine {
        let patch = Patch::default();
        let panel = patch.to_panel();
        let pools = [Quality::Full, Quality::Lite, Quality::Eco]
            .iter()
            .map(|&q| (0..MAX_VOICES).map(|k| Voice::new(rate, seed, k, q)).collect())
            .collect();
        let mut e = Engine {
            pools,
            q: Quality::Full,
            slots: [Slot::default(); MAX_VOICES],
            n: 1,
            count: 0,
            span: 0,
            rate,
            share: glide_share(rate) as f32,
            lfos: Lfos::default(),
            voicing: Voicing::default(),
            drive: 1.0,
            feedback: 0.0,
            gain_was: 1.0,
            panel,
            base: panel,
            era: 0,
            dirty: true,
            keys: 0,
            octave: 0,
            key_note: [-1; NKEY],
            bend: 0.0,
            cc1: 0.0,
            bend_range: 2.0,
            master: 1.0,
            base_gain: 1.0,
            gain: 1.0,
            peak: 0.0,
            arp: Arp::new(0x5eed_ca72),
            arp_settings: arp::Settings::default(),
            tempo: 120.0,
            queue: [(0, false); QUEUE],
            queued: 0,
            sync: [None; 3],
            clock: (0.0, 2.0 / rate),
            at: 0,
        };
        e.set_patch(&patch);
        e
    }

    pub fn panel(&self) -> &Panel {
        &self.panel
    }

    pub fn set_panel(&mut self, p: Panel) {
        self.panel = p;
        self.dirty = true;
    }

    pub fn voices(&self) -> usize {
        self.n
    }

    pub fn quality(&self) -> Quality {
        self.q
    }

    fn pool(&mut self) -> &mut Vec<Voice> {
        &mut self.pools[self.q.index()]
    }

    /// The voices: 1 (MONO: the instrument's own key priority) .. MAX_VOICES (POLY, UNISON). Every note stops.
    pub fn set_voices(&mut self, n: usize) {
        let n = n.clamp(1, MAX_VOICES);
        if n != self.n {
            self.all_off();
            self.n = n;
            self.set_gain();
        }
    }

    /// The output's gain: the patch's, DOUBLE's trim (1/sqrt 2) and UNISON's (1/sqrt of its voices).
    fn set_gain(&mut self) {
        let double = if self.voicing.half.is_some() { DOUBLE_TRIM } else { 1.0 };
        let unison = if self.voicing.unison && self.n > 1 { unison_trim(self.n) } else { 1.0 };
        self.gain = (self.base_gain * double * unison) as f32;
    }

    /// DOUBLE's and UNISON's trims, for the LFOs' output gain.
    fn trim(&self) -> f32 {
        let double = if self.voicing.half.is_some() { DOUBLE_TRIM } else { 1.0 };
        let unison = if self.voicing.unison && self.n > 1 { unison_trim(self.n) } else { 1.0 };
        (double * unison) as f32
    }

    /// QUALITY (its voices built already: nothing is made). Every note stops.
    pub fn set_quality(&mut self, q: Quality) {
        if q == self.q {
            return;
        }
        self.all_off();
        self.q = q;
        let (drive, feedback) = (self.drive, self.feedback);
        for v in self.pool().iter_mut() {
            v.release();
            v.light.set_drive(drive);
            v.twin.set_drive(drive);
            v.light.feedback = feedback;
            v.twin.feedback = feedback;
            v.era = u32::MAX;
            v.twin_era = u32::MAX;
            v.twin_on = false;
        }
        self.slots = [Slot::default(); MAX_VOICES];
    }

    /// A patch: its panel, DRIVE, FEEDBACK, output gain, bend range and voicing; the voices take it at the next block.
    pub fn set_patch(&mut self, patch: &Patch) {
        self.panel = patch.to_panel();
        self.bend_range = patch.bend_range();
        let v = Voicing {
            amounts: Amounts::of(patch.dial(crate::params::id::ENTROPY) / 100.0),
            half: patch.double().map(|c| 0.5 * c.min(100.0)),
            spread: patch.dial(crate::params::id::SPREAD) / 100.0,
            inner: patch.dial(crate::params::id::INNER) / 100.0,
            placement: if patch.v[crate::params::id::PLACE] == 1 { Placement::Centre } else { Placement::Even },
            voices: patch.voices(),
            unison: patch.unison(),
        };
        if v.half.is_none() && self.voicing.half.is_some() {
            // (DOUBLE off: the twins let go, their tails played out)
            for x in self.pools[self.q.index()].iter_mut() {
                for k in 0..128 {
                    x.twin.note(k, false);
                }
            }
        }
        self.voicing = v;
        self.base_gain = patch.output_gain();
        self.set_gain();
        self.drive = patch.drive_gain();
        self.feedback = patch.feedback();
        let (drive, feedback) = (self.drive, self.feedback);
        for x in self.pools[self.q.index()].iter_mut() {
            x.light.set_drive(drive);
            x.twin.set_drive(drive);
            x.light.feedback = feedback;
            x.twin.feedback = feedback;
            if v.amounts.at <= 0.0 && v.half.is_none() {
                x.light.set_offsets([0.0; 3], 0.0);
                x.twin.set_offsets([0.0; 3], 0.0);
            }
        }
        self.lfos.set_patch(patch);
        self.dirty = true;
        let a = |k: usize| patch.v[crate::params::id::ARP + k];
        self.arp_settings = arp::Settings {
            on: a(0) == 1,
            latch: a(6) == 1,
            direction: [arp::Direction::Up, arp::Direction::Down, arp::Direction::UpDown, arp::Direction::Random,
                arp::Direction::Order][usize::from(a(2)).min(4)],
            step: arp::RATES[usize::from(a(1)).min(arp::RATES.len() - 1)].1,
            octaves: (a(3) + 1).clamp(1, u16::from(arp::MOST_OCTAVES)) as u8,
            gate: patch.dial(crate::params::id::ARP + 4) / 100.0,
            swing: patch.dial(crate::params::id::ARP + 5) / 100.0,
        };
        self.tempo = patch.dial(crate::params::id::TEMPO);
        self.sync = patch.osc_sync();
    }

    /// The FM-1's held keys (bit k: key k) as they are now.
    pub fn keys(&mut self, keys: u32) {
        let changed = (keys ^ self.keys) & ((1u32 << NKEY) - 1);
        if changed == 0 {
            return;
        }
        for k in 0..NKEY {
            if changed >> k & 1 == 0 {
                continue;
            }
            if keys >> k & 1 != 0 {
                let note = NOTE0 + k as i32 + 12 * self.octave;
                if (0..128).contains(&note) {
                    self.key_note[k] = note as i8;
                    self.note_on(note);
                }
            } else if self.key_note[k] >= 0 {
                self.note_off(i32::from(self.key_note[k]));
                self.key_note[k] = -1;
            }
        }
        self.keys = keys;
    }

    pub fn octave_now(&self) -> i32 {
        self.octave
    }

    pub fn octave(&mut self, delta: i32) {
        self.octave = (self.octave + delta).clamp(-3, 3);
    }

    /// One USB-MIDI packet (CIN in bits 0..3, the message's bytes from bit 8 up; FM1VST core-glue/common/sysex.h).
    pub fn midi(&mut self, pkt: u32) {
        let cin = pkt & 15;
        let status = (pkt >> 8 & 0xFF) as u8;
        let d1 = (pkt >> 16 & 0x7F) as i32;
        let d2 = (pkt >> 24 & 0x7F) as i32;
        match (cin, status & 0xF0) {
            (0x9, 0x90) if d2 > 0 => self.note_on(d1),
            (0x8, 0x80) | (0x9, 0x90) => self.note_off(d1),
            (0xE, 0xE0) => {
                let v = (d2 << 7 | d1) - 8192;
                self.bend = f64::from(v) / 8192.0;
                self.dirty = true;
            }
            (0xB, 0xB0) => match d1 {
                1 => {
                    self.cc1 = f64::from(d2) / 127.0;
                    self.dirty = true;
                }
                120 | 123 => self.all_off(),
                _ => {}
            },
            _ => {}
        }
    }

    /// Whether any voice has a key down.
    fn any_held(&self) -> bool {
        self.pools[self.q.index()][..self.n].iter().any(|v| v.light.held())
    }

    /// The voice `k` takes the panel it should have (its own tolerances on the voices' panel).
    fn ready(&mut self, k: usize) {
        let (era, base, amount) = (self.era, self.base, self.voicing.amounts.entropy);
        let v = &mut self.pools[self.q.index()][k];
        if v.era != era {
            v.light.set_panel(&v.ch.panel(base, amount));
            v.era = era;
        }
        if v.twin_on && v.twin_era != era {
            v.twin.set_panel(&v.twin_ch.panel(base, amount));
            v.twin_era = era;
        }
    }

    /// A key down: a voice, and the LFOs' RETRIG on every key, ENV and FADE from silence or with RETRIGGER on
    /// (lfo.rs `Bank::start_shared`'s `full`: the main contours' trigger).
    /// A key down (the FM-1's or MIDI's): through the arpeggiator while it is on (at the next block's start), else
    /// straight to the voices.
    pub fn note_on(&mut self, note: i32) {
        self.key(note, true);
    }

    pub fn note_off(&mut self, note: i32) {
        self.key(note, false);
    }

    fn key(&mut self, note: i32, on: bool) {
        if !(0..128).contains(&note) {
            return;
        }
        if (self.arp_settings.on || self.arp.on()) && self.queued < QUEUE {
            self.queue[self.queued] = (note as u8, on);
            self.queued += 1;
        } else if on {
            self.play_on(note);
        } else {
            self.play_off(note);
        }
    }

    /// The arpeggiator's notes (or the keys it hands back) to the voices.
    fn play_events(&mut self, p: &Played) {
        for &(k, on) in &p.e[..p.n] {
            if on { self.play_on(i32::from(k)) } else { self.play_off(i32::from(k)) }
        }
    }

    /// A block of `frames` begins: the arpeggiator's (its settings, the clock at TEMPO), then the keys queued.
    fn begin(&mut self, frames: usize) {
        let mut p = Played::new();
        let clock = arp::Clock::stopped(self.tempo, self.rate);
        self.arp.begin(self.arp_settings, clock, frames, &mut |k, on| p.push(k, on));
        self.play_events(&p);
        for i in 0..self.queued {
            let (k, on) = self.queue[i];
            if self.arp.on() {
                let mut p = Played::new();
                self.arp.key(k, on, 0, &mut |k, on| p.push(k, on));
                self.play_events(&p);
            } else if on {
                self.play_on(i32::from(k));
            } else {
                self.play_off(i32::from(k));
            }
        }
        self.queued = 0;
        self.clock = self.arp.position();
        self.at = 0;
    }

    /// Where the block's next span ends (`frames` at most): the arpeggiator's next act, or the block's end.
    fn span_end(&self, at: usize, frames: usize) -> usize {
        match self.arp.due() {
            Some(d) if d < frames => d.max(at),
            _ => frames,
        }
    }

    /// The arpeggiator's acts due at sample `at`, played.
    fn advance(&mut self, at: usize) {
        let mut p = Played::new();
        self.arp.advance(at, &mut |k, on| p.push(k, on));
        self.play_events(&p);
    }

    /// Oscillators 2 and 3 timed at the block's sample `at` (SYNC on, RANGE at LO): where their cycles stand.
    fn timed(&self) -> [Option<Timed>; 3] {
        let (pos, per) = self.clock;
        let now = pos + self.at as f64 * per;
        let mut t = [None; 3];
        for n in 1..3 {
            if let Some(len) = self.sync[n].filter(|_| self.base.osc[n].range == Range::Lo) {
                let c = now / len;
                t[n] = Some(Timed { phase: c - libm::floor(c), per: per / len });
            }
        }
        t
    }

    fn play_on(&mut self, note: i32) {
        self.make_panel();
        let full = !self.any_held() || self.panel.retrigger;
        let doubled = self.voicing.half.is_some();
        if self.n == 1 {
            let v = &mut self.pool()[0];
            if doubled && !v.twin_on {
                v.twin_on = true;
                v.twin_pan = (f32::NAN, 0.0);
            }
            self.ready(0);
            self.place(0);
            self.pool()[0].note(note, true);
        } else if self.voicing.unison {
            // UNISON: every voice takes the key, each its own instrument (its own NOTE PRIORITY)
            for k in 0..self.n {
                let was = self.slots[k].active;
                self.slots[k].active = true;
                self.slots[k].held = true;
                let v = &mut self.pool()[k];
                if !was {
                    v.pan = (f32::NAN, 0.0);
                }
                if v.twin_on != doubled {
                    v.twin_on = doubled;
                    v.twin_pan = (f32::NAN, 0.0);
                }
                self.ready(k);
                self.place(k);
                self.pool()[k].note(note, true);
            }
        } else {
            let k = self.choose(note);
            if let Some(old) = self.slots[k].key.filter(|_| self.slots[k].held) {
                self.pool()[k].note(old, false);
            }
            self.count += 1;
            let was = self.slots[k].active;
            self.slots[k] = Slot {
                key: Some(note),
                held: true,
                began: self.count,
                let_go: self.slots[k].let_go,
                active: true,
                heard: 0.0,
            };
            let v = &mut self.pool()[k];
            if !was {
                // (a voice silent till now: its place taken at once, not glided to)
                v.pan = (f32::NAN, 0.0);
            }
            if v.twin_on != doubled {
                if !doubled {
                    for n in 0..128 {
                        v.twin.note(n, false);
                    }
                }
                v.twin_on = doubled;
                v.twin_pan = (f32::NAN, 0.0);
            }
            self.ready(k);
            self.place(k);
            self.pool()[k].note(note, true);
        }
        self.lfos.note(full);
    }

    /// POLY's voice for `note` (decisions.md R68).
    fn choose(&self, note: i32) -> usize {
        let s = &self.slots[..self.n];
        if let Some(v) = s.iter().position(|x| x.key == Some(note) && !x.held) {
            return v;
        }
        if let Some((v, _)) = s.iter().enumerate().filter(|(_, x)| !x.active).min_by_key(|(_, x)| x.began) {
            return v;
        }
        if let Some((v, _)) = s.iter().enumerate().filter(|(_, x)| !x.held).min_by_key(|(_, x)| x.began) {
            return v;
        }
        s.iter().enumerate().min_by_key(|(_, x)| x.began).map_or(0, |(v, _)| v)
    }

    fn play_off(&mut self, note: i32) {
        if self.n == 1 {
            self.pool()[0].note(note, false);
            return;
        }
        if self.voicing.unison {
            for k in 0..self.n {
                self.pool()[k].note(note, false);
                let held = self.pool()[k].light.held();
                self.slots[k].held = held;
            }
            return;
        }
        for k in 0..self.n {
            if self.slots[k].key == Some(note) && self.slots[k].held {
                self.pool()[k].note(note, false);
                self.count += 1;
                self.slots[k].held = false;
                self.slots[k].let_go = self.count;
            }
        }
    }

    pub fn all_off(&mut self) {
        for v in self.pool().iter_mut() {
            v.release();
        }
        for s in self.slots.iter_mut() {
            s.held = false;
        }
        self.key_note = [-1; NKEY];
    }

    /// The panel with the wheels applied, as the plug-in's `Engine::panel_of` makes it (ca72-plugin engine.rs).
    fn played(&self) -> Panel {
        let share = (self.bend_range / PITCH_WHEEL_SEMITONES).clamp(0.0, 1.0);
        let mut p = self.panel;
        p.pitch_wheel = (p.pitch_wheel + self.bend * share).clamp(-1.0, 1.0);
        p.mod_wheel = p.mod_wheel.max(midi_wheel(self.cc1));
        p
    }

    /// The voices' panel, a new generation of it.
    fn new_panel(&mut self, p: Panel) {
        self.base = p;
        self.era = self.era.wrapping_add(1);
        if self.era == u32::MAX {
            self.era = 0;
        }
    }

    /// The voices' panel made again if a patch or a wheel moved it (no LFO routed: the LFOs make it each step).
    fn make_panel(&mut self) {
        if self.dirty && !self.lfos.active {
            let p = self.played();
            self.new_panel(p);
            self.dirty = false;
        }
    }

    fn set_drive_all(&mut self, drive: f64, feedback: f64) {
        let set = drive != self.drive;
        self.drive = drive;
        self.feedback = feedback;
        let n = self.n;
        for v in self.pool()[..n].iter_mut() {
            if set {
                v.light.set_drive(drive);
                v.twin.set_drive(drive);
            }
            v.light.feedback = feedback;
            v.twin.feedback = feedback;
        }
    }

    /// Every voice that plays takes the panel's generation and its place (once a step or a block).
    fn ready_all(&mut self) {
        for k in 0..self.n {
            if self.n == 1 || self.slots[k].active {
                self.ready(k);
                self.place(k);
            }
        }
    }

    /// Where voice `k` and its twin are to sit: with DOUBLE the pair about its place (alone, all SPREAD's way);
    /// POLY at its place among VOICES; MONO at its scatter's turn.
    fn place(&mut self, k: usize) {
        let vc = self.voicing;
        let many = self.n > 1;
        let v = &mut self.pools[self.q.index()][k];
        let (to, twin_to) = if vc.half.is_some() && v.twin_on {
            let out = if many { vc.placement.pair(k, vc.voices) } else { ALONE };
            let [a, b] = pair_gains(vc.spread, vc.inner, out);
            (a, b)
        } else if many {
            (voice_gains(vc.spread, vc.inner, vc.placement, k, vc.voices), (0.0, 0.0))
        } else {
            (voice_gains(vc.spread, vc.inner, vc.placement, v.turn.unwrap_or(0), vc.voices), (0.0, 0.0))
        };
        v.to = to;
        v.twin_to = twin_to;
        if v.pan.0.is_nan() {
            v.pan = to;
        }
        if v.twin_pan.0.is_nan() {
            v.twin_pan = twin_to;
        }
    }

    /// The voices' next sample (left, right), summed.
    #[inline]
    fn tick(&mut self) -> (f64, f64) {
        let rate = self.rate;
        let share = self.share;
        let vc = self.voicing;
        let n = self.n;
        let many = n > 1;
        let wobble = vc.amounts.at > 0.0;
        let timed = if self.sync[1].is_some() || self.sync[2].is_some() { Some(self.timed()) } else { None };
        self.at += 1;
        let (mut l, mut r) = (0.0f64, 0.0f64);
        let pool = &mut self.pools[self.q.index()];
        if !many {
            // MONO without DOUBLE in the centre (most patches): the voice alone, as the instrument plays it
            let v = &mut pool[0];
            if !v.twin_on && v.to == (1.0, 1.0) && v.pan == (1.0, 1.0) {
                if wobble {
                    if v.wobble_in == 0 {
                        v.wobble_in = CONTROL_EVERY as u8;
                        let (d, c) = v.ch.jacks(&vc.amounts, rate / CONTROL_EVERY as f64);
                        v.light.set_offsets(d, c);
                    }
                    v.wobble_in -= 1;
                }
                if let Some(t) = timed {
                    v.light.set_timed(t);
                }
                let y = v.light.tick(0.0);
                if vc.spread > 0.0 {
                    let closed = v.light.trigger_closed();
                    if closed && !v.closed && vc.half.is_none() {
                        let turn = v.turn.map_or(0, |t| (t + 1) % vc.voices.max(1));
                        v.turn = Some(turn);
                        v.to = voice_gains(vc.spread, vc.inner, vc.placement, turn, vc.voices);
                    }
                    v.closed = closed;
                }
                return (y, y);
            }
        }
        for k in 0..n {
            let s = &mut self.slots[k];
            if many && !s.active {
                continue;
            }
            let v = &mut pool[k];
            // (gliding to its place)
            let to = v.to;
            v.pan.0 += (to.0 - v.pan.0) * share;
            v.pan.1 += (to.1 - v.pan.1) * share;
            let half = vc.half.unwrap_or(0.0);
            // ENTROPY's offsets and DOUBLE's half detune: the voice reads them at its control steps (every
            // CONTROL_EVERY samples, ca72 light.rs), so they are drawn then, at that rate (the CA-72 draws them each
            // sample: the same movements, a sixteenth of the work).
            let draw = v.wobble_in == 0;
            if draw {
                v.wobble_in = CONTROL_EVERY as u8;
            }
            v.wobble_in -= 1;
            if draw && (wobble || v.twin_on) {
                let (d, c) = if wobble { v.ch.jacks(&vc.amounts, rate / CONTROL_EVERY as f64) } else { ([0.0; 3], 0.0) };
                let d = if v.twin_on && vc.half.is_some() { d.map(|x| x - half) } else { d };
                v.light.set_offsets(d, c);
            }
            if let Some(t) = timed {
                v.light.set_timed(t);
            }
            let y = v.light.tick(0.0);
            if !many {
                // MONO scatters (SPREAD without DOUBLE): its place the next of VOICES's at each attack
                let closed = v.light.trigger_closed();
                if closed && !v.closed && vc.half.is_none() && vc.spread > 0.0 {
                    let turn = v.turn.map_or(0, |t| (t + 1) % vc.voices.max(1));
                    v.turn = Some(turn);
                    v.to = voice_gains(vc.spread, vc.inner, vc.placement, turn, vc.voices);
                }
                v.closed = closed;
            }
            l += y * f64::from(v.pan.0);
            r += y * f64::from(v.pan.1);
            let mut most = y.abs();
            if v.twin_on {
                let twin_to = v.twin_to;
                v.twin_pan.0 += (twin_to.0 - v.twin_pan.0) * share;
                v.twin_pan.1 += (twin_to.1 - v.twin_pan.1) * share;
                if draw {
                    let (d, c) =
                        if wobble { v.twin_ch.jacks(&vc.amounts, rate / CONTROL_EVERY as f64) } else { ([0.0; 3], 0.0) };
                    let d = if vc.half.is_some() { d.map(|x| x + half) } else { d };
                    v.twin.set_offsets(d, c);
                }
                if let Some(t) = timed {
                    v.twin.set_timed(t);
                }
                let z = v.twin.tick(0.0);
                l += z * f64::from(v.twin_pan.0);
                r += z * f64::from(v.twin_pan.1);
                most = most.max(z.abs());
            }
            s.heard = s.heard.max(most as f32);
        }
        self.span += 1;
        if self.span >= SILENT_SPAN {
            self.span = 0;
            for k in 0..n {
                let v = &mut pool[k];
                let s = &mut self.slots[k];
                let settled = v.light.slow_state().is_some() && (!v.twin_on || v.twin.slow_state().is_some());
                if many && s.active && !s.held && !(s.heard >= SILENT) && settled {
                    s.active = false;
                    if vc.half.is_none() {
                        v.twin_on = false;
                    }
                }
                if !many && v.twin_on && vc.half.is_none() && !(s.heard >= SILENT) && settled {
                    v.twin_on = false;
                }
                s.heard = 0.0;
            }
        }
        (l, r)
    }

    /// `frames` stereo frames into `out` (interleaved): with no LFO routed, the panel's changes taken once a
    /// block; with one, in steps of `STEP` samples, the routed knobs moved at each (engine.rs `modulate`).
    pub fn render(&mut self, out: &mut [i16]) {
        let frames = out.len() / 2;
        self.begin(frames);
        let mut peak = 0.0f32;
        let mut at = 0;
        while at < frames {
            let end = self.span_end(at, frames);
            if end > at {
                peak = peak.max(self.span(&mut out[2 * at..2 * end]));
                at = end;
            }
            if at < frames {
                self.advance(at);
                if self.span_end(at, frames) == at {
                    // (nothing more it can do here: on to the next sample)
                    let end = (at + 1).min(frames);
                    peak = peak.max(self.span(&mut out[2 * at..2 * end]));
                    at = end;
                }
            }
        }
        self.peak = peak;
    }

    /// A span of the block, its peak.
    fn span(&mut self, out: &mut [i16]) -> f32 {
        let mut peak = 0.0f32;
        let trim = self.trim();
        if !self.lfos.active {
            self.make_panel();
            self.ready_all();
            let g = self.gain * self.master;
            for f in out.chunks_exact_mut(2) {
                let (l0, r0) = self.tick();
                let l = soft_clip(l0 as f32 * g);
                let r = if r0 == l0 { l } else { soft_clip(r0 as f32 * g) };
                peak = peak.max(l.abs()).max(r.abs());
                f[0] = (l * 32767.0) as i16;
                f[1] = (r * 32767.0) as i16;
            }
            self.gain_was = self.gain;
        } else {
            for step in out.chunks_mut(2 * STEP) {
                let n = step.len() / 2;
                self.lfos.step(n, self.rate);
                let p = self.lfos.panel(self.played());
                self.new_panel(p);
                self.dirty = false;
                if let Some(sp) = self.lfos.spread() {
                    self.voicing.spread = sp;
                }
                self.ready_all();
                let mut gain = self.gain;
                if self.lfos.moves_output() {
                    let (g, drive, feedback) = self.lfos.output();
                    gain = g as f32 * trim;
                    self.set_drive_all(drive, feedback);
                }
                let (from, to) = (self.gain_was * self.master, gain * self.master);
                let d = (to - from) / n as f32;
                for (i, f) in step.chunks_exact_mut(2).enumerate() {
                    let g = from + d * (i + 1) as f32;
                    let (l, r) = self.tick();
                    let (l, r) = (soft_clip(l as f32 * g), soft_clip(r as f32 * g));
                    peak = peak.max(l.abs()).max(r.abs());
                    f[0] = (l * 32767.0) as i16;
                    f[1] = (r * 32767.0) as i16;
                }
                self.gain_was = gain;
            }
        }
        peak
    }

    /// Stereo f32 (interleaved) at the voice's units times the output's gain (no clip, no MASTER): for comparing with
    /// the CA-72 plug-in's renders (examples/compare.rs).
    pub fn render_f32(&mut self, out: &mut [f32]) {
        let frames = out.len() / 2;
        self.begin(frames);
        let mut at = 0;
        while at < frames {
            let end = self.span_end(at, frames);
            if end > at {
                self.span_f32(&mut out[2 * at..2 * end]);
                at = end;
            }
            if at < frames {
                self.advance(at);
                if self.span_end(at, frames) == at {
                    let end = (at + 1).min(frames);
                    self.span_f32(&mut out[2 * at..2 * end]);
                    at = end;
                }
            }
        }
    }

    fn span_f32(&mut self, out: &mut [f32]) {
        let trim = self.trim();
        for chunk in out.chunks_mut(2 * STEP) {
            if self.lfos.active {
                self.lfos.step(chunk.len() / 2, self.rate);
                let p = self.lfos.panel(self.played());
                self.new_panel(p);
                if let Some(sp) = self.lfos.spread() {
                    self.voicing.spread = sp;
                }
                if self.lfos.moves_output() {
                    let (g, drive, feedback) = self.lfos.output();
                    self.gain = g as f32 * trim;
                    self.set_drive_all(drive, feedback);
                }
            } else {
                self.make_panel();
            }
            self.dirty = false;
            self.ready_all();
            for x in chunk.chunks_exact_mut(2) {
                let (l, r) = self.tick();
                x[0] = (l * f64::from(self.gain)) as f32;
                x[1] = (r * f64::from(self.gain)) as f32;
            }
        }
    }
}

impl Default for Engine {
    fn default() -> Self {
        Engine::new()
    }
}

/// Untouched to half scale, then a smooth knee to full scale (a rational tanh, its slope 1 at the knee, full scale
/// from 2.0 on): the CA-72's levels pass as they are; only peaks past -6 dBFS are rounded off.
#[inline]
pub fn soft_clip(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.5 {
        return x;
    }
    let t = ((a - 0.5) / 0.5).min(3.0);
    let t2 = t * t;
    let y = 0.5 + 0.5 * t * (27.0 + t2) / (27.0 + 9.0 * t2);
    y.min(1.0).copysign(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poly_gives_each_key_a_voice_and_reuses_as_the_ca72() {
        let mut e = Engine::new();
        e.set_voices(3);
        for n in [60, 64, 67] {
            e.note_on(n);
        }
        let keys: Vec<_> = e.slots[..3].iter().map(|s| s.key).collect();
        assert_eq!(keys, [Some(60), Some(64), Some(67)]);
        // a fourth key takes the voice held longest
        e.note_on(72);
        assert_eq!(e.slots[0].key, Some(72));
        // a key played again keeps its voice once let go
        e.note_off(64);
        e.note_on(64);
        assert_eq!(e.slots[1].key, Some(64));
        // the voice let go longest ago goes next
        e.note_off(67);
        e.note_off(72);
        e.note_on(50);
        assert_eq!(e.slots[2].key, Some(50));
    }

    #[test]
    fn lite_plays_and_silent_voices_rest() {
        let mut e = Engine::new();
        e.set_patch(&crate::factory::patch(0));
        e.set_quality(Quality::Lite);
        e.set_voices(4);
        let mut block = vec![0i16; 2 * crate::abi::BLOCK];
        e.note_on(60);
        e.note_on(64);
        let mut peak = 0i16;
        for _ in 0..100 {
            e.render(&mut block);
            peak = peak.max(block.iter().map(|s| s.saturating_abs()).max().unwrap_or(0));
        }
        assert!(peak > 1000, "LITE sounds: {peak}");
        assert_eq!(e.slots.iter().filter(|s| s.active).count(), 2);
        e.note_off(60);
        e.note_off(64);
        for _ in 0..2000 {
            e.render(&mut block);
        }
        assert!(e.slots.iter().all(|s| !s.active), "released voices fall silent and rest");
        e.note_on(67);
        assert_eq!(e.slots.iter().filter(|s| s.active).count(), 1);
    }

    #[test]
    fn one_voice_plays_as_before() {
        let mut a = Engine::new();
        let mut b = Engine::new();
        b.set_voices(3);
        b.set_voices(1);
        let (mut x, mut y) = ([0i16; 256], [0i16; 256]);
        for e in [&mut a, &mut b] {
            e.note_on(57);
            e.note_on(60);
        }
        a.render(&mut x);
        b.render(&mut y);
        assert_eq!(x, y);
    }
}
