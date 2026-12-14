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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum DrumGroove {
    #[default]
    Swing,
    Bossa,
    BoomBap,
    BalladBrushes,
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
    mix_groove_drums(out, sample_rate, total_beats, bpm, swing_ratio, DrumGroove::Swing);
}

/// Mix a zero-asset drum groove (`Swing`, `Bossa`, `BoomBap`, or `BalladBrushes`) over `total_beats`.
pub fn mix_groove_drums(
    out: &mut [f32],
    sample_rate: u32,
    total_beats: f64,
    bpm: f64,
    swing_ratio: f64,
    groove: DrumGroove,
) {
    let sr = sample_rate as f64;
    let spb = 60.0 / bpm;
    let buf_frames = out.len() / 2;
    let num_beats = total_beats.ceil() as usize;

    // Deterministic lightweight noise generator for warm bronze cymbal shimmer & dusty snare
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
            buf[idx] += s * 0.52;
            buf[idx + 1] += s * 0.85;
        }
    };

    let mix_hihat_chick = |buf: &mut [f32], start_sec: f64, gain: f32, rng_fn: &mut dyn FnMut() -> f64| {
        let start_f = (start_sec * sr).round() as usize;
        let dur_f = (0.065 * sr) as usize;
        let end_f = (start_f + dur_f).min(buf_frames);
        let mut prev_n = 0.0_f64;
        for f in start_f..end_f {
            let t = (f - start_f) as f64 / sr;
            let raw = rng_fn();
            let hp = raw - 0.88 * prev_n;
            prev_n = raw;
            let s = (hp * (-t / 0.016).exp()) as f32 * 0.055 * gain;
            let idx = f * 2;
            buf[idx] += s * 0.82;
            buf[idx + 1] += s * 0.55;
        }
    };

    let mix_kick = |buf: &mut [f32], start_sec: f64, gain: f32, punch: bool| {
        let start_f = (start_sec * sr).round() as usize;
        let dur_f = (if punch { 0.20 } else { 0.14 } * sr) as usize;
        let end_f = (start_f + dur_f).min(buf_frames);
        for f in start_f..end_f {
            let t = (f - start_f) as f64 / sr;
            let (base_hz, sweep_hz, sweep_tau, decay_tau, level) = if punch {
                (48.0, 96.0, 0.018, 0.085, 0.24)
            } else {
                (54.0, 48.0, 0.022, 0.048, 0.085)
            };
            let freq = base_hz + sweep_hz * (-t / sweep_tau).exp();
            let env = if t < 0.003 { t / 0.003 } else { (-t / decay_tau).exp() };
            let thump = (TAU * freq * t).sin() + if punch { 0.25 * (TAU * freq * 2.0 * t).sin() * (-t / 0.025).exp() } else { 0.0 };
            let s = (thump * env) as f32 * gain * level;
            let idx = f * 2;
            buf[idx] += s * 0.72;
            buf[idx + 1] += s * 0.72;
        }
    };

    let mix_brush_swish = |buf: &mut [f32], start_sec: f64, gain: f32, rng_fn: &mut dyn FnMut() -> f64| {
        let start_f = (start_sec * sr).round() as usize;
        let dur_f = (0.14 * sr) as usize;
        let end_f = (start_f + dur_f).min(buf_frames);
        let mut lp = 0.0_f64;
        for f in start_f..end_f {
            let t = (f - start_f) as f64 / sr;
            let n = rng_fn();
            lp = lp + 0.28 * (n - lp);
            let env = if t < 0.016 { t / 0.016 } else { (-((t - 0.016) / 0.052)).exp() };
            let s = (lp * env) as f32 * 0.036 * gain;
            let idx = f * 2;
            buf[idx] += s * 0.78;
            buf[idx + 1] += s * 0.64;
        }
    };

    let mix_rim_click = |buf: &mut [f32], start_sec: f64, gain: f32| {
        let start_f = (start_sec * sr).round() as usize;
        let dur_f = (0.045 * sr) as usize;
        let end_f = (start_f + dur_f).min(buf_frames);
        for f in start_f..end_f {
            let t = (f - start_f) as f64 / sr;
            let env = (-t / 0.0085).exp();
            let wood = 0.65 * (TAU * 980.0 * t).sin() + 0.35 * (TAU * 1760.0 * t).sin();
            let s = (wood * env) as f32 * 0.11 * gain;
            let idx = f * 2;
            buf[idx] += s * 0.78;
            buf[idx + 1] += s * 0.62;
        }
    };

    let mix_boombap_snare = |buf: &mut [f32], start_sec: f64, gain: f32, rng_fn: &mut dyn FnMut() -> f64| {
        let start_f = (start_sec * sr).round() as usize;
        let dur_f = (0.17 * sr) as usize;
        let end_f = (start_f + dur_f).min(buf_frames);
        let mut lp = 0.0_f64;
        for f in start_f..end_f {
            let t = (f - start_f) as f64 / sr;
            let raw = rng_fn();
            lp = lp + 0.48 * (raw - lp);
            let body = (TAU * (188.0 + 45.0 * (-t / 0.015).exp()) * t).sin() * (-t / 0.042).exp();
            let snap = lp * (-t / 0.068).exp();
            let env = if t < 0.002 { t / 0.002 } else { 1.0 };
            let s = ((0.48 * body + 0.65 * snap) * env) as f32 * 0.19 * gain;
            let idx = f * 2;
            buf[idx] += s * 0.74;
            buf[idx + 1] += s * 0.70;
        }
    };

    match groove {
        DrumGroove::Swing => {
            for b in 0..num_beats {
                let beat_in_bar = b % 4;
                let base_sec = b as f64 * spb;
                let accent = if beat_in_bar == 1 || beat_in_bar == 3 { 1.05 } else { 0.85 };
                mix_ride_hit(out, base_sec, accent, &mut next_noise);
                if beat_in_bar == 0 || beat_in_bar == 2 {
                    mix_kick(out, base_sec, if beat_in_bar == 0 { 1.0 } else { 0.72 }, false);
                }
                if beat_in_bar == 1 || beat_in_bar == 3 {
                    mix_hihat_chick(out, base_sec, 1.0, &mut next_noise);
                    mix_brush_swish(out, base_sec, 1.0, &mut next_noise);
                    let skip_beat = b as f64 + swing_ratio.clamp(0.55, 0.67);
                    if skip_beat < total_beats {
                        mix_ride_hit(out, skip_beat * spb, 0.62, &mut next_noise);
                    }
                }
            }
        }
        DrumGroove::Bossa => {
            let clave_hits: [f64; 5] = [0.0, 1.5, 3.0, 5.0, 6.5];
            let num_two_bars = (total_beats / 8.0).ceil() as usize;
            for b in 0..num_beats {
                let base_sec = b as f64 * spb;
                mix_hihat_chick(out, base_sec, 0.52, &mut next_noise);
                let off_beat = b as f64 + 0.5;
                if off_beat < total_beats {
                    mix_hihat_chick(out, off_beat * spb, 0.36, &mut next_noise);
                }
                let bib = b % 4;
                if bib == 0 || bib == 2 {
                    mix_kick(out, base_sec, if bib == 0 { 1.0 } else { 0.82 }, false);
                }
                if bib == 1 || bib == 3 {
                    let surdo_pick = b as f64 + 0.5;
                    if surdo_pick < total_beats {
                        mix_kick(out, surdo_pick * spb, 0.62, false);
                    }
                }
            }
            for pair in 0..num_two_bars {
                for &offset in &clave_hits {
                    let pos = pair as f64 * 8.0 + offset;
                    if pos < total_beats {
                        mix_rim_click(out, pos * spb, 0.92);
                    }
                }
            }
        }
        DrumGroove::BoomBap => {
            let num_bars = (total_beats / 4.0).ceil() as usize;
            let sw = swing_ratio.clamp(0.57, 0.64);
            for bar in 0..num_bars {
                let b0 = bar as f64 * 4.0;
                for beat in 0..4 {
                    let pos = b0 + beat as f64;
                    if pos < total_beats {
                        mix_hihat_chick(out, pos * spb, if beat % 2 == 0 { 0.88 } else { 0.62 }, &mut next_noise);
                    }
                    let off = pos + sw;
                    if off < total_beats {
                        mix_hihat_chick(out, off * spb, 0.45, &mut next_noise);
                    }
                }
                for &(sn_off, gain) in &[(1.0, 1.0_f32), (3.0, 0.95_f32)] {
                    let pos = b0 + sn_off;
                    if pos < total_beats {
                        mix_boombap_snare(out, pos * spb + 0.005, gain, &mut next_noise);
                    }
                }
                let kicks: &[(f64, f32)] = if bar % 2 == 0 {
                    &[(0.0, 1.0), (1.0 + sw, 0.78), (2.5, 0.90)]
                } else {
                    &[(0.0, 1.0), (0.0 + sw, 0.55), (2.0, 0.88), (2.0 + sw, 0.72)]
                };
                for &(k_off, gain) in kicks {
                    let pos = b0 + k_off;
                    if pos < total_beats {
                        mix_kick(out, pos * spb, gain, true);
                    }
                }
            }
        }
        DrumGroove::BalladBrushes => {
            for b in 0..num_beats {
                let bib = b % 4;
                let base_sec = b as f64 * spb;
                mix_brush_swish(out, base_sec, if bib == 1 || bib == 3 { 1.05 } else { 0.65 }, &mut next_noise);
                if bib == 0 {
                    mix_kick(out, base_sec, 0.55, false);
                }
                if bib == 1 || bib == 3 {
                    mix_ride_hit(out, base_sec, 0.42, &mut next_noise);
                }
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
