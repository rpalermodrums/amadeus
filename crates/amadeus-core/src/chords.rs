//! Chord AST, zero-regex recursive-descent symbol parser, formatter, and chord detector.

use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::TheoryError;
use crate::pcset::PCSet;
use crate::pitch::{parse_spc_prefix, Interval, Pitch, SpelledPitchClass, SpellingPreference};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ChordQuality {
    Major,
    Minor,
    Diminished,
    Augmented,
    Sus2,
    Sus4,
    Power5,
    Major6,
    Minor6,
    Major7,
    Minor7,
    Dominant7,
    HalfDiminished7,
    Diminished7,
    MinorMajor7,
    Augmented7,
    AugmentedMajor7,
    Dominant7Sus4,
    Dominant7Sus2,
    Dominant7Alt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Extension {
    Ninth,
    Eleventh,
    Thirteenth,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Alteration {
    Flat5,
    Sharp5,
    Flat9,
    Sharp9,
    Sharp11,
    Flat13,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Omission {
    Root,
    Third,
    Fifth,
    Seventh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SymbolStyle {
    #[default]
    Ascii,
    Unicode,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Chord {
    pub root: SpelledPitchClass,
    pub quality: ChordQuality,
    pub extensions: BTreeSet<Extension>,
    pub alterations: BTreeSet<Alteration>,
    pub omissions: BTreeSet<Omission>,
    pub bass: Option<SpelledPitchClass>,
}

impl Chord {
    pub fn new(root: SpelledPitchClass, quality: ChordQuality) -> Self {
        Self {
            root,
            quality,
            extensions: BTreeSet::new(),
            alterations: BTreeSet::new(),
            omissions: BTreeSet::new(),
            bass: None,
        }
    }

    /// Exact spelled intervals above the chord root (excluding slash bass).
    pub fn intervals(&self) -> Vec<Interval> {
        use ChordQuality::*;
        use Interval as I;

        let mut ivs: Vec<Interval> = Vec::new();
        if !self.omissions.contains(&Omission::Root) {
            ivs.push(I::P1);
        }

        // Third / suspension
        if !self.omissions.contains(&Omission::Third) {
            match self.quality {
                Major | Augmented | Major6 | Major7 | Dominant7 | Augmented7 | AugmentedMajor7
                | Dominant7Alt => ivs.push(I::MAJOR_3),
                Minor | Diminished | Minor6 | Minor7 | HalfDiminished7 | Diminished7
                | MinorMajor7 => ivs.push(I::MINOR_3),
                Sus2 | Dominant7Sus2 => ivs.push(I::MAJOR_2),
                Sus4 | Dominant7Sus4 => ivs.push(I::P4),
                Power5 => {}
            }
        }

        // Fifth (unless altered or omitted or bare 7alt)
        let has_b5 = self.alterations.contains(&Alteration::Flat5);
        let has_s5 = self.alterations.contains(&Alteration::Sharp5);
        if !self.omissions.contains(&Omission::Fifth) {
            if has_b5 {
                ivs.push(I::DIM_5);
            }
            if has_s5 {
                ivs.push(I::AUG_5);
            }
            if !has_b5 && !has_s5 {
                match self.quality {
                    Diminished | HalfDiminished7 | Diminished7 => ivs.push(I::DIM_5),
                    Augmented | Augmented7 | AugmentedMajor7 => ivs.push(I::AUG_5),
                    Dominant7Alt => {
                        if self.alterations.is_empty() {
                            // Standard altered tensions when bare 7alt is requested
                            ivs.push(I::DIM_5);
                            ivs.push(I::AUG_5);
                        }
                    }
                    _ => ivs.push(I::P5),
                }
            }
        }

        // Sixth or Seventh
        match self.quality {
            Major6 | Minor6 => ivs.push(I::MAJOR_6),
            Major7 | MinorMajor7 | AugmentedMajor7 => {
                if !self.omissions.contains(&Omission::Seventh) {
                    ivs.push(I::MAJOR_7);
                }
            }
            Minor7 | Dominant7 | HalfDiminished7 | Augmented7 | Dominant7Sus4
            | Dominant7Sus2 | Dominant7Alt => {
                if !self.omissions.contains(&Omission::Seventh) {
                    ivs.push(I::MINOR_7);
                }
            }
            Diminished7 => {
                if !self.omissions.contains(&Omission::Seventh) {
                    ivs.push(I::DIM_7);
                }
            }
            _ => {}
        }

        // Extensions
        if self.extensions.contains(&Extension::Ninth)
            && !self.alterations.contains(&Alteration::Flat9)
            && !self.alterations.contains(&Alteration::Sharp9)
        {
            ivs.push(I::MAJOR_9);
        }
        if self.extensions.contains(&Extension::Eleventh)
            && !self.alterations.contains(&Alteration::Sharp11)
        {
            ivs.push(I::P11);
        }
        if self.extensions.contains(&Extension::Thirteenth)
            && !self.alterations.contains(&Alteration::Flat13)
        {
            ivs.push(I::MAJOR_13);
        }

        // Upper-structure alterations
        if self.alterations.contains(&Alteration::Flat9) {
            ivs.push(I::MINOR_9);
        }
        if self.alterations.contains(&Alteration::Sharp9) {
            ivs.push(I::AUG_9);
        }
        if self.alterations.contains(&Alteration::Sharp11) {
            ivs.push(I::AUG_11);
        }
        if self.alterations.contains(&Alteration::Flat13) {
            ivs.push(I::MINOR_13);
        }
        if self.quality == Dominant7Alt && self.alterations.is_empty() {
            ivs.push(I::MINOR_9);
            ivs.push(I::AUG_9);
        }

        ivs
    }

    /// Spelled pitch classes of the chord (in interval order, deduplicated).
    pub fn pitch_classes(&self) -> Vec<SpelledPitchClass> {
        let mut out = Vec::new();
        for iv in self.intervals() {
            let spc = self.root.transpose(iv);
            if !out.contains(&spc) {
                out.push(spc);
            }
        }
        if let Some(b) = self.bass {
            if !out.contains(&b) {
                out.insert(0, b);
            }
        }
        out
    }

    pub fn pcset(&self) -> PCSet {
        PCSet::from_pcs(self.pitch_classes().into_iter().map(SpelledPitchClass::chroma))
    }

    /// Guide tones (3rd and 7th, or 3rd and 6th for 6th chords).
    pub fn guide_tones(&self) -> Vec<SpelledPitchClass> {
        let mut out = Vec::new();
        for iv in self.intervals() {
            let g = iv.simple().generic_number();
            if g == 3 || g == 7 || (g == 6 && matches!(self.quality, ChordQuality::Major6 | ChordQuality::Minor6)) {
                out.push(self.root.transpose(iv));
            }
        }
        out
    }

    /// Non-chord-tone color tensions (9ths, 11ths, 13ths, and altered tensions).
    pub fn tensions(&self) -> Vec<SpelledPitchClass> {
        self.intervals()
            .into_iter()
            .filter(|iv| iv.is_compound())
            .map(|iv| self.root.transpose(iv))
            .collect()
    }

    /// Realize a clean playable default piano voicing anchored near `root_octave` (default `3` or `4`).
    pub fn default_voicing(&self, root_octave: i16) -> Vec<Pitch> {
        let mut pitches = Vec::new();
        let base_root = self.root.in_octave(root_octave);
        if let Some(bass) = self.bass {
            let mut b = bass.in_octave(root_octave - 1);
            while b.semitones() < base_root.semitones() - 12 {
                b = b + Interval::P8;
            }
            while b.semitones() >= base_root.semitones() {
                b = b - Interval::P8;
            }
            pitches.push(b);
        }
        for iv in self.intervals() {
            let p = base_root + iv;
            if !pitches.iter().any(|x| x.is_enharmonic(p)) {
                pitches.push(p);
            }
        }
        pitches.sort();
        pitches
    }

    pub fn transpose(&self, interval: Interval) -> Self {
        Self {
            root: self.root.transpose(interval),
            quality: self.quality,
            extensions: self.extensions.clone(),
            alterations: self.alterations.clone(),
            omissions: self.omissions.clone(),
            bass: self.bass.map(|b| b.transpose(interval)),
        }
    }

    pub fn format(&self, style: SymbolStyle) -> String {
        use ChordQuality::*;
        let mut s = format_spc(self.root, style);

        // Determine highest consecutive natural extension for compact jazz notation
        let has9 = self.extensions.contains(&Extension::Ninth);
        let has11 = self.extensions.contains(&Extension::Eleventh);
        let has13 = self.extensions.contains(&Extension::Thirteenth);
        let is_69 = matches!(self.quality, Major6 | Minor6) && has9 && !has11 && !has13;

        if is_69 {
            match self.quality {
                Major6 => s.push_str("6/9"),
                Minor6 => s.push_str("m6/9"),
                _ => {}
            }
        } else {
            let top_ext = if has13 {
                Some("13")
            } else if has11 {
                Some("11")
            } else if has9 {
                Some("9")
            } else {
                None
            };

            let q_str = match (self.quality, top_ext, style) {
                (Major, None, _) => "".to_string(),
                (Major, Some(e), _) => format!("add{e}"),
                (Minor, None, _) => "m".to_string(),
                (Minor, Some(e), _) => format!("m(add{e})"),
                (Diminished, _, SymbolStyle::Ascii) => "dim".to_string(),
                (Diminished, _, SymbolStyle::Unicode) => "°".to_string(),
                (Augmented, _, _) => "aug".to_string(),
                (Sus2, _, _) => "sus2".to_string(),
                (Sus4, _, _) => "sus4".to_string(),
                (Power5, _, _) => "5".to_string(),
                (Major6, _, _) => "6".to_string(),
                (Minor6, _, _) => "m6".to_string(),
                (Major7, None, SymbolStyle::Ascii) => "maj7".to_string(),
                (Major7, None, SymbolStyle::Unicode) => "Δ7".to_string(),
                (Major7, Some(e), SymbolStyle::Ascii) => format!("maj{e}"),
                (Major7, Some(e), SymbolStyle::Unicode) => format!("Δ{e}"),
                (Minor7, None, _) => "m7".to_string(),
                (Minor7, Some(e), _) => format!("m{e}"),
                (Dominant7, None, _) => "7".to_string(),
                (Dominant7, Some(e), _) => e.to_string(),
                (HalfDiminished7, _, SymbolStyle::Ascii) => "m7b5".to_string(),
                (HalfDiminished7, _, SymbolStyle::Unicode) => "ø7".to_string(),
                (Diminished7, _, SymbolStyle::Ascii) => "dim7".to_string(),
                (Diminished7, _, SymbolStyle::Unicode) => "°7".to_string(),
                (MinorMajor7, None, SymbolStyle::Ascii) => "m(maj7)".to_string(),
                (MinorMajor7, None, SymbolStyle::Unicode) => "mΔ7".to_string(),
                (MinorMajor7, Some(e), SymbolStyle::Ascii) => format!("m(maj{e})"),
                (MinorMajor7, Some(e), SymbolStyle::Unicode) => format!("mΔ{e}"),
                (Augmented7, _, _) => "aug7".to_string(),
                (AugmentedMajor7, _, SymbolStyle::Ascii) => "aug(maj7)".to_string(),
                (AugmentedMajor7, _, SymbolStyle::Unicode) => "augΔ7".to_string(),
                (Dominant7Sus4, None, _) => "7sus4".to_string(),
                (Dominant7Sus4, Some(e), _) => format!("{e}sus4"),
                (Dominant7Sus2, None, _) => "7sus2".to_string(),
                (Dominant7Sus2, Some(e), _) => format!("{e}sus2"),
                (Dominant7Alt, _, _) => "7alt".to_string(),
            };
            s.push_str(&q_str);
        }

        for alt in &self.alterations {
            let tok = match (alt, style) {
                (Alteration::Flat5, SymbolStyle::Ascii) => "b5",
                (Alteration::Flat5, SymbolStyle::Unicode) => "♭5",
                (Alteration::Sharp5, SymbolStyle::Ascii) => "#5",
                (Alteration::Sharp5, SymbolStyle::Unicode) => "♯5",
                (Alteration::Flat9, SymbolStyle::Ascii) => "b9",
                (Alteration::Flat9, SymbolStyle::Unicode) => "♭9",
                (Alteration::Sharp9, SymbolStyle::Ascii) => "#9",
                (Alteration::Sharp9, SymbolStyle::Unicode) => "♯9",
                (Alteration::Sharp11, SymbolStyle::Ascii) => "#11",
                (Alteration::Sharp11, SymbolStyle::Unicode) => "♯11",
                (Alteration::Flat13, SymbolStyle::Ascii) => "b13",
                (Alteration::Flat13, SymbolStyle::Unicode) => "♭13",
            };
            s.push_str(tok);
        }

        for om in &self.omissions {
            let tok = match om {
                Omission::Root => "(no1)",
                Omission::Third => "(no3)",
                Omission::Fifth => "(no5)",
                Omission::Seventh => "(no7)",
            };
            s.push_str(tok);
        }

        if let Some(bass) = self.bass {
            s.push('/');
            s.push_str(&format_spc(bass, style));
        }

        s
    }

    /// Format this chord symbol according to an explicit harmonic `Dialect` (`Classical` vs `Jazz`).
    ///
    /// - `Dialect::Jazz`: identical to `self.format(style)` (`Bm7b5`, `Cmaj7`, `C6`, `G7b9`).
    /// - `Dialect::Classical`: prefers academic/classical harmony notation (`Bø7`, `B°`, `B°7`, `CM7`, `C(add6)`).
    pub fn format_with_dialect(&self, style: SymbolStyle, dialect: crate::harmony::Dialect) -> String {
        if dialect == crate::harmony::Dialect::Jazz {
            return self.format(style);
        }
        use ChordQuality::*;
        let mut s = format_spc(self.root, style);
        let q_str = match self.quality {
            Major => "",
            Minor => "m",
            Diminished => "°",
            Augmented => "+",
            Sus2 => "sus2",
            Sus4 => "sus4",
            Power5 => "5",
            Major6 => "(add6)",
            Minor6 => "m(add6)",
            Major7 => "M7",
            Minor7 => "m7",
            Dominant7 => "7",
            HalfDiminished7 => "ø7",
            Diminished7 => "°7",
            MinorMajor7 => "m(M7)",
            Augmented7 => "+7",
            AugmentedMajor7 => "+M7",
            Dominant7Sus4 => "7sus4",
            Dominant7Sus2 => "7sus2",
            Dominant7Alt => "7alt",
        };
        s.push_str(q_str);
        if let Some(bass) = self.bass {
            s.push('/');
            s.push_str(&format_spc(bass, style));
        }
        s
    }
}

fn format_spc(spc: SpelledPitchClass, style: SymbolStyle) -> String {
    let raw = spc.to_string();
    match style {
        SymbolStyle::Ascii => raw,
        SymbolStyle::Unicode => raw.replace('#', "♯").replace('b', "♭"),
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.format(SymbolStyle::Ascii))
    }
}

impl FromStr for Chord {
    type Err = TheoryError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err(TheoryError::parse(input, 0, "empty chord symbol"));
        }

        // 1. Parse root pitch class
        let (root, root_len) = parse_spc_prefix(trimmed)?;
        let mut body = &trimmed[root_len..];

        // 2. Check optional slash bass (distinguish "/C" from "6/9")
        let mut bass = None;
        if let Some(slash_idx) = body.rfind('/') {
            let after = &body[(slash_idx + 1)..];
            if !after.is_empty() && after.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
                let parsed_bass: SpelledPitchClass = after.parse().map_err(|_| {
                    TheoryError::parse(input, root_len + slash_idx + 1, format!("invalid slash bass `{after}`"))
                })?;
                bass = Some(parsed_bass);
                body = &body[..slash_idx];
            }
        }

        // 3. Recursive-descent parse of quality + extensions + modifiers
        let mut cursor = body;
        let mut quality = ChordQuality::Major;
        let mut extensions = BTreeSet::new();
        let mut alterations = BTreeSet::new();
        let mut omissions = BTreeSet::new();

        // Check leading quality token
        let mut is_minor = false;
        let mut is_maj_explicit = false;
        let mut is_dim = false;
        let mut is_half_dim = false;
        let mut is_aug = false;

        if let Some(rest) = strip_any_prefix(cursor, &["maj", "Maj", "MAJ", "Δ", "M"]) {
            // Careful: "M" followed by nothing or digit/alteration = major; don't eat "Min"
            if cursor.starts_with('M') && (cursor.starts_with("Min") || cursor.starts_with("MIN")) {
                is_minor = true;
                cursor = &cursor[3..];
            } else {
                is_maj_explicit = true;
                cursor = rest;
            }
        } else if let Some(rest) = strip_any_prefix(cursor, &["min", "Min", "MIN", "m", "-"]) {
            is_minor = true;
            cursor = rest;
        } else if let Some(rest) = strip_any_prefix(cursor, &["ø", "Ø"]) {
            is_half_dim = true;
            cursor = rest;
        } else if let Some(rest) = strip_any_prefix(cursor, &["dim", "Dim", "DIM", "°", "o"]) {
            is_dim = true;
            cursor = rest;
        } else if let Some(rest) = strip_any_prefix(cursor, &["aug", "Aug", "AUG", "+"]) {
            is_aug = true;
            cursor = rest;
        }

        // Check minor-major patterns like "m(maj7)", "mΔ7", "mmaj9"
        let mut is_min_maj = false;
        if is_minor {
            if let Some(rest) = strip_any_prefix(cursor, &["(maj", "(Maj", "(Δ", "maj", "Maj", "Δ"]) {
                is_min_maj = true;
                cursor = rest;
            }
        }
        // Check aug-maj patterns like "aug(maj7)", "augΔ7"
        let mut is_aug_maj = false;
        if is_aug {
            if let Some(rest) = strip_any_prefix(cursor, &["(maj", "(Maj", "(Δ", "maj", "Maj", "Δ"]) {
                is_aug_maj = true;
                cursor = rest;
            }
        }

        // Primary chord figure (5, 6/9, 6, 7, 9, 11, 13)
        let mut has_seventh_figure = false;
        if let Some(rest) = cursor.strip_prefix("6/9") {
            quality = if is_minor {
                ChordQuality::Minor6
            } else {
                ChordQuality::Major6
            };
            extensions.insert(Extension::Ninth);
            cursor = rest;
        } else if let Some(rest) = cursor.strip_prefix("13") {
            has_seventh_figure = true;
            extensions.insert(Extension::Ninth);
            extensions.insert(Extension::Thirteenth);
            cursor = rest;
        } else if let Some(rest) = cursor.strip_prefix("11") {
            has_seventh_figure = true;
            extensions.insert(Extension::Ninth);
            extensions.insert(Extension::Eleventh);
            cursor = rest;
        } else if let Some(rest) = cursor.strip_prefix('9') {
            has_seventh_figure = true;
            extensions.insert(Extension::Ninth);
            cursor = rest;
        } else if let Some(rest) = cursor.strip_prefix('7') {
            has_seventh_figure = true;
            cursor = rest;
        } else if let Some(rest) = cursor.strip_prefix('6') {
            quality = if is_minor {
                ChordQuality::Minor6
            } else {
                ChordQuality::Major6
            };
            cursor = rest;
        } else if let Some(rest) = cursor.strip_prefix('5') {
            if !is_minor && !is_dim && !is_aug && !is_maj_explicit {
                quality = ChordQuality::Power5;
                cursor = rest;
            }
        }

        // Resolve base quality from flags
        if quality != ChordQuality::Major6
            && quality != ChordQuality::Minor6
            && quality != ChordQuality::Power5
        {
            quality = if is_half_dim {
                ChordQuality::HalfDiminished7
            } else if is_dim {
                if has_seventh_figure {
                    ChordQuality::Diminished7
                } else {
                    ChordQuality::Diminished
                }
            } else if is_min_maj {
                ChordQuality::MinorMajor7
            } else if is_aug_maj {
                ChordQuality::AugmentedMajor7
            } else if is_aug {
                if has_seventh_figure {
                    ChordQuality::Augmented7
                } else {
                    ChordQuality::Augmented
                }
            } else if is_minor {
                if has_seventh_figure {
                    ChordQuality::Minor7
                } else {
                    ChordQuality::Minor
                }
            } else if is_maj_explicit {
                if has_seventh_figure || cursor.is_empty() && trimmed[root_len..].starts_with('Δ') {
                    ChordQuality::Major7
                } else {
                    ChordQuality::Major
                }
            } else if has_seventh_figure {
                ChordQuality::Dominant7
            } else {
                ChordQuality::Major
            };
        }

        // Parse remaining modifiers in a clean loop: sus4, sus2, alt, add9/11/13, b5/#5/b9/#9/#11/b13, no1/3/5/7
        while !cursor.is_empty() {
            if let Some(rest) = strip_any_prefix(cursor, &["(", ")", ",", " "]) {
                cursor = rest;
                continue;
            }
            if let Some(rest) = strip_any_prefix(cursor, &["sus4", "sus"]) {
                quality = match quality {
                    ChordQuality::Dominant7 => ChordQuality::Dominant7Sus4,
                    ChordQuality::Major => ChordQuality::Sus4,
                    other => other,
                };
                cursor = rest;
            } else if let Some(rest) = cursor.strip_prefix("sus2") {
                quality = match quality {
                    ChordQuality::Dominant7 => ChordQuality::Dominant7Sus2,
                    ChordQuality::Major => ChordQuality::Sus2,
                    other => other,
                };
                cursor = rest;
            } else if let Some(rest) = cursor.strip_prefix("alt") {
                quality = ChordQuality::Dominant7Alt;
                cursor = rest;
            } else if let Some(rest) = strip_any_prefix(cursor, &["add13", "add6"]) {
                extensions.insert(Extension::Thirteenth);
                cursor = rest;
            } else if let Some(rest) = strip_any_prefix(cursor, &["add11", "add4"]) {
                extensions.insert(Extension::Eleventh);
                cursor = rest;
            } else if let Some(rest) = strip_any_prefix(cursor, &["add9", "add2"]) {
                extensions.insert(Extension::Ninth);
                cursor = rest;
            } else if let Some(rest) = strip_any_prefix(cursor, &["#11", "♯11"]) {
                alterations.insert(Alteration::Sharp11);
                cursor = rest;
            } else if let Some(rest) = strip_any_prefix(cursor, &["b13", "♭13"]) {
                alterations.insert(Alteration::Flat13);
                cursor = rest;
            } else if let Some(rest) = strip_any_prefix(cursor, &["b9", "♭9"]) {
                alterations.insert(Alteration::Flat9);
                cursor = rest;
            } else if let Some(rest) = strip_any_prefix(cursor, &["#9", "♯9"]) {
                alterations.insert(Alteration::Sharp9);
                cursor = rest;
            } else if let Some(rest) = strip_any_prefix(cursor, &["b5", "♭5"]) {
                if quality == ChordQuality::Minor7 && alterations.is_empty() && extensions.is_empty() {
                    quality = ChordQuality::HalfDiminished7;
                } else {
                    alterations.insert(Alteration::Flat5);
                }
                cursor = rest;
            } else if let Some(rest) = strip_any_prefix(cursor, &["#5", "♯5", "+"]) {
                alterations.insert(Alteration::Sharp5);
                cursor = rest;
            } else if let Some(rest) = strip_any_prefix(cursor, &["no1", "noroot", "omit1"]) {
                omissions.insert(Omission::Root);
                cursor = rest;
            } else if let Some(rest) = strip_any_prefix(cursor, &["no3", "omit3"]) {
                omissions.insert(Omission::Third);
                cursor = rest;
            } else if let Some(rest) = strip_any_prefix(cursor, &["no5", "omit5"]) {
                omissions.insert(Omission::Fifth);
                cursor = rest;
            } else if let Some(rest) = strip_any_prefix(cursor, &["no7", "omit7"]) {
                omissions.insert(Omission::Seventh);
                cursor = rest;
            } else if let Some(rest) = cursor.strip_prefix("13") {
                extensions.insert(Extension::Thirteenth);
                cursor = rest;
            } else if let Some(rest) = cursor.strip_prefix("11") {
                extensions.insert(Extension::Eleventh);
                cursor = rest;
            } else if let Some(rest) = cursor.strip_prefix('9') {
                extensions.insert(Extension::Ninth);
                cursor = rest;
            } else {
                let offset = input.len().saturating_sub(cursor.len());
                return Err(TheoryError::parse(
                    input,
                    offset,
                    format!("unrecognized chord token `{cursor}`"),
                ));
            }
        }

        Ok(Chord {
            root,
            quality,
            extensions,
            alterations,
            omissions,
            bass,
        })
    }
}

fn strip_any_prefix<'a>(s: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    for p in prefixes {
        if let Some(rest) = s.strip_prefix(p) {
            return Some(rest);
        }
    }
    None
}

/// Ranked result returned by `detect_chords`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChordMatch {
    pub chord: Chord,
    pub exact_match: bool,
    pub bass_is_root: bool,
    pub score: i32,
}

/// Detect and rank candidate chord symbols from a slice of pitches.
pub fn detect_chords(pitches: &[Pitch], allow_rootless: bool) -> Vec<ChordMatch> {
    if pitches.is_empty() {
        return Vec::new();
    }
    let mut sorted = pitches.to_vec();
    sorted.sort();
    let bass_spc = sorted[0].spc();
    let input_pcs = PCSet::from_pcs(sorted.iter().map(|p| p.chroma()));

    let templates: &[(ChordQuality, &[Extension], &[Alteration], i32)] = &[
        (ChordQuality::Major, &[], &[], 0),
        (ChordQuality::Minor, &[], &[], 0),
        (ChordQuality::Diminished, &[], &[], 1),
        (ChordQuality::Augmented, &[], &[], 2),
        (ChordQuality::Sus4, &[], &[], 2),
        (ChordQuality::Sus2, &[], &[], 2),
        (ChordQuality::Major6, &[], &[], 1),
        (ChordQuality::Minor6, &[], &[], 1),
        (ChordQuality::Major7, &[], &[], 0),
        (ChordQuality::Minor7, &[], &[], 0),
        (ChordQuality::Dominant7, &[], &[], 0),
        (ChordQuality::HalfDiminished7, &[], &[], 1),
        (ChordQuality::Diminished7, &[], &[], 1),
        (ChordQuality::MinorMajor7, &[], &[], 2),
        (ChordQuality::Dominant7Sus4, &[], &[], 2),
        (ChordQuality::Major7, &[Extension::Ninth], &[], 2),
        (ChordQuality::Major7, &[Extension::Ninth], &[Alteration::Sharp11], 3),
        (ChordQuality::Minor7, &[Extension::Ninth], &[], 2),
        (ChordQuality::Minor7, &[Extension::Ninth, Extension::Eleventh], &[], 3),
        (ChordQuality::Dominant7, &[Extension::Ninth], &[], 2),
        (ChordQuality::Dominant7, &[Extension::Ninth, Extension::Thirteenth], &[], 3),
        (ChordQuality::Dominant7, &[], &[Alteration::Flat9], 3),
        (ChordQuality::Dominant7, &[], &[Alteration::Sharp9], 3),
        (ChordQuality::Dominant7, &[], &[Alteration::Flat5], 2),
        (ChordQuality::Major6, &[Extension::Ninth], &[], 2),
    ];

    let mut matches = Vec::new();
    for root_pc in 0..12u8 {
        if !allow_rootless && !input_pcs.contains(root_pc) {
            continue;
        }
        // Prefer spelling from input pitches if present
        let root_spc = sorted
            .iter()
            .find(|p| p.chroma() == root_pc)
            .map(|p| p.spc())
            .unwrap_or_else(|| SpelledPitchClass::from_chroma(root_pc, SpellingPreference::Neutral));

        for &(quality, exts, alts, complexity) in templates {
            let mut chord = Chord::new(root_spc, quality);
            for &e in exts {
                chord.extensions.insert(e);
            }
            for &a in alts {
                chord.alterations.insert(a);
            }
            let cand_pcs = chord.pcset();
            let exact = cand_pcs == input_pcs;
            let rootless_match = allow_rootless && !exact && {
                let without_root = PCSet::from_mask(cand_pcs.mask() & !(1u16 << root_pc));
                without_root == input_pcs
            };
            if exact || rootless_match {
                let bass_is_root = bass_spc.chroma() == root_pc;
                if !bass_is_root && exact {
                    chord.bass = Some(bass_spc);
                }
                let mut score = 100 - complexity * 5;
                if exact {
                    score += 20;
                }
                if bass_is_root {
                    score += 25;
                }
                matches.push(ChordMatch {
                    chord,
                    exact_match: exact,
                    bass_is_root,
                    score,
                });
            }
        }
    }

    matches.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.chord.to_string().cmp(&b.chord.to_string()))
    });
    matches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_format_jazz_chords() {
        let samples = [
            "C", "Cm", "C6", "Cm6", "C6/9", "Cmaj7", "Cmaj9#11", "Dm7", "Dm9",
            "G7", "G13b9", "G7alt", "F#7alt/C", "Dm7b5", "Bdim7", "Cm(maj7)", "G9sus4",
        ];
        for sym in samples {
            let parsed: Chord = sym.parse().unwrap_or_else(|e| panic!("failed {sym}: {e}"));
            let formatted = parsed.to_string();
            let reparsed: Chord = formatted
                .parse()
                .unwrap_or_else(|e| panic!("reparse failed {formatted} (from {sym}): {e}"));
            assert_eq!(parsed.pcset(), reparsed.pcset(), "pcset mismatch on {sym}");
        }

        let unicode_half_dim: Chord = "Dø7".parse().unwrap();
        assert_eq!(unicode_half_dim.quality, ChordQuality::HalfDiminished7);
        assert_eq!(unicode_half_dim.to_string(), "Dm7b5");
    }

    #[test]
    fn detect_cmaj9_sharp11() {
        let pitches: Vec<Pitch> = ["C3", "E3", "G3", "B3", "D4", "F#4"]
            .iter()
            .map(|s| s.parse().unwrap())
            .collect();
        let matches = detect_chords(&pitches, false);
        assert!(!matches.is_empty());
        assert_eq!(matches[0].chord.to_string(), "Cmaj9#11");
    }
}
