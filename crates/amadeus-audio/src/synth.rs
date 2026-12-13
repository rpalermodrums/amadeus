//! Zero-asset polyphonic Electric Piano (Rhodes) and Warm Piano synthesizer.

use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SynthPatch {
    #[default]
    ElectricPiano,
    WarmPiano,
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
        SynthPatch::ElectricPiano => 0.30,
        SynthPatch::WarmPiano => 0.25,
    };
    let attack_sec = 0.004;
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
    let reg_decay = (261.63 / freq_hz.max(40.0)).powf(0.32).clamp(0.45, 2.2);

    for frame in start_frame..end_frame {
        let t = (frame - start_frame) as f64 / sr;
        let att = if t < attack_sec { t / attack_sec } else { 1.0 };
        let rel = if t > dur_sec {
            (-((t - dur_sec) / (release_sec * 0.28))).exp()
        } else {
            1.0
        };

        let sample = match patch {
            SynthPatch::ElectricPiano => {
                // Rhodes-style warm fundamental + soft FM bell tine + gentle 2nd/3rd harmonic
                let body_env = (-t / (1.55 * reg_decay)).exp();
                let tine_env = (-t / (0.085 * reg_decay)).exp();
                let mod_index = 1.65 * tine_env * (gain as f64).min(1.0);
                let phase = TAU * freq_hz * t;
                let fm_tine = (phase + mod_index * (TAU * freq_hz * 7.0 * t).sin()).sin();
                let h1 = (phase).sin();
                let h2 = 0.22 * (2.0 * phase).sin() * (-t / (0.7 * reg_decay)).exp();
                let h3 = 0.08 * (3.0 * phase).sin() * (-t / (0.4 * reg_decay)).exp();
                (0.58 * h1 + 0.30 * fm_tine * tine_env + h2 + h3) * body_env
            }
            SynthPatch::WarmPiano => {
                // Mellow acoustic-inspired additive stack with subtle brightness decay
                let body_env = (-t / (1.35 * reg_decay)).exp();
                let bright_env = (-t / (0.28 * reg_decay)).exp();
                let p = TAU * freq_hz * t;
                let s1 = p.sin();
                let s2 = 0.42 * (2.0 * p).sin() * (-t / (0.9 * reg_decay)).exp();
                let s3 = 0.22 * (3.0 * p).sin() * bright_env;
                let s4 = 0.11 * (4.0 * p).sin() * bright_env * bright_env;
                let s5 = 0.05 * (5.0 * p).sin() * (-t / 0.10).exp();
                (s1 + s2 + s3 + s4 + s5) * 0.56 * body_env
            }
        };

        let v = (sample * att * rel) as f32 * gain;
        let idx = frame * 2;
        out[idx] += v * pan_l;
        out[idx + 1] += v * pan_r;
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
