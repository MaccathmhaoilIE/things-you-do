#!/usr/bin/env python3
"""Convert the CA-72's factory presets (crates/ca72-plugin/sounds/presets.toml, Idle Foundry, GPL-3.0-or-later)
into Things you do's factory bank, src/factory.rs.

    python3 tools/convert_presets.py /path/to/ca-72/crates/ca72-plugin/sounds/presets.toml > src/factory.rs

Each value keeps the CA-72's own number (its dial units); a control a preset doesn't name takes the CA-72 plug-in's
default, as the plug-in does. What a single mono voice cannot play (POLY, UNISON, DOUBLE, the LFOs, macros, the
arpeggiator, velocity, MPE, CONTINUOUS waveforms) is left out, and the bank's comment says what each preset lost.
"""
import math
import os
import sys
import tomllib

# The plug-in's defaults (ca72-plugin/src/params.rs) for every key Things you do reads.
DEFAULTS = {
    "osc1_range": 3, "osc1_waveform": 2, "osc1_on": 1, "osc1_volume": 8.0,
    "osc2_range": 3, "osc2_waveform": 2, "osc2_on": 0, "osc2_volume": 8.0, "osc2_frequency": 0.0,
    "osc3_range": 3, "osc3_waveform": 2, "osc3_on": 0, "osc3_volume": 8.0, "osc3_frequency": 0.0,
    "tune": 0.0, "noise_on": 0, "noise_volume": 8.0, "noise_type": 0, "ext_on": 0, "ext_volume": 5.0,
    "osc3_control": 1, "mod_mix": 0.0, "osc_mod": 0, "filter_mod": 0, "mod_wheel": 0.0,
    "cutoff": 0.0, "emphasis": 0.0, "contour_amount": 5.0, "keyboard_control_1": 1, "keyboard_control_2": 0,
    "drive": 0.0, "feedback": 0.0, "filter_mode": 0, "filter_poles": 4,
    "filter_attack": 0.0, "filter_decay": 4.0, "filter_sustain": 5.0, "decay_on": 1,
    "loudness_attack": 0.0, "loudness_decay": 4.0, "loudness_sustain": 8.0, "retrigger": 0,
    "glide_on": 0, "glide": 0.0, "note_priority": 0, "volume": 10.0, "main_output": 1, "level": 0.0,
}
AVERAGE = [-4.74, -8.43, -10.95, -12.42]  # ca72-plugin drive.rs AVERAGE
# A preset that routes velocity is played as at velocity 100 (the CA-72's preset_levels plays 100): the source's value
# FLOOR + (1 - FLOOR) * v ^ (3 ^ CURVE) (ca72-plugin lfo.rs Response::at), added to the knob's travel (0..1) times the
# depth (lfo.rs Lfos::modulated: travel = base + depth x value).
VELOCITY = 100 / 127
# The knobs velocity reaches in the bank, as (dial low, dial high).
VEL_KNOBS = {"cutoff": (-5.0, 5.0), "volume": (0.0, 10.0), "filter_decay": (0.0, 10.0), "loudness_decay": (0.0, 10.0),
             "contour_amount": (0.0, 10.0), "emphasis": (0.0, 10.0)}

# The bank, in slot order: the presets a single voice plays as the CA-72 does, measured against the CA-72's own
# render of the same phrase (tools/compare.py). Left out, as one voice does not sound like them: Wide Bow (DOUBLE and
# ENTROPY 53 %: +3 dB, 6.6 dB in tone), Split Snare (DOUBLE: 4.4 dB in tone), Bright Xylo (its arpeggiator: -5.8 dB,
# another rhythm), and every preset that needs POLY, UNISON or DOUBLE.
BANK = [
    "Felt Bass", "Saw Monolith", "Feedback Funk", "Tenor Pluck", "Singing Drift", "White Lotus", "Acid Squelch",
    "Driven Kick", "Tight Hat", "Loose Hat", "Wide Crash", "Velocihator",
] + [n for n in sys.argv[2].split(",") if n] if len(sys.argv) > 2 else [
    "Felt Bass", "Saw Monolith", "Feedback Funk", "Tenor Pluck", "Singing Drift", "White Lotus", "Acid Squelch",
    "Driven Kick", "Tight Hat", "Loose Hat", "Wide Crash", "Velocihator",
]

# The CA-72's POLY presets Things you do plays (PLAY POLY), after the mono bank: measured against the CA-72's own renders
# of a chord phrase (tools/compare.py; DOUBLE left out, one voice a key). Left out: Gatekeeper (oscillator 3 timed),
# Cycle of Fifths (UNISON), Swing Keys (its arpeggiator), Pulse Strings and Morph Bloom (CONTINUOUS waveforms).
POLY_BANK = [
    "Horn Bloom", "Brass Choir", "Warp Field", "Tonewheel Drift", "Glass Bell", "Zither Me Timbres",
    "Finger in a Light Socket", "Level Pump", "Hold Me Long Time",
]
# Names past the 14 letters a patch keeps.
SHORT = {"Tonewheel Drift": "Tonewheel", "Zither Me Timbres": "Zither Timbres",
         "Finger in a Light Socket": "Light Socket", "Hold Me Long Time": "Hold Me Long", "Cycle of Fifths": "Cycle of 5ths"}
# 0.10.0's: the CA-72's presets that needed UNISON, CONTINUOUS waveforms, an oscillator timed or the arpeggiator,
# measured against the CA-72's renders of the phrase and the chords (README). Left out, as they do not match yet:
# Wide Bow and Split Snare (DOUBLE alone: 5-6 dB in tone), Smoke Flute (-1.9 dB, 3.8 dB in tone) and Droning On
# (-1.7 dB on the chords; its LFOs each voice's own in the CA-72).
MORE_BANK = [n for n in os.environ.get("MD_MORE", "").split(",") if n] or [
    "Cycle of Fifths", "Gatekeeper", "Swing Keys", "Pulse Strings", "Morph Bloom", "Swarm Riser", "Night Surf",
    "Random Glass", "Bright Xylo", "Octave Runner",
]
BANK = BANK + POLY_BANK + MORE_BANK

# CONTINUOUS's travel in the switch's places (ca72 voice.rs SHAPE_PLACES: 3 + RECT_STEPS, RECT_STEPS = 2 + (3.45 - 2.5)).
SHAPE_PLACES = 3.0 + 2.0 + (3.45 - 2.5)

# An LFO's route targets Things you do has (params.rs DESTS), by the CA-72's target id.
DESTS = {
    "tune": 1, "glide": 2, "mod_mix": 3, "osc2_frequency": 4, "osc3_frequency": 5, "osc1_volume": 6, "ext_volume": 7,
    "osc2_volume": 8, "noise_volume": 9, "osc3_volume": 10, "cutoff": 11, "emphasis": 12, "contour_amount": 13,
    "filter_attack": 14, "filter_decay": 15, "filter_sustain": 16, "loudness_attack": 17, "loudness_decay": 18,
    "loudness_sustain": 19, "volume": 20, "feedback": 21, "drive": 22, "level": 23,
}
for _n in range(4):
    for _k, _w in enumerate(("rate", "phase", "fade", "level")):
        DESTS[f"lfo{_n + 1}_{_w}"] = 24 + 4 * _n + _k
DESTS.update({"osc1_shape": 40, "osc2_shape": 41, "osc3_shape": 42, "spread": 43})
LFO_DEFAULTS = {"waveform": 0, "reverse": 0, "rate": 2.0, "timed": 0, "division": 8, "mode": 0, "phase": 0.0,
                "fade": 0.0, "level": 100.0, "polarity": 0, "edges": 0, "on": 1}
ROUTES = 4


def audio_taper(p):
    return (81.0 ** min(max(p, 0.0), 1.0) - 1.0) / 80.0


def output_gain(volume, on):
    """MAIN OUTPUT VOLUME (ca72-plugin engine.rs output_gain): R20, 5K audio, into the jack's 10K."""
    if not on:
        return 0.0
    t = audio_taper(volume)
    top, bottom = 5e3 * (1 - t), 5e3 * t
    load = bottom * 10e3 / (bottom + 10e3)
    return 0.0 if load <= 0 else load / (top + load)


def rate_travel(hz):
    return min(max((hz - 0.01) / 49.99, 0.0), 1.0) ** 0.2


def fade_travel(sec):
    t = min(abs(sec) / 10.0, 1.0) ** (1.0 / 3.0)
    return -t if sec < 0 else t


# A knob's (to travel, from travel) by the CA-72's id, for the macros' baking (lfo.rs Target::travel / write).
def _lin(lo, hi):
    return (lambda x: (x - lo) / (hi - lo), lambda t: lo + (hi - lo) * t)


TRAVEL = {k: _lin(0.0, 10.0) for k in (
    "glide", "mod_mix", "osc1_volume", "ext_volume", "osc2_volume", "noise_volume", "osc3_volume", "emphasis",
    "contour_amount", "filter_attack", "filter_decay", "filter_sustain", "loudness_attack", "loudness_decay",
    "loudness_sustain", "volume", "feedback")}
TRAVEL.update({"cutoff": _lin(-5.0, 5.0), "tune": _lin(-2.5, 2.5), "drive": _lin(0.0, 24.0), "level": _lin(-30.0, 12.0)})
for _n in range(1, 5):
    TRAVEL[f"lfo{_n}_level"] = _lin(0.0, 100.0)
    TRAVEL[f"lfo{_n}_phase"] = _lin(0.0, 360.0)
    TRAVEL[f"lfo{_n}_rate"] = (rate_travel, lambda t: 0.01 + 49.99 * t ** 5)
    TRAVEL[f"lfo{_n}_fade"] = (lambda x: 0.5 + 0.5 * fade_travel(x), lambda t: 10.0 * (2 * t - 1) ** 3)


def with_macros(v):
    """The preset's values with each macro's routes applied at the macro's saved value (lfo.rs: travel + depth x
    value, clamped), the routes dropped; what cannot be baked is left and reported by lost()."""
    v = dict(v)
    for n in range(1, 7):
        m = v.get(f"macro{n}", 0) / 100
        for k in [k for k in v if k.startswith(f"macro{n}_to_")]:
            t, depth = k[len(f"macro{n}_to_"):], v[k] / 100
            if m and depth and t in TRAVEL:
                to, back = TRAVEL[t]
                base = v.get(t, DEFAULTS.get(t, LFO_DEFAULTS.get(t.split("_", 1)[-1]) if t.startswith("lfo") else None))
                v[t] = back(min(max(to(base) + depth * m, 0.0), 1.0))
                v[k] = 0
    return v


def lost(v):
    """What of the preset Things you do leaves out (POLY it plays, with up to the unit's VOICES)."""
    out = []
    for n in (1, 2, 3, 4):
        routes = [k for k in v if k.startswith(f"lfo{n}_to_") and v[k]]
        gone = [k[len(f"lfo{n}_to_"):] for k in routes if k[len(f"lfo{n}_to_"):] not in DESTS]
        if gone:
            out.append(f"LFO {n} to {', '.join(gone)}")
        if len(routes) - len(gone) > ROUTES:
            out.append(f"LFO {n}'s routes past {ROUTES}")
    for n in range(1, 7):
        if v.get(f"macro{n}") and any(k.startswith(f"macro{n}_to_") and v[k] for k in v):
            out.append(f"MACRO {n} (not baked)")
    if any(k.startswith("velocity_to_") and v[k] for k in v):
        out.append("velocity (played as at velocity 100)")
    if v.get("pressure_filter") or v.get("pressure_mod") or v.get("timbre_mod") or v.get("timbre_filter"):
        out.append("MPE")
    if v.get("glide_range"):
        out.append("GLIDE LONG")
    return out


def at_velocity(v):
    """The preset's values with its velocity routes applied as at VELOCITY (the routes themselves dropped)."""
    v = dict(v)
    curve = v.get("velocity_curve", 0) / 100
    floor = v.get("velocity_floor", 0) / 100
    value = floor + (1 - floor) * VELOCITY ** (3 ** curve)
    for knob, (lo, hi) in VEL_KNOBS.items():
        depth = v.get(f"velocity_to_{knob}", 0) / 100
        if depth:
            travel = (v.get(knob, DEFAULTS[knob]) - lo) / (hi - lo) + depth * value
            v[knob] = lo + (hi - lo) * min(max(travel, 0.0), 1.0)
    for k in [k for k in v if k.startswith("velocity_to_")]:
        if k[len("velocity_to_"):] not in VEL_KNOBS and v[k]:
            raise SystemExit(f"velocity to {k}: not handled")
    return v


def dials(v):
    g = lambda k: v.get(k, DEFAULTS[k])
    on = lambda sw, vol: g(vol) if g(sw) else 0.0
    level = g("level")
    if not g("main_output") or g("volume") <= 0:
        level = -40.0
    else:
        level += 20 * math.log10(output_gain(g("volume") / 10, True))
    k = int(bool(g("keyboard_control_1"))) + 2 * int(bool(g("keyboard_control_2")))
    return [
        g("osc1_range"), g("osc1_waveform"), g("tune"), on("osc1_on", "osc1_volume"),
        g("osc2_range"), g("osc2_waveform"), g("osc2_frequency"), on("osc2_on", "osc2_volume"),
        g("osc3_range"), g("osc3_waveform"), g("osc3_frequency"), on("osc3_on", "osc3_volume"),
        on("noise_on", "noise_volume"), g("noise_type"), on("ext_on", "ext_volume"), g("osc3_control"),
        g("mod_mix"), g("osc_mod"), g("filter_mod"), g("mod_wheel"),
        g("cutoff"), g("emphasis"), g("contour_amount"), k,
        g("drive"), g("feedback"), g("filter_mode"), g("filter_poles") - 1,
        g("filter_attack"), g("filter_decay"), g("filter_sustain"), g("decay_on"),
        g("loudness_attack"), g("loudness_decay"), g("loudness_sustain"), g("retrigger"),
        on("glide_on", "glide"), g("note_priority"), 1, 120.0,
        g("volume") if g("main_output") else 0.0, g("level"),
    ] + lfos(v) + voicing(v)


def voicing(v):
    """PLAY, VOICES (its list's index: 2..10), DOUBLE, DETUNE (cents: the CA-72's % of its 100 cents), ENTROPY,
    SPREAD, INNER (%), PLACE (the CA-72's defaults: 4 voices, ENTROPY 5 %, the rest off)."""
    play = 2 if v.get("unison") else int(bool(v.get("poly", 0)))
    out = [play, min(max(int(v.get("voices", 4)), 2), 10) - 2,
            int(bool(v.get("doubled", 0))), float(v.get("double", 0.0)), float(v.get("entropy", 5.0)),
            float(v.get("spread", 0.0)), float(v.get("inner", 0.0)), int(v.get("placement", 0))]
    # each oscillator's WAVE MODE, SHAPE (% of the travel), SHAPE MOD (OFF, or 1 + its direction); 2's and 3's SYNC
    # (OFF, or 1 + DIVISION, with TIMED on)
    for o in (1, 2, 3):
        mod = 1 + int(v.get(f"osc{o}_shape_mod_dir", 0)) if v.get(f"osc{o}_shape_mod") else 0
        out += [int(bool(v.get(f"osc{o}_shape_mode", 0))), 100.0 * float(v.get(f"osc{o}_shape", 2 / SHAPE_PLACES)),
                mod]
        if o > 1:
            out.append(1 + int(v.get(f"osc{o}_division", 8)) if v.get(f"osc{o}_timed") else 0)
    # the arpeggiator: ON, RATE, ORDER, OCTAVES (its list's index), GATE, SWING, HOLD
    out += [int(bool(v.get("arp_on", 0))), int(v.get("arp_rate", 9)), int(v.get("arp_direction", 0)),
            min(max(int(v.get("arp_octaves", 1)), 1), 5) - 1, float(v.get("arp_gate", 50.0)),
            float(v.get("arp_swing", 0.0)), int(bool(v.get("arp_latch", 0)))]
    return out


def lfos(v):
    """The four LFOs' sixteen dials each: WAVE (REVERSE as the second six), RATE's travel, SYNC (0 off, else the
    division + 1), MODE, PHASE, FADE's travel, LEVEL, OUTPUT (UNI + 2 SHARP), then four routes (dest, depth %)."""
    out = []
    for n in range(1, 5):
        g = lambda k: v.get(f"lfo{n}_{k}", LFO_DEFAULTS[k])
        routes = [(DESTS[k[len(f"lfo{n}_to_"):]], v[k]) for k in sorted(v)
                  if k.startswith(f"lfo{n}_to_") and v[k] and k[len(f"lfo{n}_to_"):] in DESTS][:ROUTES]
        if not g("on"):
            routes = []
        routes += [(0, 0.0)] * (ROUTES - len(routes))
        out += [g("waveform") + 6 * int(bool(g("reverse"))), rate_travel(g("rate")),
                (g("division") + 1) if g("timed") else 0, g("mode"), g("phase"), fade_travel(g("fade")), g("level"),
                int(bool(g("polarity"))) + 2 * int(bool(g("edges")))]
        for d, depth in routes:
            out += [d, depth]
    return out


def main():
    data = tomllib.load(open(sys.argv[1], "rb"))
    assert len(dials({})) == 132
    by = {p["name"]: p for p in data["preset"]}
    print("// Generated by tools/convert_presets.py from the CA-72's crates/ca72-plugin/sounds/presets.toml")
    print(f"// (version {data.get('version')}; Idle Foundry Ltd, GPL-3.0-or-later). Do not edit: run the script.")
    print("//")
    print("// Each preset's values are the CA-72's own (dial units); what a single voice leaves out:")
    for name in BANK:
        lo = lost(with_macros(at_velocity(by[name]["values"])))
        print(f"//   {name}: {'nothing' if not lo else ', '.join(lo)}")
    print()
    print("use crate::params::{N, Patch};")
    print()
    print("/// (name, dial values in `params::PARAMS` order, AUTO GAIN's curve at QUALITY LO).")
    print(f"pub static FACTORY: [(&str, [f32; N], [f32; 4]); {len(BANK)}] = [")
    for name in BANK:
        p = by[name]
        d = dials(with_macros(at_velocity(p["values"])))
        # AUTO GAIN off: no correction (a zero curve); on: the sound's own curve at QUALITY LO
        curve = p.get("drive_curve_lo", AVERAGE) if p["values"].get("auto_gain", 1) else [0.0, 0.0, 0.0, 0.0]
        vals = ", ".join(repr(float(x)) for x in d)
        cv = ", ".join(repr(float(x)) for x in curve)
        print(f"    ({SHORT.get(name, name).upper()!r}, [{vals}], [{cv}]),".replace("'", '"'))
    print("];")
    print()
    print("pub fn patch(i: usize) -> Patch {")
    print("    let (name, d, curve) = &FACTORY[i];")
    print("    Patch::from_dials(d, *curve, name)")
    print("}")


if __name__ == "__main__":
    main()
