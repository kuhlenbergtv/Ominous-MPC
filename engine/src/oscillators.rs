//! Oscillators — Phase 1 subsystem implementation.
//!
//! Owns params 0..=40, 67..=107, 134..=174, 201..=241 (164): per Layer
//! (×4) Osc Mode, Wavetable, WT Position, Soundsource, Coarse/Fine Tune,
//! Osc Level, the granular set, FM/Ring/Waveshape/Timbre/Freq Shift,
//! Unison (Voices/Detune/Mix/Phase Scatter), Harmonia (On + 4× Interval/
//! Level/Detune), Glide (Time/Curve) and Bend Up/Down.
//!
//! Four per-layer engines behind the frozen [`LayerOsc::render`]:
//!
//! * **Wavetable** — 64-frame × 2048-sample `.wtb` tables (magic `TWT1`),
//!   morphing position with a per-block one-pole position smoother and a
//!   linear crossfade between adjacent frames (no frame stepping).
//!   Band-limiting method: **mip-mapped wavetables** — each table carries
//!   6 mip levels built by successive cyclic pair-averaging (a lowpass),
//!   the level is chosen per block from the phase increment so the
//!   per-sample step inside a mip frame stays ≤ ~1 sample, and reads are
//!   linear-interpolated. No per-sample transcendentals on this path.
//! * **Sample** — multisample playback over the soundsource bank
//!   (44.1 kHz / 24-bit mono WAV). Root + velocity-layer selection comes
//!   from the generated manifest index ([`SAMPLE_INDEX`], produced by
//!   `tools/gen_bank_index.py` from `tetra-library-data/manifest.json` —
//!   filenames are never parsed). Adjacent velocity layers (55/88/120)
//!   crossfade linearly across the interval between their velocities.
//!   Reads are linear-interpolated; the loop is a whole-file 256-sample
//!   linear crossfade loop (the frozen surface carries no loop-point
//!   parameters — see the Phase 1 report).
//! * **Granular** — over the source's Texture variant (falling back to
//!   its v88 multisamples): Hann-windowed grains, **Catmull-Rom**
//!   4-point interpolation (the Phase 0 spike's production shape),
//!   density/size/position/spread/pitch-jitter per the params. Grains are
//!   **granted by the allocator, never self-scheduled**: the live grain
//!   count never exceeds `ctx.grain_grant`; when the grant shrinks, the
//!   oldest grains are retired at the next block boundary; grant 0
//!   renders silence.
//! * **Synth** — carrier+modulator FM (index from FM Amount, ratio from
//!   FM Ratio, Timbre Shift detunes the modulator ±12 st), polyphonic
//!   ring modulation against the same modulator, variable waveshaping
//!   (6 types), all per voice.
//!
//! Plus per layer: **Harmonia** (up to 4 added oscillators at set
//! interval/detune/level, following the layer's own engine waveform),
//! **Unison** (≤8 voices, detune spread, Phase Scatter phase offsets,
//! Mix = centre/side balance), a **single keyboard-tracking frequency
//! shifter** (63-tap Hilbert FIR single-sideband shifter; the shift
//! scales with the note's frequency relative to C4), **Oscillator Drift**
//! (a slow bounded random-walk per oscillator, depth from `ctx.drift`),
//! and **glide** (7 modes incl. semitone-quantised Glissando and
//! note-onset Auto Bend Up/Down).
//!
//! Omni3 surface (482): the Wavetable menu is 638 entries. Entries
//! 0..220 are the authored bank exactly as before; 220..638 are
//! original AC3 tables generated deterministically in code (16 families
//! matching the menu names, band-limited spectral synthesis), built
//! lazily on first use and held in a bounded LRU cache — never all
//! resident. Granular layers blend unison and Harmonia simultaneously
//! by sharing the granted grains across lanes (see `render_granular`),
//! so the allocator's 512-grain patch cap is never multiplied.
//!
//! Parameter reads are per block; per-sample inner loops are
//! allocation-free (all state lives in fixed arrays in [`LayerOsc`]).
//!
//! Bank loading: the frozen layout provides no separate bank module,
//! so the loaders live here: [`load_bank_from_dir`] /
//! [`install_wavetable`] / [`install_sample`] populate a process-wide
//! bank that `render` reads. `lib.rs` wires the load: `ominous_create`'s
//! data dir (the wrapper's MODULE_SUBDIR "engine" folder) and the
//! `bank_dir` set_param verb both call [`load_bank_from_dir`]. Until a
//! bank is installed, render falls back to a deterministic in-code
//! wavetable / synthesized source so the engine is never silent for a
//! missing bank.

use crate::params_gen::NP;
use std::sync::{Arc, Mutex, OnceLock};

pub const LAYERS: usize = 4;
pub const MAX_UNISON_VOICES: usize = 8;
pub const HARMONIA_OSCS: usize = 4;
pub const WAVETABLE_COUNT: usize = 638;
/// Authored `.wtb` tables in the bank (menu entries 0..220, the
/// generated `bank_index.rs`). Entries 220..638 are generated in code.
pub const BANK_WAVETABLE_COUNT: usize = 220;
/// Bounded LRU for generated tables. One table with its mip chain is
/// ~1.0 MB, so the cache tops out near 24 MB; 24 seats cover every
/// layer of a 4-patch stack (16) with headroom, so a sounding patch
/// never thrashes it.
pub const GENERATED_WT_CACHE: usize = 24;
pub const SOUNDSOURCE_COUNT: usize = 140;
/// Real soundsources in the Phase 1 library data (the Soundsource
/// parameter's 140 steps are the design surface; entries above the bank
/// wrap onto the authored bank — see `render`).
pub const BANK_SOURCE_COUNT: usize = 24;
pub const WT_FRAMES: usize = 64;
pub const WT_FRAME_SAMPLES: usize = 2048;
pub const MAX_GRAINS: usize = 64;
const WT_MIP_LEVELS: usize = 6;
const HILBERT_TAPS: usize = 63;
const SAMPLE_LOOP_XFADE: usize = 256;

// Generated bank index (tools/gen_bank_index.py) — WtInfo, SourceInfo,
// SampleKind, SampleEntry, WT_INDEX, SOURCE_INFO, SAMPLE_INDEX.
include!("bank_index.rs");

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum OscMode {
    Wavetable,
    Sample,
    Granular,
    Synth,
}

impl OscMode {
    pub fn from_index(i: usize) -> OscMode {
        match i {
            1 => OscMode::Sample,
            2 => OscMode::Granular,
            3 => OscMode::Synth,
            _ => OscMode::Wavetable,
        }
    }
}

/// Per-voice, per-layer render context handed down by the engine.
#[derive(Copy, Clone, Debug)]
pub struct VoiceCtx {
    pub sample_rate: f32,
    pub note: u8,
    pub velocity: f32, // 0..1
    /// grains granted to this voice this block by the grain allocator
    /// (0 for non-granular layers)
    pub grain_grant: u32,
    /// drift amount for this voice (from the drift source, 0..1)
    pub drift: f32,
    /// normalised pitch bend for this voice (-1..+1, from the engine's
    /// MIDI pitch-bend state); applied per layer through Bend Up/Down
    /// via [`bend_offset`]
    pub bend: f32,
}

// ------------------------------------------------------------------ bank

#[derive(Debug)]
pub enum BankError {
    BadMagic,
    BadVersion(u32),
    BadGeometry(u32, u32),
    Truncated,
    BadWav(&'static str),
    Io(std::io::ErrorKind),
}

impl From<std::io::Error> for BankError {
    fn from(e: std::io::Error) -> Self {
        BankError::Io(e.kind())
    }
}

/// One wavetable: 64 frames × 2048 samples plus its mip chain.
/// `mips[level]` is frame-major with frame length `2048 >> level`.
pub struct Wavetable {
    pub mips: Vec<Vec<f32>>,
}

impl Wavetable {
    pub fn from_frames(frames: Vec<f32>) -> Wavetable {
        debug_assert_eq!(frames.len(), WT_FRAMES * WT_FRAME_SAMPLES);
        let mut mips = Vec::with_capacity(WT_MIP_LEVELS);
        mips.push(frames);
        for level in 1..WT_MIP_LEVELS {
            let prev = &mips[level - 1];
            let plen = WT_FRAME_SAMPLES >> (level - 1);
            let len = plen / 2;
            let mut cur = vec![0.0f32; WT_FRAMES * len];
            for f in 0..WT_FRAMES {
                let src = &prev[f * plen..(f + 1) * plen];
                let dst = &mut cur[f * len..(f + 1) * len];
                for i in 0..len {
                    dst[i] = 0.5 * (src[2 * i] + src[2 * i + 1]);
                }
            }
            mips.push(cur);
        }
        Wavetable { mips }
    }

    /// Morph read: crossfade frames at `pos` (0..64, wraps), linear
    /// interpolation inside the chosen mip level at `phase` (0..1).
    #[inline]
    fn read(&self, level: usize, pos: f32, phase: f64) -> f32 {
        let len = WT_FRAME_SAMPLES >> level;
        let data = &self.mips[level];
        let p = pos.rem_euclid(WT_FRAMES as f32);
        let f0 = p.floor() as usize;
        let frac = p - f0 as f32;
        let f1 = (f0 + 1) % WT_FRAMES;
        let x = phase.rem_euclid(1.0) * len as f64;
        let i0 = x.floor() as usize % len;
        let i1 = (i0 + 1) % len;
        let xf = (x - x.floor()) as f32;
        let a = data[f0 * len + i0] * (1.0 - xf) + data[f0 * len + i1] * xf;
        if frac <= 0.0 {
            a
        } else {
            let b = data[f1 * len + i0] * (1.0 - xf) + data[f1 * len + i1] * xf;
            a * (1.0 - frac) + b * frac
        }
    }

    /// Block-prepared morph read (Dec 10 finish). `pos`/`level` are
    /// constant for a whole block, so the frame pair is resolved once;
    /// per sample the only wrap left is the phase, and
    /// `phase - phase.floor()` is exactly `phase.rem_euclid(1.0)` for
    /// every finite phase this engine holds (unit-tested against
    /// [`Self::read`]) without a libm fmod per oscillator per sample —
    /// 32 voices x 3 layers x 5 unison was ~21M fmods a second.
    #[inline]
    fn frame_pair(&self, level: usize, pos: f32) -> (usize, usize, usize, f32) {
        let len = WT_FRAME_SAMPLES >> level;
        let p = pos.rem_euclid(WT_FRAMES as f32);
        let f0 = p.floor() as usize;
        let frac = p - f0 as f32;
        (len, f0 * len, ((f0 + 1) % WT_FRAMES) * len, frac)
    }
    #[inline]
    fn read_block(&self, level: usize, fp: (usize, usize, usize, f32), phase: f64) -> f32 {
        let (len, o0, o1, frac) = fp;
        let data = &self.mips[level];
        let x = (phase - phase.floor()) * len as f64;
        let i0 = x.floor() as usize % len;
        let i1 = (i0 + 1) % len;
        let xf = (x - x.floor()) as f32;
        let a = data[o0 + i0] * (1.0 - xf) + data[o0 + i1] * xf;
        if frac <= 0.0 {
            a
        } else {
            let b = data[o1 + i0] * (1.0 - xf) + data[o1 + i1] * xf;
            a * (1.0 - frac) + b * frac
        }
    }
}

/// Parse one `.wtb` file (TWT1, version 1, 64 × 2048 float32 LE).
pub fn parse_wtb(bytes: &[u8]) -> Result<Wavetable, BankError> {
    if bytes.len() < 16 {
        return Err(BankError::Truncated);
    }
    if &bytes[0..4] != b"TWT1" {
        return Err(BankError::BadMagic);
    }
    let rd = |o: usize| u32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
    let version = rd(4);
    if version != 1 {
        return Err(BankError::BadVersion(version));
    }
    let (frames, frame_samples) = (rd(8), rd(12));
    if frames as usize != WT_FRAMES || frame_samples as usize != WT_FRAME_SAMPLES {
        return Err(BankError::BadGeometry(frames, frame_samples));
    }
    let need = 16 + WT_FRAMES * WT_FRAME_SAMPLES * 4;
    if bytes.len() < need {
        return Err(BankError::Truncated);
    }
    let mut data = vec![0.0f32; WT_FRAMES * WT_FRAME_SAMPLES];
    for (i, chunk) in bytes[16..need].chunks_exact(4).enumerate() {
        data[i] = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
    }
    Ok(Wavetable::from_frames(data))
}

/// One decoded soundsource file (mono f32).
pub struct SampleData {
    pub samples: Vec<f32>,
    pub sample_rate: f32,
}

impl SampleData {
    #[inline]
    fn read_linear(&self, pos: f64) -> f32 {
        let n = self.samples.len();
        if n == 0 {
            return 0.0;
        }
        let p = wrap_len(pos, n as f64);
        let i0 = p.floor() as usize % n;
        let i1 = (i0 + 1) % n;
        let f = (p - p.floor()) as f32;
        self.samples[i0] * (1.0 - f) + self.samples[i1] * f
    }

    /// [`Self::read_linear`] for a position already wrapped into
    /// `[0, len)`: same arithmetic, no second wrap or integer division.
    #[inline]
    fn read_wrapped(&self, p: f64) -> f32 {
        let n = self.samples.len();
        let i0 = p.floor() as usize;
        let i1 = if i0 + 1 < n { i0 + 1 } else { 0 };
        let f = (p - p.floor()) as f32;
        self.samples[i0] * (1.0 - f) + self.samples[i1] * f
    }

    /// Catmull-Rom 4-point read (wrapping) — the granular path.
    #[inline]
    fn read_catmull(&self, pos: f64) -> f32 {
        let n = self.samples.len();
        if n < 4 {
            return self.read_linear(pos);
        }
        let p = wrap_len(pos, n as f64);
        let i1 = p.floor() as usize % n;
        let i0 = (i1 + n - 1) % n;
        let i2 = (i1 + 1) % n;
        let i3 = (i1 + 2) % n;
        let t = (p - p.floor()) as f32;
        let (p0, p1, p2, p3) = (self.samples[i0], self.samples[i1], self.samples[i2], self.samples[i3]);
        0.5 * ((2.0 * p1)
            + (-p0 + p2) * t
            + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t * t
            + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t * t * t)
    }
}


/// `pos.rem_euclid(m)` without libm fmod (Dec 10 finish): m is an
/// integer-valued length and positions are non-negative, so the
/// quotient product is exact in f64 and the subtraction is the exact
/// fmod result (unit-tested bit-identical). Out-of-range inputs keep
/// the library path.
#[inline]
fn wrap_len(pos: f64, m: f64) -> f64 {
    if !(0.0..4.0e12).contains(&pos) || m <= 0.0 {
        return pos.rem_euclid(m);
    }
    let mut p = pos - (pos / m).floor() * m;
    if p >= m {
        p -= m;
    } else if p < 0.0 {
        p += m;
    }
    p
}

/// Parse a WAV file (PCM 16/24/32-bit or float32, any channel count,
/// downmixed to mono). The bank format is 44.1 kHz / 24-bit mono.
pub fn parse_wav(bytes: &[u8]) -> Result<SampleData, BankError> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(BankError::BadWav("not RIFF/WAVE"));
    }
    let mut fmt: Option<(u16, u16, u32, u16)> = None; // (format, channels, rate, bits)
    let mut data_range: Option<(usize, usize)> = None;
    let mut off = 12usize;
    while off + 8 <= bytes.len() {
        let id = &bytes[off..off + 4];
        let size = u32::from_le_bytes([bytes[off + 4], bytes[off + 5], bytes[off + 6], bytes[off + 7]]) as usize;
        let body = off + 8;
        if body + size > bytes.len() && id != b"data" {
            return Err(BankError::Truncated);
        }
        match id {
            b"fmt " => {
                if size < 16 {
                    return Err(BankError::BadWav("short fmt"));
                }
                let g16 = |o: usize| u16::from_le_bytes([bytes[body + o], bytes[body + o + 1]]);
                let g32 = |o: usize| u32::from_le_bytes([bytes[body + o], bytes[body + o + 1], bytes[body + o + 2], bytes[body + o + 3]]);
                fmt = Some((g16(0), g16(2), g32(4), g16(14)));
            }
            b"data" => {
                data_range = Some((body, (body + size).min(bytes.len())));
                break;
            }
            _ => {}
        }
        off = body + size + (size & 1);
    }
    let (format, channels, rate, bits) = fmt.ok_or(BankError::BadWav("no fmt"))?;
    let (d0, d1) = data_range.ok_or(BankError::BadWav("no data"))?;
    if channels == 0 {
        return Err(BankError::BadWav("0 channels"));
    }
    let ch = channels as usize;
    let mut mono: Vec<f32> = Vec::new();
    match (format, bits) {
        (1, 16) => {
            let frames = (d1 - d0) / 2 / ch;
            mono.reserve(frames);
            for f in 0..frames {
                let mut acc = 0.0f32;
                for c in 0..ch {
                    let o = d0 + (f * ch + c) * 2;
                    acc += i16::from_le_bytes([bytes[o], bytes[o + 1]]) as f32 / 32768.0;
                }
                mono.push(acc / ch as f32);
            }
        }
        (1, 24) => {
            let frames = (d1 - d0) / 3 / ch;
            mono.reserve(frames);
            for f in 0..frames {
                let mut acc = 0.0f32;
                for c in 0..ch {
                    let o = d0 + (f * ch + c) * 3;
                    let v = (bytes[o] as i32) | ((bytes[o + 1] as i32) << 8) | ((bytes[o + 2] as i32) << 16);
                    let v = (v << 8) >> 8; // sign-extend 24-bit
                    acc += v as f32 / 8388608.0;
                }
                mono.push(acc / ch as f32);
            }
        }
        (1, 32) => {
            let frames = (d1 - d0) / 4 / ch;
            mono.reserve(frames);
            for f in 0..frames {
                let mut acc = 0.0f32;
                for c in 0..ch {
                    let o = d0 + (f * ch + c) * 4;
                    acc += i32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]) as f32 / 2147483648.0;
                }
                mono.push(acc / ch as f32);
            }
        }
        (3, 32) => {
            let frames = (d1 - d0) / 4 / ch;
            mono.reserve(frames);
            for f in 0..frames {
                let mut acc = 0.0f32;
                for c in 0..ch {
                    let o = d0 + (f * ch + c) * 4;
                    acc += f32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
                }
                mono.push(acc / ch as f32);
            }
        }
        _ => return Err(BankError::BadWav("unsupported format/bits")),
    }
    Ok(SampleData { samples: mono, sample_rate: rate as f32 })
}

/// Production bank residency (Dec 10, 2026 finish): the bank directory
/// is INDEXED at load (existence only, ~1,117 stats) and files are
/// decoded on first use into bounded LRU caches. The whole bank decoded
/// is ~972 MB (897 WAVs = 186,278,400 f32 + 220 wavetables with mips),
/// the Gen 1 2 GB crash class, and the old loader re-read it for every
/// instance. Same parsers, same bytes: rendered audio is identical.
pub const BANK_WT_CACHE: usize = 24;
/// Resident sample budget: 32M f32 = 128 MB (a sounding patch needs a
/// few roots x velocity layers x layers; textures are the big files).
pub const BANK_SAMPLE_FLOATS: usize = 32_000_000;

struct BankState {
    dir: Option<std::path::PathBuf>,
    wt_present: Vec<bool>,
    sm_present: Vec<bool>,
    wt_cache: Vec<(usize, Arc<Wavetable>)>,
    sm_cache: Vec<(usize, Arc<SampleData>)>,
}
static BANK: Mutex<BankState> = Mutex::new(BankState {
    dir: None,
    wt_present: Vec::new(),
    sm_present: Vec::new(),
    wt_cache: Vec::new(),
    sm_cache: Vec::new(),
});

fn mark(present: &mut Vec<bool>, index: usize) {
    if present.len() <= index {
        present.resize(index + 1, false);
    }
    present[index] = true;
}
fn cache_wt(st: &mut BankState, index: usize, wt: Arc<Wavetable>) {
    st.wt_cache.retain(|(k, _)| *k != index);
    st.wt_cache.push((index, wt));
    while st.wt_cache.len() > BANK_WT_CACHE {
        st.wt_cache.remove(0);
    }
}
fn cache_sm(st: &mut BankState, entry: usize, d: Arc<SampleData>) {
    st.sm_cache.retain(|(k, _)| *k != entry);
    st.sm_cache.push((entry, d));
    while st.sm_cache.len() > 1
        && st.sm_cache.iter().map(|(_, d)| d.samples.len()).sum::<usize>() > BANK_SAMPLE_FLOATS
    {
        st.sm_cache.remove(0);
    }
}

pub fn install_wavetable(index: usize, wt: Wavetable) {
    let mut st = BANK.lock().unwrap();
    mark(&mut st.wt_present, index);
    cache_wt(&mut st, index, Arc::new(wt));
}

/// `entry` is a global index into [`SAMPLE_INDEX`].
pub fn install_sample(entry: usize, data: SampleData) {
    let mut st = BANK.lock().unwrap();
    mark(&mut st.sm_present, entry);
    cache_sm(&mut st, entry, Arc::new(data));
}

pub fn clear_bank() {
    let mut st = BANK.lock().unwrap();
    st.dir = None;
    st.wt_present.clear();
    st.sm_present.clear();
    st.wt_cache.clear();
    st.sm_cache.clear();
    drop(st);
    GENERATED_WT.lock().unwrap().clear();
}

/// (wavetables indexed/installed, sample entries indexed/installed,
/// RESIDENT decoded sample floats — the lazy cache, not the whole bank)
pub fn bank_stats() -> (usize, usize, usize) {
    let st = BANK.lock().unwrap();
    (
        st.wt_present.iter().filter(|t| **t).count(),
        st.sm_present.iter().filter(|t| **t).count(),
        st.sm_cache.iter().map(|(_, d)| d.samples.len()).sum(),
    )
}

#[derive(Copy, Clone, Debug, Default)]
pub struct BankLoad {
    pub wavetables: usize,
    pub samples: usize,
    pub sample_floats: usize,
}

/// Index a bank directory laid out like `tetra-library-data/`
/// (`wavetables/*.wtb`, `soundsources/<Slug>/*.wav`), driven entirely by
/// the generated index. Missing files are skipped (counted as absent);
/// nothing is decoded here. Re-indexing the same directory is a no-op,
/// so extra instances cost nothing. A file that fails to parse on first
/// use falls back per-table/per-source instead of aborting the bank.
pub fn load_bank_from_dir(dir: &std::path::Path) -> Result<BankLoad, BankError> {
    {
        let st = BANK.lock().unwrap();
        if st.dir.as_deref() == Some(dir) {
            return Ok(BankLoad {
                wavetables: st.wt_present.iter().filter(|t| **t).count(),
                samples: st.sm_present.iter().filter(|t| **t).count(),
                sample_floats: st.sm_cache.iter().map(|(_, d)| d.samples.len()).sum(),
            });
        }
    }
    let mut wt_present = vec![false; WT_INDEX.len()];
    let mut sm_present = vec![false; SAMPLE_INDEX.len()];
    for (i, info) in WT_INDEX.iter().enumerate() {
        wt_present[i] = dir.join("wavetables").join(info.file).is_file();
    }
    for (gi, e) in SAMPLE_INDEX.iter().enumerate() {
        let info = &SOURCE_INFO[e.source as usize];
        sm_present[gi] = dir.join("soundsources").join(info.slug).join(e.file).is_file();
    }
    let out = BankLoad {
        wavetables: wt_present.iter().filter(|t| **t).count(),
        samples: sm_present.iter().filter(|t| **t).count(),
        sample_floats: 0,
    };
    let mut st = BANK.lock().unwrap();
    st.dir = Some(dir.to_path_buf());
    st.wt_present = wt_present;
    st.sm_present = sm_present;
    st.wt_cache.clear();
    st.sm_cache.clear();
    Ok(out)
}

fn wt_bank_get(index: usize) -> Option<Arc<Wavetable>> {
    let path = {
        let mut st = BANK.lock().unwrap();
        if let Some(i) = st.wt_cache.iter().position(|(k, _)| *k == index) {
            let hit = st.wt_cache.remove(i);
            let wt = hit.1.clone();
            st.wt_cache.push(hit);
            return Some(wt);
        }
        if !st.wt_present.get(index).copied().unwrap_or(false) {
            return None;
        }
        st.dir.as_ref()?.join("wavetables").join(WT_INDEX.get(index)?.file)
    };
    let wt = Arc::new(parse_wtb(&std::fs::read(path).ok()?).ok()?);
    let mut st = BANK.lock().unwrap();
    if let Some((_, seated)) = st.wt_cache.iter().find(|(k, _)| *k == index) {
        return Some(seated.clone());
    }
    cache_wt(&mut st, index, wt.clone());
    Some(wt)
}

fn sample_bank_get(entry: usize) -> Option<Arc<SampleData>> {
    let path = {
        let mut st = BANK.lock().unwrap();
        if let Some(i) = st.sm_cache.iter().position(|(k, _)| *k == entry) {
            let hit = st.sm_cache.remove(i);
            let d = hit.1.clone();
            st.sm_cache.push(hit);
            return Some(d);
        }
        if !st.sm_present.get(entry).copied().unwrap_or(false) {
            return None;
        }
        let e = SAMPLE_INDEX.get(entry)?;
        st.dir
            .as_ref()?
            .join("soundsources")
            .join(SOURCE_INFO[e.source as usize].slug)
            .join(e.file)
    };
    let d = Arc::new(parse_wav(&std::fs::read(path).ok()?).ok()?);
    let mut st = BANK.lock().unwrap();
    if let Some((_, seated)) = st.sm_cache.iter().find(|(k, _)| *k == entry) {
        return Some(seated.clone());
    }
    cache_sm(&mut st, entry, d.clone());
    Some(d)
}

// ------------------------------------------------------- mapping (index)

/// Velocity-layer selection result: the two entries to crossfade and the
/// upper layer's mix (0 = lower only).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct LayerPick {
    pub lo: usize,
    pub hi: usize,
    pub hi_mix: f32,
    pub root_midi: u8,
}

/// Pick the multisample entries for (`source`, `note`, `velocity01`)
/// from the generated manifest index: nearest root (ties → lower root),
/// then a linear velocity crossfade between the bracketing layers
/// (55/88/120). `source` wraps onto the authored bank (24 sources).
pub fn select_samples(source: usize, note: u8, velocity01: f32) -> LayerPick {
    let src = source % BANK_SOURCE_COUNT;
    let info = &SOURCE_INFO[src];
    let first = info.first_entry as usize;
    let end = first + info.entry_count as usize;
    // nearest root among this source's multisample roots
    let mut root: i32 = info.mid_root as i32;
    let mut best = i32::MAX;
    for e in &SAMPLE_INDEX[first..end] {
        if e.kind != SampleKind::Multisample {
            continue;
        }
        let d = (e.root_midi as i32 - note as i32).abs();
        if d < best || (d == best && (e.root_midi as i32) < root) {
            best = d;
            root = e.root_midi as i32;
        }
    }
    // velocity layers at that root, ascending
    let mut layers: Vec<usize> = (first..end)
        .filter(|&i| SAMPLE_INDEX[i].kind == SampleKind::Multisample && SAMPLE_INDEX[i].root_midi as i32 == root)
        .collect();
    layers.sort_by_key(|&i| SAMPLE_INDEX[i].velocity);
    let vel = (velocity01.clamp(0.0, 1.0) * 127.0).round();
    let lo_e = layers[0];
    let last = *layers.last().unwrap();
    if vel <= SAMPLE_INDEX[lo_e].velocity as f32 {
        return LayerPick { lo: lo_e, hi: lo_e, hi_mix: 0.0, root_midi: root as u8 };
    }
    if vel >= SAMPLE_INDEX[last].velocity as f32 {
        return LayerPick { lo: last, hi: last, hi_mix: 0.0, root_midi: root as u8 };
    }
    for w in layers.windows(2) {
        let (a, b) = (SAMPLE_INDEX[w[0]].velocity as f32, SAMPLE_INDEX[w[1]].velocity as f32);
        if vel >= a && vel <= b {
            return LayerPick { lo: w[0], hi: w[1], hi_mix: (vel - a) / (b - a), root_midi: root as u8 };
        }
    }
    LayerPick { lo: last, hi: last, hi_mix: 0.0, root_midi: root as u8 }
}

/// The source's Texture entry (global SAMPLE_INDEX index), if it has one.
pub fn texture_entry(source: usize) -> Option<usize> {
    let src = source % BANK_SOURCE_COUNT;
    let e = SOURCE_INFO[src].texture_entry as usize;
    if SAMPLE_INDEX[e].kind == SampleKind::Texture {
        Some(e)
    } else {
        None
    }
}

/// FM Ratio parameter (0..1) → modulator:carrier ratio (0.125..8, log).
pub fn fm_ratio(p: f32) -> f32 {
    2f32.powf((p.clamp(0.0, 1.0) * 2.0 - 1.0) * 3.0)
}

/// Bend Up/Down offset in semitones for a normalised bend value
/// (-1..+1), applied to `ctx.bend` in `render`.
pub fn bend_offset(params: &[f32; NP], layer: usize, bend: f32) -> f32 {
    let base = layer * 66;
    if bend >= 0.0 {
        bend * params[crate::params_gen::P_L1_BEND_UP + base]
    } else {
        bend * params[crate::params_gen::P_L1_BEND_DOWN + base]
    }
}

// ------------------------------------------------------------- fallbacks

fn midi_hz(note: f32) -> f32 {
    440.0 * 2f32.powf((note - 69.0) / 12.0)
}

/// Small deterministic PRNG (xorshift32) — per-voice grain/drift jitter.
#[inline]
fn xorshift(state: &mut u32) -> u32 {
    let mut x = *state;
    if x == 0 {
        x = 0x9E37_79B9;
    }
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    x
}

#[inline]
fn rand01(state: &mut u32) -> f32 {
    (xorshift(state) >> 8) as f32 / 16_777_216.0
}

// ------------------------------------------------------------- LayerOsc

#[derive(Copy, Clone, Default)]
struct Grain {
    active: bool,
    pos: f64,
    inc: f64,
    age: u32,
    len: u32,
    /// lane gain (unison mix / Harmonia level) this grain was spawned for
    gain: f32,
    /// lane pitch ratio (1.0 = main voice; proof surface for the blend)
    ratio: f64,
}

const GRAIN_NONE: Grain = Grain { active: false, pos: 0.0, inc: 0.0, age: 0, len: 0, gain: 1.0, ratio: 1.0 };

/// One granular lane: a unison voice or a Harmonia oscillator, as a
/// (pitch ratio, gain) pair. At most 8 unison + 4 Harmonia lanes.
const MAX_GRAIN_LANES: usize = MAX_UNISON_VOICES + HARMONIA_OSCS;

/// One layer's oscillator state for one voice. Covers all four engine
/// kinds plus Harmonia adds, unison, FM/ring/waveshape, the per-layer
/// frequency shifter and drift; the active kind follows Osc Mode.
pub struct LayerOsc {
    // wavetable
    pub wt_phase: f64,
    pub wt_position_smooth: f32,
    // sample / granular
    pub sample_pos: f64,
    pub grain_seed: u32,
    // synth (FM / ring / waveshape)
    pub carrier_phase: f64,
    pub mod_phase: f64,
    // unison / harmonia phases (unison entries double as sample
    // positions in Sample mode; harmonia entries likewise)
    pub unison_phase: [f64; MAX_UNISON_VOICES],
    pub harmonia_phase: [f64; HARMONIA_OSCS],
    // glide + drift
    pub glide_pitch: f32, // current pitch in semitones (glide state)
    pub drift_state: f32,
    // --- Phase 1 implementation state ---
    /// immutable per-voice seed (Phase Scatter hash — never mutated,
    /// so scatter offsets are stable across blocks)
    voice_seed: u32,
    drift_seed: u32,
    grains: [Grain; MAX_GRAINS],
    /// grains live at the end of the last rendered block (proof surface)
    pub grains_active: u32,
    /// cumulative grains spawned since reset (proof surface)
    pub grains_spawned: u64,
    grain_cursor: f32,
    grain_fill: bool,
    drift_target: f32,
    block_count: u32,
    pitch_init: bool,
    pos_init: bool,
    glide_from: f32,
    glide_progress: f32,
    /// set by `reset` (and at birth); consumed by the first rendered
    /// block so Auto Bend fires on every note onset, first included
    note_onset: bool,
    auto_bend_progress: f32,
    /// next granular lane to spawn for (round-robin over the lanes)
    grain_lane_cursor: usize,
    shift_buf: [f32; HILBERT_TAPS],
    shift_idx: usize,
    shift_phase: f64,
    hilbert: [f32; HILBERT_TAPS],
}

impl LayerOsc {
    pub fn new(seed: u32) -> LayerOsc {
        LayerOsc {
            wt_phase: 0.0,
            wt_position_smooth: 0.0,
            sample_pos: 0.0,
            grain_seed: seed,
            carrier_phase: 0.0,
            mod_phase: 0.0,
            unison_phase: [0.0; MAX_UNISON_VOICES],
            harmonia_phase: [0.0; HARMONIA_OSCS],
            glide_pitch: 0.0,
            drift_state: 0.0,
            voice_seed: seed,
            drift_seed: seed.wrapping_mul(2_654_435_761) ^ 0x1_2345,
            grains: [GRAIN_NONE; MAX_GRAINS],
            grains_active: 0,
            grains_spawned: 0,
            grain_cursor: 0.0,
            grain_fill: true,
            drift_target: 0.0,
            block_count: 0,
            pitch_init: false,
            pos_init: false,
            glide_from: 0.0,
            glide_progress: 1.0,
            note_onset: true,
            auto_bend_progress: 1.0,
            grain_lane_cursor: 0,
            shift_buf: [0.0; HILBERT_TAPS],
            shift_idx: 0,
            shift_phase: 0.0,
            hilbert: [0.0; HILBERT_TAPS],
        }
    }

    pub fn reset(&mut self, note: u8) {
        self.wt_phase = 0.0;
        self.sample_pos = 0.0;
        self.carrier_phase = 0.0;
        self.mod_phase = 0.0;
        self.unison_phase = [0.0; MAX_UNISON_VOICES];
        self.harmonia_phase = [0.0; HARMONIA_OSCS];
        // Glide: the first note of a voice snaps; a retrigger keeps the
        // current pitch so the glide can travel from the previous note.
        if self.pitch_init {
            self.glide_from = self.glide_pitch;
            self.glide_progress = 0.0;
        } else {
            self.glide_pitch = note as f32;
            self.glide_from = self.glide_pitch;
            self.glide_progress = 1.0;
            self.pitch_init = true;
        }
        self.note_onset = true;
        self.grains = [GRAIN_NONE; MAX_GRAINS];
        self.grains_active = 0;
        self.grain_cursor = 0.0;
        self.grain_lane_cursor = 0;
        self.grain_fill = true;
        self.shift_buf = [0.0; HILBERT_TAPS];
        self.shift_idx = 0;
        self.shift_phase = 0.0;
    }

    /// The layer's oscillator mode under the current params.
    pub fn mode(params: &[f32; NP], layer: usize) -> OscMode {
        OscMode::from_index(params[crate::params_gen::P_L1_OSC_MODE + layer * 66] as usize)
    }

    /// True when this layer contributes granular voices to the pool
    /// (Osc Mode == Granular, or Sample mode with Granular On).
    pub fn layer_is_granular(params: &[f32; NP], layer: usize) -> bool {
        let base = layer * 66;
        let mode = Self::mode(params, layer);
        mode == OscMode::Granular
            || (mode == OscMode::Sample
                && params[crate::params_gen::P_L1_GRANULAR_ON + base] > 0.5)
    }

    fn active_grains(&self) -> u32 {
        self.grains.iter().filter(|g| g.active).count() as u32
    }

    fn spawn_grain(&mut self, data_len: f64, centre: f64, spread: f64, len_samples: f32, rate: f64, jitter_semi: f32, pre_age: bool, lane: (f64, f32)) {
        if let Some(slot) = self.grains.iter_mut().find(|g| !g.active) {
            let r1 = rand01(&mut self.grain_seed);
            let r2 = rand01(&mut self.grain_seed);
            let r3 = rand01(&mut self.grain_seed);
            let len = (len_samples * (0.75 + 0.5 * r3)).max(16.0);
            slot.pos = (centre + (r1 as f64 * 2.0 - 1.0) * spread).rem_euclid(data_len.max(1.0));
            slot.inc = rate * lane.0 * 2f64.powf(((r2 * 2.0 - 1.0) * jitter_semi / 12.0) as f64);
            slot.ratio = lane.0;
            slot.gain = lane.1;
            slot.len = len as u32;
            slot.age = if pre_age { (rand01(&mut self.grain_seed) * len * 0.9) as u32 } else { 0 };
            slot.active = true;
            self.grains_spawned += 1;
        }
    }

    /// Render this layer's oscillator output (mono) into `out`.
    /// Per-block parameter reads; allocation-free per-sample loops.
    pub fn render(
        &mut self,
        params: &[f32; NP],
        layer: usize,
        ctx: &VoiceCtx,
        out: &mut [f32],
    ) {
        use crate::params_gen::*;
        let base = layer * 66;
        let g = |c: usize| params[c + base];
        let sr = ctx.sample_rate.max(1.0);
        let n = out.len();
        if n == 0 {
            return;
        }
        let block_secs = n as f32 / sr;
        self.block_count = self.block_count.wrapping_add(1);

        // ---- pitch: glide (7 modes) + coarse/fine + drift ----
        let target = ctx.note as f32 + g(P_L1_COARSE_TUNE) + (g(P_L1_FINE_TUNE) - 0.5);
        let glide_ms = g(P_L1_GLIDE_TIME) * g(P_L1_GLIDE_TIME) * 2000.0;
        let curve = g(P_L1_GLIDE_CURVE) as usize;
        let onset = self.note_onset;
        self.note_onset = false;
        if curve >= 5 {
            // Auto Bend Up (5) / Down (6): every note onset starts
            // displaced from the note and bends into it over Glide Time
            // — Up starts Bend Up semitones below and rises, Down starts
            // Bend Down semitones above and falls. Depth reuses the
            // layer's Bend Up/Down ranges (ENGINE-DELTA item 6: no new
            // parameters), so a zero range or zero Glide Time is exactly
            // the plain note. Original S-curve (smoothstep) trajectory:
            // gentle leave, gentle arrival, exact pitch at the end. It
            // is a note-onset bend, not a portamento: the previous note
            // plays no part, and the first note of a voice bends too.
            self.pitch_init = true;
            if onset {
                self.auto_bend_progress = 0.0;
            }
            if glide_ms <= 5.0 {
                self.auto_bend_progress = 1.0;
            }
            let p = self.auto_bend_progress.clamp(0.0, 1.0);
            let eased = p * p * (3.0 - 2.0 * p);
            self.glide_pitch = if curve == 5 {
                target - g(P_L1_BEND_UP).clamp(0.0, 12.0) * (1.0 - eased)
            } else {
                target + g(P_L1_BEND_DOWN).clamp(0.0, 12.0) * (1.0 - eased)
            };
            if glide_ms > 5.0 {
                self.auto_bend_progress = (p + block_secs * 1000.0 / glide_ms).min(1.0);
            }
            self.glide_progress = self.auto_bend_progress;
        } else if !self.pitch_init {
            self.glide_pitch = target;
            self.pitch_init = true;
        } else if glide_ms <= 5.0 {
            self.glide_pitch = target;
            self.glide_progress = 1.0;
        } else {
            match curve {
                0 => {
                    // Linear: constant semitone rate across the interval
                    // (glide_from holds the previous note, set in reset).
                    self.glide_progress = (self.glide_progress + block_secs * 1000.0 / glide_ms).min(1.0);
                    let note_from = self.glide_from;
                    let note_to = ctx.note as f32;
                    self.glide_pitch = note_from + (note_to - note_from) * self.glide_progress
                        + g(P_L1_COARSE_TUNE) + (g(P_L1_FINE_TUNE) - 0.5);
                }
                3 => {
                    // ARP Curve: exponential in the Hz domain.
                    let tau = (glide_ms / 3000.0).max(0.001);
                    let k = 1.0 - (-block_secs / tau).exp();
                    let cur_hz = midi_hz(self.glide_pitch);
                    let tgt_hz = midi_hz(target);
                    self.glide_pitch = 69.0 + 12.0 * ((cur_hz + (tgt_hz - cur_hz) * k) / 440.0).log2();
                }
                _ => {
                    // OB (1), Mini (2), Glissando (4): exponential approach,
                    // Mini with a shorter time constant.
                    let div = if curve == 2 { 5.0 } else { 3.0 };
                    let tau = (glide_ms / 1000.0 / div).max(0.001);
                    let k = 1.0 - (-block_secs / tau).exp();
                    self.glide_pitch += (target - self.glide_pitch) * k;
                }
            }
        }
        let mut eff_pitch = self.glide_pitch;
        if curve == 4 && glide_ms > 5.0 {
            eff_pitch = eff_pitch.round(); // Glissando: semitone steps
        }
        // ---- oscillator drift: slow bounded random walk ----
        if self.block_count % 16 == 1 {
            self.drift_target = rand01(&mut self.drift_seed) * 2.0 - 1.0;
        }
        self.drift_state += (self.drift_target - self.drift_state) * 0.04;
        self.drift_state = self.drift_state.clamp(-1.0, 1.0);
        let drift_semi = self.drift_state * ctx.drift.clamp(0.0, 1.0) * 0.5;
        eff_pitch += drift_semi;
        // ---- pitch bend: per-layer Bend Up/Down ranges ----
        eff_pitch += bend_offset(params, layer, ctx.bend);

        let hz = midi_hz(eff_pitch) as f64;
        let inc = hz / sr as f64; // cycles per sample
        let osc_level = g(P_L1_OSC_LEVEL).clamp(0.0, 1.0);
        let mode = Self::mode(params, layer);
        let granular = mode == OscMode::Granular || (mode == OscMode::Sample && g(P_L1_GRANULAR_ON) > 0.5);

        // ---- unison plan (per block) ----
        let uni_n = (g(P_L1_UNISON_VOICES) as usize).clamp(1, MAX_UNISON_VOICES);
        let uni_detune = g(P_L1_UNISON_DETUNE); // 0..1 → up to ±50 ct across the stack
        let uni_mix = g(P_L1_UNISON_MIX);
        let scatter_amt = g(P_L1_PHASE_SCATTER);
        let mut uni_ratio = [1.0f64; MAX_UNISON_VOICES];
        let mut uni_gain = [0.0f32; MAX_UNISON_VOICES];
        let mut uni_scatter = [0.0f64; MAX_UNISON_VOICES];
        {
            let mut norm = 0.0f32;
            for v in 0..uni_n {
                let frac = if uni_n > 1 { v as f32 / (uni_n - 1) as f32 - 0.5 } else { 0.0 };
                uni_ratio[v] = 2f64.powf((frac * uni_detune * 100.0 / 1200.0) as f64);
                let centre = uni_n > 1 && v == uni_n / 2;
                uni_gain[v] = if centre { 0.6 + 0.4 * uni_mix } else { 1.0 - 0.5 * uni_mix };
                norm += uni_gain[v] * uni_gain[v];
                let h = (self.voice_seed ^ (v as u32).wrapping_mul(0x85EB_CA6B)).wrapping_mul(0x27D4_EB2F);
                uni_scatter[v] = ((h >> 8) as f32 / 16_777_216.0) as f64 * scatter_amt as f64;
            }
            let norm = norm.sqrt().max(1e-6);
            for v in 0..uni_n {
                uni_gain[v] /= norm;
            }
        }

        // ---- harmonia plan (per block) ----
        // Package A: no Harmonia On switch — any level above zero is on,
        // all levels at zero is exactly the old off (and the default).
        let harm_on = [P_L1_HARM_1_LEVEL, P_L1_HARM_2_LEVEL, P_L1_HARM_3_LEVEL, P_L1_HARM_4_LEVEL]
            .iter().any(|&i| g(i) > 0.0);
        let mut harm_ratio = [1.0f64; HARMONIA_OSCS];
        let mut harm_level = [0.0f32; HARMONIA_OSCS];
        if harm_on {
            let iv = [P_L1_HARM_1_INTERVAL, P_L1_HARM_2_INTERVAL, P_L1_HARM_3_INTERVAL, P_L1_HARM_4_INTERVAL];
            let lv = [P_L1_HARM_1_LEVEL, P_L1_HARM_2_LEVEL, P_L1_HARM_3_LEVEL, P_L1_HARM_4_LEVEL];
            let dt = [P_L1_HARM_1_DETUNE, P_L1_HARM_2_DETUNE, P_L1_HARM_3_DETUNE, P_L1_HARM_4_DETUNE];
            for h in 0..HARMONIA_OSCS {
                let semi = g(iv[h]) + (g(dt[h]) - 0.5) / 12.0; // detune 0..1 → ±50 ct = ±0.5 st/12
                harm_ratio[h] = 2f64.powf((semi / 12.0) as f64);
                harm_level[h] = g(lv[h]);
            }
        }
        let harm_norm = if harm_on {
            (1.0 + harm_level.iter().map(|l| l * l).sum::<f32>()).sqrt()
        } else {
            1.0
        };

        // ---- per-mode render ----
        match mode {
            OscMode::Wavetable => {
                let wt_idx = (g(P_L1_WAVETABLE) as usize).min(WAVETABLE_COUNT - 1);
                // 0..220: the authored bank, unchanged (deterministic
                // fallback until a bank is installed). 220..638: the
                // generated tables, lazily built + LRU-cached.
                let wt = if wt_idx < BANK_WAVETABLE_COUNT {
                    match wt_bank_get(wt_idx) {
                        Some(w) => w,
                        None => fallback_wavetable_arc(),
                    }
                } else {
                    generated_wavetable_arc(wt_idx)
                };
                // position: per-block one-pole smoothing (modulated
                // positions arrive already summed in `params`)
                let pos_target = g(P_L1_WT_POSITION).clamp(0.0, 1.0) * (WT_FRAMES - 1) as f32;
                if !self.pos_init {
                    self.wt_position_smooth = pos_target;
                    self.pos_init = true;
                } else {
                    self.wt_position_smooth += (pos_target - self.wt_position_smooth) * 0.35;
                }
                let pos = self.wt_position_smooth;
                // mip level from the fastest (highest unison) increment
                let mut level = 0usize;
                let mut step = inc * uni_ratio[uni_n - 1].max(1.0) * WT_FRAME_SAMPLES as f64;
                while step > 1.0 && level < WT_MIP_LEVELS - 1 {
                    step *= 0.5;
                    level += 1;
                }
                let fp = wt.frame_pair(level, pos);
                for s in out.iter_mut() {
                    let mut acc = 0.0f32;
                    for v in 0..uni_n {
                        acc += uni_gain[v] * wt.read_block(level, fp, self.unison_phase[v] + uni_scatter[v]);
                        self.unison_phase[v] += inc * uni_ratio[v];
                        if self.unison_phase[v] > 1e6 {
                            self.unison_phase[v] %= 1.0;
                        }
                    }
                    if harm_on {
                        let mut hacc = 0.0f32;
                        for h in 0..HARMONIA_OSCS {
                            if harm_level[h] != 0.0 {
                                hacc += harm_level[h] * wt.read_block(level, fp, self.harmonia_phase[h]);
                            }
                            self.harmonia_phase[h] += inc * harm_ratio[h];
                            if self.harmonia_phase[h] > 1e6 {
                                self.harmonia_phase[h] %= 1.0;
                            }
                        }
                        acc = (acc + hacc) / harm_norm;
                    }
                    *s = acc;
                    self.wt_phase += inc;
                    if self.wt_phase > 1e6 {
                        self.wt_phase %= 1.0;
                    }
                }
            }
            OscMode::Synth => {
                let fm_amt = g(P_L1_FM_AMOUNT);
                let ratio = fm_ratio(g(P_L1_FM_RATIO)) as f64;
                let timbre = g(P_L1_TIMBRE_SHIFT);
                let mod_ratio = ratio * 2f64.powf(((timbre - 0.5) * 2.0) as f64);
                let ring = g(P_L1_RING_AMOUNT);
                let ws_amt = g(P_L1_WAVESHAPE_AMT);
                let ws_type = g(P_L1_WAVESHAPE_TYPE) as usize;
                let two_pi = 2.0 * std::f64::consts::PI;
                for s in out.iter_mut() {
                    let mut acc = 0.0f32;
                    for v in 0..uni_n {
                        let ph = if v == 0 { self.carrier_phase } else { self.unison_phase[v] };
                        // unison voices beyond the main are plain detuned
                        // carriers; the main voice carries the full
                        // FM/ring structure (mod_phase is main-only state)
                        let val = if v == 0 {
                            let m = (two_pi * self.mod_phase).sin() as f32;
                            let fm = (two_pi * self.carrier_phase + (fm_amt * 5.0 * m) as f64).sin() as f32;
                            let ringed = (two_pi * self.carrier_phase).sin() as f32 * m;
                            fm * (1.0 - ring) + ringed * ring
                        } else {
                            (two_pi * ph).sin() as f32
                        };
                        acc += uni_gain[v] * val;
                        let adv = inc * uni_ratio[v];
                        if v == 0 {
                            self.carrier_phase += adv;
                            self.mod_phase += adv * mod_ratio;
                        } else {
                            self.unison_phase[v] += adv;
                        }
                    }
                    if harm_on {
                        let mut hacc = 0.0f32;
                        for h in 0..HARMONIA_OSCS {
                            if harm_level[h] != 0.0 {
                                hacc += harm_level[h] * (two_pi * self.harmonia_phase[h]).sin() as f32;
                            }
                            self.harmonia_phase[h] += inc * harm_ratio[h];
                        }
                        acc = (acc + hacc) / harm_norm;
                    }
                    *s = waveshape(acc, ws_amt, ws_type);
                    if self.carrier_phase > 1e6 {
                        self.carrier_phase %= 1.0;
                        self.mod_phase %= 1.0;
                    }
                    for v in 1..uni_n {
                        if self.unison_phase[v] > 1e6 {
                            self.unison_phase[v] %= 1.0;
                        }
                    }
                    for h in 0..HARMONIA_OSCS {
                        if self.harmonia_phase[h] > 1e6 {
                            self.harmonia_phase[h] %= 1.0;
                        }
                    }
                }
            }
            OscMode::Sample | OscMode::Granular if granular => {
                // Omni3 blend: granular + unison + Harmonia at once.
                // The lanes are this block's unison voices plus every
                // Harmonia oscillator with a level above zero, carrying
                // the same ratios/gains the other engines use (Harmonia
                // norm included); the grain pool is shared across them
                // inside the one grant, never multiplied by lane count.
                // A plain layer is one lane at (1.0, 1.0) — byte-identical
                // to the pre-blend granular render.
                let mut lanes = [(1.0f64, 0.0f32); MAX_GRAIN_LANES];
                let mut lane_n = 0usize;
                for v in 0..uni_n {
                    lanes[lane_n] = (uni_ratio[v], uni_gain[v] / harm_norm);
                    lane_n += 1;
                }
                if harm_on {
                    for h in 0..HARMONIA_OSCS {
                        if harm_level[h] > 0.0 {
                            lanes[lane_n] = (harm_ratio[h], harm_level[h] / harm_norm);
                            lane_n += 1;
                        }
                    }
                }
                // fills `out` unscaled; the shared frequency-shifter +
                // Osc Level tail below applies to granular layers too
                self.render_granular(params, layer, ctx, out, hz, &lanes[..lane_n]);
            }
            OscMode::Sample => {
                let src = g(P_L1_SOUNDSOURCE) as usize;
                let pick = select_samples(src, ctx.note, ctx.velocity);
                let (data_lo, data_hi, root) = match (sample_bank_get(pick.lo), sample_bank_get(pick.hi)) {
                    (Some(a), Some(b)) => (a, b, pick.root_midi as f32),
                    _ => {
                        let f = fallback_source_arc(src);
                        (f.clone(), f, SOURCE_INFO[src % BANK_SOURCE_COUNT].mid_root as f32)
                    }
                };
                let rate = 2f64.powf(((eff_pitch - root) / 12.0) as f64) * (data_lo.sample_rate as f64 / sr as f64);
                let mix = pick.hi_mix;
                for s in out.iter_mut() {
                    let mut acc = 0.0f32;
                    for v in 0..uni_n {
                        let pos = if v == 0 { self.sample_pos } else { self.unison_phase[v] };
                        let a = read_loop(&data_lo, pos);
                        let val = if mix > 0.0 {
                            a * (1.0 - mix) + read_loop(&data_hi, pos) * mix
                        } else {
                            a
                        };
                        acc += uni_gain[v] * val;
                        let adv = rate * uni_ratio[v];
                        if v == 0 {
                            self.sample_pos += adv;
                        } else {
                            self.unison_phase[v] += adv;
                        }
                    }
                    if harm_on {
                        let mut hacc = 0.0f32;
                        for h in 0..HARMONIA_OSCS {
                            if harm_level[h] != 0.0 {
                                let a = read_loop(&data_lo, self.harmonia_phase[h]);
                                let val = if mix > 0.0 {
                                    a * (1.0 - mix) + read_loop(&data_hi, self.harmonia_phase[h]) * mix
                                } else {
                                    a
                                };
                                hacc += harm_level[h] * val;
                            }
                            self.harmonia_phase[h] += rate * harm_ratio[h];
                        }
                        acc = (acc + hacc) / harm_norm;
                    }
                    *s = acc;
                }
            }
            OscMode::Granular => unreachable!("granular handled above"),
        }

        // ---- per-layer frequency shifter (keyboard-tracking, SSB) ----
        let shift_hz = (g(P_L1_FREQ_SHIFT) - 0.5) * 2000.0; // ±1000 Hz at C4
        if shift_hz.abs() >= 0.5 {
            let track = (hz / 261.626).clamp(0.25, 4.0);
            let eff_shift = shift_hz as f64 * track;
            // Hilbert coefficients (per block, only while active)
            for k in 0..HILBERT_TAPS {
                let m = k as i32 - (HILBERT_TAPS / 2) as i32;
                let win = 0.54 - 0.46 * (2.0 * std::f32::consts::PI * k as f32 / (HILBERT_TAPS - 1) as f32).cos();
                self.hilbert[k] = if m % 2 != 0 { (2.0 / (std::f32::consts::PI * m as f32)) * win } else { 0.0 };
            }
            let centre = HILBERT_TAPS / 2;
            for s in out.iter_mut() {
                self.shift_buf[self.shift_idx] = *s;
                let mut quad = 0.0f32;
                for k in 0..HILBERT_TAPS {
                    let idx = (self.shift_idx + HILBERT_TAPS - k) % HILBERT_TAPS;
                    quad += self.hilbert[k] * self.shift_buf[idx];
                }
                let delayed = self.shift_buf[(self.shift_idx + HILBERT_TAPS - centre) % HILBERT_TAPS];
                let ph = 2.0 * std::f64::consts::PI * self.shift_phase;
                *s = delayed * ph.cos() as f32 - quad * ph.sin() as f32;
                self.shift_phase += eff_shift / sr as f64;
                if self.shift_phase > 1.0 {
                    self.shift_phase -= 1.0;
                }
                self.shift_idx = (self.shift_idx + 1) % HILBERT_TAPS;
            }
        }

        for s in out.iter_mut() {
            *s *= osc_level;
        }
    }

    /// Granular engine: Hann grains, Catmull-Rom reads, strictly within
    /// `ctx.grain_grant`. `lanes` are the unison + Harmonia (ratio, gain)
    /// lanes blended simultaneously: spawns round-robin over the lanes,
    /// so each lane holds an equal share of the *one* granted pool and
    /// its gain carries the mix (equal counts make lane power follow
    /// gain squared, as in the sample engine). Richer stacking therefore
    /// means thinner clouds per lane — the allocator's 512-grain patch
    /// cap and this voice's grant are the ceiling, never lane count ×
    /// grant. Grains keep the lane they were spawned for until they
    /// expire, so a mid-note lane change crossfades naturally. Grain
    /// position jitter already scatters phase, so Phase Scatter adds no
    /// extra offset here. Fills `out` unscaled — the caller's shared
    /// frequency-shifter + Osc Level tail applies.
    fn render_granular(
        &mut self,
        params: &[f32; NP],
        layer: usize,
        ctx: &VoiceCtx,
        out: &mut [f32],
        hz: f64,
        lanes: &[(f64, f32)],
    ) {
        use crate::params_gen::*;
        let base = layer * 66;
        let g = |c: usize| params[c + base];
        let sr = ctx.sample_rate.max(1.0);
        let grant = ctx.grain_grant.min(MAX_GRAINS as u32);
        let src = g(P_L1_SOUNDSOURCE) as usize;

        // source data: Texture variant first, else v88 multisample,
        // else the synthesized fallback.
        let (data, root) = {
            let tex = texture_entry(src).and_then(|e| sample_bank_get(e).map(|d| (d, SAMPLE_INDEX[e].root_midi)));
            match tex {
                Some((d, r)) => (d, r as f32),
                None => match sample_bank_get(select_samples(src, ctx.note, 88.0 / 127.0).lo) {
                    Some(d) => (d, SOURCE_INFO[src % BANK_SOURCE_COUNT].mid_root as f32),
                    None => (fallback_source_arc(src), SOURCE_INFO[src % BANK_SOURCE_COUNT].mid_root as f32),
                },
            }
        };
        let data_len = data.samples.len() as f64;
        if data_len < 8.0 || grant == 0 {
            // grant 0 → silence, and any live grains are retired now
            for gr in self.grains.iter_mut() {
                gr.active = false;
            }
            self.grains_active = 0;
            for s in out.iter_mut() {
                *s = 0.0;
            }
            return;
        }

        // grant shrank below the live count: retire the oldest grains
        let mut active = self.active_grains();
        if active > grant {
            let mut order: Vec<usize> = (0..MAX_GRAINS).filter(|&i| self.grains[i].active).collect();
            order.sort_by_key(|&i| std::cmp::Reverse(self.grains[i].age));
            for &i in order.iter().take((active - grant) as usize) {
                self.grains[i].active = false;
            }
            active = grant;
        }

        let size_ms = 10.0 * 100f32.powf(g(P_L1_GRAIN_SIZE)); // 10..1000 ms, log
        let grain_len = (size_ms * 0.001 * sr).max(16.0);
        let centre = g(P_L1_GRAIN_POSITION) as f64 * (data_len - grain_len as f64).max(0.0);
        let spread = g(P_L1_GRAIN_SPREAD) as f64 * data_len * 0.25;
        let jitter_semi = g(P_L1_GRAIN_PITCH_JIT) * 2.0; // up to ±2 st
        let base_rate = (hz / midi_hz(root) as f64) * (data.sample_rate as f64 / sr as f64);
        // spawn rate that sustains exactly the granted count
        let rate_per_sample = grant as f32 / grain_len;

        let lanes: &[(f64, f32)] = if lanes.is_empty() { &[(1.0, 1.0)] } else { lanes };
        if self.grain_fill {
            self.grain_fill = false;
            for _ in 0..grant {
                let lane = lanes[self.grain_lane_cursor % lanes.len()];
                self.grain_lane_cursor = self.grain_lane_cursor.wrapping_add(1);
                self.spawn_grain(data_len, centre, spread, grain_len, base_rate, jitter_semi, true, lane);
            }
            active = self.active_grains();
        }

        // Lane gains are power-normalised as a set (unison gains square-
        // sum to 1; Harmonia divides through harm_norm), and each lane
        // holds active/lanes grains, so the cloud's level is held by
        // scaling with sqrt(lanes/active) — one lane is the old norm.
        let norm = 0.9 * (lanes.len() as f32).sqrt() / (active.max(1) as f32).sqrt();
        for s in out.iter_mut() {
            self.grain_cursor += rate_per_sample;
            while self.grain_cursor >= 1.0 {
                self.grain_cursor -= 1.0;
                if self.active_grains() < grant {
                    let lane = lanes[self.grain_lane_cursor % lanes.len()];
                    self.grain_lane_cursor = self.grain_lane_cursor.wrapping_add(1);
                    self.spawn_grain(data_len, centre, spread, grain_len, base_rate, jitter_semi, false, lane);
                }
            }
            let mut acc = 0.0f32;
            for gr in self.grains.iter_mut() {
                if !gr.active {
                    continue;
                }
                let t = gr.age as f32 / gr.len.max(1) as f32;
                let hann = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * t).cos();
                acc += data.read_catmull(gr.pos) * hann * gr.gain;
                gr.pos += gr.inc;
                gr.age += 1;
                if gr.age >= gr.len {
                    gr.active = false;
                }
            }
            *s = acc * norm;
        }
        self.grains_active = self.active_grains();
    }
}

/// Whole-file loop read with a linear crossfade over the last
/// [`SAMPLE_LOOP_XFADE`] samples into the head (loop length shortens by
/// the crossfade, so the wrap is continuous).
fn read_loop(data: &SampleData, pos: f64) -> f32 {
    let n = data.samples.len();
    if n <= SAMPLE_LOOP_XFADE * 2 {
        return data.read_linear(pos);
    }
    let loop_len = (n - SAMPLE_LOOP_XFADE) as f64;
    let p = wrap_len(pos, loop_len);
    let xf_start = loop_len - SAMPLE_LOOP_XFADE as f64;
    if p >= xf_start {
        let w = ((p - xf_start) / SAMPLE_LOOP_XFADE as f64) as f32;
        let a = data.read_wrapped(p);
        let b = data.read_wrapped(p - xf_start);
        a * (1.0 - w) + b * w
    } else {
        data.read_wrapped(p)
    }
}

fn waveshape(x: f32, amt: f32, typ: usize) -> f32 {
    if amt <= 0.001 {
        return x;
    }
    let drive = 1.0 + amt * 7.0;
    let y = x * drive;
    let shaped = match typ {
        0 => y.tanh(),                                    // Soft Clip
        1 => y.clamp(-1.0, 1.0),                          // Hard Clip
        2 => fold(y),                                     // Foldback
        3 => y / (1.0 + y.abs()) * 1.6,                   // Tube (soft asym sat, normalised)
        4 => y.abs(),                                     // Rectify
        _ => {
            // Bit Crush: 8 → 2 bits across the amount range
            let steps = 2f32.powf(8.0 - amt * 6.0);
            (y * steps).round() / steps
        }
    };
    let comp = if typ == 4 { 0.7 } else { 1.0 / drive.sqrt() };
    (1.0 - amt) * x + amt * shaped * comp
}

fn fold(x: f32) -> f32 {
    let t = (x + 1.0).rem_euclid(4.0);
    if t < 2.0 {
        t - 1.0
    } else {
        3.0 - t
    }
}

// ------------------------------------------- generated wavetables (220..638)
//
// Original AC3 tables, generated in code: no third-party wavetable,
// sample or preset data anywhere in the recipe. Each table is band-
// limited spectral synthesis — a harmonic magnitude/phase recipe per
// frame, realised with a 2048-point inverse FFT — so every frame is
// exactly periodic, DC-free by construction, and morphs smoothly
// (phases are held across frames; only magnitudes travel). The family
// follows the menu name (the surface cycles Formant, Analog, Digital,
// Vocal, Metal, Glass, PWM, Sync, Waves, Spectral, Choir, Grain,
// Pulse, Saw, Square, Tri), and the table index seeds the recipe, so
// a table is the same table on every load. Built lazily on first use
// (one table is 64 small FFTs) and kept in a bounded LRU cache.

static GENERATED_WT: Mutex<Vec<(usize, Arc<Wavetable>)>> = Mutex::new(Vec::new());

fn generated_wavetable_arc(index: usize) -> Arc<Wavetable> {
    {
        let mut cache = GENERATED_WT.lock().unwrap();
        if let Some(i) = cache.iter().position(|(k, _)| *k == index) {
            let hit = cache.remove(i);
            let wt = hit.1.clone();
            cache.push(hit); // most-recently-used at the back
            return wt;
        }
    }
    // generate outside the lock, then re-check (another voice may have
    // seated the same table meanwhile)
    let wt = Arc::new(generate_wavetable(index));
    let mut cache = GENERATED_WT.lock().unwrap();
    if let Some((_, seated)) = cache.iter().find(|(k, _)| *k == index) {
        return seated.clone();
    }
    cache.push((index, wt.clone()));
    while cache.len() > GENERATED_WT_CACHE {
        cache.remove(0);
    }
    wt
}

/// Build + cache a generated table ahead of use (patch load / parameter
/// set), so the first rendered block never pays the one-time generation
/// (~6 ms a table measured in release on the desk VM). No-op for bank
/// entries and out-of-range indices. Render also builds lazily if this
/// was never called.
pub fn prewarm_generated_wavetable(index: usize) {
    if (BANK_WAVETABLE_COUNT..WAVETABLE_COUNT).contains(&index) {
        generated_wavetable_arc(index);
    } else if index < BANK_WAVETABLE_COUNT {
        let _ = wt_bank_get(index); // lazy bank: decode at patch load, not first block
    }
}

/// In-place inverse FFT (positive exponent, unscaled), power-of-two len.
fn ifft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if j > i {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2usize;
    while len <= n {
        let ang = 2.0 * std::f32::consts::PI / len as f32;
        let (wlr, wli) = (ang.cos(), ang.sin());
        for base in (0..n).step_by(len) {
            let (mut wr, mut wi) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (a, b) = (base + k, base + k + len / 2);
                let tr = re[b] * wr - im[b] * wi;
                let ti = re[b] * wi + im[b] * wr;
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let nwr = wr * wlr - wi * wli;
                wi = wr * wli + wi * wlr;
                wr = nwr;
            }
        }
        len *= 2;
    }
}

/// Bessel J_n(x) by series — the Waves family's FM sideband law.
fn bessel_j(n: usize, x: f32) -> f32 {
    let mut term = 1.0f64;
    for k in 1..=n {
        term *= (x as f64 / 2.0) / k as f64;
    }
    let (mut sum, mut k) = (term, 1usize);
    while k <= 24 && term.abs() > 1e-12 {
        term *= -(x as f64 * x as f64 / 4.0) / (k as f64 * (k + n) as f64);
        sum += term;
        k += 1;
    }
    sum as f32
}

/// Build menu table `index` (220..638). Deterministic in the index.
fn generate_wavetable(index: usize) -> Wavetable {
    const HMAX: usize = 384;
    let family = index % 16;
    let mut seed = 0xAC30_0000u32 ^ (index as u32).wrapping_mul(2_654_435_761);
    let mut r = [0.0f32; 8];
    for v in r.iter_mut() {
        *v = rand01(&mut seed);
    }
    // per-harmonic seeded weights + phases, held across frames so the
    // morph travels magnitudes only (no phase churn between frames)
    let mut weight = [0.0f32; HMAX + 1];
    let mut phase = [0.0f32; HMAX + 1];
    for h in 1..=HMAX {
        weight[h] = rand01(&mut seed);
        let u = rand01(&mut seed) * 2.0 - 1.0;
        phase[h] = match family {
            // classic shapes stay phase-coherent, as the shapes demand
            6 | 12 | 13 | 14 | 15 => 0.0,
            // scattered families: full random phase
            2 | 4 | 5 | 9 | 11 => u * std::f32::consts::PI,
            // voiced families: a little scatter, growing with harmonic
            _ => u * (0.15 + 0.5 * r[7]) * (h as f32 / 24.0).min(1.0),
        };
    }
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let elerp = |a: f32, b: f32, t: f32| a * (b / a).powf(t); // log-domain travel
    let peak = |h: f32, centre: f32, width: f32| {
        let d = (h / centre).log2() / width;
        (-0.5 * d * d).exp()
    };
    let lowpass = |h: f32, cutoff: f32| 1.0 / (1.0 + (h / cutoff).powi(4));

    let mut frames = vec![0.0f32; WT_FRAMES * WT_FRAME_SAMPLES];
    let (mut re, mut im) = (vec![0.0f32; WT_FRAME_SAMPLES], vec![0.0f32; WT_FRAME_SAMPLES]);
    for f in 0..WT_FRAMES {
        let t = f as f32 / (WT_FRAMES - 1) as f32;
        re.iter_mut().for_each(|v| *v = 0.0);
        im.iter_mut().for_each(|v| *v = 0.0);
        for h in 1..=HMAX {
            let hf = h as f32;
            let odd = h % 2 == 1;
            let amp = match family {
                0 => {
                    // Formant: two travelling peaks over a soft saw bed
                    let c1 = elerp(2.0 + 3.0 * r[0], 6.0 + 10.0 * r[1], t);
                    let c2 = elerp(9.0 + 10.0 * r[2], 24.0 + 40.0 * r[3], t);
                    (0.30 + 1.6 * peak(hf, c1, 0.45 + 0.4 * r[4]) + 1.1 * peak(hf, c2, 0.35 + 0.35 * r[5]))
                        / hf.powf(0.55 + 0.25 * r[6])
                }
                1 => {
                    // Analog: saw through a sweeping lowpass, odd/even lean
                    let lean = if odd { 1.0 } else { 0.55 + 0.45 * r[2] };
                    lean / hf.powf(0.85 + 0.30 * r[0])
                        * lowpass(hf, elerp(5.0 + 9.0 * r[1], 70.0 + 180.0 * r[3], t))
                }
                2 => {
                    // Digital: comb-spaced partials, seeded weights; the
                    // comb fills in as the position rises
                    let k = 2 + (r[0] * 5.0) as usize; // 2..6
                    let on = h == 1 || h % k == 0;
                    let floor = lerp(0.04, 0.35 + 0.4 * r[4], t);
                    (if on { 1.0 } else { floor }) * (0.35 + 0.65 * weight[h])
                        / hf.powf(0.6 + 0.4 * r[1])
                        * lowpass(hf, elerp(16.0 + 24.0 * r[2], 90.0 + 200.0 * r[3], t))
                }
                3 => {
                    // Vocal: three formants travelling between two
                    // vowel-like seats (harmonic-number centres)
                    const SEATS: [[f32; 3]; 5] = [
                        [3.0, 9.0, 22.0], [2.0, 14.0, 28.0], [4.0, 7.0, 18.0],
                        [2.5, 5.0, 16.0], [5.0, 11.0, 26.0],
                    ];
                    let a = SEATS[(r[0] * 5.0) as usize % 5];
                    let b = SEATS[((r[0] * 5.0) as usize + 1 + (r[1] * 4.0) as usize) % 5];
                    let scale = 0.8 + 0.5 * r[2];
                    let mut v = 0.22;
                    for i in 0..3 {
                        v += [1.5, 1.1, 0.7][i] * peak(hf, elerp(a[i], b[i], t) * scale, 0.32 + 0.2 * r[3]);
                    }
                    v / hf.powf(0.5 + 0.3 * r[4])
                }
                4 => {
                    // Metal: narrow high clusters on a firm fundamental,
                    // clusters climbing with position
                    let mut v = if h == 1 { 0.85 } else { 0.05 };
                    for i in 0..4 {
                        let c = (4.0 + 7.0 * r[i]) * (2.2f32).powi(i as i32) * elerp(0.8, 1.5 + r[5], t);
                        v += (1.2 - 0.18 * i as f32) * peak(hf, c, 0.10 + 0.10 * r[6]);
                    }
                    v / hf.powf(0.25 + 0.25 * r[7])
                }
                5 => {
                    // Glass: sine fundamental, sparse bright partials
                    // blooming in
                    let mut v = if h == 1 { 1.0 } else { 0.0 };
                    for i in 0..3 {
                        let c = (6.0 + 10.0 * r[i]) * (2.6f32).powi(i as i32);
                        v += t * (0.8 - 0.15 * i as f32) * peak(hf, c, 0.07 + 0.08 * r[4]);
                    }
                    v + lerp(0.0, 0.10 + 0.15 * r[5], t) / hf.powf(1.2)
                }
                6 => {
                    // PWM: true pulse spectrum, duty travelling from
                    // near-square to narrow (sign carried in the amp)
                    let duty = lerp(0.40 + 0.09 * r[0], 0.06 + 0.12 * r[1], t);
                    (std::f32::consts::PI * hf * duty).sin() / hf
                        * lowpass(hf, 120.0 + 200.0 * r[2])
                }
                7 => {
                    // Sync: a resonant peak sweeping up the harmonic
                    // series over a saw bed
                    let c = elerp(1.8 + 1.5 * r[0], 9.0 + 22.0 * r[1], t);
                    (0.25 + 2.4 * peak(hf, c, 0.16 + 0.18 * r[2])) / hf.powf(0.5 + 0.3 * r[3])
                }
                8 => {
                    // Waves: FM sideband law, index opening with position
                    if h > 80 {
                        0.0
                    } else {
                        let beta = lerp(0.4 + r[0], 4.0 + 7.0 * r[1], t);
                        let v = bessel_j(h - 1, beta) + 0.6 * bessel_j(h + 1, beta);
                        (if h == 1 { v + 0.35 } else { v }) * (0.7 + 0.6 * r[2])
                            / hf.powf(0.15 * r[3])
                    }
                }
                9 => {
                    // Spectral: seeded harmonic field, tilt travelling
                    // dark to bright
                    (0.15 + weight[h] * weight[h])
                        / hf.powf(lerp(1.5 + 0.5 * r[0], 0.35 + 0.35 * r[1], t))
                        * lowpass(hf, elerp(10.0 + 14.0 * r[2], 110.0 + 220.0 * r[3], t))
                }
                10 => {
                    // Choir: low formants, odd-leaning, soft top
                    let c1 = elerp(2.0 + 2.0 * r[0], 4.0 + 4.0 * r[1], t);
                    let c2 = elerp(7.0 + 5.0 * r[2], 12.0 + 10.0 * r[3], t);
                    let lean = if odd { 1.0 } else { 0.45 + 0.35 * r[4] };
                    lean * (0.35 + 1.3 * peak(hf, c1, 0.5) + 0.8 * peak(hf, c2, 0.4))
                        / hf.powf(0.8 + 0.3 * r[5])
                }
                11 => {
                    // Grain: narrow bands drifting, fundamental anchor
                    let mut v = if h == 1 { 0.7 } else { 0.03 };
                    for i in 0..3 {
                        let c = (3.0 + 6.0 * r[i]) * (3.0f32).powi(i as i32) * elerp(0.7, 1.8 + r[4], t);
                        v += (1.1 - 0.2 * i as f32) * peak(hf, c, 0.13 + 0.12 * r[5]) * (0.4 + 0.6 * weight[h]);
                    }
                    v / hf.powf(0.3 + 0.3 * r[6])
                }
                12 => {
                    // Pulse: fixed narrow duty, brightness travelling
                    let duty = 0.05 + 0.15 * r[0];
                    (std::f32::consts::PI * hf * duty).sin() / hf
                        * lowpass(hf, elerp(9.0 + 12.0 * r[1], 130.0 + 220.0 * r[2], t))
                }
                13 => {
                    // Saw: rolloff + cutoff sweep variants
                    1.0 / hf.powf(0.9 + 0.25 * r[0])
                        * lowpass(hf, elerp(6.0 + 10.0 * r[1], 140.0 + 240.0 * r[2], t))
                }
                14 => {
                    // Square: odd series with a little even leakage
                    let v = if odd { 1.0 } else { 0.08 * r[3] };
                    v / hf.powf(0.9 + 0.3 * r[0])
                        * lowpass(hf, elerp(7.0 + 10.0 * r[1], 110.0 + 220.0 * r[2], t))
                }
                _ => {
                    // Tri: odd series, alternating sign, rolloff opening
                    if !odd {
                        0.02 * r[3] / hf.powf(2.0)
                    } else {
                        let sign = if ((h - 1) / 2) % 2 == 0 { 1.0 } else { -1.0 };
                        sign / hf.powf(lerp(2.2 + 0.4 * r[0], 1.2 + 0.4 * r[1], t))
                    }
                }
            };
            if amp != 0.0 {
                // amp*sin(2*pi*h*n/N + phase) as a conjugate bin pair
                let a = phase[h] - std::f32::consts::FRAC_PI_2;
                re[h] = 0.5 * amp * a.cos();
                im[h] = 0.5 * amp * a.sin();
                re[WT_FRAME_SAMPLES - h] = re[h];
                im[WT_FRAME_SAMPLES - h] = -im[h];
            }
        }
        ifft(&mut re, &mut im);
        // seat the frame at the bank's own ceiling (peak 0.9)
        let peak_v = re.iter().fold(0.0f32, |m, &v| m.max(v.abs())).max(1e-9);
        let dst = &mut frames[f * WT_FRAME_SAMPLES..(f + 1) * WT_FRAME_SAMPLES];
        for (d, &v) in dst.iter_mut().zip(re.iter()) {
            *d = v / peak_v * 0.9;
        }
    }
    Wavetable::from_frames(frames)
}

fn fallback_wavetable_arc() -> Arc<Wavetable> {
    static WT: OnceLock<Arc<Wavetable>> = OnceLock::new();
    WT.get_or_init(|| Arc::new(fallback_wavetable_clone())).clone()
}

// The OnceLock fallback above stores its table inside an Arc; the plain
// fallback builder below builds the same table for tests.
fn fallback_wavetable_clone() -> Wavetable {
    let mut frames = vec![0.0f32; WT_FRAMES * WT_FRAME_SAMPLES];
    for f in 0..WT_FRAMES {
        let t = f as f32 / (WT_FRAMES - 1) as f32;
        for i in 0..WT_FRAME_SAMPLES {
            let ph = i as f32 / WT_FRAME_SAMPLES as f32;
            let mut s = 0.0f32;
            for h in 1..=24u32 {
                let hf = h as f32;
                let odd_boost = if h % 2 == 1 { 1.0 } else { 1.0 - t };
                let amp = odd_boost / hf * (1.0 - 0.4 * t * (hf / 24.0));
                s += amp * (2.0 * std::f32::consts::PI * hf * ph).sin();
            }
            frames[f * WT_FRAME_SAMPLES + i] = s * 0.35;
        }
    }
    Wavetable::from_frames(frames)
}

fn fallback_source_arc(source: usize) -> Arc<SampleData> {
    static SRC: OnceLock<Vec<Arc<SampleData>>> = OnceLock::new();
    let all = SRC.get_or_init(|| {
        SOURCE_INFO
            .iter()
            .map(|info| {
                let hz = midi_hz(info.mid_root as f32);
                let sr = 44100.0f32;
                let n = (sr * 1.5) as usize;
                let mut v = Vec::with_capacity(n);
                for i in 0..n {
                    let t = i as f32 / sr;
                    let env = (-3.0 * t).exp();
                    let ph = hz * t;
                    let s = (2.0 * std::f32::consts::PI * ph).sin()
                        + 0.5 * (4.0 * std::f32::consts::PI * ph).sin()
                        + 0.25 * (6.0 * std::f32::consts::PI * ph).sin();
                    v.push(s * 0.4 * env);
                }
                Arc::new(SampleData { samples: v, sample_rate: sr })
            })
            .collect()
    });
    all[source % BANK_SOURCE_COUNT].clone()
}

/// Bank state is process-wide; serialise every test (in any module)
/// that installs a bank or renders — render output depends on the
/// installed bank. Integration: lib.rs tests take this lock too.
#[cfg(test)]
pub(crate) static BANK_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

// ------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params_gen::*;

    fn lib_dir() -> Option<std::path::PathBuf> {
        if let Ok(d) = std::env::var("OMINOUS_LIBRARY_DIR") {
            return Some(std::path::PathBuf::from(d));
        }
        let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tetra-library-data");
        if p.join("manifest.json").exists() {
            Some(p)
        } else {
            None
        }
    }

    /// DEFAULTS with layer 0 normalised for oscillator tests: no glide,
    /// full osc level, single unison voice, no freq shift. (Coarse Tune
    /// defaults to 0 in the surface since the integration fix — the
    /// explicit write below is kept as belt-and-braces.)
    fn test_params() -> [f32; NP] {
        let mut p = DEFAULTS;
        for l in 0..4 {
            let b = l * 66;
            p[P_L1_COARSE_TUNE + b] = 0.0;
            p[P_L1_GLIDE_TIME + b] = 0.0;
            p[P_L1_OSC_LEVEL + b] = 1.0;
            p[P_L1_UNISON_VOICES + b] = 1.0;
            p[P_L1_FREQ_SHIFT + b] = 0.5;
            p[P_L1_FM_AMOUNT + b] = 0.0;
            p[P_L1_RING_AMOUNT + b] = 0.0;
            p[P_L1_WAVESHAPE_AMT + b] = 0.0;
        }
        p
    }

    fn ctx(note: u8, vel: f32, grant: u32) -> VoiceCtx {
        VoiceCtx { sample_rate: 44100.0, note, velocity: vel, grain_grant: grant, drift: 0.0, bend: 0.0 }
    }

    fn ctx_bend(note: u8, vel: f32, bend: f32) -> VoiceCtx {
        VoiceCtx { bend, ..ctx(note, vel, 0) }
    }

    fn render_blocks(osc: &mut LayerOsc, p: &[f32; NP], c: &VoiceCtx, blocks: usize, block: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(blocks * block);
        let mut buf = vec![0.0f32; block];
        for _ in 0..blocks {
            osc.render(p, 0, c, &mut buf);
            out.extend_from_slice(&buf);
        }
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|s| s * s).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    fn goertzel(x: &[f32], sr: f32, hz: f32) -> f32 {
        let w = 2.0 * std::f32::consts::PI * hz / sr;
        let cw = w.cos();
        let coeff = 2.0 * cw;
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        for &v in x {
            let s0 = v + coeff * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        ((s1 * s1 + s2 * s2 - coeff * s1 * s2).max(0.0)).sqrt() / x.len() as f32
    }

    #[test]
    fn bank_index_matches_manifest() {
        assert_eq!(WT_INDEX.len(), 220);
        assert_eq!(SOURCE_INFO.len(), 24);
        assert_eq!(SAMPLE_INDEX.len(), 897);
        let mut total = 0usize;
        for (si, info) in SOURCE_INFO.iter().enumerate() {
            total += info.entry_count as usize;
            let span = &SAMPLE_INDEX[info.first_entry as usize..(info.first_entry + info.entry_count) as usize];
            assert!(span.iter().all(|e| e.source as usize == si));
            // exactly one texture variant per source
            assert_eq!(span.iter().filter(|e| e.kind == SampleKind::Texture).count(), 1, "{}", info.slug);
            assert_eq!(SAMPLE_INDEX[info.texture_entry as usize].kind, SampleKind::Texture);
            // roots at minor thirds (3 st) among multisamples
            let mut roots: Vec<u8> = span.iter().filter(|e| e.kind == SampleKind::Multisample).map(|e| e.root_midi).collect();
            roots.sort();
            roots.dedup();
            for w in roots.windows(2) {
                assert_eq!(w[1] - w[0], 3, "{} root spacing", info.slug);
            }
            // velocity layers are exactly {55, 88, 120}
            let mut vels: Vec<u8> = span.iter().filter(|e| e.kind == SampleKind::Multisample).map(|e| e.velocity).collect();
            vels.sort();
            vels.dedup();
            assert_eq!(vels, vec![55, 88, 120], "{}", info.slug);
        }
        assert_eq!(total, 897);
    }

    #[test]
    fn wtb_parse_and_real_bank_load() {
        let _lk = BANK_LOCK.lock().unwrap();
        clear_bank();
        // synthetic error paths
        assert!(matches!(parse_wtb(b"XXXX................"), Err(BankError::BadMagic)));
        assert!(matches!(parse_wtb(b"TWT1"), Err(BankError::Truncated)));
        let Some(dir) = lib_dir() else { return };
        // all 220 real tables parse + install
        for (i, info) in WT_INDEX.iter().enumerate() {
            let bytes = std::fs::read(dir.join("wavetables").join(info.file)).unwrap();
            assert_eq!(bytes.len(), 524_304, "{}", info.file);
            let wt = parse_wtb(&bytes).unwrap();
            let peak = wt.mips[0].iter().fold(0.0f32, |a, &b| a.max(b.abs()));
            assert!(peak <= 0.9001, "{} peak {}", info.file, peak);
            install_wavetable(i, wt);
        }
        let (wt_n, _, _) = bank_stats();
        assert_eq!(wt_n, 220);
        // every soundsource file listed in the index exists on disk, and
        // two full sources decode through the WAV parser
        let mut files = 0usize;
        for (si, info) in SOURCE_INFO.iter().enumerate() {
            for e in &SAMPLE_INDEX[info.first_entry as usize..(info.first_entry + info.entry_count) as usize] {
                let path = dir.join("soundsources").join(info.slug).join(e.file);
                assert!(path.exists(), "missing {}", path.display());
                files += 1;
                if si < 2 {
                    let d = parse_wav(&std::fs::read(&path).unwrap()).unwrap();
                    assert_eq!(d.sample_rate, 44100.0);
                    assert!((d.samples.len() as f32 - e.duration_ms as f32 * 44.1).abs() < 441.0, "{} duration", e.file);
                    assert!(d.samples.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
                }
            }
        }
        assert_eq!(files, 897);
        clear_bank();
    }

    #[test]
    fn read_block_is_bit_identical_to_read() {
        let wt = fallback_wavetable_clone();
        let mut seed = 0x1234_5678u32;
        for level in 0..WT_MIP_LEVELS {
            for pos in [0.0f32, 0.5, 13.37, 63.0, 63.99] {
                let fp = wt.frame_pair(level, pos);
                for _ in 0..2000 {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    // phases the engine can hold: 0..1e6, plus scatter
                    let ph = (seed >> 8) as f64 / 16_777_216.0 * 999_999.0;
                    assert_eq!(wt.read(level, pos, ph).to_bits(),
                               wt.read_block(level, fp, ph).to_bits(),
                               "level {level} pos {pos} phase {ph}");
                }
            }
        }
    }

    #[test]
    fn wrap_len_is_bit_identical_to_rem_euclid() {
        let mut seed = 0x9e37_79b9u32;
        for m in [441.0f64, 132_300.0, 352_800.0, 352_544.0, 1_764_000.0] {
            for _ in 0..20000 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let pos = (seed >> 8) as f64 / 16_777_216.0 * 3.9e12;
                assert_eq!(wrap_len(pos, m).to_bits(), pos.rem_euclid(m).to_bits(),
                           "pos {pos} m {m}");
            }
        }
    }

    #[test]
    fn wavetable_morph_continuity() {
        let _lk = BANK_LOCK.lock().unwrap();
        clear_bank();
        // Direct read bound: adjacent morph positions stay close
        // (derivative bound — no frame-step clicks by construction:
        // crossfade slope is bounded by the frames' own max difference).
        let wt = fallback_wavetable_clone();
        let mut worst = 0.0f32;
        for step in 0..640 {
            let pos = step as f32 / 10.0;
            for ph in 0..16 {
                let a = wt.read(2, pos, ph as f64 / 16.0);
                let b = wt.read(2, pos + 0.1, ph as f64 / 16.0);
                worst = worst.max((a - b).abs());
            }
        }
        assert!(worst < 0.2, "morph step bound exceeded: {}", worst);
        // Rendered sweep: position 0→1 over 64 blocks; the largest
        // sample-to-sample jump anywhere (incl. block boundaries) must
        // stay a small fraction of full scale.
        let mut p = test_params();
        let mut osc = LayerOsc::new(7);
        osc.reset(69);
        let mut all = Vec::new();
        for b in 0..64 {
            p[P_L1_WT_POSITION] = b as f32 / 63.0;
            let out = render_blocks(&mut osc, &p, &ctx(69, 0.8, 0), 1, 128);
            all.extend_from_slice(&out);
        }
        let max_jump = all.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        assert!(rms(&all) > 0.03, "wavetable render silent: rms {}", rms(&all));
        // Bound: the mip-5 waveform's own max slope at 440 Hz measures
        // 0.31/sample; morphing may add at most the measured frame-diff
        // slope (0.006 per 0.1 frame). 0.45 = slope bound + headroom —
        // a frame-stepped (non-crossfaded) morph would jump by whole
        // frame differences at arbitrary phases, well past this.
        assert!(max_jump < 0.45, "click: max sample jump {}", max_jump);
    }


    #[test]
    fn sample_mapping_against_manifest() {
        // Exhaustive over the generated index: every source, every root,
        // probe velocities — nearest root wins, layers bracket correctly.
        for (si, info) in SOURCE_INFO.iter().enumerate() {
            let span = &SAMPLE_INDEX[info.first_entry as usize..(info.first_entry + info.entry_count) as usize];
            let mut roots: Vec<u8> = span.iter().filter(|e| e.kind == SampleKind::Multisample).map(|e| e.root_midi).collect();
            roots.sort();
            roots.dedup();
            for &r in &roots {
                for vel in [30.0f32, 55.0, 71.0, 88.0, 104.0, 120.0, 127.0] {
                    let pick = select_samples(si, r, vel / 127.0);
                    assert_eq!(pick.root_midi, r, "{} root at vel {}", info.slug, vel);
                    assert_eq!(SAMPLE_INDEX[pick.lo].source as usize, si);
                    let eff_vel = if pick.hi_mix >= 0.999 {
                        SAMPLE_INDEX[pick.hi].velocity as f32
                    } else if pick.hi_mix <= 0.001 {
                        SAMPLE_INDEX[pick.lo].velocity as f32
                    } else {
                        // inside a crossfade: layers must bracket the ask
                        let a = SAMPLE_INDEX[pick.lo].velocity as f32;
                        let b = SAMPLE_INDEX[pick.hi].velocity as f32;
                        assert!(a < vel && vel < b, "{} bracket {}..{} for {}", info.slug, a, b, vel);
                        vel
                    };
                    if vel == 55.0 || vel == 88.0 || vel == 120.0 {
                        assert_eq!(eff_vel, vel, "{} layer at vel {}", info.slug, vel);
                    }
                    if vel <= 55.0 {
                        assert_eq!(SAMPLE_INDEX[pick.lo].velocity, 55);
                    }
                    if vel >= 120.0 {
                        assert_eq!(SAMPLE_INDEX[pick.lo].velocity, 120);
                    }
                }
                // nearest-root probes between roots (only where the
                // next root actually exists in this source)
                if roots.contains(&(r + 3)) {
                    assert_eq!(select_samples(si, r + 1, 0.7).root_midi, r);
                    assert_eq!(select_samples(si, r + 2, 0.7).root_midi, r + 3);
                }
            }
            // crossfade midpoint between 55 and 88 is ~half mix
            let mid = select_samples(si, roots[0], 71.5 / 127.0);
            assert!((mid.hi_mix - 0.5).abs() < 0.05, "{} mid mix {}", info.slug, mid.hi_mix);
            // texture entry resolves
            assert!(texture_entry(si).is_some());
        }
        // Soundsource param wraps onto the authored bank (140-step
        // surface over 24 sources): index 143 lands on source 23
        assert_eq!(select_samples(143, 60, 0.7).lo, select_samples(23, 60, 0.7).lo);
    }

    #[test]
    fn sample_render_uses_selected_layer() {
        let _lk = BANK_LOCK.lock().unwrap();
        clear_bank();
        let Some(dir) = lib_dir() else { return };
        // Install NylonPluck E2 at all three velocities (global indices
        // found through the generated index, never by parsing filenames).
        let info = &SOURCE_INFO[0];
        assert_eq!(info.slug, "NylonPluck");
        for e in &SAMPLE_INDEX[info.first_entry as usize..(info.first_entry + info.entry_count) as usize] {
            if e.root_midi == 40 {
                let gi = SAMPLE_INDEX.iter().position(|x| std::ptr::eq(x, e)).unwrap();
                let d = parse_wav(&std::fs::read(dir.join("soundsources").join(info.slug).join(e.file)).unwrap()).unwrap();
                install_sample(gi, d);
            }
        }
        let mut p = test_params();
        p[P_L1_OSC_MODE] = 1.0; // Sample
        let mut render_at = |vel: f32| -> Vec<f32> {
            let mut osc = LayerOsc::new(11);
            osc.reset(40);
            render_blocks(&mut osc, &p, &ctx(40, vel, 0), 16, 128)
        };
        let soft = render_at(55.0 / 127.0);
        let hard = render_at(120.0 / 127.0);
        assert!(rms(&soft) > 0.01, "sample render silent");
        // different velocity layers are different audio
        let dot: f32 = soft.iter().zip(&hard).map(|(a, b)| a * b).sum();
        let corr = dot / (rms(&soft) * rms(&hard) * soft.len() as f32);
        assert!(corr < 0.999, "velocity layers not distinct: corr {}", corr);
        // pitch follows the root mapping: GlassTone C4 (near-sine,
        // measured 261.5 Hz in the raw file) installed alone — note 61
        // must replay that same file a semitone up.
        let ginfo = SOURCE_INFO.iter().find(|i| i.slug == "GlassTone").unwrap();
        for e in &SAMPLE_INDEX[ginfo.first_entry as usize..(ginfo.first_entry + ginfo.entry_count) as usize] {
            if e.root_midi == 60 && e.velocity == 88 {
                let gi = SAMPLE_INDEX.iter().position(|x| x.file == e.file && x.source == e.source).unwrap();
                let d = parse_wav(&std::fs::read(dir.join("soundsources").join(ginfo.slug).join(e.file)).unwrap()).unwrap();
                install_sample(gi, d);
            }
        }
        p[P_L1_SOUNDSOURCE] = SOURCE_INFO.iter().position(|i| i.slug == "GlassTone").unwrap() as f32;
        let mut render_note = |note: u8| -> Vec<f32> {
            let mut osc = LayerOsc::new(13);
            osc.reset(note);
            render_blocks(&mut osc, &p, &ctx(note, 88.0 / 127.0, 0), 128, 128)
        };
        let n60 = render_note(60);
        let n61 = render_note(61);
        let body60 = &n60[11025..];
        let body61 = &n61[11025..];
        assert!(goertzel(body60, 44100.0, 261.63) > 1.3 * goertzel(body60, 44100.0, 277.18),
            "note 60 not at C4: {} vs {}", goertzel(body60, 44100.0, 261.63), goertzel(body60, 44100.0, 277.18));
        assert!(goertzel(body61, 44100.0, 277.18) > 1.3 * goertzel(body61, 44100.0, 261.63),
            "note 61 not pitched up from the C4 file: {} vs {}", goertzel(body61, 44100.0, 277.18), goertzel(body61, 44100.0, 261.63));
        clear_bank();
    }

    #[test]
    fn granular_grant_compliance_adversarial() {
        let _lk = BANK_LOCK.lock().unwrap();
        clear_bank();
        let mut p = test_params();
        p[P_L1_OSC_MODE] = 2.0; // Granular
        p[P_L1_GRAIN_SIZE] = 0.0; // 10 ms grains — fastest spawn pressure
        p[P_L1_GRAIN_POSITION] = 0.1;
        let mut osc = LayerOsc::new(23);
        osc.reset(60);
        // adversarial grant sequence incl. oversize asks and cuts to zero
        for &grant in &[64u32, 64, 10_000, 8, 0, 32, 1, 64] {
            let out = render_blocks(&mut osc, &p, &ctx(60, 0.9, grant), 4, 256);
            let cap = grant.min(MAX_GRAINS as u32);
            assert!(osc.grains_active <= cap, "grant {} → {} live grains", grant, osc.grains_active);
            if grant == 0 {
                assert!(out.iter().all(|&s| s == 0.0), "grant 0 must be silence");
                assert_eq!(osc.grains_active, 0);
            } else {
                assert!(rms(&out) > 0.002, "grant {} rendered silence", grant);
            }
        }
        // density ask (params) can never push past the grant either:
        // the allocator-facing contract is grains_active ≤ grant, always
        let mut osc2 = LayerOsc::new(29);
        osc2.reset(60);
        p[P_L1_GRAIN_DENSITY] = 1.0;
        for _ in 0..32 {
            render_blocks(&mut osc2, &p, &ctx(60, 0.9, 16), 1, 256);
            assert!(osc2.grains_active <= 16, "density ask exceeded grant: {}", osc2.grains_active);
        }
        assert!(osc2.grains_spawned > 0);
    }

    #[test]
    fn granular_reports_layer_is_granular() {
        let mut p = test_params();
        p[P_L1_OSC_MODE] = 2.0;
        assert!(LayerOsc::layer_is_granular(&p, 0));
        p[P_L1_OSC_MODE] = 1.0;
        assert!(!LayerOsc::layer_is_granular(&p, 0));
        p[P_L1_GRANULAR_ON] = 1.0;
        assert!(LayerOsc::layer_is_granular(&p, 0));
        p[P_L1_OSC_MODE] = 0.0;
        assert!(!LayerOsc::layer_is_granular(&p, 0));
    }

    #[test]
    fn fm_sideband_sanity() {
        let _lk = BANK_LOCK.lock().unwrap();
        clear_bank();
        let mut p = test_params();
        p[P_L1_OSC_MODE] = 3.0; // Synth
        p[P_L1_FM_AMOUNT] = 0.6;
        p[P_L1_FM_RATIO] = 0.5; // ratio 1.0
        assert!((fm_ratio(0.5) - 1.0).abs() < 1e-6);
        let mut osc = LayerOsc::new(31);
        osc.reset(69);
        let out = render_blocks(&mut osc, &p, &ctx(69, 0.9, 0), 128, 128);
        let (c, s1, s2, off) = (
            goertzel(&out, 44100.0, 440.0),
            goertzel(&out, 44100.0, 880.0),
            goertzel(&out, 44100.0, 1320.0),
            goertzel(&out, 44100.0, 500.0),
        );
        assert!(c > 0.05, "carrier missing: {}", c);
        assert!(s1 > 0.15 * c, "first sideband weak: {} vs carrier {}", s1, c);
        assert!(s2 > 0.03 * c, "second sideband weak: {} vs {}", s2, c);
        assert!(s1 > 3.0 * off, "energy not at expected partials: sb {} off {}", s1, off);
        // FM off → sidebands collapse
        p[P_L1_FM_AMOUNT] = 0.0;
        let mut osc2 = LayerOsc::new(31);
        osc2.reset(69);
        let pure = render_blocks(&mut osc2, &p, &ctx(69, 0.9, 0), 128, 128);
        assert!(goertzel(&pure, 44100.0, 880.0) < 0.02 * goertzel(&pure, 44100.0, 440.0));
    }

    #[test]
    fn harmonia_adds_octave_copy() {
        let _lk = BANK_LOCK.lock().unwrap();
        clear_bank();
        let mut p = test_params();
        p[P_L1_OSC_MODE] = 3.0; // Synth (pure sine carrier)
        p[P_L1_HARM_1_INTERVAL] = 12.0;
        p[P_L1_HARM_1_LEVEL] = 0.8;
        p[P_L1_HARM_2_LEVEL] = 0.0;
        p[P_L1_HARM_3_LEVEL] = 0.0;
        p[P_L1_HARM_4_LEVEL] = 0.0;
        let mut osc = LayerOsc::new(37);
        osc.reset(60);
        let out = render_blocks(&mut osc, &p, &ctx(60, 0.9, 0), 128, 128);
        let f0 = goertzel(&out, 44100.0, midi_hz(60.0));
        let f1 = goertzel(&out, 44100.0, midi_hz(72.0));
        assert!(f1 > 0.3 * f0, "harmonia octave weak: {} vs {}", f1, f0);
        // control: levels at zero = off (Package A) → no octave energy
        p[P_L1_HARM_1_LEVEL] = 0.0;
        let mut osc2 = LayerOsc::new(37);
        osc2.reset(60);
        let plain = render_blocks(&mut osc2, &p, &ctx(60, 0.9, 0), 128, 128);
        assert!(goertzel(&plain, 44100.0, midi_hz(72.0)) < 0.02 * goertzel(&plain, 44100.0, midi_hz(60.0)));
    }

    #[test]
    fn unison_detune_spreads_energy() {
        let _lk = BANK_LOCK.lock().unwrap();
        clear_bank();
        let mut p = test_params();
        p[P_L1_OSC_MODE] = 3.0;
        // single voice: all energy at 440
        let mut osc = LayerOsc::new(41);
        osc.reset(69);
        let one = render_blocks(&mut osc, &p, &ctx(69, 0.9, 0), 256, 128);
        let m440 = goertzel(&one, 44100.0, 440.0);
        assert!(goertzel(&one, 44100.0, 452.9) < 0.3 * m440);
        // two voices at ±50 cents: energy moves to the detuned pair
        p[P_L1_UNISON_VOICES] = 2.0;
        p[P_L1_UNISON_DETUNE] = 1.0;
        let mut osc2 = LayerOsc::new(41);
        osc2.reset(69);
        let two = render_blocks(&mut osc2, &p, &ctx(69, 0.9, 0), 256, 128);
        let hi = goertzel(&two, 44100.0, 452.9);
        let lo = goertzel(&two, 44100.0, 427.6);
        let mid = goertzel(&two, 44100.0, 440.0);
        assert!(hi > 2.0 * mid, "upper detune voice missing: hi {} mid {}", hi, mid);
        assert!(lo > 2.0 * mid, "lower detune voice missing: lo {} mid {}", lo, mid);
        assert!((hi - lo).abs() < 0.35 * hi.max(lo), "detune pair unbalanced: {} vs {}", hi, lo);
    }

    #[test]
    fn drift_is_bounded_and_moves() {
        let _lk = BANK_LOCK.lock().unwrap();
        clear_bank();
        let p = test_params();
        let mut osc = LayerOsc::new(43);
        osc.reset(60);
        let mut c = ctx(60, 0.9, 0);
        c.drift = 1.0;
        let (mut lo, mut hi) = (0.0f32, 0.0f32);
        for _ in 0..400 {
            render_blocks(&mut osc, &p, &c, 1, 128);
            assert!(osc.drift_state.abs() <= 1.0, "drift out of bounds: {}", osc.drift_state);
            lo = lo.min(osc.drift_state);
            hi = hi.max(osc.drift_state);
        }
        assert!(hi - lo > 0.2, "drift does not move: {}..{}", lo, hi);
        // drift actually reaches the pitch: drift=1 render differs from 0
        let mut a = LayerOsc::new(43);
        a.reset(60);
        let mut b = LayerOsc::new(43);
        b.reset(60);
        let mut ca = ctx(60, 0.9, 0);
        ca.drift = 1.0;
        let ra = render_blocks(&mut a, &p, &ca, 64, 128);
        let rb = render_blocks(&mut b, &p, &ctx(60, 0.9, 0), 64, 128);
        assert!(ra.iter().zip(&rb).any(|(x, y)| (x - y).abs() > 0.01), "drift has no audible effect");
    }

    #[test]
    fn freq_shifter_moves_energy_up() {
        let _lk = BANK_LOCK.lock().unwrap();
        clear_bank();
        let mut p = test_params();
        p[P_L1_OSC_MODE] = 3.0; // Synth, pure carrier at note 93 = 1760 Hz
        // shift param: +250 Hz effective. eff = (p-0.5)*2000*track,
        // track at 1760 Hz clamps to 4 → p = 0.5 + 250/8000
        p[P_L1_FREQ_SHIFT] = 0.5 + 250.0 / 8000.0;
        let mut osc = LayerOsc::new(47);
        osc.reset(93);
        let out = render_blocks(&mut osc, &p, &ctx(93, 0.9, 0), 256, 128);
        let up = goertzel(&out, 44100.0, 2010.0);
        let orig = goertzel(&out, 44100.0, 1760.0);
        let down = goertzel(&out, 44100.0, 1510.0);
        assert!(up > 1.5 * orig, "shifted energy weak: up {} orig {}", up, orig);
        assert!(up > 1.5 * down, "energy went the wrong way: up {} down {}", up, down);
    }

    #[test]
    fn bend_offset_mapping() {
        let mut p = test_params();
        p[P_L1_BEND_UP] = 2.0;
        p[P_L1_BEND_DOWN] = 4.0;
        assert_eq!(bend_offset(&p, 0, 0.5), 1.0);
        assert_eq!(bend_offset(&p, 0, -0.5), -2.0);
        assert_eq!(bend_offset(&p, 0, 0.0), 0.0);
    }

    #[test]
    fn bend_field_moves_rendered_pitch() {
        let _lk = BANK_LOCK.lock().unwrap();
        clear_bank();
        let mut p = test_params();
        p[P_L1_OSC_MODE] = 3.0; // Synth (pure sine carrier)
        p[P_L1_BEND_UP] = 12.0;
        p[P_L1_BEND_DOWN] = 12.0;
        // full bend up: note 60 sounds at 72
        let mut osc = LayerOsc::new(41);
        osc.reset(60);
        let out = render_blocks(&mut osc, &p, &ctx_bend(60, 0.9, 1.0), 128, 128);
        let up = goertzel(&out, 44100.0, midi_hz(72.0));
        let orig = goertzel(&out, 44100.0, midi_hz(60.0));
        assert!(up > 5.0 * orig, "bent-up energy at wrong pitch: up {} orig {}", up, orig);
        // full bend down: note 60 sounds at 48
        let mut osc = LayerOsc::new(43);
        osc.reset(60);
        let out = render_blocks(&mut osc, &p, &ctx_bend(60, 0.9, -1.0), 128, 128);
        let down = goertzel(&out, 44100.0, midi_hz(48.0));
        let orig = goertzel(&out, 44100.0, midi_hz(60.0));
        assert!(down > 5.0 * orig, "bent-down energy at wrong pitch: down {} orig {}", down, orig);
    }

    #[test]
    fn full_bank_load_from_dir() {
        let _lk = BANK_LOCK.lock().unwrap();
        clear_bank();
        let Some(dir) = lib_dir() else { return };
        // wavetables only here (full sample decode is ~0.56 GB; the
        // per-file decode proof lives in the two tests above)
        let mut n = 0usize;
        for (i, info) in WT_INDEX.iter().enumerate() {
            let bytes = std::fs::read(dir.join("wavetables").join(info.file)).unwrap();
            install_wavetable(i, parse_wtb(&bytes).unwrap());
            n += 1;
        }
        assert_eq!(n, 220);
        let (wt_n, _, _) = bank_stats();
        assert_eq!(wt_n, 220);
        // a high-index table renders (WT220, phase-distortion family)
        let mut p = test_params();
        p[P_L1_WAVETABLE] = 219.0;
        let mut osc = LayerOsc::new(53);
        osc.reset(57);
        let out = render_blocks(&mut osc, &p, &ctx(57, 0.9, 0), 8, 128);
        assert!(rms(&out) > 0.01, "WT220 silent");
        clear_bank();
    }

    #[test]
    fn auto_bend_trajectories() {
        let _lk = BANK_LOCK.lock().unwrap();
        clear_bank();
        let mut p = test_params();
        p[P_L1_OSC_MODE] = 3.0; // Synth
        p[P_L1_GLIDE_TIME] = 0.5; // 0.5^2 * 2000 = 500 ms
        p[P_L1_BEND_UP] = 12.0;
        p[P_L1_BEND_DOWN] = 7.0;
        // 441 samples = 10 ms a block; glide_pitch after a block is the
        // pitch that block sounded at
        let track = |p: &[f32; NP], osc: &mut LayerOsc, note: u8, blocks: usize| -> Vec<f32> {
            (0..blocks)
                .map(|_| {
                    render_blocks(osc, p, &ctx(note, 0.9, 0), 1, 441);
                    osc.glide_pitch
                })
                .collect()
        };
        // Up: first note of a fresh voice starts a full Bend Up below
        // and rises into the note, exact at the end
        p[P_L1_GLIDE_CURVE] = 5.0;
        let mut osc = LayerOsc::new(61);
        osc.reset(60);
        let up = track(&p, &mut osc, 60, 56);
        assert_eq!(up[0], 48.0, "auto bend up must start Bend Up below");
        assert!(up.windows(2).all(|w| w[1] >= w[0]), "up trajectory not monotonic: {:?}", up);
        // S-curve, not linear: at a quarter of the time (125 ms, block
        // 12 is 120 ms in) it has travelled well under a quarter of the
        // depth, and halfway (block 25) it is at the midpoint
        assert!(up[12] < 50.5, "up leave too fast for an S-curve: {}", up[12]);
        assert!((up[25] - 54.0).abs() < 0.05, "up midpoint: {}", up[25]);
        assert_eq!(*up.last().unwrap(), 60.0, "up must land exact");
        // a retrigger bends again from the new note, previous note
        // playing no part
        osc.reset(64);
        let again = track(&p, &mut osc, 64, 3);
        assert_eq!(again[0], 52.0);
        // Down: starts Bend Down above and falls in
        p[P_L1_GLIDE_CURVE] = 6.0;
        let mut osc = LayerOsc::new(61);
        osc.reset(60);
        let down = track(&p, &mut osc, 60, 56);
        assert_eq!(down[0], 67.0, "auto bend down must start Bend Down above");
        assert!(down.windows(2).all(|w| w[1] <= w[0]), "down trajectory not monotonic");
        assert!((down[25] - 63.5).abs() < 0.05, "down midpoint: {}", down[25]);
        assert_eq!(*down.last().unwrap(), 60.0);
        // zero Glide Time and zero depth are both exactly the plain note
        p[P_L1_GLIDE_TIME] = 0.0;
        let mut osc = LayerOsc::new(61);
        osc.reset(60);
        assert!(track(&p, &mut osc, 60, 4).iter().all(|&v| v == 60.0));
        p[P_L1_GLIDE_TIME] = 0.5;
        p[P_L1_BEND_DOWN] = 0.0;
        let mut osc = LayerOsc::new(61);
        osc.reset(60);
        assert!(track(&p, &mut osc, 60, 4).iter().all(|&v| v == 60.0));
        // the trajectory is in the audio, not just the state: one long
        // block at onset sounds at the displaced pitch
        p[P_L1_GLIDE_CURVE] = 5.0;
        let mut osc = LayerOsc::new(61);
        osc.reset(60);
        let out = render_blocks(&mut osc, &p, &ctx(60, 0.9, 0), 1, 8192);
        assert!(goertzel(&out, 44100.0, midi_hz(48.0)) > 5.0 * goertzel(&out, 44100.0, midi_hz(60.0)),
            "onset audio not at the bent pitch");
    }

    #[test]
    fn granular_unison_harmonia_blend_under_grant() {
        let _lk = BANK_LOCK.lock().unwrap();
        clear_bank();
        let mut p = test_params();
        p[P_L1_OSC_MODE] = 2.0; // Granular
        p[P_L1_GRAIN_SIZE] = 1.0; // 1 s grains: none expire mid-probe
        p[P_L1_GRAIN_POSITION] = 0.1;
        p[P_L1_GRAIN_SPREAD] = 0.2;
        p[P_L1_GRAIN_PITCH_JIT] = 0.0;
        p[P_L1_UNISON_VOICES] = 4.0;
        p[P_L1_UNISON_DETUNE] = 1.0;
        p[P_L1_UNISON_MIX] = 0.5;
        p[P_L1_PHASE_SCATTER] = 0.0;
        p[P_L1_HARM_1_INTERVAL] = 12.0;
        p[P_L1_HARM_1_LEVEL] = 0.8;
        p[P_L1_HARM_1_DETUNE] = 0.5;
        p[P_L1_HARM_2_LEVEL] = 0.0;
        p[P_L1_HARM_3_LEVEL] = 0.0;
        p[P_L1_HARM_4_LEVEL] = 0.0;
        // 5 lanes (4 unison + 1 Harmonia) share the one grant of 20:
        // 4 grains a lane, unison at its detune ratios, Harmonia at 2.0
        let mut osc = LayerOsc::new(67);
        osc.reset(60);
        render_blocks(&mut osc, &p, &ctx(60, 0.9, 20), 1, 256);
        assert_eq!(osc.grains_active, 20, "blend must use the grant, not multiply it");
        let lanes = [
            2f64.powf(-0.5 / 12.0), 2f64.powf(-1.0 / 72.0),
            2f64.powf(1.0 / 72.0), 2f64.powf(0.5 / 12.0), 2.0,
        ];
        for want in lanes {
            let n = osc.grains.iter().filter(|g| g.active && (g.ratio - want).abs() < 1e-6).count();
            assert_eq!(n, 4, "lane {} holds {} grains, want 4", want, n);
        }
        let harm_gain = osc.grains.iter().find(|g| g.active && g.ratio == 2.0).unwrap().gain;
        assert!((harm_gain - 0.8 / (1.0f32 + 0.64).sqrt()).abs() < 1e-6, "harmonia grain gain {}", harm_gain);
        // all three at once sounds different from any subset
        let render = |p: &[f32; NP]| -> Vec<f32> {
            let mut o = LayerOsc::new(67);
            o.reset(60);
            render_blocks(&mut o, p, &ctx(60, 0.9, 20), 8, 256)
        };
        let blend = render(&p);
        let mut q = p;
        q[P_L1_HARM_1_LEVEL] = 0.0;
        let uni_only = render(&q);
        q = p;
        q[P_L1_UNISON_VOICES] = 1.0;
        let harm_only = render(&q);
        q[P_L1_HARM_1_LEVEL] = 0.0;
        let plain = render(&q);
        let diff = |a: &[f32], b: &[f32]| rms(&a.iter().zip(b).map(|(x, y)| x - y).collect::<Vec<_>>());
        for (name, other) in [("unison only", &uni_only), ("harmonia only", &harm_only), ("plain", &plain)] {
            assert!(diff(&blend, other) > 0.25 * rms(&blend), "blend sounds like {} (diff {} rms {})", name, diff(&blend, other), rms(&blend));
        }
        assert!(rms(&blend) > 0.3 * rms(&plain) && rms(&blend) < 3.0 * rms(&plain),
            "blend level off the plain cloud: {} vs {}", rms(&blend), rms(&plain));
        // worst case: 8 unison + 4 Harmonia, an oversize grant ask —
        // still one pool at MAX_GRAINS, every lane seated, and a cut
        // grant is obeyed at once (the 512 patch cap is the allocator's;
        // this voice can never exceed its grant to feed the lanes)
        p[P_L1_UNISON_VOICES] = 8.0;
        for lv in [P_L1_HARM_2_LEVEL, P_L1_HARM_3_LEVEL, P_L1_HARM_4_LEVEL] {
            p[lv] = 0.6;
        }
        p[P_L1_HARM_2_INTERVAL] = 19.0;
        p[P_L1_HARM_3_INTERVAL] = 24.0;
        p[P_L1_HARM_4_INTERVAL] = -12.0;
        for dt in [P_L1_HARM_2_DETUNE, P_L1_HARM_3_DETUNE, P_L1_HARM_4_DETUNE] {
            p[dt] = 0.5;
        }
        let mut osc = LayerOsc::new(71);
        osc.reset(60);
        render_blocks(&mut osc, &p, &ctx(60, 0.9, 10_000), 1, 256);
        assert_eq!(osc.grains_active, MAX_GRAINS as u32);
        let mut ratios: Vec<u64> = osc.grains.iter().filter(|g| g.active).map(|g| g.ratio.to_bits()).collect();
        ratios.sort();
        ratios.dedup();
        assert_eq!(ratios.len(), 12, "all 12 lanes must be seated: {}", ratios.len());
        render_blocks(&mut osc, &p, &ctx(60, 0.9, 8), 1, 256);
        assert!(osc.grains_active <= 8, "cut grant not obeyed: {}", osc.grains_active);
    }

    /// QC census over `indices`: returns how many distinct signatures.
    fn qc_generated(indices: &[usize]) -> usize {
        // IFFT sanity first: a lone bin pair is a clean sine
        let (mut re, mut im) = (vec![0.0f32; 2048], vec![0.0f32; 2048]);
        im[3] = -0.5;
        im[2045] = 0.5;
        ifft(&mut re, &mut im);
        for n in 0..2048 {
            let want = (2.0 * std::f32::consts::PI * 3.0 * n as f32 / 2048.0).sin();
            assert!((re[n] - want).abs() < 1e-4, "ifft off at {}: {} vs {}", n, re[n], want);
        }
        // every generated table, one at a time (never all resident):
        // finite, DC-free, at the bank ceiling, no silent frame, a real
        // morph, and a signature no other table shares
        let mut signatures = std::collections::HashSet::new();
        for &index in indices {
            let wt = generate_wavetable(index);
            let data = &wt.mips[0];
            assert_eq!(data.len(), WT_FRAMES * WT_FRAME_SAMPLES);
            assert!(data.iter().all(|v| v.is_finite()), "table {} not finite", index);
            let mean = data.iter().map(|&v| v as f64).sum::<f64>() / data.len() as f64;
            assert!(mean.abs() < 1e-4, "table {} DC {}", index, mean);
            for f in 0..WT_FRAMES {
                let frame = &data[f * WT_FRAME_SAMPLES..(f + 1) * WT_FRAME_SAMPLES];
                let peak = frame.iter().fold(0.0f32, |m, &v| m.max(v.abs()));
                assert!((0.89..=0.9001).contains(&peak), "table {} frame {} peak {}", index, f, peak);
                assert!(rms(frame) > 0.05, "table {} frame {} near-silent: rms {}", index, f, rms(frame));
            }
            let (a, b) = (&data[..WT_FRAME_SAMPLES], &data[(WT_FRAMES - 1) * WT_FRAME_SAMPLES..]);
            let morph = rms(&a.iter().zip(b).map(|(x, y)| x - y).collect::<Vec<_>>());
            assert!(morph > 0.01, "table {} does not morph: {}", index, morph);
            // FNV-1a over a sampled signature of the whole table
            let mut hash = 0xcbf2_9ce4_8422_2325u64;
            for v in data.iter().step_by(13) {
                hash ^= v.to_bits() as u64;
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
            assert!(signatures.insert(hash), "table {} duplicates another table", index);
        }
        signatures.len()
    }

    #[test]
    fn generated_wavetables_qc() {
        // every family several times over, plus both ends of the menu
        let mut indices: Vec<usize> = (0..16)
            .flat_map(|f| [220 + f, 380 + f, 540 + f])
            .chain([636, 637])
            .collect();
        indices.sort();
        indices.dedup();
        assert_eq!(qc_generated(&indices), indices.len());
        // family character is real, not a name: the Saw seat carries its
        // second harmonic, the Square seat (odd series) barely does
        let frame_h = |index: usize, h: f32| -> f32 {
            let wt = generate_wavetable(index);
            goertzel(&wt.mips[0][(WT_FRAMES - 1) * WT_FRAME_SAMPLES..], WT_FRAME_SAMPLES as f32, h)
        };
        assert_eq!(221 % 16, 13); // Saw
        assert_eq!(222 % 16, 14); // Square
        assert!(frame_h(221, 2.0) > 0.25 * frame_h(221, 1.0), "saw second harmonic missing");
        assert!(frame_h(222, 2.0) < 0.12 * frame_h(222, 1.0), "square even harmonic too strong");
        assert!(frame_h(222, 3.0) > 0.15 * frame_h(222, 1.0), "square third harmonic missing");
    }

    /// The whole 418-table census. Ignored in the regular suite only for
    /// time (418 tables is ~2.5 s in release, a minute unoptimised):
    /// `cargo test --release generated_wavetables_full_qc -- --ignored`
    #[test]
    #[ignore = "418-table census; run in release with --ignored"]
    fn generated_wavetables_full_qc() {
        let indices: Vec<usize> = (BANK_WAVETABLE_COUNT..WAVETABLE_COUNT).collect();
        assert_eq!(qc_generated(&indices), 418);
    }

    #[test]
    fn generated_wavetable_cache_is_lazy_and_bounded() {
        let _lk = BANK_LOCK.lock().unwrap();
        clear_bank();
        assert_eq!(GENERATED_WT.lock().unwrap().len(), 0, "nothing resident before first use");
        let first = generated_wavetable_arc(220);
        assert!(Arc::ptr_eq(&first, &generated_wavetable_arc(220)), "cache hit must be the same table");
        for index in 221..=260 {
            generated_wavetable_arc(index);
        }
        assert_eq!(GENERATED_WT.lock().unwrap().len(), GENERATED_WT_CACHE, "cache must stay bounded");
        // 220 was evicted; regenerating it is bit-identical (the index
        // is the recipe)
        let again = generated_wavetable_arc(220);
        assert_eq!(again.mips[0], first.mips[0], "generated table not deterministic");
        // the render path reaches the top of the menu, non-silent, and
        // 637 is not 220 in disguise
        let mut p = test_params();
        let render_idx = |p: &mut [f32; NP], idx: f32| -> Vec<f32> {
            p[P_L1_WAVETABLE] = idx;
            let mut o = LayerOsc::new(73);
            o.reset(57);
            render_blocks(&mut o, p, &ctx(57, 0.9, 0), 8, 128)
        };
        let top = render_idx(&mut p, 637.0);
        let low = render_idx(&mut p, 220.0);
        assert!(rms(&top) > 0.01 && rms(&low) > 0.01, "generated render silent");
        assert!(top.iter().zip(&low).any(|(x, y)| (x - y).abs() > 0.05), "637 renders as 220");
        clear_bank();
    }
}
