//! Zero-asset polyphonic Electric Piano (Rhodes), Warm Concert Piano,
//! Acoustic Upright Bass, and Brushed Jazz Ride / Hi-Hat synthesizer.

use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SynthPatch {
    #[default]
    ElectricPiano,
    WarmPiano,
    UprightBass,
}

/// Render a single musical voice additively into an interleaved stereo buffer (`L, R, L, R...`).
pub fn mix_voice(
    out: &mut [f32],
    sample_rate: u32,
    start_sec: f64,
    dur_sec: f64,
    freq_hz: f64,
    gain: f32,
    pan: f32,
    patch: SynthPatch,
) {
    let sr = sample_rate as f64;
    let release_sec = match patch {
        SynthPatch::ElectricPiano => 0.34,
        SynthPatch::WarmPiano => 0.42,
        SynthPatch::UprightBass => 0.20,
    };
    let attack_sec = match patch {
        SynthPatch::UprightBass => 0.007,
        _ => 0.004,
    };
    let total_sec = dur_sec + release_sec;

    let start_frame = (start_sec.max(0.0) * sr).round() as usize;
    let total_frames = (total_sec * sr).ceil() as usize;
    let buf_frames = out.len() / 2;
    let end_frame = (start_frame + total_frames).min(buf_frames);
    if start_frame >= end_frame {
        return;
    }

    // Equal-power stereo pan (-1.0 left .. +1.0 right)
    let angle = ((pan.clamp(-1.0, 1.0) + 1.0) * 0.25 * std::f32::consts::PI) as f64;
    let pan_l = angle.cos() as f32;
    let pan_r = angle.sin() as f32;

    // Higher notes decay naturally faster than bass notes
    let reg_decay = (261.63 / freq_hz.max(40.0)).powf(0.32).clamp(0.45, 2.3);

    for frame in start_frame..end_frame {
        let t = (frame - start_frame) as f64 / sr;
        let att = if t < attack_sec { t / attack_sec } else { 1.0 };
        let rel = if t > dur_sec {
            (-((t - dur_sec) / (release_sec * 0.30))).exp()
        } else {
            1.0
        };

        let sample = match patch {
            SynthPatch::ElectricPiano => {
                // Rhodes-style warm fundamental + soft FM bell tine + gentle 2nd/3rd harmonic
                let body_env = (-t / (1.65 * reg_decay)).exp();
                let tine_env = (-t / (0.085 * reg_decay)).exp();
                let mod_index = 1.65 * tine_env * (gain as f64).min(1.0);
                let phase = TAU * freq_hz * t;
                let fm_tine = (phase + mod_index * (TAU * freq_hz * 7.0 * t).sin()).sin();
                let h1 = phase.sin();
                let h2 = 0.22 * (2.0 * phase).sin() * (-t / (0.75 * reg_decay)).exp();
                let h3 = 0.08 * (3.0 * phase).sin() * (-t / (0.42 * reg_decay)).exp();
                (0.58 * h1 + 0.30 * fm_tine * tine_env + h2 + h3) * body_env
            }
            SynthPatch::WarmPiano => {
                // Acoustic grand-inspired unison string pair (subtle 0.6 cent detune) + hammer warmth
                let body_env = (-t / (1.60 * reg_decay)).exp();
                let bright_env = (-t / (0.30 * reg_decay)).exp();
                let hammer = (-t / 0.022).exp();
                let p = TAU * freq_hz * t;
                let p_det = TAU * (freq_hz * 1.00035) * t;
                let s1 = 0.62 * p.sin() + 0.38 * p_det.sin();
                let s2 = 0.40 * (2.0 * p).sin() * (-t / (1.05 * reg_decay)).exp();
                let s3 = 0.20 * (3.0 * p).sin() * bright_env;
                let s4 = 0.10 * (4.0 * p).sin() * bright_env * bright_env;
                let s5 = 0.05 * (5.0 * p).sin() * (-t / 0.12).exp();
                let click = 0.04 * (7.1 * p).sin() * hammer;
                (s1 + s2 + s3 + s4 + s5 + click) * 0.56 * body_env
            }
            SynthPatch::UprightBass => {
                // Woody plucked acoustic upright bass: slight pitch settle on attack + warm resonant body
                let pitch_env = 1.0 + 0.018 * (-t / 0.014).exp();
                let body_env = (-t / 0.58).exp();
                let pluck_env = (-t / 0.055).exp();
                let p = TAU * (freq_hz * pitch_env) * t;
                let h1 = 0.78 * p.sin();
                let h2 = 0.34 * (2.0 * p).sin() * (-t / 0.30).exp();
                let h3 = 0.15 * (3.0 * p).sin() * pluck_env;
                let thump = 0.14 * (TAU * 92.0 * t).sin() * (-t / 0.028).exp();
                (h1 + h2 + h3 + thump) * 0.85 * body_env
            }
        };

        let v = (sample * att * rel) as f32 * gain;
        let idx = frame * 2;
        out[idx] += v * pan_l;
        out[idx + 1] += v * pan_r;
    }
}

/// Mix a tasteful, warm acoustic jazz ride cymbal ("spang-a-lang") + soft hi-hat chick on beats 2 & 4
/// directly into an interleaved stereo PCM buffer!
pub fn mix_swing_drums(
    out: &mut [f32],
    sample_rate: u32,
    total_beats: f64,
    bpm: f64,
    swing_ratio: f64,
) {
    let sr = sample_rate as f64;
    let spb = 60.0 / bpm;
    let buf_frames = out.len() / 2;
    let num_beats = total_beats.ceil() as usize;

    // Deterministic lightweight noise generator for warm bronze cymbal shimmer
    let mut rng: u64 = 0x1234_5678_9ABC_DEF0;
    let mut next_noise = || -> f64 {
        rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((rng >> 33) as f64 / (u32::MAX as f64)) * 2.0 - 1.0
    };

    let mix_ride_hit = |buf: &mut [f32], start_sec: f64, accent: f32, rng_fn: &mut dyn FnMut() -> f64| {
        let start_f = (start_sec * sr).round() as usize;
        let dur_f = (0.28 * sr) as usize;
        let end_f = (start_f + dur_f).min(buf_frames);
        let mut prev_n = 0.0_f64;
        for f in start_f..end_f {
            let t = (f - start_f) as f64 / sr;
            // High-passed shimmer + bronze inharmonic bell partials
            let raw = rng_fn();
            let hp = raw - 0.82 * prev_n;
            prev_n = raw;
            let ping = 0.28 * (TAU * 2890.0 * t).sin() * (-t / 0.032).exp()
                + 0.20 * (TAU * 4370.0 * t).sin() * (-t / 0.045).exp()
                + 0.14 * (TAU * 6120.0 * t).sin() * (-t / 0.060).exp();
            let wash = 0.34 * hp * (-t / 0.11).exp();
            let env = if t < 0.002 { t / 0.002 } else { 1.0 };
            let s = ((ping + wash) * env) as f32 * accent * 0.075;
            let idx = f * 2;
            // Ride sits slightly right like a real jazz drum kit!
            buf[idx] += s * 0.52;
            buf[idx + 1] += s * 0.85;
        }
    };

    let mix_hihat_chick = |buf: &mut [f32], start_sec: f64, rng_fn: &mut dyn FnMut() -> f64| {
        let start_f = (start_sec * sr).round() as usize;
        let dur_f = (0.065 * sr) as usize;
        let end_f = (start_f + dur_f).min(buf_frames);
        let mut prev_n = 0.0_f64;
        for f in start_f..end_f {
            let t = (f - start_f) as f64 / sr;
            let raw = rng_fn();
            let hp = raw - 0.88 * prev_n;
            prev_n = raw;
            let s = (hp * (-t / 0.018).exp()) as f32 * 0.055;
            let idx = f * 2;
            // Hi-hat sits slightly left!
            buf[idx] += s * 0.82;
            buf[idx + 1] += s * 0.55;
        }
    };

    let mix_kick_feather = |buf: &mut [f32], start_sec: f64, gain: f32| {
        // Subtle acoustic jazz "feathered" bass drum on beats 1 & 3 (warm 58–95 Hz body thump)
        let start_f = (start_sec * sr).round() as usize;
        let dur_f = (0.14 * sr) as usize;
        let end_f = (start_f + dur_f).min(buf_frames);
        for f in start_f..end_f {
            let t = (f - start_f) as f64 / sr;
            let freq = 54.0 + 48.0 * (-t / 0.022).exp();
            let env = if t < 0.004 { t / 0.004 } else { (-t / 0.048).exp() };
            let s = ((TAU * freq * t).sin() * env) as f32 * gain * 0.085;
            let idx = f * 2;
            buf[idx] += s * 0.72;
            buf[idx + 1] += s * 0.72;
        }
    };

    let mix_brush_swish = |buf: &mut [f32], start_sec: f64, rng_fn: &mut dyn FnMut() -> f64| {
        // Soft warm brushed-snare air swish on beats 2 & 4
        let start_f = (start_sec * sr).round() as usize;
        let dur_f = (0.12 * sr) as usize;
        let end_f = (start_f + dur_f).min(buf_frames);
        let mut lp = 0.0_f64;
        for f in start_f..end_f {
            let t = (f - start_f) as f64 / sr;
            let n = rng_fn();
            lp = lp + 0.28 * (n - lp);
            let env = if t < 0.015 { t / 0.015 } else { (-((t - 0.015) / 0.045)).exp() };
            let s = (lp * env) as f32 * 0.036;
            let idx = f * 2;
            buf[idx] += s * 0.78;
            buf[idx + 1] += s * 0.64;
        }
    };

    for b in 0..num_beats {
        let beat_in_bar = b % 4;
        let base_sec = b as f64 * spb;
        // Classic jazz ride pattern: beat 1, beat 2, skip-beat 2&, beat 3, beat 4, skip-beat 4&
        let accent = if beat_in_bar == 1 || beat_in_bar == 3 { 1.05 } else { 0.85 };
        mix_ride_hit(out, base_sec, accent, &mut next_noise);
        if beat_in_bar == 0 || beat_in_bar == 2 {
            mix_kick_feather(out, base_sec, if beat_in_bar == 0 { 1.0 } else { 0.72 });
        }
        if beat_in_bar == 1 || beat_in_bar == 3 {
            mix_hihat_chick(out, base_sec, &mut next_noise);
            mix_brush_swish(out, base_sec, &mut next_noise);
            let skip_sec = (b as f64 + swing_ratio.clamp(0.55, 0.67)) * spb;
            if (b as f64 + swing_ratio) < total_beats {
                mix_ride_hit(out, skip_sec, 0.62, &mut next_noise);
            }
        }
    }
}

/// Subtle warm concert-room ambience (lightweight stereo multi-tap early reflections)
/// so solo piano and trio recordings breathe naturally instead of sounding bone-dry.
pub fn apply_room_ambience(samples: &mut [f32], sample_rate: u32) {
    let frames = samples.len() / 2;
    let d1 = ((0.037 * sample_rate as f64) as usize).max(1);
    let d2 = ((0.059 * sample_rate as f64) as usize).max(1);
    let d3 = ((0.089 * sample_rate as f64) as usize).max(1);
    let dry = samples.to_vec();
    for f in 0..frames {
        let mut wl = 0.0_f32;
        let mut wr = 0.0_f32;
        if f >= d1 {
            wl += dry[(f - d1) * 2 + 1] * 0.11;
            wr += dry[(f - d1) * 2] * 0.10;
        }
        if f >= d2 {
            wl += dry[(f - d2) * 2] * 0.075;
            wr += dry[(f - d2) * 2 + 1] * 0.085;
        }
        if f >= d3 {
            wl += dry[(f - d3) * 2 + 1] * 0.05;
            wr += dry[(f - d3) * 2] * 0.05;
        }
        samples[f * 2] += wl;
        samples[f * 2 + 1] += wr;
    }
}

/// Soft master limiter preserving dynamics while guaranteeing `[-0.95, 0.95]` headroom.
pub fn soft_limit(samples: &mut [f32]) {
    let peak = samples
        .iter()
        .fold(0.0_f32, |acc, &s| acc.max(s.abs()));
    let drive = if peak > 0.85 { 0.85 / peak } else { 1.0 };
    for s in samples.iter_mut() {
        *s = (*s * drive).tanh() * 0.92;
    }
}
