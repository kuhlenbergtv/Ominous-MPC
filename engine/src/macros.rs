//! Adaptive macros — FROZEN INTERFACE (Phase 1 foundation).
//!
//! Owns params 458..=463: Macro Tone, Macro Ambience, Macro Filter,
//! Macro Envelope, Macro Vibrato, Macro Unison — the six Adaptive
//! Global Controls (DESIGN.md §2). Each patch author maps the macros
//! onto real targets; the mapping table is PATCH STATE (authored per
//! preset, stored with the program), not parameters. The macros are
//! also mod-matrix sources 20..25 (MOD_SOURCES in params_gen) and sit
//! in Q-Link page 1 slots 1..6 on MAIN (face phase).

use crate::params_gen::NP;

pub const MACRO_COUNT: usize = 6;
pub const MACRO_TONE: usize = 0;
pub const MACRO_AMBIENCE: usize = 1;
pub const MACRO_FILTER: usize = 2;
pub const MACRO_ENVELOPE: usize = 3;
pub const MACRO_VIBRATO: usize = 4;
pub const MACRO_UNISON: usize = 5;

/// One authored macro routing: macro → target param, with the value
/// range the macro sweeps (in the target's real units) and a curve.
#[derive(Copy, Clone, Debug)]
pub struct MacroRoute {
    pub macro_idx: usize,
    pub target_param: usize,
    pub at_zero: f32, // target value when the macro is at 0
    pub at_one: f32,  // target value when the macro is at 1
}

pub struct MacroEngine {
    /// authored routes for the loaded patch (patch state; the preset
    /// authoring phase fills this per program)
    pub routes: Vec<MacroRoute>,
}

impl MacroEngine {
    pub fn new() -> MacroEngine {
        MacroEngine { routes: Vec::new() }
    }

    /// Load a patch's authored mapping (called on program load).
    pub fn load_patch(&mut self, routes: &[MacroRoute]) {
        self.routes.clear();
        self.routes.extend_from_slice(routes);
    }

    /// Per block: fold the six macro values into the modulated param
    /// array `mp` (base params + matrix offsets), writing each routed
    /// target. The engine calls this after the mod matrix so macro and
    /// matrix contributions compose.
    pub fn apply(&self, _params: &[f32; NP], _mp: &mut [f32; NP]) {
        // Foundation body: no authored routes yet, nothing to fold.
    }
}

impl Default for MacroEngine {
    fn default() -> Self {
        Self::new()
    }
}
