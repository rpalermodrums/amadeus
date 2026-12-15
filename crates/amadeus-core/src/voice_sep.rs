//! Chew & Wu `VoSA` (Voice Separation Algorithm) — contig-based polyphonic voice separation.
//!
//! Partitions an unlabelled polyphonic `Timeline<Pitch>` (e.g., raw MIDI piano/chorale performance)
//! into coherent monophonic voice streams (`Soprano`, `Alto`, `Tenor`, `Bass`, or `Voice 1..N`)
//! following Chew & Wu (2004), *Separating Voices in Polyphonic Music: A Contig Mapping Approach*:
//! 1. Collect synchronous vertical onset slices and partition into maximal constant-cardinality **contigs**.
//! 2. Within each contig, order simultaneous pitches highest-to-lowest (forbidding local crossings).
//! 3. Anchor on maximal-cardinality contigs and greedily connect adjacent contigs via minimum-cost
//!    pitch-proximity order-preserving assignment across voice registers.

use serde::{Deserialize, Serialize};

use crate::pitch::Pitch;
use crate::rhythm::{Rational, TimedEvent, Timeline};

/// A single note assigned to a separated voice stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeparatedNote {
    pub onset_beat: f64,
    pub duration_beat: f64,
    pub pitch: String,
    pub midi: i16,
}

/// One separated monophonic voice stream (ordered highest-to-lowest: Soprano -> Bass).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceStream {
    pub voice_index: usize,
    pub label: String,
    pub mean_midi: f64,
    pub notes: Vec<SeparatedNote>,
}

/// Full result of Chew & Wu `VoSA` contig-based polyphonic voice separation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceSeparationResult {
    pub voice_count: usize,
    pub contig_count: usize,
    pub voices: Vec<VoiceStream>,
    pub voice_timelines: Vec<Timeline<Pitch>>,
}

/// Human-readable voice labels ordered highest-to-lowest.
fn voice_label(idx: usize, total: usize) -> String {
    match total {
        1 => "Melody".into(),
        2 => match idx {
            0 => "Upper".into(),
            _ => "Lower".into(),
        },
        3 => match idx {
            0 => "Soprano".into(),
            1 => "Middle".into(),
            _ => "Bass".into(),
        },
        4 => match idx {
            0 => "Soprano".into(),
            1 => "Alto".into(),
            2 => "Tenor".into(),
            _ => "Bass".into(),
        },
        _ => format!("Voice {}", idx + 1),
    }
}

/// Minimum-cost order-preserving assignment of `k` sorted (descending) pitches into `n >= k`
/// target voice register estimates (`targets[0] >= targets[1] >= ... >= targets[n-1]`).
fn assign_monotone_voices(pitches_desc: &[i16], targets: &[Option<f64>]) -> Vec<usize> {
    let k = pitches_desc.len();
    let n = targets.len();
    if k == 0 || n == 0 {
        return Vec::new();
    }
    if k >= n {
        return (0..n).collect();
    }

    // DP: dp[i][j] = minimum cost assigning pitches_desc[0..=i] to voice subset ending at voice j
    let mut dp = vec![vec![f64::INFINITY; n]; k];
    let mut back = vec![vec![0usize; n]; k];

    // Fallback prior register for voices that have not been seen yet (spread evenly across C6..C3)
    let fallback_target = |v: usize| -> f64 {
        if n <= 1 {
            64.0
        } else {
            76.0 - (v as f64) * (28.0 / (n - 1) as f64)
        }
    };

    for j in 0..=(n - k) {
        let tgt = targets[j].unwrap_or_else(|| fallback_target(j));
        dp[0][j] = (pitches_desc[0] as f64 - tgt).abs();
    }

    for i in 1..k {
        let max_j = n - (k - i);
        for j in i..=max_j {
            let tgt = targets[j].unwrap_or_else(|| fallback_target(j));
            let cost = (pitches_desc[i] as f64 - tgt).abs();
            let mut best_prev = i - 1;
            let mut best_val = f64::INFINITY;
            for (p, &prev_val) in dp[i - 1].iter().enumerate().take(j).skip(i - 1) {
                if prev_val < best_val {
                    best_val = prev_val;
                    best_prev = p;
                }
            }
            dp[i][j] = best_val + cost;
            back[i][j] = best_prev;
        }
    }

    let mut best_last = k - 1;
    let mut best_total = f64::INFINITY;
    for (j, &val) in dp[k - 1].iter().enumerate().skip(k - 1) {
        if val < best_total {
            best_total = val;
            best_last = j;
        }
    }

    let mut chosen = vec![0usize; k];
    chosen[k - 1] = best_last;
    for i in (1..k).rev() {
        chosen[i - 1] = back[i][chosen[i]];
    }
    chosen
}

/// Separate an unlabelled polyphonic `Timeline<Pitch>` into `<= max_voices` coherent monophonic
/// voice streams using Chew & Wu's contig-mapping (`VoSA`) algorithm.
pub fn separate_voices_vosa(
    timeline: &Timeline<Pitch>,
    max_voices: Option<usize>,
) -> VoiceSeparationResult {
    if timeline.is_empty() {
        return VoiceSeparationResult {
            voice_count: 0,
            contig_count: 0,
            voices: Vec::new(),
            voice_timelines: Vec::new(),
        };
    }

    let cap = max_voices.unwrap_or(8).clamp(1, 16);

    // Step 1: Group simultaneous note attacks into synchronous vertical slices sorted descending by pitch.
    let events = timeline.events();
    struct Slice {
        notes: Vec<TimedEvent<Pitch>>,
    }
    let mut slices: Vec<Slice> = Vec::new();
    let mut idx = 0usize;
    while idx < events.len() {
        let onset = events[idx].onset;
        let mut end = idx + 1;
        while end < events.len() && events[end].onset == onset {
            end += 1;
        }
        let mut group: Vec<TimedEvent<Pitch>> = events[idx..end].to_vec();
        // Sort highest pitch first (Soprano = 0 ... Bass = k-1)
        group.sort_by(|a, b| b.value.semitones().cmp(&a.value.semitones()));
        if group.len() > cap {
            group.truncate(cap);
        }
        slices.push(Slice { notes: group });
        idx = end;
    }

    // Step 2: Partition consecutive slices with identical cardinality into maximal contigs.
    struct Contig {
        slice_range: std::ops::Range<usize>,
        cardinality: usize,
        start_pitches: Vec<i16>,
        end_pitches: Vec<i16>,
    }
    let mut contigs: Vec<Contig> = Vec::new();
    let mut s = 0usize;
    while s < slices.len() {
        let card = slices[s].notes.len();
        let mut e = s + 1;
        while e < slices.len() && slices[e].notes.len() == card {
            e += 1;
        }
        let start_pitches = slices[s].notes.iter().map(|ev| ev.value.semitones()).collect();
        let end_pitches = slices[e - 1]
            .notes
            .iter()
            .map(|ev| ev.value.semitones())
            .collect();
        contigs.push(Contig {
            slice_range: s..e,
            cardinality: card,
            start_pitches,
            end_pitches,
        });
        s = e;
    }

    let voice_count = contigs
        .iter()
        .map(|c| c.cardinality)
        .max()
        .unwrap_or(1)
        .min(cap);

    // Step 3: Anchor on the first maximal-cardinality contig, then propagate forward & backward
    // connecting adjacent contigs via minimum-cost order-preserving voice mapping.
    let anchor_idx = contigs
        .iter()
        .position(|c| c.cardinality == voice_count)
        .unwrap_or(0);

    let mut contig_voice_map: Vec<Vec<usize>> = vec![Vec::new(); contigs.len()];
    contig_voice_map[anchor_idx] = (0..contigs[anchor_idx].cardinality).collect();

    // Forward pass from anchor_idx + 1 .. contigs.len()
    let mut fwd_targets: Vec<Option<f64>> = vec![None; voice_count];
    for (&v, &p) in contig_voice_map[anchor_idx]
        .iter()
        .zip(&contigs[anchor_idx].end_pitches)
    {
        fwd_targets[v] = Some(p as f64);
    }
    for c_idx in (anchor_idx + 1)..contigs.len() {
        let mapping = if contigs[c_idx].cardinality == voice_count {
            (0..voice_count).collect()
        } else {
            assign_monotone_voices(&contigs[c_idx].start_pitches, &fwd_targets)
        };
        for (&v, &p) in mapping.iter().zip(&contigs[c_idx].end_pitches) {
            fwd_targets[v] = Some(p as f64);
        }
        contig_voice_map[c_idx] = mapping;
    }

    // Backward pass from anchor_idx - 1 ..= 0
    let mut bwd_targets: Vec<Option<f64>> = vec![None; voice_count];
    for (&v, &p) in contig_voice_map[anchor_idx]
        .iter()
        .zip(&contigs[anchor_idx].start_pitches)
    {
        bwd_targets[v] = Some(p as f64);
    }
    for c_idx in (0..anchor_idx).rev() {
        let mapping = if contigs[c_idx].cardinality == voice_count {
            (0..voice_count).collect()
        } else {
            assign_monotone_voices(&contigs[c_idx].end_pitches, &bwd_targets)
        };
        for (&v, &p) in mapping.iter().zip(&contigs[c_idx].start_pitches) {
            bwd_targets[v] = Some(p as f64);
        }
        contig_voice_map[c_idx] = mapping;
    }

    // Step 4: Assemble separated voice timelines and metadata.
    let mut raw_timelines: Vec<Vec<TimedEvent<Pitch>>> = vec![Vec::new(); voice_count];
    let mut raw_notes: Vec<Vec<SeparatedNote>> = vec![Vec::new(); voice_count];

    for (c_idx, contig) in contigs.iter().enumerate() {
        let map = &contig_voice_map[c_idx];
        for sl_idx in contig.slice_range.clone() {
            for (local_i, ev) in slices[sl_idx].notes.iter().enumerate() {
                if let Some(&global_v) = map.get(local_i) {
                    raw_timelines[global_v].push(ev.clone());
                    raw_notes[global_v].push(SeparatedNote {
                        onset_beat: ev.onset.to_f64(),
                        duration_beat: ev.duration.to_f64(),
                        pitch: ev.value.to_string(),
                        midi: ev.value.semitones(),
                    });
                }
            }
        }
    }

    let mut voices = Vec::with_capacity(voice_count);
    let mut voice_timelines = Vec::with_capacity(voice_count);
    for v in 0..voice_count {
        let notes = std::mem::take(&mut raw_notes[v]);
        let mean_midi = if notes.is_empty() {
            0.0
        } else {
            notes.iter().map(|n| n.midi as f64).sum::<f64>() / (notes.len() as f64)
        };
        voices.push(VoiceStream {
            voice_index: v,
            label: voice_label(v, voice_count),
            mean_midi,
            notes,
        });
        voice_timelines.push(Timeline::from_events(std::mem::take(&mut raw_timelines[v])));
    }

    VoiceSeparationResult {
        voice_count,
        contig_count: contigs.len(),
        voices,
        voice_timelines,
    }
}

/// Convenience helper: separate raw `(onset_beat, duration_beat, pitch)` tuples via `VoSA`.
pub fn separate_pitch_events_vosa(
    events: &[(Rational, Rational, Pitch)],
    max_voices: Option<usize>,
) -> VoiceSeparationResult {
    let tl = Timeline::from_events(
        events
            .iter()
            .map(|&(o, d, p)| TimedEvent::new(o, d, p))
            .collect(),
    );
    separate_voices_vosa(&tl, max_voices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vosa_separates_four_part_chorale_with_pickup_and_cadence_accurately() {
        // Beat 0: Soprano pickup G4 (1-voice contig!)
        // Beats 1..3: 4-part SATB chorale (4-voice contig)
        // Beat 3: 2-voice cadence outer voices C5 + C3 (2-voice contig!)
        let events = vec![
            (Rational::from_int(0), Rational::ONE, "G4".parse().unwrap()),
            // Beat 1: SATB C major
            (Rational::from_int(1), Rational::ONE, "C3".parse().unwrap()),
            (Rational::from_int(1), Rational::ONE, "G3".parse().unwrap()),
            (Rational::from_int(1), Rational::ONE, "E4".parse().unwrap()),
            (Rational::from_int(1), Rational::ONE, "C5".parse().unwrap()),
            // Beat 2: SATB G7 -> B4, D4, G3, G2
            (Rational::from_int(2), Rational::ONE, "G2".parse().unwrap()),
            (Rational::from_int(2), Rational::ONE, "G3".parse().unwrap()),
            (Rational::from_int(2), Rational::ONE, "D4".parse().unwrap()),
            (Rational::from_int(2), Rational::ONE, "B4".parse().unwrap()),
            // Beat 3: Outer voices C5 + C3 (only 2 voices -> must map to Soprano & Bass!)
            (Rational::from_int(3), Rational::from_int(2), "C3".parse().unwrap()),
            (Rational::from_int(3), Rational::from_int(2), "C5".parse().unwrap()),
        ];

        let res = separate_pitch_events_vosa(&events, Some(4));
        assert_eq!(res.voice_count, 4);
        assert_eq!(res.contig_count, 3);
        assert_eq!(res.voices[0].label, "Soprano");
        assert_eq!(res.voices[3].label, "Bass");
        // Soprano gets C5, B4, C5 (and Alto/Soprano gets G4 pickup cleanly without crossing)
        let sop_pitches: Vec<&str> = res.voices[0]
            .notes
            .iter()
            .map(|n| n.pitch.as_str())
            .collect();
        assert!(sop_pitches.contains(&"C5") && sop_pitches.contains(&"B4"));
        // Bass gets C3, G2, C3 (beat 3 C3 correctly mapped to Bass, NOT Alto!)
        let bass_pitches: Vec<&str> = res.voices[3]
            .notes
            .iter()
            .map(|n| n.pitch.as_str())
            .collect();
        assert_eq!(bass_pitches, vec!["C3", "G2", "C3"]);
        // Mean MIDI strictly descending Soprano > Alto > Tenor > Bass
        for w in res.voices.windows(2) {
            assert!(w[0].mean_midi > w[1].mean_midi);
        }
    }

    #[test]
    fn vosa_empty_timeline_returns_zero_voices() {
        let res = separate_voices_vosa(&Timeline::from_events(Vec::new()), None);
        assert_eq!(res.voice_count, 0);
        assert!(res.voices.is_empty());
    }
}
