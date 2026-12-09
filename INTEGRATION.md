# TETRA — Phase 1 INTEGRATION record

*Dec 9, 2026. Step 1 of the resumed Phase 1 (Wallace cleared the tree in
his own words: "Work in tetea"). The two subsystem branches were merged
into main and the four coordinator fixes from the interim report were
applied. No force-push; both merges were clean fast-forwardable branch
merges (the branches touch disjoint module files).*

## Merges

| Branch | Head merged | Result |
|---|---|---|
| `phase1/perf` | 1580196 | Clean merge, no conflicts (arp / macros / mutation / orbzone / stack) |
| `phase1/oscillators` | 5670df7 | Clean merge, no conflicts (oscillators + bank_index.rs + tools/gen_bank_index.py) |

## The four coordinator fixes

**(a) Stale test — the TEST was wrong, the code is right.**
`tests::midi_voice_cap_and_silence_render` (lib.rs) asserted the
foundation's silence render. With the oscillators merged, the voice path
renders real audio, so the test failed (50 passed / 1 failed on the
freshly merged tree). Renamed to `midi_voice_cap_and_sound_render`: the
32-voice cap assertions stand unchanged, and the render assertion now
requires audible output (peak > 1000 with 32 voices held).

**(b) Bank wire-up.** The oscillator bank loaders
(`load_bank_from_dir`, driven by the generated `bank_index.rs` — 220
wavetables + 897 soundsource entries, verified byte-identical against a
fresh regeneration from `tetra-library-data/manifest.json`) existed but
nothing called them. Now wired in `lib.rs`: `tetra_create` loads the
bank from its `data_dir`, and a `bank_dir` set_param verb loads from any
directory in the `tetra-library-data` layout (`wavetables/*.wtb`,
`soundsources/<Slug>/*.wav`); `bank_stats` get_param reports
`wavetables,samples,floats` installed. `vst/vst.json` gains the family
`MODULE_SUBDIR "engine"` define so the wrapper passes
`<plugin dir>/engine` as that data dir. Missing/partial banks are not an
error — per-table/per-source synthesized fallbacks keep the engine
audible. Proof: `bank_dir_wires_the_library_layout` (temp bank with one
real .wtb loads through both entry points; the oscillators' own tests
prove all 220 tables + all 897 files against the real library data).
The bank is process-wide state, so the shared test lock was hoisted to
`oscillators::BANK_LOCK` for cross-module test serialisation.

**(c) Pitch-bend field.** `VoiceCtx` carried no bend field and
`bend_offset` was a dead-end helper ("the mapping the engine will apply
once it does"). Now: `VoiceCtx.bend` (-1..+1) is applied in `render`
through the per-layer Bend Up/Down params for every engine (all pitch
derives from the one effective pitch); `lib.rs` parses MIDI 0xE0 into
`Engine::pitch_bend` (14-bit, centre 8192) and feeds it into every
voice's ctx per block. Proofs: `bend_field_moves_rendered_pitch`
(full bend ±12 st moves the rendered fundamental by exactly an octave,
both directions) and `pitch_bend_midi_sets_engine_state`.

**(d) −24-semitone defaults.** Every Int parameter defaulted to its
range offset, so Coarse Tune (×4) and all 16 Harmonia Interval params —
±24 st centred controls — defaulted to −24 (every layer two octaves
down; the oscillators' test helper even normalised it away by hand).
`design/gen_params.py` now supports an explicit Int default; Coarse
Tune and the Harm Intervals default to **0**. Regenerated
`params_gen.rs` / `params.json` / `params_index.json`: the diff is
exactly those 20 defaults, nothing else. Proof:
`centred_semitone_defaults_are_zero`, and the surface A/B below shows
the same 20 lines as the only delta against the foundation CSVs.

## Suite + builds (merged tree, after fixes)

- `cargo test --release -p tetra-engine`: **55 passed, 0 failed**
  (foundation 12 + perf + oscillators + 4 new integration tests).
- `./build.sh universal`: both binaries, glibc ≤ 2.39 —
  aarch64 `tetra.so` sha256 `50614038b87f7ea0e1de270629676ae2c1ec09250d4aa10d7946c84023095d17`;
  armv7 `tetra-arm32.so` sha256 `27a64ca850c8ed4e1cbc23296c7aada7cc1d017785625242d4227599816e27a0`.
- `./build.sh ab` (qemu surface A/B, both archs): 566 params,
  1,200 programs, RESULT line identical to the foundation's on host,
  aarch64 and armv7; **surfaces byte-identical across all three**;
  `design/ab/` CSVs refreshed (only the 20 fixed defaults differ from
  the foundation record).
- `./build.sh installtest`: **PASSED both archs** — exactly one
  settings entry by file and by uid `51445241` (QDRA), fresh +
  upgrade-in-place, neighbour entry untouched.

## Still owed / untouched by design

- The 566-count hardware acceptance (Wallace's first Live III load) and
  the Hydrasonic name-display precedent — unchanged from FOUNDATION.md.
- `modulation.rs` remains the foundation stub (no subsystem branch
  filled it); the mod-matrix "Pitch Bend" *source* lands with that
  subsystem. The pitch-bend *performance path* (fix c) is complete.
- Observed, not changed (not among the four named fixes): Arp Step
  Transpose also defaults to its range minimum (−12 of ±12) and
  Bend Up/Down default to 0 st (bend is wired but range-less until a
  patch sets it) — same centred-control class as fix (d); left for a
  ruling rather than silently widening the fix's scope.
