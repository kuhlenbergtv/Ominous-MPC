//! Filters + velocity curves — Ominous, Omnisphere 2 behaviour 1:1.
//!
//! Wallace, Dec 10, 2026: "1:1 velocity curves and low pass high pass".
//! Spec: `ominous-velocity-filter-spec/SPEC.md` (public Spectrasonics
//! manual; every number tagged documented or derived there). Original
//! DSP throughout — no proprietary coefficients, tables or assets.
//!
//! Documented behaviour: four patch velocity curves (Linear,
//! Exponential Positive, Exponential Negative, Flat) plus Zoom control
//! point / Slope / Offset; per-layer AMP and FILTER velocity amounts;
//! Master Filter LPF **or** HPF, never both, never self-oscillating;
//! two stereo layer filters, series/parallel, cutoff to 19 kHz,
//! resonance, key tracking pivoted at middle C with invert, hardwired
//! filter-envelope amount, power switches (both off = Gain only), gain
//! to +9.54 dB, one self-oscillating resonant model. Derived
//! (unpublished upstream): curve equations, Flat = 100, log taper, Q
//! caps, key-track depth, ENV ±6 octaves, spread ±1 octave, the 18
//! original models. The spec's list enumerates 19 types; the separate
//! state-variable 12 is dropped (SVF cores sit in resonant/master),
//! keeping the frozen 18.
//!
//! FROZEN DSP RULE: coefficients refresh PER BLOCK; per sample only a
//! one-pole interpolation toward the block target (cutoff smoothing).
//!
//! Integration (Package A): lib.rs passes each layer's real filter
//! envelope value and the voice's matrix-modulated params, so matrix
//! cutoff/resonance/env-amount offsets land here directly; the amp
//! envelope and velocity depth are layer gain in lib.rs. No
//! pre/post-amplifier parameter exists, so none is dead.

use crate::params_gen::*;

pub const FILTER_MODEL_COUNT: usize = 18;
pub const FLAT_VELOCITY: f32 = 100.0;
const LAYER_STRIDE: usize = 66; // Package A: Harmonia On dropped
const APPEND_STRIDE: usize = 6; // Package A: overall Filter Power dropped

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Routing {
    Series,
    Parallel,
    Single,
}

impl Routing {
    pub fn from_index(i: usize) -> Routing {
        match i {
            1 => Routing::Parallel,
            2 => Routing::Single,
            _ => Routing::Series,
        }
    }
}

// ---------------------------------------------------------------- velocity

/// Patch-global curve, applied once at note-on. Zones/stack ranges are
/// judged on RAW velocity by the caller (spec decision).
pub fn curved_velocity(params: &[f32; NP], velocity: u8) -> f32 {
    let x = velocity as f32 / 127.0;
    let c = match params[P_VCURVE_PRESET].round() as i32 {
        1 => x * x,
        2 => x.sqrt(),
        3 => FLAT_VELOCITY / 127.0,
        4 => {
            let (cx, cy) = (params[P_VCURVE_POINT_X].clamp(0.0, 1.0), params[P_VCURVE_POINT_Y].clamp(0.0, 1.0));
            let a = 1.0 - 2.0 * cx;
            let t = if a.abs() < 1e-6 {
                x
            } else {
                (((cx * cx + a * x).max(0.0).sqrt() - cx) / a).clamp(0.0, 1.0)
            };
            let y = 2.0 * (1.0 - t) * t * cy + t * t;
            let slope = params[P_VCURVE_SLOPE].clamp(0.0, 1.0) * 2.0;
            let offset = params[P_VCURVE_OFFSET].clamp(0.0, 1.0) - 0.5;
            (offset + slope * y).clamp(0.0, 1.0)
        }
        _ => x,
    };
    c.clamp(1.0 / 127.0, 1.0)
}

/// Preset -> Zoom representation (exact Linear/Exp+; nearest Bezier
/// Exp-; Flat's 100/127 is outside ±0.5 offset, closest flat line —
/// the preset itself always evaluates exactly).
pub fn apply_vcurve_preset(params: &mut [f32; NP]) {
    let (x, y, slope, offset) = match params[P_VCURVE_PRESET].round() as i32 {
        1 => (0.5, 0.0, 0.5, 0.5),
        2 => (0.5, 1.0, 0.5, 0.5),
        3 => (0.5, 0.5, 0.0, 1.0),
        4 => return,
        _ => (0.5, 0.5, 0.5, 0.5),
    };
    params[P_VCURVE_POINT_X] = x;
    params[P_VCURVE_POINT_Y] = y;
    params[P_VCURVE_SLOPE] = slope;
    params[P_VCURVE_OFFSET] = offset;
}

pub fn env_depth(amount: f32, curved: f32) -> f32 {
    let a = amount.clamp(0.0, 1.0);
    (1.0 - a) + a * curved.clamp(0.0, 1.0)
}

// ---------------------------------------------------------------- DSP core

#[derive(Copy, Clone, Debug)]
pub struct Coeffs {
    pub b0: f32,
    pub b1: f32,
    pub b2: f32,
    pub a1: f32,
    pub a2: f32,
}

impl Default for Coeffs {
    fn default() -> Self {
        Coeffs { b0: 1.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0 }
    }
}

#[derive(Copy, Clone, PartialEq)]
enum Shape {
    Lp,
    Hp,
    Bp,
    Notch,
}

fn biquad(shape: Shape, fc: f32, q: f32, sr: f32, gain: f32) -> Coeffs {
    let fc = fc.clamp(10.0, 0.45 * sr);
    let w = std::f32::consts::TAU * fc / sr;
    let (sw, cw) = (w.sin(), w.cos());
    let alpha = sw / (2.0 * q.max(0.05));
    let (b0, b1, b2) = match shape {
        Shape::Lp => ((1.0 - cw) / 2.0, 1.0 - cw, (1.0 - cw) / 2.0),
        Shape::Hp => ((1.0 + cw) / 2.0, -(1.0 + cw), (1.0 + cw) / 2.0),
        Shape::Bp => (alpha, 0.0, -alpha),
        Shape::Notch => (1.0, -2.0 * cw, 1.0),
    };
    let a0 = 1.0 + alpha;
    Coeffs { b0: b0 / a0 * gain, b1: b1 / a0 * gain, b2: b2 / a0 * gain, a1: -2.0 * cw / a0, a2: (1.0 - alpha) / a0 }
}

fn one_pole_lp(fc: f32, sr: f32) -> Coeffs {
    let fc = fc.clamp(10.0, 0.45 * sr);
    let w = std::f32::consts::TAU * fc / sr;
    let c = (2.0 - w.cos()) - ((2.0 - w.cos()).powi(2) - 1.0).max(0.0).sqrt();
    Coeffs { b0: 1.0 - c, b1: 0.0, b2: 0.0, a1: -c, a2: 0.0 }
}

/// Pade tanh (max err ~0.004) — libm tanh per sample per unit was
/// the worst-case CPU pole.
fn fast_tanh(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    let x2 = x * x;
    x * (27.0 + x2) / (27.0 + 9.0 * x2)
}

fn soft(v: f32) -> f32 {
    if v.abs() > 0.8 {
        (v * 1.25).tanh() * 0.8
    } else {
        v
    }
}

#[derive(Copy, Clone)]
struct Section {
    cur: Coeffs,
    tgt: Coeffs,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
    svf: bool,
    g: f32,
    k: f32,
    tg: f32,
    tk: f32,
    ic1: f32,
    ic2: f32,
}

impl Section {
    fn new() -> Section {
        Section { cur: Coeffs::default(), tgt: Coeffs::default(), x1: 0.0, x2: 0.0, y1: 0.0, y2: 0.0, svf: false, g: 0.0, k: 1.414, tg: 0.0, tk: 1.414, ic1: 0.0, ic2: 0.0 }
    }
    fn process(&mut self, x: f32, alpha: f32) -> f32 {
        if self.svf {
            self.g += alpha * (self.tg - self.g);
            self.k += alpha * (self.tk - self.k);
            // Cytomic TPT SVF low-pass; k -> 0 = true self-oscillation.
            let a1 = 1.0 / (1.0 + self.g * (self.g + self.k));
            let v3 = x - self.ic2;
            let v1 = a1 * self.ic1 + a1 * self.g * v3;
            let v2 = self.ic2 + self.g * v1;
            self.ic1 = soft(2.0 * v1 - self.ic1);
            self.ic2 = soft(2.0 * v2 - self.ic2);
            return v2;
        }
        let t = self.tgt;
        let c = &mut self.cur;
        c.b0 += alpha * (t.b0 - c.b0);
        c.b1 += alpha * (t.b1 - c.b1);
        c.b2 += alpha * (t.b2 - c.b2);
        c.a1 += alpha * (t.a1 - c.a1);
        c.a2 += alpha * (t.a2 - c.a2);
        let y = c.b0 * x + c.b1 * self.x1 + c.b2 * self.x2 - c.a1 * self.y1 - c.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = if y.is_finite() { y } else { 0.0 };
        self.y1
    }
}

fn res_q(base: f32, cap: f32, res: f32) -> f32 {
    base * (cap / base).powf(res.clamp(0.0, 1.0).powf(1.5))
}
fn comp(q: f32) -> f32 {
    1.0 / (1.0 + (q - 1.3).max(0.0) * 0.045)
}

struct Unit {
    model: i32,
    sections: [Section; 3],
    count: usize,
    parallel: bool,
    drive: f32,
    alpha: f32,
    ready: bool,
    last: (u32, u32, u32),
}

impl Unit {
    fn new() -> Unit {
        Unit { model: -1, sections: [Section::new(); 3], count: 0, parallel: false, drive: 1.0, alpha: 1.0, ready: false, last: (0, 0, 0) }
    }
    fn reset(&mut self) {
        *self = Unit::new();
    }

    fn prepare(&mut self, model: usize, fc: f32, res: f32, saturate: f32, sr: f32) {
        let model = model.min(FILTER_MODEL_COUNT - 1);
        if self.model != model as i32 {
            self.reset();
            self.model = model as i32;
        }
        // exact-input cache: static voices cost no coefficient work
        let key = (fc.to_bits(), res.to_bits(), saturate.to_bits());
        if self.ready && self.last == key {
            return;
        }
        self.last = key;
        self.alpha = 1.0 - (-1.0 / (0.010 * sr)).exp();
        let res = res.clamp(0.0, 1.0);
        let fc = fc.clamp(10.0, 19_000.0f32.min(0.45 * sr));
        let (shape, poles, cap, drive): (Shape, usize, f32, f32) = match model {
            0 => (Shape::Lp, 1, 0.707, 1.0),
            1 => (Shape::Lp, 2, 10.0, 1.0),
            2 => (Shape::Lp, 2, 6.0, 1.8),
            3 => (Shape::Lp, 2, 12.0, 1.4),
            4 => (Shape::Lp, 4, 7.0, 2.0),
            5 => (Shape::Lp, 4, 9.0, 1.0),
            6 => (Shape::Lp, 4, 11.0, 1.2),
            7 => (Shape::Lp, 4, 12.0, 2.6),
            8 => (Shape::Lp, 2, 18.0, 1.0),
            9 => (Shape::Hp, 2, 10.0, 1.0),
            10 => (Shape::Hp, 2, 12.0, 1.4),
            11 => (Shape::Hp, 4, 12.0, 1.4),
            12 => (Shape::Hp, 4, 12.0, 2.6),
            13 => (Shape::Bp, 2, 12.0, 1.0),
            14 => (Shape::Bp, 4, 12.0, 1.2),
            15 => (Shape::Notch, 2, 12.0, 1.0),
            _ => (Shape::Bp, 2, 12.0, 1.0),
        };
        self.drive = drive + saturate.clamp(0.0, 1.0).powi(2) * 6.0;
        self.parallel = model >= 16;
        let mut tgts: [Option<Coeffs>; 3] = [None; 3];
        self.sections[0].svf = model == 8;
        if model == 8 {
            self.count = 1;
            self.sections[0].tg = (std::f32::consts::PI * fc / sr).tan();
            self.sections[0].tk = 1.4142135 * (1.0 - res).powi(2);
        } else if model >= 16 {
            let (ratios, gains, q0): ([f32; 3], [f32; 3], f32) = if model == 16 {
                ([1.0, 2.7, 5.4], [1.0, 0.6, 0.3], 4.0)
            } else {
                ([1.0, 2.0, 3.0], [1.0, 0.7, 0.5], 10.0)
            };
            self.count = 3;
            for i in 0..3 {
                tgts[i] = Some(biquad(Shape::Bp, fc * ratios[i], res_q(q0, 18.0, res), sr, gains[i] / 1.9));
            }
        } else if poles == 1 {
            self.count = 1;
            tgts[0] = Some(one_pole_lp(fc, sr));
        } else if poles == 2 {
            self.count = 1;
            let q = res_q(0.707, cap, res);
            tgts[0] = Some(biquad(shape, fc, q, sr, comp(q)));
        } else {
            self.count = 2;
            let q1 = 0.5411961 * (1.0 + res * 0.8);
            let q2 = res_q(1.3065630, cap, res);
            tgts[0] = Some(biquad(shape, fc, q1, sr, 1.0));
            tgts[1] = Some(biquad(shape, fc, q2, sr, comp(q2)));
        }
        for i in 0..3 {
            if let Some(t) = tgts[i] {
                self.sections[i].tgt = t;
                if !self.ready {
                    self.sections[i].cur = t;
                }
            }
        }
        if !self.ready && model == 8 {
            self.sections[0].g = self.sections[0].tg;
            self.sections[0].k = self.sections[0].tk;
        }
        self.ready = true;
    }

    fn process(&mut self, x: f32) -> f32 {
        if self.count == 0 {
            return x;
        }
        let x = if self.drive > 1.001 { fast_tanh(self.drive * x) / self.drive } else { x };
        if self.parallel {
            (0..self.count).map(|i| self.sections[i].process(x, self.alpha)).sum()
        } else {
            let mut y = x;
            for i in 0..self.count {
                y = self.sections[i].process(y, self.alpha);
            }
            y
        }
    }
}

pub fn cutoff_hz(p: f32) -> f32 {
    10.0 * 1900.0f32.powf(p.clamp(0.0, 1.0))
}

pub fn key_octaves(amount: f32, note: u8, invert: bool) -> f32 {
    let o = amount.clamp(0.0, 1.0) * (note as f32 - 60.0) / 12.0;
    if invert { -o } else { o }
}

pub fn filter_gain(p: f32) -> f32 {
    let p = p.clamp(0.0, 1.0);
    if p <= 0.0 {
        0.0
    } else if p < 0.5 {
        10.0f32.powf(-60.0 * (0.5 - p) / 0.5 / 20.0)
    } else {
        10.0f32.powf(9.54 * (p - 0.5) / 0.5 / 20.0)
    }
}

// ---------------------------------------------------------------- dual

pub struct DualFilter {
    pub model1: usize,
    pub model2: usize,
    pub routing: Routing,
    units: [[Unit; 2]; 2],
    on: [bool; 2],
    mix: f32,
    gain: f32,
    mono: bool,
}

impl DualFilter {
    pub fn new() -> DualFilter {
        DualFilter {
            model1: 0,
            model2: 0,
            routing: Routing::Series,
            units: [[Unit::new(), Unit::new()], [Unit::new(), Unit::new()]],
            on: [true, true],
            mix: 0.5,
            gain: 1.0,
            mono: true,
        }
    }
    pub fn reset(&mut self) {
        *self = DualFilter::new();
    }

    pub fn prepare_voice(&mut self, params: &[f32; NP], layer: usize, sr: f32, note: u8, curved: f32, env: f32) {
        let b = layer * LAYER_STRIDE;
        let a = P_L1_FILT_VEL_AMT + layer * APPEND_STRIDE;
        let key = key_octaves(params[P_L1_F1_KEY_TRACK + b], note, params[a + 5] > 0.5);
        let env_oct = (params[P_L1_F1_ENV_AMT + b] - 0.5) * 12.0 * env.clamp(0.0, 1.0) * env_depth(params[a], curved);
        let spread = (params[a + 1] - 0.5) * 2.0;
        self.mono = spread == 0.0; // identical channels run once
        self.model1 = params[P_L1_F1_TYPE + b].round().max(0.0) as usize;
        self.model2 = params[P_L1_F2_TYPE + b].round().max(0.0) as usize;
        self.routing = Routing::from_index(params[P_L1_FILTER_ROUTING + b].round().max(0.0) as usize);
        self.mix = params[P_L1_FILTER_MIX + b].clamp(0.0, 1.0);
        self.gain = filter_gain(params[a + 2]);
        // F1/F2 Power only (Package A); both off = gain only, below.
        self.on = [params[a + 3] > 0.5, params[a + 4] > 0.5];
        let sat = params[P_L1_FILTER_SATURATE + b];
        let bases = [cutoff_hz(params[P_L1_F1_CUTOFF + b]), cutoff_hz(params[P_L1_F2_CUTOFF + b])];
        let ress = [params[P_L1_F1_RES + b], params[P_L1_F2_RES + b]];
        let models = [self.model1, self.model2];
        for f in 0..2 {
            for ch in 0..2 {
                let detune = if ch == 0 { spread } else { -spread };
                let fc = bases[f] * 2.0f32.powf(key + env_oct + detune);
                self.units[f][ch].prepare(models[f], fc, ress[f], sat, sr);
            }
        }
    }

    pub fn prepare_block(&mut self, params: &[f32; NP], layer: usize, sr: f32, cutoff1_hz: f32, res1: f32, cutoff2_hz: f32, res2: f32) {
        self.prepare_voice(params, layer, sr, 60, 1.0, 0.0);
        let sat = params[P_L1_FILTER_SATURATE + layer * LAYER_STRIDE];
        if cutoff1_hz > 0.0 {
            for ch in 0..2 {
                self.units[0][ch].prepare(self.model1, cutoff1_hz, res1, sat, sr);
            }
        }
        if cutoff2_hz > 0.0 {
            for ch in 0..2 {
                self.units[1][ch].prepare(self.model2, cutoff2_hz, res2, sat, sr);
            }
        }
    }

    fn channel(&mut self, ch: usize, x: f32) -> f32 {
        if !self.on[0] && !self.on[1] {
            return x * self.gain;
        }
        let y = match (self.on[0], self.on[1], self.routing) {
            (true, false, _) | (true, _, Routing::Single) => self.units[0][ch].process(x),
            (false, true, _) => self.units[1][ch].process(x),
            (true, true, Routing::Parallel) => {
                let a = self.units[0][ch].process(x);
                let b = self.units[1][ch].process(x);
                a * (1.0 - self.mix) + b * self.mix
            }
            _ => {
                let a = self.units[0][ch].process(x);
                self.units[1][ch].process(a)
            }
        };
        y * self.gain
    }

    pub fn process_stereo(&mut self, l: f32, r: f32) -> (f32, f32) {
        if self.mono && l == r {
            let y = self.channel(0, l);
            (y, y)
        } else {
            (self.channel(0, l), self.channel(1, r))
        }
    }
    pub fn process(&mut self, input: f32) -> f32 {
        self.channel(0, input)
    }
}

impl Default for DualFilter {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------- master

/// 12 dB/oct LPF or HPF, Q below self-oscillation, 5 ms mode
/// crossfade, effectively off at the open end (dry blend in the last
/// 2% — a 19 kHz 12 dB LP alone is 1.8 dB down at 16 kHz).
pub struct MasterFilter {
    units: [[Section; 2]; 2],
    mode_hp: bool,
    fade: f32,
    fade_step: f32,
    dry: f32,
    alpha: f32,
    ready: bool,
}

impl MasterFilter {
    pub fn new() -> MasterFilter {
        MasterFilter { units: [[Section::new(); 2]; 2], mode_hp: false, fade: 0.0, fade_step: 1.0, dry: 1.0, alpha: 1.0, ready: false }
    }

    pub fn prepare_block(&mut self, params: &[f32; NP], sr: f32, cutoff_hz_in: f32, res_in: f32) {
        let p = params[P_MASTER_CUTOFF].clamp(0.0, 1.0);
        let (fc, res) = if cutoff_hz_in > 0.0 {
            (cutoff_hz_in, res_in.clamp(0.0, 1.0))
        } else {
            (20.0 * 950.0f32.powf(p), params[P_MASTER_RES].clamp(0.0, 1.0))
        };
        self.mode_hp = params[P_MASTER_FILTER_MODE] > 0.5;
        self.alpha = 1.0 - (-1.0 / (0.010 * sr)).exp();
        self.fade_step = 1.0 / (0.005 * sr);
        self.dry = if self.mode_hp { ((0.02 - p) / 0.02).clamp(0.0, 1.0) } else { ((p - 0.98) / 0.02).clamp(0.0, 1.0) };
        let q = 0.707 * (6.0f32 / 0.707).powf(res);
        let g = 10.0f32.powf(-3.0 * res / 20.0);
        for ch in 0..2 {
            self.units[ch][0].tgt = biquad(Shape::Lp, fc, q, sr, g);
            self.units[ch][1].tgt = biquad(Shape::Hp, fc, q, sr, g);
            if !self.ready {
                self.units[ch][0].cur = self.units[ch][0].tgt;
                self.units[ch][1].cur = self.units[ch][1].tgt;
                self.fade = if self.mode_hp { 1.0 } else { 0.0 };
            }
        }
        self.ready = true;
    }

    fn channel(&mut self, ch: usize, x: f32) -> f32 {
        let lp = self.units[ch][0].process(x, self.alpha);
        let hp = self.units[ch][1].process(x, self.alpha);
        let wet = lp * (1.0 - self.fade) + hp * self.fade;
        wet * (1.0 - self.dry) + x * self.dry
    }

    pub fn process_stereo(&mut self, l: f32, r: f32) -> (f32, f32) {
        let target = if self.mode_hp { 1.0 } else { 0.0 };
        if self.fade < target {
            self.fade = (self.fade + self.fade_step).min(target);
        } else if self.fade > target {
            self.fade = (self.fade - self.fade_step).max(target);
        }
        (self.channel(0, l), self.channel(1, r))
    }
    pub fn process(&mut self, input: f32) -> f32 {
        self.process_stereo(input, input).0
    }
}

impl Default for MasterFilter {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;
    const SR: f32 = 44100.0;

    #[test]
    fn curve_tables_exact() {
        let want = [
            [1.0, 32.0, 64.0, 96.0, 127.0],
            [1.0, 8.1, 32.3, 72.6, 127.0],
            [11.3, 63.7, 90.2, 110.4, 127.0],
            [100.0; 5],
        ];
        for (preset, row) in want.iter().enumerate() {
            let mut p = DEFAULTS;
            p[P_VCURVE_PRESET] = preset as f32;
            for (v, w) in [1u8, 32, 64, 96, 127].iter().zip(row) {
                let got = curved_velocity(&p, *v) * 127.0;
                assert!((got - w).abs() < 0.15, "preset {} v{}: {} vs {}", preset, v, got, w);
            }
        }
    }

    #[test]
    fn custom_zoom_identity_slope_offset() {
        let mut p = DEFAULTS;
        p[P_VCURVE_PRESET] = 4.0;
        for v in [1u8, 32, 64, 96, 127] {
            assert!((curved_velocity(&p, v) - v as f32 / 127.0).abs() < 1e-5);
        }
        p[P_VCURVE_SLOPE] = 0.0;
        p[P_VCURVE_OFFSET] = 0.75;
        assert!((curved_velocity(&p, 32) - 0.25).abs() < 1e-6);
        assert_eq!(curved_velocity(&p, 32), curved_velocity(&p, 127));
        p[P_VCURVE_SLOPE] = 1.0;
        p[P_VCURVE_OFFSET] = 0.5;
        assert_eq!(curved_velocity(&p, 96), 1.0);
        p[P_VCURVE_SLOPE] = 0.5;
        p[P_VCURVE_OFFSET] = 0.0;
        assert!((curved_velocity(&p, 127) - 0.5).abs() < 1e-6);
        assert_eq!(env_depth(0.0, 0.2), 1.0);
        assert!((env_depth(0.5, 0.2) - 0.6).abs() < 1e-6);
        assert_eq!(env_depth(1.0, 0.2), 0.2);
    }

    fn mag(mut run: impl FnMut(f32) -> f32, f: f32, n: usize) -> f32 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for i in 0..n {
            let y = run(if i == 0 { 1.0 } else { 0.0 }) as f64;
            let w = std::f64::consts::TAU * f as f64 * i as f64 / SR as f64;
            re += y * w.cos();
            im -= y * w.sin();
        }
        (re * re + im * im).sqrt() as f32
    }
    fn unit_mag(model: usize, fc: f32, res: f32, f: f32) -> f32 {
        let mut u = Unit::new();
        u.prepare(model, fc, res, 0.0, SR);
        u.drive = 1.0;
        mag(|x| u.process(x), f, 16384)
    }
    fn db(v: f32) -> f32 {
        20.0 * v.max(1e-9).log10()
    }

    #[test]
    fn lp_hp_magnitudes_slopes_and_minus3() {
        let cases = [
            (0, 6.0, true), (1, 12.0, true), (2, 12.0, true), (3, 12.0, true),
            (4, 24.0, true), (5, 24.0, true), (6, 24.0, true), (7, 24.0, true),
            (9, 12.0, false), (10, 12.0, false), (11, 24.0, false), (12, 24.0, false),
        ];
        for (model, slope, lp) in cases {
            for fc in [200.0f32, 1000.0, 5000.0] {
                let m = db(unit_mag(model, fc, 0.0, fc));
                assert!((m + 3.0).abs() < 0.6, "model {} fc {}: {:+.2} dB at fc", model, fc, m);
            }
            let (f1, f2) = if lp { (2000.0, 4000.0) } else { (125.0, 62.5) };
            let s = (db(unit_mag(model, 500.0, 0.0, f1)) - db(unit_mag(model, 500.0, 0.0, f2))).abs();
            assert!((s - slope).abs() < 1.5, "model {} slope {:.2} vs {}", model, s, slope);
            if model != 0 {
                let (a, b, c) = (db(unit_mag(model, 1000.0, 0.0, 1000.0)), db(unit_mag(model, 1000.0, 0.5, 1000.0)), db(unit_mag(model, 1000.0, 1.0, 1000.0)));
                assert!(b > a + 1.0 && c > b + 1.0, "model {} res {:.1} {:.1} {:.1}", model, a, b, c);
            }
        }
        assert!(db(unit_mag(13, 1000.0, 0.5, 1000.0)) > db(unit_mag(13, 1000.0, 0.5, 250.0)) + 6.0);
        assert!(db(unit_mag(15, 1000.0, 0.5, 1000.0)) < db(unit_mag(15, 1000.0, 0.5, 250.0)) - 12.0);
        for m in [16, 17] {
            assert!(unit_mag(m, 500.0, 0.5, 500.0) > 0.2, "model {} peak", m);
        }
    }

    #[test]
    fn stability_all_models_extremes() {
        let mut seed = 0x12345678u32;
        for model in 0..18 {
            for fc in [10.0f32, 200.0, 5000.0, 19000.0] {
                for res in [0.0f32, 0.5, 1.0] {
                    let mut u = Unit::new();
                    u.prepare(model, fc, res, 1.0, SR);
                    let mut peak = 0.0f32;
                    for _ in 0..8192 {
                        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                        let x = (seed >> 9) as f32 / 8388608.0 - 1.0;
                        let y = u.process(x);
                        assert!(y.is_finite(), "model {} fc {} res {}", model, fc, res);
                        peak = peak.max(y.abs());
                    }
                    assert!(peak < 8.0, "model {} fc {} res {} peak {}", model, fc, res, peak);
                }
            }
        }
    }

    #[test]
    fn resonant_self_oscillates_master_never() {
        for fc in [100.0f32, 1000.0, 8000.0] {
            let mut u = Unit::new();
            u.prepare(8, fc, 1.0, 0.0, SR);
            let mut last = Vec::new();
            for i in 0..44100 {
                let y = u.process(if i == 0 { 0.5 } else { 0.0 });
                if i >= 40000 {
                    last.push(y);
                }
            }
            let rms = (last.iter().map(|v| v * v).sum::<f32>() / last.len() as f32).sqrt();
            // impulse energy into a 100 Hz SVF is small; the proof is
            // that it is still there, undiminished, a second later
            assert!(rms > 0.002, "resonant fc {} rms {}", fc, rms);
            let crossings = last.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
            let hz = crossings as f32 * SR / last.len() as f32;
            assert!((hz / fc - 1.0).abs() < 0.02 + SR / last.len() as f32 / fc, "fc {} osc {}", fc, hz);
        }
        let mut p = DEFAULTS;
        p[P_MASTER_CUTOFF] = 0.6;
        p[P_MASTER_RES] = 1.0;
        let mut m = MasterFilter::new();
        m.prepare_block(&p, SR, 0.0, 0.0);
        let mut tail = 0.0f32;
        for i in 0..44100 {
            let y = m.process(if i == 0 { 1.0 } else { 0.0 });
            if i >= 40000 {
                tail = tail.max(y.abs());
            }
        }
        assert!(tail < 1e-4, "master tail {}", tail);
    }

    #[test]
    fn master_open_ends_effectively_off() {
        for (mode, cut) in [(0.0f32, 1.0f32), (1.0, 0.0)] {
            let mut p = DEFAULTS;
            p[P_MASTER_FILTER_MODE] = mode;
            p[P_MASTER_CUTOFF] = cut;
            for f in [30.0f32, 100.0, 1000.0, 16000.0] {
                let mut m = MasterFilter::new();
                m.prepare_block(&p, SR, 0.0, 0.0);
                let v = db(mag(|x| m.process(x), f, 8192));
                assert!(v.abs() < 0.1, "mode {} f {} {:+.3} dB", mode, f, v);
            }
        }
        let mut p = DEFAULTS;
        p[P_MASTER_CUTOFF] = 0.57;
        let mut m = MasterFilter::new();
        m.prepare_block(&p, SR, 0.0, 0.0);
        assert!(db(mag(|x| m.process(x), 8000.0, 8192)) < -20.0);
        p[P_MASTER_FILTER_MODE] = 1.0;
        let mut m = MasterFilter::new();
        m.prepare_block(&p, SR, 0.0, 0.0);
        assert!(db(mag(|x| m.process(x), 100.0, 8192)) < -20.0);
    }

    #[test]
    fn key_track_env_and_routing() {
        assert_eq!(key_octaves(1.0, 60, false), 0.0);
        assert_eq!(key_octaves(1.0, 84, false), 2.0);
        assert_eq!(key_octaves(1.0, 36, false), -2.0);
        assert_eq!(key_octaves(0.5, 84, false), 1.0);
        assert_eq!(key_octaves(1.0, 84, true), -2.0);
        assert!((cutoff_hz(1.0) - 19000.0).abs() < 1.0);
        assert!((cutoff_hz(0.5) - 436.0).abs() < 2.0);
        assert!((filter_gain(0.5) - 1.0).abs() < 1e-6);
        assert!((db(filter_gain(1.0)) - 9.54).abs() < 0.01);

        let mut p = DEFAULTS;
        p[P_L1_F1_POWER] = 0.0;
        p[P_L1_F2_POWER] = 0.0;
        p[P_L1_FILT_VEL_AMT + 2] = 0.75;
        let mut d = DualFilter::new();
        d.prepare_voice(&p, 0, SR, 60, 1.0, 0.0);
        for x in [0.25f32, -0.5, 0.9] {
            assert_eq!(d.process(x), x * filter_gain(0.75));
        }
        let run = |routing: f32| {
            let mut p = DEFAULTS;
            p[P_L1_F1_TYPE] = 5.0;
            p[P_L1_F2_TYPE] = 5.0;
            p[P_L1_F1_CUTOFF] = 0.61;
            p[P_L1_F2_CUTOFF] = 0.61;
            p[P_L1_F1_RES] = 0.0;
            p[P_L1_F2_RES] = 0.0;
            p[P_L1_F1_KEY_TRACK] = 0.0;
            p[P_L1_FILTER_ROUTING] = routing;
            let mut d = DualFilter::new();
            d.prepare_voice(&p, 0, SR, 60, 1.0, 0.0);
            db(mag(|x| d.process(x), 4000.0, 8192))
        };
        let (series, parallel, single) = (run(0.0), run(1.0), run(2.0));
        assert!(series < single - 10.0, "series {} single {}", series, single);
        assert!((parallel - single).abs() < 1.0);
        let at = |note: u8, invert: f32| {
            let mut p = DEFAULTS;
            p[P_L1_F1_TYPE] = 5.0;
            p[P_L1_F1_CUTOFF] = 0.5;
            p[P_L1_F1_RES] = 0.0;
            p[P_L1_F1_KEY_TRACK] = 1.0;
            p[P_L1_FILTER_ROUTING] = 2.0;
            p[P_L1_KEY_INVERT] = invert;
            let mut d = DualFilter::new();
            d.prepare_voice(&p, 0, SR, note, 1.0, 0.0);
            db(mag(|x| d.process(x), 1744.0, 8192))
        };
        assert!(at(84, 0.0) > at(60, 0.0) + 15.0);
        assert!(at(84, 1.0) < at(60, 0.0) - 15.0);
        let env_at = |env: f32| {
            let mut p = DEFAULTS;
            p[P_L1_F1_TYPE] = 5.0;
            p[P_L1_F1_CUTOFF] = 0.4;
            p[P_L1_F1_RES] = 0.0;
            p[P_L1_F1_KEY_TRACK] = 0.0;
            p[P_L1_F1_ENV_AMT] = 1.0;
            p[P_L1_FILTER_ROUTING] = 2.0;
            let mut d = DualFilter::new();
            d.prepare_voice(&p, 0, SR, 60, 1.0, env);
            db(mag(|x| d.process(x), 4000.0, 8192))
        };
        assert!(env_at(1.0) > env_at(0.0) + 20.0);
    }

    #[test]
    #[ignore = "timing print, run with --ignored"]
    fn cpu_worst_case() {
        let mut p = DEFAULTS;
        for l in 0..4 {
            p[P_L1_F1_TYPE + l * LAYER_STRIDE] = 7.0;
            p[P_L1_F2_TYPE + l * LAYER_STRIDE] = 7.0;
            p[P_L1_F1_ENV_AMT + l * LAYER_STRIDE] = 1.0;
        }
        let mut bank: Vec<DualFilter> = (0..128).map(|_| DualFilter::new()).collect();
        let t = std::time::Instant::now();
        let mut acc = 0.0f32;
        for block in 0..345 {
            for (i, d) in bank.iter_mut().enumerate() {
                d.prepare_voice(&p, i % 4, SR, 60, 0.8, (block % 100) as f32 / 100.0);
            }
            for f in 0..128 {
                let x = ((block * 128 + f) as f32 * 0.01).sin() * 0.3;
                for d in bank.iter_mut() {
                    acc += d.process_stereo(x, x).0;
                }
            }
        }
        println!("32v x 4L dual stereo, 1 s audio: {:?} (acc {})", t.elapsed(), acc);
    }
}
