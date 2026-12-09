# TETRA — Phase 1 skin record (branch phase1/skin)

*Built Dec 9, 2026 on top of origin/main 370851f (Phase 1 integration).
Generator: `face/build_skin.py` (deterministic; re-run to rebuild).
Gate: `tools/skin_gate.py` + the family's `tools/skin_check.py`.*

## What shipped

- **13 tabs, 18 tab entries** (LAYER ×4 sub-pages, OSC ×2, MOD ×2):
  MAIN · ORB · LAYER · OSC · FILTER · ENV · MOD · QUAD · FX · ARP ·
  STACK · MIXER · BROWSE — names and order per DESIGN.md §3.
- **Face:** the approved 1:1 composites' language extended to all tabs —
  the reference's own header reproduced (TETRA in the product-name seat,
  AC3 chrome diamond in the brand seat; NOT the fleet AC3 header),
  1280×628 full-bleed, drawn at 4× (5120×2512) and Lanczos-downscaled.
- **LAYER** carries the A·B·C·D selector in the reference's page-button
  seat: it is the tab's four sub-pages (fnKeySubIndex 0–3), each holding
  that layer's 23 primary controls.
- **True defaults everywhere:** every composite and every strip's default
  frame is the frozen surface's default (design/params_index.json /
  vst/params.json). Patch 001 as the host draws it is the frozen
  surface's Now Patch option 0, **"Midnight Glass Pad"** — the approval
  composite's illustrative name ("Glass Horizon") and illustrative knob
  values are superseded by the frozen surface, per the build order's own
  true-default rule. All 1,200 wrapper programs are the Init patch, so
  every other parameter sits at its frozen default (mostly 0.50).

## Binding law (as implemented)

- **638 controls; 566 primaries — every frozen parameter has exactly one
  primary control** (asserted in the generator and re-checked by the gate).
  Every control binds exactly one parameter; no parameter appears twice
  on the same page.
- Named alternate views (the design's own mapping requires them; flagged
  `dup` in controls.json): MIXER re-binds the 24 layer-strip + 8
  stack-strip params; BROWSE re-binds Now Patch + the globals strip;
  MAIN's layer strip re-binds layer mode/level; ORB/ARP carry macro and
  layer-level fill so every Q-Link page is full of on-page controls.
- **Q-Links:** 18 pages × 16, each page = its page's controls in reading
  order (left→right, top→bottom), on-page params only, no duplicates.
  Big-knob (data wheel) is enabled on every control definition
  (`disableCoarseDataWheel: false`), including the BROWSE/MAIN patch
  plates. `qlinkBoundsData` is `"0 0 0 0"` on all 18 tab entries and
  every Focus definition has outline zeroed. No Generic Knob Overlay /
  Show Overlay strings anywhere in TUI.json.
- **Browser tile:** `Plugin Skins/browser_images/soundsmode.png`,
  270×110, verified byte-identical to the true centre crop of the MAIN
  composite (mean |delta| 0.0).
- **Frame census:** all 182 filmstrip definitions checked — declared
  `numFrames` equals the strip PNG's true frame count in every case.

## Gate results

| Check | Result |
|---|---|
| Primary coverage (566, exactly once) | PASS |
| Overlap census (18 pages, >6px both axes) | **0 collisions** |
| Edge census (all bounds inside 1280×628) | PASS |
| Q-Link pages (18 × 16, unique, on-page, reading order) | PASS |
| qlinkBoundsData + Focus zeroing | PASS (all entries) |
| Overlay strings absent | PASS |
| Frame counts == true strip frames | PASS (182 defs) |
| Tile == MAIN centre crop | PASS (delta 0.0) |
| Family `skin_check.py` on the built skin | **clean, exit 0** |

## Composites

`face/composites/` — tetra-{main,orb,layer,layer-b,layer-c,layer-d,osc,
osc-2,filter,env,mod,mod-2,quad,fx,arp,stack,mixer,browse}.png, all at
true frozen defaults.

## Honest notes

- On non-MAIN/LAYER tabs the left directory column of the approved
  composite is drawn as flat readout text, not wells — the live patch
  controls live on MAIN and BROWSE, and painting tappable-looking wells
  that do nothing would break the no-button-as-decoration rule.
- QUAD's lanes bind the stack slots' zone params (key/vel/fade/level/
  pan) — the frozen surface has no separate per-layer zone params; the
  stack slots are the design's zone lanes in the merged STACK/QUAD form.
- Dense tabs (MOD/OSC) abbreviate knob labels to 11 characters on the
  face; full parameter names are in `face/controls.json`.
- The engine suite and both-arch builds are untouched by this branch;
  packaging/install proof with the real skin belongs to the ship phase.
