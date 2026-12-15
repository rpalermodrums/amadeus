//! Standard MIDI Tuning Standard (MTS) SysEx & MTS-ESP 128-note tuning table bridge.
//!
//! Encodes and decodes:
//! - **MTS Bulk Tuning Dump** (`F0 7E <dev> 08 01 <prog> <16-byte name> <128 × 3B> <xor> F7`, 408 bytes)
//! - **MTS Real-Time Single-Note Retune** (`F0 7F <dev> 08 02 <prog> <count> [kk xx yy zz]... F7`)
//! - **MTS-ESP 128-note Hz table** (`MtsTuningTable`) from any `amadeus_core::TuningSystem`
//!   (5-limit JI, Quarter-Comma Meantone, Werckmeister III / Vallotti / Kirnberger III,
//!   19/31-EDO, Scala `.scl`/`.kbm`, etc.) with `~0.0061` cent (`1/16384` semitone) resolution.

use amadeus_core::{Pitch, SpellingPreference, TuningSystem};
use serde::{Deserialize, Serialize};

use crate::IoError;

/// Exact byte length of a standard 128-note MTS Bulk Tuning Dump SysEx message (`0x08 0x01`).
pub const MTS_BULK_DUMP_LEN: usize = 408;

/// Convert a frequency in Hz into a 3-byte MTS fractional semitone tuple `[semitone, msb, lsb]`.
///
/// Resolution is `100 / 16384 ≈ 0.0061` cents (7-bit semitone + 14-bit fractional semitone).
pub fn hz_to_mts_3bytes(hz: f64) -> [u8; 3] {
    if !hz.is_finite() || hz <= 0.0 {
        return [0, 0, 0];
    }
    let midi_f = (69.0 + 12.0 * (hz / 440.0).log2()).clamp(0.0, 127.999_938_964_843_75);
    let mut semi = midi_f.floor() as u8;
    let mut frac = ((midi_f - semi as f64) * 16384.0).round() as u32;
    if frac >= 16384 {
        if semi < 127 {
            semi += 1;
            frac = 0;
        } else {
            frac = 16383;
        }
    }
    let msb = ((frac >> 7) & 0x7F) as u8;
    let lsb = (frac & 0x7F) as u8;
    // Per MMA MTS spec, `[0x7F, 0x7F, 0x7F]` means "no change"; avoid emitting it for real pitches
    if semi == 0x7F && msb == 0x7F && lsb == 0x7F {
        [0x7F, 0x7F, 0x7E]
    } else {
        [semi & 0x7F, msb, lsb]
    }
}

/// Decode a 3-byte MTS fractional semitone tuple `[semitone, msb, lsb]` back to Hz.
/// Returns `None` for the MMA "no change" sentinel `[0x7F, 0x7F, 0x7F]`.
pub fn mts_3bytes_to_hz(data: [u8; 3]) -> Option<f64> {
    if data == [0x7F, 0x7F, 0x7F] {
        return None;
    }
    let semi = (data[0] & 0x7F) as f64;
    let frac = (((data[1] & 0x7F) as u32) << 7) | ((data[2] & 0x7F) as u32);
    let midi_f = semi + (frac as f64) / 16384.0;
    Some(440.0 * 2.0_f64.powf((midi_f - 69.0) / 12.0))
}

/// Complete 128-note MTS / MTS-ESP tuning table ready for SysEx export or DAW plugin retuning.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MtsTuningTable {
    pub name: String,
    pub program: u8,
    pub device_id: u8,
    /// Frequency in Hz for every MIDI key `0..=127` (always length 128).
    pub freqs_hz: Vec<f64>,
    /// Deviation in cents from 12-TET A4=440 Hz for every MIDI key `0..=127` (always length 128).
    pub cents_vs_12tet: Vec<f64>,
}

impl MtsTuningTable {
    /// Build a 128-note MTS / MTS-ESP frequency table from any `amadeus_core::TuningSystem`.
    pub fn from_tuning(
        name: impl Into<String>,
        tuning: &dyn TuningSystem,
        pref: SpellingPreference,
    ) -> Self {
        let mut freqs_hz = Vec::with_capacity(128);
        let mut cents_vs_12tet = Vec::with_capacity(128);
        for midi in 0..128u8 {
            let hz = Pitch::from_midi(midi, pref)
                .ok()
                .map(|p| tuning.freq_hz(p))
                .filter(|f| f.is_finite() && *f > 0.0)
                .unwrap_or_else(|| 440.0 * 2.0_f64.powf((midi as f64 - 69.0) / 12.0));
            let et_hz = 440.0 * 2.0_f64.powf((midi as f64 - 69.0) / 12.0);
            let cents = 1200.0 * (hz / et_hz).log2();
            freqs_hz.push(hz);
            cents_vs_12tet.push(cents);
        }
        Self {
            name: name.into(),
            program: 0,
            device_id: 0x7F, // Universal broadcast device ID
            freqs_hz,
            cents_vs_12tet,
        }
    }

    pub fn with_program(mut self, program: u8) -> Self {
        self.program = program & 0x7F;
        self
    }

    pub fn with_device_id(mut self, device_id: u8) -> Self {
        self.device_id = device_id & 0x7F;
        self
    }

    /// Encode this table as a standard 408-byte MTS Bulk Tuning Dump SysEx (`.syx`) message.
    pub fn to_bulk_dump_sysex(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(MTS_BULK_DUMP_LEN);
        out.push(0xF0); // SysEx start
        out.push(0x7E); // Universal Non-Real-Time
        out.push(self.device_id & 0x7F);
        out.push(0x08); // MIDI Tuning Standard sub-ID #1
        out.push(0x01); // Bulk Tuning Dump sub-ID #2
        out.push(self.program & 0x7F);

        // Exactly 16 ASCII name bytes (0x20..=0x7E, space-padded)
        let mut name_bytes = [b' '; 16];
        for (dst, ch) in name_bytes.iter_mut().zip(self.name.bytes()) {
            *dst = if (0x20..=0x7E).contains(&ch) { ch } else { b' ' };
        }
        out.extend_from_slice(&name_bytes);

        // 128 × 3-byte fractional semitone frequencies
        for midi in 0..128usize {
            let hz = self
                .freqs_hz
                .get(midi)
                .copied()
                .unwrap_or_else(|| 440.0 * 2.0_f64.powf((midi as f64 - 69.0) / 12.0));
            out.extend_from_slice(&hz_to_mts_3bytes(hz));
        }

        // Standard MTS XOR checksum over bytes [1..406] masked to 7 bits
        let checksum = out[1..].iter().fold(0u8, |acc, &b| acc ^ b) & 0x7F;
        out.push(checksum);
        out.push(0xF7); // SysEx end
        out
    }

    /// Decode and verify a standard 408-byte MTS Bulk Tuning Dump SysEx (`.syx`) message.
    pub fn from_bulk_dump_sysex(bytes: &[u8]) -> Result<Self, IoError> {
        if bytes.len() != MTS_BULK_DUMP_LEN {
            return Err(IoError::Midi(format!(
                "expected {MTS_BULK_DUMP_LEN}-byte MTS Bulk Tuning Dump, got {} bytes",
                bytes.len()
            )));
        }
        if bytes[0] != 0xF0
            || bytes[1] != 0x7E
            || bytes[3] != 0x08
            || bytes[4] != 0x01
            || bytes[MTS_BULK_DUMP_LEN - 1] != 0xF7
        {
            return Err(IoError::Midi("invalid MTS Bulk Tuning Dump header/footer".into()));
        }
        let expected_xor = bytes[1..(MTS_BULK_DUMP_LEN - 2)]
            .iter()
            .fold(0u8, |acc, &b| acc ^ b)
            & 0x7F;
        let actual_xor = bytes[MTS_BULK_DUMP_LEN - 2];
        if expected_xor != actual_xor {
            return Err(IoError::Midi(format!(
                "MTS checksum mismatch: expected 0x{expected_xor:02X}, got 0x{actual_xor:02X}"
            )));
        }

        let device_id = bytes[2];
        let program = bytes[5];
        let name = String::from_utf8_lossy(&bytes[6..22]).trim_end().to_string();

        let mut freqs_hz = Vec::with_capacity(128);
        let mut cents_vs_12tet = Vec::with_capacity(128);
        for midi in 0..128usize {
            let off = 22 + midi * 3;
            let et_hz = 440.0 * 2.0_f64.powf((midi as f64 - 69.0) / 12.0);
            let hz = mts_3bytes_to_hz([bytes[off], bytes[off + 1], bytes[off + 2]]).unwrap_or(et_hz);
            let cents = 1200.0 * (hz / et_hz).log2();
            freqs_hz.push(hz);
            cents_vs_12tet.push(cents);
        }

        Ok(Self {
            name,
            program,
            device_id,
            freqs_hz,
            cents_vs_12tet,
        })
    }
}

/// Encode a Real-Time MTS Single-Note Tuning Change SysEx (`F0 7F <dev> 08 02 <prog> <n> ... F7`).
pub fn encode_mts_single_note_retune(
    device_id: u8,
    program: u8,
    changes: &[(u8, f64)],
) -> Vec<u8> {
    let count = changes.len().min(127);
    let mut out = Vec::with_capacity(8 + count * 4);
    out.push(0xF0);
    out.push(0x7F); // Universal Real-Time
    out.push(device_id & 0x7F);
    out.push(0x08);
    out.push(0x02); // Single Note Tuning Change
    out.push(program & 0x7F);
    out.push(count as u8);
    for &(midi_key, hz) in &changes[..count] {
        out.push(midi_key & 0x7F);
        out.extend_from_slice(&hz_to_mts_3bytes(hz));
    }
    out.push(0xF7);
    out
}

/// Decode a Real-Time MTS Single-Note Tuning Change SysEx into `(program, Vec<(midi_key, hz)>)`.
pub fn decode_mts_single_note_retune(bytes: &[u8]) -> Result<(u8, Vec<(u8, f64)>), IoError> {
    if bytes.len() < 8
        || bytes[0] != 0xF0
        || bytes[1] != 0x7F
        || bytes[3] != 0x08
        || bytes[4] != 0x02
        || *bytes.last().unwrap() != 0xF7
    {
        return Err(IoError::Midi("invalid MTS Single-Note Retune SysEx".into()));
    }
    let program = bytes[5];
    let count = bytes[6] as usize;
    let expected_len = 8 + count * 4;
    if bytes.len() != expected_len {
        return Err(IoError::Midi(format!(
            "MTS Single-Note Retune length mismatch: expected {expected_len}, got {}",
            bytes.len()
        )));
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let off = 7 + i * 4;
        let key = bytes[off] & 0x7F;
        if let Some(hz) = mts_3bytes_to_hz([bytes[off + 1], bytes[off + 2], bytes[off + 3]]) {
            out.push((key, hz));
        }
    }
    Ok((program, out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use amadeus_core::{FiveLimitJI, WellTemperament};

    #[test]
    fn mts_bulk_dump_roundtrip_preserves_5limit_ji_within_001_cents() {
        let ji = FiveLimitJI::from_tonic(Pitch::C4, 440.0);
        let table = MtsTuningTable::from_tuning("5-Limit JI (C)", &ji, SpellingPreference::Neutral)
            .with_program(3);
        let syx = table.to_bulk_dump_sysex();
        assert_eq!(syx.len(), MTS_BULK_DUMP_LEN);
        assert_eq!(syx[0], 0xF0);
        assert_eq!(syx[MTS_BULK_DUMP_LEN - 1], 0xF7);

        let decoded = MtsTuningTable::from_bulk_dump_sysex(&syx).unwrap();
        assert_eq!(decoded.name, "5-Limit JI (C)");
        assert_eq!(decoded.program, 3);
        for midi in 12..116usize {
            let err_cents = 1200.0 * (decoded.freqs_hz[midi] / table.freqs_hz[midi]).log2();
            assert!(
                err_cents.abs() < 0.01,
                "MIDI {midi} MTS error {err_cents:.4} cents exceeded 0.01c"
            );
        }
        // Pure major third E4 (MIDI 64) should be ~ -13.69 cents vs 12-TET
        assert!((decoded.cents_vs_12tet[64] - (-13.686)).abs() < 0.1);
    }

    #[test]
    fn mts_single_note_retune_and_corrupted_checksum_rejection() {
        let wt = WellTemperament::werckmeister_iii(440.0);
        let e4_hz = wt.freq_hz("E4".parse().unwrap());
        let syx = encode_mts_single_note_retune(0x7F, 1, &[(64, e4_hz), (67, 392.0)]);
        let (prog, notes) = decode_mts_single_note_retune(&syx).unwrap();
        assert_eq!(prog, 1);
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0].0, 64);
        assert!((1200.0 * (notes[0].1 / e4_hz).log2()).abs() < 0.01);

        // Corrupt checksum on bulk dump -> must return Err
        let mut bulk = MtsTuningTable::from_tuning("Werckmeister", &wt, SpellingPreference::Neutral)
            .to_bulk_dump_sysex();
        bulk[MTS_BULK_DUMP_LEN - 2] ^= 0x01;
        assert!(MtsTuningTable::from_bulk_dump_sysex(&bulk).is_err());
    }
}
