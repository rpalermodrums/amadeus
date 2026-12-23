//! `amadeus-pad` — Ableton Push-inspired isomorphic QWERTY scale grid and
//! 3x3 trackpad chord voicing engine backed by `amadeus-core`, with a panic-safe
//! C ABI (`ffi`) for native desktop/controller frontends.

#![deny(unsafe_op_in_unsafe_fn)]

pub mod ffi;

use amadeus_core::chords::{detect_chords, SymbolStyle};
use amadeus_core::pitch::{Interval, Pitch, SpelledPitchClass, SpellingPreference};
use amadeus_core::scales::Scale;
use amadeus_core::voicing::Voicing;

pub const GRID_ROWS: usize = 3;
pub const GRID_COLS: usize = 10;
pub const VOICING_ROWS: usize = 3;
pub const VOICING_COLS: usize = 3;

pub const SCALE_NAMES: &[&str] = &[
    "major",
    "bebop_major",
    "bebop_dominant",
    "bebop_minor",
    "minor",
    "dorian",
    "mixolydian",
    "lydian",
    "phrygian",
    "locrian",
    "melodic_minor",
    "harmonic_minor",
    "major_pentatonic",
    "minor_pentatonic",
    "blues",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoicingSlot {
    Close,
    Rootless,
    FifthOrSeventhBass,
    Drop2,
    Drop3,
    Drop24,
    Shell,
    Quartal,
    Spread,
}

impl VoicingSlot {
    pub fn from_cell(row: usize, col: usize) -> Option<Self> {
        match (row, col) {
            (0, 0) => Some(Self::Close),
            (0, 1) => Some(Self::Rootless),
            (0, 2) => Some(Self::FifthOrSeventhBass),
            (1, 0) => Some(Self::Drop2),
            (1, 1) => Some(Self::Drop3),
            (1, 2) => Some(Self::Drop24),
            (2, 0) => Some(Self::Shell),
            (2, 1) => Some(Self::Quartal),
            (2, 2) => Some(Self::Spread),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Close => "Close",
            Self::Rootless => "Rootless",
            Self::FifthOrSeventhBass => "5th / 7th Bass",
            Self::Drop2 => "Drop 2",
            Self::Drop3 => "Drop 3",
            Self::Drop24 => "Drop 2&4",
            Self::Shell => "Shell (R-3-7)",
            Self::Quartal => "Quartal",
            Self::Spread => "Spread",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PadKeyInfo {
    pub row: usize,
    pub col: usize,
    pub midi_note: u8,
    pub note_name: String,
    pub degree_number: usize,
    pub is_tonic: bool,
}

#[derive(Debug, Clone)]
pub struct PadEngine {
    /// Tonal center semitone `0..=11` (`0 = C`).
    pub tonal_center: i16,
    /// Index into `SCALE_NAMES`.
    pub scale_index: usize,
    /// 0-indexed degree in the current scale for the active chord.
    pub chord_degree: usize,
    /// Whether the active chord uses 7th-chord voicing (`true`) or triad (`false`).
    pub chord_is_seventh: bool,
    /// Base octave (`0..=7`, default `3` so C3 = 48).
    pub octave: i16,
    /// MIDI velocity (`1..=127`, default `100`).
    pub velocity: u8,
}

impl Default for PadEngine {
    fn default() -> Self {
        Self {
            tonal_center: 0, // C
            scale_index: 0,  // major
            chord_degree: 0, // I
            chord_is_seventh: true,
            octave: 3,
            velocity: 100,
        }
    }
}

impl PadEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn tonic_spc(&self) -> SpelledPitchClass {
        let chroma = (self.tonal_center as i32).rem_euclid(12) as u8;
        SpelledPitchClass::from_chroma(chroma, SpellingPreference::Neutral)
    }

    pub fn scale_name(&self) -> &'static str {
        SCALE_NAMES[self.scale_index % SCALE_NAMES.len()]
    }

    pub fn scale(&self) -> Scale {
        Scale::from_name(self.tonic_spc(), self.scale_name())
            .expect("all SCALE_NAMES are valid built-in scales")
    }

    /// Diatonic row step (Push "4ths In-Key" = 3 scale degrees for 7+-note scales, 2 for 5/6-note scales).
    pub fn row_step(&self) -> usize {
        let len = self.scale().spec.len();
        if len >= 7 {
            3
        } else {
            2
        }
    }

    pub fn set_key_and_scale(&mut self, tonal_center: i32, scale_index: usize) {
        self.tonal_center = tonal_center.rem_euclid(12) as i16;
        self.scale_index = scale_index % SCALE_NAMES.len();
        let scale_len = self.scale().spec.len().max(1);
        self.chord_degree %= scale_len;
    }

    pub fn transpose_semitone(&mut self, delta: i16) {
        self.tonal_center = (self.tonal_center as i32 + delta as i32).rem_euclid(12) as i16;
    }

    pub fn shift_octave(&mut self, delta: i16) {
        self.octave = self.octave.saturating_add(delta).clamp(0, 7);
    }

    pub fn shift_velocity(&mut self, delta: i16) {
        let next = (self.velocity as i32 + delta as i32).clamp(1, 127);
        self.velocity = next as u8;
    }

    pub fn cycle_scale(&mut self, delta: i32) {
        let len = SCALE_NAMES.len() as i64;
        let cur = (self.scale_index % SCALE_NAMES.len()) as i64;
        self.scale_index = (cur + delta as i64).rem_euclid(len) as usize;
        let scale_len = self.scale().spec.len();
        if scale_len > 0 {
            self.chord_degree %= scale_len;
        }
    }

    pub fn cycle_chord_degree(&mut self, delta: i32) {
        let scale_len = self.scale().spec.len().max(1);
        let cur = (self.chord_degree % scale_len) as i64;
        self.chord_degree = (cur + delta as i64).rem_euclid(scale_len as i64) as usize;
    }

    pub fn toggle_seventh(&mut self) {
        self.chord_is_seventh = !self.chord_is_seventh;
    }

    /// Resolve a 0-indexed scale step above `(self.octave)` into an exact `Pitch`.
    pub fn scale_pitch_at_step(&self, step: i32) -> Pitch {
        let scale = self.scale();
        let len = scale.spec.len().max(1) as i32;
        let oct_shift = step.div_euclid(len).clamp(-16, 16) as i16;
        let deg_idx = step.rem_euclid(len) as usize;
        let target_octave = self.octave.clamp(0, 7).saturating_add(oct_shift);
        let root = self.tonic_spc().in_octave(target_octave);
        root + scale.spec.intervals[deg_idx]
    }

    pub fn pitch_to_midi(p: Pitch) -> u8 {
        (p.semitones() as i32 + 12).clamp(0, 127) as u8
    }

    /// Map a Push-style 3x10 QWERTY grid cell `(row 0..3, col 0..10)` where `row 0` is bottom (`zxcv...`).
    pub fn pad_key_info(&self, row: usize, col: usize) -> Option<PadKeyInfo> {
        if row >= GRID_ROWS || col >= GRID_COLS {
            return None;
        }
        let scale_len = self.scale().spec.len().max(1);
        let step = (row * self.row_step() + col) as i32;
        let pitch = self.scale_pitch_at_step(step);
        let midi_note = Self::pitch_to_midi(pitch);
        let degree_number = (step.rem_euclid(scale_len as i32) as usize) + 1;
        Some(PadKeyInfo {
            row,
            col,
            midi_note,
            note_name: pitch.to_string(),
            degree_number,
            is_tonic: degree_number == 1,
        })
    }

    /// Build the close-position pitches of the active diatonic chord (`chord_degree`).
    pub fn active_chord_pitches(&self) -> Vec<Pitch> {
        let scale_len = self.scale().spec.len().max(1);
        let d = (self.chord_degree % scale_len) as i32;
        let mut pitches = vec![
            self.scale_pitch_at_step(d),
            self.scale_pitch_at_step(d + 2),
            self.scale_pitch_at_step(d + 4),
        ];
        if self.chord_is_seventh {
            pitches.push(self.scale_pitch_at_step(d + 6));
        }
        pitches
    }

    /// Human-readable symbol for the active chord (e.g. `Cmaj7`, `Dm7`).
    pub fn active_chord_label(&self) -> String {
        let scale_len = self.scale().spec.len().max(1);
        let pitches = self.active_chord_pitches();
        let matches = detect_chords(&pitches, false);
        if let Some(best) = matches.first() {
            best.chord.format(SymbolStyle::Unicode)
        } else {
            format!(
                "{} deg {}",
                self.tonic_spc(),
                (self.chord_degree % scale_len) + 1
            )
        }
    }

    /// Compute MIDI notes for a 3x3 trackpad voicing cell (`row 0..3` top-to-bottom, `col 0..3` left-to-right).
    pub fn voicing_midi_notes(&self, row: usize, col: usize) -> Vec<u8> {
        let Some(slot) = VoicingSlot::from_cell(row, col) else {
            return Vec::new();
        };
        let scale_len = self.scale().spec.len().max(1);
        let d = (self.chord_degree % scale_len) as i32;
        let base_pitches = self.active_chord_pitches();
        let Ok(base_voicing) = Voicing::new(base_pitches.clone()) else {
            return base_pitches.into_iter().map(Self::pitch_to_midi).collect();
        };

        let voiced: Vec<Pitch> = match slot {
            VoicingSlot::Close => base_voicing.close().pitches().to_vec(),
            VoicingSlot::Rootless => {
                // Drop the root and add the 9th (d + 8) in close position.
                let mut rootless = Vec::with_capacity(4);
                if base_pitches.len() > 1 {
                    rootless.extend_from_slice(&base_pitches[1..]);
                }
                rootless.push(self.scale_pitch_at_step(d + 8));
                Voicing::new(rootless)
                    .map(|v| v.close().pitches().to_vec())
                    .unwrap_or(base_pitches)
            }
            VoicingSlot::FifthOrSeventhBass => {
                // Start on the 5th (2nd inversion), or 7th if fewer than 3rd/5th structure.
                let inv_steps = if base_voicing.len() >= 3 { 2 } else { 1 };
                base_voicing.invert(inv_steps).pitches().to_vec()
            }
            VoicingSlot::Drop2 => base_voicing
                .drop2()
                .map(|v| v.pitches().to_vec())
                .unwrap_or_else(|_| base_voicing.pitches().to_vec()),
            VoicingSlot::Drop3 => base_voicing
                .drop3()
                .or_else(|_| base_voicing.drop2())
                .map(|v| v.pitches().to_vec())
                .unwrap_or_else(|_| base_voicing.pitches().to_vec()),
            VoicingSlot::Drop24 => base_voicing
                .drop24()
                .or_else(|_| base_voicing.drop2())
                .map(|v| v.pitches().to_vec())
                .unwrap_or_else(|_| base_voicing.pitches().to_vec()),
            VoicingSlot::Shell => {
                // Root + 3rd + 7th (or 5th if triad).
                if base_pitches.len() >= 4 {
                    vec![base_pitches[0], base_pitches[1], base_pitches[3]]
                } else {
                    base_pitches
                }
            }
            VoicingSlot::Quartal => {
                // Stacked diatonic 4ths from the chord root.
                vec![
                    self.scale_pitch_at_step(d),
                    self.scale_pitch_at_step(d + 3),
                    self.scale_pitch_at_step(d + 6),
                    self.scale_pitch_at_step(d + 9),
                ]
            }
            VoicingSlot::Spread => base_voicing.spread().pitches().to_vec(),
        };

        let mut notes: Vec<u8> = voiced
            .into_iter()
            .map(|p| {
                // Keep quartal/spread within comfortable keyboard range
                let mut adj = p;
                while Self::pitch_to_midi(adj) > 96 {
                    adj = adj - Interval::P8;
                }
                Self::pitch_to_midi(adj)
            })
            .collect();
        notes.sort_unstable();
        notes.dedup();
        notes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_4ths_in_key_c_major_and_bounds() {
        let engine = PadEngine::new();
        // Bottom row (row 0): Z = C3 (48), X = D3 (50), C = E3 (52), V = F3 (53)
        let z = engine.pad_key_info(0, 0).unwrap();
        assert_eq!(z.midi_note, 48);
        assert_eq!(z.degree_number, 1);
        assert!(z.is_tonic);
        assert_eq!(engine.pad_key_info(0, 1).unwrap().midi_note, 50);
        assert_eq!(engine.pad_key_info(0, 2).unwrap().midi_note, 52);
        assert_eq!(engine.pad_key_info(0, 3).unwrap().midi_note, 53);
        // Home row (row 1): A = F3 (53, a diatonic 4th above C3)
        assert_eq!(engine.pad_key_info(1, 0).unwrap().midi_note, 53);
        // Top row (row 2): Q = B3 (59, a diatonic 4th above F3)
        assert_eq!(engine.pad_key_info(2, 0).unwrap().midi_note, 59);

        // Out-of-bounds cells return None
        assert!(engine.pad_key_info(GRID_ROWS, 0).is_none());
        assert!(engine.pad_key_info(0, GRID_COLS).is_none());
    }

    #[test]
    fn all_builtin_scales_and_row_steps_are_valid() {
        let mut engine = PadEngine::new();
        for idx in 0..SCALE_NAMES.len() {
            engine.set_key_and_scale(idx as i32, idx);
            let scale_len = engine.scale().spec.len();
            let expected_step = if scale_len >= 7 { 3 } else { 2 };
            assert_eq!(engine.row_step(), expected_step);
            assert!(!engine.active_chord_label().is_empty());
            for r in 0..GRID_ROWS {
                for c in 0..GRID_COLS {
                    let info = engine.pad_key_info(r, c).unwrap();
                    assert!(info.midi_note <= 127);
                    assert!((1..=scale_len).contains(&info.degree_number));
                }
            }
        }
    }

    #[test]
    fn shift_transpose_octave_velocity_and_extreme_overflow_safety() {
        let mut engine = PadEngine::new();
        engine.transpose_semitone(1); // Right Shift -> C# / Db
        assert_eq!(engine.pad_key_info(0, 0).unwrap().midi_note, 49);
        engine.transpose_semitone(-2); // Left Shift twice -> B
        assert_eq!(engine.pad_key_info(0, 0).unwrap().midi_note, 59);

        // Extreme i16 / i32 boundary inputs must never overflow or panic
        engine.transpose_semitone(i16::MAX);
        assert!((0..12).contains(&engine.tonal_center));
        engine.transpose_semitone(i16::MIN);
        assert!((0..12).contains(&engine.tonal_center));

        let mut oct_engine = PadEngine::new();
        oct_engine.shift_octave(1); // = -> up an octave
        assert_eq!(oct_engine.pad_key_info(0, 0).unwrap().midi_note, 60);
        oct_engine.shift_octave(-2); // 1 twice -> down 2 octaves
        assert_eq!(oct_engine.pad_key_info(0, 0).unwrap().midi_note, 36);
        oct_engine.shift_octave(i16::MAX);
        assert_eq!(oct_engine.octave, 7);
        oct_engine.shift_octave(i16::MIN);
        assert_eq!(oct_engine.octave, 0);

        oct_engine.shift_velocity(i16::MIN);
        assert_eq!(oct_engine.velocity, 1);
        oct_engine.shift_velocity(i16::MAX);
        assert_eq!(oct_engine.velocity, 127);

        oct_engine.cycle_scale(i32::MAX);
        oct_engine.cycle_scale(i32::MIN);
        assert!(oct_engine.scale_index < SCALE_NAMES.len());

        oct_engine.cycle_chord_degree(i32::MAX);
        oct_engine.cycle_chord_degree(i32::MIN);
        assert!(oct_engine.chord_degree < oct_engine.scale().spec.len());
    }

    #[test]
    fn scale_switch_normalizes_chord_degree() {
        let mut engine = PadEngine::new();
        // Switch to 8-note bebop_major (index 1) and select degree 7
        engine.set_key_and_scale(0, 1);
        assert_eq!(engine.scale().spec.len(), 8);
        engine.chord_degree = 7;
        // Switch to 5-note major_pentatonic (index 12) -> degree must wrap into 0..5
        engine.set_key_and_scale(0, 12);
        assert_eq!(engine.scale().spec.len(), 5);
        assert!(engine.chord_degree < 5);
    }

    #[test]
    fn trackpad_voicing_grid_produces_valid_voicings_for_sevenths_and_triads() {
        let mut engine = PadEngine::new(); // Cmaj7 at octave 3: C3(48), E3(52), G3(55), B3(59)
        let close = engine.voicing_midi_notes(0, 0);
        let rootless = engine.voicing_midi_notes(0, 1);
        let fifth_bass = engine.voicing_midi_notes(0, 2);
        let drop2 = engine.voicing_midi_notes(1, 0);
        let drop3 = engine.voicing_midi_notes(1, 1);
        let drop24 = engine.voicing_midi_notes(1, 2);
        let shell = engine.voicing_midi_notes(2, 0);
        let quartal = engine.voicing_midi_notes(2, 1);
        let spread = engine.voicing_midi_notes(2, 2);

        assert_eq!(close, vec![48, 52, 55, 59]);
        assert_eq!(rootless, vec![52, 55, 59, 62]); // E3, G3, B3, D4
        assert_eq!(fifth_bass[0], 55); // starts on G3 (5th)
        assert_ne!(drop2, close);
        assert_ne!(drop3, close);
        assert_eq!(drop24, vec![36, 43, 52, 59]); // C2, G2, E3, B3
        assert_eq!(shell, vec![48, 52, 59]); // C3, E3, B3
        assert_eq!(quartal, vec![48, 53, 59, 64]); // C3, F3, B3, E4
        assert_eq!(spread.len(), 4);
        assert!(engine.voicing_midi_notes(3, 0).is_empty());
        assert!(engine.voicing_midi_notes(0, 3).is_empty());

        // Toggle to triad and verify high-octave <= 96 folding
        engine.toggle_seventh();
        assert!(!engine.chord_is_seventh);
        engine.shift_octave(4); // octave 7
        for r in 0..VOICING_ROWS {
            for c in 0..VOICING_COLS {
                let notes = engine.voicing_midi_notes(r, c);
                assert!(!notes.is_empty());
                assert!(notes.iter().all(|&n| n <= 96));
            }
        }
    }
}
