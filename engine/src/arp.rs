//! Arpeggiator — Phase 1 subsystem (params 464..=474).
//!
//! 32 steps, host-tempo locked. The engine feeds the host song position
//! (`ppq`, in beats) and tempo (`bpm`) through the frozen
//! [`Arp::process_block`] signature; events are emitted as [`ArpEvent`]s
//! and the ENGINE routes them into the shared instance voice allocator
//! (see lib.rs render loop) — this module never allocates voices itself
//! and never bypasses the allocator.
//!
//! ## Step table = patch state, edited through the Step Select params
//!
//! The full 32-step table lives in [`Arp::steps`]. The surface exposes a
//! one-step editor (Step Select / Step Vel / Step Len / Step Transpose /
//! Step Tie, params 470..=474). Settle-law discipline (family law: one
//! detent = one step): the editor is applied by *change*, never by
//! level —
//!
//! * the first observed editor tuple is adopted as the baseline and
//!   writes nothing (so the surface defaults can never stomp step 1);
//! * moving Step Select alone writes nothing — it only re-baselines
//!   (the editor still shows the previous step's values at that moment);
//! * when an editor value actually changes while a step is selected,
//!   exactly that settled value is written into the selected step, once.
//!
//! ## Timing
//!
//! Steps sit on a beat grid anchored at beat 0: step `n` starts at
//! `n * step_beats + swing_offset(n)`, where `step_beats` comes from the
//! Rate division and the swing offset applies to odd steps only:
//! `offset = (swing - 0.5) * step_beats` (swing 0.5 = straight, 1.0 =
//! odd steps delayed by half a step). Events are block-quantised: an
//! event due at beat `b` is emitted by the first block whose end beat
//! is >= `b`. Note-off time = step start + `step_beats * length *
//! (gate * 2)` (Gate 0.5 = neutral, so length is the plain fraction of
//! the step at the default). A step with velocity 0 is a rest. A tied
//! step produces no new attack: the sounding note's off is extended to
//! the end of the tied step (ties chain). When the transport is not
//! playing the arp is silent and any sounding note is released.
//!
//! ## Modes (surface names, params_gen NAMES_13)
//!
//! 0 Up, 1 Down, 2 Up Down (ping-pong over the octave-expanded set,
//! endpoints not repeated), 3 Random (deterministic splitmix64 stream
//! owned by the arp; same held set + same step count = same pattern),
//! 4 As Played (held order), 5 Chord (every held note, every step),
//! 6 Strum (played order, gate halved), 7 Echo (Up with the velocity
//! decaying x0.8 per pass through the note set). Octaves (1..=4) expand
//! the note set by +12 semitones per extra octave before the mode
//! walks it. Per-step transposition is added last and the result is
//! clamped to 0..=127.

use crate::params_gen::{
    NP, P_ARP_GATE, P_ARP_MODE, P_ARP_OCTAVES, P_ARP_ON, P_ARP_RATE, P_ARP_STEP_LEN,
    P_ARP_STEP_SELECT, P_ARP_STEP_TIE, P_ARP_STEP_TRANSPOSE, P_ARP_STEP_VEL, P_ARP_SWING,
};

pub const STEPS: usize = 32;

/// Sample rate the engine renders at (lib.rs `SAMPLE_RATE`); the frozen
/// arp signature carries no sample-rate argument.
const SR: f64 = 44100.0;
const EPS: f64 = 1e-9;

#[derive(Copy, Clone, Debug)]
pub struct Step {
    pub velocity: f32, // 0..1
    pub length: f32,   // 0..1 of the step
    pub transpose: i8, // semitones
    pub tie: bool,
}

impl Step {
    pub const DEFAULT: Step = Step { velocity: 0.8, length: 0.8, transpose: 0, tie: false };
}

/// A note event the arp asks the engine to sound/release this block.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ArpEvent {
    NoteOn { note: u8, velocity: u8 },
    NoteOff { note: u8 },
}

/// Beats per step for the 13 surface rates
/// (Free, 1/1, 1/2, 1/2T, 1/4, 1/4T, 1/8, 1/8T, 1/16, 1/16T, 1/32, 3/16, 3/8).
/// "Free" has no host division to lock to; it falls back to 1/8 against
/// the host tempo so the arp still runs in time.
pub fn rate_beats(rate: usize) -> f64 {
    match rate {
        1 => 4.0,
        2 => 2.0,
        3 => 4.0 / 3.0,
        4 => 1.0,
        5 => 2.0 / 3.0,
        6 => 0.5,
        7 => 1.0 / 3.0,
        8 => 0.25,
        9 => 1.0 / 6.0,
        10 => 0.125,
        11 => 0.75,
        12 => 1.5,
        _ => 0.5, // 0 = Free (+ out-of-range guard)
    }
}

pub struct Arp {
    pub steps: [Step; STEPS],
    pub held: [u8; 32], // held notes, as-played order
    pub held_count: usize,
    pub current_step: usize,
    pub step_phase: f64, // beats within the current step
    // --- private sequencer state ---
    running: bool,
    was_playing: bool,
    had_notes: bool,
    /// absolute grid index of the next step to fire
    next_step: u64,
    /// beat at which `next_step` fires (swing included)
    next_on_beat: f64,
    /// free-running beat clock used when the host gives no position
    clock: f64,
    sounding: Option<u8>,
    /// all pitches of the current chord-mode strike (release set)
    chord: [u8; 32],
    chord_count: usize,
    off_beat: f64,
    /// position inside the mode's note sequence
    seq_pos: usize,
    seq_dir: i32,
    /// passes completed through the note set (Echo velocity decay)
    seq_pass: u32,
    rng: u64,
    // --- step-editor settle state ---
    edit_sel: usize,
    edit_base: Option<(f32, f32, i32, bool)>,
}

impl Arp {
    pub fn new() -> Arp {
        Arp {
            steps: [Step::DEFAULT; STEPS],
            held: [0; 32],
            held_count: 0,
            current_step: 0,
            step_phase: 0.0,
            running: false,
            was_playing: false,
            had_notes: false,
            next_step: 0,
            next_on_beat: 0.0,
            clock: 0.0,
            sounding: None,
            chord: [0; 32],
            chord_count: 0,
            off_beat: 0.0,
            seq_pos: 0,
            seq_dir: 1,
            seq_pass: 0,
            rng: 0xA27A_0001,
            edit_sel: 0,
            edit_base: None,
        }
    }

    pub fn note_on(&mut self, note: u8) {
        if self.held_count < 32 && !self.held[..self.held_count].contains(&note) {
            self.held[self.held_count] = note;
            self.held_count += 1;
        }
    }

    pub fn note_off(&mut self, note: u8) {
        if let Some(pos) = self.held[..self.held_count].iter().position(|&n| n == note) {
            self.held.copy_within(pos + 1..self.held_count, pos);
            self.held_count -= 1;
        }
    }

    pub fn all_notes_off(&mut self) {
        self.held_count = 0;
    }

    /// The note the arp is currently sounding (diagnostic hook).
    pub fn sounding(&self) -> Option<u8> {
        self.sounding
    }

    fn editor_tuple(params: &[f32; NP]) -> (usize, (f32, f32, i32, bool)) {
        let sel = (params[P_ARP_STEP_SELECT] as i32 - 1).clamp(0, STEPS as i32 - 1) as usize;
        let t = (
            params[P_ARP_STEP_VEL].clamp(0.0, 1.0),
            params[P_ARP_STEP_LEN].clamp(0.0, 1.0),
            (params[P_ARP_STEP_TRANSPOSE] as i32).clamp(-12, 12),
            params[P_ARP_STEP_TIE] > 0.5,
        );
        (sel, t)
    }

    /// Settle-law step-editor sync (see module docs). Public so the
    /// editor behaviour can be proven without the transport.
    pub fn sync_editor(&mut self, params: &[f32; NP]) {
        let (sel, t) = Self::editor_tuple(params);
        match self.edit_base {
            None => {
                self.edit_sel = sel;
                self.edit_base = Some(t);
            }
            Some(_) if sel != self.edit_sel => {
                // selection moved: re-baseline only, never write the
                // stale editor values into the newly selected step
                self.edit_sel = sel;
                self.edit_base = Some(t);
            }
            Some(base) if t != base => {
                // per-field settle: only the values that actually
                // changed are written — the editor's other fields
                // still show the previous step's values and must not
                // stomp this step with them
                let s = &mut self.steps[sel];
                if t.0 != base.0 {
                    s.velocity = t.0;
                }
                if t.1 != base.1 {
                    s.length = t.1;
                }
                if t.2 != base.2 {
                    s.transpose = t.2 as i8;
                }
                if t.3 != base.3 {
                    s.tie = t.3;
                }
                self.edit_base = Some(t);
            }
            _ => {}
        }
    }

    fn step_start(&self, n: u64, step_beats: f64, swing: f32) -> f64 {
        let odd = n % 2 == 1;
        let off = if odd { (swing as f64 - 0.5) * step_beats } else { 0.0 };
        n as f64 * step_beats + off
    }

    /// The mode's note sequence (before per-step transposition), with
    /// the octave range already expanded.
    fn sequence(&self, mode: usize, octaves: usize) -> Vec<u8> {
        let held = &self.held[..self.held_count];
        let mut sorted = held.to_vec();
        sorted.sort_unstable();
        let expand = |base: &[u8], descending: bool| -> Vec<u8> {
            let mut v = Vec::new();
            if descending {
                for o in (0..octaves).rev() {
                    for &n in base.iter().rev() {
                        let m = n as i32 + 12 * o as i32;
                        if m <= 127 {
                            v.push(m as u8);
                        }
                    }
                }
            } else {
                for o in 0..octaves {
                    for &n in base {
                        let m = n as i32 + 12 * o as i32;
                        if m <= 127 {
                            v.push(m as u8);
                        }
                    }
                }
            }
            v
        };
        match mode {
            1 => expand(&sorted, true),   // Down
            4 | 6 => expand(held, false), // As Played / Strum
            _ => expand(&sorted, false),  // Up / UpDown / Random / Echo
        }
    }

    fn next_rand(&mut self) -> u64 {
        self.rng = self.rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Pick the note for one firing step and advance the sequence.
    fn pick_note(&mut self, mode: usize, octaves: usize) -> Option<u8> {
        if self.held_count == 0 {
            return None;
        }
        let seq = self.sequence(mode, octaves);
        if seq.is_empty() {
            return None;
        }
        if mode == 3 {
            // Random: uniform pick from the octave-expanded set
            let i = (self.next_rand() % seq.len() as u64) as usize;
            return Some(seq[i]);
        }
        if mode == 2 {
            // Up Down: ping-pong, endpoints fire once per pass
            let pos = self.seq_pos.min(seq.len() - 1);
            let note = seq[pos];
            if seq.len() > 1 {
                let next = pos as i32 + self.seq_dir;
                if next < 0 || next >= seq.len() as i32 {
                    self.seq_dir = -self.seq_dir;
                    self.seq_pos =
                        (pos as i32 + self.seq_dir).clamp(0, seq.len() as i32 - 1) as usize;
                } else {
                    self.seq_pos = next as usize;
                }
            }
            return Some(note);
        }
        let pos = self.seq_pos % seq.len();
        let note = seq[pos];
        self.seq_pos += 1;
        if self.seq_pos >= seq.len() {
            self.seq_pos = 0;
            self.seq_pass = self.seq_pass.wrapping_add(1);
        }
        Some(note)
    }

    fn fire_step(
        &mut self,
        at_beat: f64,
        step_beats: f64,
        gate: f32,
        mode: usize,
        octaves: usize,
        events: &mut Vec<ArpEvent>,
    ) {
        let step = self.steps[self.current_step % STEPS];
        if step.tie {
            // no new attack: extend the sounding note to this step's end
            if self.sounding.is_some() {
                self.off_beat = at_beat + step_beats;
            }
            return;
        }
        if step.velocity <= 0.001 {
            return; // rest step: no attack, sequence does not advance
        }
        if mode == 5 {
            // Chord: every held note attacks together; the whole
            // strike set is tracked so the scheduled release (and any
            // stop) releases every pitch, not just one.
            self.release_sounding(events);
            let vel = ((step.velocity * 127.0).round() as i32).clamp(1, 127) as u8;
            self.chord_count = 0;
            for i in 0..self.held_count {
                let n = (self.held[i] as i32 + step.transpose as i32).clamp(0, 127) as u8;
                events.push(ArpEvent::NoteOn { note: n, velocity: vel });
                self.chord[self.chord_count] = n;
                self.chord_count += 1;
                self.sounding = Some(n);
            }
            self.off_beat = at_beat + self.note_duration(step_beats, gate, step.length, mode);
            return;
        }
        if let Some(base) = self.pick_note(mode, octaves) {
            self.release_sounding(events);
            let note = (base as i32 + step.transpose as i32).clamp(0, 127) as u8;
            let mut vel = step.velocity;
            if mode == 7 {
                vel *= 0.8f32.powi(self.seq_pass.min(8) as i32);
            }
            let vel = ((vel * 127.0).round() as i32).clamp(1, 127) as u8;
            events.push(ArpEvent::NoteOn { note, velocity: vel });
            self.sounding = Some(note);
            self.off_beat = at_beat + self.note_duration(step_beats, gate, step.length, mode);
        }
    }

    fn note_duration(&self, step_beats: f64, gate: f32, length: f32, mode: usize) -> f64 {
        let mut frac = length as f64 * (gate as f64 * 2.0);
        if mode == 6 {
            frac *= 0.5; // Strum: clipped gates
        }
        (step_beats * frac).max(step_beats * 0.02)
    }

    fn release_sounding(&mut self, events: &mut Vec<ArpEvent>) {
        if self.chord_count > 0 {
            for i in 0..self.chord_count {
                events.push(ArpEvent::NoteOff { note: self.chord[i] });
            }
            self.chord_count = 0;
            self.sounding = None;
        } else if let Some(n) = self.sounding.take() {
            events.push(ArpEvent::NoteOff { note: n });
        }
    }

    /// Per block: advance against the host song position and push any
    /// due events into `events` (cleared by the caller each block).
    /// Returns false when the arp is off (engine passes notes through).
    pub fn process_block(
        &mut self,
        params: &[f32; NP],
        ppq: f64,
        bpm: f32,
        playing: bool,
        frames: usize,
        events: &mut Vec<ArpEvent>,
    ) -> bool {
        self.sync_editor(params);
        if params[P_ARP_ON] < 0.5 {
            self.release_sounding(events);
            self.running = false;
            self.was_playing = playing;
            return false;
        }
        if !playing {
            // transport stopped: the arp is host-locked, so it stops
            self.release_sounding(events);
            self.running = false;
            self.was_playing = false;
            self.had_notes = self.held_count > 0;
            return true;
        }
        if self.held_count == 0 {
            self.release_sounding(events);
            self.running = false;
            self.was_playing = playing;
            self.had_notes = false;
            return true;
        }

        let bpm = if bpm > 0.0 { bpm as f64 } else { 120.0 };
        let block_beats = frames as f64 / SR * (bpm / 60.0);
        let block_start = if ppq >= 0.0 { ppq } else { self.clock };
        let block_end = block_start + block_beats;
        self.clock = block_end;

        let mode = (params[P_ARP_MODE] as usize).min(7);
        let rate = params[P_ARP_RATE] as usize;
        let step_beats = rate_beats(rate);
        let octaves = (params[P_ARP_OCTAVES] as usize).clamp(1, 4);
        let swing = params[P_ARP_SWING].clamp(0.0, 1.0);
        let gate = params[P_ARP_GATE].clamp(0.0, 1.0);

        // (re)start: fresh notes or a fresh transport start fires the
        // current grid step immediately, then follows the grid
        if !self.running || !self.had_notes || !self.was_playing {
            self.seq_pos = 0;
            self.seq_dir = 1;
            self.seq_pass = 0;
            let idx = (block_start / step_beats).floor().max(0.0) as u64;
            self.next_step = idx;
            self.current_step = (idx % STEPS as u64) as usize;
            self.fire_step(block_start, step_beats, gate, mode, octaves, events);
            self.next_step = idx + 1;
            self.next_on_beat = self.step_start(self.next_step, step_beats, swing);
            self.running = true;
        }
        self.had_notes = true;
        self.was_playing = true;

        // advance: offs and step starts in beat order, up to block end.
        // A note whose off falls before the next step start is still
        // held to that start when the next step is tied — the tie is
        // what decides whether it releases at all.
        loop {
            let off_due = self.sounding.is_some() && self.off_beat <= block_end + EPS;
            let on_due = self.next_on_beat <= block_end + EPS;
            if !off_due && !on_due {
                break;
            }
            let next_tied = self.steps[(self.next_step % STEPS as u64) as usize].tie;
            let hold_for_tie = next_tied
                && self.sounding.is_some()
                && self.off_beat <= self.next_on_beat + EPS;
            if off_due && !hold_for_tie && (!on_due || self.off_beat <= self.next_on_beat + EPS) {
                self.release_sounding(events);
            } else {
                let at = self.next_on_beat;
                self.current_step = (self.next_step % STEPS as u64) as usize;
                self.fire_step(at, step_beats, gate, mode, octaves, events);
                self.next_step += 1;
                self.next_on_beat = self.step_start(self.next_step, step_beats, swing);
            }
        }

        // phase within the current step, for the face/diagnostics
        let cur_start = self.step_start(self.next_step.saturating_sub(1), step_beats, swing);
        self.step_phase = (block_end - cur_start).clamp(0.0, step_beats);
        true
    }
}

impl Default for Arp {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params_gen::DEFAULTS;

    /// frames per block in the harness
    const FRAMES: usize = 128;

    fn params() -> [f32; NP] {
        let mut p = DEFAULTS;
        p[P_ARP_ON] = 1.0;
        p[P_ARP_MODE] = 0.0; // Up
        p[P_ARP_RATE] = 6.0; // 1/8 = 0.5 beats
        p[P_ARP_OCTAVES] = 1.0;
        p[P_ARP_SWING] = 0.5; // straight
        p[P_ARP_GATE] = 0.5; // neutral
        p
    }

    /// Run the arp at 120 bpm; returns (block, event) pairs.
    fn run(arp: &mut Arp, p: &[f32; NP], blocks: usize) -> Vec<(usize, ArpEvent)> {
        let mut out = Vec::new();
        let mut ppq = 0.0f64;
        let beats_per_block = FRAMES as f64 / SR * 2.0; // 120 bpm
        for b in 0..blocks {
            let mut ev = Vec::new();
            arp.process_block(p, ppq, 120.0, true, FRAMES, &mut ev);
            for e in ev {
                out.push((b, e));
            }
            ppq += beats_per_block;
        }
        out
    }

    /// Block in which an event due at `beat` is emitted: the first
    /// block whose END beat reaches it (block 0 also carries the
    /// immediate first step at beat 0).
    fn blk_of(beat: f64) -> usize {
        if beat <= 0.0 {
            return 0;
        }
        let bpb = FRAMES as f64 / SR * 2.0;
        (beat / bpb).ceil() as usize - 1
    }

    fn ons(evs: &[(usize, ArpEvent)]) -> Vec<(usize, u8, u8)> {
        evs.iter()
            .filter_map(|&(b, e)| match e {
                ArpEvent::NoteOn { note, velocity } => Some((b, note, velocity)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn step_timing_exact_against_ppq() {
        // 1/8 at 120bpm: a step every 0.5 beats
        let p = params();
        let mut arp = Arp::new();
        arp.note_on(60);
        arp.note_on(64);
        arp.note_on(67);
        let evs = run(&mut arp, &p, 400);
        let notes = ons(&evs);
        for (k, &(blk, note, vel)) in notes.iter().take(6).enumerate() {
            let expect = blk_of(k as f64 * 0.5);
            assert_eq!(blk, expect, "step {} fired in block {}, expected {}", k, blk, expect);
            assert_eq!(note, [60, 64, 67][k % 3], "up mode order");
            assert_eq!(vel, 102, "default step vel 0.8 * 127");
        }
    }

    #[test]
    fn swing_delays_odd_steps_by_half_step() {
        let mut p = params();
        p[P_ARP_SWING] = 1.0; // odd steps +0.5 * step_beats = +0.25 beats
        let mut arp = Arp::new();
        arp.note_on(60);
        arp.note_on(64);
        let evs = run(&mut arp, &p, 400);
        let notes = ons(&evs);
        // step starts: 0, 0.75, 1.0, 1.75, 2.0, 2.75
        let starts = [0.0, 0.75, 1.0, 1.75, 2.0, 2.75];
        for (k, &(blk, _, _)) in notes.iter().take(6).enumerate() {
            assert_eq!(blk, blk_of(starts[k]), "swung step {}", k);
        }
    }

    #[test]
    fn gate_and_length_schedule_the_off() {
        // step length 0.2, gate neutral: off 0.1 beats after the on
        let p = params();
        let mut arp = Arp::new();
        arp.steps[0].length = 0.2;
        arp.note_on(60);
        let evs = run(&mut arp, &p, 100);
        let off_block = evs
            .iter()
            .find_map(|&(b, e)| match e {
                ArpEvent::NoteOff { note: 60 } => Some(b),
                _ => None,
            })
            .expect("note off emitted");
        assert_eq!(off_block, blk_of(0.1), "off after 0.2 * 0.5 beats");
    }

    #[test]
    fn tie_extends_without_retrigger() {
        let p = params();
        let mut arp = Arp::new();
        arp.steps[1].tie = true;
        arp.note_on(60);
        arp.note_on(64);
        let evs = run(&mut arp, &p, 300);
        let notes = ons(&evs);
        // step0: 60 on; step1 tied (no attack, 60 held through it);
        // step2: 64 on
        assert_eq!(notes[0].1, 60);
        assert_eq!(notes[1].1, 64);
        // the off for 60 lands at the end of the tied step (beat 1.0),
        // not at its natural 0.4
        let first_off = evs
            .iter()
            .find_map(|&(b, e)| match e {
                ArpEvent::NoteOff { .. } => Some(b),
                _ => None,
            })
            .unwrap();
        assert_eq!(first_off, blk_of(1.0));
    }

    #[test]
    fn modes_walk_the_held_set() {
        // Down
        let mut p = params();
        p[P_ARP_MODE] = 1.0;
        let mut arp = Arp::new();
        for n in [60, 64, 67] {
            arp.note_on(n);
        }
        let notes = ons(&run(&mut arp, &p, 300));
        assert_eq!(&notes.iter().map(|x| x.1).collect::<Vec<_>>()[..3], &[67, 64, 60]);
        // As Played keeps entry order
        p[P_ARP_MODE] = 4.0;
        let mut arp = Arp::new();
        for n in [67, 60, 64] {
            arp.note_on(n);
        }
        let notes = ons(&run(&mut arp, &p, 300));
        assert_eq!(&notes.iter().map(|x| x.1).collect::<Vec<_>>()[..3], &[67, 60, 64]);
        // Up Down ping-pongs without repeating endpoints
        p[P_ARP_MODE] = 2.0;
        let mut arp = Arp::new();
        for n in [60, 64, 67] {
            arp.note_on(n);
        }
        let notes = ons(&run(&mut arp, &p, 500));
        assert_eq!(&notes.iter().map(|x| x.1).collect::<Vec<_>>()[..5], &[60, 64, 67, 64, 60]);
        // Random: every attack is a held note, and it is deterministic
        p[P_ARP_MODE] = 3.0;
        let mut a1 = Arp::new();
        let mut a2 = Arp::new();
        for n in [60, 64, 67] {
            a1.note_on(n);
            a2.note_on(n);
        }
        let n1 = ons(&run(&mut a1, &p, 500));
        let n2 = ons(&run(&mut a2, &p, 500));
        assert!(n1.iter().all(|x| [60, 64, 67].contains(&x.1)));
        assert_eq!(n1, n2, "random mode is a deterministic stream");
        // Octaves expand upward
        p[P_ARP_MODE] = 0.0;
        p[P_ARP_OCTAVES] = 2.0;
        let mut arp = Arp::new();
        arp.note_on(60);
        let notes = ons(&run(&mut arp, &p, 300));
        assert_eq!(&notes.iter().map(|x| x.1).collect::<Vec<_>>()[..2], &[60, 72]);
    }

    #[test]
    fn step_transpose_and_rest() {
        let p = params();
        let mut arp = Arp::new();
        arp.steps[0].transpose = 12;
        arp.steps[1].velocity = 0.0; // rest
        arp.note_on(60);
        let notes = ons(&run(&mut arp, &p, 300));
        assert_eq!(notes[0].1, 72, "transpose applied");
        // step1 is a rest, so the second attack is step2's note at beat 1.0
        assert_eq!(notes[1].0, blk_of(1.0));
    }

    #[test]
    fn editor_settle_law_one_detent_one_write() {
        let mut p = params();
        let mut arp = Arp::new();
        arp.sync_editor(&p); // baseline adoption writes nothing
        assert_eq!(arp.steps[0].velocity, Step::DEFAULT.velocity);
        assert_eq!(arp.steps[0].length, Step::DEFAULT.length);
        p[crate::params_gen::P_ARP_STEP_VEL] = 0.3;
        arp.sync_editor(&p); // settled change writes exactly that value
        assert_eq!(arp.steps[0].velocity, 0.3);
        arp.sync_editor(&p); // no change -> no rewrite
        assert_eq!(arp.steps[0].velocity, 0.3);
        // moving the selection alone must not copy step 1's editor
        // values into step 2
        p[crate::params_gen::P_ARP_STEP_SELECT] = 2.0;
        arp.sync_editor(&p);
        assert_eq!(arp.steps[1].velocity, Step::DEFAULT.velocity);
        // an edit now lands on step 2 only
        p[crate::params_gen::P_ARP_STEP_TRANSPOSE] = 5.0;
        arp.sync_editor(&p);
        assert_eq!(arp.steps[1].transpose, 5);
        assert_eq!(arp.steps[0].transpose, 0);
    }

    #[test]
    fn chord_mode_releases_every_pitch() {
        let mut p = params();
        p[P_ARP_MODE] = 5.0; // Chord
        let mut arp = Arp::new();
        for n in [60, 64, 67] {
            arp.note_on(n);
        }
        let mut ev = Vec::new();
        arp.process_block(&p, 0.0, 120.0, true, FRAMES, &mut ev);
        let struck: Vec<u8> = ev
            .iter()
            .filter_map(|e| match e {
                ArpEvent::NoteOn { note, .. } => Some(*note),
                _ => None,
            })
            .collect();
        assert_eq!(struck, vec![60, 64, 67]);
        ev.clear();
        arp.process_block(&p, 0.01, 120.0, false, FRAMES, &mut ev);
        let mut released: Vec<u8> = ev
            .iter()
            .filter_map(|e| match e {
                ArpEvent::NoteOff { note } => Some(*note),
                _ => None,
            })
            .collect();
        released.sort_unstable();
        assert_eq!(released, vec![60, 64, 67], "no chord pitch left hanging");
    }

    #[test]
    fn off_and_transport_stop_release() {
        let mut p = params();
        let mut arp = Arp::new();
        arp.note_on(60);
        let mut ev = Vec::new();
        assert!(arp.process_block(&p, 0.0, 120.0, true, FRAMES, &mut ev));
        assert_eq!(arp.sounding(), Some(60));
        ev.clear();
        arp.process_block(&p, 0.01, 120.0, false, FRAMES, &mut ev);
        assert!(ev.iter().any(|e| matches!(e, ArpEvent::NoteOff { note: 60 })));
        assert_eq!(arp.sounding(), None);
        p[P_ARP_ON] = 0.0;
        ev.clear();
        assert!(!arp.process_block(&p, 0.0, 120.0, true, FRAMES, &mut ev));
    }
}
