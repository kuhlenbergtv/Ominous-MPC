//! Envelopes, LFOs and the mod matrix — FROZEN INTERFACE (Phase 1 foundation).
//!
//! Owns params 52..=60, 119..=127, 186..=194, 253..=261 (per Layer ×4:
//! Amp Env A/D/S/R + Vel Amt, Filter Env A/D/S/R) and 268..=451 (shared:
//! 4 Mod Envelopes ×7, 6 LFOs ×6, the 24-slot mod matrix ×5).
//!
//! Model (DESIGN.md §4): sources are evaluated PER BLOCK; the matrix is
//! applied as offset sums on target parameters; per-slot smoothing is a
//! one-pole on the offset. Source indices follow the MOD_SOURCES name
//! list (40) and targets the MOD_TARGETS list (150) in params_gen.

use crate::params_gen::NP;

pub const MOD_ENV_COUNT: usize = 4;
pub const LFO_COUNT: usize = 6;
pub const MATRIX_SLOTS: usize = 24;
pub const SOURCE_COUNT: usize = 40;
pub const TARGET_COUNT: usize = 150;

/// Multipoint-capable envelope state for one voice (Amp / Filter per
/// layer, Mod Envelopes shared per voice). The graphic editor (ENV tab)
/// edits breakpoint sets stored as patch state, not parameters.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum EnvStage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

pub struct Envelope {
    pub stage: EnvStage,
    pub value: f32,
    pub level_at_release: f32,
}

impl Envelope {
    pub fn new() -> Envelope {
        Envelope { stage: EnvStage::Idle, value: 0.0, level_at_release: 0.0 }
    }

    pub fn trigger(&mut self) {
        self.stage = EnvStage::Attack;
    }

    pub fn release(&mut self) {
        self.level_at_release = self.value;
        self.stage = EnvStage::Release;
    }

    /// Advance one sample. `a/d/s/r` are the ADSR params in real units
    /// (seconds / level) already mapped from the normalised surface by
    /// the caller; `chaos` (Mod Envelopes only) is 0..1.
    pub fn process(&mut self, _a: f32, _d: f32, _s: f32, _r: f32, _chaos: f32, _inv_sr: f32) -> f32 {
        self.value // foundation: holds; subsystem child implements stages
    }

    pub fn is_idle(&self) -> bool {
        self.stage == EnvStage::Idle
    }
}

impl Default for Envelope {
    fn default() -> Self {
        Self::new()
    }
}

pub struct Lfo {
    pub phase: f64,
    pub fade_gain: f32,
    pub delay_left: u32,
    pub value: f32,
}

impl Lfo {
    pub fn new() -> Lfo {
        Lfo { phase: 0.0, fade_gain: 0.0, delay_left: 0, value: 0.0 }
    }

    pub fn reset(&mut self) {
        self.phase = 0.0;
        self.fade_gain = 0.0;
        self.value = 0.0;
    }

    /// Evaluate one block: returns the LFO's value at block start and
    /// advances phase by `frames`. Shape/rate/sync come from params.
    pub fn process_block(
        &mut self,
        _params: &[f32; NP],
        _lfo: usize,
        _sample_rate: f32,
        _frames: usize,
        _bpm: f32,
    ) -> f32 {
        self.value
    }
}

impl Default for Lfo {
    fn default() -> Self {
        Self::new()
    }
}

/// Per-voice modulation state: the layer envelopes + shared mod
/// envelopes and LFOs as this voice hears them, and the matrix offsets.
pub struct VoiceMod {
    pub amp_env: Envelope,
    pub filt_env: Envelope,
    pub mod_envs: [Envelope; MOD_ENV_COUNT],
    /// smoothed matrix offsets, one per target index
    pub offsets: [f32; TARGET_COUNT],
}

impl VoiceMod {
    pub fn new() -> VoiceMod {
        VoiceMod {
            amp_env: Envelope::new(),
            filt_env: Envelope::new(),
            mod_envs: [Envelope::new(), Envelope::new(), Envelope::new(), Envelope::new()],
            offsets: [0.0; TARGET_COUNT],
        }
    }

    pub fn note_on(&mut self) {
        self.amp_env.trigger();
        self.filt_env.trigger();
        for e in self.mod_envs.iter_mut() {
            e.trigger();
        }
    }

    pub fn note_off(&mut self) {
        self.amp_env.release();
        self.filt_env.release();
        for e in self.mod_envs.iter_mut() {
            e.release();
        }
    }
}

impl Default for VoiceMod {
    fn default() -> Self {
        Self::new()
    }
}

/// Patch-shared modulation engine: LFO bank + matrix evaluation.
pub struct ModEngine {
    pub lfos: [Lfo; LFO_COUNT],
    /// source values for the current block, indexed by MOD_SOURCES
    pub sources: [f32; SOURCE_COUNT],
}

impl ModEngine {
    pub fn new() -> ModEngine {
        ModEngine {
            lfos: [Lfo::new(), Lfo::new(), Lfo::new(), Lfo::new(), Lfo::new(), Lfo::new()],
            sources: [0.0; SOURCE_COUNT],
        }
    }

    /// Per block: evaluate shared sources (LFOs, orb, macros, wheel,
    /// pressure…) into `sources`, then sum the 24 matrix slots into each
    /// active voice's smoothed target offsets.
    pub fn process_block(
        &mut self,
        _params: &[f32; NP],
        _sample_rate: f32,
        _frames: usize,
        _bpm: f32,
    ) {
        // Foundation body: sources stay at zero. The subsystem child
        // evaluates LFOs and global sources here.
    }

    /// Apply the matrix to one voice: offset sums + per-slot one-pole
    /// smoothing, written into `voice.offsets`.
    pub fn apply_matrix(&self, _params: &[f32; NP], _voice: &mut VoiceMod, _frames: usize) {
        // Foundation body: offsets stay at zero.
    }
}

impl Default for ModEngine {
    fn default() -> Self {
        Self::new()
    }
}
