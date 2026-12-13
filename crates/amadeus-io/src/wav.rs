//! Pure-Rust WAV encoder built on `hound` (works in memory for WASM and to files natively).

use std::io::Cursor;
use std::path::Path;

use hound::{SampleFormat, WavSpec, WavWriter};

use crate::IoError;

/// Encode interleaved floating-point PCM (`-1.0..=1.0`) into 16-bit PCM WAV bytes.
pub fn encode_wav_bytes(
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
) -> Result<Vec<u8>, IoError> {
    let spec = WavSpec {
        channels,
        sample_rate,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer =
            WavWriter::new(&mut cursor, spec).map_err(|e| IoError::Wav(e.to_string()))?;
        for &s in samples {
            let clamped = s.clamp(-1.0, 1.0);
            let i16_sample = (clamped * i16::MAX as f32).round() as i16;
            writer
                .write_sample(i16_sample)
                .map_err(|e| IoError::Wav(e.to_string()))?;
        }
        writer
            .finalize()
            .map_err(|e| IoError::Wav(e.to_string()))?;
    }
    Ok(cursor.into_inner())
}

/// Write interleaved floating-point PCM to a `.wav` file on disk.
pub fn write_wav_file(
    path: impl AsRef<Path>,
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
) -> Result<(), IoError> {
    let bytes = encode_wav_bytes(samples, sample_rate, channels)?;
    std::fs::write(path, bytes)?;
    Ok(())
}
