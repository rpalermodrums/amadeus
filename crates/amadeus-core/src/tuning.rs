//! Acoustic tuning systems decoupled from symbolic pitch representation.

use serde::{Deserialize, Serialize};

use crate::pitch::Pitch;

/// Maps an abstract spelled `Pitch` to an acoustic frequency in Hz.
pub trait TuningSystem {
    fn freq_hz(&self, pitch: Pitch) -> f64;
}

/// Equal division of the octave (default: 12-TET with A4 = 440 Hz).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EqualTemperament {
    pub edo: u16,
    pub a4_hz: f64,
}

impl Default for EqualTemperament {
    fn default() -> Self {
        Self::twelve_tet(440.0)
    }
}

impl EqualTemperament {
    pub const fn twelve_tet(a4_hz: f64) -> Self {
        Self { edo: 12, a4_hz }
    }

    pub const fn edo(edo: u16, a4_hz: f64) -> Self {
        Self { edo, a4_hz }
    }
}

impl TuningSystem for EqualTemperament {
    fn freq_hz(&self, pitch: Pitch) -> f64 {
        let semis_from_a4 = (pitch.semitones() - Pitch::A4.semitones()) as f64;
        self.a4_hz * 2.0_f64.powf(semis_from_a4 / self.edo as f64)
    }
}

/// Pure 3-limit Pythagorean tuning computed directly from `(fifths, octaves)`: `2^o * (3/2)^f`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pythagorean {
    pub a4_hz: f64,
}

impl Default for Pythagorean {
    fn default() -> Self {
        Self { a4_hz: 440.0 }
    }
}

impl TuningSystem for Pythagorean {
    fn freq_hz(&self, pitch: Pitch) -> f64 {
        let df = (pitch.fifths - Pitch::A4.fifths) as i32;
        let do_ = (pitch.octaves - Pitch::A4.octaves) as i32;
        self.a4_hz * 1.5_f64.powi(df) * 2.0_f64.powi(do_)
    }
}

/// Standard 5-limit Just Intonation relative to a reference tonic pitch.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FiveLimitJI {
    pub tonic: Pitch,
    pub tonic_hz: f64,
}

impl FiveLimitJI {
    pub fn c_major(a4_hz: f64) -> Self {
        let c4_hz = a4_hz * 2.0_f64.powf(-9.0 / 12.0);
        Self {
            tonic: Pitch::C4,
            tonic_hz: c4_hz,
        }
    }
}

impl TuningSystem for FiveLimitJI {
    fn freq_hz(&self, pitch: Pitch) -> f64 {
        const RATIOS: [f64; 12] = [
            1.0,
            16.0 / 15.0,
            9.0 / 8.0,
            6.0 / 5.0,
            5.0 / 4.0,
            4.0 / 3.0,
            45.0 / 32.0,
            3.0 / 2.0,
            8.0 / 5.0,
            5.0 / 3.0,
            9.0 / 5.0,
            15.0 / 8.0,
        ];
        let diff = pitch.semitones() - self.tonic.semitones();
        let octs = diff.div_euclid(12) as i32;
        let pc = diff.rem_euclid(12) as usize;
        self.tonic_hz * RATIOS[pc] * 2.0_f64.powi(octs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tuning_a4_and_pure_fifth() {
        let et = EqualTemperament::default();
        assert!((et.freq_hz(Pitch::A4) - 440.0).abs() < 1e-9);
        assert!((et.freq_hz(Pitch::C4) - 261.6255653).abs() < 1e-5);

        let pyth = Pythagorean::default();
        let e5: Pitch = "E5".parse().unwrap();
        assert!((pyth.freq_hz(e5) / pyth.freq_hz(Pitch::A4) - 1.5).abs() < 1e-12);
    }
}
