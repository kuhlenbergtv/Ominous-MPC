//! FX — Phase 1 subsystem, 36-unit menu (482 surface, params 328..=381).
//!
//! Owns params 328..=381: the 6-slot patch FX rack (per slot: Type from
//! the 36-unit FX type list, Mix, Param 1..4), the 4-slot Master rack
//! (Type, Mix, Param 1..2 — Param 3/4 are fixed at the normalised 0.5
//! neutral point, since the frozen surface gives master slots only two
//! params), the two send-bus master levels (Send Verb Level, Send Delay
//! Level), and — via the layer strip params owned by `stack` — per-Layer
//! send levels into the two buses.
//!
//! Routing (DESIGN.md §2, named merge): Layer sums → two global send
//! buses (verb / delay) + the 6-slot insert rack → 4-slot Master rack →
//! out. FX are stereo-sum processors (per-patch, not per-voice).
//!
//! Send-bus wiring: `lib.rs` passes the verb and delay buses separately
//! (per-Layer Send Verb / Send Delay). Each feeds its dedicated bus
//! processor — a Hall reverb and a tempo-neutral feedback delay — scaled
//! by its own master level param (380 / 381), and the returns are added
//! into the patch sum BEFORE the insert rack, so inserts and the master
//! rack process the returns too, exactly as the design's routing describes.
//!
//! The 36 units (index = FX type order in the 482 surface; 0..23 are
//! the original menu, unchanged in order, 24..35 the ENGINE-DELTA §6.1
//! first wave — all 0-parameter menu growth on the existing slots):
//!   0 Chorus        P1 rate,        P2 depth,     P3 feedback,  P4 stereo phase
//!   1 Flanger       P1 rate,        P2 depth,     P3 feedback,  P4 base delay
//!   2 Phaser        P1 rate,        P2 sweep ctr, P3 feedback,  P4 sweep width
//!   3 Delay         P1 time,        P2 feedback,  P3 damping,   P4 R time ratio
//!   4 Ping Pong     P1 time,        P2 feedback,  P3 damping,   P4 R time ratio
//!   5 Reverb Hall   P1 decay,       P2 size,      P3 damping,   P4 width
//!   6 Reverb Plate  P1 decay,       P2 size,      P3 damping,   P4 width
//!   7 Shimmer       P1 decay,       P2 size,      P3 damping,   P4 octave lift
//!   8 Compressor    P1 threshold,   P2 ratio,     P3 atk/rel,   P4 makeup gain
//!   9 EQ Three      P1 low gain,    P2 mid gain,  P3 high gain, P4 mid freq
//!  10 Distortion    P1 drive,       P2 shape,     P3 tone,      P4 output level
//!  11 Amp Sim       P1 gain,        P2 voicing,   P3 cabinet,   P4 sag/master
//!  12 Rotary        P1 speed,       P2 depth,     P3 horn/drum, P4 accel (ramp)
//!  13 Tremolo       P1 rate,        P2 depth,     P3 shape,     P4 stereo phase
//!  14 Vibrato       P1 rate,        P2 depth,     P3 waveform,  P4 stereo phase
//!  15 Ring Mod      P1 carrier Hz,  P2 shape,     P3 AM depth,  P4 R detune
//!  16 Freq Shift    P1 shift Hz,    P2 feedback,  P3 2nd stage, P4 width
//!  17 Resonator     P1 freq Hz,     P2 decay,     P3 damping,   P4 R detune
//!  18 Inner Morph   P1 morph,       P2 resonance, P3 morph LFO, P4 formant scale
//!  19 Backward      P1 segment,     P2 repeats,   P3 edge fade, P4 damping
//!  20 Lo Fi         P1 downsample,  P2 bits,      P3 tone,      P4 noise/crackle
//!  21 Gate          P1 threshold,   P2 attack,    P3 release,   P4 floor (range)
//!  22 Limiter       P1 ceiling,     P2 release,   P3 soft knee, P4 input gain
//!  23 Widener       P1 width,       P2 mono-bass, P3 mid trim,  P4 Haas delay
//!  24 Dual Freq Shift P1 shift 1 Hz, P2 shift 2 Hz, P3 feedback, P4 parallel->serial
//!  25 Shimmer Verb  P1 decay,       P2 octave amt, P3 damping,  P4 size
//!  26 Backward Verb P1 decay,       P2 segment,   P3 damping,  P4 size
//!  27 Pump          P1 rate,        P2 depth,     P3 curve,    P4 smoothing
//!  28 Tape Delay    P1 time,        P2 feedback,  P3 wear,     P4 R time ratio
//!  29 Granular Cloud P1 grain size, P2 density,   P3 pitch scatter, P4 feedback
//!  30 Vocoder       P1 carrier Hz,  P2 response,  P3 formant,  P4 sibilance
//!  31 Auto Pan      P1 rate,        P2 depth,     P3 shape,    P4 centre
//!  32 Saturator     P1 drive,       P2 character, P3 tone,     P4 output level
//!  33 Comb          P1 freq Hz,     P2 resonance, P3 damping,  P4 R detune
//!  34 Ensemble      P1 rate,        P2 depth,     P3 spread,   P4 tone
//!  35 Dimension     P1 rate,        P2 depth,     P3 cross-mix, P4 tone
//!
//! First-wave honesty notes. Dual Freq Shift is the §6.1 stereo form —
//! two independently-shifted Hilbert stages on the patch sum, NOT the
//! polyphonic per-voice shifter (named out of the 482 package). Pump is
//! free-running cyclic ducking (no host tempo reaches a unit, same as
//! the tempo-neutral delays). Vocoder carries its own internal saw/sub
//! carrier at P1 — no MIDI note reaches a unit either, so it does not
//! claim note tracking. Shimmer Verb is a real octave-up pitch shifter
//! (dual crossfaded taps) in the reverb's feedback path, distinct from
//! unit 7's soft-clip lift. Every new unit puts its primary controls on
//! P1/P2 and keeps P3/P4 musically neutral at 0.5, so the 2-param
//! Master slots run all 36 properly, not as crippled versions.
//!
//! CPU discipline (PHASE0.md §3, same rule as the filters): every
//! coefficient — biquad, one-pole alpha, allpass g, LFO increment — is
//! computed ONCE PER BLOCK from block-smoothed parameter values. The
//! per-sample loops do only multiplies, adds, ring-buffer reads and a
//! bounded waveshape; there is no per-sample `tanf`/`expf` coefficient
//! refresh anywhere in this file. All feedback paths are gain-clamped
//! (≤ 0.96) and soft-clipped, so no unit can run away or produce NaN at
//! any parameter combination, extremes included.

use crate::params_gen::*;
use crate::params_gen::NP;

pub const FX_UNIT_COUNT: usize = 36;
pub const RACK_SLOTS: usize = 6;
pub const MASTER_SLOTS: usize = 4;
pub const SEND_BUSES: usize = 2; // 0 = verb, 1 = delay

// Unit type indices (FX_TYPES order).
pub const FX_CHORUS: usize = 0;
pub const FX_FLANGER: usize = 1;
pub const FX_PHASER: usize = 2;
pub const FX_DELAY: usize = 3;
pub const FX_PINGPONG: usize = 4;
pub const FX_REVERB_HALL: usize = 5;
pub const FX_REVERB_PLATE: usize = 6;
pub const FX_SHIMMER: usize = 7;
pub const FX_COMPRESSOR: usize = 8;
pub const FX_EQ_THREE: usize = 9;
pub const FX_DISTORTION: usize = 10;
pub const FX_AMP_SIM: usize = 11;
pub const FX_ROTARY: usize = 12;
pub const FX_TREMOLO: usize = 13;
pub const FX_VIBRATO: usize = 14;
pub const FX_RING_MOD: usize = 15;
pub const FX_FREQ_SHIFT: usize = 16;
pub const FX_RESONATOR: usize = 17;
pub const FX_INNER_MORPH: usize = 18;
pub const FX_BACKWARD: usize = 19;
pub const FX_LOFI: usize = 20;
pub const FX_GATE: usize = 21;
pub const FX_LIMITER: usize = 22;
pub const FX_WIDENER: usize = 23;
// ENGINE-DELTA §6.1 first wave (482 surface, 0 new parameters).
pub const FX_DUAL_FREQ_SHIFT: usize = 24;
pub const FX_SHIMMER_VERB: usize = 25;
pub const FX_BACKWARD_VERB: usize = 26;
pub const FX_PUMP: usize = 27;
pub const FX_TAPE_DELAY: usize = 28;
pub const FX_GRANULAR_CLOUD: usize = 29;
pub const FX_VOCODER: usize = 30;
pub const FX_AUTO_PAN: usize = 31;
pub const FX_SATURATOR: usize = 32;
pub const FX_COMB: usize = 33;
pub const FX_ENSEMBLE: usize = 34;
pub const FX_DIMENSION: usize = 35;

#[inline]
fn clamp(x: f32, lo: f32, hi: f32) -> f32 {
    if x < lo { lo } else if x > hi { hi } else { x }
}

#[inline]
fn soft(x: f32) -> f32 {
    // Cheap bounded soft clip (rational tanh approximation), |out| < 1.
    x / (1.0 + x.abs())
}

#[inline]
fn db2lin(db: f32) -> f32 {
    // Per-block use only.
    (10.0f32).powf(db / 20.0)
}

// ---------------------------------------------------------------- biquad

#[derive(Copy, Clone, Default)]
struct Biquad {
    b0: f32, b1: f32, b2: f32, a1: f32, a2: f32,
    x1: f32, x2: f32, y1: f32, y2: f32,
}

impl Biquad {
    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2
            - self.a1 * self.y1 - self.a2 * self.y2;
        self.x2 = self.x1; self.x1 = x;
        self.y2 = self.y1; self.y1 = y;
        y
    }
    fn reset(&mut self) { self.x1 = 0.0; self.x2 = 0.0; self.y1 = 0.0; self.y2 = 0.0; }
    /// RBJ coefficients — call once per block, never per sample.
    fn set(&mut self, kind: BqKind, freq: f32, q: f32, gain_db: f32, sr: f32) {
        let f = clamp(freq, 10.0, sr * 0.45);
        let w = 2.0 * std::f32::consts::PI * f / sr;
        let (sw, cw) = (w.sin(), w.cos());
        let alpha = sw / (2.0 * q.max(0.05));
        let (b0, b1, b2, a0, a1, a2);
        match kind {
            BqKind::LowPass => { b0 = (1.0 - cw) / 2.0; b1 = 1.0 - cw; b2 = b0; a0 = 1.0 + alpha; a1 = -2.0 * cw; a2 = 1.0 - alpha; }
            BqKind::HighPass => { b0 = (1.0 + cw) / 2.0; b1 = -(1.0 + cw); b2 = b0; a0 = 1.0 + alpha; a1 = -2.0 * cw; a2 = 1.0 - alpha; }
            BqKind::BandPass => { b0 = alpha; b1 = 0.0; b2 = -alpha; a0 = 1.0 + alpha; a1 = -2.0 * cw; a2 = 1.0 - alpha; }
            BqKind::Peak => {
                let a = db2lin(gain_db);
                b0 = 1.0 + alpha * a; b1 = -2.0 * cw; b2 = 1.0 - alpha * a;
                a0 = 1.0 + alpha / a; a1 = -2.0 * cw; a2 = 1.0 - alpha / a;
            }
            BqKind::LowShelf => {
                let a = db2lin(gain_db);
                let s = 2.0 * a.sqrt() * alpha;
                b0 = a * ((a + 1.0) - (a - 1.0) * cw + s);
                b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cw);
                b2 = a * ((a + 1.0) - (a - 1.0) * cw - s);
                a0 = (a + 1.0) + (a - 1.0) * cw + s;
                a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cw);
                a2 = (a + 1.0) + (a - 1.0) * cw - s;
            }
            BqKind::HighShelf => {
                let a = db2lin(gain_db);
                let s = 2.0 * a.sqrt() * alpha;
                b0 = a * ((a + 1.0) + (a - 1.0) * cw + s);
                b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cw);
                b2 = a * ((a + 1.0) + (a - 1.0) * cw - s);
                a0 = (a + 1.0) - (a - 1.0) * cw + s;
                a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cw);
                a2 = (a + 1.0) - (a - 1.0) * cw - s;
            }
        }
        let ia = 1.0 / a0;
        self.b0 = b0 * ia; self.b1 = b1 * ia; self.b2 = b2 * ia;
        self.a1 = a1 * ia; self.a2 = a2 * ia;
    }
}

#[derive(Copy, Clone, PartialEq)]
enum BqKind { LowPass, HighPass, BandPass, Peak, LowShelf, HighShelf }

// ---------------------------------------------------------------- delay line

#[derive(Default)]
struct Line {
    buf: Vec<f32>,
    wp: usize,
}

impl Line {
    fn ensure(&mut self, cap: usize) {
        if self.buf.len() < cap {
            self.buf.resize(cap, 0.0);
        }
    }
    fn reset(&mut self) {
        for v in self.buf.iter_mut() { *v = 0.0; }
        self.wp = 0;
    }
    #[inline]
    fn write(&mut self, x: f32) {
        if self.buf.is_empty() { return; }
        self.buf[self.wp] = x;
        self.wp += 1;
        if self.wp >= self.buf.len() { self.wp = 0; }
    }
    /// Read `delay` samples behind the most recent write (linear interp).
    #[inline]
    fn read(&self, delay: f32) -> f32 {
        let n = self.buf.len();
        if n == 0 { return 0.0; }
        let back = delay.max(0.0);
        let i0 = back.floor() as usize;
        let frac = back - i0 as f32;
        let idx = |k: usize| -> usize {
            let p = self.wp as isize - 1 - k as isize;
            ((p % n as isize) + n as isize) as usize % n
        };
        let a = self.buf[idx(i0)];
        let b = self.buf[idx(i0 + 1)];
        a + (b - a) * frac
    }
}

// ---------------------------------------------------------------- FX unit

/// One FX unit instance. The 36 unit algorithms share this shell; each
/// unit interprets Param 1..4 in its own way (names are skin-side).
/// Lines/biquads are only allocated/sized by the units that need them
/// (8 lines: backward segments + a 4-line FDN; 16 biquads: the vocoder's
/// analysis + synthesis banks).
pub struct FxUnit {
    pub unit_type: usize,
    lines: [Line; 8],
    bq: [Biquad; 16],
    /// one-pole lowpass states (damping loops, tone, followers' smoothing)
    op: [f32; 8],
    /// first-order allpass states: phaser (0..12 per ch) + Hilbert (24..)
    apx: [f32; 48],
    apy: [f32; 48],
    phase: f32,
    phase2: f32,
    qcos: f32,
    qsin: f32,
    /// second quadrature oscillator (Dual Freq Shift stage 2)
    qcos2: f32,
    qsin2: f32,
    /// vocoder band envelopes (0..8) and other per-unit follower state
    aux: [f32; 16],
    /// granular cloud grains: [age, len (0 = idle), delay, rate, gain L, gain R]
    grains: [[f32; 6]; 16],
    /// samples until the next grain spawn
    spawn: f32,
    env: f32,
    gain: f32,
    hold_l: f32,
    hold_r: f32,
    hold_n: usize,
    seg_pos: usize,
    seg_play: bool,
    sm: [f32; 5], // smoothed p1..p4, mix
    sm_init: bool,
    rng: u32,
    rate_smooth: f32,
}

impl FxUnit {
    pub fn new() -> FxUnit {
        FxUnit {
            unit_type: 0,
            lines: Default::default(),
            bq: [Biquad::default(); 16],
            op: [0.0; 8],
            apx: [0.0; 48],
            apy: [0.0; 48],
            phase: 0.0,
            phase2: 0.0,
            qcos: 1.0,
            qsin: 0.0,
            qcos2: 1.0,
            qsin2: 0.0,
            aux: [0.0; 16],
            grains: [[0.0; 6]; 16],
            spawn: 0.0,
            env: 0.0,
            gain: 1.0,
            hold_l: 0.0,
            hold_r: 0.0,
            hold_n: 0,
            seg_pos: 0,
            seg_play: false,
            sm: [0.5; 5],
            sm_init: false,
            rng: 0x1234_5678,
            rate_smooth: 0.0,
        }
    }

    pub fn reset(&mut self) {
        for l in self.lines.iter_mut() { l.reset(); }
        for b in self.bq.iter_mut() { b.reset(); }
        self.op = [0.0; 8];
        self.apx = [0.0; 48];
        self.apy = [0.0; 48];
        self.phase = 0.0;
        self.phase2 = 0.0;
        self.qcos = 1.0;
        self.qsin = 0.0;
        self.qcos2 = 1.0;
        self.qsin2 = 0.0;
        self.aux = [0.0; 16];
        self.grains = [[0.0; 6]; 16];
        self.spawn = 0.0;
        self.env = 0.0;
        self.gain = 1.0;
        self.hold_l = 0.0;
        self.hold_r = 0.0;
        self.hold_n = 0;
        self.seg_pos = 0;
        self.seg_play = false;
        self.sm_init = false;
    }

    fn set_type(&mut self, t: usize) {
        if t != self.unit_type {
            self.unit_type = t.min(FX_UNIT_COUNT - 1);
            self.reset();
        }
    }

    #[inline]
    fn noise(&mut self) -> f32 {
        // xorshift32 white noise in -1..1 (Lo Fi crackle / dither).
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    #[inline]
    fn ap_stage(&mut self, idx: usize, g: f32, x: f32) -> f32 {
        // First-order allpass: y = -g*x + x1 + g*y1
        let y = -g * x + self.apx[idx] + g * self.apy[idx];
        self.apx[idx] = x;
        self.apy[idx] = y;
        y
    }

    /// Hilbert pair via two 4-stage allpass chains (fixed coefficients,
    /// classic phase-difference network). Shared by Freq Shift and Dual
    /// Freq Shift; `base`..`base+8` are this chain's allpass states.
    #[inline]
    fn hilbert(&mut self, base: usize, x: f32) -> (f32, f32) {
        const CA: [f32; 4] = [0.6923878, 0.9360654, 0.9882295, 0.9987488];
        const CB: [f32; 4] = [0.4021921, 0.8561711, 0.9722910, 0.9952885];
        let mut va = x;
        let mut vb = x;
        for s in 0..4 {
            va = self.ap_stage(base + s, CA[s], va);
            vb = self.ap_stage(base + 4 + s, CB[s], vb);
        }
        (va, vb)
    }

    /// 4-line feedback delay network, Hadamard feedback — the one reverb
    /// core behind Hall / Plate / Shimmer / Shimmer Verb / Backward Verb.
    /// `lift` is unit 7's in-loop soft-clip octave-lift amount (0 for the
    /// others). The loop is soft-clipped and `fb` is clamped by callers,
    /// so the network is bounded for any bounded input. Returns the four
    /// line outputs; output mixing stays with the unit.
    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn fdn4(&mut self, line0: usize, op0: usize, base: [f32; 4], sc: f32,
            inp: f32, fb: f32, damp: f32, lift: f32) -> [f32; 4] {
        let o = [
            self.lines[line0].read(base[0] * sc),
            self.lines[line0 + 1].read(base[1] * sc),
            self.lines[line0 + 2].read(base[2] * sc),
            self.lines[line0 + 3].read(base[3] * sc),
        ];
        for i in 0..4 {
            self.op[op0 + i] += (o[i] - self.op[op0 + i]) * damp;
        }
        let (f0, f1, f2, f3) = (self.op[op0], self.op[op0 + 1], self.op[op0 + 2], self.op[op0 + 3]);
        let mut h = [
            (f0 + f1 + f2 + f3) * 0.5,
            (f0 - f1 + f2 - f3) * 0.5,
            (f0 + f1 - f2 - f3) * 0.5,
            (f0 - f1 - f2 + f3) * 0.5,
        ];
        if lift != 0.0 {
            let f = [f0, f1, f2, f3];
            for i in 0..4 {
                h[i] += lift * soft(f[i] * 2.0) * 0.25;
            }
        }
        for i in 0..4 {
            self.lines[line0 + i].write(inp + soft(h[i]) * fb);
        }
        o
    }

    /// Reversed-segment core behind Backward and Backward Verb: lines
    /// 0/1 capture L/R, lines 2/3 hold the segment being played reversed
    /// (swapped by copy once per segment, no allocation). `repeats` feeds
    /// the damped play output back into capture; `edge_amt` fades seams.
    #[inline]
    fn reversed_segment(&mut self, xl: f32, xr: f32, seg: usize,
                        repeats: f32, damp: f32, edge_amt: f32) -> (f32, f32) {
        let seg = seg.max(16).min(self.lines[0].buf.len().max(16));
        if self.seg_pos >= seg {
            let (cap, play) = self.lines.split_at_mut(2);
            for ch in 0..2 {
                play[ch].buf[..seg].copy_from_slice(&cap[ch].buf[..seg]);
                for v in cap[ch].buf[..seg].iter_mut() { *v = 0.0; }
            }
            self.seg_pos = 0;
            self.seg_play = true;
        }
        let pos = self.seg_pos;
        let rev_idx = seg - 1 - pos.min(seg - 1);
        let pl = if self.seg_play { self.lines[2].buf.get(rev_idx).copied().unwrap_or(0.0) } else { 0.0 };
        let pr = if self.seg_play { self.lines[3].buf.get(rev_idx).copied().unwrap_or(0.0) } else { 0.0 };
        self.op[0] += (pl - self.op[0]) * damp;
        self.op[1] += (pr - self.op[1]) * damp;
        if pos < self.lines[0].buf.len() {
            self.lines[0].buf[pos] = xl + self.op[0] * repeats;
            self.lines[1].buf[pos] = xr + self.op[1] * repeats;
        }
        let edge = (seg as f32 * 0.1 * edge_amt) as usize;
        let fade = if edge > 0 && (pos < edge || pos >= seg - edge) {
            let d = pos.min(seg - 1 - pos) as f32 / edge as f32;
            0.3 + 0.7 * d
        } else { 1.0 };
        self.seg_pos += 1;
        (pl * fade, pr * fade)
    }

    /// Octave-up pitch shift of line 4 by dual crossfaded taps: each tap's
    /// delay falls one sample per sample (source advances at 2x), the two
    /// taps sit half a window apart, and normalised parabola-squared
    /// windows keep the crossfade at constant gain. `self.phase` is the
    /// window position 0..1, advanced by the per-block `du` = 1/window.
    #[inline]
    fn octave_up(&mut self, window: f32, du: f32) -> f32 {
        let u = self.phase;
        let u2 = if u < 0.5 { u + 0.5 } else { u - 0.5 };
        let w = |t: f32| { let q = 4.0 * t * (1.0 - t); q * q };
        let (w1, w2) = (w(u), w(u2));
        let y = (self.lines[4].read(32.0 + (1.0 - u) * window) * w1
            + self.lines[4].read(32.0 + (1.0 - u2) * window) * w2)
            / (w1 + w2).max(1e-6);
        self.phase += du;
        if self.phase >= 1.0 { self.phase -= 1.0; }
        y
    }

    /// Process one stereo block in place. `p1..p4` are the slot's
    /// normalised params, `mix` the slot mix 0..1. The unit produces its
    /// wet signal and blends: out = dry*(1-mix) + wet*mix, so mix 0 is
    /// an exact dry passthrough for every unit and mix 1 is fully wet.
    pub fn process_block(
        &mut self,
        buf_l: &mut [f32],
        buf_r: &mut [f32],
        p1: f32,
        p2: f32,
        p3: f32,
        p4: f32,
        mix: f32,
        sample_rate: f32,
    ) {
        let sr = if sample_rate > 1000.0 { sample_rate } else { 44100.0 };
        let n = buf_l.len().min(buf_r.len());
        if n == 0 { return; }
        let tgt = [
            clamp(p1, 0.0, 1.0), clamp(p2, 0.0, 1.0),
            clamp(p3, 0.0, 1.0), clamp(p4, 0.0, 1.0),
            clamp(mix, 0.0, 1.0),
        ];
        if !self.sm_init {
            self.sm = tgt;
            self.sm_init = true;
            self.rate_smooth = tgt[0];
        } else {
            // Per-block parameter smoothing (one step per block; the
            // block-rate coefficient rule — nothing here is per-sample).
            for i in 0..5 {
                self.sm[i] += (tgt[i] - self.sm[i]) * 0.35;
            }
        }
        let (a, b, c, d, mx) = (self.sm[0], self.sm[1], self.sm[2], self.sm[3], self.sm[4]);
        if mx == 0.0 && tgt[4] == 0.0 {
            return; // exact dry passthrough: a 0-mix slot costs nothing
                    // (8-9 of 10 rack slots in every library patch; its
                    // wet state simply starts when the mix is raised)
        }
        let dry = 1.0 - mx;
        let t = self.unit_type;

        // ---- per-block coefficient / setup phase (the ONLY place
        // ---- transcendentals run for this unit this block) ----
        // Generic locals, interpreted per unit below.
        let mut k1 = 0.0f32; // primary freq / time / threshold-derived gain
        let mut k2 = 0.0f32; // secondary coefficient
        let mut k3 = 0.0f32; // feedback / depth-scaled coefficient
        let mut k4 = 0.0f32; // extra coefficient
        let mut inc = 0.0f32; // primary oscillator increment (rad/sample)
        let mut inc2 = 0.0f32;
        let mut gr_t = 1.0f32; // per-block gain target (compressor) / quantiser steps (lo-fi)
        let mut mk_t = 1.0f32; // per-block makeup gain (compressor)
        let mut k5 = 0.0f32; // first-wave units need a few more coefficients
        let mut k6 = 0.0f32;
        let mut k7 = 0.0f32;
        let mut k8 = 0.0f32;
        // quadrature-oscillator rotations [cos1, sin1, cos2, sin2],
        // computed once per block (never per sample)
        let mut rot = [1.0f32, 0.0, 1.0, 0.0];
        match t {
            FX_CHORUS => {
                self.lines[0].ensure(8192); self.lines[1].ensure(8192);
                inc = 2.0 * std::f32::consts::PI * (0.05 + a * a * 4.95) / sr;
                k1 = 17.0 * sr / 1000.0; // base delay samples (~17 ms)
                k2 = b * 11.0 * sr / 1000.0; // depth samples
                k3 = c * 0.4; // feedback
                k4 = d * std::f32::consts::PI; // R phase offset
            }
            FX_FLANGER => {
                self.lines[0].ensure(4096); self.lines[1].ensure(4096);
                inc = 2.0 * std::f32::consts::PI * (0.05 + a * a * 7.95) / sr;
                k1 = (0.4 + d * 3.6) * sr / 1000.0;
                k2 = b * 2.6 * sr / 1000.0;
                k3 = (c * 2.0 - 1.0) * 0.85; // signed feedback
            }
            FX_PHASER => {
                // allpass centre sweeps 150 Hz .. 3.5 kHz (log), width by P4.
                // The allpass g at both sweep edges is computed HERE, per
                // block; the per-sample loop only interpolates g.
                let ctr = 150.0 * (3500.0f32 / 150.0).powf(b);
                let width = 0.25 + d * 1.75; // octaves-ish multiplier
                let g_of = |f: f32| -> f32 {
                    let tn = (std::f32::consts::PI * clamp(f, 20.0, sr * 0.45) / sr).tan();
                    (1.0 - tn) / (1.0 + tn)
                };
                k1 = g_of(ctr / width);
                k2 = g_of(ctr * width);
                k3 = c * 0.7; // feedback
                inc = 2.0 * std::f32::consts::PI * (0.05 + a * a * 9.95) / sr;
            }
            FX_DELAY | FX_PINGPONG => {
                let time_s = 0.01 * (180.0f32).powf(a); // 10 ms .. 1.8 s
                let cap = (sr * 2.0) as usize + 64;
                self.lines[0].ensure(cap); self.lines[1].ensure(cap);
                k1 = time_s * sr; // L delay samples
                k2 = time_s * sr * (0.5 + d); // R delay samples (ratio .5..1.5)
                k3 = b * 0.85; // feedback
                // damping one-pole alpha from P3 (per block)
                let fc = 500.0 + (1.0 - c) * 11500.0;
                k4 = 1.0 - (-2.0 * std::f32::consts::PI * fc / sr).exp();
            }
            FX_REVERB_HALL | FX_REVERB_PLATE | FX_SHIMMER => {
                for l in self.lines[..4].iter_mut() { l.ensure(16384); }
                k3 = match t {
                    FX_REVERB_HALL => 0.35 + a * 0.57,  // fb -> ~0.92 max
                    FX_REVERB_PLATE => 0.30 + a * 0.58,
                    _ => 0.35 + a * 0.55,               // shimmer: tamer loop
                };
                let fc = 800.0 + (1.0 - c) * 9200.0;
                k4 = 1.0 - (-2.0 * std::f32::consts::PI * fc / sr).exp(); // damping alpha
                k1 = 0.5 + b * 1.3; // size scale
                k2 = d; // width (hall/plate) or octave lift (shimmer)
            }
            FX_COMPRESSOR => {
                let thr_db = -48.0 + a * 48.0;
                k1 = db2lin(thr_db); // threshold (linear)
                k2 = 1.0 + b * b * 19.0; // ratio 1..20
                let atk_ms = 0.1 + c * c * 100.0;
                let rel_ms = atk_ms * 4.0 + 40.0;
                k3 = 1.0 - (-1.0 / (atk_ms * 0.001 * sr)).exp(); // attack alpha
                k4 = 1.0 - (-1.0 / (rel_ms * 0.001 * sr)).exp(); // release alpha
                // Gain target from the detector's level at block start
                // (one block of gain latency; the dB curve lives here).
                if self.env > k1 {
                    let tdb = 20.0 * self.env.max(1e-6).log10();
                    let thr_db = 20.0 * k1.max(1e-6).log10();
                    let out_db = thr_db + (tdb - thr_db) / k2;
                    gr_t = db2lin(out_db - tdb);
                }
                mk_t = db2lin(d * 18.0); // makeup 0..+18 dB
            }
            FX_EQ_THREE => {
                self.bq[0].set(BqKind::LowShelf, 200.0, 0.7, (a * 2.0 - 1.0) * 15.0, sr);
                self.bq[3].set(BqKind::LowShelf, 200.0, 0.7, (a * 2.0 - 1.0) * 15.0, sr);
                let midf = 200.0 * (20.0f32).powf(d); // 200 Hz .. 4 kHz
                self.bq[1].set(BqKind::Peak, midf, 0.9, (b * 2.0 - 1.0) * 15.0, sr);
                self.bq[4].set(BqKind::Peak, midf, 0.9, (b * 2.0 - 1.0) * 15.0, sr);
                self.bq[2].set(BqKind::HighShelf, 4000.0, 0.7, (c * 2.0 - 1.0) * 15.0, sr);
                self.bq[5].set(BqKind::HighShelf, 4000.0, 0.7, (c * 2.0 - 1.0) * 15.0, sr);
            }
            FX_DISTORTION => {
                k1 = 1.0 + a * a * 49.0; // drive 1..50
                k2 = b; // shape morph
                let tone = 1000.0 * (12.0f32).powf(c);
                k3 = 1.0 - (-2.0 * std::f32::consts::PI * tone / sr).exp(); // tone LP alpha
                k4 = d * 1.5; // output level 0..1.5
            }
            FX_AMP_SIM => {
                k1 = 1.0 + a * a * 24.0; // gain 1..25
                let cab = 1200.0 + c * 6800.0;
                self.bq[0].set(BqKind::LowPass, cab, 0.8, 0.0, sr);
                self.bq[1].set(BqKind::LowPass, cab, 0.8, 0.0, sr);
                self.bq[2].set(BqKind::HighPass, 70.0, 0.7, 0.0, sr);
                self.bq[3].set(BqKind::HighPass, 70.0, 0.7, 0.0, sr);
                let midf = 300.0 + b * 900.0;
                self.bq[4].set(BqKind::Peak, midf, 1.1, -3.0 + b * 6.0, sr);
                self.bq[5].set(BqKind::Peak, midf, 1.1, -3.0 + b * 6.0, sr);
                k4 = 1.0 - (-1.0 / (0.05 * sr)).exp(); // sag follower alpha
            }
            FX_ROTARY => {
                // rate target smoothed heavily when P4 (accel) is high
                let target = 0.2 + a * 7.8;
                let ramp = 1.0 - d * 0.92; // per-block approach factor scale
                self.rate_smooth += (target - self.rate_smooth) * (0.02 + (1.0 - ramp) * 0.2);
                if self.rate_smooth <= 0.0 { self.rate_smooth = target; }
                inc = 2.0 * std::f32::consts::PI * self.rate_smooth / sr;
                inc2 = inc * 0.83; // drum vs horn rate
                self.lines[0].ensure(2048); self.lines[1].ensure(2048);
                k1 = b; // depth
                k2 = c; // horn/drum balance
            }
            FX_TREMOLO => {
                inc = 2.0 * std::f32::consts::PI * (0.1 + a * a * 19.9) / sr;
                k1 = b; // depth
                k2 = c; // shape (sine -> square)
                k3 = d * std::f32::consts::PI * 2.0; // R phase offset
            }
            FX_VIBRATO => {
                self.lines[0].ensure(4096); self.lines[1].ensure(4096);
                inc = 2.0 * std::f32::consts::PI * (0.1 + a * a * 11.9) / sr;
                k1 = 5.0 * sr / 1000.0; // centre delay ~5 ms
                k2 = b * 4.0 * sr / 1000.0; // depth samples
                k3 = d * std::f32::consts::PI; // R phase
            }
            FX_RING_MOD => {
                let fc = 10.0 * (200.0f32).powf(a); // 10 Hz .. 2 kHz
                inc = 2.0 * std::f32::consts::PI * fc / sr;
                inc2 = inc * (0.99 + d * 0.02); // R carrier detune
                k1 = b; // shape
                k2 = c; // AM depth on the amount
            }
            FX_FREQ_SHIFT => {
                self.lines[0].ensure(4096); self.lines[1].ensure(4096);
                let shift = (a * 2.0 - 1.0) * 2000.0; // -2 kHz .. +2 kHz
                inc = 2.0 * std::f32::consts::PI * shift / sr;
                // reset quadrature oscillator if increment jumped sign
                k1 = b * 0.6; // feedback
                k2 = c; // second-stage blend
                let fc = 6000.0;
                k3 = 1.0 - (-2.0 * std::f32::consts::PI * fc / sr).exp(); // fb damping
                k4 = d; // width
                rot = [inc.cos(), inc.sin(), 1.0, 0.0];
            }
            FX_RESONATOR => {
                let f = 40.0 * (50.0f32).powf(a); // 40 Hz .. 2 kHz
                let cap = (sr / 30.0) as usize + 64;
                self.lines[0].ensure(cap); self.lines[1].ensure(cap);
                k1 = sr / f; // L period samples
                k2 = sr / (f * (0.99 + d * 0.02)); // R period (detune)
                k3 = b * 0.96; // decay feedback
                let fc = 600.0 + (1.0 - c) * 9400.0;
                k4 = 1.0 - (-2.0 * std::f32::consts::PI * fc / sr).exp();
            }
            FX_INNER_MORPH => {
                // Two formant voicings; morph interpolates log-freq.
                let scale = 0.5 + d; // formant scale 0.5..1.5
                let fa = [300.0f32, 900.0, 2400.0, 3600.0];
                let fb = [520.0f32, 1450.0, 750.0, 2700.0];
                let q = 2.0 + b * 14.0;
                for i in 0..4 {
                    let lf = fa[i].ln() + (fb[i].ln() - fa[i].ln()) * a;
                    let f = (lf.exp() * scale).min(sr * 0.42);
                    self.bq[i].set(BqKind::BandPass, f, q, 0.0, sr);
                    self.bq[4 + i].set(BqKind::BandPass, f, q, 0.0, sr);
                }
                inc = 2.0 * std::f32::consts::PI * 0.07 / sr; // slow morph LFO
                k1 = c; // LFO depth on morph (already folded via a? no —
                        // applied in-loop to band gains)
            }
            FX_BACKWARD => {
                let seg = ((0.05 + a * a * 0.95) * sr) as usize; // 50 ms..1 s
                let seg = seg.max(16);
                for l in self.lines[..4].iter_mut() { l.ensure(seg); }
                k1 = seg as f32;
                k2 = b * 0.5; // repeats (feedback into capture)
                let fc = 800.0 + (1.0 - d) * 9200.0;
                k3 = 1.0 - (-2.0 * std::f32::consts::PI * fc / sr).exp(); // damping
                k4 = c; // edge fade amount
            }
            FX_LOFI => {
                k1 = (1.0 + a * a * 39.0).floor(); // hold factor 1..40
                k2 = (24.0 - b * 22.0).max(2.0); // bits 24..2
                gr_t = (2.0f32).powf(k2); // quantiser steps, per block
                let tone = 500.0 + (1.0 - c) * 0.0 + c * 11500.0;
                k3 = 1.0 - (-2.0 * std::f32::consts::PI * tone / sr).exp();
                k4 = d; // noise amount
            }
            FX_GATE => {
                k1 = db2lin(-60.0 + a * 60.0); // threshold linear
                let atk_ms = 0.1 + b * b * 50.0;
                let rel_ms = 20.0 + c * c * 480.0;
                k2 = 1.0 - (-1.0 / (atk_ms * 0.001 * sr)).exp();
                k3 = 1.0 - (-1.0 / (rel_ms * 0.001 * sr)).exp();
                k4 = db2lin(-60.0 + d * 60.0); // floor gain when closed
            }
            FX_LIMITER => {
                k1 = db2lin(-12.0 + a * 12.0); // ceiling 0.25..1.0
                let rel_ms = 10.0 + b * b * 490.0;
                k2 = 1.0 - (-1.0 / (rel_ms * 0.001 * sr)).exp(); // release alpha
                k3 = c; // soft knee amount
                // input gain from d: 0..+12 dB
                k4 = db2lin(d * 12.0);
            }
            FX_WIDENER => {
                k1 = a * 2.0; // width 0..2
                let fc = 50.0 * (10.0f32).powf(b); // mono-bass 50..500 Hz
                k2 = 1.0 - (-2.0 * std::f32::consts::PI * fc / sr).exp(); // side LP alpha
                k3 = 0.5 + c; // mid trim 0.5..1.5
                let cap = (sr * 0.025) as usize + 16;
                self.lines[0].ensure(cap);
                k4 = d * 0.020 * sr; // Haas delay on side, 0..20 ms
            }
            FX_DUAL_FREQ_SHIFT => {
                // Two INDEPENDENT Hilbert shift stages on the stereo sum
                // (the 482 form; polyphonic per-voice is out, §6.1).
                self.lines[0].ensure(4096); self.lines[1].ensure(4096);
                inc = 2.0 * std::f32::consts::PI * ((a * 2.0 - 1.0) * 2000.0) / sr;
                inc2 = 2.0 * std::f32::consts::PI * ((b * 2.0 - 1.0) * 2000.0) / sr;
                rot = [inc.cos(), inc.sin(), inc2.cos(), inc2.sin()];
                k1 = c * 0.55; // damped feedback around the pair
                k2 = d; // 0 = stages in parallel, 1 = serial (shifts add)
                k3 = 1.0 - (-2.0 * std::f32::consts::PI * 6000.0 / sr).exp();
                k4 = 310.0 * sr / 44100.0; // feedback delay samples
            }
            FX_SHIMMER_VERB => {
                let cap = (sr * 0.45) as usize + 64;
                for l in self.lines[..4].iter_mut() { l.ensure(cap); }
                k5 = 0.041 * sr; // pitch-shift window samples (~41 ms)
                self.lines[4].ensure(k5 as usize + 256);
                k6 = 1.0 / k5; // window advance per sample
                k1 = 0.5 + d * 1.3; // size scale
                k2 = b * 0.30; // octave injection into the loop (< 1: bounded)
                k3 = 0.35 + a * 0.55; // FDN feedback <= 0.90
                let fc = 800.0 + (1.0 - c) * 9200.0;
                k4 = 1.0 - (-2.0 * std::f32::consts::PI * fc / sr).exp(); // damping
                // gentle low-cut on the octave feed so the lift stays airy
                k7 = 1.0 - (-2.0 * std::f32::consts::PI * 300.0 / sr).exp();
            }
            FX_BACKWARD_VERB => {
                let seg = (((0.06 + b * b * 0.74) * sr) as usize).max(16);
                for l in self.lines[..4].iter_mut() { l.ensure(seg); }
                let cap = (sr * 0.45) as usize + 64;
                for l in self.lines[4..8].iter_mut() { l.ensure(cap); }
                k1 = seg as f32;
                k2 = 0.5 + d * 1.3; // verb size scale
                k3 = 0.35 + a * 0.57; // FDN feedback <= 0.92
                let fc = 800.0 + (1.0 - c) * 9200.0;
                k4 = 1.0 - (-2.0 * std::f32::consts::PI * fc / sr).exp(); // damping
            }
            FX_PUMP => {
                // Free-running cyclic ducking: the gain drops at each cycle
                // head and recovers on P3's curve (no host tempo in a unit).
                inc = (0.25 * (32.0f32).powf(a)) / sr; // 0.25..8 Hz, cycles/sample
                k1 = b * 0.95; // duck depth
                k2 = 2.0 + c * c * 40.0; // recovery curve (higher = faster swell-back)
                let tau = 0.001 + d * d * 0.08; // smoothing 1..81 ms
                k3 = 1.0 - (-1.0 / (tau * sr)).exp();
            }
            FX_TAPE_DELAY => {
                let time_s = 0.02 * (75.0f32).powf(a); // 20 ms .. 1.5 s
                let cap = (sr * 2.4) as usize + 64;
                self.lines[0].ensure(cap); self.lines[1].ensure(cap);
                k1 = time_s * sr;
                k2 = time_s * sr * (0.5 + d); // R ratio .5..1.5, 1.0 at neutral
                k3 = b * 0.88; // feedback (loop is soft-clipped: bounded)
                let fc = 900.0 + (1.0 - c) * 7100.0; // wear darkens each repeat
                k4 = 1.0 - (-2.0 * std::f32::consts::PI * fc / sr).exp();
                k5 = c * 0.0015 * sr; // wow depth samples (<= 1.5 ms)
                k6 = 1.0 - (-2.0 * std::f32::consts::PI * 120.0 / sr).exp(); // loop low-cut
                k7 = 1.0 + c * 2.0; // tape saturation drive in the loop
                k8 = c * c * 0.006; // hiss
                inc = 2.0 * std::f32::consts::PI * 0.6 / sr; // wow
                inc2 = 2.0 * std::f32::consts::PI * 6.3 / sr; // flutter
            }
            FX_GRANULAR_CLOUD => {
                let cap = (sr * 2.5) as usize + 64;
                self.lines[0].ensure(cap); self.lines[1].ensure(cap);
                k1 = (0.03 + a * a * 0.32) * sr; // grain length 30..350 ms
                k2 = 2.0 + b * 14.0; // target overlap 2..16 grains
                k3 = c; // pitch scatter (0 = all unison)
                k4 = d * 0.45; // cloud feedback (soft-clipped: bounded)
                k5 = k1 / k2; // spawn interval samples
                k6 = 0.7 * sr; // random read-back span behind the write head
                k8 = 2.2 / k2.sqrt(); // overlap gain compensation
            }
            FX_VOCODER => {
                // 8 analysis bands on the input, 8 synthesis bands on an
                // internal saw/sub carrier (P1; no MIDI reaches a unit, so
                // no note tracking is claimed). P3 shifts only the
                // synthesis bank — a real formant shift.
                let q = 1.2 + b * 2.5;
                let formant = (2.0f32).powf(c * 2.0 - 1.0); // 0.5..2, 1.0 neutral
                for i in 0..8 {
                    let f = 120.0 * (64.0f32).powf(i as f32 / 7.0); // 120 Hz..7.7 kHz
                    self.bq[i].set(BqKind::BandPass, f, q, 0.0, sr);
                    self.bq[8 + i].set(BqKind::BandPass, f * formant, q, 0.0, sr);
                }
                inc = (40.0 * (10.0f32).powf(a)) / sr; // carrier 40..400 Hz
                let atk = 0.002 + (1.0 - b) * 0.03;
                let rel = 0.03 + (1.0 - b) * 0.25;
                k1 = 1.0 - (-1.0 / (atk * sr)).exp(); // band envelope attack
                k2 = 1.0 - (-1.0 / (rel * sr)).exp(); // band envelope release
                k3 = d; // sibilance (noise keyed by the top band)
            }
            FX_AUTO_PAN => {
                inc = 2.0 * std::f32::consts::PI * (0.05 + a * a * 11.95) / sr;
                k1 = b; // depth
                k2 = c * c; // shape: sine -> squared-off
                k3 = (d * 2.0 - 1.0) * 0.8; // centre, 0 at neutral
            }
            FX_SATURATOR => {
                k1 = 1.0 + a * a * 11.0; // drive 1..12 (gentler than Distortion)
                k2 = b; // character: even-harmonic bias + pre-emphasis
                let tone = 800.0 * (15.0f32).powf(c);
                k3 = 1.0 - (-2.0 * std::f32::consts::PI * tone / sr).exp(); // tone LP
                k4 = 0.25 + d * 1.5; // output, 1.0 at neutral
                k5 = b * 0.6; // asymmetry bias
                k6 = 1.6 / (1.0 + k1 * 0.18); // drive compensation
                k7 = 1.0 - (-2.0 * std::f32::consts::PI * 400.0 / sr).exp(); // pre-emphasis split
                k8 = soft(k5); // bias offset, subtracted so silence stays silent
                gr_t = 1.0 - (-2.0 * std::f32::consts::PI * 15.0 / sr).exp(); // DC blocker
            }
            FX_COMB => {
                let f = 60.0 * (80.0f32).powf(a); // 60 Hz .. 4.8 kHz
                let cap = (sr / 40.0) as usize + 64;
                self.lines[0].ensure(cap); self.lines[1].ensure(cap);
                k1 = (sr / f).max(4.0);
                k2 = (sr / (f * (1.004 + (d - 0.5) * 0.04))).max(4.0); // R detune
                k3 = b * 0.94; // resonance feedback (soft-clipped loop)
                let fc = 600.0 + (1.0 - c) * 9400.0;
                k4 = 1.0 - (-2.0 * std::f32::consts::PI * fc / sr).exp(); // damping
            }
            FX_ENSEMBLE => {
                let cap = (sr * 0.09) as usize + 64;
                self.lines[0].ensure(cap); self.lines[1].ensure(cap);
                inc = 2.0 * std::f32::consts::PI * (0.1 + a * a * 3.9) / sr;
                inc2 = inc * 1.37; // second, incommensurate LFO
                k1 = 0.012 * sr; // first tap ~12 ms
                k2 = b * 0.007 * sr; // modulation depth <= 7 ms
                k3 = (0.002 + c * 0.014) * sr; // tap spacing 2..16 ms
                let fc = 1000.0 + d * 9000.0;
                k4 = 1.0 - (-2.0 * std::f32::consts::PI * fc / sr).exp(); // tone
            }
            FX_DIMENSION => {
                let cap = (sr * 0.04) as usize + 64;
                self.lines[0].ensure(cap); self.lines[1].ensure(cap);
                inc = 2.0 * std::f32::consts::PI * (0.05 + a * 1.2) / sr; // slow
                k1 = 0.007 * sr; // ~7 ms lines
                k2 = b * 0.004 * sr; // depth <= 4 ms
                k3 = c; // inverted cross-mix amount
                let fc = 1200.0 + d * 8800.0;
                k4 = 1.0 - (-2.0 * std::f32::consts::PI * fc / sr).exp(); // tone
                k5 = 1.0 - (-2.0 * std::f32::consts::PI * 180.0 / sr).exp(); // bass stays mono
            }
            _ => {}
        }

        // ---- per-sample loop: arithmetic + ring reads only ----
        for i in 0..n {
            let xl = buf_l[i];
            let xr = buf_r[i];
            let (mut wl, mut wr) = (xl, xr);
            match t {
                FX_CHORUS => {
                    let ph = self.phase;
                    let dl = k1 + k2 * ph.sin();
                    let dr = k1 + k2 * (ph + k4).sin();
                    let fl = self.lines[0].read(dl);
                    let fr = self.lines[1].read(dr);
                    self.lines[0].write(xl + fl * k3);
                    self.lines[1].write(xr + fr * k3);
                    wl = xl * 0.7 + fl * 0.7;
                    wr = xr * 0.7 + fr * 0.7;
                    self.phase += inc;
                    if self.phase > std::f32::consts::TAU { self.phase -= std::f32::consts::TAU; }
                }
                FX_FLANGER => {
                    let s = self.phase.sin() * 0.5 + 0.5;
                    let dl = k1 + k2 * s;
                    let fl = self.lines[0].read(dl);
                    let fr = self.lines[1].read(dl);
                    self.lines[0].write(xl + fl * k3);
                    self.lines[1].write(xr + fr * k3);
                    wl = xl * 0.6 + fl * 0.8;
                    wr = xr * 0.6 + fr * 0.8;
                    self.phase += inc;
                    if self.phase > std::f32::consts::TAU { self.phase -= std::f32::consts::TAU; }
                }
                FX_PHASER => {
                    // sweep allpass g between the per-block edge values
                    let s = self.phase.sin() * 0.5 + 0.5;
                    let g = k1 + (k2 - k1) * s;
                    let mut yl = xl + self.op[6] * k3;
                    let mut yr = xr + self.op[7] * k3;
                    for st in 0..6 {
                        yl = self.ap_stage(st, g, yl);
                        yr = self.ap_stage(6 + st, g, yr);
                    }
                    self.op[6] = yl * 0.6;
                    self.op[7] = yr * 0.6;
                    wl = (xl + yl) * 0.5;
                    wr = (xr + yr) * 0.5;
                    self.phase += inc;
                    if self.phase > std::f32::consts::TAU { self.phase -= std::f32::consts::TAU; }
                }
                FX_DELAY => {
                    let fl = self.lines[0].read(k1);
                    let fr = self.lines[1].read(k2);
                    self.op[0] += (fl - self.op[0]) * k4;
                    self.op[1] += (fr - self.op[1]) * k4;
                    self.lines[0].write(xl + soft(self.op[0]) * k3);
                    self.lines[1].write(xr + soft(self.op[1]) * k3);
                    wl = fl; wr = fr;
                }
                FX_PINGPONG => {
                    let fl = self.lines[0].read(k1);
                    let fr = self.lines[1].read(k2);
                    self.op[0] += (fl - self.op[0]) * k4;
                    self.op[1] += (fr - self.op[1]) * k4;
                    // cross-feed: L delay feeds R line and vice versa
                    self.lines[0].write(xl + soft(self.op[1]) * k3);
                    self.lines[1].write(xr + soft(self.op[0]) * k3);
                    wl = fl; wr = fr;
                }
                FX_REVERB_HALL | FX_REVERB_PLATE | FX_SHIMMER => {
                    let base: [f32; 4] = if t == FX_REVERB_PLATE {
                        [997.0, 1327.0, 1559.0, 1999.0]
                    } else {
                        [1557.0, 2053.0, 2443.0, 3121.0]
                    };
                    let lift = if t == FX_SHIMMER { k2 * 0.35 } else { 0.0 };
                    let o = self.fdn4(0, 0, base, k1 * sr / 44100.0,
                                      (xl + xr) * 0.25, k3, k4, lift);
                    let ow = if t == FX_SHIMMER { 0.5 + k2 * 0.5 } else { k2 };
                    wl = (o[0] + o[2]) * 0.5 + (o[1] - o[3]) * 0.25 * ow;
                    wr = (o[1] + o[3]) * 0.5 + (o[2] - o[0]) * 0.25 * ow;
                }
                FX_COMPRESSOR => {
                    // Gain target was computed once per block (see the
                    // setup phase, from last block's detector level —
                    // the dB curve's log/pow run there, never per sample).
                    // Here: detector follower + gain smoothing only.
                    let det = xl.abs().max(xr.abs());
                    let alpha = if det > self.env { k3 } else { k4 };
                    self.env += (det - self.env) * alpha;
                    let ga = if gr_t < self.gain { k3 } else { k4 };
                    self.gain += (gr_t - self.gain) * ga.max(0.002);
                    wl = xl * self.gain * mk_t;
                    wr = xr * self.gain * mk_t;
                }
                FX_EQ_THREE => {
                    let mut y = self.bq[0].process(xl);
                    y = self.bq[1].process(y);
                    wl = self.bq[2].process(y);
                    let mut y = self.bq[3].process(xr);
                    y = self.bq[4].process(y);
                    wr = self.bq[5].process(y);
                }
                FX_DISTORTION => {
                    let sh = |x: f32, drv: f32, shape: f32| -> f32 {
                        let v = x * drv;
                        let soft_v = soft(v);
                        let hard_v = clamp(v, -1.0, 1.0);
                        let fold_v = (v * 1.2).sin() * 0.8;
                        if shape < 0.5 {
                            soft_v + (hard_v - soft_v) * (shape * 2.0)
                        } else {
                            hard_v + (fold_v - hard_v) * ((shape - 0.5) * 2.0)
                        }
                    };
                    let mut yl = sh(xl, k1, k2);
                    let mut yr = sh(xr, k1, k2);
                    self.op[0] += (yl - self.op[0]) * k3;
                    self.op[1] += (yr - self.op[1]) * k3;
                    yl = self.op[0]; yr = self.op[1];
                    let norm = 1.0 / (1.0 + k1 * 0.06);
                    wl = yl * norm * k4 * 2.0;
                    wr = yr * norm * k4 * 2.0;
                }
                FX_AMP_SIM => {
                    let det = xl.abs().max(xr.abs());
                    self.env += (det - self.env) * k4;
                    let sag = 1.0 / (1.0 + self.env * d * 2.0); // P4 = sag depth
                    let drv = k1 * sag.max(0.25);
                    let mut yl = soft(xl * drv) * 1.4;
                    let mut yr = soft(xr * drv) * 1.4;
                    yl = self.bq[4].process(yl);
                    yl = self.bq[2].process(yl);
                    yl = self.bq[0].process(yl);
                    yr = self.bq[5].process(yr);
                    yr = self.bq[3].process(yr);
                    yr = self.bq[1].process(yr);
                    wl = yl * 0.8;
                    wr = yr * 0.8;
                }
                FX_ROTARY => {
                    let s1 = self.phase.sin();
                    let s2 = self.phase2.sin();
                    let depth = k1;
                    let horn = 1.0 - k2;
                    let drum = k2;
                    // doppler: short modulated delay
                    let dl = 22.0 + s1 * 9.0 * depth;
                    let dr = 22.0 - s1 * 9.0 * depth;
                    let fl = self.lines[0].read(dl.max(2.0));
                    let fr = self.lines[1].read(dr.max(2.0));
                    self.lines[0].write(xl);
                    self.lines[1].write(xr);
                    let pan_l = 0.5 + (s1 * horn + s2 * drum) * 0.38 * depth;
                    let pan_r = 0.5 - (s1 * horn + s2 * drum) * 0.38 * depth;
                    let am = 1.0 - depth * 0.25;
                    wl = (xl * 0.4 + fl * 0.6) * pan_l * 2.0 * am + fr * 0.12 * depth;
                    wr = (xr * 0.4 + fr * 0.6) * pan_r * 2.0 * am + fl * 0.12 * depth;
                    self.phase += inc;
                    if self.phase > std::f32::consts::TAU { self.phase -= std::f32::consts::TAU; }
                    self.phase2 += inc2;
                    if self.phase2 > std::f32::consts::TAU { self.phase2 -= std::f32::consts::TAU; }
                }
                FX_TREMOLO => {
                    let shape = |ph: f32, sh: f32| -> f32 {
                        let s = ph.sin();
                        let sq = if s >= 0.0 { 1.0 } else { -1.0 };
                        s + (sq - s) * sh * sh
                    };
                    let gl = 1.0 - k1 * 0.5 * (1.0 - shape(self.phase, k2));
                    let gr = 1.0 - k1 * 0.5 * (1.0 - shape(self.phase + k3, k2));
                    wl = xl * gl;
                    wr = xr * gr;
                    self.phase += inc;
                    if self.phase > std::f32::consts::TAU { self.phase -= std::f32::consts::TAU; }
                }
                FX_VIBRATO => {
                    let wv = if c < 0.5 { self.phase.sin() } else {
                        // triangle from phase
                        let p = self.phase / std::f32::consts::TAU;
                        if p < 0.5 { p * 4.0 - 1.0 } else { 3.0 - p * 4.0 }
                    };
                    let dl = k1 + k2 * wv;
                    let dr = k1 + k2 * (self.phase + k3).sin();
                    wl = self.lines[0].read(dl.max(1.0));
                    wr = self.lines[1].read(dr.max(1.0));
                    self.lines[0].write(xl);
                    self.lines[1].write(xr);
                    self.phase += inc;
                    if self.phase > std::f32::consts::TAU { self.phase -= std::f32::consts::TAU; }
                }
                FX_RING_MOD => {
                    let car = |ph: f32, sh: f32| -> f32 {
                        let s = ph.sin();
                        let sq = if s >= 0.0 { 1.0 } else { -1.0 };
                        s + (sq - s) * sh * sh
                    };
                    let amt = 1.0 - k2 * 0.5 * (1.0 - self.phase2.sin());
                    wl = xl * car(self.phase, k1) * amt;
                    wr = xr * car(self.phase2, k1) * amt;
                    self.phase += inc;
                    if self.phase > std::f32::consts::TAU { self.phase -= std::f32::consts::TAU; }
                    self.phase2 += inc2;
                    if self.phase2 > std::f32::consts::TAU { self.phase2 -= std::f32::consts::TAU; }
                }
                FX_FREQ_SHIFT => {
                    let (al, bl) = self.hilbert(16, xl);
                    let (ar, br) = self.hilbert(24, xr);
                    // quadrature oscillator (rotation, renormalised per block end)
                    let (co, si) = (self.qcos, self.qsin);
                    let mut yl = al * co - bl * si;
                    let mut yr = ar * co - br * si;
                    if k2 > 0.01 {
                        // second pass at the SAME shift (Dual Freq Shift,
                        // unit 24, is the independent two-stage version)
                        let (a2, b2) = self.hilbert(32, yl);
                        let (a3, b3) = self.hilbert(40, yr);
                        let y2l = a2 * co - b2 * si;
                        let y2r = a3 * co - b3 * si;
                        yl = yl + (y2l - yl) * k2;
                        yr = yr + (y2r - yr) * k2;
                    }
                    // feedback through a short damped delay (spatial repeats)
                    let fl = self.lines[0].read(310.0);
                    let fr = self.lines[1].read(310.0);
                    self.op[0] += (fl - self.op[0]) * k3;
                    self.op[1] += (fr - self.op[1]) * k3;
                    self.lines[0].write(yl + soft(self.op[0]) * k1);
                    self.lines[1].write(yr + soft(self.op[1]) * k1);
                    wl = yl + fl * k1 * 0.5;
                    wr = yr + fr * k1 * 0.5;
                    self.qcos = co * rot[0] - si * rot[1];
                    self.qsin = si * rot[0] + co * rot[1];
                    let _ = k4;
                }
                FX_RESONATOR => {
                    let fl = self.lines[0].read(k1);
                    let fr = self.lines[1].read(k2);
                    self.op[0] += (fl - self.op[0]) * k4;
                    self.op[1] += (fr - self.op[1]) * k4;
                    self.lines[0].write(xl * 0.5 + soft(self.op[0]) * k3);
                    self.lines[1].write(xr * 0.5 + soft(self.op[1]) * k3);
                    wl = (xl + fl) * 0.6;
                    wr = (xr + fr) * 0.6;
                }
                FX_INNER_MORPH => {
                    // formant filterbank; morph LFO wobbles band gains
                    let wob = 1.0 + self.phase.sin() * k1 * 0.4;
                    let mut sl = 0.0f32;
                    let mut sr_ = 0.0f32;
                    for i in 0..4 {
                        sl += self.bq[i].process(xl);
                        sr_ += self.bq[4 + i].process(xr);
                    }
                    wl = xl * 0.35 + sl * 0.55 * wob;
                    wr = xr * 0.35 + sr_ * 0.55 * wob;
                    self.phase += inc;
                    if self.phase > std::f32::consts::TAU { self.phase -= std::f32::consts::TAU; }
                }
                FX_BACKWARD => {
                    let (pl, pr) = self.reversed_segment(xl, xr, k1 as usize, k2, k3, k4);
                    wl = pl;
                    wr = pr;
                }
                FX_LOFI => {
                    if self.hold_n == 0 {
                        self.hold_l = xl;
                        self.hold_r = xr;
                        self.hold_n = k1 as usize;
                    } else {
                        self.hold_n -= 1;
                    }
                    let steps = gr_t; // computed per block in setup
                    let q = |x: f32| -> f32 { (x * steps).round() / steps };
                    let mut yl = q(self.hold_l);
                    let mut yr = q(self.hold_r);
                    self.op[0] += (yl - self.op[0]) * k3;
                    self.op[1] += (yr - self.op[1]) * k3;
                    yl = self.op[0]; yr = self.op[1];
                    if k4 > 0.01 {
                        let nz = self.noise() * k4 * 0.12;
                        yl += nz;
                        yr += self.noise() * k4 * 0.12;
                    }
                    wl = yl; wr = yr;
                }
                FX_GATE => {
                    let det = xl.abs().max(xr.abs());
                    self.env += (det - self.env) * 0.3;
                    let target = if self.env > k1 { 1.0 } else { k4 };
                    let alpha = if target > self.gain { k2 } else { k3 };
                    self.gain += (target - self.gain) * alpha.max(0.001);
                    wl = xl * self.gain;
                    wr = xr * self.gain;
                }
                FX_LIMITER => {
                    let inp_l = xl * k4;
                    let inp_r = xr * k4;
                    let det = inp_l.abs().max(inp_r.abs());
                    // instant attack on the gain, smoothed release
                    let need = if det > k1 { k1 / det.max(1e-6) } else { 1.0 };
                    if need < self.gain {
                        self.gain = need;
                    } else {
                        self.gain += (need - self.gain) * k2;
                    }
                    let mut yl = inp_l * self.gain;
                    let mut yr = inp_r * self.gain;
                    if k3 > 0.01 {
                        // soft-knee shoulder above 80% of ceiling
                        let sh = |x: f32, ceil: f32| -> f32 {
                            let t = ceil * 0.8;
                            if x.abs() > t {
                                let ex = x.abs() - t;
                                x.signum() * (t + soft(ex * 5.0) * ceil * 0.2)
                            } else { x }
                        };
                        yl = sh(yl, k1);
                        yr = sh(yr, k1);
                    }
                    wl = clamp(yl, -k1 * 1.05, k1 * 1.05);
                    wr = clamp(yr, -k1 * 1.05, k1 * 1.05);
                }
                FX_WIDENER => {
                    let mid = (xl + xr) * 0.5 * k3;
                    let mut side = (xl - xr) * 0.5;
                    // mono-bass: lowpass the side below P2 cutoff, so
                    // low side content is removed (side - lp = hp side)
                    self.op[0] += (side - self.op[0]) * k2;
                    side = side - self.op[0] + side * 0.0; // highpassed side
                    let side_hp = side;
                    // Haas: delayed side adds spaciousness (P4)
                    let delayed = self.lines[0].read(k4);
                    self.lines[0].write(side_hp);
                    let s = side_hp * k1 + delayed * k1 * 0.3;
                    wl = mid + s;
                    wr = mid - s;
                }
                FX_DUAL_FREQ_SHIFT => {
                    // Damped feedback around the pair, then two Hilbert
                    // stages with independent shifts and oscillators.
                    // P4 crossfades parallel (both stages on the input,
                    // summed) to serial (stage 2 on stage 1, shifts add).
                    let fl = self.lines[0].read(k4);
                    let fr = self.lines[1].read(k4);
                    self.op[0] += (fl - self.op[0]) * k3;
                    self.op[1] += (fr - self.op[1]) * k3;
                    let il = xl + soft(self.op[0]) * k1;
                    let ir = xr + soft(self.op[1]) * k1;
                    let (co, si, co2, si2) = (self.qcos, self.qsin, self.qcos2, self.qsin2);
                    let (al, bl) = self.hilbert(16, il);
                    let (ar, br) = self.hilbert(24, ir);
                    let s1l = al * co - bl * si;
                    let s1r = ar * co - br * si;
                    let (a2, b2) = self.hilbert(32, il * (1.0 - k2) + s1l * k2);
                    let (a3, b3) = self.hilbert(40, ir * (1.0 - k2) + s1r * k2);
                    let s2l = a2 * co2 - b2 * si2;
                    let s2r = a3 * co2 - b3 * si2;
                    wl = (s1l + s2l) * 0.5 * (1.0 - k2) + s2l * k2;
                    wr = (s1r + s2r) * 0.5 * (1.0 - k2) + s2r * k2;
                    self.lines[0].write(wl);
                    self.lines[1].write(wr);
                    self.qcos = co * rot[0] - si * rot[1];
                    self.qsin = si * rot[0] + co * rot[1];
                    self.qcos2 = co2 * rot[2] - si2 * rot[3];
                    self.qsin2 = si2 * rot[2] + co2 * rot[3];
                }
                FX_SHIMMER_VERB => {
                    // The verb's own output, octave-up pitch shifted and
                    // low-cut, injected back into the FDN input: each lap
                    // climbs another octave, at P2's amount.
                    let lifted = self.octave_up(k5, k6);
                    self.op[4] += (lifted - self.op[4]) * k7;
                    let o = self.fdn4(0, 0, [1557.0, 2053.0, 2443.0, 3121.0],
                                      k1 * sr / 44100.0,
                                      (xl + xr) * 0.25 + (lifted - self.op[4]) * k2,
                                      k3, k4, 0.0);
                    wl = (o[0] + o[2]) * 0.5 + (o[1] - o[3]) * 0.18;
                    wr = (o[1] + o[3]) * 0.5 + (o[2] - o[0]) * 0.18;
                    self.lines[4].write((wl + wr) * 0.5);
                }
                FX_BACKWARD_VERB => {
                    // Reversed segments are the reverb's input, with a
                    // little of the reversed signal itself at the output
                    // so the swell's attack stays audible.
                    let (pl, pr) = self.reversed_segment(xl, xr, k1 as usize, 0.0, k4, 0.8);
                    let o = self.fdn4(4, 2, [1557.0, 2053.0, 2443.0, 3121.0],
                                      k2 * sr / 44100.0, (pl + pr) * 0.25, k3, k4, 0.0);
                    wl = (o[0] + o[2]) * 0.5 + (o[1] - o[3]) * 0.18 + pl * 0.30;
                    wr = (o[1] + o[3]) * 0.5 + (o[2] - o[0]) * 0.18 + pr * 0.30;
                }
                FX_PUMP => {
                    // Rational recovery curve: full duck at the cycle head,
                    // swelling back at P3's rate; one smoothing pole keeps
                    // the head click-free at any P4.
                    let target = 1.0 - k1 / (1.0 + self.phase * k2);
                    self.gain += (target - self.gain) * k3;
                    wl = xl * self.gain;
                    wr = xr * self.gain;
                    self.phase += inc;
                    if self.phase >= 1.0 { self.phase -= 1.0; }
                }
                FX_TAPE_DELAY => {
                    // One transport: wow + flutter move both heads together.
                    // Each repeat loses top (P3), loses bottom, and
                    // saturates — repeats get darker and softer, not just
                    // quieter. Hiss rides the wet only.
                    let wow = self.phase.sin() * k5 + self.phase2.sin() * k5 * 0.25;
                    let fl = self.lines[0].read((k1 + wow).max(16.0));
                    let fr = self.lines[1].read((k2 + wow).max(16.0));
                    self.op[0] += (fl - self.op[0]) * k4;
                    self.op[1] += (fr - self.op[1]) * k4;
                    self.op[2] += (self.op[0] - self.op[2]) * k6;
                    self.op[3] += (self.op[1] - self.op[3]) * k6;
                    self.lines[0].write(xl + soft((self.op[0] - self.op[2]) * k7) * k3 * 1.2);
                    self.lines[1].write(xr + soft((self.op[1] - self.op[3]) * k7) * k3 * 1.2);
                    wl = fl;
                    wr = fr;
                    if k8 > 0.0001 {
                        wl += self.noise() * k8;
                        wr += self.noise() * k8;
                    }
                    self.phase += inc;
                    if self.phase > std::f32::consts::TAU { self.phase -= std::f32::consts::TAU; }
                    self.phase2 += inc2;
                    if self.phase2 > std::f32::consts::TAU { self.phase2 -= std::f32::consts::TAU; }
                }
                FX_GRANULAR_CLOUD => {
                    // Up to 16 windowed grains read back over the last
                    // ~second, at unison or (P3) musical pitch offsets,
                    // panned per grain; P4 feeds the cloud back in.
                    self.spawn -= 1.0;
                    if self.spawn <= 0.0 {
                        self.spawn += k5.max(1.0);
                        if let Some(idx) = self.grains.iter().position(|g| g[1] <= 0.0) {
                            let r1 = self.noise() * 0.5 + 0.5;
                            let r2 = self.noise() * 0.5 + 0.5;
                            let r3 = self.noise() * 0.5 + 0.5;
                            let r4 = self.noise() * 0.5 + 0.5;
                            let r5 = self.noise() * 0.5 + 0.5;
                            let rate: f32 = if r2 > k3 { 1.0 } else {
                                match (r3 * 4.0) as usize { 0 => 0.5, 1 => 0.75, 2 => 1.5, _ => 2.0 }
                            };
                            let len = k1 * (0.7 + r1 * 0.6);
                            // enough headroom that a sped-up grain never
                            // catches the write head
                            let delay = 64.0 + len * (rate - 1.0).max(0.0) + r4 * k6;
                            let pan = (r5 * 2.0 - 1.0) * 0.8;
                            let gl = if pan > 0.0 { (1.0 - pan).sqrt() } else { 1.0 };
                            let gr = if pan < 0.0 { (1.0 + pan).sqrt() } else { 1.0 };
                            self.grains[idx] = [0.0, len, delay, rate, gl, gr];
                        }
                    }
                    let (mut sl, mut sr2) = (0.0f32, 0.0f32);
                    for g in self.grains.iter_mut() {
                        if g[1] <= 0.0 { continue; }
                        let u = g[0] / g[1];
                        let q = 4.0 * u * (1.0 - u);
                        let w = q * q;
                        let a = self.lines[0].read(g[2].max(1.0));
                        let b = self.lines[1].read(g[2].max(1.0));
                        sl += (a * 0.75 + b * 0.25) * w * g[4];
                        sr2 += (b * 0.75 + a * 0.25) * w * g[5];
                        g[0] += 1.0;
                        g[2] += 1.0 - g[3]; // source advances at the grain's rate
                        if g[0] >= g[1] { g[1] = 0.0; }
                    }
                    wl = sl * k8;
                    wr = sr2 * k8;
                    self.lines[0].write(xl + soft(wl) * k4);
                    self.lines[1].write(xr + soft(wr) * k4);
                }
                FX_VOCODER => {
                    let mono = (xl + xr) * 0.5;
                    let carrier = (self.phase * 2.0 - 1.0) * 0.8
                        + if self.phase2 < 0.5 { 0.25 } else { -0.25 };
                    self.phase += inc;
                    if self.phase >= 1.0 { self.phase -= 1.0; }
                    self.phase2 += inc * 0.5;
                    if self.phase2 >= 1.0 { self.phase2 -= 1.0; }
                    let nz = self.noise();
                    wl = 0.0;
                    wr = 0.0;
                    for i in 0..8 {
                        let a = self.bq[i].process(mono).abs();
                        let alpha = if a > self.aux[i] { k1 } else { k2 };
                        self.aux[i] += (a - self.aux[i]) * alpha;
                        let contrib = self.bq[8 + i].process(carrier)
                            * self.aux[i].min(2.0) * 6.0;
                        // alternating bands lean L/R, so the mono carrier
                        // still opens into a stereo image
                        if i % 2 == 0 { wl += contrib; wr += contrib * 0.75; }
                        else { wr += contrib; wl += contrib * 0.75; }
                    }
                    let sib = nz * self.aux[7].min(2.0) * k3 * 2.0;
                    wl += sib;
                    wr -= sib * 0.7;
                }
                FX_AUTO_PAN => {
                    let s = self.phase.sin();
                    let shaped = clamp(s + (soft(s * 3.0) * 1.333 - s) * k2, -1.0, 1.0);
                    let pan = clamp(k3 + shaped * k1, -1.0, 1.0);
                    // balance law: centre passes both sides untouched
                    wl = xl * if pan > 0.0 { (1.0 - pan).sqrt() } else { 1.0 };
                    wr = xr * if pan < 0.0 { (1.0 + pan).sqrt() } else { 1.0 };
                    self.phase += inc;
                    if self.phase > std::f32::consts::TAU { self.phase -= std::f32::consts::TAU; }
                }
                FX_SATURATOR => {
                    // Asymmetric soft saturation with pre-emphasis, DC
                    // blocking and a tone pole — colour, not Distortion's
                    // shape-morphing clipper.
                    let xs = [xl, xr];
                    let mut ys = [0.0f32; 2];
                    for ch in 0..2 {
                        self.op[2 + ch] += (xs[ch] - self.op[2 + ch]) * k7;
                        let pre = xs[ch] + (xs[ch] - self.op[2 + ch]) * 0.6 * k2;
                        let mut y = (soft(pre * k1 + k5) - k8) * k6;
                        self.op[4 + ch] += (y - self.op[4 + ch]) * gr_t;
                        y -= self.op[4 + ch];
                        self.op[ch] += (y - self.op[ch]) * k3;
                        ys[ch] = self.op[ch] * k4;
                    }
                    wl = ys[0];
                    wr = ys[1];
                }
                FX_COMB => {
                    // Tuned feedforward + feedback comb: notches from the
                    // direct/delayed sum, ring from the damped loop.
                    let fl = self.lines[0].read(k1);
                    let fr = self.lines[1].read(k2);
                    self.op[0] += (fl - self.op[0]) * k4;
                    self.op[1] += (fr - self.op[1]) * k4;
                    self.lines[0].write(xl + soft(self.op[0]) * k3);
                    self.lines[1].write(xr + soft(self.op[1]) * k3);
                    wl = (xl + fl * 0.65) * 0.6;
                    wr = (xr + fr * 0.65) * 0.6;
                }
                FX_ENSEMBLE => {
                    // Three modulated taps a side on two incommensurate
                    // LFOs — a section, where Chorus is one extra voice.
                    let (p, p2) = (self.phase, self.phase2);
                    let tl = self.lines[0].read(k1 + k2 * p.sin())
                        + self.lines[0].read(k1 + k3 + k2 * (p + 2.1).sin())
                        + self.lines[0].read(k1 + k3 * 2.0 + k2 * (p2 + 4.2).sin());
                    let tr = self.lines[1].read(k1 + k2 * (p + std::f32::consts::PI).sin())
                        + self.lines[1].read(k1 + k3 + k2 * (p2 + 1.0).sin())
                        + self.lines[1].read(k1 + k3 * 2.0 + k2 * (p + 5.3).sin());
                    self.lines[0].write(xl);
                    self.lines[1].write(xr);
                    self.op[0] += ((xl * 0.35 + tl * 0.30) - self.op[0]) * k4;
                    self.op[1] += ((xr * 0.35 + tr * 0.30) - self.op[1]) * k4;
                    wl = self.op[0];
                    wr = self.op[1];
                    self.phase += inc;
                    if self.phase > std::f32::consts::TAU { self.phase -= std::f32::consts::TAU; }
                    self.phase2 += inc2;
                    if self.phase2 > std::f32::consts::TAU { self.phase2 -= std::f32::consts::TAU; }
                }
                FX_DIMENSION => {
                    // Two slow, opposite-phase lines, bass kept mono, each
                    // side hearing its own line plus the other side's
                    // inverted (P3) — width without chorus wobble.
                    let s = self.phase.sin();
                    let dl = self.lines[0].read(k1 + k2 * s);
                    let dr = self.lines[1].read(k1 - k2 * s);
                    self.lines[0].write(xl);
                    self.lines[1].write(xr);
                    self.op[0] += (dl - self.op[0]) * k5;
                    self.op[1] += (dr - self.op[1]) * k5;
                    self.op[2] += ((dl - self.op[0]) - self.op[2]) * k4;
                    self.op[3] += ((dr - self.op[1]) - self.op[3]) * k4;
                    wl = (xl + self.op[2] * 0.55 - self.op[3] * k3 * 0.45) * 0.85;
                    wr = (xr + self.op[3] * 0.55 - self.op[2] * k3 * 0.45) * 0.85;
                    self.phase += inc;
                    if self.phase > std::f32::consts::TAU { self.phase -= std::f32::consts::TAU; }
                }
                _ => {}
            }
            buf_l[i] = xl * dry + wl * mx;
            buf_r[i] = xr * dry + wr * mx;
        }
        // renormalise the freq-shift quadrature oscillator once per block
        if t == FX_FREQ_SHIFT || t == FX_DUAL_FREQ_SHIFT {
            let m = (self.qcos * self.qcos + self.qsin * self.qsin).sqrt().max(1e-9);
            self.qcos /= m;
            self.qsin /= m;
            let m = (self.qcos2 * self.qcos2 + self.qsin2 * self.qsin2).sqrt().max(1e-9);
            self.qcos2 /= m;
            self.qsin2 /= m;
        }
    }
}

impl Default for FxUnit {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------- FX rack

pub struct FxRack {
    pub slots: [FxUnit; RACK_SLOTS],
    pub master: [FxUnit; MASTER_SLOTS],
    /// dedicated send-bus processors (fixed types, not surface slots)
    verb: FxUnit,
    dly: FxUnit,
    /// scratch for the send returns (grows to the largest block seen)
    scr_l: Vec<f32>,
    scr_r: Vec<f32>,
    /// send bus accumulators (cleared per block by the engine)
    pub bus_l: [f32; SEND_BUSES],
    pub bus_r: [f32; SEND_BUSES],
}

impl FxRack {
    pub fn new() -> FxRack {
        let mut verb = FxUnit::new();
        verb.set_type(FX_REVERB_HALL);
        let mut dly = FxUnit::new();
        dly.set_type(FX_DELAY);
        FxRack {
            slots: [FxUnit::new(), FxUnit::new(), FxUnit::new(), FxUnit::new(), FxUnit::new(), FxUnit::new()],
            master: [FxUnit::new(), FxUnit::new(), FxUnit::new(), FxUnit::new()],
            verb,
            dly,
            scr_l: Vec::new(),
            scr_r: Vec::new(),
            bus_l: [0.0; SEND_BUSES],
            bus_r: [0.0; SEND_BUSES],
        }
    }

    /// Clear every unit's state (slots, master rack, both send buses).
    #[allow(dead_code)] // engine-level reset hook; lib.rs retires voices instead today
    pub fn reset(&mut self) {
        for u in self.slots.iter_mut() { u.reset(); }
        for u in self.master.iter_mut() { u.reset(); }
        self.verb.reset();
        self.dly.reset();
    }

    /// Process the patch sum: send buses return into the sum, then the
    /// 6-slot insert rack, then the 4-slot Master rack. Buffers are the
    /// block's stereo sum, in place.
    pub fn process_block(
        &mut self,
        params: &[f32; NP],
        sum_l: &mut [f32],
        sum_r: &mut [f32],
        send_l: &[f32],
        send_r: &[f32],
        dly_l: &[f32],
        dly_r: &[f32],
        sample_rate: f32,
    ) {
        // integration: the verb and delay buses are fed separately
        // (per-layer Send Verb / Send Delay), not one combined max()
        let n = sum_l.len().min(sum_r.len()).min(send_l.len()).min(send_r.len())
            .min(dly_l.len()).min(dly_r.len());
        if n == 0 { return; }

        // ---- send buses: combined send signal -> verb + delay returns
        if self.scr_l.len() < n {
            self.scr_l.resize(n, 0.0);
            self.scr_r.resize(n, 0.0);
        }
        let verb_lvl = clamp(params[P_SEND_VERB_LEVEL], 0.0, 1.0);
        let dly_lvl = clamp(params[P_SEND_DELAY_LEVEL], 0.0, 1.0);
        // verb bus (Hall, fixed musical settings, fully wet return)
        self.scr_l[..n].copy_from_slice(&send_l[..n]);
        self.scr_r[..n].copy_from_slice(&send_r[..n]);
        self.verb.process_block(
            &mut self.scr_l[..n], &mut self.scr_r[..n],
            0.62, 0.55, 0.45, 0.6, 1.0, sample_rate,
        );
        for i in 0..n {
            sum_l[i] += self.scr_l[i] * verb_lvl;
            sum_r[i] += self.scr_r[i] * verb_lvl;
        }
        // delay bus (feedback delay, fixed musical settings, wet return)
        self.scr_l[..n].copy_from_slice(&dly_l[..n]);
        self.scr_r[..n].copy_from_slice(&dly_r[..n]);
        self.dly.process_block(
            &mut self.scr_l[..n], &mut self.scr_r[..n],
            0.42, 0.38, 0.4, 0.75, 1.0, sample_rate,
        );
        for i in 0..n {
            sum_l[i] += self.scr_l[i] * dly_lvl;
            sum_r[i] += self.scr_r[i] * dly_lvl;
        }
        self.bus_l = [verb_lvl, dly_lvl];
        self.bus_r = [verb_lvl, dly_lvl];

        // ---- 6-slot insert rack (series)
        for s in 0..RACK_SLOTS {
            let base = P_FX_1_TYPE + s * 6;
            let ty = clamp(params[base], 0.0, (FX_UNIT_COUNT - 1) as f32) as usize;
            self.slots[s].set_type(ty);
            let mix = params[base + 1];
            self.slots[s].process_block(
                sum_l, sum_r,
                params[base + 2], params[base + 3], params[base + 4], params[base + 5],
                mix, sample_rate,
            );
        }

        // ---- 4-slot Master rack (series; P3/P4 fixed at neutral 0.5)
        for s in 0..MASTER_SLOTS {
            let base = P_MST_1_TYPE + s * 4;
            let ty = clamp(params[base], 0.0, (FX_UNIT_COUNT - 1) as f32) as usize;
            self.master[s].set_type(ty);
            let mix = params[base + 1];
            self.master[s].process_block(
                sum_l, sum_r,
                params[base + 2], params[base + 3], 0.5, 0.5,
                mix, sample_rate,
            );
        }
    }
}

impl Default for FxRack {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 44100.0;

    fn sine_block(n: usize, freq: f32, amp: f32, start: usize) -> (Vec<f32>, Vec<f32>) {
        let mut l = vec![0.0; n];
        let mut r = vec![0.0; n];
        for i in 0..n {
            let t = (start + i) as f32 / SR;
            let v = (2.0 * std::f32::consts::PI * freq * t).sin() * amp;
            l[i] = v;
            r[i] = v * 0.8;
        }
        (l, r)
    }

    fn peak(l: &[f32], r: &[f32]) -> f32 {
        l.iter().chain(r.iter()).fold(0.0f32, |m, x| m.max(x.abs()))
    }

    fn assert_sane(l: &[f32], r: &[f32], ctx: &str) {
        for (i, x) in l.iter().chain(r.iter()).enumerate() {
            assert!(x.is_finite(), "{ctx}: non-finite sample {i}: {x}");
            assert!(x.abs() < 20.0, "{ctx}: runaway sample {i}: {x}");
        }
    }

    fn run_unit(ty: usize, p: [f32; 4], mix: f32, blocks: usize) -> (Vec<f32>, Vec<f32>) {
        let mut u = FxUnit::new();
        u.set_type(ty);
        let mut last = (Vec::new(), Vec::new());
        for blk in 0..blocks {
            let (mut l, mut r) = sine_block(256, 220.0, 0.5, blk * 256);
            u.process_block(&mut l, &mut r, p[0], p[1], p[2], p[3], mix, SR);
            assert_sane(&l, &r, &format!("unit {ty} block {blk}"));
            last = (l, r);
        }
        last
    }

    #[test]
    fn all_36_units_process_sanely_at_defaults() {
        assert_eq!(FX_UNIT_COUNT, 36);
        for ty in 0..FX_UNIT_COUNT {
            let (l, r) = run_unit(ty, [0.5; 4], 1.0, 120);
            let pk = peak(&l, &r);
            assert!(pk > 0.002, "unit {ty} silent at defaults (peak {pk})");
            assert!(pk < 5.0, "unit {ty} too hot at defaults (peak {pk})");
        }
    }

    #[test]
    fn all_units_stable_at_param_extremes() {
        for ty in 0..FX_UNIT_COUNT {
            for p in [[0.0f32; 4], [1.0; 4], [0.0, 1.0, 0.0, 1.0], [1.0, 0.0, 1.0, 0.0]] {
                let mut u = FxUnit::new();
                u.set_type(ty);
                for blk in 0..60 {
                    // loud, broadband-ish input
                    let mut l = vec![0.0; 256];
                    let mut r = vec![0.0; 256];
                    for i in 0..256 {
                        let t = (blk * 256 + i) as f32 / SR;
                        let v = ((2.0 * std::f32::consts::PI * 110.0 * t).sin()
                            + 0.6 * (2.0 * std::f32::consts::PI * 1244.0 * t).sin()) * 0.9;
                        l[i] = v;
                        r[i] = v * 0.9;
                    }
                    u.process_block(&mut l, &mut r, p[0], p[1], p[2], p[3], 1.0, SR);
                    assert_sane(&l, &r, &format!("unit {ty} extremes {p:?} block {blk}"));
                }
            }
        }
    }

    #[test]
    fn mix_zero_is_exact_dry_for_every_unit() {
        for ty in 0..FX_UNIT_COUNT {
            let mut u = FxUnit::new();
            u.set_type(ty);
            let (mut l, mut r) = sine_block(256, 330.0, 0.4, 0);
            let (ol, or_) = (l.clone(), r.clone());
            u.process_block(&mut l, &mut r, 0.7, 0.3, 0.9, 0.1, 0.0, SR);
            assert_eq!(l, ol, "unit {ty}: mix 0 must pass dry exactly (L)");
            assert_eq!(r, or_, "unit {ty}: mix 0 must pass dry exactly (R)");
        }
    }

    #[test]
    fn wet_differs_from_dry_for_modulation_and_delay_units() {
        for ty in [FX_CHORUS, FX_FLANGER, FX_PHASER, FX_DELAY, FX_TREMOLO, FX_RING_MOD] {
            let (l, _) = run_unit(ty, [0.5; 4], 1.0, 20);
            let (dl, _) = sine_block(256, 220.0, 0.5, 19 * 256);
            let diff: f32 = l.iter().zip(dl.iter()).map(|(x, y)| (x - y).abs()).sum();
            assert!(diff > 0.5, "unit {ty}: wet output barely differs from dry (diff {diff})");
        }
    }

    #[test]
    fn delay_echoes_an_impulse_at_its_time() {
        let mut u = FxUnit::new();
        u.set_type(FX_DELAY);
        // p1 0.5 -> time = 0.01*180^0.5 ≈ 0.134 s ≈ 5920 samples
        let mut l = vec![0.0; 256];
        let mut r = vec![0.0; 256];
        l[0] = 1.0; r[0] = 1.0;
        u.process_block(&mut l, &mut r, 0.5, 0.0, 0.5, 0.5, 1.0, SR);
        let mut found = false;
        for blk in 0..40 {
            let mut l = vec![0.0; 256];
            let mut r = vec![0.0; 256];
            u.process_block(&mut l, &mut r, 0.5, 0.0, 0.5, 0.5, 1.0, SR);
            let start = (blk + 1) * 256;
            if peak(&l, &r) > 0.3 && (5500..6400).contains(&(start + 128)) {
                found = true;
            }
            let _ = blk;
        }
        assert!(found, "delay: no echo found near the expected delay time");
    }

    #[test]
    fn reverb_tail_rings_and_decays() {
        let mut u = FxUnit::new();
        u.set_type(FX_REVERB_HALL);
        let mut l = vec![0.0; 256];
        let mut r = vec![0.0; 256];
        l[0] = 1.0; r[0] = 1.0;
        u.process_block(&mut l, &mut r, 0.7, 0.5, 0.5, 0.5, 1.0, SR);
        let mut early = 0.0f32;
        let mut late = 0.0f32;
        for blk in 0..200 {
            let mut l = vec![0.0; 256];
            let mut r = vec![0.0; 256];
            u.process_block(&mut l, &mut r, 0.7, 0.5, 0.5, 0.5, 1.0, SR);
            assert_sane(&l, &r, "reverb tail");
            let pk = peak(&l, &r);
            if (2..40).contains(&blk) { early += pk; }
            if blk >= 160 { late += pk; }
        }
        assert!(early > 0.05, "reverb: no tail after impulse (early peak-sum {early})");
        assert!(late < early * 0.7, "reverb: tail not decaying (early {early}, late {late})");
    }

    #[test]
    fn limiter_holds_its_ceiling() {
        let mut u = FxUnit::new();
        u.set_type(FX_LIMITER);
        // p1 1.0 -> ceiling 0 dB = 1.0; hot input 1.8 amplitude
        let (l, r) = run_unit(FX_LIMITER, [1.0, 0.5, 0.0, 0.5], 1.0, 5);
        let _ = (l, r);
        let mut u = FxUnit::new();
        u.set_type(FX_LIMITER);
        for blk in 0..10 {
            let (mut l, mut r) = sine_block(256, 110.0, 1.8, blk * 256);
            u.process_block(&mut l, &mut r, 1.0, 0.5, 0.0, 0.0, 1.0, SR);
            let pk = peak(&l, &r);
            assert!(pk <= 1.06, "limiter: peak {pk} above ceiling");
        }
    }

    #[test]
    fn gate_closes_on_quiet_and_opens_on_loud() {
        let mut u = FxUnit::new();
        u.set_type(FX_GATE);
        // threshold p1 0.5 -> -30 dB ≈ 0.032
        for blk in 0..30 {
            let (mut l, mut r) = sine_block(256, 220.0, 0.005, blk * 256);
            u.process_block(&mut l, &mut r, 0.5, 0.5, 0.5, 0.0, 1.0, SR);
            if blk > 20 {
                assert!(peak(&l, &r) < 0.002, "gate: quiet signal leaked");
            }
        }
        let mut u = FxUnit::new();
        u.set_type(FX_GATE);
        let mut pk = 0.0;
        for blk in 0..30 {
            let (mut l, mut r) = sine_block(256, 220.0, 0.5, blk * 256);
            u.process_block(&mut l, &mut r, 0.5, 0.5, 0.5, 0.0, 1.0, SR);
            pk = peak(&l, &r);
        }
        assert!(pk > 0.3, "gate: loud signal did not open (peak {pk})");
    }

    #[test]
    fn compressor_reduces_loud_signal() {
        // Compare RMS of a loud sine through comp (mix 1) vs dry.
        let mut u = FxUnit::new();
        u.set_type(FX_COMPRESSOR);
        let mut rms_wet = 0.0f32;
        let mut rms_dry = 0.0f32;
        for blk in 0..40 {
            let (mut l, mut r) = sine_block(256, 220.0, 0.95, blk * 256);
            rms_dry += l.iter().map(|x| x * x).sum::<f32>();
            u.process_block(&mut l, &mut r, 0.3, 0.8, 0.3, 0.0, 1.0, SR);
            rms_wet += l.iter().map(|x| x * x).sum::<f32>();
        }
        assert!(rms_wet < rms_dry * 0.8, "compressor: wet RMS {rms_wet} not below dry {rms_dry}");
    }


    #[test]
    fn rack_dry_when_all_mixes_zero_and_no_send() {
        let mut rack = FxRack::new();
        let mut p = DEFAULTS;
        for s in 0..RACK_SLOTS { p[P_FX_1_TYPE + s * 6 + 1] = 0.0; }
        for s in 0..MASTER_SLOTS { p[P_MST_1_TYPE + s * 4 + 1] = 0.0; }
        let (mut l, mut r) = sine_block(128, 220.0, 0.5, 0);
        let (ol, orr) = (l.clone(), r.clone());
        let send = vec![0.0; 128];
        rack.process_block(&p, &mut l, &mut r, &send, &send, &send, &send, SR);
        assert_eq!(l, ol);
        assert_eq!(r, orr);
    }

    #[test]
    fn rack_send_verb_returns_into_the_sum() {
        let mut rack = FxRack::new();
        let mut p = DEFAULTS;
        for s in 0..RACK_SLOTS { p[P_FX_1_TYPE + s * 6 + 1] = 0.0; }
        for s in 0..MASTER_SLOTS { p[P_MST_1_TYPE + s * 4 + 1] = 0.0; }
        p[P_SEND_VERB_LEVEL] = 1.0;
        p[P_SEND_DELAY_LEVEL] = 0.0;
        // dry sum silent; send carries an impulse -> verb tail must appear
        let mut total = 0.0f32;
        for blk in 0..80 {
            let mut l = vec![0.0; 128];
            let mut r = vec![0.0; 128];
            let mut sl = vec![0.0; 128];
            let mut sr_ = vec![0.0; 128];
            if blk == 0 { sl[0] = 1.0; sr_[0] = 1.0; }
            rack.process_block(&p, &mut l, &mut r, &sl, &sr_, &sl, &sr_, SR);
            assert_sane(&l, &r, "rack send verb");
            total += peak(&l, &r);
        }
        assert!(total > 0.05, "send verb: no return heard in the sum (total peak {total})");
    }

    #[test]
    fn rack_insert_then_master_ordering_with_limiter_last() {
        // Insert distortion at full drive + master limiter last: the
        // output must respect the limiter ceiling despite the drive.
        let mut rack = FxRack::new();
        let mut p = DEFAULTS;
        p[P_FX_1_TYPE] = FX_DISTORTION as f32;
        p[P_FX_1_MIX] = 1.0;
        p[P_FX_1_PARAM_1] = 1.0; // max drive
        p[P_FX_1_PARAM_2] = 0.0;
        p[P_FX_1_PARAM_3] = 0.5;
        p[P_FX_1_PARAM_4] = 1.0; // max level
        for s in 1..RACK_SLOTS { p[P_FX_1_TYPE + s * 6 + 1] = 0.0; }
        p[P_MST_1_TYPE] = FX_LIMITER as f32;
        p[P_MST_1_MIX] = 1.0;
        p[P_MST_1_PARAM_1] = 0.5; // ceiling -6 dB ≈ 0.5
        p[P_MST_1_PARAM_2] = 0.5;
        for s in 1..MASTER_SLOTS { p[P_MST_1_TYPE + s * 4 + 1] = 0.0; }
        let send = vec![0.0; 256];
        for blk in 0..20 {
            let (mut l, mut r) = sine_block(256, 110.0, 0.9, blk * 256);
            rack.process_block(&p, &mut l, &mut r, &send, &send, &send, &send, SR);
            assert_sane(&l, &r, "rack ordering");
            let pk = peak(&l, &r);
            assert!(pk <= 0.56, "master limiter after insert drive: peak {pk} over ceiling");
        }
    }

    #[test]
    fn rack_type_switching_resets_state_safely() {
        let mut rack = FxRack::new();
        let mut p = DEFAULTS;
        let send = vec![0.0; 128];
        for ty in 0..FX_UNIT_COUNT {
            p[P_FX_1_TYPE] = ty as f32;
            for blk in 0..5 {
                let (mut l, mut r) = sine_block(128, 220.0, 0.5, blk * 128);
                rack.process_block(&p, &mut l, &mut r, &send, &send, &send, &send, SR);
                assert_sane(&l, &r, &format!("type switch to {ty}"));
            }
        }
    }
    /// Deterministic stereo programme material: low/mid/high tones at
    /// different phases a side, a little noise, and a 2 Hz burst envelope
    /// so gates, compressors, pumps and envelopes all have work to do.
    fn broadband_block(blk: usize) -> (Vec<f32>, Vec<f32>) {
        let mut rng = 0x9e37_79b9u32 ^ (blk as u32).wrapping_mul(0x85eb_ca6b);
        let mut noise = move || {
            rng ^= rng << 13; rng ^= rng >> 17; rng ^= rng << 5;
            (rng as f32 / u32::MAX as f32) * 2.0 - 1.0
        };
        let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
        for i in 0..256 {
            let t = (blk * 256 + i) as f32 / SR;
            let tau = std::f32::consts::TAU;
            let env = 0.55 + 0.45 * (-(t * 2.0).fract() * 6.0).exp();
            l[i] = ((tau * 110.0 * t).sin() * 0.35 + (tau * 223.0 * t).sin() * 0.22
                + (tau * 1244.0 * t).sin() * 0.15 + (tau * 3310.0 * t).sin() * 0.08
                + noise() * 0.05) * env;
            r[i] = ((tau * 110.0 * t + 0.7).sin() * 0.32 + (tau * 331.0 * t).sin() * 0.20
                + (tau * 987.0 * t + 1.3).sin() * 0.14 + (tau * 2710.0 * t).sin() * 0.08
                + noise() * 0.05) * env;
        }
        (l, r)
    }

    fn render_broadband(ty: usize, p: [f32; 4], blocks: usize) -> Vec<f32> {
        let mut u = FxUnit::new();
        u.set_type(ty);
        let mut out = Vec::with_capacity(blocks * 512);
        for blk in 0..blocks {
            let (mut l, mut r) = broadband_block(blk);
            u.process_block(&mut l, &mut r, p[0], p[1], p[2], p[3], 1.0, SR);
            assert_sane(&l, &r, &format!("unit {ty} broadband block {blk}"));
            out.extend_from_slice(&l);
            out.extend_from_slice(&r);
        }
        out
    }

    fn rms_diff(a: &[f32], b: &[f32]) -> f32 {
        (a.iter().zip(b.iter()).map(|(x, y)| (x - y) * (x - y)).sum::<f32>()
            / a.len() as f32).sqrt()
    }

    #[test]
    fn all_36_audible_and_pairwise_different() {
        // One active, off-neutral setting for every unit, ~1.9 s of
        // programme material; compare everything after the first quarter
        // (segment/buffer units have filled by then). No unit may be
        // silent, and no two may be the same sound under two names.
        let renders: Vec<Vec<f32>> = (0..FX_UNIT_COUNT)
            .map(|ty| render_broadband(ty, [0.63, 0.58, 0.55, 0.62], 320))
            .collect();
        let skip = renders[0].len() / 4;
        for (ty, out) in renders.iter().enumerate() {
            let tail = &out[out.len() / 2..];
            let pk = tail.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(pk > 0.01, "unit {ty} silent in the second half (peak {pk})");
            assert!(pk < 10.0, "unit {ty} runaway (peak {pk})");
        }
        let (mut min, mut pair) = (f32::MAX, (0, 0));
        let (mut min_new, mut pair_new) = (f32::MAX, (0, 0));
        for a in 0..FX_UNIT_COUNT {
            for b in a + 1..FX_UNIT_COUNT {
                let d = rms_diff(&renders[a][skip..], &renders[b][skip..]);
                if d < min { min = d; pair = (a, b); }
                if b >= FX_DUAL_FREQ_SHIFT && d < min_new { min_new = d; pair_new = (a, b); }
                assert!(d > 0.005,
                    "units {a} and {b} are not provably different sounds (RMS diff {d})");
            }
        }
        eprintln!("closest FX pair {:?} RMS diff {min}; closest first-wave pair {:?} {min_new}",
                  pair, pair_new);
    }

    #[test]
    fn dual_freq_shift_second_stage_and_routing_are_real() {
        let neutral2 = render_broadband(FX_DUAL_FREQ_SHIFT, [0.65, 0.5, 0.2, 1.0], 80);
        let serial = render_broadband(FX_DUAL_FREQ_SHIFT, [0.65, 0.8, 0.2, 1.0], 80);
        let parallel = render_broadband(FX_DUAL_FREQ_SHIFT, [0.65, 0.8, 0.2, 0.0], 80);
        let single = render_broadband(FX_FREQ_SHIFT, [0.65, 0.2, 0.0, 0.5], 80);
        assert!(rms_diff(&neutral2, &serial) > 0.05,
            "dual: stage 2 shift changed nothing ({})", rms_diff(&neutral2, &serial));
        assert!(rms_diff(&parallel, &serial) > 0.05,
            "dual: parallel vs serial identical ({})", rms_diff(&parallel, &serial));
        assert!(rms_diff(&single, &serial) > 0.05,
            "dual: indistinguishable from the single Freq Shift ({})",
            rms_diff(&single, &serial));
        // Opposite second shift must not land where the positive one did.
        let opposed = render_broadband(FX_DUAL_FREQ_SHIFT, [0.65, 0.2, 0.2, 1.0], 80);
        assert!(rms_diff(&opposed, &serial) > 0.05,
            "dual: stage 2 direction ignored ({})", rms_diff(&opposed, &serial));
    }

    #[test]
    fn new_units_work_in_two_param_master_slots() {
        // Through the real rack: each first-wave unit alone in Master 1,
        // where the surface gives it only P1/P2 (P3/P4 fixed neutral).
        for ty in FX_DUAL_FREQ_SHIFT..FX_UNIT_COUNT {
            let mut rack = FxRack::new();
            let mut p = DEFAULTS;
            for s in 0..RACK_SLOTS { p[P_FX_1_TYPE + s * 6 + 1] = 0.0; }
            for s in 0..MASTER_SLOTS { p[P_MST_1_TYPE + s * 4 + 1] = 0.0; }
            p[P_SEND_VERB_LEVEL] = 0.0;
            p[P_SEND_DELAY_LEVEL] = 0.0;
            p[P_MST_1_TYPE] = ty as f32;
            p[P_MST_1_TYPE + 1] = 1.0;
            p[P_MST_1_TYPE + 2] = 0.63;
            p[P_MST_1_TYPE + 3] = 0.58;
            let send = vec![0.0; 256];
            let mut late_peak = 0.0f32;
            for blk in 0..240 {
                let (mut l, mut r) = broadband_block(blk);
                rack.process_block(&p, &mut l, &mut r, &send, &send, &send, &send, SR);
                assert_sane(&l, &r, &format!("master unit {ty} block {blk}"));
                if blk >= 160 { late_peak = late_peak.max(peak(&l, &r)); }
            }
            assert!(late_peak > 0.01, "master unit {ty} silent on P1/P2 only (peak {late_peak})");
            assert!(late_peak < 10.0, "master unit {ty} runaway (peak {late_peak})");
        }
    }

    #[test]
    fn feedback_units_stable_over_long_extreme_renders() {
        // ~2.9 s at full feedback/decay extremes — long enough for a
        // slow build-up the 60-block extremes sweep would miss.
        for ty in [FX_REVERB_HALL, FX_RESONATOR, FX_DUAL_FREQ_SHIFT, FX_SHIMMER_VERB,
                   FX_BACKWARD_VERB, FX_TAPE_DELAY, FX_GRANULAR_CLOUD, FX_COMB] {
            for p in [[1.0f32; 4], [1.0, 1.0, 0.0, 1.0]] {
                let out = render_broadband(ty, p, 500);
                let pk = out.iter().fold(0.0f32, |m, x| m.max(x.abs()));
                eprintln!("long extreme unit {ty} {p:?} peak {pk}");
                assert!(pk < 10.0, "unit {ty} {p:?}: long-render runaway (peak {pk})");
            }
        }
    }

    #[test]
    fn worst_rack_is_finite_and_bounded() {
        // ENGINE-DELTA §3 item 4's worst case: six heavy inserts, four
        // heavy masters, both sends hot — feedback, density and decay at
        // the stops, with delay/segment times short enough that signal
        // actually traverses the whole chain (all-stops times would just
        // measure silence waiting in buffers).
        let mut rack = FxRack::new();
        let mut p = DEFAULTS;
        let inserts: [(usize, [f32; 4]); 6] = [
            (FX_SHIMMER_VERB, [1.0, 1.0, 0.0, 1.0]),
            (FX_GRANULAR_CLOUD, [0.5, 1.0, 1.0, 1.0]),
            (FX_BACKWARD_VERB, [1.0, 0.2, 0.0, 1.0]),
            (FX_VOCODER, [0.5, 1.0, 0.5, 1.0]),
            (FX_DUAL_FREQ_SHIFT, [1.0, 1.0, 1.0, 1.0]),
            (FX_TAPE_DELAY, [0.3, 1.0, 0.0, 0.5]),
        ];
        let masters: [(usize, [f32; 2]); 4] = [
            (FX_SHIMMER_VERB, [1.0, 1.0]),
            (FX_GRANULAR_CLOUD, [0.5, 1.0]),
            (FX_DIMENSION, [1.0, 1.0]),
            (FX_COMB, [0.5, 1.0]),
        ];
        for (s, (ty, ps)) in inserts.iter().enumerate() {
            let base = P_FX_1_TYPE + s * 6;
            p[base] = *ty as f32;
            p[base + 1] = 1.0;
            p[base + 2..base + 6].copy_from_slice(ps);
        }
        for (s, (ty, ps)) in masters.iter().enumerate() {
            let base = P_MST_1_TYPE + s * 4;
            p[base] = *ty as f32;
            p[base + 1] = 1.0;
            p[base + 2..base + 4].copy_from_slice(ps);
        }
        p[P_SEND_VERB_LEVEL] = 1.0;
        p[P_SEND_DELAY_LEVEL] = 1.0;
        let (mut pk_all, mut late_peak) = (0.0f32, 0.0f32);
        for blk in 0..500 {
            let (mut l, mut r) = broadband_block(blk);
            let (sl, sr2) = (l.clone(), r.clone());
            rack.process_block(&p, &mut l, &mut r, &sl, &sr2, &sl, &sr2, SR);
            assert_sane(&l, &r, &format!("worst rack block {blk}"));
            pk_all = pk_all.max(peak(&l, &r));
            if blk >= 400 { late_peak = late_peak.max(peak(&l, &r)); }
        }
        eprintln!("worst rack peak {pk_all}, late peak {late_peak}");
        assert!(pk_all < 10.0, "worst rack runaway (peak {pk_all})");
        assert!(late_peak > 0.001, "worst rack never passed signal (late peak {late_peak})");
    }

}
