//! Oscillators — FROZEN INTERFACE (Phase 1 foundation).
//!
//! Owns params 0..=40, 67..=107, 134..=174, 201..=241 (164): per Layer
//! (×4) Osc Mode, Wavetable, WT Position, Soundsource, Coarse/Fine Tune,
//! Osc Level, the granular set, FM/Ring/Waveshape/Timbre/Freq Shift,
//! Unison (Voices/Detune/Mix/Phase Scatter), Harmonia (On + 4× Interval/
//! Level/Detune), Glide (Time/Curve) and Bend Up/Down.
//!
//! Subsystem children fill ONLY this file. Signatures are frozen; the
//! foundation bodies render silence. Grain *scheduling* is not here:
//! grains are granted by [`crate::alloc::GrainAllocator`] and this module
//! receives the per-voice grant in [`VoiceOsc::render`].

use crate::params_gen::NP;

pub const LAYERS: usize = 4;
pub const MAX_UNISON_VOICES: usize = 8;
pub const HARMONIA_OSCS: usize = 4;
pub const WAVETABLE_COUNT: usize = 220;
pub const SOUNDSOURCE_COUNT: usize = 140;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum OscMode {
    Wavetable,
    Sample,
    Granular,
    Synth,
}

impl OscMode {
    pub fn from_index(i: usize) -> OscMode {
        match i {
            1 => OscMode::Sample,
            2 => OscMode::Granular,
            3 => OscMode::Synth,
            _ => OscMode::Wavetable,
        }
    }
}

/// Per-voice, per-layer render context handed down by the engine.
#[derive(Copy, Clone, Debug)]
pub struct VoiceCtx {
    pub sample_rate: f32,
    pub note: u8,
    pub velocity: f32, // 0..1
    /// grains granted to this voice this block by the grain allocator
    /// (0 for non-granular layers)
    pub grain_grant: u32,
    /// drift amount for this voice (from the drift source, 0..1)
    pub drift: f32,
}

/// One layer's oscillator state for one voice. Covers all four engine
/// kinds plus Harmonia adds, unison, FM/ring/waveshape, the per-layer
/// frequency shifter and drift; the active kind follows Osc Mode.
pub struct LayerOsc {
    // wavetable
    pub wt_phase: f64,
    pub wt_position_smooth: f32,
    // sample / granular
    pub sample_pos: f64,
    pub grain_seed: u32,
    // synth (FM / ring / waveshape)
    pub carrier_phase: f64,
    pub mod_phase: f64,
    // unison / harmonia phases
    pub unison_phase: [f64; MAX_UNISON_VOICES],
    pub harmonia_phase: [f64; HARMONIA_OSCS],
    // glide + drift
    pub glide_pitch: f32, // current pitch in semitones (glide state)
    pub drift_state: f32,
}

impl LayerOsc {
    pub fn new(seed: u32) -> LayerOsc {
        LayerOsc {
            wt_phase: 0.0,
            wt_position_smooth: 0.0,
            sample_pos: 0.0,
            grain_seed: seed,
            carrier_phase: 0.0,
            mod_phase: 0.0,
            unison_phase: [0.0; MAX_UNISON_VOICES],
            harmonia_phase: [0.0; HARMONIA_OSCS],
            glide_pitch: 0.0,
            drift_state: 0.0,
        }
    }

    pub fn reset(&mut self, note: u8) {
        self.wt_phase = 0.0;
        self.sample_pos = 0.0;
        self.carrier_phase = 0.0;
        self.mod_phase = 0.0;
        self.unison_phase = [0.0; MAX_UNISON_VOICES];
        self.harmonia_phase = [0.0; HARMONIA_OSCS];
        self.glide_pitch = note as f32;
    }

    /// The layer's oscillator mode under the current params.
    pub fn mode(params: &[f32; NP], layer: usize) -> OscMode {
        OscMode::from_index(params[crate::params_gen::P_L1_OSC_MODE + layer * 67] as usize)
    }

    /// True when this layer contributes granular voices to the pool
    /// (Osc Mode == Granular, or Sample mode with Granular On).
    pub fn layer_is_granular(params: &[f32; NP], layer: usize) -> bool {
        let base = layer * 67;
        let mode = Self::mode(params, layer);
        mode == OscMode::Granular
            || (mode == OscMode::Sample
                && params[crate::params_gen::P_L1_GRANULAR_ON + base] > 0.5)
    }

    /// Render this layer's oscillator output (mono) into `out`.
    /// Foundation body: silence. The subsystem child implements the
    /// wavetable / sample / granular / FM-ring-waveshape engines,
    /// Harmonia adds, unison, frequency shift and drift here.
    pub fn render(
        &mut self,
        _params: &[f32; NP],
        _layer: usize,
        _ctx: &VoiceCtx,
        out: &mut [f32],
    ) {
        for s in out.iter_mut() {
            *s = 0.0;
        }
    }
}
