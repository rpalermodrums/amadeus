//! Multi-style Viterbi DP chord-progression voice-leading solver (Jazz & Classical SATB).

use serde::{Deserialize, Serialize};

use crate::chords::{Chord, ChordQuality};
use crate::error::TheoryError;
use crate::keys::Key;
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

// ============================================================================
// Fux 1st & 2nd Species Counterpoint Solver (Exact Constrained Viterbi DP)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpeciesKind {
    /// 1:1 Note-against-note (whole notes against whole notes)
    First,
    /// 2:1 Two half-notes against each cantus firmus whole note (with stepwise passing tones!)
    Second,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CounterpointPosition {
    Above,
    Below,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CounterpointStep {
    pub bar_index: usize,
    pub cantus: String,
    /// 1 pitch for 1st Species; 2 pitches `[downbeat, weak_beat]` for 2nd Species.
    pub counterpoint: Vec<String>,
    pub harmonic_intervals: Vec<String>,
    pub motion_from_prev: String,
    pub weak_beat_role: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CounterpointSolution {
    pub key: String,
    pub species: SpeciesKind,
    pub position: CounterpointPosition,
    pub steps: Vec<CounterpointStep>,
    pub contrary_count: usize,
    pub oblique_count: usize,
    pub similar_count: usize,
    pub parallel_5ths_8ves: usize,
    pub rule_summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CantusFirmusPreset {
    pub id: String,
    pub title: String,
    pub key: String,
    pub notes: Vec<String>,
}

/// Classic Gradus ad Parnassum (Fux) & Baroque cantus firmi ready for instant solving.
pub fn builtin_cantus_firmi() -> Vec<CantusFirmusPreset> {
    vec![
        CantusFirmusPreset {
            id: "fux-d-dorian".into(),
            title: "Fux Gradus — D Dorian Cantus Firmus".into(),
            key: "D dorian".into(),
            notes: ["D4", "F4", "E4", "D4", "G4", "F4", "A4", "G4", "F4", "E4", "D4"]
                .into_iter()
                .map(String::from)
                .collect(),
        },
        CantusFirmusPreset {
            id: "fux-c-major".into(),
            title: "Classical C Major Cantus Firmus".into(),
            key: "C major".into(),
            notes: ["C4", "E4", "F4", "G4", "E4", "A4", "G4", "F4", "E4", "D4", "C4"]
                .into_iter()
                .map(String::from)
                .collect(),
        },
        CantusFirmusPreset {
            id: "fux-a-minor".into(),
            title: "Lyrical A Minor Cantus Firmus".into(),
            key: "A minor".into(),
            notes: ["A3", "C4", "B3", "A3", "E4", "D4", "C4", "B3", "A3"]
                .into_iter()
                .map(String::from)
                .collect(),
        },
        CantusFirmusPreset {
            id: "fux-f-lydian".into(),
            title: "F Major Singing Cantus Firmus".into(),
            key: "F major".into(),
            notes: ["F4", "G4", "A4", "F4", "D4", "E4", "F4", "C5", "A4", "G4", "F4"]
                .into_iter()
                .map(String::from)
                .collect(),
        },
    ]
}

fn diatonic_pool_for_key(key: &Key, low_semi: i16, high_semi: i16) -> Vec<Pitch> {
    let sc = key.scale();
    let pcs = sc.pitch_classes();
    let mut out = Vec::new();
    for oct in 1..=7_i16 {
        for &spc in &pcs {
            let p = spc.in_octave(oct);
            let s = p.semitones();
            if s >= low_semi && s <= high_semi {
                out.push(p);
            }
        }
    }
    out.sort();
    out.dedup_by(|a, b| a.semitones() == b.semitones());
    out
}

fn harmonic_interval_name(semi_abs: i16) -> &'static str {
    match semi_abs {
        0 => "P1",
        1 => "m2",
        2 => "M2",
        3 => "m3",
        4 => "M3",
        5 => "P4",
        6 => "TT",
        7 => "P5",
        8 => "m6",
        9 => "M6",
        10 => "m7",
        11 => "M7",
        12 => "P8",
        15 => "m10",
        16 => "M10",
        19 => "P12",
        20 => "m13",
        21 => "M13",
        24 => "P15",
        _ => match semi_abs % 12 {
            0 => "P8+",
            3 => "m10+",
            4 => "M10+",
            7 => "P12+",
            8 => "m13+",
            9 => "M13+",
            _ => "Diss",
        },
    }
}

fn is_consonant_semi(semi_abs: i16) -> bool {
    matches!(semi_abs % 12, 0 | 3 | 4 | 7 | 8 | 9) && semi_abs <= 21
}

fn is_perfect_consonance(semi_abs: i16) -> bool {
    matches!(semi_abs % 12, 0 | 7)
}

/// Solve Fux 1st or 2nd Species Counterpoint above or below any cantus firmus using exact Viterbi DP.
pub fn solve_species_counterpoint(
    cantus: &[Pitch],
    key: &Key,
    species: SpeciesKind,
    position: CounterpointPosition,
) -> Result<CounterpointSolution, TheoryError> {
    if cantus.len() < 3 {
        return Err(TheoryError::InvalidVoicing(
            "cantus firmus needs at least 3 notes".into(),
        ));
    }

    let cf_min = cantus.iter().map(|p| p.semitones()).min().unwrap();
    let cf_max = cantus.iter().map(|p| p.semitones()).max().unwrap();
    let (low_lim, high_lim) = match position {
        CounterpointPosition::Above => (cf_min, cf_max + 19),
        CounterpointPosition::Below => (cf_min - 19, cf_max),
    };
    let mut pool = diatonic_pool_for_key(key, low_lim, high_lim);
    // Include raised leading tone for authentic minor/Dorian penultimate cadences!
    let leading_spc = key.tonic.transpose(-Interval::MINOR_2);
    for oct in 2..=6_i16 {
        let lp = leading_spc.in_octave(oct);
        if lp.semitones() >= low_lim
            && lp.semitones() <= high_lim
            && !pool.iter().any(|x| x.semitones() == lp.semitones())
        {
            pool.push(lp);
        }
    }
    pool.sort();

    let n = cantus.len();
    let mut per_bar: Vec<Vec<Pitch>> = Vec::with_capacity(n);
    for (i, &cf) in cantus.iter().enumerate() {
        let is_first = i == 0;
        let is_last = i + 1 == n;
        let is_penult = i + 2 == n;
        let mut cands = Vec::new();

        for &p in &pool {
            let diff = match position {
                CounterpointPosition::Above => p.semitones() - cf.semitones(),
                CounterpointPosition::Below => cf.semitones() - p.semitones(),
            };
            if diff < 0 || diff > 19 {
                continue; // forbid voice crossing & excessive >12th spacing
            }
            // Only allow raised leading tone on penultimate bar!
            let in_key = key.scale().pitch_classes().iter().any(|s| s.chroma() == p.chroma());
            if !in_key && !is_penult {
                continue;
            }
            let ok = if is_first {
                match position {
                    CounterpointPosition::Above => matches!(diff, 0 | 7 | 12),
                    CounterpointPosition::Below => matches!(diff, 0 | 12),
                }
            } else if is_last {
                matches!(diff, 0 | 12)
            } else if is_penult {
                // Classic Fux cadence: M6 -> P8 (above) or m3 -> P1/P8 (below)
                match position {
                    CounterpointPosition::Above => matches!(diff, 8 | 9 | 3 | 4),
                    CounterpointPosition::Below => matches!(diff, 3 | 4 | 8 | 9),
                }
            } else {
                // Avoid unison in interior bars
                diff > 0 && is_consonant_semi(diff)
            };
            if ok {
                cands.push(p);
            }
        }
        if cands.is_empty() {
            // Graceful fallback to any consonant pitch in range
            for &p in &pool {
                let diff = (p.semitones() - cf.semitones()).abs();
                if is_consonant_semi(diff) {
                    cands.push(p);
                }
            }
        }
        per_bar.push(cands);
    }

    // Viterbi DP across downbeat skeleton
    let mut dp: Vec<Vec<f64>> = Vec::with_capacity(n);
    let mut back: Vec<Vec<usize>> = Vec::with_capacity(n);

    dp.push(
        per_bar[0]
            .iter()
            .map(|&p| {
                let d = (p.semitones() - cantus[0].semitones()).abs();
                if d == 12 { 0.0 } else if d == 7 { 0.8 } else { 1.4 }
            })
            .collect(),
    );
    back.push(vec![0; per_bar[0].len()]);

    for i in 1..n {
        let cf_prev = cantus[i - 1].semitones();
        let cf_cur = cantus[i].semitones();
        let d_cf = cf_cur - cf_prev;
        let is_penult = i + 2 == n;

        let mut costs = vec![f64::INFINITY; per_bar[i].len()];
        let mut prevs = vec![0usize; per_bar[i].len()];

        for (ci, &cp_cur) in per_bar[i].iter().enumerate() {
            let harm_cur = (cp_cur.semitones() - cf_cur).abs();
            // Imperfect consonances (3rds/6ths) are the lifeblood of Fux counterpoint!
            let mut node_cost = if i + 1 < n && is_perfect_consonance(harm_cur) {
                2.8
            } else {
                0.0
            };
            // Strongly prefer raised leading tone (M6 above / m3 below) on penultimate bar!
            if is_penult && cp_cur.chroma() == leading_spc.chroma() {
                node_cost -= 2.5;
            }

            for (pi, &cp_prev) in per_bar[i - 1].iter().enumerate() {
                let prev_cost = dp[i - 1][pi];
                if !prev_cost.is_finite() {
                    continue;
                }
                let d_cp = cp_cur.semitones() - cp_prev.semitones();
                let mel_abs = d_cp.abs();
                let harm_prev = (cp_prev.semitones() - cf_prev).abs();

                let mut edge = 0.0;
                // Strict ban on parallel 5ths / 8ves & forbidden dissonant leaps (TT, 7ths, >P8)
                let same_dir = d_cf != 0 && d_cp != 0 && d_cf.signum() == d_cp.signum();
                let parallel_perf = same_dir
                    && is_perfect_consonance(harm_prev)
                    && is_perfect_consonance(harm_cur)
                    && (harm_prev % 12 == harm_cur % 12);
                if parallel_perf {
                    edge += 200.0;
                }
                // Hidden / direct perfect consonance approached by similar leap
                if same_dir && is_perfect_consonance(harm_cur) && mel_abs > 2 {
                    edge += 45.0;
                }
                // Forbidden melodic leaps (tritone = 6, 7ths = 10/11, > octave)
                if matches!(mel_abs, 6 | 10 | 11) || mel_abs > 12 {
                    edge += 90.0;
                }
                // Discourage static repeated notes in 1st species
                if mel_abs == 0 {
                    edge += 8.0;
                } else if mel_abs <= 2 {
                    edge += 0.2; // stepwise singing gold!
                } else if mel_abs <= 5 {
                    edge += 2.2;
                } else {
                    edge += 5.5;
                }

                // Reward contrary motion!
                if d_cf != 0 && d_cp != 0 && d_cf.signum() != d_cp.signum() {
                    edge -= 2.4;
                } else if same_dir {
                    edge += 1.6;
                }

                let cand = prev_cost + node_cost + edge;
                if cand < costs[ci] {
                    costs[ci] = cand;
                    prevs[ci] = pi;
                }
            }
        }
        dp.push(costs);
        back.push(prevs);
    }

    let mut chosen_idx = vec![0usize; n];
    let mut best_last = 0usize;
    let mut best_val = f64::INFINITY;
    for (i, &v) in dp[n - 1].iter().enumerate() {
        if v < best_val {
            best_val = v;
            best_last = i;
        }
    }
    chosen_idx[n - 1] = best_last;
    for i in (1..n).rev() {
        chosen_idx[i - 1] = back[i][chosen_idx[i]];
    }
    let skeleton: Vec<Pitch> = (0..n).map(|i| per_bar[i][chosen_idx[i]]).collect();

    // Build step-by-step report (adding 2nd-species passing/consonant weak beats when requested!)
    let mut steps = Vec::with_capacity(n);
    let mut contrary_count = 0usize;
    let mut oblique_count = 0usize;
    let mut similar_count = 0usize;
    let mut parallel_5ths_8ves = 0usize;

    for i in 0..n {
        let cf = cantus[i];
        let cp = skeleton[i];
        let harm1 = (cp.semitones() - cf.semitones()).abs();
        let motion = if i == 0 {
            "Start".to_string()
        } else {
            let d_cf = cf.semitones() - cantus[i - 1].semitones();
            let d_cp = cp.semitones() - skeleton[i - 1].semitones();
            let hp = (skeleton[i - 1].semitones() - cantus[i - 1].semitones()).abs();
            if d_cf == 0 || d_cp == 0 {
                oblique_count += 1;
                "Oblique".into()
            } else if d_cf.signum() != d_cp.signum() {
                contrary_count += 1;
                "Contrary".into()
            } else {
                similar_count += 1;
                if is_perfect_consonance(hp) && is_perfect_consonance(harm1) && (hp % 12 == harm1 % 12) {
                    parallel_5ths_8ves += 1;
                    "Parallel(!)".into()
                } else {
                    "Similar".into()
                }
            }
        };

        let mut cp_notes = vec![cp.to_string()];
        let mut h_ivs = vec![harmonic_interval_name(harm1).to_string()];
        let mut weak_role = None;

        if species == SpeciesKind::Second && i + 1 < n {
            let next_cp = skeleton[i + 1];
            let gap = next_cp.semitones() - cp.semitones();
            // 1. If a 3rd apart (`±3` or `±4`), insert the exact diatonic passing tone!
            let passing = if matches!(gap.abs(), 3 | 4) {
                let lo = cp.semitones().min(next_cp.semitones());
                let hi = cp.semitones().max(next_cp.semitones());
                pool.iter()
                    .copied()
                    .find(|p| p.semitones() > lo && p.semitones() < hi && key.scale().pitch_classes().iter().any(|s| s.chroma() == p.chroma()))
            } else {
                None
            };
            let (weak_p, role_lbl) = if let Some(pt) = passing {
                (pt, "Passing Tone (Stepwise)")
            } else {
                // Otherwise choose a smooth consonant leap/skip on the weak beat that avoids crossing!
                let target_mid = (cp.semitones() + next_cp.semitones()) / 2;
                let best_cons = pool
                    .iter()
                    .copied()
                    .filter(|&p| {
                        let d = match position {
                            CounterpointPosition::Above => p.semitones() - cf.semitones(),
                            CounterpointPosition::Below => cf.semitones() - p.semitones(),
                        };
                        d > 0
                            && is_consonant_semi(d)
                            && p.semitones() != cp.semitones()
                            && p.semitones() != next_cp.semitones()
                            && (p.semitones() - cp.semitones()).abs() <= 7
                            && key.scale().pitch_classes().iter().any(|s| s.chroma() == p.chroma())
                    })
                    .min_by_key(|p| (p.semitones() - target_mid).abs())
                    .unwrap_or(cp);
                (best_cons, "Consonant Skip")
            };
            let harm2 = (weak_p.semitones() - cf.semitones()).abs();
            cp_notes.push(weak_p.to_string());
            h_ivs.push(harmonic_interval_name(harm2).to_string());
            weak_role = Some(role_lbl.to_string());
        }

        steps.push(CounterpointStep {
            bar_index: i,
            cantus: cf.to_string(),
            counterpoint: cp_notes,
            harmonic_intervals: h_ivs,
            motion_from_prev: motion,
            weak_beat_role: weak_role,
        });
    }

    let rule_summary = format!(
        "{:?} Species ({:?}) in {} · {} contrary, {} oblique, {} similar · {} parallel 5ths/8ves",
        species, position, key, contrary_count, oblique_count, similar_count, parallel_5ths_8ves
    );

    Ok(CounterpointSolution {
        key: key.to_string(),
        species,
        position,
        steps,
        contrary_count,
        oblique_count,
        similar_count,
        parallel_5ths_8ves,
        rule_summary,
    })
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

    #[test]
    fn fux_first_and_second_species_counterpoint_solver() {
        let presets = builtin_cantus_firmi();
        let cf: Vec<Pitch> = presets[0].notes.iter().map(|s| s.parse().unwrap()).collect();
        let key: Key = presets[0].key.parse().unwrap();

        let sol1 = solve_species_counterpoint(&cf, &key, SpeciesKind::First, CounterpointPosition::Above).unwrap();
        assert_eq!(sol1.steps.len(), cf.len());
        assert_eq!(sol1.parallel_5ths_8ves, 0, "Fux 1st species must have 0 parallel 5ths/8ves");
        assert!(sol1.contrary_count >= 4, "must favor contrary motion, got {}", sol1.contrary_count);

        let sol2 = solve_species_counterpoint(&cf, &key, SpeciesKind::Second, CounterpointPosition::Above).unwrap();
        assert_eq!(sol2.parallel_5ths_8ves, 0, "Fux 2nd species must have 0 parallel 5ths/8ves");
        assert_eq!(sol2.steps[0].counterpoint.len(), 2, "2nd species emits 2 half-notes per interior bar");
    }
}
