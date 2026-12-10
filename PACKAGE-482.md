# Ominous — Omnisphere 3 482 package

*Dec 10, 2026. Wallace approved the Omnisphere 3 UI and ordered the
482 package, then cleared this copy. Engine only: no library
authoring, package or release in this job. Original AC3 DSP/content.*

## Count
467 + Quadzone editor 9 + Drift 4 + Mutation Depth 1 + Mod Smooth
Fall 1 = **482 exactly, zero spare**. First 467 indices preserved;
appended 467–481. Generator asserts 482.

## Landed
- 48 stored mod slots (rise/fall smoothing per slot), 8 LFOs, 47
  sources incl. LFO 7/8 + inverses, Alternating, Three Step, Bias,
  Poly AT. Envelopes were already per-voice; first poly-aftertouch
  detection switches LFOs to true per-voice states.
- Quadzone: 4 stored zones, per-layer fader ranges, source
  Off/Mod Wheel/Aftertouch/Orb X/Orb Y/Breath/Pedal. Defaults unity.
- Drift per layer wired; Mutation Depth (0.5 = original law).
- Filters 18→36 original colour variants on proven non-oversampled
  cores; original 18 golden-fingerprinted unchanged.
- FX 24→36 incl. dual frequency shifter as stereo FX, Shimmer/
  Backward Verb, Pump, Tape Delay, Granular Cloud, Vocoder, Auto Pan,
  Saturator, Comb, Ensemble, Dimension.
- Wavetables 220→638: original bank unchanged; 220–637 deterministic
  original generated tables, lazy 24-entry LRU, prewarmed on load/set.
- Glide: Auto Bend Up/Down added (bend into note). Granular+unison+
  Harmonia blend under the existing grain grant/512 cap.
- State: matrix48/LFO8/quad; 467-era saves still load (fall=rise).

Not in, by name: unison Analog, polyphonic dual shifter, browser
mood/keyword/hide, MPE, content counts, filters 69 (later round).

## Proof
- `cargo test --release -p ominous-engine`: 119 passed, 3 ignored.
  Full generated-wavetable census run separately: 418 distinct.
- Universal build: aarch64 `a22a15f5…`, armv7 `379d99d1…`,
  GLIBC ≤2.39, params.h 482.
- qemu A/B: both archs numParams=482, numPrograms=1200, surfaces
  identical. Host .so was not built in that run.
- CPU loaded shared VM (load 7.2, not device verdict): typical
  0.285 s/s, worst 32×4 dual-24dB+FX 1.174 s/s. Device/Gen 1 CPU
  and first Live III load remain settlers; worst case still wants
  optimisation before hardware trust.

Remaining: categorized authored library (separate jobs), UI
integration/Q-Link ruling, CPU optimisation, hardware load.
