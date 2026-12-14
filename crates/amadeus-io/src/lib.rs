//! Pure-Rust MIDI, MusicXML, LilyPond, and WAV serialization for `amadeus` (WASM-compatible).

#![forbid(unsafe_code)]

pub mod lilypond;
pub mod midi;
pub mod musicxml;
pub mod wav;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum IoError {
    #[error("MIDI error: {0}")]
    Midi(String),
    #[error("MusicXML error: {0}")]
    MusicXml(String),
    #[error("WAV error: {0}")]
    Wav(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub use lilypond::{encode_lilypond, pitch_to_lilypond};
pub use midi::{
    apply_swing_qn, decode_midi_bytes, decode_midi_pitched, encode_midi_bytes, MidiOptions,
    NoteEvent,
};
pub use musicxml::{decode_musicxml, encode_musicxml, DecodedMusicXml};
pub use wav::{encode_wav_bytes, write_wav_file};
