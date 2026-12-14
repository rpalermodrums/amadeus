//! Symbolic Score Harmonic Analyzer: weighted Krumhansl-Schmuckler key-finding,
//! polyphonic chord segmentation, Roman-numeral & cadence tagging, Berklee chord-scale mapping,
//! exact Neo-Riemannian `PLR` Tonnetz pathfinding, Tymoczko voice-leading `L1` distance,
//! and Non-Chord-Tone (NCT) classification.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::chords::{detect_chords, Alteration, Chord, ChordQuality, SymbolStyle};
use crate::harmony::{analyze_chord_in_key, detect_cadence, CadenceKind, ChordAnalysis, HarmonicFunction};
use crate::keys::{find_key, Key, KeyMode};
use crate::pitch::{Pitch, SpelledPitchClass, SpellingPreference};
use crate::rhythm::{Rational, TimedEvent, Timeline};

/// Triadic core representation `(root_pc, is_major)` for exact 24-node Neo-Riemannian Tonnetz geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TriadNode {
    pub root_pc: u8,
    pub is_major: bool,
}

impl TriadNode {
    pub fn from_chord(chord: &Chord) -> Option<Self> {
        let pc = chord.root.chroma();
        match chord.quality {
            ChordQuality::Major
            | ChordQuality::Major6
            | ChordQuality::Major7
            | ChordQuality::Dominant7
            | ChordQuality::Dominant7Alt
            | ChordQuality::Dominant7Sus4
            | ChordQuality::Dominant7Sus2
            | ChordQuality::Sus4
            | ChordQuality::Sus2 => Some(Self { root_pc: pc, is_major: true }),
            ChordQuality::Minor
            | ChordQuality::Minor6
            | ChordQuality::Minor7
            | ChordQuality::MinorMajor7 => Some(Self { root_pc: pc, is_major: false }),
            // Half-diminished `m7b5` contains the minor triad a minor 3rd above its root (e.g. Dm7b5 -> Fm)
            ChordQuality::HalfDiminished7 => Some(Self {
                root_pc: (pc + 3) % 12,
                is_major: false,
            }),
            _ => None,
        }
    }

    pub fn step(self, op: char) -> Self {
        match (op, self.is_major) {
            ('P', true) => Self { root_pc: self.root_pc, is_major: false },
            ('P', false) => Self { root_pc: self.root_pc, is_major: true },
            ('L', true) => Self { root_pc: (self.root_pc + 4) % 12, is_major: false },
            ('L', false) => Self { root_pc: (self.root_pc + 8) % 12, is_major: true },
            ('R', true) => Self { root_pc: (self.root_pc + 9) % 12, is_major: false },
            ('R', false) => Self { root_pc: (self.root_pc + 3) % 12, is_major: true },
            _ => self,
        }
    }

    pub fn label(self) -> String {
        let name = SpelledPitchClass::from_chroma(self.root_pc, SpellingPreference::Flat).to_string();
        if self.is_major { name } else { format!("{name}m") }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NeoRiemannianPath {
    pub from_triad: String,
    pub to_triad: String,
    pub ops: String,
    pub distance: usize,
    pub named_compound: Option<String>,
}

/// Find the shortest Neo-Riemannian `PLR` word between two chords' triadic cores via exact BFS on the 24-node Tonnetz.
pub fn neo_riemannian_shortest_path(from: &Chord, to: &Chord) -> Option<NeoRiemannianPath> {
    let start = TriadNode::from_chord(from)?;
    let goal = TriadNode::from_chord(to)?;
    if start == goal {
        return Some(NeoRiemannianPath {
            from_triad: start.label(),
            to_triad: goal.label(),
            ops: "I".into(),
            distance: 0,
            named_compound: Some("Identity".into()),
        });
    }

    let mut visited = BTreeSet::new();
    let mut queue: VecDeque<(TriadNode, String)> = VecDeque::new();
    visited.insert(start);
    queue.push_back((start, String::new()));

    while let Some((cur, path)) = queue.pop_front() {
        for op in ['P', 'L', 'R'] {
            let nxt = cur.step(op);
            if visited.insert(nxt) {
                let mut next_path = path.clone();
                next_path.push(op);
                if nxt == goal {
                    let named = match next_path.as_str() {
                        "P" => Some("Parallel".into()),
                        "L" => Some("Leading-Tone Exchange".into()),
                        "R" => Some("Relative".into()),
                        "LR" | "RL" => Some("Dominant / Subdominant (5th)".into()),
                        "LP" | "PL" => Some("Chromatic Mediant (Major 3rd)".into()),
                        "RP" | "PR" => Some("Chromatic Mediant (Minor 3rd)".into()),
                        "LPL" | "PLP" => Some("Hexatonic Pole (H)".into()),
                        "LPR" | "RPL" => Some("SLIDE (S)".into()),
                        "RLP" | "PLR" => Some("Nebenverwandt (N)".into()),
                        _ => None,
                    };
                    return Some(NeoRiemannianPath {
                        from_triad: start.label(),
                        to_triad: goal.label(),
                        distance: next_path.len(),
                        ops: next_path,
                        named_compound: named,
                    });
                }
                if next_path.len() < 6 {
                    queue.push_back((nxt, next_path));
                }
            }
        }
    }
    None
}

/// Tymoczko circular pitch-class `L1` voice-leading distance (minimum total semitone displacement).
pub fn tymoczko_voice_leading_distance(a: &Chord, b: &Chord) -> u8 {
    let mut pa: Vec<u8> = a.pcset().to_vec();
    let mut pb: Vec<u8> = b.pcset().to_vec();
    if pa.is_empty() || pb.is_empty() {
        return 0;
    }
    // Pad the smaller set with its root so bijective matching is well-defined
    while pa.len() < pb.len() {
        pa.push(a.root.chroma());
    }
    while pb.len() < pa.len() {
        pb.push(b.root.chroma());
    }
    pa.sort_unstable();
    pb.sort_unstable();

    // Circular minimum distance between two pitch classes
    let circ = |x: u8, y: u8| -> u8 {
        let d = (x as i16 - y as i16).rem_euclid(12) as u8;
        d.min(12 - d)
    };

    // Exact minimum over cyclic rotations of sorted pitch-class sets (exact on the circle for sorted multisets)
    let n = pa.len();
    let mut best = u8::MAX;
    for shift in 0..n {
        let mut sum: u16 = 0;
        for i in 0..n {
            sum += circ(pa[i], pb[(i + shift) % n]) as u16;
        }
        best = best.min(sum.min(255) as u8);
    }
    best
}

/// Map a chord + Roman numeral analysis to the textbook Berklee chord-scale name.
pub fn berklee_chord_scale_name(chord: &Chord, an: &ChordAnalysis) -> String {
    let has_s11 = chord.alterations.contains(&Alteration::Sharp11);
    let has_b9 = chord.alterations.contains(&Alteration::Flat9);
    let has_s9 = chord.alterations.contains(&Alteration::Sharp9);
    let has_b13 = chord.alterations.contains(&Alteration::Flat13);
    let has_s5 = chord.alterations.contains(&Alteration::Sharp5);
    let has_b5 = chord.alterations.contains(&Alteration::Flat5);

    match chord.quality {
        ChordQuality::Major | ChordQuality::Major6 | ChordQuality::Major7 => {
            if has_s11 || an.roman.starts_with("IV") || an.roman.starts_with("bVI") || an.roman.starts_with("bII") {
                "Lydian".into()
            } else {
                "Ionian".into()
            }
        }
        ChordQuality::Minor | ChordQuality::Minor7 => {
            if an.roman.starts_with("iii") {
                "Phrygian".into()
            } else if an.roman.starts_with("vi") {
                "Aeolian".into()
            } else {
                "Dorian".into()
            }
        }
        ChordQuality::Minor6 | ChordQuality::MinorMajor7 => "Melodic Minor".into(),
        ChordQuality::HalfDiminished7 => "Locrian #2".into(),
        ChordQuality::Diminished | ChordQuality::Diminished7 => "Whole-Half Diminished".into(),
        ChordQuality::Dominant7Alt => "Altered (Super-Locrian)".into(),
        ChordQuality::Dominant7 | ChordQuality::Augmented7 => {
            if has_s5 || (has_b9 && has_b13) || (has_s9 && has_b13) {
                "Altered (Super-Locrian)".into()
            } else if has_s11 || has_b5 || an.is_tritone_sub || an.roman.starts_with("bVII") || an.roman.starts_with("bII") {
                "Lydian Dominant".into()
            } else if has_b9 || has_s9 {
                "Half-Whole Diminished".into()
            } else if has_b13 {
                "Mixolydian b13".into()
            } else {
                "Mixolydian".into()
            }
        }
        ChordQuality::Dominant7Sus4 | ChordQuality::Sus4 | ChordQuality::Dominant7Sus2 | ChordQuality::Sus2 => {
            "Mixolydian Sus4".into()
        }
        ChordQuality::Augmented | ChordQuality::AugmentedMajor7 => "Lydian Augmented".into(),
        ChordQuality::Power5 => "Pentatonic / Open 5th".into(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NonChordToneKind {
    ChordTone,
    PassingTone,
    NeighborTone,
    Suspension,
    Anticipation,
    Appoggiatura,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NctSummary {
    pub chord_tones: usize,
    pub passing_tones: usize,
    pub neighbor_tones: usize,
    pub suspensions: usize,
    pub anticipations: usize,
    pub appoggiaturas: usize,
}

/// Classify non-chord tones in the top/melodic voice of a note timeline against its segmented chords.
pub fn summarize_non_chord_tones(notes: &Timeline<Pitch>, progression: &Timeline<Chord>) -> NctSummary {
    let mut sum = NctSummary {
        chord_tones: 0,
        passing_tones: 0,
        neighbor_tones: 0,
        suspensions: 0,
        anticipations: 0,
        appoggiaturas: 0,
    };
    if notes.is_empty() || progression.is_empty() {
        return sum;
    }

    // Extract skyline (highest note per distinct onset) as the melodic voice
    let mut skyline: Vec<(Rational, Pitch)> = Vec::new();
    for ev in notes.events() {
        if let Some(last) = skyline.last_mut() {
            if last.0 == ev.onset {
                if ev.value.semitones() > last.1.semitones() {
                    last.1 = ev.value;
                }
                continue;
            }
        }
        skyline.push((ev.onset, ev.value));
    }

    let chord_at = |t: Rational| -> Option<&Chord> {
        progression
            .events()
            .iter()
            .find(|c| t >= c.onset && t < c.end())
            .map(|c| &c.value)
    };

    for i in 0..skyline.len() {
        let (onset, pitch) = skyline[i];
        let Some(cur_ch) = chord_at(onset) else { continue };
        if cur_ch.pcset().contains(pitch.chroma()) {
            sum.chord_tones += 1;
            continue;
        }
        let prev = if i > 0 { Some(skyline[i - 1]) } else { None };
        let next = skyline.get(i + 1).copied();

        let prev_step = prev.map(|(_, p)| (pitch.semitones() - p.semitones()) as i32);
        let next_step = next.map(|(_, p)| (p.semitones() - pitch.semitones()) as i32);

        if let (Some(ps), Some(ns)) = (prev_step, next_step) {
            if ps == 0 && (-2..=-1).contains(&ns) {
                sum.suspensions += 1;
            } else if ns == 0 && next.and_then(|(t, _)| chord_at(t)).is_some_and(|c| c.pcset().contains(pitch.chroma())) {
                sum.anticipations += 1;
            } else if ps.abs() <= 2 && ns.abs() <= 2 && ps.signum() == ns.signum() && ps != 0 {
                sum.passing_tones += 1;
            } else if ps.abs() <= 2 && ns.abs() <= 2 && ps == -ns && ps != 0 {
                sum.neighbor_tones += 1;
            } else {
                sum.appoggiaturas += 1;
            }
        } else {
            sum.appoggiaturas += 1;
        }
    }
    sum
}

/// Segment a raw polyphonic `Timeline<Pitch>` into a clean `Timeline<Chord>` using bass-anchored
/// pitch-class weighting over harmonic windows (merging identical adjacent chords).
pub fn segment_notes_to_chords(notes: &Timeline<Pitch>, window_beats: Rational) -> Timeline<Chord> {
    if notes.is_empty() {
        return Timeline::from_events(Vec::new());
    }
    let step = window_beats.max(Rational::ONE);
    let total = notes.total_duration().max(step);
    let num_windows = (total.to_f64() / step.to_f64()).ceil().max(1.0) as i64;

    // Infer global key first so enharmonic spelling is clean
    let weighted_global: Vec<(Pitch, f64)> = notes
        .events()
        .iter()
        .map(|ev| (ev.value, ev.duration.to_f64().max(0.125)))
        .collect();
    let pref = find_key(&weighted_global)
        .first()
        .map(|k| {
            if k.key.signature_fifths() >= 0 {
                SpellingPreference::Sharp
            } else {
                SpellingPreference::Flat
            }
        })
        .unwrap_or(SpellingPreference::Flat);

    let mut raw_windows: Vec<(Rational, Rational, Chord)> = Vec::new();
    for w in 0..num_windows {
        let w_start = Rational::from_int(w) * step;
        let w_end = w_start + step;
        let mut pc_weights = [0.0_f64; 12];
        let mut lowest_midi: Option<(i16, u8)> = None;

        for ev in notes.events() {
            let ev_end = ev.end();
            if ev_end <= w_start || ev.onset >= w_end {
                continue;
            }
            let overlap_start = ev.onset.max(w_start);
            let overlap_end = ev_end.min(w_end);
            let dur = (overlap_end - overlap_start).to_f64().max(0.05);
            // Weight beat-onset chord attacks slightly higher than passing notes
            let attack_bonus = if ev.onset == w_start { 1.35 } else { 1.0 };
            let pc = ev.value.chroma();
            pc_weights[pc as usize] += dur * attack_bonus;
            let semi = ev.value.semitones();
            if lowest_midi.map_or(true, |(m, _)| semi < m) {
                lowest_midi = Some((semi, pc));
            }
        }

        // Keep pitch classes carrying meaningful harmonic weight (>= 14% of peak PC in window)
        let max_w = pc_weights.iter().copied().fold(0.0_f64, f64::max);
        if max_w <= 0.0 {
            continue;
        }
        let mut active_pcs: Vec<(u8, f64)> = pc_weights
            .iter()
            .enumerate()
            .filter(|&(_, &wt)| wt >= max_w * 0.14)
            .map(|(pc, &wt)| (pc as u8, wt))
            .collect();
        active_pcs.sort_by(|a, b| b.1.total_cmp(&a.1));
        active_pcs.truncate(5);

        let bass_pc = lowest_midi.map(|(_, pc)| pc);
        let chord = if active_pcs.len() >= 2 {
            // Put the lowest bass pitch in octave 3 so `detect_chords` honors the real bass anchor!
            let mut pitches: Vec<Pitch> = Vec::with_capacity(active_pcs.len());
            if let Some(bpc) = bass_pc {
                pitches.push(SpelledPitchClass::from_chroma(bpc, pref).in_octave(3));
            }
            for &(pc, _) in &active_pcs {
                if Some(pc) != bass_pc {
                    pitches.push(SpelledPitchClass::from_chroma(pc, pref).in_octave(4));
                }
            }
            let matches = detect_chords(&pitches, false);
            matches
                .into_iter()
                .next()
                .map(|m| m.chord)
                .unwrap_or_else(|| {
                    let root_pc = bass_pc.unwrap_or(active_pcs[0].0);
                    Chord::new(SpelledPitchClass::from_chroma(root_pc, pref), ChordQuality::Major)
                })
        } else {
            let root_pc = bass_pc.unwrap_or(active_pcs[0].0);
            Chord::new(SpelledPitchClass::from_chroma(root_pc, pref), ChordQuality::Major)
        };

        // Merge identical consecutive chords if they stay inside the same 4-beat bar or match root+quality
        if let Some(last) = raw_windows.last_mut() {
            if last.2.root.chroma() == chord.root.chroma() && last.2.quality == chord.quality {
                last.1 = last.1 + step;
                continue;
            }
        }
        raw_windows.push((w_start, step, chord));
    }

    let events: Vec<TimedEvent<Chord>> = raw_windows
        .into_iter()
        .map(|(on, dur, ch)| TimedEvent::new(on, dur, ch))
        .collect();
    Timeline::from_events(events)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoreChordSpan {
    pub index: usize,
    pub bar_index: usize,
    pub start_beat: f64,
    pub duration_beats: f64,
    pub chord_symbol: String,
    pub roman_numeral: String,
    pub function: HarmonicFunction,
    pub is_diatonic: bool,
    pub is_modal_interchange: bool,
    pub is_tritone_sub: bool,
    pub secondary_dominant_of: Option<u8>,
    pub berklee_chord_scale: String,
    pub cadence_from_prev: Option<CadenceKind>,
    pub triad_core: Option<TriadNode>,
    pub tonnetz_from_prev: Option<NeoRiemannianPath>,
    pub voice_leading_l1: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AmadeusParsimony {
    pub total_chords: usize,
    pub diatonic_count: usize,
    pub chromatic_exception_count: usize,
    pub modal_interchange_count: usize,
    pub secondary_dominant_count: usize,
    pub tritone_sub_count: usize,
    pub distinct_chord_scales: Vec<String>,
    pub distinct_tonnetz_ops: Vec<String>,
    pub cadence_count: usize,
    pub avg_voice_leading_l1: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoreHarmonyReport {
    pub key_label: String,
    pub key_tonic: String,
    pub key_mode: KeyMode,
    pub key_correlation: f64,
    pub total_beats: f64,
    pub total_bars: usize,
    pub spans: Vec<ScoreChordSpan>,
    pub parsimony: AmadeusParsimony,
    pub nct_summary: Option<NctSummary>,
}

/// Perform full `amadeus` functional, chord-scale, Neo-Riemannian Tonnetz & voice-leading analysis
/// over a chord progression (optionally accompanied by raw notes for NCT classification).
pub fn analyze_progression_full(
    progression: &Timeline<Chord>,
    key_override: Option<Key>,
    raw_notes: Option<&Timeline<Pitch>>,
) -> ScoreHarmonyReport {
    // 1. Duration-weighted Krumhansl-Schmuckler key estimation
    let mut weighted_pitches: Vec<(Pitch, f64)> = Vec::new();
    if let Some(notes) = raw_notes {
        for ev in notes.events() {
            weighted_pitches.push((ev.value, ev.duration.to_f64().max(0.125)));
        }
    } else {
        for ev in progression.events() {
            let dur = ev.duration.to_f64().max(0.5);
            for pc in ev.value.pcset().to_vec() {
                let w = if pc == ev.value.root.chroma() { 1.4 } else { 1.0 };
                let p = SpelledPitchClass::from_chroma(pc, SpellingPreference::Flat).in_octave(4);
                weighted_pitches.push((p, dur * w));
            }
        }
    }
    let estimates = find_key(&weighted_pitches);
    let (key, corr) = match key_override {
        Some(k) => {
            let c = estimates
                .iter()
                .find(|e| e.key.tonic.chroma() == k.tonic.chroma() && e.key.mode == k.mode)
                .map(|e| e.correlation)
                .unwrap_or(0.85);
            (k, c)
        }
        None => estimates
            .first()
            .map(|e| (e.key, e.correlation))
            .unwrap_or_else(|| (Key::major(SpelledPitchClass::from_chroma(0, SpellingPreference::Flat)), 0.0)),
    };

    let evs = progression.events();
    let mut spans = Vec::with_capacity(evs.len());
    let mut diatonic_count = 0usize;
    let mut chromatic_exception_count = 0usize;
    let mut modal_interchange_count = 0usize;
    let mut secondary_dominant_count = 0usize;
    let mut tritone_sub_count = 0usize;
    let mut cadence_count = 0usize;
    let mut scale_set = BTreeSet::new();
    let mut tonnetz_set = BTreeSet::new();
    let mut vl_sum: u32 = 0;
    let mut vl_transitions: u32 = 0;

    for (idx, ev) in evs.iter().enumerate() {
        let ch = &ev.value;
        let an = analyze_chord_in_key(ch, &key);
        let b_scale = berklee_chord_scale_name(ch, &an);
        scale_set.insert(b_scale.clone());

        if an.is_diatonic {
            diatonic_count += 1;
        } else {
            chromatic_exception_count += 1;
        }
        if an.is_modal_interchange {
            modal_interchange_count += 1;
        }
        if an.secondary_dominant_of.is_some() {
            secondary_dominant_count += 1;
        }
        if an.is_tritone_sub {
            tritone_sub_count += 1;
        }

        let cadence_from_prev = if idx > 0 {
            let cad = detect_cadence(&evs[idx - 1].value, ch, &key);
            if cad.is_some() {
                cadence_count += 1;
            }
            cad
        } else {
            None
        };

        let tonnetz_from_prev = if idx > 0 {
            let path = neo_riemannian_shortest_path(&evs[idx - 1].value, ch);
            if let Some(ref p) = path {
                if p.distance > 0 {
                    tonnetz_set.insert(p.ops.clone());
                }
            }
            path
        } else {
            None
        };

        let voice_leading_l1 = if idx > 0 {
            let d = tymoczko_voice_leading_distance(&evs[idx - 1].value, ch);
            vl_sum += d as u32;
            vl_transitions += 1;
            d
        } else {
            0
        };

        let start_beat = ev.onset.to_f64();
        let duration_beats = ev.duration.to_f64();
        spans.push(ScoreChordSpan {
            index: idx,
            bar_index: (start_beat / 4.0).floor() as usize,
            start_beat,
            duration_beats,
            chord_symbol: ch.format(SymbolStyle::Ascii),
            roman_numeral: an.roman,
            function: an.function,
            is_diatonic: an.is_diatonic,
            is_modal_interchange: an.is_modal_interchange,
            is_tritone_sub: an.is_tritone_sub,
            secondary_dominant_of: an.secondary_dominant_of,
            berklee_chord_scale: b_scale,
            cadence_from_prev,
            triad_core: TriadNode::from_chord(ch),
            tonnetz_from_prev,
            voice_leading_l1,
        });
    }

    let total_beats = progression.total_duration().to_f64();
    let total_bars = (total_beats / 4.0).ceil().max(1.0) as usize;
    let avg_vl = if vl_transitions > 0 {
        vl_sum as f64 / vl_transitions as f64
    } else {
        0.0
    };

    let nct_summary = raw_notes.map(|n| summarize_non_chord_tones(n, progression));

    ScoreHarmonyReport {
        key_label: format!("{} {}", key.tonic, key.mode),
        key_tonic: key.tonic.to_string(),
        key_mode: key.mode,
        key_correlation: corr,
        total_beats,
        total_bars,
        spans,
        parsimony: AmadeusParsimony {
            total_chords: evs.len(),
            diatonic_count,
            chromatic_exception_count,
            modal_interchange_count,
            secondary_dominant_count,
            tritone_sub_count,
            distinct_chord_scales: scale_set.into_iter().collect(),
            distinct_tonnetz_ops: tonnetz_set.into_iter().collect(),
            cadence_count,
            avg_voice_leading_l1: (avg_vl * 100.0).round() / 100.0,
        },
        nct_summary,
    }
}

/// Segment raw polyphonic notes into chords and run full `amadeus` harmonic + Tonnetz + NCT analysis!
pub fn analyze_notes_full(
    notes: &Timeline<Pitch>,
    window_beats: Rational,
    key_override: Option<Key>,
) -> (Timeline<Chord>, ScoreHarmonyReport) {
    let prog = segment_notes_to_chords(notes, window_beats);
    let report = analyze_progression_full(&prog, key_override, Some(notes));
    (prog, report)
}

/// Helper summarizing a `BTreeMap` of Tonnetz frequencies if needed by downstream UIs.
pub fn tonnetz_histogram(report: &ScoreHarmonyReport) -> BTreeMap<String, usize> {
    let mut map = BTreeMap::new();
    for s in &report.spans {
        if let Some(ref p) = s.tonnetz_from_prev {
            if p.distance > 0 {
                *map.entry(p.ops.clone()).or_insert(0) += 1;
            }
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn giant_steps_tonnetz_and_segmentation_analysis() {
        // Coltrane Major-3rd Tonnetz check: B -> G -> Eb -> B are exact PL chromatic mediants!
        let b: Chord = "Bmaj7".parse().unwrap();
        let g: Chord = "Gmaj7".parse().unwrap();
        let eb: Chord = "Ebmaj7".parse().unwrap();
        let p1 = neo_riemannian_shortest_path(&b, &g).unwrap();
        let p2 = neo_riemannian_shortest_path(&g, &eb).unwrap();
        assert_eq!(p1.distance, 2);
        assert!(p1.ops == "PL" || p1.ops == "LP");
        assert_eq!(p2.distance, 2);

        // Segment a polyphonic II-V-I in C major from raw notes!
        let make_block = |onset: i64, names: &[&str]| -> Vec<TimedEvent<Pitch>> {
            names
                .iter()
                .map(|s| TimedEvent::new(Rational::from_int(onset), Rational::from_int(4), s.parse().unwrap()))
                .collect()
        };
        let mut raw = Vec::new();
        raw.extend(make_block(0, &["D3", "F3", "A3", "C4"]));
        raw.extend(make_block(4, &["G2", "B3", "D4", "F4"]));
        raw.extend(make_block(8, &["C3", "E3", "G3", "B3"]));
        let tl = Timeline::from_events(raw);

        let (prog, report) = analyze_notes_full(&tl, Rational::from_int(4), None);
        assert_eq!(prog.len(), 3);
        assert_eq!(report.spans.len(), 3);
        assert!(report.parsimony.cadence_count >= 1, "must detect Authentic V7->I cadence");
        assert_eq!(report.spans[2].cadence_from_prev, Some(CadenceKind::Authentic));
    }
}
