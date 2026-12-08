#!/usr/bin/env python3
"""M2: measure examples/rate_check.rs's renders, 44.1 kHz against 48 kHz (the rate the CA-72's light voice was fitted
at). Prints a Markdown table: pitch (cents), loudness contour times (ms), harmonic levels (dB) and self-oscillation.

    python3 tools/rate_check.py build/rate
"""
import sys

import numpy as np

D = sys.argv[1] if len(sys.argv) > 1 else "build/rate"
RATES = (44100, 48000)


def load(name, rate):
    return np.fromfile(f"{D}/{name}_{rate}.f32", dtype="<f4").astype(np.float64)


def f0(x, rate, lo, hi, approx=None):
    """The strongest peak between lo and hi Hz (Hann window, zero-padded, parabolic interpolation)."""
    n = len(x)
    w = np.hanning(n)
    nfft = 1 << (int(np.ceil(np.log2(n))) + 2)
    s = np.abs(np.fft.rfft(x * w, nfft))
    f = np.fft.rfftfreq(nfft, 1 / rate)
    band = (f >= lo) & (f <= hi)
    i = np.flatnonzero(band)[np.argmax(s[band])]
    a, b, c = np.log(s[i - 1 : i + 2] + 1e-30)
    p = 0.5 * (a - c) / (a - 2 * b + c)
    return (i + p) * rate / nfft, s, f


def cents(a, b):
    return 1200 * np.log2(a / b)


def harmonics_db(x, rate, fund, count):
    """Each harmonic's level, dB, from the spectrum's peak near k * fund."""
    n = len(x)
    w = np.hanning(n)
    s = np.abs(np.fft.rfft(x * w)) / w.sum()          # (amplitude, whatever the length)
    f = np.fft.rfftfreq(n, 1 / rate)
    out = []
    for k in range(1, count + 1):
        m = (f > k * fund - fund / 3) & (f < k * fund + fund / 3)
        out.append(20 * np.log10(s[m].max() + 1e-30))
    return np.array(out)


def envelope(x, rate, win_s=0.005):
    h = int(win_s * rate)
    m = len(x) // h
    e = np.sqrt((x[: m * h].reshape(m, h) ** 2).mean(axis=1))
    return e, h / rate


rows = []

# pitch
for name, ref in (("pitch_a2", 110), ("pitch_a4", 440), ("pitch_a6", 1760)):
    fs = {}
    for r in RATES:
        x = load(name, r)
        seg = x[int(0.6 * r) : int(2.0 * r)]
        fs[r], _, _ = f0(seg, r, ref * 0.8, ref * 1.25)
    rows.append((f"Pitch {name[-2:].upper()}", f"{fs[44100]:.3f} Hz", f"{fs[48000]:.3f} Hz",
                 f"{cents(fs[44100], fs[48000]):+.2f} cents"))

# loudness contour
t = {}
for r in RATES:
    e, dt = envelope(load("env_loudness", r), r)
    on, off = int(0.1 / dt), int((0.1 + 2.5) / dt)
    pk = on + int(np.argmax(e[on:off]))
    peak = e[pk]
    sus = np.median(e[off - 30 : off])
    att = (np.flatnonzero(e[on:] >= 0.9 * peak)[0]) * dt
    dec = (np.flatnonzero(e[pk:off] <= sus + 0.1 * (peak - sus))[0]) * dt
    rel = (np.flatnonzero(e[off:] <= 0.1 * sus)[0]) * dt
    t[r] = (att, dec, rel, sus / peak)
for i, label in enumerate(("Attack to 90 %", "Decay to within 10 % of sustain", "Release to 10 % of sustain")):
    a, b = t[44100][i] * 1e3, t[48000][i] * 1e3
    rows.append((label, f"{a:.0f} ms", f"{b:.0f} ms", f"{100 * (a - b) / b:+.1f} %"))
rows.append(("Sustain level / peak", f"{t[44100][3]:.3f}", f"{t[48000][3]:.3f}",
             f"{20 * np.log10(t[44100][3] / t[48000][3]):+.2f} dB"))

# filter: harmonics of A1 (55 Hz) up to 8 kHz, and the spectral centroid
for name in ("filter_c02_e0", "filter_c05_e0", "filter_c08_e0", "filter_c02_e7", "filter_c05_e7", "filter_c08_e7"):
    hs, cen = {}, {}
    for r in RATES:
        x = load(name, r)[int(0.6 * r) : int(2.0 * r)]
        fund, s, f = f0(x, r, 45, 65)
        hs[r] = harmonics_db(x, r, fund, int(8000 // fund))
        band = f < 16000
        cen[r] = (s[band] * f[band]).sum() / s[band].sum()
    loud = hs[48000] > hs[48000].max() - 60          # (harmonics within 60 dB of the strongest)
    d = hs[44100][loud] - hs[48000][loud]
    lab = f"Filter cutoff {name[8]}.{name[9]}, emphasis {'0.7' if name.endswith('e7') else '0'}"
    rows.append((lab, f"centroid {cen[44100]:.0f} Hz", f"centroid {cen[48000]:.0f} Hz",
                 f"harmonics to 8 kHz: mean {np.abs(d).mean():.2f} dB, max {np.abs(d).max():.2f} dB"))

# self-oscillation
for name in ("selfosc_c04", "selfosc_c06", "selfosc_c08"):
    fs, lv = {}, {}
    for r in RATES:
        x = load(name, r)[int(1.5 * r) : int(3.0 * r)]
        fs[r], _, _ = f0(x, r, 20, 15000)
        lv[r] = 20 * np.log10(np.sqrt((x ** 2).mean()) + 1e-30)
    rows.append((f"Self-oscillation, cutoff 0.{name[-1]}", f"{fs[44100]:.1f} Hz, {lv[44100]:.1f} dB",
                 f"{fs[48000]:.1f} Hz, {lv[48000]:.1f} dB",
                 f"{cents(fs[44100], fs[48000]):+.1f} cents, {lv[44100] - lv[48000]:+.2f} dB"))

print("| Measure | 44.1 kHz | 48 kHz | 44.1 against 48 |")
print("| --- | --- | --- | --- |")
for r in rows:
    print("| " + " | ".join(r) + " |")
