//! Spelled scales, modal rotations, scale catalog, and pitch-class scale matching.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::TheoryError;
use crate::pcset::PCSet;
use crate::pitch::{Interval, Pitch, SpelledPitchClass, SpellingPreference};

/// Scale definition preserving exact interval spelling (never semitone-only).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ScaleSpec {
    pub name: String,
    pub aliases: Vec<String>,
    pub intervals: Vec<Interval>,
}

impl ScaleSpec {
    pub fn new(
        name: impl Into<String>,
        aliases: &[&str],
        intervals: Vec<Interval>,
    ) -> Self {
        Self {
            name: name.into(),
            aliases: aliases.iter().map(|s| (*s).to_string()).collect(),
            intervals,
        }
    }

    /// Look up a built-in scale by canonical name or alias (case- and separator-insensitive).
    pub fn lookup(name: &str) -> Result<Self, TheoryError> {
        let key = normalize_name(name);
        for spec in builtin_catalog() {
            if normalize_name(&spec.name) == key
                || spec.aliases.iter().any(|a| normalize_name(a) == key)
            {
                return Ok(spec);
            }
        }
        Err(TheoryError::UnknownScale(name.to_string()))
    }

    pub fn len(&self) -> usize {
        self.intervals.len()
    }

    pub fn is_empty(&self) -> bool {
        self.intervals.is_empty()
    }
}

fn normalize_name(s: &str) -> String {
    s.trim()
        .to_ascii_lowercase()
        .replace(['-', ' '], "_")
}

/// Built-in catalog of tonal, modal, symmetric, pentatonic, and bebop scales.
pub fn builtin_catalog() -> Vec<ScaleSpec> {
    use Interval as I;
    vec![
        // Diatonic modes
        ScaleSpec::new(
            "major",
            &["ionian", "maj"],
            vec![I::P1, I::MAJOR_2, I::MAJOR_3, I::P4, I::P5, I::MAJOR_6, I::MAJOR_7],
        ),
        ScaleSpec::new(
            "dorian",
            &["dor"],
            vec![I::P1, I::MAJOR_2, I::MINOR_3, I::P4, I::P5, I::MAJOR_6, I::MINOR_7],
        ),
        ScaleSpec::new(
            "phrygian",
            &["phryg"],
            vec![I::P1, I::MINOR_2, I::MINOR_3, I::P4, I::P5, I::MINOR_6, I::MINOR_7],
        ),
        ScaleSpec::new(
            "lydian",
            &["lyd"],
            vec![I::P1, I::MAJOR_2, I::MAJOR_3, I::AUG_4, I::P5, I::MAJOR_6, I::MAJOR_7],
        ),
        ScaleSpec::new(
            "mixolydian",
            &["mixo", "dominant"],
            vec![I::P1, I::MAJOR_2, I::MAJOR_3, I::P4, I::P5, I::MAJOR_6, I::MINOR_7],
        ),
        ScaleSpec::new(
            "minor",
            &["aeolian", "natural_minor", "min"],
            vec![I::P1, I::MAJOR_2, I::MINOR_3, I::P4, I::P5, I::MINOR_6, I::MINOR_7],
        ),
        ScaleSpec::new(
            "locrian",
            &["loc"],
            vec![I::P1, I::MINOR_2, I::MINOR_3, I::P4, I::DIM_5, I::MINOR_6, I::MINOR_7],
        ),
        // Melodic minor & modes
        ScaleSpec::new(
            "melodic_minor",
            &["jazz_minor", "mel_min"],
            vec![I::P1, I::MAJOR_2, I::MINOR_3, I::P4, I::P5, I::MAJOR_6, I::MAJOR_7],
        ),
        ScaleSpec::new(
            "dorian_b2",
            &["phrygian_nat6", "assyrian"],
            vec![I::P1, I::MINOR_2, I::MINOR_3, I::P4, I::P5, I::MAJOR_6, I::MINOR_7],
        ),
        ScaleSpec::new(
            "lydian_augmented",
            &["lydian_#5"],
            vec![I::P1, I::MAJOR_2, I::MAJOR_3, I::AUG_4, I::AUG_5, I::MAJOR_6, I::MAJOR_7],
        ),
        ScaleSpec::new(
            "lydian_dominant",
            &["lydian_b7", "acoustic", "overtone"],
            vec![I::P1, I::MAJOR_2, I::MAJOR_3, I::AUG_4, I::P5, I::MAJOR_6, I::MINOR_7],
        ),
        ScaleSpec::new(
            "mixolydian_b6",
            &["hindu", "aeolian_dominant"],
            vec![I::P1, I::MAJOR_2, I::MAJOR_3, I::P4, I::P5, I::MINOR_6, I::MINOR_7],
        ),
        ScaleSpec::new(
            "locrian_nat2",
            &["half_diminished", "aeolian_b5"],
            vec![I::P1, I::MAJOR_2, I::MINOR_3, I::P4, I::DIM_5, I::MINOR_6, I::MINOR_7],
        ),
        ScaleSpec::new(
            "altered",
            &["super_locrian", "diminished_whole_tone", "alt"],
            vec![I::P1, I::MINOR_2, I::AUG_2, I::MAJOR_3, I::DIM_5, I::MINOR_6, I::MINOR_7],
        ),
        // Harmonic minor & harmonic major
        ScaleSpec::new(
            "harmonic_minor",
            &["harm_min"],
            vec![I::P1, I::MAJOR_2, I::MINOR_3, I::P4, I::P5, I::MINOR_6, I::MAJOR_7],
        ),
        ScaleSpec::new(
            "phrygian_dominant",
            &["spanish_phrygian", "mixolydian_b9_b13", "freygish"],
            vec![I::P1, I::MINOR_2, I::MAJOR_3, I::P4, I::P5, I::MINOR_6, I::MINOR_7],
        ),
        ScaleSpec::new(
            "harmonic_major",
            &["harm_maj"],
            vec![I::P1, I::MAJOR_2, I::MAJOR_3, I::P4, I::P5, I::MINOR_6, I::MAJOR_7],
        ),
        // Pentatonic & blues
        ScaleSpec::new(
            "major_pentatonic",
            &["maj_pent", "pentatonic"],
            vec![I::P1, I::MAJOR_2, I::MAJOR_3, I::P5, I::MAJOR_6],
        ),
        ScaleSpec::new(
            "minor_pentatonic",
            &["min_pent"],
            vec![I::P1, I::MINOR_3, I::P4, I::P5, I::MINOR_7],
        ),
        ScaleSpec::new(
            "blues",
            &["minor_blues"],
            vec![I::P1, I::MINOR_3, I::P4, I::DIM_5, I::P5, I::MINOR_7],
        ),
        // Symmetric
        ScaleSpec::new(
            "whole_tone",
            &["wt"],
            vec![I::P1, I::MAJOR_2, I::MAJOR_3, I::AUG_4, I::AUG_5, I::MINOR_7],
        ),
        ScaleSpec::new(
            "half_whole_diminished",
            &["diminished_hw", "dominant_diminished", "octatonic_hw"],
            vec![
                I::P1, I::MINOR_2, I::MINOR_3, I::MAJOR_3,
                I::AUG_4, I::P5, I::MAJOR_6, I::MINOR_7,
            ],
        ),
        ScaleSpec::new(
            "whole_half_diminished",
            &["diminished_wh", "octatonic_wh"],
            vec![
                I::P1, I::MAJOR_2, I::MINOR_3, I::P4,
                I::DIM_5, I::MINOR_6, I::MAJOR_6, I::MAJOR_7,
            ],
        ),
        ScaleSpec::new(
            "augmented",
            &["hexatonic"],
            vec![I::P1, I::MINOR_3, I::MAJOR_3, I::P5, I::AUG_5, I::MAJOR_7],
        ),
        // Classic 8-note bebop scales
        ScaleSpec::new(
            "bebop_dominant",
            &["bebop_mixolydian"],
            vec![
                I::P1, I::MAJOR_2, I::MAJOR_3, I::P4,
                I::P5, I::MAJOR_6, I::MINOR_7, I::MAJOR_7,
            ],
        ),
        ScaleSpec::new(
            "bebop_major",
            &["major_6th_diminished"],
            vec![
                I::P1, I::MAJOR_2, I::MAJOR_3, I::P4,
                I::P5, I::MINOR_6, I::MAJOR_6, I::MAJOR_7,
            ],
        ),
        ScaleSpec::new(
            "bebop_minor",
            &["bebop_dorian"],
            vec![
                I::P1, I::MAJOR_2, I::MINOR_3, I::MAJOR_3,
                I::P4, I::P5, I::MAJOR_6, I::MINOR_7,
            ],
        ),
    ]
}

/// Concrete rooted scale with exact pitch spelling.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Scale {
    pub tonic: SpelledPitchClass,
    pub spec: ScaleSpec,
}

impl Scale {
    pub fn new(tonic: SpelledPitchClass, spec: ScaleSpec) -> Self {
        Self { tonic, spec }
    }

    pub fn from_name(tonic: SpelledPitchClass, scale_name: &str) -> Result<Self, TheoryError> {
        Ok(Self {
            tonic,
            spec: ScaleSpec::lookup(scale_name)?,
        })
    }

    /// Parse strings like `"C major"`, `"Bb lydian_dominant"`, `"F# harmonic_minor"`.
    pub fn parse(input: &str) -> Result<Self, TheoryError> {
        let trimmed = input.trim();
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let root_str = parts
            .next()
            .ok_or_else(|| TheoryError::parse(input, 0, "empty scale string"))?;
        let name_str = parts
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("major");
        let tonic: SpelledPitchClass = root_str.parse()?;
        Self::from_name(tonic, name_str)
    }

    /// Spelled pitch classes of the scale in ascending order from the tonic.
    pub fn pitch_classes(&self) -> Vec<SpelledPitchClass> {
        self.spec
            .intervals
            .iter()
            .map(|&iv| self.tonic.transpose(iv))
            .collect()
    }

    /// Enharmonic-invariant 12-bit pitch-class set.
    pub fn pcset(&self) -> PCSet {
        PCSet::from_pcs(self.pitch_classes().into_iter().map(SpelledPitchClass::chroma))
    }

    /// 1-indexed scale degree (wraps cyclically; e.g., `degree(1) == tonic`, `degree(8) == tonic`).
    pub fn degree(&self, n: i32) -> Result<SpelledPitchClass, TheoryError> {
        if n == 0 || self.spec.is_empty() {
            return Err(TheoryError::InvalidDegree(n));
        }
        let len = self.spec.len() as i32;
        let idx = if n > 0 {
            (n - 1).rem_euclid(len) as usize
        } else {
            n.rem_euclid(len) as usize
        };
        Ok(self.tonic.transpose(self.spec.intervals[idx]))
    }

    /// Find 1-indexed degree of a pitch class (exact spelling first, then enharmonic fallback).
    pub fn degree_of(&self, spc: SpelledPitchClass) -> Option<usize> {
        let pcs = self.pitch_classes();
        pcs.iter()
            .position(|&p| p == spc)
            .or_else(|| pcs.iter().position(|&p| p.is_enharmonic(spc)))
            .map(|i| i + 1)
    }

    /// Rotate to the 1-indexed modal degree (`mode(2)` of C major = D dorian).
    pub fn mode(&self, degree: usize) -> Result<Self, TheoryError> {
        let n = self.spec.len();
        if degree == 0 || degree > n {
            return Err(TheoryError::InvalidDegree(degree as i32));
        }
        let idx = degree - 1;
        let base_iv = self.spec.intervals[idx];
        let new_tonic = self.tonic.transpose(base_iv);
        let mut new_intervals = Vec::with_capacity(n);
        for offset in 0..n {
            let cur = self.spec.intervals[(idx + offset) % n];
            let mut iv = cur - base_iv;
            if iv.semitones() < 0 {
                iv = iv + Interval::P8;
            }
            new_intervals.push(iv);
        }
        let mode_name = format!("{} mode {}", self.spec.name, degree);
        Ok(Self {
            tonic: new_tonic,
            spec: ScaleSpec::new(mode_name, &[], new_intervals),
        })
    }

    /// Generate all spelled pitches of this scale within `[low, high]` inclusive.
    pub fn pitches_in_range(&self, low: Pitch, high: Pitch) -> Vec<Pitch> {
        if low > high {
            return Vec::new();
        }
        let low_oct = low.octave() - 1;
        let high_oct = high.octave() + 1;
        let mut out = Vec::new();
        for oct in low_oct..=high_oct {
            let root = self.tonic.in_octave(oct);
            for &iv in &self.spec.intervals {
                let p = root + iv;
                if p >= low && p <= high {
                    out.push(p);
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }

    /// Ascending one-octave spelled pitches starting at `start_octave` (includes upper octave tonic).
    pub fn one_octave(&self, start_octave: i16) -> Vec<Pitch> {
        let root = self.tonic.in_octave(start_octave);
        let mut out: Vec<Pitch> = self.spec.intervals.iter().map(|&iv| root + iv).collect();
        out.push(root + Interval::P8);
        out
    }

    pub fn transpose(&self, interval: Interval) -> Self {
        Self {
            tonic: self.tonic.transpose(interval),
            spec: self.spec.clone(),
        }
    }
}

impl fmt::Display for Scale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.tonic, self.spec.name)
    }
}

/// Result of matching a `PCSet` against the scale catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScaleMatch {
    pub scale: Scale,
    pub exact: bool,
    pub extra_tones: usize,
}

/// Detect catalog scales containing `pcs` (exact matches first, then tightest supersets).
pub fn detect_scales(pcs: PCSet, tonic: Option<SpelledPitchClass>) -> Vec<ScaleMatch> {
    if pcs.is_empty() {
        return Vec::new();
    }
    let catalog = builtin_catalog();
    let tonics: Vec<SpelledPitchClass> = match tonic {
        Some(t) => vec![t],
        None => (0..12u8)
            .map(|c| SpelledPitchClass::from_chroma(c, SpellingPreference::Neutral))
            .collect(),
    };
    let mut matches = Vec::new();
    for t in tonics {
        for spec in &catalog {
            let scale = Scale::new(t, spec.clone());
            let spcs = scale.pcset();
            if pcs.is_subset_of(spcs) {
                let extra = spcs.len() - pcs.len();
                matches.push(ScaleMatch {
                    scale,
                    exact: extra == 0,
                    extra_tones: extra,
                });
            }
        }
    }
    matches.sort_by_key(|m| (!m.exact, m.extra_tones, m.scale.spec.len()));
    matches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_spelling_and_modes() {
        let c_maj = Scale::parse("C major").unwrap();
        let names: Vec<String> = c_maj.pitch_classes().iter().map(|p| p.to_string()).collect();
        assert_eq!(names, vec!["C", "D", "E", "F", "G", "A", "B"]);

        let d_dor = c_maj.mode(2).unwrap();
        let d_names: Vec<String> = d_dor.pitch_classes().iter().map(|p| p.to_string()).collect();
        assert_eq!(d_names, vec!["D", "E", "F", "G", "A", "B", "C"]);

        let db_lyd_dom = Scale::parse("Db lydian_dominant").unwrap();
        let lnames: Vec<String> = db_lyd_dom.pitch_classes().iter().map(|p| p.to_string()).collect();
        assert_eq!(lnames, vec!["Db", "Eb", "F", "G", "Ab", "Bb", "Cb"]);
    }
}
