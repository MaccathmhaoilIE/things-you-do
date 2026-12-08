# Things you do 0.10.1: quick guide for RemoteFM1

December 2026

## Getting around

Every setting lives on a page of up to four rows on the FM-1 screen; **KN1–KN4** change rows 1–4 (K1–K4 on screen). The buttons jump to pages, and pressing a button again steps through its group.

| RemoteFM1 control | What it does in Things you do |
| --- | --- |
| **OSC** (FX) | OSC 1 → OSC1 SHAPE → OSC 2 → OSC2 SHAPE → OSC 3 → OSC3 SHAPE |
| **MIX** (SEL) | MIXER ↔ MODULATE |
| **ENV** | FILTER ENV ↔ LOUD ENV |
| **MOD** (LFO) | The current LFO's four pages; **ALGORITHM** picks LFO 1–4 |
| **FILT** (EDIT) | FILTER ↔ FILTER 2 |
| **GLO** | GLOBAL → OUTPUT → POLY → CHARACTER → SETUP |
| **ARP** | ARP ↔ ARP 2 |
| **HOME** | PATCHES list (press HOME again there to restore the factory bank) |
| **SAVE** | Opens PATCHES; press again to store in the slot KN1 points at |
| **SELECT** | Scrolls through every page in turn |
| **PRESETS** | Loads the next or previous stored patch |
| **MASTER** | Overall volume |
| **OCT− / OCT+** | Shift the keys an octave |

The page name and number show in the orange header. The footer shows the octave and current slot.

## First-time setup

Set these once on an iPhone 12: **MAX VOICES 10** and **QUALITY ECO** give every POLY preset its full chords. They are the unit's settings, so every patch shares them and they survive firmware updates.

Press **GLO** five times to reach **SETUP**.

| Row | Setting | Choices | Tip |
| --- | --- | --- | --- |
| K1 | MAX VOICES | 1–10 | The most voices running at once; a DOUBLE note uses two |
| K2 | QUALITY | FULL, LITE, ECO | FULL is the CA-72's voice exactly; LITE costs about a quarter of that; ECO about a twelfth |
| K3 | CPU METER | OFF, ON | Shows `C45 P61` (average and peak CPU %) bottom left; red from 90 |

QUALITY applies to POLY and UNISON patches, and to mono patches with DOUBLE. A mono patch without DOUBLE always plays FULL.

If you hear crackles, or RemoteFM1 warns that the firmware is too heavy, lower MAX VOICES or move QUALITY towards ECO.

## Play modes and voices

Each patch chooses how it plays the keys, on the **POLY** page (press **GLO** three times).

| Row | Setting | What it does |
| --- | --- | --- |
| K1 | PLAY | **MONO**: one voice, NOTE PRIORITY picks the note. **POLY**: each key gets its own voice, for chords. **UNISON**: every voice plays every key, stacked for a thick lead or bass |
| K2 | VOICES | 2–10: how many voices POLY or UNISON uses (capped by MAX VOICES) |
| K3 | DOUBLE | OFF, ON (see the next section) |
| K4 | DETUNE | 0–100 cents between DOUBLE's two voices |

PLAY and VOICES are saved with the patch. Older patches load as MONO; set K1 to POLY and save to play chords on them.

## DOUBLE, ENTROPY and stereo

These give the CA-72 its width and shimmer, and are saved with each patch.

**DOUBLE** (POLY page, **GLO** three times): K3 ON plays every note on two voices, one detuned flat and one sharp by half of **K4 DETUNE**. A few cents gives a gentle chorus, and 20 cents or more a wide, beating sound. The output drops by 3 dB so it stays as loud as one voice. A doubled note uses two of MAX VOICES.

**CHARACTER** page (**GLO** four times):

| Row | Setting | What it does |
| --- | --- | --- |
| K1 | ENTROPY | 0–100 %: each voice's own small tuning, cutoff and envelope differences and slow drift. 5 % is the CA-72's default |
| K2 | SPREAD | 0–100 %: spreads the voices (and DOUBLE's pair) across the stereo field |
| K3 | INNER | 0–100 %: pushes voices away from the centre |
| K4 | PLACE | EVEN (edge to edge) or CENTRE (outwards from the middle) |

Use headphones or stereo speakers to hear SPREAD. A mono patch with SPREAD moves to a new place on each note.

## Continuous waveforms and oscillator sync

Each oscillator has a SHAPE page: from an OSC page, press **OSC** once more (OSC 1 → OSC1 SHAPE → OSC 2 → OSC2 SHAPE …).

| Row | Setting | What it does |
| --- | --- | --- |
| K1 | WAVE | **STEP**: the switch's fixed waveforms (the WAVE row on the OSC page). **CONT**: a smooth sweep through every shape |
| K2 | SHAPE | 0–100 %: where CONT sits, from triangle through shark tooth, sawtooth and square to narrower pulses |
| K3 | MOD | OFF, ONWARD, BACK, BOTH: lets the modulation line (MOD MIX, wheel) sweep the shape |
| K4 | SYNC | Oscillators 2 and 3 only: OFF, or a note value (4 bars to 1/32) |

SYNC works only with the oscillator's RANGE at **LO**. The cycle then locks to TEMPO (GLOBAL page, K4), which suits rhythmic filter or pitch wobbles. LFO routes can also sweep each oscillator's SHAPE: choose O1/O2/O3 SHAPE as a destination.

## Arpeggiator

Press **ARP** for its first page and again for ARP 2. Hold a chord and it plays the notes one at a time at TEMPO (GLOBAL page, K4), starting from your first key.

| Page | Row | Setting | Choices |
| --- | --- | --- | --- |
| ARP | K1 | ARP | OFF, ON |
| ARP | K2 | RATE | 1/2 to 1/32, with dotted and triplet values |
| ARP | K3 | ORDER | UP, DOWN, UP/DOWN, RANDOM, ORDER (as played) |
| ARP | K4 | OCTAVES | 1–5 |
| ARP 2 | K1 | GATE | 0–100 %: how long each note is held (100 % ties them) |
| ARP 2 | K2 | SWING | 0–100 %: delays every second step |
| ARP 2 | K3 | HOLD | ON keeps the chord playing after you let go, until you play a new one |

The arpeggiator feeds whatever PLAY mode the patch uses: with POLY, the notes overlap and ring out. Try Bright Xylo (slot 37) or Swing Keys (slot 31).

## LFOs, presets and saving

**New LFO destinations.** Press **MOD** to reach the LFO pages and **ALGORITHM** to pick LFO 1–4. On a DEST page, the destination list now ends with O1 SHAPE, O2 SHAPE, O3 SHAPE and SPREAD.

**Factory presets** (turn **PRESETS**, or press **HOME** and choose with KN1):

| Slots | Presets | Best with |
| --- | --- | --- |
| 1–19 | Mono sounds: Felt Bass to Pressure Solo | FULL (automatic) |
| 20–28 | POLY: Horn Bloom, Brass Choir, Warp Field, Tonewheel, Glass Bell, Zither Timbres, Light Socket, Level Pump, Hold Me Long | ECO, MAX VOICES 10 |
| 29–38 | Cycle of 5ths, Gatekeeper, Swing Keys, Pulse Strings, Morph Bloom, Swarm Riser, Night Surf, Random Glass, Bright Xylo, Octave Runner | ECO, MAX VOICES 10 |

**Saving.** Edits save themselves to the current sound after 1.5 seconds. To store them in a slot, press **SAVE** (the PATCHES list opens), choose a slot with **KN1**, then press **SAVE** again within 5 seconds. To bring back the factory bank, press **HOME** twice on the PATCHES page; this replaces the stored slots.

PLAY, VOICES, DOUBLE, CHARACTER, SHAPE and ARP settings save with each patch. MAX VOICES, QUALITY and the CPU meter belong to the unit.
