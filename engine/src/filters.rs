//! Filters — FROZEN INTERFACE (Phase 1 foundation).
//!
//! Owns params 41..=51, 108..=118, 175..=185, 242..=252 (per Layer ×4:
//! F1 Type/Cutoff/Res/Env Amt/Key Track, F2 Type/Cutoff/Res, Filter
//! Routing/Mix/Saturate) and 564..=565 (Master Cutoff, Master Res).
//!
//! 18 models (the FILTER_TYPES name list in params_gen, in the design's
//! seven-colour grouping). FROZEN DSP RULE (PHASE0.md §3): coefficients
//! refresh PER BLOCK in [`DualFilter::prepare_block`]; cutoff is smoothed
//! PER SAMPLE with a one-pole in [`DualFilter::process`]. A per-sample
//! full `tanf` coefficient refresh is forbidden — it was the spike's
//! named naive strategy, kept only as an upper-bound measurement.

use crate::params_gen::NP;

pub const FILTER_MODEL_COUNT: usize = 18;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Routing {
    Series,
    Parallel,
    Single,
}

impl Routing {
    pub fn from_index(i: usize) -> Routing {
        match i {
            1 => Routing::Parallel,
            2 => Routing::Single,
            _ => Routing::Series,
        }
    }
}

/// Coefficients for one filter model at one cutoff/resonance point.
/// Computed once per block by `prepare_block`.
#[derive(Copy, Clone, Debug, Default)]
pub struct Coeffs {
    pub a0: f32,
    pub a1: f32,
    pub a2: f32,
    pub b1: f32,
    pub b2: f32,
    pub drive: f32,
}

/// Per-voice dual filter for one Layer.
pub struct DualFilter {
    pub model1: usize,
    pub model2: usize,
    pub routing: Routing,
    coeffs1: Coeffs,
    coeffs2: Coeffs,
    // per-sample cutoff smoothing state (Hz, one-pole)
    cutoff1_smooth: f32,
    cutoff2_smooth: f32,
    // filter state
    z1: [f32; 2],
    z2: [f32; 2],
}

impl DualFilter {
    pub fn new() -> DualFilter {
        DualFilter {
            model1: 0,
            model2: 0,
            routing: Routing::Series,
            coeffs1: Coeffs::default(),
            coeffs2: Coeffs::default(),
            cutoff1_smooth: 0.0,
            cutoff2_smooth: 0.0,
            z1: [0.0; 2],
            z2: [0.0; 2],
        }
    }

    pub fn reset(&mut self) {
        self.z1 = [0.0; 2];
        self.z2 = [0.0; 2];
        self.cutoff1_smooth = 0.0;
        self.cutoff2_smooth = 0.0;
    }

    /// PER-BLOCK coefficient refresh — the only place model coefficients
    /// are recomputed. `cutoff1_hz`/`cutoff2_hz` are the block's target
    /// cutoffs (base param + envelope + matrix offsets, already summed by
    /// the engine); per-sample smoothing towards them happens in process.
    pub fn prepare_block(
        &mut self,
        _params: &[f32; NP],
        _layer: usize,
        _sample_rate: f32,
        _cutoff1_hz: f32,
        _res1: f32,
        _cutoff2_hz: f32,
        _res2: f32,
    ) {
        // Foundation body: coefficients stay at the passthrough default.
        // The subsystem child computes the 18 models' coefficients here.
    }

    /// Per-sample processing with per-sample cutoff smoothing (one-pole
    /// on the cutoff only — never a full coefficient refresh per sample).
    pub fn process(&mut self, input: f32) -> f32 {
        // Foundation body: passthrough (silence in, silence out).
        input
    }
}

impl Default for DualFilter {
    fn default() -> Self {
        Self::new()
    }
}

/// The patch-level Master Filter (MAIN page strip; params 564..=565).
pub struct MasterFilter {
    coeffs: Coeffs,
    cutoff_smooth: f32,
    z: [f32; 2],
}

impl MasterFilter {
    pub fn new() -> MasterFilter {
        MasterFilter { coeffs: Coeffs::default(), cutoff_smooth: 0.0, z: [0.0; 2] }
    }

    /// Per-block coefficient refresh, same frozen rule as DualFilter.
    pub fn prepare_block(&mut self, _params: &[f32; NP], _sample_rate: f32, _cutoff_hz: f32, _res: f32) {}

    pub fn process(&mut self, input: f32) -> f32 {
        input
    }
}

impl Default for MasterFilter {
    fn default() -> Self {
        Self::new()
    }
}
