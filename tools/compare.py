#!/usr/bin/env python3
"""The factory bank against the CA-72 plug-in, preset by preset: Things you do's render (examples/compare.rs, stereo f32,
48 kHz) against the CA-72's own (its preset_levels test with CA72_LEVELS_OUT: stereo f32, 48 kHz) of the same phrase.

    python3 tools/compare.py <ca72 dir> <ours dir>

Prints a Markdown table: the level difference (RMS, dB), the tone (third-octave band levels: the mean absolute
difference over the bands that carry the sound, dB) and the shape (the correlation of the two 10 ms loudness
envelopes, aligned).
"""
import sys

import numpy as np

RATE = 48000
NAMES = {
    "FELT BASS": "Felt Bass", "SAW MONOLITH": "Saw Monolith", "FEEDBACK FUNK": "Feedback Funk",
    "TENOR PLUCK": "Tenor Pluck", "SINGING DRIFT": "Singing Drift", "WHITE LOTUS": "White Lotus",
    "ACID SQUELCH": "Acid Squelch", "DRIVEN KICK": "Driven Kick", "TIGHT HAT": "Tight Hat", "LOOSE HAT": "Loose Hat",
    "WIDE CRASH": "Wide Crash", "VELOCIHATOR": "Velocihator", "RAY GUN": "Ray Gun", "PITCH TOM": "Pitch Tom",
    "DEEP BOOM": "Deep Boom", "BUBBLE COMPUTER": "Bubble Computer", "PHASE CHASE": "Phase Chase",
    "TEMPO WOBBLE": "Tempo Wobble", "PRESSURE SOLO": "Pressure Solo",

    "HORN BLOOM": "Horn Bloom", "BRASS CHOIR": "Brass Choir", "WARP FIELD": "Warp Field",
    "TONEWHEEL": "Tonewheel Drift", "GLASS BELL": "Glass Bell", "ZITHER TIMBRES": "Zither Me Timbres",
    "LIGHT SOCKET": "Finger in a Light Socket", "LEVEL PUMP": "Level Pump",
    "HOLD ME LONG": "Hold Me Long Time",
    "WIDE BOW": "Wide Bow", "SPLIT SNARE": "Split Snare", "CYCLE OF 5THS": "Cycle of Fifths",
    "GATEKEEPER": "Gatekeeper", "SWING KEYS": "Swing Keys", "PULSE STRINGS": "Pulse Strings", "MORPH BLOOM": "Morph Bloom",
    "SMOKE FLUTE": "Smoke Flute", "SWARM RISER": "Swarm Riser", "NIGHT SURF": "Night Surf", "DRONING ON": "Droning On",
    "RANDOM GLASS": "Random Glass", "BRIGHT XYLO": "Bright Xylo", "OCTAVE RUNNER": "Octave Runner", "GATEKEEPER": "Gatekeeper", "CYCLE OF FIFTHS": "Cycle of Fifths",
}
ADAPTED = {"Wide Crash": "one voice, not DOUBLE's two", "Velocihator": "played as at velocity 100"}


def db(x):
    return 20 * np.log10(max(x, 1e-12))


def env(x, win=480):
    m = len(x) // win
    return np.sqrt((x[: m * win].reshape(m, win) ** 2).mean(axis=1) + 1e-20)


def bands(x):
    s = np.abs(np.fft.rfft(x * np.hanning(len(x)))) ** 2
    f = np.fft.rfftfreq(len(x), 1 / RATE)
    centres = 1000 * 2 ** (np.arange(-15, 12) / 3)          # 31 Hz .. 16 kHz, third octaves
    out = []
    for c in centres:
        m = (f >= c * 2 ** (-1 / 6)) & (f < c * 2 ** (1 / 6))
        out.append(10 * np.log10(s[m].sum() + 1e-30))
    return np.array(out)


def main():
    theirs_dir, ours_dir = sys.argv[1], sys.argv[2]
    print("| Preset | Level, Things you do against CA-72 | Tone: band difference | Envelope match | Notes |")
    print("| --- | --- | --- | --- | --- |")
    import os
    for up, name in NAMES.items():
        if not os.path.exists(f"{theirs_dir}/{name.replace(' ', '_')}.f32") or not os.path.exists(
                f"{ours_dir}/{up.replace(' ', '_')}.f32"):
            continue
        t = np.fromfile(f"{theirs_dir}/{name.replace(' ', '_')}.f32", "<f4").astype(np.float64)
        st = t.reshape(-1, 2)
        t = st.mean(axis=1)                      # (the mid, for tone and envelope)
        power = np.sqrt((st ** 2).mean(axis=1))  # (each sample's power over both channels, for the level)
        so = np.fromfile(f"{ours_dir}/{up.replace(' ', '_')}.f32", "<f4").astype(np.float64).reshape(-1, 2)
        o = so.mean(axis=1)                      # (ours stereo too, from 0.9.0: its mid and its power)
        opower = np.sqrt((so ** 2).mean(axis=1))
        n = min(len(t), len(o))
        t, o, power, opower = t[:n], o[:n], power[:n], opower[:n]
        # align: the lag (within 50 ms) that best matches the envelopes
        et, eo = env(t, 48), env(o, 48)
        best, lag = -2, 0
        for L in range(-50, 51):
            a, b = (et[L:], eo[: len(eo) - L]) if L >= 0 else (et[: len(et) + L], eo[-L:])
            c = np.corrcoef(a, b)[0, 1]
            if c > best:
                best, lag = c, L
        shift = lag * 48
        if shift > 0:
            t, o = t[shift:], o[: len(o) - shift]
        elif shift < 0:
            t, o = t[: len(t) + shift], o[-shift:]
        lvl = db(np.sqrt((opower ** 2).mean())) - db(np.sqrt((power ** 2).mean()))
        bt, bo = bands(t), bands(o)
        carry = bt > bt.max() - 40
        tone = np.abs((bo - bo[carry].max()) - (bt - bt[carry].max()))[carry].mean()
        shape = np.corrcoef(env(t), env(o))[0, 1]
        print(f"| {name} | {lvl:+.2f} dB | {tone:.2f} dB | {shape:.3f} | {ADAPTED.get(name, '')} |")


if __name__ == "__main__":
    main()
