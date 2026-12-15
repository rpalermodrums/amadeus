//! Functional harmony: Roman numeral parsing/realization, key-context analysis, and cadences.

use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::chords::{Alteration, Chord, ChordQuality, Extension, Omission};
use crate::error::TheoryError;
use crate::keys::{Key, KeyMode};
use crate::pitch::{Interval, SpelledPitchClass};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HarmonicFunction {
    Tonic,
    Subdominant,
    Dominant,
    Ambiguous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CadenceKind {
    Authentic,
    TritoneSubAuthentic,
    Plagal,
    Half,
    Deceptive,
    Backdoor,
}

/// Explicit harmonic theory dialect disambiguating classical figured-bass inversions
/// (`I6` = 1st-inversion triad) from jazz chord-quality shorthand (`I6` = tonic major 6th chord).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Dialect {
    /// Common-practice / RomanText dialect (`I6` = 1st inv, `V65` = 1st inv dom7, `N6`, `It+6`/`Fr+6`/`Ger+6`).
    Classical,
    /// Modern jazz functional dialect (`I6` = major 6th chord, `bII7` = tritone sub, `iiø7`, altered tensions).
    #[default]
    Jazz,
}

/// Classical augmented-sixth chord varieties (`It+6`, `Fr+6`, `Ger+6`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AugmentedSixthKind {
    Italian,
    French,
    German,
}

/// Parsed Roman numeral expression supporting diatonic, chromatic, secondary dominants (`V7/ii`),
/// classical figured inversions (`6`, `64`, `65`, `43`, `42`), Neapolitan (`N6`), and
/// Augmented 6ths (`It+6`, `Fr+6`, `Ger+6`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RomanNumeral {
    pub degree: u8,
    pub accidental: i8,
    pub quality: ChordQuality,
    pub secondary_target: Option<(u8, i8)>,
    pub inversion: Option<u8>,
    pub augmented_sixth: Option<AugmentedSixthKind>,
    pub extensions: BTreeSet<Extension>,
    pub alterations: BTreeSet<Alteration>,
}

impl RomanNumeral {
    /// Parse a Roman numeral using an explicit harmonic `Dialect` (`Dialect::Classical` vs `Dialect::Jazz`).
    pub fn parse_with_dialect(input: &str, dialect: Dialect) -> Result<Self, TheoryError> {
        parse_roman_impl(input, dialect == Dialect::Classical)
    }

    /// Parse a classical / RomanText Roman numeral where bare `6` denotes 1st inversion
    /// (e.g., `I6` = 1st-inversion tonic triad, `N6` = Neapolitan 6th, `Ger+6` = German aug 6th).
    pub fn parse_classical(input: &str) -> Result<Self, TheoryError> {
        Self::parse_with_dialect(input, Dialect::Classical)
    }

    /// Numeric inversion index (`0` = root position, `1` = 1st inv, `2` = 2nd inv, `3` = 3rd inv).
    #[inline]
    pub fn inversion_index(&self) -> u8 {
        self.inversion.unwrap_or(0)
    }

    /// Format this Roman numeral using an explicit harmonic `Dialect` (`Classical` vs `Jazz`).
    pub fn format_with_dialect(&self, dialect: Dialect) -> String {
        let mut out = String::new();
        if let Some(aug6) = self.augmented_sixth {
            let lbl = match (aug6, dialect) {
                (AugmentedSixthKind::Italian, Dialect::Classical) => "It+6",
                (AugmentedSixthKind::French, Dialect::Classical) => "Fr+6",
                (AugmentedSixthKind::German, Dialect::Classical) => "Ger+6",
                (AugmentedSixthKind::Italian, Dialect::Jazz) => "bVI7(no5)",
                (AugmentedSixthKind::French, Dialect::Jazz) => "bVI7b5",
                (AugmentedSixthKind::German, Dialect::Jazz) => "bVI7",
            };
            out.push_str(lbl);
        } else {
            if self.accidental < 0 {
                out.push_str(&"b".repeat((-self.accidental) as usize));
            } else if self.accidental > 0 {
                out.push_str(&"#".repeat(self.accidental as usize));
            }
            let is_minor = matches!(
                self.quality,
                ChordQuality::Minor
                    | ChordQuality::Minor6
                    | ChordQuality::Minor7
                    | ChordQuality::MinorMajor7
                    | ChordQuality::Diminished
                    | ChordQuality::Diminished7
                    | ChordQuality::HalfDiminished7
            );
            let nums_u = ["I", "II", "III", "IV", "V", "VI", "VII"];
            let nums_l = ["i", "ii", "iii", "iv", "v", "vi", "vii"];
            let idx = (self.degree.saturating_sub(1) as usize).min(6);
            out.push_str(if is_minor { nums_l[idx] } else { nums_u[idx] });

            let is_seventh = matches!(
                self.quality,
                ChordQuality::Major7
                    | ChordQuality::Minor7
                    | ChordQuality::Dominant7
                    | ChordQuality::Dominant7Alt
                    | ChordQuality::HalfDiminished7
                    | ChordQuality::Diminished7
                    | ChordQuality::MinorMajor7
                    | ChordQuality::Augmented7
                    | ChordQuality::AugmentedMajor7
            );
            match (self.quality, dialect) {
                (ChordQuality::HalfDiminished7, _) => out.push('ø'),
                (ChordQuality::Diminished7 | ChordQuality::Diminished, _) => out.push('°'),
                (ChordQuality::Augmented | ChordQuality::Augmented7 | ChordQuality::AugmentedMajor7, _) => {
                    out.push('+')
                }
                (ChordQuality::Major7, Dialect::Classical) => out.push('M'),
                (ChordQuality::Major7, Dialect::Jazz) => out.push_str("maj"),
                (ChordQuality::MinorMajor7, Dialect::Classical) => out.push('M'),
                (ChordQuality::MinorMajor7, Dialect::Jazz) => out.push_str("maj"),
                _ => {}
            }
            match dialect {
                Dialect::Classical => match (is_seventh, self.inversion_index()) {
                    (true, 1) => out.push_str("65"),
                    (true, 2) => out.push_str("43"),
                    (true, 3) => out.push_str("42"),
                    (true, _) => out.push('7'),
                    (false, 1) => out.push('6'),
                    (false, 2) => out.push_str("64"),
                    (false, _) => {
                        if matches!(self.quality, ChordQuality::Major6 | ChordQuality::Minor6) {
                            out.push_str("(add6)");
                        }
                    }
                },
                Dialect::Jazz => {
                    if is_seventh {
                        out.push('7');
                    } else if matches!(self.quality, ChordQuality::Major6 | ChordQuality::Minor6) {
                        out.push('6');
                    }
                    if self.extensions.contains(&Extension::Ninth) {
                        out.push('9');
                    }
                    for alt in &self.alterations {
                        match alt {
                            Alteration::Flat5 => out.push_str("b5"),
                            Alteration::Sharp5 => out.push_str("#5"),
                            Alteration::Flat9 => out.push_str("b9"),
                            Alteration::Sharp9 => out.push_str("#9"),
                            Alteration::Sharp11 => out.push_str("#11"),
                            Alteration::Flat13 => out.push_str("b13"),
                        }
                    }
                }
            }
        }
        if let Some((td, ta)) = self.secondary_target {
            let nums_l = ["i", "ii", "iii", "iv", "v", "vi", "vii"];
            out.push('/');
            if ta < 0 {
                out.push_str(&"b".repeat((-ta) as usize));
            } else if ta > 0 {
                out.push_str(&"#".repeat(ta as usize));
            }
            out.push_str(nums_l[(td.saturating_sub(1) as usize).min(6)]);
        }
        out
    }

    /// Realize exact enharmonic spelled pitch classes for this Roman numeral in `key`.
    /// Preserves true augmented-sixth spelling (`Ab-C-F#`, `Ab-C-D-F#`, `Ab-C-Eb-F#` in C!).
    pub fn realize_pitch_classes(&self, key: &Key) -> Result<Vec<SpelledPitchClass>, TheoryError> {
        let target_key = self.effective_target_key(key)?;
        if let Some(aug6) = self.augmented_sixth {
            let b6 = target_key.tonic.transpose(Interval::MINOR_6);
            let s1 = target_key.tonic;
            let s4_sharp = target_key.tonic.transpose(Interval::AUG_4);
            return Ok(match aug6 {
                AugmentedSixthKind::Italian => vec![b6, s1, s4_sharp],
                AugmentedSixthKind::French => {
                    let s2 = target_key.tonic.transpose(Interval::MAJOR_2);
                    vec![b6, s1, s2, s4_sharp]
                }
                AugmentedSixthKind::German => {
                    let b3 = target_key.tonic.transpose(Interval::MINOR_3);
                    vec![b6, s1, b3, s4_sharp]
                }
            });
        }
        Ok(self.realize(key)?.pitch_classes())
    }

    fn effective_target_key(&self, key: &Key) -> Result<Key, TheoryError> {
        if let Some((tgt_deg, tgt_acc)) = self.secondary_target {
            let base_tonic = degree_spc_in_key(key, tgt_deg, tgt_acc, false)?;
            Ok(Key::major(base_tonic))
        } else {
            Ok(*key)
        }
    }

    /// Realize this Roman numeral into a concrete `Chord` in `key`.
    pub fn realize(&self, key: &Key) -> Result<Chord, TheoryError> {
        let target_key = self.effective_target_key(key)?;

        if let Some(aug6) = self.augmented_sixth {
            let b6 = target_key.tonic.transpose(Interval::MINOR_6);
            let mut chord = Chord::new(b6, ChordQuality::Dominant7);
            match aug6 {
                AugmentedSixthKind::Italian => {
                    chord.omissions.insert(Omission::Fifth);
                }
                AugmentedSixthKind::French => {
                    chord.alterations.insert(Alteration::Flat5);
                }
                AugmentedSixthKind::German => {}
            }
            return Ok(chord);
        }

        let is_dim_leading = matches!(
            self.quality,
            ChordQuality::Diminished | ChordQuality::Diminished7 | ChordQuality::HalfDiminished7
        );
        let root = degree_spc_in_key(&target_key, self.degree, self.accidental, is_dim_leading)?;
        let mut chord = Chord::new(root, self.quality);
        chord.extensions = self.extensions.clone();
        chord.alterations = self.alterations.clone();
        if let Some(inv) = self.inversion {
            if inv > 0 {
                let pcs = chord.pitch_classes();
                if let Some(&bass_spc) = pcs.get(inv as usize) {
                    chord.bass = Some(bass_spc);
                }
            }
        }
        Ok(chord)
    }
}

fn degree_spc_in_key(
    key: &Key,
    degree: u8,
    accidental: i8,
    is_dim_leading: bool,
) -> Result<SpelledPitchClass, TheoryError> {
    if degree == 0 || degree > 7 {
        return Err(TheoryError::InvalidDegree(degree as i32));
    }
    const MAJOR_IVS: [Interval; 7] = [
        Interval::P1,
        Interval::MAJOR_2,
        Interval::MAJOR_3,
        Interval::P4,
        Interval::P5,
        Interval::MAJOR_6,
        Interval::MAJOR_7,
    ];
    let is_minor_key = matches!(
        key.mode,
        KeyMode::Minor | KeyMode::HarmonicMinor | KeyMode::MelodicMinor
    );
    // In minor keys with no explicit accidental, scale degrees 3/6/7 follow natural minor
    // except diminished vii° / vii°7 which uses the raised leading tone (M7).
    let base_iv = if is_minor_key && accidental == 0 {
        match degree {
            3 => Interval::MINOR_3,
            6 => Interval::MINOR_6,
            7 if !is_dim_leading => Interval::MINOR_7,
            _ => MAJOR_IVS[(degree - 1) as usize],
        }
    } else {
        MAJOR_IVS[(degree - 1) as usize]
    };
    let mut spc = key.tonic.transpose(base_iv);
    if accidental > 0 {
        spc = spc.transpose(Interval::A1 * accidental as i16);
    } else if accidental < 0 {
        spc = spc.transpose(-(Interval::A1 * (-accidental) as i16));
    }
    Ok(spc)
}

impl FromStr for RomanNumeral {
    type Err = TheoryError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        parse_roman_impl(input, false)
    }
}

fn parse_roman_impl(input: &str, classical_dialect: bool) -> Result<RomanNumeral, TheoryError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(TheoryError::parse(input, 0, "empty Roman numeral"));
    }

    let (main_part, secondary_target) = if let Some((lhs, rhs)) = trimmed.split_once('/') {
        let (acc, deg, _, rem) = parse_roman_head(rhs)?;
        if !rem.is_empty() {
            return Err(TheoryError::parse(
                input,
                lhs.len() + 1,
                format!("unexpected trailing tokens in secondary target `{rhs}`"),
            ));
        }
        (lhs, Some((deg, acc)))
    } else {
        (trimmed, None)
    };

    // Special classical tokens: Neapolitan (`N`, `N6`, `N64`) and Augmented 6ths (`It+6`, `Fr+6`, `Ger+6`)
    if main_part == "N" || main_part == "N6" || main_part == "N64" {
        let inv = match main_part {
            "N6" => Some(1),
            "N64" => Some(2),
            _ => Some(0),
        };
        return Ok(RomanNumeral {
            degree: 2,
            accidental: -1,
            quality: ChordQuality::Major,
            secondary_target,
            inversion: inv,
            augmented_sixth: None,
            extensions: BTreeSet::new(),
            alterations: BTreeSet::new(),
        });
    }
    let aug6_kind = match main_part {
        "It+6" | "It6" | "It" => Some(AugmentedSixthKind::Italian),
        "Fr+6" | "Fr6" | "Fr43" | "Fr" => Some(AugmentedSixthKind::French),
        "Ger+6" | "Ger6" | "Ger65" | "Ger" => Some(AugmentedSixthKind::German),
        _ => None,
    };
    if let Some(kind) = aug6_kind {
        return Ok(RomanNumeral {
            degree: 6,
            accidental: -1,
            quality: ChordQuality::Dominant7,
            secondary_target,
            inversion: Some(0),
            augmented_sixth: Some(kind),
            extensions: BTreeSet::new(),
            alterations: BTreeSet::new(),
        });
    }

    let (accidental, degree, is_upper, mut rest) = parse_roman_head(main_part)?;
    let mut extensions = BTreeSet::new();
    let mut alterations = BTreeSet::new();
    let mut inversion: Option<u8> = Some(0);

    let is_half_dim =
        rest.starts_with('ø') || rest.starts_with("/o") || rest.starts_with("m7b5") || rest.starts_with("7b5");
    let is_dim = !is_half_dim && (rest.starts_with('°') || rest.starts_with("dim") || rest.starts_with('o'));
    let is_aug = rest.starts_with('+') || rest.starts_with("aug");
    let is_maj7 = rest.starts_with("maj") || rest.starts_with('Δ') || rest.starts_with('M');

    if let Some(r) = rest.strip_prefix('ø') {
        rest = r;
    } else if let Some(r) = rest.strip_prefix("/o") {
        rest = r;
    } else if let Some(r) = rest.strip_prefix("dim") {
        rest = r;
    } else if let Some(r) = rest.strip_prefix('°') {
        rest = r;
    } else if let Some(r) = rest.strip_prefix('o') {
        rest = r;
    } else if let Some(r) = rest.strip_prefix("aug") {
        rest = r;
    } else if let Some(r) = rest.strip_prefix('+') {
        rest = r;
    } else if let Some(r) = rest.strip_prefix("maj") {
        rest = r;
    } else if let Some(r) = rest.strip_prefix('Δ') {
        rest = r;
    } else if let Some(r) = rest.strip_prefix('M') {
        rest = r;
    }

    let mut has_seventh = false;
    let mut is_sixth = false;

    // Classical figured-bass inversion figures (unambiguous in both dialects)
    if let Some(r) = rest.strip_prefix("65") {
        has_seventh = true;
        inversion = Some(1);
        rest = r;
    } else if let Some(r) = rest.strip_prefix("43") {
        has_seventh = true;
        inversion = Some(2);
        rest = r;
    } else if let Some(r) = rest.strip_prefix("42") {
        has_seventh = true;
        inversion = Some(3);
        rest = r;
    } else if let Some(r) = rest.strip_prefix("64") {
        inversion = Some(2);
        rest = r;
    } else if let Some(r) = rest.strip_prefix("13") {
        has_seventh = true;
        extensions.insert(Extension::Ninth);
        extensions.insert(Extension::Thirteenth);
        rest = r;
    } else if let Some(r) = rest.strip_prefix("11") {
        has_seventh = true;
        extensions.insert(Extension::Ninth);
        extensions.insert(Extension::Eleventh);
        rest = r;
    } else if let Some(r) = rest.strip_prefix('9') {
        has_seventh = true;
        extensions.insert(Extension::Ninth);
        rest = r;
    } else if let Some(r) = rest.strip_prefix('7') {
        has_seventh = true;
        rest = r;
    } else if let Some(r) = rest.strip_prefix('6') {
        if classical_dialect || is_dim {
            inversion = Some(1);
        } else {
            is_sixth = true;
        }
        rest = r;
    } else if classical_dialect {
        if let Some(r) = rest.strip_prefix('2') {
            has_seventh = true;
            inversion = Some(3);
            rest = r;
        }
    }

    if let Some(r) = rest.strip_prefix("b5") {
        if !is_half_dim {
            alterations.insert(Alteration::Flat5);
        }
        rest = r;
    }
    if let Some(r) = rest.strip_prefix("b9") {
        alterations.insert(Alteration::Flat9);
        rest = r;
    }
    if let Some(r) = rest.strip_prefix("#9") {
        alterations.insert(Alteration::Sharp9);
        rest = r;
    }
    if let Some(r) = rest.strip_prefix("#11") {
        alterations.insert(Alteration::Sharp11);
        rest = r;
    }
    if let Some(r) = rest.strip_prefix("b13") {
        alterations.insert(Alteration::Flat13);
        rest = r;
    }
    if !rest.is_empty() {
        return Err(TheoryError::parse(
            input,
            input.len().saturating_sub(rest.len()),
            format!("unrecognized Roman numeral suffix `{rest}`"),
        ));
    }

    let quality = if is_half_dim || (!is_upper && has_seventh && alterations.contains(&Alteration::Flat5)) {
        alterations.remove(&Alteration::Flat5);
        ChordQuality::HalfDiminished7
    } else if is_dim {
        if has_seventh {
            ChordQuality::Diminished7
        } else {
            ChordQuality::Diminished
        }
    } else if is_aug {
        if is_maj7 {
            ChordQuality::AugmentedMajor7
        } else if has_seventh {
            ChordQuality::Augmented7
        } else {
            ChordQuality::Augmented
        }
    } else if is_sixth {
        if is_upper {
            ChordQuality::Major6
        } else {
            ChordQuality::Minor6
        }
    } else if is_maj7 {
        if is_upper {
            ChordQuality::Major7
        } else {
            ChordQuality::MinorMajor7
        }
    } else if has_seventh {
        if is_upper {
            ChordQuality::Dominant7
        } else {
            ChordQuality::Minor7
        }
    } else if is_upper {
        ChordQuality::Major
    } else {
        ChordQuality::Minor
    };

    Ok(RomanNumeral {
        degree,
        accidental,
        quality,
        secondary_target,
        inversion,
        augmented_sixth: None,
        extensions,
        alterations,
    })
}

fn parse_roman_head(s: &str) -> Result<(i8, u8, bool, &str), TheoryError> {
    let mut rest = s;
    let mut acc: i8 = 0;
    loop {
        if let Some(r) = rest.strip_prefix('b').or_else(|| rest.strip_prefix('♭')) {
            acc -= 1;
            rest = r;
        } else if let Some(r) = rest.strip_prefix('#').or_else(|| rest.strip_prefix('♯')) {
            acc += 1;
            rest = r;
        } else {
            break;
        }
    }
    const NUMERALS: &[(&str, u8, bool)] = &[
        ("VII", 7, true),
        ("vii", 7, false),
        ("III", 3, true),
        ("iii", 3, false),
        ("VI", 6, true),
        ("vi", 6, false),
        ("IV", 4, true),
        ("iv", 4, false),
        ("II", 2, true),
        ("ii", 2, false),
        ("V", 5, true),
        ("v", 5, false),
        ("I", 1, true),
        ("i", 1, false),
    ];
    for &(tok, deg, upper) in NUMERALS {
        if let Some(rem) = rest.strip_prefix(tok) {
            return Ok((acc, deg, upper, rem));
        }
    }
    Err(TheoryError::parse(s, 0, format!("expected Roman numeral I-VII in `{s}`")))
}

impl fmt::Display for RomanNumeral {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(aug6) = self.augmented_sixth {
            let lbl = match aug6 {
                AugmentedSixthKind::Italian => "It+6",
                AugmentedSixthKind::French => "Fr+6",
                AugmentedSixthKind::German => "Ger+6",
            };
            write!(f, "{lbl}")?;
        } else {
            if self.accidental < 0 {
                write!(f, "{}", "b".repeat((-self.accidental) as usize))?;
            } else if self.accidental > 0 {
                write!(f, "{}", "#".repeat(self.accidental as usize))?;
            }
            let is_minor = matches!(
                self.quality,
                ChordQuality::Minor
                    | ChordQuality::Minor6
                    | ChordQuality::Minor7
                    | ChordQuality::MinorMajor7
                    | ChordQuality::Diminished
                    | ChordQuality::Diminished7
                    | ChordQuality::HalfDiminished7
            );
            let nums_u = ["I", "II", "III", "IV", "V", "VI", "VII"];
            let nums_l = ["i", "ii", "iii", "iv", "v", "vi", "vii"];
            let idx = (self.degree.saturating_sub(1) as usize).min(6);
            write!(f, "{}", if is_minor { nums_l[idx] } else { nums_u[idx] })?;
            let is_seventh = matches!(
                self.quality,
                ChordQuality::Major7
                    | ChordQuality::Minor7
                    | ChordQuality::Dominant7
                    | ChordQuality::Dominant7Alt
                    | ChordQuality::HalfDiminished7
                    | ChordQuality::Diminished7
                    | ChordQuality::MinorMajor7
                    | ChordQuality::Augmented7
                    | ChordQuality::AugmentedMajor7
            );
            match self.quality {
                ChordQuality::HalfDiminished7 => write!(f, "ø")?,
                ChordQuality::Diminished7 | ChordQuality::Diminished => write!(f, "°")?,
                ChordQuality::Augmented | ChordQuality::Augmented7 | ChordQuality::AugmentedMajor7 => {
                    write!(f, "+")?
                }
                ChordQuality::Major7 => write!(f, "maj")?,
                _ => {}
            }
            match (is_seventh, self.inversion) {
                (true, Some(1)) => write!(f, "65")?,
                (true, Some(2)) => write!(f, "43")?,
                (true, Some(3)) => write!(f, "42")?,
                (true, _) => write!(f, "7")?,
                (false, Some(1)) => write!(f, "6")?,
                (false, Some(2)) => write!(f, "64")?,
                (false, _) => {
                    if matches!(self.quality, ChordQuality::Major6 | ChordQuality::Minor6) {
                        write!(f, "6")?;
                    }
                }
            }
        }
        if let Some((td, ta)) = self.secondary_target {
            let nums_l = ["i", "ii", "iii", "iv", "v", "vi", "vii"];
            write!(f, "/")?;
            if ta < 0 {
                write!(f, "{}", "b".repeat((-ta) as usize))?;
            } else if ta > 0 {
                write!(f, "{}", "#".repeat(ta as usize))?;
            }
            write!(f, "{}", nums_l[(td.saturating_sub(1) as usize).min(6)])?;
        }
        Ok(())
    }
}

/// Functional analysis of a chord within a `Key`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChordAnalysis {
    pub roman: String,
    pub function: HarmonicFunction,
    pub is_diatonic: bool,
    pub secondary_dominant_of: Option<u8>,
    pub is_tritone_sub: bool,
    pub is_modal_interchange: bool,
}

/// Analyze a chord's Roman numeral and harmonic function in `key`.
pub fn analyze_chord_in_key(chord: &Chord, key: &Key) -> ChordAnalysis {
    let semi = (chord.root.chroma() as i16 - key.tonic.chroma() as i16).rem_euclid(12) as u8;
    let is_dom = matches!(
        chord.quality,
        ChordQuality::Dominant7
            | ChordQuality::Dominant7Alt
            | ChordQuality::Dominant7Sus4
            | ChordQuality::Augmented7
    );
    let is_minor = matches!(
        chord.quality,
        ChordQuality::Minor
            | ChordQuality::Minor6
            | ChordQuality::Minor7
            | ChordQuality::MinorMajor7
    );
    let is_half_dim = chord.quality == ChordQuality::HalfDiminished7;
    let is_dim7 = chord.quality == ChordQuality::Diminished7;

    // 1. Check exact diatonic match
    for deg in 1..=7u8 {
        if let Ok(diat7) = key.diatonic_seventh(deg) {
            if diat7.root.is_enharmonic(chord.root) {
                let triad = key.diatonic_triad(deg).ok();
                let quality_matches = diat7.quality == chord.quality
                    || triad.is_some_and(|t| t.quality == chord.quality)
                    || (deg == 1 && matches!(chord.quality, ChordQuality::Major6 | ChordQuality::Minor6));
                if quality_matches {
                    let function = match deg {
                        1 | 3 | 6 => HarmonicFunction::Tonic,
                        2 | 4 => HarmonicFunction::Subdominant,
                        5 | 7 => HarmonicFunction::Dominant,
                        _ => HarmonicFunction::Ambiguous,
                    };
                    let rn = RomanNumeral {
                        degree: deg,
                        accidental: 0,
                        quality: chord.quality,
                        secondary_target: None,
                        inversion: None,
                        augmented_sixth: None,
                        extensions: BTreeSet::new(),
                        alterations: BTreeSet::new(),
                    };
                    return ChordAnalysis {
                        roman: rn.to_string(),
                        function,
                        is_diatonic: true,
                        secondary_dominant_of: None,
                        is_tritone_sub: false,
                        is_modal_interchange: false,
                    };
                }
            }
        }
    }

    // 2. Tritone sub of V7 (bII7 -> resolves to I)
    if semi == 1 && is_dom {
        return ChordAnalysis {
            roman: "bII7".to_string(),
            function: HarmonicFunction::Dominant,
            is_diatonic: false,
            secondary_dominant_of: None,
            is_tritone_sub: true,
            is_modal_interchange: false,
        };
    }

    // 3. Backdoor dominant (bVII7 -> resolves to I)
    if semi == 10 && is_dom {
        return ChordAnalysis {
            roman: "bVII7".to_string(),
            function: HarmonicFunction::Dominant,
            is_diatonic: false,
            secondary_dominant_of: None,
            is_tritone_sub: false,
            is_modal_interchange: true,
        };
    }

    // 4. Secondary dominants V7/x (root is P5 above a diatonic scale degree 2..=6)
    if is_dom {
        let resolves_to_pc = (chord.root.chroma() + 5) % 12; // down a P5
        let scale_pcs = key.scale().pitch_classes();
        if let Some(idx) = scale_pcs.iter().position(|p| p.chroma() == resolves_to_pc) {
            let tgt_deg = (idx + 1) as u8;
            if (2..=6).contains(&tgt_deg) {
                let tgt_names = ["", "I", "ii", "iii", "IV", "V", "vi", "vii"];
                return ChordAnalysis {
                    roman: format!("V7/{}", tgt_names[tgt_deg as usize]),
                    function: HarmonicFunction::Dominant,
                    is_diatonic: false,
                    secondary_dominant_of: Some(tgt_deg),
                    is_tritone_sub: false,
                    is_modal_interchange: false,
                };
            }
        }
    }

    // 5. Common modal interchange chords (iv, bVI, bIII, bVII, iiø7 in major)
    if let Some((label, func)) = match (semi, is_minor, is_half_dim, is_dim7) {
        (5, true, _, _) => Some(("iv", HarmonicFunction::Subdominant)),
        (8, false, false, false) => Some(("bVI", HarmonicFunction::Subdominant)),
        (3, false, false, false) => Some(("bIII", HarmonicFunction::Tonic)),
        (10, false, false, false) => Some(("bVII", HarmonicFunction::Subdominant)),
        (2, _, true, _) => Some(("iiø7", HarmonicFunction::Subdominant)),
        (1, false, false, false) => Some(("bII", HarmonicFunction::Subdominant)),
        _ => None,
    } {
        return ChordAnalysis {
            roman: label.to_string(),
            function: func,
            is_diatonic: false,
            secondary_dominant_of: None,
            is_tritone_sub: false,
            is_modal_interchange: true,
        };
    }

    // Fallback chromatic Roman numeral
    let (deg, acc) = match semi {
        0 => (1, 0),
        1 => (2, -1),
        2 => (2, 0),
        3 => (3, -1),
        4 => (3, 0),
        5 => (4, 0),
        6 => (4, 1),
        7 => (5, 0),
        8 => (6, -1),
        9 => (6, 0),
        10 => (7, -1),
        _ => (7, 0),
    };
    let rn = RomanNumeral {
        degree: deg,
        accidental: acc,
        quality: chord.quality,
        secondary_target: None,
        inversion: None,
        augmented_sixth: None,
        extensions: BTreeSet::new(),
        alterations: BTreeSet::new(),
    };
    ChordAnalysis {
        roman: rn.to_string(),
        function: HarmonicFunction::Ambiguous,
        is_diatonic: false,
        secondary_dominant_of: None,
        is_tritone_sub: false,
        is_modal_interchange: false,
    }
}

/// Detect standard classical & jazz cadences between two consecutive chords in `key`.
pub fn detect_cadence(prev: &Chord, next: &Chord, key: &Key) -> Option<CadenceKind> {
    let s1 = (prev.root.chroma() as i16 - key.tonic.chroma() as i16).rem_euclid(12);
    let s2 = (next.root.chroma() as i16 - key.tonic.chroma() as i16).rem_euclid(12);
    let prev_is_dom = matches!(
        prev.quality,
        ChordQuality::Dominant7 | ChordQuality::Dominant7Alt | ChordQuality::Major | ChordQuality::Dominant7Sus4
    );
    match (s1, s2, prev_is_dom) {
        (7, 0, true) => Some(CadenceKind::Authentic),
        (1, 0, true) => Some(CadenceKind::TritoneSubAuthentic),
        (10, 0, true) => Some(CadenceKind::Backdoor),
        (5, 0, _) => Some(CadenceKind::Plagal),
        (7, 9, true) | (7, 8, true) => Some(CadenceKind::Deceptive),
        (_, 7, _) if s1 != 7 => Some(CadenceKind::Half),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roman_numeral_realize_and_analyze() {
        let c_maj: Key = "C major".parse().unwrap();

        let v7_of_ii: RomanNumeral = "V7/ii".parse().unwrap();
        assert_eq!(v7_of_ii.realize(&c_maj).unwrap().to_string(), "A7");

        let bii7: RomanNumeral = "bII7".parse().unwrap();
        let db7 = bii7.realize(&c_maj).unwrap();
        assert_eq!(db7.to_string(), "Db7");

        let an = analyze_chord_in_key(&db7, &c_maj);
        assert!(an.is_tritone_sub);
        assert_eq!(an.function, HarmonicFunction::Dominant);

        let a7: Chord = "A7".parse().unwrap();
        let a7_an = analyze_chord_in_key(&a7, &c_maj);
        assert_eq!(a7_an.roman, "V7/ii");
        assert_eq!(a7_an.secondary_dominant_of, Some(2));

        let g7: Chord = "G7".parse().unwrap();
        let cmaj7: Chord = "Cmaj7".parse().unwrap();
        let bb7: Chord = "Bb7".parse().unwrap();
        assert_eq!(detect_cadence(&g7, &cmaj7, &c_maj), Some(CadenceKind::Authentic));
        assert_eq!(detect_cadence(&db7, &cmaj7, &c_maj), Some(CadenceKind::TritoneSubAuthentic));
        assert_eq!(detect_cadence(&bb7, &cmaj7, &c_maj), Some(CadenceKind::Backdoor));
    }

    #[test]
    fn classical_inversions_neapolitan_and_augmented_sixths() {
        let c_maj: Key = "C major".parse().unwrap();
        let a_min: Key = "A minor".parse().unwrap();

        let i6 = RomanNumeral::parse_classical("I6").unwrap();
        assert_eq!(i6.inversion, Some(1));
        assert_eq!(i6.realize(&c_maj).unwrap().to_string(), "C/E");

        let i64: RomanNumeral = "I64".parse().unwrap();
        assert_eq!(i64.inversion, Some(2));
        assert_eq!(i64.realize(&c_maj).unwrap().to_string(), "C/G");

        let v65: RomanNumeral = "V65".parse().unwrap();
        assert_eq!(v65.realize(&c_maj).unwrap().to_string(), "G7/B");

        let v43: RomanNumeral = "V43".parse().unwrap();
        assert_eq!(v43.realize(&c_maj).unwrap().to_string(), "G7/D");

        let v42: RomanNumeral = "V42".parse().unwrap();
        assert_eq!(v42.realize(&c_maj).unwrap().to_string(), "G7/F");

        let n6: RomanNumeral = "N6".parse().unwrap();
        assert_eq!(n6.realize(&c_maj).unwrap().to_string(), "Db/F");

        // Exact enharmonic spelling for It+6, Fr+6, Ger+6 in C major!
        let it6: RomanNumeral = "It+6".parse().unwrap();
        let it_pcs: Vec<String> = it6.realize_pitch_classes(&c_maj).unwrap().iter().map(|p| p.to_string()).collect();
        assert_eq!(it_pcs, vec!["Ab", "C", "F#"]);

        let fr6: RomanNumeral = "Fr+6".parse().unwrap();
        let fr_pcs: Vec<String> = fr6.realize_pitch_classes(&c_maj).unwrap().iter().map(|p| p.to_string()).collect();
        assert_eq!(fr_pcs, vec!["Ab", "C", "D", "F#"]);

        let ger6: RomanNumeral = "Ger+6".parse().unwrap();
        let ger_pcs: Vec<String> = ger6.realize_pitch_classes(&c_maj).unwrap().iter().map(|p| p.to_string()).collect();
        assert_eq!(ger_pcs, vec!["Ab", "C", "Eb", "F#"]);

        // Minor key natural degrees & raised vii°7
        let vi_min = RomanNumeral::parse_classical("VI").unwrap();
        assert_eq!(vi_min.realize(&a_min).unwrap().to_string(), "F");
        let vii_dim = RomanNumeral::parse_classical("vii°7").unwrap();
        assert_eq!(vii_dim.realize(&a_min).unwrap().to_string(), "G#dim7");
    }

    #[test]
    fn explicit_dialect_classical_vs_jazz_disambiguation() {
        let c_maj: Key = "C major".parse().unwrap();

        // Classical I6 = 1st-inversion tonic Major triad (C/E, inversion = 1)
        let cls_i6 = RomanNumeral::parse_with_dialect("I6", Dialect::Classical).unwrap();
        assert_eq!(cls_i6.quality, ChordQuality::Major);
        assert_eq!(cls_i6.inversion, Some(1));
        assert_eq!(cls_i6.inversion_index(), 1);
        assert_eq!(cls_i6.realize(&c_maj).unwrap().to_string(), "C/E");
        assert_eq!(cls_i6.format_with_dialect(Dialect::Classical), "I6");

        // Jazz I6 = root-position tonic Major6 chord (C6, inversion = 0)
        let jazz_i6 = RomanNumeral::parse_with_dialect("I6", Dialect::Jazz).unwrap();
        assert_eq!(jazz_i6.quality, ChordQuality::Major6);
        assert_eq!(jazz_i6.inversion, Some(0));
        assert_eq!(jazz_i6.inversion_index(), 0);
        assert_eq!(jazz_i6.realize(&c_maj).unwrap().to_string(), "C6");
        assert_eq!(jazz_i6.format_with_dialect(Dialect::Jazz), "I6");

        // Classical vs Jazz formatting of chords
        let half_dim: Chord = "Bm7b5".parse().unwrap();
        assert_eq!(
            half_dim.format_with_dialect(crate::chords::SymbolStyle::Ascii, Dialect::Jazz),
            "Bm7b5"
        );
        assert_eq!(
            half_dim.format_with_dialect(crate::chords::SymbolStyle::Unicode, Dialect::Classical),
            "Bø7"
        );
        assert_eq!(
            half_dim.format_with_dialect(crate::chords::SymbolStyle::Ascii, Dialect::Classical),
            "Bø7"
        );
    }
}
