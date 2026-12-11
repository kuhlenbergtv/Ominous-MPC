//! Instance-level allocators — REAL enforced architecture (Phase 0 verdicts).
//!
//! Two allocators, both instance-wide (PHASE0.md §§2–3):
//!
//! * [`VoiceAllocator`] — 32 voices PER INSTANCE hard cap. Stack overlaps
//!   (two stack patches sounding the same note in a fade zone) draw from
//!   the same pool: a voice is a (note, stack-slot) sounding path, and the
//!   pool never exceeds 32 no matter how the request arrives. Voices that
//!   sound any granular layer are capped at [`GRANULAR_VOICE_CAP`] (8)
//!   structurally. Steal policy: a released voice first (quietest claim on
//!   the pool), then the oldest held voice; for the granular cap, the
//!   oldest granular voice.
//! * [`GrainAllocator`] — [`GRAIN_BUDGET`] (512) concurrent grains
//!   patch-wide. Density scaling: grains per voice =
//!   min(density ask, budget / sounding granular voices). The design's
//!   64 grains/voice is reachable with one granular layer at 8 voices
//!   (8 × 64 = 512 exactly).

pub const MAX_VOICES: usize = 32;
pub const GRANULAR_VOICE_CAP: usize = 8;
pub const GRAIN_BUDGET: u32 = 512;
pub const MAX_GRAINS_PER_VOICE: u32 = 64;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum VoiceState {
    Free,
    Held,
    Released, // note-off received; envelope tail — first steal candidate
}

#[derive(Copy, Clone, Debug)]
pub struct Voice {
    pub note: u8,
    pub velocity: u8,
    /// stack slot the voice belongs to (0 = the patch itself, 1..=4 stack)
    pub slot: u8,
    pub granular: bool,
    pub state: VoiceState,
    /// monotone start order; larger = younger
    pub seq: u64,
}

impl Voice {
    const FREE: Voice = Voice {
        note: 0,
        velocity: 0,
        slot: 0,
        granular: false,
        state: VoiceState::Free,
        seq: 0,
    };
}

pub struct VoiceAllocator {
    voices: [Voice; MAX_VOICES],
    next_seq: u64,
}

impl Default for VoiceAllocator {
    fn default() -> Self {
        Self::new()
    }
}

impl VoiceAllocator {
    pub fn new() -> Self {
        VoiceAllocator { voices: [Voice::FREE; MAX_VOICES], next_seq: 1 }
    }

    pub fn active_count(&self) -> usize {
        self.voices.iter().filter(|v| v.state != VoiceState::Free).count()
    }

    pub fn granular_count(&self) -> usize {
        self.voices
            .iter()
            .filter(|v| v.state != VoiceState::Free && v.granular)
            .count()
    }

    pub fn is_active(&self, idx: usize) -> bool {
        self.voices[idx].state != VoiceState::Free
    }

    pub fn voice(&self, idx: usize) -> &Voice {
        &self.voices[idx]
    }

    /// Sounding granular voice indices, for the grain allocator / renderer.
    pub fn granular_voices(&self) -> impl Iterator<Item = usize> + '_ {
        self.voices
            .iter()
            .enumerate()
            .filter(|(_, v)| v.state != VoiceState::Free && v.granular)
            .map(|(i, _)| i)
    }

    fn oldest_matching(&self, released_only: bool, granular_only: bool) -> Option<usize> {
        let mut best: Option<usize> = None;
        for (i, v) in self.voices.iter().enumerate() {
            if v.state == VoiceState::Free {
                continue;
            }
            if released_only && v.state != VoiceState::Released {
                continue;
            }
            if granular_only && !v.granular {
                continue;
            }
            match best {
                Some(b) if self.voices[b].seq <= v.seq => {}
                _ => best = Some(i),
            }
        }
        best
    }

    /// Allocate a voice for (note, slot). `granular` = the voice sounds at
    /// least one granular layer. Returns the voice index; an existing voice
    /// is stolen per policy when a cap requires it — the caps are never
    /// exceeded. Retriggering the same (note, slot) reuses its voice.
    pub fn note_on(&mut self, note: u8, velocity: u8, slot: u8, granular: bool) -> usize {
        // retrigger: same note+slot already sounding -> reuse
        for (i, v) in self.voices.iter().enumerate() {
            if v.state != VoiceState::Free && v.note == note && v.slot == slot {
                let v = &mut self.voices[i];
                v.velocity = velocity;
                v.granular = granular;
                v.state = VoiceState::Held;
                v.seq = self.next_seq;
                self.next_seq += 1;
                return i;
            }
        }
        // granular structural cap: a new granular voice beyond 8 steals the
        // oldest granular voice (released granular first)
        if granular && self.granular_count() >= GRANULAR_VOICE_CAP {
            let idx = self
                .oldest_matching(true, true)
                .or_else(|| self.oldest_matching(false, true))
                .expect("granular cap reached but no granular voice exists");
            self.start(idx, note, velocity, slot, granular);
            return idx;
        }
        // free voice
        if let Some(i) = self.voices.iter().position(|v| v.state == VoiceState::Free) {
            self.start(i, note, velocity, slot, granular);
            return i;
        }
        // pool full (32): steal oldest released, else oldest held
        let idx = self
            .oldest_matching(true, false)
            .or_else(|| self.oldest_matching(false, false))
            .expect("pool full but no voice exists");
        self.start(idx, note, velocity, slot, granular);
        idx
    }

    fn start(&mut self, idx: usize, note: u8, velocity: u8, slot: u8, granular: bool) {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.voices[idx] = Voice {
            note,
            velocity,
            slot,
            granular,
            state: VoiceState::Held,
            seq,
        };
    }

    /// Note-off: the voice enters Released (tail) — it still occupies the
    /// pool until stolen or until the renderer retires it via `release_done`.
    pub fn note_off(&mut self, note: u8, slot: u8) {
        for v in self.voices.iter_mut() {
            if v.state == VoiceState::Held && v.note == note && v.slot == slot {
                v.state = VoiceState::Released;
            }
        }
    }

    /// All notes off for a slot (stack slot switched away, panic).
    pub fn all_notes_off(&mut self, slot: u8) {
        for v in self.voices.iter_mut() {
            if v.state == VoiceState::Held && v.slot == slot {
                v.state = VoiceState::Released;
            }
        }
    }

    /// Mono (Solo): one voice means one voice.
    pub fn free_all(&mut self) { self.voices = [Voice::FREE; MAX_VOICES]; }

    /// Renderer hook: a Released voice whose envelope finished frees its slot.
    pub fn release_done(&mut self, idx: usize) {
        if self.voices[idx].state == VoiceState::Released {
            self.voices[idx] = Voice::FREE;
        }
    }
}

/// Patch-wide concurrent-grain budget (512). The allocator is the single
/// place grains are granted; the total granted NEVER exceeds the budget,
/// under any request pattern.
pub struct GrainAllocator {
    granted_per_voice: [u32; MAX_VOICES],
    total: u32,
}

impl Default for GrainAllocator {
    fn default() -> Self {
        Self::new()
    }
}

impl GrainAllocator {
    pub fn new() -> Self {
        GrainAllocator { granted_per_voice: [0; MAX_VOICES], total: 0 }
    }

    pub fn total(&self) -> u32 {
        self.total
    }

    pub fn granted(&self, voice: usize) -> u32 {
        self.granted_per_voice[voice]
    }

    /// The density-scaling law (PHASE0.md §2): with `sounding` granular
    /// voices each asking `ask` grains, each is served
    /// min(ask, BUDGET / sounding). Recomputed per block by the engine
    /// from the voice allocator's granular set.
    pub fn serve_density(ask_per_voice: u32, sounding: u32) -> u32 {
        if sounding == 0 {
            return 0;
        }
        let ask = ask_per_voice.min(MAX_GRAINS_PER_VOICE);
        ask.min(GRAIN_BUDGET / sounding)
    }

    /// Rebalance grants for the current set of sounding granular voices.
    /// `voices` = the voice indices that are granular and sounding;
    /// `ask_per_voice` = the Density control's ask (already in grains).
    pub fn rebalance(&mut self, voices: &[usize], ask_per_voice: u32) {
        let per = Self::serve_density(ask_per_voice, voices.len() as u32);
        self.granted_per_voice = [0; MAX_VOICES];
        for &v in voices {
            self.granted_per_voice[v] = per;
        }
        self.total = per * voices.len() as u32;
        debug_assert!(self.total <= GRAIN_BUDGET);
    }

    /// Adversarial-safe reserve: grant up to `want` grains to a voice,
    /// never letting the patch-wide total exceed the budget. Returns the
    /// amount actually granted.
    pub fn try_reserve(&mut self, voice: usize, want: u32) -> u32 {
        let headroom = GRAIN_BUDGET - (self.total - self.granted_per_voice[voice]);
        let grant = want.min(MAX_GRAINS_PER_VOICE).min(headroom);
        self.total = self.total - self.granted_per_voice[voice] + grant;
        self.granted_per_voice[voice] = grant;
        debug_assert!(self.total <= GRAIN_BUDGET);
        grant
    }

    pub fn release_voice(&mut self, voice: usize) {
        self.total -= self.granted_per_voice[voice];
        self.granted_per_voice[voice] = 0;
    }

    pub fn release_all(&mut self) {
        self.granted_per_voice = [0; MAX_VOICES];
        self.total = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_cap_32_hard() {
        let mut a = VoiceAllocator::new();
        for n in 0..32u8 {
            a.note_on(n, 100, 0, false);
        }
        assert_eq!(a.active_count(), 32);
        // 33rd note: steals, count stays 32, and the stolen voice is the
        // oldest (note 0, nothing released)
        let idx = a.note_on(33, 100, 0, false);
        assert_eq!(a.active_count(), 32);
        assert_eq!(a.voice(idx).note, 33);
        assert!(a.voices.iter().all(|v| v.note != 0));
    }

    #[test]
    fn steal_prefers_released() {
        let mut a = VoiceAllocator::new();
        for n in 0..32u8 {
            a.note_on(n, 100, 0, false);
        }
        a.note_off(20, 0); // released, but younger than note 0
        let idx = a.note_on(40, 100, 0, false);
        assert_eq!(a.voice(idx).note, 40);
        // the released voice (note 20) was stolen, note 0 survives
        assert!(a.voices.iter().any(|v| v.note == 0 && v.state != VoiceState::Free));
        assert!(a.voices.iter().all(|v| v.note != 20));
    }

    #[test]
    fn stack_overlap_draws_from_same_pool() {
        let mut a = VoiceAllocator::new();
        // same note in 4 stack slots = 4 voices; fill the pool across slots
        for slot in 0..4u8 {
            for n in 0..8u8 {
                a.note_on(n, 100, slot, false);
            }
        }
        assert_eq!(a.active_count(), 32);
        a.note_on(60, 100, 2, false); // overlap request steals, never exceeds
        assert_eq!(a.active_count(), 32);
    }

    #[test]
    fn granular_voice_cap_8_structural() {
        let mut a = VoiceAllocator::new();
        for n in 0..8u8 {
            a.note_on(n, 100, 0, true);
        }
        assert_eq!(a.granular_count(), 8);
        // 9th granular note steals a granular voice; cap holds
        a.note_on(9, 100, 0, true);
        assert_eq!(a.granular_count(), 8);
        assert_eq!(a.active_count(), 8);
        // non-granular voices are never stolen by the granular cap
        let mut b = VoiceAllocator::new();
        for n in 0..24u8 {
            b.note_on(n, 100, 0, false);
        }
        for n in 30..38u8 {
            b.note_on(n, 100, 0, true);
        }
        assert_eq!(b.active_count(), 32);
        assert_eq!(b.granular_count(), 8);
        b.note_on(40, 100, 0, true);
        assert_eq!(b.granular_count(), 8);
        assert_eq!(b.active_count(), 32);
    }

    #[test]
    fn grain_budget_never_exceeded_adversarial() {
        let mut g = GrainAllocator::new();
        // adversarial: every voice demands the max, repeatedly
        for round in 0..50 {
            for v in 0..MAX_VOICES {
                let want = if round % 2 == 0 { u32::MAX } else { 64 };
                g.try_reserve(v, want);
                assert!(g.total() <= GRAIN_BUDGET, "round {} voice {}", round, v);
            }
        }
        // first-come reserve saturates the budget exactly and never beyond:
        // the first 8 voices hold 64 each, latecomers get nothing
        assert_eq!(g.total(), GRAIN_BUDGET);
        assert_eq!(g.granted(0), 64);
        assert_eq!(g.granted(7), 64);
        assert_eq!(g.granted(31), 0);
    }

    #[test]
    fn grain_density_scaling_law() {
        // one granular layer at 8 voices: full 64 grains/voice reachable
        assert_eq!(GrainAllocator::serve_density(64, 8), 64);
        assert_eq!(8 * GrainAllocator::serve_density(64, 8), GRAIN_BUDGET);
        // 32 granular voices: 16 each, total still the budget
        assert_eq!(GrainAllocator::serve_density(64, 32), 16);
        // small asks pass through untouched
        assert_eq!(GrainAllocator::serve_density(10, 4), 10);
        // ask above the per-voice max is clamped to 64
        assert_eq!(GrainAllocator::serve_density(10_000, 1), 64);
        assert_eq!(GrainAllocator::serve_density(64, 0), 0);
    }

    #[test]
    fn grain_rebalance_matches_law() {
        let mut g = GrainAllocator::new();
        let voices: Vec<usize> = (0..8).collect();
        g.rebalance(&voices, 64);
        assert_eq!(g.total(), 512);
        assert!(voices.iter().all(|&v| g.granted(v) == 64));
        let voices: Vec<usize> = (0..32).collect();
        g.rebalance(&voices, 64);
        assert_eq!(g.total(), 512);
        assert!(voices.iter().all(|&v| g.granted(v) == 16));
        g.rebalance(&[], 64);
        assert_eq!(g.total(), 0);
    }
}
