//! Envelopes, LFOs and the mod matrix — Phase 1 MODULATION subsystem.
//!
//! Owns the per-Layer Amp/Filter envelopes, the 4 Mod Envelopes, and
//! the editors (LFO Select + 6 fields, Mod Select + 6 fields incl.
//! Smooth Fall). All 8 LFO configurations and all 48 matrix slots are
//! PATCH STATE in [`ModEngine::lfo_cfg`] / [`ModEngine::matrix`],
//! edited one at a time through the editor parameters (lib.rs owns
//! the editor settle law and the state sections) — going 24 -> 48
//! slots and 6 -> 8 LFOs in the 482 surface cost no new parameters
//! beyond Smooth Fall. Slots 25..=48 default INACTIVE (amount 0), so
//! the expansion does not double the old 24 default slots' offsets.
//!
//! Model (DESIGN.md §4): sources are evaluated PER BLOCK; the matrix is
//! applied as offset sums on target parameters; per-slot smoothing is a
//! one-pole on the offset. Source indices follow the MOD_SOURCES name
//! list (47) and targets the MOD_TARGETS list (150) in params_gen.
//!
//! ## Source conventions (index = MOD_SOURCES list order)
//!
//! * Bipolar (−1..+1): LFO 1–8, Orb X/Y, Key Track (0 at note 60),
//!   Pitch Bend, LFO 1/2/7/8 Inv (negated LFOs), Alternating
//!   (+1 / −1 on successive strikes, instance strike sequence).
//! * Unipolar (0..1): Mod Env 1–4 (× their Amount param), Amp/Filt Env,
//!   Velocity, Mod Wheel, Aftertouch, Poly AT, Macro 1–6 (the six
//!   Adaptive Globals, params 458..=463), Breath, Pedal, Quad Fader,
//!   Arp Step, Manual, Env Follower, Voice Num.
//! * Constant = 1.0; Bias = a fixed 0.5 centre offset; Three Step
//!   cycles 0 / 0.5 / 1 per strike; Note Gate / Alt Gate are 0/1;
//!   Clock 16 is a 0/1
//!   square at 16th-note rate (host bpm, silent at bpm 0); Random is a
//!   per-voice value fixed at note-on (deterministic hash of the
//!   strike, so a patch sounds the same every time it is played).
//!
//! External performance inputs (Pitch Bend, Mod Wheel, pressures,
//! Breath, Pedal) are fed into [`ModEngine`]'s public fields by the
//! engine (lib.rs MIDI path) each block — the Pitch Bend *source*
//! therefore tracks exactly the same normalised bend value the
//! performance path feeds `VoiceCtx.bend`.
//!
//! ## Envelope law
//!
//! [`Envelope::process`] takes real units (seconds / level). Segments
//! are linear; Attack runs from the current value to 1, Decay falls to
//! the Sustain level, Release falls from `level_at_release` to 0 in
//! `r` seconds. Loop modes (Mod Envelopes only, set by the voice
//! advance from the Loop param): Loop restarts Attack on reaching
//! Sustain; Ping Pong falls back to 0 and restarts. An explicit
//! `release()` always wins over looping. Chaos (Mod Envelopes only)
//! jitters each sample's segment rate by up to ±45 % × chaos from a
//! deterministic per-envelope hash — chaos 0 is the exact ADSR.
//!
//! ## LFO law
//!
//! Shapes: Sine, Triangle, Square, Saw Up, Saw Down, Ramp (exponential
//! rise), S and H, Noise — the frozen LFO shape list. Free rate maps
//! the Rate param log-wise 0.05..40 Hz ([`lfo_hz`]); a non-Free Rate
//! Sync selects a beat division of the host bpm (silently falls back
//! to the free rate when no tempo is known). Delay silences the LFO,
//! then Fade ramps its gain 0→1; both map param² × 2000 ms. The LFO's
//! Amount param is a plain 0..1 gain on the source value.
//!
//! ## Matrix law
//!
//! Per slot: `raw = source × Amount × (−1 if Invert else +1)`; Amount
//! is the frozen Float param read directly (0..1, default 0.5). Each
//! slot's contribution runs through its own one-pole smoother with
//! separate rise/fall times (Smooth = rise, Smooth Fall = fall,
//! chosen by whether the raw value is above or below the smoother
//! state; 0 = instant, otherwise τ = value² × 250 ms, per block). Contributions sum per target into
//! `VoiceMod::offsets`. [`target_param`] maps a target index onto the
//! frozen parameter it offsets, and [`apply_to_params`] folds the
//! offsets into a modulated param array clamped to `RANGES`.
//! Targets 90..=149 carry the spike's "Macro N Amt" placeholder names
//! (kept verbatim in the frozen surface); they map onto the six Macro
//! params cyclically so every one of the 150 targets is live.

//! ## Intelligent poly modulation (automatic, 0 parameters)
//!
//! Envelopes were ALWAYS per-voice here (every [`VoiceMod`] owns its
//! 4 amp + 4 filter + 4 mod envelopes); the LFOs were the one shared
//! bank. Each voice now also owns 8 LFO states, reset at its note-on
//! and advanced every block it sounds, so when poly aftertouch is
//! detected ([`ModEngine::poly_modulation`], latched by lib.rs on the
//! first 0xA0) the matrix simply reads the voice's own LFOs — phase,
//! delay and fade per note, no restart jump at detection. Before
//! detection the shared bank drives every voice identically, as
//! before. Honest limits: LFO/envelope sources are block-rate, the
//! global matrix pass (FX/master targets) stays shared, and there is
//! no MPE (the MPC MIDI path does not offer it).
//!
use crate::params_gen::*;

pub const MOD_ENV_COUNT: usize = 4;
pub const LFO_COUNT: usize = 8;
pub const MATRIX_SLOTS: usize = 48;
pub const SOURCE_COUNT: usize = 47;
pub const TARGET_COUNT: usize = 150;
const LAYER_STRIDE: usize = 66; // Package A: Harmonia On dropped

/// One matrix slot as patch state: [source, target, amount, invert,
/// smooth rise, smooth fall], in the editor parameters' own units
/// and defaults.
pub const DEFAULT_MATRIX_SLOT: [f32; 6] = [0.0, 0.0, 0.5, 0.0, 0.5, 0.5];
/// Slots 25..=48 as shipped: present and editable, amount 0 (see docs).
pub const INACTIVE_MATRIX_SLOT: [f32; 6] = [0.0, 0.0, 0.0, 0.0, 0.5, 0.5];

/// The stored matrix a fresh patch starts from.
pub fn default_matrix() -> [[f32; 6]; MATRIX_SLOTS] {
    let mut m = [INACTIVE_MATRIX_SLOT; MATRIX_SLOTS];
    m[..24].fill(DEFAULT_MATRIX_SLOT);
    m
}

/// Source index of LFO `i` (0-based): 1-6 sit at 0..=5, 7/8 were
/// appended at 40/41 so no existing source index moved.
pub fn lfo_source(i: usize) -> usize {
    if i < 6 { i } else { SRC_LFO_7 + (i - 6) }
}
/// One LFO configuration as patch state:
/// [shape, rate, rate sync, delay, fade, amount], editor units/defaults.
pub const DEFAULT_LFO_CFG: [f32; 6] = [0.0, 0.5, 0.0, 0.5, 0.5, 0.5];

// Source indices (MOD_SOURCES order in params_gen).
pub const SRC_LFO_1: usize = 0;
pub const SRC_MODENV_1: usize = 6;
pub const SRC_AMP_ENV: usize = 10;
pub const SRC_FILT_ENV: usize = 11;
pub const SRC_VELOCITY: usize = 12;
pub const SRC_KEY_TRACK: usize = 13;
pub const SRC_MOD_WHEEL: usize = 14;
pub const SRC_AFTERTOUCH: usize = 15;
pub const SRC_POLY_AT: usize = 16;
pub const SRC_ORB_X: usize = 17;
pub const SRC_ORB_Y: usize = 18;
pub const SRC_MACRO_1: usize = 19;
pub const SRC_RANDOM: usize = 25;
pub const SRC_CONSTANT: usize = 26;
pub const SRC_ARP_STEP: usize = 27;
pub const SRC_PITCH_BEND: usize = 28;
pub const SRC_BREATH: usize = 29;
pub const SRC_PEDAL: usize = 30;
pub const SRC_QUAD_FADER: usize = 31;
pub const SRC_NOTE_GATE: usize = 32;
pub const SRC_LFO_1_INV: usize = 33;
pub const SRC_LFO_2_INV: usize = 34;
pub const SRC_ENV_FOLLOWER: usize = 35;
pub const SRC_VOICE_NUM: usize = 36;
pub const SRC_ALT_GATE: usize = 37;
pub const SRC_CLOCK_16: usize = 38;
pub const SRC_MANUAL: usize = 39;
// appended in the 482 surface; indices 0..=39 never moved
pub const SRC_LFO_7: usize = 40;
pub const SRC_LFO_8: usize = 41;
pub const SRC_LFO_7_INV: usize = 42;
pub const SRC_LFO_8_INV: usize = 43;
pub const SRC_ALTERNATING: usize = 44;
pub const SRC_THREE_STEP: usize = 45;
pub const SRC_BIAS: usize = 46;

/// Normalised envelope time param (0..1) → seconds, log law:
/// 1 ms at 0, 100 ms at 0.5, 10 s at 1.
pub fn env_seconds(p: f32) -> f32 {
    0.001 * 10000f32.powf(p.clamp(0.0, 1.0))
}

/// Normalised LFO Rate param (0..1) → Hz, log law 0.05..40 Hz.
pub fn lfo_hz(p: f32) -> f32 {
    0.05 * 800f32.powf(p.clamp(0.0, 1.0))
}

/// Beat length (in quarter-note beats) of a Rate Sync index
/// (NAMES list: Free, 1/1, 1/2, 1/2T, 1/4, 1/4T, 1/8, 1/8T, 1/16,
/// 1/16T, 1/32, 3/16, 3/8). `None` for Free / out of range.
pub fn sync_beats(sync: usize) -> Option<f32> {
    Some(match sync {
        1 => 4.0,
        2 => 2.0,
        3 => 2.0 * 2.0 / 3.0,
        4 => 1.0,
        5 => 2.0 / 3.0,
        6 => 0.5,
        7 => 0.5 * 2.0 / 3.0,
        8 => 0.25,
        9 => 0.25 * 2.0 / 3.0,
        10 => 0.125,
        11 => 0.75,
        12 => 1.5,
        _ => return None,
    })
}

/// Map a matrix target index (MOD_TARGETS, 150) onto the frozen
/// parameter index it offsets. Per-Layer targets repeat every 20:
/// Cutoff 1/2, Res 1/2, WT Pos, Pitch (Fine Tune), Level (Osc Level),
/// Pan, FM Amt, Grain Dens, Grain Size, Harm Level (Harm 1), Env Amt
/// (F1 Env Amt), Saturation, Freq Shift, Detune (Unison), Send Verb,
/// Send Dly, Amp (Layer Level), Timbre (Timbre Shift).
pub fn target_param(target: usize) -> Option<usize> {
    if target >= TARGET_COUNT {
        return None;
    }
    if target < 80 {
        let layer = target / 20;
        let base = layer * LAYER_STRIDE;
        let off = match target % 20 {
            0 => P_L1_F1_CUTOFF,
            1 => P_L1_F2_CUTOFF,
            2 => P_L1_F1_RES,
            3 => P_L1_F2_RES,
            4 => P_L1_WT_POSITION,
            5 => P_L1_FINE_TUNE,
            6 => P_L1_OSC_LEVEL,
            7 => P_L1_PAN,
            8 => P_L1_FM_AMOUNT,
            9 => P_L1_GRAIN_DENSITY,
            10 => P_L1_GRAIN_SIZE,
            11 => P_L1_HARM_1_LEVEL,
            12 => P_L1_F1_ENV_AMT,
            13 => P_L1_FILTER_SATURATE,
            14 => P_L1_FREQ_SHIFT,
            15 => P_L1_UNISON_DETUNE,
            16 => P_L1_SEND_VERB,
            17 => P_L1_SEND_DELAY,
            18 => P_L1_LEVEL,
            _ => P_L1_TIMBRE_SHIFT,
        };
        return Some(off + base);
    }
    Some(match target {
        80 => P_FX_1_MIX,
        81 => P_FX_2_MIX,
        82 => P_FX_3_MIX,
        83 => P_FX_4_MIX,
        84 => P_FX_5_MIX,
        85 => P_FX_6_MIX,
        86 => P_ORB_DEPTH,
        87 => P_ARP_SWING,
        88 => P_MASTER_CUTOFF,
        89 => P_MASTER_RES,
        // 90..=149: the spike's "Macro N Amt" placeholder targets —
        // mapped onto the six Macro params cyclically (see module docs).
        t => P_MACRO_TONE + (t - 90) % 6,
    })
}

/// Fold a voice's matrix offsets into a modulated param array,
/// clamped to each target's frozen range.
pub fn apply_to_params(voice: &VoiceMod, mp: &mut [f32; NP]) {
    for t in 0..TARGET_COUNT {
        let o = voice.offsets[t];
        if o == 0.0 {
            continue;
        }
        if let Some(pi) = target_param(t) {
            let (lo, hi) = RANGES[pi];
            mp[pi] = (mp[pi] + o).clamp(lo, hi);
        }
    }
}

/// Deterministic hash → 0..1 (xorshift32 finaliser). Arch-clean: the
/// same inputs give the same value on host, aarch64 and armv7.
fn hash01(mut x: u32) -> f32 {
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    (x >> 8) as f32 / 16_777_216.0
}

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
    /// 0 = Off, 1 = Loop, 2 = Ping Pong (Mod Envelopes; set by the
    /// voice advance from the Loop param before processing)
    pub loop_mode: u8,
    /// deterministic chaos hash state
    rng: u32,
    pingpong_fall: bool,
}

impl Envelope {
    pub fn new() -> Envelope {
        Envelope {
            stage: EnvStage::Idle,
            value: 0.0,
            level_at_release: 0.0,
            loop_mode: 0,
            rng: 0x2545_F491,
            pingpong_fall: false,
        }
    }

    pub fn trigger(&mut self) {
        self.stage = EnvStage::Attack;
        self.pingpong_fall = false;
        // reseed the chaos walk per strike, deterministically
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223) | 1;
    }

    pub fn release(&mut self) {
        self.level_at_release = self.value;
        self.stage = EnvStage::Release;
        self.pingpong_fall = false; // an explicit release always wins
    }

    fn chaos_mul(&mut self, chaos: f32) -> f32 {
        if chaos <= 0.0 {
            return 1.0;
        }
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        let r = (self.rng >> 8) as f32 / 16_777_216.0; // 0..1
        1.0 + chaos.clamp(0.0, 1.0) * (r * 2.0 - 1.0) * 0.45
    }

    /// Advance one sample. `a/d/s/r` are the ADSR params in real units
    /// (seconds / level) already mapped from the normalised surface by
    /// the caller; `chaos` (Mod Envelopes only) is 0..1.
    pub fn process(&mut self, a: f32, d: f32, s: f32, r: f32, chaos: f32, inv_sr: f32) -> f32 {
        let dt = if inv_sr > 0.0 { inv_sr } else { 1.0 / 44100.0 };
        let a = a.max(0.0005);
        let d = d.max(0.0005);
        let r = r.max(0.0005);
        let s = s.clamp(0.0, 1.0);
        match self.stage {
            EnvStage::Idle => {
                self.value = 0.0;
            }
            EnvStage::Attack => {
                self.value += dt / a * self.chaos_mul(chaos);
                if self.value >= 1.0 {
                    self.value = 1.0;
                    self.stage = EnvStage::Decay;
                }
            }
            EnvStage::Decay => {
                self.value -= dt / d * (1.0 - s) * self.chaos_mul(chaos);
                if self.value <= s {
                    self.value = s;
                    match self.loop_mode {
                        1 => {
                            // Loop: restart the attack/decay cycle.
                            self.value = 0.0;
                            self.stage = EnvStage::Attack;
                        }
                        2 => {
                            // Ping Pong: fall back to 0, then restart.
                            self.level_at_release = self.value;
                            self.pingpong_fall = true;
                            self.stage = EnvStage::Release;
                        }
                        _ => self.stage = EnvStage::Sustain,
                    }
                }
            }
            EnvStage::Sustain => {
                self.value = s;
            }
            EnvStage::Release => {
                let top = if self.level_at_release > 0.0 { self.level_at_release } else { 1.0 };
                self.value -= dt / r * top * self.chaos_mul(chaos);
                if self.value <= 0.0 {
                    self.value = 0.0;
                    if self.pingpong_fall && self.loop_mode == 2 {
                        self.pingpong_fall = false;
                        self.stage = EnvStage::Attack;
                    } else {
                        self.stage = EnvStage::Idle;
                    }
                }
            }
        }
        self.value = self.value.clamp(0.0, 1.0);
        self.value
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
    started: bool,
    rng: u32,
    /// per-voice S&H/Noise seed salt (0 for the shared bank)
    pub seed_salt: u32,
    sh_value: f32,
    noise_smooth: f32,
}

impl Lfo {
    pub fn new() -> Lfo {
        Lfo {
            phase: 0.0,
            fade_gain: 0.0,
            delay_left: 0,
            value: 0.0,
            started: false,
            rng: 0x9E37_79B9,
            seed_salt: 0,
            sh_value: 0.0,
            noise_smooth: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.phase = 0.0;
        self.fade_gain = 0.0;
        self.value = 0.0;
        self.delay_left = 0;
        self.started = false;
        self.sh_value = 0.0;
        self.noise_smooth = 0.0;
    }

    fn next_rand(&mut self) -> f32 {
        // per-LFO deterministic walk (seeded distinctly by ModEngine)
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / 16_777_216.0 * 2.0 - 1.0
    }

    /// Pure shape function at a phase in cycles (S&H / Noise are
    /// stateful and handled in `process_block`, returning 0 here).
    pub fn shape_value(shape: usize, phase: f64) -> f32 {
        let p = phase - phase.floor();
        match shape {
            0 => (p * std::f64::consts::TAU).sin() as f32, // Sine
            1 => {
                // Triangle: -1 at 0, +1 at 0.5
                if p < 0.5 {
                    (p * 4.0 - 1.0) as f32
                } else {
                    (3.0 - p * 4.0) as f32
                }
            }
            2 => {
                if p < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            } // Square
            3 => (p * 2.0 - 1.0) as f32,                  // Saw Up
            4 => (1.0 - p * 2.0) as f32,                  // Saw Down
            5 => ((p * 3.0).exp() - 1.0) as f32 / ((3.0f64).exp() - 1.0) as f32 * 2.0 - 1.0, // Ramp
            _ => 0.0,
        }
    }

    /// Evaluate one block: returns the LFO's value at block start and
    /// advances phase by `frames`. Shape/rate/sync come from params.
    pub fn process_block(
        &mut self,
        cfg: &[f32; 6],
        lfo: usize,
        sample_rate: f32,
        frames: usize,
        bpm: f32,
    ) -> f32 {
        let sr = if sample_rate > 0.0 { sample_rate } else { 44100.0 };
        let _ = lfo.min(LFO_COUNT - 1);
        let shape = cfg[0] as usize;
        let sync = cfg[2] as usize;
        let delay_ms = cfg[3].clamp(0.0, 1.0).powi(2) * 2000.0;
        let fade_ms = cfg[4].clamp(0.0, 1.0).powi(2) * 2000.0;
        let amount = cfg[5].clamp(0.0, 1.0);

        if !self.started {
            self.started = true;
            self.delay_left = (delay_ms * sr / 1000.0) as u32;
            self.fade_gain = if fade_ms <= 0.0 { 1.0 } else { 0.0 };
            // distinct deterministic seed per LFO for S&H / Noise
            self.rng = 0x9E37_79B9u32 ^ ((lfo as u32 + 1).wrapping_mul(0x85EB_CA6B)) ^ self.seed_salt;
            if self.rng == 0 {
                self.rng = 1;
            }
        }

        // delay: silent, phase held
        let mut live_frames = frames;
        if self.delay_left > 0 {
            let used = (self.delay_left as usize).min(frames);
            self.delay_left -= used as u32;
            live_frames = frames - used;
            if live_frames == 0 {
                self.value = 0.0;
                return self.value;
            }
        }
        // fade-in after the delay
        if fade_ms > 0.0 && self.fade_gain < 1.0 {
            self.fade_gain =
                (self.fade_gain + live_frames as f32 / (fade_ms * sr / 1000.0)).min(1.0);
        } else {
            self.fade_gain = 1.0;
        }

        // rate: synced division when a tempo exists, else free
        let hz = match sync_beats(sync) {
            Some(beats) if bpm > 0.0 => (bpm / 60.0) / beats,
            _ => lfo_hz(cfg[1]),
        };

        // value at block start
        let raw = match shape {
            6 => self.sh_value,       // S and H (updated on wrap below)
            7 => self.noise_smooth,   // Noise (walked below)
            s => Self::shape_value(s, self.phase),
        };
        self.value = raw * amount * self.fade_gain;

        // advance
        let adv = hz as f64 * live_frames as f64 / sr as f64;
        let prev_floor = self.phase.floor();
        self.phase += adv;
        if shape == 6 && self.phase.floor() > prev_floor {
            self.sh_value = self.next_rand();
        }
        if shape == 7 {
            // smooth random walk, one step per block
            let target = self.next_rand();
            self.noise_smooth += (target - self.noise_smooth) * 0.35;
            self.noise_smooth = self.noise_smooth.clamp(-1.0, 1.0);
        }
        if self.phase >= 1_000_000.0 {
            self.phase -= self.phase.floor() as f64; // keep f64 precision sane
        }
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
    /// per-Layer amp envelopes (integration: every layer's ADSR bites,
    /// not just Layer 1's)
    pub amp_envs: [Envelope; 4],
    pub filt_envs: [Envelope; 4],
    pub mod_envs: [Envelope; MOD_ENV_COUNT],
    /// this voice's own 8 LFO states (intelligent poly modulation)
    pub lfos: [Lfo; LFO_COUNT],
    /// smoothed matrix offsets, one per target index
    pub offsets: [f32; TARGET_COUNT],
    /// per-slot smoother state (one-pole per slot, see module docs)
    pub slot_state: [f32; MATRIX_SLOTS],
    // ---- per-voice source context (set at note-on) ----
    pub note: u8,
    pub velocity: f32,
    pub gate: bool,
    pub random: f32,
    pub voice_num: f32,
    pub alt_gate: f32,
    pub poly_at: f32,
    /// +1/-1 alternating and 0/0.5/1 three-step, fixed at note-on
    pub alternating: f32,
    pub three_step: f32,
    /// a real note struck this voice (the global pass never does)
    pub struck: bool,
    strike_count: u32,
}

impl VoiceMod {
    pub fn new() -> VoiceMod {
        VoiceMod {
            amp_envs: [Envelope::new(), Envelope::new(), Envelope::new(), Envelope::new()],
            filt_envs: [Envelope::new(), Envelope::new(), Envelope::new(), Envelope::new()],
            mod_envs: [Envelope::new(), Envelope::new(), Envelope::new(), Envelope::new()],
            lfos: std::array::from_fn(|_| Lfo::new()),
            offsets: [0.0; TARGET_COUNT],
            slot_state: [0.0; MATRIX_SLOTS],
            note: 60,
            velocity: 0.0,
            gate: false,
            random: 0.0,
            voice_num: 0.0,
            alt_gate: 0.0,
            poly_at: 0.0,
            alternating: 0.0,
            three_step: 0.0,
            struck: false,
            strike_count: 0,
        }
    }

    /// Note-on with the voice's context (note, velocity 0..1, pool
    /// index 0..31). Fixes the per-voice sources for this strike.
    #[allow(dead_code)] // engine uses _seq; kept for subsystem tests/callers
    pub fn note_on_ctx(&mut self, note: u8, velocity: f32, voice_idx: usize) {
        let seq = self.strike_count.wrapping_add(1);
        self.note_on_ctx_seq(note, velocity, voice_idx, seq);
    }

    /// As [`VoiceMod::note_on_ctx`], with the INSTANCE strike sequence
    /// (lib.rs counts every musical note-on once, stack overlaps
    /// sharing their note's number) so Alternating / Three Step /
    /// Alt Gate cycle across the pool, not per recycled voice slot.
    pub fn note_on_ctx_seq(&mut self, note: u8, velocity: f32, voice_idx: usize, seq: u32) {
        self.note = note;
        self.velocity = velocity.clamp(0.0, 1.0);
        self.voice_num = voice_idx.min(31) as f32 / 31.0;
        self.strike_count = seq;
        self.random = hash01(
            0xA53A_9D01u32
                ^ (note as u32).wrapping_mul(0x0100_0193)
                ^ (self.velocity * 127.0) as u32 * 7919
                ^ self.strike_count.wrapping_mul(0x85EB_CA6B),
        );
        self.alt_gate = if seq % 2 == 1 { 1.0 } else { 0.0 };
        self.alternating = if seq % 2 == 1 { 1.0 } else { -1.0 };
        self.three_step = (seq.saturating_sub(1) % 3) as f32 / 2.0;
        for (i, l) in self.lfos.iter_mut().enumerate() {
            l.seed_salt = seq.wrapping_mul(0x9E37_79B9)
                ^ (note as u32).wrapping_mul(0x85EB_CA6B)
                ^ ((i as u32 + 1) * 7919);
        }
        self.note_on();
    }

    pub fn note_on(&mut self) {
        self.gate = true;
        self.struck = true;
        for l in self.lfos.iter_mut() {
            l.reset(); // phase/delay/fade belong to this note
        }
        for e in self.amp_envs.iter_mut().chain(self.filt_envs.iter_mut()) {
            e.trigger();
        }
        for e in self.mod_envs.iter_mut() {
            e.trigger();
        }
    }

    pub fn note_off(&mut self) {
        self.gate = false;
        for e in self.amp_envs.iter_mut().chain(self.filt_envs.iter_mut()) {
            e.release();
        }
        for e in self.mod_envs.iter_mut() {
            e.release();
        }
    }

    /// Advance this voice's envelopes by one block (per-sample steps
    /// internally, so segment shapes are block-size independent).
    /// Each Layer's Amp/Filter pair reads that layer's own ADSR; Mod
    /// Envs read their own params, Loop and Chaos included. Segment
    /// times are mapped once per block, never per sample.
    pub fn advance_envs(&mut self, params: &[f32; NP], frames: usize, sample_rate: f32) {
        let sr = if sample_rate > 0.0 { sample_rate } else { 44100.0 };
        let inv_sr = 1.0 / sr;
        let mut amp = [(0.0, 0.0, 0.0, 0.0); 4];
        let mut filt = [(0.0, 0.0, 0.0, 0.0); 4];
        for l in 0..4 {
            let b = l * LAYER_STRIDE;
            amp[l] = (
                env_seconds(params[P_L1_AMP_ATTACK + b]),
                env_seconds(params[P_L1_AMP_DECAY + b]),
                params[P_L1_AMP_SUSTAIN + b],
                env_seconds(params[P_L1_AMP_RELEASE + b]),
            );
            filt[l] = (
                env_seconds(params[P_L1_FENV_ATTACK + b]),
                env_seconds(params[P_L1_FENV_DECAY + b]),
                params[P_L1_FENV_SUSTAIN + b],
                env_seconds(params[P_L1_FENV_RELEASE + b]),
            );
        }
        let mut menv = [(0.0, 0.0, 0.0, 0.0, 0.0); MOD_ENV_COUNT];
        for i in 0..MOD_ENV_COUNT {
            let b = P_MODENV_1_ATTACK + i * 7;
            self.mod_envs[i].loop_mode = params[b + 4] as u8;
            menv[i] = (
                env_seconds(params[b]),
                env_seconds(params[b + 1]),
                params[b + 2],
                env_seconds(params[b + 3]),
                params[b + 5],
            );
        }
        for _ in 0..frames {
            for l in 0..4 {
                let (a, d, sus, r) = amp[l];
                self.amp_envs[l].process(a, d, sus, r, 0.0, inv_sr);
                let (a, d, sus, r) = filt[l];
                self.filt_envs[l].process(a, d, sus, r, 0.0, inv_sr);
            }
            for i in 0..MOD_ENV_COUNT {
                let (a, d, sus, r, chaos) = menv[i];
                self.mod_envs[i].process(a, d, sus, r, chaos, inv_sr);
            }
        }
    }

    /// Every layer's amp envelope has finished (voice retirement).
    pub fn amp_idle(&self) -> bool {
        self.amp_envs.iter().all(|e| e.is_idle())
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
    /// PATCH STATE: all 48 matrix slots (see DEFAULT_MATRIX_SLOT)
    pub matrix: [[f32; 6]; MATRIX_SLOTS],
    /// PATCH STATE: all 8 LFO configurations (see DEFAULT_LFO_CFG)
    pub lfo_cfg: [[f32; 6]; LFO_COUNT],
    /// source values for the current block, indexed by MOD_SOURCES
    pub sources: [f32; SOURCE_COUNT],
    // ---- external performance / engine inputs (fed by lib.rs) ----
    /// normalised pitch bend −1..+1 — the same value the performance
    /// path feeds `VoiceCtx.bend`
    pub bend: f32,
    pub mod_wheel: f32,
    pub channel_pressure: f32,
    pub breath: f32,
    /// sustain pedal, 0..1
    pub pedal: f32,
    /// free "Manual" source, set by the engine/face
    pub manual: f32,
    /// Quadzone fader source value 0..1 (orbzone owns the fader; the
    /// engine feeds the previous block's value here)
    pub quad_fader: f32,
    /// arp step position 0..1 (arp owns the sequencer; fed per block)
    pub arp_step: f32,
    /// input level for the Env Follower source (fed per block)
    pub input_level: f32,
    /// poly aftertouch seen: LFO sources go per-voice (module docs).
    /// A controller capability, latched for the instance — not patch
    /// state, and a patch load does not un-detect the controller.
    pub poly_modulation: bool,
    follower: f32,
    clock_phase: f64,
    sample_rate: f32,
    bpm: f32,
}

impl ModEngine {
    pub fn new() -> ModEngine {
        ModEngine {
            lfos: std::array::from_fn(|_| Lfo::new()),
            matrix: default_matrix(),
            lfo_cfg: [DEFAULT_LFO_CFG; LFO_COUNT],
            sources: [0.0; SOURCE_COUNT],
            bend: 0.0,
            mod_wheel: 0.0,
            channel_pressure: 0.0,
            breath: 0.0,
            pedal: 0.0,
            manual: 0.0,
            quad_fader: 0.0,
            arp_step: 0.0,
            input_level: 0.0,
            poly_modulation: false,
            follower: 0.0,
            clock_phase: 0.0,
            sample_rate: 44100.0,
            bpm: 0.0,
        }
    }

    /// Per block: evaluate shared sources (LFOs, orb, macros, wheel,
    /// pressure…) into `sources`, then sum the 48 matrix slots into each
    /// active voice's smoothed target offsets.
    pub fn process_block(
        &mut self,
        params: &[f32; NP],
        sample_rate: f32,
        frames: usize,
        bpm: f32,
    ) {
        self.sample_rate = if sample_rate > 0.0 { sample_rate } else { 44100.0 };
        self.bpm = bpm;
        let s = &mut self.sources;
        for i in 0..LFO_COUNT {
            let cfg = self.lfo_cfg[i];
            s[lfo_source(i)] =
                self.lfos[i].process_block(&cfg, i, self.sample_rate, frames, bpm);
        }
        s[SRC_LFO_1_INV] = -s[0];
        s[SRC_LFO_2_INV] = -s[1];
        s[SRC_LFO_7_INV] = -s[SRC_LFO_7];
        s[SRC_LFO_8_INV] = -s[SRC_LFO_8];
        s[SRC_ALTERNATING] = 0.0; // per-voice, overlaid in apply_matrix
        s[SRC_THREE_STEP] = 0.0;
        s[SRC_BIAS] = 0.5;
        // per-voice sources (envs, velocity…) are overlaid per voice in
        // apply_matrix; the shared slots here carry their defaults.
        s[SRC_MODENV_1] = 0.0;
        s[SRC_MODENV_1 + 1] = 0.0;
        s[SRC_MODENV_1 + 2] = 0.0;
        s[SRC_MODENV_1 + 3] = 0.0;
        s[SRC_AMP_ENV] = 0.0;
        s[SRC_FILT_ENV] = 0.0;
        s[SRC_VELOCITY] = 0.0;
        s[SRC_KEY_TRACK] = 0.0;
        s[SRC_POLY_AT] = 0.0;
        s[SRC_RANDOM] = 0.0;
        s[SRC_NOTE_GATE] = 0.0;
        s[SRC_VOICE_NUM] = 0.0;
        s[SRC_ALT_GATE] = 0.0;
        // performance / global sources
        s[SRC_MOD_WHEEL] = self.mod_wheel.clamp(0.0, 1.0);
        s[SRC_AFTERTOUCH] = self.channel_pressure.clamp(0.0, 1.0);
        // Orb Depth scales how far the cursor can push its sources
        let depth = params[P_ORB_DEPTH].clamp(0.0, 1.0);
        s[SRC_ORB_X] = (params[P_ORB_X].clamp(0.0, 1.0) * 2.0 - 1.0) * depth;
        s[SRC_ORB_Y] = (params[P_ORB_Y].clamp(0.0, 1.0) * 2.0 - 1.0) * depth;
        for m in 0..6 {
            s[SRC_MACRO_1 + m] = params[P_MACRO_TONE + m].clamp(0.0, 1.0);
        }
        s[SRC_CONSTANT] = 1.0;
        s[SRC_ARP_STEP] = self.arp_step.clamp(0.0, 1.0);
        s[SRC_PITCH_BEND] = self.bend.clamp(-1.0, 1.0);
        s[SRC_BREATH] = self.breath.clamp(0.0, 1.0);
        s[SRC_PEDAL] = self.pedal.clamp(0.0, 1.0);
        s[SRC_QUAD_FADER] = self.quad_fader.clamp(0.0, 1.0);
        // env follower: one-pole chase of the fed input level
        let target = self.input_level.clamp(0.0, 1.0);
        self.follower += (target - self.follower) * 0.25;
        s[SRC_ENV_FOLLOWER] = self.follower;
        // clock 16: square at 16th notes under the host tempo
        if bpm > 0.0 && frames > 0 {
            self.clock_phase += frames as f64 / self.sample_rate as f64 * (bpm as f64 / 60.0) * 4.0;
            if self.clock_phase >= 1_000_000.0 {
                self.clock_phase -= self.clock_phase.floor();
            }
            s[SRC_CLOCK_16] = if self.clock_phase.fract() < 0.5 { 1.0 } else { 0.0 };
        } else {
            s[SRC_CLOCK_16] = 0.0;
        }
        s[SRC_MANUAL] = self.manual.clamp(0.0, 1.0);
    }

    /// Apply the matrix to one voice: offset sums + per-slot one-pole
    /// smoothing, written into `voice.offsets`.
    pub fn apply_matrix(&self, params: &[f32; NP], voice: &mut VoiceMod, frames: usize) {
        voice.advance_envs(params, frames, self.sample_rate);

        // voice-local source view: shared sources + this voice's own
        let mut src = self.sources;
        for i in 0..MOD_ENV_COUNT {
            let amt = params[P_MODENV_1_AMOUNT + i * 7].clamp(0.0, 1.0);
            src[SRC_MODENV_1 + i] = voice.mod_envs[i].value * amt;
        }
        // the shared Amp/Filt Env sources carry Layer 1's pair; every
        // layer's own pair still drives its own gain and filter
        src[SRC_AMP_ENV] = voice.amp_envs[0].value;
        src[SRC_FILT_ENV] = voice.filt_envs[0].value;
        src[SRC_VELOCITY] = voice.velocity;
        src[SRC_KEY_TRACK] = ((voice.note as f32 - 60.0) / 60.0).clamp(-1.0, 1.0);
        src[SRC_POLY_AT] = voice.poly_at.clamp(0.0, 1.0);
        src[SRC_RANDOM] = voice.random;
        src[SRC_NOTE_GATE] = if voice.gate { 1.0 } else { 0.0 };
        src[SRC_VOICE_NUM] = voice.voice_num;
        src[SRC_ALT_GATE] = voice.alt_gate;
        src[SRC_ALTERNATING] = voice.alternating;
        src[SRC_THREE_STEP] = voice.three_step;
        // this voice's LFOs always advance while it sounds (block rate,
        // 8 states) so detection mid-note finds true per-note phase;
        // they are only READ once poly aftertouch has been detected
        if voice.struck {
            let mut vals = [0.0f32; LFO_COUNT];
            for i in 0..LFO_COUNT {
                let cfg = self.lfo_cfg[i];
                vals[i] = voice.lfos[i].process_block(&cfg, i, self.sample_rate, frames, self.bpm);
            }
            if self.poly_modulation {
                for i in 0..LFO_COUNT {
                    src[lfo_source(i)] = vals[i];
                }
                src[SRC_LFO_1_INV] = -vals[0];
                src[SRC_LFO_2_INV] = -vals[1];
                src[SRC_LFO_7_INV] = -vals[6];
                src[SRC_LFO_8_INV] = -vals[7];
            }
        }

        let block_ms = frames as f32 / self.sample_rate * 1000.0;
        let mut sums = [0.0f32; TARGET_COUNT];
        for slot in 0..MATRIX_SLOTS {
            let m = self.matrix[slot];
            let src_idx = (m[0] as usize).min(SOURCE_COUNT - 1);
            let tgt_idx = (m[1] as usize).min(TARGET_COUNT - 1);
            let amount = m[2].clamp(0.0, 1.0);
            if amount == 0.0 && voice.slot_state[slot] == 0.0 {
                continue; // inactive slots (25..=48 by default) cost nothing
            }
            let invert = m[3] > 0.5;
            let raw = src[src_idx] * amount * if invert { -1.0 } else { 1.0 };
            // separate rise/fall: Smooth going up, Smooth Fall coming down
            let smooth = if raw >= voice.slot_state[slot] { m[4] } else { m[5] }
                .clamp(0.0, 1.0);
            let coeff = if smooth <= 0.001 || block_ms <= 0.0 {
                1.0
            } else {
                let tau_ms = smooth * smooth * 250.0;
                1.0 - (-block_ms / tau_ms).exp()
            };
            voice.slot_state[slot] += (raw - voice.slot_state[slot]) * coeff;
            sums[tgt_idx] += voice.slot_state[slot];
        }
        voice.offsets = sums;
    }
}

impl Default for ModEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params_gen::DEFAULTS;

    const SR: f32 = 44100.0;

    fn cleared_params() -> [f32; NP] {
        DEFAULTS
    }

    /// An engine with every stored matrix slot neutralised.
    fn cleared_engine() -> ModEngine {
        let mut e = ModEngine::new();
        for m in e.matrix.iter_mut() {
            m[2] = 0.0; // amount
            m[4] = 0.0; // smooth rise = instant
            m[5] = 0.0; // smooth fall = instant
        }
        e
    }

    fn set_slot(e: &mut ModEngine, slot: usize, src: usize, tgt: usize, amt: f32, invert: bool) {
        e.matrix[slot] = [src as f32, tgt as f32, amt, if invert { 1.0 } else { 0.0 }, 0.0, 0.0];
    }

    // ------------------------------------------------ envelopes
    #[test]
    fn envelope_adsr_stages_and_levels() {
        let mut e = Envelope::new();
        assert!(e.is_idle());
        e.trigger();
        let inv = 1.0 / SR;
        // attack 10 ms to full
        let mut v = 0.0;
        for _ in 0..441 {
            v = e.process(0.01, 0.1, 0.6, 0.05, 0.0, inv);
        }
        assert!((v - 1.0).abs() < 0.01, "attack peak {}", v);
        assert_eq!(e.stage, EnvStage::Decay);
        // decay 100 ms to sustain 0.6
        for _ in 0..4410 {
            v = e.process(0.01, 0.1, 0.6, 0.05, 0.0, inv);
        }
        assert!((v - 0.6).abs() < 0.01, "sustain {}", v);
        assert_eq!(e.stage, EnvStage::Sustain);
        for _ in 0..1000 {
            v = e.process(0.01, 0.1, 0.6, 0.05, 0.0, inv);
        }
        assert!((v - 0.6).abs() < 1e-6, "sustain holds");
        e.release();
        for _ in 0..2400 {
            v = e.process(0.01, 0.1, 0.6, 0.05, 0.0, inv);
        }
        assert!(v <= 0.01, "release tail {}", v);
        assert!(e.is_idle());
    }

    #[test]
    fn envelope_loop_and_pingpong_cycle_but_release_wins() {
        let inv = 1.0 / SR;
        // Loop: never settles at sustain; value keeps cycling
        let mut e = Envelope::new();
        e.loop_mode = 1;
        e.trigger();
        let mut saw_low = false;
        let mut saw_high = false;
        for i in 0..44100 {
            let v = e.process(0.01, 0.01, 0.5, 0.05, 0.0, inv);
            if i > 20000 && v < 0.1 {
                saw_low = true;
            }
            if i > 20000 && v > 0.9 {
                saw_high = true;
            }
        }
        assert!(saw_low && saw_high, "loop cycles low {} high {}", saw_low, saw_high);
        // Ping Pong: also cycles (fall + restart), never idles
        let mut e2 = Envelope::new();
        e2.loop_mode = 2;
        e2.trigger();
        for _ in 0..44100 {
            e2.process(0.01, 0.01, 0.5, 0.01, 0.0, inv);
        }
        assert!(!e2.is_idle(), "ping-pong keeps cycling");
        // …but an explicit release ends either mode
        e2.release();
        for _ in 0..4410 {
            e2.process(0.01, 0.01, 0.5, 0.01, 0.0, inv);
        }
        assert!(e2.is_idle(), "release wins over ping-pong");
    }

    #[test]
    fn envelope_chaos_is_bounded_and_deterministic() {
        let inv = 1.0 / SR;
        let run = |chaos: f32| -> Vec<f32> {
            let mut e = Envelope::new();
            e.trigger();
            (0..4410).map(|_| e.process(0.05, 0.05, 0.7, 0.05, chaos, inv)).collect()
        };
        let a = run(0.8);
        let b = run(0.8);
        assert_eq!(a, b, "same strike, same chaos walk (deterministic)");
        assert!(a.iter().all(|v| (0.0..=1.0).contains(v)), "chaos stays in range");
        let clean = run(0.0);
        assert!(a != clean, "chaos actually perturbs the shape");
        let peak = a.iter().cloned().fold(0.0f32, f32::max);
        assert!(peak > 0.9, "chaos env still completes its attack: {}", peak);
    }

    // ------------------------------------------------ LFOs
    fn lfo_params(shape: usize, rate_p: f32, sync: usize) -> [f32; 6] {
        [shape as f32, rate_p, sync as f32, 0.0, 0.0, 1.0]
    }

    #[test]
    fn lfo_shapes_at_known_phases() {
        // frames=0 evaluates the shape at the current phase, no advance
        let cases: &[(usize, f64, f32)] = &[
            (0, 0.25, 1.0),  // sine peak
            (0, 0.0, 0.0),   // sine zero
            (1, 0.25, 0.0),  // triangle mid rising
            (1, 0.5, 1.0),   // triangle peak
            (2, 0.25, 1.0),  // square high
            (2, 0.75, -1.0), // square low
            (3, 0.0, -1.0),  // saw up start
            (3, 0.5, 0.0),   // saw up mid
            (4, 0.0, 1.0),   // saw down start
        ];
        for (shape, phase, want) in cases {
            let p = lfo_params(*shape, 0.5, 0);
            let mut l = Lfo::new();
            l.phase = *phase;
            let v = l.process_block(&p, 0, SR, 0, 0.0);
            assert!((v - want).abs() < 1e-4, "shape {} phase {}: {} want {}", shape, phase, v, want);
        }
    }

    #[test]
    fn lfo_free_rate_completes_a_cycle_per_second_at_1hz() {
        // pick the Rate param that maps to exactly 1 Hz
        let rp = (1.0f32 / 0.05).ln() / 800f32.ln();
        let p = lfo_params(0, rp, 0);
        assert!((lfo_hz(rp) - 1.0).abs() < 1e-3);
        let mut l = Lfo::new();
        let mut first = None;
        let mut quarter = 0.0;
        for blk in 0..100 {
            let v = l.process_block(&p, 0, SR, 441, 0.0); // 10 ms blocks
            if blk == 0 {
                first = Some(v);
            }
            if blk == 25 {
                quarter = v; // ~0.25 s in: near sine peak
            }
        }
        assert!(quarter > 0.95, "quarter-cycle peak {}", quarter);
        let end = l.process_block(&p, 0, SR, 0, 0.0);
        assert!((end - first.unwrap()).abs() < 0.05, "full cycle returns: {} vs {}", end, first.unwrap());
    }

    #[test]
    fn lfo_sync_rate_follows_bpm() {
        // 1/4 sync (index 4) at 120 bpm = one cycle per beat = 2 Hz
        let p = lfo_params(3, 0.0, 4); // saw up; rate param ignored when synced
        let mut l = Lfo::new();
        l.process_block(&p, 0, SR, 11025, 120.0); // 0.25 s = half a cycle
        assert!((l.phase - 0.5).abs() < 1e-6, "synced phase {}", l.phase);
        // no tempo -> free-rate fallback, no panic, finite value
        let mut l2 = Lfo::new();
        let v = l2.process_block(&p, 0, SR, 128, 0.0);
        assert!(v.is_finite());
    }

    #[test]
    fn lfo_delay_then_fade() {
        let mut p = lfo_params(0, 0.5, 0);
        p[3] = 0.5; // 0.25 * 2000 = 500 ms
        p[4] = 0.5; // 500 ms fade
        let mut l = Lfo::new();
        for _ in 0..40 {
            let v = l.process_block(&p, 0, SR, 441, 0.0); // 400 ms: still in delay
            assert_eq!(v, 0.0, "silent during delay");
        }
        for _ in 0..20 {
            l.process_block(&p, 0, SR, 441, 0.0); // to 600 ms: fading in
        }
        assert!(l.fade_gain > 0.0 && l.fade_gain < 1.0, "mid-fade {}", l.fade_gain);
        for _ in 0..60 {
            l.process_block(&p, 0, SR, 441, 0.0);
        }
        assert_eq!(l.fade_gain, 1.0, "fade completes");
    }

    #[test]
    fn lfo_sh_and_noise_are_bounded_and_move() {
        for shape in [6usize, 7] {
            let p = lfo_params(shape, 0.9, 0);
            let mut l = Lfo::new();
            let mut vals = Vec::new();
            for _ in 0..200 {
                vals.push(l.process_block(&p, 0, SR, 441, 0.0));
            }
            assert!(vals.iter().all(|v| v.abs() <= 1.0), "shape {} bounded", shape);
            let lo = vals.iter().cloned().fold(f32::MAX, f32::min);
            let hi = vals.iter().cloned().fold(f32::MIN, f32::max);
            assert!(hi - lo > 0.2, "shape {} actually moves: {}..{}", shape, lo, hi);
        }
    }

    // ------------------------------------------------ matrix
    #[test]
    fn matrix_constant_source_scaling_and_polarity() {
        let mut eng = cleared_engine();
        eng.process_block(&cleared_params(), SR, 128, 0.0);
        assert_eq!(eng.sources[SRC_CONSTANT], 1.0);

        // Constant (1.0) × amount 0.5 → +0.5 on L1 Cutoff 1 (target 0)
        let mut p = cleared_params();
        set_slot(&mut eng, 0, SRC_CONSTANT, 0, 0.5, false);
        let mut v = VoiceMod::new();
        eng.apply_matrix(&p, &mut v, 128);
        assert!((v.offsets[0] - 0.5).abs() < 1e-6, "offset {}", v.offsets[0]);
        assert!(v.offsets[1..].iter().all(|o| *o == 0.0), "no other target moves");

        // invert flips polarity exactly
        set_slot(&mut eng, 0, SRC_CONSTANT, 0, 0.5, true);
        let mut v2 = VoiceMod::new();
        eng.apply_matrix(&p, &mut v2, 128);
        assert!((v2.offsets[0] + 0.5).abs() < 1e-6, "inverted {}", v2.offsets[0]);

        // amount 0 silences the slot; amount 1 is full scale
        set_slot(&mut eng, 0, SRC_CONSTANT, 0, 0.0, false);
        let mut v3 = VoiceMod::new();
        eng.apply_matrix(&p, &mut v3, 128);
        assert_eq!(v3.offsets[0], 0.0);
        set_slot(&mut eng, 0, SRC_CONSTANT, 0, 1.0, false);
        let mut v4 = VoiceMod::new();
        eng.apply_matrix(&p, &mut v4, 128);
        assert_eq!(v4.offsets[0], 1.0);
    }

    #[test]
    fn matrix_sums_slots_and_keeps_targets_independent() {
        let mut eng = cleared_engine();
        let mut p = cleared_params();
        eng.process_block(&p, SR, 128, 0.0); // evaluates the Constant source
        // two slots onto target 0 (0.3 + 0.4), one onto target 21 (L2 Cutoff 2)
        set_slot(&mut eng, 0, SRC_CONSTANT, 0, 0.3, false);
        set_slot(&mut eng, 1, SRC_CONSTANT, 0, 0.4, false);
        set_slot(&mut eng, 2, SRC_CONSTANT, 21, 0.25, false);
        let mut v = VoiceMod::new();
        eng.apply_matrix(&p, &mut v, 128);
        assert!((v.offsets[0] - 0.7).abs() < 1e-6, "summed {}", v.offsets[0]);
        assert!((v.offsets[21] - 0.25).abs() < 1e-6);
        assert_eq!(v.offsets[1], 0.0);
        // target → param mapping lands on the right frozen params
        assert_eq!(target_param(0), Some(P_L1_F1_CUTOFF));
        assert_eq!(target_param(21), Some(P_L2_F2_CUTOFF));
        assert_eq!(target_param(40), Some(P_L3_F1_CUTOFF));
        assert_eq!(target_param(88), Some(P_MASTER_CUTOFF));
        assert_eq!(target_param(150), None);
        for t in 0..TARGET_COUNT {
            assert!(target_param(t).is_some(), "target {} live", t);
        }
        // apply_to_params folds + clamps
        let mut mp = DEFAULTS;
        let before = mp[P_L1_F1_CUTOFF];
        apply_to_params(&v, &mut mp);
        assert!((mp[P_L1_F1_CUTOFF] - (before + 0.7).min(1.0)).abs() < 1e-6);
        assert!((mp[P_L2_F2_CUTOFF] - (DEFAULTS[P_L2_F2_CUTOFF] + 0.25).min(1.0)).abs() < 1e-6); // filters branch raised cutoff default to 0.8, so this clamps
    }

    #[test]
    fn matrix_smoothing_lags_then_settles() {
        let mut eng = cleared_engine();
        let mut p = cleared_params();
        eng.process_block(&p, SR, 128, 0.0); // evaluates the Constant source
        set_slot(&mut eng, 0, SRC_CONSTANT, 0, 1.0, false);
        eng.matrix[0][4] = 1.0; // smooth max: τ = 250 ms
        let mut v = VoiceMod::new();
        eng.apply_matrix(&p, &mut v, 128);
        assert!(v.offsets[0] > 0.0 && v.offsets[0] < 0.05, "first block lags: {}", v.offsets[0]);
        for _ in 0..400 {
            eng.apply_matrix(&p, &mut v, 128);
        }
        assert!((v.offsets[0] - 1.0).abs() < 0.01, "settles to full: {}", v.offsets[0]);
    }

    #[test]
    fn pitch_bend_source_tracks_the_wired_bend_value() {
        let mut eng = cleared_engine();
        let p = cleared_params();
        for bend in [-1.0f32, -0.5, 0.0, 0.25, 1.0] {
            eng.bend = bend;
            eng.process_block(&p, SR, 128, 0.0);
            assert_eq!(eng.sources[SRC_PITCH_BEND], bend, "bend source at {}", bend);
        }
        // bend → Pitch target (L1 Pitch = target 5): offset = bend × amount
        eng.bend = 0.8;
        eng.process_block(&p, SR, 128, 0.0);
        let mut p2 = cleared_params();
        set_slot(&mut eng, 0, SRC_PITCH_BEND, 5, 0.5, false);
        let mut v = VoiceMod::new();
        eng.apply_matrix(&p2, &mut v, 128);
        assert!((v.offsets[5] - 0.4).abs() < 1e-6, "bend offset {}", v.offsets[5]);
        assert_eq!(target_param(5), Some(P_L1_FINE_TUNE));
        // …and negative bend with invert goes positive
        eng.bend = -0.8;
        eng.process_block(&p, SR, 128, 0.0);
        set_slot(&mut eng, 0, SRC_PITCH_BEND, 5, 0.5, true);
        let mut v2 = VoiceMod::new();
        eng.apply_matrix(&p2, &mut v2, 128);
        assert!((v2.offsets[5] - 0.4).abs() < 1e-6, "inverted bend {}", v2.offsets[5]);
    }

    #[test]
    fn per_voice_sources_velocity_keytrack_gate_random() {
        let mut eng = cleared_engine();
        let mut p = cleared_params();
        set_slot(&mut eng, 0, SRC_VELOCITY, 0, 1.0, false);
        set_slot(&mut eng, 1, SRC_KEY_TRACK, 1, 1.0, false);
        set_slot(&mut eng, 2, SRC_NOTE_GATE, 2, 1.0, false);
        set_slot(&mut eng, 3, SRC_RANDOM, 3, 1.0, false);
        let mut v = VoiceMod::new();
        v.note_on_ctx(72, 0.5, 3); // note 72, vel 0.5
        eng.apply_matrix(&p, &mut v, 128);
        assert!((v.offsets[0] - 0.5).abs() < 1e-6, "velocity {}", v.offsets[0]);
        assert!((v.offsets[1] - 0.2).abs() < 1e-6, "keytrack (72-60)/60 {}", v.offsets[1]);
        assert_eq!(v.offsets[2], 1.0, "gate high while held");
        assert!((0.0..=1.0).contains(&v.offsets[3]), "random in range");
        // deterministic: a fresh voice with the same strike hashes the same
        let mut v2 = VoiceMod::new();
        v2.note_on_ctx(72, 0.5, 3);
        assert_eq!(v.random, v2.random, "random is per-strike deterministic");
        // after note-off the gate falls
        v.note_off();
        eng.apply_matrix(&p, &mut v, 128);
        assert_eq!(v.offsets[2], 0.0, "gate low after release");
    }

    #[test]
    fn mod_env_and_lfo_sources_reach_the_matrix() {
        // Mod Env 1 → target, with fast env params and full Amount
        let mut eng = cleared_engine();
        let mut p = cleared_params();
        p[P_MODENV_1_ATTACK] = 0.0; // 1 ms
        p[P_MODENV_1_DECAY] = 0.0;
        p[P_MODENV_1_SUSTAIN] = 1.0;
        p[P_MODENV_1_AMOUNT] = 1.0;
        set_slot(&mut eng, 0, SRC_MODENV_1, 0, 1.0, false);
        // LFO 1 (sine, amount 1, no delay/fade) → target 1; inverted LFO → target 2
        eng.lfo_cfg[0][3] = 0.0;
        eng.lfo_cfg[0][4] = 0.0;
        eng.lfo_cfg[0][5] = 1.0;
        set_slot(&mut eng, 1, SRC_LFO_1, 1, 1.0, false);
        set_slot(&mut eng, 2, SRC_LFO_1_INV, 2, 1.0, false);
        eng.process_block(&p, SR, 128, 0.0);
        let mut v = VoiceMod::new();
        v.note_on();
        // advance ~50 ms of blocks so the mod env completes its attack
        for _ in 0..20 {
            eng.process_block(&p, SR, 128, 0.0);
            eng.apply_matrix(&p, &mut v, 128);
        }
        assert!(v.offsets[0] > 0.9, "mod env at sustain: {}", v.offsets[0]);
        assert!((v.offsets[1] + v.offsets[2]).abs() < 1e-6, "inv source negates: {} vs {}", v.offsets[1], v.offsets[2]);
        assert_eq!(eng.sources[SRC_LFO_1_INV], -eng.sources[0]);
    }

    #[test]
    fn global_sources_orb_macros_wheel_constant() {
        let mut eng = cleared_engine();
        eng.mod_wheel = 0.7;
        let mut p = cleared_params();
        p[P_ORB_DEPTH] = 1.0;
        p[P_ORB_X] = 1.0; // bipolar +1
        p[P_ORB_Y] = 0.0; // bipolar −1
        p[P_MACRO_TONE] = 0.3; // Macro 1
        p[P_MACRO_UNISON] = 0.9; // Macro 6
        eng.process_block(&p, SR, 128, 120.0);
        assert_eq!(eng.sources[SRC_ORB_X], 1.0);
        assert_eq!(eng.sources[SRC_ORB_Y], -1.0);
        assert!((eng.sources[SRC_MACRO_1] - 0.3).abs() < 1e-6);
        assert!((eng.sources[SRC_MACRO_1 + 5] - 0.9).abs() < 1e-6);
        assert!((eng.sources[SRC_MOD_WHEEL] - 0.7).abs() < 1e-6);
        // macro source routed through the matrix (Adaptive Globals as sources)
        set_slot(&mut eng, 0, SRC_MACRO_1, 0, 1.0, false);
        let mut v = VoiceMod::new();
        eng.apply_matrix(&p, &mut v, 128);
        assert!((v.offsets[0] - 0.3).abs() < 1e-6, "macro → cutoff {}", v.offsets[0]);
    }

    #[test]
    fn amp_env_source_follows_the_voice_envelope() {
        let mut eng = cleared_engine();
        let mut p = cleared_params();
        p[P_L1_AMP_ATTACK] = 0.0; // 1 ms
        p[P_L1_AMP_DECAY] = 0.0;
        p[P_L1_AMP_SUSTAIN] = 0.8;
        set_slot(&mut eng, 0, SRC_AMP_ENV, 6, 1.0, false); // → L1 Level target
        let mut v = VoiceMod::new();
        v.note_on();
        for _ in 0..20 {
            eng.apply_matrix(&p, &mut v, 128);
        }
        assert!((v.offsets[6] - 0.8).abs() < 0.05, "amp env sustain {}", v.offsets[6]);
        v.note_off();
        for _ in 0..200 {
            eng.apply_matrix(&p, &mut v, 128);
        }
        assert!(v.offsets[6] < 0.05, "amp env released {}", v.offsets[6]);
        assert!(v.amp_envs[0].is_idle());
    }
    #[test]
    fn counts_48_slots_8_lfos_47_sources_and_new_sources_sound() {
        assert_eq!((MATRIX_SLOTS, LFO_COUNT, SOURCE_COUNT), (48, 8, 47));
        let names = PARAMS[P_MOD_SOURCE].names;
        assert_eq!(names.len(), 47);
        assert_eq!(&names[40..], &["LFO 7", "LFO 8", "LFO 7 Inv", "LFO 8 Inv",
                                   "Alternating", "Three Step", "Bias"]);
        assert_eq!(names[SRC_POLY_AT], "Poly AT", "existing indices never moved");
        // expansion is silent by default: slots 25..=48 inactive
        let d = default_matrix();
        assert!(d[..24].iter().all(|m| m[2] == 0.5));
        assert!(d[24..].iter().all(|m| m[2] == 0.0));
        // LFO 7 (square, +1 at phase 0) and LFO 8 (triangle, -1),
        // their inverses, Bias, and the 48th slot all reach targets
        let mut eng = cleared_engine();
        let p = cleared_params();
        eng.lfo_cfg[6] = [2.0, 0.5, 0.0, 0.0, 0.0, 1.0];
        eng.lfo_cfg[7] = [1.0, 0.5, 0.0, 0.0, 0.0, 1.0];
        set_slot(&mut eng, 0, SRC_LFO_7, 0, 1.0, false);
        set_slot(&mut eng, 1, SRC_LFO_8, 1, 1.0, false);
        set_slot(&mut eng, 2, SRC_LFO_7_INV, 2, 1.0, false);
        set_slot(&mut eng, 3, SRC_LFO_8_INV, 3, 1.0, false);
        set_slot(&mut eng, 47, SRC_BIAS, 4, 1.0, false); // slot 48 is real
        eng.process_block(&p, SR, 128, 0.0);
        let mut v = VoiceMod::new();
        eng.apply_matrix(&p, &mut v, 128);
        assert_eq!(v.offsets[0], 1.0, "LFO 7");
        assert_eq!(v.offsets[1], -1.0, "LFO 8, its own config");
        assert_eq!((v.offsets[2], v.offsets[3]), (-1.0, 1.0), "inverses negate");
        assert_eq!(v.offsets[4], 0.5, "Bias through slot 48");
        // Alternating / Three Step cycle on the instance strike sequence
        let mut eng = cleared_engine();
        set_slot(&mut eng, 0, SRC_ALTERNATING, 0, 1.0, false);
        set_slot(&mut eng, 1, SRC_THREE_STEP, 1, 1.0, false);
        eng.process_block(&p, SR, 128, 0.0);
        let want = [(1.0, 0.0), (-1.0, 0.5), (1.0, 1.0), (-1.0, 0.0)];
        for (k, w) in want.iter().enumerate() {
            let mut v = VoiceMod::new();
            v.note_on_ctx_seq(60, 0.8, k, k as u32 + 1);
            eng.apply_matrix(&p, &mut v, 128);
            assert_eq!((v.offsets[0], v.offsets[1]), *w, "strike {}", k + 1);
        }
    }

    #[test]
    fn smoothing_rise_and_fall_are_separate() {
        let p = cleared_params();
        // instant rise, slow fall
        let mut eng = cleared_engine();
        eng.process_block(&p, SR, 128, 0.0);
        set_slot(&mut eng, 0, SRC_CONSTANT, 0, 1.0, false);
        eng.matrix[0][5] = 1.0; // fall tau 250 ms
        let mut v = VoiceMod::new();
        eng.apply_matrix(&p, &mut v, 128);
        assert_eq!(v.offsets[0], 1.0, "rise instant");
        eng.matrix[0][2] = 0.0; // raw drops to 0
        eng.apply_matrix(&p, &mut v, 128);
        assert!(v.offsets[0] > 0.95, "fall lags: {}", v.offsets[0]);
        // slow rise, instant fall (the old single Smooth could do neither)
        let mut eng = cleared_engine();
        eng.process_block(&p, SR, 128, 0.0);
        set_slot(&mut eng, 0, SRC_CONSTANT, 0, 1.0, false);
        eng.matrix[0][4] = 1.0;
        let mut v = VoiceMod::new();
        for _ in 0..50 { eng.apply_matrix(&p, &mut v, 128); }
        assert!(v.offsets[0] > 0.2 && v.offsets[0] < 0.9, "rise still climbing {}", v.offsets[0]);
        eng.matrix[0][2] = 0.0;
        eng.apply_matrix(&p, &mut v, 128);
        assert_eq!(v.offsets[0], 0.0, "fall instant");
    }

    #[test]
    fn poly_detection_makes_lfos_per_voice_envs_already_were() {
        let mut eng = cleared_engine();
        let mut p = cleared_params();
        p[P_L1_AMP_ATTACK] = 0.5; // 100 ms, so staggered envs visibly differ
        eng.lfo_cfg[0] = [3.0, 0.8, 0.0, 0.0, 0.0, 1.0]; // saw up, no delay/fade
        set_slot(&mut eng, 0, SRC_LFO_1, 0, 1.0, false);
        let mut a = VoiceMod::new();
        a.note_on_ctx_seq(60, 0.8, 0, 1);
        for _ in 0..10 {
            eng.process_block(&p, SR, 128, 0.0);
            eng.apply_matrix(&p, &mut a, 128);
        }
        let mut b = VoiceMod::new();
        b.note_on_ctx_seq(64, 0.8, 1, 2);
        eng.process_block(&p, SR, 128, 0.0);
        eng.apply_matrix(&p, &mut a, 128);
        eng.apply_matrix(&p, &mut b, 128);
        assert_eq!(a.offsets[0], b.offsets[0], "shared bank before detection");
        assert!(a.amp_envs[0].value > b.amp_envs[0].value + 0.1,
                "envelopes were always per-voice: {} vs {}",
                a.amp_envs[0].value, b.amp_envs[0].value);
        eng.poly_modulation = true; // lib.rs latches this on 0xA0
        eng.process_block(&p, SR, 128, 0.0);
        eng.apply_matrix(&p, &mut a, 128);
        eng.apply_matrix(&p, &mut b, 128);
        assert!(a.offsets[0] > b.offsets[0] + 0.2,
                "each note hears its own LFO phase: {} vs {}", a.offsets[0], b.offsets[0]);
        assert!(b.lfos[0].phase < a.lfos[0].phase);
    }
}
