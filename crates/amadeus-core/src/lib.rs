//! `amadeus-core` — Algebraic, enharmonic-exact general music theory core.
//!
//! Pure Rust with zero OS or FFI dependencies; compiles identically to native
//! targets and `wasm32-unknown-unknown`.

#![forbid(unsafe_code)]

pub mod chords;
pub mod counterpoint;
pub mod error;
pub mod harmony;
pub mod instrument;
pub mod keys;
pub mod pcset;
pub mod pitch;
pub mod rhythm;
pub mod scales;
pub mod score_analysis;
pub mod tuning;
pub mod voicing;

pub use chords::{
    detect_chords, Alteration, Chord, ChordMatch, ChordQuality, Extension, Omission, SymbolStyle,
};
pub use counterpoint::{
    builtin_cantus_firmi, solve_species_counterpoint, voice_lead_progression, CantusFirmusPreset,
    CounterpointPosition, CounterpointSolution, CounterpointStep, SpeciesKind, VoiceLeadConfig,
    VoicedProgression, VoicingStyle,
};
pub use error::TheoryError;
pub use harmony::{
    analyze_chord_in_key, detect_cadence, CadenceKind, ChordAnalysis, HarmonicFunction,
    RomanNumeral,
};
pub use instrument::{check_piano_ergonomics, Fretboard, FretboardVoicing, PianoErgonomics};
pub use keys::{find_key, Key, KeyEstimate, KeyMode};
pub use pcset::PCSet;
pub use pitch::{Interval, Pitch, SpelledPitchClass, SpellingPreference};
pub use rhythm::{Meter, MetricPosition, Rational, TimedEvent, Timeline};
pub use scales::{detect_scales, Scale, ScaleMatch, ScaleSpec};
pub use score_analysis::{
    analyze_notes_full, analyze_progression_full, berklee_chord_scale_name,
    neo_riemannian_shortest_path, segment_notes_to_chords, summarize_non_chord_tones,
    tonnetz_histogram, tymoczko_voice_leading_distance, AmadeusParsimony, NctSummary,
    NeoRiemannianPath, NonChordToneKind, ScoreChordSpan, ScoreHarmonyReport, TriadNode,
};
pub use tuning::{
    compare_tunings, EqualTemperament, FiveLimitJI, Pythagorean, QuarterCommaMeantone, ScalaTuning,
    SpelledEdo, TuningComparisonRow, TuningPitchMetric, TuningSystem,
};
pub use voicing::{
    analyze_voice_leading, apply_neo_riemannian, LowIntervalProfile, LowIntervalViolation,
    NeoRiemannianOp, VoiceLeadingReport, Voicing,
};
