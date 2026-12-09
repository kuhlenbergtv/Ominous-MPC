//! Adaptive macros — Phase 1 subsystem.
//!
//! Owns params 458..=463: Macro Tone, Macro Ambience, Macro Filter,
//! Macro Envelope, Macro Vibrato, Macro Unison — the six Adaptive
//! Global Controls (DESIGN.md §2). Each patch author maps the macros
//! onto real targets; the mapping table is PATCH STATE (authored per
//! preset, stored with the program), not parameters. The macros are
//! also mod-matrix sources 20..25 (MOD_SOURCES in params_gen) and sit
//! in Q-Link page 1 slots 1..6 on MAIN (face phase).
//!
//! ## Apply law
//!
//! [`MacroEngine::apply`] runs AFTER the mod matrix in the frozen
//! per-block call order (lib.rs: matrix → macros → orb → quadzone →
//! stack → arp), folding the six macro values from the base params
//! into the modulated array `mp`:
//!
//! * each route writes exactly one target:
//!   `mp[target] = at_zero + (at_one − at_zero) · macro_value`,
//!   a linear sweep across the authored range (the route's curve is
//!   the straight line between its two authored endpoints);
//! * routes apply in authored order — if two routes name the same
//!   target, the later route wins (authoring avoids this; the law is
//!   stated so behaviour is never ambiguous);
//! * every written value is clamped to the target's frozen
//!   `RANGES` entry, so an authored range can never push the engine
//!   outside the surface;
//! * a macro with no routes, and any param with no route, is left
//!   exactly as the matrix produced it.

use crate::params_gen::{NP, P_MACRO_TONE, RANGES};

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
    pub fn apply(&self, params: &[f32; NP], mp: &mut [f32; NP]) {
        for r in &self.routes {
            if r.macro_idx >= MACRO_COUNT || r.target_param >= NP {
                continue; // a corrupt route can never write out of bounds
            }
            let m = params[P_MACRO_TONE + r.macro_idx].clamp(0.0, 1.0);
            let v = r.at_zero + (r.at_one - r.at_zero) * m;
            let (lo, hi) = RANGES[r.target_param];
            mp[r.target_param] = v.clamp(lo, hi);
        }
    }
}

impl Default for MacroEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params_gen::{DEFAULTS, P_L1_F1_CUTOFF, P_L1_F1_RES, P_L2_F1_CUTOFF, P_MACRO_FILTER, P_MACRO_TONE};

    fn engine_with(routes: &[MacroRoute]) -> MacroEngine {
        let mut e = MacroEngine::new();
        e.load_patch(routes);
        e
    }

    #[test]
    fn routes_move_exactly_their_targets() {
        let routes = [
            MacroRoute { macro_idx: MACRO_TONE, target_param: P_L1_F1_CUTOFF, at_zero: 0.2, at_one: 0.8 },
            MacroRoute { macro_idx: MACRO_FILTER, target_param: P_L1_F1_RES, at_zero: 0.9, at_one: 0.1 },
        ];
        let e = engine_with(&routes);
        let mut p = DEFAULTS;
        p[P_MACRO_TONE] = 0.25;
        p[P_MACRO_FILTER] = 0.5;
        let mut mp = p;
        e.apply(&p, &mut mp);
        // tone 0.25 -> 0.2 + 0.6*0.25 = 0.35; filter 0.5 -> midpoint 0.5
        assert!((mp[P_L1_F1_CUTOFF] - 0.35).abs() < 1e-6);
        assert!((mp[P_L1_F1_RES] - 0.5).abs() < 1e-6);
        // everything else is bit-identical to the input array
        for i in 0..NP {
            if i != P_L1_F1_CUTOFF && i != P_L1_F1_RES {
                assert_eq!(mp[i], p[i], "param {} must not move", i);
            }
        }
        // endpoints land exactly on the authored range
        p[P_MACRO_TONE] = 0.0;
        let mut mp = p;
        e.apply(&p, &mut mp);
        assert_eq!(mp[P_L1_F1_CUTOFF], 0.2);
        p[P_MACRO_TONE] = 1.0;
        let mut mp = p;
        e.apply(&p, &mut mp);
        assert_eq!(mp[P_L1_F1_CUTOFF], 0.8);
    }

    #[test]
    fn routes_clamp_to_the_frozen_range() {
        let routes = [
            MacroRoute { macro_idx: MACRO_TONE, target_param: P_L1_F1_CUTOFF, at_zero: -3.0, at_one: 7.5 },
        ];
        let e = engine_with(&routes);
        let mut p = DEFAULTS;
        p[P_MACRO_TONE] = 1.0;
        let mut mp = p;
        e.apply(&p, &mut mp);
        assert_eq!(mp[P_L1_F1_CUTOFF], RANGES[P_L1_F1_CUTOFF].1);
        p[P_MACRO_TONE] = 0.0;
        let mut mp = p;
        e.apply(&p, &mut mp);
        assert_eq!(mp[P_L1_F1_CUTOFF], RANGES[P_L1_F1_CUTOFF].0);
    }

    #[test]
    fn no_routes_no_change_and_load_replaces() {
        let mut e = MacroEngine::new();
        let p = DEFAULTS;
        let mut mp = p;
        e.apply(&p, &mut mp);
        assert_eq!(mp, p, "empty route set is a no-op");
        e.load_patch(&[MacroRoute {
            macro_idx: MACRO_TONE,
            target_param: P_L2_F1_CUTOFF,
            at_zero: 0.0,
            at_one: 1.0,
        }]);
        assert_eq!(e.routes.len(), 1);
        e.load_patch(&[]);
        assert!(e.routes.is_empty(), "load_patch replaces, never appends");
        // out-of-range authored indices are ignored, never panic
        e.load_patch(&[MacroRoute { macro_idx: 99, target_param: NP + 5, at_zero: 0.0, at_one: 1.0 }]);
        let mut mp = p;
        e.apply(&p, &mut mp);
        assert_eq!(mp, p);
    }

    #[test]
    fn later_route_wins_on_a_shared_target() {
        let routes = [
            MacroRoute { macro_idx: MACRO_TONE, target_param: P_L1_F1_CUTOFF, at_zero: 0.0, at_one: 1.0 },
            MacroRoute { macro_idx: MACRO_FILTER, target_param: P_L1_F1_CUTOFF, at_zero: 0.4, at_one: 0.4 },
        ];
        let e = engine_with(&routes);
        let p = DEFAULTS; // both macros at their 0.5 defaults
        let mut mp = p;
        e.apply(&p, &mut mp);
        assert_eq!(mp[P_L1_F1_CUTOFF], 0.4, "authored order decides");
    }
}
