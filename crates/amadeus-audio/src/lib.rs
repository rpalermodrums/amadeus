//! Pure-Rust zero-asset audition synthesizer, optional SF2 backend, and speaker playback.
//!
//! Compiles to `wasm32-unknown-unknown` with `--no-default-features` (and optionally `--features sf2`).

#![forbid(unsafe_code)]

#[cfg(all(feature = "playback", not(target_arch = "wasm32")))]
pub mod playback;
pub mod clarity;
pub mod hyperpop;
pub mod render;
#[cfg(feature = "sf2")]
pub mod sf2;
pub mod synth;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum AudioError {
    #[error("audio playback device error: {0}")]
    Device(String),
    #[error("SoundFont2 error: {0}")]
    SoundFont(String),
    #[error("invalid audio input: {0}")]
    InvalidInput(String),
}

#[cfg(all(feature = "playback", not(target_arch = "wasm32")))]
pub use playback::play_buffer;
pub use render::{
    chord_to_timeline, progression_to_timeline, render_chord, render_progression, render_scale,
    render_timeline, scale_to_timeline, AuditionConfig, StereoBuffer,
};
#[cfg(feature = "sf2")]
pub use sf2::render_timeline_sf2;
pub use synth::{DrumGroove, SynthPatch};

pub use clarity::{
    analyze_soundstage_clarity, stereo_buffer_from_wav_bytes, ClarityFlag, SoundstageClarityReport,
    VocalReference, VocalReferenceKind,
};
pub use hyperpop::{
    max_harmonic_below_ceiling, midi_to_hz, pluck_cutoff_hz, synthesize_diamond_pluck_chord,
    synthesize_diamond_pluck_note, synthesize_diamond_pluck_progression, synthesize_glass_chime,
    DiamondProgressionConfig, DiamondSawPluckParams, GlassChimeParams, PluckRole,
};
