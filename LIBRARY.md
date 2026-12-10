# Ominous library

1,200 original authored presets in 13 contiguous factory categories
(160 pads, 130 textures, 120 arps, 70 synth brass/strings, 90 acoustic
hybrids, 110 cinematic, 80 vintage, 90 keys, 90 bass, 80 leads,
80 plucks/bells, 40 drums/percussion, 60 SFX), plus empty User.
Names, subcategories and briefs: `design/library-metadata.json`.
`design/gen_library.py` generates compact metadata; `engine/src/library.rs`
authors each patch deterministically from its category, subcategory and
brief hash on the finished 482-parameter engine: 2–3 layers, wavetable/
sample/granular/FM-synth modes as suited, filters, envelopes, unison,
Harmonia, drift/glide where musical, restrained LFO/matrix routes, one
or two FX colours plus sends, and 32-step patterns for arps. No full-rack
or four-layer default, so library patches stay CPU-conscious.

Browser: Category and Type gain `All` at option 0 with no new parameters
(482 unchanged). Directory pages the filtered list by 12; empty rows are
blank/inert, row taps load exact programs, Prev/Next wrap inside the
filter, and direct Now Patch reaches the whole library (clearing an
excluding filter) and re-pages to the program. User is empty until user
saves exist.

Proof (Dec 10, 2026): regular tests include exact filtering; ignored
`library_full_sweep` renders every preset fresh for one second through
the real engine (chords for polyphonic categories, transport for arps)
and gates peak, RMS, DC, clipping and distinct audio hashes. Desk proof
only: production bank load, skin integration/Q-Link ruling, device CPU
and first Live III/Gen 1 loads remain before release.
