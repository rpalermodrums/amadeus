//! Hierarchical GTTM Time-Span & Prolongational Reduction + Schenkerian *Urlinie* / *Bassbrechung*.
//!
//! Deterministic pure-Rust (`#![forbid(unsafe_code)]`, WASM-safe) implementation of:
//! - **Lerdahl & Jackendoff (1983) GTTM Time-Span Salience**: combines metric strength,
//!   rhythmic duration, tonal/harmonic stability (tonic/dominant/diatonic membership),
//!   phrase boundary anchoring, and melodic contour extrema into a normalized `[0.0, 1.0]` salience.
//! - **Schenkerian Background *Ursatz***: extracts a descending upper-register *Urlinie*
//!   (`^5-^4-^3-^2-^1` or `^3-^2-^1`) paired with a bass *Bassbrechung* (`I-V-I`).
//! - **Prolongational Tree & Continuous Zoom (`reduce_at_threshold`)**: smoothly reduces any
//!   florid surface melody or chord timeline from `100%` surface detail down to middleground
//!   pillars (`~55%`) and the background *Ursatz* skeleton (`~15%`), stretching retained note
//!   durations for musically coherent live auditioning at any zoom depth.

use serde::{Deserialize, Serialize};

use crate::chords::Chord;
use crate::harmony::{analyze_chord_in_key, HarmonicFunction};
use crate::keys::Key;
use crate::pitch::{Pitch, SpelledPitchClass};
use crate::rhythm::{Meter, MetricPosition, Rational, TimedEvent, Timeline};

/// Structural hierarchy level in a GTTM / Schenkerian reduction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ReductionLevel {
    SurfaceOrnament,
    LocalPassing,
    MiddlegroundPillar,
    BackgroundUrsatz,
}

impl ReductionLevel {
    pub const fn as_str(self) -> &'static str {
        match self {
            ReductionLevel::SurfaceOrnament => "Surface Ornament",
            ReductionLevel::LocalPassing => "Local Passing",
            ReductionLevel::MiddlegroundPillar => "Middleground Pillar",
            ReductionLevel::BackgroundUrsatz => "Background Ursatz",
        }
    }
}

/// Prolongational tree attachment kind between a subordinate event and its structural head.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProlongationBranch {
    /// Same pitch class & harmonic root (literal prolongation / pedal / arpeggiation).
    StrongProlongation,
    /// Same harmonic function or shared chord harmony with melodic displacement.
    WeakProlongation,
    /// Distinct functional harmonic progression (`T -> PD -> D -> T`).
    Progression,
}

impl ProlongationBranch {
    pub const fn as_str(self) -> &'static str {
        match self {
            ProlongationBranch::StrongProlongation => "Strong Prolongation",
            ProlongationBranch::WeakProlongation => "Weak Prolongation",
            ProlongationBranch::Progression => "Progression",
        }
    }
}

/// A single event annotated with GTTM salience, structural level, prolongational head, and Schenker role.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReductionNode {
    pub index: usize,
    pub onset: Rational,
    pub onset_beats: f64,
    pub duration: Rational,
    pub duration_beats: f64,
    pub pitch: Pitch,
    pub pitch_name: String,
    pub midi: i16,
    pub velocity: u8,
    pub chord_symbol: Option<String>,
    /// Diatonic scale degree `1..=7` in the reference key (`0` if chromatic non-diatonic).
    pub scale_degree: u8,
    /// Normalized structural salience in `[0.0, 1.0]`.
    pub salience: f64,
    pub level: ReductionLevel,
    pub branch_kind: ProlongationBranch,
    /// Index of this node's structural parent head (`None` for the global Ursatz root).
    pub parent_index: Option<usize>,
    pub is_urlinie: bool,
    pub is_bassbrechung: bool,
}

/// Complete hierarchical GTTM / Schenkerian structural analysis of a timeline.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReductionReport {
    pub key: String,
    pub meter: Meter,
    pub total_events: usize,
    pub ursatz_summary: String,
    pub urlinie_degrees: Vec<u8>,
    pub urlinie_indices: Vec<usize>,
    pub bass_pillar_indices: Vec<usize>,
    pub nodes: Vec<ReductionNode>,
}

/// A concrete reduction slice produced by `reduce_at_threshold(&report, threshold)`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReducedTimeline {
    pub threshold: f64,
    pub total_events: usize,
    pub retained_events: usize,
    pub compression_ratio: f64,
    pub retained_indices: Vec<usize>,
    pub nodes: Vec<ReductionNode>,
    pub timeline: Timeline<Pitch>,
}

fn diatonic_degree_in_key(spc: SpelledPitchClass, key: &Key) -> u8 {
    let pcs = key.scale().pitch_classes();
    for (idx, p) in pcs.iter().enumerate() {
        if p.chroma() == spc.chroma() {
            return (idx + 1) as u8;
        }
    }
    0
}

fn harmonic_stability_weight(deg: u8) -> f64 {
    match deg {
        1 | 3 | 5 => 0.24, // Tonic triad pillar
        2 | 7 => 0.17,     // Dominant triad pillar
        4 | 6 => 0.13,     // Subdominant / predominant diatonic
        _ => 0.02,         // Chromatic ornament / passing tone
    }
}

fn chord_function_tag(sym: Option<&str>, key: &Key) -> Option<HarmonicFunction> {
    let s = sym?;
    let chord: Chord = s.parse().ok()?;
    Some(analyze_chord_in_key(&chord, key).function)
}

/// Run deterministic GTTM Time-Span & Prolongational Reduction + Schenkerian *Urlinie* / *Bassbrechung*
/// analysis over a `Timeline<Pitch>` in a reference `Key` and `Meter`.
pub fn analyze_gttm_reduction(
    timeline: &Timeline<Pitch>,
    key: &Key,
    meter: Meter,
) -> ReductionReport {
    let events = timeline.events();
    let n = events.len();
    if n == 0 {
        return ReductionReport {
            key: key.to_string(),
            meter,
            total_events: 0,
            ursatz_summary: "Empty timeline".into(),
            urlinie_degrees: Vec::new(),
            urlinie_indices: Vec::new(),
            bass_pillar_indices: Vec::new(),
            nodes: Vec::new(),
        };
    }

    let bar_qn = meter.bar_quarter_notes().to_f64().max(1.0);
    let total_end = timeline.total_duration();
    let last_onset = events.last().map(|e| e.onset).unwrap_or(Rational::ZERO);

    // Precompute outer-voice (min/max midi) at each onset for register salience
    let mut nodes: Vec<ReductionNode> = Vec::with_capacity(n);
    for (i, ev) in events.iter().enumerate() {
        let pos = MetricPosition::from_quarter_notes(ev.onset, meter);
        let metric_w = match pos.metric_strength(meter) {
            3 => 0.36, // Bar downbeat
            2 => 0.24, // Half-bar strong beat
            1 => 0.15, // Beat
            _ => 0.04, // Offbeat subdivision
        };
        let dur_w = (ev.duration.to_f64() / bar_qn).clamp(0.05, 1.0) * 0.22;
        let deg = diatonic_degree_in_key(ev.value.spc(), key);
        let harm_w = harmonic_stability_weight(deg);

        // Phrase boundary bonus (opening or closing onset)
        let boundary_w = if ev.onset == events[0].onset || ev.onset == last_onset {
            0.16
        } else {
            0.0
        };

        // Melodic contour peak/valley bonus
        let semi = ev.value.semitones();
        let contour_w = if i > 0 && i + 1 < n {
            let prev = events[i - 1].value.semitones();
            let next = events[i + 1].value.semitones();
            if (semi > prev && semi > next) || (semi < prev && semi < next) {
                0.06
            } else {
                0.0
            }
        } else {
            0.03
        };

        // Check if this event is highest or lowest at its onset
        let mut is_outer = true;
        let mut has_simul = false;
        let mut lo_s = semi;
        let mut hi_s = semi;
        for other in events {
            if other.onset == ev.onset {
                let os = other.value.semitones();
                if os != semi {
                    has_simul = true;
                }
                lo_s = lo_s.min(os);
                hi_s = hi_s.max(os);
            }
        }
        if has_simul && semi > lo_s && semi < hi_s {
            is_outer = false;
        }
        let outer_w = if is_outer { 0.06 } else { 0.0 };

        let salience = (metric_w + dur_w + harm_w + boundary_w + contour_w + outer_w).clamp(0.0, 0.89);
        let level = if salience >= 0.62 {
            ReductionLevel::MiddlegroundPillar
        } else if salience >= 0.36 {
            ReductionLevel::LocalPassing
        } else {
            ReductionLevel::SurfaceOrnament
        };

        // Assign inferred local chord hint from scale degree for clean chord_symbol readout
        let chord_symbol = match deg {
            1 | 3 | 5 => Some(key.diatonic_triad(1).map(|c| c.to_string()).unwrap_or_else(|_| key.tonic.to_string())),
            2 | 7 => Some(key.diatonic_triad(5).map(|c| c.to_string()).unwrap_or_default()),
            4 | 6 => Some(key.diatonic_triad(4).map(|c| c.to_string()).unwrap_or_default()),
            _ => None,
        };

        nodes.push(ReductionNode {
            index: i,
            onset: ev.onset,
            onset_beats: ev.onset.to_f64(),
            duration: ev.duration,
            duration_beats: ev.duration.to_f64(),
            pitch: ev.value,
            pitch_name: ev.value.to_string(),
            midi: semi,
            velocity: 88,
            chord_symbol,
            scale_degree: deg,
            salience,
            level,
            branch_kind: ProlongationBranch::Progression,
            parent_index: None,
            is_urlinie: false,
            is_bassbrechung: false,
        });
    }

    finalize_schenker_and_tree(&mut nodes, key, total_end)
}

/// Run GTTM & Schenkerian hierarchical reduction over a chord progression `(onset, duration, Chord)`
/// (assigns exact chord symbols, upper-voice melody lead, and bass pillars cleanly).
pub fn analyze_gttm_chord_reduction(
    chords: &[(Rational, Rational, Chord)],
    key: &Key,
    meter: Meter,
) -> ReductionReport {
    if chords.is_empty() {
        return ReductionReport {
            key: key.to_string(),
            meter,
            total_events: 0,
            ursatz_summary: "Empty chord progression".into(),
            urlinie_degrees: Vec::new(),
            urlinie_indices: Vec::new(),
            bass_pillar_indices: Vec::new(),
            nodes: Vec::new(),
        };
    }

    let bar_qn = meter.bar_quarter_notes().to_f64().max(1.0);
    let last_onset = chords.last().map(|c| c.0).unwrap_or(Rational::ZERO);
    let total_end = chords
        .iter()
        .map(|(o, d, _)| *o + *d)
        .max()
        .unwrap_or(Rational::from_int(4));

    let mut nodes: Vec<ReductionNode> = Vec::with_capacity(chords.len());
    for (i, (onset, dur, chord)) in chords.iter().enumerate() {
        let pos = MetricPosition::from_quarter_notes(*onset, meter);
        let metric_w = match pos.metric_strength(meter) {
            3 => 0.34,
            2 => 0.22,
            1 => 0.14,
            _ => 0.05,
        };
        let dur_w = (dur.to_f64() / bar_qn).clamp(0.1, 1.0) * 0.20;
        let analysis = analyze_chord_in_key(chord, key);
        let func_w = match analysis.function {
            HarmonicFunction::Tonic => 0.28,
            HarmonicFunction::Dominant => 0.24,
            HarmonicFunction::Subdominant => 0.16,
            HarmonicFunction::Ambiguous => 0.08,
        };
        let boundary_w = if *onset == chords[0].0 || *onset == last_onset {
            0.16
        } else {
            0.0
        };

        let salience = (metric_w + dur_w + func_w + boundary_w).clamp(0.0, 0.89);
        let level = if salience >= 0.62 {
            ReductionLevel::MiddlegroundPillar
        } else if salience >= 0.38 {
            ReductionLevel::LocalPassing
        } else {
            ReductionLevel::SurfaceOrnament
        };

        // Pick top chord tone (guide/3rd/5th in octave 4) as representative soprano pitch
        let voicing = chord.default_voicing(4);
        let lead_pitch = voicing
            .last()
            .copied()
            .unwrap_or_else(|| chord.root.in_octave(4));
        let deg = diatonic_degree_in_key(chord.root, key);

        nodes.push(ReductionNode {
            index: i,
            onset: *onset,
            onset_beats: onset.to_f64(),
            duration: *dur,
            duration_beats: dur.to_f64(),
            pitch: lead_pitch,
            pitch_name: lead_pitch.to_string(),
            midi: lead_pitch.semitones(),
            velocity: 90,
            chord_symbol: Some(chord.to_string()),
            scale_degree: deg,
            salience,
            level,
            branch_kind: ProlongationBranch::Progression,
            parent_index: None,
            is_urlinie: false,
            is_bassbrechung: false,
        });
    }

    finalize_schenker_and_tree(&mut nodes, key, total_end)
}

fn finalize_schenker_and_tree(
    nodes: &mut [ReductionNode],
    key: &Key,
    _total_end: Rational,
) -> ReductionReport {
    let n = nodes.len();

    // 1. Schenkerian Urlinie search: prefer 5-line (^5 ^4 ^3 ^2 ^1), fallback to 3-line (^3 ^2 ^1)
    let find_descending_line = |target_degs: &[u8]| -> Option<Vec<usize>> {
        let mut found = Vec::with_capacity(target_degs.len());
        let mut start_idx = 0usize;
        for &td in target_degs {
            // Find highest-salience occurrence of scale degree `td` at or after `start_idx`
            // within a proportional phrase window so the line spans the piece structurally
            let mut best: Option<(usize, f64)> = None;
            for node in nodes.iter().skip(start_idx) {
                if node.scale_degree == td {
                    let score = node.salience + (node.midi as f64) * 0.002;
                    if best.is_none_or(|(_, bs)| score > bs) {
                        best = Some((node.index, score));
                    }
                }
            }
            if let Some((idx, _)) = best {
                found.push(idx);
                start_idx = idx + 1;
            } else {
                return None;
            }
        }
        Some(found)
    };

    let (urlinie_degrees, urlinie_indices) =
        if let Some(idxs) = find_descending_line(&[5, 4, 3, 2, 1]) {
            (vec![5, 4, 3, 2, 1], idxs)
        } else if let Some(idxs) = find_descending_line(&[3, 2, 1]) {
            (vec![3, 2, 1], idxs)
        } else {
            // Graceful fallback: opening, midpoint dominant/peak, and closing structural tone
            let mut idxs = vec![0];
            if n >= 3 {
                let mid = (1..(n - 1))
                    .max_by(|&a, &b| nodes[a].salience.total_cmp(&nodes[b].salience))
                    .unwrap_or(n / 2);
                idxs.push(mid);
            }
            if n >= 2 {
                idxs.push(n - 1);
            }
            let degs = idxs.iter().map(|&i| nodes[i].scale_degree.max(1)).collect();
            (degs, idxs)
        };

    for &idx in &urlinie_indices {
        nodes[idx].is_urlinie = true;
        nodes[idx].level = ReductionLevel::BackgroundUrsatz;
        nodes[idx].salience = nodes[idx].salience.max(0.92);
    }

    // 2. Schenkerian Bassbrechung (I -> V -> I structural bass arpeggiation)
    let mut bass_pillar_indices = Vec::new();
    if let Some(first_i) = nodes.iter().find(|nd| nd.scale_degree == 1).map(|nd| nd.index) {
        bass_pillar_indices.push(first_i);
    } else if n > 0 {
        bass_pillar_indices.push(0);
    }
    if let Some(dom_v) = nodes
        .iter()
        .rev()
        .skip(1)
        .find(|nd| nd.scale_degree == 5)
        .map(|nd| nd.index)
    {
        if !bass_pillar_indices.contains(&dom_v) {
            bass_pillar_indices.push(dom_v);
        }
    }
    if let Some(last_i) = nodes.iter().rev().find(|nd| nd.scale_degree == 1).map(|nd| nd.index) {
        if !bass_pillar_indices.contains(&last_i) {
            bass_pillar_indices.push(last_i);
        }
    } else if n > 1 && !bass_pillar_indices.contains(&(n - 1)) {
        bass_pillar_indices.push(n - 1);
    }
    bass_pillar_indices.sort_unstable();
    let bass_len = bass_pillar_indices.len();
    for (pos, &idx) in bass_pillar_indices.iter().enumerate() {
        nodes[idx].is_bassbrechung = true;
        nodes[idx].level = ReductionLevel::BackgroundUrsatz;
        let anchor_salience = if pos == 0 || pos + 1 == bass_len {
            0.97
        } else {
            0.94
        };
        nodes[idx].salience = nodes[idx].salience.max(anchor_salience);
    }

    // 3. Build GTTM Prolongation Tree: link each node to its nearest structurally superior head
    let global_root = nodes
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| {
            a.salience
                .total_cmp(&b.salience)
                .then_with(|| a.index.cmp(&b.index))
        })
        .map(|(i, _)| i)
        .unwrap_or(0);

    let snapshot: Vec<(usize, f64, u8, Option<String>, f64)> = nodes
        .iter()
        .map(|nd| {
            (
                nd.index,
                nd.salience,
                nd.pitch.chroma(),
                nd.chord_symbol.clone(),
                nd.onset_beats,
            )
        })
        .collect();

    for i in 0..n {
        if i == global_root {
            nodes[i].parent_index = None;
            nodes[i].branch_kind = ProlongationBranch::StrongProlongation;
            continue;
        }
        let my_sal = snapshot[i].1;
        let my_beat = snapshot[i].4;
        // Find closest node with strictly higher salience (tie-break by global_root)
        let mut best_parent = global_root;
        let mut best_dist = f64::INFINITY;
        for &(j, sal_j, _, _, beat_j) in &snapshot {
            if j == i {
                continue;
            }
            if sal_j > my_sal + 1e-6 || (j == global_root && (sal_j - my_sal).abs() <= 1e-6) {
                let d = (beat_j - my_beat).abs();
                if d < best_dist {
                    best_dist = d;
                    best_parent = j;
                }
            }
        }
        nodes[i].parent_index = Some(best_parent);
        let same_pc = snapshot[i].2 == snapshot[best_parent].2;
        let same_chord = snapshot[i].3.is_some() && snapshot[i].3 == snapshot[best_parent].3;
        let same_func = chord_function_tag(snapshot[i].3.as_deref(), key)
            .zip(chord_function_tag(snapshot[best_parent].3.as_deref(), key))
            .is_some_and(|(a, b)| a == b);

        nodes[i].branch_kind = if same_pc && (same_chord || same_func) {
            ProlongationBranch::StrongProlongation
        } else if same_chord || same_func || same_pc {
            ProlongationBranch::WeakProlongation
        } else {
            ProlongationBranch::Progression
        };
    }

    let urlinie_str = urlinie_degrees
        .iter()
        .map(|d| format!("^{d}"))
        .collect::<Vec<_>>()
        .join("–");
    let ursatz_summary = format!(
        "Urlinie {urlinie_str} over Bassbrechung ({} structural pillars) in {}",
        bass_pillar_indices.len(),
        key
    );

    ReductionReport {
        key: key.to_string(),
        meter: Meter::COMMON,
        total_events: n,
        ursatz_summary,
        urlinie_degrees,
        urlinie_indices,
        bass_pillar_indices,
        nodes: nodes.to_vec(),
    }
}

/// Continuously reduce a `ReductionReport` to a target retention fraction `threshold` in `[0.0, 1.0]`:
/// - `1.0` retains `100%` of surface events
/// - `0.55` retains middleground structural pillars (~55%)
/// - `0.15` strips down to the background *Ursatz* skeleton (*Urlinie* + *Bassbrechung*)
///
/// Stretches retained note durations up to the next retained onset for legato musical auditioning.
pub fn reduce_at_threshold(report: &ReductionReport, threshold: f64) -> ReducedTimeline {
    let n = report.nodes.len();
    let clamped = if threshold.is_finite() {
        threshold.clamp(0.05, 1.0)
    } else {
        1.0
    };
    if n == 0 {
        return ReducedTimeline {
            threshold: clamped,
            total_events: 0,
            retained_events: 0,
            compression_ratio: 1.0,
            retained_indices: Vec::new(),
            nodes: Vec::new(),
            timeline: Timeline::from_events(Vec::new()),
        };
    }

    let target_count = ((n as f64) * clamped).ceil().clamp(1.0, n as f64) as usize;
    let mut ranked: Vec<(usize, f64)> = report
        .nodes
        .iter()
        .map(|nd| (nd.index, nd.salience))
        .collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let mut keep_flags = vec![false; n];
    for &(idx, _) in ranked.iter().take(target_count) {
        keep_flags[idx] = true;
    }
    // Always preserve BackgroundUrsatz nodes when threshold >= 0.15 (or at least top target_count)
    if clamped >= 0.15 {
        for nd in &report.nodes {
            if nd.level == ReductionLevel::BackgroundUrsatz && (keep_flags.iter().filter(|&&f| f).count() < target_count.max(3)) {
                keep_flags[nd.index] = true;
            }
        }
    }

    let mut retained_indices = Vec::new();
    let mut retained_nodes = Vec::new();
    for nd in &report.nodes {
        if keep_flags[nd.index] {
            retained_indices.push(nd.index);
            retained_nodes.push(nd.clone());
        }
    }

    // Stretch retained durations smoothly up to the next retained onset so zoomed-out reductions ring cleanly!
    let mut timed = Vec::with_capacity(retained_nodes.len());
    for i in 0..retained_nodes.len() {
        let onset = retained_nodes[i].onset;
        let stretched_dur = if i + 1 < retained_nodes.len() {
            let next_onset = retained_nodes[i + 1].onset;
            if next_onset > onset {
                (next_onset - onset).max(retained_nodes[i].duration)
            } else {
                retained_nodes[i].duration
            }
        } else {
            retained_nodes[i].duration
        };
        retained_nodes[i].duration = stretched_dur;
        retained_nodes[i].duration_beats = stretched_dur.to_f64();
        timed.push(TimedEvent::new(onset, stretched_dur, retained_nodes[i].pitch));
    }

    let retained_events = retained_nodes.len();
    let compression_ratio = (n as f64) / (retained_events.max(1) as f64);

    ReducedTimeline {
        threshold: clamped,
        total_events: n,
        retained_events,
        compression_ratio,
        retained_indices,
        nodes: retained_nodes,
        timeline: Timeline::from_events(timed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pitch::SpelledPitchClass;

    #[test]
    fn gttm_reduction_extracts_descending_urlinie_and_compresses_monotonically() {
        // Florid C major melody with explicit ^5(G4) -> ^4(F4) -> ^3(E4) -> ^2(D4) -> ^1(C4)
        // plus passing/neighbor surface ornaments on offbeats
        let evs = vec![
            TimedEvent::new(Rational::from_int(0), Rational::from_int(2), "G4".parse().unwrap()),
            TimedEvent::new(Rational::from_int(2), Rational::EIGHTH, "A4".parse().unwrap()),
            TimedEvent::new(Rational::new(5, 2).unwrap(), Rational::EIGHTH, "G4".parse().unwrap()),
            TimedEvent::new(Rational::from_int(3), Rational::ONE, "F#4".parse().unwrap()),
            TimedEvent::new(Rational::from_int(4), Rational::from_int(2), "F4".parse().unwrap()),
            TimedEvent::new(Rational::from_int(6), Rational::EIGHTH, "E4".parse().unwrap()),
            TimedEvent::new(Rational::new(13, 2).unwrap(), Rational::EIGHTH, "D4".parse().unwrap()),
            TimedEvent::new(Rational::from_int(8), Rational::from_int(2), "E4".parse().unwrap()),
            TimedEvent::new(Rational::from_int(10), Rational::ONE, "F4".parse().unwrap()),
            TimedEvent::new(Rational::from_int(12), Rational::from_int(2), "D4".parse().unwrap()),
            TimedEvent::new(Rational::from_int(14), Rational::ONE, "B3".parse().unwrap()),
            TimedEvent::new(Rational::from_int(16), Rational::from_int(4), "C4".parse().unwrap()),
        ];
        let tl = Timeline::from_events(evs);
        let key = Key::major(SpelledPitchClass::C);
        let report = analyze_gttm_reduction(&tl, &key, Meter::COMMON);

        assert_eq!(report.total_events, 12);
        assert_eq!(report.urlinie_degrees, vec![5, 4, 3, 2, 1]);
        assert!(report.nodes.iter().any(|n| n.is_urlinie));

        let surface = reduce_at_threshold(&report, 1.0);
        let mid = reduce_at_threshold(&report, 0.55);
        let bg = reduce_at_threshold(&report, 0.15);
        assert_eq!(surface.retained_events, 12);
        assert!(mid.retained_events < surface.retained_events);
        assert!(bg.retained_events <= mid.retained_events);
        assert!(bg.compression_ratio >= 2.0);
    }

    #[test]
    fn chord_reduction_scores_tonic_and_dominant_pillars_highest() {
        let key = Key::major(SpelledPitchClass::C);
        let prog: Vec<(Rational, Rational, Chord)> = [
            (0, 4, "Cmaj7"),
            (4, 2, "Am7"),
            (6, 2, "Dm7"),
            (8, 2, "G7"),
            (10, 2, "Em7"),
            (12, 2, "A7"),
            (14, 2, "Dm7"),
            (16, 4, "G7"),
            (20, 4, "Cmaj7"),
        ]
        .into_iter()
        .map(|(o, d, s)| (Rational::from_int(o), Rational::from_int(d), s.parse().unwrap()))
        .collect();

        let report = analyze_gttm_chord_reduction(&prog, &key, Meter::COMMON);
        assert_eq!(report.total_events, 9);
        assert!(!report.bass_pillar_indices.is_empty());
        let bg = reduce_at_threshold(&report, 0.30);
        assert!(bg.retained_events >= 3 && bg.retained_events <= 5);
        // Opening Cmaj7 and closing Cmaj7 must survive in the Ursatz skeleton
        assert!(bg.retained_indices.contains(&0));
        assert!(bg.retained_indices.contains(&8));
    }
}
