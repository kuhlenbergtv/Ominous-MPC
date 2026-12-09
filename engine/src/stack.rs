//! Stack / Live + layer strip — FROZEN INTERFACE (Phase 1 foundation).
//!
//! Owns params 61..=66, 128..=133, 195..=200, 262..=267 (per Layer ×4
//! strip: Level, Pan, Mute, Solo, Send Verb, Send Delay), 529..=559
//! (4 stack slots × Level/Pan/Key Lo/Key Hi/Vel Lo/Vel Hi/Fade, the
//! 2-parameter slot patch editor — Stack Slot Select + Stack Patch
//! Step — and Live Slot).
//!
//! Rules frozen from Phase 0 / DESIGN:
//! * Stack-slot PATCH INDICES ARE PATCH STATE, not parameters. They live
//!   in [`StackState::slot_patch`] and are edited only through the slot
//!   editor params; they never enter the parameter surface.
//! * Stack overlaps draw voices from the SAME instance allocator
//!   (32-voice cap, PHASE0.md §3) — slot voices are allocated with
//!   slot = 1..=4 in the shared [`crate::alloc::VoiceAllocator`].
//! * 8 live slots give gapless patch switching: a switch loads the new
//!   patch into the standby side while sounding voices release.

use crate::params_gen::NP;

pub const STACK_SLOTS: usize = 4;
pub const LIVE_SLOTS: usize = 8;
pub const NUM_PATCHES: usize = 1200;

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
}

impl StackState {
    pub fn new() -> StackState {
        StackState {
            slots: [StackSlot { patch: 0, enabled: false }; STACK_SLOTS],
            live_slot: 0,
            live_patch: [0; LIVE_SLOTS],
            edit_slot: 0,
        }
    }

    /// Apply the slot-editor params: Stack Slot Select chooses the slot;
    /// a Stack Patch Step change steps that slot's patch index by the
    /// step value (−1/0/+1), clamped to the library. Called by the
    /// engine when either editor param is set.
    pub fn apply_editor(&mut self, params: &[f32; NP]) {
        self.edit_slot = ((params[crate::params_gen::P_STACK_SLOT_SELECT] as usize)
            .saturating_sub(1))
        .min(STACK_SLOTS - 1);
        let step = params[crate::params_gen::P_STACK_PATCH_STEP] as i32;
        if step != 0 {
            let s = &mut self.slots[self.edit_slot];
            s.patch = (s.patch as i32 + step).clamp(0, NUM_PATCHES as i32 - 1) as usize;
            s.enabled = true;
        }
    }

    /// Which stack slots sound for a note (key/velocity zones from the
    /// slot strip params), as (slot index 1..=4, gain) pairs. Slot 0 —
    /// the patch itself — always sounds and is not returned here.
    pub fn slots_for_note(
        &self,
        _params: &[f32; NP],
        _note: u8,
        _velocity: u8,
    ) -> [(u8, f32); STACK_SLOTS] {
        [(0, 0.0); STACK_SLOTS] // foundation: no stack slots enabled by default
    }

    /// Per block housekeeping: live-slot switching and stack fades.
    pub fn process_block(&mut self, _params: &[f32; NP], _frames: usize) {
        self.live_slot = ((params_live_slot(_params)) as usize).min(LIVE_SLOTS - 1);
    }
}

fn params_live_slot(params: &[f32; NP]) -> u8 {
    (params[crate::params_gen::P_LIVE_SLOT] as u8).saturating_sub(1)
}

impl Default for StackState {
    fn default() -> Self {
        Self::new()
    }
}
