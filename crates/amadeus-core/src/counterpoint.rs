//! Multi-style Viterbi DP chord-progression voice-leading solver (Jazz & Classical SATB).

use serde::{Deserialize, Serialize};

use crate::chords::{Chord, ChordQuality};
use crate::error::TheoryError;
use crate::pitch::{Interval, Pitch};
use crate::voicing::{
    analyze_voice_leading, LowIntervalProfile, VoiceLeadingReport, Voicing,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum VoicingStyle {
    Close,
    #[default]
    Drop2,
    Drop3,
    /// Bill Evans 4-note rootless voicing (Type A/B chosen smoothly by DP).
    Rootless,
    /// Bass root + 3rd/7th guide tones + 1 upper color tone.
    Shell37PlusBass,
    /// Modal quartal voicings favoring stacked 4ths.
    Quartal,
    /// Classical 4-part SATB enforcing parallel-5th and parallel-8ve avoidance.
    SatbClassical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceLeadConfig {
    pub style: VoicingStyle,
    pub low_limit: Pitch,
    pub high_limit: Pitch,
    pub avoid_minor_ninths: bool,
    pub avoid_parallel_fifths_octaves: bool,
    pub low_interval_profile: LowIntervalProfile,
    pub prefer_contrary_weight: f64,
}

impl Default for VoiceLeadConfig {
    fn default() -> Self {
        Self {
            style: VoicingStyle::Drop2,
            low_limit: "E2".parse().unwrap(),
            high_limit: "C5".parse().unwrap(),
            avoid_minor_ninths: true,
            avoid_parallel_fifths_octaves: false,
            low_interval_profile: LowIntervalProfile::JazzPiano,
            prefer_contrary_weight: 1.5,
        }
    }
}

impl VoiceLeadConfig {
    pub fn satb() -> Self {
        Self {
            style: VoicingStyle::SatbClassical,
            low_limit: "E2".parse().unwrap(),
            high_limit: "G5".parse().unwrap(),
            avoid_minor_ninths: true,
            avoid_parallel_fifths_octaves: true,
            low_interval_profile: LowIntervalProfile::None,
            prefer_contrary_weight: 2.5,
        }
    }

    pub fn rootless() -> Self {
        Self {
            style: VoicingStyle::Rootless,
            low_limit: "C3".parse().unwrap(),
            high_limit: "G5".parse().unwrap(),
            avoid_minor_ninths: true,
            avoid_parallel_fifths_octaves: false,
            low_interval_profile: LowIntervalProfile::JazzPiano,
            prefer_contrary_weight: 1.2,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoicedProgression {
    pub chords: Vec<Chord>,
    pub voicings: Vec<Voicing>,
    pub transitions: Vec<VoiceLeadingReport>,
    pub total_l1_semitones: u32,
    pub total_contrary_pairs: usize,
    pub total_parallel_fifths_octaves: usize,
}

/// Solve globally smooth voice leading across an arbitrary chord progression using Viterbi DP.
pub fn voice_lead_progression(
    chords: &[Chord],
    cfg: &VoiceLeadConfig,
) -> Result<VoicedProgression, TheoryError> {
    if chords.is_empty() {
        return Err(TheoryError::InvalidVoicing("empty chord progression".into()));
    }

    let mut per_step: Vec<Vec<Voicing>> = Vec::with_capacity(chords.len());
    for chord in chords {
        let mut cands = generate_candidates(chord, cfg);
        if cands.is_empty() {
            // Guaranteed fallback so solver never fails on extreme range limits
            cands.push(Voicing::from_chord(chord, 3)?);
        }
        per_step.push(cands);
    }

    let n = chords.len();
    let center_semi = (cfg.low_limit.semitones() + cfg.high_limit.semitones()) as f64 / 2.0;

    let unary = |v: &Voicing| -> f64 {
        let mut c = 0.0;
        let mean = v.pitches().iter().map(|p| p.semitones() as f64).sum::<f64>()
            / v.len() as f64;
        c += (mean - center_semi).abs() * 0.25;
        if cfg.avoid_minor_ninths {
            c += (v.minor_ninth_rubs().len() as f64) * 25.0;
        }
        c += (v.low_interval_violations(cfg.low_interval_profile).len() as f64) * 10.0;
        c
    };

    let mut dp: Vec<Vec<f64>> = vec![Vec::new(); n];
    let mut back: Vec<Vec<usize>> = vec![Vec::new(); n];
    dp[0] = per_step[0].iter().map(unary).collect();
    back[0] = vec![0; per_step[0].len()];

    let penalize_p58 =
        cfg.avoid_parallel_fifths_octaves || cfg.style == VoicingStyle::SatbClassical;

    for t in 1..n {
        let m = per_step[t].len();
        dp[t] = vec![f64::INFINITY; m];
        back[t] = vec![0; m];
        for j in 0..m {
            let u = unary(&per_step[t][j]);
            for i in 0..per_step[t - 1].len() {
                let vl = analyze_voice_leading(&per_step[t - 1][i], &per_step[t][j]);
                let mut trans = vl.l1_semitones as f64
                    + (vl.max_leap as f64) * 0.8
                    - (vl.contrary_pairs as f64) * cfg.prefer_contrary_weight
                    - (vl.common_tones as f64) * 0.6;
                if penalize_p58 {
                    trans += ((vl.parallel_fifths + vl.parallel_octaves) as f64) * 40.0;
                }
                let total = dp[t - 1][i] + u + trans;
                if total < dp[t][j] {
                    dp[t][j] = total;
                    back[t][j] = i;
                }
            }
        }
    }

    let mut idx = vec![0usize; n];
    let mut best_last = 0usize;
    let mut best_val = f64::INFINITY;
    for (j, &val) in dp[n - 1].iter().enumerate() {
        if val < best_val {
            best_val = val;
            best_last = j;
        }
    }
    idx[n - 1] = best_last;
    for t in (1..n).rev() {
        idx[t - 1] = back[t][idx[t]];
    }

    let voicings: Vec<Voicing> = (0..n).map(|t| per_step[t][idx[t]].clone()).collect();
    let mut transitions = Vec::with_capacity(n.saturating_sub(1));
    let mut total_l1 = 0u32;
    let mut total_contrary = 0usize;
    let mut total_p58 = 0usize;

    for w in voicings.windows(2) {
        let r = analyze_voice_leading(&w[0], &w[1]);
        total_l1 += r.l1_semitones;
        total_contrary += r.contrary_pairs;
        total_p58 += r.parallel_fifths + r.parallel_octaves;
        transitions.push(r);
    }

    Ok(VoicedProgression {
        chords: chords.to_vec(),
        voicings,
        transitions,
        total_l1_semitones: total_l1,
        total_contrary_pairs: total_contrary,
        total_parallel_fifths_octaves: total_p58,
    })
}

fn generate_candidates(chord: &Chord, cfg: &VoiceLeadConfig) -> Vec<Voicing> {
    let target_pcs = select_style_pcs(chord, cfg.style);
    if target_pcs.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();

    match cfg.style {
        VoicingStyle::Shell37PlusBass | VoicingStyle::SatbClassical => {
            // Bass plays root (or slash bass); upper 3 voices voice-lead freely across inversions
            let bass_spc = chord.bass.unwrap_or(chord.root);
            let upper_pcs: Vec<_> = if cfg.style == VoicingStyle::SatbClassical {
                // Ensure 3 upper voices (double root or fifth on triads)
                let mut u: Vec<_> = target_pcs.into_iter().take(4).collect();
                while u.len() < 3 {
                    u.push(chord.root);
                }
                u.into_iter().take(3).collect()
            } else {
                target_pcs
                    .into_iter()
                    .filter(|p| !p.is_enharmonic(bass_spc))
                    .take(3)
                    .collect()
            };

            for bass_oct in 2..=3i16 {
                let bass = bass_spc.in_octave(bass_oct);
                if bass < cfg.low_limit || bass > cfg.high_limit {
                    continue;
                }
                if upper_pcs.is_empty() {
                    continue;
                }
                if let Ok(base_upper) = Voicing::new(
                    upper_pcs
                        .iter()
                        .enumerate()
                        .map(|(k, spc)| spc.in_octave(3 + (k / 3) as i16))
                        .collect(),
                ) {
                    let closed = base_upper.close();
                    for inv in -3..=5 {
                        let iv = closed.invert(inv);
                        if iv.bottom().semitones() > bass.semitones()
                            && iv.top() <= cfg.high_limit
                            && iv.span_semitones() <= 16
                        {
                            let mut all = vec![bass];
                            all.extend_from_slice(iv.pitches());
                            if let Ok(v) = Voicing::new(all) {
                                if !out.contains(&v) {
                                    out.push(v);
                                }
                            }
                        }
                    }
                }
            }
        }
        VoicingStyle::Quartal => {
            // Build 4-note voicings stacked in 4ths/5ths from target_pcs
            let low_oct = cfg.low_limit.octave();
            let high_oct = cfg.high_limit.octave();
            for oct in low_oct..=high_oct {
                for &start_spc in &target_pcs {
                    let start = start_spc.in_octave(oct);
                    if start < cfg.low_limit {
                        continue;
                    }
                    let mut stack = vec![start];
                    let mut used_chromas = vec![start.chroma()];
                    while stack.len() < target_pcs.len().min(4) {
                        let last = *stack.last().unwrap();
                        let mut best: Option<Pitch> = None;
                        for &step in &[5i16, 6, 4, 3, 7, 2] {
                            let target_semi = last.semitones() + step;
                            if let Some(&spc) = target_pcs
                                .iter()
                                .find(|p| p.chroma() as i16 == target_semi.rem_euclid(12) && !used_chromas.contains(&p.chroma()))
                            {
                                let mut cand = spc.in_octave(last.octave());
                                while cand.semitones() < target_semi {
                                    cand = cand + Interval::P8;
                                }
                                while cand.semitones() > target_semi {
                                    cand = cand - Interval::P8;
                                }
                                if cand <= cfg.high_limit {
                                    best = Some(cand);
                                    break;
                                }
                            }
                        }
                        if let Some(p) = best {
                            used_chromas.push(p.chroma());
                            stack.push(p);
                        } else {
                            break;
                        }
                    }
                    if stack.len() == target_pcs.len().min(4) {
                        if let Ok(v) = Voicing::new(stack) {
                            if !out.contains(&v) {
                                out.push(v);
                            }
                        }
                    }
                }
            }
        }
        _ => {
            // Close, Drop2, Drop3, Rootless: sweep all inversions & octaves in range
            let base_pitches: Vec<Pitch> = target_pcs.iter().map(|spc| spc.in_octave(3)).collect();
            if let Ok(base_v) = Voicing::new(base_pitches) {
                let closed = base_v.close();
                for inv in -6..=10 {
                    let iv = closed.invert(inv);
                    let shaped = match cfg.style {
                        VoicingStyle::Drop2 if iv.len() >= 4 => iv.drop2().unwrap_or(iv),
                        VoicingStyle::Drop3 if iv.len() >= 4 => iv.drop3().unwrap_or(iv),
                        _ => iv,
                    };
                    if shaped.bottom() >= cfg.low_limit
                        && shaped.top() <= cfg.high_limit
                        && !out.contains(&shaped)
                    {
                        out.push(shaped);
                    }
                }
            }
        }
    }

    out
}

fn select_style_pcs(chord: &Chord, style: VoicingStyle) -> Vec<crate::pitch::SpelledPitchClass> {
    let all = chord.pitch_classes();
    match style {
        VoicingStyle::Rootless => {
            // Classic Bill Evans 4-note rootless: guide tones + tensions (9th/13th) + 5th; keep root only on dim7/m7b5
            let mut pool = chord.guide_tones();
            if matches!(chord.quality, ChordQuality::Diminished7 | ChordQuality::HalfDiminished7) {
                for p in &all {
                    if !pool.contains(p) {
                        pool.push(*p);
                    }
                }
            } else {
                for t in chord.tensions() {
                    if !pool.contains(&t) && !t.is_enharmonic(chord.root) {
                        pool.push(t);
                    }
                }
                // Add natural 9th if space remains
                let ninth = chord.root.transpose(Interval::MAJOR_2);
                if pool.len() < 4 && !pool.iter().any(|p| p.is_enharmonic(ninth)) {
                    pool.push(ninth);
                }
                for p in &all {
                    if pool.len() < 4 && !pool.contains(p) && !p.is_enharmonic(chord.root) {
                        pool.push(*p);
                    }
                }
            }
            pool.truncate(4);
            pool
        }
        VoicingStyle::Close | VoicingStyle::Drop2 | VoicingStyle::Drop3 => {
            all.into_iter().take(4).collect()
        }
        _ => all,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smooth_rootless_ii_v_i_voice_leading() {
        let prog: Vec<Chord> = ["Dm9", "G13", "Cmaj9"]
            .iter()
            .map(|s| s.parse().unwrap())
            .collect();
        let res = voice_lead_progression(&prog, &VoiceLeadConfig::rootless()).unwrap();
        assert_eq!(res.voicings.len(), 3);
        assert!(
            res.total_l1_semitones <= 10,
            "expected ultra-smooth rootless ii-V-I (<=10 semitones total L1), got {}",
            res.total_l1_semitones
        );
    }

    #[test]
    fn satb_avoids_parallel_fifths_and_octaves() {
        let prog: Vec<Chord> = ["C", "F", "G", "C"]
            .iter()
            .map(|s| s.parse().unwrap())
            .collect();
        let res = voice_lead_progression(&prog, &VoiceLeadConfig::satb()).unwrap();
        assert_eq!(res.total_parallel_fifths_octaves, 0);
    }
}
