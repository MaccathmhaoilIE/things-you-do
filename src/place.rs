//! Where a voice sits in the stereo field: SPREAD, INNER, PLACE and DOUBLE's pair. Ported from plugin-kit's
//! `plugin-kit-stereo/src/place.rs` (Idle Foundry, the CA-72's dependency at 91faf69), which the CA-72 plug-in
//! places its POLY voices with; the same figures, the same law.

/// The gains (left, right) at `pan` (0 left, 1 right): constant power, both whole (1, 1) in the centre.
pub fn pan_gains(pan: f64) -> (f32, f32) {
    let a = pan.clamp(0.0, 1.0) * core::f64::consts::FRAC_PI_2;
    (
        (core::f64::consts::SQRT_2 * libm::cos(a)) as f32,
        (core::f64::consts::SQRT_2 * libm::sin(a)) as f32,
    )
}

/// Where the voices POLY plays sit at full SPREAD: EVEN (edge to edge, the first two at the edges) or CENTRE (from
/// the centre out by the golden ratio).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Placement {
    #[default]
    Even,
    Centre,
}

/// The most voices placed apart.
const MOST: usize = 10;

/// How far out DOUBLE's pair of one voice alone (POLY off) sits at full SPREAD: all the way.
pub const ALONE: f64 = 1.0;

impl Placement {
    /// Where voice `k` of `n` sits at full SPREAD, -1 (left) to 1 (right).
    pub fn place(self, k: usize, n: usize) -> f64 {
        let n = n.clamp(2, MOST);
        let k = k % n;
        match self {
            Placement::Centre => 2.0 * (0.5 + k as f64 * 0.618_033_988_749_894_8).fract() - 1.0,
            Placement::Even => {
                let side = n / 2;
                if k >= 2 * side {
                    return 0.0;
                }
                let i = k / 2;
                let middle = side / 2;
                let j = match i {
                    0 => 0,
                    1 => middle,
                    _ if i <= middle => i - 1,
                    _ => i,
                };
                let at = 1.0 - 2.0 * j as f64 / (n - 1) as f64;
                if k % 2 == 0 { -at } else { at }
            }
        }
    }

    /// How far out DOUBLE's pair of voice `k` of `n` sits at full SPREAD: as far as the voice's own place.
    pub fn pair(self, k: usize, n: usize) -> f64 {
        self.place(k, n).abs()
    }

    /// The side voice `k` of `n` sits on (a voice in the centre: the side its turn falls on, the left first).
    pub fn side(self, k: usize, n: usize) -> f64 {
        let place = self.place(k, n);
        if place != 0.0 {
            place.signum()
        } else if (k % n.clamp(2, MOST)) % 2 == 0 {
            -1.0
        } else {
            1.0
        }
    }
}

/// How far out on its side a voice sits by `inner` (0..1) of INNER, for `out` (0 centre to 1 edge).
pub fn band(inner: f64, out: f64) -> f64 {
    inner + (1.0 - inner) * out
}

/// The gains that put voice `k` of `n` in its place by `spread` (0..1) and `inner` (0..1); both whole at SPREAD 0.
pub fn voice_gains(spread: f64, inner: f64, placement: Placement, k: usize, n: usize) -> (f32, f32) {
    if spread > 0.0 {
        let at = spread * placement.side(k, n) * band(inner, placement.place(k, n).abs());
        pan_gains(0.5 + 0.5 * at)
    } else {
        (1.0, 1.0)
    }
}

/// DOUBLE's pair `out` (0 to 1, or ALONE) by `spread` and `inner`: the gains of the voice (half the detune flat)
/// that far to the right, and of its twin (half sharp) as far to the left.
pub fn pair_gains(spread: f64, inner: f64, out: f64) -> [(f32, f32); 2] {
    let at = spread * band(inner, out);
    [pan_gains(0.5 + 0.5 * at), pan_gains(0.5 - 0.5 * at)]
}

/// DOUBLE's trim on the output: a note's two voices add in power, so it is turned down by two's square root.
pub const DOUBLE_TRIM: f64 = core::f64::consts::FRAC_1_SQRT_2;

/// UNISON's trim for `voices` voices on every key: they add in power.
pub fn unison_trim(voices: usize) -> f64 {
    1.0 / libm::sqrt(voices as f64)
}

/// The time constant, s, with which a voice's place follows SPREAD and the rest (a step glides, not a click).
pub const GLIDE: f64 = 0.010;

/// A one-pole glide's share of the way a sample at `rate` Hz.
pub fn glide_share(rate: f64) -> f64 {
    if rate > 0.0 { 1.0 - libm::exp(-1.0 / (GLIDE * rate)) } else { 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_power_and_centre_whole() {
        let (l, r) = pan_gains(0.5);
        assert!((l - 1.0).abs() < 1e-6 && (r - 1.0).abs() < 1e-6);
        for p in [0.0, 0.2, 0.7, 1.0] {
            let (l, r) = pan_gains(p);
            assert!((l * l + r * r - 2.0).abs() < 1e-5);
        }
        assert_eq!(Placement::Even.place(0, 4), -1.0);
        assert_eq!(Placement::Even.place(1, 4), 1.0);
    }
}
