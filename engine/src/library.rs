//! Trap library, 1,100 original presets (Wallace Dec 11 2026).
//! Atmospheric Keys headline (220), then Plucks, Bells, Guitars, Dark
//! Pads, Bass, Leads, Strings & Choir, Arps & Sequences, Cinematic
//! Textures. No Drums, no SFX. Recipes live in
//! design/library-metadata.json (design: ominous-trap-sounds); artist
//! references were style targets only and ship nowhere. No third-party
//! code, samples or presets: soundsources are this engine's own bank,
//! matched to category (the old library rolled a random soundsource
//! under every patch, a prime suspect for bad keys/bells/plucks).

use crate::arp::{Step, STEPS};
use crate::library_gen::*;
use crate::macros::MacroRoute;
use crate::modulation::{DEFAULT_LFO_CFG, INACTIVE_MATRIX_SLOT, LFO_COUNT, MATRIX_SLOTS};
use crate::params_gen::*;

const S: usize = 66;
pub fn category(i: usize) -> usize { CATEGORY[i] as usize }
pub fn patch_type(i: usize) -> usize { TYPE[i] as usize }

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn f(&mut self) -> f32 { (self.next() >> 40) as f32 / 16_777_216.0 }
    fn r(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.f() }
    fn pick(&mut self, x: &[usize]) -> usize { x[(self.next() % x.len() as u64) as usize] }
}
fn t(sec: f32) -> f32 { ((sec.max(0.001) / 0.001).log10() / 4.0).clamp(0., 1.) }

// Own-bank soundsource indices (bank_index SOURCE_INFO order)
const NYLON: usize = 0; const STEEL: usize = 1; const HARP: usize = 2;
const BOWED: usize = 3; const EP: usize = 4; const CLAV: usize = 5;
const GRAND: usize = 6; const MBOX: usize = 7; const FLUTE: usize = 8;
const PANPIPE: usize = 9; const REED: usize = 10; const BRASS: usize = 11;
const FMBELL: usize = 12; const GLASS: usize = 13; const GAMELAN: usize = 14;
const CHOIR: usize = 15; const VOICE: usize = 16; const SUB: usize = 17;
const PLUCKBASS: usize = 18; const FMBASS: usize = 19; const PAD: usize = 20;
const MARIMBA: usize = 21; const BOWL: usize = 22; const CERAMIC: usize = 23;

pub fn author(
    idx: usize,
    p: &mut [f32; NP],
    matrix: &mut [[f32; 6]; MATRIX_SLOTS],
    lfos: &mut [[f32; 6]; LFO_COUNT],
    steps: &mut [Step; STEPS],
) -> Vec<MacroRoute> {
    let cat = category(idx);
    let sub = SUBCATEGORY[idx] as usize;
    let mut q = Rng((BRIEF_HASH[idx] as u64) << 32 | idx as u64 ^ 0x0ac3_1100);
    *matrix = [INACTIVE_MATRIX_SLOT; MATRIX_SLOTS];
    *lfos = [DEFAULT_LFO_CFG; LFO_COUNT];
    *steps = [Step::DEFAULT; STEPS];
    for s in 0..6 { p[P_FX_1_MIX + s * 6] = 0.0; }
    for s in 0..4 { p[P_MST_1_MIX + s * 4] = 0.0; }
    p[P_SEND_VERB_LEVEL] = 0.62;
    p[P_SEND_DELAY_LEVEL] = 0.45;
    p[P_MASTER_VOLUME] = 0.65;
    p[P_MASTER_CUTOFF] = 1.0;
    p[P_MASTER_RES] = 0.0;
    p[P_ARP_ON] = 0.0;
    p[P_ARP_SWING] = 0.5;
    p[P_ORB_X] = 0.5; p[P_ORB_Y] = 0.5; p[P_ORB_DEPTH] = 0.25; p[P_ORB_ATTRACTOR] = 0.0;
    p[P_TRANSPOSE] = 0.0;
    for i in 0..6 { p[P_MACRO_TONE + i] = 0.5; }
    for l in 0..4 {
        let b = l * S;
        p[P_L1_MUTE + b] = 1.0; p[P_L1_SOLO + b] = 0.0;
        p[P_L1_GRANULAR_ON + b] = 0.0; p[P_L1_FM_AMOUNT + b] = 0.0;
        p[P_L1_RING_AMOUNT + b] = 0.0; p[P_L1_WAVESHAPE_AMT + b] = 0.0;
        p[P_L1_TIMBRE_SHIFT + b] = 0.5; p[P_L1_FREQ_SHIFT + b] = 0.5;
        p[P_L1_UNISON_VOICES + b] = 1.0; p[P_L1_UNISON_MIX + b] = 0.5;
        p[P_L1_GLIDE_TIME + b] = 0.0; p[P_L1_FILTER_ROUTING + b] = 2.0;
        p[P_L1_FILTER_SATURATE + b] = R_SAT[idx] * 0.5;
        p[P_L1_F1_KEY_TRACK + b] = 0.55;
        p[P_L1_F2_POWER + l * 6] = 0.0; p[P_L1_F1_POWER + l * 6] = 1.0;
        p[P_L1_FILTER_GAIN + l * 6] = 0.5; p[P_L1_DRIFT + l] = 0.0;
        for h in 0..4 { p[P_L1_HARM_1_LEVEL + b + h * 3] = 0.0; }
    }
    // Solo = mono, one voice (Wallace). Bass/Leads default mono.
    if R_MONO[idx] > 0 { p[P_L1_SOLO] = 1.0; }

    let layers = (R_LAYERS[idx] as usize).clamp(2, 3);
    // (mode, soundsource, coarse) per layer; mode 1 = own-bank sample,
    // 0 = wavetable, 3 = FM synth. Body first, halo octave, air under.
    let src: [(usize, usize, f32); 3] = match (cat, sub) {
        (0, 0) => [(1, GRAND, 0.), (1, GLASS, 12.), (1, PAD, 0.)],       // Rain Keys
        (0, 1) => [(1, EP, 0.), (1, GLASS, 12.), (1, PAD, 0.)],          // Glass Keys
        (0, 2) => [(1, GRAND, 0.), (3, GRAND, 0.), (1, PAD, -12.)],      // Dark Piano
        (0, 3) => [(1, EP, 0.), (1, FMBELL, 12.), (1, PAD, 0.)],         // Space EP
        (0, _) => [(1, GRAND, 0.), (1, FMBELL, 12.), (1, CHOIR, 0.)],    // Halo Keys
        (1, 0) => [(1, HARP, 0.), (1, GLASS, 12.), (1, PAD, 0.)],
        (1, 1) => [(1, NYLON, 0.), (3, NYLON, 0.), (1, PAD, 0.)],
        (1, 2) => [(0, CLAV, 0.), (1, MARIMBA, 12.), (1, PAD, 0.)],
        (1, _) => [(1, MARIMBA, 0.), (1, NYLON, 0.), (1, PAD, 0.)],
        (2, 0) => [(1, GLASS, 0.), (1, FMBELL, 12.), (1, PAD, 0.)],
        (2, 1) => [(1, GAMELAN, 0.), (1, BOWL, 0.), (1, PAD, 0.)],
        (2, 2) => [(1, FMBELL, 0.), (1, GLASS, 12.), (1, PAD, 0.)],
        (2, _) => [(1, MBOX, 0.), (1, CERAMIC, 12.), (1, PAD, 0.)],
        (3, 0) => [(1, STEEL, 0.), (1, NYLON, 0.), (1, PAD, 0.)],
        (3, 1) => [(1, NYLON, 0.), (1, HARP, 12.), (1, PAD, 0.)],
        (3, 2) => [(1, NYLON, 0.), (1, PAD, 0.), (1, GLASS, 12.)],
        (3, _) => [(1, STEEL, 0.), (1, CLAV, 0.), (1, PAD, 0.)],
        (4, _) => [(1, PAD, 0.), (0, PAD, 0.), (1, SUB, -12.)],          // Dark Pads
        (5, 0) => [(1, SUB, 0.), (3, FMBASS, 12.), (1, SUB, 0.)],        // 808 synth
        (5, 1) => [(1, SUB, 0.), (1, FMBASS, 0.), (1, SUB, 0.)],
        (5, 2) => [(0, FMBASS, 0.), (1, SUB, 0.), (1, SUB, 0.)],         // Reese
        (5, _) => [(1, PLUCKBASS, 0.), (1, SUB, 0.), (1, SUB, 0.)],
        (6, 2) => [(1, FLUTE, 0.), (1, PANPIPE, 12.), (1, PAD, 0.)],     // Flute lead
        (6, 3) => [(0, REED, 0.), (1, BRASS, 0.), (1, PAD, 0.)],
        (6, _) => [(0, VOICE, 0.), (0, VOICE, 7.), (1, PAD, 0.)],        // synth leads
        (7, 2) => [(1, CHOIR, 0.), (1, VOICE, 12.), (1, PAD, 0.)],
        (7, 3) => [(1, BOWED, 0.), (1, BOWED, 12.), (1, PAD, 0.)],
        (7, _) => [(1, BOWED, 0.), (1, CHOIR, 0.), (1, PAD, 0.)],
        (8, 1) => [(1, FMBELL, 0.), (1, GLASS, 12.), (1, PAD, 0.)],
        (8, 2) => [(1, HARP, 0.), (1, MARIMBA, 12.), (1, PAD, 0.)],
        (8, _) => [(1, EP, 0.), (1, GLASS, 12.), (1, PAD, 0.)],
        _ => [(1, PAD, 0.), (1, BOWL, 0.), (1, SUB, -12.)],              // Textures
    };
    let wt_families: &[usize] = match cat {
        4 => &[1, 13, 10], 5 => &[14, 13], 6 => &[13, 6, 7], _ => &[2, 5, 13],
    };
    // Design cutoff is generic-normalised; engine cutoff is exponential
    // (0.5 = 436 Hz). Map into the musical engine range, dark first.
    let cut = 0.52 + 0.35 * R_CUTOFF[idx];
    for l in 0..layers {
        let b = l * S;
        let (mode, source, coarse) = src[l];
        p[P_L1_MUTE + b] = 0.0;
        p[P_L1_OSC_MODE + b] = mode as f32;
        p[P_L1_SOUNDSOURCE + b] = source as f32;
        p[P_L1_WAVETABLE + b] = ((q.next() % 40) as usize * 16 + q.pick(wt_families)).min(637) as f32;
        p[P_L1_WT_POSITION + b] = q.r(0.15, 0.75);
        p[P_L1_OSC_LEVEL + b] = [0.86, 0.62, 0.5][l];
        p[P_L1_COARSE_TUNE + b] = coarse;
        p[P_L1_FINE_TUNE + b] = 0.5 + [0.0, 0.035, -0.035][l] + q.r(-0.015, 0.015);
        if mode == 3 { p[P_L1_FM_AMOUNT + b] = q.r(0.2, 0.42); p[P_L1_FM_RATIO + b] = q.r(0.4, 0.7); }
        let uni = if matches!(cat, 4 | 7 | 9) { 3 + (q.next() % 3) as usize }
                  else if cat == 6 && l == 0 { 2 } else { 1 };
        p[P_L1_UNISON_VOICES + b] = uni as f32;
        p[P_L1_UNISON_DETUNE + b] = q.r(0.15, 0.4);
        p[P_L1_PHASE_SCATTER + b] = q.r(0.2, 0.7);
        p[P_L1_F1_TYPE + b] = q.pick(&[4, 5, 19, 24, 26]) as f32; // warm LP colours
        p[P_L1_F1_CUTOFF + b] = (cut + [0.0, 0.06, -0.05][l] + q.r(-0.02, 0.02)).clamp(0.42, 0.94);
        p[P_L1_F1_RES + b] = R_RES[idx].clamp(0.03, 0.4);
        p[P_L1_F1_ENV_AMT + b] = (0.3 + R_ENV[idx]).clamp(0.2, 0.8);
        // Envelope from recipe; halo rings longer, air swells in.
        // Release capped so sounds stop properly (hardware defect).
        let atk = if l == 2 { (R_ATTACK[idx] * 6.0).max(0.08) } else { R_ATTACK[idx] };
        let rel = (R_RELEASE[idx] * [1.0, 1.2, 1.1][l]).min(2.0);
        p[P_L1_AMP_ATTACK + b] = t(atk);
        p[P_L1_AMP_DECAY + b] = t(R_DECAY[idx] * [1.0, 1.25, 1.4][l]);
        p[P_L1_AMP_SUSTAIN + b] = (R_SUSTAIN[idx] * [1.0, 0.8, 1.1][l]).clamp(0., 1.);
        p[P_L1_AMP_RELEASE + b] = t(rel);
        p[P_L1_AMP_VEL_AMT + b] = if matches!(cat, 0 | 1 | 2 | 3) { 0.85 } else { 0.6 };
        p[P_L1_FENV_ATTACK + b] = t((R_ATTACK[idx] * 0.7).max(0.002));
        p[P_L1_FENV_DECAY + b] = t(R_DECAY[idx] * 0.6);
        p[P_L1_FENV_SUSTAIN + b] = 0.35;
        p[P_L1_FENV_RELEASE + b] = t(rel * 0.7);
        p[P_L1_LEVEL + b] = (if cat == 3 { [0.95, 0.62, 0.4][l] } else { [0.5, 0.3, 0.22][l] }) * q.r(0.92, 1.0);
        if cat == 3 { p[P_L1_FILTER_GAIN + l * 6] = 0.62; } // own-bank guitars measured quiet
        let w = R_WIDTH[idx];
        p[P_L1_PAN + b] = 0.5 + [0.0, -0.2, 0.2][l] * w;
        p[P_L1_SEND_VERB + b] = (R_VERB[idx] * 0.65).clamp(0., 0.7);
        p[P_L1_SEND_DELAY + b] = (R_DELAY[idx] * 0.7).clamp(0., 0.55);
        if matches!(cat, 4 | 9) { p[P_L1_DRIFT + l] = q.r(0.1, 0.3); }
        if R_GLIDE[idx] > 0.0 {
            p[P_L1_GLIDE_TIME + b] = t(R_GLIDE[idx]);
            p[P_L1_GLIDE_CURVE + b] = 1.0;
        }
    }
    for i in 0..4 { lfos[i] = [(i % 2) as f32, q.r(0.18, 0.5), 0.0, 0.08, 0.25, 0.8]; }
    let routes = [(0, 0, 0.06), (1, 4, 0.08), (12, 0, 0.1), (14, 0, 0.14), (2, 7, 0.04)];
    for (i, (src2, tgt, amt)) in routes.iter().enumerate() {
        matrix[i] = [*src2 as f32, *tgt as f32, *amt, 0.0, 0.25, 0.25];
    }
    // Chorus/ensemble colour from recipe, delay for played categories
    p[P_FX_1_TYPE] = if matches!(cat, 4 | 7) { 34.0 } else { 0.0 };
    p[P_FX_1_MIX] = (R_CHORUS[idx] * 0.7).clamp(0., 0.35);
    for i in 0..4 { p[P_FX_1_PARAM_1 + i] = q.r(0.3, 0.7); }
    if matches!(cat, 0 | 1 | 2 | 6 | 8) {
        p[P_FX_2_TYPE] = 4.0; // ping pong
        p[P_FX_2_MIX] = (R_DELAY[idx] * 0.4).clamp(0.04, 0.25);
        for i in 0..4 { p[P_FX_2_PARAM_1 + i] = q.r(0.3, 0.7); }
    }
    if cat == 5 { p[P_FX_1_MIX] = 0.0; p[P_L1_SEND_VERB] = 0.03; p[P_L1_SEND_DELAY] = 0.0; }
    if cat == 8 {
        p[P_ARP_ON] = 1.0;
        p[P_ARP_MODE] = 0.0;
        p[P_ARP_RATE] = R_ARP_RATE[idx] as f32;
        p[P_ARP_OCTAVES] = 1.0;
        p[P_ARP_SWING] = 0.5 + R_SWING[idx] * 0.5;
        p[P_ARP_GATE] = R_GATE[idx].clamp(0.3, 0.8);
        for i in 0..STEPS {
            steps[i] = Step {
                velocity: if i % 8 == 7 && q.f() < 0.3 { 0. } else { q.r(0.65, 1.) },
                length: R_GATE[idx].clamp(0.3, 0.9),
                transpose: R_ARP[idx][i % 8],
                tie: false,
            };
        }
    }
    Vec::new() // macros are live offsets in lib.rs, preserving edits
}
