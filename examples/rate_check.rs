//! M2: the CA-72's light voice at 44.1 kHz (the FM-1's rate) against 48 kHz (the rate its laws were fitted at).
//! Renders the same test sounds at both rates as raw f32 mono (`<out>/<case>_<rate>.f32`), for
//! `tools/rate_check.py` to measure: pitch, contour times, filter brightness and resonance.
//!
//!     cargo run --release --example rate_check -- build/rate

use ca72::light::Light;
use ca72::tuning::Range;
use ca72::voice::{ContourKnobs, Panel, Quality, Waveform};
use std::io::Write;

struct Case {
    name: &'static str,
    panel: Panel,
    note: i32,
    /// Key down at 0.1 s for `held` s, then the render runs `tail` s more.
    held: f64,
    tail: f64,
}

fn base() -> Panel {
    let mut p = Panel::default();
    p.quality = Quality::Potato;
    p.osc[0].range = Range::R8;
    p.osc[0].waveform = Waveform::Sawtooth;
    p.osc[0].volume = 0.8;
    p.cutoff = 1.0;
    p.emphasis = 0.0;
    p.contour_amount = 0.0;
    p.keyboard_control_1 = true;
    p.keyboard_control_2 = true;
    p.filter_contour = ContourKnobs { attack: 0.0, decay: 0.0, sustain: 1.0 };
    p.loudness_contour = ContourKnobs { attack: 0.0, decay: 0.0, sustain: 1.0 };
    p
}

fn cases() -> Vec<Case> {
    let mut v = Vec::new();
    for (name, note) in [("pitch_a2", 45), ("pitch_a4", 69), ("pitch_a6", 93)] {
        v.push(Case { name, panel: base(), note, held: 2.0, tail: 0.1 });
    }
    // The loudness contour alone (filter open): attack, decay to sustain, release (DECAY switch on).
    let mut env = base();
    env.loudness_contour = ContourKnobs { attack: 0.5, decay: 0.5, sustain: 0.3 };
    env.decay = true;
    v.push(Case { name: "env_loudness", panel: env, note: 57, held: 2.5, tail: 2.5 });
    // Filter brightness at three cutoffs, emphasis 0 and 0.7, filter contour off.
    for (name, cutoff, emph) in [
        ("filter_c02_e0", 0.2, 0.0),
        ("filter_c05_e0", 0.5, 0.0),
        ("filter_c08_e0", 0.8, 0.0),
        ("filter_c02_e7", 0.2, 0.7),
        ("filter_c05_e7", 0.5, 0.7),
        ("filter_c08_e7", 0.8, 0.7),
    ] {
        let mut p = base();
        p.cutoff = cutoff;
        p.emphasis = emph;
        p.keyboard_control_1 = false;
        p.keyboard_control_2 = false;
        v.push(Case { name, panel: p, note: 33, held: 2.0, tail: 0.1 });
    }
    // Self-oscillation: no oscillator, emphasis full, the ladder sings at its cutoff.
    for (name, cutoff) in [("selfosc_c04", 0.4), ("selfosc_c06", 0.6), ("selfosc_c08", 0.8)] {
        let mut p = base();
        p.osc[0].on = false;
        p.cutoff = cutoff;
        p.emphasis = 1.0;
        p.keyboard_control_1 = false;
        p.keyboard_control_2 = false;
        v.push(Case { name, panel: p, note: 45, held: 3.0, tail: 0.1 });
    }
    v
}

fn render(c: &Case, rate: f64) -> Vec<f32> {
    let mut l = Light::new(rate);
    l.set_seed(0x1ad_de7b0);
    l.set_panel(&c.panel);
    let n = |s: f64| (s * rate).round() as usize;
    let (on, off, end) = (n(0.1), n(0.1 + c.held), n(0.1 + c.held + c.tail));
    let mut out = Vec::with_capacity(end);
    for i in 0..end {
        if i == on {
            l.note(c.note, true);
        }
        if i == off {
            l.note(c.note, false);
        }
        out.push(l.tick(0.0) as f32);
    }
    out
}

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| "build/rate".into());
    std::fs::create_dir_all(&dir).expect("out dir");
    for c in cases() {
        for rate in [44100.0, 48000.0] {
            let s = render(&c, rate);
            let mut f = std::fs::File::create(format!("{dir}/{}_{}.f32", c.name, rate as u32)).expect("create");
            for v in &s {
                f.write_all(&v.to_le_bytes()).expect("write");
            }
        }
        println!("{}", c.name);
    }
}
