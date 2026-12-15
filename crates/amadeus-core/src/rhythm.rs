//! Exact rational musical time, meters, metric strength, and immutable timelines.

use std::cmp::Ordering;
use std::fmt;
use std::ops::{Add, Div, Mul, Neg, Sub};

use serde::{Deserialize, Serialize};

use crate::error::TheoryError;

/// Exact normalized rational number (beats / quarter notes). Zero floating-point drift.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rational {
    num: i64,
    den: i64,
}

impl Rational {
    pub const ZERO: Self = Self { num: 0, den: 1 };
    pub const ONE: Self = Self { num: 1, den: 1 };
    pub const EIGHTH: Self = Self { num: 1, den: 2 };
    pub const SIXTEENTH: Self = Self { num: 1, den: 4 };
    pub const TRIPLET_EIGHTH: Self = Self { num: 1, den: 3 };

    pub fn new(num: i64, den: i64) -> Result<Self, TheoryError> {
        if den == 0 {
            return Err(TheoryError::ZeroDenominator);
        }
        Ok(Self::normalized(num, den))
    }

    pub const fn from_int(n: i64) -> Self {
        Self { num: n, den: 1 }
    }

    const fn normalized(num: i64, den: i64) -> Self {
        Self::normalized_i128(num as i128, den as i128)
    }

    const fn normalized_i128(num: i128, den: i128) -> Self {
        if num == 0 || den == 0 {
            return Self { num: 0, den: 1 };
        }
        let (n, d) = if den < 0 { (-num, -den) } else { (num, den) };
        let g = gcd_u128(n.unsigned_abs(), d.unsigned_abs()) as i128;
        let rn = n / g;
        let rd = d / g;
        // Clamp cleanly if reduced fraction still exceeds i64 bounds
        if rn > i64::MAX as i128
            || rn < i64::MIN as i128
            || rd > i64::MAX as i128
            || rd <= 0
        {
            // Approximate safely into i64 while preserving sign and finite magnitude
            let shift = 64u32;
            let sn = (rn >> shift) as i64;
            let raw_sd = (rd >> shift) as i64;
            let sd = if raw_sd < 1 { 1 } else { raw_sd };
            let sg = gcd_u128(sn.unsigned_abs() as u128, sd.unsigned_abs() as u128) as i64;
            return Self {
                num: sn / sg,
                den: sd / sg,
            };
        }
        Self {
            num: rn as i64,
            den: rd as i64,
        }
    }

    #[inline]
    pub const fn num(self) -> i64 {
        self.num
    }

    #[inline]
    pub const fn den(self) -> i64 {
        self.den
    }

    #[inline]
    pub fn to_f64(self) -> f64 {
        self.num as f64 / self.den as f64
    }
}

const fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    if a == 0 { 1 } else { a }
}

impl From<i64> for Rational {
    fn from(n: i64) -> Self {
        Self::from_int(n)
    }
}

impl Ord for Rational {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.num as i128 * other.den as i128).cmp(&(other.num as i128 * self.den as i128))
    }
}

impl PartialOrd for Rational {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Add for Rational {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        let num = (self.num as i128) * (rhs.den as i128) + (rhs.num as i128) * (self.den as i128);
        let den = (self.den as i128) * (rhs.den as i128);
        Self::normalized_i128(num, den)
    }
}

impl Sub for Rational {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        let num = (self.num as i128) * (rhs.den as i128) - (rhs.num as i128) * (self.den as i128);
        let den = (self.den as i128) * (rhs.den as i128);
        Self::normalized_i128(num, den)
    }
}

impl Mul for Rational {
    type Output = Self;
    fn mul(self, rhs: Self) -> Self {
        let num = (self.num as i128) * (rhs.num as i128);
        let den = (self.den as i128) * (rhs.den as i128);
        Self::normalized_i128(num, den)
    }
}

impl Div for Rational {
    type Output = Self;
    fn div(self, rhs: Self) -> Self {
        assert!(rhs.num != 0, "division by zero Rational");
        let num = (self.num as i128) * (rhs.den as i128);
        let den = (self.den as i128) * (rhs.num as i128);
        Self::normalized_i128(num, den)
    }
}

impl Neg for Rational {
    type Output = Self;
    fn neg(self) -> Self {
        Self {
            num: -self.num,
            den: self.den,
        }
    }
}

impl fmt::Display for Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.den == 1 {
            write!(f, "{}", self.num)
        } else {
            write!(f, "{}/{}", self.num, self.den)
        }
    }
}

/// Time signature (e.g., 4/4, 3/4, 6/8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Meter {
    pub numerator: u8,
    pub denominator: u8,
}

impl Meter {
    pub const COMMON: Self = Self {
        numerator: 4,
        denominator: 4,
    };
    pub const WALTZ: Self = Self {
        numerator: 3,
        denominator: 4,
    };

    pub fn new(numerator: u8, denominator: u8) -> Result<Self, TheoryError> {
        if numerator == 0 || denominator == 0 || !denominator.is_power_of_two() {
            return Err(TheoryError::InvalidMeter {
                num: numerator,
                den: denominator,
            });
        }
        Ok(Self {
            numerator,
            denominator,
        })
    }

    /// Length of one measure in quarter-note beats.
    pub fn bar_quarter_notes(self) -> Rational {
        if self.numerator == 0 || self.denominator == 0 {
            return Rational::from_int(4);
        }
        Rational::normalized(self.numerator as i64 * 4, self.denominator as i64)
    }
}

/// Bar-and-beat location within a `Meter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MetricPosition {
    pub bar: i64,
    pub beat_offset: Rational,
}

impl MetricPosition {
    pub fn from_quarter_notes(qn: Rational, meter: Meter) -> Self {
        let bar_len = meter.bar_quarter_notes();
        let ratio = qn / bar_len;
        let bar = ratio.num().div_euclid(ratio.den());
        let beat_offset = qn - Rational::from_int(bar) * bar_len;
        Self { bar, beat_offset }
    }

    /// True if `beat_offset` lands on an even index of `subdivision` (e.g., beats 1, 2, 3, 4 for eighth notes).
    pub fn is_downbeat_subdivision(self, subdivision: Rational) -> bool {
        let q = self.beat_offset / subdivision;
        q.den() == 1 && q.num().rem_euclid(2) == 0
    }

    /// Qualitative metric weight (`3` = downbeat of bar, `2` = secondary strong beat, `1` = beat, `0` = offbeat).
    pub fn metric_strength(self, meter: Meter) -> u8 {
        if self.beat_offset == Rational::ZERO {
            return 3;
        }
        if meter.numerator == 4 && meter.denominator == 4 && self.beat_offset == Rational::from_int(2) {
            return 2;
        }
        if self.beat_offset.den() == 1 {
            return 1;
        }
        0
    }
}

/// Immutable timed musical event anchored in quarter-note beats.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TimedEvent<T> {
    pub onset: Rational,
    pub duration: Rational,
    pub value: T,
}

impl<T> TimedEvent<T> {
    pub fn new(onset: Rational, duration: Rational, value: T) -> Self {
        Self {
            onset,
            duration,
            value,
        }
    }

    pub fn end(&self) -> Rational {
        self.onset + self.duration
    }
}

/// Pure, immutable, onset-sorted timeline of musical events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timeline<T> {
    events: Vec<TimedEvent<T>>,
}

impl<T> Default for Timeline<T> {
    fn default() -> Self {
        Self { events: Vec::new() }
    }
}

impl<T> Timeline<T> {
    pub fn from_events(mut events: Vec<TimedEvent<T>>) -> Self {
        events.sort_by_key(|e| e.onset);
        Self { events }
    }

    pub fn events(&self) -> &[TimedEvent<T>] {
        &self.events
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    pub fn total_duration(&self) -> Rational {
        self.events
            .iter()
            .map(TimedEvent::end)
            .max()
            .unwrap_or(Rational::ZERO)
    }

    pub fn map_values<U, F: FnMut(&T) -> U>(&self, mut f: F) -> Timeline<U> {
        Timeline {
            events: self
                .events
                .iter()
                .map(|e| TimedEvent {
                    onset: e.onset,
                    duration: e.duration,
                    value: f(&e.value),
                })
                .collect(),
        }
    }
}
