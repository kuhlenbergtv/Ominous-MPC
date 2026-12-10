//! Patch mutation — Phase 1 subsystem.
//!
//! Owns NO parameters. Mutation is an engine verb (set_param "mutate")
//! plus the header Mutate button in the face phase. One tap generates a
//! variation of the current patch from curated related-source sets:
//! a Layer's wavetable/soundsource may be swapped for a tagged relative;
//! the patch's structure (envelopes, matrix, FX, arp, stack, macros)
//! is kept. The mutant is auto-saved as a user patch by the engine
//! (program handling in lib.rs).
//!
//! Invariants (proven over 1,000 seeds in the tests below):
//! * only source-selection params (Wavetable / Soundsource per layer)
//!   and the small timbral-nudge whitelist may change — every other
//!   param is bit-identical to the input;
//! * the result is always a valid parameter set (clamped to RANGES);
//! * the same (params, seed) always yields the same mutant.
//!
//! ## The tag contract (for the library / preset authoring phases)
//!
//! Source identity on the frozen surface is a name, and every name
//! carries exactly one TAG — the trailing word of its display name in
//! `params_gen`:
//!
//! * Wavetables (220, `P_L*_WAVETABLE`): names are `WTnnn <Tag>` with a
//!   16-tag cycle in index order — Formant, Analog, Digital, Vocal,
//!   Metal, Glass, PWM, Sync, Waves, Spectral, Choir, Grain, Pulse,
//!   Saw, Square, Tri — so `tag(idx) = WT_TAGS[idx % 16]`. Family
//!   sizes are 13–14 members per tag.
//! * Soundsources (140, `P_L*_SOUNDSOURCE`): names are `SRCnnn <Tag>`
//!   with a 12-tag cycle — Strings, Keys, Winds, Metals, Glass, Voice,
//!   Found, Synth, Pluck, Bow, Breath, Hit — so
//!   `tag(idx) = SRC_TAGS[idx % 12]`. Family sizes are 11–12 per tag.
//!
//! A source's TAGGED RELATIVES are exactly the other indices sharing
//! its tag. The library manifest (landing in parallel) MUST preserve
//! this contract: entry `i` of each source list keeps the tag the
//! cycle assigns it, so a preset authored against index `i` mutates
//! only inside `i`'s family. Mutation picks a relative uniformly from
//! the family (never the source itself) with probability
//! [`SWAP_PROB`] per source slot per layer, driven by the caller's
//! seed.
//!
//! ## Timbral nudges
//!
//! Per layer, each whitelisted float may be nudged by up to ± the
//! listed amount (uniform, applied with probability [`NUDGE_PROB`]):
//! WT Position ±0.08, Timbre Shift ±0.08, F1 Cutoff ±0.06,
//! F1 Res ±0.05 — plus Master Cutoff ±0.05 once per patch. Nudges are
//! the whole timbral latitude: levels, tuning, envelopes, matrix, FX,
//! arp and stack params are structure and never move.

use crate::params_gen::{NP, P_L1_F1_CUTOFF, P_L1_F1_RES, P_L1_SOUNDSOURCE, P_L1_TIMBRE_SHIFT, P_L1_WAVETABLE, P_L1_WT_POSITION, P_MASTER_CUTOFF, RANGES};

/// Wavetable tag cycle (index % 16), from the frozen display names.
pub const WT_TAGS: [&str; 16] = [
    "Formant", "Analog", "Digital", "Vocal", "Metal", "Glass", "PWM", "Sync", "Waves",
    "Spectral", "Choir", "Grain", "Pulse", "Saw", "Square", "Tri",
];
/// Soundsource tag cycle (index % 12), from the frozen display names.
pub const SRC_TAGS: [&str; 12] = [
    "Strings", "Keys", "Winds", "Metals", "Glass", "Voice", "Found", "Synth", "Pluck", "Bow",
    "Breath", "Hit",
];
pub const WT_COUNT: usize = 220;
pub const SRC_COUNT: usize = 140;
/// Per source slot (per layer): probability of a tagged-relative swap.
pub const SWAP_PROB: f32 = 0.5;
/// Per nudge slot: probability the nudge is applied.
pub const NUDGE_PROB: f32 = 0.7;

const LAYERS: usize = 4;
const LAYER_STRIDE: usize = 66; // Package A: Harmonia On dropped
// per-layer offsets within a layer block, from the generated surface
// (never hand-copied numbers: Package A re-laid the indices once)
const O_WAVETABLE: usize = P_L1_WAVETABLE;
const O_WT_POSITION: usize = P_L1_WT_POSITION;
const O_SOUNDSOURCE: usize = P_L1_SOUNDSOURCE;
const O_TIMBRE_SHIFT: usize = P_L1_TIMBRE_SHIFT;
const O_F1_CUTOFF: usize = P_L1_F1_CUTOFF;
const O_F1_RES: usize = P_L1_F1_RES;

/// Deterministic RNG for mutation (splitmix64).
pub struct MutRng {
    state: u64,
}

impl MutRng {
    pub fn new(seed: u64) -> MutRng {
        MutRng { state: seed ^ 0x51_7C_C1_B7_27_22_0A_95 }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// uniform 0..1
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// uniform 0..n (n >= 1)
    fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n.max(1) as u64) as usize
    }
}

/// The tag of a wavetable index under the contract above.
pub fn wt_tag(idx: usize) -> &'static str {
    WT_TAGS[idx % WT_TAGS.len()]
}

/// The tag of a soundsource index under the contract above.
pub fn src_tag(idx: usize) -> &'static str {
    SRC_TAGS[idx % SRC_TAGS.len()]
}

/// Pick a tagged relative of `idx` in a list of `count` entries whose
/// tags cycle with period `period`: a uniformly chosen *other* index
/// with the same `idx % period`. Deterministic in the RNG stream.
fn relative(rng: &mut MutRng, idx: usize, count: usize, period: usize) -> usize {
    let family: Vec<usize> = (0..count).filter(|&i| i % period == idx % period && i != idx).collect();
    if family.is_empty() {
        return idx;
    }
    family[rng.below(family.len())]
}

/// Is this param index allowed to change under mutation at all?
/// (source-selection + the nudge whitelist; everything else is
/// structure). Public so the invariant is testable from one place.
pub fn is_mutable(idx: usize) -> bool {
    if idx == P_MASTER_CUTOFF {
        return true;
    }
    for l in 0..LAYERS {
        let b = l * LAYER_STRIDE;
        if idx >= b
            && idx - b < LAYER_STRIDE
            && matches!(
                idx - b,
                O_WAVETABLE | O_SOUNDSOURCE | O_WT_POSITION | O_TIMBRE_SHIFT | O_F1_CUTOFF
                    | O_F1_RES
            )
        {
            return true;
        }
    }
    false
}

fn nudge(rng: &mut MutRng, out: &mut [f32; NP], idx: usize, amount: f32) {
    if rng.next_f32() < NUDGE_PROB {
        let d = (rng.next_f32() * 2.0 - 1.0) * amount;
        out[idx] += d;
    }
}

/// Generate a mutant of `params` into `out`, deterministic in
/// (params, seed), under the invariants in the module docs.
pub fn mutate(params: &[f32; NP], seed: u64, out: &mut [f32; NP]) {
    *out = *params;
    let mut rng = MutRng::new(seed);
    for l in 0..LAYERS {
        let b = l * LAYER_STRIDE;
        // source swaps: tagged relatives only, never the source itself
        if rng.next_f32() < SWAP_PROB {
            let cur = (params[b + O_WAVETABLE] as usize).min(WT_COUNT - 1);
            out[b + O_WAVETABLE] = relative(&mut rng, cur, WT_COUNT, WT_TAGS.len()) as f32;
        }
        if rng.next_f32() < SWAP_PROB {
            let cur = (params[b + O_SOUNDSOURCE] as usize).min(SRC_COUNT - 1);
            out[b + O_SOUNDSOURCE] = relative(&mut rng, cur, SRC_COUNT, SRC_TAGS.len()) as f32;
        }
        // small timbral nudges (whitelist only)
        nudge(&mut rng, out, b + O_WT_POSITION, 0.08);
        nudge(&mut rng, out, b + O_TIMBRE_SHIFT, 0.08);
        nudge(&mut rng, out, b + O_F1_CUTOFF, 0.06);
        nudge(&mut rng, out, b + O_F1_RES, 0.05);
    }
    nudge(&mut rng, out, P_MASTER_CUTOFF, 0.05);
    for (i, v) in out.iter_mut().enumerate() {
        let (lo, hi) = RANGES[i];
        *v = v.clamp(lo, hi);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params_gen::{DEFAULTS, PARAMS};

    /// A varied, in-range starting patch (deterministic LCG fill).
    fn varied_patch(seed: u64) -> [f32; NP] {
        let mut p = DEFAULTS;
        let mut r = MutRng::new(seed);
        for i in 0..NP {
            let (lo, hi) = RANGES[i];
            p[i] = lo + (hi - lo) * r.next_f32();
            // stepped params must hold whole steps for the tag checks
            if PARAMS[i].steps > 0 {
                p[i] = p[i].round().clamp(lo, hi);
            }
        }
        p
    }

    #[test]
    fn tag_tables_match_the_frozen_display_names() {
        // every wavetable/soundsource display name ends with the tag
        // the cycle assigns its index — the contract, proven against
        // params_gen itself
        for (i, name) in PARAMS[1].names.iter().enumerate() {
            assert!(name.ends_with(wt_tag(i)), "WT {} is {}", i, name);
        }
        for (i, name) in PARAMS[3].names.iter().enumerate() {
            assert!(name.ends_with(src_tag(i)), "SRC {} is {}", i, name);
        }
        assert_eq!(PARAMS[1].names.len(), WT_COUNT);
        assert_eq!(PARAMS[3].names.len(), SRC_COUNT);
    }

    #[test]
    fn invariants_over_1000_seeds() {
        let base = varied_patch(42);
        let mut any_swap = false;
        let mut any_nudge = false;
        for seed in 0..1000u64 {
            let mut out = [0.0f32; NP];
            mutate(&base, seed, &mut out);
            // determinism: same (params, seed) -> same mutant
            let mut out2 = [0.0f32; NP];
            mutate(&base, seed, &mut out2);
            assert_eq!(out, out2, "seed {} not deterministic", seed);
            for i in 0..NP {
                let (lo, hi) = RANGES[i];
                assert!(out[i] >= lo && out[i] <= hi, "seed {} param {} out of range", seed, i);
                if !is_mutable(i) {
                    assert_eq!(
                        out[i].to_bits(),
                        base[i].to_bits(),
                        "seed {} changed structure param {} ({})",
                        seed,
                        i,
                        PARAMS[i].name
                    );
                }
            }
            // swapped sources stay inside their tag family
            for l in 0..LAYERS {
                let b = l * LAYER_STRIDE;
                let (ow, nw) = (base[b + O_WAVETABLE] as usize, out[b + O_WAVETABLE] as usize);
                assert_eq!(wt_tag(ow), wt_tag(nw), "seed {} layer {} WT left its family", seed, l);
                let (os, ns) = (base[b + O_SOUNDSOURCE] as usize, out[b + O_SOUNDSOURCE] as usize);
                assert_eq!(src_tag(os), src_tag(ns), "seed {} layer {} SRC left its family", seed, l);
                if nw != ow || ns != os {
                    any_swap = true;
                }
                // nudges stay within their listed amounts
                for (off, amt) in [(O_WT_POSITION, 0.08), (O_TIMBRE_SHIFT, 0.08), (O_F1_CUTOFF, 0.06), (O_F1_RES, 0.05)] {
                    let d = (out[b + off] - base[b + off]).abs();
                    assert!(d <= amt + 1e-6, "seed {} layer {} nudge {} exceeds {}", seed, l, off, amt);
                    if d > 0.0 {
                        any_nudge = true;
                    }
                }
            }
        }
        assert!(any_swap, "1000 seeds produced no source swap at all");
        assert!(any_nudge, "1000 seeds produced no timbral nudge at all");
    }

    #[test]
    fn different_seeds_give_different_mutants() {
        let base = varied_patch(7);
        let mut a = [0.0f32; NP];
        let mut b = [0.0f32; NP];
        mutate(&base, 1, &mut a);
        mutate(&base, 2, &mut b);
        assert_ne!(a, b);
        // and a mutant of the defaults is still a valid full patch
        let mut out = [0.0f32; NP];
        mutate(&DEFAULTS, 99, &mut out);
        for i in 0..NP {
            let (lo, hi) = RANGES[i];
            assert!(out[i] >= lo && out[i] <= hi);
        }
    }
}
