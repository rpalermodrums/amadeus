//! Zero-asset polyphonic Studio Electric Piano (Fender Rhodes Mark I),
//! Felt-Hammer Warm Concert Grand, Phase-Accurate Acoustic Upright Bass,
//! Multi-Groove Acoustic/Dusty Jazz Drums, and Warm Damped Studio Room Reverb.

use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SynthPatch {
    #[default]
    ElectricPiano,
    WarmPiano,
    UprightBass,
    /// Warm breathy jazz Tenor Sax / Horn (woody reed harmonics + breath chiff + delayed vibrato).
    TenorSax,
    /// Intimate Miles Davis Harmon-mute / Flugelhorn jazz trumpet (focused brass formant + velvety lip attack).
    MutedTrumpet,
    /// Hollow-body archtop jazz guitar (Grant Green / Wes Montgomery warm plectrum + spruce body).
    JazzGuitar,
    /// Felt-mallet Vibraphone (Milt Jackson crystalline bar + gentle 5.4 Hz motor vibrato).
    Vibraphone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum DrumGroove {
    #[default]
    Swing,
    Bossa,
    BoomBap,
    BalladBrushes,
}

/// Fast deterministic noise helper for felt hammers, woody bass plucks, and cymbals.
#[inline]
fn lcg_noise(state: &mut u64) -> f64 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    ((*state >> 33) as f64 / (u32::MAX as f64)) * 2.0 - 1.0
}

#[inline]
fn step_phasor(sx: &mut f64, cx: &mut f64, s_step: f64, c_step: f64) {
    let nx = *sx * c_step + *cx * s_step;
    let nc = *cx * c_step - *sx * s_step;
    *sx = nx;
    *cx = nc;
}

/// Render a single musical voice additively into an interleaved stereo buffer (`L, R, L, R...`).
///
/// Uses patch-specialized tight inner loops, Chebyshev harmonic polynomials, and precomputed
/// recursive phasors & multiplicative decay envelopes (zero per-sample `exp()`/`powf()` calls)
/// for fast native & WASM synthesis with zero NaN/clipping risk.
#[allow(clippy::too_many_arguments)]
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
    if sample_rate == 0
        || out.len() < 2
        || !start_sec.is_finite()
        || !dur_sec.is_finite()
        || dur_sec <= 0.0
        || !freq_hz.is_finite()
        || freq_hz <= 10.0
        || freq_hz > 20_000.0
        || !gain.is_finite()
        || gain <= 0.0
    {
        return;
    }

    let sr = sample_rate as f64;
    let inv_sr = 1.0 / sr;
    let release_sec = match patch {
        SynthPatch::ElectricPiano => 0.42,
        SynthPatch::WarmPiano => 0.52,
        SynthPatch::UprightBass => 0.24,
        SynthPatch::TenorSax => 0.13,
        SynthPatch::MutedTrumpet => 0.11,
        SynthPatch::JazzGuitar => 0.34,
        SynthPatch::Vibraphone => 0.72,
    };
    let attack_sec = match patch {
        SynthPatch::UprightBass => 0.0035,
        SynthPatch::ElectricPiano => 0.0045,
        SynthPatch::WarmPiano => 0.0035,
        SynthPatch::TenorSax => 0.022,
        SynthPatch::MutedTrumpet => 0.014,
        SynthPatch::JazzGuitar => 0.004,
        SynthPatch::Vibraphone => 0.006,
    };
    let total_sec = dur_sec + release_sec;

    let start_frame = (start_sec.max(0.0) * sr).round() as usize;
    let total_frames = (total_sec * sr).ceil() as usize;
    let buf_frames = out.len() / 2;
    let end_frame = start_frame.saturating_add(total_frames).min(buf_frames);
    if start_frame >= end_frame {
        return;
    }

    // Equal-power stereo pan (-1.0 left .. +1.0 right)
    let pan_clamped = if pan.is_finite() { pan.clamp(-1.0, 1.0) } else { 0.0 };
    let angle = ((pan_clamped + 1.0) * 0.25 * std::f32::consts::PI) as f64;
    let pan_l = angle.cos() as f32;
    let pan_r = angle.sin() as f32;

    // Velocity-sensitive timbre brightness: soft comping stays velvety & dark; loud solo notes bloom!
    let vel_norm = (gain as f64 / 0.26).clamp(0.22, 1.35);
    let bright = vel_norm.powf(1.35);
    let reg_decay = (261.63 / freq_hz.max(40.0)).powf(0.36).clamp(0.42, 2.4);

    let mut rng: u64 = (start_frame as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((freq_hz * 100.0) as u64)
        ^ 0xA5A5_5A5A_1234_5678;

    let att_frames = (attack_sec * sr).max(1.0);
    let inv_att_frames = 1.0 / att_frames;
    let att_frames_usize = att_frames.ceil() as usize;
    let dur_frames = (dur_sec * sr).round() as usize;
    let rel_step = (-inv_sr / (release_sec * 0.30)).exp();
    let hammer_step = (-inv_sr / 0.011).exp();
    let body_step = (-inv_sr / (1.85 * reg_decay)).exp();
    let h2_step = (-inv_sr / (1.05 * reg_decay)).exp();
    let h3_step = (-inv_sr / (0.44 * reg_decay)).exp();
    let tine_step = (-inv_sr / (0.095 * reg_decay)).exp();

    let mut rel_env = 1.0_f64;
    let mut hammer_env = 1.0_f64;
    let mut felt_lp = 0.0_f64;

    match patch {
        SynthPatch::ElectricPiano => {
            let (s1_step, c1_step) = (TAU * freq_hz * inv_sr).sin_cos();
            let (st_step, ct_step) = (TAU * (freq_hz * 7.0) * inv_sr).sin_cos();
            let (str_step, ctr_step) = (TAU * 3.6 * inv_sr).sin_cos();
            let (mut sx1, mut cx1) = (0.0_f64, 1.0_f64);
            let (mut sxt, mut cxt) = (0.0_f64, 1.0_f64);
            let (mut sxtr, mut cxtr) = (start_sec * TAU * 3.6).sin_cos();
            let mut body_env = 1.0_f64;
            let mut h2_env = 1.0_f64;
            let mut h3_env = 1.0_f64;
            let mut tine_env = 1.0_f64;
            let bark_base = 0.20 + 0.24 * bright;
            let tine_coeff = 0.22 * bright;
            let fm_coeff = 0.65 * bright;
            let h3_coeff = 0.08 * bright;
            let g_l = gain * pan_l;
            let g_r = gain * pan_r;

            for frame in start_frame..end_frame {
                let local = frame - start_frame;
                let att = if local < att_frames_usize {
                    let x = local as f64 * inv_att_frames;
                    x * x * (3.0 - 2.0 * x)
                } else {
                    1.0
                };
                if local > dur_frames {
                    rel_env *= rel_step;
                    if rel_env < 1e-4 {
                        break;
                    }
                }
                let s1 = sx1;
                let c1 = cx1;
                let s2 = 2.0 * s1 * c1;
                let c2 = 2.0 * c1 * c1 - 1.0;
                let s3 = s1 * (2.0 * c2 + 1.0);

                let felt_transient = if hammer_env > 0.015 {
                    let n = lcg_noise(&mut rng);
                    felt_lp += 0.24 * (n - felt_lp);
                    felt_lp * hammer_env
                } else {
                    0.0
                };
                let tine = if tine_env > 0.004 {
                    (s1 + (fm_coeff * tine_env) * sxt).sin() * (tine_coeff * tine_env)
                } else {
                    0.0
                };
                let raw = (0.70 * s1
                    + (bark_base * h2_env) * s2
                    + (h3_coeff * h3_env) * s3
                    + tine
                    + 0.05 * felt_transient)
                    * body_env;
                let warm = raw + 0.07 * raw * raw - 0.04 * raw * raw * raw;
                let env = (warm * att * rel_env) as f32;
                let trem = 0.16 * sxtr as f32;
                let idx = frame * 2;
                out[idx] += env * g_l * (1.0 + trem);
                out[idx + 1] += env * g_r * (1.0 - trem);

                step_phasor(&mut sx1, &mut cx1, s1_step, c1_step);
                if tine_env > 0.004 {
                    step_phasor(&mut sxt, &mut cxt, st_step, ct_step);
                    tine_env *= tine_step;
                }
                step_phasor(&mut sxtr, &mut cxtr, str_step, ctr_step);
                body_env *= body_step;
                h2_env *= h2_step;
                h3_env *= h3_step;
                hammer_env *= hammer_step;
            }
        }
        SynthPatch::WarmPiano => {
            let detune_ratio = 1.00042 + 0.00018 * (freq_hz / 523.25).clamp(0.0, 1.5);
            let (s1_step, c1_step) = (TAU * freq_hz * inv_sr).sin_cos();
            let (sd_step, cd_step) = (TAU * (freq_hz * detune_ratio) * inv_sr).sin_cos();
            let (mut sx1, mut cx1) = (0.0_f64, 1.0_f64);
            let (mut sxd, mut cxd) = (0.0_f64, 1.0_f64);
            let mut body_env = 1.0_f64;
            let mut h2_env = 1.0_f64;
            let mut h3_env = 1.0_f64;
            let mut tine_env = 1.0_f64;

            let hi_tame = (520.0 / freq_hz.max(260.0)).powf(0.45).clamp(0.42, 1.0);
            let h2_w = 0.34 * (0.65 + 0.42 * bright) * hi_tame
                + if freq_hz < 220.0 {
                    0.15
                } else if freq_hz < 440.0 {
                    0.07
                } else {
                    0.0
                };
            let h3_w = 0.15 * bright * hi_tame;
            let h4_w = 0.068 * bright * bright * hi_tame * hi_tame;
            let h5_w = 0.026 * bright * bright * hi_tame * hi_tame;
            let hammer_w = 0.12 * (0.5 + 0.55 * bright);
            let g_l = gain * pan_l;
            let g_r = gain * pan_r;

            for frame in start_frame..end_frame {
                let local = frame - start_frame;
                let att = if local < att_frames_usize {
                    let x = local as f64 * inv_att_frames;
                    x * x * (3.0 - 2.0 * x)
                } else {
                    1.0
                };
                if local > dur_frames {
                    rel_env *= rel_step;
                    if rel_env < 1e-4 {
                        break;
                    }
                }
                let s1 = sx1;
                let c1 = cx1;
                let s2 = 2.0 * s1 * c1;
                let c2 = 2.0 * c1 * c1 - 1.0;
                let s3 = s1 * (2.0 * c2 + 1.0);
                let s4 = 2.0 * s2 * c2;
                let s5 = s1 * (4.0 * c2 * c2 + 2.0 * c2 - 1.0);

                let felt_transient = if hammer_env > 0.015 {
                    let n = lcg_noise(&mut rng);
                    felt_lp += 0.24 * (n - felt_lp);
                    felt_lp * hammer_env
                } else {
                    0.0
                };
                let sample = (0.56 * s1
                    + 0.44 * sxd
                    + (h2_w * h2_env) * s2
                    + (h3_w * h3_env) * s3
                    + (h4_w * h3_env * h3_env) * s4
                    + (h5_w * tine_env) * s5
                    + hammer_w * felt_transient)
                    * (0.58 * body_env);
                let env = (sample * att * rel_env) as f32;
                let idx = frame * 2;
                out[idx] += env * g_l;
                out[idx + 1] += env * g_r;

                step_phasor(&mut sx1, &mut cx1, s1_step, c1_step);
                step_phasor(&mut sxd, &mut cxd, sd_step, cd_step);
                body_env *= body_step;
                h2_env *= h2_step;
                h3_env *= h3_step;
                tine_env *= tine_step;
                hammer_env *= hammer_step;
            }
        }
        SynthPatch::UprightBass => {
            let bass_body_step = (-inv_sr / 0.62).exp();
            let bass_pluck_step = (-inv_sr / 0.048).exp();
            let mut bass_body_env = 1.0_f64;
            let mut bass_pluck_env = 1.0_f64;
            let mut h2_env = 1.0_f64;
            let mut bass_phase = 0.0_f64;
            let base_dp = TAU * freq_hz * inv_sr;
            let g_l = gain * pan_l;
            let g_r = gain * pan_r;

            for frame in start_frame..end_frame {
                let local = frame - start_frame;
                let att = if local < att_frames_usize {
                    let x = local as f64 * inv_att_frames;
                    x * x * (3.0 - 2.0 * x)
                } else {
                    1.0
                };
                if local > dur_frames {
                    rel_env *= rel_step;
                    if rel_env < 1e-4 {
                        break;
                    }
                }
                bass_phase += base_dp * (1.0 + 0.016 * hammer_env);
                let (bs1, bc1) = bass_phase.sin_cos();
                let bs2 = 2.0 * bs1 * bc1;
                let bs3 = bs1 * (4.0 * bc1 * bc1 - 1.0);
                let pluck = if hammer_env > 0.015 {
                    let n = lcg_noise(&mut rng);
                    felt_lp += 0.24 * (n - felt_lp);
                    0.20 * (felt_lp * hammer_env) * bass_pluck_env
                } else {
                    0.0
                };
                let sample = (0.78 * bs1 + 0.36 * bs2 * h2_env + 0.12 * bs3 * bass_pluck_env + pluck)
                    * (0.88 * bass_body_env);
                let env = (sample * att * rel_env) as f32;
                let idx = frame * 2;
                out[idx] += env * g_l;
                out[idx + 1] += env * g_r;

                h2_env *= h2_step;
                hammer_env *= hammer_step;
                bass_body_env *= bass_body_step;
                bass_pluck_env *= bass_pluck_step;
            }
        }
        SynthPatch::TenorSax => {
            let hi_tame = (520.0 / freq_hz.max(180.0)).powf(0.50).clamp(0.35, 1.0);
            let h2_w = 0.44 * (0.65 + 0.45 * bright) * hi_tame;
            let h3_w = 0.26 * bright * hi_tame;
            let h4_w = 0.12 * bright * hi_tame * hi_tame;
            let h5_w = 0.05 * bright * hi_tame * hi_tame;
            let lp_alpha = (0.20 + 0.14 * bright * hi_tame).clamp(0.14, 0.38);
            let base_dp = TAU * freq_hz * inv_sr;
            let (sv_step, cv_step) = (TAU * 5.0 * inv_sr).sin_cos();
            let (mut sv, mut cv) = (0.0_f64, 1.0_f64);
            let scoop_step = (-inv_sr / 0.022).exp();
            let breath_atk_step = (-inv_sr / 0.028).exp();
            let lung_rise_step = (-inv_sr / 0.12).exp();
            let lung_fall_step = (-inv_sr / 2.2).exp();
            let mut scoop_env = 1.0_f64;
            let mut breath_atk_env = 1.0_f64;
            let mut lung_rise_env = 1.0_f64;
            let mut lung_fall_env = 1.0_f64;
            let mut sax_phase = 0.0_f64;
            let mut tone_lp = 0.0_f64;
            let mut breath_lp = 0.0_f64;
            let mut breath_hp_prev = 0.0_f64;
            let g_l = gain * pan_l;
            let g_r = gain * pan_r;

            for frame in start_frame..end_frame {
                let local = frame - start_frame;
                let att = if local < att_frames_usize {
                    let x = local as f64 * inv_att_frames;
                    x * x * (3.0 - 2.0 * x)
                } else {
                    1.0
                };
                if local > dur_frames {
                    rel_env *= rel_step;
                    if rel_env < 1e-4 {
                        break;
                    }
                }
                let t_sec = local as f64 * inv_sr;
                let vib_depth = ((t_sec - 0.19).max(0.0) * (1.0 / 0.28)).min(1.0) * 0.0055;
                sax_phase += base_dp * (1.0 - 0.009 * scoop_env + sv * vib_depth);
                let (xs1, xc1) = sax_phase.sin_cos();
                let xs2 = 2.0 * xs1 * xc1;
                let xc2 = 2.0 * xc1 * xc1 - 1.0;
                let xs3 = xs1 * (2.0 * xc2 + 1.0);
                let xs4 = 2.0 * xs2 * xc2;
                let xs5 = xs1 * (4.0 * xc2 * xc2 + 2.0 * xc2 - 1.0);

                let reed_raw = 0.64 * xs1 + h2_w * xs2 + h3_w * xs3 + h4_w * xs4 + h5_w * xs5;
                tone_lp += lp_alpha * (reed_raw - tone_lp);

                let n = lcg_noise(&mut rng);
                let bhp = n - 0.80 * breath_hp_prev;
                breath_hp_prev = n;
                breath_lp += 0.34 * (bhp - breath_lp);
                let breath = breath_lp * (0.045 + 0.11 * breath_atk_env);
                let breath_env = 0.90 + 0.10 * (1.0 - lung_rise_env) * lung_fall_env;
                let sample = (tone_lp + breath) * (0.72 * breath_env);
                let env = (sample * att * rel_env) as f32;
                let idx = frame * 2;
                out[idx] += env * g_l;
                out[idx + 1] += env * g_r;

                step_phasor(&mut sv, &mut cv, sv_step, cv_step);
                scoop_env *= scoop_step;
                breath_atk_env *= breath_atk_step;
                lung_rise_env *= lung_rise_step;
                lung_fall_env *= lung_fall_step;
            }
        }
        SynthPatch::MutedTrumpet => {
            let hi_tame = (580.0 / freq_hz.max(200.0)).powf(0.55).clamp(0.30, 1.0);
            let h2_w = 0.48 * (0.70 + 0.40 * bright) * hi_tame;
            let h3_w = 0.34 * bright * hi_tame;
            let h4_w = 0.17 * bright * hi_tame * hi_tame;
            let h5_w = 0.07 * bright * hi_tame * hi_tame;
            let lp_alpha = (0.26 + 0.16 * bright * hi_tame).clamp(0.18, 0.44);
            let base_dp = TAU * freq_hz * inv_sr;
            let (sv_step, cv_step) = (TAU * 4.6 * inv_sr).sin_cos();
            let (mut sv, mut cv) = (0.0_f64, 1.0_f64);
            let lip_step = (-inv_sr / 0.014).exp();
            let bloom_step = (-inv_sr / 0.035).exp();
            let air_step = (-inv_sr / 0.018).exp();
            let sus_rise_step = (-inv_sr / 0.09).exp();
            let sus_fall_step = (-inv_sr / 2.4).exp();
            let mut lip_env = 1.0_f64;
            let mut bloom_env = 1.0_f64;
            let mut air_env = 1.0_f64;
            let mut sus_rise_env = 1.0_f64;
            let mut sus_fall_env = 1.0_f64;
            let mut brass_phase = 0.0_f64;
            let mut tone_lp = 0.0_f64;
            let mut breath_lp = 0.0_f64;
            let mut breath_hp_prev = 0.0_f64;
            let g_l = gain * pan_l;
            let g_r = gain * pan_r;

            for frame in start_frame..end_frame {
                let local = frame - start_frame;
                let att = if local < att_frames_usize {
                    let x = local as f64 * inv_att_frames;
                    x * x * (3.0 - 2.0 * x)
                } else {
                    1.0
                };
                if local > dur_frames {
                    rel_env *= rel_step;
                    if rel_env < 1e-4 {
                        break;
                    }
                }
                let t_sec = local as f64 * inv_sr;
                let vib_depth = ((t_sec - 0.24).max(0.0) * (1.0 / 0.32)).min(1.0) * 0.0042;
                brass_phase += base_dp * (1.0 - 0.005 * lip_env + sv * vib_depth);
                let (xs1, xc1) = brass_phase.sin_cos();
                let xs2 = 2.0 * xs1 * xc1;
                let xc2 = 2.0 * xc1 * xc1 - 1.0;
                let xs3 = xs1 * (2.0 * xc2 + 1.0);
                let xs4 = 2.0 * xs2 * xc2;
                let xs5 = xs1 * (4.0 * xc2 * xc2 + 2.0 * xc2 - 1.0);

                let brass_bloom = 0.55 + 0.45 * (1.0 - bloom_env);
                let brass_raw = 0.46 * xs1
                    + h2_w * xs2
                    + (h3_w * brass_bloom) * xs3
                    + (h4_w * brass_bloom) * xs4
                    + h5_w * xs5;
                tone_lp += lp_alpha * (brass_raw - tone_lp);

                let n = lcg_noise(&mut rng);
                let bhp = n - 0.86 * breath_hp_prev;
                breath_hp_prev = n;
                breath_lp += 0.42 * (bhp - breath_lp);
                let mute_air = breath_lp * (0.025 + 0.085 * air_env);
                let sustain_env = 0.88 + 0.12 * (1.0 - sus_rise_env) * sus_fall_env;
                let sample = (tone_lp + mute_air) * (0.70 * sustain_env);
                let env = (sample * att * rel_env) as f32;
                let idx = frame * 2;
                out[idx] += env * g_l;
                out[idx + 1] += env * g_r;

                step_phasor(&mut sv, &mut cv, sv_step, cv_step);
                lip_env *= lip_step;
                bloom_env *= bloom_step;
                air_env *= air_step;
                sus_rise_env *= sus_rise_step;
                sus_fall_env *= sus_fall_step;
            }
        }
        SynthPatch::JazzGuitar => {
            let (s1_step, c1_step) = (TAU * freq_hz * inv_sr).sin_cos();
            let (mut sx1, mut cx1) = (0.0_f64, 1.0_f64);
            let mut body_env = 1.0_f64;
            let mut h2_env = 1.0_f64;
            let mut h3_env = 1.0_f64;
            let mut tine_env = 1.0_f64;
            let mut tone_lp = 0.0_f64;
            let hi_tame = (480.0 / freq_hz.max(180.0)).powf(0.45).clamp(0.40, 1.0);
            let h2_w = 0.42 * (0.60 + 0.45 * bright) * hi_tame;
            let h3_w = 0.16 * bright * hi_tame;
            let h4_w = 0.06 * bright * hi_tame;
            let g_alpha = (0.24 + 0.16 * bright * hi_tame).clamp(0.18, 0.42);
            let g_l = gain * pan_l;
            let g_r = gain * pan_r;

            for frame in start_frame..end_frame {
                let local = frame - start_frame;
                let att = if local < att_frames_usize {
                    let x = local as f64 * inv_att_frames;
                    x * x * (3.0 - 2.0 * x)
                } else {
                    1.0
                };
                if local > dur_frames {
                    rel_env *= rel_step;
                    if rel_env < 1e-4 {
                        break;
                    }
                }
                let s1 = sx1;
                let c1 = cx1;
                let s2 = 2.0 * s1 * c1;
                let c2 = 2.0 * c1 * c1 - 1.0;
                let s3 = s1 * (2.0 * c2 + 1.0);
                let s4 = 2.0 * s2 * c2;

                let felt_transient = if hammer_env > 0.015 {
                    let n = lcg_noise(&mut rng);
                    felt_lp += 0.24 * (n - felt_lp);
                    felt_lp * hammer_env
                } else {
                    0.0
                };
                let pluck_raw = 0.68 * s1
                    + (h2_w * h2_env) * s2
                    + (h3_w * h3_env) * s3
                    + (h4_w * tine_env) * s4
                    + 0.15 * felt_transient;
                tone_lp += g_alpha * (pluck_raw - tone_lp);
                let sample = tone_lp * (0.84 * body_env * (0.55 + 0.45 * h2_env));
                let env = (sample * att * rel_env) as f32;
                let idx = frame * 2;
                out[idx] += env * g_l;
                out[idx + 1] += env * g_r;

                step_phasor(&mut sx1, &mut cx1, s1_step, c1_step);
                body_env *= body_step;
                h2_env *= h2_step;
                h3_env *= h3_step;
                tine_env *= tine_step;
                hammer_env *= hammer_step;
            }
        }
        SynthPatch::Vibraphone => {
            let (s1_step, c1_step) = (TAU * freq_hz * inv_sr).sin_cos();
            let (sm_step, cm_step) = (TAU * 5.4 * inv_sr).sin_cos();
            let (mut sx1, mut cx1) = (0.0_f64, 1.0_f64);
            let (mut sm, mut cm) = (0.0_f64, 1.0_f64);
            let mut body_env = 1.0_f64;
            let mut h3_env = 1.0_f64;
            let mut tine_env = 1.0_f64;
            let chime_w = 0.19 * bright;
            let g_l = gain * pan_l;
            let g_r = gain * pan_r;

            for frame in start_frame..end_frame {
                let local = frame - start_frame;
                let att = if local < att_frames_usize {
                    let x = local as f64 * inv_att_frames;
                    x * x * (3.0 - 2.0 * x)
                } else {
                    1.0
                };
                if local > dur_frames {
                    rel_env *= rel_step;
                    if rel_env < 1e-4 {
                        break;
                    }
                }
                let s1 = sx1;
                let c1 = cx1;
                let s2 = 2.0 * s1 * c1;
                let c2 = 2.0 * c1 * c1 - 1.0;
                let s4 = 2.0 * s2 * c2;

                let mallet = if hammer_env > 0.015 {
                    let n = lcg_noise(&mut rng);
                    felt_lp += 0.24 * (n - felt_lp);
                    0.08 * (felt_lp * hammer_env) * hammer_env
                } else {
                    0.0
                };
                let bar = (0.82 * s1 + 0.09 * s2 * h3_env + chime_w * s4 * tine_env + mallet)
                    * body_env
                    * (1.0 + 0.13 * sm);
                let env = (bar * 0.78 * att * rel_env) as f32;
                let idx = frame * 2;
                out[idx] += env * g_l;
                out[idx + 1] += env * g_r;

                step_phasor(&mut sx1, &mut cx1, s1_step, c1_step);
                step_phasor(&mut sm, &mut cm, sm_step, cm_step);
                body_env *= body_step;
                h3_env *= h3_step;
                tine_env *= tine_step;
                hammer_env *= hammer_step;
            }
        }
    }
}

/// Mix a subtle acoustic jazz ride cymbal + 2/4 hi-hat chick swing pulse.
pub fn mix_swing_drums(
    out: &mut [f32],
    sample_rate: u32,
    total_beats: f64,
    bpm: f64,
    swing_ratio: f64,
) {
    mix_groove_drums(out, sample_rate, total_beats, bpm, swing_ratio, DrumGroove::Swing);
}

/// Mix a warm, musical zero-asset drum groove (`Swing`, `Bossa`, `BoomBap`, or `BalladBrushes`).
///
/// Uses precomputed recursive phasors and multiplicative exponential decay steps across every
/// percussion voice for ~5x faster rendering with identical warm acoustic timbre.
pub fn mix_groove_drums(
    out: &mut [f32],
    sample_rate: u32,
    total_beats: f64,
    bpm: f64,
    swing_ratio: f64,
    groove: DrumGroove,
) {
    if sample_rate == 0 || out.len() < 2 || !total_beats.is_finite() || total_beats <= 0.0 || !bpm.is_finite() || bpm <= 0.0 {
        return;
    }
    let sr = sample_rate as f64;
    let inv_sr = 1.0 / sr;
    let spb = 60.0 / bpm.clamp(20.0, 400.0);
    let buf_frames = out.len() / 2;
    let num_beats = total_beats.ceil() as usize;

    let mut rng: u64 = 0x1234_5678_9ABC_DEF0;

    // Precomputed per-sample exponential decay steps for all drum partials
    let ride_e1_step = (-inv_sr / 0.016).exp();
    let ride_e2_step = (-inv_sr / 0.042).exp();
    let ride_e3_step = (-inv_sr / 0.056).exp();
    let ride_e4_step = (-inv_sr / 0.068).exp();
    let ride_e5_step = (-inv_sr / 0.048).exp();
    let ride_wash_step = (-inv_sr / 0.145).exp();
    let ride_att_frames = (0.0025 * sr).max(1.0);
    let ride_inv_att = 1.0 / ride_att_frames;
    let ride_att_usize = ride_att_frames.ceil() as usize;

    let hh_step = (-inv_sr / 0.015).exp();
    let brush_step = (-inv_sr / 0.068).exp();
    let brush_att_frames = (0.022 * sr).max(1.0);
    let brush_inv_att = 1.0 / brush_att_frames;
    let brush_att_usize = brush_att_frames.ceil() as usize;

    let rim_env_step = (-inv_sr / 0.0095).exp();
    let rim_hi_step = (-inv_sr / 0.004).exp();
    let (rim_s1, rim_c1) = (TAU * 760.0 * inv_sr).sin_cos();
    let (rim_s2, rim_c2) = (TAU * 1420.0 * inv_sr).sin_cos();
    let (rim_s3, rim_c3) = (TAU * 2180.0 * inv_sr).sin_cos();

    let js_freq_step = (-inv_sr / 0.010).exp();
    let js_shell_step = (-inv_sr / 0.036).exp();
    let js_wire_step = (-inv_sr / 0.055).exp();
    let js_att_frames = (0.0018 * sr).max(1.0);
    let js_inv_att = 1.0 / js_att_frames;
    let js_att_usize = js_att_frames.ceil() as usize;

    let bb_freq_step = (-inv_sr / 0.014).exp();
    let bb_body_step = (-inv_sr / 0.048).exp();
    let bb_snap_step = (-inv_sr / 0.072).exp();
    let bb_att_frames = (0.002 * sr).max(1.0);
    let bb_inv_att = 1.0 / bb_att_frames;
    let bb_att_usize = bb_att_frames.ceil() as usize;

    // Warm hand-hammered Turkish bronze ride cymbal (5 recursive metallic partials + band-passed shimmer)
    let mix_ride_hit = |buf: &mut [f32], start_sec: f64, accent: f32, dark: bool, rng_s: &mut u64| {
        let start_f = (start_sec * sr).round() as usize;
        let dur_f = (0.36 * sr) as usize;
        let end_f = start_f.saturating_add(dur_f).min(buf_frames);
        if start_f >= end_f {
            return;
        }
        let f_scale = if dark { 0.94 } else { 1.0 };
        let (sp1, cp1) = (TAU * 1760.0 * f_scale * inv_sr).sin_cos();
        let (sp2, cp2) = (TAU * 2420.0 * f_scale * inv_sr).sin_cos();
        let (sp3, cp3) = (TAU * 3680.0 * f_scale * inv_sr).sin_cos();
        let (sp4, cp4) = (TAU * 5110.0 * f_scale * inv_sr).sin_cos();
        let (sp5, cp5) = (TAU * 6730.0 * f_scale * inv_sr).sin_cos();
        let (mut s1, mut c1) = (0.0_f64, 1.0_f64);
        let (mut s2, mut c2) = (0.0_f64, 1.0_f64);
        let (mut s3, mut c3) = (0.0_f64, 1.0_f64);
        let (mut s4, mut c4) = (0.0_f64, 1.0_f64);
        let (mut s5, mut c5) = (0.0_f64, 1.0_f64);
        let (mut e1, mut e2, mut e3, mut e4, mut e5) = (0.18_f64, 0.22_f64, 0.18_f64, 0.13_f64, 0.08_f64);
        let mut ew = 0.38_f64;
        let mut lp = 0.0_f64;
        let mut hp_prev = 0.0_f64;
        let gl = accent * 0.068 * 0.56;
        let gr = accent * 0.068 * 0.84;

        for f in start_f..end_f {
            let local = f - start_f;
            let raw = lcg_noise(rng_s);
            let hp = raw - 0.78 * hp_prev;
            hp_prev = raw;
            lp += 0.42 * (hp - lp);

            let ping = s1 * e1 + s2 * e2 + s3 * e3 + s4 * e4 + s5 * e5;
            let wash = lp * ew;
            let env = if local < ride_att_usize {
                local as f64 * ride_inv_att
            } else {
                1.0
            };
            let s = ((ping + wash) * env) as f32;
            let idx = f * 2;
            buf[idx] += s * gl;
            buf[idx + 1] += s * gr;

            step_phasor(&mut s1, &mut c1, sp1, cp1);
            step_phasor(&mut s2, &mut c2, sp2, cp2);
            step_phasor(&mut s3, &mut c3, sp3, cp3);
            step_phasor(&mut s4, &mut c4, sp4, cp4);
            step_phasor(&mut s5, &mut c5, sp5, cp5);
            e1 *= ride_e1_step;
            e2 *= ride_e2_step;
            e3 *= ride_e3_step;
            e4 *= ride_e4_step;
            e5 *= ride_e5_step;
            ew *= ride_wash_step;
        }
    };

    // Crisp silky hi-hat chick (never brittle)
    let mix_hihat_chick = |buf: &mut [f32], start_sec: f64, gain: f32, rng_s: &mut u64| {
        let start_f = (start_sec * sr).round() as usize;
        let dur_f = (0.060 * sr) as usize;
        let end_f = start_f.saturating_add(dur_f).min(buf_frames);
        let mut lp = 0.0_f64;
        let mut hp_prev = 0.0_f64;
        let mut env = 1.0_f64;
        let gl = 0.050 * gain * 0.80;
        let gr = 0.050 * gain * 0.58;
        for f in start_f..end_f {
            let raw = lcg_noise(rng_s);
            let hp = raw - 0.84 * hp_prev;
            hp_prev = raw;
            lp += 0.50 * (hp - lp);
            let s = (lp * env) as f32;
            let idx = f * 2;
            buf[idx] += s * gl;
            buf[idx + 1] += s * gr;
            env *= hh_step;
        }
    };

    // Warm round kick: acoustic feathered jazz thump OR punchy dusty Dilla boom-bap kick
    let mix_kick = |buf: &mut [f32], start_sec: f64, gain: f32, punch: bool| {
        let start_f = (start_sec * sr).round() as usize;
        let dur_f = (if punch { 0.24 } else { 0.16 } * sr) as usize;
        let end_f = start_f.saturating_add(dur_f).min(buf_frames);
        let (base_hz, sweep_hz, sweep_tau, decay_tau, level) = if punch {
            (47.0, 110.0, 0.017, 0.095, 0.26_f32)
        } else {
            (55.0, 42.0, 0.022, 0.052, 0.082_f32)
        };
        let sweep_step = (-inv_sr / sweep_tau).exp();
        let decay_step = (-inv_sr / decay_tau).exp();
        let click_step = (-inv_sr / 0.014).exp();
        let att_frames = (0.003 * sr).max(1.0);
        let inv_att = 1.0 / att_frames;
        let att_usize = att_frames.ceil() as usize;
        let mut sweep_env = 1.0_f64;
        let mut decay_env = 1.0_f64;
        let mut click_env = 1.0_f64;
        let mut phase = 0.0_f64;
        let g = gain * level * 0.72;
        for f in start_f..end_f {
            let local = f - start_f;
            let freq = base_hz + sweep_hz * sweep_env;
            phase += TAU * freq * inv_sr;
            let env = if local < att_usize {
                local as f64 * inv_att
            } else {
                decay_env
            };
            let click = if punch && click_env > 0.01 {
                0.18 * (phase * 2.3).sin() * click_env
            } else {
                0.0
            };
            let s = ((phase.sin() + click) * env) as f32 * g;
            let idx = f * 2;
            buf[idx] += s;
            buf[idx + 1] += s;
            sweep_env *= sweep_step;
            decay_env *= decay_step;
            click_env *= click_step;
        }
    };

    // Silky velvet brushed snare stir
    let mix_brush_swish = |buf: &mut [f32], start_sec: f64, gain: f32, rng_s: &mut u64| {
        let start_f = (start_sec * sr).round() as usize;
        let dur_f = (0.18 * sr) as usize;
        let end_f = start_f.saturating_add(dur_f).min(buf_frames);
        let mut lp = 0.0_f64;
        let mut decay_env = 1.0_f64;
        let gl = 0.034 * gain * 0.76;
        let gr = 0.034 * gain * 0.66;
        for f in start_f..end_f {
            let local = f - start_f;
            let n = lcg_noise(rng_s);
            lp += 0.24 * (n - lp);
            let env = if local < brush_att_usize {
                local as f64 * brush_inv_att
            } else {
                let e = decay_env;
                decay_env *= brush_step;
                e
            };
            let s = (lp * env) as f32;
            let idx = f * 2;
            buf[idx] += s * gl;
            buf[idx + 1] += s * gr;
        }
    };

    // Warm hollow cross-stick / bossa rim click
    let mix_rim_click = |buf: &mut [f32], start_sec: f64, gain: f32| {
        let start_f = (start_sec * sr).round() as usize;
        let dur_f = (0.050 * sr) as usize;
        let end_f = start_f.saturating_add(dur_f).min(buf_frames);
        let (mut s1, mut c1) = (0.0_f64, 1.0_f64);
        let (mut s2, mut c2) = (0.0_f64, 1.0_f64);
        let (mut s3, mut c3) = (0.0_f64, 1.0_f64);
        let mut env = 1.0_f64;
        let mut hi_env = 1.0_f64;
        let gl = 0.105 * gain * 0.76;
        let gr = 0.105 * gain * 0.64;
        for f in start_f..end_f {
            let wood = 0.55 * s1 + 0.35 * s2 + 0.15 * s3 * hi_env;
            let s = (wood * env) as f32;
            let idx = f * 2;
            buf[idx] += s * gl;
            buf[idx + 1] += s * gr;
            step_phasor(&mut s1, &mut c1, rim_s1, rim_c1);
            step_phasor(&mut s2, &mut c2, rim_s2, rim_c2);
            step_phasor(&mut s3, &mut c3, rim_s3, rim_c3);
            env *= rim_env_step;
            hi_env *= rim_hi_step;
        }
    };

    // Crisp high-tuned acoustic maple jazz snare
    let mix_jazz_snare = |buf: &mut [f32], start_sec: f64, gain: f32, rng_s: &mut u64| {
        let start_f = (start_sec * sr).round() as usize;
        let dur_f = (0.14 * sr) as usize;
        let end_f = start_f.saturating_add(dur_f).min(buf_frames);
        let mut lp = 0.0_f64;
        let mut hp_prev = 0.0_f64;
        let mut phase = 0.0_f64;
        let mut f_env = 1.0_f64;
        let mut shell_env = 1.0_f64;
        let mut wire_env = 1.0_f64;
        let gl = 0.135 * gain * 0.78;
        let gr = 0.135 * gain * 0.64;
        for f in start_f..end_f {
            let local = f - start_f;
            let raw = lcg_noise(rng_s);
            let hp = raw - 0.78 * hp_prev;
            hp_prev = raw;
            lp += 0.48 * (hp - lp);
            let freq = 265.0 + 48.0 * f_env;
            phase += TAU * freq * inv_sr;
            let shell = phase.sin() * shell_env;
            let wires = lp * wire_env;
            let env = if local < js_att_usize {
                local as f64 * js_inv_att
            } else {
                1.0
            };
            let s = ((0.44 * shell + 0.66 * wires) * env) as f32;
            let idx = f * 2;
            buf[idx] += s * gl;
            buf[idx + 1] += s * gr;
            f_env *= js_freq_step;
            shell_env *= js_shell_step;
            wire_env *= js_wire_step;
        }
    };

    // Dusty vintage hip-hop snare
    let mix_boombap_snare = |buf: &mut [f32], start_sec: f64, gain: f32, rng_s: &mut u64| {
        let start_f = (start_sec * sr).round() as usize;
        let dur_f = (0.19 * sr) as usize;
        let end_f = start_f.saturating_add(dur_f).min(buf_frames);
        let mut lp = 0.0_f64;
        let mut hp_prev = 0.0_f64;
        let mut phase = 0.0_f64;
        let mut f_env = 1.0_f64;
        let mut body_env = 1.0_f64;
        let mut snap_env = 1.0_f64;
        let gl = 0.20 * gain * 0.74;
        let gr = 0.20 * gain * 0.70;
        for f in start_f..end_f {
            let local = f - start_f;
            let raw = lcg_noise(rng_s);
            let hp = raw - 0.65 * hp_prev;
            hp_prev = raw;
            lp += 0.44 * (hp - lp);
            let freq = 185.0 + 55.0 * f_env;
            phase += TAU * freq * inv_sr;
            let body = phase.sin() * body_env;
            let snap = lp * snap_env;
            let env = if local < bb_att_usize {
                local as f64 * bb_inv_att
            } else {
                1.0
            };
            let s = ((0.52 * body + 0.68 * snap) * env) as f32;
            let idx = f * 2;
            buf[idx] += s * gl;
            buf[idx + 1] += s * gr;
            f_env *= bb_freq_step;
            body_env *= bb_body_step;
            snap_env *= bb_snap_step;
        }
    };

    match groove {
        DrumGroove::Swing => {
            let sw = swing_ratio.clamp(0.50, 0.72);
            for b in 0..num_beats {
                let bar = b / 4;
                let bib = b % 4;
                let base_sec = b as f64 * spb;
                let is_section_downbeat = bib == 0 && (bar % 8 == 0);
                let accent = if is_section_downbeat {
                    1.18
                } else if bib == 1 || bib == 3 {
                    1.06
                } else if bib == 0 {
                    0.82
                } else {
                    0.78
                };
                mix_ride_hit(out, base_sec, accent, bib == 0 && !is_section_downbeat, &mut rng);

                let feather_gain = if is_section_downbeat {
                    0.62
                } else if bib == 0 {
                    0.42
                } else {
                    0.32
                };
                mix_kick(out, base_sec, feather_gain, false);

                if bib == 0 && (bar % 4 == 2 || bar % 8 == 6) {
                    let push1 = b as f64 + sw;
                    if push1 < total_beats {
                        mix_ride_hit(out, push1 * spb, 0.48, true, &mut rng);
                    }
                }

                if bib == 1 || bib == 3 {
                    mix_hihat_chick(out, base_sec, 0.96, &mut rng);
                    mix_brush_swish(out, base_sec, 0.76, &mut rng);
                    let skip_beat = b as f64 + sw;
                    if skip_beat < total_beats {
                        let skip_vel = if bib == 1 && (bar % 4 == 1) { 0.42 } else { 0.62 };
                        mix_ride_hit(out, skip_beat * spb, skip_vel, true, &mut rng);

                        if bib == 1 && (bar % 4 == 1) {
                            mix_jazz_snare(out, skip_beat * spb, 0.28, &mut rng);
                        }
                        if bib == 3 && (bar % 4 == 3) {
                            let setup_gain = if bar % 8 == 7 { 0.56 } else { 0.34 };
                            mix_jazz_snare(out, skip_beat * spb, setup_gain, &mut rng);
                            if bar % 8 == 7 {
                                mix_kick(out, skip_beat * spb, 0.78, false);
                            }
                        }
                    }
                }

                if bib == 2 && (bar % 8 == 7) {
                    let ghost3 = b as f64 + sw;
                    if ghost3 < total_beats {
                        mix_jazz_snare(out, ghost3 * spb, 0.24, &mut rng);
                    }
                }
            }
        }
        DrumGroove::Bossa => {
            let clave_hits: [f64; 5] = [0.0, 1.5, 3.0, 5.0, 6.5];
            let num_two_bars = (total_beats / 8.0).ceil() as usize;
            for b in 0..num_beats {
                let base_sec = b as f64 * spb;
                mix_hihat_chick(out, base_sec, 0.44, &mut rng);
                let off_beat = b as f64 + 0.5;
                if off_beat < total_beats {
                    mix_hihat_chick(out, off_beat * spb, 0.30, &mut rng);
                }
                let bib = b % 4;
                if bib == 0 || bib == 2 {
                    mix_kick(out, base_sec, if bib == 0 { 0.95 } else { 0.78 }, false);
                }
                if bib == 1 || bib == 3 {
                    let surdo_pick = b as f64 + 0.5;
                    if surdo_pick < total_beats {
                        mix_kick(out, surdo_pick * spb, 0.58, false);
                    }
                }
            }
            for pair in 0..num_two_bars {
                for &offset in &clave_hits {
                    let pos = pair as f64 * 8.0 + offset;
                    if pos < total_beats {
                        mix_rim_click(out, pos * spb, 0.88);
                    }
                }
            }
        }
        DrumGroove::BoomBap => {
            let num_bars = (total_beats / 4.0).ceil() as usize;
            let sw = swing_ratio.clamp(0.50, 0.72);
            for bar in 0..num_bars {
                let b0 = bar as f64 * 4.0;
                for beat in 0..4 {
                    let pos = b0 + beat as f64;
                    if pos < total_beats {
                        mix_hihat_chick(out, pos * spb, if beat % 2 == 0 { 0.78 } else { 0.54 }, &mut rng);
                    }
                    let off = pos + sw;
                    if off < total_beats {
                        mix_hihat_chick(out, off * spb, 0.38, &mut rng);
                    }
                }
                for &(sn_off, gain) in &[(1.0, 1.0_f32), (3.0, 0.94_f32)] {
                    let pos = b0 + sn_off;
                    if pos < total_beats {
                        mix_boombap_snare(out, pos * spb + 0.004, gain, &mut rng);
                    }
                }
                let kicks: &[(f64, f32)] = if bar % 2 == 0 {
                    &[(0.0, 1.0), (1.0 + sw, 0.78), (2.0 + sw, 0.92)]
                } else {
                    &[(0.0, 1.0), (2.0, 0.88), (2.0 + sw, 0.72)]
                };
                for &(k_off, gain) in kicks {
                    let pos = b0 + k_off;
                    if pos < total_beats {
                        mix_kick(out, pos * spb, gain, true);
                    }
                }
            }
            let mut vlp = 0.0_f64;
            for f in 0..buf_frames {
                let n = lcg_noise(&mut rng);
                vlp += 0.16 * (n - vlp);
                let pop = if (rng & 0x3FFF) == 0 { 0.012 * n } else { 0.0 };
                let v = (vlp * 0.0038 + pop) as f32;
                out[f * 2] += v;
                out[f * 2 + 1] += v * 0.94;
            }
        }
        DrumGroove::BalladBrushes => {
            for b in 0..num_beats {
                let bib = b % 4;
                let base_sec = b as f64 * spb;
                mix_brush_swish(out, base_sec, if bib == 1 || bib == 3 { 1.05 } else { 0.62 }, &mut rng);
                if bib == 0 {
                    mix_kick(out, base_sec, 0.52, false);
                }
                if bib == 1 || bib == 3 {
                    mix_ride_hit(out, base_sec, 0.36, true, &mut rng);
                }
            }
        }
    }
}

/// Lush 4-line damped stereo studio room reverb (classic wood-paneled jazz club warmth)
/// + gentle analog high-shelf silk so the trio blends seamlessly into one acoustic room.
pub fn apply_room_ambience(samples: &mut [f32], sample_rate: u32) {
    let frames = samples.len() / 2;
    if frames == 0 || sample_rate == 0 {
        return;
    }

    let sr = sample_rate as f64;
    let d_lens = [
        ((0.0297 * sr) as usize).max(16),
        ((0.0371 * sr) as usize).max(16),
        ((0.0411 * sr) as usize).max(16),
        ((0.0437 * sr) as usize).max(16),
    ];
    let mut bufs: [Vec<f32>; 4] = [
        vec![0.0; d_lens[0]],
        vec![0.0; d_lens[1]],
        vec![0.0; d_lens[2]],
        vec![0.0; d_lens[3]],
    ];
    let mut pos = [0usize; 4];
    let mut lp = [0.0f32; 4];

    let fb = 0.54_f32;
    let damp = 0.36_f32;
    let wet = 0.24_f32;

    let mut silk_l = 0.0_f32;
    let mut silk_r = 0.0_f32;

    for f in 0..frames {
        let dry_l = samples[f * 2];
        let dry_r = samples[f * 2 + 1];
        let mono_in = 0.5 * (dry_l + dry_r);

        let y0 = bufs[0][pos[0]];
        let y1 = bufs[1][pos[1]];
        let y2 = bufs[2][pos[2]];
        let y3 = bufs[3][pos[3]];

        let sum = 0.5 * (y0 + y1 + y2 + y3);
        let fb_in = [
            (sum - y0) * fb + mono_in * 0.45 + dry_l * 0.20,
            (sum - y1) * fb + mono_in * 0.45 + dry_r * 0.20,
            (sum - y2) * fb + mono_in * 0.45 - dry_l * 0.15,
            (sum - y3) * fb + mono_in * 0.45 - dry_r * 0.15,
        ];

        for i in 0..4 {
            lp[i] += damp * (fb_in[i] - lp[i]);
            bufs[i][pos[i]] = lp[i];
            pos[i] += 1;
            if pos[i] >= d_lens[i] {
                pos[i] = 0;
            }
        }

        let rev_l = 0.5 * (y0 + y2);
        let rev_r = 0.5 * (y1 + y3);

        let mix_l = dry_l + rev_l * wet;
        let mix_r = dry_r + rev_r * wet;

        silk_l += 0.42 * (mix_l - silk_l);
        silk_r += 0.42 * (mix_r - silk_r);
        samples[f * 2] = mix_l * 0.86 + silk_l * 0.14;
        samples[f * 2 + 1] = mix_r * 0.86 + silk_r * 0.14;
    }
}

/// Soft master tape/tube limiter preserving jazz dynamics while guaranteeing clean `[-0.93, 0.93]`
/// headroom and NaN-free output.
pub fn soft_limit(samples: &mut [f32]) {
    let peak = samples
        .iter()
        .fold(0.0_f32, |acc, &s| if s.is_finite() { acc.max(s.abs()) } else { acc });
    let drive = if peak > 0.82 { 0.82 / peak } else { 1.0 };
    for s in samples.iter_mut() {
        *s = if s.is_finite() {
            (*s * drive * 1.08).tanh() * 0.92
        } else {
            0.0
        };
    }
}
