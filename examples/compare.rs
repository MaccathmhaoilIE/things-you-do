//! The factory bank against the CA-72 plug-in: each factory patch played by Things you do's engine (its panel, LFOs and
//! output chain) at 48 kHz, the CA-72's rate, on a phrase of
//! `[{"t": s, "kind": "on" | "off", "note": n}, ..]` (the CA-72's preset_levels `CA72_PHRASE` format), written
//! as stereo f32 (interleaved) `<dir>/<Name_With_Underscores>.f32` for `tools/compare.py`.
//!
//!     cargo run --release --example compare -- phrase.json out_dir

use model_dee::engine::{Engine, Quality};
use model_dee::factory::{FACTORY, patch};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let phrase = std::fs::read_to_string(&a[1]).expect("phrase");
    let dir = &a[2];
    std::fs::create_dir_all(dir).expect("dir");
    // (a tiny reader for the phrase's flat objects)
    let mut ev: Vec<(f64, bool, i32)> = Vec::new();
    for obj in phrase.split('{').skip(1) {
        let field = |k: &str| {
            let at = obj.find(&format!("\"{k}\"")).expect("field") + k.len() + 3;
            obj[at..].trim_start_matches([':', ' ']).split([',', '}']).next().unwrap().trim().trim_matches('"').to_string()
        };
        ev.push((field("t").parse().unwrap(), field("kind") == "on", field("note").parse().unwrap()));
    }
    let end = ev.iter().map(|e| e.0).fold(0.0, f64::max) + 3.0;
    let rate = 48000.0;
    for (i, (name, _, _)) in FACTORY.iter().enumerate() {
        let mut p = patch(i);
        if std::env::var_os("MD_OSC1_ONLY").is_some() {
            // (oscillators 2 and 3 off: tools/compare.py's check that a difference is the oscillators' beating)
            p.v[model_dee::params::id::O2_VOL] = 0;
            p.v[model_dee::params::id::O3_VOL] = 0;
        }
        if let Some(x) = std::env::var_os("MD_ENTROPY") {
            // (ENTROPY set for every preset, against the CA-72's CA72_SET=entropy=x renders)
            let x: f32 = x.to_str().and_then(|x| x.parse().ok()).unwrap_or(5.0);
            p.v[model_dee::params::id::ENTROPY] = model_dee::params::PARAMS[model_dee::params::id::ENTROPY].step_of(x);
        }
        let mut e = Engine::seeded(rate, 1);
        e.set_patch(&p);
        if p.poly() {
            // (the preset's own VOICES, DOUBLE's twins besides, as the CA-72 plays it)
            e.set_voices(p.voices());
        }
        if let Some(n) = std::env::var_os("MD_VOICES") {
            e.set_voices(n.to_str().and_then(|n| n.parse().ok()).unwrap_or(1));
        }
        if let Some(q) = std::env::var_os("MD_LITE") {
            // (QUALITY LITE, or ECO with MD_LITE=2: tools/lite_check.py sets them against FULL)
            e.set_quality(Quality::from_index(q.to_str().and_then(|q| q.parse().ok()).unwrap_or(1)));
        }
        let n = (end * rate) as usize;
        let mut buf = vec![0f32; 2 * n];
        // (the phrase's events at their samples; the engine renders in its LFO steps between them)
        let mut at = 0;
        let mut k = 0;
        while at < n {
            while k < ev.len() && (ev[k].0 * rate) as usize <= at {
                if ev[k].1 { e.note_on(ev[k].2) } else { e.note_off(ev[k].2) }
                k += 1;
            }
            let next = if k < ev.len() { ((ev[k].0 * rate) as usize).min(n) } else { n };
            let to = next.max(at + 1).min(n);
            e.render_f32(&mut buf[2 * at..2 * to]);
            at = to;
        }
        let out: Vec<u8> = buf.iter().flat_map(|x| x.to_le_bytes()).collect();
        let file: String = name.chars().map(|c| if c == ' ' { '_' } else { c }).collect();
        std::fs::write(format!("{dir}/{file}.f32"), out).expect("write");
    }
}
