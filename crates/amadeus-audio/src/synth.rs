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

/// Render a single musical voice additively into an interleaved stereo buffer (`L, R, L, R...`).
///
/// Uses Chebyshev harmonic polynomials (1 sin/cos per sample instead of 7) for ~3x faster WASM
/// synthesis, plus velocity-sensitive acoustic felt-hammer warmth, Rhodes suitcase tremolo &
/// tube bark, and phase-accurate upright bass body resonance.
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
    let end_frame = (start_frame + total_frames).min(buf_frames);
    if start_frame >= end_frame {
        return;
    }

    // Equal-power stereo pan (-1.0 left .. +1.0 right)
    let angle = ((pan.clamp(-1.0, 1.0) + 1.0) * 0.25 * std::f32::consts::PI) as f64;
    let pan_l = angle.cos() as f32;
    let pan_r = angle.sin() as f32;

    // Velocity-sensitive timbre brightness: soft comping stays velvety & dark; loud solo notes bloom!
    let vel_norm = (gain as f64 / 0.26).clamp(0.22, 1.35);
    let bright = vel_norm.powf(1.35);

    // Higher notes decay naturally faster than bass notes
    let reg_decay = (261.63 / freq_hz.max(40.0)).powf(0.36).clamp(0.42, 2.4);

    // Subtle acoustic piano string inharmonicity (higher strings stretch slightly)
    let detune_ratio = 1.00042 + 0.00018 * (freq_hz / 523.25).clamp(0.0, 1.5);

    let mut rng: u64 = (start_frame as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((freq_hz * 100.0) as u64)
        ^ 0xA5A5_5A5A_1234_5678;
    let mut felt_lp = 0.0_f64;
    let mut bass_phase = 0.0_f64;
    let mut sax_phase = 0.0_f64;
    let mut tone_lp = 0.0_f64;
    let mut breath_lp = 0.0_f64;
    let mut breath_hp_prev = 0.0_f64;

    // Precompute exponential decay multipliers per sample (eliminates costly per-sample `exp()`!)
    let inv_sr = 1.0 / sr;
    let body_step = (-inv_sr / (1.85 * reg_decay)).exp();
    let h2_step = (-inv_sr / (1.05 * reg_decay)).exp();
    let h3_step = (-inv_sr / (0.44 * reg_decay)).exp();
    let tine_step = (-inv_sr / (0.095 * reg_decay)).exp();
    let hammer_step = (-inv_sr / 0.011).exp();
    let bass_body_step = (-inv_sr / 0.62).exp();
    let bass_pluck_step = (-inv_sr / 0.048).exp();
    let rel_step = (-inv_sr / (release_sec * 0.30)).exp();

    let mut body_env = 1.0_f64;
    let mut h2_env = 1.0_f64;
    let mut h3_env = 1.0_f64;
    let mut tine_env = 1.0_f64;
    let mut hammer_env = 1.0_f64;
    let mut bass_body_env = 1.0_f64;
    let mut bass_pluck_env = 1.0_f64;
    let mut rel_env = 1.0_f64;

    // Fast recursive phasors for fundamental + slightly detuned unison string
    let w1 = TAU * freq_hz * inv_sr;
    let (s1_step, c1_step) = w1.sin_cos();
    let mut sx1 = 0.0_f64;
    let mut cx1 = 1.0_f64;

    let w_det = TAU * (freq_hz * detune_ratio) * inv_sr;
    let (sd_step, cd_step) = w_det.sin_cos();
    let mut sxd = 0.0_f64;
    let mut cxd = 1.0_f64;

    // Rhodes tine FM modulator (7x or 6x glassy bell partial) + subtle Suitcase stereo tremolo (3.6 Hz)
    let w_tine = TAU * (freq_hz * 7.0) * inv_sr;
    let (st_step, ct_step) = w_tine.sin_cos();
    let mut sxt = 0.0_f64;
    let mut cxt = 1.0_f64;

    let w_trem = TAU * 3.6 * inv_sr;
    let (str_step, ctr_step) = w_trem.sin_cos();
    let mut sxtr = (start_sec * TAU * 3.6).sin();
    let mut cxtr = (start_sec * TAU * 3.6).cos();

    let att_frames = (attack_sec * sr).max(1.0);
    let dur_frames = (dur_sec * sr).round() as usize;

    for frame in start_frame..end_frame {
        let local = frame - start_frame;
        let att = if (local as f64) < att_frames {
            let x = local as f64 / att_frames;
            // Smooth S-curve attack eliminates digital click
            x * x * (3.0 - 2.0 * x)
        } else {
            1.0
        };
        if local > dur_frames {
            rel_env *= rel_step;
        }

        // Chebyshev harmonic generation from a single (sx1, cx1) pair!
        let s1 = sx1;
        let c1 = cx1;
        let s2 = 2.0 * s1 * c1;
        let c2 = 2.0 * c1 * c1 - 1.0;
        let s3 = s1 * (2.0 * c2 + 1.0);
        let s4 = 2.0 * s2 * c2;
        let s5 = s1 * (4.0 * c2 * c2 + 2.0 * c2 - 1.0);

        // Warm low-passed felt hammer / finger pluck transient noise (first ~15 ms)
        let felt_transient = if hammer_env > 0.015 {
            let n = lcg_noise(&mut rng);
            felt_lp += 0.24 * (n - felt_lp);
            felt_lp * hammer_env
        } else {
            0.0
        };

        let (vl, vr) = match patch {
            SynthPatch::ElectricPiano => {
                // Classic Fender Rhodes Mark I Suitcase:
                // Warm fundamental + velocity-scaled bell tine + subtle tube warmth + gentle stereo tremolo!
                let bark = (0.20 + 0.24 * bright) * h2_env;
                let tine_amt = 0.22 * bright * tine_env;
                // Gentle phase-modulated tine sparkle using pre-stepped modulator
                let tine = (s1 + (0.65 * bright * tine_env) * sxt).sin() * tine_amt;
                let raw = (0.70 * s1 + bark * s2 + 0.08 * bright * s3 * h3_env + tine + 0.05 * felt_transient)
                    * body_env;
                // Subtle warm asymmetric Fender amp saturation
                let warm = raw + 0.07 * raw * raw - 0.04 * raw * raw * raw;
                let env = (warm * att * rel_env) as f32 * gain;
                // Gentle 18% Suitcase stereo tremolo sway
                let trem_l = 1.0 + 0.16 * sxtr as f32;
                let trem_r = 1.0 - 0.16 * sxtr as f32;
                (env * pan_l * trem_l, env * pan_r * trem_r)
            }
            SynthPatch::WarmPiano => {
                // Felt-hammer acoustic concert grand:
                // Unison detuned string pair + register-aware harmonic softening (so high solo lines sing
                // warmly instead of sounding glassy/thin!) + woody soundboard warmth + felt hammer thump.
                let hi_tame = (520.0 / freq_hz.max(260.0)).powf(0.45).clamp(0.42, 1.0);
                let unison = 0.56 * s1 + 0.44 * sxd;
                let harmonics = (0.34 * (0.65 + 0.42 * bright) * hi_tame * s2 * h2_env)
                    + (0.15 * bright * hi_tame * s3 * h3_env)
                    + (0.068 * bright * bright * hi_tame * hi_tame * s4 * h3_env * h3_env)
                    + (0.026 * bright * bright * hi_tame * hi_tame * s5 * tine_env);
                // Soft felt-on-string impact + warm wooden soundboard body
                let hammer = 0.12 * (0.5 + 0.55 * bright) * felt_transient;
                // Rich wood soundboard body in bass & warm middle register
                let body_warmth = if freq_hz < 220.0 {
                    0.15 * s2 * h2_env
                } else if freq_hz < 440.0 {
                    0.07 * s2 * h2_env
                } else {
                    0.0
                };
                let sample = (unison + harmonics + body_warmth + hammer) * 0.58 * body_env;
                let env = (sample * att * rel_env) as f32 * gain;
                (env * pan_l, env * pan_r)
            }
            SynthPatch::UprightBass => {
                // True phase-integrated acoustic upright bass:
                // Subtle finger-pull pitch settle (+1.6% decaying in 14ms) -> dead-in-tune woody fundamental!
                let inst_freq = freq_hz * (1.0 + 0.016 * hammer_env);
                bass_phase += TAU * inst_freq * inv_sr;
                let (bs1, bc1) = bass_phase.sin_cos();
                let bs2 = 2.0 * bs1 * bc1;
                let bs3 = bs1 * (4.0 * bc1 * bc1 - 1.0);
                // Finger-on-gut pluck + resonant spruce body
                let pluck = 0.20 * felt_transient * bass_pluck_env;
                let body = 0.78 * bs1 + 0.36 * bs2 * h2_env + 0.12 * bs3 * bass_pluck_env + pluck;
                let sample = body * 0.88 * bass_body_env;
                let env = (sample * att * rel_env) as f32 * gain;
                (env * pan_l, env * pan_r)
            }
            SynthPatch::TenorSax => {
                // Warm Hank Mobley / Ben Webster acoustic Tenor Saxophone:
                // Subtle lip scoop-in (-0.9% -> 0 in 22ms) + delayed lyrical vibrato (5.0 Hz after 190ms)
                // + woody low-pass reed formant + airy breath chiff!
                let t_sec = local as f64 * inv_sr;
                let vib_depth = ((t_sec - 0.19).max(0.0) / 0.28).min(1.0) * 0.0055;
                let vib = (TAU * 5.0 * t_sec).sin() * vib_depth;
                let scoop = -0.009 * (-t_sec / 0.022).exp();
                let inst_freq = freq_hz * (1.0 + scoop + vib);
                sax_phase += TAU * inst_freq * inv_sr;
                let (xs1, xc1) = sax_phase.sin_cos();
                let xs2 = 2.0 * xs1 * xc1;
                let xc2 = 2.0 * xc1 * xc1 - 1.0;
                let xs3 = xs1 * (2.0 * xc2 + 1.0);
                let xs4 = 2.0 * xs2 * xc2;
                let xs5 = xs1 * (4.0 * xc2 * xc2 + 2.0 * xc2 - 1.0);
                // Warm saxophone reed harmonic balance (rich 2nd & 3rd, gentle upper warmth)
                let hi_tame = (520.0 / freq_hz.max(180.0)).powf(0.50).clamp(0.35, 1.0);
                let reed_raw = 0.64 * xs1
                    + 0.44 * (0.65 + 0.45 * bright) * hi_tame * xs2
                    + 0.26 * bright * hi_tame * xs3
                    + 0.12 * bright * hi_tame * hi_tame * xs4
                    + 0.05 * bright * hi_tame * hi_tame * xs5;
                // Warm horn bell low-pass (~1.5 kHz) eliminates any synthetic buzz!
                let lp_alpha = (0.20 + 0.14 * bright * hi_tame).clamp(0.14, 0.38);
                tone_lp += lp_alpha * (reed_raw - tone_lp);
                // Soft breathy chiff (slightly louder on attack, delicate whisper during sustain!)
                let n = lcg_noise(&mut rng);
                let bhp = n - 0.80 * breath_hp_prev;
                breath_hp_prev = n;
                breath_lp += 0.34 * (bhp - breath_lp);
                let breath = breath_lp * (0.045 + 0.11 * (-t_sec / 0.028).exp());
                // Natural lung sustain envelope (gentle bloom then subtle breath taper)
                let breath_env = 0.90 + 0.10 * (1.0 - (-t_sec / 0.12).exp()) * (-t_sec / 2.2).exp();
                let sample = (tone_lp + breath) * 0.72 * breath_env;
                let env = (sample * att * rel_env) as f32 * gain;
                (env * pan_l, env * pan_r)
            }
            SynthPatch::MutedTrumpet => {
                // Intimate Miles Davis Harmon-mute / velvety Flugelhorn jazz trumpet:
                // Focused 2nd–4th brass resonance, crisp lip-tongued onset, delicate 4.6 Hz vibrato,
                // silky warm rolloff so it blends effortlessly beside Tenor Sax, Guitar & Vibes!
                let t_sec = local as f64 * inv_sr;
                let vib_depth = ((t_sec - 0.24).max(0.0) / 0.32).min(1.0) * 0.0042;
                let vib = (TAU * 4.6 * t_sec).sin() * vib_depth;
                let lip_attack = -0.005 * (-t_sec / 0.014).exp();
                let inst_freq = freq_hz * (1.0 + lip_attack + vib);
                sax_phase += TAU * inst_freq * inv_sr;
                let (xs1, xc1) = sax_phase.sin_cos();
                let xs2 = 2.0 * xs1 * xc1;
                let xc2 = 2.0 * xc1 * xc1 - 1.0;
                let xs3 = xs1 * (2.0 * xc2 + 1.0);
                let xs4 = 2.0 * xs2 * xc2;
                let xs5 = xs1 * (4.0 * xc2 * xc2 + 2.0 * xc2 - 1.0);
                let hi_tame = (580.0 / freq_hz.max(200.0)).powf(0.55).clamp(0.30, 1.0);
                // Muted brass formant: leaner fundamental, singing nasal 2nd & 3rd, gentle metallic shimmer
                let brass_bloom = 0.55 + 0.45 * (1.0 - (-t_sec / 0.035).exp());
                let brass_raw = 0.46 * xs1
                    + 0.48 * (0.70 + 0.40 * bright) * hi_tame * xs2
                    + 0.34 * bright * hi_tame * brass_bloom * xs3
                    + 0.17 * bright * hi_tame * hi_tame * brass_bloom * xs4
                    + 0.07 * bright * hi_tame * hi_tame * xs5;
                let lp_alpha = (0.26 + 0.16 * bright * hi_tame).clamp(0.18, 0.44);
                tone_lp += lp_alpha * (brass_raw - tone_lp);
                // Subtle muted air hiss on tongue attack
                let n = lcg_noise(&mut rng);
                let bhp = n - 0.86 * breath_hp_prev;
                breath_hp_prev = n;
                breath_lp += 0.42 * (bhp - breath_lp);
                let mute_air = breath_lp * (0.025 + 0.085 * (-t_sec / 0.018).exp());
                let sustain_env = 0.88 + 0.12 * (1.0 - (-t_sec / 0.09).exp()) * (-t_sec / 2.4).exp();
                let sample = (tone_lp + mute_air) * 0.70 * sustain_env;
                let env = (sample * att * rel_env) as f32 * gain;
                (env * pan_l, env * pan_r)
            }
            SynthPatch::JazzGuitar => {
                // Warm Grant Green / Wes Montgomery hollow-body Gibson L-5 archtop jazz guitar:
                // Thumb/plectrum wood pluck -> singing dark hollow-body warmth -> pure singing tail!
                let hi_tame = (480.0 / freq_hz.max(180.0)).powf(0.45).clamp(0.40, 1.0);
                let pluck_raw = 0.68 * s1
                    + 0.42 * (0.60 + 0.45 * bright) * hi_tame * s2 * h2_env
                    + 0.16 * bright * hi_tame * s3 * h3_env
                    + 0.06 * bright * hi_tame * s4 * tine_env
                    + 0.15 * felt_transient;
                // Warm neck-humbucker tone rolloff (classic dark-sweet jazz guitar tone knob at ~6!)
                let g_alpha = (0.24 + 0.16 * bright * hi_tame).clamp(0.18, 0.42);
                tone_lp += g_alpha * (pluck_raw - tone_lp);
                // Hollow spruce archtop decays a touch quicker than a grand piano
                let guitar_decay = body_env * (0.55 + 0.45 * h2_env);
                let sample = tone_lp * 0.84 * guitar_decay;
                let env = (sample * att * rel_env) as f32 * gain;
                (env * pan_l, env * pan_r)
            }
            SynthPatch::Vibraphone => {
                // Milt Jackson felt-mallet Vibraphone:
                // Soft yarn-mallet impact + pure aluminum bar fundamental + fleeting 4th harmonic chime
                // + classic 5.4 Hz motor-fan vibrato!
                let t_sec = local as f64 * inv_sr;
                let motor = 1.0 + 0.13 * (TAU * 5.4 * t_sec).sin();
                let mallet = 0.08 * felt_transient * hammer_env;
                let chime = 0.19 * bright * s4 * tine_env;
                let bar = (0.82 * s1 + 0.09 * s2 * h3_env + chime + mallet) * body_env * motor;
                let env = (bar * 0.78 * att * rel_env) as f32 * gain;
                (env * pan_l, env * pan_r)
            }
        };

        let idx = frame * 2;
        out[idx] += vl;
        out[idx + 1] += vr;

        // Advance phasors & decay envelopes
        let nx1 = sx1 * c1_step + cx1 * s1_step;
        let nc1 = cx1 * c1_step - sx1 * s1_step;
        sx1 = nx1;
        cx1 = nc1;

        let nxd = sxd * cd_step + cxd * sd_step;
        let ncd = cxd * cd_step - sxd * sd_step;
        sxd = nxd;
        cxd = ncd;

        let nxt = sxt * ct_step + cxt * st_step;
        let nct = cxt * ct_step - sxt * st_step;
        sxt = nxt;
        cxt = nct;

        let nxtr = sxtr * ctr_step + cxtr * str_step;
        let nctr = cxtr * ctr_step - sxtr * str_step;
        sxtr = nxtr;
        cxtr = nctr;

        body_env *= body_step;
        h2_env *= h2_step;
        h3_env *= h3_step;
        tine_env *= tine_step;
        hammer_env *= hammer_step;
        bass_body_env *= bass_body_step;
        bass_pluck_env *= bass_pluck_step;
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

    let mut rng: u64 = 0x1234_5678_9ABC_DEF0;

    // Warm hand-hammered Turkish bronze ride cymbal (band-passed shimmer + 5 metallic partials, zero papery fizz)
    let mix_ride_hit = |buf: &mut [f32], start_sec: f64, accent: f32, dark: bool, rng_s: &mut u64| {
        let start_f = (start_sec * sr).round() as usize;
        let dur_f = (0.36 * sr) as usize;
        let end_f = (start_f + dur_f).min(buf_frames);
        let mut lp = 0.0_f64;
        let mut hp_prev = 0.0_f64;
        let f_scale = if dark { 0.94 } else { 1.0 };
        for f in start_f..end_f {
            let t = (f - start_f) as f64 / sr;
            let raw = lcg_noise(rng_s);
            // Smooth band-pass (removes harsh high fizz AND low rumble!)
            let hp = raw - 0.78 * hp_prev;
            hp_prev = raw;
            lp += 0.42 * (hp - lp);
            let ping = 0.18 * (TAU * 1760.0 * f_scale * t).sin() * (-t / 0.016).exp()
                + 0.22 * (TAU * 2420.0 * f_scale * t).sin() * (-t / 0.042).exp()
                + 0.18 * (TAU * 3680.0 * f_scale * t).sin() * (-t / 0.056).exp()
                + 0.13 * (TAU * 5110.0 * f_scale * t).sin() * (-t / 0.068).exp()
                + 0.08 * (TAU * 6730.0 * f_scale * t).sin() * (-t / 0.048).exp();
            let wash = 0.38 * lp * (-t / 0.145).exp();
            let env = if t < 0.0025 { t / 0.0025 } else { 1.0 };
            let s = ((ping + wash) * env) as f32 * accent * 0.068;
            let idx = f * 2;
            buf[idx] += s * 0.56;
            buf[idx + 1] += s * 0.84;
        }
    };

    // Crisp silky hi-hat chick (never brittle)
    let mix_hihat_chick = |buf: &mut [f32], start_sec: f64, gain: f32, rng_s: &mut u64| {
        let start_f = (start_sec * sr).round() as usize;
        let dur_f = (0.060 * sr) as usize;
        let end_f = (start_f + dur_f).min(buf_frames);
        let mut lp = 0.0_f64;
        let mut hp_prev = 0.0_f64;
        for f in start_f..end_f {
            let t = (f - start_f) as f64 / sr;
            let raw = lcg_noise(rng_s);
            let hp = raw - 0.84 * hp_prev;
            hp_prev = raw;
            lp += 0.50 * (hp - lp);
            let s = (lp * (-t / 0.015).exp()) as f32 * 0.050 * gain;
            let idx = f * 2;
            buf[idx] += s * 0.80;
            buf[idx + 1] += s * 0.58;
        }
    };

    // Warm round kick: acoustic feathered jazz thump OR punchy dusty Dilla boom-bap kick
    let mix_kick = |buf: &mut [f32], start_sec: f64, gain: f32, punch: bool| {
        let start_f = (start_sec * sr).round() as usize;
        let dur_f = (if punch { 0.24 } else { 0.16 } * sr) as usize;
        let end_f = (start_f + dur_f).min(buf_frames);
        let mut phase = 0.0_f64;
        let inv_sr = 1.0 / sr;
        for f in start_f..end_f {
            let t = (f - start_f) as f64 / sr;
            let (base_hz, sweep_hz, sweep_tau, decay_tau, level) = if punch {
                (47.0, 110.0, 0.017, 0.095, 0.26)
            } else {
                (55.0, 42.0, 0.022, 0.052, 0.082)
            };
            let freq = base_hz + sweep_hz * (-t / sweep_tau).exp();
            phase += TAU * freq * inv_sr;
            let env = if t < 0.003 { t / 0.003 } else { (-t / decay_tau).exp() };
            let click = if punch { 0.18 * (phase * 2.3).sin() * (-t / 0.014).exp() } else { 0.0 };
            let s = ((phase.sin() + click) * env) as f32 * gain * level;
            let idx = f * 2;
            buf[idx] += s * 0.72;
            buf[idx + 1] += s * 0.72;
        }
    };

    // Silky velvet brushed snare stir
    let mix_brush_swish = |buf: &mut [f32], start_sec: f64, gain: f32, rng_s: &mut u64| {
        let start_f = (start_sec * sr).round() as usize;
        let dur_f = (0.18 * sr) as usize;
        let end_f = (start_f + dur_f).min(buf_frames);
        let mut lp = 0.0_f64;
        for f in start_f..end_f {
            let t = (f - start_f) as f64 / sr;
            let n = lcg_noise(rng_s);
            lp += 0.24 * (n - lp);
            let env = if t < 0.022 { t / 0.022 } else { (-((t - 0.022) / 0.068)).exp() };
            let s = (lp * env) as f32 * 0.034 * gain;
            let idx = f * 2;
            buf[idx] += s * 0.76;
            buf[idx + 1] += s * 0.66;
        }
    };

    // Warm hollow cross-stick / bossa rim click
    let mix_rim_click = |buf: &mut [f32], start_sec: f64, gain: f32| {
        let start_f = (start_sec * sr).round() as usize;
        let dur_f = (0.050 * sr) as usize;
        let end_f = (start_f + dur_f).min(buf_frames);
        for f in start_f..end_f {
            let t = (f - start_f) as f64 / sr;
            let env = (-t / 0.0095).exp();
            let wood = 0.55 * (TAU * 760.0 * t).sin()
                + 0.35 * (TAU * 1420.0 * t).sin()
                + 0.15 * (TAU * 2180.0 * t).sin() * (-t / 0.004).exp();
            let s = (wood * env) as f32 * 0.105 * gain;
            let idx = f * 2;
            buf[idx] += s * 0.76;
            buf[idx + 1] += s * 0.64;
        }
    };

    // Crisp high-tuned acoustic maple jazz snare (265 Hz Bebop shell + delicate wire sizzle — NOT boom-bap!)
    let mix_jazz_snare = |buf: &mut [f32], start_sec: f64, gain: f32, rng_s: &mut u64| {
        let start_f = (start_sec * sr).round() as usize;
        let dur_f = (0.14 * sr) as usize;
        let end_f = (start_f + dur_f).min(buf_frames);
        let mut lp = 0.0_f64;
        let mut hp_prev = 0.0_f64;
        let mut phase = 0.0_f64;
        let inv_sr = 1.0 / sr;
        for f in start_f..end_f {
            let t = (f - start_f) as f64 / sr;
            let raw = lcg_noise(rng_s);
            let hp = raw - 0.78 * hp_prev;
            hp_prev = raw;
            lp += 0.48 * (hp - lp);
            let freq = 265.0 + 48.0 * (-t / 0.010).exp();
            phase += TAU * freq * inv_sr;
            let shell = phase.sin() * (-t / 0.036).exp();
            let wires = lp * (-t / 0.055).exp();
            let env = if t < 0.0018 { t / 0.0018 } else { 1.0 };
            let s = ((0.44 * shell + 0.66 * wires) * env) as f32 * 0.135 * gain;
            let idx = f * 2;
            buf[idx] += s * 0.78;
            buf[idx + 1] += s * 0.64;
        }
    };

    // Dusty vintage hip-hop snare: warm resonant shell (195 Hz) + filtered crisp crack
    let mix_boombap_snare = |buf: &mut [f32], start_sec: f64, gain: f32, rng_s: &mut u64| {
        let start_f = (start_sec * sr).round() as usize;
        let dur_f = (0.19 * sr) as usize;
        let end_f = (start_f + dur_f).min(buf_frames);
        let mut lp = 0.0_f64;
        let mut hp_prev = 0.0_f64;
        let mut phase = 0.0_f64;
        let inv_sr = 1.0 / sr;
        for f in start_f..end_f {
            let t = (f - start_f) as f64 / sr;
            let raw = lcg_noise(rng_s);
            let hp = raw - 0.65 * hp_prev;
            hp_prev = raw;
            lp += 0.44 * (hp - lp);
            let freq = 185.0 + 55.0 * (-t / 0.014).exp();
            phase += TAU * freq * inv_sr;
            let body = phase.sin() * (-t / 0.048).exp();
            let snap = lp * (-t / 0.072).exp();
            let env = if t < 0.002 { t / 0.002 } else { 1.0 };
            let s = ((0.52 * body + 0.68 * snap) * env) as f32 * 0.20 * gain;
            let idx = f * 2;
            buf[idx] += s * 0.74;
            buf[idx + 1] += s * 0.70;
        }
    };

    match groove {
        DrumGroove::Swing => {
            let sw = swing_ratio.clamp(0.50, 0.72);
            for b in 0..num_beats {
                let bar = b / 4;
                let bib = b % 4;
                let base_sec = b as f64 * spb;
                // Subtle section-downbeat ride bloom on Bar 1 / 9 / 17 / 25!
                let is_section_downbeat = bib == 0 && (bar % 8 == 0);
                // Authentic Jimmy Cobb / Philly Joe Jones ride dynamics: breathe & push on 2 & 4!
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

                // Authentic FEATHERED jazz bass drum on all 4 quarter notes (blends with upright bass
                // instead of marching rock BOOM-rest-BOOM-rest!), plus gentle accent on section downbeats!
                let feather_gain = if is_section_downbeat {
                    0.62
                } else if bib == 0 {
                    0.42
                } else {
                    0.32
                };
                mix_kick(out, base_sec, feather_gain, false);

                // Subtle 4-bar ride phrasing: occasional crisp "and of 1" skip on Bar 3 & Bar 7!
                if bib == 0 && (bar % 4 == 2 || bar % 8 == 6) {
                    let push1 = b as f64 + sw;
                    if push1 < total_beats {
                        mix_ride_hit(out, push1 * spb, 0.48, true, &mut rng);
                    }
                }

                // Crisp 2 & 4 hi-hat chick + gentle brush whisper + breathing ride skip-beats!
                if bib == 1 || bib == 3 {
                    mix_hihat_chick(out, base_sec, 0.96, &mut rng);
                    mix_brush_swish(out, base_sec, 0.76, &mut rng);
                    let skip_beat = b as f64 + sw;
                    if skip_beat < total_beats {
                        // Vary ride skip gently on Bar 2 beat 2 for real human air
                        let skip_vel = if bib == 1 && (bar % 4 == 1) { 0.42 } else { 0.62 };
                        mix_ride_hit(out, skip_beat * spb, skip_vel, true, &mut rng);

                        // Conversational acoustic jazz maple snare comping:
                        // - Delicate ghosted "and of 2" touch on Bar 2 & Bar 6 (Philly Joe chatter!)
                        // - Crisp setup on "and of 4" into every 4-bar and 8-bar period!
                        if bib == 1 && (bar % 4 == 1) {
                            mix_jazz_snare(out, skip_beat * spb, 0.28, &mut rng);
                        }
                        if bib == 3 && (bar % 4 == 3) {
                            let setup_gain = if bar % 8 == 7 { 0.56 } else { 0.34 };
                            mix_jazz_snare(out, skip_beat * spb, setup_gain, &mut rng);
                            if bar % 8 == 7 {
                                // Classic jazz "bomb" bass-drum kick on "and of 4" into the next 8-bar section!
                                mix_kick(out, skip_beat * spb, 0.78, false);
                            }
                        }
                    }
                }

                // Occasional soft snare comping ghost on "and of 3" of Bar 4 / Bar 8 leading into the setup!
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
                // Crisp dusty snare locked cleanly on beats 2 & 4 (+4ms pocket)
                for &(sn_off, gain) in &[(1.0, 1.0_f32), (3.0, 0.94_f32)] {
                    let pos = b0 + sn_off;
                    if pos < total_beats {
                        mix_boombap_snare(out, pos * spb + 0.004, gain, &mut rng);
                    }
                }
                // All syncopated kicks strictly locked to `sw` so Kick + Upright Bass + Rhodes Chops hit as ONE!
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
            // Ultra-subtle dusty vinyl warmth floor (-46 dB) + rare tiny dust speck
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
    if frames == 0 {
        return;
    }

    // Mutually-prime delay line lengths (29.7ms, 37.1ms, 41.1ms, 43.7ms) for smooth diffuse decay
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

    // Gentle feedback (~0.56) + warm 1-pole low-pass damping (wood walls absorb harsh highs)
    let fb = 0.54_f32;
    let damp = 0.36_f32;
    let wet = 0.24_f32;

    // Gentle master analog silk low-pass blend (softens any ultrasonic harshness)
    let mut silk_l = 0.0_f32;
    let mut silk_r = 0.0_f32;

    for f in 0..frames {
        let dry_l = samples[f * 2];
        let dry_r = samples[f * 2 + 1];
        let mono_in = 0.5 * (dry_l + dry_r);

        // Read 4 delay taps
        let y0 = bufs[0][pos[0]];
        let y1 = bufs[1][pos[1]];
        let y2 = bufs[2][pos[2]];
        let y3 = bufs[3][pos[3]];

        // Hadamard orthogonal feedback mixing matrix (energy-preserving, lush stereo diffusion!)
        let sum = 0.5 * (y0 + y1 + y2 + y3);
        let fb_in = [
            (sum - y0) * fb + mono_in * 0.45 + dry_l * 0.20,
            (sum - y1) * fb + mono_in * 0.45 + dry_r * 0.20,
            (sum - y2) * fb + mono_in * 0.45 - dry_l * 0.15,
            (sum - y3) * fb + mono_in * 0.45 - dry_r * 0.15,
        ];

        for i in 0..4 {
            // Warm low-pass damping inside feedback loop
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

        // Subtle warm tape-head sheen (blends 14% gentle low-passed warmth)
        silk_l += 0.42 * (mix_l - silk_l);
        silk_r += 0.42 * (mix_r - silk_r);
        samples[f * 2] = mix_l * 0.86 + silk_l * 0.14;
        samples[f * 2 + 1] = mix_r * 0.86 + silk_r * 0.14;
    }
}

/// Soft master tape/tube limiter preserving jazz dynamics while guaranteeing clean `[-0.93, 0.93]` headroom.
pub fn soft_limit(samples: &mut [f32]) {
    let peak = samples
        .iter()
        .fold(0.0_f32, |acc, &s| acc.max(s.abs()));
    let drive = if peak > 0.82 { 0.82 / peak } else { 1.0 };
    for s in samples.iter_mut() {
        *s = (*s * drive * 1.08).tanh() * 0.92;
    }
}
