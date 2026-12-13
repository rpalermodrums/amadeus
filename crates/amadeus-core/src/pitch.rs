//! Spelled pitch lattice in SL_2(Z): `(fifths, octaves)` with `C0 = (0, 0)`.
//!
//! Forward transform:
//!   semitones = 7 * fifths + 12 * octaves
//!   diatonic  = 4 * fifths +  7 * octaves
//!
//! Inverse transform (det = 49 - 48 = +1):
//!   fifths    =  7 * semitones - 12 * diatonic
//!   octaves   = -4 * semitones +  7 * diatonic

use std::cmp::Ordering;
use std::fmt;
use std::ops::{Add, Mul, Neg, Sub};
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::TheoryError;

/// Natural semitone offsets for diatonic steps C=0, D=1, E=2, F=3, G=4, A=5, B=6.
pub const NATURAL_SEMITONES: [i16; 7] = [0, 2, 4, 5, 7, 9, 11];
pub const STEP_LETTERS: [char; 7] = ['C', 'D', 'E', 'F', 'G', 'A', 'B'];

/// Preferred accidental spelling when converting from enharmonic-agnostic MIDI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SpellingPreference {
    Sharp,
    Flat,
    /// Common jazz/concert default: C, Db, D, Eb, E, F, F#, G, Ab, A, Bb, B.
    #[default]
    Neutral,
}

/// Octave-invariant Tonal Pitch Class (position along the line of fifths, C = 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SpelledPitchClass(i16);

impl SpelledPitchClass {
    pub const C: Self = Self(0);
    pub const G: Self = Self(1);
    pub const D: Self = Self(2);
    pub const A: Self = Self(3);
    pub const E: Self = Self(4);
    pub const B: Self = Self(5);
    pub const F: Self = Self(-1);
    pub const FS: Self = Self(6);
    pub const CS: Self = Self(7);
    pub const BB: Self = Self(-2);
    pub const EB: Self = Self(-3);
    pub const AB: Self = Self(-4);
    pub const DB: Self = Self(-5);
    pub const GB: Self = Self(-6);

    #[inline]
    pub const fn from_fifths(fifths: i16) -> Self {
        Self(fifths)
    }

    /// Construct from diatonic step (`0..=6` for C..=B) and accidental alteration (`-1` = b, `+1` = #).
    pub fn from_step_alter(step: u8, alter: i16) -> Result<Self, TheoryError> {
        if step > 6 {
            return Err(TheoryError::InvalidDegree(step as i32));
        }
        let s = NATURAL_SEMITONES[step as usize] + alter;
        let d = step as i16;
        Ok(Self(7 * s - 12 * d))
    }

    /// Convert a 12-TET pitch class (`0..=11`) using the requested spelling preference.
    pub const fn from_chroma(chroma: u8, pref: SpellingPreference) -> Self {
        let c = (chroma % 12) as usize;
        // Fifths coordinates for chroma 0..12
        const SHARP: [i16; 12] = [0, 7, 2, 9, 4, -1, 6, 1, 8, 3, 10, 5];
        const FLAT: [i16; 12] = [0, -5, 2, -3, 4, -1, -6, 1, -4, 3, -2, 5];
        const NEUTRAL: [i16; 12] = [0, -5, 2, -3, 4, -1, 6, 1, -4, 3, -2, 5];
        let f = match pref {
            SpellingPreference::Sharp => SHARP[c],
            SpellingPreference::Flat => FLAT[c],
            SpellingPreference::Neutral => NEUTRAL[c],
        };
        Self(f)
    }

    #[inline]
    pub const fn fifths(self) -> i16 {
        self.0
    }

    /// Diatonic step index `0..=6` (`C=0, D=1, E=2, F=3, G=4, A=5, B=6`).
    #[inline]
    pub const fn step(self) -> u8 {
        (4 * self.0).rem_euclid(7) as u8
    }

    #[inline]
    pub const fn letter(self) -> char {
        STEP_LETTERS[self.step() as usize]
    }

    /// Chromatic alteration (`0` natural, `+1` sharp, `-1` flat, `+2` double-sharp, ...).
    #[inline]
    pub const fn alter(self) -> i16 {
        (self.0 + 1).div_euclid(7)
    }

    /// 12-TET pitch class (`0..=11`, with `C = 0`).
    #[inline]
    pub const fn chroma(self) -> u8 {
        (7 * self.0).rem_euclid(12) as u8
    }

    #[inline]
    pub const fn is_enharmonic(self, other: Self) -> bool {
        self.chroma() == other.chroma()
    }

    /// Place this spelled pitch class in a specific scientific octave (`C4 = MIDI 60`).
    #[inline]
    pub const fn in_octave(self, octave: i16) -> Pitch {
        let step = self.step() as i16;
        let diatonic = 7 * octave + step;
        // diatonic = 4*f + 7*o  =>  o = (diatonic - 4*f) / 7 (exact division!)
        let octaves = (diatonic - 4 * self.0) / 7;
        Pitch {
            fifths: self.0,
            octaves,
        }
    }

    /// Transpose pitch class by an interval (ignoring octave displacement).
    #[inline]
    pub const fn transpose(self, interval: Interval) -> Self {
        Self(self.0 + interval.fifths)
    }

    /// Return enharmonic equivalents with `|alter| <= max_alter`, sorted by simplicity.
    pub fn enharmonics(self, max_alter: i16) -> Vec<Self> {
        let mut out = Vec::new();
        for k in -4..=4 {
            let cand = Self(self.0 + 12 * k);
            if cand.alter().abs() <= max_alter {
                out.push(cand);
            }
        }
        out.sort_by_key(|spc| (spc.alter().abs(), spc.fifths().abs()));
        out
    }

    /// Respells double/triple accidentals to the simplest enharmonic equivalent.
    pub fn simplify(self) -> Self {
        if self.alter().abs() <= 1 && !matches!(self.fifths(), 11 | 12 | -7 | -8) {
            return self;
        }
        self.enharmonics(1)
            .into_iter()
            .next()
            .unwrap_or(self)
    }
}

impl fmt::Display for SpelledPitchClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.letter())?;
        let alt = self.alter();
        if alt > 0 {
            for _ in 0..alt {
                write!(f, "#")?;
            }
        } else if alt < 0 {
            for _ in 0..(-alt) {
                write!(f, "b")?;
            }
        }
        Ok(())
    }
}

impl FromStr for SpelledPitchClass {
    type Err = TheoryError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let trimmed = s.trim();
        let (spc, consumed) = parse_spc_prefix(trimmed)?;
        if consumed != trimmed.len() {
            return Err(TheoryError::parse(
                s,
                consumed,
                format!("unexpected trailing characters `{}`", &trimmed[consumed..]),
            ));
        }
        Ok(spc)
    }
}

/// Parse a `SpelledPitchClass` prefix from a string, returning `(spc, bytes_consumed)`.
pub(crate) fn parse_spc_prefix(input: &str) -> Result<(SpelledPitchClass, usize), TheoryError> {
    let mut chars = input.char_indices();
    let Some((_, first)) = chars.next() else {
        return Err(TheoryError::parse(input, 0, "empty pitch string"));
    };
    let step: u8 = match first.to_ascii_uppercase() {
        'C' => 0,
        'D' => 1,
        'E' => 2,
        'F' => 3,
        'G' => 4,
        'A' => 5,
        'B' => 6,
        _ => {
            return Err(TheoryError::parse(
                input,
                0,
                format!("expected pitch letter A-G, found `{first}`"),
            ))
        }
    };
    let mut alter: i16 = 0;
    let mut consumed = first.len_utf8();
    for (idx, ch) in chars {
        match ch {
            '#' | '♯' => {
                alter += 1;
                consumed = idx + ch.len_utf8();
            }
            'b' | '♭' => {
                alter -= 1;
                consumed = idx + ch.len_utf8();
            }
            'x' | '𝄪' => {
                alter += 2;
                consumed = idx + ch.len_utf8();
            }
            '𝄫' => {
                alter -= 2;
                consumed = idx + ch.len_utf8();
            }
            _ => break,
        }
    }
    Ok((SpelledPitchClass::from_step_alter(step, alter)?, consumed))
}

/// Written musical pitch in exact `(fifths, octaves)` coordinates (`C0 = (0, 0)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Pitch {
    pub fifths: i16,
    pub octaves: i16,
}

impl Pitch {
    pub const C4: Self = Self {
        fifths: 0,
        octaves: 4,
    };
    pub const A4: Self = Self {
        fifths: 3,
        octaves: 3,
    };

    #[inline]
    pub const fn from_coords(fifths: i16, octaves: i16) -> Self {
        Self { fifths, octaves }
    }

    pub fn from_step_alter_octave(
        step: u8,
        alter: i16,
        octave: i16,
    ) -> Result<Self, TheoryError> {
        let spc = SpelledPitchClass::from_step_alter(step, alter)?;
        Ok(spc.in_octave(octave))
    }

    /// Construct from a 12-TET MIDI note number (`0..=127`, where `60 = C4`).
    pub fn from_midi(midi: u8, pref: SpellingPreference) -> Result<Self, TheoryError> {
        if midi > 127 {
            return Err(TheoryError::InvalidMidi(midi as i32));
        }
        let spc = SpelledPitchClass::from_chroma(midi % 12, pref);
        let octave = (midi as i16).div_euclid(12) - 1;
        // Adjust octave if accidental wraps across C/B boundary (not triggered for standard Sharp/Flat/Neutral)
        let mut p = spc.in_octave(octave);
        while p.semitones() + 12 < midi as i16 {
            p.octaves += 1;
        }
        while p.semitones() + 12 > midi as i16 {
            p.octaves -= 1;
        }
        Ok(p)
    }

    #[inline]
    pub const fn spc(self) -> SpelledPitchClass {
        SpelledPitchClass(self.fifths)
    }

    /// Total semitones above `C0` (`C4 = 48`).
    #[inline]
    pub const fn semitones(self) -> i16 {
        7 * self.fifths + 12 * self.octaves
    }

    /// Total diatonic steps above `C0` (`C4 = 28`).
    #[inline]
    pub const fn diatonic_index(self) -> i16 {
        4 * self.fifths + 7 * self.octaves
    }

    #[inline]
    pub const fn octave(self) -> i16 {
        self.diatonic_index().div_euclid(7)
    }

    #[inline]
    pub const fn step(self) -> u8 {
        self.diatonic_index().rem_euclid(7) as u8
    }

    #[inline]
    pub const fn letter(self) -> char {
        STEP_LETTERS[self.step() as usize]
    }

    #[inline]
    pub const fn alter(self) -> i16 {
        (self.fifths + 1).div_euclid(7)
    }

    #[inline]
    pub const fn chroma(self) -> u8 {
        self.semitones().rem_euclid(12) as u8
    }

    /// 12-TET MIDI note number (`60 = C4`), or `None` if outside `0..=127`.
    #[inline]
    pub const fn midi(self) -> Option<u8> {
        let m = self.semitones() + 12;
        if m >= 0 && m <= 127 {
            Some(m as u8)
        } else {
            None
        }
    }

    #[inline]
    pub const fn is_enharmonic(self, other: Self) -> bool {
        self.semitones() == other.semitones()
    }

    /// Shift spelling by `k` diminished seconds (`+1` turns `C#4` into `Db4`, `-1` turns `Db4` into `C#4`).
    #[inline]
    pub const fn respell(self, k: i16) -> Self {
        Self {
            fifths: self.fifths - 12 * k,
            octaves: self.octaves + 7 * k,
        }
    }

    /// Simplify double/triple accidentals while preserving exact sounding semitone.
    pub fn simplify(self) -> Self {
        let target_spc = self.spc().simplify();
        let diff_fifths = target_spc.fifths() - self.fifths;
        debug_assert_eq!(diff_fifths % 12, 0);
        let k = -diff_fifths / 12;
        self.respell(k)
    }
}

impl Ord for Pitch {
    fn cmp(&self, other: &Self) -> Ordering {
        self.semitones()
            .cmp(&other.semitones())
            .then_with(|| self.diatonic_index().cmp(&other.diatonic_index()))
    }
}

impl PartialOrd for Pitch {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Pitch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.spc(), self.octave())
    }
}

impl FromStr for Pitch {
    type Err = TheoryError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let trimmed = s.trim();
        let (spc, consumed) = parse_spc_prefix(trimmed)?;
        let rest = &trimmed[consumed..];
        if rest.is_empty() {
            return Err(TheoryError::parse(s, consumed, "missing octave number"));
        }
        let octave: i16 = rest.parse().map_err(|_| {
            TheoryError::parse(s, consumed, format!("invalid octave `{rest}`"))
        })?;
        Ok(spc.in_octave(octave))
    }
}

/// Directed musical interval as a displacement vector `(fifths, octaves)` in Z^2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Interval {
    pub fifths: i16,
    pub octaves: i16,
}

impl Interval {
    pub const P1: Self = Self { fifths: 0, octaves: 0 };
    pub const A1: Self = Self { fifths: 7, octaves: -4 };
    pub const D2: Self = Self { fifths: -12, octaves: 7 };
    pub const MINOR_2: Self = Self { fifths: -5, octaves: 3 };
    pub const MAJOR_2: Self = Self { fifths: 2, octaves: -1 };
    pub const AUG_2: Self = Self { fifths: 9, octaves: -5 };
    pub const MINOR_3: Self = Self { fifths: -3, octaves: 2 };
    pub const MAJOR_3: Self = Self { fifths: 4, octaves: -2 };
    pub const P4: Self = Self { fifths: -1, octaves: 1 };
    pub const AUG_4: Self = Self { fifths: 6, octaves: -3 };
    pub const DIM_5: Self = Self { fifths: -6, octaves: 4 };
    pub const P5: Self = Self { fifths: 1, octaves: 0 };
    pub const AUG_5: Self = Self { fifths: 8, octaves: -4 };
    pub const MINOR_6: Self = Self { fifths: -4, octaves: 3 };
    pub const MAJOR_6: Self = Self { fifths: 3, octaves: -1 };
    pub const DIM_7: Self = Self { fifths: -9, octaves: 6 };
    pub const MINOR_7: Self = Self { fifths: -2, octaves: 2 };
    pub const MAJOR_7: Self = Self { fifths: 5, octaves: -2 };
    pub const P8: Self = Self { fifths: 0, octaves: 1 };
    pub const MINOR_9: Self = Self { fifths: -5, octaves: 4 };
    pub const MAJOR_9: Self = Self { fifths: 2, octaves: 0 };
    pub const AUG_9: Self = Self { fifths: 9, octaves: -4 };
    pub const P11: Self = Self { fifths: -1, octaves: 2 };
    pub const AUG_11: Self = Self { fifths: 6, octaves: -2 };
    pub const MINOR_13: Self = Self { fifths: -4, octaves: 4 };
    pub const MAJOR_13: Self = Self { fifths: 3, octaves: 0 };

    #[inline]
    pub const fn from_coords(fifths: i16, octaves: i16) -> Self {
        Self { fifths, octaves }
    }

    /// Construct an ascending interval from 1-indexed generic number (`1=unison, 3=third, ...`)
    /// and signed semitone span.
    pub fn from_generic_and_semitones(generic_number: i16, semitones: i16) -> Result<Self, TheoryError> {
        if generic_number == 0 {
            return Err(TheoryError::InvalidDegree(0));
        }
        let d = if generic_number > 0 {
            generic_number - 1
        } else {
            generic_number + 1
        };
        let s = semitones;
        Ok(Self {
            fifths: 7 * s - 12 * d,
            octaves: -4 * s + 7 * d,
        })
    }

    #[inline]
    pub const fn semitones(self) -> i16 {
        7 * self.fifths + 12 * self.octaves
    }

    #[inline]
    pub const fn diatonic_steps(self) -> i16 {
        4 * self.fifths + 7 * self.octaves
    }

    /// Returns `-1` for descending intervals, `+1` for ascending/unison.
    #[inline]
    pub const fn direction(self) -> i16 {
        let d = self.diatonic_steps();
        if d < 0 || (d == 0 && self.semitones() < 0) {
            -1
        } else {
            1
        }
    }

    #[inline]
    pub const fn abs(self) -> Self {
        if self.direction() < 0 {
            Self {
                fifths: -self.fifths,
                octaves: -self.octaves,
            }
        } else {
            self
        }
    }

    /// Unsigned 1-indexed generic number (`1` for unison, `3` for third, `8` for octave).
    #[inline]
    pub const fn generic_number(self) -> u16 {
        (self.abs().diatonic_steps() + 1) as u16
    }

    #[inline]
    pub const fn is_compound(self) -> bool {
        self.abs().diatonic_steps() >= 7
    }

    /// Reduce a compound interval to within a single octave (preserving direction & unison vs octave).
    pub const fn simple(self) -> Self {
        let sign = self.direction();
        let a = self.abs();
        let octs = a.diatonic_steps() / 7;
        let reduced = Self {
            fifths: a.fifths,
            octaves: a.octaves - octs,
        };
        if sign < 0 {
            Self {
                fifths: -reduced.fifths,
                octaves: -reduced.octaves,
            }
        } else {
            reduced
        }
    }

    /// Octave complement of a simple interval (`M3 -> m6`, `P5 -> P4`, `P1 -> P8`).
    pub const fn invert(self) -> Self {
        let s = self.simple().abs();
        let inv = Self {
            fifths: -s.fifths,
            octaves: 1 - s.octaves,
        };
        if self.direction() < 0 {
            Self {
                fifths: -inv.fifths,
                octaves: -inv.octaves,
            }
        } else {
            inv
        }
    }

    /// Quality string (`"P"`, `"M"`, `"m"`, `"A"`, `"d"`, `"AA"`, `"dd"`, ...).
    pub fn quality(self) -> String {
        let a = self.abs();
        let d = a.diatonic_steps();
        let s = a.semitones();
        let simple_step = (d % 7) as usize;
        let octs = d / 7;
        let expected = 12 * octs + NATURAL_SEMITONES[simple_step];
        let diff = s - expected;
        let is_perfect_class = matches!(simple_step, 0 | 3 | 4);
        if is_perfect_class {
            match diff.cmp(&0) {
                Ordering::Equal => "P".to_string(),
                Ordering::Greater => "A".repeat(diff as usize),
                Ordering::Less => "d".repeat((-diff) as usize),
            }
        } else {
            match diff {
                0 => "M".to_string(),
                -1 => "m".to_string(),
                x if x > 0 => "A".repeat(x as usize),
                x => "d".repeat((-x - 1) as usize),
            }
        }
    }
}

impl fmt::Display for Interval {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.direction() < 0 {
            write!(f, "-")?;
        }
        write!(f, "{}{}", self.quality(), self.generic_number())
    }
}

impl FromStr for Interval {
    type Err = TheoryError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return Err(TheoryError::parse(s, 0, "empty interval string"));
        }
        let (neg, rest) = if let Some(r) = trimmed.strip_prefix('-') {
            (true, r)
        } else if let Some(r) = trimmed.strip_prefix('+') {
            (false, r)
        } else {
            (false, trimmed)
        };

        // Support jazz shorthand like "b3", "#11", "b7", "1", "5"
        let first_digit_idx = rest
            .find(|c: char| c.is_ascii_digit())
            .ok_or_else(|| TheoryError::parse(s, 0, "missing interval number"))?;
        let qual = &rest[..first_digit_idx];
        let num_str = &rest[first_digit_idx..];
        let number: i16 = num_str
            .parse()
            .map_err(|_| TheoryError::parse(s, first_digit_idx, "invalid interval number"))?;
        if number <= 0 {
            return Err(TheoryError::InvalidDegree(number as i32));
        }
        let d = number - 1;
        let simple_step = (d % 7) as usize;
        let octs = d / 7;
        let expected = 12 * octs + NATURAL_SEMITONES[simple_step];
        let is_perfect_class = matches!(simple_step, 0 | 3 | 4);

        let diff: i16 = if qual.is_empty() {
            // Bare degree shorthand: "1", "3", "5", "9", "13" => P or M
            0
        } else if qual.chars().all(|c| c == 'b' || c == '♭') {
            -(qual.chars().count() as i16)
        } else if qual.chars().all(|c| c == '#' || c == '♯') {
            qual.chars().count() as i16
        } else if qual == "P" {
            if !is_perfect_class {
                return Err(TheoryError::parse(
                    s,
                    0,
                    format!("interval number {number} cannot be perfect"),
                ));
            }
            0
        } else if qual == "M" {
            if is_perfect_class {
                return Err(TheoryError::parse(
                    s,
                    0,
                    format!("interval number {number} cannot be major"),
                ));
            }
            0
        } else if qual == "m" {
            if is_perfect_class {
                return Err(TheoryError::parse(
                    s,
                    0,
                    format!("interval number {number} cannot be minor"),
                ));
            }
            -1
        } else if qual.chars().all(|c| c == 'A') {
            qual.len() as i16
        } else if qual.chars().all(|c| c == 'd') {
            let count = qual.len() as i16;
            if is_perfect_class {
                -count
            } else {
                -(count + 1)
            }
        } else {
            return Err(TheoryError::parse(
                s,
                0,
                format!("unrecognized interval quality `{qual}`"),
            ));
        };

        let iv = Interval::from_generic_and_semitones(number, expected + diff)?;
        Ok(if neg { -iv } else { iv })
    }
}

impl Add<Interval> for Pitch {
    type Output = Pitch;
    #[inline]
    fn add(self, rhs: Interval) -> Pitch {
        Pitch {
            fifths: self.fifths + rhs.fifths,
            octaves: self.octaves + rhs.octaves,
        }
    }
}

impl Sub<Interval> for Pitch {
    type Output = Pitch;
    #[inline]
    fn sub(self, rhs: Interval) -> Pitch {
        Pitch {
            fifths: self.fifths - rhs.fifths,
            octaves: self.octaves - rhs.octaves,
        }
    }
}

impl Sub<Pitch> for Pitch {
    type Output = Interval;
    #[inline]
    fn sub(self, rhs: Pitch) -> Interval {
        Interval {
            fifths: self.fifths - rhs.fifths,
            octaves: self.octaves - rhs.octaves,
        }
    }
}

impl Add<Interval> for Interval {
    type Output = Interval;
    #[inline]
    fn add(self, rhs: Interval) -> Interval {
        Interval {
            fifths: self.fifths + rhs.fifths,
            octaves: self.octaves + rhs.octaves,
        }
    }
}

impl Sub<Interval> for Interval {
    type Output = Interval;
    #[inline]
    fn sub(self, rhs: Interval) -> Interval {
        Interval {
            fifths: self.fifths - rhs.fifths,
            octaves: self.octaves - rhs.octaves,
        }
    }
}

impl Neg for Interval {
    type Output = Interval;
    #[inline]
    fn neg(self) -> Interval {
        Interval {
            fifths: -self.fifths,
            octaves: -self.octaves,
        }
    }
}

impl Mul<i16> for Interval {
    type Output = Interval;
    #[inline]
    fn mul(self, rhs: i16) -> Interval {
        Interval {
            fifths: self.fifths * rhs,
            octaves: self.octaves * rhs,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sl2z_known_pitches() {
        let c4: Pitch = "C4".parse().unwrap();
        assert_eq!(c4, Pitch::C4);
        assert_eq!(c4.midi(), Some(60));
        assert_eq!(c4.to_string(), "C4");

        let a4: Pitch = "A4".parse().unwrap();
        assert_eq!(a4, Pitch::A4);
        assert_eq!(a4.midi(), Some(69));

        let cb4: Pitch = "Cb4".parse().unwrap();
        assert_eq!(cb4.midi(), Some(59));
        assert_eq!(cb4.octave(), 4);
        assert_eq!(cb4.alter(), -1);
        assert_eq!(cb4.to_string(), "Cb4");

        let fs4: Pitch = "F#4".parse().unwrap();
        let gb4: Pitch = "Gb4".parse().unwrap();
        assert_ne!(fs4, gb4);
        assert!(fs4.is_enharmonic(gb4));
        assert_eq!(fs4.respell(1), gb4);
        assert_eq!(gb4.respell(-1), fs4);
    }

    #[test]
    fn interval_algebra_and_parsing() {
        let c4: Pitch = "C4".parse().unwrap();
        let e4: Pitch = "E4".parse().unwrap();
        let fs4: Pitch = "F#4".parse().unwrap();
        let gb4: Pitch = "Gb4".parse().unwrap();

        assert_eq!(e4 - c4, Interval::MAJOR_3);
        assert_eq!(fs4 - c4, Interval::AUG_4);
        assert_eq!(gb4 - c4, Interval::DIM_5);
        assert_eq!((fs4 - c4).to_string(), "A4");
        assert_eq!((gb4 - c4).to_string(), "d5");
        assert_eq!((c4 - e4).to_string(), "-M3");
        assert_eq!("A11".parse::<Interval>().unwrap(), Interval::AUG_11);
        assert_eq!("#11".parse::<Interval>().unwrap(), Interval::AUG_11);
        assert_eq!("b9".parse::<Interval>().unwrap(), Interval::MINOR_9);
        assert_eq!(Interval::MAJOR_3.invert(), Interval::MINOR_6);
        assert_eq!(Interval::P5.invert(), Interval::P4);
    }
}
