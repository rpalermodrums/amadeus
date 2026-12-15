//! Musical keys, key signatures, diatonic harmonization, and key-aware MIDI spelling.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::chords::{Chord, ChordQuality};
use crate::error::TheoryError;
use crate::pitch::{Interval, Pitch, SpelledPitchClass, SpellingPreference};
use crate::rhythm::{Rational, Timeline};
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

/// Tonal pitch-class hierarchy profiles for key-finding correlation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum KeyProfile {
    /// Krumhansl & Kessler (1982) perceptual probe-tone hierarchy.
    #[default]
    KrumhanslKessler,
    /// Temperley (2007) empirical Kostka-Payne common-practice corpus weights.
    TemperleyKostkaPayne,
    /// Bellman (2005) / Budge (1943) classical harmonic distribution weights.
    BellmanBudge,
}

impl KeyProfile {
    pub fn weights(self) -> (&'static [f64; 12], &'static [f64; 12]) {
        const KK_MAJ: [f64; 12] = [
            6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
        ];
        const KK_MIN: [f64; 12] = [
            6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
        ];
        const TKP_MAJ: [f64; 12] = [
            0.748, 0.060, 0.488, 0.082, 0.670, 0.460, 0.096, 0.715, 0.104, 0.366, 0.057, 0.400,
        ];
        const TKP_MIN: [f64; 12] = [
            0.712, 0.084, 0.474, 0.618, 0.049, 0.460, 0.105, 0.747, 0.404, 0.067, 0.133, 0.330,
        ];
        const BB_MAJ: [f64; 12] = [
            16.80, 0.86, 12.95, 1.41, 13.49, 11.93, 1.25, 20.28, 1.80, 8.04, 0.62, 10.57,
        ];
        const BB_MIN: [f64; 12] = [
            18.16, 0.69, 12.99, 13.34, 1.07, 11.15, 1.38, 21.07, 7.49, 1.53, 0.92, 10.21,
        ];
        match self {
            KeyProfile::KrumhanslKessler => (&KK_MAJ, &KK_MIN),
            KeyProfile::TemperleyKostkaPayne => (&TKP_MAJ, &TKP_MIN),
            KeyProfile::BellmanBudge => (&BB_MAJ, &BB_MIN),
        }
    }
}

/// Ranked key-detection result returned by `find_key` / `find_key_with_profile`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeyEstimate {
    pub key: Key,
    /// Pearson correlation coefficient in `[-1.0, 1.0]`.
    pub correlation: f64,
}

/// Detect the most likely Major or Natural Minor key from weighted pitch observations
/// using the selected tonal hierarchy `profile`.
pub fn find_key_with_profile(
    weighted_pitches: &[(Pitch, f64)],
    profile: KeyProfile,
) -> Vec<KeyEstimate> {
    let mut hist = [0.0_f64; 12];
    for &(p, w) in weighted_pitches {
        hist[p.chroma() as usize] += w.max(0.0);
    }
    if hist.iter().all(|&x| x == 0.0) {
        return Vec::new();
    }
    let mut out = key_correlations_from_hist(&hist, profile);
    out.sort_by(|a, b| {
        b.correlation
            .partial_cmp(&a.correlation)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

/// Detect the most likely Major or Natural Minor key from weighted pitch observations
/// using the Krumhansl-Kessler tonal hierarchy profiles.
pub fn find_key(weighted_pitches: &[(Pitch, f64)]) -> Vec<KeyEstimate> {
    find_key_with_profile(weighted_pitches, KeyProfile::KrumhanslKessler)
}

fn key_correlations_from_hist(hist: &[f64; 12], profile: KeyProfile) -> Vec<KeyEstimate> {
    let (maj_profile, min_profile) = profile.weights();
    let mut out = Vec::with_capacity(24);
    for tonic_pc in 0..12u8 {
        let tonic = SpelledPitchClass::from_chroma(tonic_pc, SpellingPreference::Neutral);
        let mut rotated = [0.0_f64; 12];
        for i in 0..12 {
            rotated[i] = hist[(tonic_pc as usize + i) % 12];
        }
        out.push(KeyEstimate {
            key: Key::major(tonic),
            correlation: pearson(&rotated, maj_profile),
        });
        out.push(KeyEstimate {
            key: Key::minor(tonic),
            correlation: pearson(&rotated, min_profile),
        });
    }
    out
}

/// Contiguous local key region detected by Viterbi modulation tracking (`track_local_keys`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalKeyRegion {
    pub start_beat: f64,
    pub end_beat: f64,
    pub key: Key,
    pub correlation: f64,
}

/// Track modulating local keys across a `Timeline<Pitch>` via 24-state Viterbi DP.
///
/// Maximizes per-window Pearson correlation minus `switch_penalty * (1.0 + 0.15 * circle_of_fifths_dist)`
/// when modulating between keys, then merges consecutive windows sharing the same key.
pub fn track_local_keys(
    notes: &Timeline<Pitch>,
    window_beats: Rational,
    profile: KeyProfile,
    switch_penalty: f64,
) -> Vec<LocalKeyRegion> {
    if notes.is_empty() {
        return Vec::new();
    }
    let step = window_beats.max(Rational::ONE);
    let total = notes.total_duration().max(step);
    let num_windows = (total.to_f64() / step.to_f64()).ceil().max(1.0) as usize;

    // Build 24 canonical keys in fixed index order [0..24)
    let mut keys_24: Vec<Key> = Vec::with_capacity(24);
    for tonic_pc in 0..12u8 {
        let tonic = SpelledPitchClass::from_chroma(tonic_pc, SpellingPreference::Neutral);
        keys_24.push(Key::major(tonic));
        keys_24.push(Key::minor(tonic));
    }

    // Per-window correlation table [window][24]
    let mut corrs: Vec<[f64; 24]> = Vec::with_capacity(num_windows);
    let mut bounds: Vec<(f64, f64)> = Vec::with_capacity(num_windows);

    for w in 0..num_windows {
        let w_start = Rational::from_int(w as i64) * step;
        let w_end = w_start + step;
        let mut hist = [0.0_f64; 12];
        for ev in notes.events() {
            let ev_end = ev.end();
            if ev_end <= w_start || ev.onset >= w_end {
                continue;
            }
            let overlap = (ev_end.min(w_end) - ev.onset.max(w_start)).to_f64().max(0.05);
            hist[ev.value.chroma() as usize] += overlap;
        }
        let mut row = [0.0_f64; 24];
        if hist.iter().any(|&x| x > 0.0) {
            let ests = key_correlations_from_hist(&hist, profile);
            for (i, e) in ests.into_iter().enumerate() {
                row[i] = e.correlation;
            }
        }
        corrs.push(row);
        bounds.push((w_start.to_f64(), w_end.to_f64()));
    }

    let penalty = switch_penalty.max(0.0);
    let fifths_dist = |a: Key, b: Key| -> f64 {
        let d = (a.signature_fifths() - b.signature_fifths()).rem_euclid(12);
        d.min(12 - d) as f64
    };

    let mut dp = vec![[f64::NEG_INFINITY; 24]; num_windows];
    let mut back = vec![[0usize; 24]; num_windows];

    dp[0] = corrs[0];
    for t in 1..num_windows {
        for c in 0..24 {
            let mut best_prev = 0usize;
            let mut best_val = f64::NEG_INFINITY;
            for p in 0..24 {
                let trans = if p == c {
                    0.0
                } else {
                    penalty * (1.0 + 0.15 * fifths_dist(keys_24[p], keys_24[c]))
                };
                let val = dp[t - 1][p] - trans + corrs[t][c];
                if val > best_val {
                    best_val = val;
                    best_prev = p;
                }
            }
            dp[t][c] = best_val;
            back[t][c] = best_prev;
        }
    }

    let mut chosen = vec![0usize; num_windows];
    let mut best_last = 0usize;
    let mut best_score = f64::NEG_INFINITY;
    for (s, &score) in dp[num_windows - 1].iter().enumerate() {
        if score > best_score {
            best_score = score;
            best_last = s;
        }
    }
    chosen[num_windows - 1] = best_last;
    for t in (1..num_windows).rev() {
        chosen[t - 1] = back[t][chosen[t]];
    }

    // Merge consecutive windows sharing the same key
    let mut regions: Vec<LocalKeyRegion> = Vec::new();
    let mut i = 0;
    while i < num_windows {
        let state = chosen[i];
        let start_beat = bounds[i].0;
        let mut end_beat = bounds[i].1;
        let mut corr_sum = corrs[i][state];
        let mut count = 1usize;
        while i + 1 < num_windows && chosen[i + 1] == state {
            i += 1;
            end_beat = bounds[i].1;
            corr_sum += corrs[i][state];
            count += 1;
        }
        regions.push(LocalKeyRegion {
            start_beat,
            end_beat,
            key: keys_24[state],
            correlation: ((corr_sum / count as f64) * 1000.0).round() / 1000.0,
        });
        i += 1;
    }
    regions
}

fn pearson(x: &[f64; 12], y: &[f64; 12]) -> f64 {
    let mean_x = x.iter().sum::<f64>() / 12.0;
    let mean_y = y.iter().sum::<f64>() / 12.0;
    let mut num = 0.0;
    let mut dx2 = 0.0;
    let mut dy2 = 0.0;
    for i in 0..12 {
        let dx = x[i] - mean_x;
        let dy = y[i] - mean_y;
        num += dx * dy;
        dx2 += dx * dx;
        dy2 += dy * dy;
    }
    let denom = (dx2 * dy2).sqrt();
    if denom <= 1e-12 {
        0.0
    } else {
        num / denom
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

    #[test]
    fn multi_profile_and_viterbi_modulation_tracking() {
        use crate::rhythm::TimedEvent;

        // Build a 3-section modulating piece: 8 beats C major -> 8 beats G major -> 8 beats A minor
        let mut evs = Vec::new();
        let add_chord = |evs: &mut Vec<TimedEvent<Pitch>>, onset: i64, dur: i64, notes: &[&str]| {
            for s in notes {
                evs.push(TimedEvent::new(
                    Rational::from_int(onset),
                    Rational::from_int(dur),
                    s.parse().unwrap(),
                ));
            }
        };
        // Section 1: C major (beats 0..8)
        add_chord(&mut evs, 0, 2, &["C3", "E4", "G4", "C5"]);
        add_chord(&mut evs, 2, 2, &["F3", "A4", "C5", "F4"]);
        add_chord(&mut evs, 4, 2, &["G2", "B3", "D4", "G4", "F4"]);
        add_chord(&mut evs, 6, 2, &["C3", "E4", "G4", "C5"]);
        // Section 2: G major (beats 8..16)
        add_chord(&mut evs, 8, 2, &["G3", "B4", "D5", "G4"]);
        add_chord(&mut evs, 10, 2, &["C3", "E4", "G4", "C5"]);
        add_chord(&mut evs, 12, 2, &["D3", "F#4", "A4", "C5", "D4"]);
        add_chord(&mut evs, 14, 2, &["G3", "B4", "D5", "G4"]);
        // Section 3: A minor (beats 16..24)
        add_chord(&mut evs, 16, 2, &["A2", "C4", "E4", "A4"]);
        add_chord(&mut evs, 18, 2, &["D3", "F4", "A4", "D4"]);
        add_chord(&mut evs, 20, 2, &["E2", "G#3", "B3", "E4", "D4"]);
        add_chord(&mut evs, 22, 2, &["A2", "C4", "E4", "A4"]);

        let tl = Timeline::from_events(evs);
        let regions = track_local_keys(&tl, Rational::from_int(4), KeyProfile::TemperleyKostkaPayne, 0.15);
        let labels: Vec<String> = regions.iter().map(|r| r.key.to_string()).collect();
        assert_eq!(labels, vec!["C major", "G major", "A minor"]);

        // Bellman-Budge & Krumhansl-Kessler agree on C major tonic triad + dominant
        let c_pitches: Vec<(Pitch, f64)> = ["C4", "E4", "G4", "F4", "B4", "D4", "C5"]
            .iter()
            .map(|s| (s.parse().unwrap(), 1.0))
            .collect();
        for profile in [
            KeyProfile::KrumhanslKessler,
            KeyProfile::TemperleyKostkaPayne,
            KeyProfile::BellmanBudge,
        ] {
            let est = find_key_with_profile(&c_pitches, profile);
            assert_eq!(est[0].key, Key::major(SpelledPitchClass::C));
        }
    }
}
