//! Meredith `PS13s1`-inspired contextual pitch speller operating directly on `amadeus`'s
//! $SL_2(\mathbb{Z})$ line-of-fifths pitch lattice.
//!
//! Converts enharmonic-blind MIDI note sequences into idiomatically spelled `Pitch` streams
//! (e.g., `C#4` in A major / C# minor vs. `Db4` in Ab major / Bb minor), handling modulations
//! via sliding tonal-context windows and a Stage-2 passing/neighbor refinement pass.

use serde::{Deserialize, Serialize};

use crate::error::TheoryError;
use crate::pitch::{Pitch, SpelledPitchClass};
use crate::rhythm::{TimedEvent, Timeline};

/// Configuration for contextual MIDI pitch spelling (`PS13s1`-style sliding tonal window).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ps13Config {
    /// Number of preceding note events included in the local tonal context window (default: 10).
    pub k_pre: usize,
    /// Number of following note events included in the local tonal context window (default: 42).
    pub k_post: usize,
    /// Weight pitch-class votes by note duration (default: `true`).
    pub duration_weighted: bool,
    /// Run Stage-2 melodic neighbor/passing-tone refinement pass (default: `true`).
    pub stage2_cleanup: bool,
}

impl Default for Ps13Config {
    fn default() -> Self {
        Self {
            k_pre: 10,
            k_post: 42,
            duration_weighted: true,
            stage2_cleanup: true,
        }
    }
}

/// Unique line-of-fifths coordinate `f` in `[center - 4, center + 7]` whose 12-TET chroma equals `chroma`.
#[inline]
fn fifths_for_chroma_near(chroma: u8, center: i16) -> i16 {
    let target = (chroma % 12) as i16;
    // Since 7 * 7 = 49 ≡ 1 (mod 12), f ≡ 7 * chroma (mod 12).
    let base = (7 * target).rem_euclid(12);
    // Shift by multiples of 12 into [center - 4, center + 7] (length 12, unique residue).
    let lo = center - 4;
    let offset = (base - lo).rem_euclid(12);
    lo + offset
}

/// Place a `SpelledPitchClass` in the exact octave whose sounding MIDI note equals `midi`.
#[inline]
fn spc_at_midi(spc: SpelledPitchClass, midi: u8) -> Pitch {
    let target_semi = midi as i16 - 12;
    let mut oct = (midi as i16).div_euclid(12) - 1;
    let mut p = spc.in_octave(oct);
    while p.semitones() < target_semi {
        oct += 1;
        p = spc.in_octave(oct);
    }
    while p.semitones() > target_semi {
        oct -= 1;
        p = spc.in_octave(oct);
    }
    p
}

/// Estimate the optimal major key-signature center `k in -7..=7` for a pitch-class histogram.
fn best_tonal_center(weights: &[f64; 12]) -> i16 {
    let mut best_k = 0i16;
    let mut best_score = f64::NEG_INFINITY;
    for k in -7..=7_i16 {
        // Diatonic heptad on line of fifths: [k-1 ..= k+5] (e.g. C major = F,C,G,D,A,E,B)
        let mut score = 0.0;
        for f in (k - 1)..=(k + 5) {
            let pc = (7 * f).rem_euclid(12) as usize;
            score += weights[pc];
        }
        // Subtle weight for tonic (k), dominant (k+1), and relative minor tonic (k+3)
        score += 0.12 * weights[(7 * k).rem_euclid(12) as usize];
        score += 0.08 * weights[(7 * (k + 1)).rem_euclid(12) as usize];
        score += 0.10 * weights[(7 * (k + 3)).rem_euclid(12) as usize];
        // Tiny simplicity prior favoring fewer accidentals on exact enharmonic ties (e.g. F# vs Gb)
        score -= 0.0025 * (k.abs() as f64);

        if score > best_score {
            best_score = score;
            best_k = k;
        }
    }
    best_k
}

/// Contextually spell a sequence of `(midi_note, duration_beats)` observations using Meredith's
/// `PS13s1` sliding-window tonic-voting algorithm on the $SL_2(\mathbb{Z})$ line of fifths.
///
/// Every returned `Pitch` preserves the exact input MIDI note (`p.midi() == Some(midi)`).
pub fn spell_midi_notes(notes: &[(u8, f64)], cfg: &Ps13Config) -> Result<Vec<Pitch>, TheoryError> {
    if notes.is_empty() {
        return Ok(Vec::new());
    }
    for &(m, _) in notes {
        if m > 127 {
            return Err(TheoryError::InvalidMidi(m as i32));
        }
    }

    let n = notes.len();
    let mut out = Vec::with_capacity(n);

    // Stage 1: Sliding-window tonal center + PS13 tonic-weighted line-of-fifths voting
    for i in 0..n {
        let lo = i.saturating_sub(cfg.k_pre);
        let hi = (i + cfg.k_post).min(n - 1);

        let mut weights = [0.0_f64; 12];
        for &(m, dur) in &notes[lo..=hi] {
            let w = if cfg.duration_weighted {
                dur.max(0.05)
            } else {
                1.0
            };
            weights[(m % 12) as usize] += w;
        }

        let center_k = best_tonal_center(&weights);
        let midi = notes[i].0;
        let c = midi % 12;

        // Each candidate tonic chroma t in 0..12 is placed in [center_k - 4 ..= center_k + 7],
        // then casts vote weights[t] for the spelling of c closest to that tonic's line-of-fifths window.
        // Votes are accumulated over fifths coordinates f in -14..=14 (index = f + 14).
        let mut fifths_votes = [0.0_f64; 29];
        for t in 0..12u8 {
            let wt = weights[t as usize];
            if wt <= 0.0 {
                continue;
            }
            let f_t = fifths_for_chroma_near(t, center_k);
            let f_vote = fifths_for_chroma_near(c, f_t);
            let idx = (f_vote + 14) as isize;
            if (0..29).contains(&idx) {
                fifths_votes[idx as usize] += wt;
            }
        }

        // Tie-break toward the spelling closest to center_k + 2 (diatonic centroid) and fewest accidentals
        let mut best_f = fifths_for_chroma_near(c, center_k);
        let mut best_v = -1.0_f64;
        for (idx, &v) in fifths_votes.iter().enumerate() {
            if v <= 0.0 {
                continue;
            }
            let f = idx as i16 - 14;
            let spc = SpelledPitchClass::from_fifths(f);
            // Penalize double accidentals unless overwhelmingly supported by context
            let adj = v - 0.0005 * (f - (center_k + 2)).abs() as f64 - 0.001 * (spc.alter().abs().max(1) - 1) as f64;
            if adj > best_v {
                best_v = adj;
                best_f = f;
            }
        }

        let spc = SpelledPitchClass::from_fifths(best_f);
        out.push(spc_at_midi(spc, midi));
    }

    // Stage 2: Melodic neighbor & chromatic passing-tone cleanup (preserving exact MIDI note)
    if cfg.stage2_cleanup && n >= 3 {
        let snapshot = out.clone();
        for i in 1..(n - 1) {
            let prev = snapshot[i - 1];
            let cur = out[i];
            let next = snapshot[i + 1];

            let d1 = cur.semitones() - prev.semitones();
            let d2 = next.semitones() - cur.semitones();

            // Neighbor tone (e.g. C4 -> C#4 -> C4 should be C4 -> Db4 -> C4; C#4 -> C4 -> C#4 -> B#3)
            if prev.semitones() == next.semitones() && d1.abs() == 1 && cur.step() == prev.step() {
                let candidate = if d1 > 0 {
                    // Upper neighbor: move letter up one step (respell +1: C# -> Db)
                    cur.respell(1)
                } else {
                    // Lower neighbor: move letter down one step (respell -1: C -> B#)
                    cur.respell(-1)
                };
                if candidate.alter().abs() <= 2 {
                    out[i] = candidate;
                }
            } else if d1 == 1 && d2 == 1 {
                // Ascending chromatic passing tone (e.g. C -> ? -> D):
                // If prev and next are a whole step (1 diatonic step) apart and cur is flat, prefer sharp if <= 1 alter.
                let dia_span = next.diatonic_index() - prev.diatonic_index();
                if dia_span == 1 && cur.alter() < 0 {
                    let cand = cur.respell(-1);
                    if cand.alter().abs() <= 1 {
                        out[i] = cand;
                    }
                } else if dia_span == 2 && cur.diatonic_index() != prev.diatonic_index() + 1 {
                    // E.g. A -> Bb -> C: place cur on the intermediate letter
                    let cand_up = cur.respell(1);
                    let cand_dn = cur.respell(-1);
                    if cand_up.diatonic_index() == prev.diatonic_index() + 1 && cand_up.alter().abs() <= 2 {
                        out[i] = cand_up;
                    } else if cand_dn.diatonic_index() == prev.diatonic_index() + 1 && cand_dn.alter().abs() <= 2 {
                        out[i] = cand_dn;
                    }
                }
            } else if d1 == -1 && d2 == -1 {
                // Descending chromatic passing tone (e.g. D -> ? -> C): prefer flat if <= 1 alter.
                let dia_span = prev.diatonic_index() - next.diatonic_index();
                if dia_span == 1 && cur.alter() > 0 {
                    let cand = cur.respell(1);
                    if cand.alter().abs() <= 1 {
                        out[i] = cand;
                    }
                } else if dia_span == 2 && cur.diatonic_index() != next.diatonic_index() + 1 {
                    let cand_up = cur.respell(1);
                    let cand_dn = cur.respell(-1);
                    if cand_up.diatonic_index() == next.diatonic_index() + 1 && cand_up.alter().abs() <= 2 {
                        out[i] = cand_up;
                    } else if cand_dn.diatonic_index() == next.diatonic_index() + 1 && cand_dn.alter().abs() <= 2 {
                        out[i] = cand_dn;
                    }
                }
            }
        }
    }

    Ok(out)
}

/// Respell an entire `Timeline<Pitch>` contextually using Meredith's `PS13s1` algorithm.
pub fn spell_timeline(tl: &Timeline<Pitch>, cfg: &Ps13Config) -> Timeline<Pitch> {
    let evs = tl.events();
    if evs.is_empty() {
        return Timeline::default();
    }
    let midi_notes: Vec<(u8, f64)> = evs
        .iter()
        .map(|ev| {
            let m = ev.value.midi().unwrap_or(60);
            (m, ev.duration.to_f64().max(0.05))
        })
        .collect();
    let spelled = spell_midi_notes(&midi_notes, cfg).unwrap_or_else(|_| {
        evs.iter().map(|e| e.value).collect()
    });
    let new_events: Vec<TimedEvent<Pitch>> = evs
        .iter()
        .zip(spelled)
        .map(|(ev, p)| TimedEvent::new(ev.onset, ev.duration, p))
        .collect();
    Timeline::from_events(new_events)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_midis(names: &[&str]) -> Vec<(u8, f64)> {
        names
            .iter()
            .map(|s| {
                let p: Pitch = s.parse().unwrap();
                (p.midi().unwrap(), 1.0)
            })
            .collect()
    }

    #[test]
    fn ps13_spells_csharp_minor_and_eb_major_accurately() {
        // C# minor phrase (Bach WTC style)
        let cs_expected = [
            "C#4", "D#4", "E4", "F#4", "G#4", "A4", "G#4", "F#4", "E4", "D#4", "C#4",
            "G#3", "C#4", "E4", "G#4", "F#4", "D#4", "B3", "C#4",
        ];
        let spelled_cs = spell_midi_notes(&to_midis(&cs_expected), &Ps13Config::default()).unwrap();
        let cs_names: Vec<String> = spelled_cs.iter().map(|p| p.to_string()).collect();
        assert_eq!(cs_names, cs_expected);

        // Eb major phrase
        let eb_expected = [
            "Eb4", "G4", "Bb4", "Ab4", "F4", "D4", "Eb4", "Bb3", "C4", "D4", "Eb4",
            "F4", "G4", "Ab4", "Bb4", "Ab4", "G4", "F4", "Eb4",
        ];
        let spelled_eb = spell_midi_notes(&to_midis(&eb_expected), &Ps13Config::default()).unwrap();
        let eb_names: Vec<String> = spelled_eb.iter().map(|p| p.to_string()).collect();
        assert_eq!(eb_names, eb_expected);
    }

    #[test]
    fn ps13_tracks_modulation_and_stage2_neighbor_cleanup() {
        // Modulating sequence: A major (F#, C#, G#) -> Ab major (Ab, Bb, Db, Eb)
        let a_maj = ["A4", "B4", "C#5", "D5", "E5", "F#5", "G#5", "A5", "E5", "C#5", "A4"];
        let ab_maj = ["Ab4", "Bb4", "C5", "Db5", "Eb5", "F5", "G5", "Ab5", "Eb5", "C5", "Ab4"];
        let mut expected = Vec::new();
        expected.extend_from_slice(&a_maj);
        expected.extend_from_slice(&a_maj);
        expected.extend_from_slice(&ab_maj);
        expected.extend_from_slice(&ab_maj);

        let cfg = Ps13Config {
            k_pre: 6,
            k_post: 10,
            duration_weighted: true,
            stage2_cleanup: true,
        };
        let spelled = spell_midi_notes(&to_midis(&expected), &cfg).unwrap();
        let matches = spelled
            .iter()
            .zip(expected.iter())
            .filter(|(p, e)| p.to_string() == **e)
            .count();
        let acc = matches as f64 / expected.len() as f64;
        assert!(
            acc >= 0.95,
            "expected >=95% spelling accuracy across A major -> Ab major modulation, got {:.1}% ({:?})",
            acc * 100.0,
            spelled.iter().map(|p| p.to_string()).collect::<Vec<_>>()
        );

        // Stage-2 lower neighbor check: C#4 -> B#3 -> C#4 in C# minor context
        let neighbor_seq = ["C#4", "E4", "G#4", "C#4", "B#3", "C#4", "D#4", "E4", "G#4", "C#4"];
        let spelled_n = spell_midi_notes(&to_midis(&neighbor_seq), &Ps13Config::default()).unwrap();
        assert_eq!(spelled_n[4].to_string(), "B#3");
    }
}
