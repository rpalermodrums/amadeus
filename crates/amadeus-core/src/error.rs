use thiserror::Error;

/// Domain errors returned by `amadeus-core` parsers and constructors.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TheoryError {
    #[error("parse error in `{input}` at byte {pos}: {message}")]
    Parse {
        input: String,
        pos: usize,
        message: String,
    },

    #[error("MIDI note number {0} is out of valid range 0..=127")]
    InvalidMidi(i32),

    #[error("scale or chord degree {0} is invalid")]
    InvalidDegree(i32),

    #[error("rational denominator cannot be zero")]
    ZeroDenominator,

    #[error("meter {num}/{den} is invalid")]
    InvalidMeter { num: u8, den: u8 },

    #[error("unknown scale `{0}`")]
    UnknownScale(String),

    #[error("invalid voicing: {0}")]
    InvalidVoicing(String),
}

impl TheoryError {
    pub fn parse(input: impl Into<String>, pos: usize, message: impl Into<String>) -> Self {
        Self::Parse {
            input: input.into(),
            pos,
            message: message.into(),
        }
    }
}
