//! Stack / Live — Phase 1 subsystem.
//!
//! Owns params 61..=66, 128..=133, 195..=200, 262..=267 (per Layer ×4
//! strip: Level, Pan, Mute, Solo, Send Verb, Send Delay — evaluated by
//! the engine/quadzone paths) and 529..=559 (4 stack slots ×
//! Level/Pan/Key Lo/Key Hi/Vel Lo/Vel Hi/Fade, the 2-parameter slot
//! patch editor — Stack Slot Select + Stack Patch Step — and Live
//! Slot).
//!
//! Rules frozen from Phase 0 / DESIGN:
//! * Stack-slot PATCH INDICES ARE PATCH STATE, not parameters. They
//!   live in [`StackState::slot_patch`] / [`StackState::slots`] and are
//!   edited only through the slot editor params; they never enter the
//!   parameter surface.
//! * Stack overlaps draw voices from the SAME instance allocator
//!   (32-voice cap) — the engine allocates slot voices with slot =
//!   1..=4 in the shared [`crate::alloc::VoiceAllocator`]; this module
//!   only decides *which* slots a note belongs to and at what gain.
//! * 8 live slots give gapless patch switching: switching the Live
//!   Slot param only moves [`StackState::live_slot`]; sounding voices
//!   are never force-released by a switch — they release under the
//!   allocator's normal policy (released-first steal). The previous
//!   slot is remembered in `standby_slot` so the face can show the
//!   standby side.
//!
//! ## Zone law (per stack slot, params 529 + slot*7)
//!
//! Key/Vel Lo/Hi are int params 0..=127. A Hi of 0 is the surface
//! default and means "open" (127) — the frozen defaults are all-zero,
//! i.e. a full-range zone; a slot with `enabled == false` (patch state)
//! never sounds regardless of its zone. The Fade param (0..1) sets the
//! crossfade width at every zone edge: key fade width = fade × 24
//! semitones, velocity fade width = fade × 64 velocity units; inside
//! the fade the gain ramps linearly 0→1 (and 1→0 at the top edge).
//! Slot gain = Level × key_gain × vel_gain.
//!
//! ## Editor settle law
//!
//! `apply_editor` is called by the engine on *every* set of either
//! editor param, so it applies the Patch Step by CHANGE, never by
//! level (family settle law: one detent = one step): the first
//! observed step value is adopted as the baseline and steps nothing
//! (the frozen default is −1 — a level-triggered editor would eat a
//! patch index on every slot select); a later change of the step
//! param to −1/+1 steps the selected slot's patch by exactly that,
//! clamped to the library, and enables the slot.

use crate::params_gen::{NP, P_LIVE_SLOT, P_STACK_1_LEVEL, P_STACK_PATCH_STEP, P_STACK_SLOT_SELECT};

pub const STACK_SLOTS: usize = 4;
pub const LIVE_SLOTS: usize = 8;
pub const NUM_PATCHES: usize = 1100;
/// params per stack slot in the 529.. block
const SLOT_STRIDE: usize = 7;

#[derive(Copy, Clone, Debug)]
pub struct StackSlot {
    /// PATCH STATE: index into the 1200-patch library. Not a parameter.
    pub patch: usize,
    pub enabled: bool,
}

pub struct StackState {
    pub slots: [StackSlot; STACK_SLOTS],
    /// the live slot currently loaded (0..8)
    pub live_slot: usize,
    /// per-live-slot patch indices — PATCH STATE, not parameters
    pub live_patch: [usize; LIVE_SLOTS],
    /// the stack slot the 2-param editor is pointed at
    pub edit_slot: usize,
    /// live slot that was current before the last switch (standby side)
    pub standby_slot: usize,
    /// number of live-slot switches performed (diagnostics/tests)
    pub live_switches: u64,
    // editor settle state
    step_base: Option<i32>,
}

impl StackState {
    pub fn new() -> StackState {
        StackState {
            slots: [StackSlot { patch: 0, enabled: false }; STACK_SLOTS],
            live_slot: 0,
            live_patch: [0; LIVE_SLOTS],
            edit_slot: 0,
            standby_slot: 0,
            live_switches: 0,
            step_base: None,
        }
    }

    /// Apply the slot-editor params: Stack Slot Select chooses the
    /// slot; a Stack Patch Step CHANGE steps that slot's patch index
    /// by the step value (−1/0/+1), clamped to the library. Called by
    /// the engine when either editor param is set.
    pub fn apply_editor(&mut self, params: &[f32; NP]) {
        self.edit_slot = ((params[P_STACK_SLOT_SELECT] as usize).saturating_sub(1))
            .min(STACK_SLOTS - 1);
        let step = (params[P_STACK_PATCH_STEP] as i32).clamp(-1, 1);
        match self.step_base {
            None => self.step_base = Some(step),
            Some(base) if step != base => {
                if step != 0 {
                    let s = &mut self.slots[self.edit_slot];
                    s.patch = (s.patch as i32 + step).clamp(0, NUM_PATCHES as i32 - 1) as usize;
                    s.enabled = true;
                }
                self.step_base = Some(step);
            }
            _ => {}
        }
    }

    /// Zone gain for one slot (see module docs for the zone law).
    fn slot_gain(params: &[f32; NP], slot: usize, note: u8, velocity: u8) -> f32 {
        let base = P_STACK_1_LEVEL + slot * SLOT_STRIDE;
        let level = params[base];
        let key_lo = params[base + 2] as i32;
        let key_hi_raw = params[base + 3] as i32;
        let vel_lo = params[base + 4] as i32;
        let vel_hi_raw = params[base + 5] as i32;
        let fade = params[base + 6].clamp(0.0, 1.0);
        let key_hi = if key_hi_raw == 0 { 127 } else { key_hi_raw };
        let vel_hi = if vel_hi_raw == 0 { 127 } else { vel_hi_raw };
        let n = note as i32;
        let v = velocity as i32;
        if n < key_lo || n > key_hi || v < vel_lo || v > vel_hi {
            return 0.0;
        }
        let key_fade = (fade * 24.0) as i32;
        let vel_fade = (fade * 64.0) as i32;
        let mut g = level;
        if key_fade > 0 {
            if n - key_lo < key_fade {
                g *= (n - key_lo + 1) as f32 / (key_fade + 1) as f32;
            }
            if key_hi - n < key_fade {
                g *= (key_hi - n + 1) as f32 / (key_fade + 1) as f32;
            }
        }
        if vel_fade > 0 {
            if v - vel_lo < vel_fade {
                g *= (v - vel_lo + 1) as f32 / (vel_fade + 1) as f32;
            }
            if vel_hi - v < vel_fade {
                g *= (vel_hi - v + 1) as f32 / (vel_fade + 1) as f32;
            }
        }
        g.clamp(0.0, 1.0)
    }

    /// Which stack slots sound for a note (key/velocity zones from the
    /// slot strip params), as (slot index 1..=4, gain) pairs. Slot 0 —
    /// the patch itself — always sounds and is not returned here.
    /// Disabled slots return (0, 0.0).
    pub fn slots_for_note(
        &self,
        params: &[f32; NP],
        note: u8,
        velocity: u8,
    ) -> [(u8, f32); STACK_SLOTS] {
        let mut out = [(0u8, 0.0f32); STACK_SLOTS];
        for (i, s) in self.slots.iter().enumerate() {
            if !s.enabled {
                continue;
            }
            let g = Self::slot_gain(params, i, note, velocity);
            if g > 0.0 {
                out[i] = ((i + 1) as u8, g);
            }
        }
        out
    }

    /// Per block housekeeping: live-slot switching. A switch moves
    /// only the slot indices — no voice is touched here, so sounding
    /// voices keep sounding (gapless) and release under allocator
    /// policy alone.
    pub fn process_block(&mut self, params: &[f32; NP], _frames: usize) {
        let want = ((params[P_LIVE_SLOT] as usize).saturating_sub(1)).min(LIVE_SLOTS - 1);
        if want != self.live_slot {
            self.standby_slot = self.live_slot;
            self.live_slot = want;
            self.live_switches += 1;
        }
    }

    /// The patch index the live side is currently on (patch state).
    pub fn live_patch_now(&self) -> usize {
        self.live_patch[self.live_slot]
    }
}

impl Default for StackState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alloc::{VoiceAllocator, VoiceState};
    use crate::params_gen::DEFAULTS;

    fn params() -> [f32; NP] {
        DEFAULTS
    }

    /// set a slot's zone: slot is 0-based; hi=0 keeps the open default
    fn set_zone(p: &mut [f32; NP], slot: usize, level: f32, klo: f32, khi: f32, vlo: f32, vhi: f32, fade: f32) {
        let b = P_STACK_1_LEVEL + slot * SLOT_STRIDE;
        p[b] = level;
        p[b + 2] = klo;
        p[b + 3] = khi;
        p[b + 4] = vlo;
        p[b + 5] = vhi;
        p[b + 6] = fade;
    }

    #[test]
    fn zone_mapping_note_to_slots() {
        let mut p = params();
        let mut st = StackState::new();
        // slot 1: low split 0..59, slot 2: high split 60..127, slot 3 disabled
        st.slots[0].enabled = true;
        st.slots[1].enabled = true;
        set_zone(&mut p, 0, 1.0, 0.0, 59.0, 0.0, 0.0, 0.0);
        set_zone(&mut p, 1, 0.8, 60.0, 127.0, 0.0, 0.0, 0.0);
        let low = st.slots_for_note(&p, 40, 100);
        assert_eq!(low[0], (1, 1.0));
        assert_eq!(low[1], (0, 0.0));
        let high = st.slots_for_note(&p, 90, 100);
        assert_eq!(high[0], (0, 0.0));
        assert_eq!(high[1], (2, 0.8));
        // velocity zone: slot 2 only above velocity 80
        set_zone(&mut p, 1, 0.8, 60.0, 127.0, 81.0, 0.0, 0.0);
        assert_eq!(st.slots_for_note(&p, 90, 40)[1], (0, 0.0));
        assert_eq!(st.slots_for_note(&p, 90, 100)[1], (2, 0.8));
        // default all-zero zone = full range (Hi 0 is open)
        let mut p2 = params();
        set_zone(&mut p2, 0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        assert_eq!(st.slots_for_note(&p2, 127, 127)[0], (1, 1.0));
        assert_eq!(st.slots_for_note(&p2, 0, 1)[0], (1, 1.0));
    }

    #[test]
    fn fade_curves_ramp_at_zone_edges() {
        let mut p = params();
        let mut st = StackState::new();
        st.slots[0].enabled = true;
        // fade 0.5 -> key fade width 12 semitones, zone 24..96.
        // Velocity 64 sits mid-range, outside the velocity fades
        // (width 32 at both 0 and the open 127 top), so this isolates
        // the key curve.
        set_zone(&mut p, 0, 1.0, 24.0, 96.0, 0.0, 0.0, 0.5);
        let g = |n: u8| st.slots_for_note(&p, n, 64)[0].1;
        assert_eq!(g(23), 0.0, "outside zone");
        assert!(g(24) > 0.0 && g(24) < 0.2, "fade-in starts small: {}", g(24));
        assert!(g(30) > g(24) && g(30) < 1.0, "ramping");
        assert_eq!(g(60), 1.0, "full gain mid-zone");
        assert!(g(95) < 1.0 && g(95) > 0.0, "fade-out at top edge");
        assert_eq!(g(97), 0.0);
        // symmetric-ish edges
        assert!((g(24) - g(96)).abs() < 0.01, "edges mirror: {} vs {}", g(24), g(96));
    }

    #[test]
    fn editor_settle_law_steps_once_per_detent() {
        let mut p = params();
        let mut st = StackState::new();
        // surface default step is -1: adopting the baseline must not step
        st.apply_editor(&p);
        assert_eq!(st.slots[0].patch, 0);
        assert!(!st.slots[0].enabled);
        // one detent to +1: exactly +1, and re-applying the same level
        // (the engine calls apply_editor on slot-select sets too) does
        // not step again
        p[P_STACK_PATCH_STEP] = 1.0;
        st.apply_editor(&p);
        assert_eq!(st.slots[0].patch, 1);
        assert!(st.slots[0].enabled);
        st.apply_editor(&p);
        assert_eq!(st.slots[0].patch, 1);
        // back through 0 to -1 steps down once; clamped at 0
        p[P_STACK_PATCH_STEP] = 0.0;
        st.apply_editor(&p);
        p[P_STACK_PATCH_STEP] = -1.0;
        st.apply_editor(&p);
        assert_eq!(st.slots[0].patch, 0);
        p[P_STACK_PATCH_STEP] = 0.0;
        st.apply_editor(&p);
        p[P_STACK_PATCH_STEP] = -1.0;
        st.apply_editor(&p);
        assert_eq!(st.slots[0].patch, 0, "clamped to the library floor");
        // selecting another slot routes later steps there
        p[P_STACK_SLOT_SELECT] = 3.0;
        p[P_STACK_PATCH_STEP] = 0.0;
        st.apply_editor(&p);
        p[P_STACK_PATCH_STEP] = 1.0;
        st.apply_editor(&p);
        assert_eq!(st.edit_slot, 2);
        assert_eq!(st.slots[2].patch, 1);
        assert_eq!(st.slots[0].patch, 0);
    }

    #[test]
    fn live_slot_switch_keeps_sounding_voices() {
        let mut p = params();
        let mut st = StackState::new();
        st.live_patch = [10, 20, 30, 40, 50, 60, 70, 80];
        // voices sounding through the shared allocator (the engine's pool)
        let mut alloc = VoiceAllocator::new();
        let v0 = alloc.note_on(60, 100, 0, false);
        let v1 = alloc.note_on(64, 100, 1, false);
        assert_eq!(alloc.active_count(), 2);
        // switch live slot 1 -> 5 and run housekeeping blocks
        p[P_LIVE_SLOT] = 5.0;
        for _ in 0..10 {
            st.process_block(&p, 128);
        }
        assert_eq!(st.live_slot, 4);
        assert_eq!(st.standby_slot, 0);
        assert_eq!(st.live_switches, 1, "one switch, not one per block");
        assert_eq!(st.live_patch_now(), 50);
        // nothing was force-released: both voices still Held in the pool
        assert_eq!(alloc.active_count(), 2);
        assert_eq!(alloc.voice(v0).state, VoiceState::Held);
        assert_eq!(alloc.voice(v1).state, VoiceState::Held);
        // stack overlaps still draw from the same capped pool
        for n in 0..40u8 {
            alloc.note_on(n, 90, 2, false);
        }
        assert_eq!(alloc.active_count(), 32, "instance cap includes stack overlaps");
    }
}
