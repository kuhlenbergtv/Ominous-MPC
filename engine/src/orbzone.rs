//! Orb + Quadzone — Phase 1 subsystem.
//!
//! Owns params 452..=457 (Orb X, Orb Y, Orb Depth, Orb Inertia,
//! Orb Attractor, Orb Attractor Rate). Quadzone layer zones are patch
//! state in [`QuadZone::layers`] (the QUAD page editor writes them;
//! there are no per-layer zone params in the frozen surface — the
//! zones "ride" the layer/stack state per INTERFACES.md), plus the
//! Fader zone: one assignable continuous source crossfading the four
//! layers, also exposed to the matrix as the "Quad Fader" source
//! (owned by modulation).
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
//! linearly across `fade` semitones / velocity units inside each edge.
//! The Fader zone positions the four layers at 0, 1/3, 2/3, 1 across
//! the fader travel with triangular gains `max(0, 1 − |f − pos|·3)`:
//! at any fader value the gains sum to 1 (a true crossfade). The fader
//! is patch-state opt-in (`fader_enabled`): a patch that assigns no
//! fader source keeps unity gains, so the default patch is never
//! silently rebalanced by the engine's block-level fader feed.

use crate::params_gen::{NP, P_ORB_ATTRACTOR, P_ORB_ATTRACTOR_RATE, P_ORB_INERTIA, P_ORB_X, P_ORB_Y};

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
    /// patch state: a fader source is assigned (see module docs)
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

    /// Triangular crossfade gains for a fader value (sums to 1).
    pub fn fader_curve(fader: f32) -> [f32; LAYERS] {
        let f = fader.clamp(0.0, 1.0);
        let mut out = [0.0; LAYERS];
        for (i, g) in out.iter_mut().enumerate() {
            let pos = i as f32 / (LAYERS - 1) as f32;
            let v = (1.0 - (f - pos).abs() * (LAYERS - 1) as f32).max(0.0);
            *g = if v < 1e-6 { 0.0 } else { v };
        }
        out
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
    /// With no fader source assigned (patch state), gains stay at unity.
    pub fn process_block(&mut self, _params: &[f32; NP], fader_value: f32) {
        self.fader = fader_value.clamp(0.0, 1.0);
        if self.fader_enabled {
            self.fader_gains = Self::fader_curve(self.fader);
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
        let z = Zone { key_lo: 24, key_hi: 96, vel_lo: 20, vel_hi: 110, fade: 12.0 };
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
    fn quadzone_fader_crossfades_and_defaults_to_unity() {
        let mut q = QuadZone::new();
        // unassigned fader: unity whatever the engine feeds
        q.process_block(&DEFAULTS, 0.25);
        assert_eq!(q.fader_gains, [1.0; LAYERS]);
        assert_eq!(q.layer_gains(60, 100), [1.0; LAYERS]);
        // assigned: triangular crossfade, gains sum to 1 everywhere
        q.fader_enabled = true;
        for f in [0.0f32, 0.17, 0.33, 0.5, 0.83, 1.0] {
            q.process_block(&DEFAULTS, f);
            let s: f32 = q.fader_gains.iter().sum();
            assert!((s - 1.0).abs() < 1e-5, "fader {} sums to {}", f, s);
        }
        q.process_block(&DEFAULTS, 0.0);
        assert_eq!(q.fader_gains, [1.0, 0.0, 0.0, 0.0]);
        q.process_block(&DEFAULTS, 1.0);
        assert_eq!(q.fader_gains, [0.0, 0.0, 0.0, 1.0]);
        q.process_block(&DEFAULTS, 0.5);
        let mid = q.layer_gains(60, 100);
        assert!(mid[0] == 0.0 && mid[3] == 0.0);
        assert!((mid[1] - 0.5).abs() < 1e-5 && (mid[2] - 0.5).abs() < 1e-5, "midpoint split: {:?}", mid);
        // zone × fader compose
        q.layers[1] = Zone { key_lo: 0, key_hi: 59, vel_lo: 0, vel_hi: 127, fade: 0.0 };
        assert_eq!(q.layer_gains(90, 100)[1], 0.0, "zone kills it");
        assert!((q.layer_gains(30, 100)[1] - 0.5).abs() < 1e-5, "zone passes, fader scales");
    }
}
