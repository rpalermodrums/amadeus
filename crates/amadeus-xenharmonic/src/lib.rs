//! `amadeus-xenharmonic` — Pure-Rust xenharmonic & microtonal music theory (ADR-005).
//!
//! Optional workspace crate extending `amadeus` beyond 12-TET without touching `amadeus-core`'s
//! fast 12-bit `u16` `PCSet`:
//! - **`EdoSet`**: exact `u128` pitch-class bitmask for any `5..=128`-EDO (transposition,
//!   inversion, complement, cyclic step pattern, cents, and `edo/2`-element interval vector).
//! - **Erv Wilson Moment of Symmetry (MOS)**: `generate_mos(edo, generator_steps, size)` with
//!   `L`/`s` signature, bright-to-dark modal rotations, and curated presets in `12`/`19`/`22`/`31`/`53`-EDO.
//! - **Erv Wilson Combination Product Sets (CPS)**: `generate_cps(factors, choose_k)` (Hexany,
//!   Dekany, Eikosany) with exact reduced JI ratios, cents, and polytope lattice edges.
//! - **Regular Temperaments**: rank-2 comma-vanishing & generator analysis (`Meantone`,
//!   `Porcupine`, `Miracle`, `Blackwood`).

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum XenError {
    #[error("invalid EDO `{0}`: must be in 5..=128")]
    InvalidEdo(u8),
    #[error("invalid MOS parameters: edo={edo}, generator={generator}, size={size}")]
    InvalidMos { edo: u8, generator: u8, size: u8 },
    #[error("invalid CPS parameters: {0}")]
    InvalidCps(String),
}

/// Exact `u128` pitch-class bitmask for any `N`-EDO (`5 <= N <= 128`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EdoSet {
    pub edo: u8,
    pub mask: u128,
}

impl EdoSet {
    #[inline]
    fn valid_mask(edo: u8) -> u128 {
        if edo >= 128 {
            u128::MAX
        } else {
            (1u128 << edo) - 1
        }
    }

    /// Construct an `EdoSet` from an explicit `u128` bitmask (masked to `0..edo`).
    pub fn new(edo: u8, mask: u128) -> Result<Self, XenError> {
        if !(5..=128).contains(&edo) {
            return Err(XenError::InvalidEdo(edo));
        }
        Ok(Self {
            edo,
            mask: mask & Self::valid_mask(edo),
        })
    }

    /// Construct an `EdoSet` from a slice of scale-step indices (reduced modulo `edo`).
    pub fn from_steps(edo: u8, steps: &[u8]) -> Result<Self, XenError> {
        if !(5..=128).contains(&edo) {
            return Err(XenError::InvalidEdo(edo));
        }
        let mut mask = 0u128;
        for &s in steps {
            let k = (s % edo) as u32;
            mask |= 1u128 << k;
        }
        Ok(Self { edo, mask })
    }

    /// Number of pitch classes in this `N`-EDO set.
    #[inline]
    pub const fn cardinality(self) -> u8 {
        self.mask.count_ones() as u8
    }

    /// Sorted ascending EDO step indices in `0..self.edo`.
    pub fn steps(self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.cardinality() as usize);
        for s in 0..self.edo {
            if (self.mask & (1u128 << s)) != 0 {
                out.push(s);
            }
        }
        out
    }

    /// Cyclic step-size intervals between consecutive scale degrees (sums to `self.edo`).
    pub fn step_pattern(self) -> Vec<u8> {
        let st = self.steps();
        if st.is_empty() {
            return Vec::new();
        }
        let mut pat = Vec::with_capacity(st.len());
        for i in 0..st.len() {
            let cur = st[i];
            let next = if i + 1 < st.len() {
                st[i + 1]
            } else {
                st[0] + self.edo
            };
            pat.push(next - cur);
        }
        pat
    }

    /// Pitch height in cents (`step * 1200 / edo`) for each member step.
    pub fn cents(self) -> Vec<f64> {
        let step_c = 1200.0 / (self.edo as f64);
        self.steps().into_iter().map(|s| s as f64 * step_c).collect()
    }

    /// Sounding frequencies in Hz anchored at `root_hz` (plus optional octave completion).
    pub fn freqs_hz(self, root_hz: f64, include_octave: bool) -> Vec<f64> {
        let base = if root_hz.is_finite() && root_hz > 0.0 {
            root_hz
        } else {
            261.6256
        };
        let mut out: Vec<f64> = self
            .steps()
            .into_iter()
            .map(|s| base * 2.0_f64.powf(s as f64 / self.edo as f64))
            .collect();
        if include_octave {
            out.push(base * 2.0);
        }
        out
    }

    /// Transposition `T_n` modulo `self.edo` via exact bit rotation.
    pub fn transpose(self, shift: i32) -> Self {
        let n = self.edo as i32;
        let k = shift.rem_euclid(n) as u32;
        if k == 0 {
            return self;
        }
        let valid = Self::valid_mask(self.edo);
        let lo = (self.mask << k) & valid;
        let hi = self.mask >> (self.edo as u32 - k);
        Self {
            edo: self.edo,
            mask: (lo | hi) & valid,
        }
    }

    /// Inversion `I_axis` (`s -> (axis - s) mod edo`).
    pub fn invert(self, axis: i32) -> Self {
        let n = self.edo as i32;
        let mut out = 0u128;
        for s in 0..self.edo {
            if (self.mask & (1u128 << s)) != 0 {
                let inv = (axis - s as i32).rem_euclid(n) as u32;
                out |= 1u128 << inv;
            }
        }
        Self {
            edo: self.edo,
            mask: out,
        }
    }

    /// Set complement within `0..self.edo`.
    pub fn complement(self) -> Self {
        Self {
            edo: self.edo,
            mask: (!self.mask) & Self::valid_mask(self.edo),
        }
    }

    /// Unordered interval-class vector of length `edo / 2` (entry `ic - 1` counts dyads of distance `ic`).
    pub fn interval_vector(self) -> Vec<u16> {
        let half = (self.edo / 2) as usize;
        let mut iv = vec![0u16; half];
        let st = self.steps();
        for i in 0..st.len() {
            for j in (i + 1)..st.len() {
                let d = st[j] - st[i];
                let ic = d.min(self.edo - d) as usize;
                if ic >= 1 && ic <= half {
                    iv[ic - 1] += 1;
                }
            }
        }
        iv
    }
}

// ============================================================================
// Erv Wilson Moment of Symmetry (MOS) Generator
// ============================================================================

/// One modal rotation of a Moment of Symmetry (MOS) scale ordered bright-to-dark.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MosMode {
    pub degree: usize,
    pub brightness_rank: usize,
    pub brightness_sum: u32,
    pub steps: Vec<u8>,
    pub step_pattern: Vec<u8>,
    pub ls_pattern: String,
    pub cents: Vec<f64>,
}

/// Complete Erv Wilson Moment of Symmetry (MOS) scale analysis.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MosScale {
    pub edo: u8,
    pub generator_steps: u8,
    pub size: u8,
    pub is_mos: bool,
    pub large_step: u8,
    pub small_step: u8,
    pub large_count: u8,
    pub small_count: u8,
    pub signature: String,
    pub step_pattern: Vec<u8>,
    pub ls_pattern: String,
    pub edo_set: EdoSet,
    pub cents: Vec<f64>,
    pub interval_vector: Vec<u16>,
    pub modes: Vec<MosMode>,
}

/// Curated standard MOS preset across classic xenharmonic EDOs (`12`, `19`, `22`, `31`, `53`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MosPreset {
    pub id: String,
    pub name: String,
    pub edo: u8,
    pub generator_steps: u8,
    pub size: u8,
    pub description: String,
}

/// Generate a scale by stacking `generator_steps` `size` times modulo `edo` and analyze its
/// Erv Wilson Moment of Symmetry (`L`/`s` signature and bright-to-dark modal rotations).
pub fn generate_mos(edo: u8, generator_steps: u8, size: u8) -> Result<MosScale, XenError> {
    if !(5..=128).contains(&edo) {
        return Err(XenError::InvalidEdo(edo));
    }
    if generator_steps == 0 || generator_steps >= edo || size < 2 || size > edo {
        return Err(XenError::InvalidMos {
            edo,
            generator: generator_steps,
            size,
        });
    }

    let mut steps = Vec::with_capacity(size as usize);
    for k in 0..size {
        let s = (((k as u32) * (generator_steps as u32)) % (edo as u32)) as u8;
        if !steps.contains(&s) {
            steps.push(s);
        }
    }
    if steps.len() != size as usize {
        return Err(XenError::InvalidMos {
            edo,
            generator: generator_steps,
            size,
        });
    }
    steps.sort_unstable();
    let edo_set = EdoSet::from_steps(edo, &steps)?;
    let step_pattern = edo_set.step_pattern();

    // Check distinct step sizes (true MOS has exactly 2 distinct step sizes: L > s)
    let mut distinct = step_pattern.clone();
    distinct.sort_unstable();
    distinct.dedup();

    let (is_mos, large_step, small_step, large_count, small_count) = if distinct.len() == 2 {
        let s_val = distinct[0];
        let l_val = distinct[1];
        let lc = step_pattern.iter().filter(|&&x| x == l_val).count() as u8;
        let sc = step_pattern.iter().filter(|&&x| x == s_val).count() as u8;
        (true, l_val, s_val, lc, sc)
    } else if distinct.len() == 1 {
        (true, distinct[0], distinct[0], size, 0)
    } else {
        let lo = *distinct.first().unwrap_or(&1);
        let hi = *distinct.last().unwrap_or(&1);
        let lc = step_pattern.iter().filter(|&&x| x == hi).count() as u8;
        let sc = step_pattern.iter().filter(|&&x| x == lo).count() as u8;
        (false, hi, lo, lc, sc)
    };

    let signature = if small_count == 0 {
        format!("{large_count}L")
    } else {
        format!("{large_count}L {small_count}s")
    };

    let format_ls = |pat: &[u8]| -> String {
        pat.iter()
            .map(|&d| {
                if d == large_step {
                    'L'
                } else if d == small_step {
                    's'
                } else {
                    'm'
                }
            })
            .collect()
    };

    let step_c = 1200.0 / (edo as f64);
    let mut modes: Vec<MosMode> = Vec::with_capacity(size as usize);
    for deg in 0..(size as usize) {
        let mut rot_pat = Vec::with_capacity(size as usize);
        for i in 0..(size as usize) {
            rot_pat.push(step_pattern[(deg + i) % (size as usize)]);
        }
        let mut rot_steps = Vec::with_capacity(size as usize);
        let mut acc = 0u8;
        for &iv in &rot_pat {
            rot_steps.push(acc);
            acc = acc.saturating_add(iv);
        }
        let brightness_sum: u32 = rot_steps.iter().map(|&x| x as u32).sum();
        let cents: Vec<f64> = rot_steps.iter().map(|&x| x as f64 * step_c).collect();
        modes.push(MosMode {
            degree: deg,
            brightness_rank: 0,
            brightness_sum,
            steps: rot_steps,
            ls_pattern: format_ls(&rot_pat),
            step_pattern: rot_pat,
            cents,
        });
    }
    // Sort bright-to-dark (highest degree sum first: e.g. Lydian -> Ionian -> ... -> Locrian in 12-EDO!)
    modes.sort_by(|a, b| {
        b.brightness_sum
            .cmp(&a.brightness_sum)
            .then_with(|| a.degree.cmp(&b.degree))
    });
    for (rank, m) in modes.iter_mut().enumerate() {
        m.brightness_rank = rank + 1;
    }

    Ok(MosScale {
        edo,
        generator_steps,
        size,
        is_mos,
        large_step,
        small_step,
        large_count,
        small_count,
        signature,
        ls_pattern: format_ls(&step_pattern),
        step_pattern,
        cents: edo_set.cents(),
        interval_vector: edo_set.interval_vector(),
        edo_set,
        modes,
    })
}

/// Standard MOS presets across 12, 19, 22, 31, and 53-EDO.
pub fn builtin_mos_presets() -> Vec<MosPreset> {
    vec![
        MosPreset {
            id: "12edo-diatonic".into(),
            name: "12-EDO Diatonic (5L 2s)".into(),
            edo: 12,
            generator_steps: 7,
            size: 7,
            description: "Standard Western major/modal diatonic MOS (generator = 700¢ fifth)".into(),
        },
        MosPreset {
            id: "19edo-meantone".into(),
            name: "19-EDO Meantone Diatonic (5L 2s)".into(),
            edo: 19,
            generator_steps: 11,
            size: 7,
            description: "1/3-comma meantone diatonic with lush minor thirds and distinct C#/Db".into(),
        },
        MosPreset {
            id: "22edo-porcupine".into(),
            name: "22-EDO Porcupine (4L 3s)".into(),
            edo: 22,
            generator_steps: 3,
            size: 7,
            description: "Erv Wilson Porcupine MOS in 22-EDO (bright symmetric 7-note xenharmonic scale)".into(),
        },
        MosPreset {
            id: "22edo-superpyth".into(),
            name: "22-EDO Superpyth (5L 2s)".into(),
            edo: 22,
            generator_steps: 13,
            size: 7,
            description: "22-EDO diatonic with ultra-pure 5:4 major thirds and 7:4 harmonic sevenths".into(),
        },
        MosPreset {
            id: "31edo-meantone".into(),
            name: "31-EDO Quarter-Comma Meantone (5L 2s)".into(),
            edo: 31,
            generator_steps: 18,
            size: 7,
            description: "Christiaan Huygens' 31-EDO meantone diatonic (near-exact 5:4 thirds & 7:4 sevenths)".into(),
        },
        MosPreset {
            id: "31edo-maverick".into(),
            name: "31-EDO Maverick (7L 2s)".into(),
            edo: 31,
            generator_steps: 14,
            size: 9,
            description: "9-note subminor/neutral-third MOS in 31-EDO".into(),
        },
        MosPreset {
            id: "53edo-mercator".into(),
            name: "53-EDO Mercator Diatonic (5L 2s)".into(),
            edo: 53,
            generator_steps: 31,
            size: 7,
            description: "53-EDO comma-accurate Pythagorean/JI diatonic (fifth = 701.89¢, within 0.07¢ of 3:2)".into(),
        },
    ]
}

// ============================================================================
// Erv Wilson Combination Product Sets (CPS): Hexany, Dekany, Eikosany
// ============================================================================

/// A single pitch vertex in a Wilson Combination Product Set (CPS).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CpsPitch {
    pub index: usize,
    pub factors: Vec<u32>,
    pub num: u64,
    pub den: u64,
    pub ratio: f64,
    pub cents: f64,
    pub label: String,
}

/// Polytope harmonic edge connecting two CPS pitches differing by a single exchanged factor.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CpsEdge {
    pub from: usize,
    pub to: usize,
    pub shared_factors: Vec<u32>,
}

/// Complete Erv Wilson Combination Product Set (CPS) structure.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CpsSet {
    pub name: String,
    pub factors: Vec<u32>,
    pub choose_k: usize,
    pub pitches: Vec<CpsPitch>,
    pub edges: Vec<CpsEdge>,
}

impl CpsSet {
    /// Sounding frequencies in Hz anchored at `root_hz` (optional octave completion).
    pub fn freqs_hz(&self, root_hz: f64, include_octave: bool) -> Vec<f64> {
        let base = if root_hz.is_finite() && root_hz > 0.0 {
            root_hz
        } else {
            261.6256
        };
        let mut out: Vec<f64> = self.pitches.iter().map(|p| base * p.ratio).collect();
        if include_octave {
            out.push(base * 2.0);
        }
        out
    }
}

fn gcd_u64(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    if a == 0 { 1 } else { a }
}

/// Normalize rational `num / den` into `[1.0, 2.0)` by multiplying/dividing by powers of 2.
fn octave_reduce_ratio(mut num: u64, mut den: u64) -> (u64, u64) {
    let g = gcd_u64(num, den);
    num /= g;
    den /= g;
    while num < den {
        num = num.saturating_mul(2);
    }
    while num >= den.saturating_mul(2) {
        den = den.saturating_mul(2);
    }
    let g2 = gcd_u64(num, den);
    (num / g2, den / g2)
}

fn combinations_indices(n: usize, k: usize) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    let mut cur = Vec::with_capacity(k);
    fn rec(start: usize, n: usize, k: usize, cur: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
        if cur.len() == k {
            out.push(cur.clone());
            return;
        }
        let rem = k - cur.len();
        for i in start..=(n - rem) {
            cur.push(i);
            rec(i + 1, n, k, cur, out);
            cur.pop();
        }
    }
    rec(0, n, k, &mut cur, &mut out);
    out
}

/// Generate an Erv Wilson Combination Product Set (`choose_k`-element products of `factors`).
///
/// Classic examples:
/// - **Hexany**: `generate_cps(&[1, 3, 5, 7], 2)` (6 pitches, 12 octahedral edges)
/// - **Dekany**: `generate_cps(&[1, 3, 5, 7, 9], 2)` (10 pitches)
/// - **Eikosany**: `generate_cps(&[1, 3, 5, 7, 9, 11], 3)` (20 pitches, 90 lattice edges)
pub fn generate_cps(factors: &[u32], choose_k: usize) -> Result<CpsSet, XenError> {
    if factors.len() < 2 || factors.len() > 10 {
        return Err(XenError::InvalidCps(
            "factors length must be between 2 and 10".into(),
        ));
    }
    if choose_k == 0 || choose_k >= factors.len() {
        return Err(XenError::InvalidCps(format!(
            "choose_k ({choose_k}) must be in 1..{}",
            factors.len()
        )));
    }
    if factors.contains(&0) {
        return Err(XenError::InvalidCps("all CPS factors must be positive".into()));
    }

    let combos = combinations_indices(factors.len(), choose_k);
    let mut raw: Vec<(Vec<u32>, u64)> = Vec::with_capacity(combos.len());
    for idxs in combos {
        let mut prod = 1u64;
        let mut fvec = Vec::with_capacity(choose_k);
        for i in idxs {
            let f = factors[i];
            fvec.push(f);
            prod = prod
                .checked_mul(f as u64)
                .ok_or_else(|| XenError::InvalidCps("CPS factor product overflow".into()))?;
        }
        raw.push((fvec, prod));
    }

    // Anchor on the smallest raw product (traditional Wilson 1/1 reference)
    let base_prod = raw.iter().map(|(_, p)| *p).min().unwrap_or(1);

    let mut pitches: Vec<CpsPitch> = raw
        .into_iter()
        .map(|(fvec, prod)| {
            let (num, den) = octave_reduce_ratio(prod, base_prod);
            let ratio = (num as f64) / (den as f64);
            let cents = 1200.0 * ratio.log2();
            let label = fvec
                .iter()
                .map(|f| f.to_string())
                .collect::<Vec<_>>()
                .join("·");
            CpsPitch {
                index: 0,
                factors: fvec,
                num,
                den,
                ratio,
                cents,
                label,
            }
        })
        .collect();

    pitches.sort_by(|a, b| a.cents.total_cmp(&b.cents).then_with(|| a.num.cmp(&b.num)));
    for (i, p) in pitches.iter_mut().enumerate() {
        p.index = i;
    }

    // Lattice edges connect vertices sharing exactly `choose_k - 1` factors
    let mut edges = Vec::new();
    for i in 0..pitches.len() {
        for j in (i + 1)..pitches.len() {
            let shared: Vec<u32> = pitches[i]
                .factors
                .iter()
                .copied()
                .filter(|f| pitches[j].factors.contains(f))
                .collect();
            if shared.len() + 1 == choose_k {
                edges.push(CpsEdge {
                    from: i,
                    to: j,
                    shared_factors: shared,
                });
            }
        }
    }

    let name = match (factors.len(), choose_k) {
        (4, 2) => format!("Hexany {:?}", factors),
        (5, 2) | (5, 3) => format!("Dekany {:?}", factors),
        (6, 3) => format!("Eikosany {:?}", factors),
        (n, k) => format!("CPS({n} choose {k}) {:?}", factors),
    };

    Ok(CpsSet {
        name,
        factors: factors.to_vec(),
        choose_k,
        pitches,
        edges,
    })
}

/// Convenience constructor for a 4-factor Wilson Hexany (e.g. `[1, 3, 5, 7]`).
pub fn hexany(factors: [u32; 4]) -> Result<CpsSet, XenError> {
    generate_cps(&factors, 2)
}

/// Convenience constructor for a 6-factor Wilson Eikosany (e.g. `[1, 3, 5, 7, 9, 11]`).
pub fn eikosany(factors: [u32; 6]) -> Result<CpsSet, XenError> {
    generate_cps(&factors, 3)
}

// ============================================================================
// Rank-2 Regular Temperaments & Comma Vanishing Checks
// ============================================================================

/// A rank-2 regular temperament defined by `(period, generator)` and its prime mapping
/// over the 7-limit prime basis `[2, 3, 5, 7]`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegularTemperament {
    pub id: String,
    pub name: String,
    pub description: String,
    pub period_cents: f64,
    pub generator_cents: f64,
    /// Number of periods mapped to each prime `[2, 3, 5, 7]`.
    pub period_map: [i32; 4],
    /// Number of generators mapped to each prime `[2, 3, 5, 7]`.
    pub generator_map: [i32; 4],
    pub vanished_commas: Vec<String>,
    pub supported_edos: Vec<u8>,
}

impl RegularTemperament {
    /// Exact kernel check: returns `true` iff the prime-exponent comma vector `[e2, e3, e5, e7]`
    /// vanishes identically under this temperament's `(period_map, generator_map)`.
    pub fn vanishes_comma(&self, prime_exponents: &[i32]) -> bool {
        let mut p_sum = 0i64;
        let mut g_sum = 0i64;
        for (i, &exp) in prime_exponents.iter().take(4).enumerate() {
            p_sum += (self.period_map[i] as i64) * (exp as i64);
            g_sum += (self.generator_map[i] as i64) * (exp as i64);
        }
        p_sum == 0 && g_sum == 0
    }

    /// Tempered size in cents of an arbitrary 7-limit JI ratio given by prime exponents `[e2, e3, e5, e7]`.
    pub fn tempered_cents(&self, prime_exponents: &[i32]) -> f64 {
        let mut p_sum = 0i64;
        let mut g_sum = 0i64;
        for (i, &exp) in prime_exponents.iter().take(4).enumerate() {
            p_sum += (self.period_map[i] as i64) * (exp as i64);
            g_sum += (self.generator_map[i] as i64) * (exp as i64);
        }
        (p_sum as f64) * self.period_cents + (g_sum as f64) * self.generator_cents
    }

    /// Quarter-comma Meantone temperament (vanishes syntonic comma `81/80` and starling `126/125`).
    pub fn meantone() -> Self {
        Self {
            id: "meantone".into(),
            name: "Meantone (Quarter-Comma)".into(),
            description: "Classic Renaissance/Baroque 7-limit meantone; vanishes syntonic comma 81/80 ([-4, 4, -1, 0])".into(),
            period_cents: 1200.0,
            generator_cents: 696.578_428_466_208_7,
            period_map: [1, 1, 0, -3],
            generator_map: [0, 1, 4, 10],
            vanished_commas: vec!["81/80 (Syntonic)".into(), "126/125 (Starling)".into()],
            supported_edos: vec![12, 19, 31, 43, 50],
        }
    }

    /// Porcupine temperament (vanishes porcupine comma `250/243` = `[1, -5, 3, 0]`).
    pub fn porcupine() -> Self {
        Self {
            id: "porcupine".into(),
            name: "Porcupine".into(),
            description: "Xenharmonic 22-EDO flagship temperament; vanishes porcupine comma 250/243 ([1, -5, 3, 0])".into(),
            period_cents: 1200.0,
            generator_cents: 163.636_363_636_363_63,
            period_map: [1, 2, 3, 2],
            generator_map: [0, -3, -5, 6],
            vanished_commas: vec!["250/243 (Porcupine)".into()],
            supported_edos: vec![15, 22, 37, 44],
        }
    }

    /// Miracle temperament (vanishes `225/224` septimal kleisma & `1029/1024` gamelan comma).
    pub fn miracle() -> Self {
        Self {
            id: "miracle".into(),
            name: "Miracle".into(),
            description: "7-limit Secor/Miracle temperament; vanishes 225/224 ([-5, 2, 2, -1]) and 1029/1024".into(),
            period_cents: 1200.0,
            generator_cents: 116.715,
            period_map: [1, 1, 3, 3],
            generator_map: [0, 6, -7, -2],
            vanished_commas: vec!["225/224 (Marvel/Septimal)".into(), "1029/1024 (Gamelan)".into()],
            supported_edos: vec![31, 41, 72],
        }
    }

    /// Blackwood temperament (period = 1/5 octave `240¢`, vanishes Pythagorean limma `256/243`).
    pub fn blackwood() -> Self {
        Self {
            id: "blackwood".into(),
            name: "Blackwood".into(),
            description: "5-fold octave-dividing temperament (period = 240¢); vanishes 256/243 ([8, -5, 0, 0])".into(),
            period_cents: 240.0,
            generator_cents: 146.314,
            period_map: [5, 8, 11, 14],
            generator_map: [0, 0, 1, 0],
            vanished_commas: vec!["256/243 (Limma)".into()],
            supported_edos: vec![10, 15, 20, 25, 30],
        }
    }
}

/// All built-in rank-2 regular temperaments.
pub fn builtin_regular_temperaments() -> Vec<RegularTemperament> {
    vec![
        RegularTemperament::meantone(),
        RegularTemperament::porcupine(),
        RegularTemperament::miracle(),
        RegularTemperament::blackwood(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edo_set_bitmask_ops_and_interval_vector_in_31edo_and_12edo() {
        // 12-EDO major triad [0, 4, 7]
        let maj = EdoSet::from_steps(12, &[0, 4, 7]).unwrap();
        assert_eq!(maj.cardinality(), 3);
        assert_eq!(maj.interval_vector(), vec![0, 0, 1, 1, 1, 0]);
        assert_eq!(maj.transpose(2).steps(), vec![2, 6, 9]);
        // Inversion around 7 turns C major [0,4,7] into C minor [0,3,7]
        assert_eq!(maj.invert(7).steps(), vec![0, 3, 7]);
        assert_eq!(maj.complement().cardinality(), 9);

        // 31-EDO septimal major triad [0, 10, 18, 25]
        let s31 = EdoSet::from_steps(31, &[0, 10, 18, 25]).unwrap();
        assert_eq!(s31.cardinality(), 4);
        assert_eq!(s31.interval_vector().len(), 15);
        assert_eq!(s31.transpose(31), s31);
        assert!(EdoSet::new(4, 1).is_err());
        assert!(EdoSet::new(129, 1).is_err());
    }

    #[test]
    fn mos_presets_verify_exact_ls_signatures_and_modes() {
        for preset in builtin_mos_presets() {
            let mos = generate_mos(preset.edo, preset.generator_steps, preset.size).unwrap();
            assert!(mos.is_mos, "preset {} must be a true MOS", preset.id);
            assert_eq!(mos.modes.len(), preset.size as usize);
            let sum: u8 = mos.step_pattern.iter().sum();
            assert_eq!(sum, preset.edo);
            // Brightest mode always ranks #1 and has strictly >= brightness sum of darkest
            assert_eq!(mos.modes[0].brightness_rank, 1);
            assert!(mos.modes[0].brightness_sum >= mos.modes.last().unwrap().brightness_sum);
        }

        // Classic 12-EDO diatonic: 5L 2s, brightest mode is Lydian [0,2,4,6,7,9,11]
        let dia12 = generate_mos(12, 7, 7).unwrap();
        assert_eq!(dia12.signature, "5L 2s");
        assert_eq!(dia12.modes[0].steps, vec![0, 2, 4, 6, 7, 9, 11]);
        assert_eq!(dia12.modes[0].ls_pattern, "LLLsLLs");

        // 31-EDO Meantone: 5L 2s with L=5, s=3 (5*5 + 2*3 = 31)
        let m31 = generate_mos(31, 18, 7).unwrap();
        assert_eq!(m31.signature, "5L 2s");
        assert_eq!((m31.large_step, m31.small_step), (5, 3));
    }

    #[test]
    fn wilson_hexany_and_eikosany_counts_and_lattice_edges() {
        let h = hexany([1, 3, 5, 7]).unwrap();
        assert_eq!(h.pitches.len(), 6);
        assert_eq!(h.edges.len(), 12, "Octahedral Hexany has exactly 12 edges");
        assert!((h.pitches[0].cents - 0.0).abs() < 1e-9);

        let e = eikosany([1, 3, 5, 7, 9, 11]).unwrap();
        assert_eq!(e.pitches.len(), 20, "6 choose 3 Eikosany has 20 pitches");
        assert_eq!(e.edges.len(), 90, "Eikosany polytope has 20*9/2 = 90 edges");
        assert!(generate_cps(&[0, 3, 5, 7], 2).is_err());
    }

    #[test]
    fn regular_temperament_comma_vanishing_exact() {
        let mt = RegularTemperament::meantone();
        // Syntonic comma 81/80 = 2^-4 * 3^4 * 5^-1 vanishes in Meantone!
        assert!(mt.vanishes_comma(&[-4, 4, -1, 0]));
        // Starling comma 126/125 = 2^1 * 3^2 * 5^-3 * 7^1 vanishes in 7-limit Meantone!
        assert!(mt.vanishes_comma(&[1, 2, -3, 1]));
        // Pythagorean comma 531441/524288 = 2^-19 * 3^12 does NOT vanish in Meantone!
        assert!(!mt.vanishes_comma(&[-19, 12, 0, 0]));
        // Tempered major third 5/4 = [-2, 0, 1, 0] is pure 386.31¢!
        assert!((mt.tempered_cents(&[-2, 0, 1, 0]) - 386.3137).abs() < 0.01);

        let porc = RegularTemperament::porcupine();
        assert!(porc.vanishes_comma(&[1, -5, 3, 0]));
        assert!(!porc.vanishes_comma(&[-4, 4, -1, 0]));

        let mir = RegularTemperament::miracle();
        assert!(mir.vanishes_comma(&[-5, 2, 2, -1]));
        assert!(mir.vanishes_comma(&[-10, 1, 0, 3]));

        let bw = RegularTemperament::blackwood();
        assert!(bw.vanishes_comma(&[8, -5, 0, 0]));
    }
}
