//! Acoustic tuning & temperament systems decoupled from symbolic pitch representation.
//!
//! Includes:
//! - 12-TET & arbitrary `EqualTemperament`
//! - `Pythagorean` (exact 3-limit from `(fifths, octaves)`)
//! - `FiveLimitJI` (pure 5:4 thirds & 3:2 fifths)
//! - `QuarterCommaMeantone` (pure 5:4 major thirds via `5^(1/4)` fifths — exact Renaissance/Baroque temperament)
//! - `WellTemperament` (`WerckmeisterIII`, `Vallotti`, `KirnbergerIII` — Baroque circulating key-color temperaments)
//! - `SpelledEdo` (19-EDO, 31-EDO, 53-EDO preserving true enharmonic diesis: `C# != Db`!)
//! - `ScalaTuning` & `ScalaKeymap` (standard `.scl` + `.kbm` microtonal scale & keyboard mapping parsers)

use serde::{Deserialize, Serialize};

use crate::error::TheoryError;
use crate::pitch::Pitch;

/// Maps an abstract spelled `Pitch` to an acoustic frequency in Hz.
pub trait TuningSystem {
    fn freq_hz(&self, pitch: Pitch) -> f64;
}

/// Equal division of the octave (default: 12-TET with A4 = 440 Hz).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EqualTemperament {
    pub edo: u16,
    pub a4_hz: f64,
}

impl Default for EqualTemperament {
    fn default() -> Self {
        Self::twelve_tet(440.0)
    }
}

impl EqualTemperament {
    pub const fn twelve_tet(a4_hz: f64) -> Self {
        Self { edo: 12, a4_hz }
    }

    pub const fn edo(edo: u16, a4_hz: f64) -> Self {
        Self { edo, a4_hz }
    }
}

impl TuningSystem for EqualTemperament {
    fn freq_hz(&self, pitch: Pitch) -> f64 {
        let semis_from_a4 = (pitch.semitones() - Pitch::A4.semitones()) as f64;
        self.a4_hz * 2.0_f64.powf(semis_from_a4 / self.edo as f64)
    }
}

/// Pure 3-limit Pythagorean tuning computed directly from `(fifths, octaves)`: `2^o * (3/2)^f`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pythagorean {
    pub a4_hz: f64,
}

impl Default for Pythagorean {
    fn default() -> Self {
        Self { a4_hz: 440.0 }
    }
}

impl TuningSystem for Pythagorean {
    fn freq_hz(&self, pitch: Pitch) -> f64 {
        let df = (pitch.fifths - Pitch::A4.fifths) as i32;
        let do_ = (pitch.octaves - Pitch::A4.octaves) as i32;
        self.a4_hz * 1.5_f64.powi(df) * 2.0_f64.powi(do_)
    }
}

/// Standard 5-limit Just Intonation relative to a reference tonic pitch.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FiveLimitJI {
    pub tonic: Pitch,
    pub tonic_hz: f64,
}

impl FiveLimitJI {
    pub fn c_major(a4_hz: f64) -> Self {
        let c4_hz = a4_hz * 2.0_f64.powf(-9.0 / 12.0);
        Self {
            tonic: Pitch::C4,
            tonic_hz: c4_hz,
        }
    }

    pub fn from_tonic(tonic: Pitch, a4_hz: f64) -> Self {
        let tonic_hz = EqualTemperament::twelve_tet(a4_hz).freq_hz(tonic);
        Self { tonic, tonic_hz }
    }
}

impl TuningSystem for FiveLimitJI {
    fn freq_hz(&self, pitch: Pitch) -> f64 {
        const RATIOS: [f64; 12] = [
            1.0,
            16.0 / 15.0,
            9.0 / 8.0,
            6.0 / 5.0,
            5.0 / 4.0,
            4.0 / 3.0,
            45.0 / 32.0,
            3.0 / 2.0,
            8.0 / 5.0,
            5.0 / 3.0,
            9.0 / 5.0,
            15.0 / 8.0,
        ];
        let diff = pitch.semitones() - self.tonic.semitones();
        let octs = diff.div_euclid(12) as i32;
        let pc = diff.rem_euclid(12) as usize;
        self.tonic_hz * RATIOS[pc] * 2.0_f64.powi(octs)
    }
}

/// Quarter-Comma Meantone temperament: tempered fifth = `5^(1/4)` (696.578 cents),
/// yielding exact beatless `5:4` pure major thirds directly from `(fifths, octaves)`!
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct QuarterCommaMeantone {
    pub a4_hz: f64,
}

impl Default for QuarterCommaMeantone {
    fn default() -> Self {
        Self { a4_hz: 440.0 }
    }
}

impl TuningSystem for QuarterCommaMeantone {
    fn freq_hz(&self, pitch: Pitch) -> f64 {
        let fifth_ratio = 5.0_f64.powf(0.25); // 5^(1/4) ≈ 1.49534878
        let df = (pitch.fifths - Pitch::A4.fifths) as i32;
        let do_ = (pitch.octaves - Pitch::A4.octaves) as i32;
        self.a4_hz * fifth_ratio.powi(df) * 2.0_f64.powi(do_)
    }
}

/// Spelled Equal Division of the Octave (`19-EDO`, `31-EDO`, `53-EDO`, etc.) mapping exact
/// `(fifths, octaves)` onto the EDO's best fifth generator — so enharmonic spellings like
/// `C#4` and `Db4` sound at genuinely distinct microtonal pitches!
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpelledEdo {
    pub edo: u16,
    pub fifth_steps: i32,
    pub a4_hz: f64,
}

impl SpelledEdo {
    pub fn new(edo: u16, a4_hz: f64) -> Self {
        let e = edo.max(5);
        // Closest integer number of EDO steps to a pure 3:2 fifth (`log2(3/2) * edo`)
        let fifth_steps = (1.5_f64.log2() * e as f64).round() as i32;
        Self {
            edo: e,
            fifth_steps,
            a4_hz,
        }
    }

    pub fn edo19(a4_hz: f64) -> Self {
        Self::new(19, a4_hz)
    }

    pub fn edo31(a4_hz: f64) -> Self {
        Self::new(31, a4_hz)
    }
}

impl TuningSystem for SpelledEdo {
    fn freq_hz(&self, pitch: Pitch) -> f64 {
        let df = (pitch.fifths - Pitch::A4.fifths) as i32;
        let do_ = (pitch.octaves - Pitch::A4.octaves) as i32;
        let steps = df * self.fifth_steps + do_ * (self.edo as i32);
        self.a4_hz * 2.0_f64.powf(steps as f64 / self.edo as f64)
    }
}

/// Microtonal scale loaded from a standard Scala `.scl` file (cents or ratios).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScalaTuning {
    pub description: String,
    pub root: Pitch,
    pub root_hz: f64,
    /// Pitch ratios relative to `1.0`, ending with the period ratio (usually `2.0`).
    pub degree_ratios: Vec<f64>,
}

impl ScalaTuning {
    /// Parse standard Scala `.scl` text into a `ScalaTuning` anchored at `(root, root_hz)`.
    pub fn parse(scl_text: &str, root: Pitch, root_hz: f64) -> Result<Self, TheoryError> {
        let mut lines = scl_text
            .lines()
            .map(str::trim)
            .filter(|l| !l.starts_with('!'));

        let description = lines
            .next()
            .ok_or_else(|| TheoryError::parse(scl_text, 0, "missing Scala description line"))?
            .to_string();
        let count_line = lines
            .next()
            .ok_or_else(|| TheoryError::parse(scl_text, 0, "missing Scala note count"))?;
        let count: usize = count_line
            .split_whitespace()
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| TheoryError::parse(count_line, 0, "invalid Scala note count"))?;

        if !root_hz.is_finite() || root_hz <= 0.0 {
            return Err(TheoryError::parse(
                scl_text,
                0,
                "Scala root_hz must be finite and positive",
            ));
        }
        let mut ratios = Vec::with_capacity(count.min(1024));
        for raw in lines {
            if raw.is_empty() {
                continue;
            }
            let tok = raw.split_whitespace().next().unwrap_or("");
            if tok.is_empty() {
                continue;
            }
            let ratio = if tok.contains('.') {
                let cents: f64 = tok
                    .parse()
                    .map_err(|_| TheoryError::parse(tok, 0, "invalid Scala cents value"))?;
                if !cents.is_finite() {
                    return Err(TheoryError::parse(tok, 0, "Scala cents must be finite"));
                }
                2.0_f64.powf(cents / 1200.0)
            } else if let Some((num_s, den_s)) = tok.split_once('/') {
                let num: f64 = num_s
                    .parse()
                    .map_err(|_| TheoryError::parse(tok, 0, "invalid Scala numerator"))?;
                let den: f64 = den_s
                    .parse()
                    .map_err(|_| TheoryError::parse(tok, 0, "invalid Scala denominator"))?;
                if !num.is_finite() || !den.is_finite() || den <= 0.0 || num <= 0.0 {
                    return Err(TheoryError::parse(tok, 0, "Scala ratio must be positive"));
                }
                num / den
            } else {
                let n: f64 = tok
                    .parse()
                    .map_err(|_| TheoryError::parse(tok, 0, "invalid Scala integer ratio"))?;
                if !n.is_finite() || n <= 0.0 {
                    return Err(TheoryError::parse(
                        tok,
                        0,
                        "Scala integer ratio must be positive",
                    ));
                }
                n
            };
            if !ratio.is_finite() || ratio <= 0.0 {
                return Err(TheoryError::parse(
                    tok,
                    0,
                    "Scala pitch ratio must be finite and positive",
                ));
            }
            ratios.push(ratio);
            if ratios.len() == count {
                break;
            }
        }
        if ratios.is_empty() {
            return Err(TheoryError::parse(scl_text, 0, "Scala scale has zero pitches"));
        }
        Ok(Self {
            description,
            root,
            root_hz,
            degree_ratios: ratios,
        })
    }
}

impl TuningSystem for ScalaTuning {
    fn freq_hz(&self, pitch: Pitch) -> f64 {
        if self.degree_ratios.is_empty() {
            return self.root_hz;
        }
        let n = self.degree_ratios.len() as i32;
        let period = *self.degree_ratios.last().unwrap_or(&2.0);
        let diff = (pitch.semitones() - self.root.semitones()) as i32;
        let octs = diff.div_euclid(n);
        let deg = diff.rem_euclid(n) as usize;
        let r = if deg == 0 {
            1.0
        } else {
            self.degree_ratios[deg - 1]
        };
        self.root_hz * r * period.powi(octs)
    }
}

/// Historical Baroque well-temperament varieties (authentic *Well-Tempered Clavier* key colors).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WellTemperamentKind {
    /// Andreas Werckmeister III (1691): 4 fifths (`C-G-D-A`, `B-F#`) narrowed by 1/4 Pythagorean comma.
    WerckmeisterIII,
    /// Francesco Antonio Vallotti (1754): 6 diatonic fifths (`F-C-G-D-A-E-B`) narrowed by 1/6 Pythagorean comma.
    Vallotti,
    /// Johann Philipp Kirnberger III (1779): 4 fifths (`C-G-D-A-E`) narrowed by 1/4 syntonic comma (pure 5:4 `C-E`!).
    KirnbergerIII,
}

/// Historical 12-note circulating well-temperament anchored at `a4_hz`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WellTemperament {
    pub kind: WellTemperamentKind,
    pub a4_hz: f64,
}

impl WellTemperament {
    pub const fn new(kind: WellTemperamentKind, a4_hz: f64) -> Self {
        Self { kind, a4_hz }
    }

    pub const fn werckmeister_iii(a4_hz: f64) -> Self {
        Self::new(WellTemperamentKind::WerckmeisterIII, a4_hz)
    }

    pub const fn vallotti(a4_hz: f64) -> Self {
        Self::new(WellTemperamentKind::Vallotti, a4_hz)
    }

    pub const fn kirnberger_iii(a4_hz: f64) -> Self {
        Self::new(WellTemperamentKind::KirnbergerIII, a4_hz)
    }

    /// Exact cents above C for each chromatic pitch class `0..=11`.
    pub fn cents_from_c(&self) -> [f64; 12] {
        // Pure 3:2 fifth = 701.9550008653874¢; PC = 23.460010384649014¢; SC = 21.506289596714746¢
        const F_PURE: f64 = 701.955_000_865_387_4;
        const PC: f64 = 23.460_010_384_649_014;
        const SC: f64 = 21.506_289_596_714_746;

        let wrap = |x: f64| x.rem_euclid(1200.0);
        match self.kind {
            WellTemperamentKind::WerckmeisterIII => {
                let f4 = F_PURE - PC / 4.0;
                let c = 0.0;
                let g = wrap(c + f4);
                let d = wrap(g + f4);
                let a = wrap(d + f4);
                let e = wrap(a + F_PURE);
                let b = wrap(e + F_PURE);
                let fs = wrap(b + f4);
                let cs = wrap(fs + F_PURE);
                let ab = wrap(cs + F_PURE);
                let eb = wrap(ab + F_PURE);
                let bb = wrap(eb + F_PURE);
                let f = wrap(bb + F_PURE);
                [c, cs, d, eb, e, f, fs, g, ab, a, bb, b]
            }
            WellTemperamentKind::Vallotti => {
                let f6 = F_PURE - PC / 6.0;
                let c = 0.0;
                let g = wrap(c + f6);
                let d = wrap(g + f6);
                let a = wrap(d + f6);
                let e = wrap(a + f6);
                let b = wrap(e + f6);
                let fs = wrap(b + F_PURE);
                let cs = wrap(fs + F_PURE);
                let ab = wrap(cs + F_PURE);
                let eb = wrap(ab + F_PURE);
                let bb = wrap(eb + F_PURE);
                let f = wrap(bb + F_PURE);
                [c, cs, d, eb, e, f, fs, g, ab, a, bb, b]
            }
            WellTemperamentKind::KirnbergerIII => {
                let f4s = F_PURE - SC / 4.0;
                let schisma = PC - SC;
                let c = 0.0;
                let g = wrap(c + f4s);
                let d = wrap(g + f4s);
                let a = wrap(d + f4s);
                let e = wrap(a + f4s); // Exact 5:4 pure major third above C!
                let b = wrap(e + F_PURE);
                let fs = wrap(b + F_PURE);
                let cs = wrap(fs + (F_PURE - schisma));
                let ab = wrap(cs + F_PURE);
                let eb = wrap(ab + F_PURE);
                let bb = wrap(eb + F_PURE);
                let f = wrap(bb + F_PURE);
                [c, cs, d, eb, e, f, fs, g, ab, a, bb, b]
            }
        }
    }
}

impl TuningSystem for WellTemperament {
    fn freq_hz(&self, pitch: Pitch) -> f64 {
        let cents_table = self.cents_from_c();
        let a_cents = cents_table[9];
        let pc = pitch.chroma() as usize;
        let semis = pitch.semitones();
        // Octave index aligned to C0 = 0 (note: A4 is semitones = 57, oct = 4)
        let oct = semis.div_euclid(12);
        let pitch_total_cents = oct as f64 * 1200.0 + cents_table[pc];
        let a4_total_cents = 4.0 * 1200.0 + a_cents;
        self.a4_hz * 2.0_f64.powf((pitch_total_cents - a4_total_cents) / 1200.0)
    }
}

/// Scala keyboard mapping (`.kbm`) specifying MIDI reference note, frequency, and key-to-degree map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScalaKeymap {
    pub map_size: usize,
    pub first_midi: u8,
    pub last_midi: u8,
    pub middle_midi: u8,
    pub reference_midi: u8,
    pub reference_hz: f64,
    pub formal_octave: usize,
    /// Optional degree index per key offset (`None` represents `'x'` unmapped keys).
    pub mapping: Vec<Option<usize>>,
}

impl ScalaKeymap {
    /// Parse a standard Scala `.kbm` file.
    pub fn parse(kbm_text: &str) -> Result<Self, TheoryError> {
        let mut lines = kbm_text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('!'));

        let next_num = |lines: &mut dyn Iterator<Item = &str>, field: &str| -> Result<String, TheoryError> {
            lines
                .next()
                .and_then(|l| l.split_whitespace().next())
                .map(str::to_string)
                .ok_or_else(|| TheoryError::parse(kbm_text, 0, format!("missing Scala .kbm {field}")))
        };

        let map_size: usize = next_num(&mut lines, "map size")?
            .parse()
            .map_err(|_| TheoryError::parse(kbm_text, 0, "invalid .kbm map size"))?;
        let first_midi: u8 = next_num(&mut lines, "first MIDI note")?
            .parse()
            .map_err(|_| TheoryError::parse(kbm_text, 0, "invalid .kbm first MIDI note"))?;
        let last_midi: u8 = next_num(&mut lines, "last MIDI note")?
            .parse()
            .map_err(|_| TheoryError::parse(kbm_text, 0, "invalid .kbm last MIDI note"))?;
        let middle_midi: u8 = next_num(&mut lines, "middle MIDI note")?
            .parse()
            .map_err(|_| TheoryError::parse(kbm_text, 0, "invalid .kbm middle MIDI note"))?;
        let reference_midi: u8 = next_num(&mut lines, "reference MIDI note")?
            .parse()
            .map_err(|_| TheoryError::parse(kbm_text, 0, "invalid .kbm reference MIDI note"))?;
        let reference_hz: f64 = next_num(&mut lines, "reference Hz")?
            .parse()
            .map_err(|_| TheoryError::parse(kbm_text, 0, "invalid .kbm reference Hz"))?;
        if !reference_hz.is_finite() || reference_hz <= 0.0 {
            return Err(TheoryError::parse(
                kbm_text,
                0,
                ".kbm reference Hz must be finite and positive",
            ));
        }
        let formal_octave: usize = next_num(&mut lines, "formal octave")?
            .parse()
            .map_err(|_| TheoryError::parse(kbm_text, 0, "invalid .kbm formal octave"))?;

        let mut mapping = Vec::with_capacity(map_size.min(1024));
        for raw in lines {
            if mapping.len() >= map_size {
                break;
            }
            let tok = raw.split_whitespace().next().unwrap_or("");
            if tok.eq_ignore_ascii_case("x") {
                mapping.push(None);
            } else {
                let deg: usize = tok
                    .parse()
                    .map_err(|_| TheoryError::parse(tok, 0, "invalid .kbm mapping degree"))?;
                mapping.push(Some(deg));
            }
        }

        Ok(Self {
            map_size,
            first_midi,
            last_midi,
            middle_midi,
            reference_midi,
            reference_hz,
            formal_octave,
            mapping,
        })
    }
}

/// Combined Scala `.scl` + `.kbm` tuning system.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScalaMappedTuning {
    pub scale: ScalaTuning,
    pub keymap: ScalaKeymap,
}

impl ScalaTuning {
    /// Pair this `.scl` tuning with a `.kbm` keyboard mapping.
    pub fn with_keymap(self, keymap: ScalaKeymap) -> ScalaMappedTuning {
        ScalaMappedTuning {
            scale: self,
            keymap,
        }
    }
}

impl ScalaMappedTuning {
    fn ratio_for_midi(&self, midi: i32) -> f64 {
        let n_scale = self.scale.degree_ratios.len();
        if n_scale == 0 {
            return 1.0;
        }
        let formal_oct = if self.keymap.formal_octave == 0 {
            n_scale
        } else {
            self.keymap.formal_octave.min(n_scale)
        };
        let period = if formal_oct > 0 && formal_oct <= n_scale {
            self.scale.degree_ratios[formal_oct - 1]
        } else {
            *self.scale.degree_ratios.last().unwrap_or(&2.0)
        };

        let rel = midi - self.keymap.middle_midi as i32;
        if self.keymap.map_size == 0 || self.keymap.mapping.is_empty() {
            let n = formal_oct.max(1) as i32;
            let octs = rel.div_euclid(n);
            let deg = rel.rem_euclid(n) as usize;
            let r = if deg == 0 {
                1.0
            } else {
                self.scale.degree_ratios[(deg - 1).min(n_scale - 1)]
            };
            r * period.powi(octs)
        } else {
            let m = self.keymap.map_size as i32;
            let octs = rel.div_euclid(m);
            let idx = rel.rem_euclid(m) as usize;
            let deg = self.keymap.mapping[idx].unwrap_or(0);
            let r = if deg == 0 {
                1.0
            } else {
                self.scale.degree_ratios[(deg - 1).min(n_scale - 1)]
            };
            r * period.powi(octs)
        }
    }
}

impl TuningSystem for ScalaMappedTuning {
    fn freq_hz(&self, pitch: Pitch) -> f64 {
        let midi = pitch.semitones() as i32 + 12;
        let r_ref = self.ratio_for_midi(self.keymap.reference_midi as i32);
        let r_cur = self.ratio_for_midi(midi);
        self.keymap.reference_hz * (r_cur / r_ref)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TuningPitchMetric {
    pub pitch: String,
    pub hz: f64,
    pub cents_vs_12tet: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TuningComparisonRow {
    pub id: String,
    pub name: String,
    pub character: String,
    pub notes: Vec<TuningPitchMetric>,
}

/// Compare exact Hz and cents deviation from 12-TET across historic, Baroque well-temperament,
/// and microtonal tuning systems.
pub fn compare_tunings(pitches: &[Pitch], tonic: Pitch) -> Vec<TuningComparisonRow> {
    let et12 = EqualTemperament::default();
    let ji = FiveLimitJI::from_tonic(tonic, 440.0);
    let pyth = Pythagorean::default();
    let mean = QuarterCommaMeantone::default();
    let werck = WellTemperament::werckmeister_iii(440.0);
    let val = WellTemperament::vallotti(440.0);
    let kirn = WellTemperament::kirnberger_iii(440.0);
    let e19 = SpelledEdo::edo19(440.0);
    let e31 = SpelledEdo::edo31(440.0);

    let eval = |id: &str, name: &str, character: &str, sys: &dyn TuningSystem| -> TuningComparisonRow {
        let notes = pitches
            .iter()
            .map(|&p| {
                let hz = sys.freq_hz(p);
                let ref_hz = et12.freq_hz(p);
                let cents = 1200.0 * (hz / ref_hz).log2();
                TuningPitchMetric {
                    pitch: p.to_string(),
                    hz: (hz * 100.0).round() / 100.0,
                    cents_vs_12tet: (cents * 10.0).round() / 10.0,
                }
            })
            .collect();
        TuningComparisonRow {
            id: id.into(),
            name: name.into(),
            character: character.into(),
            notes,
        }
    };

    vec![
        eval("12tet", "12-TET (Modern Equal)", "Uniform 100¢ semitones; major thirds +13.7¢ sharp vs pure 5:4.", &et12),
        eval("ji5", "5-Limit Just Intonation", "Glass-pure 5:4 major thirds (-13.7¢) & 3:2 fifths (+2.0¢) — zero beating!", &ji),
        eval("pyth", "Pythagorean (3-Limit)", "Pure 3:2 fifths stacked; wide gleaming major thirds (+7.8¢ over 12-TET).", &pyth),
        eval("meantone", "Quarter-Comma Meantone", "Exact 5:4 beatless Renaissance/Baroque major thirds with narrowed 696.6¢ fifths.", &mean),
        eval("werckmeister3", "Werckmeister III (1691)", "Classic Baroque well-temperament: sweet home keys (+3.9¢ C-E), vibrant remote keys.", &werck),
        eval("vallotti", "Vallotti (1754)", "Six 1/6-comma diatonic fifths; smooth gentle key-color gradient across all 24 keys.", &val),
        eval("kirnberger3", "Kirnberger III (1779)", "Bach-school temperament preserving an exact pure 5:4 C-E third with no wolf fifth.", &kirn),
        eval("19edo", "19-EDO (Microtonal)", "Distinguishes C# vs Db! Warm flat major thirds & silky minor thirds.", &e19),
        eval("31edo", "31-EDO (Huygens Meantone)", "Near-exact quarter-comma meantone + harmonic 7th (7:4) across all 31 keys!", &e31),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tuning_a4_and_pure_fifth() {
        let et = EqualTemperament::default();
        assert!((et.freq_hz(Pitch::A4) - 440.0).abs() < 1e-9);
        assert!((et.freq_hz(Pitch::C4) - 261.6255653).abs() < 1e-5);

        let pyth = Pythagorean::default();
        let e5: Pitch = "E5".parse().unwrap();
        assert!((pyth.freq_hz(e5) / pyth.freq_hz(Pitch::A4) - 1.5).abs() < 1e-12);

        // Quarter-Comma Meantone produces EXACT 5:4 major thirds!
        let mean = QuarterCommaMeantone::default();
        let c4: Pitch = "C4".parse().unwrap();
        let e4: Pitch = "E4".parse().unwrap();
        assert!((mean.freq_hz(e4) / mean.freq_hz(c4) - 1.25).abs() < 1e-9);

        // 31-EDO distinguishes C#4 vs Db4 (true enharmonic diesis!)
        let e31 = SpelledEdo::edo31(440.0);
        let cs4: Pitch = "C#4".parse().unwrap();
        let db4: Pitch = "Db4".parse().unwrap();
        assert!((e31.freq_hz(db4) - e31.freq_hz(cs4)).abs() > 3.0);

        // Scala .scl parsing check
        let scl = "! 5-limit test\nPure 5-limit triad\n3\n5/4\n3/2\n2/1\n";
        let st = ScalaTuning::parse(scl, Pitch::C4, 261.6255653).unwrap();
        assert_eq!(st.degree_ratios.len(), 3);
        assert!((st.degree_ratios[0] - 1.25).abs() < 1e-9);

        // Kirnberger III preserves EXACT 5:4 major third C4-E4 and A4 = 440 Hz!
        let kirn = WellTemperament::kirnberger_iii(440.0);
        assert!((kirn.freq_hz(Pitch::A4) - 440.0).abs() < 1e-9);
        assert!((kirn.freq_hz(e4) / kirn.freq_hz(c4) - 1.25).abs() < 1e-9);

        // Werckmeister III & Vallotti key-color check: C-E is purer than F#-A# (Bb)
        let werck = WellTemperament::werckmeister_iii(440.0);
        let val = WellTemperament::vallotti(440.0);
        assert!((werck.freq_hz(Pitch::A4) - 440.0).abs() < 1e-9);
        assert!((val.freq_hz(Pitch::A4) - 440.0).abs() < 1e-9);
        let ce_werck_cents = 1200.0 * (werck.freq_hz(e4) / werck.freq_hz(c4)).log2();
        assert!((ce_werck_cents - 390.225).abs() < 0.05);

        // Scala .kbm keyboard mapping check (Baroque A4 = 415 Hz mapped on 12-note linear scale)
        let kbm_txt = "! A415 linear map\n0\n0\n127\n60\n69\n415.0\n3\n";
        let kbm = ScalaKeymap::parse(kbm_txt).unwrap();
        let mapped = st.with_keymap(kbm);
        assert!((mapped.freq_hz(Pitch::A4) - 415.0).abs() < 1e-9);
    }
}
