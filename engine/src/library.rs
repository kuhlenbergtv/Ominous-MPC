//! Authored 1,200-preset library. Metadata (names, categories,
//! subcategories, briefs) lives in design/library-metadata.json; this
//! module turns each checked brief into a deterministic, CPU-conscious
//! patch on the finished 482-parameter engine. Original AC3 content.

use crate::arp::{Step, STEPS};
use crate::library_gen::{BRIEF_HASH, CATEGORY, SUBCATEGORY, TYPE};
use crate::macros::MacroRoute;
use crate::modulation::{DEFAULT_LFO_CFG, INACTIVE_MATRIX_SLOT, LFO_COUNT, MATRIX_SLOTS};
use crate::params_gen::*;

const S: usize = 66;
pub fn category(i: usize) -> usize {
    CATEGORY[i] as usize
}
pub fn patch_type(i: usize) -> usize {
    TYPE[i] as usize
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn f(&mut self) -> f32 {
        (self.next() >> 40) as f32 / 16_777_216.0
    }
    fn r(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    fn pick(&mut self, x: &[usize]) -> usize {
        x[(self.next() % x.len() as u64) as usize] // u64 modulo: usize truncation made Gen 1 patches differ
    }
}
fn t(sec: f32) -> f32 {
    ((sec.max(0.001) / 0.001).log10() / 4.0).clamp(0., 1.)
}

pub fn author(
    idx: usize,
    p: &mut [f32; NP],
    matrix: &mut [[f32; 6]; MATRIX_SLOTS],
    lfos: &mut [[f32; 6]; LFO_COUNT],
    steps: &mut [Step; STEPS],
) -> Vec<MacroRoute> {
    let cat = category(idx);
    let sub = SUBCATEGORY[idx] as usize;
    let mut q = Rng((BRIEF_HASH[idx] as u64) << 32 | idx as u64 ^ 0x0ac3_1200);
    *matrix = [INACTIVE_MATRIX_SLOT; MATRIX_SLOTS];
    *lfos = [DEFAULT_LFO_CFG; LFO_COUNT];
    *steps = [Step::DEFAULT; STEPS];
    // Neutral rack first: defaults are an editor surface, not a patch.
    for s in 0..6 {
        p[P_FX_1_MIX + s * 6] = 0.0;
    }
    for s in 0..4 {
        p[P_MST_1_MIX + s * 4] = 0.0;
    }
    p[P_SEND_VERB_LEVEL] = 0.55;
    p[P_SEND_DELAY_LEVEL] = 0.38;
    p[P_MASTER_VOLUME] = 0.65;
    p[P_MASTER_CUTOFF] = 1.0;
    p[P_MASTER_RES] = 0.0;
    p[P_ARP_ON] = 0.0;
    p[P_ARP_SWING] = 0.5;
    p[P_ORB_X] = 0.5;
    p[P_ORB_Y] = 0.5;
    p[P_ORB_DEPTH] = 0.25;
    p[P_ORB_ATTRACTOR] = 0.0;
    for i in 0..6 {
        p[P_MACRO_TONE + i] = 0.5;
    }
    for l in 0..4 {
        let b = l * S;
        p[P_L1_MUTE + b] = 1.0;
        p[P_L1_SOLO + b] = 0.0;
        p[P_L1_GRANULAR_ON + b] = 0.0;
        p[P_L1_FM_AMOUNT + b] = 0.0;
        p[P_L1_RING_AMOUNT + b] = 0.0;
        p[P_L1_WAVESHAPE_AMT + b] = 0.0;
        p[P_L1_TIMBRE_SHIFT + b] = 0.5;
        p[P_L1_FREQ_SHIFT + b] = 0.5;
        p[P_L1_UNISON_VOICES + b] = 1.0;
        p[P_L1_UNISON_MIX + b] = 0.5;
        p[P_L1_GLIDE_TIME + b] = 0.0;
        p[P_L1_FILTER_ROUTING + b] = 2.0;
        p[P_L1_FILTER_SATURATE + b] = 0.08;
        p[P_L1_F1_KEY_TRACK + b] = 0.55;
        p[P_L1_SEND_VERB + b] = 0.18;
        p[P_L1_SEND_DELAY + b] = 0.05;
        p[P_L1_F2_POWER + l * 6] = 0.0;
        p[P_L1_F1_POWER + l * 6] = 1.0;
        p[P_L1_FILTER_GAIN + l * 6] = 0.5;
        p[P_L1_DRIFT + l] = 0.0;
        for h in 0..4 {
            p[P_L1_HARM_1_LEVEL + b + h * 3] = 0.0;
        }
    }
    // category recipe: layers, attack, decay, sustain, release, cutoff
    let (layers, mut atk, mut dec, mut sus, mut rel, mut cut) = match cat {
        0 => (3, 0.55, 1.6, 0.82, 2.2, 0.62),
        1 => (3, 0.35, 2.0, 0.78, 2.8, 0.58),
        2 => (2, 0.004, 0.32, 0.18, 0.45, 0.72),
        3 => (3, 0.16, 1.0, 0.86, 1.2, 0.66),
        4 => (3, 0.02, 1.2, 0.55, 1.4, 0.68),
        5 => (3, 0.28, 1.8, 0.8, 2.5, 0.58),
        6 => (3, 0.08, 0.9, 0.78, 1.0, 0.60),
        7 => (2, 0.004, 1.4, 0.32, 1.2, 0.70),
        8 => (2, 0.004, 0.55, 0.72, 0.35, 0.46),
        9 => (2, 0.012, 0.7, 0.86, 0.55, 0.72),
        10 => (2, 0.002, 1.1, 0.08, 1.3, 0.78),
        11 => (3, 0.001, 0.28, 0.0, 0.3, 0.66),
        _ => (3, 0.08, 1.6, 0.65, 2.0, 0.64),
    };
    match (cat, sub) {
        (0, 2) | (5, 2) | (7, 4) | (9, 2) => cut -= 0.14,
        (0, 0) | (10, 3..=5) => cut += 0.10,
        (2, 1) => {
            atk = 0.04;
            dec = 0.8;
            sus = 0.35;
        }
        (6, 3) => {
            cut = 0.48;
            sus = 0.8;
        }
        (8, 1) => cut = 0.36,
        (8, 3) => cut = 0.58,
        (11, 3) => {
            dec = 0.7;
            rel = 0.9;
        }
        (12, 0) => {
            atk = 1.4;
            dec = 1.0;
            sus = 0.9;
        }
        (12, 1) => {
            atk = 0.001;
            dec = 0.8;
            sus = 0.05;
        }
        (12, 3) => {
            atk = 0.25;
            dec = 1.2;
            sus = 0.4;
        }
        _ => {}
    }
    let wt_families: &[usize] = match cat {
        0 => &[5, 8, 10, 2, 15],
        1 => &[11, 9, 4, 5],
        3 => &[1, 10, 13],
        6 => &[1, 13, 14, 6],
        8 => &[14, 13, 15],
        9 => &[13, 7, 6, 2],
        11 => &[15, 4, 14],
        _ => &[0, 2, 5, 8, 9, 13],
    };
    for l in 0..layers {
        let b = l * S;
        p[P_L1_MUTE + b] = 0.0;
        let mode = if cat == 1 && l == 1 {
            2
        } else if (cat == 4 || cat == 11) && l == 0 {
            1
        } else if (cat == 7 || cat == 10 || cat == 11) && l > 0 {
            3
        } else if q.f() < 0.18 {
            1
        } else {
            0
        };
        p[P_L1_OSC_MODE + b] = mode as f32;
        p[P_L1_WAVETABLE + b] =
            ((q.next() % 40) as usize * 16 + q.pick(wt_families)).min(637) as f32;
        p[P_L1_SOUNDSOURCE + b] = ((idx * 7 + l * 5 + sub * 3) % 140) as f32;
        p[P_L1_WT_POSITION + b] = q.r(0.12, 0.88);
        p[P_L1_OSC_LEVEL + b] = q.r(0.68, 0.88);
        p[P_L1_COARSE_TUNE + b] = if cat == 8 && l == 1 {
            -12.0
        } else if cat == 11 && l == 1 {
            -12.0
        } else if l == 2 && q.f() < 0.55 {
            12.0
        } else if l == 1 && q.f() < 0.22 {
            7.0
        } else {
            0.0
        };
        p[P_L1_FINE_TUNE + b] = 0.5 + q.r(-0.06, 0.06);
        if mode == 2 {
            p[P_L1_GRANULAR_ON + b] = 1.0;
            p[P_L1_GRAIN_DENSITY + b] = q.r(0.25, 0.5);
            p[P_L1_GRAIN_SIZE + b] = q.r(0.35, 0.7);
            p[P_L1_GRAIN_SPREAD + b] = q.r(0.3, 0.8);
            p[P_L1_GRAIN_PITCH_JIT + b] = q.r(0.05, 0.3);
        }
        if mode == 3 || cat == 10 || cat == 7 {
            p[P_L1_FM_AMOUNT + b] = q.r(0.18, 0.58);
            p[P_L1_FM_RATIO + b] = q.r(0.35, 0.82);
        }
        if cat == 12 || (cat == 8 && sub == 3) {
            p[P_L1_WAVESHAPE_AMT + b] = q.r(0.15, 0.5);
            p[P_L1_WAVESHAPE_TYPE + b] = (q.next() % 4) as f32;
        }
        if cat == 1 || cat == 12 {
            p[P_L1_RING_AMOUNT + b] = q.r(0., 0.22);
        }
        let uni = if matches!(cat, 0 | 3 | 5 | 6 | 9) {
            2 + (q.next() % 4) as usize
        } else {
            1 + (q.next() % 2) as usize
        };
        p[P_L1_UNISON_VOICES + b] = uni as f32;
        p[P_L1_UNISON_DETUNE + b] = q.r(0.18, 0.48);
        p[P_L1_PHASE_SCATTER + b] = q.r(0.2, 0.8);
        if l == 0 && matches!(cat, 0 | 3 | 5 | 7 | 10) {
            p[P_L1_HARM_1_INTERVAL + b] = 12.0;
            p[P_L1_HARM_1_LEVEL + b] = q.r(0.08, 0.24);
            p[P_L1_HARM_2_INTERVAL + b] = 19.0;
            p[P_L1_HARM_2_LEVEL + b] = q.r(0., 0.12);
        }
        p[P_L1_F1_TYPE + b] = q.pick(&[1, 2, 3, 4, 5, 18, 19, 20, 22, 24, 26, 30]) as f32;
        // Dec 10 production-bank sweep: the dark subcategories could roll a
        // ~200 Hz cutoff under sample layers (Cine Night Nursery peaked
        // 386/32767); floor those categories, bass/SFX keep their range.
        let cut_floor = if matches!(cat, 0 | 3 | 5 | 7 | 9) { 0.48 } else { 0.18 };
        p[P_L1_F1_CUTOFF + b] = (cut + q.r(-0.09, 0.09) - l as f32 * 0.025).clamp(cut_floor, 0.94);
        p[P_L1_F1_RES + b] = q.r(0.05, 0.32);
        p[P_L1_F1_ENV_AMT + b] = q.r(0.35, 0.72);
        let spread = 1.0 + l as f32 * 0.35;
        p[P_L1_AMP_ATTACK + b] = t(atk * spread * q.r(0.75, 1.35));
        p[P_L1_AMP_DECAY + b] = t(dec * q.r(0.7, 1.4));
        p[P_L1_AMP_SUSTAIN + b] = (sus + q.r(-0.08, 0.08)).clamp(0., 1.);
        p[P_L1_AMP_RELEASE + b] = t(rel * q.r(0.75, 1.3));
        p[P_L1_AMP_VEL_AMT + b] = q.r(0.35, 0.75);
        p[P_L1_FENV_ATTACK + b] = t((atk * 0.7).max(0.002));
        p[P_L1_FENV_DECAY + b] = t(dec * 0.65);
        p[P_L1_FENV_SUSTAIN + b] = q.r(0.2, 0.55);
        p[P_L1_FENV_RELEASE + b] = t(rel * 0.7);
        p[P_L1_LEVEL + b] = [0.46, 0.34, 0.25, 0.18][l] * q.r(0.88, 1.08);
        p[P_L1_PAN + b] = 0.5 + [0.0, -0.18, 0.18, 0.08][l];
        p[P_L1_SEND_VERB + b] = if matches!(cat, 0 | 1 | 5 | 12) {
            q.r(0.3, 0.58)
        } else {
            q.r(0.08, 0.3)
        };
        p[P_L1_SEND_DELAY + b] = if cat == 2 || cat == 9 {
            q.r(0.2, 0.42)
        } else {
            q.r(0.02, 0.16)
        };
        if cat == 6 || sub == 4 && cat == 0 {
            p[P_L1_DRIFT + l] = q.r(0.12, 0.4);
        }
        if cat == 9 {
            p[P_L1_GLIDE_TIME + b] = q.r(0.08, 0.3);
            p[P_L1_GLIDE_CURVE + b] = (1 + q.next() % 3) as f32;
        }
    }
    // LFOs + restrained matrix (targets are layer*20 + field)
    for i in 0..4 {
        lfos[i] = [(i % 2) as f32, q.r(0.18, 0.55), 0.0, 0.08, 0.25, 0.8];
    }
    let routes = [
        (0, 0, 0.07),
        (1, 4, 0.10),
        (12, 0, 0.08),
        (14, 0, 0.16),
        (2, 7, 0.05),
        (3, 20, 0.06),
    ];
    for (i, (src, tgt, amt)) in routes.iter().enumerate() {
        matrix[i] = [*src as f32, *tgt as f32, *amt, 0.0, 0.25, 0.25];
    }
    // FX colour, never a full rack by default
    let fx = match cat {
        0 | 3 | 6 => 34,
        1 => 29,
        2 => 4,
        5 | 12 => 25,
        8 => 32,
        11 => 8,
        _ => 0,
    };
    p[P_FX_1_TYPE] = fx as f32;
    p[P_FX_1_MIX] = q.r(0.10, 0.22);
    for i in 0..4 {
        p[P_FX_1_PARAM_1 + i] = q.r(0.3, 0.72);
    }
    if cat == 2 || cat == 9 || cat == 10 {
        p[P_FX_2_TYPE] = 28.0;
        p[P_FX_2_MIX] = 0.14;
        for i in 0..4 {
            p[P_FX_2_PARAM_1 + i] = q.r(0.3, 0.7);
        }
    }
    if cat == 2 {
        p[P_ARP_ON] = 1.0;
        p[P_ARP_MODE] = (q.next() % 6) as f32;
        p[P_ARP_RATE] = q.pick(&[6, 7, 8, 8, 9, 11]) as f32;
        p[P_ARP_OCTAVES] = (1 + q.next() % 3) as f32;
        p[P_ARP_SWING] = q.r(0.48, 0.62);
        p[P_ARP_GATE] = q.r(0.38, 0.62);
        let scale = [0, 0, 12, 3, 7, 0, 10, 12, 0, 7, 3, 12, 15, 12, 7, 3];
        for i in 0..STEPS {
            let on = q.f() > 0.16;
            steps[i] = Step {
                velocity: if on { q.r(0.55, 1.) } else { 0. },
                length: q.r(0.45, 0.95),
                transpose: scale[(i + idx) % 16] as i8 - if i % 11 == 10 { 12 } else { 0 },
                tie: i % 13 == 12,
            };
        }
    }
    Vec::new() // macro apply overwrites edited targets; matrix carries performance routes
}
