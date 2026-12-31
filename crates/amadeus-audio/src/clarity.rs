//! Deterministic 3D-soundstage, vocal-pocket and mono-PA clarity analysis for stereo buffers.
//!
//! All metrics are computed in the time domain with 4th-order Butterworth band filters, from the
//! Mid `(L + R) / 2` and Side `(L - R) / 2` signals:
//!
//! | metric | definition |
//! |---|---|
//! | `mono_phase_correlation` | uncentered `sum(LR) / sqrt(sum(L²) sum(R²))`, `-1..=+1` |
//! | `low_band_phase_correlation` | the same on `< 200 Hz` |
//! | `mono_fold_loss_db` | level of the mono fold-down `(L+R)/2` relative to the mean channel power |
//! | `low_mid_mud_ratio_db` | `220–450 Hz` Mid energy relative to broadband Mid energy |
//! | `vocal_pocket_masking_db` | `950–3200 Hz` accompaniment Mid energy against the lead vocal (see below) |
//! | `stereo_air_width_db` | `> 6.5 kHz` Side-to-Mid energy ratio |
//!
//! Correlation of digital silence is reported as `+1.0` (nothing can collapse). A buffer whose
//! broadband Mid is silent is rejected because every ratio would be meaningless.
//!
//! # Vocal reference
//!
//! The analysed buffer is the **accompaniment** (backing) bus. Optionally supply:
//!
//! * [`VocalReference::Stem`]: the isolated lead vocal. Frames where the vocal has pocket-band
//!   energy (within 40 dB of its loudest frame) are compared: the metric is
//!   `10·log10(E_backing_pocket / E_vocal_pocket)` in those frames. Positive values mean the
//!   backing is louder than the vocal inside the pocket.
//! * [`VocalReference::TimeMask`]: only when the lead vocal will sing, as `(start_s, end_s)`
//!   ranges. Without a stem the vocal level is unknown, so the metric becomes the pocket-band share
//!   of the backing's broadband Mid energy inside those ranges (`pocket density`).
//!
//! These are signal measurements, not a listening verdict.

use amadeus_io::decode_wav_bytes;
use serde::{Deserialize, Serialize};

use crate::render::StereoBuffer;
use crate::AudioError;

/// Mono-PA collapse risk below this phase correlation.
pub const MONO_CORRELATION_RISK_THRESHOLD: f64 = 0.35;
/// Mud is flagged when the `220–450 Hz` band holds more than this share of broadband Mid (dB).
pub const LOW_MID_MUD_FLAG_DB: f64 = -6.0;
/// Vocal-pocket masking is flagged above this value (dB) in either vocal reference mode.
pub const VOCAL_POCKET_FLAG_DB: f64 = -6.0;

const LOW_BAND_HZ: f64 = 200.0;
const MUD_BAND_HZ: (f64, f64) = (220.0, 450.0);
const POCKET_BAND_HZ: (f64, f64) = (950.0, 3200.0);
const AIR_BAND_HZ: f64 = 6_500.0;
const ACTIVE_FRAME_SECONDS: f64 = 0.05;
const ACTIVE_FRAME_FLOOR_DB: f64 = -40.0;
const DB_FLOOR: f64 = -120.0;
const DB_CEIL: f64 = 120.0;
const EPS: f64 = 1e-18;

/// Lead-vocal information for the vocal-pocket metric.
#[derive(Debug, Clone, Copy)]
pub enum VocalReference<'a> {
    /// Isolated lead-vocal stem (same sample rate as the analysed buffer).
    Stem(&'a StereoBuffer),
    /// Seconds ranges `(start, end)` in which the lead vocal is active.
    TimeMask(&'a [(f64, f64)]),
}

/// Which kind of vocal reference produced `vocal_pocket_masking_db`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VocalReferenceKind {
    Stem,
    TimeMask,
}

/// Human-actionable clarity findings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClarityFlag {
    /// Overall or `< 200 Hz` phase correlation is below [`MONO_CORRELATION_RISK_THRESHOLD`].
    MonoCollapseRisk,
    /// Phase correlation is negative: the mono fold-down cancels part of the signal.
    OutOfPhase,
    /// `220–450 Hz` Mid build-up.
    LowMidMud,
    /// Accompaniment competes with the lead vocal in `950–3200 Hz`.
    VocalPocketMasking,
}

/// Soundstage clarity metrics for one stereo buffer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoundstageClarityReport {
    pub sample_rate: u32,
    pub duration_seconds: f64,
    pub mono_phase_correlation: f64,
    pub low_band_phase_correlation: f64,
    pub mono_fold_loss_db: f64,
    pub low_mid_mud_ratio_db: f64,
    /// `None` when no vocal reference was supplied.
    pub vocal_pocket_masking_db: Option<f64>,
    pub vocal_reference: Option<VocalReferenceKind>,
    pub stereo_air_width_db: f64,
    pub flags: Vec<ClarityFlag>,
}

/// Direct-form-I biquad (f64).
#[derive(Debug, Clone, Copy)]
struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
}

impl Biquad {
    fn new(b: [f64; 3], a: [f64; 3]) -> Self {
        Self {
            b0: b[0] / a[0],
            b1: b[1] / a[0],
            b2: b[2] / a[0],
            a1: a[1] / a[0],
            a2: a[2] / a[0],
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }

    #[inline]
    fn tick(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2 - self.a1 * self.y1
            - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

fn butterworth_q(order: usize, section: usize) -> f64 {
    1.0 / (2.0 * ((2 * section + 1) as f64 * std::f64::consts::PI / (2 * order) as f64).cos())
}

/// 4th-order Butterworth low/high-pass as two RBJ biquads.
fn butter4(fc: f64, sr: f64, high: bool) -> [Biquad; 2] {
    let w = std::f64::consts::TAU * fc / sr;
    let (sw, cw) = w.sin_cos();
    let make = |q: f64| {
        let alpha = sw / (2.0 * q);
        let a = [1.0 + alpha, -2.0 * cw, 1.0 - alpha];
        let b = if high {
            [(1.0 + cw) / 2.0, -(1.0 + cw), (1.0 + cw) / 2.0]
        } else {
            [(1.0 - cw) / 2.0, 1.0 - cw, (1.0 - cw) / 2.0]
        };
        Biquad::new(b, a)
    };
    [make(butterworth_q(4, 0)), make(butterworth_q(4, 1))]
}

fn run(chain: &mut [Biquad], x: &[f64]) -> Vec<f64> {
    x.iter()
        .map(|&v| chain.iter_mut().fold(v, |acc, bq| bq.tick(acc)))
        .collect()
}

fn lowpass(x: &[f64], fc: f64, sr: f64) -> Vec<f64> {
    run(&mut butter4(fc, sr, false), x)
}

fn highpass(x: &[f64], fc: f64, sr: f64) -> Vec<f64> {
    run(&mut butter4(fc, sr, true), x)
}

fn bandpass(x: &[f64], lo: f64, hi: f64, sr: f64) -> Vec<f64> {
    lowpass(&highpass(x, lo, sr), hi, sr)
}

fn mean_square(x: &[f64]) -> f64 {
    if x.is_empty() {
        0.0
    } else {
        x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64
    }
}

fn ratio_db(num: f64, den: f64) -> f64 {
    (10.0 * ((num + EPS) / (den + EPS)).log10()).clamp(DB_FLOOR, DB_CEIL)
}

fn correlation(l: &[f64], r: &[f64]) -> f64 {
    let (mut ll, mut rr, mut lr) = (0.0, 0.0, 0.0);
    for (&a, &b) in l.iter().zip(r) {
        ll += a * a;
        rr += b * b;
        lr += a * b;
    }
    let den = (ll * rr).sqrt();
    if den < 1e-24 {
        1.0
    } else {
        (lr / den).clamp(-1.0, 1.0)
    }
}

fn validate_buffer(buf: &StereoBuffer, label: &str) -> Result<(), AudioError> {
    if !(16_000..=384_000).contains(&buf.sample_rate) {
        return Err(AudioError::InvalidInput(format!(
            "{label}: sample_rate must be within 16000..=384000 (got {})",
            buf.sample_rate
        )));
    }
    if buf.samples.is_empty() || buf.samples.len() % 2 != 0 {
        return Err(AudioError::InvalidInput(format!(
            "{label}: expected a non-empty interleaved stereo buffer"
        )));
    }
    if buf.samples.iter().any(|s| !s.is_finite()) {
        return Err(AudioError::InvalidInput(format!("{label}: contains NaN or infinite samples")));
    }
    Ok(())
}

fn split_lr(buf: &StereoBuffer) -> (Vec<f64>, Vec<f64>) {
    let n = buf.samples.len() / 2;
    let mut l = Vec::with_capacity(n);
    let mut r = Vec::with_capacity(n);
    for f in buf.samples.chunks_exact(2) {
        l.push(f64::from(f[0]));
        r.push(f64::from(f[1]));
    }
    (l, r)
}

fn mid_side(l: &[f64], r: &[f64]) -> (Vec<f64>, Vec<f64>) {
    (
        l.iter().zip(r).map(|(a, b)| 0.5 * (a + b)).collect(),
        l.iter().zip(r).map(|(a, b)| 0.5 * (a - b)).collect(),
    )
}

fn masked_mean_square(x: &[f64], keep: &[bool]) -> (f64, usize) {
    let mut sum = 0.0;
    let mut n = 0usize;
    for (v, &k) in x.iter().zip(keep) {
        if k {
            sum += v * v;
            n += 1;
        }
    }
    (if n == 0 { 0.0 } else { sum / n as f64 }, n)
}

fn time_mask_to_samples(mask: &[(f64, f64)], sr: u32, n: usize) -> Result<Vec<bool>, AudioError> {
    if mask.is_empty() {
        return Err(AudioError::InvalidInput("vocal time mask has no ranges".into()));
    }
    let mut keep = vec![false; n];
    for &(a, b) in mask {
        if !a.is_finite() || !b.is_finite() || a < 0.0 || b < a {
            return Err(AudioError::InvalidInput(format!(
                "invalid vocal mask range ({a}, {b}); need finite 0 <= start <= end"
            )));
        }
        let s = ((a * f64::from(sr)).floor() as usize).min(n);
        let e = ((b * f64::from(sr)).ceil() as usize).min(n);
        keep[s..e].fill(true);
    }
    Ok(keep)
}

/// Frames (of `ACTIVE_FRAME_SECONDS`) in which `x` is within `ACTIVE_FRAME_FLOOR_DB` of its peak.
fn active_sample_mask(x: &[f64], sr: u32) -> Option<Vec<bool>> {
    let frame = ((ACTIVE_FRAME_SECONDS * f64::from(sr)) as usize).max(1);
    let energies: Vec<f64> = x.chunks(frame).map(mean_square).collect();
    let peak = energies.iter().fold(0.0_f64, |a, &b| a.max(b));
    if peak < 1e-14 {
        return None;
    }
    let floor = peak * 10f64.powf(ACTIVE_FRAME_FLOOR_DB / 10.0);
    let mut keep = vec![false; x.len()];
    for (i, e) in energies.iter().enumerate() {
        if *e >= floor {
            let end = ((i + 1) * frame).min(x.len());
            keep[i * frame..end].fill(true);
        }
    }
    Some(keep)
}

/// Analyze stereo soundstage clarity. See the [module docs](self) for metric definitions.
pub fn analyze_soundstage_clarity(
    buffer: &StereoBuffer,
    vocal: Option<VocalReference<'_>>,
) -> Result<SoundstageClarityReport, AudioError> {
    validate_buffer(buffer, "buffer")?;
    let sr = f64::from(buffer.sample_rate);
    let (l, r) = split_lr(buffer);
    let (mid, side) = mid_side(&l, &r);
    let mid_ms = mean_square(&mid);
    if mid_ms < 1e-14 && mean_square(&side) < 1e-14 {
        return Err(AudioError::InvalidInput("buffer is digitally silent".into()));
    }

    let overall = correlation(&l, &r);
    let low = correlation(&lowpass(&l, LOW_BAND_HZ, sr), &lowpass(&r, LOW_BAND_HZ, sr));
    let chan_power = 0.5 * (mean_square(&l) + mean_square(&r));
    let fold = ratio_db(mid_ms, chan_power);

    // The broadband-Mid ratios need an audible Mid; a perfectly out-of-phase buffer has none.
    let mud = ratio_db(
        mean_square(&bandpass(&mid, MUD_BAND_HZ.0, MUD_BAND_HZ.1, sr)),
        mid_ms,
    );
    let air_mid = mean_square(&highpass(&mid, AIR_BAND_HZ, sr));
    let air_side = mean_square(&highpass(&side, AIR_BAND_HZ, sr));
    let air = ratio_db(air_side, air_mid);

    let (pocket, kind) = match vocal {
        None => (None, None),
        Some(VocalReference::Stem(stem)) => {
            validate_buffer(stem, "vocal stem")?;
            if stem.sample_rate != buffer.sample_rate {
                return Err(AudioError::InvalidInput(
                    "vocal stem sample rate must match the analysed buffer".into(),
                ));
            }
            let (sl, sr_) = split_lr(stem);
            let (smid, _) = mid_side(&sl, &sr_);
            let n = smid.len().min(mid.len());
            let v_pocket = bandpass(&smid[..n], POCKET_BAND_HZ.0, POCKET_BAND_HZ.1, sr);
            let b_pocket = bandpass(&mid[..n], POCKET_BAND_HZ.0, POCKET_BAND_HZ.1, sr);
            let keep = active_sample_mask(&v_pocket, buffer.sample_rate).ok_or_else(|| {
                AudioError::InvalidInput("vocal stem has no 950-3200 Hz content".into())
            })?;
            let (ve, _) = masked_mean_square(&v_pocket, &keep);
            let (be, _) = masked_mean_square(&b_pocket, &keep);
            (Some(ratio_db(be, ve)), Some(VocalReferenceKind::Stem))
        }
        Some(VocalReference::TimeMask(ranges)) => {
            let keep = time_mask_to_samples(ranges, buffer.sample_rate, mid.len())?;
            let b_pocket = bandpass(&mid, POCKET_BAND_HZ.0, POCKET_BAND_HZ.1, sr);
            let (pe, n) = masked_mean_square(&b_pocket, &keep);
            if n == 0 {
                return Err(AudioError::InvalidInput(
                    "vocal time mask does not overlap the buffer".into(),
                ));
            }
            let (me, _) = masked_mean_square(&mid, &keep);
            (Some(ratio_db(pe, me)), Some(VocalReferenceKind::TimeMask))
        }
    };

    let mut flags = Vec::new();
    if overall < MONO_CORRELATION_RISK_THRESHOLD || low < MONO_CORRELATION_RISK_THRESHOLD {
        flags.push(ClarityFlag::MonoCollapseRisk);
    }
    if overall < 0.0 || low < 0.0 {
        flags.push(ClarityFlag::OutOfPhase);
    }
    if mud > LOW_MID_MUD_FLAG_DB {
        flags.push(ClarityFlag::LowMidMud);
    }
    if pocket.is_some_and(|p| p > VOCAL_POCKET_FLAG_DB) {
        flags.push(ClarityFlag::VocalPocketMasking);
    }

    Ok(SoundstageClarityReport {
        sample_rate: buffer.sample_rate,
        duration_seconds: buffer.duration_seconds(),
        mono_phase_correlation: overall,
        low_band_phase_correlation: low,
        mono_fold_loss_db: fold,
        low_mid_mud_ratio_db: mud,
        vocal_pocket_masking_db: pocket,
        vocal_reference: kind,
        stereo_air_width_db: air,
        flags,
    })
}

/// Decode WAV bytes into a [`StereoBuffer`] (mono is duplicated to both channels).
pub fn stereo_buffer_from_wav_bytes(bytes: &[u8]) -> Result<StereoBuffer, AudioError> {
    let dec = decode_wav_bytes(bytes).map_err(|e| AudioError::InvalidInput(e.to_string()))?;
    let samples = match dec.channels {
        1 => dec.samples.iter().flat_map(|&s| [s, s]).collect(),
        2 => dec.samples,
        n => {
            return Err(AudioError::InvalidInput(format!(
                "expected a mono or stereo WAV (got {n} channels)"
            )))
        }
    };
    Ok(StereoBuffer {
        sample_rate: dec.sample_rate,
        samples,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    const SR: u32 = 44_100;

    /// Deterministic sum of tones: `(freq, amp, left_sign, right_sign)`.
    fn tones(secs: f64, parts: &[(f64, f64, f64, f64)]) -> StereoBuffer {
        let n = (secs * f64::from(SR)) as usize;
        let mut samples = Vec::with_capacity(2 * n);
        for i in 0..n {
            let t = i as f64 / f64::from(SR);
            let (mut l, mut r) = (0.0, 0.0);
            for &(f, a, sl, sr_) in parts {
                let v = a * (TAU * f * t).sin();
                l += sl * v;
                r += sr_ * v;
            }
            samples.push(l as f32);
            samples.push(r as f32);
        }
        StereoBuffer { sample_rate: SR, samples }
    }

    fn balanced(extra: &[(f64, f64, f64, f64)]) -> StereoBuffer {
        let mut parts = vec![
            (60.0, 0.1, 1.0, 1.0),
            (700.0, 0.1, 1.0, 1.0),
            (1700.0, 0.1, 1.0, 1.0),
            (5000.0, 0.1, 1.0, 1.0),
            (8000.0, 0.1, 1.0, 1.0),
            (11000.0, 0.1, 1.0, 1.0),
            (14000.0, 0.1, 1.0, 1.0),
        ];
        parts.extend_from_slice(extra);
        tones(1.0, &parts)
    }

    #[test]
    fn mono_signal_is_perfectly_correlated_and_clean() {
        let rep = analyze_soundstage_clarity(&balanced(&[]), None).unwrap();
        assert!(rep.mono_phase_correlation > 0.999);
        assert!(rep.low_band_phase_correlation > 0.999);
        assert!(rep.mono_fold_loss_db > -0.01);
        assert!(rep.flags.is_empty(), "{:?}", rep.flags);
        assert!(rep.vocal_pocket_masking_db.is_none() && rep.vocal_reference.is_none());
        // Pure mono has no Side at all.
        assert!(rep.stereo_air_width_db < -60.0);
    }

    #[test]
    fn out_of_phase_stereo_is_flagged() {
        let buf = tones(1.0, &[(100.0, 0.3, 1.0, -1.0), (900.0, 0.2, 1.0, -1.0), (2000.0, 0.2, 1.0, -1.0)]);
        let rep = analyze_soundstage_clarity(&buf, None).unwrap();
        assert!(rep.mono_phase_correlation < -0.99, "{}", rep.mono_phase_correlation);
        assert!(rep.low_band_phase_correlation < -0.99);
        assert!(rep.mono_fold_loss_db < -60.0);
        assert!(rep.flags.contains(&ClarityFlag::MonoCollapseRisk));
        assert!(rep.flags.contains(&ClarityFlag::OutOfPhase));
    }

    #[test]
    fn low_band_only_cancellation_is_caught_even_when_overall_looks_fine() {
        // Anti-phase 80 Hz bass under loud in-phase highs.
        let buf = tones(1.0, &[(80.0, 0.15, 1.0, -1.0), (3000.0, 0.4, 1.0, 1.0), (6000.0, 0.4, 1.0, 1.0)]);
        let rep = analyze_soundstage_clarity(&buf, None).unwrap();
        assert!(rep.mono_phase_correlation > 0.8);
        assert!(rep.low_band_phase_correlation < -0.9);
        assert!(rep.flags.contains(&ClarityFlag::MonoCollapseRisk));
    }

    #[test]
    fn narrow_but_decorrelated_stereo_trips_the_035_threshold() {
        // Uncorrelated L/R tones.
        let n = SR as usize;
        let mut samples = Vec::new();
        for i in 0..n {
            let t = i as f64 / f64::from(SR);
            samples.push((0.3 * (TAU * 1000.0 * t).sin()) as f32);
            samples.push((0.3 * (TAU * 1333.0 * t).sin()) as f32);
        }
        let rep = analyze_soundstage_clarity(&StereoBuffer { sample_rate: SR, samples }, None).unwrap();
        assert!(rep.mono_phase_correlation.abs() < 0.05);
        assert!(rep.flags.contains(&ClarityFlag::MonoCollapseRisk));
        assert!(!rep.flags.contains(&ClarityFlag::OutOfPhase));
    }

    #[test]
    fn low_mid_mud_is_measured_and_flagged() {
        let clean = analyze_soundstage_clarity(&balanced(&[]), None).unwrap();
        let muddy = analyze_soundstage_clarity(&balanced(&[(300.0, 0.4, 1.0, 1.0), (360.0, 0.3, 1.0, 1.0)]), None).unwrap();
        assert!(clean.low_mid_mud_ratio_db < -15.0, "{}", clean.low_mid_mud_ratio_db);
        assert!(muddy.low_mid_mud_ratio_db > -3.0, "{}", muddy.low_mid_mud_ratio_db);
        assert!(muddy.low_mid_mud_ratio_db > clean.low_mid_mud_ratio_db + 12.0);
        assert!(muddy.flags.contains(&ClarityFlag::LowMidMud));
        assert!(!clean.flags.contains(&ClarityFlag::LowMidMud));
    }

    #[test]
    fn stereo_air_width_tracks_side_to_mid_above_6_5_khz() {
        let wide = tones(1.0, &[(100.0, 0.3, 1.0, 1.0), (9000.0, 0.2, 1.0, -1.0)]);
        let narrow = tones(1.0, &[(100.0, 0.3, 1.0, 1.0), (9000.0, 0.2, 1.0, 1.0)]);
        let balanced_air = tones(1.0, &[(9000.0, 0.2, 1.0, 0.0)]);
        let w = analyze_soundstage_clarity(&wide, None).unwrap();
        let n = analyze_soundstage_clarity(&narrow, None).unwrap();
        let b = analyze_soundstage_clarity(&balanced_air, None).unwrap();
        assert!(w.stereo_air_width_db > 40.0, "{}", w.stereo_air_width_db);
        assert!(n.stereo_air_width_db < -40.0);
        // Hard-left only: Mid and Side carry equal energy.
        assert!(b.stereo_air_width_db.abs() < 0.5, "{}", b.stereo_air_width_db);
    }

    #[test]
    fn vocal_stem_pocket_masking_is_flagged_when_backing_competes() {
        let vocal = tones(1.0, &[(1500.0, 0.2, 1.0, 1.0), (2200.0, 0.1, 1.0, 1.0)]);
        let busy = balanced(&[(1500.0, 0.3, 1.0, 1.0), (2400.0, 0.3, 1.0, 1.0)]);
        let rep = analyze_soundstage_clarity(&busy, Some(VocalReference::Stem(&vocal))).unwrap();
        assert_eq!(rep.vocal_reference, Some(VocalReferenceKind::Stem));
        assert!(rep.vocal_pocket_masking_db.unwrap() > 3.0, "{:?}", rep.vocal_pocket_masking_db);
        assert!(rep.flags.contains(&ClarityFlag::VocalPocketMasking));

        // Backing that stays out of 950-3200 Hz sits well below the vocal.
        let clear = tones(1.0, &[(100.0, 0.3, 1.0, 1.0), (300.0, 0.2, 1.0, 1.0), (8000.0, 0.2, 1.0, 1.0)]);
        let ok = analyze_soundstage_clarity(&clear, Some(VocalReference::Stem(&vocal))).unwrap();
        assert!(ok.vocal_pocket_masking_db.unwrap() < -30.0, "{:?}", ok.vocal_pocket_masking_db);
        assert!(!ok.flags.contains(&ClarityFlag::VocalPocketMasking));
    }

    #[test]
    fn stem_activity_gate_ignores_silent_vocal_gaps() {
        // Vocal sings only in the first 0.3 s; backing is silent until 0.5 s, then loud in the pocket.
        let n = SR as usize;
        let mut vocal = tones(1.0, &[(1500.0, 0.2, 1.0, 1.0)]);
        vocal.samples[(0.3 * f64::from(SR)) as usize * 2..].fill(0.0);
        let mut backing = tones(1.0, &[(1500.0, 0.4, 1.0, 1.0), (100.0, 0.2, 1.0, 1.0)]);
        for s in backing.samples[..n].iter_mut() {
            *s = 0.0;
        }
        let rep = analyze_soundstage_clarity(&backing, Some(VocalReference::Stem(&vocal))).unwrap();
        assert!(rep.vocal_pocket_masking_db.unwrap() < -40.0, "{:?}", rep.vocal_pocket_masking_db);
    }

    #[test]
    fn time_mask_reports_pocket_density_only_inside_vocal_windows() {
        let buf = tones(2.0, &[(100.0, 0.2, 1.0, 1.0), (1500.0, 0.3, 1.0, 1.0)]);
        let rep = analyze_soundstage_clarity(&buf, Some(VocalReference::TimeMask(&[(0.5, 1.5)]))).unwrap();
        assert_eq!(rep.vocal_reference, Some(VocalReferenceKind::TimeMask));
        assert!(rep.vocal_pocket_masking_db.unwrap() > -2.0);
        assert!(rep.flags.contains(&ClarityFlag::VocalPocketMasking));
        assert!(analyze_soundstage_clarity(&buf, Some(VocalReference::TimeMask(&[]))).is_err());
        assert!(analyze_soundstage_clarity(&buf, Some(VocalReference::TimeMask(&[(1.0, 0.5)]))).is_err());
        assert!(analyze_soundstage_clarity(&buf, Some(VocalReference::TimeMask(&[(9.0, 10.0)]))).is_err());
        assert!(analyze_soundstage_clarity(&buf, Some(VocalReference::TimeMask(&[(f64::NAN, 1.0)]))).is_err());
    }

    #[test]
    fn invalid_buffers_and_mismatched_stems_are_rejected() {
        let ok = balanced(&[]);
        let silent = StereoBuffer { sample_rate: SR, samples: vec![0.0; 4410] };
        assert!(analyze_soundstage_clarity(&silent, None).is_err());
        let odd = StereoBuffer { sample_rate: SR, samples: vec![0.1; 3] };
        assert!(analyze_soundstage_clarity(&odd, None).is_err());
        let nan = StereoBuffer { sample_rate: SR, samples: vec![f32::NAN; 8] };
        assert!(analyze_soundstage_clarity(&nan, None).is_err());
        let bad_sr = StereoBuffer { sample_rate: 0, samples: vec![0.1; 8] };
        assert!(analyze_soundstage_clarity(&bad_sr, None).is_err());
        let other_sr = StereoBuffer { sample_rate: 48_000, samples: ok.samples.clone() };
        assert!(analyze_soundstage_clarity(&ok, Some(VocalReference::Stem(&other_sr))).is_err());
        let mute_stem = StereoBuffer { sample_rate: SR, samples: vec![0.0; ok.samples.len()] };
        assert!(analyze_soundstage_clarity(&ok, Some(VocalReference::Stem(&mute_stem))).is_err());
    }

    #[test]
    fn analysis_is_deterministic_and_serializable() {
        let buf = balanced(&[(300.0, 0.1, 1.0, 0.5)]);
        let a = analyze_soundstage_clarity(&buf, None).unwrap();
        let b = analyze_soundstage_clarity(&buf, None).unwrap();
        assert_eq!(a, b);
        let json = serde_json::to_string(&a).unwrap();
        assert!(json.contains("mono_phase_correlation"));
    }

    #[test]
    fn wav_bytes_roundtrip_to_stereo_buffer() {
        let buf = balanced(&[]);
        let bytes = amadeus_io::encode_wav_bytes(&buf.samples, SR, 2).unwrap();
        let back = stereo_buffer_from_wav_bytes(&bytes).unwrap();
        assert_eq!(back.sample_rate, SR);
        assert_eq!(back.samples.len(), buf.samples.len());
        let mono = amadeus_io::encode_wav_bytes(&[0.5, -0.5], SR, 1).unwrap();
        assert_eq!(stereo_buffer_from_wav_bytes(&mono).unwrap().samples.len(), 4);
        let six = amadeus_io::encode_wav_bytes(&[0.0; 12], SR, 6).unwrap();
        assert!(stereo_buffer_from_wav_bytes(&six).is_err());
    }
}
