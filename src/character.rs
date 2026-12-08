//! ENTROPY: each voice its own parts (its oscillators' tunings, its cutoff, its knobs off their marks) and its
//! oscillators' and cutoff's slow movements. Ported from the CA-72 plug-in's `character.rs` and the ENTROPY parts
//! of its `engine.rs` (`entropy_depth`, `mix_of`, `jacks`, `entropy_panel`, `voice_seed`, `out_of_step`; Idle
//! Foundry, GPL-3.0-or-later): the same figures, draws and order, so a voice of the same seed moves as the CA-72's.

use ca72::voice::Panel;

/// ENTROPY's figures at 100 %: the standard deviations of a voice's own tolerances and movements.
pub mod entropy {
    pub const CENTS: f64 = 4.0;
    pub const DRIFT_CENTS: f64 = 3.0;
    pub const DRIFT_TAU: f64 = 4.0;
    pub const WAVER_CENTS: f64 = 0.4;
    pub const WAVER_HZ: f64 = 30.0;
    pub const CUTOFF: f64 = 0.04;
    pub const CUTOFF_DRIFT: f64 = 0.015;
    pub const KNOB: f64 = 0.012;
    pub const STEP: u32 = 64;
}

const OSCILLATORS: usize = 3;
const KNOBS: usize = 10;
/// The knobs a CA-72 voice's character covers (engine.rs `ENTROPY_KNOBS`).
pub const ENTROPY_KNOBS: usize = 6;
/// How far ENTROPY goes at 100 % (engine.rs `ENTROPY_DEPTH`), its floor below the knee for the oscillators alone
/// (`ENTROPY_FLOOR`, `ENTROPY_KNEE`).
pub const ENTROPY_DEPTH: f64 = 2.0;
pub const ENTROPY_FLOOR: f64 = 0.75;
pub const ENTROPY_KNEE: f64 = 0.05;

/// ENTROPY's amounts for the voices at `amount` (0..1 of the knob): the cutoff's and knobs' (`entropy`), the
/// oscillators' (`oscillators`), and the larger (`at`, the character's own draw).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Amounts {
    pub entropy: f64,
    pub oscillators: f64,
    pub at: f64,
}

impl Amounts {
    pub fn of(amount: f64) -> Amounts {
        let entropy = ((amount - ENTROPY_KNEE) / (1.0 - ENTROPY_KNEE)).clamp(0.0, 1.0) * ENTROPY_DEPTH;
        let oscillators = ENTROPY_FLOOR * (amount / ENTROPY_KNEE).clamp(0.0, 1.0) + entropy;
        Amounts { entropy, oscillators, at: oscillators.max(entropy) }
    }
}

/// Voice `k`'s seed from the instance's (the first voice's the instance's own).
pub fn voice_seed(seed: u64, k: usize) -> u64 {
    if k == 0 { seed } else { seed ^ ((k as u64 + 1) << 48) }
}

/// Where voice `k`'s oscillators start on their ramps (none for the first: at rest).
pub fn out_of_step(k: usize, s: u64) -> Option<f64> {
    if k == 0 {
        return None;
    }
    let x = voice_seed(s, k).wrapping_add(3).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    Some(((x ^ (x >> 29)) >> 11) as f64 / (1u64 << 53) as f64)
}

#[derive(Debug, Clone)]
pub struct Character {
    oscillators: usize,
    knobs: usize,
    tune: [f64; OSCILLATORS],
    cutoff: f64,
    knob: [f64; KNOBS],
    drift: [f64; OSCILLATORS + 1],
    waver: [f64; OSCILLATORS],
    rng: u64,
    count: u32,
    rate: f64,
    drift_ab: (f64, f64),
    waver_ws: (f64, f64),
}

impl Character {
    pub fn new(seed: u64, oscillators: usize, knobs: usize) -> Character {
        let oscillators = oscillators.min(OSCILLATORS);
        let knobs = knobs.min(KNOBS);
        let mut c = Character {
            oscillators,
            knobs,
            tune: [0.0; OSCILLATORS],
            cutoff: 0.0,
            knob: [0.0; KNOBS],
            drift: [0.0; OSCILLATORS + 1],
            waver: [0.0; OSCILLATORS],
            rng: (seed ^ 0x5EED_0FA1_A106_0000) | 1,
            count: 0,
            rate: f64::NAN,
            drift_ab: (0.0, 0.0),
            waver_ws: (0.0, 0.0),
        };
        for k in 0..oscillators {
            c.tune[k] = c.normal();
        }
        c.cutoff = c.normal();
        for k in 0..knobs {
            c.knob[k] = c.normal();
        }
        for k in 0..=oscillators {
            c.drift[k] = c.normal();
        }
        c
    }

    fn uniform(&mut self) -> f64 {
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        let x = self.rng.wrapping_mul(0x2545_F491_4F6C_DD1D);
        (x >> 11) as f64 / (1u64 << 53) as f64 - 0.5
    }

    fn normal(&mut self) -> f64 {
        let a = self.uniform() + 0.5;
        let b = self.uniform() + 0.5;
        libm::sqrt(-2.0 * libm::log(a.max(1e-300))) * libm::cos(core::f64::consts::TAU * b)
    }

    /// Knob `k`'s rotation `x` (0..1) with this voice's tolerance, by `amount` of ENTROPY.
    pub fn knob(&self, k: usize, x: f64, amount: f64) -> f64 {
        (x + amount * entropy::KNOB * self.knob[k.min(self.knobs.max(1) - 1)]).clamp(0.0, 1.0)
    }

    /// One sample's offsets by `amount` of ENTROPY at `rate`: each oscillator's, cents, and the cutoff's, octaves.
    pub fn offsets(&mut self, amount: f64, rate: f64) -> ([f64; OSCILLATORS], f64) {
        if rate.to_bits() != self.rate.to_bits() {
            self.rate = rate;
            let a = libm::exp(-f64::from(entropy::STEP) / (rate * entropy::DRIFT_TAU));
            self.drift_ab = (a, libm::sqrt(1.0 - a * a));
            let w = libm::exp(-core::f64::consts::TAU * entropy::WAVER_HZ / rate);
            self.waver_ws = (w, entropy::WAVER_CENTS * libm::sqrt(12.0 * (1.0 + w) / (1.0 - w)));
        }
        if self.count == 0 {
            self.count = entropy::STEP;
            let (a, b) = self.drift_ab;
            for k in 0..=self.oscillators {
                let g = (self.uniform() + self.uniform() + self.uniform() + self.uniform()) * libm::sqrt(3.0);
                self.drift[k] = a * self.drift[k] + b * g;
            }
        }
        self.count -= 1;
        let (w, scale) = self.waver_ws;
        for k in 0..self.oscillators {
            let x = self.uniform() * scale;
            self.waver[k] = w * self.waver[k] + (1.0 - w) * x;
        }
        let mut cents = [0.0; OSCILLATORS];
        for (k, c) in cents.iter_mut().enumerate().take(self.oscillators) {
            *c = amount * (entropy::CENTS * self.tune[k] + entropy::DRIFT_CENTS * self.drift[k] + self.waver[k]);
        }
        let d = self.drift[self.oscillators];
        (cents, amount * (entropy::CUTOFF * self.cutoff + entropy::CUTOFF_DRIFT * d))
    }

    /// The sample's detune (cents, each oscillator) and cutoff offset (octaves) as the CA-72's `jacks` gives them.
    pub fn jacks(&mut self, a: &Amounts, rate: f64) -> ([f64; OSCILLATORS], f64) {
        if a.at > 0.0 {
            let (cents, cutoff) = self.offsets(a.at, rate);
            (cents.map(|c| c * a.oscillators / a.at), cutoff * a.entropy / a.at)
        } else {
            ([0.0; OSCILLATORS], 0.0)
        }
    }

    /// The panel with this voice's tolerances by `amount` (the entropy part) of ENTROPY.
    pub fn panel(&self, mut p: Panel, amount: f64) -> Panel {
        let k = |i: usize, x: f64| self.knob(i, x, amount);
        p.emphasis = k(0, p.emphasis);
        p.filter_contour.attack = k(1, p.filter_contour.attack);
        p.filter_contour.decay = k(2, p.filter_contour.decay);
        p.loudness_contour.attack = k(3, p.loudness_contour.attack);
        p.loudness_contour.decay = k(4, p.loudness_contour.decay);
        p.glide = k(5, p.glide);
        p
    }
}
