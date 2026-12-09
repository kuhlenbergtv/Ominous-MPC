//! Patch mutation — FROZEN INTERFACE (Phase 1 foundation).
//!
//! Owns NO parameters. Mutation is an engine verb (set_param "mutate")
//! plus the header Mutate button in the face phase. One tap generates a
//! variation of the current patch from curated related-source sets:
//! a Layer's wavetable/soundsource may be swapped for a tagged relative;
//! the patch's structure (envelopes, matrix, FX) is kept. The mutant is
//! auto-saved as a user patch by the engine (program handling in lib.rs).
//!
//! The related-source tag tables land with the library phase; the
//! frozen contract is the entry point and its invariants:
//! * only source-selection params (Wavetable / Soundsource per layer)
//!   and small timbral nudges may change — structure never does;
//! * the result is always a valid parameter set (clamped to RANGES);
//! * the same (params, seed) always yields the same mutant.

use crate::params_gen::{NP, RANGES};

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
}

/// Generate a mutant of `params` into `out`. Foundation body: copies the
/// patch unchanged (no related-source tables exist yet); the subsystem
/// child implements source swaps + timbral nudges under the invariants
/// above.
pub fn mutate(params: &[f32; NP], seed: u64, out: &mut [f32; NP]) {
    *out = *params;
    let _ = MutRng::new(seed);
    for (i, v) in out.iter_mut().enumerate() {
        let (lo, hi) = RANGES[i];
        *v = v.clamp(lo, hi);
    }
}
