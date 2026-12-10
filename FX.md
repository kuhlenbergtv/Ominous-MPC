# Ominous — Phase 1 FX subsystem record

*Built Dec 9, 2026 on branch `phase1/fx` (from integrated main
`370851f`). Module: `engine/src/fx.rs` only — the frozen interface in
`design/INTERFACES.md` is unchanged, the 566-parameter surface is
unchanged (no renumbering, no new parameters; `gen_params.py`
untouched), and no other module was modified.*

## What was built

All **24 FX units** from the frozen FX_TYPES list (DESIGN.md §2: the
93-unit reference library scaled to ~24 authored units in the same
families), each a real stereo processor behind the shared `FxUnit`
shell (wet = dry×(1−mix) + wet×mix, so mix 0 is an exact dry
passthrough for every unit and mix 1 is fully wet):

| # | Unit | Family | Param 1 | Param 2 | Param 3 | Param 4 |
|---|---|---|---|---|---|---|
| 0 | Chorus | modulation | rate | depth | feedback | stereo phase |
| 1 | Flanger | modulation | rate | depth | feedback (signed) | base delay |
| 2 | Phaser | modulation | rate | sweep centre | feedback | sweep width |
| 3 | Delay | delay | time (10 ms–1.8 s) | feedback | damping | R time ratio |
| 4 | Ping Pong | delay | time | feedback (cross) | damping | R time ratio |
| 5 | Reverb Hall | reverb | decay | size | damping | width |
| 6 | Reverb Plate | reverb | decay | size | damping | width |
| 7 | Shimmer | reverb | decay | size | damping | octave lift |
| 8 | Compressor | dynamics | threshold | ratio | attack/release | makeup (≤ +18 dB) |
| 9 | EQ Three | EQ | low gain | mid gain | high gain | mid freq |
| 10 | Distortion | drive | drive | shape morph | tone | output level |
| 11 | Amp Sim | drive | gain | voicing | cabinet | sag |
| 12 | Rotary | modulation | speed | depth | horn/drum | acceleration |
| 13 | Tremolo | modulation | rate | depth | shape | stereo phase |
| 14 | Vibrato | modulation | rate | depth | waveform | stereo phase |
| 15 | Ring Mod | creative | carrier Hz | shape | AM depth | R detune |
| 16 | Freq Shift | creative | shift (±2 kHz) | feedback | 2nd stage | width |
| 17 | Resonator | creative | freq (40 Hz–2 kHz) | decay | damping | R detune |
| 18 | Inner Morph | creative | morph | resonance | morph LFO | formant scale |
| 19 | Backward | creative | segment length | repeats | edge fade | damping |
| 20 | Lo Fi | creative | downsample | bits | tone | noise/crackle |
| 21 | Gate | dynamics | threshold | attack | release | floor |
| 22 | Limiter | dynamics | ceiling | release | soft knee | input gain |
| 23 | Widener | spatial | width | mono-bass cutoff | mid trim | Haas delay |

Reverbs are a 4-line feedback-delay network (Hadamard feedback,
per-line damping); Plate uses shorter, brighter lines than Hall;
Shimmer folds a soft-clipped octave-lift term back into the loop.
Freq Shift is the design's dual-stage mono-on-the-sum shifter: a
Hilbert phase-difference network + quadrature oscillator, with an
optional second shift stage (Param 3). Inner Morph is the design's
spectral-morph class unit: a 4-band formant filterbank whose band
frequencies morph (log domain) between two voicings, with a slow
morph LFO and a formant scale.

## Routing (as designed, DESIGN.md §2/§3 FX page)

Patch sum → **send returns** → **6-slot insert rack** (series, per
slot Type/Mix/Param 1–4 from params 475–510) → **4-slot Master rack**
(series, Type/Mix/Param 1–2 from params 511–526; Param 3/4 are fixed
at the normalised 0.5 neutral point because the frozen surface gives
master slots only two params) → master filter/volume in `lib.rs` → out.

Send buses: two dedicated in-rack processors fed by the combined send
buffer the frozen `lib.rs` wiring passes in (per Layer it accumulates
`max(Send Verb, Send Delay)`, so the buses cannot be fed separately
from outside this module — named here, not hidden): a Hall reverb
scaled by **Send Verb Level** (527) and a feedback delay scaled by
**Send Delay Level** (528), both fully wet, returns added into the sum
before the insert rack so inserts/master process the returns too.
Per-Layer send levels are the strip params owned by `stack`
(65/66, 132/133, 199/200, 266/267), consumed by `lib.rs`.

Type changes reset the unit's state (no tails from a previous type
leak into a new one).

## CPU discipline (PHASE0.md)

Every coefficient — biquads, one-pole alphas, phaser allpass g at both
sweep edges, compressor dB-curve gain target, Lo-Fi quantiser steps,
LFO increments — is computed **once per block** from block-smoothed
parameters (0.35/block one-pole on Param 1–4 + Mix). Per-sample loops
do only multiplies/adds, ring-buffer reads with linear interpolation,
and the bounded rational soft-clip. No per-sample `tanf`/`expf`/
`log`/`powf` anywhere. All feedback gains are clamped (≤ 0.96) and
soft-clipped in the loop, so no unit can run away or emit NaN at any
parameter combination.

## Proof

- `cargo test --release -p ominous-engine`: **68 passed, 0 failed**
  (55 pre-existing + 13 new FX tests):
  - all 24 units at defaults: audible (peak > 0.002), sane (< 5.0),
    finite over 120 blocks;
  - all 24 units at all four parameter-extreme corners with loud
    broadband input: finite and bounded (< 20) over 60 blocks each;
  - mix 0 = exact dry passthrough for every unit;
  - wet ≠ dry for chorus/flanger/phaser/delay/tremolo/ring mod;
  - delay echo lands at its set time; reverb tail rings and decays;
  - limiter holds its ceiling under max insert drive (rack ordering
    test: distortion → master limiter); gate closes on quiet, opens on
    loud; compressor reduces loud-signal RMS;
  - rack: all-mix-0 = exact dry; send-verb return is heard in the sum
    with a silent dry path; switching a slot through all 24 types is
    state-safe.
- `./build.sh universal`: both architectures build (hashes in the
  commit message / branch report); surface A/B via `./build.sh ab`
  re-run — the surface did not move (this subsystem touches no
  surface file).
