//! `amadeus-core` — Algebraic, enharmonic-exact general music theory core.
//!
//! Pure Rust with zero OS or FFI dependencies; compiles identically to native
//! targets and `wasm32-unknown-unknown`.

#![forbid(unsafe_code)]

pub mod chords;
pub mod counterpoint;
pub mod error;
pub mod figured_bass;
pub mod harmony;
pub mod instrument;
pub mod keys;
pub mod pcset;
pub mod pitch;
pub mod reduction;
pub mod rhythm;
pub mod scales;
pub mod score_analysis;
pub mod spelling;
pub mod spiral_array;
pub mod tuning;
pub mod voice_sep;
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
pub use figured_bass::{
    parse_figured_bass_line, parse_figures_shorthand, realize_figured_bass, FiguredBassEvent,
    FiguredBassRealization, FiguredBassStep, FigureSpec,
};
pub use harmony::{
    analyze_chord_in_key, detect_cadence, AugmentedSixthKind, CadenceKind, ChordAnalysis, Dialect,
    HarmonicFunction, RomanNumeral,
};
pub use instrument::{check_piano_ergonomics, Fretboard, FretboardVoicing, PianoErgonomics};
pub use keys::{
    find_key, find_key_with_profile, track_local_keys, Key, KeyEstimate, KeyMode, KeyProfile,
    LocalKeyRegion,
};
pub use pcset::{CombinatorialityReport, PCSet, SetClassInfo, ToneRow};
pub use pitch::{Interval, Pitch, SpelledPitchClass, SpellingPreference};
pub use reduction::{
    analyze_gttm_chord_reduction, analyze_gttm_reduction, reduce_at_threshold, ProlongationBranch,
    ReducedTimeline, ReductionLevel, ReductionNode, ReductionReport,
};
pub use rhythm::{Meter, MetricPosition, Rational, TimedEvent, Timeline};
pub use scales::{detect_scales, Scale, ScaleMatch, ScaleSpec};
pub use score_analysis::{
    analyze_notes_full, analyze_progression_full, berklee_chord_scale_name,
    neo_riemannian_shortest_path, segment_notes_to_chords, summarize_non_chord_tones,
    tonnetz_histogram, tymoczko_voice_leading_distance, AmadeusParsimony, NctSummary,
    NeoRiemannianPath, NonChordToneKind, ScoreChordSpan, ScoreHarmonyReport, TriadNode,
};
pub use spelling::{spell_midi_notes, spell_timeline, Ps13Config};
pub use spiral_array::{
    analyze_spiral_tension, analyze_spiral_tension_chords, center_of_effect, closest_spiral_key,
    cloud_diameter, spiral_chord_center, spiral_key_center, spiral_major_triad_center,
    spiral_minor_triad_center, spiral_pitch_point, tensile_strain, Point3D, SpiralTensionReport,
    SpiralWindowMetrics,
};
pub use tuning::{
    compare_tunings, EqualTemperament, FiveLimitJI, Pythagorean, QuarterCommaMeantone, ScalaKeymap,
    ScalaMappedTuning, ScalaTuning, SpelledEdo, TuningComparisonRow, TuningPitchMetric,
    TuningSystem, WellTemperament, WellTemperamentKind,
};
pub use voice_sep::{
    separate_pitch_events_vosa, separate_voices_vosa, SeparatedNote, VoiceSeparationResult,
    VoiceStream,
};
pub use voicing::{
    analyze_voice_leading, apply_neo_riemannian, LowIntervalProfile, LowIntervalViolation,
    NeoRiemannianOp, VoiceLeadingReport, Voicing,
};
