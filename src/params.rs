//! The sound: 40 parameters on 10 pages of four (K1..K4), each stored as an integer step of its dial (0.01 of a
//! 0..10 knob, so the CA-72's factory presets keep their exact values), plus a name and the sound's AUTO GAIN curve.
//! `Patch::to_panel` turns it into the CA-72's `Panel` exactly as the CA-72 plug-in does (`Ca72Params::controls_with`
//! in ca72-plugin/src/params.rs): a knob's dial / 10, CUTOFF (dial + 5) / 10, FREQUENCY's pot (dial + 7.5) / 15,
//! TUNE dial / 2.5, FEEDBACK through `feedback_law`.
//!
//! A VOLUME, NOISE, EXT IN, GLIDE, DRIVE or FEEDBACK at 0 is also its switch off, so each switch-and-knob pair is one
//! knob. LEVEL is the CA-72's MAIN OUTPUT VOLUME and LEVEL together, in dB.

use ca72::freq_dial::Pot;
use ca72::tuning::Range;
use ca72::vcf::FilterMode;
use ca72::voice::{ContourKnobs, ModDirection, Panel, Priority, Quality, Waveform, feedback_law};

#[derive(Clone, Copy)]
pub enum Kind {
    /// `steps + 1` positions from `lo` to `hi`, shown with `dp` decimals and a unit; at 0, `zero` if given.
    Dial { steps: u16, lo: f32, hi: f32, dp: u8, unit: &'static str, zero: Option<&'static str> },
    /// Oscillator 2's or 3's FREQUENCY: the pot's place, -7.5..+7.5 along its track (as the CA-72 stores it),
    /// shown as the semitones it plays.
    Freq(Pot),
    /// One of these names.
    List(&'static [&'static str]),
    /// An LFO's RATE: its knob's travel (`RATE_STEPS` steps), 0.01..50 Hz on the CA-72's skewed law (lfo.rs
    /// `RATE_RANGE`: factor 0.2, Hz = 0.01 + 49.99 travel^5).
    Rate,
    /// An LFO's FADE: its knob's travel, -1..1 about its centre (off), s = 10 travel^3 (in to the right, out to
    /// the left: lfo.rs `FADE_RANGE`).
    Fade,
}

pub const RATE_STEPS: u16 = 1000;
pub const FADE_STEPS: u16 = 1000;

#[derive(Clone, Copy)]
pub struct Param {
    /// The screen's name (at most 8 characters) and the live label (at most 10).
    pub name: &'static str,
    pub kind: Kind,
    /// The CA-72 plug-in's default, in the dial's units (a list: its index).
    pub default: f32,
}

const FREQ_STEPS: u16 = 1500;

impl Param {
    pub fn max(&self) -> u16 {
        match self.kind {
            Kind::Dial { steps, .. } => steps,
            Kind::Freq(_) => FREQ_STEPS,
            Kind::List(n) => n.len() as u16 - 1,
            Kind::Rate => RATE_STEPS,
            Kind::Fade => FADE_STEPS,
        }
    }

    /// The dial's range; a RATE's and a FADE's dial is its knob's travel (0..1, -1..1).
    fn range(&self) -> (f32, f32) {
        match self.kind {
            Kind::Dial { lo, hi, .. } => (lo, hi),
            Kind::Freq(_) => (-7.5, 7.5),
            Kind::List(n) => (0.0, (n.len() - 1) as f32),
            Kind::Rate => (0.0, 1.0),
            Kind::Fade => (-1.0, 1.0),
        }
    }

    /// The knob's travel, 0..1, at step `v` (what an LFO's depth is a share of).
    pub fn travel(&self, v: u16) -> f64 {
        f64::from(v.min(self.max())) / f64::from(self.max())
    }

    /// The step for a dial value.
    pub fn step_of(&self, x: f32) -> u16 {
        let (lo, hi) = self.range();
        let f = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
        (f * f32::from(self.max())).round() as u16
    }

    /// The dial value of a step.
    pub fn dial(&self, v: u16) -> f64 {
        let (lo, hi) = self.range();
        f64::from(lo) + f64::from(hi - lo) * f64::from(v.min(self.max())) / f64::from(self.max())
    }

    /// A knob detent's steps: a tenth of a 0..10 knob (a whole step for a list), five times that turned quickly.
    pub fn detent(&self, quick: bool) -> i32 {
        let base = match self.kind {
            Kind::List(_) => 1,
            _ => (i32::from(self.max()) / 100).max(1),
        };
        if quick && !matches!(self.kind, Kind::List(_)) { base * 5 } else { base }
    }

    /// 0..1 of the parameter's travel (the screen's bar).
    pub fn frac(&self, v: u16) -> f32 {
        f32::from(v) / f32::from(self.max().max(1))
    }

    /// The value as the screen shows it, into `out`; returns its length.
    pub fn text(&self, v: u16, out: &mut [u8; 12]) -> usize {
        let mut w = Buf { b: out, at: 0 };
        match self.kind {
            Kind::List(names) => w.put(names[usize::from(v.min(self.max()))]),
            Kind::Dial { zero: Some(z), .. } if v == 0 => w.put(z),
            Kind::Dial { lo, dp, unit, .. } => {
                w.num(self.dial(v) as f32, dp, lo < 0.0);
                w.put(unit);
            }
            Kind::Freq(pot) => {
                let wiper = (self.dial(v) + 7.5) / 15.0;
                w.num(pot.semitones(wiper) as f32, 2, true);
                w.put(" ST");
            }
            Kind::Rate => {
                let hz = rate_hz(self.dial(v));
                w.num(hz as f32, if hz < 10.0 { 2 } else { 1 }, false);
                w.put(" HZ");
            }
            Kind::Fade => {
                let s = fade_s(self.dial(v));
                if s == 0.0 {
                    w.put("OFF");
                } else {
                    w.put(if s > 0.0 { "IN " } else { "OUT " });
                    w.num(s.abs() as f32, if s.abs() < 1.0 { 2 } else { 1 }, false);
                    w.put("S");
                }
            }
        }
        w.at
    }
}

/// An LFO's RATE at its knob's travel `t` (0..1), Hz (lfo.rs RATE_RANGE: nih-plug's skewed range, factor 0.2).
pub fn rate_hz(t: f64) -> f64 {
    0.01 + 49.99 * libm::pow(t.clamp(0.0, 1.0), 5.0)
}

/// The travel of RATE `hz`.
pub fn rate_travel(hz: f64) -> f64 {
    libm::pow(((hz - 0.01) / 49.99).clamp(0.0, 1.0), 0.2)
}

/// An LFO's FADE at its knob's travel `t` (-1..1 about the centre), s: 10 t^3 (lfo.rs FADE_RANGE, its
/// symmetrical skew, factor 1/3), to a tenth of a millisecond as the CA-72 hears it (lfo.rs `fade_heard`).
pub fn fade_s(t: f64) -> f64 {
    let s = 10.0 * t.clamp(-1.0, 1.0).powi(3);
    libm::round(s * 1e4) / 1e4
}

/// The travel of FADE `s`.
pub fn fade_travel(s: f64) -> f64 {
    let t = libm::cbrt((s / 10.0).abs().min(1.0));
    if s < 0.0 { -t } else { t }
}

struct Buf<'a> {
    b: &'a mut [u8; 12],
    at: usize,
}

impl Buf<'_> {
    fn put(&mut self, s: &str) {
        for &c in s.as_bytes() {
            if self.at < self.b.len() {
                self.b[self.at] = c;
                self.at += 1;
            }
        }
    }

    /// A fixed-point number without core::fmt (smaller and quicker in the interpreter).
    fn num(&mut self, x: f32, dp: u8, signed: bool) {
        let scale = [1u32, 10, 100][usize::from(dp.min(2))];
        let n = (x * scale as f32).round() as i32;
        if n < 0 {
            self.put("-");
        } else if signed && n > 0 {
            self.put("+");
        }
        let n = n.unsigned_abs();
        let (int, frac) = (n / scale, n % scale);
        let mut digits = [0u8; 10];
        let mut k = 0;
        let mut i = int;
        loop {
            digits[k] = b'0' + (i % 10) as u8;
            k += 1;
            i /= 10;
            if i == 0 {
                break;
            }
        }
        while k > 0 {
            k -= 1;
            self.byte(digits[k]);
        }
        if dp > 0 {
            self.byte(b'.');
            if dp == 2 {
                self.byte(b'0' + (frac / 10) as u8);
            }
            self.byte(b'0' + (frac % 10) as u8);
        }
    }

    fn byte(&mut self, c: u8) {
        if self.at < self.b.len() {
            self.b[self.at] = c;
            self.at += 1;
        }
    }
}

const RANGES: &[&str] = &["LO", "32'", "16'", "8'", "4'", "2'"];
/// The WAVEFORM switches' six places: oscillators 1 and 2, then 3 (its second place the reverse sawtooth).
const WAVES_12: &[&str] = &["TRIANGLE", "SHARK", "SAW", "SQUARE", "WIDE", "NARROW"];
const WAVES_3: &[&str] = &["TRIANGLE", "REV SAW", "SAW", "SQUARE", "WIDE", "NARROW"];
const OFF_ON: &[&str] = &["OFF", "ON"];

const fn ten(name: &'static str, default: f32) -> Param {
    Param { name, kind: Kind::Dial { steps: 1000, lo: 0.0, hi: 10.0, dp: 2, unit: "", zero: None }, default }
}
const fn ten_off(name: &'static str, default: f32) -> Param {
    Param { name, kind: Kind::Dial { steps: 1000, lo: 0.0, hi: 10.0, dp: 2, unit: "", zero: Some("OFF") }, default }
}
const fn list(name: &'static str, names: &'static [&'static str], default: f32) -> Param {
    Param { name, kind: Kind::List(names), default }
}

/// The parameters: the panel's (LFO0), the LFOs', then the patch's voicing (TAIL: PLAY, VOICES, DOUBLE, DETUNE,
/// ENTROPY, SPREAD, INNER, PLACE), after them so that a patch saved before any of them reads them at their defaults.
pub const TAIL0: usize = LFO0 + LFOS * LFO_PARAMS;
pub const TAIL: usize = 26;
pub const N: usize = TAIL0 + TAIL;
/// A patch's name: printable ASCII, upper case.
pub const NAME_LEN: usize = 14;
/// The LFOs, each `LFO_PARAMS` parameters from `LFO0`.
pub const LFOS: usize = 4;
pub const LFO0: usize = 42;
pub const LFO_PARAMS: usize = 16;
/// Each LFO's routes (the CA-72's take up to 8; the factory's mono presets use at most 2).
pub const ROUTES: usize = 4;

/// Parameter indices, page by page.
pub mod id {
    pub const O1_RANGE: usize = 0;
    pub const O1_WAVE: usize = 1;
    pub const TUNE: usize = 2;
    pub const O1_VOL: usize = 3;
    pub const O2_RANGE: usize = 4;
    pub const O2_WAVE: usize = 5;
    pub const O2_FREQ: usize = 6;
    pub const O2_VOL: usize = 7;
    pub const O3_RANGE: usize = 8;
    pub const O3_WAVE: usize = 9;
    pub const O3_FREQ: usize = 10;
    pub const O3_VOL: usize = 11;
    pub const NOISE: usize = 12;
    pub const NOISE_COL: usize = 13;
    pub const EXT: usize = 14;
    pub const O3_KEY: usize = 15;
    pub const MOD_MIX: usize = 16;
    pub const OSC_MOD: usize = 17;
    pub const FLT_MOD: usize = 18;
    pub const WHEEL: usize = 19;
    pub const CUTOFF: usize = 20;
    pub const EMPH: usize = 21;
    pub const AMOUNT: usize = 22;
    pub const KBD: usize = 23;
    pub const DRIVE: usize = 24;
    pub const FEEDBACK: usize = 25;
    pub const MODE: usize = 26;
    pub const POLES: usize = 27;
    pub const F_ATK: usize = 28;
    pub const F_DEC: usize = 29;
    pub const F_SUS: usize = 30;
    pub const DECAY_SW: usize = 31;
    pub const L_ATK: usize = 32;
    pub const L_DEC: usize = 33;
    pub const L_SUS: usize = 34;
    pub const RETRIG: usize = 35;
    pub const GLIDE: usize = 36;
    pub const PRIORITY: usize = 37;
    pub const BEND: usize = 38;
    pub const TEMPO: usize = 39;
    pub const VOLUME: usize = 40;
    pub const LEVEL: usize = 41;
    /// PLAY: MONO (one voice, NOTE PRIORITY), POLY (a voice a key) or UNISON (every voice on every key).
    pub const PLAY: usize = super::TAIL0;
    /// POLY's VOICES, 2..10 (the unit's MAX VOICES caps it).
    pub const VOICES: usize = super::TAIL0 + 1;
    /// DOUBLE (each note two voices) and its DETUNE, cents apart.
    pub const DOUBLE: usize = super::TAIL0 + 2;
    pub const DETUNE: usize = super::TAIL0 + 3;
    /// ENTROPY, SPREAD, INNER (%), PLACE (EVEN, CENTRE).
    pub const ENTROPY: usize = super::TAIL0 + 4;
    pub const SPREAD: usize = super::TAIL0 + 5;
    pub const INNER: usize = super::TAIL0 + 6;
    pub const PLACE: usize = super::TAIL0 + 7;
    /// Oscillator n's (0..2) WAVE MODE (STEP, CONT), SHAPE (CONTINUOUS's place, % of its travel) and SHAPE MOD
    /// (OFF, ONWARD, BACK, BOTH); oscillators 2's and 3's SYNC (OFF, or the note value their cycle keeps at LO).
    pub const fn shape(n: usize) -> usize {
        super::TAIL0 + 8 + [0, 3, 7][n]
    }
    pub const O2_SYNC: usize = super::TAIL0 + 14;
    pub const O3_SYNC: usize = super::TAIL0 + 18;
    /// The arpeggiator: ON, RATE, ORDER, OCTAVES, GATE, SWING, HOLD.
    pub const ARP: usize = super::TAIL0 + 19;
    /// LFO `n`'s parameter `k` (one of the `L_*` below) is `super::LFO0 + n * super::LFO_PARAMS + k`.
    pub const L_WAVE: usize = 0;
    pub const L_RATE: usize = 1;
    pub const L_SYNC: usize = 2;
    pub const L_MODE: usize = 3;
    pub const L_PHASE: usize = 4;
    pub const L_FADE: usize = 5;
    pub const L_LEVEL: usize = 6;
    pub const L_OUT: usize = 7;
    /// Route r's destination is `L_DEST + 2 r`, its depth `L_DEST + 2 r + 1`.
    pub const L_DEST: usize = 8;
}

/// LFO `n`'s parameter `k`.
pub const fn lfo(n: usize, k: usize) -> usize {
    LFO0 + n * LFO_PARAMS + k
}

/// The LFOs' WAVEFORM: the switch's six (lfo.rs `wave`), then each read backwards (REVERSE).
pub const LFO_WAVES: &[&str] = &[
    "TRIANGLE", "SHARK", "SAW", "SQUARE", "WIDE", "NARROW", "TRI REV", "SHARK REV", "SAW REV", "SQR REV", "WIDE REV",
    "NARR REV",
];
/// SYNC: free (RATE), or timed, a division of the tempo (ca72-plugin timed.rs `DIVISIONS`).
pub const SYNCS: &[&str] = &[
    "OFF", "4 BARS", "2 BARS", "1 BAR", "1/2 DOT", "1/1 TRIP", "1/2", "1/4 DOT", "1/2 TRIP", "1/4", "1/8 DOT", "1/4 TRIP",
    "1/8", "1/16 DOT", "1/8 TRIP", "1/16", "1/32 DOT", "1/16 TRIP", "1/32",
];
/// Each SYNC's length: (beats, or bars when the second is true).
pub const SYNC_LEN: [(f64, bool); 18] = [
    (4.0, true), (2.0, true), (1.0, true), (3.0, false), (8.0 / 3.0, false), (2.0, false), (1.5, false),
    (4.0 / 3.0, false), (1.0, false), (0.75, false), (2.0 / 3.0, false), (0.5, false), (0.375, false),
    (1.0 / 3.0, false), (0.25, false), (0.1875, false), (1.0 / 6.0, false), (0.125, false),
];
/// Where an LFO's route goes: the CA-72's targets a single voice has (lfo.rs `Target`, panel knobs and the LFOs'
/// own RATE, PHASE, FADE and LEVEL).
pub const DESTS: &[&str] = &[
    "OFF", "TUNE", "GLIDE", "MOD MIX", "OSC2 FREQ", "OSC3 FREQ", "OSC1 VOL", "EXT VOL", "OSC2 VOL", "NOISE", "OSC3 VOL",
    "CUTOFF", "EMPHASIS", "AMOUNT", "F ATTACK", "F DECAY", "F SUSTAIN", "L ATTACK", "L DECAY", "L SUSTAIN", "VOLUME",
    "FEEDBACK", "DRIVE", "LEVEL", "L1 RATE", "L1 PHASE", "L1 FADE", "L1 LEVEL", "L2 RATE", "L2 PHASE", "L2 FADE",
    "L2 LEVEL", "L3 RATE", "L3 PHASE", "L3 FADE", "L3 LEVEL", "L4 RATE", "L4 PHASE", "L4 FADE", "L4 LEVEL",
    "O1 SHAPE", "O2 SHAPE", "O3 SHAPE", "SPREAD",
];
/// The first of DESTS that is an LFO's own knob, and the first past them (each oscillator's CONTINUOUS shape, then
/// SPREAD: 0.9.0's, after them so that a patch's routes keep their places).
pub const DEST_LFO0: usize = 24;
pub const DEST_SHAPE0: usize = 40;
pub const DEST_SPREAD: usize = 43;

/// CONTINUOUS's place a new patch has: SAWTOOTH, 2 of the travel's SHAPE_PLACES (ca72-plugin params.rs
/// `shape_param`), as a percentage.
const SHAPE_DEFAULT: f32 = (200.0 / ca72::voice::SHAPE_PLACES) as f32;
pub const SHAPE_MODS: &[&str] = &["OFF", "ONWARD", "BACK", "BOTH"];
/// The arpeggiator's RATE: the CA-72's (arp.rs `RATES`), its step in quarter notes.
pub const ARP_RATES: &[&str] = &["1/2", "1/4 DOT", "1/2 TRIP", "1/4", "1/8 DOT", "1/4 TRIP", "1/8", "1/16 DOT", "1/8 TRIP", "1/16", "1/32 DOT", "1/16 TRIP", "1/32"];

const fn percent(name: &'static str, default: f32) -> Param {
    Param { name, kind: Kind::Dial { steps: 1000, lo: 0.0, hi: 100.0, dp: 1, unit: "%", zero: None }, default }
}

const fn depth(name: &'static str) -> Param {
    Param { name, kind: Kind::Dial { steps: 2000, lo: -100.0, hi: 100.0, dp: 1, unit: "%", zero: None }, default: 0.0 }
}

macro_rules! lfo_params {
    () => {
        [
            list("WAVE", LFO_WAVES, 0.0),
            Param { name: "RATE", kind: Kind::Rate, default: 0.525_355 }, // (2 Hz, the CA-72's default)
            list("SYNC", SYNCS, 0.0),
            list("MODE", &["FREE", "RETRIG", "ENV"], 0.0),
            Param { name: "PHASE", kind: Kind::Dial { steps: 360, lo: 0.0, hi: 360.0, dp: 0, unit: "", zero: None }, default: 0.0 },
            Param { name: "FADE", kind: Kind::Fade, default: 0.0 },
            Param { name: "LEVEL", kind: Kind::Dial { steps: 1000, lo: 0.0, hi: 100.0, dp: 1, unit: "%", zero: None }, default: 100.0 },
            list("OUTPUT", &["BI", "UNI", "BI SHARP", "UNI SHARP"], 0.0),
            list("DEST 1", DESTS, 0.0),
            depth("DEPTH 1"),
            list("DEST 2", DESTS, 0.0),
            depth("DEPTH 2"),
            list("DEST 3", DESTS, 0.0),
            depth("DEPTH 3"),
            list("DEST 4", DESTS, 0.0),
            depth("DEPTH 4"),
        ]
    };
}

const fn panel_and_lfos(panel: [Param; LFO0], l: [Param; LFO_PARAMS], tail: [Param; TAIL]) -> [Param; N] {
    let mut out = [panel[0]; N];
    let mut i = 0;
    while i < LFO0 {
        out[i] = panel[i];
        i += 1;
    }
    let mut n = 0;
    while n < LFOS {
        let mut k = 0;
        while k < LFO_PARAMS {
            out[LFO0 + n * LFO_PARAMS + k] = l[k];
            k += 1;
        }
        n += 1;
    }
    let mut t = 0;
    while t < TAIL {
        out[TAIL0 + t] = tail[t];
        t += 1;
    }
    out
}

/// In page order; defaults are the CA-72 plug-in's (a VOLUME whose switch is off there: 0 here).
pub static PARAMS: [Param; N] = panel_and_lfos(
    [
        list("RANGE", RANGES, 3.0),
        list("WAVE", WAVES_12, 2.0),
        Param { name: "TUNE", kind: Kind::Dial { steps: 500, lo: -2.5, hi: 2.5, dp: 2, unit: "", zero: None }, default: 0.0 },
        ten_off("VOLUME", 8.0),
        list("RANGE", RANGES, 3.0),
        list("WAVE", WAVES_12, 2.0),
        Param { name: "FREQ", kind: Kind::Freq(Pot::Two), default: 0.0 },
        ten_off("VOLUME", 0.0),
        list("RANGE", RANGES, 3.0),
        list("WAVE", WAVES_3, 2.0),
        Param { name: "FREQ", kind: Kind::Freq(Pot::Three), default: 0.0 },
        ten_off("VOLUME", 0.0),
        ten_off("NOISE", 0.0),
        list("COLOUR", &["WHITE", "PINK"], 0.0),
        ten_off("EXT IN", 0.0),
        list("OSC3 KEY", OFF_ON, 1.0),
        Param {
            name: "MOD MIX",
            kind: Kind::Dial { steps: 1000, lo: 0.0, hi: 10.0, dp: 2, unit: "", zero: Some("OSC3") },
            default: 0.0,
        },
        list("OSC MOD", OFF_ON, 0.0),
        list("FILT MOD", OFF_ON, 0.0),
        Param { name: "MOD WHL", kind: Kind::Dial { steps: 1000, lo: 0.0, hi: 1.0, dp: 2, unit: "", zero: None }, default: 0.0 },
        Param { name: "CUTOFF", kind: Kind::Dial { steps: 1000, lo: -5.0, hi: 5.0, dp: 2, unit: "", zero: None }, default: 0.0 },
        ten("EMPHASIS", 0.0),
        ten("AMOUNT", 5.0),
        list("KEY TRK", &["OFF", "1/3", "2/3", "FULL"], 1.0),
        Param {
            name: "DRIVE",
            kind: Kind::Dial { steps: 240, lo: 0.0, hi: 24.0, dp: 1, unit: " DB", zero: Some("OFF") },
            default: 0.0,
        },
        ten_off("FEEDBACK", 0.0),
        list("MODE", &["LOW PASS", "HI MIX", "BAND", "STEEP HI", "NOTCH"], 0.0),
        list("POLES", &["1", "2", "3", "4"], 3.0),
        ten("ATTACK", 0.0),
        ten("DECAY", 4.0),
        ten("SUSTAIN", 5.0),
        list("DECAY SW", OFF_ON, 1.0),
        ten("ATTACK", 0.0),
        ten("DECAY", 4.0),
        ten("SUSTAIN", 8.0),
        list("RETRIG", OFF_ON, 0.0),
        ten_off("GLIDE", 0.0),
        list("PRIORITY", &["LOW", "LAST", "HIGH"], 0.0),
        list("BEND", &["1 ST", "2 ST", "3 ST", "4 ST", "5 ST", "6 ST", "7 ST", "8 ST"], 1.0),
        Param { name: "TEMPO", kind: Kind::Dial { steps: 2700, lo: 30.0, hi: 300.0, dp: 1, unit: "", zero: None }, default: 120.0 },
        ten_off("VOLUME", 10.0),
        Param { name: "LEVEL", kind: Kind::Dial { steps: 420, lo: -30.0, hi: 12.0, dp: 1, unit: " DB", zero: None }, default: 0.0 },
    ],
    lfo_params!(),
    [
        list("PLAY", &["MONO", "POLY", "UNISON"], 0.0),
        list("VOICES", &["2", "3", "4", "5", "6", "7", "8", "9", "10"], 2.0),
        list("DOUBLE", &["OFF", "ON"], 0.0),
        Param { name: "DETUNE", kind: Kind::Dial { steps: 1000, lo: 0.0, hi: 100.0, dp: 1, unit: " CT", zero: None }, default: 0.0 },
        percent("ENTROPY", 5.0),
        percent("SPREAD", 0.0),
        percent("INNER", 0.0),
        list("PLACE", &["EVEN", "CENTRE"], 0.0),
        list("O1 WAVE", &["STEP", "CONT"], 0.0),
        percent("O1 SHAPE", SHAPE_DEFAULT),
        list("O1 MOD", SHAPE_MODS, 0.0),
        list("O2 WAVE", &["STEP", "CONT"], 0.0),
        percent("O2 SHAPE", SHAPE_DEFAULT),
        list("O2 MOD", SHAPE_MODS, 0.0),
        list("O2 SYNC", SYNCS, 0.0),
        list("O3 WAVE", &["STEP", "CONT"], 0.0),
        percent("O3 SHAPE", SHAPE_DEFAULT),
        list("O3 MOD", SHAPE_MODS, 0.0),
        list("O3 SYNC", SYNCS, 0.0),
        list("ARP", &["OFF", "ON"], 0.0),
        list("RATE", ARP_RATES, 9.0),
        list("ORDER", &["UP", "DOWN", "UP/DOWN", "RANDOM", "ORDER"], 0.0),
        list("OCTAVES", &["1", "2", "3", "4", "5"], 0.0),
        percent("GATE", 50.0),
        percent("SWING", 0.0),
        list("HOLD", &["OFF", "ON"], 0.0),
    ],
);

pub struct Page {
    pub name: &'static str,
    pub first: usize,
    /// Parameters on the page (K1 on): 4, or fewer.
    pub count: usize,
}

const fn page(name: &'static str, first: usize) -> Page {
    Page { name, first, count: 4 }
}

/// The panel's pages, then the LFOs', four an LFO.
pub const PAGES: [Page; 34] = [
    page("OSC 1", 0),
    page("OSC 2", 4),
    page("OSC 3", 8),
    page("MIXER", 12),
    page("MODULATE", 16),
    page("FILTER", 20),
    page("FILTER 2", 24),
    page("FILTER ENV", 28),
    page("LOUD ENV", 32),
    page("GLOBAL", 36),
    Page { name: "OUTPUT", first: 40, count: 2 },
    page("LFO1", lfo(0, 0)),
    page("LFO1 SHAPE", lfo(0, 4)),
    page("LFO1 DEST", lfo(0, 8)),
    page("LFO1 DEST2", lfo(0, 12)),
    page("LFO2", lfo(1, 0)),
    page("LFO2 SHAPE", lfo(1, 4)),
    page("LFO2 DEST", lfo(1, 8)),
    page("LFO2 DEST2", lfo(1, 12)),
    page("LFO3", lfo(2, 0)),
    page("LFO3 SHAPE", lfo(2, 4)),
    page("LFO3 DEST", lfo(2, 8)),
    page("LFO3 DEST2", lfo(2, 12)),
    page("LFO4", lfo(3, 0)),
    page("LFO4 SHAPE", lfo(3, 4)),
    page("LFO4 DEST", lfo(3, 8)),
    page("LFO4 DEST2", lfo(3, 12)),
    page("POLY", TAIL0),
    page("CHARACTER", TAIL0 + 4),
    Page { name: "OSC1 SHAPE", first: TAIL0 + 8, count: 3 },
    page("OSC2 SHAPE", TAIL0 + 11),
    page("OSC3 SHAPE", TAIL0 + 15),
    page("ARP", TAIL0 + 19),
    Page { name: "ARP 2", first: TAIL0 + 23, count: 3 },
];
/// Each oscillator's SHAPE page, and the arpeggiator's two.
pub const SHAPE_PAGE0: usize = 29;
pub const ARP_PAGE: usize = 32;
/// The voicing's pages (PLAY, VOICES, DOUBLE, DETUNE; ENTROPY, SPREAD, INNER, PLACE).
pub const POLY_PAGE: usize = 27;
pub const CHAR_PAGE: usize = 28;
/// The first LFO page.
pub const LFO_PAGE0: usize = 11;

/// The CA-72 plug-in's average AUTO GAIN curve (ca72-plugin drive.rs `AVERAGE`): the correction, dB, at DRIVE's
/// 6, 12, 18 and 24 dB, for a sound without a measured curve of its own.
pub const AVERAGE_CURVE: [f32; 4] = [-4.74, -8.43, -10.95, -12.42];

/// The output's gain at MAIN OUTPUT VOLUME's travel `volume` (0..1), LEVEL `level` dB and DRIVE `drive` dB with
/// AUTO GAIN's `curve` (hundredths of a dB at 6, 12, 18 and 24 dB): ca72-plugin engine.rs `output_gain` (R20, 5K
/// audio, into the jack's 10K), `level_gain` and `auto_trim`.
pub fn output_gain(volume: f64, level: f64, drive: f64, curve: &[i16; 4]) -> f64 {
    let t = ca72::voice::audio_taper(volume.clamp(0.0, 1.0));
    let (top, bottom) = (5e3 * (1.0 - t), 5e3 * t);
    let load = bottom * 10e3 / (bottom + 10e3);
    let pot = if load <= 0.0 { 0.0 } else { load / (top + load) };
    let trim = if drive > 0.0 {
        let x = (drive.min(24.0) / 6.0).min(4.0);
        let i = (libm::ceil(x) as usize).clamp(1, 4);
        let below = if i == 1 { 0.0 } else { f64::from(curve[i - 2]) / 100.0 };
        let above = f64::from(curve[i - 1]) / 100.0;
        below + (above - below) * (x - (i - 1) as f64)
    } else {
        0.0
    };
    pot * libm::pow(10.0, (level.clamp(-30.0, 12.0) + trim) / 20.0)
}

/// DRIVE's gain into the filter's input pair at `drive` dB (1: none).
pub fn drive_gain(drive: f64) -> f64 {
    if drive > 0.0 { libm::pow(10.0, drive.min(24.0) / 20.0) } else { 1.0 }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Patch {
    pub v: [u16; N],
    /// AUTO GAIN's correction at DRIVE 6, 12, 18 and 24 dB, hundredths of a dB.
    pub curve: [i16; 4],
    pub name: [u8; NAME_LEN],
}

impl Default for Patch {
    /// The CA-72 plug-in's defaults: oscillator 1 alone, a sawtooth at 8', into the filter at its centre.
    fn default() -> Patch {
        let mut v = [0; N];
        for (i, p) in PARAMS.iter().enumerate() {
            v[i] = p.step_of(p.default);
        }
        Patch::new(v, AVERAGE_CURVE, "INIT")
    }
}

impl Patch {
    pub fn new(v: [u16; N], curve: [f32; 4], name: &str) -> Patch {
        let mut n = [b' '; NAME_LEN];
        for (d, c) in n.iter_mut().zip(name.bytes()) {
            *d = if c.is_ascii_graphic() || c == b' ' { c.to_ascii_uppercase() } else { b' ' };
        }
        Patch { v, curve: curve.map(|db| (db * 100.0).round() as i16), name: n }
    }

    /// A patch from dial values (a list: its index), in PARAMS' order.
    pub fn from_dials(d: &[f32; N], curve: [f32; 4], name: &str) -> Patch {
        let mut v = [0; N];
        for i in 0..N {
            v[i] = PARAMS[i].step_of(d[i]);
        }
        Patch::new(v, curve, name)
    }

    /// PLAY POLY or UNISON: more voices than one.
    pub fn poly(&self) -> bool {
        self.v[id::PLAY] >= 1
    }

    /// PLAY UNISON: VOICES whole instruments on every key together (the CA-72's UNISON, outranking POLY).
    pub fn unison(&self) -> bool {
        self.v[id::PLAY] == 2
    }

    /// POLY's VOICES (2..10).
    pub fn voices(&self) -> usize {
        usize::from(self.v[id::VOICES]) + 2
    }

    /// DOUBLE's detune, cents (0 with DOUBLE off; on at 0 the pair plays one pitch).
    pub fn double(&self) -> Option<f64> {
        (self.v[id::DOUBLE] == 1).then(|| self.dial(id::DETUNE))
    }

    /// The name without its trailing spaces.
    pub fn name(&self) -> &[u8] {
        let end = self.name.iter().rposition(|&c| c != b' ').map_or(0, |i| i + 1);
        &self.name[..end]
    }

    /// Move parameter `i` by `delta` steps, clamped. Returns whether it changed.
    pub fn nudge(&mut self, i: usize, delta: i32) -> bool {
        let max = i32::from(PARAMS[i].max());
        let old = self.v[i];
        let new = (i32::from(old) + delta).clamp(0, max) as u16;
        self.v[i] = new;
        new != old
    }

    pub fn dial(&self, i: usize) -> f64 {
        PARAMS[i].dial(self.v[i])
    }

    /// The bend's range, semitones.
    pub fn bend_range(&self) -> f64 {
        f64::from(self.v[id::BEND] + 1)
    }

    /// The output's gain: MAIN OUTPUT VOLUME (its pot into the jack's load), LEVEL, and AUTO GAIN's correction
    /// for DRIVE from the patch's curve (plugin-kit's `Curve::at`: straight between the steps, from none to the
    /// first); the CA-72 plug-in's `output_gain`, `level_gain` and `auto_trim`, at these travels.
    pub fn output_gain(&self) -> f64 {
        output_gain(self.dial(id::VOLUME) / 10.0, self.dial(id::LEVEL), self.dial(id::DRIVE), &self.curve)
    }

    /// DRIVE's gain into the filter's input pair (1: none).
    pub fn drive_gain(&self) -> f64 {
        drive_gain(self.dial(id::DRIVE))
    }

    /// FEEDBACK's share of the output sent back to EXTERNAL INPUT, through the knob's taper.
    pub fn feedback(&self) -> f64 {
        feedback_law(self.dial(id::FEEDBACK) / 10.0)
    }
    /// The CA-72's panel for this patch (the wheels at rest: the engine adds bend and CC1).
    pub fn to_panel(&self) -> Panel {
        use id::*;
        const RANGE: [Range; 6] = [Range::Lo, Range::R32, Range::R16, Range::R8, Range::R4, Range::R2];
        const WAVE_12: [Waveform; 6] = [
            Waveform::Triangle,
            Waveform::SharkTooth,
            Waveform::Sawtooth,
            Waveform::Square,
            Waveform::WideRectangle,
            Waveform::NarrowRectangle,
        ];
        const WAVE_3: [Waveform; 6] = [
            Waveform::Triangle,
            Waveform::ReverseSawtooth,
            Waveform::Sawtooth,
            Waveform::Square,
            Waveform::WideRectangle,
            Waveform::NarrowRectangle,
        ];
        const MODES: [FilterMode; 5] =
            [FilterMode::Lo, FilterMode::Hi, FilterMode::Band, FilterMode::High, FilterMode::Notch];
        let v = &self.v;
        let ten = |i: usize| self.dial(i) / 10.0;
        let mut p = Panel::default();
        p.quality = Quality::Potato;
        for (o, (r, w, vl)) in [(O1_RANGE, O1_WAVE, O1_VOL), (O2_RANGE, O2_WAVE, O2_VOL), (O3_RANGE, O3_WAVE, O3_VOL)]
            .into_iter()
            .enumerate()
        {
            p.osc[o].range = RANGE[usize::from(v[r]).min(5)];
            p.osc[o].waveform = if o == 2 { WAVE_3 } else { WAVE_12 }[usize::from(v[w]).min(5)];
            p.osc[o].volume = ten(vl);
            p.osc[o].on = v[vl] > 0;
        }
        p.tune = self.dial(TUNE) / 2.5;
        p.osc[1].freq = (self.dial(O2_FREQ) + 7.5) / 15.0;
        p.osc[2].freq = (self.dial(O3_FREQ) + 7.5) / 15.0;
        p.noise_volume = ten(NOISE);
        p.noise_on = v[NOISE] > 0;
        p.noise_pink = v[NOISE_COL] == 1;
        p.ext_volume = ten(EXT);
        p.ext_on = v[EXT] > 0;
        p.osc3_control = v[O3_KEY] == 1;
        p.mod_mix = ten(MOD_MIX);
        p.osc_mod = v[OSC_MOD] == 1;
        p.filter_mod = v[FLT_MOD] == 1;
        p.mod_wheel = self.dial(WHEEL);
        p.cutoff = (self.dial(CUTOFF) + 5.0) / 10.0;
        p.emphasis = ten(EMPH);
        p.contour_amount = ten(AMOUNT);
        let k = v[KBD];
        p.keyboard_control_1 = k == 1 || k == 3;
        p.keyboard_control_2 = k >= 2;
        p.filter_mode = MODES[usize::from(v[MODE]).min(4)];
        p.filter_poles = (v[POLES] + 1).clamp(1, 4) as u8;
        p.filter_contour = ContourKnobs { attack: ten(F_ATK), decay: ten(F_DEC), sustain: ten(F_SUS) };
        p.decay = v[DECAY_SW] == 1;
        p.loudness_contour = ContourKnobs { attack: ten(L_ATK), decay: ten(L_DEC), sustain: ten(L_SUS) };
        p.retrigger = v[RETRIG] == 1;
        p.glide = ten(GLIDE);
        p.glide_on = v[GLIDE] > 0;
        p.priority = [Priority::Low, Priority::Last, Priority::High][usize::from(v[PRIORITY]).min(2)];
        for n in 0..3 {
            // WAVE MODE, SHAPE and SHAPE MOD as the plug-in hands them to the voice (params.rs `controls`)
            let at = shape(n);
            p.shape[n] = ca72::voice::Shape {
                continuous: v[at] == 1,
                at: ca72::voice::shape_snapped(self.dial(at + 1) / 100.0 * ca72::voice::SHAPE_PLACES),
                modulated: v[at + 2] > 0,
                direction: [ModDirection::Onward, ModDirection::Onward, ModDirection::Back, ModDirection::Both]
                    [usize::from(v[at + 2]).min(3)],
            };
        }
        p
    }

    /// Oscillators 2's and 3's SYNC: the length of their cycle, quarter notes (none: free).
    pub fn osc_sync(&self) -> [Option<f64>; 3] {
        let len = |i: usize| {
            let s = usize::from(self.v[i]);
            (s > 0).then(|| {
                let (len, bars) = SYNC_LEN[(s - 1).min(17)];
                if bars { 4.0 * len } else { len }
            })
        };
        [None, len(id::O2_SYNC), len(id::O3_SYNC)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(i: usize, v: u16) -> String {
        let mut b = [0u8; 12];
        let n = PARAMS[i].text(v, &mut b);
        String::from_utf8(b[..n].to_vec()).unwrap()
    }

    #[test]
    fn defaults_in_range_and_names_fit() {
        for p in &PARAMS {
            assert!(p.step_of(p.default) <= p.max(), "{}", p.name);
            assert!(p.name.len() <= 8, "{}", p.name);
        assert!(PAGES.iter().all(|g| g.name.len() <= 10));
            let mut b = [0u8; 12];
            for v in [0, p.step_of(p.default), p.max()] {
                let n = p.text(v, &mut b);
                assert!(n > 0 && n <= 9, "{} {}", p.name, core::str::from_utf8(&b[..n]).unwrap());
            }
        }
    }

    #[test]
    fn text() {
        let c = PARAMS[id::CUTOFF].step_of(-3.604);
        assert_eq!(s(id::CUTOFF, c), "-3.60");
        assert_eq!(s(id::CUTOFF, 1000), "+5.00");
        assert_eq!(s(id::O1_VOL, 0), "OFF");
        assert_eq!(s(id::O1_VOL, 800), "8.00");
        assert_eq!(s(id::TUNE, 250), "0.00");
        assert_eq!(s(id::O1_RANGE, 3), "8'");
        assert_eq!(s(id::O3_WAVE, 1), "REV SAW");
        assert_eq!(s(id::DRIVE, 90), "9.0 DB");
        assert_eq!(s(id::LEVEL, 300), "0.0 DB");
        assert_eq!(s(id::TEMPO, PARAMS[id::TEMPO].step_of(120.0)), "120.0");
        let r = PARAMS[lfo(0, id::L_RATE)].step_of(rate_travel(2.0) as f32);
        assert_eq!(s(lfo(0, id::L_RATE), r), "2.00 HZ");
        let f = PARAMS[lfo(0, id::L_FADE)].step_of(fade_travel(0.9) as f32);
        assert_eq!(s(lfo(0, id::L_FADE), f), "IN 0.90S");
        assert_eq!(s(lfo(0, id::L_FADE), 500), "OFF");
        // FREQUENCY at its centre and at the semitone dial's +7 mark's pot place
        assert_eq!(s(id::O2_FREQ, 750), "0.00 ST");
        let at = PARAMS[id::O2_FREQ].step_of(0.1);
        assert_eq!(s(id::O2_FREQ, at), "+0.11 ST");
    }

    #[test]
    fn default_patch_is_the_plugins_panel() {
        let p = Patch::default().to_panel();
        let d = Panel::default();
        assert!(p.osc[0].on && !p.osc[1].on && !p.osc[2].on);
        assert_eq!(p.osc[0].waveform, Waveform::Sawtooth);
        assert!((p.osc[0].volume - 0.8).abs() < 1e-12);
        assert!((p.cutoff - 0.5).abs() < 1e-12 && p.emphasis == 0.0);
        assert!((p.contour_amount - d.contour_amount).abs() < 1e-12);
        assert_eq!(p.filter_poles, 4);
        assert!((p.osc[1].freq - 0.5).abs() < 1e-12 && p.tune == 0.0);
        assert!((Patch::default().output_gain() - 1.0).abs() < 1e-12);
        assert_eq!(Patch::default().name(), b"INIT");
    }

    #[test]
    fn drive_trim_follows_the_curve() {
        let mut p = Patch::default();
        p.v[id::DRIVE] = PARAMS[id::DRIVE].step_of(9.0);
        // halfway between 6 dB's -4.74 and 12 dB's -8.43
        let want = libm::pow(10.0, (-4.74 + (-8.43 + 4.74) * 0.5) / 20.0);
        assert!((p.output_gain() - want).abs() < 1e-6);
        assert!((p.drive_gain() - libm::pow(10.0, 9.0 / 20.0)).abs() < 1e-9);
    }

    #[test]
    fn nudge_clamps() {
        let mut p = Patch::default();
        assert!(!p.nudge(id::POLES, 5));
        assert!(p.nudge(id::POLES, -1));
        assert_eq!(p.v[id::POLES], 2);
        assert!(p.nudge(id::CUTOFF, -10000));
        assert_eq!(p.v[id::CUTOFF], 0);
    }
}
