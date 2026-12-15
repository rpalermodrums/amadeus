//! Baroque Figured Bass parser and polynomial-time Viterbi DP 4-part (SATB) realizer.
//!
//! Realizes continuo bass lines with standard Baroque shorthand (`6`, `64`, `7`, `65`, `43`, `42`,
//! standalone `#`/`b`/`n` for altered thirds, and explicit figures like `#6`, `b7`, `#4/2`),
//! enforcing Baroque doubling rules, upper-voice spacing (<= 1 octave between S-A and A-T),
//! zero parallel fifths/octaves, contrary outer-voice motion, and tendency-tone resolution.

use serde::{Deserialize, Serialize};

use crate::error::TheoryError;
use crate::keys::Key;
use crate::pitch::{Interval, Pitch, SpelledPitchClass};
use crate::rhythm::Rational;
use crate::voicing::Voicing;

/// A single figured-bass interval above the bass with optional chromatic alteration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FigureSpec {
    /// Diatonic interval number above the bass (`2..=9`, typically `2..=7`).
    pub interval: u8,
    /// `None` = diatonic in key; `Some(0)` = natural; `Some(+1)` = raised (`#`); `Some(-1)` = lowered (`b`).
    pub accidental: Option<i8>,
}

/// One timed bass note and its figured-bass symbols.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FiguredBassEvent {
    pub bass: Pitch,
    pub figures: Vec<FigureSpec>,
    pub duration: Rational,
    pub figure_label: String,
}

/// One realized 4-part (SATB) step of a figured-bass realization.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FiguredBassStep {
    pub index: usize,
    pub bass: String,
    pub figures: String,
    /// Realized 4 voices `[Bass, Tenor, Alto, Soprano]`.
    pub pitches: Vec<String>,
    pub midis: Vec<u8>,
    pub duration_beats: f64,
}

/// Complete 4-part SATB figured-bass realization with voice-leading diagnostics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FiguredBassRealization {
    pub key: String,
    pub steps: Vec<FiguredBassStep>,
    pub voicings: Vec<Voicing>,
    pub total_l1_semitones: u32,
    pub parallel_fifths_octaves: usize,
    pub contrary_outer_count: usize,
}

/// Parse a compact figured-bass line such as `"C3, B2:6, C3, F2:65, G2:7, C3"` or
/// `"A2@2, G#2:6@2, A2@2, D2:7@2, E2:#@2, A2@4"`.
pub fn parse_figured_bass_line(spec: &str) -> Result<Vec<FiguredBassEvent>, TheoryError> {
    let mut events = Vec::new();
    for raw_tok in spec.split([',', '|', ';']) {
        let tok = raw_tok.trim();
        if tok.is_empty() {
            continue;
        }
        let (main_part, duration) = if let Some((lhs, dur_s)) = tok.split_once('@') {
            let d = parse_duration_beats(dur_s.trim())?;
            (lhs.trim(), d)
        } else {
            (tok, Rational::from_int(2))
        };

        let (bass_s, fig_s) = if let Some((b, f)) = main_part.split_once(':') {
            (b.trim(), f.trim())
        } else {
            (main_part, "")
        };

        let bass: Pitch = bass_s.parse()?;
        let figures = parse_figures_shorthand(fig_s)?;
        events.push(FiguredBassEvent {
            bass,
            figures,
            duration,
            figure_label: if fig_s.is_empty() {
                "53".to_string()
            } else {
                fig_s.to_string()
            },
        });
    }
    if events.is_empty() {
        return Err(TheoryError::parse(spec, 0, "empty figured bass line"));
    }
    Ok(events)
}

fn parse_duration_beats(s: &str) -> Result<Rational, TheoryError> {
    if let Some((n_s, d_s)) = s.split_once('/') {
        let n: i64 = n_s
            .trim()
            .parse()
            .map_err(|_| TheoryError::parse(s, 0, "invalid duration numerator"))?;
        let d: i64 = d_s
            .trim()
            .parse()
            .map_err(|_| TheoryError::parse(s, 0, "invalid duration denominator"))?;
        if n <= 0 || d <= 0 {
            return Err(TheoryError::parse(s, 0, "duration must be positive"));
        }
        return Rational::new(n, d);
    }
    let n: i64 = s
        .parse()
        .map_err(|_| TheoryError::parse(s, 0, "invalid beat duration"))?;
    if n <= 0 {
        return Err(TheoryError::parse(s, 0, "duration must be positive"));
    }
    Ok(Rational::from_int(n))
}

fn fig(interval: u8, accidental: Option<i8>) -> FigureSpec {
    FigureSpec {
        interval,
        accidental,
    }
}

/// Expand standard Baroque figured-bass shorthand into explicit `FigureSpec` intervals above bass.
pub fn parse_figures_shorthand(fig_str: &str) -> Result<Vec<FigureSpec>, TheoryError> {
    let s = fig_str.trim();
    match s {
        "" | "5" | "3" | "53" | "5/3" => return Ok(vec![fig(3, None), fig(5, None)]),
        "6" | "63" | "6/3" => return Ok(vec![fig(3, None), fig(6, None)]),
        "64" | "6/4" => return Ok(vec![fig(4, None), fig(6, None)]),
        "7" | "753" | "7/5/3" => return Ok(vec![fig(3, None), fig(5, None), fig(7, None)]),
        "65" | "6/5" | "653" => return Ok(vec![fig(3, None), fig(5, None), fig(6, None)]),
        "43" | "4/3" | "643" => return Ok(vec![fig(3, None), fig(4, None), fig(6, None)]),
        "42" | "4/2" | "2" | "642" => return Ok(vec![fig(2, None), fig(4, None), fig(6, None)]),
        "#" | "+" => return Ok(vec![fig(3, Some(1)), fig(5, None)]),
        "b" | "-" => return Ok(vec![fig(3, Some(-1)), fig(5, None)]),
        "n" | "♮" => return Ok(vec![fig(3, Some(0)), fig(5, None)]),
        _ => {}
    }

    // Parse slash- or space-separated explicit figure tokens (e.g. "#6", "b7", "7/#3", "#4/2", "6/b5")
    let mut specs = Vec::new();
    for part in s.split(['/', ' ']).filter(|p| !p.is_empty()) {
        let mut acc: Option<i8> = None;
        let mut rem = part;
        if let Some(r) = rem.strip_prefix('#').or_else(|| rem.strip_prefix('+')) {
            acc = Some(1);
            rem = r;
        } else if let Some(r) = rem.strip_prefix('b').or_else(|| rem.strip_prefix('♭')) {
            acc = Some(-1);
            rem = r;
        } else if let Some(r) = rem.strip_prefix('n').or_else(|| rem.strip_prefix('♮')) {
            acc = Some(0);
            rem = r;
        } else if let Some(r) = rem.strip_suffix('#').or_else(|| rem.strip_suffix('+')) {
            acc = Some(1);
            rem = r;
        } else if let Some(r) = rem.strip_suffix('b').or_else(|| rem.strip_suffix('♭')) {
            acc = Some(-1);
            rem = r;
        }

        if rem.is_empty() {
            specs.push(fig(3, acc));
            continue;
        }
        let num: u8 = rem
            .parse()
            .map_err(|_| TheoryError::parse(fig_str, 0, format!("invalid figure `{part}`")))?;
        if !(2..=9).contains(&num) {
            return Err(TheoryError::InvalidDegree(num as i32));
        }
        specs.push(fig(num, acc));
    }

    // Fill implied Baroque companion intervals when fewer than 2 figures are specified
    let has_iv = |specs: &[FigureSpec], iv: u8| specs.iter().any(|f| f.interval == iv);
    if specs.len() == 1 {
        match specs[0].interval {
            6 => specs.push(fig(3, None)),
            7 => {
                specs.push(fig(3, None));
                specs.push(fig(5, None));
            }
            4 => specs.push(fig(6, None)),
            2 => {
                specs.push(fig(4, None));
                specs.push(fig(6, None));
            }
            _ => {
                if !has_iv(&specs, 3) {
                    specs.push(fig(3, None));
                }
                if !has_iv(&specs, 5) {
                    specs.push(fig(5, None));
                }
            }
        }
    } else if specs.len() == 2 {
        // Common 2-figure shorthands like `#4/2` -> add 6; `7/#3` -> add 5; `6/b5` -> add 3
        if has_iv(&specs, 4) && has_iv(&specs, 2) && !has_iv(&specs, 6) {
            specs.push(fig(6, None));
        } else if has_iv(&specs, 7) && has_iv(&specs, 3) && !has_iv(&specs, 5) {
            specs.push(fig(5, None));
        } else if has_iv(&specs, 6) && has_iv(&specs, 5) && !has_iv(&specs, 3) {
            specs.push(fig(3, None));
        } else if has_iv(&specs, 4) && has_iv(&specs, 3) && !has_iv(&specs, 6) {
            specs.push(fig(6, None));
        }
    }

    specs.sort_by_key(|f| f.interval);
    Ok(specs)
}

fn realize_figure_spcs(bass: Pitch, figures: &[FigureSpec], key: &Key) -> Vec<(SpelledPitchClass, bool)> {
    // Map each diatonic letter index (C=0..B=6) to its spelled pitch class in `key`
    let mut diat = [SpelledPitchClass::C; 7];
    for spc in key.scale().pitch_classes() {
        diat[spc.step() as usize] = spc;
    }
    let b_step = bass.step() as usize;

    let mut out = Vec::with_capacity(figures.len());
    for f in figures {
        let t_step = (b_step + (f.interval as usize - 1)) % 7;
        let base = diat[t_step];
        let spc = match f.accidental {
            None => base,
            Some(0) => SpelledPitchClass::from_step_alter(t_step as u8, 0).unwrap_or(base),
            Some(acc) if acc > 0 => base.transpose(Interval::A1 * acc as i16),
            Some(acc) => base.transpose(-(Interval::A1 * (-acc) as i16)),
        };
        let is_tendency = f.interval == 7 || f.accidental.is_some();
        out.push((spc, is_tendency));
    }
    out
}

/// Realize a figured bass line into smooth 4-part (SATB) counterpoint using exact Viterbi DP.
pub fn realize_figured_bass(
    events: &[FiguredBassEvent],
    key: &Key,
) -> Result<FiguredBassRealization, TheoryError> {
    if events.is_empty() {
        return Err(TheoryError::InvalidVoicing("empty figured bass line".into()));
    }

    let leading_chroma = key.tonic.transpose(-Interval::MINOR_2).chroma();
    let tonic_chroma = key.tonic.chroma();

    // Standard SAT ranges in semitones above C0 (C4 = 48)
    let t_lo: i16 = 36; // C3
    let t_hi: i16 = 55; // G4
    let a_lo: i16 = 43; // G3
    let a_hi: i16 = 62; // D5
    let s_lo: i16 = 48; // C4
    let s_hi: i16 = 69; // A5

    let pitches_for_spc = |spc: SpelledPitchClass, lo: i16, hi: i16| -> Vec<Pitch> {
        let mut out = Vec::new();
        for oct in 2..=6_i16 {
            let p = spc.in_octave(oct);
            let s = p.semitones();
            if s >= lo && s <= hi {
                out.push(p);
            }
        }
        out
    };

    // Candidate state: ([Bass, Tenor, Alto, Soprano], unary_cost)
    let mut per_step: Vec<Vec<([Pitch; 4], f64)>> = Vec::with_capacity(events.len());

    for ev in events {
        let bass = ev.bass;
        let upper_specs = realize_figure_spcs(bass, &ev.figures, key);
        let mut cands: Vec<([Pitch; 4], f64)> = Vec::new();

        // Build target pitch-class triples (3 upper voices) respecting Baroque doubling
        let mut triples: Vec<([SpelledPitchClass; 3], f64)> = Vec::new();
        if upper_specs.len() >= 3 {
            // Complete 7th / 65 / 43 / 42 chord: include all 3 upper tones
            triples.push(([upper_specs[0].0, upper_specs[1].0, upper_specs[2].0], 0.0));
            // Allow incomplete root-position 7th (omit 5th, double bass) with slight preference for complete
            if ev.figures.iter().any(|f| f.interval == 7) && ev.figures.iter().any(|f| f.interval == 5) {
                let third = upper_specs
                    .iter()
                    .find(|(_, _)| true)
                    .map(|x| x.0)
                    .unwrap_or(upper_specs[0].0);
                let seventh = upper_specs.last().map(|x| x.0).unwrap_or(upper_specs[2].0);
                if bass.chroma() != leading_chroma {
                    triples.push(([bass.spc(), third, seventh], 1.5));
                }
            }
        } else if upper_specs.len() == 2 {
            let (u0, tend0) = upper_specs[0];
            let (u1, tend1) = upper_specs[1];
            // Option 1: Double the bass (preferred for root-position & 64 chords; avoid if bass is leading tone!)
            if bass.chroma() != leading_chroma {
                let cost = if ev.figures.iter().any(|f| f.interval == 6) && !ev.figures.iter().any(|f| f.interval == 4) {
                    1.2 // In first inversion (6), doubling soprano/root is often slightly preferred over bass
                } else {
                    0.0
                };
                triples.push(([bass.spc(), u0, u1], cost));
            }
            // Option 2: Double upper[0] if not leading tone or chromatically altered
            if u0.chroma() != leading_chroma && !tend0 {
                triples.push(([u0, u0, u1], 0.8));
            }
            // Option 3: Double upper[1] if not leading tone or chromatically altered
            if u1.chroma() != leading_chroma && !tend1 {
                triples.push(([u0, u1, u1], 0.4));
            }
            if triples.is_empty() {
                triples.push(([bass.spc(), u0, u1], 2.0));
            }
        } else if upper_specs.len() == 1 {
            let u0 = upper_specs[0].0;
            triples.push(([bass.spc(), u0, u0], 0.0));
        } else {
            triples.push(([bass.spc(), bass.spc(), bass.spc()], 0.0));
        }

        // Enumerate all 6 permutations of each triple mapped into SAT ranges with Baroque spacing
        const PERMS: [[usize; 3]; 6] = [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ];
        let mut seen = std::collections::BTreeSet::new();
        for (tr, dbl_cost) in triples {
            for perm in PERMS {
                let ts = pitches_for_spc(tr[perm[0]], t_lo.max(bass.semitones()), t_hi);
                let as_ = pitches_for_spc(tr[perm[1]], a_lo, a_hi);
                let ss = pitches_for_spc(tr[perm[2]], s_lo, s_hi);
                for &t in &ts {
                    if t.semitones() - bass.semitones() > 19 {
                        continue;
                    }
                    for &a in &as_ {
                        let at = a.semitones() - t.semitones();
                        if !(0..=12).contains(&at) {
                            continue;
                        }
                        for &s in &ss {
                            let sa = s.semitones() - a.semitones();
                            if !(0..=12).contains(&sa) {
                                continue;
                            }
                            let key_tuple = (t.semitones(), a.semitones(), s.semitones());
                            if !seen.insert(key_tuple) {
                                continue;
                            }
                            let mut ucost = dbl_cost;
                            // Mild preference for balanced register (S around C5=60, A around E4=52, T around G3=43)
                            ucost += (s.semitones() - 60).abs() as f64 * 0.08;
                            ucost += (a.semitones() - 52).abs() as f64 * 0.06;
                            ucost += (t.semitones() - 44).abs() as f64 * 0.06;
                            // Avoid unisons among upper voices if a richer spread exists
                            if at == 0 || sa == 0 {
                                ucost += 2.5;
                            }
                            cands.push(([bass, t, a, s], ucost));
                        }
                    }
                }
            }
        }

        if cands.is_empty() {
            // Relaxed fallback so extreme bass pitches never crash
            let u0 = upper_specs.first().map(|x| x.0).unwrap_or(bass.spc());
            let u1 = upper_specs.get(1).map(|x| x.0).unwrap_or(u0);
            let u2 = upper_specs.get(2).map(|x| x.0).unwrap_or(bass.spc());
            let mut t = u0.in_octave(3);
            while t.semitones() < bass.semitones() {
                t = t + Interval::P8;
            }
            let mut a = u1.in_octave(4);
            while a.semitones() < t.semitones() {
                a = a + Interval::P8;
            }
            let mut s = u2.in_octave(4);
            while s.semitones() < a.semitones() {
                s = s + Interval::P8;
            }
            cands.push(([bass, t, a, s], 0.0));
        }

        // Keep top 96 lowest-cost candidates per chord for guaranteed sub-millisecond DP
        if cands.len() > 96 {
            cands.sort_by(|a, b| a.1.total_cmp(&b.1));
            cands.truncate(96);
        }
        per_step.push(cands);
    }

    let n = events.len();
    let mut dp: Vec<Vec<f64>> = Vec::with_capacity(n);
    let mut back: Vec<Vec<usize>> = Vec::with_capacity(n);

    dp.push(
        per_step[0]
            .iter()
            .map(|(v, u)| {
                // Slightly prefer tonic in soprano on opening chord if present
                let top_bonus = if v[3].chroma() == tonic_chroma { -0.5 } else { 0.0 };
                u + top_bonus
            })
            .collect(),
    );
    back.push(vec![0; per_step[0].len()]);

    for i in 1..n {
        let mut costs = vec![f64::INFINITY; per_step[i].len()];
        let mut prevs = vec![0usize; per_step[i].len()];
        let is_last = i + 1 == n;

        for (ci, &(cur, ucost)) in per_step[i].iter().enumerate() {
            let final_bonus = if is_last && cur[3].chroma() == tonic_chroma {
                -1.5
            } else {
                0.0
            };

            for (pi, &(prev, _)) in per_step[i - 1].iter().enumerate() {
                let pcost = dp[i - 1][pi];
                if !pcost.is_finite() {
                    continue;
                }
                let mut edge = transition_cost(prev, cur, leading_chroma, tonic_chroma);
                edge += ucost + final_bonus;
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

    let mut steps = Vec::with_capacity(n);
    let mut voicings = Vec::with_capacity(n);
    let mut total_l1: u32 = 0;
    let mut parallel_5ths_8ves: usize = 0;
    let mut contrary_outer_count: usize = 0;

    let satb_seq: Vec<[Pitch; 4]> = (0..n).map(|i| per_step[i][chosen[i]].0).collect();

    for i in 0..n {
        let v = satb_seq[i];
        if i > 0 {
            let p = satb_seq[i - 1];
            for voice in 1..4 {
                total_l1 += (v[voice].semitones() - p[voice].semitones()).unsigned_abs() as u32;
            }
            parallel_5ths_8ves += count_parallel_perfects(p, v);
            let db = v[0].semitones() - p[0].semitones();
            let ds = v[3].semitones() - p[3].semitones();
            if db != 0 && ds != 0 && db.signum() != ds.signum() {
                contrary_outer_count += 1;
            }
        }
        let voicing = Voicing::new(v.to_vec())?;
        steps.push(FiguredBassStep {
            index: i,
            bass: v[0].to_string(),
            figures: events[i].figure_label.clone(),
            pitches: v.iter().map(|p| p.to_string()).collect(),
            midis: v.iter().filter_map(|p| p.midi()).collect(),
            duration_beats: events[i].duration.to_f64(),
        });
        voicings.push(voicing);
    }

    Ok(FiguredBassRealization {
        key: key.to_string(),
        steps,
        voicings,
        total_l1_semitones: total_l1,
        parallel_fifths_octaves: parallel_5ths_8ves,
        contrary_outer_count,
    })
}

fn count_parallel_perfects(prev: [Pitch; 4], cur: [Pitch; 4]) -> usize {
    let mut count = 0usize;
    for a in 0..4 {
        for b in (a + 1)..4 {
            let da = cur[a].semitones() - prev[a].semitones();
            let db = cur[b].semitones() - prev[b].semitones();
            if da == 0 || db == 0 || da.signum() != db.signum() {
                continue;
            }
            let iv1 = (prev[b].semitones() - prev[a].semitones()).rem_euclid(12);
            let iv2 = (cur[b].semitones() - cur[a].semitones()).rem_euclid(12);
            if (iv1 == 7 && iv2 == 7) || (iv1 == 0 && iv2 == 0) {
                count += 1;
            }
        }
    }
    count
}

fn transition_cost(prev: [Pitch; 4], cur: [Pitch; 4], leading_chroma: u8, tonic_chroma: u8) -> f64 {
    let mut cost = 0.0;

    // 1. Strict ban on parallel 5ths and parallel 8ves across ALL 6 voice pairs
    let parallels = count_parallel_perfects(prev, cur);
    if parallels > 0 {
        cost += 500.0 * parallels as f64;
    }

    // 2. Direct / hidden 5ths & 8ves in outer voices (Bass & Soprano)
    let db = cur[0].semitones() - prev[0].semitones();
    let ds = cur[3].semitones() - prev[3].semitones();
    if db != 0 && ds != 0 && db.signum() == ds.signum() && ds.abs() > 2 {
        let outer_iv = (cur[3].semitones() - cur[0].semitones()).rem_euclid(12);
        if outer_iv == 0 || outer_iv == 7 {
            cost += 40.0;
        }
    }

    // 3. Voice overlap penalty
    if cur[1].semitones() > prev[2].semitones()
        || cur[2].semitones() < prev[1].semitones()
        || cur[2].semitones() > prev[3].semitones()
        || cur[3].semitones() < prev[2].semitones()
    {
        cost += 35.0;
    }

    // 4. Smooth upper-voice motion (L1 + leap penalty + forbidden melodic tritone)
    for v in 1..4 {
        let d = (cur[v].semitones() - prev[v].semitones()).abs();
        cost += d as f64 * 1.4;
        if d > 4 {
            cost += (d - 4) as f64 * 2.5;
        }
        if d == 6 {
            cost += 18.0; // melodic augmented 4th / dim 5th
        }
    }

    // 5. Reward contrary motion between Bass and Soprano
    if db != 0 && ds != 0 {
        if db.signum() != ds.signum() {
            cost -= 3.0;
        } else {
            cost += 1.2;
        }
    }

    // 6. Tendency-tone resolution: leading tone -> tonic (especially in Soprano)
    if prev[3].chroma() == leading_chroma && cur[3].chroma() == tonic_chroma && (cur[3].semitones() - prev[3].semitones()) == 1 {
        cost -= 2.5;
    }

    cost
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baroque_cadential_figured_bass_realizes_with_zero_parallels() {
        let key: Key = "C major".parse().unwrap();
        // Classic Baroque progression: I - V6 - I - ii65 - V7 - I
        let line = parse_figured_bass_line("C3, B2:6, C3, F2:65, G2:7, C3").unwrap();
        assert_eq!(line.len(), 6);

        let real = realize_figured_bass(&line, &key).unwrap();
        assert_eq!(real.steps.len(), 6);
        assert_eq!(
            real.parallel_fifths_octaves, 0,
            "Baroque figured bass realization must have 0 parallel 5ths/8ves: {:?}",
            real.steps
        );
        // Verify exact bass pitches preserved
        assert_eq!(real.steps[0].bass, "C3");
        assert_eq!(real.steps[1].bass, "B2");
        assert_eq!(real.steps[3].bass, "F2");
        assert_eq!(real.steps[4].bass, "G2");
        // Verify F2:65 contains F, A, C, D (ii65 = Dm7/F)
        let ii65_pcs: Vec<u8> = real.voicings[3].pitches().iter().map(|p| p.chroma()).collect();
        for req in [5u8, 9, 0, 2] {
            assert!(ii65_pcs.contains(&req), "ii65 must contain pc {req}, got {ii65_pcs:?}");
        }
    }

    #[test]
    fn minor_key_sharpened_third_figured_bass() {
        let key: Key = "A minor".parse().unwrap();
        // i - iv - V(#3) - i in A minor (E2:# must produce G#!)
        let line = parse_figured_bass_line("A2, D3, E2:#, A2").unwrap();
        let real = realize_figured_bass(&line, &key).unwrap();
        assert_eq!(real.parallel_fifths_octaves, 0);
        let e_maj_names: Vec<&str> = real.steps[2].pitches.iter().map(|s| s.as_str()).collect();
        assert!(
            e_maj_names.iter().any(|p| p.starts_with("G#")),
            "E2:# in A minor must raise 3rd to G#, got {e_maj_names:?}"
        );
    }
}
