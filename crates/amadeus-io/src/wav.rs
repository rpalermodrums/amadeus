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

/// Decoded interleaved PCM (`-1.0..=1.0`) from a WAV container.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedWav {
    pub sample_rate: u32,
    pub channels: u16,
    /// Interleaved samples (`frame0.ch0, frame0.ch1, ...`).
    pub samples: Vec<f32>,
}

/// Decode 8/16/24/32-bit integer or 32-bit float WAV bytes into interleaved `f32` PCM.
pub fn decode_wav_bytes(bytes: &[u8]) -> Result<DecodedWav, IoError> {
    let mut reader =
        hound::WavReader::new(Cursor::new(bytes)).map_err(|e| IoError::Wav(e.to_string()))?;
    let spec = reader.spec();
    let samples: Vec<f32> = match spec.sample_format {
        SampleFormat::Float => reader
            .samples::<f32>()
            .collect::<Result<_, _>>()
            .map_err(|e| IoError::Wav(e.to_string()))?,
        SampleFormat::Int => {
            if spec.bits_per_sample == 0 || spec.bits_per_sample > 32 {
                return Err(IoError::Wav(format!(
                    "unsupported integer bit depth {}",
                    spec.bits_per_sample
                )));
            }
            let scale = 2.0_f64.powi(i32::from(spec.bits_per_sample) - 1);
            reader
                .samples::<i32>()
                .map(|r| r.map(|v| (f64::from(v) / scale) as f32))
                .collect::<Result<_, _>>()
                .map_err(|e| IoError::Wav(e.to_string()))?
        }
    };
    Ok(DecodedWav {
        sample_rate: spec.sample_rate,
        channels: spec.channels,
        samples,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_decode_roundtrip_preserves_shape_and_values() {
        let pcm = [0.0_f32, 0.5, -0.5, 0.25, 1.0, -1.0];
        let bytes = encode_wav_bytes(&pcm, 44_100, 2).unwrap();
        let dec = decode_wav_bytes(&bytes).unwrap();
        assert_eq!(dec.sample_rate, 44_100);
        assert_eq!(dec.channels, 2);
        assert_eq!(dec.samples.len(), pcm.len());
        for (a, b) in pcm.iter().zip(&dec.samples) {
            assert!((a - b).abs() < 1e-3, "{a} vs {b}");
        }
    }

    #[test]
    fn decode_rejects_garbage() {
        assert!(decode_wav_bytes(b"not a wav").is_err());
    }
}
