//! Two-stage non-resonant "diamond" saw pluck and FM glass-chime synthesis.
//!
//! # Diamond saw pluck
//!
//! Each chord tone is a bank of band-limited `1/k` sawtooth harmonics (strictly below
//! `min(harmonic_ceiling_hz, Nyquist)`), shaped per harmonic by a **non-resonant 6th-order
//! Butterworth magnitude response** whose cutoff follows a two-stage trajectory:
//!
//! ```text
//! fc(t) = fc_pillow + (fc_body - fc_pillow) * exp(-t / tau_body)
//!                   + (fc_snap - fc_body)   * exp(-t / tau_snap)
//! ```
//!
//! With the defaults the cutoff starts at `11.8 kHz`, falls to roughly `1 kHz` within tens of
//! milliseconds (the *snap*) and then relaxes to a `370 Hz` *velvet pillow* over a few hundred
//! milliseconds. A maximally-flat Butterworth magnitude has no resonant peak, so there is no
//! filter-Q "honk" in the midrange. The filter is applied as a per-harmonic gain, updated every
//! 32 samples with linear interpolation (zero phase, no recursive filter state, no aliasing).
//!
//! Stereo staging is split by register:
//!
//! * the lowest chord tone is a **chest voice**: two sub-voices at `±chest_detune_cents`, panned
//!   only `±chest_pan`, so the low mids stay mono-focused;
//! * every higher tone is an **upper voice**: a wide unison (`upper_unison_voices`, default 5) at
//!   `±upper_detune_cents` spread across `±upper_pan`, with a small per-tone micro-strum.
//!
//! # Glass chime
//!
//! [`synthesize_glass_chime`] is a two-operator FM voice with a `3.002 : 1` modulator-to-carrier
//! ratio (a slightly inharmonic, crystalline partial set) whose modulation index decays faster
//! than its amplitude. The index is capped so that significant sidebands stay under the harmonic
//! ceiling.

use std::f64::consts::{FRAC_PI_4, PI, TAU};

use amadeus_core::Chord;
use serde::{Deserialize, Serialize};

use crate::render::StereoBuffer;
use crate::AudioError;

/// Default upper bound for synthesized partials (Hz).
pub const HARMONIC_CEILING_HZ: f64 = 15_500.0;

/// Samples per control block for filter-gain updates.
const BLOCK: usize = 32;

/// Harmonics whose Butterworth gain is below `(1/ (1 + r^12))^0.5 ~ 1e-4` are skipped.
const CUTOFF_REACH: f64 = 4.6;

/// Register role of a plucked note inside a chord.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PluckRole {
    /// Narrow, mono-focused staging for the lowest chord tone.
    Chest,
    /// Wide unison staging for every higher chord tone.
    Upper,
}

/// Parameters for [`synthesize_diamond_pluck_chord`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiamondSawPluckParams {
    pub sample_rate: u32,
    /// Cutoff at `t = 0` (Hz).
    pub fc_snap_hz: f64,
    /// Cutoff the snap decays to (Hz).
    pub fc_body_hz: f64,
    /// Final cutoff the body relaxes to (Hz).
    pub fc_pillow_hz: f64,
    /// Time constant of the snap stage (seconds).
    pub tau_snap_s: f64,
    /// Time constant of the body-to-pillow stage (seconds).
    pub tau_body_s: f64,
    /// Highest partial frequency allowed (Hz); also clamped strictly below Nyquist.
    pub harmonic_ceiling_hz: f64,
    /// Chest sub-voice detune (cents, each side).
    pub chest_detune_cents: f64,
    /// Chest sub-voice pan magnitude (`0.0..=1.0`).
    pub chest_pan: f64,
    /// Number of unison voices per upper tone (`1..=9`).
    pub upper_unison_voices: usize,
    /// Outermost upper unison detune (cents, each side).
    pub upper_detune_cents: f64,
    /// Outermost upper unison pan magnitude (`0.0..=1.0`).
    pub upper_pan: f64,
    /// Delay between successive upper tones (milliseconds; `4..=6` is subtle).
    pub strum_ms: f64,
    /// Amplitude decay time constant (seconds).
    pub amp_decay_s: f64,
    /// Attack ramp (milliseconds).
    pub attack_ms: f64,
    /// Release fade after the hold time (seconds).
    pub release_s: f64,
    /// Linear gain applied before peak protection.
    pub gain: f64,
    /// Output is scaled down (never up) if its peak exceeds this value.
    pub peak_ceiling: f64,
}

impl Default for DiamondSawPluckParams {
    fn default() -> Self {
        Self {
            sample_rate: 44_100,
            fc_snap_hz: 11_800.0,
            fc_body_hz: 1_020.0,
            fc_pillow_hz: 370.0,
            tau_snap_s: 0.026,
            tau_body_s: 0.230,
            harmonic_ceiling_hz: HARMONIC_CEILING_HZ,
            chest_detune_cents: 3.5,
            chest_pan: 0.20,
            upper_unison_voices: 5,
            upper_detune_cents: 11.0,
            upper_pan: 0.80,
            strum_ms: 5.0,
            amp_decay_s: 0.9,
            attack_ms: 1.0,
            release_s: 0.15,
            gain: 0.5,
            peak_ceiling: 0.89,
        }
    }
}

impl DiamondSawPluckParams {
    /// Reject non-finite, non-positive or out-of-range parameters.
    pub fn validate(&self) -> Result<(), AudioError> {
        check_sample_rate(self.sample_rate)?;
        let positive = [
            ("fc_snap_hz", self.fc_snap_hz),
            ("fc_body_hz", self.fc_body_hz),
            ("fc_pillow_hz", self.fc_pillow_hz),
            ("tau_snap_s", self.tau_snap_s),
            ("tau_body_s", self.tau_body_s),
            ("harmonic_ceiling_hz", self.harmonic_ceiling_hz),
            ("amp_decay_s", self.amp_decay_s),
            ("release_s", self.release_s),
            ("gain", self.gain),
            ("peak_ceiling", self.peak_ceiling),
        ];
        for (name, v) in positive {
            if !v.is_finite() || v <= 0.0 {
                return Err(AudioError::InvalidInput(format!(
                    "{name} must be finite and > 0 (got {v})"
                )));
            }
        }
        if self.fc_snap_hz < self.fc_body_hz || self.fc_body_hz < self.fc_pillow_hz {
            return Err(AudioError::InvalidInput(
                "cutoff trajectory must satisfy fc_snap_hz >= fc_body_hz >= fc_pillow_hz".into(),
            ));
        }
        if self.peak_ceiling > 1.0 {
            return Err(AudioError::InvalidInput("peak_ceiling must be <= 1.0".into()));
        }
        let nonneg = [
            ("chest_detune_cents", self.chest_detune_cents, 100.0),
            ("upper_detune_cents", self.upper_detune_cents, 100.0),
            ("strum_ms", self.strum_ms, 100.0),
            ("attack_ms", self.attack_ms, 1000.0),
            ("chest_pan", self.chest_pan, 1.0),
            ("upper_pan", self.upper_pan, 1.0),
        ];
        for (name, v, max) in nonneg {
            if !v.is_finite() || !(0.0..=max).contains(&v) {
                return Err(AudioError::InvalidInput(format!(
                    "{name} must be within 0..={max} (got {v})"
                )));
            }
        }
        if !(1..=9).contains(&self.upper_unison_voices) {
            return Err(AudioError::InvalidInput(
                "upper_unison_voices must be within 1..=9".into(),
            ));
        }
        Ok(())
    }

    /// Effective partial ceiling: `harmonic_ceiling_hz`, strictly below Nyquist.
    pub fn effective_ceiling_hz(&self) -> f64 {
        effective_ceiling(self.harmonic_ceiling_hz, self.sample_rate)
    }
}

/// Parameters for [`synthesize_glass_chime`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GlassChimeParams {
    pub sample_rate: u32,
    /// Modulator-to-carrier frequency ratio (default `3.002`).
    pub mod_ratio: f64,
    /// Peak modulation index at the onset (capped so sidebands stay under the ceiling).
    pub index_peak: f64,
    /// Modulation index decay time constant (seconds).
    pub index_tau_s: f64,
    /// Amplitude decay time constant (seconds).
    pub amp_tau_s: f64,
    pub attack_ms: f64,
    pub release_s: f64,
    /// Stereo spread (`0.0..=1.0`): two layers detuned `±2` cents and panned `±spread`.
    pub stereo_spread: f64,
    pub harmonic_ceiling_hz: f64,
    pub gain: f64,
    pub peak_ceiling: f64,
}

impl Default for GlassChimeParams {
    fn default() -> Self {
        Self {
            sample_rate: 44_100,
            mod_ratio: 3.002,
            index_peak: 3.2,
            index_tau_s: 0.22,
            amp_tau_s: 1.1,
            attack_ms: 0.8,
            release_s: 0.4,
            stereo_spread: 0.35,
            harmonic_ceiling_hz: HARMONIC_CEILING_HZ,
            gain: 0.35,
            peak_ceiling: 0.89,
        }
    }
}

impl GlassChimeParams {
    pub fn validate(&self) -> Result<(), AudioError> {
        check_sample_rate(self.sample_rate)?;
        let positive = [
            ("mod_ratio", self.mod_ratio),
            ("index_tau_s", self.index_tau_s),
            ("amp_tau_s", self.amp_tau_s),
            ("release_s", self.release_s),
            ("harmonic_ceiling_hz", self.harmonic_ceiling_hz),
            ("gain", self.gain),
            ("peak_ceiling", self.peak_ceiling),
        ];
        for (name, v) in positive {
            if !v.is_finite() || v <= 0.0 {
                return Err(AudioError::InvalidInput(format!(
                    "{name} must be finite and > 0 (got {v})"
                )));
            }
        }
        for (name, v, max) in [
            ("index_peak", self.index_peak, 20.0),
            ("attack_ms", self.attack_ms, 1000.0),
            ("stereo_spread", self.stereo_spread, 1.0),
        ] {
            if !v.is_finite() || !(0.0..=max).contains(&v) {
                return Err(AudioError::InvalidInput(format!(
                    "{name} must be within 0..={max} (got {v})"
                )));
            }
        }
        if self.peak_ceiling > 1.0 {
            return Err(AudioError::InvalidInput("peak_ceiling must be <= 1.0".into()));
        }
        Ok(())
    }

    /// Largest modulation index whose significant sidebands (`order <= index + 1`) stay under the
    /// partial ceiling for carrier `freq_hz`.
    pub fn safe_index(&self, freq_hz: f64) -> f64 {
        let ceiling = effective_ceiling(self.harmonic_ceiling_hz, self.sample_rate);
        let step = self.mod_ratio * freq_hz;
        if step <= 0.0 || freq_hz >= ceiling {
            return 0.0;
        }
        let orders = ((ceiling - freq_hz) / step).floor();
        self.index_peak.min((orders - 1.0).max(0.0))
    }
}

/// Configuration for [`synthesize_diamond_pluck_progression`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiamondProgressionConfig {
    pub bpm: f64,
    pub beats_per_chord: f64,
    /// Root octave handed to the chord's default voicing.
    pub root_octave: i16,
    /// Add a glass-chime cadence voice on the final chord (top tone, one octave up).
    pub coda_chime: bool,
    pub pluck: DiamondSawPluckParams,
    pub chime: GlassChimeParams,
}

impl Default for DiamondProgressionConfig {
    fn default() -> Self {
        Self {
            bpm: 100.0,
            beats_per_chord: 2.0,
            root_octave: 3,
            coda_chime: true,
            pluck: DiamondSawPluckParams::default(),
            chime: GlassChimeParams::default(),
        }
    }
}

fn check_sample_rate(sr: u32) -> Result<(), AudioError> {
    if !(8_000..=192_000).contains(&sr) {
        return Err(AudioError::InvalidInput(format!(
            "sample_rate must be within 8000..=192000 (got {sr})"
        )));
    }
    Ok(())
}

fn effective_ceiling(ceiling_hz: f64, sample_rate: u32) -> f64 {
    // Keep a hair under Nyquist so a partial can never land exactly on it.
    ceiling_hz.min(f64::from(sample_rate) * 0.5 * 0.999)
}

/// MIDI note number (fractional allowed) to Hz in 12-TET with `A4 = 440 Hz`.
pub fn midi_to_hz(midi: f64) -> f64 {
    440.0 * 2.0_f64.powf((midi - 69.0) / 12.0)
}

/// Two-stage non-resonant cutoff trajectory `fc(t)` in Hz.
pub fn pluck_cutoff_hz(p: &DiamondSawPluckParams, t: f64) -> f64 {
    let t = t.max(0.0);
    p.fc_pillow_hz
        + (p.fc_body_hz - p.fc_pillow_hz) * (-t / p.tau_body_s).exp()
        + (p.fc_snap_hz - p.fc_body_hz) * (-t / p.tau_snap_s).exp()
}

/// Number of sawtooth harmonics of `f0` strictly below `min(ceiling_hz, Nyquist)`.
pub fn max_harmonic_below_ceiling(f0: f64, sample_rate: u32, ceiling_hz: f64) -> usize {
    if !f0.is_finite() || f0 <= 0.0 {
        return 0;
    }
    let ceiling = effective_ceiling(ceiling_hz, sample_rate);
    let mut k = (ceiling / f0).floor() as usize;
    while k > 0 && f0 * k as f64 >= ceiling {
        k -= 1;
    }
    k
}

/// Butterworth 6th-order magnitude `|H| = (1 + (f/fc)^12)^(-1/2)` (maximally flat, no resonance).
#[inline]
fn butter6_gain(f: f64, fc: f64) -> f64 {
    let r = f / fc;
    let r2 = r * r;
    let r4 = r2 * r2;
    1.0 / (1.0 + r4 * r4 * r4).sqrt()
}

fn splitmix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn unit_phase(seed: u64) -> f64 {
    (splitmix(seed) >> 11) as f64 / (1u64 << 53) as f64
}

#[inline]
fn pan_gains(pan: f64) -> (f64, f64) {
    let a = (pan.clamp(-1.0, 1.0) + 1.0) * FRAC_PI_4;
    (a.cos(), a.sin())
}

#[derive(Debug, Clone, Copy)]
struct SawVoice {
    freq: f64,
    pan: f64,
    level: f64,
    /// Starting phase of the fundamental, in cycles.
    phase0: f64,
    /// First output frame of the voice.
    start: usize,
}

fn cents(c: f64) -> f64 {
    2.0_f64.powf(c / 1200.0)
}

fn voice_layout(p: &DiamondSawPluckParams, role: PluckRole, freq: f64, seed: u64) -> Vec<SawVoice> {
    match role {
        PluckRole::Chest => [-1.0_f64, 1.0]
            .iter()
            .map(|&x| SawVoice {
                freq: freq * cents(x * p.chest_detune_cents),
                pan: x * p.chest_pan,
                level: 1.0 / 2.0_f64.sqrt(),
                // Chest sub-voices start phase-aligned so the low mids stay coherent.
                phase0: unit_phase(seed),
                start: 0,
            })
            .collect(),
        PluckRole::Upper => {
            let n = p.upper_unison_voices;
            (0..n)
                .map(|i| {
                    let x = if n == 1 {
                        0.0
                    } else {
                        -1.0 + 2.0 * i as f64 / (n - 1) as f64
                    };
                    SawVoice {
                        freq: freq * cents(x * p.upper_detune_cents),
                        pan: x * p.upper_pan,
                        level: 1.0 / (n as f64).sqrt(),
                        phase0: unit_phase(seed ^ ((i as u64 + 1) << 32)),
                        start: 0,
                    }
                })
                .collect()
        }
    }
}

/// Render one saw voice additively into `out` (interleaved stereo).
fn render_saw_voice(
    out: &mut [f32],
    p: &DiamondSawPluckParams,
    v: &SawVoice,
    hold_frames: usize,
) {
    let sr = f64::from(p.sample_rate);
    let kmax = max_harmonic_below_ceiling(v.freq, p.sample_rate, p.harmonic_ceiling_hz);
    if kmax == 0 {
        return;
    }
    let release_frames = (p.release_s * sr).round().max(1.0) as usize;
    let total = hold_frames + release_frames;
    let (gl, gr) = pan_gains(v.pan);
    let omega = TAU * v.freq / sr;
    let steps: Vec<(f64, f64)> = (1..=kmax)
        .map(|k| {
            let a = omega * k as f64;
            (a.sin(), a.cos())
        })
        .collect();
    let attack = (p.attack_ms * 1e-3 * sr).max(1.0);
    let amp_k = (-1.0 / (p.amp_decay_s * sr)).exp();
    let amp_scale = p.gain * v.level;

    let mut prev_gain = vec![0.0_f64; kmax];
    let mut scratch = [0.0_f64; BLOCK];
    let mut n0 = 0usize;
    // Exact running amplitude decay (multiplicative recursion).
    let mut decay = 1.0_f64;
    while n0 < total {
        let len = BLOCK.min(total - n0);
        let t1 = (n0 + len) as f64 / sr;
        let fc1 = pluck_cutoff_hz(p, t1);
        let reach = (CUTOFF_REACH * fc1 / v.freq).floor() as usize;
        let active = reach.min(kmax);
        scratch[..len].fill(0.0);
        let phase_base = v.phase0 + v.freq * n0 as f64 / sr;
        for k in 1..=kmax {
            let fk = v.freq * k as f64;
            let g1 = if k <= active {
                butter6_gain(fk, fc1) / k as f64
            } else {
                0.0
            };
            let g0 = prev_gain[k - 1];
            prev_gain[k - 1] = g1;
            if g0 == 0.0 && g1 == 0.0 {
                continue;
            }
            let ph = TAU * (phase_base * k as f64).rem_euclid(1.0);
            let (mut s, mut c) = ph.sin_cos();
            let (ds, dc) = steps[k - 1];
            let dg = (g1 - g0) / len as f64;
            let mut g = g0;
            for slot in scratch[..len].iter_mut() {
                g += dg;
                *slot += g * s;
                let ns = s * dc + c * ds;
                c = c * dc - s * ds;
                s = ns;
            }
        }
        for (i, &x) in scratch[..len].iter().enumerate() {
            let n = n0 + i;
            decay *= amp_k;
            let att = (n as f64 / attack).min(1.0);
            let rel = if n < hold_frames {
                1.0
            } else {
                let u = (n - hold_frames) as f64 / release_frames as f64;
                0.5 * (1.0 + (PI * u.min(1.0)).cos())
            };
            let y = (x * amp_scale * decay * att * rel) as f32;
            let idx = 2 * (v.start + n);
            if idx + 1 < out.len() {
                out[idx] += y * gl as f32;
                out[idx + 1] += y * gr as f32;
            }
        }
        n0 += len;
    }
}

fn finalize(samples: &mut [f32], ceiling: f64) {
    let mut peak = 0.0_f32;
    for s in samples.iter_mut() {
        if !s.is_finite() {
            *s = 0.0;
        }
        peak = peak.max(s.abs());
    }
    let ceiling = ceiling as f32;
    if peak > ceiling {
        let scale = ceiling / peak;
        for s in samples.iter_mut() {
            *s *= scale;
        }
    }
}

fn frames(seconds: f64, sr: u32) -> usize {
    (seconds * f64::from(sr)).round().max(0.0) as usize
}

fn check_hold(hold_s: f64) -> Result<(), AudioError> {
    if !hold_s.is_finite() || hold_s <= 0.0 || hold_s > 120.0 {
        return Err(AudioError::InvalidInput(format!(
            "hold_s must be within (0, 120] seconds (got {hold_s})"
        )));
    }
    Ok(())
}

fn check_freqs(freqs: &[f64]) -> Result<(), AudioError> {
    if freqs.is_empty() {
        return Err(AudioError::InvalidInput("at least one frequency is required".into()));
    }
    for &f in freqs {
        if !f.is_finite() || !(20.0..=8_000.0).contains(&f) {
            return Err(AudioError::InvalidInput(format!(
                "frequency must be within 20..=8000 Hz (got {f})"
            )));
        }
    }
    Ok(())
}

/// Mix one chord's voices into a frame-offset region of `out`.
fn mix_chord(
    out: &mut [f32],
    p: &DiamondSawPluckParams,
    freqs_sorted: &[f64],
    start_frame: usize,
    hold_s: f64,
    chord_seed: u64,
) {
    let hold_frames = frames(hold_s, p.sample_rate);
    for (ti, &f) in freqs_sorted.iter().enumerate() {
        let role = if ti == 0 { PluckRole::Chest } else { PluckRole::Upper };
        // Chest sounds on the downbeat; each higher tone enters one micro-strum step later.
        let offset = frames(p.strum_ms * 1e-3 * ti as f64, p.sample_rate);
        let seed = chord_seed ^ ((ti as u64 + 1) * 0x1000_0001);
        for mut v in voice_layout(p, role, f, seed) {
            v.start = start_frame + offset;
            render_saw_voice(out, p, &v, hold_frames);
        }
    }
}

fn chord_frames(p: &DiamondSawPluckParams, n_tones: usize, hold_s: f64) -> usize {
    let strum = frames(p.strum_ms * 1e-3 * n_tones as f64, p.sample_rate);
    strum + frames(hold_s + p.release_s, p.sample_rate) + BLOCK + 2
}

/// Synthesize one plucked note in the given register role (for inspection and layering).
pub fn synthesize_diamond_pluck_note(
    params: &DiamondSawPluckParams,
    freq_hz: f64,
    role: PluckRole,
    hold_s: f64,
) -> Result<StereoBuffer, AudioError> {
    params.validate()?;
    check_freqs(&[freq_hz])?;
    check_hold(hold_s)?;
    let n = chord_frames(params, 0, hold_s);
    let mut out = vec![0.0_f32; 2 * n];
    let hold_frames = frames(hold_s, params.sample_rate);
    for v in voice_layout(params, role, freq_hz, 0x5EED) {
        render_saw_voice(&mut out, params, &v, hold_frames);
    }
    finalize(&mut out, params.peak_ceiling);
    Ok(StereoBuffer { sample_rate: params.sample_rate, samples: out })
}

/// Synthesize a plucked chord. `freqs_hz` may be in any order; the lowest tone becomes the chest
/// voice and the rest become upper voices with a micro-strum.
pub fn synthesize_diamond_pluck_chord(
    params: &DiamondSawPluckParams,
    freqs_hz: &[f64],
    hold_s: f64,
) -> Result<StereoBuffer, AudioError> {
    params.validate()?;
    check_freqs(freqs_hz)?;
    check_hold(hold_s)?;
    let mut sorted = freqs_hz.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let n = chord_frames(params, sorted.len(), hold_s);
    let mut out = vec![0.0_f32; 2 * n];
    mix_chord(&mut out, params, &sorted, 0, hold_s, 0xD1A0);
    finalize(&mut out, params.peak_ceiling);
    Ok(StereoBuffer { sample_rate: params.sample_rate, samples: out })
}

/// Mix a glass-chime voice into `out` starting at `start_frame`.
fn mix_chime(out: &mut [f32], p: &GlassChimeParams, freq: f64, start_frame: usize, hold_s: f64) {
    let sr = f64::from(p.sample_rate);
    let hold_frames = frames(hold_s, p.sample_rate);
    let release_frames = (p.release_s * sr).round().max(1.0) as usize;
    let total = hold_frames + release_frames;
    let index0 = p.safe_index(freq);
    let attack = (p.attack_ms * 1e-3 * sr).max(1.0);
    let spread = p.stereo_spread;
    let layers = [(-1.0_f64, -spread), (1.0, spread)];
    for (x, pan) in layers {
        let f = freq * cents(2.0 * x);
        let (gl, gr) = pan_gains(pan);
        let wc = TAU * f / sr;
        let wm = TAU * f * p.mod_ratio / sr;
        let phase0 = TAU * unit_phase(0xC11E ^ (x.to_bits()));
        for n in 0..total {
            let t = n as f64 / sr;
            let idx_t = index0 * (-t / p.index_tau_s).exp();
            let att = (n as f64 / attack).min(1.0);
            let rel = if n < hold_frames {
                1.0
            } else {
                let u = (n - hold_frames) as f64 / release_frames as f64;
                0.5 * (1.0 + (PI * u.min(1.0)).cos())
            };
            let env = (-t / p.amp_tau_s).exp() * att * rel;
            let y = ((phase0 + wc * n as f64 + idx_t * (wm * n as f64).sin()).sin()
                * env
                * p.gain
                / 2.0_f64.sqrt()) as f32;
            let i = 2 * (start_frame + n);
            if i + 1 < out.len() {
                out[i] += y * gl as f32;
                out[i + 1] += y * gr as f32;
            }
        }
    }
}

fn chime_frames(p: &GlassChimeParams, hold_s: f64) -> usize {
    frames(hold_s + p.release_s, p.sample_rate) + 2
}

/// Synthesize the FM `3.002 : 1` glass-chime cadence voice at `freq_hz`.
pub fn synthesize_glass_chime(
    params: &GlassChimeParams,
    freq_hz: f64,
    hold_s: f64,
) -> Result<StereoBuffer, AudioError> {
    params.validate()?;
    check_freqs(&[freq_hz])?;
    check_hold(hold_s)?;
    let mut out = vec![0.0_f32; 2 * chime_frames(params, hold_s)];
    mix_chime(&mut out, params, freq_hz, 0, hold_s);
    finalize(&mut out, params.peak_ceiling);
    Ok(StereoBuffer { sample_rate: params.sample_rate, samples: out })
}

/// Resolve a chord symbol into ascending MIDI notes via its default voicing.
fn chord_midi(chord: &Chord, root_octave: i16) -> Result<Vec<u8>, AudioError> {
    let mut midi = Vec::new();
    for p in chord.default_voicing(root_octave) {
        midi.push(p.midi().ok_or_else(|| {
            AudioError::InvalidInput(format!("pitch {p} is outside the MIDI range"))
        })?);
    }
    midi.sort_unstable();
    Ok(midi)
}

/// Synthesize a chord progression of diamond plucks, optionally resolved by a glass-chime coda.
pub fn synthesize_diamond_pluck_progression(
    chords: &[Chord],
    cfg: &DiamondProgressionConfig,
) -> Result<StereoBuffer, AudioError> {
    cfg.pluck.validate()?;
    cfg.chime.validate()?;
    if cfg.pluck.sample_rate != cfg.chime.sample_rate {
        return Err(AudioError::InvalidInput(
            "pluck and chime sample rates must match".into(),
        ));
    }
    if chords.is_empty() {
        return Err(AudioError::InvalidInput("at least one chord is required".into()));
    }
    if !cfg.bpm.is_finite() || !(20.0..=400.0).contains(&cfg.bpm) {
        return Err(AudioError::InvalidInput("bpm must be within 20..=400".into()));
    }
    if !cfg.beats_per_chord.is_finite() || !(0.25..=32.0).contains(&cfg.beats_per_chord) {
        return Err(AudioError::InvalidInput(
            "beats_per_chord must be within 0.25..=32".into(),
        ));
    }
    let sr = cfg.pluck.sample_rate;
    let chord_s = cfg.beats_per_chord * 60.0 / cfg.bpm;
    let mut voicings = Vec::with_capacity(chords.len());
    for c in chords {
        let freqs: Vec<f64> = chord_midi(c, cfg.root_octave)?
            .into_iter()
            .map(|m| midi_to_hz(f64::from(m)))
            .collect();
        check_freqs(&freqs)?;
        voicings.push(freqs);
    }
    let last_start = frames(chord_s * (chords.len() - 1) as f64, sr);
    let mut total = last_start + chord_frames(&cfg.pluck, 8, chord_s);
    let chime_freq = voicings
        .last()
        .and_then(|v| v.last())
        .map(|f| f * 2.0)
        .filter(|f| *f <= 8_000.0);
    let chime_hold = (chord_s * 1.5).max(0.5);
    if cfg.coda_chime && chime_freq.is_some() {
        total = total.max(last_start + chime_frames(&cfg.chime, chime_hold));
    }
    let mut out = vec![0.0_f32; 2 * total];
    for (ci, freqs) in voicings.iter().enumerate() {
        mix_chord(
            &mut out,
            &cfg.pluck,
            freqs,
            frames(chord_s * ci as f64, sr),
            chord_s,
            0xD1A0 ^ ((ci as u64 + 1) << 20),
        );
    }
    if cfg.coda_chime {
        if let Some(f) = chime_freq {
            mix_chime(&mut out, &cfg.chime, f, last_start, chime_hold);
        }
    }
    finalize(&mut out, cfg.pluck.peak_ceiling.min(cfg.chime.peak_ceiling));
    Ok(StereoBuffer { sample_rate: sr, samples: out })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Single-frequency DFT power (mean square of the projection) over `[start, end)` frames of
    /// one channel.
    fn tone_power(buf: &StereoBuffer, ch: usize, start: usize, end: usize, f: f64) -> f64 {
        let sr = f64::from(buf.sample_rate);
        // Hann-windowed so out-of-band leakage from the gated window stays negligible.
        let (mut re, mut im, mut wsum) = (0.0, 0.0, 0.0);
        let m = (end - start) as f64;
        for n in start..end.min(buf.samples.len() / 2) {
            let x = f64::from(buf.samples[2 * n + ch]);
            let w = 0.5 - 0.5 * (TAU * (n - start) as f64 / m).cos();
            let ph = TAU * f * n as f64 / sr;
            re += w * x * ph.cos();
            im += w * x * ph.sin();
            wsum += w;
        }
        (re * re + im * im) / (wsum * wsum)
    }

    fn band_power(buf: &StereoBuffer, start: usize, end: usize, lo: f64, hi: f64, step: f64) -> f64 {
        let mut f = lo;
        let mut acc = 0.0;
        while f <= hi {
            acc += tone_power(buf, 0, start, end, f) + tone_power(buf, 1, start, end, f);
            f += step;
        }
        acc
    }

    #[test]
    fn cutoff_trajectory_matches_formula_endpoints() {
        let p = DiamondSawPluckParams::default();
        assert!((pluck_cutoff_hz(&p, 0.0) - 11_800.0).abs() < 1e-9);
        // The snap stage has fallen to ~1 kHz after ~4 time constants (~100 ms).
        let fc26 = pluck_cutoff_hz(&p, 0.026);
        assert!(fc26 < 5_500.0 && fc26 > 4_000.0, "fc(26ms)={fc26}");
        let fc100 = pluck_cutoff_hz(&p, 0.100);
        assert!((900.0..1_200.0).contains(&fc100), "fc(100ms)={fc100}");
        let fc230 = pluck_cutoff_hz(&p, 0.230);
        assert!(fc230 < 700.0, "fc(230ms)={fc230}");
        assert!((pluck_cutoff_hz(&p, 30.0) - 370.0).abs() < 1e-6);
        // Strictly non-increasing.
        let mut prev = f64::INFINITY;
        for i in 0..2000 {
            let fc = pluck_cutoff_hz(&p, i as f64 * 0.001);
            assert!(fc <= prev + 1e-9);
            prev = fc;
        }
    }

    #[test]
    fn harmonic_count_stays_strictly_below_ceiling_and_nyquist() {
        for sr in [8_000_u32, 22_050, 32_000, 44_100, 48_000, 96_000] {
            for f0 in [20.0, 55.0, 130.81, 261.63, 1000.0, 3999.0, 7999.0] {
                let k = max_harmonic_below_ceiling(f0, sr, HARMONIC_CEILING_HZ);
                let lim = HARMONIC_CEILING_HZ.min(f64::from(sr) / 2.0);
                if k > 0 {
                    assert!(f0 * (k as f64) < lim, "sr={sr} f0={f0} k={k}");
                }
                assert!(
                    f0 * (k as f64 + 1.0) >= effective_ceiling(HARMONIC_CEILING_HZ, sr),
                    "not maximal: sr={sr} f0={f0} k={k}"
                );
            }
        }
        // Exact boundary: a partial landing exactly on the ceiling is excluded.
        assert_eq!(max_harmonic_below_ceiling(500.0, 96_000, 15_500.0), 30);
        assert_eq!(max_harmonic_below_ceiling(0.0, 44_100, 15_500.0), 0);
        assert_eq!(max_harmonic_below_ceiling(f64::NAN, 44_100, 15_500.0), 0);
    }

    #[test]
    fn pluck_has_no_energy_above_ceiling_and_is_finite_unclipped() {
        let p = DiamondSawPluckParams::default();
        let buf = synthesize_diamond_pluck_chord(&p, &[130.81, 164.81, 196.0, 246.94], 0.3).unwrap();
        assert!(buf.samples.iter().all(|s| s.is_finite()));
        let peak = buf.samples.iter().fold(0.0_f32, |a, s| a.max(s.abs()));
        assert!(peak > 0.05 && peak <= p.peak_ceiling as f32 + 1e-6, "peak={peak}");
        let early = frames(0.040, p.sample_rate);
        let in_band = band_power(&buf, 0, early, 2_000.0, 15_000.0, 250.0);
        let above = band_power(&buf, 0, early, 16_500.0, 21_500.0, 500.0);
        assert!(above < in_band * 1e-6, "above={above} in_band={in_band}");
    }

    #[test]
    fn low_sample_rate_never_aliases_past_nyquist() {
        let p = DiamondSawPluckParams { sample_rate: 16_000, ..Default::default() };
        let buf = synthesize_diamond_pluck_chord(&p, &[261.63, 329.63, 392.0], 0.2).unwrap();
        assert!(buf.samples.iter().all(|s| s.is_finite() && s.abs() <= 0.89 + 1e-6));
        assert!(p.effective_ceiling_hz() < 8_000.0);
    }

    #[test]
    fn two_stage_filter_drops_high_band_and_pillow_decays_smoothly() {
        let p = DiamondSawPluckParams::default();
        let buf = synthesize_diamond_pluck_chord(&p, &[130.81, 164.81, 196.0], 1.0).unwrap();
        let sr = p.sample_rate;
        let win = |a: f64, b: f64| (frames(a, sr), frames(b, sr));
        let (a0, a1) = win(0.0, 0.025);
        let (b0, b1) = win(0.080, 0.250);
        let hi_a = band_power(&buf, a0, a1, 4_000.0, 15_000.0, 200.0) / (a1 - a0) as f64;
        let hi_b = band_power(&buf, b0, b1, 4_000.0, 15_000.0, 200.0) / (b1 - b0) as f64;
        // Per-sample-normalised >4 kHz power must collapse (> 30 dB).
        assert!(hi_a / hi_b > 1_000.0, "hi_a={hi_a} hi_b={hi_b}");

        // Spectral centroids fall with the cutoff.
        let centroid = |s: usize, e: usize, lo: f64, hi: f64| {
            let (mut num, mut den) = (0.0, 0.0);
            let mut f = lo;
            while f <= hi {
                let w = tone_power(&buf, 0, s, e, f) + tone_power(&buf, 1, s, e, f);
                num += f * w;
                den += w;
                f += 100.0;
            }
            num / den.max(1e-30)
        };
        // Upper-band centroid collapses toward the 4 kHz floor and the 1-15 kHz centroid halves.
        assert!(centroid(a0, a1, 4_000.0, 15_000.0) > centroid(b0, b1, 4_000.0, 15_000.0) + 800.0);
        assert!(centroid(a0, a1, 1_000.0, 15_000.0) > 1.8 * centroid(b0, b1, 1_000.0, 15_000.0));

        // Warm <500 Hz pillow: a single chest-voice note decays without jumps after the attack.
        let note = synthesize_diamond_pluck_note(&p, 130.81, PluckRole::Chest, 1.0).unwrap();
        let mut first = 0.0;
        let mut prev: Option<f64> = None;
        for w in 0..10 {
            let s = frames(0.030 + 0.025 * w as f64, sr);
            let e = frames(0.055 + 0.025 * w as f64, sr);
            let pw = band_power(&note, s, e, 100.0, 500.0, 5.0);
            if w == 0 {
                first = pw;
            }
            if let Some(pp) = prev {
                let db = 10.0 * (pw / pp).log10();
                assert!(db < 0.5 && db > -2.0, "pillow step {db} dB at window {w}");
            }
            prev = Some(pw);
        }
        assert!(prev.unwrap() < first);
    }

    #[test]
    fn chest_is_mono_focused_while_upper_voices_are_wide() {
        let p = DiamondSawPluckParams::default();
        let corr = |b: &StereoBuffer| {
            let (mut ll, mut rr, mut lr) = (0.0_f64, 0.0_f64, 0.0_f64);
            for f in b.samples.chunks_exact(2) {
                let (l, r) = (f64::from(f[0]), f64::from(f[1]));
                ll += l * l;
                rr += r * r;
                lr += l * r;
            }
            lr / (ll * rr).sqrt()
        };
        let side_ratio = |b: &StereoBuffer| {
            let (mut m, mut s) = (0.0_f64, 0.0_f64);
            for f in b.samples.chunks_exact(2) {
                let (l, r) = (f64::from(f[0]), f64::from(f[1]));
                m += ((l + r) * 0.5).powi(2);
                s += ((l - r) * 0.5).powi(2);
            }
            s / m
        };
        let chest = synthesize_diamond_pluck_note(&p, 130.81, PluckRole::Chest, 0.6).unwrap();
        let upper = synthesize_diamond_pluck_note(&p, 261.63, PluckRole::Upper, 0.6).unwrap();
        let (cc, cu) = (corr(&chest), corr(&upper));
        assert!(cc > 0.85, "chest corr {cc}");
        assert!(cu < cc - 0.1, "upper corr {cu} vs chest {cc}");
        assert!(side_ratio(&upper) > 3.0 * side_ratio(&chest));
    }

    #[test]
    fn micro_strum_delays_each_upper_tone_by_strum_ms() {
        let p = DiamondSawPluckParams { strum_ms: 5.0, gain: 0.05, ..Default::default() };
        let chest_only = synthesize_diamond_pluck_chord(&p, &[110.0], 0.1).unwrap();
        let chord = synthesize_diamond_pluck_chord(&p, &[110.0, 523.25, 659.25], 0.1).unwrap();
        let strum = frames(0.005, p.sample_rate);
        let same = 2 * (strum - 1);
        assert_eq!(chord.samples[..same], chest_only.samples[..same]);
        let diverge = (strum..strum + 40).any(|n| chord.samples[2 * n] != chest_only.samples[2 * n]);
        assert!(diverge, "first upper tone must enter at ~strum_ms");
        // With no strum all tones sound on the downbeat.
        let p0 = DiamondSawPluckParams { strum_ms: 0.0, ..p };
        let flat = synthesize_diamond_pluck_chord(&p0, &[110.0, 523.25], 0.1).unwrap();
        let solo = synthesize_diamond_pluck_chord(&p0, &[110.0], 0.1).unwrap();
        assert!((1..40).any(|n| flat.samples[2 * n] != solo.samples[2 * n]));
    }

    #[test]
    fn deterministic_output() {
        let p = DiamondSawPluckParams::default();
        let a = synthesize_diamond_pluck_chord(&p, &[110.0, 220.0, 330.0], 0.2).unwrap();
        let b = synthesize_diamond_pluck_chord(&p, &[330.0, 110.0, 220.0], 0.2).unwrap();
        assert_eq!(a.samples, b.samples);
    }

    #[test]
    fn invalid_params_are_rejected() {
        let mut p = DiamondSawPluckParams::default();
        assert!(synthesize_diamond_pluck_chord(&p, &[], 0.2).is_err());
        assert!(synthesize_diamond_pluck_chord(&p, &[f64::NAN], 0.2).is_err());
        assert!(synthesize_diamond_pluck_chord(&p, &[220.0], 0.0).is_err());
        p.fc_pillow_hz = 5_000.0;
        assert!(synthesize_diamond_pluck_chord(&p, &[220.0], 0.2).is_err());
        let p = DiamondSawPluckParams { sample_rate: 0, ..Default::default() };
        assert!(p.validate().is_err());
        let p = DiamondSawPluckParams { upper_unison_voices: 0, ..Default::default() };
        assert!(p.validate().is_err());
        let p = DiamondSawPluckParams { chest_pan: f64::NAN, ..Default::default() };
        assert!(p.validate().is_err());
    }

    #[test]
    fn glass_chime_has_inharmonic_fm_partial_and_safe_bandwidth() {
        let p = GlassChimeParams::default();
        let f = 1046.5;
        let buf = synthesize_glass_chime(&p, f, 0.5).unwrap();
        assert!(buf.samples.iter().all(|s| s.is_finite() && s.abs() <= 0.89 + 1e-6));
        let n = frames(0.06, p.sample_rate);
        let carrier = tone_power(&buf, 0, 0, n, f);
        let sideband = tone_power(&buf, 0, 0, n, f * 3.002 + f);
        assert!(carrier > 0.0 && sideband > carrier * 1e-3, "no FM sideband");
        let ceiling = effective_ceiling(p.harmonic_ceiling_hz, p.sample_rate);
        let idx = p.safe_index(f);
        assert!(f + (idx + 1.0).floor() * f * p.mod_ratio <= ceiling + 1e-9);
        let above = band_power(&buf, 0, n, 16_500.0, 21_000.0, 500.0);
        let below = band_power(&buf, 0, n, 500.0, 15_000.0, 250.0);
        assert!(above < below * 1e-3, "above={above} below={below}");
        // High carriers fall back to a pure sine rather than aliasing.
        assert_eq!(p.safe_index(7_000.0), 0.0);
    }

    #[test]
    fn progression_renders_with_coda_chime() {
        let chords: Vec<Chord> = ["Dm7", "G7", "Cmaj7"].iter().map(|s| s.parse().unwrap()).collect();
        let cfg = DiamondProgressionConfig { bpm: 240.0, beats_per_chord: 1.0, ..Default::default() };
        let with = synthesize_diamond_pluck_progression(&chords, &cfg).unwrap();
        let without = synthesize_diamond_pluck_progression(
            &chords,
            &DiamondProgressionConfig { coda_chime: false, ..cfg.clone() },
        )
        .unwrap();
        assert!(with.samples.iter().all(|s| s.is_finite()));
        assert!(with.samples.len() >= without.samples.len());
        assert_ne!(with.samples, without.samples);
        assert!(synthesize_diamond_pluck_progression(&[], &cfg).is_err());
        let bad = DiamondProgressionConfig { bpm: f64::NAN, ..cfg };
        assert!(synthesize_diamond_pluck_progression(&chords, &bad).is_err());
    }
}
