//! Musical keys, key signatures, diatonic harmonization, and key-aware MIDI spelling.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::chords::{Chord, ChordQuality};
use crate::error::TheoryError;
use crate::pitch::{Interval, Pitch, SpelledPitchClass, SpellingPreference};
use crate::scales::Scale;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KeyMode {
    Major,
    Minor,
    HarmonicMinor,
    MelodicMinor,
    Dorian,
    Phrygian,
    Lydian,
    Mixolydian,
    Locrian,
}

impl KeyMode {
    pub fn scale_name(self) -> &'static str {
        match self {
            KeyMode::Major => "major",
            KeyMode::Minor => "minor",
            KeyMode::HarmonicMinor => "harmonic_minor",
            KeyMode::MelodicMinor => "melodic_minor",
            KeyMode::Dorian => "dorian",
            KeyMode::Phrygian => "phrygian",
            KeyMode::Lydian => "lydian",
            KeyMode::Mixolydian => "mixolydian",
            KeyMode::Locrian => "locrian",
        }
    }

    /// Fifths offset from this mode's tonic to its relative major key signature.
    pub const fn relative_major_fifths_offset(self) -> i16 {
        match self {
            KeyMode::Major => 0,
            KeyMode::Minor | KeyMode::HarmonicMinor | KeyMode::MelodicMinor => -3,
            KeyMode::Dorian => -2,
            KeyMode::Phrygian => -4,
            KeyMode::Lydian => 1,
            KeyMode::Mixolydian => -1,
            KeyMode::Locrian => -5,
        }
    }
}

impl fmt::Display for KeyMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.scale_name())
    }
}

/// A tonal center and mode with exact key signature and diatonic chord structure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Key {
    pub tonic: SpelledPitchClass,
    pub mode: KeyMode,
}

impl Key {
    pub const fn new(tonic: SpelledPitchClass, mode: KeyMode) -> Self {
        Self { tonic, mode }
    }

    pub const fn major(tonic: SpelledPitchClass) -> Self {
        Self {
            tonic,
            mode: KeyMode::Major,
        }
    }

    pub const fn minor(tonic: SpelledPitchClass) -> Self {
        Self {
            tonic,
            mode: KeyMode::Minor,
        }
    }

    /// Key signature accidental count (`> 0` sharps, `< 0` flats; C major = `0`, G major = `+1`, F major = `-1`).
    pub const fn signature_fifths(self) -> i16 {
        self.tonic.fifths() + self.mode.relative_major_fifths_offset()
    }

    /// Ordered accidentals in this key signature (e.g. `F#, C#` for D major; `Bb, Eb` for Bb major).
    pub fn accidentals(self) -> Vec<SpelledPitchClass> {
        let sig = self.signature_fifths();
        if sig > 0 {
            (0..sig.min(7))
                .map(|i| SpelledPitchClass::from_fifths(6 + i))
                .collect()
        } else if sig < 0 {
            (0..(-sig).min(7))
                .map(|i| SpelledPitchClass::from_fifths(-2 - i))
                .collect()
        } else {
            Vec::new()
        }
    }

    /// Underlying spelled `Scale` for this key.
    pub fn scale(self) -> Scale {
        Scale::from_name(self.tonic, self.mode.scale_name())
            .expect("built-in KeyMode scale must exist")
    }

    /// Relative Major ↔ Natural Minor key sharing the same key signature.
    pub fn relative(self) -> Self {
        match self.mode {
            KeyMode::Major => Self::minor(self.tonic.transpose(Interval::MAJOR_6)),
            _ => Self::major(self.tonic.transpose(Interval::MINOR_3)),
        }
    }

    /// Parallel Major ↔ Natural Minor key sharing the same tonic.
    pub const fn parallel(self) -> Self {
        match self.mode {
            KeyMode::Major => Self::minor(self.tonic),
            _ => Self::major(self.tonic),
        }
    }

    /// 1-indexed diatonic triad built in thirds on scale degree `1..=7`.
    pub fn diatonic_triad(self, degree: u8) -> Result<Chord, TheoryError> {
        if degree == 0 || degree > 7 {
            return Err(TheoryError::InvalidDegree(degree as i32));
        }
        let sc = self.scale();
        let pcs = sc.pitch_classes();
        let i = (degree - 1) as usize;
        let root = pcs[i];
        let third = pcs[(i + 2) % 7];
        let fifth = pcs[(i + 4) % 7];
        let s3 = (third.chroma() as i16 - root.chroma() as i16).rem_euclid(12);
        let s5 = (fifth.chroma() as i16 - root.chroma() as i16).rem_euclid(12);
        let quality = match (s3, s5) {
            (4, 7) => ChordQuality::Major,
            (3, 7) => ChordQuality::Minor,
            (3, 6) => ChordQuality::Diminished,
            (4, 8) => ChordQuality::Augmented,
            _ => ChordQuality::Major,
        };
        Ok(Chord::new(root, quality))
    }

    /// 1-indexed diatonic seventh chord built in thirds on scale degree `1..=7`.
    pub fn diatonic_seventh(self, degree: u8) -> Result<Chord, TheoryError> {
        if degree == 0 || degree > 7 {
            return Err(TheoryError::InvalidDegree(degree as i32));
        }
        let sc = self.scale();
        let pcs = sc.pitch_classes();
        let i = (degree - 1) as usize;
        let root = pcs[i];
        let third = pcs[(i + 2) % 7];
        let fifth = pcs[(i + 4) % 7];
        let seventh = pcs[(i + 6) % 7];
        let s3 = (third.chroma() as i16 - root.chroma() as i16).rem_euclid(12);
        let s5 = (fifth.chroma() as i16 - root.chroma() as i16).rem_euclid(12);
        let s7 = (seventh.chroma() as i16 - root.chroma() as i16).rem_euclid(12);
        let quality = match (s3, s5, s7) {
            (4, 7, 11) => ChordQuality::Major7,
            (3, 7, 10) => ChordQuality::Minor7,
            (4, 7, 10) => ChordQuality::Dominant7,
            (3, 6, 10) => ChordQuality::HalfDiminished7,
            (3, 6, 9) => ChordQuality::Diminished7,
            (3, 7, 11) => ChordQuality::MinorMajor7,
            (4, 8, 11) => ChordQuality::AugmentedMajor7,
            (4, 8, 10) => ChordQuality::Augmented7,
            _ => ChordQuality::Major7,
        };
        Ok(Chord::new(root, quality))
    }

    /// Spell a MIDI note number (`0..=127`) idiomatically for this key.
    pub fn spell_midi(self, midi: u8) -> Result<Pitch, TheoryError> {
        if midi > 127 {
            return Err(TheoryError::InvalidMidi(midi as i32));
        }
        let chroma = midi % 12;
        let scale_pcs = self.scale().pitch_classes();
        if let Some(&spc) = scale_pcs.iter().find(|p| p.chroma() == chroma) {
            let mut oct = (midi as i16).div_euclid(12) - 1;
            let mut p = spc.in_octave(oct);
            while p.semitones() + 12 < midi as i16 {
                oct += 1;
                p = spc.in_octave(oct);
            }
            while p.semitones() + 12 > midi as i16 {
                oct -= 1;
                p = spc.in_octave(oct);
            }
            return Ok(p);
        }
        let pref = if self.signature_fifths() > 0 {
            SpellingPreference::Sharp
        } else if self.signature_fifths() < 0 {
            SpellingPreference::Flat
        } else {
            SpellingPreference::Neutral
        };
        Pitch::from_midi(midi, pref)
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.tonic, self.mode)
    }
}

impl FromStr for Key {
    type Err = TheoryError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return Err(TheoryError::parse(s, 0, "empty key string"));
        }
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() == 1 {
            let tok = parts[0];
            if let Some(root_s) = tok.strip_suffix('m') {
                if !root_s.is_empty() {
                    return Ok(Self::minor(root_s.parse()?));
                }
            }
            return Ok(Self::major(tok.parse()?));
        }
        let tonic: SpelledPitchClass = parts[0].parse()?;
        let mode_str = parts[1..].join("_").to_ascii_lowercase().replace('-', "_");
        let mode = match mode_str.as_str() {
            "maj" | "major" | "ionian" => KeyMode::Major,
            "min" | "minor" | "aeolian" | "natural_minor" => KeyMode::Minor,
            "harmonic_minor" | "harm_min" => KeyMode::HarmonicMinor,
            "melodic_minor" | "mel_min" | "jazz_minor" => KeyMode::MelodicMinor,
            "dorian" | "dor" => KeyMode::Dorian,
            "phrygian" | "phryg" => KeyMode::Phrygian,
            "lydian" | "lyd" => KeyMode::Lydian,
            "mixolydian" | "mixo" => KeyMode::Mixolydian,
            "locrian" | "loc" => KeyMode::Locrian,
            _ => {
                return Err(TheoryError::parse(
                    s,
                    parts[0].len(),
                    format!("unknown key mode `{mode_str}`"),
                ))
            }
        };
        Ok(Self { tonic, mode })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_signatures_and_diatonic_sevenths() {
        let c_maj: Key = "C major".parse().unwrap();
        assert_eq!(c_maj.signature_fifths(), 0);
        let sevenths: Vec<String> = (1..=7)
            .map(|d| c_maj.diatonic_seventh(d).unwrap().to_string())
            .collect();
        assert_eq!(
            sevenths,
            vec!["Cmaj7", "Dm7", "Em7", "Fmaj7", "G7", "Am7", "Bm7b5"]
        );

        let eb_maj: Key = "Eb major".parse().unwrap();
        assert_eq!(eb_maj.signature_fifths(), -3);
        let accs: Vec<String> = eb_maj.accidentals().iter().map(|a| a.to_string()).collect();
        assert_eq!(accs, vec!["Bb", "Eb", "Ab"]);
        assert_eq!(eb_maj.relative(), "C minor".parse().unwrap());
        assert_eq!(eb_maj.spell_midi(63).unwrap().to_string(), "Eb4");

        let d_maj: Key = "D major".parse().unwrap();
        assert_eq!(d_maj.signature_fifths(), 2);
        assert_eq!(d_maj.spell_midi(66).unwrap().to_string(), "F#4");
    }
}
