//! Arpeggiator — FROZEN INTERFACE (Phase 1 foundation).
//!
//! Owns params 464..=474 (Arp On, Mode, Rate, Octaves, Swing, Gate,
//! Step Select, Step Vel, Step Len, Step Transpose, Step Tie).
//!
//! 32 steps; per-step velocity/length/transpose/tie live in the step
//! editor params above (the selected step is edited through them) with
//! the full step table held as patch state. Host-tempo locked; the
//! engine feeds song position through `song_pos`. Arp note events are
//! emitted into the SAME instance voice allocator as played notes —
//! the 32-voice cap governs arp voices too.

use crate::params_gen::NP;

pub const STEPS: usize = 32;

#[derive(Copy, Clone, Debug)]
pub struct Step {
    pub velocity: f32,    // 0..1
    pub length: f32,      // 0..1 of the step
    pub transpose: i8,    // semitones
    pub tie: bool,
}

impl Step {
    pub const DEFAULT: Step = Step { velocity: 0.8, length: 0.8, transpose: 0, tie: false };
}

/// A note event the arp asks the engine to sound/release this block.
#[derive(Copy, Clone, Debug)]
pub enum ArpEvent {
    NoteOn { note: u8, velocity: u8 },
    NoteOff { note: u8 },
}

pub struct Arp {
    pub steps: [Step; STEPS],
    pub held: [u8; 32], // held notes, as-played order
    pub held_count: usize,
    pub current_step: usize,
    pub step_phase: f64, // beats within the current step
}

impl Arp {
    pub fn new() -> Arp {
        Arp {
            steps: [Step::DEFAULT; STEPS],
            held: [0; 32],
            held_count: 0,
            current_step: 0,
            step_phase: 0.0,
        }
    }

    pub fn note_on(&mut self, note: u8) {
        if self.held_count < 32 && !self.held[..self.held_count].contains(&note) {
            self.held[self.held_count] = note;
            self.held_count += 1;
        }
    }

    pub fn note_off(&mut self, note: u8) {
        if let Some(pos) = self.held[..self.held_count].iter().position(|&n| n == note) {
            self.held.copy_within(pos + 1..self.held_count, pos);
            self.held_count -= 1;
        }
    }

    pub fn all_notes_off(&mut self) {
        self.held_count = 0;
    }

    /// Per block: advance against the host song position and push any
    /// due events into `events` (cleared by the caller each block).
    /// Returns false when the arp is off (engine passes notes through).
    pub fn process_block(
        &mut self,
        _params: &[f32; NP],
        _ppq: f64,
        _bpm: f32,
        _playing: bool,
        _frames: usize,
        _events: &mut Vec<ArpEvent>,
    ) -> bool {
        false // foundation: arp off in the render path until the subsystem lands
    }
}

impl Default for Arp {
    fn default() -> Self {
        Self::new()
    }
}
