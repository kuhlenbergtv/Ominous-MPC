//! Orb + Quadzone — FROZEN INTERFACE (Phase 1 foundation).
//!
//! Owns params 452..=457 (Orb X, Orb Y, Orb Depth, Orb Inertia,
//! Orb Attractor, Orb Attractor Rate). Quadzone layer zones ride the
//! layer strip and stack params (owned by `stack`) plus the "Quad Fader"
//! mod source (owned by `modulation`); this module owns the zone
//! *evaluation*: which layers sound for a given note/velocity/fader.
//!
//! Orb X/Y are also mod-matrix sources 17/18 (MOD_SOURCES in params_gen).

use crate::params_gen::NP;

pub const LAYERS: usize = 4;

/// Keyboard + velocity zone for one layer (Quadzone grid).
#[derive(Copy, Clone, Debug)]
pub struct Zone {
    pub key_lo: u8,
    pub key_hi: u8,
    pub vel_lo: u8,
    pub vel_hi: u8,
    /// crossfade width in semitones / velocity units at each edge
    pub fade: f32,
}

impl Zone {
    pub const FULL: Zone = Zone { key_lo: 0, key_hi: 127, vel_lo: 0, vel_hi: 127, fade: 0.0 };

    /// Layer gain 0..1 for a note under this zone (zone fades included).
    pub fn gain(&self, note: u8, velocity: u8) -> f32 {
        if note < self.key_lo || note > self.key_hi || velocity < self.vel_lo || velocity > self.vel_hi {
            return 0.0;
        }
        1.0 // foundation: hard zone; subsystem child adds edge fades
    }
}

pub struct Orb {
    pub x: f32, // -1..1 (param surface stores 0..1; engine maps)
    pub y: f32,
    pub vel_x: f32,
    pub vel_y: f32,
    pub attractor_phase: f64,
}

impl Orb {
    pub fn new() -> Orb {
        Orb { x: 0.0, y: 0.0, vel_x: 0.0, vel_y: 0.0, attractor_phase: 0.0 }
    }

    /// Clear button: cursor returns to centre (the unmodified patch).
    pub fn clear(&mut self) {
        self.x = 0.0;
        self.y = 0.0;
        self.vel_x = 0.0;
        self.vel_y = 0.0;
    }

    /// Per block: inertia physics + attractor motion. Writes the Orb X/Y
    /// parameter values back through `params` so the matrix and the face
    /// read the same cursor.
    pub fn process_block(&mut self, _params: &mut [f32; NP], _frames: usize, _sample_rate: f32) {
        // Foundation body: cursor holds position.
    }
}

impl Default for Orb {
    fn default() -> Self {
        Self::new()
    }
}

pub struct QuadZone {
    pub layers: [Zone; LAYERS],
    /// fader-zone source value 0..1 (mod wheel / aftertouch / env / LFO /
    /// Orb X, selected as patch state) and the resulting layer gains
    pub fader: f32,
    pub fader_gains: [f32; LAYERS],
}

impl QuadZone {
    pub fn new() -> QuadZone {
        QuadZone { layers: [Zone::FULL; LAYERS], fader: 0.0, fader_gains: [1.0; LAYERS] }
    }

    /// Evaluate all four layer gains for a note: zone gain × fader gain.
    pub fn layer_gains(&self, note: u8, velocity: u8) -> [f32; LAYERS] {
        let mut out = [0.0; LAYERS];
        for (i, z) in self.layers.iter().enumerate() {
            out[i] = z.gain(note, velocity) * self.fader_gains[i];
        }
        out
    }

    /// Per block: follow the fader source and recompute fader gains.
    pub fn process_block(&mut self, _params: &[f32; NP], _fader_value: f32) {
        // Foundation body: fader gains stay at unity.
    }
}

impl Default for QuadZone {
    fn default() -> Self {
        Self::new()
    }
}
