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
    /// 4:1 Four quarter-notes against each cantus firmus whole note (passing/neighbor tones & nota cambiata)
    Third,
    /// 4th Species syncopated counterpoint with prepared suspensions (`7-6`, `4-3`, `9-8` above; `2-3` below)
    Fourth,
    /// 5th Species Florid counterpoint combining 1st–4th species with suspensions and rhythmic variety
    Fifth,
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
    /// Counterpoint pitches in this bar (`1` for 1st, `2` for 2nd/4th, `4` for 3rd, `1..=4` for 5th Florid).
    pub counterpoint: Vec<String>,
    /// Beat duration of each counterpoint note in this bar (sums to `4.0` beats in 4/4).
    #[serde(default)]
    pub durations_beats: Vec<f64>,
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

/// Solve Fux 1st, 2nd, or 4th Species Counterpoint above or below any cantus firmus using exact Viterbi DP.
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

    if species == SpeciesKind::Fourth {
        return solve_fourth_species(cantus, key, position);
    }
    if species == SpeciesKind::Fifth {
        return solve_fifth_species(cantus, key, position);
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
    let oct_lo = low_lim.div_euclid(12) - 2;
    let oct_hi = high_lim.div_euclid(12);
    for oct in oct_lo..=oct_hi {
        let lp = leading_spc.in_octave(oct);
        if lp.semitones() >= low_lim
            && lp.semitones() <= high_lim
            && !pool.iter().any(|x| x.semitones() == lp.semitones())
        {
            pool.push(lp);
        }
    }
    pool.sort();

    let scale_pcs = key.scale().pitch_classes();
    let mut scale_chroma_mask: u16 = 0;
    for s in &scale_pcs {
        scale_chroma_mask |= 1u16 << s.chroma();
    }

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
            if !(0..=19).contains(&diff) {
                continue; // forbid voice crossing & excessive >12th spacing
            }
            // Only allow raised leading tone on penultimate bar!
            let in_key = (scale_chroma_mask & (1u16 << p.chroma())) != 0;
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
        let mut durations_beats = vec![4.0_f64];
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
                    .find(|p| p.semitones() > lo && p.semitones() < hi && (scale_chroma_mask & (1u16 << p.chroma())) != 0)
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
                            && (scale_chroma_mask & (1u16 << p.chroma())) != 0
                    })
                    .min_by_key(|p| (p.semitones() - target_mid).abs())
                    .unwrap_or(cp);
                (best_cons, "Consonant Skip")
            };
            let harm2 = (weak_p.semitones() - cf.semitones()).abs();
            cp_notes.push(weak_p.to_string());
            durations_beats = vec![2.0, 2.0];
            h_ivs.push(harmonic_interval_name(harm2).to_string());
            weak_role = Some(role_lbl.to_string());
        } else if species == SpeciesKind::Third && i + 1 < n {
            let next_cp = skeleton[i + 1];
            let allow_lt = i + 2 == n;
            let (q2, q3, q4, role_lbl) = solve_third_species_bar(
                cp,
                next_cp,
                cf,
                position,
                &pool,
                scale_chroma_mask,
                allow_lt,
            );
            cp_notes = vec![
                cp.to_string(),
                q2.to_string(),
                q3.to_string(),
                q4.to_string(),
            ];
            durations_beats = vec![1.0, 1.0, 1.0, 1.0];
            h_ivs = vec![
                harmonic_interval_name((cp.semitones() - cf.semitones()).abs()).to_string(),
                harmonic_interval_name((q2.semitones() - cf.semitones()).abs()).to_string(),
                harmonic_interval_name((q3.semitones() - cf.semitones()).abs()).to_string(),
                harmonic_interval_name((q4.semitones() - cf.semitones()).abs()).to_string(),
            ];
            weak_role = Some(role_lbl.to_string());
        }

        steps.push(CounterpointStep {
            bar_index: i,
            cantus: cf.to_string(),
            counterpoint: cp_notes,
            durations_beats,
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

/// Fux 4th Species (Syncopation / Suspensions) exact Viterbi DP solver.
///
/// Ties weak-beat consonances across the barline into strong-beat consonances or legal suspensions
/// (`7-6`, `4-3`, `9-8` above; `2-3` below) that resolve downward by diatonic step on the weak beat,
/// falling back cleanly to a consonant break only when the cantus firmus forbids syncopation.
fn solve_fourth_species(
    cantus: &[Pitch],
    key: &Key,
    position: CounterpointPosition,
) -> Result<CounterpointSolution, TheoryError> {
    let cf_min = cantus.iter().map(|p| p.semitones()).min().unwrap();
    let cf_max = cantus.iter().map(|p| p.semitones()).max().unwrap();
    let (low_lim, high_lim) = match position {
        CounterpointPosition::Above => (cf_min, cf_max + 19),
        CounterpointPosition::Below => (cf_min - 19, cf_max),
    };
    let mut pool = diatonic_pool_for_key(key, low_lim, high_lim);
    let leading_spc = key.tonic.transpose(-Interval::MINOR_2);
    let oct_lo = low_lim.div_euclid(12) - 2;
    let oct_hi = high_lim.div_euclid(12);
    for oct in oct_lo..=oct_hi {
        let lp = leading_spc.in_octave(oct);
        if lp.semitones() >= low_lim
            && lp.semitones() <= high_lim
            && !pool.iter().any(|x| x.semitones() == lp.semitones())
        {
            pool.push(lp);
        }
    }
    pool.sort();

    let scale_pcs = key.scale().pitch_classes();
    let is_diatonic = |p: Pitch| scale_pcs.iter().any(|s| s.chroma() == p.chroma());

    let signed_diff = |cp: Pitch, cf: Pitch| -> i16 {
        match position {
            CounterpointPosition::Above => cp.semitones() - cf.semitones(),
            CounterpointPosition::Below => cf.semitones() - cp.semitones(),
        }
    };

    // Classify legal Fux 4th-species suspension pair (downbeat -> weak_beat resolution over cf)
    let suspension_label = |d: Pitch, w: Pitch, cf: Pitch| -> Option<&'static str> {
        let step_down = d.semitones() - w.semitones();
        // Suspensions must resolve downward by a diatonic step (1 or 2 semitones)
        if !matches!(step_down, 1 | 2) {
            return None;
        }
        let hd = signed_diff(d, cf);
        let hw = signed_diff(w, cf);
        if hd <= 0 || hw <= 0 || !is_consonant_semi(hw) {
            return None;
        }
        match position {
            CounterpointPosition::Above => {
                let md = hd % 12;
                let mw = hw % 12;
                if matches!(md, 10 | 11) && matches!(mw, 8 | 9) {
                    Some("Suspension 7-6")
                } else if md == 5 && matches!(mw, 3 | 4) {
                    Some("Suspension 4-3")
                } else if hd >= 13 && matches!(md, 1 | 2) && mw == 0 {
                    Some("Suspension 9-8")
                } else {
                    None
                }
            }
            CounterpointPosition::Below => {
                // Below cantus: 2-3 (9-10) suspension (bass steps DOWN, widening 2nd -> 3rd!)
                let md = hd % 12;
                let mw = hw % 12;
                if matches!(md, 1 | 2) && matches!(mw, 3 | 4) {
                    Some("Suspension 2-3")
                } else {
                    None
                }
            }
        }
    };

    #[derive(Clone, Copy)]
    struct BarState {
        down: Pitch,
        weak: Pitch,
        is_suspension: bool,
        role: &'static str,
        unary: f64,
    }

    let n = cantus.len();
    let mut per_bar: Vec<Vec<BarState>> = Vec::with_capacity(n);

    for (i, &cf) in cantus.iter().enumerate() {
        let is_first = i == 0;
        let is_last = i + 1 == n;
        let is_penult = i + 2 == n;
        let mut states = Vec::new();

        if is_first {
            for &p in &pool {
                if !is_diatonic(p) {
                    continue;
                }
                let diff = signed_diff(p, cf);
                let ok = match position {
                    CounterpointPosition::Above => matches!(diff, 0 | 7 | 12),
                    CounterpointPosition::Below => matches!(diff, 0 | 12),
                };
                if ok {
                    let u = if diff == 12 { 0.0 } else if diff == 7 { 0.6 } else { 1.2 };
                    states.push(BarState {
                        down: p,
                        weak: p,
                        is_suspension: false,
                        role: "Syncopation Prep",
                        unary: u,
                    });
                }
            }
        } else if is_last {
            for &p in &pool {
                if !is_diatonic(p) {
                    continue;
                }
                let diff = signed_diff(p, cf);
                if matches!(diff, 0 | 12) {
                    states.push(BarState {
                        down: p,
                        weak: p,
                        is_suspension: false,
                        role: "Final",
                        unary: if diff == 12 { 0.0 } else { 0.8 },
                    });
                }
            }
        } else {
            // Interior bar: collect valid (downbeat, weak_beat) pairs
            for &d in &pool {
                if !is_diatonic(d) {
                    continue;
                }
                let hd = signed_diff(d, cf);
                if hd <= 0 || hd > 19 {
                    continue;
                }
                let d_cons = is_consonant_semi(hd);

                for &w in &pool {
                    if !is_diatonic(w) && !is_penult {
                        continue;
                    }
                    let hw = signed_diff(w, cf);
                    if hw <= 0 || hw > 19 || !is_consonant_semi(hw) {
                        continue;
                    }
                    if is_penult {
                        let cadence_ok = match position {
                            CounterpointPosition::Above => matches!(hw, 8 | 9 | 3 | 4),
                            CounterpointPosition::Below => matches!(hw, 3 | 4 | 8 | 9),
                        };
                        if !cadence_ok {
                            continue;
                        }
                    }

                    if let Some(lbl) = suspension_label(d, w, cf) {
                        let mut u = -12.0; // Strongly reward true Fux suspensions!
                        if lbl == "Suspension 7-6" || lbl == "Suspension 2-3" {
                            u -= 2.5;
                        }
                        if is_penult && w.chroma() == leading_spc.chroma() {
                            u -= 4.0;
                        }
                        states.push(BarState {
                            down: d,
                            weak: w,
                            is_suspension: true,
                            role: lbl,
                            unary: u,
                        });
                    } else if d_cons {
                        let leap = (w.semitones() - d.semitones()).abs();
                        if leap == 0 || matches!(leap, 6 | 10 | 11) || leap > 8 {
                            continue;
                        }
                        let mut u = if is_perfect_consonance(hw) { 2.0 } else { 0.0 };
                        u += (leap as f64) * 0.4;
                        if is_penult && w.chroma() == leading_spc.chroma() {
                            u -= 3.0;
                        }
                        states.push(BarState {
                            down: d,
                            weak: w,
                            is_suspension: false,
                            role: "Consonant Syncopation",
                            unary: u,
                        });
                    }
                }
            }
        }

        if states.is_empty() {
            // Guaranteed consonant fallback
            for &p in &pool {
                let diff = signed_diff(p, cf);
                if diff >= 0 && is_consonant_semi(diff) {
                    states.push(BarState {
                        down: p,
                        weak: p,
                        is_suspension: false,
                        role: "Consonant Break",
                        unary: 10.0,
                    });
                }
            }
        }
        per_bar.push(states);
    }

    let mut dp: Vec<Vec<f64>> = Vec::with_capacity(n);
    let mut back: Vec<Vec<usize>> = Vec::with_capacity(n);
    dp.push(per_bar[0].iter().map(|s| s.unary).collect());
    back.push(vec![0; per_bar[0].len()]);

    for i in 1..n {
        let cf_prev = cantus[i - 1].semitones();
        let cf_cur = cantus[i].semitones();
        let d_cf = cf_cur - cf_prev;
        let is_last = i + 1 == n;

        let mut costs = vec![f64::INFINITY; per_bar[i].len()];
        let mut prevs = vec![0usize; per_bar[i].len()];

        for (ci, &cur) in per_bar[i].iter().enumerate() {
            let harm_w_cur = (cur.weak.semitones() - cf_cur).abs();
            let harm_d_cur = (cur.down.semitones() - cf_cur).abs();

            for (pi, &prev) in per_bar[i - 1].iter().enumerate() {
                let pcost = dp[i - 1][pi];
                if !pcost.is_finite() {
                    continue;
                }

                let mut edge = cur.unary;

                if is_last {
                    // Final bar: resolve from penultimate weak beat by step!
                    let d_final = cur.down.semitones() - prev.weak.semitones();
                    let mel_abs = d_final.abs();
                    if mel_abs > 2 {
                        edge += 30.0 + (mel_abs as f64) * 4.0;
                    } else if mel_abs == 0 {
                        edge += 25.0;
                    }
                    let harm_w_prev = (prev.weak.semitones() - cf_prev).abs();
                    let same_dir = d_cf != 0 && d_final != 0 && d_cf.signum() == d_final.signum();
                    if same_dir
                        && is_perfect_consonance(harm_w_prev)
                        && is_perfect_consonance(harm_d_cur)
                        && (harm_w_prev % 12 == harm_d_cur % 12)
                    {
                        edge += 300.0;
                    }
                    if d_cf != 0 && d_final != 0 && d_cf.signum() != d_final.signum() {
                        edge -= 3.5;
                    }
                } else {
                    let is_tied = cur.down.semitones() == prev.weak.semitones();
                    if cur.is_suspension {
                        // A true suspension MUST be prepared (tied from previous weak beat!)
                        if !is_tied {
                            continue;
                        }
                    } else if !is_tied {
                        // Ligature break: allowed only as fallback with strong penalty
                        let leap = (cur.down.semitones() - prev.weak.semitones()).abs();
                        if matches!(leap, 6 | 10 | 11) || leap > 12 {
                            continue;
                        }
                        edge += 14.0 + (leap as f64) * 1.2;
                    }

                    // Ban parallel 5ths/8ves across weak beats (w_{i-1} -> w_i) — classic Fux rule!
                    let harm_w_prev = (prev.weak.semitones() - cf_prev).abs();
                    let d_w = cur.weak.semitones() - prev.weak.semitones();
                    let same_dir_w = d_cf != 0 && d_w != 0 && d_cf.signum() == d_w.signum();
                    if same_dir_w
                        && is_perfect_consonance(harm_w_prev)
                        && is_perfect_consonance(harm_w_cur)
                        && (harm_w_prev % 12 == harm_w_cur % 12)
                    {
                        edge += 300.0;
                    }
                    // Also ban parallel 5ths/8ves across consecutive downbeats when untied
                    let harm_d_prev = (prev.down.semitones() - cf_prev).abs();
                    let d_d = cur.down.semitones() - prev.down.semitones();
                    let same_dir_d = d_cf != 0 && d_d != 0 && d_cf.signum() == d_d.signum();
                    if same_dir_d
                        && is_perfect_consonance(harm_d_prev)
                        && is_perfect_consonance(harm_d_cur)
                        && (harm_d_prev % 12 == harm_d_cur % 12)
                    {
                        edge += 300.0;
                    }
                    // Avoid repeating identical 9-8 suspension twice in a row (parallel octaves)
                    if cur.role == "Suspension 9-8" && prev.role == "Suspension 9-8" {
                        edge += 250.0;
                    }
                    // Reward contrary motion on weak-beat skeleton
                    if d_cf != 0 && d_w != 0 && d_cf.signum() != d_w.signum() {
                        edge -= 1.8;
                    }
                }

                let total = pcost + edge;
                if total < costs[ci] {
                    costs[ci] = total;
                    prevs[ci] = pi;
                }
            }
        }
        dp.push(costs);
        back.push(prevs);
    }

    let mut chosen = vec![0usize; n];
    let mut best_last = 0usize;
    let mut best_val = f64::INFINITY;
    for (idx, &v) in dp[n - 1].iter().enumerate() {
        if v < best_val {
            best_val = v;
            best_last = idx;
        }
    }
    chosen[n - 1] = best_last;
    for i in (1..n).rev() {
        chosen[i - 1] = back[i][chosen[i]];
    }

    let seq: Vec<BarState> = (0..n).map(|i| per_bar[i][chosen[i]]).collect();
    let mut steps = Vec::with_capacity(n);
    let mut contrary_count = 0usize;
    let mut oblique_count = 0usize;
    let mut similar_count = 0usize;
    let mut parallel_5ths_8ves = 0usize;
    let mut suspension_count = 0usize;

    for i in 0..n {
        let cf = cantus[i];
        let st = seq[i];
        let is_last = i + 1 == n;
        let hd = (st.down.semitones() - cf.semitones()).abs();
        let hw = (st.weak.semitones() - cf.semitones()).abs();

        let motion = if i == 0 {
            "Start".to_string()
        } else {
            let d_cf = cf.semitones() - cantus[i - 1].semitones();
            let d_w = st.weak.semitones() - seq[i - 1].weak.semitones();
            let hp = (seq[i - 1].weak.semitones() - cantus[i - 1].semitones()).abs();
            if d_cf == 0 || d_w == 0 {
                oblique_count += 1;
                "Oblique".into()
            } else if d_cf.signum() != d_w.signum() {
                contrary_count += 1;
                "Contrary".into()
            } else {
                similar_count += 1;
                if is_perfect_consonance(hp) && is_perfect_consonance(hw) && (hp % 12 == hw % 12) {
                    parallel_5ths_8ves += 1;
                    "Parallel(!)".into()
                } else {
                    "Similar".into()
                }
            }
        };

        if st.is_suspension {
            suspension_count += 1;
        }

        let (cp_notes, h_ivs, weak_role) = if is_last {
            (
                vec![st.down.to_string()],
                vec![harmonic_interval_name(hd).to_string()],
                None,
            )
        } else {
            let is_tied = i > 0 && st.down.semitones() == seq[i - 1].weak.semitones();
            let role = if i > 0 && !is_tied && !st.is_suspension {
                "Consonant Break"
            } else {
                st.role
            };
            (
                vec![st.down.to_string(), st.weak.to_string()],
                vec![
                    harmonic_interval_name(hd).to_string(),
                    harmonic_interval_name(hw).to_string(),
                ],
                Some(role.to_string()),
            )
        };

        let durations_beats = if cp_notes.len() == 1 {
            vec![4.0]
        } else {
            vec![2.0, 2.0]
        };

        steps.push(CounterpointStep {
            bar_index: i,
            cantus: cf.to_string(),
            counterpoint: cp_notes,
            durations_beats,
            harmonic_intervals: h_ivs,
            motion_from_prev: motion,
            weak_beat_role: weak_role,
        });
    }

    let rule_summary = format!(
        "Fourth Species ({:?}) in {} · {} suspensions · {} contrary, {} oblique, {} similar · {} parallel 5ths/8ves",
        position, key, suspension_count, contrary_count, oblique_count, similar_count, parallel_5ths_8ves
    );

    Ok(CounterpointSolution {
        key: key.to_string(),
        species: SpeciesKind::Fourth,
        position,
        steps,
        contrary_count,
        oblique_count,
        similar_count,
        parallel_5ths_8ves,
        rule_summary,
    })
}

/// Solve the 3 interior quarter-notes `(q2, q3, q4)` of a Fux 3rd-species 4:1 bar bridging
/// `downbeat` to `next_downbeat` over cantus `cf`.
///
/// Honors stepwise passing tones, neighbor tones, Fux *nota cambiata* (`cons -> step-down -> leap-3rd-down -> step-up`),
/// and smooth stepwise approach into `next_downbeat`.
fn solve_third_species_bar(
    downbeat: Pitch,
    next_downbeat: Pitch,
    cf: Pitch,
    position: CounterpointPosition,
    pool: &[Pitch],
    scale_chroma_mask: u16,
    allow_leading_tone: bool,
) -> (Pitch, Pitch, Pitch, &'static str) {
    // Filter pool to legal diatonic pitches (plus raised leading tone on penultimate bar) that do not cross cf
    let bar_pool: Vec<Pitch> = pool
        .iter()
        .copied()
        .filter(|&p| {
            let in_scale = (scale_chroma_mask & (1u16 << p.chroma())) != 0;
            if !in_scale && !allow_leading_tone {
                return false;
            }
            let diff = match position {
                CounterpointPosition::Above => p.semitones() - cf.semitones(),
                CounterpointPosition::Below => cf.semitones() - p.semitones(),
            };
            (0..=19).contains(&diff)
        })
        .collect();

    let Some(start_idx) = bar_pool.iter().position(|p| p.semitones() == downbeat.semitones()) else {
        return (downbeat, downbeat, downbeat, "Repeated Tone");
    };
    let end_idx = bar_pool
        .iter()
        .position(|p| p.semitones() == next_downbeat.semitones());

    let is_cons = |p: Pitch| -> bool {
        let d = (p.semitones() - cf.semitones()).abs();
        is_consonant_semi(d)
    };

    // 1. Check for exact 4-step diatonic scalar passing run directly into next_downbeat
    if let Some(ei) = end_idx {
        let step_delta = ei as isize - start_idx as isize;
        if step_delta == 4 {
            return (
                bar_pool[start_idx + 1],
                bar_pool[start_idx + 2],
                bar_pool[start_idx + 3],
                "Scalar Passing Run (Asc)",
            );
        } else if step_delta == -4 {
            return (
                bar_pool[start_idx - 1],
                bar_pool[start_idx - 2],
                bar_pool[start_idx - 3],
                "Scalar Passing Run (Desc)",
            );
        }
    }

    // 2. Check for classic Fux Nota Cambiata: [i, i-1, i-3, i-2] when i-3 is consonant and leads smoothly to next_downbeat
    if start_idx >= 3 {
        let q2 = bar_pool[start_idx - 1];
        let q3 = bar_pool[start_idx - 3];
        let q4 = bar_pool[start_idx - 2];
        let to_next = (next_downbeat.semitones() - q4.semitones()).abs();
        if !is_cons(q2) && is_cons(q3) && matches!(to_next, 1..=4) {
            return (q2, q3, q4, "Nota Cambiata");
        }
    }

    // 3. Constrained exact search over local diatonic neighborhood (±5 scale degrees around downbeat)
    let lo_i = start_idx.saturating_sub(5);
    let hi_i = (start_idx + 5).min(bar_pool.len().saturating_sub(1));
    let mut best_cost = f64::INFINITY;
    let mut best_triple: Option<(Pitch, Pitch, Pitch, &'static str)> = None;

    for i2 in lo_i..=hi_i {
        if i2 == start_idx {
            continue;
        }
        let d12 = i2 as isize - start_idx as isize;
        let q2 = bar_pool[i2];
        let c2 = is_cons(q2);
        // Dissonance on beat 2 MUST be approached by diatonic step
        if !c2 && d12.abs() != 1 {
            continue;
        }
        if d12.abs() > 4 {
            continue;
        }

        for i3 in lo_i..=hi_i {
            if i3 == i2 {
                continue;
            }
            let d23 = i3 as isize - i2 as isize;
            let q3 = bar_pool[i3];
            let c3 = is_cons(q3);
            if !c2 && d23.abs() != 1 {
                continue; // beat 2 dissonance must leave by step (passing or neighbor)
            }
            if !(c3 || d12.abs() == 1 && d23 == d12) {
                continue; // beat 3 prefers consonance; allow dissonance only as continuing passing tone
            }
            if d23.abs() > 4 {
                continue;
            }

            for (i4, &q4) in bar_pool.iter().enumerate().take(hi_i + 1).skip(lo_i) {
                if i4 == i3 {
                    continue;
                }
                let d34 = i4 as isize - i3 as isize;
                if q4.semitones() == next_downbeat.semitones() {
                    continue; // avoid flat anticipation repeat across barline
                }
                let c4 = is_cons(q4);
                if !c3 && d34 != d23 {
                    continue;
                }
                let to_next = (next_downbeat.semitones() - q4.semitones()).abs();
                if !c4 && (d34.abs() != 1 || !(1..=2).contains(&to_next)) {
                    continue; // beat 4 dissonance must be a stepwise passing/neighbor tone into next downbeat
                }
                if d34.abs() > 4 {
                    continue;
                }

                // Cost favors smooth stepwise motion, consonant beat 3, stepwise approach into next_downbeat,
                // and avoids two consecutive leaps in the same direction.
                let mut cost = 0.0_f64;
                cost += if d12.abs() == 1 { 0.0 } else { (d12.abs() as f64) * 1.4 };
                cost += if d23.abs() == 1 { 0.0 } else { (d23.abs() as f64) * 1.4 };
                cost += if d34.abs() == 1 { 0.0 } else { (d34.abs() as f64) * 1.4 };
                cost += match to_next {
                    1 | 2 => 0.0,
                    3 | 4 => 1.8,
                    5..=7 => 3.5,
                    _ => 9.0,
                };
                if !c3 {
                    cost += 2.2;
                }
                // Penalize two consecutive leaps in same direction
                if d12.abs() > 1 && d23.abs() > 1 && d12.signum() == d23.signum() {
                    cost += 8.0;
                }
                if d23.abs() > 1 && d34.abs() > 1 && d23.signum() == d34.signum() {
                    cost += 8.0;
                }
                // Reward stepwise passing motion across beat 2 or beat 4
                let role = if !c2 && d12.signum() == d23.signum() {
                    cost -= 0.8;
                    "Passing Quarter Motion"
                } else if !c2 && d12.signum() == -d23.signum() {
                    cost -= 0.4;
                    "Neighbor-Tone Diminution"
                } else if !c4 {
                    cost -= 0.6;
                    "Stepwise Leading Quarter"
                } else {
                    "Consonant Arpeggiation"
                };

                if cost < best_cost {
                    best_cost = cost;
                    best_triple = Some((q2, q3, q4, role));
                }
            }
        }
    }

    best_triple.unwrap_or_else(|| {
        let q2 = bar_pool.get(start_idx + 1).copied().unwrap_or(downbeat);
        let q3 = downbeat;
        let q4 = bar_pool
            .get(start_idx.saturating_sub(1))
            .copied()
            .unwrap_or(downbeat);
        (q2, q3, q4, "Stepwise Turn")
    })
}

/// Fux 5th Species (Florid Counterpoint) solver combining 1st, 2nd, 3rd, and 4th species.
///
/// Anchors on the 4th-species suspension backbone (preserving authentic `7-6`/`4-3`/`9-8`/`2-3`
/// syncopations and zero parallel 5ths/8ves), then enriches non-suspension and resolution bars with
/// 3rd-species quarter-note diminutions, ornamented suspension resolutions (`2 + 1 + 1`), and
/// singing rhythmic variety.
fn solve_fifth_species(
    cantus: &[Pitch],
    key: &Key,
    position: CounterpointPosition,
) -> Result<CounterpointSolution, TheoryError> {
    let base4 = solve_fourth_species(cantus, key, position)?;
    let n = cantus.len();
    let cf_min = cantus.iter().map(|p| p.semitones()).min().unwrap();
    let cf_max = cantus.iter().map(|p| p.semitones()).max().unwrap();
    let (low_lim, high_lim) = match position {
        CounterpointPosition::Above => (cf_min, cf_max + 19),
        CounterpointPosition::Below => (cf_min - 19, cf_max),
    };
    let mut pool = diatonic_pool_for_key(key, low_lim, high_lim);
    let leading_spc = key.tonic.transpose(-Interval::MINOR_2);
    let oct_lo = low_lim.div_euclid(12) - 2;
    let oct_hi = high_lim.div_euclid(12);
    for oct in oct_lo..=oct_hi {
        let lp = leading_spc.in_octave(oct);
        if lp.semitones() >= low_lim
            && lp.semitones() <= high_lim
            && !pool.iter().any(|x| x.semitones() == lp.semitones())
        {
            pool.push(lp);
        }
    }
    pool.sort();
    let scale_pcs = key.scale().pitch_classes();
    let mut scale_chroma_mask: u16 = 0;
    for s in &scale_pcs {
        scale_chroma_mask |= 1u16 << s.chroma();
    }

    let mut steps = Vec::with_capacity(n);
    let mut susp_count = 0usize;
    let mut quarter_bars = 0usize;

    for (i, &cf) in cantus.iter().enumerate() {
        let st = &base4.steps[i];
        let is_last = i + 1 == n;
        let is_penult = i + 2 == n;

        if is_last {
            steps.push(st.clone());
            continue;
        }

        let is_susp = st
            .weak_beat_role
            .as_deref()
            .is_some_and(|r| r.starts_with("Suspension"));
        let next_down: Pitch = base4.steps[i + 1].counterpoint[0]
            .parse()
            .unwrap_or(cf);
        let cur_down: Pitch = st.counterpoint[0].parse().unwrap_or(cf);
        let cur_weak: Pitch = st
            .counterpoint
            .get(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(cur_down);

        if is_susp {
            susp_count += 1;
            // Keep clean suspension on odd bars; ornament resolution with a stepwise passing quarter
            // (`[half, quarter, quarter]`) when bridging cleanly to next_down!
            let gap = next_down.semitones() - cur_weak.semitones();
            let passing = if !is_penult && matches!(gap.abs(), 3 | 4) {
                let lo = cur_weak.semitones().min(next_down.semitones());
                let hi = cur_weak.semitones().max(next_down.semitones());
                pool.iter().copied().find(|p| {
                    p.semitones() > lo
                        && p.semitones() < hi
                        && (scale_chroma_mask & (1u16 << p.chroma())) != 0
                })
            } else {
                None
            };
            if let Some(pt) = passing {
                quarter_bars += 1;
                steps.push(CounterpointStep {
                    bar_index: i,
                    cantus: st.cantus.clone(),
                    counterpoint: vec![cur_down.to_string(), cur_weak.to_string(), pt.to_string()],
                    durations_beats: vec![2.0, 1.0, 1.0],
                    harmonic_intervals: vec![
                        harmonic_interval_name((cur_down.semitones() - cf.semitones()).abs())
                            .to_string(),
                        harmonic_interval_name((cur_weak.semitones() - cf.semitones()).abs())
                            .to_string(),
                        harmonic_interval_name((pt.semitones() - cf.semitones()).abs()).to_string(),
                    ],
                    motion_from_prev: st.motion_from_prev.clone(),
                    weak_beat_role: Some(format!(
                        "Florid {} + Passing Quarter",
                        st.weak_beat_role.as_deref().unwrap_or("Suspension")
                    )),
                });
            } else {
                steps.push(st.clone());
            }
        } else if i > 0 && !is_penult && (i % 2 == 1 || quarter_bars == 0) {
            // Alternate flowing 3rd-species quarter-note diminutions into non-suspension bars
            let (q2, q3, q4, role) = solve_third_species_bar(
                cur_down,
                next_down,
                cf,
                position,
                &pool,
                scale_chroma_mask,
                false,
            );
            quarter_bars += 1;
            steps.push(CounterpointStep {
                bar_index: i,
                cantus: st.cantus.clone(),
                counterpoint: vec![
                    cur_down.to_string(),
                    q2.to_string(),
                    q3.to_string(),
                    q4.to_string(),
                ],
                durations_beats: vec![1.0, 1.0, 1.0, 1.0],
                harmonic_intervals: vec![
                    harmonic_interval_name((cur_down.semitones() - cf.semitones()).abs())
                        .to_string(),
                    harmonic_interval_name((q2.semitones() - cf.semitones()).abs()).to_string(),
                    harmonic_interval_name((q3.semitones() - cf.semitones()).abs()).to_string(),
                    harmonic_interval_name((q4.semitones() - cf.semitones()).abs()).to_string(),
                ],
                motion_from_prev: st.motion_from_prev.clone(),
                weak_beat_role: Some(format!("Florid {role}")),
            });
        } else {
            // Mix 2nd-species half-note motion (or half + 2 quarters on penultimate cadence!)
            let gap = next_down.semitones() - cur_weak.semitones();
            if matches!(gap.abs(), 3 | 4) {
                let lo = cur_weak.semitones().min(next_down.semitones());
                let hi = cur_weak.semitones().max(next_down.semitones());
                if let Some(pt) = pool.iter().copied().find(|p| {
                    p.semitones() > lo
                        && p.semitones() < hi
                        && ((scale_chroma_mask & (1u16 << p.chroma())) != 0 || is_penult)
                }) {
                    quarter_bars += 1;
                    steps.push(CounterpointStep {
                        bar_index: i,
                        cantus: st.cantus.clone(),
                        counterpoint: vec![
                            cur_down.to_string(),
                            cur_weak.to_string(),
                            pt.to_string(),
                        ],
                        durations_beats: vec![2.0, 1.0, 1.0],
                        harmonic_intervals: vec![
                            harmonic_interval_name((cur_down.semitones() - cf.semitones()).abs())
                                .to_string(),
                            harmonic_interval_name((cur_weak.semitones() - cf.semitones()).abs())
                                .to_string(),
                            harmonic_interval_name((pt.semitones() - cf.semitones()).abs())
                                .to_string(),
                        ],
                        motion_from_prev: st.motion_from_prev.clone(),
                        weak_beat_role: Some("Florid Half + Quarter Passing".into()),
                    });
                    continue;
                }
            }
            steps.push(st.clone());
        }
    }

    let rule_summary = format!(
        "Fifth (Florid) Species ({:?}) in {} · {} suspensions, {} quarter-diminution bars · {} contrary, {} oblique, {} similar · {} parallel 5ths/8ves",
        position,
        key,
        susp_count,
        quarter_bars,
        base4.contrary_count,
        base4.oblique_count,
        base4.similar_count,
        base4.parallel_5ths_8ves
    );

    Ok(CounterpointSolution {
        key: key.to_string(),
        species: SpeciesKind::Fifth,
        position,
        steps,
        contrary_count: base4.contrary_count,
        oblique_count: base4.oblique_count,
        similar_count: base4.similar_count,
        parallel_5ths_8ves: base4.parallel_5ths_8ves,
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

        let sol4 = solve_species_counterpoint(&cf, &key, SpeciesKind::Fourth, CounterpointPosition::Above).unwrap();
        assert_eq!(sol4.steps.len(), cf.len());
        assert_eq!(sol4.parallel_5ths_8ves, 0, "Fux 4th species must have 0 parallel 5ths/8ves");
        let susp_count = sol4
            .steps
            .iter()
            .filter(|s| {
                s.weak_beat_role
                    .as_deref()
                    .is_some_and(|r| r.starts_with("Suspension"))
            })
            .count();
        assert!(
            susp_count >= 2,
            "expected >=2 true suspensions in Fux D Dorian 4th species, got {susp_count} ({})",
            sol4.rule_summary
        );

        let sol4_below = solve_species_counterpoint(&cf, &key, SpeciesKind::Fourth, CounterpointPosition::Below).unwrap();
        assert_eq!(sol4_below.parallel_5ths_8ves, 0);

        // 3rd Species (4:1 quarters)
        let sol3 = solve_species_counterpoint(&cf, &key, SpeciesKind::Third, CounterpointPosition::Above).unwrap();
        assert_eq!(sol3.steps.len(), cf.len());
        assert_eq!(sol3.parallel_5ths_8ves, 0, "Fux 3rd species must have 0 parallel 5ths/8ves");
        for step in &sol3.steps[..cf.len() - 1] {
            assert_eq!(step.counterpoint.len(), 4, "3rd species emits 4 quarter notes per interior bar");
            assert_eq!(step.durations_beats, vec![1.0, 1.0, 1.0, 1.0]);
        }
        assert_eq!(sol3.steps.last().unwrap().counterpoint.len(), 1);
        assert_eq!(sol3.steps.last().unwrap().durations_beats, vec![4.0]);

        // 5th Species (Florid counterpoint combining suspensions + rhythmic variety)
        let sol5 = solve_species_counterpoint(&cf, &key, SpeciesKind::Fifth, CounterpointPosition::Above).unwrap();
        assert_eq!(sol5.steps.len(), cf.len());
        assert_eq!(sol5.parallel_5ths_8ves, 0, "Fux 5th species must have 0 parallel 5ths/8ves");
        for step in &sol5.steps {
            let sum: f64 = step.durations_beats.iter().sum();
            assert!((sum - 4.0).abs() < 1e-6, "each bar must sum to 4.0 beats, got {sum}");
        }
        let has_rhythmic_variety = sol5.steps.iter().any(|s| s.counterpoint.len() >= 3)
            && sol5.steps.iter().any(|s| s.counterpoint.len() == 2);
        assert!(has_rhythmic_variety, "5th species must mix half-note suspensions and quarter diminutions");
    }
}
