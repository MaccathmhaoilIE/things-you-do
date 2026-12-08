//! The four LFOs, ported from the CA-72 plug-in's `crates/ca72-plugin/src/lfo.rs` (Idle Foundry, GPL-3.0-or-later)
//! for one voice: the same generators (the WAVEFORM switch's six shapes, REVERSE, BI or UNI, PHASE, FADE in or
//! out, FREE / RETRIG / ENV, EDGES SOFT's 2 ms slew or SHARP, LEVEL), RATE or a division of the tempo, and the same
//! modulation: each route moves its knob's travel by depth x the LFO's value, clamped, through the knob's own law
//! (lfo.rs `Target::write`), every `STEP` samples, as the CA-72's engine applies it (engine.rs `modulate`).
//!
//! What differs, for one voice and no host: MONO is moot (one voice); a timed FREE LFO keeps time from power-on at
//! the patch's TEMPO (there is no host transport); an LFO moving another LFO's knobs (RATE, PHASE, FADE, LEVEL)
//! does so every step, where the CA-72 runs those generators on 0.5 ms ticks; up to `ROUTES` routes an LFO.

use crate::params::{
    DEST_LFO0, DEST_SHAPE0, DEST_SPREAD, LFOS, PARAMS, Patch, ROUTES, SYNC_LEN, drive_gain, fade_s, id, lfo, output_gain, rate_hz,
};
use ca72::freq_dial::{Law, Pot};
use ca72::voice::{Panel, feedback_law};

/// How often the modulation reaches the voice, samples (ca72-plugin smooth.rs `STEP`).
pub const STEP: usize = 32;
/// EDGES SOFT: a jump of the output takes this long from 10 to 90 % (lfo.rs `SOFT_EDGE`).
const SOFT_EDGE: f64 = 0.002;
/// Where ENV's one cycle holds (lfo.rs `ENV_END`).
const ENV_END: f64 = 1.0 - 1e-9;
/// The shark tooth legend's top (lfo.rs `SHARK_PEAK`).
const SHARK_PEAK: f64 = 14.0 / 22.0;
/// The rectangles' duty cycles: SQUARE's exactly a half, WIDE and NARROW the circuit's (lfo.rs `duty` at the
/// switch's places 3, 4 and 5).
const DUTY: [f64; 3] = [0.5, 0.30, 0.179];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    #[default]
    Free,
    Retrig,
    Env,
}

/// An LFO's settings as the generator takes them (lfo.rs `Settings`).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Settings {
    /// The WAVEFORM switch's place, 0..5.
    pub wave: usize,
    pub reverse: bool,
    pub hz: f64,
    /// Timed: the cycle's length in quarter notes.
    pub timed: Option<f64>,
    /// PHASE, cycles.
    pub phase: f64,
    /// FADE, s: in above 0, out below.
    pub fade: f64,
    pub mode: Mode,
    pub uni: bool,
    pub sharp: bool,
    /// LEVEL, 0..1.
    pub level: f64,
}

/// The switch's place `k` at `p` (0..1 of its cycle), -1..1 (lfo.rs `place` and `shape` at the six places).
fn place(k: usize, p: f64) -> f64 {
    match k {
        0 => {
            if p < 0.5 {
                -1.0 + 4.0 * p
            } else {
                3.0 - 4.0 * p
            }
        }
        1 => {
            if p < SHARK_PEAK {
                -1.0 + 2.0 * p / SHARK_PEAK
            } else {
                -(p - SHARK_PEAK) / (1.0 - SHARK_PEAK)
            }
        }
        2 => 2.0 * p - 1.0,
        k => {
            if p < DUTY[(k - 3).min(2)] {
                1.0
            } else {
                -1.0
            }
        }
    }
}

impl Settings {
    /// The waveform at `phase` (cycles), REVERSE and POLARITY as set (lfo.rs `Settings::shaped`, `read`).
    fn shaped(&self, phase: f64) -> f64 {
        let p = phase - libm::floor(phase);
        let x = place(self.wave, if self.reverse { 1.0 - p } else { p });
        if self.uni { 0.5 * (x + 1.0) } else { x }
    }

    /// FADE's gain `since` s after the note that started it (lfo.rs `fade_gain`).
    fn fade_gain(&self, since: f64, started: bool) -> f64 {
        if self.fade > 0.0 {
            if started { (since / self.fade).clamp(0.0, 1.0) } else { 0.0 }
        } else if self.fade < 0.0 && started {
            (1.0 + since / self.fade).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }

    /// Cycles a sample at `rate` Hz and `tempo` BPM.
    fn per(&self, rate: f64, tempo: f64) -> f64 {
        match self.timed {
            Some(q) => tempo / 60.0 / q / rate,
            None => self.hz / rate,
        }
    }
}

/// One generator (lfo.rs `Gen`, without ON's mute: an LFO here is always on).
#[derive(Clone, Copy, Debug, Default)]
pub struct Gen {
    cycles: f64,
    since: f64,
    started: bool,
    out: f64,
}

impl Gen {
    fn start(&mut self, s: &Settings) {
        if s.mode != Mode::Free {
            self.cycles = 0.0;
        }
        self.since = 0.0;
        self.started = true;
    }

    fn value(&mut self, s: &Settings, clock: Option<f64>, dt: f64) -> f64 {
        let c = match (s.mode, clock) {
            (Mode::Free, Some(c)) => c,
            (Mode::Env, _) if !self.started => ENV_END,
            (Mode::Env, _) => self.cycles.min(ENV_END),
            _ => self.cycles,
        };
        let at = (s.phase + c).rem_euclid(1.0);
        let x = s.shaped(at) * s.fade_gain(self.since, self.started);
        self.out = if s.sharp {
            x
        } else {
            let tau = SOFT_EDGE / libm::log(9.0);
            self.out + (x - self.out) * (1.0 - libm::exp(-dt / tau))
        };
        self.out
    }

    fn advance(&mut self, s: &Settings, per: f64, n: usize, dt: f64) {
        let c = self.cycles + per * n as f64;
        self.cycles = if s.mode == Mode::Env { c.min(1.0) } else { c - libm::floor(c) };
        self.since += dt * n as f64;
    }
}

/// A route: where (an index of `params::DESTS`) and how far (-1..1 of the knob's travel).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Route {
    pub dest: usize,
    pub depth: f64,
}

/// The patch's LFOs, as the engine runs them.
#[derive(Clone, Debug, Default)]
pub struct Lfos {
    pub settings: [Settings; LFOS],
    pub routes: [[Route; ROUTES]; LFOS],
    /// The knobs' travel as the patch has them, by DESTS index.
    base: Base,
    gens: [Gen; LFOS],
    values: [f64; LFOS],
    dt: f64,
    /// Samples since power-on (a timed FREE LFO's clock), and the tempo.
    clock: u64,
    tempo: f64,
    /// Whether any route moves anything, and whether any moves an LFO's own knob.
    pub active: bool,
    cross: bool,
    /// The patch, for the modulated panel's knobs no route moves.
    patch: Patch,
}

/// Each DESTS index's base travel.
#[derive(Clone, Debug)]
struct Base([f64; 44]);

impl Default for Base {
    fn default() -> Base {
        Base([0.0; 44])
    }
}

impl core::ops::Index<usize> for Base {
    type Output = f64;
    fn index(&self, i: usize) -> &f64 {
        &self.0[i]
    }
}

/// A DESTS index's base travel from the patch (lfo.rs `Target::travel`).
fn base_travel(p: &Patch, dest: usize) -> f64 {
    let t = |i: usize| PARAMS[i].travel(p.v[i]);
    match dest {
        1 => t(id::TUNE),
        2 => t(id::GLIDE),
        3 => t(id::MOD_MIX),
        4 => Pot::Two.knob_at(Law::Semitones, (p.dial(id::O2_FREQ) + 7.5) / 15.0),
        5 => Pot::Three.knob_at(Law::Semitones, (p.dial(id::O3_FREQ) + 7.5) / 15.0),
        6 => t(id::O1_VOL),
        7 => t(id::EXT),
        8 => t(id::O2_VOL),
        9 => t(id::NOISE),
        10 => t(id::O3_VOL),
        11 => t(id::CUTOFF),
        12 => t(id::EMPH),
        13 => t(id::AMOUNT),
        14 => t(id::F_ATK),
        15 => t(id::F_DEC),
        16 => t(id::F_SUS),
        17 => t(id::L_ATK),
        18 => t(id::L_DEC),
        19 => t(id::L_SUS),
        20 => t(id::VOLUME),
        21 => t(id::FEEDBACK),
        22 => t(id::DRIVE),
        23 => t(id::LEVEL),
        d if (DEST_SHAPE0..DEST_SHAPE0 + 3).contains(&d) => t(id::shape(d - DEST_SHAPE0) + 1),
        DEST_SPREAD => t(id::SPREAD),
        d if (DEST_LFO0..DEST_SHAPE0).contains(&d) => {
            let (n, k) = ((d - DEST_LFO0) / 4, (d - DEST_LFO0) % 4);
            let i = [id::L_RATE, id::L_PHASE, id::L_FADE, id::L_LEVEL][k];
            // (FADE's travel: its knob's, -1..1 about the centre, as 0..1)
            PARAMS[lfo(n, i)].travel(p.v[lfo(n, i)])
        }
        _ => 0.0,
    }
}

/// An LFO's settings from the patch, with its own knobs at `travel` (RATE, PHASE, FADE, LEVEL; 0..1 each).
fn settings_at(p: &Patch, n: usize, travel: [f64; 4]) -> Settings {
    let v = |k: usize| p.v[lfo(n, k)];
    let wave = usize::from(v(id::L_WAVE));
    let sync = usize::from(v(id::L_SYNC));
    let out = v(id::L_OUT);
    Settings {
        wave: wave % 6,
        reverse: wave >= 6,
        hz: rate_hz(travel[0]),
        timed: (sync > 0).then(|| {
            let (len, bars) = SYNC_LEN[(sync - 1).min(17)];
            if bars { 4.0 * len } else { len }
        }),
        phase: travel[1],
        fade: fade_s(2.0 * travel[2] - 1.0),
        mode: [Mode::Free, Mode::Retrig, Mode::Env][usize::from(v(id::L_MODE)).min(2)],
        uni: out & 1 == 1,
        sharp: out >= 2,
        level: travel[3],
    }
}

/// The travels of an LFO's own knobs as the patch has them (RATE, PHASE, FADE's 0..1, LEVEL).
fn own_travel(p: &Patch, n: usize) -> [f64; 4] {
    [id::L_RATE, id::L_PHASE, id::L_FADE, id::L_LEVEL].map(|k| PARAMS[lfo(n, k)].travel(p.v[lfo(n, k)]))
}

impl Lfos {
    /// A patch's LFOs; the generators keep running (FREE) across a patch change, as the CA-72's do.
    pub fn set_patch(&mut self, p: &Patch) {
        self.patch = *p;
        self.tempo = p.dial(id::TEMPO);
        self.active = false;
        self.cross = false;
        for n in 0..LFOS {
            self.settings[n] = settings_at(p, n, own_travel(p, n));
            for r in 0..ROUTES {
                let dest = usize::from(p.v[lfo(n, id::L_DEST + 2 * r)]);
                let depth = p.dial(lfo(n, id::L_DEST + 2 * r + 1)) / 100.0;
                self.routes[n][r] = Route { dest, depth };
                if dest != 0 && depth != 0.0 {
                    self.active = true;
                    self.cross |= (DEST_LFO0..DEST_SHAPE0).contains(&dest);
                }
            }
        }
        for (d, b) in self.base.0.iter_mut().enumerate() {
            *b = base_travel(p, d);
        }
    }

    /// A note started: RETRIG on every key; ENV and FADE also when `full` (from silence, or RETRIGGER on: lfo.rs
    /// `Bank::start_shared`).
    pub fn note(&mut self, full: bool) {
        for (g, s) in self.gens.iter_mut().zip(&self.settings) {
            if full || s.mode == Mode::Retrig {
                g.start(s);
            }
        }
    }

    /// The sum of depth x value of every route to `dest`, and whether any goes there.
    fn sum(&self, dest: usize) -> (f64, bool) {
        let (mut s, mut any) = (0.0, false);
        for n in 0..LFOS {
            for r in &self.routes[n] {
                if r.dest == dest && r.depth != 0.0 {
                    s += r.depth * self.values[n];
                    any = true;
                }
            }
        }
        (s, any)
    }

    /// One step of `n` samples at `rate` Hz: every LFO's value now, then each moved on (engine.rs `modulate`,
    /// lfo.rs `Bank::step`, `advance`).
    pub fn step(&mut self, n: usize, rate: f64) {
        if self.cross {
            // (Each LFO's own knobs moved by the values of the step before: lfo.rs `moved`.)
            for j in 0..LFOS {
                let mut tr = own_travel(&self.patch, j);
                for (k, t) in tr.iter_mut().enumerate() {
                    let (s, any) = self.sum(DEST_LFO0 + 4 * j + k);
                    if any {
                        *t = (*t + s).clamp(0.0, 1.0);
                    }
                }
                let timed = self.settings[j].timed;
                self.settings[j] = settings_at(&self.patch, j, tr);
                if timed.is_some() {
                    // (RATE is not moved while timed: lfo.rs `target_of`.)
                    self.settings[j].timed = timed;
                }
            }
        }
        for k in 0..LFOS {
            let s = self.settings[k];
            let clock = match (s.timed, s.mode) {
                (Some(_), Mode::Free) => {
                    let c = self.clock as f64 * s.per(rate, self.tempo);
                    Some(c - libm::floor(c))
                }
                _ => None,
            };
            self.values[k] = self.gens[k].value(&s, clock, self.dt) * s.level;
        }
        let dt = 1.0 / rate;
        for k in 0..LFOS {
            let s = self.settings[k];
            self.gens[k].advance(&s, s.per(rate, self.tempo), n, dt);
        }
        self.dt = n as f64 * dt;
        self.clock += n as u64;
    }

    /// The knob `dest` at its base travel plus its routes, clamped; None if no route moves it.
    fn moved(&self, dest: usize) -> Option<f64> {
        let (s, any) = self.sum(dest);
        any.then(|| (self.base[dest] + s).clamp(0.0, 1.0))
    }

    /// The panel `p` (the patch's, with the wheels) with the routed knobs where the LFOs have them now
    /// (lfo.rs `Target::write_panel`).
    pub fn panel(&self, mut p: Panel) -> Panel {
        let law = Law::Semitones;
        for dest in 1..20 {
            let Some(t) = self.moved(dest) else { continue };
            match dest {
                1 => p.tune = 2.0 * t - 1.0,
                2 => p.glide = t,
                3 => p.mod_mix = t,
                4 => p.osc[1].freq = Pot::Two.wiper_at(law, t),
                5 => p.osc[2].freq = Pot::Three.wiper_at(law, t),
                6 => p.osc[0].volume = t,
                7 => p.ext_volume = t,
                8 => p.osc[1].volume = t,
                9 => p.noise_volume = t,
                10 => p.osc[2].volume = t,
                11 => p.cutoff = t,
                12 => p.emphasis = t,
                13 => p.contour_amount = t,
                14 => p.filter_contour.attack = t,
                15 => p.filter_contour.decay = t,
                16 => p.filter_contour.sustain = t,
                17 => p.loudness_contour.attack = t,
                18 => p.loudness_contour.decay = t,
                _ => p.loudness_contour.sustain = t,
            }
        }
        for n in 0..3 {
            if let Some(t) = self.moved(DEST_SHAPE0 + n) {
                p.shape[n].at = ca72::voice::shape_snapped(t * ca72::voice::SHAPE_PLACES);
            }
        }
        p
    }

    /// SPREAD where the LFOs have it (0..1), if a route moves it.
    pub fn spread(&self) -> Option<f64> {
        self.moved(DEST_SPREAD)
    }

    /// The output's gain, DRIVE's gain and FEEDBACK's share with VOLUME, FEEDBACK, DRIVE and LEVEL where the
    /// LFOs have them (lfo.rs `Target::write`: VOLUME its travel, DRIVE 24 dB along it, LEVEL -30..+12 dB along
    /// it, FEEDBACK through its taper).
    pub fn output(&self) -> (f64, f64, f64) {
        let p = &self.patch;
        let volume = self.moved(20).unwrap_or(self.base[20]);
        let feedback = self.moved(21).unwrap_or(self.base[21]);
        let drive = self.moved(22).map_or(p.dial(id::DRIVE), |t| 24.0 * t);
        let level = self.moved(23).map_or(p.dial(id::LEVEL), |t| -30.0 + 42.0 * t);
        (output_gain(volume, level, drive, &p.curve), drive_gain(drive), feedback_law(feedback))
    }

    /// Whether any route moves VOLUME, FEEDBACK, DRIVE or LEVEL.
    pub fn moves_output(&self) -> bool {
        (20..24).any(|d| self.sum(d).1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{PARAMS, rate_travel};

    fn patch_with(n: usize, k: usize, x: f32) -> Patch {
        let mut p = Patch::default();
        p.v[lfo(n, k)] = PARAMS[lfo(n, k)].step_of(x);
        p
    }

    #[test]
    fn waves_at_their_corners() {
        let s = Settings { wave: 0, ..Default::default() };
        assert_eq!(s.shaped(0.0), -1.0);
        assert_eq!(s.shaped(0.5), 1.0);
        let saw = Settings { wave: 2, ..Default::default() };
        assert_eq!(saw.shaped(0.25), -0.5);
        let rev = Settings { wave: 2, reverse: true, ..Default::default() };
        assert_eq!(rev.shaped(0.25), 0.5);
        let uni = Settings { wave: 2, uni: true, ..Default::default() };
        assert_eq!(uni.shaped(0.0), 0.0);
        let narrow = Settings { wave: 5, ..Default::default() };
        assert_eq!(narrow.shaped(0.17), 1.0);
        assert_eq!(narrow.shaped(0.18), -1.0);
    }

    #[test]
    fn env_runs_one_cycle_and_holds() {
        let mut p = patch_with(0, id::L_MODE, 2.0);
        p.v[lfo(0, id::L_WAVE)] = 2; // SAW
        p.v[lfo(0, id::L_OUT)] = 2; // SHARP
        p.v[lfo(0, id::L_RATE)] = PARAMS[lfo(0, id::L_RATE)].step_of(rate_travel(10.0) as f32);
        p.v[lfo(0, id::L_DEST)] = 11;
        p.v[lfo(0, id::L_DEST + 1)] = PARAMS[lfo(0, id::L_DEST + 1)].step_of(50.0);
        let mut l = Lfos::default();
        l.set_patch(&p);
        assert!(l.active);
        l.note(true);
        l.step(32, 48000.0);
        assert!((l.values[0] + 1.0).abs() < 1e-9);
        for _ in 0..200 {
            l.step(32, 48000.0);
        }
        assert!(l.values[0] > 0.999);
    }

    #[test]
    fn a_route_moves_cutoff_through_its_travel() {
        let mut p = Patch::default();
        p.v[lfo(0, id::L_WAVE)] = 3; // SQUARE
        p.v[lfo(0, id::L_OUT)] = 2; // BI SHARP
        p.v[lfo(0, id::L_DEST)] = 11;
        p.v[lfo(0, id::L_DEST + 1)] = PARAMS[lfo(0, id::L_DEST + 1)].step_of(25.0);
        let mut l = Lfos::default();
        l.set_patch(&p);
        l.step(32, 48000.0);
        let c = l.panel(p.to_panel()).cutoff;
        assert!((c - 0.75).abs() < 1e-9, "{c}");
    }

    #[test]
    fn default_patch_has_no_lfo_running() {
        let mut l = Lfos::default();
        l.set_patch(&Patch::default());
        assert!(!l.active);
        let p = Patch::default();
        assert_eq!(l.settings[0].hz, rate_hz(PARAMS[lfo(0, id::L_RATE)].travel(p.v[lfo(0, id::L_RATE)])));
    }
}
