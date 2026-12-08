# Things you do

An FM-1/RemoteFM1 synth running CA-72, Idle Foundry's open-source circuit model of the Minimoog Model D. Same
oscillators, ladder filter and envelopes as the Model D, but polyphonic (10 voices), with unison, detune, stereo,
4 LFOs and an arpeggiator. Lighter quality modes fit an iPhone. Not affiliated with Moog. GPL-3.0.

## Download

**[Download things-you-do-0.10.1-rfm1.zip](https://github.com/MaccathmhaoilIE/things-you-do/raw/main/firmware/things-you-do-0.10.1-rfm1.zip)**
(the firmware, 111 KB; also in the [firmware folder](firmware/) and on the
[releases page](https://github.com/MaccathmhaoilIE/things-you-do/releases/latest) under **Assets**). The "Source code"
zips GitHub adds to a release are this repository's code, not the firmware.

1. On your iPhone, open the zip in the Files app: it unpacks `things-you-do-<version>.rfm1` beside it.
2. Tap the `.rfm1` to open it in RemoteFM1, or in RemoteFM1 use **Firmware › Add firmware…** and choose it.
3. Select **Things you do** under Imported, then read [the quick guide](docs/GUIDE.md) for the controls.

**Using it:** [the quick guide for RemoteFM1](docs/GUIDE.md) covers every page and control.

An FM-1 firmware for [RemoteFM1](https://github.com/Quixotic7/RemoteFM1IOS) (an `.rfm1` file) that plays the light
voice (QUALITY LO, "Potato") of Idle Foundry's [CA-72](https://github.com/idlefoundry/ca-72), a circuit model of a
1970s monophonic synthesizer. The CA-72's DSP is used **unmodified**: the `ca72` crate at commit `bd7f5ad`, as a git
dependency. Nothing in the CA-72, RemoteFM1 or FM1VST repositories is changed.

## Status: 0.10.0 (0.9.0's, and UNISON, CONTINUOUS waveforms, oscillators 2 and 3 timed, the arpeggiator: 38 factory sounds)

**0.10.0** adds the rest of what the CA-72's presets needed: PLAY UNISON (every voice an instrument on every key, the
output turned down by 1/sqrt of them), each oscillator's WAVE MODE STEP or CONT with its SHAPE and SHAPE MOD (the
CA-72's CONTINUOUS waveform, which `ca72::light` already plays), oscillators 2's and 3's SYNC (at RANGE LO their cycle
a note value at TEMPO, on the arpeggiator's clock as in the CA-72), LFO routes to each oscillator's SHAPE and to SPREAD,
and the arpeggiator (`src/arp.rs`: the CA-72 plug-in's `arp.rs` as it is; its grid at TEMPO from the first key, the
host's transport never playing here). Ten more factory sounds, slots 29-38: Cycle of Fifths, Gatekeeper, Swing Keys,
Pulse Strings, Morph Bloom, Swarm Riser, Night Surf, Random Glass, Bright Xylo, Octave Runner (against the CA-72's
renders: level within 0.7 dB, tone within 2.3 dB; the arpeggiated and RANDOM ones' envelopes follow their own steps).
Left out still: Wide Bow, Split Snare and Smoke Flute (DOUBLE with one or two voices: 4-6 dB in tone, not yet
understood) and Droning On (its LFOs each voice's own in the CA-72). Morph Bloom's LFOs are shared here (each voice's
own in the CA-72).

## Status: 0.9.0 (M1, M2, M4, M6, the factory bank, the LFOs, POLY up to 10 voices, DOUBLE, ENTROPY, stereo SPREAD, QUALITY FULL / LITE / ECO)

**0.9.0** ports the CA-72's voicing: DOUBLE (each note two voices DETUNE apart, the output turned down by 1/sqrt 2),
ENTROPY (each voice its own tolerances and drifts: `src/character.rs`, the CA-72's `character.rs`), SPREAD, INNER and
PLACE (each voice its place in the stereo field: `src/place.rs`, plugin-kit's `place.rs`; the output is stereo now),
and POLY's VOICES up to 10. QUALITY gains ECO (the filter at the voice's own rate, no resamplers: about a twelfth of a
FULL voice's time in wasm3). Every voice of every QUALITY is built at boot (0.8.0 rebuilt them on a QUALITY change and
the bump allocator never had them back: switching MONO and POLY patches ran the heap out). Against the CA-72's renders
with the CA-72's own seed (1), the POLY presets came within 0.05 dB in tone, voice for voice; ENTROPY's draws are made
once a CONTROL_EVERY (16 samples, when the voice reads them) rather than each sample, a sixteenth of the work, so the
renders now match in their statistics (0.2 to 1.7 dB in tone) rather than draw for draw.

**Playing it.** The FM-1's keys play one voice (NOTE PRIORITY: LOW, LAST or HIGH), or with VOICES 2..4 (the
VOICES page) one voice a key, as the CA-72's POLY (each key its own voice, chosen as the CA-72 chooses: the voice that
last played the key if free or letting go, else a silent one (its note longest ago), else the one not held whose note began
longest ago, else the one held longest; the voices summed, the LFOs shared); OCT- / OCT+ shift them, MASTER is the volume. MIDI: note on/off, pitch bend (range on the GLOBAL page), CC1 (modulation wheel), CC120/123.

**The pages.** Buttons pick a page; K1..K4 turn its parameters (a detent moves a 0..10 knob by 0.1, a quick turn by
0.5; values are kept to 0.01, as the CA-72 keeps them); SELECT steps through all 28. A VOLUME, NOISE, EXT IN, GLIDE,
DRIVE or FEEDBACK at 0 is that switch off.

| Button | Page | K1 | K2 | K3 | K4 |
| --- | --- | --- | --- | --- | --- |
| OSC (FX) | OSC 1 | RANGE | WAVE | TUNE | VOLUME |
| OSC again | OSC 2 | RANGE | WAVE | FREQ (semitones) | VOLUME |
| OSC again | OSC 3 | RANGE | WAVE (its own switch: REV SAW) | FREQ | VOLUME |
| MIX (SEL) | MIXER | NOISE | COLOUR | EXT IN | OSC3 KEY |
| MIX again | MODULATE | MOD MIX | OSC MOD | FILT MOD | MOD WHL |
| FILT (EDIT) | FILTER | CUTOFF | EMPHASIS | AMOUNT | KEY TRK |
| FILT again | FILTER 2 | DRIVE (dB) | FEEDBACK | MODE | POLES |
| ENV | FILTER ENV | ATTACK | DECAY | SUSTAIN | DECAY SW |
| ENV again | LOUD ENV | ATTACK | DECAY | SUSTAIN | RETRIG |
| GLO | GLOBAL | GLIDE | PRIORITY | BEND | TEMPO (BPM, for synced LFOs) |
| GLO again | OUTPUT | VOLUME (MAIN OUTPUT) | LEVEL (dB) | | |
| GLO again | POLY | PLAY (MONO, POLY, UNISON) | VOICES (2-10) | DOUBLE (OFF, ON) | DETUNE (cents) |
| GLO again | CHARACTER | ENTROPY (%) | SPREAD (%) | INNER (%) | PLACE (EVEN, CENTRE) |
| GLO again | SETUP (the unit's) | MAX VOICES (1-10, a DOUBLE note two) | QUALITY (FULL, LITE, ECO) | CPU METER | |
| FX (from OSC n) | OSCn SHAPE | WAVE MODE (STEP, CONT) | SHAPE (%) | SHAPE MOD (OFF, ONWARD, BACK, BOTH) | SYNC (2 and 3) |
| ARP | ARP | ARP (OFF, ON) | RATE | ORDER | OCTAVES |
| ARP again | ARP 2 | GATE (%) | SWING (%) | HOLD (OFF, ON) | |
| LFO | LFOn | WAVE (6 shapes, and each reversed) | RATE (0.01-50 Hz) | SYNC (off, or 4 bars .. 1/32) | MODE (FREE, RETRIG, ENV) |
| LFO again | LFOn SHAPE | PHASE | FADE (in or out, up to 10 s) | LEVEL | OUTPUT (BI / UNI, soft or SHARP edges) |
| LFO again | LFOn DEST | DEST 1 | DEPTH 1 (-100..100 %) | DEST 2 | DEPTH 2 |
| LFO again | LFOn DEST2 | DEST 3 | DEPTH 3 | DEST 4 | DEPTH 4 |
| PATCH (HOME) | PATCHES | SLOT (where SAVE stores) | | | |

ALGO picks the LFO (1..4) the LFO button opens, and on an LFO page moves to the same page of the next. A DEST is any of
the panel's continuous knobs (TUNE, GLIDE, MOD MIX, OSC2 / OSC3 FREQ, the volumes, CUTOFF, EMPHASIS, AMOUNT, the
contours, VOLUME, FEEDBACK, DRIVE, LEVEL) or another LFO's RATE, PHASE, FADE or LEVEL.

**VOICES, QUALITY and the CPU meter** are the unit's, not a patch's (kept in the flash's header: patches from 0.5.0
stay). A voice runs from its note until it falls silent (key up, output under 1e-6 for 32 samples: the CA-72's POLY
rule), so only sounding voices cost time. **QUALITY FULL** is the CA-72's LO voice as it is (its filter at 8x the
rate); one FULL voice takes about 80 % of an iPhone 12's audio time, so FULL chords overload it (2 voices: 164 %,
4: 282 %, RemoteFM1's own warning, 2026-12-08). **QUALITY LITE** runs the same voice with its filter at 2x and
23-tap resampler halfbands (`vendor/ca72`, MODIFIED.md): about a quarter of FULL's time in wasm3 (4 LITE voices
held cost about what 1 FULL voice does). Against FULL on the factory bank (`tools/lite_check.py`): level within
0.2 dB, third-octave tone within 0.4 dB on average for most presets (Driven Kick 1.7 dB, its click; worst band
about 4 dB, 30 dB or more under the sound's loudest), loudness envelopes correlated 0.99+; FULL against the CA-72
plug-in's own renders differs about as much. VOICES 1 FULL is 0.6.0's sound sample for sample. The meter, off by default, times
`rfm1_audio` on the host's monotonic clock (the one thing that reads it: the sound never does) and shows, in place of
the octave, the audio's average and peak share of its own time over each quarter second: `C45 P61`, red from 90 %,
`!!` past 100 %. It does not count the screen's drawing (`frame`), which RemoteFM1 times apart.

**The LFOs** are the CA-72 plug-in's (`crates/ca72-plugin/src/lfo.rs`), ported for one voice (`src/lfo.rs`): the
same generators (the WAVEFORM switch's shapes, REVERSE, BI / UNI, PHASE, FADE, FREE / RETRIG / ENV, EDGES' 2 ms slew or
SHARP, LEVEL) and the same modulation (a route moves its knob's travel by depth x value, clamped, through the knob's
law), every 32 samples as the CA-72's engine applies it. Different for one voice and no host: a synced FREE LFO keeps
time from power-on at TEMPO; LFOs moving each other's knobs do so every step (the CA-72: 0.5 ms ticks); up to 4 routes
an LFO (the CA-72's 8).

Each patch converts to the CA-72's panel exactly as the CA-72 plug-in does (`src/params.rs`, `Patch::to_panel`);
VOLUME and LEVEL are the CA-72's MAIN OUTPUT VOLUME and LEVEL, and DRIVE comes with the sound's AUTO GAIN correction.
The screen shows the page, each value with a bar (bipolar ones from the centre) or its choices, the slot (`*` once
edited), the octave and a level meter.

**Patches.** 32 slots in the firmware's 8 KiB flash, which RemoteFM1 saves (with its safety copies and named
states). On the PATCHES page (HOME) the list shows each slot's name; PRESETS loads the next or previous one from any
page. SAVE once asks SAVE TO nn? (K1 picks the slot), SAVE again within 5 s stores it. HOME pressed on the PATCHES page
asks FACTORY BANK?, and again within 5 s puts the factory bank back in every slot. The sound being edited is kept 1.5 s
after its last change, so it comes back after a restart. Layout: `src/store.rs` (format 3; earlier formats are not
read: such a unit starts fresh).

**The factory bank** (slots 1-19; 20-31 empty; 32 INIT) is the CA-72's own factory presets that one voice can play,
converted by `tools/convert_presets.py` from its `crates/ca72-plugin/sounds/presets.toml`, every value the CA-72's
(a macro baked in at its saved value). Each was checked against the CA-72 plug-in itself: the same phrase rendered by
its `preset_levels` test (`CA72_PHRASE`, `CA72_LEVELS_OUT`) and by `examples/compare.rs`, measured by
`tools/compare.py`:

| Slot | Preset | Level against the CA-72 | Tone (third-octave bands) | Envelope match | |
| --- | --- | --- | --- | --- | --- |
| 1 | Felt Bass | -0.09 dB | 1.15 dB | 0.982 | |
| 2 | Saw Monolith | -0.09 dB | 1.89 dB | 0.957 | |
| 3 | Feedback Funk | -0.28 dB | 1.06 dB | 0.959 | |
| 4 | Tenor Pluck | -0.06 dB | 0.85 dB | 0.982 | |
| 5 | Singing Drift | +0.12 dB | 1.16 dB | 0.897 | |
| 6 | White Lotus | -0.00 dB | 0.02 dB | 0.994 | |
| 7 | Acid Squelch | +0.02 dB | 0.32 dB | 0.987 | |
| 8 | Driven Kick | -0.38 dB | 2.34 dB | 0.972 | |
| 9 | Tight Hat | +0.13 dB | 1.70 dB | 0.999 | |
| 10 | Loose Hat | +0.12 dB | 1.36 dB | 0.999 | |
| 11 | Wide Crash | -0.07 dB | 0.47 dB | 0.998 | one voice, not DOUBLE's two |
| 12 | Velocihator | +0.17 dB | 1.39 dB | 0.998 | its velocity routes fixed as at velocity 100 |
| 13 | Ray Gun | -0.05 dB | 1.08 dB | 0.993 | LFO (ENV) on both oscillators' pitch |
| 14 | Pitch Tom | -0.00 dB | 1.05 dB | 0.984 | LFO (ENV) |
| 15 | Deep Boom | -0.01 dB | 0.53 dB | 0.978 | LFO (ENV) |
| 16 | Bubble Computer | -0.03 dB | 0.35 dB | 0.983 | four synced LFOs, one moving another's LEVEL |
| 17 | Phase Chase | -0.04 dB | 0.61 dB | 0.968 | two LFOs moving each other's PHASE |
| 18 | Tempo Wobble | -0.29 dB | 2.89 dB | 0.926 | synced LFOs; MACRO 1 baked at 80 % |
| 19 | Pressure Solo | +0.08 dB | 2.33 dB | 0.922 | LFO vibrato with FADE; MPE (silent at rest) left out |

**The POLY presets** (slots 20-28, PLAY POLY), against the CA-72's own renders of a chord phrase (`chords.json`: a
three-note chord for 2 s, then a four-note one), VOICES 4, FULL; LITE within 0.1 dB of these. DOUBLE (each note two
voices, detuned) is left out: one voice a key. The envelope match is lower than the mono bank's because the chords'
notes beat against each other differently in each render.

| Slot | Preset | Level | Tone | Envelope | Notes |
| --- | --- | --- | --- | --- | --- |
| 20 | Horn Bloom | -0.08 dB | 0.90 dB | 0.866 | 10 voices in the CA-72; DOUBLE left out |
| 21 | Brass Choir | -0.44 dB | 0.54 dB | 0.884 | DOUBLE left out |
| 22 | Warp Field | -0.20 dB | 0.79 dB | 0.857 | DOUBLE left out |
| 23 | Tonewheel (Drift) | -0.73 dB | 1.37 dB | 0.876 | DOUBLE and the LFO on SPREAD left out |
| 24 | Glass Bell | -0.50 dB | 0.50 dB | 0.846 | |
| 25 | Zither Timbres | -0.54 dB | 2.95 dB | 0.944 | DOUBLE left out (8 cents: its chorus); velocity as at 100 |
| 26 | Light Socket | +0.14 dB | 1.66 dB | 0.881 | (Finger in a Light Socket) |
| 27 | Level Pump | +0.05 dB | 1.27 dB | 0.944 | |
| 28 | Hold Me Long (Time) | +0.07 dB | 0.42 dB | 0.902 | |

Left out: Gatekeeper (oscillator 3 timed: 3.1 dB in tone), Cycle of Fifths (UNISON: +5.3 dB), Swing Keys (its
arpeggiator), Pulse Strings and Morph Bloom (CONTINUOUS waveforms).

**PLAY** is the patch's: MONO plays one FULL voice (NOTE PRIORITY), POLY a voice a key up to the unit's VOICES at its
QUALITY. A patch from 0.7.0 or before reads as MONO; on such a unit the POLY presets go into the slots still empty.

The remaining differences are the CA-72's own per-instance tolerances (ENTROPY) and its noise seed, which two
instances of the CA-72 draw differently: they show where several oscillators beat against each other. With oscillators
2 and 3 off in both, Tempo Wobble matches within 0.10 dB in tone (envelope 0.990) and Pressure Solo within 0.01 dB
(0.998), so the LFOs themselves follow the CA-72's. Left out, as one voice does not sound like them: Wide Bow, Split
Snare and Bright Xylo (DOUBLE, a heavy ENTROPY, the arpeggiator), and every preset that needs POLY, UNISON or DOUBLE.

**Checks (2026-12-07, Linux, Intel Xeon @ 2.10 GHz):**

| Check | Result |
| --- | --- |
| `rfm1_check.py` | ok: 25 exports, no imports, 8 MiB fixed memory, 8 KiB flash |
| Factory bank against the CA-72 plug-in | 19 presets within 0.4 dB (table above) |
| Flash round trip (`rfm1_run --flash-out` / `--flash-in`) | a saved slot and an unsaved edit both come back (same patch CRC, same chord RMS); a damaged image starts fresh |
| `rfm1_run` (wasm3 v0.5.0), chords held | FULL: 1 voice 2.9x real time, 2 voices 1.4x; LITE: 3 voices 3.4x, 4 voices 2.6x (this machine about 2.3x an iPhone 12) |
| Native vs .rfm1 audio | bit-identical |
| 44.1 kHz vs 48 kHz (M2, `examples/rate_check.rs`, `tools/rate_check.py`) | pitch within 0.1 cent, harmonics within 0.02 dB, self-oscillation within 0.1 cent, contour times within 3 % (the measurement's window): the voice is faithful at the FM-1's rate, no resampler needed |
| On an iPhone 12 (RemoteFM1) | 1 FULL voice plays clean; 2 FULL 164 %, 4 FULL 282 % of the audio time (0.6.0, 2026-12-08); LITE: to be measured |

## Build

Linux / macOS: `FM1VST=/path/to/FM1VST tools/build.sh`. Windows: `$env:FM1VST="C:\src\FM1VST"; .\tools\build.ps1`.

Needs Rust stable with `rust-src` (`rustup component add rust-src`), Python 3, CMake 3.22+ and a C compiler (Windows:
Visual Studio 2022 Build Tools), and a checkout of [FM1VST](https://github.com/Quixotic7/FM1VST) (its tools only:
`rfm1_pack.py`, `rfm1_check.py`, `rfm1_run`; no submodules). The standard library is rebuilt for WebAssembly 1.0 plus
the features wasm3 0.5.0 runs (`-Zbuild-std` with `RUSTC_BOOTSTRAP=1`: `.cargo/config.toml`), because Rust's prebuilt
`wasm32-unknown-unknown` std uses reference types, which wasm3 does not run.

The script builds the module, packs it (manifest from the module's own descriptor, credits, licence), checks it,
plays it in wasm3 and compares its audio with the native engine's on the same schedule.

## Layout

| File | What |
| --- | --- |
| `src/abi.rs` | fm1core ABI 6's `fm1panel_t` / `fm1core_t` for wasm32, every offset asserted at compile time against RemoteFM1's |
| `src/engine.rs` | the instrument: `ca72::light::Light` at 44.1 kHz, keys, MIDI, output stage |
| `src/exports.rs` | the `rfm1_*` exports (wasm32 only) |
| `src/alloc.rs` | the fixed-arena allocator (no `memory.grow`) |
| `src/params.rs` | the 106 parameters, the pages, `Patch` (values, name, AUTO GAIN curve) and `Patch::to_panel` |
| `src/lfo.rs` | the four LFOs and their routes (ported from the CA-72's lfo.rs) |
| `src/ui.rs` | buttons, knobs, pages, PRESETS and SAVE, live labels |
| `src/store.rs` | the flash image: 16 slots and the edit |
| `src/factory.rs` | the factory bank (generated by `tools/convert_presets.py`) |
| `examples/compare.rs`, `tools/compare.py` | the factory bank against the CA-72 plug-in's renders |
| `src/screen.rs`, `src/font.rs` | the 240 x 240 RGB565 screen and its 5 x 7 font |
| `examples/native_run.rs` | the native engine on rfm1_run's schedule (reference render, hash, speed) |
| `examples/rate_check.rs`, `tools/rate_check.py` | M2: the voice at 44.1 against 48 kHz |
| `tools/` | build scripts; CMake for FM1VST's `rfm1_run` |

## Licence and credits

GPL-3.0-only (the CA-72 is GPL-3.0-or-later; the ABI layout follows FM1VST, GPL-3.0-only). The `.rfm1`'s credits
section names Idle Foundry's CA-72. Moog, Minimoog and Model D are trademarks of Moog Music Inc.; neither this
firmware nor the CA-72 is affiliated with Moog Music. Before publishing a file, set its `source_url` to the exact public
commit it was built from (`RFM1_SOURCE_URL`).
