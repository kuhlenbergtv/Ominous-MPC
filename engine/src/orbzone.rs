//! Orb + Quadzone — Phase 1 subsystem.
//!
//! Owns the Orb params and the 482 Quadzone editor (Quad Select +
//! Key/Vel Lo/Hi, Fade, Fader Lo/Hi, plus the patch-global Fader
//! Source). All four layer zones are patch state in
//! [`QuadZone::layers`], edited one at a time (lib.rs owns the editor
//! settle law and state section), plus the Fader zone: one selected
//! continuous source (Off / Mod Wheel / Aftertouch / Orb X / Orb Y /
//! Breath / Pedal) sounding each layer inside its own fader range,
//! also exposed to the matrix as the "Quad Fader" source.
//!
//! Orb X/Y are also mod-matrix sources 17/18 (MOD_SOURCES in
//! params_gen).
//!
//! ## Orb physics
//!
//! The cursor is a damped spring in −1..=1 space. Its target is the
//! Orb X/Y param pair mapped to −1..=1 (the face/Q-Links write the
//! params; this module owns the cursor). Per block:
//!
//! * stiffness `k = 90 − 70·inertia` (inertia 0 = stiff/fast,
//!   1 = loose/slow),
//! * damping `ζ = 1.05 − 0.75·inertia` (low inertia ≈ critically
//!   damped, settles without overshoot; high inertia is underdamped —
//!   the cursor glides and rings briefly, which is the point of the
//!   control),
//! * semi-implicit Euler integration at block rate, position clamped
//!   to the unit square (velocity zeroed on the wall).
//!
//! With the Attractor on, the target leaves the params and orbits:
//! `target = 0.75·(cos θ, sin θ)`, `θ` advancing at
//! `0.05 + 1.95·rate` Hz — the cursor chases the orbit with the same
//! spring, so it settles onto a circular path. Clear returns the
//! cursor to centre (the unmodified patch), zeroes velocity and
//! resets the attractor phase. Every block the cursor is written back
//! into the modulated param array (`params[ORB_X/Y] = (c+1)/2`) so the
//! matrix and the face read the same cursor the physics holds.
//!
//! ## QuadZone gains
//!
//! [`Zone::gain`] is 0 outside the key/velocity rectangle and ramps
//! linearly across `fade` semitones / velocity units inside each edge
//! (the editor's Fade 0..1 maps to 0..=[`QUAD_FADE_MAX`] semitones).
//! The Fader zone is per-layer ranges, the real Quadzone shape: a
//! layer sounds at unity inside its Fader Lo..Hi, 0 outside, ramping
//! across the same Fade width (proportionally, fade/127 of travel) at
//! interior edges — overlapping ranges with fade are how a crossfade
//! is authored, and disjoint or stacked ranges are equally legal.
//! Defaults are full key/velocity, fader 0..1, source Off: unity
//! everywhere, and even switching a source on changes nothing until
//! ranges are narrowed. Source Off always means unity.

use crate::params_gen::{
    NP, P_ORB_ATTRACTOR, P_ORB_ATTRACTOR_RATE, P_ORB_INERTIA, P_ORB_X, P_ORB_Y,
    P_QUAD_FADER_SOURCE,
};

/// Editor Fade 1.0 = this many semitones / velocity units.
pub const QUAD_FADE_MAX: f32 = 24.0;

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
    /// fader travel this layer sounds in, 0..1 (editor units)
    pub fader_lo: f32,
    pub fader_hi: f32,
}

impl Zone {
    pub const FULL: Zone = Zone {
        key_lo: 0, key_hi: 127, vel_lo: 0, vel_hi: 127, fade: 0.0,
        fader_lo: 0.0, fader_hi: 1.0,
    };

    /// Layer gain 0..1 for a note under this zone (zone fades included).
    pub fn gain(&self, note: u8, velocity: u8) -> f32 {
        if note < self.key_lo || note > self.key_hi || velocity < self.vel_lo || velocity > self.vel_hi {
            return 0.0;
        }
        let mut g = 1.0f32;
        if self.fade > 0.0 {
            let f = self.fade;
            let n = note as f32;
            let v = velocity as f32;
            if n - (self.key_lo as f32) < f {
                g *= ((n - self.key_lo as f32 + 1.0) / (f + 1.0)).min(1.0);
            }
            if self.key_hi as f32 - n < f {
                g *= ((self.key_hi as f32 - n + 1.0) / (f + 1.0)).min(1.0);
            }
            if v - (self.vel_lo as f32) < f {
                g *= ((v - self.vel_lo as f32 + 1.0) / (f + 1.0)).min(1.0);
            }
            if self.vel_hi as f32 - v < f {
                g *= ((self.vel_hi as f32 - v + 1.0) / (f + 1.0)).min(1.0);
            }
        }
        g.clamp(0.0, 1.0)
    }

    /// Layer gain 0..1 for a fader value under this layer's range.
    /// Lo/Hi are read as a range whichever way they were dialled;
    /// edges at the ends of travel never fade (a 0..1 layer is unity
    /// at both extremes whatever Fade says).
    pub fn fader_gain(&self, fader: f32) -> f32 {
        let f = fader.clamp(0.0, 1.0);
        let lo = self.fader_lo.min(self.fader_hi).clamp(0.0, 1.0);
        let hi = self.fader_lo.max(self.fader_hi).clamp(0.0, 1.0);
        if f < lo || f > hi {
            return 0.0;
        }
        let w = (self.fade / 127.0).max(0.0);
        let mut g = 1.0f32;
        if w > 0.0 && lo > 0.0 && f - lo < w {
            g *= (f - lo) / w;
        }
        if w > 0.0 && hi < 1.0 && hi - f < w {
            g *= (hi - f) / w;
        }
        g.clamp(0.0, 1.0)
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
        self.attractor_phase = 0.0;
    }

    /// Per block: inertia physics + attractor motion. Writes the Orb X/Y
    /// parameter values back through `params` so the matrix and the face
    /// read the same cursor.
    pub fn process_block(&mut self, params: &mut [f32; NP], frames: usize, sample_rate: f32) {
        let sr = if sample_rate > 0.0 { sample_rate } else { 44100.0 };
        let dt = (frames as f32 / sr).max(1e-5);
        let inertia = params[P_ORB_INERTIA].clamp(0.0, 1.0);

        // target: params, or the attractor orbit when it is on
        let (tx, ty) = if params[P_ORB_ATTRACTOR] > 0.5 {
            let rate_hz = 0.05 + 1.95 * params[P_ORB_ATTRACTOR_RATE].clamp(0.0, 1.0);
            self.attractor_phase += dt as f64 * rate_hz as f64 * std::f64::consts::TAU;
            let th = self.attractor_phase;
            ((th.cos() * 0.75) as f32, (th.sin() * 0.75) as f32)
        } else {
            (
                params[P_ORB_X].clamp(0.0, 1.0) * 2.0 - 1.0,
                params[P_ORB_Y].clamp(0.0, 1.0) * 2.0 - 1.0,
            )
        };

        let k = 90.0 - 70.0 * inertia; // stiffness
        let zeta = 1.05 - 0.75 * inertia; // damping ratio
        let c = 2.0 * zeta * k.sqrt(); // damping coefficient
        // substep for stability at block rate with the stiffest spring
        let sub = 4;
        let h = dt / sub as f32;
        for _ in 0..sub {
            self.vel_x += (k * (tx - self.x) - c * self.vel_x) * h;
            self.vel_y += (k * (ty - self.y) - c * self.vel_y) * h;
            self.x += self.vel_x * h;
            self.y += self.vel_y * h;
            if self.x.abs() > 1.0 {
                self.x = self.x.clamp(-1.0, 1.0);
                self.vel_x = 0.0;
            }
            if self.y.abs() > 1.0 {
                self.y = self.y.clamp(-1.0, 1.0);
                self.vel_y = 0.0;
            }
        }

        // write the cursor back: matrix sources + face read these
        params[P_ORB_X] = self.x * 0.5 + 0.5;
        params[P_ORB_Y] = self.y * 0.5 + 0.5;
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
    /// a fader source is selected (mirrored from the param per block)
    pub fader_enabled: bool,
}

impl QuadZone {
    pub fn new() -> QuadZone {
        QuadZone {
            layers: [Zone::FULL; LAYERS],
            fader: 0.0,
            fader_gains: [1.0; LAYERS],
            fader_enabled: false,
        }
    }

    /// Evaluate all four layer gains for a note: zone gain × fader gain.
    pub fn layer_gains(&self, note: u8, velocity: u8) -> [f32; LAYERS] {
        let mut out = [0.0; LAYERS];
        for (i, z) in self.layers.iter().enumerate() {
            out[i] = z.gain(note, velocity) * self.fader_gains[i];
        }
        out
    }

    /// Per block: follow the selected fader source (lib.rs resolves
    /// the source param to a value) and recompute range gains.
    /// Source Off keeps unity gains whatever is fed.
    pub fn process_block(&mut self, params: &[f32; NP], fader_value: f32) {
        self.fader = fader_value.clamp(0.0, 1.0);
        self.fader_enabled = params[P_QUAD_FADER_SOURCE] > 0.5;
        if self.fader_enabled {
            for (g, z) in self.fader_gains.iter_mut().zip(self.layers.iter()) {
                *g = z.fader_gain(self.fader);
            }
        } else {
            self.fader_gains = [1.0; LAYERS];
        }
    }
}

impl Default for QuadZone {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params_gen::DEFAULTS;

    /// Mimics the engine's call pattern (lib.rs): every block the
    /// modulated array is a fresh copy of the base params, the orb
    /// physics runs on it and writes the cursor back into that copy.
    /// Returns the last block's written-back array.
    fn run_orb(orb: &mut Orb, base: &[f32; NP], blocks: usize) -> [f32; NP] {
        let mut mp = *base;
        for _ in 0..blocks {
            mp = *base;
            orb.process_block(&mut mp, 128, 44100.0);
        }
        mp
    }

    #[test]
    fn orb_converges_to_target_and_writes_back() {
        let mut p = DEFAULTS;
        p[P_ORB_X] = 1.0; // target +1
        p[P_ORB_Y] = 0.0; // target -1
        p[P_ORB_INERTIA] = 0.0; // stiff, ~critically damped
        let mut orb = Orb::new();
        let mp = run_orb(&mut orb, &p, 400);
        assert!((orb.x - 1.0).abs() < 0.01, "x converged: {}", orb.x);
        assert!((orb.y + 1.0).abs() < 0.01, "y converged: {}", orb.y);
        // written back into the modulated array in 0..1 surface units
        assert!((mp[P_ORB_X] - 1.0).abs() < 0.005);
        assert!(mp[P_ORB_Y] < 0.005);
    }

    #[test]
    fn orb_inertia_glides_and_overshoots() {
        // low inertia: monotonic approach, no overshoot
        let mut p = DEFAULTS;
        p[P_ORB_X] = 1.0;
        p[P_ORB_INERTIA] = 0.0;
        let mut stiff = Orb::new();
        let mut prev = 0.0f32;
        for _ in 0..100 {
            let mut mp = p;
            stiff.process_block(&mut mp, 128, 44100.0);
            assert!(stiff.x >= prev - 1e-6, "monotonic");
            assert!(stiff.x <= 1.0, "no overshoot at low inertia");
            prev = stiff.x;
        }
        // high inertia: slower to arrive, and it rings past the target
        let mut p2 = DEFAULTS;
        p2[P_ORB_X] = 0.75; // target +0.5
        p2[P_ORB_INERTIA] = 1.0;
        let mut loose = Orb::new();
        let mut overshot = false;
        let mut early = 0.0f32;
        for b in 0..1400 {
            let mut mp = p2;
            loose.process_block(&mut mp, 128, 44100.0);
            if b == 10 {
                early = loose.x;
            }
            if loose.x > 0.5 {
                overshot = true;
            }
        }
        assert!(early < 0.5, "high inertia lags: {} at block 10", early);
        assert!(overshot, "underdamped cursor overshoots the target");
        assert!((loose.x - 0.5).abs() < 0.02, "and still settles: {}", loose.x);
    }

    #[test]
    fn orb_attractor_orbits_and_clear_resets() {
        let mut p = DEFAULTS;
        p[P_ORB_ATTRACTOR] = 1.0;
        p[P_ORB_ATTRACTOR_RATE] = 0.5;
        p[P_ORB_INERTIA] = 0.2;
        let mut orb = Orb::new();
        // run ~2 seconds of blocks; the cursor should be riding the
        // orbit: radius near 0.75 and the angle keeps moving
        run_orb(&mut orb, &p, 700);
        let r = (orb.x * orb.x + orb.y * orb.y).sqrt();
        assert!(r > 0.5 && r < 0.95, "cursor on the orbit, r={}", r);
        let (x1, y1) = (orb.x, orb.y);
        run_orb(&mut orb, &p, 40);
        assert!((orb.x - x1).abs() + (orb.y - y1).abs() > 0.05, "still moving along the orbit");
        orb.clear();
        assert_eq!(orb.x, 0.0);
        assert_eq!(orb.y, 0.0);
        assert_eq!(orb.vel_x, 0.0);
        assert_eq!(orb.attractor_phase, 0.0);
        // after clear, with the attractor off, it stays at centre
        p[P_ORB_ATTRACTOR] = 0.0;
        p[P_ORB_X] = 0.5;
        p[P_ORB_Y] = 0.5;
        run_orb(&mut orb, &p, 50);
        assert!(orb.x.abs() < 0.01 && orb.y.abs() < 0.01);
    }

    #[test]
    fn zone_gains_at_edges_with_fades() {
        let z = Zone { key_lo: 24, key_hi: 96, vel_lo: 20, vel_hi: 110, fade: 12.0, ..Zone::FULL };
        assert_eq!(z.gain(23, 60), 0.0);
        assert_eq!(z.gain(97, 60), 0.0);
        assert_eq!(z.gain(60, 19), 0.0);
        assert_eq!(z.gain(60, 60), 1.0, "centre is full");
        let lo = z.gain(24, 60);
        assert!(lo > 0.0 && lo < 0.2, "fade-in at the low edge: {}", lo);
        assert!(z.gain(30, 60) > lo, "ramping in");
        let hi = z.gain(96, 60);
        assert!((hi - lo).abs() < 0.01, "edges mirror");
        // hard zone (fade 0) is a clean rectangle
        let h = Zone { fade: 0.0, ..z };
        assert_eq!(h.gain(24, 20), 1.0);
        assert_eq!(h.gain(96, 110), 1.0);
        // FULL is unity everywhere
        assert_eq!(Zone::FULL.gain(0, 0), 1.0);
        assert_eq!(Zone::FULL.gain(127, 127), 1.0);
    }

    #[test]
    fn quadzone_fader_ranges_and_defaults_to_unity() {
        let mut q = QuadZone::new();
        let mut p = DEFAULTS;
        // source Off (default): unity whatever the engine feeds
        q.process_block(&p, 0.25);
        assert_eq!(q.fader_gains, [1.0; LAYERS]);
        assert_eq!(q.layer_gains(60, 100), [1.0; LAYERS]);
        // source on, ranges still default 0..1: still unity everywhere
        p[P_QUAD_FADER_SOURCE] = 1.0; // Mod Wheel
        for f in [0.0f32, 0.5, 1.0] {
            q.process_block(&p, f);
            assert_eq!(q.fader_gains, [1.0; LAYERS], "default ranges at {}", f);
        }
        // authored ranges: L1 low half, L2 high half, L3 middle, L4 full
        q.layers[0].fader_hi = 0.5;
        q.layers[1].fader_lo = 0.5;
        q.layers[2].fader_lo = 0.25;
        q.layers[2].fader_hi = 0.75;
        q.process_block(&p, 0.0);
        assert_eq!(q.fader_gains, [1.0, 0.0, 0.0, 1.0]);
        q.process_block(&p, 1.0);
        assert_eq!(q.fader_gains, [0.0, 1.0, 0.0, 1.0]);
        q.process_block(&p, 0.5);
        assert_eq!(q.fader_gains, [1.0; LAYERS], "hard edges include the boundary");
        // fade ramps interior edges only: 12.7 st = 0.1 of travel
        q.layers[0].fade = 12.7;
        q.process_block(&p, 0.45);
        assert!((q.fader_gains[0] - 0.5).abs() < 1e-5, "mid-fade {}", q.fader_gains[0]);
        q.process_block(&p, 0.0);
        assert_eq!(q.fader_gains[0], 1.0, "travel-end edge never fades");
        // lo/hi dialled backwards still read as the same range
        q.layers[3].fader_lo = 0.8;
        q.layers[3].fader_hi = 0.2;
        q.process_block(&p, 0.5);
        assert_eq!(q.fader_gains[3], 1.0);
        q.process_block(&p, 0.1);
        assert_eq!(q.fader_gains[3], 0.0);
        // zone x fader compose
        q.layers[1] = Zone { key_lo: 0, key_hi: 59, ..q.layers[1] };
        q.process_block(&p, 1.0);
        assert_eq!(q.layer_gains(90, 100)[1], 0.0, "zone kills it");
        assert_eq!(q.layer_gains(30, 100)[1], 1.0, "zone passes, fader passes");
        // and Off restores unity fader gains without touching ranges
        p[P_QUAD_FADER_SOURCE] = 0.0;
        q.process_block(&p, 0.0);
        assert_eq!(q.fader_gains, [1.0; LAYERS]);
        assert_eq!(q.layers[0].fader_hi, 0.5, "ranges kept");
    }
}
