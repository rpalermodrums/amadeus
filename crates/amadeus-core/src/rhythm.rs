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
        if num == 0 {
            return Self { num: 0, den: 1 };
        }
        let (n, d) = if den < 0 { (-num, -den) } else { (num, den) };
        let g = gcd(n.unsigned_abs(), d.unsigned_abs()) as i64;
        Self {
            num: n / g,
            den: d / g,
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

const fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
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
        Self::normalized(self.num * rhs.den + rhs.num * self.den, self.den * rhs.den)
    }
}

impl Sub for Rational {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self::normalized(self.num * rhs.den - rhs.num * self.den, self.den * rhs.den)
    }
}

impl Mul for Rational {
    type Output = Self;
    fn mul(self, rhs: Self) -> Self {
        Self::normalized(self.num * rhs.num, self.den * rhs.den)
    }
}

impl Div for Rational {
    type Output = Self;
    fn div(self, rhs: Self) -> Self {
        assert!(rhs.num != 0, "division by zero Rational");
        Self::normalized(self.num * rhs.den, self.den * rhs.num)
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
