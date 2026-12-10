# Ominous filters + velocity curves (Dec 10, 2026)

Wallace: "1:1 velocity curves and low pass high pass". Behaviour from
the public Omnisphere 2 manual spec (ominous-velocity-filter-spec);
original DSP. Branch phase1/filters.

- Velocity: Linear / Exp Positive / Exp Negative / Flat (100) +
  Custom Zoom (control point, Slope 0..2, Offset +-0.5), applied once
  at note-on, zones raw, per-layer amp/filter amounts `(1-a)+a*c`.
  Editing Zoom controls sets Custom.
- 18 original models: LP Gentle 6, LP Crisp/Warm/Juicy 12,
  LP Warm/Smooth/Edge/Power 24, LP Resonant (SVF self-oscillating),
  HP Crisp/Juicy 12, HP Juicy/Power 24, BP 12/24, Notch, Formant,
  Resonator. Spec enumerated 19; separate SV12 dropped for frozen 18.
- Dual stereo per layer, series/parallel/single, log cutoff
  10 Hz..19 kHz, key track pivot C4 (MIDI 60) + invert, filter env
  +-6 octaves velocity-scaled, spread +-1 octave, power x3 (both off
  = gain only), gain mute..+9.54 dB, saturate. Identical channels
  (spread 0) run once.
- Master: 12 dB LPF or HPF, Q <= 6, 5 ms crossfade, <0.1 dB at open
  ends. lib.rs master path is now true stereo (was shared state).
- Params APPEND-ONLY 566..=599 (600 total; first 566 keys identical):
  vcurve x5, master_filter_mode, per layer filt_vel_amt/spread/gain/
  power x3/key_invert. COUNT RISK: 566 was already the unproven
  hardware dimension; 600 needs Wallace's first Live III load.
  Filter defaults made musical (cutoff .8, res .15, saturate 0,
  master open); indices unchanged.
- Seams: envelopes are modulation-branch (filt_env.value passed, 0 on
  main); matrix cutoff offsets + pre/post amp at integration, no dead
  params appended. F2 cutoff stays absolute (frozen), not an offset.

Proof: cargo test 63/63 (curve tables exact, custom zoom, LP/HP -3 dB
at 200/1k/5k + slopes + resonance, all-model stability extremes,
resonant self-osc pitch, master decay/off, key/env/routing, rendered
velocity RMS + Flat identical). Universal build arm64+arm32, 600
params, GLIBC <= 2.39. CPU: 32v x 4L dual 24 dB env-moving worst case
1.50 s per 1 s audio on this throttled shared VM — NOT a device
verdict; device CPU remains a settler.
