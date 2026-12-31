//! Pure-Rust MIDI (including MPE microtonal & PS13s1 spelled decode), MusicXML, RomanText,
//! Humdrum `**kern`, LilyPond, and WAV serialization for `amadeus` (WASM-compatible).

#![forbid(unsafe_code)]

pub mod abc;
pub mod jam_packet;
pub mod kern;
pub mod lilypond;
pub mod mei;
pub mod midi;
pub mod midi2;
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
    #[error("format error: {0}")]
    Format(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub use abc::{decode_abc, encode_abc, DecodedAbc};
pub use jam_packet::{estimate_clock_offset_ms, ClockSyncEstimate, JamWirePacket};
pub use kern::{decode_kern, decode_kern_score, encode_kern, pitch_to_kern, DecodedKern};
pub use lilypond::{encode_lilypond, pitch_to_lilypond};
pub use mei::{decode_mei, encode_mei_score, DecodedMei};
pub use midi::{
    apply_swing_qn, decode_midi_bytes, decode_midi_pitched, decode_midi_spelled, encode_midi_bytes,
    encode_mpe_midi_bytes, MidiOptions, MpeOptions, NoteEvent,
};
pub use midi2::{
    decode_midi2_clip_bytes, encode_midi2_clip_bytes, encode_midi2_hz_clip_bytes,
    hz_to_pitch_7_25, hz_to_pitch_7_9, pitch_7_25_to_hz, pitch_7_9_to_hz, vel7_to_vel16,
    DecodedMidi2Clip, Midi2NoteEvent, Midi2Options, UmpMessage, MIDI2_ATTR_PITCH_7_9,
    SMF2CLIP_MAGIC,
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
pub use wav::{decode_wav_bytes, encode_wav_bytes, write_wav_file, DecodedWav};
