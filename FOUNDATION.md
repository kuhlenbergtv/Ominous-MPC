# TETRA — Phase 1 FOUNDATION record

*Built Dec 9, 2026. Product: TETRA, uid `QDRA`, an original
Omnisphere-class MPC instrument (4 Layers/patch, 13-tab face in Phase 3).
Design/Phase 0 record: `~/workspace/omnisphere-study/` (DESIGN.md,
PHASE0.md, STUDY.md). This job built the foundation only — no DSP
subsystems, no skin, no library beyond the frozen surface.*

## Repo

- **https://github.com/kuhlenbergtv/Tetra-MPC** (public, family pattern)
- Local tree: `~/workspace/tetra-build/` — `engine/` (Rust crate
  `tetra-engine`), `vst/` (C wrapper shim + `vst.json`/`params.json`/
  `presets.json`), `build.sh` (universal: aarch64 + armv7), `design/`
  (param generator + interface freeze), `tools/` (surface-dump harness,
  A/B + install-test scripts), README, LICENSE (MIT, naming TETRA).
- Structural template: a fresh clone of `kuhlenbergtv/Syrus-MPC`
  (engine crate + `vst/` wrapper + universal `build.sh`), on the family
  mpc-vst-plugins VST2 wrapper. Toolchain: `masterplan-clone/rust/env.sh`,
  `RUSTUP_TOOLCHAIN=stable`, offline cargo cache, workspace cross gcc.

## Frozen parameter map — 566 parameters

`design/gen_params.py` ports the Phase 0 spike enumeration
(`spikes/tetra_surface.c`) into the engine as the single source of truth
and generates `vst/params.json`, `vst/presets.json` (1,200 wrapper
programs), `engine/src/params_gen.rs` and `design/params_index.json`.
Indices are **frozen exactly as enumerated**; the port was cross-checked
row-by-row against the spike's own surface CSV (`tetra_surface.csv`):
all 566 names and unit labels match, and every stepped count matches —
including the spike's one quirk, faithfully kept: the generated
1,200-name patch list contains duplicate full names, so Now Patch shows
**1,106 distinct display strings** over its 1,200 steps.

Spike-3 hard rules hold by construction and are unit-tested: units in
labels only (measured: **0** display strings containing a unit token),
no formatValue-style overrides (the wrapper's framework formatting is
the only display path), all stepped selections int-stepped with integer
or name displays, no stepped range above 942 except Now Patch (1,200),
stack-slot patch indices are patch state, not parameters (edited via
Stack Slot Select + Stack Patch Step).

## Host A/B — VERDICT: PROCEED AT 566

Method: the family's surface-dump harness (`tools/surface_dump.c`, the
Phase 0 spike harness) swept the **built** plug-in (566 params × 2,049
steps) on host x86_64 natively and on both target architectures under
qemu-user (qemu-aarch64-static / qemu-arm-static, extracted 7.2.22).
A control run re-dumped the Phase 0 spike's own aarch64 surface through
the identical setup and reproduced its published RESULT line exactly.
CSVs: `design/ab/surface-{host,aarch64,armv7}.csv` — **byte-identical
across all three**.

| Property | Syrus (proven) | Hydrasonic v1.4.14 (proven*) | TETRA measured (built plug-in) | Inside envelope? |
|---|---|---|---|---|
| Parameter count | 482 | 161 | **566** | **No — the one unproven dimension** |
| Max display length | 11 chars | 25 chars | 23 chars (Now Patch; 15 excl. it) | Yes |
| Largest name-list | 17 options | 942 names | 220 (wavetable) | Yes |
| Largest stepped range | ~202 | 942 | 220 (excl. display param) | Yes |
| Patch-name display param | — | 942 steps, ≤25 chars | 1,200 steps, ≤23 chars, 1,106 distinct | Shape proven; size is the flagged exceedance (PHASE0 §4) |
| Unit-baked displays | none | none | none (0 of 566) | Yes |
| Numeric display length | ≤11 chars | ≤5 chars | ≤3 chars | Yes |
| Text-bearing params | — | — | 154 | — |
| numPrograms | — | — | 1,200 | — |
| uid | — | — | `0x51445241` = QDRA | — |

**Verdict (per PHASE0.md §4): every measured property except count sits
inside the proven envelope, so TETRA PROCEEDS at the full 566-parameter
surface. No trim was applied** (the pre-decided 479-param trim path was
not triggered — it fires only on a non-count violation, and there is
none). **Count is the accepted unproven dimension: 566 vs the largest
proven 482 (+17%). It is gated by Wallace's eventual hardware load** —
nothing on the desk can retire it, and this record does not pretend
otherwise. The name-display block (220/140/150-entry lists, the
1,200-step Now Patch) rides on Hydrasonic's display-block precedent,
whose confirming hardware load is also still owed; the Phase 0 fallback
(numeric displays, names in the skin only) remains available if that
load blanks.

## Architecture skeleton — real entry points, real allocators

The crate builds to a working VST2 plug-in through the real wrapper:
dispatcher, program handling (**1,200 program slots**, measured
`numPrograms=1200`), chunk state save/restore (`QDRA1` format via the
`state` key, round-trip unit-tested), silence-rendering
processReplacing, MIDI note on/off driving the allocators, and
`lib.rs` already calling every subsystem module through its frozen
interface (see `design/INTERFACES.md`).

Allocators are enforced architecture, unit-tested (`cargo test`,
**12/12 pass**, incl. engine-level MIDI-path tests):

| Proof | Result |
|---|---|
| 33rd voice at the 32-voice instance cap | stolen (oldest; released voices stolen first), count stays 32 |
| Stack overlap (same note across 4 stack slots) | draws from the same pool; cap holds at 32 |
| Granular voices | 9th granular note steals a granular voice; cap holds at **8**, non-granular voices untouched |
| Grain budget under adversarial reserve (50 rounds × 32 voices × max ask) | total never exceeds **512**; saturates at exactly 512 |
| Density scaling law | min(ask, 512 ÷ sounding): 8 voices → **64 grains/voice reachable** (8×64=512); 32 voices → 16 each, total 512 |
| Via the real MIDI path | 40 notes → 32 active; granular patch → 8 granular voices; density 0.5 × 8 voices → 256 grains granted |
| State round-trip | params + stack patch state + program identical after restore |
| Render | silence, exactly, with notes held (foundation) |

Foundation placeholders, stated plainly: released voices retire after
one tail block (the envelope subsystem owns retirement when it lands);
programs are all the Init patch until the library phase authors them;
patch names in the surface are the spike's generated placeholder names
until the real 1,200-patch library replaces the list (names only — the
indices and counts do not move).

## Universal build + parity + install proof

`./build.sh universal` (glibc ≤ 2.39 both):

| Binary | sha256 |
|---|---|
| `vst/build/aarch64/tetra.so` | `0d85dd48944275c8095344229bb43ffd76de2868dc565987d75323f4c4ed43ca` |
| `vst/build/armv7/tetra-arm32.so` | `e5b7aecb4135982101f99d83dd39043d7dc950d8c619cfa9b68cfbac610cce3a` |
| `vst/build/host/tetra.so` (smoke) | `6f3d78f211d3573fd4822639e8d7ef66e2cd653a2e75b257dcfcc9b3a8c03cca` |

Surface dumps are **byte-identical across architectures** (above) —
the family's arch-invariance holds for TETRA by measurement, not by
construction alone.

Install tests (`./build.sh installtest`, the family `MPC_INSTALL_TEST`
pattern from mpc-vst-plugins' InstallerTest): per arch, the built .so
was packaged with `tools/release.py` and its generated `install.sh` run
against a scratch `MPC.settings`, twice (fresh + upgrade-in-place).
**Both archs: exactly ONE settings entry by file
(`…/AC3 Technologies - VST - TETRA/tetra.so`) and exactly ONE by uid
`51445241` (QDRA), the same entry, after both runs**; the neighbour
entry in the settings file untouched. The package's skin folder is
foundation scaffolding (version.xml + placeholder TUI.json) — the real
13-tab face is Phase 3 and is not part of this proof.

## Interface freeze

`design/INTERFACES.md` is the contract: nine subsystem modules
(oscillators 164 params, filters 46, modulation 220, orbzone 6,
macros 6, arp 11, stack 55, fx 54, core 4) with frozen public
signatures and per-module param ownership; subsystem children fill only
their own file. Frozen DSP rules carried into the signatures: filter
coefficients refresh per block with per-sample cutoff smoothing (never
per-sample full `tanf`), sources evaluated per block with matrix offset
sums, grains granted only by the allocator.

## Blocked / owed

- Nothing in this job is blocked. The two known open measurements are
  the ones Phase 0 already owned: the on-device surface acceptance of
  the 566 count (Wallace's first hardware load) and the Hydrasonic
  name-display precedent his pending load settles.
