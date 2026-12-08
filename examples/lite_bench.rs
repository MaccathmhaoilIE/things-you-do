//! One CA-72 voice per factory preset, its filter at 8x, 4x and 2x: native time per second of audio.
use ca72::light::Light;
use model_dee::factory;
use std::time::Instant;
fn main() {
    for (os, taps) in [(8usize, 79usize), (4, 79), (2, 79), (4, 39), (2, 39), (2, 23), (2, 15)] {
        let mut total = 0.0;
        let mut acc = 0.0f64;
        for i in 0..factory::FACTORY.len() {
            let p = factory::patch(i);
            let mut v = Light::with_filter(44100.0, os, taps);
            v.set_panel(&p.to_panel());
            v.note(60, true);
            let t = Instant::now();
            for _ in 0..44100 { acc += v.tick(0.0); }
            total += t.elapsed().as_secs_f64();
        }
        println!("os {os} taps {taps}: {:.2} ms per voice-second (avg over bank) {acc:.1}", 1000.0 * total / factory::FACTORY.len() as f64);
    }
}
