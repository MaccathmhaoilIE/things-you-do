#!/usr/bin/env python3
"""QUALITY LITE against FULL, preset by preset: two renders of examples/compare.rs (stereo f32, 48 kHz: their mid), FULL's dir and
LITE's (MD_LITE=1). Prints a Markdown table: level (RMS, dB), tone (third-octave bands over 40 Hz..16 kHz: mean and
worst absolute difference over the bands that carry the sound, dB), the top (8..20 kHz) level, and the loudness
envelopes' correlation.

    python3 tools/lite_check.py <full dir> <lite dir>
"""
import os
import sys

import numpy as np

RATE = 48000


def db(x):
    return 20 * np.log10(max(x, 1e-12))


def bands(x):
    n = 1 << int(np.ceil(np.log2(len(x))))
    w = np.hanning(len(x))
    s = np.abs(np.fft.rfft(x * w, n)) ** 2
    f = np.fft.rfftfreq(n, 1 / RATE)
    out = []
    c = 40.0
    while c < 16000:
        lo, hi = c / 2 ** (1 / 6), c * 2 ** (1 / 6)
        out.append(s[(f >= lo) & (f < hi)].sum())
        c *= 2 ** (1 / 3)
    top = s[(f >= 8000) & (f < 20000)].sum()
    return np.array(out), top


def env(x):
    k = RATE // 100
    m = len(x) // k
    return np.sqrt((x[: m * k].reshape(m, k) ** 2).mean(1))


def main():
    a, b = sys.argv[1], sys.argv[2]
    print("| Preset | Level dB | Tone mean dB | Tone worst dB | Top 8-20k dB | Envelope r |")
    print("| --- | --- | --- | --- | --- | --- |")
    for f in sorted(os.listdir(a)):
        x = np.fromfile(os.path.join(a, f), np.float32).astype(np.float64).reshape(-1, 2).mean(axis=1)
        y = np.fromfile(os.path.join(b, f), np.float32).astype(np.float64).reshape(-1, 2).mean(axis=1)
        lv = db(np.sqrt((y ** 2).mean())) - db(np.sqrt((x ** 2).mean()))
        bx, tx = bands(x)
        by, ty = bands(y)
        live = bx > bx.max() * 1e-4
        d = np.abs(10 * np.log10((by[live] + 1e-30) / (bx[live] + 1e-30)))
        top = 10 * np.log10((ty + 1e-30) / (tx + 1e-30))
        ex, ey = env(x), env(y)
        r = np.corrcoef(ex, ey)[0, 1]
        print(f"| {f[:-4]} | {lv:+.2f} | {d.mean():.2f} | {d.max():.2f} | {top:+.1f} | {r:.4f} |")


main()
