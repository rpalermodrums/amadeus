//! Pure-Rust MIDI (including MPE microtonal & PS13s1 spelled decode), MusicXML, RomanText,
//! Humdrum `**kern`, LilyPond, and WAV serialization for `amadeus` (WASM-compatible).

#![forbid(unsafe_code)]

pub mod kern;
pub mod lilypond;
pub mod midi;
pub mod mts;
pub mod musicxml;
pub mod osc;
pub mod romantext;
pub mod wav;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum IoError {
    #[error("MIDI error: {0}")]
    Midi(String),
    #[error("MusicXML error: {0}")]
    MusicXml(String),
    #[error("RomanText error: {0}")]
    RomanText(String),
    #[error("Humdrum **kern error: {0}")]
    Kern(String),
    #[error("WAV error: {0}")]
    Wav(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub use kern::{decode_kern, decode_kern_score, encode_kern, pitch_to_kern, DecodedKern};
pub use lilypond::{encode_lilypond, pitch_to_lilypond};
pub use midi::{
    apply_swing_qn, decode_midi_bytes, decode_midi_pitched, decode_midi_spelled, encode_midi_bytes,
    encode_mpe_midi_bytes, MidiOptions, MpeOptions, NoteEvent,
};
pub use mts::{
    decode_mts_single_note_retune, encode_mts_single_note_retune, hz_to_mts_3bytes,
    mts_3bytes_to_hz, MtsTuningTable, MTS_BULK_DUMP_LEN,
};
pub use musicxml::{
    decode_musicxml, decode_musicxml_score, encode_musicxml, encode_musicxml_score, DecodedMusicXml,
};
pub use osc::{osc_chord_message, osc_key_message, osc_tension_message, OscArg, OscMessage};
pub use romantext::{decode_romantext, encode_romantext, RomanTextScore, RomanTextSpan};
pub use wav::{encode_wav_bytes, write_wav_file};
