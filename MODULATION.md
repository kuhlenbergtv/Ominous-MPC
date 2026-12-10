# Ominous — Phase 1 MODULATION record

*Dec 9, 2026. Parallel line on `phase1/modulation`, brought up to date
with main 370851f first (fast-forward, no conflicts — integration had
not touched modulation.rs). The frozen 566-parameter surface is
unchanged: no renumbering, no new parameters (`gen_params.py`
untouched).*

## What was built (`engine/src/modulation.rs`)

- **Envelopes** — real ADSR in `Envelope::process` (real-unit
  seconds/level per the frozen signature): linear Attack (current
  value → 1), Decay → Sustain, Release from `level_at_release` to 0
  in `r` seconds, then Idle. Mod Envelopes add **Loop** (restart
  Attack at Sustain) and **Ping Pong** (fall to 0, restart) from the
  Loop param, and **Chaos**: a deterministic per-envelope hash jitters
  segment rates ±45 % × chaos (chaos 0 = the exact ADSR; same strike
  reproduces the same walk on every architecture). Time params map
  log-wise: 1 ms at 0, 100 ms at 0.5, 10 s at 1.
- **LFOs ×6** — all 8 frozen shapes (Sine, Triangle, Square, Saw Up,
  Saw Down, Ramp, S and H, Noise; S&H re-rolls on cycle wrap, Noise
  is a smoothed deterministic walk). Free rate log 0.05..40 Hz; Rate
  Sync selects beat divisions of the host bpm (free-rate fallback at
  bpm 0). Delay (param² × 2000 ms) silences, then Fade ramps the gain
  in; Amount is a 0..1 gain on the source.
- **40 sources** — evaluated per block into `ModEngine::sources`:
  LFOs (+ inverted LFO 1/2), Orb X/Y (bipolar from the Orb params),
  the six **Adaptive Global macros as sources 19..24** (the authored
  macro *routes* in macros.rs are unchanged and still fold after the
  matrix, per the frozen call order), Constant 1.0, Arp Step, Quad
  Fader, Env Follower (one-pole on the fed input level), Clock 16
  (16th-note square at host bpm), Manual, plus the performance inputs
  fed by lib.rs: **Pitch Bend (source 28)**, Mod Wheel, Aftertouch,
  Breath, Pedal. Per-voice sources are overlaid in `apply_matrix`:
  Mod Env 1–4 (× their Amount params, envelopes advanced per sample
  inside the block), Amp/Filt Env, Velocity, Key Track (0 at note
  60), Poly AT, Note Gate, Alt Gate, Voice Num, and Random — fixed
  per strike from a deterministic hash of (note, velocity, strike
  count), so a patch plays identically every time.
- **24-slot matrix** — per slot `raw = source × Amount × (−1 if
  Invert)`, through a per-slot one-pole smoother (Smooth 0 = instant,
  else τ = Smooth² × 250 ms per block), summed per target into
  `VoiceMod::offsets[150]`. `target_param()` maps all 150 targets
  onto frozen params (per-Layer ×20, FX mixes, Orb Depth, Arp Swing,
  Master Cut/Res; targets 90..149 carry the spike's "Macro N Amt"
  placeholder names and map cyclically onto the six Macro params so
  no target is dead). `apply_to_params()` folds offsets into a
  modulated param array clamped to the frozen `RANGES`.

## Engine wiring (`engine/src/lib.rs`, minimal)

- MIDI: pitch bend already parsed → now also fed to
  `ModEngine.bend` each block, so the matrix Pitch Bend source tracks
  exactly the value `VoiceCtx.bend` renders with. CC1/CC2/CC64 and
  channel/poly pressure feed the Mod Wheel / Breath / Pedal /
  Aftertouch / Poly AT sources.
- Voice note-on now carries (note, velocity, pool index) into
  `VoiceMod::note_on_ctx`, fixing the per-voice sources per strike.
- Render: each voice renders from its own modulated param copy
  (`mp` + its matrix offsets); a global matrix pass folds shared
  sources onto targets 80..149 (FX/Master/Macro) into the shared
  `mp` before macros/orb, in the frozen call order.
- Not changed, stated plainly: released-voice retirement still uses
  the foundation's one-tail-block rule in lib.rs (switching it to
  amp-envelope-idle retirement changes the merged suite's voice-cap
  expectations and belongs to the integration step, not this line).

## Proof

- `cargo test --release -p ominous-engine`: **73 passed, 0 failed**
  (55 merged baseline + 16 new modulation tests + 2 new engine tests:
  bend source tracks MIDI bend through a real render into the Pitch
  target offset; CC1 feeds the Mod Wheel source).
- Modulation tests cover: ADSR stage timings/levels, Loop and
  Ping Pong cycling with release-wins, chaos bounded + deterministic,
  LFO shapes at known phases, 1 Hz free-rate cycle, bpm-synced rate,
  delay→fade, S&H/Noise bounded and moving, matrix scaling/polarity
  (Constant × amount, Invert), slot summing and target independence,
  `target_param` spot checks + all 150 targets live, smoothing lag
  then settle, Pitch Bend source tracking (±, inverted), per-voice
  Velocity/Key Track/Gate/Random, Mod Env and LFO sources reaching
  the matrix, Orb/Macro/global sources, Amp Env source lifecycle.
## Both-arch results

- `./build.sh universal`: both binaries, glibc ≤ 2.39 —
  aarch64 `ominous.so` sha256 `968abcaa3f878e5bb602a0d358bdad7a7cc4ab4101899c7f21783cdb6ffdef32`;
  armv7 `ominous-arm32.so` sha256 `b6f0691bb5cad90f266506899d3b06adcfc9a71348c156900452b447fe48d854`.
- `./build.sh ab` (qemu surface A/B): 566 params, 1,200 programs,
  RESULT line identical on host, aarch64 and armv7; surfaces
  byte-identical across all three (the AB CSVs are unchanged from
  main's — the surface did not move).
