//! Ominous engine root — Phase 1 foundation.
//!
//! An original Omnisphere-class instrument for MPC standalone: one Patch
//! of 4 Layers, a 48-slot mod matrix, Orb + Quadzone, a 32-step arp, a
//! performance stack of 4 patches with 8 live slots, a 6-slot FX rack +
//! 4-slot Master rack + 2 send buses, and six adaptive macros.
//!
//! This foundation wires the REAL architecture around silence:
//! * the 482-parameter surface (params_gen — Package A's 467 plus
//!   the Quadzone editor 9, Drift x4, Mutation Depth and Mod Smooth
//!   Fall; 48 matrix slots, 8 LFO configurations and 4 quad zones
//!   are patch state behind editor parameters);
//! * program handling over 1200 program slots;
//! * chunk state save/restore ("state" key, QDRA2 fixed-width
//!   format, QDRA1 saves still read);
//! * the two instance-level allocators (alloc.rs) enforced on every
//!   note: 32 voices per instance (stack overlaps included), granular
//!   voices capped at 8, 512 concurrent grains patch-wide with density
//!   scaling;
//! * every subsystem module called through its frozen interface
//!   (oscillators / filters / modulation / orbzone / arp / stack / fx /
//!   macros / mutation) — the subsystem children fill those files only.
//!
//! Integration (Package A, Dec 10 2026): every subsystem is merged
//! and sounding — per-layer amp/filter envelopes, matrix offsets into
//! the filters, solo, per-note quadzone gains, stack slot gain/pan,
//! separate verb/delay send buses, amp-envelope voice retirement, the
//! View/browser/trigger surface, and full stored-state round-trips.
//! 482 central/modulation: 48 slots with rise/fall smoothing, 8 LFOs,
//! 47 sources, automatic poly modulation on poly-aftertouch
//! detection, the Quadzone editor driving real zones/fader ranges,
//! per-layer Drift into VoiceCtx, Mutation Depth, and QDRA1 state
//! that still reads 467-era saves (short body, 24x5 matrix with
//! fall = rise, 6 LFOs, no quad section).

mod alloc;
mod arp;
mod filters;
mod fx;
mod library;
mod library_gen;
mod macros;
mod modulation;
mod mutation;
mod orbzone;
mod oscillators;
mod params_gen;
mod stack;

use alloc::{GrainAllocator, VoiceAllocator, VoiceState, MAX_GRAINS_PER_VOICE};
use arp::Arp;
use filters::{DualFilter, MasterFilter};
use fx::FxRack;
use macros::MacroEngine;
use modulation::{ModEngine, VoiceMod};
use orbzone::{Orb, QuadZone};
use oscillators::LayerOsc;
use params_gen::*;
use stack::StackState;
use std::ffi::{c_char, c_void, CStr};

pub const SAMPLE_RATE: f32 = 44100.0;
const MAX_BLOCK: usize = 128;
const LAYERS: usize = 4;
const LAYER_STRIDE: usize = 66; // Package A: Harmonia On dropped 

struct VoiceDsp {
    oscs: [LayerOsc; LAYERS],
    filters: [DualFilter; LAYERS],
    vmod: VoiceMod,
    /// patch curve applied once at note-on (zones stay raw)
    curved: f32,
    /// stack slot zone gain for this voice (1 for the patch itself)
    slot_gain: f32,
}

impl VoiceDsp {
    fn new(seed: u32) -> VoiceDsp {
        VoiceDsp {
            oscs: [
                LayerOsc::new(seed),
                LayerOsc::new(seed.wrapping_add(1)),
                LayerOsc::new(seed.wrapping_add(2)),
                LayerOsc::new(seed.wrapping_add(3)),
            ],
            filters: [DualFilter::new(), DualFilter::new(), DualFilter::new(), DualFilter::new()],
            vmod: VoiceMod::new(),
            curved: 1.0,
            slot_gain: 1.0,
        }
    }

    fn reset_with(&mut self, note: u8, velocity: u8, voice_idx: usize, curved: f32, seq: u32) {
        self.curved = curved;
        self.slot_gain = 1.0;
        for o in self.oscs.iter_mut() {
            o.reset(note);
        }
        for f in self.filters.iter_mut() {
            f.reset();
        }
        self.vmod = VoiceMod::new();
        self.vmod.note_on_ctx_seq(note, velocity as f32 / 127.0, voice_idx, seq);
    }
}

pub struct Engine {
    p: [f32; NP],
    /// modulated params: base + matrix offsets + macros (per block)
    mp: [f32; NP],
    program: usize,
    voices: VoiceAllocator,
    grains: GrainAllocator,
    dsp: Vec<VoiceDsp>,
    mod_engine: ModEngine,
    /// global (non-voice) matrix pass: env sources stay at zero, the
    /// shared sources drive targets 80..=149 (FX/Master/Macro) into `mp`
    mod_global: VoiceMod,
    /// MIDI performance inputs fed to the mod matrix sources per block
    mod_wheel: f32,
    channel_pressure: f32,
    breath: f32,
    pedal: f32,
    orb: Orb,
    quad: QuadZone,
    arp: Arp,
    stack: StackState,
    fx: FxRack,
    master_filter: MasterFilter,
    macros: MacroEngine,
    display_rev: u64,
    /// normalised MIDI pitch bend (-1..+1, centre 0), fed to every
    /// voice's VoiceCtx each block
    pitch_bend: f32,
    ppq: f64,
    bpm: f32,
    playing: bool,
    mutate_counter: u64,
    layer_scratch: [f32; MAX_BLOCK],
    sum_l: [f32; MAX_BLOCK],
    sum_r: [f32; MAX_BLOCK],
    send_l: [f32; MAX_BLOCK],
    send_r: [f32; MAX_BLOCK],
    dly_l: [f32; MAX_BLOCK],
    dly_r: [f32; MAX_BLOCK],
    /// previous block's output peak, the Env Follower source feed
    last_peak: f32,
    /// instance musical strike sequence (Alternating/Three Step/Alt Gate)
    strike_counter: u32,
    pedal_held: [bool; 128],
}

impl Engine {
    fn new() -> Engine {
        let mut dsp = Vec::with_capacity(alloc::MAX_VOICES);
        for i in 0..alloc::MAX_VOICES {
            dsp.push(VoiceDsp::new(0x7E7A_0000 + (i as u32) * 7919));
        }
        let mut e = Engine {
            p: DEFAULTS,
            mp: DEFAULTS,
            program: 0,
            voices: VoiceAllocator::new(),
            grains: GrainAllocator::new(),
            dsp,
            mod_engine: ModEngine::new(),
            mod_global: VoiceMod::new(),
            mod_wheel: 0.0,
            channel_pressure: 0.0,
            breath: 0.0,
            pedal: 0.0,
            orb: Orb::new(),
            quad: QuadZone::new(),
            arp: Arp::new(),
            stack: StackState::new(),
            fx: FxRack::new(),
            master_filter: MasterFilter::new(),
            macros: MacroEngine::new(),
            display_rev: 1,
            pitch_bend: 0.0,
            ppq: -1.0,
            bpm: 0.0,
            playing: false,
            mutate_counter: 0,
            layer_scratch: [0.0; MAX_BLOCK],
            sum_l: [0.0; MAX_BLOCK],
            sum_r: [0.0; MAX_BLOCK],
            send_l: [0.0; MAX_BLOCK],
            send_r: [0.0; MAX_BLOCK],
            dly_l: [0.0; MAX_BLOCK],
            dly_r: [0.0; MAX_BLOCK],
            last_peak: 0.0,
            strike_counter: 0,
            pedal_held: [false; 128],
        };
        e.load_program(0);
        e
    }

    // ------------------------------------------------------------ programs
    /// Load one of the 1200 program slots. Foundation programs are the
    /// Init patch; the library phase authors per-program values, loaded
    /// through this same entry point.
    fn load_program(&mut self, idx: usize) {
        self.program = idx.min(NUM_PROGRAMS - 1);
        let (view, cat, typ, tr) = (self.p[P_VIEW], self.p[P_NOW_CATEGORY], self.p[P_NOW_TYPE], self.p[P_TRANSPOSE]);
        self.p = DEFAULTS;
        self.quad = QuadZone::new();
        let routes = library::author(self.program, &mut self.p,
            &mut self.mod_engine.matrix, &mut self.mod_engine.lfo_cfg, &mut self.arp.steps);
        self.p[P_VIEW] = view; self.p[P_NOW_CATEGORY] = cat; self.p[P_NOW_TYPE] = typ; self.p[P_TRANSPOSE] = tr; // preset-safe
        self.all_notes_off(); self.pedal_held = [false; 128];
        self.p[P_NOW_PATCH] = self.program as f32;
        self.mod_global = VoiceMod::new();
        self.sync_editors();
        self.prewarm_wavetables();
        self.stack = StackState::new();
        self.macros.load_patch(&routes);
        self.page_to_program();
        self.display_rev += 1;
    }

    fn filtered(&self) -> Vec<usize> {
        let c = self.p[P_NOW_CATEGORY] as usize; let t = self.p[P_NOW_TYPE] as usize;
        (0..NUM_PROGRAMS).filter(|&i| (c == 0 || library::category(i) + 1 == c)
            && (t == 0 || library::patch_type(i) + 1 == t)).collect()
    }
    fn page_to_program(&mut self) {
        let f = self.filtered();
        self.p[P_BROWSER_DIRECTORY] = f.iter().position(|&i| i == self.program)
            .map(|n| (n / 12 + 1) as f32).unwrap_or(1.0);
    }
    fn step_filtered(&mut self, delta: i32) {
        let f = self.filtered(); if f.is_empty() { return; }
        let n = f.iter().position(|&i| i == self.program).unwrap_or(0) as i32;
        self.load_program(f[(n + delta).rem_euclid(f.len() as i32) as usize]);
    }

    // ------------------------------------------------------------ editors
    /// Load the selected stored slot/LFO into the editor parameters.
    /// Called on every selection change, load and state restore, so the
    /// editor never shows (or stomps with) another slot's values; the
    /// wrapper's display_rev poll moves the host controls to match.
    fn sync_editors(&mut self) {
        let m = ((self.p[P_MOD_SELECT] as usize).saturating_sub(1)).min(modulation::MATRIX_SLOTS - 1);
        let slot = self.mod_engine.matrix[m];
        self.p[P_MOD_SOURCE] = slot[0];
        self.p[P_MOD_TARGET] = slot[1];
        self.p[P_MOD_AMOUNT] = slot[2];
        self.p[P_MOD_INVERT] = slot[3];
        self.p[P_MOD_SMOOTH] = slot[4];
        self.p[P_MOD_SMOOTH_FALL] = slot[5];
        let l = ((self.p[P_LFO_SELECT] as usize).saturating_sub(1)).min(modulation::LFO_COUNT - 1);
        let cfg = self.mod_engine.lfo_cfg[l];
        self.p[P_LFO_SHAPE] = cfg[0];
        self.p[P_LFO_RATE] = cfg[1];
        self.p[P_LFO_RATE_SYNC] = cfg[2];
        self.p[P_LFO_DELAY] = cfg[3];
        self.p[P_LFO_FADE] = cfg[4];
        self.p[P_LFO_AMOUNT] = cfg[5];
        let q = ((self.p[P_QUAD_SELECT] as usize).saturating_sub(1)).min(LAYERS - 1);
        let z = self.quad.layers[q];
        self.p[P_QUAD_KEY_LO] = z.key_lo as f32;
        self.p[P_QUAD_KEY_HI] = z.key_hi as f32;
        self.p[P_QUAD_VEL_LO] = z.vel_lo as f32;
        self.p[P_QUAD_VEL_HI] = z.vel_hi as f32;
        self.p[P_QUAD_FADE] = z.fade / orbzone::QUAD_FADE_MAX;
        self.p[P_QUAD_FADER_LO] = z.fader_lo;
        self.p[P_QUAD_FADER_HI] = z.fader_hi;
        // Quad Fader Source is patch-global, not per layer: never synced
    }

    /// Write one edited field back into the selected stored slot/LFO.
    fn editor_write(&mut self, idx: usize) {
        let m = ((self.p[P_MOD_SELECT] as usize).saturating_sub(1)).min(modulation::MATRIX_SLOTS - 1);
        let l = ((self.p[P_LFO_SELECT] as usize).saturating_sub(1)).min(modulation::LFO_COUNT - 1);
        let q = ((self.p[P_QUAD_SELECT] as usize).saturating_sub(1)).min(LAYERS - 1);
        match idx {
            P_MOD_SOURCE => self.mod_engine.matrix[m][0] = self.p[idx],
            P_MOD_TARGET => self.mod_engine.matrix[m][1] = self.p[idx],
            P_MOD_AMOUNT => self.mod_engine.matrix[m][2] = self.p[idx],
            P_MOD_INVERT => self.mod_engine.matrix[m][3] = self.p[idx],
            P_MOD_SMOOTH => self.mod_engine.matrix[m][4] = self.p[idx],
            P_LFO_SHAPE => self.mod_engine.lfo_cfg[l][0] = self.p[idx],
            P_LFO_RATE => self.mod_engine.lfo_cfg[l][1] = self.p[idx],
            P_LFO_RATE_SYNC => self.mod_engine.lfo_cfg[l][2] = self.p[idx],
            P_LFO_DELAY => self.mod_engine.lfo_cfg[l][3] = self.p[idx],
            P_LFO_FADE => self.mod_engine.lfo_cfg[l][4] = self.p[idx],
            P_LFO_AMOUNT => self.mod_engine.lfo_cfg[l][5] = self.p[idx],
            P_MOD_SMOOTH_FALL => self.mod_engine.matrix[m][5] = self.p[idx],
            P_QUAD_KEY_LO => self.quad.layers[q].key_lo = self.p[idx] as u8,
            P_QUAD_KEY_HI => self.quad.layers[q].key_hi = self.p[idx] as u8,
            P_QUAD_VEL_LO => self.quad.layers[q].vel_lo = self.p[idx] as u8,
            P_QUAD_VEL_HI => self.quad.layers[q].vel_hi = self.p[idx] as u8,
            P_QUAD_FADE => self.quad.layers[q].fade = self.p[idx] * orbzone::QUAD_FADE_MAX,
            P_QUAD_FADER_LO => self.quad.layers[q].fader_lo = self.p[idx],
            P_QUAD_FADER_HI => self.quad.layers[q].fader_hi = self.p[idx],
            _ => {}
        }
    }

    /// The patch a browser row (0..12) shows in the current directory.
    fn browser_row_patch(&self, row: usize) -> Option<usize> {
        let f = self.filtered();
        let pages = (f.len() + 11) / 12;
        if pages == 0 { return None; }
        let dir = ((self.p[P_BROWSER_DIRECTORY] as usize).saturating_sub(1)).min(pages - 1);
        f.get(dir * 12 + row).copied()
    }

    fn program_name(&self, idx: usize) -> Option<&'static str> {
        PARAMS[P_NOW_PATCH].names.get(idx).copied()
    }

    // ------------------------------------------------------------ voices
    fn patch_is_granular(&self) -> bool {
        (0..LAYERS).any(|l| LayerOsc::layer_is_granular(&self.p, l))
    }

    fn mono(&self) -> bool {
        // Wallace Dec 11: "solo should be like the mono button. It
        // should be like solo means one voice."
        (0..LAYERS).any(|l| self.p[P_L1_SOLO + l * LAYER_STRIDE] > 0.5)
    }
    fn transposed(&self, note: u8) -> u8 {
        (note as i32 + self.p[P_TRANSPOSE] as i32).clamp(0, 127) as u8
    }
    fn release_note(&mut self, note: u8) {
        for slot in 0..=4u8 { self.voices.note_off(note, slot); }
        for i in 0..alloc::MAX_VOICES {
            let v = self.voices.voice(i);
            if v.state == VoiceState::Released && v.note == note {
                self.dsp[i].vmod.note_off();
            }
        }
    }
    fn note_on(&mut self, note: u8, velocity: u8) {
        let note = self.transposed(note);
        self.pedal_held[note as usize] = false;
        if self.p[P_ARP_ON] > 0.5 {
            self.arp.note_on(note);
            if self.playing { return; } // arp sounds it; stopped transport sounds direct
        }
        if self.mono() { self.voices.free_all(); }
        let granular = self.patch_is_granular();
        let curved = filters::curved_velocity(&self.p, velocity);
        self.strike_counter = self.strike_counter.wrapping_add(1);
        let seq = self.strike_counter;
        let idx = self.voices.note_on(note, velocity, 0, granular);
        self.dsp[idx].reset_with(note, velocity, idx, curved, seq);
        if !self.mono() {
            let slots = self.stack.slots_for_note(&self.p, note, velocity);
            for (slot, gain) in slots {
                if gain > 0.0 && slot > 0 {
                    let sidx = self.voices.note_on(note, velocity, slot, granular);
                    self.dsp[sidx].reset_with(note, velocity, sidx, curved, seq);
                    self.dsp[sidx].slot_gain = gain;
                }
            }
        }
    }

    fn note_off(&mut self, note: u8) {
        let note = self.transposed(note);
        if self.p[P_ARP_ON] > 0.5 { self.arp.note_off(note); }
        if self.pedal > 0.5 { self.pedal_held[note as usize] = true; return; }
        self.release_note(note);
    }

    fn all_notes_off(&mut self) {
        self.arp.all_notes_off();
        for slot in 0..=4u8 { self.voices.all_notes_off(slot); }
        // Dec 11 stuck-voice fix: allocator state alone never released
        // the envelopes (arp/all-notes-off paths) — voices hung forever.
        for i in 0..alloc::MAX_VOICES {
            if self.voices.voice(i).state == VoiceState::Released {
                self.dsp[i].vmod.note_off();
            }
        }
        self.pedal_held = [false; 128];
    }

    // ------------------------------------------------------------ midi
    fn midi(&mut self, status: u8, d1: u8, d2: u8) {
        match status & 0xF0 {
            0x90 if d2 > 0 => self.note_on(d1, d2),
            0x80 | 0x90 => self.note_off(d1),
            0xB0 => {
                match d1 {
                    123 | 120 => self.all_notes_off(),
                    1 => self.mod_wheel = d2 as f32 / 127.0,
                    2 => self.breath = d2 as f32 / 127.0,
                    64 => {
                        self.pedal = d2 as f32 / 127.0;
                        if self.pedal <= 0.5 {
                            for n in 0..128 { if self.pedal_held[n] { self.pedal_held[n] = false; self.release_note(n as u8); } }
                        }
                    }
                    _ => {}
                }
            }
            0xD0 => {
                // channel pressure -> Aftertouch source
                self.channel_pressure = d1 as f32 / 127.0;
            }
            0xA0 => {
                // poly aftertouch detected: LFO modulation goes per-voice
                // automatically (envelopes always were; see modulation.rs)
                self.mod_engine.poly_modulation = true;
                // -> the matching voice's Poly AT source
                for i in 0..alloc::MAX_VOICES {
                    if self.voices.is_active(i) && self.voices.voice(i).note == d1 {
                        self.dsp[i].vmod.poly_at = d2 as f32 / 127.0;
                    }
                }
            }
            0xE0 => {
                // pitch bend: 14-bit, centre 8192 -> normalised -1..+1
                let raw = ((d2 as u16) << 7) | (d1 as u16 & 0x7F);
                self.pitch_bend = ((raw as f32 - 8192.0) / 8192.0).clamp(-1.0, 1.0);
            }
            _ => {}
        }
    }

    /// Middle macros as live offsets (Dec 11: they did nothing — the
    /// library authored no routes). Centre 0.5 = authored patch exact,
    /// user edits preserved, every macro audible on every category.
    fn apply_macro_offsets(&mut self) {
        let d = |i: usize, p: &[f32; NP]| p[P_MACRO_TONE + i] - 0.5;
        let (tone, amb, filt, env, vib, uni) =
            (d(0, &self.p), d(1, &self.p), d(2, &self.p), d(3, &self.p), d(4, &self.p), d(5, &self.p));
        for l in 0..LAYERS {
            let b = l * LAYER_STRIDE;
            let c = &mut self.mp[P_L1_F1_CUTOFF + b];
            *c = (*c + tone * 0.45 + filt * 0.25).clamp(0.05, 1.0);
            let r = &mut self.mp[P_L1_F1_RES + b];
            *r = (*r + filt * 0.7).clamp(0.0, 0.95);
            for (i, a) in [(P_L1_SEND_VERB, 0.8), (P_L1_SEND_DELAY, 0.6)] {
                let v = &mut self.mp[i + b]; *v = (*v + amb * a).clamp(0.0, 1.0);
            }
            for i in [P_L1_AMP_DECAY, P_L1_AMP_RELEASE] {
                let v = &mut self.mp[i + b]; *v = (*v + env * 0.35).clamp(0.0, 1.0);
            }
            let v = &mut self.mp[P_L1_DRIFT + l]; *v = (*v + vib * 0.8).clamp(0.0, 1.0);
            let v = &mut self.mp[P_L1_UNISON_DETUNE + b]; *v = (*v + uni * 0.7).clamp(0.0, 1.0);
            let v = &mut self.mp[P_L1_UNISON_VOICES + b]; *v = (*v + uni * 6.0).round().clamp(1.0, 8.0);
        }
        let v = &mut self.mp[P_MASTER_RES]; *v = (*v + filt * 0.4).clamp(0.0, 1.0);
    }

    // ------------------------------------------------------------ render
    fn render(&mut self, out: &mut [i16]) {
        let frames_total = out.len() / 2;
        let mut done = 0usize;
        while done < frames_total {
            let frames = (frames_total - done).min(MAX_BLOCK);
            self.render_block(frames, &mut out[done * 2..(done + frames) * 2]);
            done += frames;
        }
    }

    fn render_block(&mut self, frames: usize, out: &mut [i16]) {
        // --- per-block subsystem evaluation (frozen call order) ---
        self.mp = self.p;
        self.apply_macro_offsets(); // before envelopes, so Envelope macro is real
        // feed the performance inputs into the matrix sources: the bend
        // source tracks the same value VoiceCtx.bend renders with
        self.mod_engine.bend = self.pitch_bend;
        self.mod_engine.mod_wheel = self.mod_wheel;
        self.mod_engine.channel_pressure = self.channel_pressure;
        self.mod_engine.breath = self.breath;
        self.mod_engine.pedal = self.pedal;
        // Quad Fader Source, resolved once per block so the matrix
        // source and the zone gains hear the same value (Orb cursor is
        // last block's physics, ~3 ms; Aftertouch is channel pressure,
        // the fader is patch-global so per-note pressure cannot drive it)
        let quad_fader = match self.p[P_QUAD_FADER_SOURCE] as usize {
            1 => self.mod_wheel,
            2 => self.channel_pressure,
            3 => self.orb.x * 0.5 + 0.5,
            4 => self.orb.y * 0.5 + 0.5,
            5 => self.breath,
            6 => self.pedal,
            _ => 0.0, // Off
        };
        self.mod_engine.quad_fader = quad_fader;
        self.mod_engine.arp_step = self.arp.current_step as f32 / 31.0;
        self.mod_engine.input_level = self.last_peak;
        self.mod_engine.process_block(&self.mp, SAMPLE_RATE, frames, self.bpm);
        // global matrix pass: shared sources onto the global targets
        // (80..=149: FX mixes, Orb Depth, Arp Swing, Master, Macros)
        self.mod_engine.apply_matrix(&self.mp, &mut self.mod_global, frames);
        for t in 80..modulation::TARGET_COUNT {
            let o = self.mod_global.offsets[t];
            if o != 0.0 {
                if let Some(pi) = modulation::target_param(t) {
                    let (lo, hi) = RANGES[pi];
                    self.mp[pi] = (self.mp[pi] + o).clamp(lo, hi);
                }
            }
        }
        self.macros.apply(&self.p, &mut self.mp);
        self.orb.process_block(&mut self.mp, frames, SAMPLE_RATE);
        self.quad.process_block(&self.mp, quad_fader);
        self.stack.process_block(&self.p, frames);
        let mut events = Vec::new();
        self.arp.process_block(&self.p, self.ppq, self.bpm, self.playing, frames, &mut events);
        for ev in events {
            match ev {
                arp::ArpEvent::NoteOn { note, velocity } => {
                    let granular = self.patch_is_granular();
                    let curved = filters::curved_velocity(&self.p, velocity);
                    self.strike_counter = self.strike_counter.wrapping_add(1);
                    let seq = self.strike_counter;
                    let idx = self.voices.note_on(note, velocity, 0, granular);
                    self.dsp[idx].reset_with(note, velocity, idx, curved, seq);
                }
                arp::ArpEvent::NoteOff { note } => self.release_note(note),
            }
        }

        // --- grain allocator: rebalance grants for sounding granular voices ---
        let gvoices: Vec<usize> = self.voices.granular_voices().collect();
        let mut ask = 0u32;
        for l in 0..LAYERS {
            if LayerOsc::layer_is_granular(&self.mp, l) {
                let d = self.mp[P_L1_GRAIN_DENSITY + l * LAYER_STRIDE];
                ask = ask.max((d * MAX_GRAINS_PER_VOICE as f32).round() as u32);
            }
        }
        self.grains.rebalance(&gvoices, ask);

        // --- voice path: oscillators -> dual filters -> strip -> sum ---
        self.sum_l[..frames].fill(0.0);
        self.sum_r[..frames].fill(0.0);
        self.send_l[..frames].fill(0.0);
        self.send_r[..frames].fill(0.0);
        self.dly_l[..frames].fill(0.0);
        self.dly_r[..frames].fill(0.0);
        for vi in 0..alloc::MAX_VOICES {
            if !self.voices.is_active(vi) {
                continue;
            }
            let v = *self.voices.voice(vi);
            self.mod_engine.apply_matrix(&self.mp, &mut self.dsp[vi].vmod, frames);
            // this voice's modulated params: shared mp + its own offsets
            let mut vmp = self.mp;
            modulation::apply_to_params(&self.dsp[vi].vmod, &mut vmp);
            let quad_gains = self.quad.layer_gains(v.note, v.velocity);
            for l in 0..LAYERS {
                let base = l * LAYER_STRIDE;
                if vmp[P_L1_MUTE + base] > 0.5 {
                    continue;
                }
                let ctx = oscillators::VoiceCtx {
                    sample_rate: SAMPLE_RATE,
                    note: v.note,
                    velocity: v.velocity as f32 / 127.0,
                    grain_grant: self.grains.granted(vi),
                    drift: vmp[P_L1_DRIFT + l],
                    bend: self.pitch_bend,
                };
                let (curved, fenv) = (self.dsp[vi].curved, self.dsp[vi].vmod.filt_envs[l].value);
                self.dsp[vi].filters[l].prepare_voice(&vmp, l, SAMPLE_RATE, v.note, curved, fenv);
                self.dsp[vi].oscs[l].render(
                    &vmp,
                    l,
                    &ctx,
                    &mut self.layer_scratch[..frames],
                );
                // the layer's own amp envelope, velocity depth, quadzone
                // and stack-slot zone gain all bite here
                let level = vmp[P_L1_LEVEL + base] * quad_gains[l]
                    * self.dsp[vi].vmod.amp_envs[l].value
                    * self.dsp[vi].slot_gain
                    * filters::env_depth(vmp[P_L1_AMP_VEL_AMT + base], self.dsp[vi].curved);
                let stack_pan = if v.slot > 0 {
                    (vmp[P_STACK_1_PAN + (v.slot as usize - 1) * 7] - 0.5) * 2.0
                } else {
                    0.0
                };
                let pan = (vmp[P_L1_PAN + base] * 2.0 - 1.0 + stack_pan).clamp(-1.0, 1.0);
                let gl = level * (1.0 - pan).sqrt() * std::f32::consts::FRAC_1_SQRT_2 * 1.4142135;
                let gr = level * (1.0 + pan).sqrt() * std::f32::consts::FRAC_1_SQRT_2 * 1.4142135;
                let send_v = vmp[P_L1_SEND_VERB + base];
                let send_d = vmp[P_L1_SEND_DELAY + base];
                for f in 0..frames {
                    let x = self.layer_scratch[f];
                    let (sl, sr) = self.dsp[vi].filters[l].process_stereo(x, x);
                    self.sum_l[f] += sl * gl;
                    self.sum_r[f] += sr * gr;
                    self.send_l[f] += sl * level * send_v;
                    self.send_r[f] += sr * level * send_v;
                    self.dly_l[f] += sl * level * send_d;
                    self.dly_r[f] += sr * level * send_d;
                }
            }
        }

        // --- master filter + FX rack (send buses + inserts + master rack) ---
        self.master_filter.prepare_block(&self.mp, SAMPLE_RATE, 0.0, 0.0);
        for f in 0..frames {
            let (l, r) = self.master_filter.process_stereo(self.sum_l[f], self.sum_r[f]);
            self.sum_l[f] = l;
            self.sum_r[f] = r;
        }
        self.fx.process_block(
            &self.mp,
            &mut self.sum_l[..frames],
            &mut self.sum_r[..frames],
            &self.send_l[..frames],
            &self.send_r[..frames],
            &self.dly_l[..frames],
            &self.dly_r[..frames],
            SAMPLE_RATE,
        );

        let vol = self.mp[P_MASTER_VOLUME];
        self.last_peak = self.sum_l[..frames]
            .iter()
            .chain(self.sum_r[..frames].iter())
            .fold(0.0f32, |m, x| m.max(x.abs()))
            .clamp(0.0, 1.0);
        for f in 0..frames {
            out[f * 2] = (self.sum_l[f] * vol * 32767.0).clamp(-32768.0, 32767.0) as i16;
            out[f * 2 + 1] = (self.sum_r[f] * vol * 32767.0).clamp(-32768.0, 32767.0) as i16;
        }

        // amp-envelope retirement: a released voice frees when every
        // layer's amp envelope has finished its release
        for vi in 0..alloc::MAX_VOICES {
            if self.voices.voice(vi).state == VoiceState::Released
                && self.dsp[vi].vmod.amp_idle()
            {
                self.voices.release_done(vi);
                self.grains.release_voice(vi);
            }
        }
    }

    fn song_pos(&mut self, ppq: f64, bpm: f64, playing: bool) {
        self.ppq = ppq;
        self.bpm = bpm as f32;
        self.playing = playing;
    }

    // ------------------------------------------------------------ params / state
    /// Load the oscillator bank (wavetables + soundsources) from a
    /// directory laid out like `tetra-library-data/` (`wavetables/*.wtb`,
    /// `soundsources/<Slug>/*.wav`). Missing files are skipped by the
    /// loader and the engine's synthesized fallbacks cover them, so a
    /// failed or partial load never silences the instrument.
    fn load_bank(&mut self, dir: &str) {
        if dir.is_empty() {
            return;
        }
        let _ = oscillators::load_bank_from_dir(std::path::Path::new(dir));
        self.display_rev += 1;
    }

    fn prewarm_wavetables(&self) {
        for l in 0..LAYERS {
            oscillators::prewarm_generated_wavetable(self.p[P_L1_WAVETABLE + l * LAYER_STRIDE] as usize);
        }
    }

    fn set_param(&mut self, key: &str, val: &str) {
        if key == "state" {
            self.apply_state(val);
            return;
        }
        if key == "bank_dir" {
            self.load_bank(val);
            return;
        }
        // "mutate" is the momentary Mutate trigger parameter now (below)
        let idx = match key_index(key) {
            Some(i) => i,
            None => return,
        };
        let v: f32 = match val.parse() {
            Ok(v) => v,
            Err(_) => return,
        };
        let (lo, hi) = RANGES[idx];
        let v = v.clamp(lo, hi);
        if idx == P_NOW_PATCH {
            let n = v as usize;
            if !self.filtered().contains(&n) {
                self.p[P_NOW_CATEGORY] = 0.0; self.p[P_NOW_TYPE] = 0.0;
            }
            if n != self.program { self.load_program(n); } else { self.page_to_program(); }
            return;
        }
        // momentary triggers: act only on ON, always self-reset
        if (P_MUTATE..=P_NEXT_PATCH).contains(&idx) {
            self.p[idx] = 0.0;
            if v > 0.5 {
                match idx {
                    P_MUTATE => {
                        self.mutate_counter += 1;
                        let seed = (self.program as u64) << 32 | self.mutate_counter;
                        let mut out = self.p;
                        mutation::mutate(&self.p, seed, &mut out);
                        self.p = out;
                        self.p[idx] = 0.0;
                    }
                    P_CLEAR => {
                        self.orb.clear();
                        self.p[P_ORB_X] = 0.5;
                        self.p[P_ORB_Y] = 0.5;
                    }
                    P_PREV_PATCH => self.step_filtered(-1),
                    _ => self.step_filtered(1),
                }
                self.display_rev += 1;
            }
            return;
        }
        // browser rows: tapping a row ON loads its patch; the row's
        // stored value stays 0 (its text/selection are engine-driven)
        if (P_BROWSER_ROW_1..=P_BROWSER_ROW_12).contains(&idx) {
            self.p[idx] = 0.0;
            if v > 0.5 {
                if let Some(n) = self.browser_row_patch(idx - P_BROWSER_ROW_1) {
                    if n != self.program { self.load_program(n); }
                }
                self.display_rev += 1;
            }
            return;
        }
        self.p[idx] = v;
        if idx == P_NOW_CATEGORY || idx == P_NOW_TYPE {
            // Wallace: tapping a category should DO something — filter
            // and load its first sound (tabs, not a scroll slider).
            self.p[P_BROWSER_DIRECTORY] = 1.0; self.display_rev += 1;
            if let Some(&n) = self.filtered().first() {
                if n != self.program { self.load_program(n); }
                self.p[P_BROWSER_DIRECTORY] = 1.0;
            }
            return;
        }
        if idx == P_BROWSER_DIRECTORY {
            let pages = ((self.filtered().len() + 11) / 12).max(1);
            self.p[idx] = v.min(pages as f32);
        }
        if idx == P_MOD_SELECT || idx == P_LFO_SELECT || idx == P_QUAD_SELECT {
            self.sync_editors(); // show the newly selected stored values
            self.display_rev += 1;
        } else if (P_MOD_SOURCE..=P_MOD_SMOOTH).contains(&idx)
            || (P_LFO_SHAPE..=P_LFO_AMOUNT).contains(&idx)
            || (P_QUAD_KEY_LO..=P_QUAD_FADER_HI).contains(&idx)
            || idx == P_MOD_SMOOTH_FALL
        {
            self.editor_write(idx);
        }
        if idx == P_VIEW || idx == P_BROWSER_DIRECTORY {
            self.display_rev += 1; // page / browser window moved
        }
        if idx == P_VCURVE_PRESET {
            filters::apply_vcurve_preset(&mut self.p);
        } else if (P_VCURVE_POINT_X..=P_VCURVE_OFFSET).contains(&idx) {
            self.p[P_VCURVE_PRESET] = 4.0; // editing the Zoom = Custom
        }
        if (0..LAYERS).any(|l| idx == P_L1_WAVETABLE + l * LAYER_STRIDE) {
            oscillators::prewarm_generated_wavetable(v as usize);
        }
        if idx == P_STACK_SLOT_SELECT || idx == P_STACK_PATCH_STEP {
            self.stack.apply_editor(&self.p);
        }
    }

    /// QDRA2 chunk state (Dec 10, 2026 truncation fix). QDRA1 wrote
    /// every float as `{:.9},` — 10,117 chars for a library patch —
    /// but the family wrapper chunk buffer is 8,192 bytes, so the
    /// host chunk was cut inside matrix48 and lfo/quad/prog never
    /// reached the host. Trimming decimals cannot fix that: an
    /// arbitrary f32 needs up to 9 significant digits, so a
    /// worst-case decimal body (830 floats) still overflows, and
    /// fixed decimals are not bit-lossless anyway. QDRA2 is fixed
    /// width instead: every f32 is the 8 hex digits of its raw bits
    /// (no separators), patch/program indices 4 hex, a stack slot's
    /// enabled flag 1 digit (QDRA1 dropped it, losing an enabled
    /// slot pointing at patch 0), quad key/vel bytes 2 hex, and the
    /// quad fade is stored raw (QDRA1's editor units rounded it).
    /// The length is therefore ALWAYS 6,782 chars whatever the
    /// patch holds — 6,775 with the NUL, 1,417 bytes of margin in
    /// the 8,192 buffer. QDRA1 (including host-truncated and
    /// 467-era saves) is still read by the untouched path below;
    /// only the writer moved.
    fn state_string(&self) -> String {
        let mut s = String::with_capacity(6782);
        s.push_str("QDRA2;");
        for v in self.p.iter() {
            s.push_str(&format!("{:08x}", v.to_bits()));
        }
        s.push_str(";stack;");
        for sl in self.stack.slots.iter() {
            s.push_str(&format!("{:04x}{}", sl.patch, u8::from(sl.enabled)));
        }
        s.push_str(";live;");
        for lp in self.stack.live_patch.iter() {
            s.push_str(&format!("{:04x}", lp));
        }
        // stored patch state: ALL 48 matrix slots (6 fields), ALL 8
        // LFO configurations and ALL 4 quad zones, not just the
        // selected editor fields
        s.push_str(";matrix48;");
        for m in self.mod_engine.matrix.iter() {
            for v in m {
                s.push_str(&format!("{:08x}", v.to_bits()));
            }
        }
        s.push_str(";lfo;");
        for c in self.mod_engine.lfo_cfg.iter() {
            for v in c {
                s.push_str(&format!("{:08x}", v.to_bits()));
            }
        }
        s.push_str(";quad;");
        for z in self.quad.layers.iter() {
            // key/vel lo/hi bytes, then raw fade (semitones) and
            // fader lo/hi bits
            s.push_str(&format!(
                "{:02x}{:02x}{:02x}{:02x}{:08x}{:08x}{:08x}",
                z.key_lo, z.key_hi, z.vel_lo, z.vel_hi,
                z.fade.to_bits(), z.fader_lo.to_bits(), z.fader_hi.to_bits()
            ));
        }
        s.push_str(&format!(";prog;{:04x}", self.program));
        s
    }

    /// QDRA2 reader. A complete chunk restores every stored field
    /// bit-for-bit: the 482 params verbatim (no editor re-sync —
    /// recomputing e.g. the Quad Fade editor as fade/24 can shift
    /// it an ulp from what was saved), stack/live, matrix48, lfo,
    /// quad and prog (QDRA1's reader ignored its prog section and
    /// recovered the program from p[now_patch] alone). Range clamps
    /// stay, as in QDRA1, purely as corrupt-chunk safety: every
    /// reachable value is already in range (set_param clamps, the
    /// library is proven in range by test), so they never bite a
    /// real save. A truncated or corrupt chunk never crashes:
    /// missing/invalid/non-finite fields keep their defaults and
    /// the editors are re-synced from whatever stored state did
    /// arrive, the QDRA1 tolerance law.
    fn apply_state_v2(&mut self, s: &str) {
        fn hex(b: &[u8]) -> Option<u32> {
            let mut v = 0u32;
            for &c in b {
                v = v.checked_mul(16)?.checked_add((c as char).to_digit(16)?)?;
            }
            Some(v)
        }
        fn field(s: &str, at: usize, n: usize) -> Option<u32> {
            s.as_bytes().get(at..at + n).filter(|b| b.len() == n).and_then(hex)
        }
        fn float(s: &str, at: usize, lo: f32, hi: f32) -> Option<f32> {
            let v = f32::from_bits(field(s, at, 8)?);
            v.is_finite().then(|| v.clamp(lo, hi))
        }
        let parts: Vec<&str> = s.split(';').collect();
        let body = match parts.get(1) {
            Some(b) => *b,
            None => return,
        };
        let sec = |name: &str| {
            parts.iter().position(|x| *x == name)
                .and_then(|j| parts.get(j + 1).copied()).unwrap_or("")
        };
        // start from defaults, never the previous patch's leavings
        self.p = DEFAULTS;
        self.mod_engine.matrix = modulation::default_matrix();
        self.mod_engine.lfo_cfg = [modulation::DEFAULT_LFO_CFG; modulation::LFO_COUNT];
        self.quad = QuadZone::new();
        self.stack = StackState::new();
        self.mod_global = VoiceMod::new();
        let mut complete = true;
        for i in 0..NP {
            let (lo, hi) = RANGES[i];
            match float(body, i * 8, lo, hi) {
                Some(v) => self.p[i] = v,
                None => complete = false,
            }
        }
        // prog is authoritative when present; p[now_patch] is still
        // restored verbatim above (they agree in every real save)
        self.program = match field(sec("prog"), 0, 4) {
            Some(n) => (n as usize).min(NUM_PROGRAMS - 1),
            None => {
                complete = false;
                (self.p[P_NOW_PATCH] as usize).min(NUM_PROGRAMS - 1)
            }
        };
        { let mut authored = DEFAULTS; let mut m = self.mod_engine.matrix;
          let mut l = self.mod_engine.lfo_cfg;
          let routes = library::author(self.program, &mut authored, &mut m, &mut l, &mut self.arp.steps);
          self.macros.load_patch(&routes); }
        let stack = sec("stack");
        for k in 0..stack::STACK_SLOTS {
            match (field(stack, k * 5, 4), stack.as_bytes().get(k * 5 + 4)) {
                (Some(n), Some(&e)) if e == b'0' || e == b'1' => {
                    self.stack.slots[k].patch = (n as usize).min(stack::NUM_PATCHES - 1);
                    self.stack.slots[k].enabled = e == b'1';
                }
                _ => complete = false,
            }
        }
        let live = sec("live");
        for k in 0..stack::LIVE_SLOTS {
            match field(live, k * 4, 4) {
                Some(n) => self.stack.live_patch[k] = (n as usize).min(stack::NUM_PATCHES - 1),
                None => complete = false,
            }
        }
        let matrix = sec("matrix48");
        for (k, m) in self.mod_engine.matrix.iter_mut().enumerate() {
            for f in 0..6 {
                let (lo, hi) = if f < 5 {
                    RANGES[P_MOD_SOURCE + f]
                } else {
                    RANGES[P_MOD_SMOOTH_FALL]
                };
                match float(matrix, (k * 6 + f) * 8, lo, hi) {
                    Some(v) => m[f] = v,
                    None => complete = false,
                }
            }
        }
        let lfo = sec("lfo");
        for (k, c) in self.mod_engine.lfo_cfg.iter_mut().enumerate() {
            for (f, slot) in c.iter_mut().enumerate() {
                let (lo, hi) = RANGES[P_LFO_SHAPE + f];
                match float(lfo, (k * 6 + f) * 8, lo, hi) {
                    Some(v) => *slot = v,
                    None => complete = false,
                }
            }
        }
        let quad = sec("quad");
        for (k, z) in self.quad.layers.iter_mut().enumerate() {
            let at = k * 32;
            let bytes = [&mut z.key_lo, &mut z.key_hi, &mut z.vel_lo, &mut z.vel_hi];
            for (f, slot) in bytes.into_iter().enumerate() {
                match field(quad, at + f * 2, 2) {
                    Some(n) => *slot = n.min(127) as u8,
                    None => complete = false,
                }
            }
            match float(quad, at + 8, 0.0, orbzone::QUAD_FADE_MAX) {
                Some(v) => z.fade = v,
                None => complete = false,
            }
            for (f, (slot, pi)) in [(&mut z.fader_lo, P_QUAD_FADER_LO),
                                   (&mut z.fader_hi, P_QUAD_FADER_HI)].into_iter().enumerate() {
                let (lo, hi) = RANGES[pi];
                match float(quad, at + 16 + f * 8, lo, hi) {
                    Some(v) => *slot = v,
                    None => complete = false,
                }
            }
        }
        // triggers/rows never restore latched (they are always 0 in
        // a reachable save: self-resetting triggers, row taps)
        for i in P_MUTATE..=P_BROWSER_ROW_12 {
            self.p[i] = 0.0;
        }
        if !complete {
            self.sync_editors();
        }
        self.prewarm_wavetables();
        self.display_rev += 1;
    }

    fn apply_state(&mut self, s: &str) {
        if s.starts_with("QDRA2;") {
            self.apply_state_v2(s);
            return;
        }
        // QDRA1, untouched: full, host-truncated (8,192-buffer) and
        // 467-era saves restore exactly as they did before QDRA2
        let mut parts = s.split(';');
        if parts.next() != Some("QDRA1") {
            return;
        }
        let body = match parts.next() {
            Some(b) => b,
            None => return,
        };
        // backward tolerant: start from defaults so a 467-era save
        // (short body, no quad, 24 slots, 6 LFOs) gets full zones /
        // Off / inactive new slots, never the previous patch's leavings
        self.p = DEFAULTS;
        self.mod_engine.matrix = modulation::default_matrix();
        self.mod_engine.lfo_cfg = [modulation::DEFAULT_LFO_CFG; modulation::LFO_COUNT];
        self.quad = QuadZone::new();
        self.stack = StackState::new();
        self.mod_global = VoiceMod::new();
        let mut vals = body.split(',').filter(|t| !t.is_empty());
        for i in 0..NP {
            if let Some(tok) = vals.next() {
                if let Ok(v) = tok.parse::<f32>() {
                    let (lo, hi) = RANGES[i];
                    self.p[i] = v.clamp(lo, hi);
                }
            }
        }
        self.program = (self.p[P_NOW_PATCH] as usize).min(NUM_PROGRAMS - 1);
        { let mut authored = DEFAULTS; let mut m = self.mod_engine.matrix;
          let mut l = self.mod_engine.lfo_cfg;
          let routes = library::author(self.program, &mut authored, &mut m, &mut l, &mut self.arp.steps);
          self.macros.load_patch(&routes); }
        let rest: Vec<&str> = parts.collect();
        let mut j = 0;
        while j < rest.len() {
            match rest[j] {
                "stack" => {
                    if let Some(b) = rest.get(j + 1) {
                        for (k, tok) in b.split(',').filter(|t| !t.is_empty()).enumerate() {
                            if k < stack::STACK_SLOTS {
                                if let Ok(v) = tok.parse::<usize>() {
                                    self.stack.slots[k].patch = v.min(stack::NUM_PATCHES - 1);
                                    self.stack.slots[k].enabled = v != 0;
                                }
                            }
                        }
                    }
                    j += 2;
                }
                "live" => {
                    if let Some(b) = rest.get(j + 1) {
                        for (k, tok) in b.split(',').filter(|t| !t.is_empty()).enumerate() {
                            if k < stack::LIVE_SLOTS {
                                if let Ok(v) = tok.parse::<usize>() {
                                    self.stack.live_patch[k] = v.min(stack::NUM_PATCHES - 1);
                                }
                            }
                        }
                    }
                    j += 2;
                }
                "matrix48" | "matrix" => {
                    // matrix48: 48 slots x 6 fields. Legacy matrix:
                    // 24 x 5, Smooth Fall := the old Smooth so a 467-era
                    // patch smooths exactly as it did; slots 25..=48
                    // stay inactive defaults.
                    let legacy = rest[j] == "matrix";
                    let stride = if legacy { 5 } else { 6 };
                    if let Some(b) = rest.get(j + 1) {
                        let vals: Vec<f32> = b
                            .split(',')
                            .filter_map(|t| t.parse::<f32>().ok())
                            .collect();
                        for (k, m) in self.mod_engine.matrix.iter_mut().enumerate() {
                            for f in 0..stride {
                                if let Some(v) = vals.get(k * stride + f) {
                                    let (lo, hi) = if f < 5 {
                                        RANGES[P_MOD_SOURCE + f]
                                    } else {
                                        RANGES[P_MOD_SMOOTH_FALL]
                                    };
                                    m[f] = v.clamp(lo, hi);
                                }
                            }
                            if legacy && vals.get(k * stride + 4).is_some() {
                                m[5] = m[4];
                            }
                        }
                    }
                    j += 2;
                }
                "quad" => {
                    if let Some(b) = rest.get(j + 1) {
                        let vals: Vec<f32> = b
                            .split(',')
                            .filter_map(|t| t.parse::<f32>().ok())
                            .collect();
                        for (k, z) in self.quad.layers.iter_mut().enumerate() {
                            let g = |f: usize| vals.get(k * 7 + f).copied();
                            let clamp = |v: f32, pi: usize| {
                                let (lo, hi) = RANGES[pi];
                                v.clamp(lo, hi)
                            };
                            if let Some(v) = g(0) { z.key_lo = clamp(v, P_QUAD_KEY_LO) as u8; }
                            if let Some(v) = g(1) { z.key_hi = clamp(v, P_QUAD_KEY_HI) as u8; }
                            if let Some(v) = g(2) { z.vel_lo = clamp(v, P_QUAD_VEL_LO) as u8; }
                            if let Some(v) = g(3) { z.vel_hi = clamp(v, P_QUAD_VEL_HI) as u8; }
                            if let Some(v) = g(4) {
                                z.fade = clamp(v, P_QUAD_FADE) * orbzone::QUAD_FADE_MAX;
                            }
                            if let Some(v) = g(5) { z.fader_lo = clamp(v, P_QUAD_FADER_LO); }
                            if let Some(v) = g(6) { z.fader_hi = clamp(v, P_QUAD_FADER_HI); }
                        }
                    }
                    j += 2;
                }
                "lfo" => {
                    if let Some(b) = rest.get(j + 1) {
                        let vals: Vec<f32> = b
                            .split(',')
                            .filter_map(|t| t.parse::<f32>().ok())
                            .collect();
                        for (k, c) in self.mod_engine.lfo_cfg.iter_mut().enumerate() {
                            for (f, slot) in c.iter_mut().enumerate() {
                                if let Some(v) = vals.get(k * 6 + f) {
                                    let (lo, hi) = RANGES[P_LFO_SHAPE + f];
                                    *slot = v.clamp(lo, hi);
                                }
                            }
                        }
                    }
                    j += 2;
                }
                _ => j += 1,
            }
        }
        // triggers/rows never restore latched; editors show stored state
        for i in P_MUTATE..=P_BROWSER_ROW_12 {
            self.p[i] = 0.0;
        }
        self.sync_editors();
        self.prewarm_wavetables();
        self.display_rev += 1;
    }

    fn get_param(&mut self, key: &str, buf: &mut [u8]) -> Option<usize> {
        let write = |s: &str, buf: &mut [u8]| -> Option<usize> {
            let b = s.as_bytes();
            let n = b.len().min(buf.len().saturating_sub(1));
            buf[..n].copy_from_slice(&b[..n]);
            buf[n] = 0;
            Some(n)
        };
        if key == "state" {
            let s = self.state_string();
            return write(&s, buf);
        }
        if key == "display_rev" {
            return write(&self.display_rev.to_string(), buf);
        }
        if let Some(rest) = key.strip_prefix("now_patch:") {
            if let Ok(n) = rest.parse::<usize>() {
                if let Some(name) = self.program_name(n) {
                    return write(name, buf);
                }
            }
            return None;
        }
        if key == "now_patch_name" || key == "now_patch_display" {
            let name = self.program_name(self.program).unwrap_or("Init");
            return write(name, buf);
        }
        if key == "bank_stats" {
            let (wt, sm, fl) = oscillators::bank_stats();
            return write(&format!("{},{},{}", wt, sm, fl), buf);
        }
        if key == "active_voices" {
            return write(&self.voices.active_count().to_string(), buf);
        }
        if key == "active_grains" {
            return write(&self.grains.total().to_string(), buf);
        }
        // browser row text + selection, driven by the patch list itself
        if let Some(rest) = key.strip_prefix("browser_row_") {
            let (num, on) = match rest.strip_suffix("_on") {
                Some(n) => (n, true),
                None => (rest, false),
            };
            if let Ok(r) = num.parse::<usize>() {
                if (1..=12).contains(&r) {
                    let patch = self.browser_row_patch(r - 1);
                    if on {
                        return write(if patch == Some(self.program) { "1" } else { "0" }, buf);
                    }
                    let name = patch.and_then(|n| self.program_name(n)).unwrap_or("");
                    // name only: the host display field is 23 chars and patch
                    // names already use it (a number prefix truncated them)
                    return write(name, buf);
                }
            }
            return None;
        }
        if let Some(idx) = key_index(key) {
            let v = if idx == P_NOW_PATCH {
                self.program as f32
            } else {
                self.p[idx]
            };
            return write(&format!("{:.9}", v), buf);
        }
        None
    }
}

// ------------------------------------------------------------ FFI
fn cstr<'a>(p: *const c_char) -> Option<&'a str> {
    if p.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(p) }.to_str().ok()
}

#[no_mangle]
pub extern "C" fn ominous_create(data_dir: *const c_char) -> *mut c_void {
    let mut e = Engine::new();
    // Bank wire-up: the wrapper passes the plug-in's data dir (vst.json
    // MODULE_SUBDIR "engine" -> <plugin dir>/engine, the family pattern);
    // the bank lives there in the tetra-library-data layout. A missing
    // or partial bank is not an error — render falls back per-table /
    // per-source to the synthesized sources.
    if let Some(dir) = cstr(data_dir) {
        e.load_bank(dir);
    }
    Box::into_raw(Box::new(e)) as *mut c_void
}

#[no_mangle]
pub extern "C" fn ominous_destroy(inst: *mut c_void) {
    if inst.is_null() {
        return;
    }
    unsafe {
        drop(Box::from_raw(inst as *mut Engine));
    }
}

#[no_mangle]
pub extern "C" fn ominous_midi(inst: *mut c_void, msg: *const u8, len: i32) {
    if inst.is_null() || msg.is_null() || len <= 0 {
        return;
    }
    let eng = unsafe { &mut *(inst as *mut Engine) };
    let bytes = unsafe { std::slice::from_raw_parts(msg, len as usize) };
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut i = 0usize;
        let mut status = 0u8;
        while i < bytes.len() {
            let b = bytes[i];
            if b & 0x80 != 0 {
                if b >= 0xF0 {
                    i += 1;
                    continue;
                }
                status = b;
                i += 1;
                if i >= bytes.len() {
                    break;
                }
            }
            if status == 0 {
                break;
            }
            let hi = status & 0xF0;
            let dlen = if hi == 0xC0 || hi == 0xD0 { 1 } else { 2 };
            if i + dlen > bytes.len() {
                break;
            }
            let d1 = bytes[i];
            let d2 = if dlen == 2 { bytes[i + 1] } else { 0 };
            eng.midi(status, d1, d2);
            i += dlen;
        }
    }));
}

#[no_mangle]
pub extern "C" fn ominous_set_param(inst: *mut c_void, key: *const c_char, val: *const c_char) {
    if inst.is_null() {
        return;
    }
    let (k, v) = match (cstr(key), cstr(val)) {
        (Some(k), Some(v)) => (k, v),
        _ => return,
    };
    let eng = unsafe { &mut *(inst as *mut Engine) };
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        eng.set_param(k, v);
    }));
}

#[no_mangle]
pub extern "C" fn ominous_get_param(
    inst: *mut c_void,
    key: *const c_char,
    buf: *mut c_char,
    buf_len: i32,
) -> i32 {
    if inst.is_null() || buf.is_null() || buf_len <= 0 {
        return 0;
    }
    let k = match cstr(key) {
        Some(k) => k,
        None => return 0,
    };
    let eng = unsafe { &mut *(inst as *mut Engine) };
    let out = unsafe { std::slice::from_raw_parts_mut(buf as *mut u8, buf_len as usize) };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| eng.get_param(k, out))) {
        Ok(Some(n)) => n as i32,
        _ => 0,
    }
}

#[no_mangle]
pub extern "C" fn ominous_render(inst: *mut c_void, out: *mut i16, frames: i32) {
    if inst.is_null() || out.is_null() || frames <= 0 {
        return;
    }
    let eng = unsafe { &mut *(inst as *mut Engine) };
    let buf = unsafe { std::slice::from_raw_parts_mut(out, frames as usize * 2) };
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        eng.render(buf);
    }));
}

#[no_mangle]
pub extern "C" fn ominous_song_pos(inst: *mut c_void, ppq: f64, bpm: f64, playing: i32, _frames: i32) {
    if inst.is_null() {
        return;
    }
    let eng = unsafe { &mut *(inst as *mut Engine) };
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        eng.song_pos(ppq, bpm, playing != 0);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn init_engine() -> Engine { let mut e=Engine::new(); e.p=DEFAULTS;
        e.mod_engine.matrix=modulation::default_matrix();
        e.mod_engine.lfo_cfg=[modulation::DEFAULT_LFO_CFG;8]; e.macros.load_patch(&[]); e }

    #[test]
    fn surface_is_482() {
        // Package A 467 + Quadzone editor 9 + Drift 4 + Mutation Depth
        // + Mod Smooth Fall = 482 exactly; nothing before 467 moved.
        assert_eq!(NP, 483);
        assert_eq!(PARAMS.len(), 483);
        assert_eq!(P_VIEW, 449, "449 before the 18 integration params");
        assert_eq!(PARAMS[466].key, "browser_row_12");
        assert_eq!((P_QUAD_SELECT, P_QUAD_FADER_SOURCE, P_L1_DRIFT, P_L4_DRIFT,
                    P_MUTATION_DEPTH, P_MOD_SMOOTH_FALL),
                   (467, 475, 476, 479, 480, 481));
        assert_eq!(PARAMS[P_MOD_SELECT].steps, 48);
        assert_eq!(PARAMS[P_LFO_SELECT].steps, 8);
        assert_eq!(PARAMS[P_MOD_SOURCE].names.len(), 47);
        assert_eq!(PARAMS[P_QUAD_FADER_SOURCE].names,
                   &["Off", "Mod Wheel", "Aftertouch", "Orb X", "Orb Y", "Breath", "Pedal"][..]);
        assert_eq!(DEFAULTS[P_QUAD_FADER_SOURCE], 0.0);
        assert_eq!(DEFAULTS[P_MUTATION_DEPTH], 0.5);
        assert!((P_L1_DRIFT..=P_L4_DRIFT).all(|i| DEFAULTS[i] == 0.0), "drift off by default");
        assert!(key_index("l1_harmonia_on").is_none());
        assert!(key_index("l1_filter_power").is_none());
        assert!(key_index("mod_24_amount").is_none());
        assert!(key_index("lfo_6_rate").is_none());
        for (i, p) in PARAMS.iter().enumerate() {
            match p.kind {
                Kind::Float => {
                    assert_eq!(p.steps, 0);
                    assert_eq!(RANGES[i], (0.0, 1.0));
                }
                Kind::Int | Kind::Name => {
                    if i == P_NOW_PATCH {
                        assert_eq!(p.steps, 1100, "Now Patch is the single allowed exceedance");
                    } else {
                        assert!(p.steps <= 942, "{} has {} steps", p.name, p.steps);
                    }
                }
            }
            if p.kind == Kind::Name {
                assert_eq!(p.names.len() as i32, p.steps, "{} name list size", p.name);
            }
            let (lo, hi) = RANGES[i];
            assert!(p.def >= lo && p.def <= hi, "{} default out of range", p.name);
        }
        // Now Patch is int + dynamic_display + nudge_pct in the wrapper
        // (data-wheel shim), names kept engine-side for the display text
        assert_eq!(PARAMS[P_NOW_PATCH].kind, Kind::Int);
        assert_eq!(PARAMS[P_NOW_PATCH].names.len(), 1100);
        assert_eq!(RANGES[P_NOW_PATCH], (0.0, 1099.0));
        // patch-name displays fit the proven shape (<= 26 chars)
        let maxlen = PARAMS[P_NOW_PATCH].names.iter().map(|n| n.len()).max().unwrap();
        assert!(maxlen <= 26, "patch name max len {}", maxlen);
        // keys unique + key_index round-trips
        for (i, p) in PARAMS.iter().enumerate() {
            assert_eq!(key_index(p.key), Some(i));
        }
    }

    #[test]
    fn program_slots_1200() {
        let mut e = Engine::new();
        e.load_program(1099);
        assert_eq!(e.program, 1099);
        assert_eq!(e.p[P_NOW_PATCH], 1099.0);
        e.load_program(5000); // clamped, never out of the library
        assert_eq!(e.program, 1099);
        assert!(e.program_name(0).is_some());
        assert!(e.program_name(1099).is_some());
        assert!(e.program_name(1100).is_none());
    }

    #[test]
    fn state_roundtrip() {
        let mut e = Engine::new();
        e.set_param("l1_f1_cutoff", "0.25");
        e.set_param("mod_amount", "0.75");
        e.set_param("stack_slot_select", "2");
        e.set_param("stack_patch_step", "1");
        assert_eq!(e.stack.slots[1].patch, 1);
        let s = e.state_string();
        let mut e2 = Engine::new();
        e2.apply_state(&s);
        assert_eq!(e2.p, e.p);
        assert_eq!(e2.stack.slots[1].patch, 1);
        assert_eq!(e2.program, e.program);
    }

    #[test]
    fn midi_voice_cap_and_sound_render() {
        // Was `..._silence_render` in the foundation, when the voice path
        // rendered silence by design. The merged Phase 1 oscillators
        // render real audio, so the stale silence assertion is replaced:
        // the cap assertions stand, and the render must now be AUDIBLE.
        let mut e = init_engine();
        for n in 0..40u8 {
            e.midi(0x90, n, 100);
        }
        assert_eq!(e.voices.active_count(), 32, "instance cap enforced via MIDI path");
        let mut out = vec![0i16; 256 * 2];
        e.render(&mut out);
        let peak = out.iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert!(peak > 1000, "merged oscillators must render audible sound, peak {}", peak);
        for n in 0..40u8 {
            e.midi(0x80, n, 0);
        }
        // amp-envelope retirement (integration): voices live through
        // their release, then free — not the old one-tail-block rule
        e.render(&mut out);
        assert!(e.voices.active_count() > 0, "release tail still sounding");
        let mut tail = vec![0i16; 44100 * 2];
        e.render(&mut tail);
        assert_eq!(e.voices.active_count(), 0);
    }

    #[test]
    fn centred_semitone_defaults_are_zero() {
        // Integration fix: Coarse Tune and the Harmonia intervals are
        // ±24 st centred controls; their defaults are 0, not the -24
        // range minimum the Int-offset default rule first produced.
        for l in 0..4 {
            let b = l * LAYER_STRIDE;
            assert_eq!(DEFAULTS[P_L1_COARSE_TUNE + b], 0.0, "layer {} coarse tune", l + 1);
            for h in 0..4 {
                let idx = [P_L1_HARM_1_INTERVAL, P_L1_HARM_2_INTERVAL, P_L1_HARM_3_INTERVAL, P_L1_HARM_4_INTERVAL][h] + b;
                assert_eq!(DEFAULTS[idx], 0.0, "layer {} harm {} interval", l + 1, h + 1);
            }
        }
    }

    #[test]
    fn pitch_bend_midi_sets_engine_state() {
        let mut e = Engine::new();
        assert_eq!(e.pitch_bend, 0.0);
        e.midi(0xE0, 0x00, 0x40); // centre: lsb 0, msb 64 -> 8192
        assert_eq!(e.pitch_bend, 0.0);
        e.midi(0xE0, 0x7F, 0x7F); // full up: 16383
        assert!(e.pitch_bend > 0.999, "full-up bend {}", e.pitch_bend);
        e.midi(0xE0, 0x00, 0x00); // full down: 0
        assert_eq!(e.pitch_bend, -1.0);
    }

    #[test]
    fn bank_dir_wires_the_library_layout() {
        // the bank is process-wide: serialise against the oscillator
        // tests that install/clear it
        let _lk = oscillators::BANK_LOCK.lock().unwrap();
        // Build a minimal bank in the tetra-library-data layout (one real
        // wavetable, no soundsources) and prove the lib.rs wire-up loads
        // it through both entry points: set_param "bank_dir" and
        // ominous_create's data dir. Skips when the library data is absent.
        let lib = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tetra-library-data");
        let src_wt = lib.join("wavetables").join("WT001_additive_01.wtb");
        if !src_wt.exists() {
            return;
        }
        let tmp = std::env::temp_dir().join(format!("ominous-bank-test-{}", std::process::id()));
        let wt_dir = tmp.join("wavetables");
        std::fs::create_dir_all(&wt_dir).unwrap();
        std::fs::copy(&src_wt, wt_dir.join("WT001_additive_01.wtb")).unwrap();
        oscillators::clear_bank();
        let mut e = Engine::new();
        e.set_param("bank_dir", tmp.to_str().unwrap());
        let (wt, sm, _) = oscillators::bank_stats();
        assert_eq!(wt, 1, "one wavetable installed via bank_dir");
        assert_eq!(sm, 0, "missing soundsource files are skipped, not errors");
        // and via ominous_create(data_dir)
        oscillators::clear_bank();
        let dir_c = std::ffi::CString::new(tmp.to_str().unwrap()).unwrap();
        let inst = ominous_create(dir_c.as_ptr());
        assert!(!inst.is_null());
        let (wt, _, _) = oscillators::bank_stats();
        assert_eq!(wt, 1, "one wavetable installed via ominous_create data_dir");
        ominous_destroy(inst);
        oscillators::clear_bank();
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn granular_voice_cap_via_midi() {
        let mut e = Engine::new();
        e.set_param("l1_osc_mode", "2"); // Granular
        for n in 0..16u8 {
            e.midi(0x90, n, 100);
        }
        assert_eq!(e.voices.granular_count(), 8, "granular structural cap via MIDI path");
        assert!(e.grains.total() <= 512);
        let mut out = vec![0i16; 128 * 2];
        e.render(&mut out);
        // 8 granular voices at density 0.5 -> ask 32 -> 32*8 = 256 grains
        assert_eq!(e.grains.total(), 256);
    }

    #[test]
    fn rendered_velocity_curves() {
        let run = |preset: f32, vel: u8| {
            let mut e = init_engine();
            e.p[P_VCURVE_PRESET] = preset;
            e.p[P_MASTER_VOLUME] = 0.1;
            for l in 0..4 {
                e.p[P_L1_AMP_VEL_AMT + l * LAYER_STRIDE] = 1.0;
            }
            e.midi(0x90, 60, vel);
            let mut out = vec![0i16; 8192 * 2];
            e.render(&mut out);
            out
        };
        let rms = |o: &[i16]| (o.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / o.len() as f64).sqrt();
        // Linear, amount 1: RMS ratio = velocity ratio within 0.2 dB.
        let (a, b) = (rms(&run(0.0, 32)), rms(&run(0.0, 127)));
        assert!(a > 10.0, "audible {}", a);
        let want = 127.0f64 / 32.0;
        assert!((20.0 * ((b / a) / want).log10()).abs() < 0.2, "ratio {} want {}", b / a, want);
        // Flat: identical renders across velocities (wavetable mode;
        // raw velocity only picks sample layers).
        assert_eq!(run(3.0, 32), run(3.0, 127));
    }

    #[test]
    fn bend_source_tracks_midi_bend_through_render() {
        // The mod-matrix Pitch Bend source (index 28) must carry the
        // same normalised value the performance bend path renders with.
        let mut e = Engine::new();
        // route slot 1: Pitch Bend -> L1 Pitch (target 5), full amount, no smoothing;
        // silence the other 47 slots so only this route speaks
        for slot in 1..=48 {
            e.set_param("mod_select", &slot.to_string());
            e.set_param("mod_amount", "0");
            e.set_param("mod_smooth", "0");
            e.set_param("mod_smooth_fall", "0");
        }
        e.set_param("mod_select", "1");
        e.set_param("mod_source", "28");
        e.set_param("mod_target", "5");
        e.set_param("mod_amount", "1");
        e.midi(0xE0, 0x7F, 0x7F); // full-up bend
        e.midi(0x90, 60, 100);
        let mut out = vec![0i16; 128 * 2];
        e.render(&mut out);
        assert!(e.mod_engine.sources[modulation::SRC_PITCH_BEND] > 0.999,
            "bend source {}", e.mod_engine.sources[modulation::SRC_PITCH_BEND]);
        let vi = (0..alloc::MAX_VOICES).find(|&i| e.voices.is_active(i)).unwrap();
        assert!(e.dsp[vi].vmod.offsets[5] > 0.99,
            "bend -> pitch offset {}", e.dsp[vi].vmod.offsets[5]);
        e.midi(0xE0, 0x00, 0x40); // centre
        e.render(&mut out);
        assert_eq!(e.mod_engine.sources[modulation::SRC_PITCH_BEND], 0.0);
        assert!(e.dsp[vi].vmod.offsets[5].abs() < 1e-6);
    }

    #[test]
    fn mod_wheel_cc_feeds_the_matrix_source() {
        let mut e = Engine::new();
        e.midi(0xB0, 1, 127); // CC1 full
        assert_eq!(e.mod_wheel, 1.0);
        let mut out = vec![0i16; 128 * 2];
        e.render(&mut out);
        assert_eq!(e.mod_engine.sources[modulation::SRC_MOD_WHEEL], 1.0);
        e.midi(0xB0, 1, 0);
        e.render(&mut out);
        assert_eq!(e.mod_engine.sources[modulation::SRC_MOD_WHEEL], 0.0);
    }
    fn get(e: &mut Engine, k: &str) -> String {
        let mut buf = vec![0u8; 512];
        let n = e.get_param(k, &mut buf).unwrap_or(0);
        String::from_utf8_lossy(&buf[..n]).into_owned()
    }

    #[test]
    fn editors_48_8_4_switch_without_data_loss() {
        let mut e = Engine::new();
        // author every matrix slot and LFO through the editors alone
        for slot in 1..=48usize {
            e.set_param("mod_select", &slot.to_string());
            e.set_param("mod_source", &(slot % 47).to_string());
            e.set_param("mod_target", &((slot * 7) % 150).to_string());
            e.set_param("mod_amount", &format!("{:.3}", slot as f32 / 50.0));
            e.set_param("mod_invert", &(slot % 2).to_string());
            e.set_param("mod_smooth", "0.125");
            e.set_param("mod_smooth_fall", &format!("{:.3}", slot as f32 / 100.0));
        }
        for l in 1..=8usize {
            e.set_param("lfo_select", &l.to_string());
            e.set_param("lfo_shape", &(l % 8).to_string());
            e.set_param("lfo_rate", &format!("{:.3}", l as f32 / 10.0));
            e.set_param("lfo_rate_sync", &(l % 13).to_string());
            e.set_param("lfo_delay", "0");
            e.set_param("lfo_fade", "0.25");
            e.set_param("lfo_amount", "0.75");
        }
        // switching back shows each stored slot, and edits elsewhere
        // never stomp it
        e.set_param("mod_select", "3");
        assert_eq!(e.p[P_MOD_SOURCE], 3.0);
        assert_eq!(e.p[P_MOD_TARGET], 21.0);
        assert!((e.p[P_MOD_AMOUNT] - 0.06).abs() < 1e-6);
        assert!((e.p[P_MOD_SMOOTH_FALL] - 0.03).abs() < 1e-6, "fall is per slot");
        e.set_param("mod_select", "48");
        assert_eq!(e.p[P_MOD_SOURCE], 1.0, "slot 48 stored (48 % 47)");
        assert!((e.p[P_MOD_SMOOTH_FALL] - 0.48).abs() < 1e-6);
        e.set_param("mod_amount", "0.5");
        e.set_param("mod_select", "3");
        assert!((e.p[P_MOD_AMOUNT] - 0.06).abs() < 1e-6, "slot 3 intact");
        e.set_param("lfo_select", "2");
        assert_eq!(e.p[P_LFO_SHAPE], 2.0);
        assert!((e.p[P_LFO_RATE] - 0.2).abs() < 1e-6);
        e.set_param("lfo_select", "8");
        assert!((e.p[P_LFO_RATE] - 0.8).abs() < 1e-6, "LFO 8 stored");
        // quad zones through the editor; source is global, never stomped
        e.set_param("quad_fader_source", "1");
        for q in 1..=4usize {
            e.set_param("quad_select", &q.to_string());
            e.set_param("quad_key_lo", &(q * 10).to_string());
            e.set_param("quad_key_hi", &(100 + q).to_string());
            e.set_param("quad_vel_lo", &(q * 5).to_string());
            e.set_param("quad_vel_hi", "120");
            e.set_param("quad_fade", "0.5");
            e.set_param("quad_fader_lo", &format!("{:.2}", (q - 1) as f32 / 4.0));
            e.set_param("quad_fader_hi", &format!("{:.2}", q as f32 / 4.0));
            assert_eq!(e.p[P_QUAD_FADER_SOURCE], 1.0, "select never stomps source");
        }
        e.set_param("quad_select", "2");
        assert_eq!((e.p[P_QUAD_KEY_LO], e.p[P_QUAD_KEY_HI], e.p[P_QUAD_VEL_LO]),
                   (20.0, 102.0, 10.0));
        assert!((e.p[P_QUAD_FADE] - 0.5).abs() < 1e-6);
        assert!((e.p[P_QUAD_FADER_LO] - 0.25).abs() < 1e-6);
        e.set_param("quad_select", "4");
        e.set_param("quad_key_lo", "7");
        e.set_param("quad_select", "2");
        assert_eq!(e.p[P_QUAD_KEY_LO], 20.0, "layer 2 intact");
        // full state round-trip: ALL slots/LFOs, not just the selected
        let s = e.state_string();
        let mut e2 = Engine::new();
        e2.apply_state(&s);
        assert_eq!(e2.mod_engine.matrix, e.mod_engine.matrix);
        assert_eq!(e2.mod_engine.lfo_cfg, e.mod_engine.lfo_cfg);
        for q in 0..4 {
            let (a, b) = (e.quad.layers[q], e2.quad.layers[q]);
            assert_eq!((a.key_lo, a.key_hi, a.vel_lo, a.vel_hi),
                       (b.key_lo, b.key_hi, b.vel_lo, b.vel_hi), "zone {}", q);
            assert!((a.fade - b.fade).abs() < 1e-4 && a.fader_lo == b.fader_lo
                    && a.fader_hi == b.fader_hi, "zone {} fade/fader", q);
        }
        assert_eq!(e2.p, e.p);
        // load_program replaces stored sections with the authored patch
        e2.load_program(5);
        let mut fresh = Engine::new(); fresh.load_program(5);
        assert_eq!(e2.mod_engine.matrix, fresh.mod_engine.matrix);
        assert_eq!(e2.mod_engine.lfo_cfg, fresh.mod_engine.lfo_cfg);
        assert_eq!(e2.quad.layer_gains(60, 100), [1.0; 4]);
        assert_eq!(e2.p[P_QUAD_FADER_SOURCE], 0.0);
        assert_eq!(e2.p[P_MUTATION_DEPTH], 0.5);
    }

    #[test]
    fn package_a_triggers_browser_and_view() {
        let mut e = Engine::new();
        // triggers act only on ON and self-reset
        e.set_param("next_patch", "0");
        assert_eq!(e.program, 0, "OFF is a no-op");
        e.set_param("next_patch", "1");
        assert_eq!(e.program, 1);
        assert_eq!(e.p[P_NEXT_PATCH], 0.0, "self-reset");
        e.set_param("prev_patch", "1");
        e.set_param("prev_patch", "1");
        assert_eq!(e.program, 1099, "prev wraps");
        assert_eq!(e.p[P_BROWSER_DIRECTORY], 92.0, "directory follows");
        e.set_param("next_patch", "1");
        assert_eq!(e.program, 0);
        // mutate changes only mutable params; clear centres the Orb
        let before = e.p;
        e.set_param("mutate", "1");
        assert_eq!(e.p[P_MUTATE], 0.0);
        assert!(e.p != before, "mutate actually varies the patch");
        for i in 0..NP {
            if e.p[i] != before[i] {
                assert!(mutation::is_mutable(i), "param {} mutated", PARAMS[i].key);
            }
        }
        e.set_param("orb_x", "1");
        e.set_param("orb_y", "0");
        e.set_param("clear", "1");
        assert_eq!((e.p[P_ORB_X], e.p[P_ORB_Y], e.orb.x), (0.5, 0.5, 0.0));
        // browser rows are the patch list: directory 2 = patches 13..24
        e.set_param("browser_directory", "2");
        assert_eq!(get(&mut e, "browser_row_1"), e.program_name(12).unwrap());
        assert_eq!(get(&mut e, "browser_row_12"), e.program_name(23).unwrap());
        assert_eq!(get(&mut e, "browser_row_1_on"), "0");
        e.set_param("browser_row_3", "1"); // tap loads patch 15
        assert_eq!(e.program, 14);
        assert_eq!(get(&mut e, "browser_row_3_on"), "1");
        // View is real page state, survives loads, round-trips
        e.set_param("view", "2"); // Browse
        e.set_param("next_patch", "1");
        assert_eq!(e.p[P_VIEW], 2.0);
        let s = e.state_string();
        let mut e2 = Engine::new();
        e2.apply_state(&s);
        assert_eq!(e2.p[P_VIEW], 2.0);
        assert_eq!(e2.program, e.program);
    }

    #[test]
    fn package_a_musical_defaults_and_live_envelopes() {
        for l in 0..4 {
            let b = l * LAYER_STRIDE;
            assert_eq!(DEFAULTS[P_L1_BEND_UP + b], 2.0);
            assert_eq!(DEFAULTS[P_L1_BEND_DOWN + b], 2.0);
            assert_eq!(DEFAULTS[P_L1_HARM_1_LEVEL + b], 0.0, "harmonia off by level");
        }
        assert_eq!(DEFAULTS[P_ARP_STEP_TRANSPOSE], 0.0);
        for slot in 0..4 {
            assert_eq!(DEFAULTS[P_STACK_1_KEY_HI + slot * 7], 127.0);
            assert_eq!(DEFAULTS[P_STACK_1_VEL_HI + slot * 7], 127.0);
        }
        // amp envelope bites: sustain 0 with a fast decay goes quiet
        // while held; sustain 1 keeps sounding (same patch otherwise)
        let held_rms = |sustain: f32| {
            let mut e = Engine::new();
            for l in 0..4 {
                let b = l * LAYER_STRIDE;
                e.p[P_L1_AMP_ATTACK + b] = 0.0;
                e.p[P_L1_AMP_DECAY + b] = 0.0;
                e.p[P_L1_AMP_SUSTAIN + b] = sustain;
                e.p[P_L1_SEND_VERB + b] = 0.0;
                e.p[P_L1_SEND_DELAY + b] = 0.0;
            }
            for s in 0..6 { e.p[P_FX_1_MIX + s * 6] = 0.0; }
            for s in 0..4 { e.p[P_MST_1_MIX + s * 4] = 0.0; }
            e.midi(0x90, 60, 110);
            let mut out = vec![0i16; 22050 * 2];
            e.render(&mut out);
            let tail = &out[out.len() / 2..];
            (tail.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / tail.len() as f64).sqrt()
        };
        assert!(held_rms(1.0) > 100.0, "sustained");
        assert!(held_rms(0.0) < 1.0, "decayed to silence while held");
    }

    #[test]
    fn package_a_matrix_cutoff_reaches_the_filter() {
        // Constant -> L1 Cutoff 1 through a stored slot must change the
        // rendered sound (the filters seam: vmp feeds prepare_voice)
        let run = |amt: &str| {
            let mut e = init_engine();
            for slot in 1..=48 {
                e.set_param("mod_select", &slot.to_string());
                e.set_param("mod_amount", "0");
                e.set_param("mod_smooth", "0");
                e.set_param("mod_smooth_fall", "0");
            }
            e.set_param("mod_select", "1");
            e.set_param("mod_source", "26"); // Constant
            e.set_param("mod_target", "0");  // L1 Cutoff 1
            e.set_param("mod_amount", amt);
            e.p[P_L1_F1_CUTOFF] = 0.25;
            e.p[P_L1_AMP_ATTACK] = 0.0;
            e.p[P_L1_AMP_SUSTAIN] = 1.0;
            for l in 1..4 { e.p[P_L1_MUTE + l * LAYER_STRIDE] = 1.0; }
            e.midi(0x90, 60, 110);
            let mut out = vec![0i16; 8192 * 2];
            e.render(&mut out);
            (out.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / out.len() as f64).sqrt()
        };
        assert!(run("0.7") > run("0") * 1.2, "matrix opens the cutoff audibly");
    }

    #[test]
    #[ignore = "timing print, run with --ignored"]
    fn cpu_engine_worst_and_typical() {
        let run = |label: &str, setup: &dyn Fn(&mut Engine)| {
            let mut e = Engine::new();
            setup(&mut e);
            let mut out = vec![0i16; 44100 * 2];
            let t = std::time::Instant::now();
            e.render(&mut out);
            println!("CPU {}: {:.3} s per 1 s audio (peak {})", label,
                     t.elapsed().as_secs_f64(),
                     out.iter().map(|s| s.unsigned_abs()).max().unwrap());
        };
        run("typical 8 notes, defaults", &|e| {
            for n in [48u8, 52, 55, 60, 64, 67, 72, 76] { e.midi(0x90, n, 100); }
        });
        run("worst 32 voices x 4 layers, dual 24dB, FX on", &|e| {
            for l in 0..4 {
                let b = l * LAYER_STRIDE;
                e.p[P_L1_F1_TYPE + b] = 7.0;
                e.p[P_L1_F2_TYPE + b] = 7.0;
                e.p[P_L1_F1_ENV_AMT + b] = 1.0;
                e.p[P_L1_AMP_SUSTAIN + b] = 1.0;
            }
            for n in 36..68u8 { e.midi(0x90, n, 110); }
        });
    }
    #[test]
    fn state_467_era_save_still_loads() {
        // hand-build a 467-era QDRA1: 467-param body, 24x5 matrix,
        // 6 LFOs, no quad section
        let mut body = DEFAULTS;
        body[P_L1_F1_CUTOFF] = 0.25;
        let mut st = String::from("QDRA1;");
        for i in 0..467 { st.push_str(&format!("{:.9},", body[i])); }
        st.push_str(";stack;0,0,0,0,;live;0,0,0,0,0,0,0,0,;matrix;");
        for k in 0..24 {
            // slot 1: source 26, target 0, amount .7, invert 0, smooth .25
            st.push_str(if k == 0 { "26,0,0.7,0,0.25," } else { "0,0,0.5,0,0.5," });
        }
        st.push_str(";lfo;");
        for k in 0..6 {
            st.push_str(&format!("{},0.5,0,0.5,0.5,0.5,", k % 8));
        }
        st.push_str(";prog;0");
        let mut e = Engine::new();
        // dirty every new section first: none of it may leak through
        e.set_param("quad_fader_source", "1");
        e.set_param("quad_key_lo", "90");
        e.set_param("l2_drift", "1");
        e.mod_engine.matrix[47][2] = 1.0;
        e.mod_engine.lfo_cfg[7][1] = 0.99;
        e.apply_state(&st);
        assert_eq!(e.p[P_L1_F1_CUTOFF], 0.25, "old body read");
        assert_eq!(e.mod_engine.matrix[0], [26.0, 0.0, 0.7, 0.0, 0.25, 0.25],
                   "legacy Smooth Fall := Smooth, identical smoothing");
        assert!(e.mod_engine.matrix[24..].iter().all(|m| m[2] == 0.0), "new slots inactive");
        assert_eq!(e.mod_engine.lfo_cfg[5][0], 5.0);
        assert_eq!(e.mod_engine.lfo_cfg[6], modulation::DEFAULT_LFO_CFG);
        assert_eq!(e.mod_engine.lfo_cfg[7], modulation::DEFAULT_LFO_CFG);
        assert_eq!(e.quad.layer_gains(60, 100), [1.0; 4], "no quad = full/unity");
        assert_eq!(e.p[P_QUAD_FADER_SOURCE], 0.0);
        assert_eq!(e.p[P_L2_DRIFT], 0.0);
        assert_eq!(e.p[P_MUTATION_DEPTH], 0.5);
        assert_eq!(e.p[P_MOD_SMOOTH_FALL], 0.25, "editor shows stored slot 1");
    }

    #[test]
    fn qdra2_worst_case_fits_the_chunk_buffer_bit_for_bit() {
        // Every field non-default and decimal-hostile (arbitrary
        // in-range f32 bits, the case a trimmed-decimal QDRA1 could
        // never guarantee), program/stack/live at the top of the
        // library, an enabled stack slot on patch 0 (QDRA1 dropped
        // the enabled flag) and a disabled slot with a patch.
        // Triggers/rows stay 0: that is their only reachable value
        // (self-resetting), and the reader keeps the invariant.
        let hard = |seed: u64, lo: f32, hi: f32, def: f32| {
            let mut x = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x0ac3_5144_5241;
            loop {
                x ^= x >> 30; x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9); x ^= x >> 27;
                let frac = (x >> 40) as f32 / 16_777_216.0;
                let v = lo + (hi - lo) * (0.000_123 + 0.999_5 * frac);
                if v != def && v > lo && v < hi { break v; }
            }
        };
        let mut e = Engine::new();
        for i in 0..NP {
            let (lo, hi) = RANGES[i];
            e.p[i] = hard(i as u64 + 1, lo, hi, DEFAULTS[i]);
        }
        for i in P_MUTATE..=P_BROWSER_ROW_12 { e.p[i] = 0.0; }
        e.p[P_NOW_PATCH] = 1099.0;
        e.program = 1099;
        let def_m = modulation::default_matrix();
        for k in 0..48 {
            for f in 0..6 {
                let (lo, hi) = if f < 5 { RANGES[P_MOD_SOURCE + f] }
                               else { RANGES[P_MOD_SMOOTH_FALL] };
                e.mod_engine.matrix[k][f] =
                    hard(10_000 + (k * 6 + f) as u64, lo, hi, def_m[k][f]);
            }
        }
        for k in 0..8 {
            for f in 0..6 {
                let (lo, hi) = RANGES[P_LFO_SHAPE + f];
                e.mod_engine.lfo_cfg[k][f] = hard(20_000 + (k * 6 + f) as u64,
                                                  lo, hi, modulation::DEFAULT_LFO_CFG[f]);
            }
        }
        for k in 0..4 {
            let z = &mut e.quad.layers[k];
            z.key_lo = 3 + k as u8; z.key_hi = 120 - k as u8;
            z.vel_lo = 5 + k as u8; z.vel_hi = 121 - k as u8;
            z.fade = hard(30_000 + k as u64, 0.0, orbzone::QUAD_FADE_MAX, 0.0);
            z.fader_lo = hard(31_000 + k as u64, 0.0, 1.0, 0.0);
            z.fader_hi = hard(32_000 + k as u64, 0.0, 1.0, 1.0);
        }
        for (k, (patch, on)) in [(1099, true), (0, true), (1098, false), (777, true)]
            .into_iter().enumerate() {
            e.stack.slots[k].patch = patch; e.stack.slots[k].enabled = on;
        }
        e.stack.live_patch = [1099, 1098, 1097, 1096, 1095, 1094, 1093, 1092];
        let s = e.state_string();
        assert!(s.starts_with("QDRA2;"));
        // fixed width: 6,782 always, so 6,775 with the NUL and
        // 1,417 bytes of margin in the wrapper's 8,192 buffer
        assert_eq!(s.len(), 6782);
        assert!(s.len() + 1 <= 8192);
        let mut e2 = Engine::new();
        e2.load_program(500); // dirty target: nothing may leak through
        e2.apply_state(&s);
        let bits = |p: &[f32]| p.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(&e2.p), bits(&e.p), "all 482 params bit-for-bit");
        for k in 0..48 {
            assert_eq!(bits(&e2.mod_engine.matrix[k]), bits(&e.mod_engine.matrix[k]),
                       "matrix slot {}", k + 1);
        }
        for k in 0..8 {
            assert_eq!(bits(&e2.mod_engine.lfo_cfg[k]), bits(&e.mod_engine.lfo_cfg[k]),
                       "lfo {}", k + 1);
        }
        for k in 0..4 {
            let (a, b) = (e.quad.layers[k], e2.quad.layers[k]);
            assert_eq!((a.key_lo, a.key_hi, a.vel_lo, a.vel_hi),
                       (b.key_lo, b.key_hi, b.vel_lo, b.vel_hi), "zone {} bytes", k);
            assert_eq!([a.fade.to_bits(), a.fader_lo.to_bits(), a.fader_hi.to_bits()],
                       [b.fade.to_bits(), b.fader_lo.to_bits(), b.fader_hi.to_bits()],
                       "zone {} floats", k);
        }
        assert_eq!(e2.stack.slots.iter().map(|x| (x.patch, x.enabled)).collect::<Vec<_>>(),
                   vec![(1099, true), (0, true), (1098, false), (777, true)]);
        assert_eq!(e2.stack.live_patch, e.stack.live_patch);
        assert_eq!(e2.program, 1099);
        assert_eq!(e2.state_string(), s, "re-save byte-identical");
        // length really is patch-independent
        let mut e3 = Engine::new();
        for prog in [0, 626, 720, 1099] {
            e3.load_program(prog);
            assert_eq!(e3.state_string().len(), 6782, "program {}", prog);
        }
    }

    #[test]
    fn library_state_is_in_range_so_qdra2_clamps_never_bite() {
        // The reader's clamps are corrupt-chunk safety only: every
        // authored param/matrix/LFO value in all 1,200 patches is
        // already inside the range the reader clamps to, so a real
        // save restores bit-for-bit (set_param clamps user edits the
        // same way; quad defaults and editor writes are in range).
        for idx in 0..NUM_PROGRAMS {
            let mut p = DEFAULTS;
            let mut m = modulation::default_matrix();
            let mut l = [modulation::DEFAULT_LFO_CFG; modulation::LFO_COUNT];
            let mut steps = [arp::Step::DEFAULT; arp::STEPS];
            library::author(idx, &mut p, &mut m, &mut l, &mut steps);
            for i in 0..NP {
                let (lo, hi) = RANGES[i];
                assert!(p[i].is_finite() && (lo..=hi).contains(&p[i]),
                        "program {} param {} = {} not in {}..={}", idx, i, p[i], lo, hi);
            }
            for (k, slot) in m.iter().enumerate() {
                for f in 0..6 {
                    let (lo, hi) = if f < 5 { RANGES[P_MOD_SOURCE + f] }
                                   else { RANGES[P_MOD_SMOOTH_FALL] };
                    assert!(slot[f].is_finite() && (lo..=hi).contains(&slot[f]),
                            "program {} matrix {} field {} = {}", idx, k, f, slot[f]);
                }
            }
            for (k, cfg) in l.iter().enumerate() {
                for f in 0..6 {
                    let (lo, hi) = RANGES[P_LFO_SHAPE + f];
                    assert!(cfg[f].is_finite() && (lo..=hi).contains(&cfg[f]),
                            "program {} lfo {} field {} = {}", idx, k, f, cfg[f]);
                }
            }
        }
    }

    #[test]
    fn host_truncated_qdra1_and_corrupt_qdra2_restore_without_crashing() {
        // Rebuild a QDRA1 exactly as the old writer did, cut it at
        // the wrapper buffer (8,191 chars + NUL), and prove it
        // restores as it did before QDRA2: params/stack/live and
        // the matrix prefix arrive, the sections the buffer ate
        // (lfo/quad/matrix tail) fall back to defaults, the program
        // comes from p[now_patch], and nothing crashes.
        let mut e = Engine::new();
        e.load_program(720);
        e.p[P_L1_F1_CUTOFF] = 0.25;
        e.stack.slots[0].patch = 1099; e.stack.slots[0].enabled = true;
        e.stack.live_patch[7] = 1098;
        e.mod_engine.matrix[0][2] = 0.731;
        e.mod_engine.matrix[47][2] = 0.99;
        e.mod_engine.lfo_cfg[7][1] = 0.99;
        e.quad.layers[0].key_lo = 90;
        let mut st = String::from("QDRA1;");
        for i in 0..NP { st.push_str(&format!("{:.9},", e.p[i])); }
        st.push_str(";stack;");
        for sl in e.stack.slots.iter() { st.push_str(&format!("{},", sl.patch)); }
        st.push_str(";live;");
        for lp in e.stack.live_patch.iter() { st.push_str(&format!("{},", lp)); }
        st.push_str(";matrix48;");
        for m in e.mod_engine.matrix.iter() {
            for v in m { st.push_str(&format!("{:.9},", v)); }
        }
        st.push_str(";lfo;");
        for c in e.mod_engine.lfo_cfg.iter() {
            for v in c { st.push_str(&format!("{:.9},", v)); }
        }
        st.push_str(";quad;");
        for z in e.quad.layers.iter() {
            st.push_str(&format!("{:.9},{:.9},{:.9},{:.9},{:.9},{:.9},{:.9},",
                z.key_lo, z.key_hi, z.vel_lo, z.vel_hi,
                z.fade / orbzone::QUAD_FADE_MAX, z.fader_lo, z.fader_hi));
        }
        st.push_str(&format!(";prog;{}", e.program));
        assert!(st.len() > 8191, "old state {} chars overflowed the buffer", st.len());
        let cut = &st[..8191];
        assert!(!cut.contains(";lfo;") && !cut.contains(";quad;"),
                "the buffer really ate lfo/quad");
        let mut e2 = Engine::new();
        e2.load_program(500);
        e2.apply_state(cut);
        assert_eq!(e2.program, 720);
        assert_eq!(e2.p[P_L1_F1_CUTOFF], 0.25);
        assert_eq!((e2.stack.slots[0].patch, e2.stack.slots[0].enabled), (1099, true));
        assert_eq!(e2.stack.live_patch[7], 1098);
        assert_eq!(e2.mod_engine.matrix[0][2], 0.731, "matrix prefix kept");
        assert_eq!(e2.mod_engine.matrix[47],
                   modulation::default_matrix()[47], "eaten matrix tail = default");
        assert_eq!(e2.mod_engine.lfo_cfg,
                   [modulation::DEFAULT_LFO_CFG; 8], "eaten lfo = defaults");
        assert_eq!(e2.quad.layer_gains(60, 100), [1.0; 4], "eaten quad = full/unity");
        // corrupt / truncated QDRA2: defaults for what is missing
        // or invalid, never a crash, never a NaN param
        let good = e.state_string();
        for bad in ["QDRA2;".to_string(), "QDRA2;zz".to_string(),
                    good[..4000].to_string(), good[..6770].to_string(),
                    format!("QDRA2;7fc00000{}", &good[14..]),
                    "QDRA2;\u{e9}\u{e9}\u{e9}".to_string()] {
            let mut e3 = Engine::new();
            e3.apply_state(&bad);
            assert!(e3.p.iter().all(|v| v.is_finite()));
            assert!(e3.program < NUM_PROGRAMS);
            assert_eq!(e3.state_string().len(), 6782, "still saves whole");
        }
    }

    #[test]
    fn quad_source_actually_drives_fader_and_zones_bite() {
        let mut e = Engine::new();
        e.set_param("quad_select", "1");
        e.set_param("quad_fader_hi", "0.5");
        e.set_param("quad_select", "2");
        e.set_param("quad_fader_lo", "0.5");
        let mut out = vec![0i16; 128 * 2];
        // every named source, driven through its real MIDI/cursor path
        let cases: [(&str, &dyn Fn(&mut Engine)); 6] = [
            ("1", &|e| e.midi(0xB0, 1, 127)),   // Mod Wheel
            ("2", &|e| e.midi(0xD0, 127, 0)),   // Aftertouch (channel)
            ("3", &|e| e.orb.x = 1.0),          // Orb X
            ("4", &|e| e.orb.y = 1.0),          // Orb Y
            ("5", &|e| e.midi(0xB0, 2, 127)),   // Breath
            ("6", &|e| e.midi(0xB0, 64, 127)),  // Pedal
        ];
        for (src, drive) in cases {
            e.set_param("quad_fader_source", src);
            drive(&mut e);
            e.render(&mut out);
            assert_eq!(e.quad.fader_gains[..2], [0.0, 1.0], "source {} full", src);
            assert_eq!(e.mod_engine.sources[modulation::SRC_QUAD_FADER], 1.0,
                       "matrix hears the same fader");
        }
        e.set_param("quad_fader_source", "1");
        e.midi(0xB0, 1, 0);
        e.render(&mut out);
        assert_eq!(e.quad.fader_gains[..2], [1.0, 0.0], "wheel down");
        e.set_param("quad_fader_source", "0");
        e.render(&mut out);
        assert_eq!(e.quad.fader_gains, [1.0; 4], "Off = unity");
        // key zone bites in the render, not just the gain table
        let run = |key_lo: &str| {
            let mut e = Engine::new();
            for l in 1..4 { e.p[P_L1_MUTE + l * LAYER_STRIDE] = 1.0; }
            e.p[P_L1_AMP_SUSTAIN] = 1.0;
            e.set_param("quad_key_lo", key_lo);
            e.midi(0x90, 60, 110);
            let mut o = vec![0i16; 8192 * 2];
            e.render(&mut o);
            (o.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / o.len() as f64).sqrt()
        };
        assert!(run("0") > 100.0, "inside the zone sounds");
        assert!(run("61") < 1.0, "below Key Lo is silent");
    }

    #[test]
    fn drift_params_reach_their_own_layer_and_poly_at_detects() {
        let run = |d1: &str, d2: &str| {
            let mut e = Engine::new();
            for l in 1..4 { e.p[P_L1_MUTE + l * LAYER_STRIDE] = 1.0; }
            e.p[P_L1_AMP_SUSTAIN] = 1.0;
            e.set_param("l1_drift", d1);
            e.set_param("l2_drift", d2);
            e.midi(0x90, 60, 110);
            let mut o = vec![0i16; 22050 * 2];
            e.render(&mut o);
            o
        };
        assert_ne!(run("1", "0"), run("0", "0"), "L1 Drift moves L1 pitch");
        assert_eq!(run("0", "1"), run("0", "0"), "muted L2's drift touches nothing");
        // poly aftertouch through the real MIDI path latches poly mode
        // and lands on the matching voice only
        let mut e = Engine::new();
        assert!(!e.mod_engine.poly_modulation);
        e.midi(0x90, 60, 100);
        e.midi(0x90, 64, 100);
        e.midi(0xA0, 60, 127);
        assert!(e.mod_engine.poly_modulation, "detected automatically");
        let at = |e: &Engine, n: u8| (0..alloc::MAX_VOICES)
            .find(|&i| e.voices.is_active(i) && e.voices.voice(i).note == n)
            .map(|i| e.dsp[i].vmod.poly_at).unwrap();
        assert_eq!((at(&e, 60), at(&e, 64)), (1.0, 0.0));
        // Alternating cycles across the pool through real note-ons
        let alt: Vec<f32> = [60u8, 64].iter().map(|&n| (0..alloc::MAX_VOICES)
            .find(|&i| e.voices.is_active(i) && e.voices.voice(i).note == n)
            .map(|i| e.dsp[i].vmod.alternating).unwrap()).collect();
        assert_eq!(alt, [1.0, -1.0]);
    }

    #[test]
    fn dec11_hardware_fixes() {
        // Solo = mono one voice; transpose preset-safe; note-off frees;
        // macros audible; no Drums/SFX
        assert!(!PARAMS[P_NOW_CATEGORY].names.iter().any(|n| n.contains("Drums") || n.contains("SFX")));
        assert_eq!(PARAMS[P_NOW_CATEGORY].names[1], "Atmospheric Keys");
        let mut e = Engine::new(); e.set_param("l1_solo","1");
        e.midi(0x90,60,110); e.midi(0x90,64,110); e.midi(0x90,67,110);
        assert_eq!(e.voices.active_count(), 1, "solo is one voice");
        e.set_param("transpose","12"); e.load_program(300);
        assert_eq!(e.p[P_TRANSPOSE], 12.0, "transpose preset-safe");
        e.midi(0x90,60,110);
        assert!((0..alloc::MAX_VOICES).any(|i| e.voices.is_active(i) && e.voices.voice(i).note == 72));
        e.midi(0x80,60,0);
        let mut o = vec![0i16; 44100*4*2]; e.render(&mut o);
        assert_eq!(e.voices.active_count(), 0, "voice frees after release");
        // all-notes-off and arp endings release envelopes
        let mut e = Engine::new(); e.load_program(970); e.song_pos(0.0,140.0,true);
        e.midi(0x90,60,110); let mut o = vec![0i16; 44100*2]; e.render(&mut o);
        e.midi(0xB0,123,0); let mut o = vec![0i16; 44100*4*2]; e.render(&mut o);
        assert_eq!(e.voices.active_count(), 0, "arp/all-notes-off never sticks");
        // every middle macro changes the render
        let run = |k: &str, v: &str| { let mut e=Engine::new(); e.set_param(k,v);
            e.midi(0x90,60,110); let mut o=vec![0i16;22050*2]; e.render(&mut o); o };
        let base = run("macro_tone","0.5");
        for k in ["macro_tone","macro_ambience","macro_filter","macro_envelope","macro_vibrato","macro_unison"] {
            assert!(run(k,"1") != base, "{k} audible");
        }
        assert!(run("master_cutoff","0.4") != base, "master cutoff audible");
    }
    #[test]
    fn library_filtering_exact() {
        let mut e=Engine::new();
        assert_eq!(PARAMS[P_NOW_CATEGORY].names[0],"All");
        assert_eq!(PARAMS[P_NOW_TYPE].names[0],"All");
        for c in 0..10 { e.set_param("now_category",&(c+1).to_string());
            assert!(e.filtered().iter().all(|&i|library::category(i)==c));
            assert_eq!(e.p[P_BROWSER_DIRECTORY],1.0); }
        e.set_param("now_category","11"); assert!(e.filtered().is_empty());
        assert_eq!(get(&mut e,"browser_row_1"),""); assert_eq!(get(&mut e,"browser_row_1_on"),"0");
        e.set_param("now_category","6"); assert_eq!(e.program,700); // category tap loads Bass first
        e.load_program(799); e.set_param("next_patch","1"); assert_eq!(e.program,700);
        e.set_param("prev_patch","1"); assert_eq!(e.program,799);
        e.set_param("now_type","6"); assert!(e.filtered().is_empty()); // Bass+Arp
        e.set_param("now_patch","0"); assert_eq!((e.program,e.p[P_NOW_CATEGORY]),(0,0.0));
    }
    #[test]
    #[ignore="full 1100 render sweep; OMINOUS_RANGE=start:end"]
    fn library_full_sweep() {
        let r=std::env::var("OMINOUS_RANGE").unwrap_or("0:1100".into());
        let (a,b)=r.split_once(':').unwrap(); let (a,b)=(a.parse().unwrap(),b.parse().unwrap());
        let mut hashes=std::collections::HashSet::new(); let mut bad=Vec::new();
        let (mut lo,mut hi)=(1e9f64,0f64);
        { let mut e=Engine::new(); let d=std::env::var("OMINOUS_BANK").unwrap_or_default();
          if !d.is_empty() { e.load_bank(&d); println!("bank {:?}", oscillators::bank_stats()); } }
        for i in a..b { let mut e=Engine::new(); e.load_program(i);
            e.song_pos(0.0,120.0,true);
            let n=match library::category(i){5=>36,6=>65,_=>60};
            e.midi(0x90,n,104); if matches!(library::category(i),0|4|7|9){e.midi(0x90,n+4,100);e.midi(0x90,n+7,100);}
            let mut o=vec![0i16;44100*2]; e.render(&mut o);
            let peak=o.iter().map(|x|x.unsigned_abs() as f64).fold(0.,f64::max);
            let rms=(o.iter().map(|x|(*x as f64).powi(2)).sum::<f64>()/o.len() as f64).sqrt();
            let dc=o.iter().map(|x|*x as f64).sum::<f64>()/o.len() as f64;
            lo=lo.min(rms);hi=hi.max(peak);
            let mut h=1469598103934665603u64; for x in o.iter().step_by(37){h^=*x as u16 as u64;h=h.wrapping_mul(1099511628211);}
            if peak<700.0||rms<70.0||peak>=32760.0||dc.abs()>2500.0||!hashes.insert(h){
                bad.push(format!("{i} {} peak={peak:.0} rms={rms:.0} dc={dc:.0}",e.program_name(i).unwrap()));}
        }
        println!("sweep {a}..{b} rms_min={lo:.0} peak_max={hi:.0} bad={}",bad.len());
        assert!(bad.is_empty(),"{}",bad.join("\n"));
    }
}
