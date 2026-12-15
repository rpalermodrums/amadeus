//! Voicing spreads (`close`, `drop2`, `drop3`, `drop24`, `spread`), vertical diagnostics,
//! voice-leading geometry, and Neo-Riemannian transformations.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::chords::{Chord, ChordQuality};
use crate::error::TheoryError;
use crate::pitch::{Interval, Pitch};

/// Strictly ascending sequence of spelled pitches representing a realized vertical voicing.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Voicing {
    pitches: Vec<Pitch>,
}

impl Voicing {
    /// Construct a `Voicing`, sorting pitches low-to-high and removing exact duplicates.
    pub fn new(mut pitches: Vec<Pitch>) -> Result<Self, TheoryError> {
        if pitches.is_empty() {
            return Err(TheoryError::InvalidVoicing(
                "voicing must contain at least one pitch".into(),
            ));
        }
        pitches.sort();
        pitches.dedup();
        Ok(Self { pitches })
    }

    /// Construct from a `Chord`'s default realization anchored at `root_octave`.
    pub fn from_chord(chord: &Chord, root_octave: i16) -> Result<Self, TheoryError> {
        Self::new(chord.default_voicing(root_octave))
    }

    pub fn pitches(&self) -> &[Pitch] {
        &self.pitches
    }

    pub fn len(&self) -> usize {
        self.pitches.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pitches.is_empty()
    }

    pub fn bottom(&self) -> Pitch {
        self.pitches[0]
    }

    pub fn top(&self) -> Pitch {
        self.pitches[self.pitches.len() - 1]
    }

    pub fn span_semitones(&self) -> i16 {
        self.top().semitones() - self.bottom().semitones()
    }

    pub fn adjacent_intervals(&self) -> Vec<Interval> {
        self.pitches.windows(2).map(|w| w[1] - w[0]).collect()
    }

    /// Pack all voices into compact closed position above the current bottom pitch.
    pub fn close(&self) -> Self {
        let base = self.pitches[0];
        let mut out = vec![base];
        for &p in &self.pitches[1..] {
            let mut cur = p;
            while cur.semitones() - base.semitones() >= 12 {
                cur = cur - Interval::P8;
            }
            while cur.semitones() <= base.semitones() {
                cur = cur + Interval::P8;
            }
            if !out.iter().any(|x| x.is_enharmonic(cur)) {
                out.push(cur);
            }
        }
        out.sort();
        Self { pitches: out }
    }

    /// Invert voicing by `steps` (`+1` moves lowest voice up an octave; `-1` moves highest down).
    pub fn invert(&self, steps: i32) -> Self {
        let mut pitches = self.pitches.clone();
        if pitches.len() <= 1 || steps == 0 {
            return Self { pitches };
        }
        // Clamp steps to a safe musical octave span so extreme values (including `i32::MIN`)
        // never overflow `-steps` or `Pitch::octave`.
        let max_steps = (pitches.len() as i64) * 16;
        let clamped = (steps as i64).clamp(-max_steps, max_steps);
        if clamped > 0 {
            for _ in 0..clamped {
                let mut low = pitches.remove(0);
                let high_semi = pitches[pitches.len() - 1].semitones();
                while low.semitones() <= high_semi && low.octave() < 1000 {
                    low = low + Interval::P8;
                }
                pitches.push(low);
            }
        } else {
            for _ in 0..(-clamped) {
                let mut high = pitches.pop().unwrap();
                let low_semi = pitches[0].semitones();
                while high.semitones() >= low_semi && high.octave() > -1000 {
                    high = high - Interval::P8;
                }
                pitches.insert(0, high);
            }
        }
        pitches.sort();
        Self { pitches }
    }

    /// Drop-2 voicing: drops the 2nd-from-top voice down an octave (requires >= 4 voices).
    pub fn drop2(&self) -> Result<Self, TheoryError> {
        if self.pitches.len() < 4 {
            return Err(TheoryError::InvalidVoicing(
                "drop2 requires at least 4 voices".into(),
            ));
        }
        let mut p = self.pitches.clone();
        let idx = p.len() - 2;
        p[idx] = p[idx] - Interval::P8;
        Self::new(p)
    }

    /// Drop-3 voicing: drops the 3rd-from-top voice down an octave (requires >= 4 voices).
    pub fn drop3(&self) -> Result<Self, TheoryError> {
        if self.pitches.len() < 4 {
            return Err(TheoryError::InvalidVoicing(
                "drop3 requires at least 4 voices".into(),
            ));
        }
        let mut p = self.pitches.clone();
        let idx = p.len() - 3;
        p[idx] = p[idx] - Interval::P8;
        Self::new(p)
    }

    /// Drop-2+4 voicing: drops both 2nd- and 4th-from-top voices down an octave (requires >= 4 voices).
    pub fn drop24(&self) -> Result<Self, TheoryError> {
        if self.pitches.len() < 4 {
            return Err(TheoryError::InvalidVoicing(
                "drop24 requires at least 4 voices".into(),
            ));
        }
        let mut p = self.pitches.clone();
        let n = p.len();
        p[n - 2] = p[n - 2] - Interval::P8;
        p[n - 4] = p[n - 4] - Interval::P8;
        Self::new(p)
    }

    /// Open piano spread: drops bottom voice down an octave if voicing is tighter than an octave.
    pub fn spread(&self) -> Self {
        if self.pitches.len() >= 4 && self.span_semitones() < 12 {
            self.drop2().unwrap_or_else(|_| self.clone())
        } else {
            self.clone()
        }
    }

    pub fn transpose(&self, interval: Interval) -> Self {
        Self {
            pitches: self.pitches.iter().map(|&p| p + interval).collect(),
        }
    }

    /// Indices `(lower_idx, upper_idx)` of any exact minor-9th (`13`-semitone) rubs in the voicing.
    pub fn minor_ninth_rubs(&self) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        for i in 0..self.pitches.len() {
            for j in (i + 1)..self.pitches.len() {
                if self.pitches[j].semitones() - self.pitches[i].semitones() == 13 {
                    out.push((i, j));
                }
            }
        }
        out
    }

    /// Check adjacent lower intervals against standard jazz-piano Low Interval Limits (LIL).
    pub fn low_interval_violations(&self, profile: LowIntervalProfile) -> Vec<LowIntervalViolation> {
        if profile == LowIntervalProfile::None {
            return Vec::new();
        }
        let mut out = Vec::new();
        for (i, w) in self.pitches.windows(2).enumerate() {
            let Some(low_midi) = w[0].midi() else { continue };
            let span = (w[1].semitones() - w[0].semitones()).max(0) as u8;
            let min_midi = match (profile, span) {
                (LowIntervalProfile::JazzPiano, 1) => Some(52), // m2 >= E3
                (LowIntervalProfile::JazzPiano, 2) => Some(50), // M2 >= D3
                (LowIntervalProfile::JazzPiano, 3) => Some(48), // m3 >= C3
                (LowIntervalProfile::JazzPiano, 4) => Some(46), // M3 >= Bb2
                (LowIntervalProfile::JazzPiano, 5) => Some(46), // P4 >= Bb2
                (LowIntervalProfile::JazzPiano, 6) => Some(47), // TT >= B2
                (LowIntervalProfile::JazzPiano, 7) => Some(41), // P5 >= F2
                (LowIntervalProfile::JazzPiano, 8) => Some(43), // m6 >= G2
                (LowIntervalProfile::JazzPiano, 9) => Some(41), // M6 >= F2
                (LowIntervalProfile::JazzPiano, 10) => Some(41), // m7 >= F2
                (LowIntervalProfile::JazzPiano, 11) => Some(41), // M7 >= F2
                _ => None,
            };
            if let Some(limit) = min_midi {
                if low_midi < limit {
                    out.push(LowIntervalViolation {
                        lower_index: i,
                        upper_index: i + 1,
                        interval_semitones: span,
                        lower_midi: low_midi,
                        limit_midi: limit,
                    });
                }
            }
        }
        out
    }
}

impl fmt::Display for Voicing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[")?;
        for (i, p) in self.pitches.iter().enumerate() {
            if i > 0 {
                write!(f, " ")?;
            }
            write!(f, "{p}")?;
        }
        write!(f, "]")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum LowIntervalProfile {
    #[default]
    JazzPiano,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LowIntervalViolation {
    pub lower_index: usize,
    pub upper_index: usize,
    pub interval_semitones: u8,
    pub lower_midi: u8,
    pub limit_midi: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoiceLeadingReport {
    pub l1_semitones: u32,
    pub l2_distance: f64,
    pub max_leap: u16,
    pub common_tones: usize,
    pub voice_motions: Vec<i16>,
    pub contrary_pairs: usize,
    pub parallel_pairs: usize,
    pub similar_pairs: usize,
    pub oblique_pairs: usize,
    pub parallel_fifths: usize,
    pub parallel_octaves: usize,
}

/// Analyze voice leading between two voicings (monotonic pairing when sizes match, nearest-voice fallback otherwise).
pub fn analyze_voice_leading(v1: &Voicing, v2: &Voicing) -> VoiceLeadingReport {
    let p1 = v1.pitches();
    let p2 = v2.pitches();

    let motions: Vec<i16> = if p1.len() == p2.len() {
        p1.iter()
            .zip(p2.iter())
            .map(|(a, b)| b.semitones() - a.semitones())
            .collect()
    } else {
        p2.iter()
            .map(|b| {
                p1.iter()
                    .map(|a| b.semitones() - a.semitones())
                    .min_by_key(|d| d.abs())
                    .unwrap_or(0)
            })
            .collect()
    };

    let l1_semitones: u32 = motions.iter().map(|d| d.unsigned_abs() as u32).sum();
    let l2_sq: f64 = motions.iter().map(|&d| (d as f64) * (d as f64)).sum();
    let l2_distance = l2_sq.sqrt();
    let max_leap = motions.iter().map(|d| d.unsigned_abs()).max().unwrap_or(0);
    let common_tones = motions.iter().filter(|&&d| d == 0).count();

    let mut contrary_pairs = 0;
    let mut parallel_pairs = 0;
    let mut similar_pairs = 0;
    let mut oblique_pairs = 0;
    let mut parallel_fifths = 0;
    let mut parallel_octaves = 0;

    if p1.len() == p2.len() {
        for i in 0..motions.len() {
            for j in (i + 1)..motions.len() {
                let di = motions[i];
                let dj = motions[j];
                if di == 0 && dj == 0 {
                    continue;
                }
                if di == 0 || dj == 0 {
                    oblique_pairs += 1;
                } else if di.signum() != dj.signum() {
                    contrary_pairs += 1;
                } else if di == dj {
                    parallel_pairs += 1;
                    let iv1 = (p1[j].semitones() - p1[i].semitones()).rem_euclid(12);
                    let iv2 = (p2[j].semitones() - p2[i].semitones()).rem_euclid(12);
                    if iv1 == 7 && iv2 == 7 {
                        parallel_fifths += 1;
                    }
                    if iv1 == 0 && iv2 == 0 {
                        parallel_octaves += 1;
                    }
                } else {
                    similar_pairs += 1;
                }
            }
        }
    }

    VoiceLeadingReport {
        l1_semitones,
        l2_distance,
        max_leap,
        common_tones,
        voice_motions: motions,
        contrary_pairs,
        parallel_pairs,
        similar_pairs,
        oblique_pairs,
        parallel_fifths,
        parallel_octaves,
    }
}

/// Standard Neo-Riemannian triad transformations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NeoRiemannianOp {
    /// Parallel: C major <-> C minor
    P,
    /// Leittonwechsel (Leading-tone exchange): C major <-> E minor
    L,
    /// Relative: C major <-> A minor
    R,
    /// Nebenverwandt (R-L-P): C major <-> F minor
    N,
    /// Slide (L-P-R): C major <-> C# minor
    S,
    /// Hexatonic pole (L-P-L): C major <-> Ab minor
    H,
}

/// Apply a Neo-Riemannian transformation to a Major or Minor triad.
pub fn apply_neo_riemannian(chord: &Chord, op: NeoRiemannianOp) -> Result<Chord, TheoryError> {
    match op {
        NeoRiemannianOp::P => match chord.quality {
            ChordQuality::Major => Ok(Chord::new(chord.root, ChordQuality::Minor)),
            ChordQuality::Minor => Ok(Chord::new(chord.root, ChordQuality::Major)),
            _ => Err(TheoryError::InvalidVoicing(
                "Neo-Riemannian operations require a Major or Minor triad".into(),
            )),
        },
        NeoRiemannianOp::L => match chord.quality {
            ChordQuality::Major => Ok(Chord::new(
                chord.root.transpose(Interval::MAJOR_3),
                ChordQuality::Minor,
            )),
            ChordQuality::Minor => Ok(Chord::new(
                chord.root.transpose(-Interval::MAJOR_3),
                ChordQuality::Major,
            )),
            _ => Err(TheoryError::InvalidVoicing(
                "Neo-Riemannian operations require a Major or Minor triad".into(),
            )),
        },
        NeoRiemannianOp::R => match chord.quality {
            ChordQuality::Major => Ok(Chord::new(
                chord.root.transpose(Interval::MAJOR_6),
                ChordQuality::Minor,
            )),
            ChordQuality::Minor => Ok(Chord::new(
                chord.root.transpose(Interval::MINOR_3),
                ChordQuality::Major,
            )),
            _ => Err(TheoryError::InvalidVoicing(
                "Neo-Riemannian operations require a Major or Minor triad".into(),
            )),
        },
        NeoRiemannianOp::N => {
            let c1 = apply_neo_riemannian(chord, NeoRiemannianOp::R)?;
            let c2 = apply_neo_riemannian(&c1, NeoRiemannianOp::L)?;
            apply_neo_riemannian(&c2, NeoRiemannianOp::P)
        }
        NeoRiemannianOp::S => {
            let c1 = apply_neo_riemannian(chord, NeoRiemannianOp::L)?;
            let c2 = apply_neo_riemannian(&c1, NeoRiemannianOp::P)?;
            apply_neo_riemannian(&c2, NeoRiemannianOp::R)
        }
        NeoRiemannianOp::H => {
            let c1 = apply_neo_riemannian(chord, NeoRiemannianOp::L)?;
            let c2 = apply_neo_riemannian(&c1, NeoRiemannianOp::P)?;
            apply_neo_riemannian(&c2, NeoRiemannianOp::L)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drop2_and_voice_leading() {
        let c6: Chord = "C6".parse().unwrap();
        let close = Voicing::from_chord(&c6, 4).unwrap().close();
        assert_eq!(close.to_string(), "[C4 E4 G4 A4]");

        let d2 = close.drop2().unwrap();
        assert_eq!(d2.to_string(), "[G3 C4 E4 A4]");

        let d3 = close.drop3().unwrap();
        assert_eq!(d3.to_string(), "[E3 C4 G4 A4]");

        // Stepwise contrary motion check: [C4 E4 G4 A4] -> [B3 F4 Ab4 D5]
        let v2 = Voicing::new(vec![
            "B3".parse().unwrap(),
            "F4".parse().unwrap(),
            "Ab4".parse().unwrap(),
            "D5".parse().unwrap(),
        ])
        .unwrap();
        let report = analyze_voice_leading(&close, &v2);
        assert!(report.contrary_pairs >= 3);
    }

    #[test]
    fn neo_riemannian_involutions() {
        let c: Chord = "C".parse().unwrap();
        for op in [
            NeoRiemannianOp::P,
            NeoRiemannianOp::L,
            NeoRiemannianOp::R,
            NeoRiemannianOp::N,
            NeoRiemannianOp::S,
            NeoRiemannianOp::H,
        ] {
            let once = apply_neo_riemannian(&c, op).unwrap();
            let twice = apply_neo_riemannian(&once, op).unwrap();
            assert_eq!(twice.pcset(), c.pcset(), "op {op:?} must be an involution");
        }
        assert_eq!(apply_neo_riemannian(&c, NeoRiemannianOp::L).unwrap().to_string(), "Em");
        assert_eq!(apply_neo_riemannian(&c, NeoRiemannianOp::R).unwrap().to_string(), "Am");
        assert_eq!(apply_neo_riemannian(&c, NeoRiemannianOp::P).unwrap().to_string(), "Cm");
    }
}
