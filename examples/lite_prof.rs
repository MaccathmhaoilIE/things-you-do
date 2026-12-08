//! One voice (FULL, slot 1 as POLY with 1 voice, as tools/bench.sh's "1 0") for 2 s: for callgrind.
use model_dee::engine::{Engine, Quality};
use model_dee::factory;
fn main() {
    let mut e = Engine::new();
    let mut p = factory::patch(0);
    p.v[model_dee::params::id::PLAY] = 1;
    e.set_patch(&p);
    e.set_quality(Quality::Full);
    e.set_voices(1);
    for k in [60, 64, 67, 71] { e.note_on(k); }
    let mut b = vec![0i16; 256];
    let mut acc = 0i64;
    for _ in 0..(2 * 44100 / 128) {
        e.render(&mut b);
        acc += i64::from(b[0]);
    }
    println!("{acc}");
}
