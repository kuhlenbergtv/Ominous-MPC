//! FX — FROZEN INTERFACE (Phase 1 foundation).
//!
//! Owns params 475..=528: the 6-slot patch FX rack (per slot: Type from
//! the 24-unit FX_TYPES list, Mix, Param 1..4), the 4-slot Master rack
//! (Type, Mix, Param 1..2), the two send-bus master levels (Send Verb
//! Level, Send Delay Level), and — via the layer strip params owned by
//! `stack` — per-Layer send levels into the two buses.
//!
//! Routing (DESIGN.md §2, named merge): Layer sums → two global send
//! buses (verb / delay) + the 6-slot insert rack → 4-slot Master rack →
//! out. FX are stereo-sum processors (per-patch, not per-voice).

use crate::params_gen::NP;

pub const FX_UNIT_COUNT: usize = 24;
pub const RACK_SLOTS: usize = 6;
pub const MASTER_SLOTS: usize = 4;
pub const SEND_BUSES: usize = 2; // 0 = verb, 1 = delay

/// One FX unit instance. The 24 unit algorithms share this shell; each
/// unit interprets Param 1..4 in its own way (names are skin-side).
pub struct FxUnit {
    pub unit_type: usize,
    // per-unit DSP state lands with the subsystem (delay lines, filters…)
}

impl FxUnit {
    pub fn new() -> FxUnit {
        FxUnit { unit_type: 0 }
    }

    pub fn reset(&mut self) {}

    /// Process one stereo block in place. `p1..p4` are the slot's
    /// normalised params, `mix` the slot mix 0..1.
    pub fn process_block(
        &mut self,
        _buf_l: &mut [f32],
        _buf_r: &mut [f32],
        _p1: f32,
        _p2: f32,
        _p3: f32,
        _p4: f32,
        _mix: f32,
        _sample_rate: f32,
    ) {
        // Foundation body: dry passthrough at any mix.
    }
}

impl Default for FxUnit {
    fn default() -> Self {
        Self::new()
    }
}

pub struct FxRack {
    pub slots: [FxUnit; RACK_SLOTS],
    pub master: [FxUnit; MASTER_SLOTS],
    /// send bus accumulators (cleared per block by the engine)
    pub bus_l: [f32; SEND_BUSES],
    pub bus_r: [f32; SEND_BUSES],
}

impl FxRack {
    pub fn new() -> FxRack {
        FxRack {
            slots: [FxUnit::new(), FxUnit::new(), FxUnit::new(), FxUnit::new(), FxUnit::new(), FxUnit::new()],
            master: [FxUnit::new(), FxUnit::new(), FxUnit::new(), FxUnit::new()],
            bus_l: [0.0; SEND_BUSES],
            bus_r: [0.0; SEND_BUSES],
        }
    }

    /// Process the patch sum: send buses return into the sum, then the
    /// 6-slot insert rack, then the 4-slot Master rack. Buffers are the
    /// block's stereo sum, in place.
    pub fn process_block(
        &mut self,
        _params: &[f32; NP],
        _sum_l: &mut [f32],
        _sum_r: &mut [f32],
        _send_l: &[f32],
        _send_r: &[f32],
        _sample_rate: f32,
    ) {
        // Foundation body: silence passes through unchanged.
    }
}

impl Default for FxRack {
    fn default() -> Self {
        Self::new()
    }
}
