//! The engine natively, on rfm1_run's schedule (FM1VST tools/rfm1_run): the device clock from power-on, 4 s settle,
//! then keys 9, 13, 16 (D4 F#4 A4) held 5 s, released, 200 ms more; audio in 128-frame blocks as they fall due at
//! 44.1 kHz. Prints the chord's RMS and peak, x real time, and an FNV-1a hash of every sample (to compare with the
//! .rfm1's render: `rfm1_run --wav`). `--wav out.wav` writes the whole run.

use model_dee::abi::{BLOCK, FS};
use model_dee::engine::Engine;
use model_dee::store::Store;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let wav = args.iter().position(|a| a == "--wav").map(|i| args[i + 1].clone());
    let (settle, chord_ms) = (4000u64, 5000u64);
    let chord: u32 = 1 << 9 | 1 << 13 | 1 << 16;
    let t0 = Instant::now();
    let mut e = Engine::new();
    e.set_patch(&Store::default().edit); // (as rfm1_init: a fresh unit's slot 1)
    let boot = t0.elapsed();
    let mut all: Vec<i16> = Vec::new();
    let (mut done, mut sumsq, mut peak, mut n_chord) = (0u64, 0f64, 0f64, 0u64);
    let mut hash: u64 = 0xcbf29ce484222325;
    let mut block = vec![0i16; 2 * BLOCK];
    let end = settle + chord_ms + 200;
    let t_run = Instant::now();
    for ms in 0..end {
        if ms == settle {
            e.keys(chord);
        }
        if ms == settle + chord_ms {
            e.keys(0);
        }
        let due = ms * FS as u64 / 1000; // (rfm1_run: blocks due at ms * 44100 / 1000, after that ms's tick)
        while done + BLOCK as u64 <= due {
            e.render(&mut block);
            let in_chord = ms >= settle && ms < settle + chord_ms;
            for s in &block {
                for b in s.to_le_bytes() {
                    hash = (hash ^ u64::from(b)).wrapping_mul(0x100000001b3);
                }
                if in_chord {
                    let v = f64::from(*s) / 32768.0;
                    sumsq += v * v;
                    peak = peak.max(v.abs());
                    n_chord += 1;
                }
            }
            if wav.is_some() {
                all.extend_from_slice(&block);
            }
            done += BLOCK as u64;
        }
    }
    let wall = t_run.elapsed().as_secs_f64();
    let rms = (sumsq / n_chord.max(1) as f64).sqrt();
    println!(
        "native: chord rms {rms:.4} (peak {peak:.3}), {:.1}x real time, boot {:.1} ms, {} frames, fnv {hash:016x}",
        done as f64 / FS / wall,
        boot.as_secs_f64() * 1e3,
        done
    );
    if let Some(path) = wav {
        write_wav(&path, &all);
    }
}

fn write_wav(path: &str, s: &[i16]) {
    let data = (s.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + data as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&44100u32.to_le_bytes());
    b.extend_from_slice(&(44100u32 * 4).to_le_bytes());
    b.extend_from_slice(&4u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    for v in s {
        b.extend_from_slice(&v.to_le_bytes());
    }
    std::fs::write(path, b).expect("write wav");
}
