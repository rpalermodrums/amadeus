//! 12-bit pitch-class set algebra (`PCSet`), complete 224-class Allen Forte / Robert Morris
//! post-tonal set theory, and twelve-tone serial matrix (`ToneRow`).

use std::fmt;
use std::ops::{BitAnd, BitOr, BitXor, Not};

use serde::{Deserialize, Serialize};

use crate::error::TheoryError;

/// Complete sorted lookup table of all 224 Allen Forte set classes keyed by Rahn prime-form 12-bit mask.
const FORTE_TABLE: &[(u16, &str)] = &[
    (0x000, "0-1"), (0x001, "1-1"), (0x003, "2-1"), (0x005, "2-2"),
    (0x007, "3-1"), (0x009, "2-3"), (0x00B, "3-2"), (0x00F, "4-1"),
    (0x011, "2-4"), (0x013, "3-3"), (0x015, "3-6"), (0x017, "4-2"),
    (0x01B, "4-3"), (0x01F, "5-1"), (0x021, "2-5"), (0x023, "3-4"),
    (0x025, "3-7"), (0x027, "4-4"), (0x02B, "4-11"), (0x02D, "4-10"),
    (0x02F, "5-2"), (0x033, "4-7"), (0x037, "5-3"), (0x03F, "6-1"),
    (0x041, "2-6"), (0x043, "3-5"), (0x045, "3-8"), (0x047, "4-5"),
    (0x049, "3-10"), (0x04B, "4-13"), (0x04D, "4-12"), (0x04F, "5-4"),
    (0x053, "4-Z15"), (0x055, "4-21"), (0x057, "5-9"), (0x05B, "5-10"),
    (0x05D, "5-8"), (0x05F, "6-2"), (0x063, "4-8"), (0x067, "5-6"),
    (0x06B, "5-Z12"), (0x06F, "6-Z3"), (0x077, "6-Z4"), (0x07F, "7-1"),
    (0x085, "3-9"), (0x087, "4-6"), (0x089, "3-11"), (0x08B, "4-Z29"),
    (0x08D, "4-14"), (0x08F, "5-5"), (0x093, "4-18"), (0x095, "4-22"),
    (0x097, "5-Z36"), (0x099, "4-17"), (0x09B, "5-16"), (0x09D, "5-11"),
    (0x09F, "6-Z36"), (0x0A3, "4-16"), (0x0A5, "4-23"), (0x0A7, "5-14"),
    (0x0AB, "5-24"), (0x0AD, "5-23"), (0x0AF, "6-9"), (0x0B3, "5-Z18"),
    (0x0B7, "6-Z11"), (0x0BB, "6-Z10"), (0x0BD, "6-8"), (0x0BF, "7-2"),
    (0x0C3, "4-9"), (0x0C7, "5-7"), (0x0CB, "5-19"), (0x0CF, "6-5"),
    (0x0D7, "6-Z12"), (0x0DB, "6-Z13"), (0x0DF, "7-4"), (0x0E7, "6-Z6"),
    (0x0EF, "7-5"), (0x0FF, "8-1"), (0x111, "3-12"), (0x113, "4-19"),
    (0x115, "4-24"), (0x117, "5-13"), (0x11B, "5-Z17"), (0x11F, "6-Z37"),
    (0x123, "4-20"), (0x125, "4-27"), (0x127, "5-Z38"), (0x129, "4-26"),
    (0x12B, "5-27"), (0x12D, "5-25"), (0x12F, "6-Z40"), (0x133, "5-21"),
    (0x135, "5-26"), (0x137, "6-15"), (0x139, "5-Z37"), (0x13B, "6-14"),
    (0x13D, "6-Z39"), (0x13F, "7-3"), (0x145, "4-25"), (0x147, "5-15"),
    (0x14B, "5-29"), (0x14D, "5-28"), (0x14F, "6-Z41"), (0x153, "5-30"),
    (0x155, "5-33"), (0x157, "6-22"), (0x15B, "6-Z24"), (0x15D, "6-21"),
    (0x15F, "7-9"), (0x163, "5-20"), (0x167, "6-Z43"), (0x16B, "6-Z25"),
    (0x16D, "6-Z23"), (0x16F, "7-Z36"), (0x173, "6-16"), (0x177, "7-13"),
    (0x17B, "7-11"), (0x17D, "7-8"), (0x17F, "8-2"), (0x18F, "6-Z38"),
    (0x193, "5-22"), (0x197, "6-Z17"), (0x19B, "6-Z19"), (0x19F, "7-6"),
    (0x1A7, "6-18"), (0x1AB, "6-Z26"), (0x1AF, "7-14"), (0x1B7, "7-Z38"),
    (0x1BB, "7-Z37"), (0x1BF, "8-4"), (0x1C7, "6-7"), (0x1CF, "7-7"),
    (0x1D7, "7-15"), (0x1DF, "8-5"), (0x1EF, "8-6"), (0x1FF, "9-1"),
    (0x249, "4-28"), (0x24B, "5-31"), (0x24F, "6-Z42"), (0x253, "5-32"),
    (0x255, "5-34"), (0x257, "6-Z46"), (0x25B, "6-27"), (0x25D, "6-Z45"),
    (0x25F, "7-10"), (0x267, "6-Z44"), (0x26B, "6-Z28"), (0x26F, "7-16"),
    (0x277, "7-Z17"), (0x27F, "8-3"), (0x295, "5-35"), (0x297, "6-Z47"),
    (0x29B, "6-Z49"), (0x29F, "7-Z12"), (0x2A7, "6-Z48"), (0x2AB, "6-34"),
    (0x2AD, "6-33"), (0x2AF, "7-24"), (0x2B3, "6-31"), (0x2B5, "6-32"),
    (0x2B7, "7-27"), (0x2BB, "7-26"), (0x2BD, "7-23"), (0x2BF, "8-11"),
    (0x2CB, "6-30"), (0x2CD, "6-Z29"), (0x2CF, "7-19"), (0x2D3, "6-Z50"),
    (0x2D7, "7-29"), (0x2DB, "7-31"), (0x2DD, "7-25"), (0x2DF, "8-13"),
    (0x2E7, "7-20"), (0x2EB, "7-28"), (0x2EF, "8-Z29"), (0x2F3, "7-Z18"),
    (0x2F7, "8-14"), (0x2FB, "8-12"), (0x2FD, "8-10"), (0x2FF, "9-2"),
    (0x333, "6-20"), (0x337, "7-21"), (0x33F, "8-7"), (0x357, "7-30"),
    (0x35B, "7-32"), (0x35F, "8-Z15"), (0x367, "7-22"), (0x36F, "8-18"),
    (0x377, "8-19"), (0x37B, "8-17"), (0x37F, "9-3"), (0x39F, "8-8"),
    (0x3AF, "8-16"), (0x3B7, "8-20"), (0x3BF, "9-4"), (0x3CF, "8-9"),
    (0x3DF, "9-5"), (0x3FF, "10-1"), (0x555, "6-35"), (0x557, "7-33"),
    (0x55B, "7-34"), (0x55F, "8-21"), (0x56B, "7-35"), (0x56F, "8-22"),
    (0x577, "8-24"), (0x57F, "9-6"), (0x5AF, "8-23"), (0x5B7, "8-27"),
    (0x5BB, "8-26"), (0x5BF, "9-7"), (0x5D7, "8-25"), (0x5DF, "9-8"),
    (0x5EF, "9-9"), (0x5FF, "10-2"), (0x6DB, "8-28"), (0x6DF, "9-10"),
    (0x6EF, "9-11"), (0x6FF, "10-3"), (0x777, "9-12"), (0x77F, "10-4"),
    (0x7BF, "10-5"), (0x7DF, "10-6"), (0x7FF, "11-1"), (0xFFF, "12-1"),
];

/// Complete post-tonal summary of a `PCSet` returned by `PCSet::describe()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetClassInfo {
    pub forte: Option<String>,
    pub prime_form: Vec<u8>,
    pub normal_form: Vec<u8>,
    pub interval_vector: [u8; 6],
    pub z_mate_forte: Option<String>,
    pub complement_forte: Option<String>,
    pub t_symmetries: Vec<u8>,
    pub i_symmetries: Vec<u8>,
}

/// Octave- and enharmonic-invariant pitch-class set backed by a 12-bit bitmask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Default)]
pub struct PCSet(u16);

impl PCSet {
    pub const EMPTY: Self = Self(0);
    pub const CHROMATIC: Self = Self(0x0FFF);

    #[inline]
    pub const fn from_mask(mask: u16) -> Self {
        Self(mask & 0x0FFF)
    }

    #[inline]
    pub const fn mask(self) -> u16 {
        self.0
    }

    pub fn from_pcs<I: IntoIterator<Item = u8>>(pcs: I) -> Self {
        let mut mask = 0u16;
        for pc in pcs {
            mask |= 1u16 << (pc % 12);
        }
        Self(mask)
    }

    /// Construct the prime-form `PCSet` for any Allen Forte set-class name (case-insensitive,
    /// e.g. `"3-11"`, `"4-27"`, `"6-Z19"`, `"7-35"`).
    pub fn from_forte(name: &str) -> Result<Self, TheoryError> {
        let target = name.trim().to_ascii_uppercase();
        for &(mask, forte) in FORTE_TABLE {
            if forte.eq_ignore_ascii_case(&target) {
                return Ok(Self(mask));
            }
        }
        Err(TheoryError::parse(
            name,
            0,
            format!("unknown Forte set-class name `{name}`"),
        ))
    }

    #[inline]
    pub const fn with_pc(self, pc: u8) -> Self {
        Self(self.0 | (1u16 << (pc % 12)))
    }

    #[inline]
    pub const fn contains(self, pc: u8) -> bool {
        (self.0 & (1u16 << (pc % 12))) != 0
    }

    #[inline]
    pub const fn len(self) -> usize {
        self.0.count_ones() as usize
    }

    #[inline]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[inline]
    pub const fn is_subset_of(self, other: Self) -> bool {
        (self.0 & other.0) == self.0
    }

    /// Return sorted pitch classes in `0..=11`.
    pub fn to_vec(self) -> Vec<u8> {
        (0..12u8).filter(|&pc| self.contains(pc)).collect()
    }

    /// Transpose pitch-class set by `n` semitones (cyclic 12-bit rotation).
    #[inline]
    pub const fn transpose(self, n: i8) -> Self {
        let k = n.rem_euclid(12) as u32;
        if k == 0 {
            self
        } else {
            Self(((self.0 << k) | (self.0 >> (12 - k))) & 0x0FFF)
        }
    }

    /// Invert pitch-class set around `axis` (`pc -> (axis - pc) mod 12`).
    pub const fn invert(self, axis: u8) -> Self {
        let mut out = 0u16;
        let mut pc = 0u8;
        while pc < 12 {
            if self.contains(pc) {
                let inv = (axis as i16 - pc as i16).rem_euclid(12) as u8;
                out |= 1u16 << inv;
            }
            pc += 1;
        }
        Self(out)
    }

    /// Multiplicative pitch-class transform `pc -> (pc * factor) mod 12`
    /// (`factor = 5` is the `M5` circle-of-fourths isomorphism; `factor = 7` is `M7` circle-of-fifths).
    pub const fn multiply(self, factor: u8) -> Self {
        let mut out = 0u16;
        let mut pc = 0u8;
        while pc < 12 {
            if self.contains(pc) {
                let mapped = ((pc as u16 * factor as u16) % 12) as u8;
                out |= 1u16 << mapped;
            }
            pc += 1;
        }
        Self(out)
    }

    /// Compute Rahn normal form (most compact cyclic ordering starting from lowest pc on tie).
    pub fn normal_form(self) -> Vec<u8> {
        let pcs = self.to_vec();
        let n = pcs.len();
        if n <= 1 {
            return pcs;
        }
        let mut best: Option<Vec<u8>> = None;
        for start in 0..n {
            let mut rot = Vec::with_capacity(n);
            for i in 0..n {
                rot.push(pcs[(start + i) % n]);
            }
            let better = match &best {
                None => true,
                Some(b) => compare_compactness(&rot, b).is_lt(),
            };
            if better {
                best = Some(rot);
            }
        }
        best.unwrap_or_default()
    }

    /// Compute Rahn prime form (transposed to start at 0, most compact of T_n / I_n).
    pub fn prime_form(self) -> Vec<u8> {
        if self.is_empty() {
            return Vec::new();
        }
        let zeroed = |nf: Vec<u8>| -> Vec<u8> {
            let base = nf[0];
            nf.into_iter().map(|x| (x + 12 - base) % 12).collect()
        };
        let a = zeroed(self.normal_form());
        let b = zeroed(self.invert(0).normal_form());
        if compare_compactness(&a, &b).is_le() {
            a
        } else {
            b
        }
    }

    /// Return the Rahn prime form as a `PCSet` bitmask.
    pub fn prime_form_set(self) -> Self {
        Self::from_pcs(self.prime_form())
    }

    /// 6-element interval-class vector `[ic1, ic2, ic3, ic4, ic5, ic6]`.
    pub fn interval_vector(self) -> [u8; 6] {
        let pcs = self.to_vec();
        let mut iv = [0u8; 6];
        for i in 0..pcs.len() {
            for j in (i + 1)..pcs.len() {
                let raw = pcs[j] - pcs[i];
                let ic = raw.min(12 - raw);
                iv[(ic - 1) as usize] += 1;
            }
        }
        iv
    }

    /// All transpositions `n in 0..12` such that `self.transpose(n) == self`.
    pub fn transpositional_symmetries(self) -> Vec<u8> {
        (0..12u8)
            .filter(|&n| self.transpose(n as i8) == self)
            .collect()
    }

    /// All inversion axes `n in 0..12` such that `self.invert(n) == self`.
    pub fn inversional_symmetries(self) -> Vec<u8> {
        (0..12u8).filter(|&n| self.invert(n) == self).collect()
    }

    /// Standard Allen Forte set-class name for **all 224 set classes** (cardinalities 0..=12).
    pub fn forte_name(self) -> Option<&'static str> {
        let pf_mask = self.prime_form_set().mask();
        FORTE_TABLE
            .binary_search_by_key(&pf_mask, |&(m, _)| m)
            .ok()
            .map(|idx| FORTE_TABLE[idx].1)
    }

    /// Return the unique Z-related set class (prime form) sharing the exact same cardinality and
    /// interval-class vector while belonging to a different `Tn/In` equivalence class
    /// (e.g. `4-Z15 <-> 4-Z29`, `6-Z19 <-> 6-Z44`).
    pub fn z_mate(self) -> Option<Self> {
        let pf = self.prime_form_set();
        let card = pf.len();
        let iv = pf.interval_vector();
        for &(mask, _) in FORTE_TABLE {
            let cand = Self(mask);
            if cand != pf && cand.len() == card && cand.interval_vector() == iv {
                return Some(cand);
            }
        }
        None
    }

    /// True if some `T_n` or `I_n` transform of `self` is a literal subset of `other`.
    pub fn is_abstract_subset_of(self, other: Self) -> bool {
        if self.len() > other.len() {
            return false;
        }
        let inv = self.invert(0);
        for n in 0..12i8 {
            if self.transpose(n).is_subset_of(other) || inv.transpose(n).is_subset_of(other) {
                return true;
            }
        }
        false
    }

    /// Forte set-complex `K` membership: `self` is an abstract subset or superset of `nexus`
    /// OR of `!nexus`.
    pub fn is_in_k_complex(self, nexus: Self) -> bool {
        let comp = !nexus;
        self.is_abstract_subset_of(nexus)
            || nexus.is_abstract_subset_of(self)
            || self.is_abstract_subset_of(comp)
            || comp.is_abstract_subset_of(self)
    }

    /// Forte reciprocal subcomplex `Kh` membership: `self` stands in abstract inclusion relation
    /// with **both** `nexus` and `!nexus`.
    pub fn is_in_kh_complex(self, nexus: Self) -> bool {
        let comp = !nexus;
        let rel_t = self.is_abstract_subset_of(nexus) || nexus.is_abstract_subset_of(self);
        let rel_c = self.is_abstract_subset_of(comp) || comp.is_abstract_subset_of(self);
        rel_t && rel_c
    }

    /// Cosine similarity in `[0.0, 1.0]` between two sets' interval-class vectors
    /// (Morris / Scott-Isaacson vector similarity).
    pub fn icv_cosine_similarity(self, other: Self) -> f64 {
        let a = self.interval_vector();
        let b = other.interval_vector();
        let mut dot = 0.0_f64;
        let mut na = 0.0_f64;
        let mut nb = 0.0_f64;
        for i in 0..6 {
            let x = a[i] as f64;
            let y = b[i] as f64;
            dot += x * y;
            na += x * x;
            nb += y * y;
        }
        let denom = (na * nb).sqrt();
        if denom <= 1e-12 {
            0.0
        } else {
            dot / denom
        }
    }

    /// Return a full post-tonal `SetClassInfo` summary (Forte name, prime/normal forms,
    /// interval vector, Z-mate, complement Forte name, and T/I symmetries).
    pub fn describe(self) -> SetClassInfo {
        SetClassInfo {
            forte: self.forte_name().map(str::to_string),
            prime_form: self.prime_form(),
            normal_form: self.normal_form(),
            interval_vector: self.interval_vector(),
            z_mate_forte: self.z_mate().and_then(|z| z.forte_name()).map(str::to_string),
            complement_forte: (!self).forte_name().map(str::to_string),
            t_symmetries: self.transpositional_symmetries(),
            i_symmetries: self.inversional_symmetries(),
        }
    }

    /// Enumerate all subsets of exact cardinality `k`.
    pub fn subsets(self, k: usize) -> Vec<Self> {
        let pcs = self.to_vec();
        let mut out = Vec::new();
        if k > pcs.len() {
            return out;
        }
        fn rec(pcs: &[u8], start: usize, k: usize, acc: u16, out: &mut Vec<PCSet>) {
            if k == 0 {
                out.push(PCSet(acc));
                return;
            }
            for i in start..=(pcs.len() - k) {
                rec(pcs, i + 1, k - 1, acc | (1u16 << pcs[i]), out);
            }
        }
        rec(&pcs, 0, k, 0, &mut out);
        out
    }
}

/// Hexachordal combinatoriality report for a 12-tone `ToneRow`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombinatorialityReport {
    /// Forte name of the first hexachord `P0[0..6]`.
    pub first_hexachord_forte: Option<String>,
    /// Transposition levels `n` where `P_n[0..6]` is disjoint from `P_0[0..6]` (P-combinatorial).
    pub prime_levels: Vec<u8>,
    /// Inversion levels `n` where `I_n[0..6]` is disjoint from `P_0[0..6]` (I-combinatorial).
    pub inversion_levels: Vec<u8>,
    /// Retrograde levels `n` where `R_n[0..6]` is disjoint from `P_0[0..6]` (R-combinatorial).
    pub retrograde_levels: Vec<u8>,
    /// Retrograde-inversion levels `n` where `RI_n[0..6]` is disjoint from `P_0[0..6]`.
    pub retrograde_inversion_levels: Vec<u8>,
    /// True if combinatorial under all four transformation families (all-combinatorial hexachord).
    pub is_all_combinatorial: bool,
}

/// Twelve-tone serial row (bijection of pitch classes `0..12`) with exact `P/I/R/RI` operations,
/// 12×12 serial matrix, all-interval detection, and hexachordal combinatoriality analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ToneRow {
    pcs: [u8; 12],
}

impl ToneRow {
    /// Construct a validated 12-tone row containing every pitch class `0..12` exactly once.
    pub fn new(pcs: [u8; 12]) -> Result<Self, TheoryError> {
        let mut seen = 0u16;
        let mut norm = [0u8; 12];
        for (i, &pc) in pcs.iter().enumerate() {
            if pc >= 12 {
                return Err(TheoryError::InvalidDegree(pc as i32));
            }
            let bit = 1u16 << pc;
            if (seen & bit) != 0 {
                return Err(TheoryError::InvalidVoicing(format!(
                    "duplicate pitch class {pc} in twelve-tone row"
                )));
            }
            seen |= bit;
            norm[i] = pc;
        }
        Ok(Self { pcs: norm })
    }

    pub const fn pcs(&self) -> &[u8; 12] {
        &self.pcs
    }

    /// Prime transposition `P_n = T_n(P_0)` (each pitch class shifted by `+n mod 12`).
    pub fn prime(&self, n: u8) -> [u8; 12] {
        let shift = n % 12;
        let mut out = [0u8; 12];
        for (dst, &src) in out.iter_mut().zip(self.pcs.iter()) {
            *dst = (src + shift) % 12;
        }
        out
    }

    /// Inversion `I_n = T_n(I_0)`, where `I_0` inverts around `P_0[0]` so `I_0[0] == P_0[0]`.
    pub fn inversion(&self, n: u8) -> [u8; 12] {
        let axis = (2 * self.pcs[0] as i16 + (n % 12) as i16).rem_euclid(12);
        let mut out = [0u8; 12];
        for (dst, &src) in out.iter_mut().zip(self.pcs.iter()) {
            *dst = (axis - src as i16).rem_euclid(12) as u8;
        }
        out
    }

    /// Retrograde `R_n` (reverse of `P_n`).
    pub fn retrograde(&self, n: u8) -> [u8; 12] {
        let mut out = self.prime(n);
        out.reverse();
        out
    }

    /// Retrograde-inversion `RI_n` (reverse of `I_n`).
    pub fn retrograde_inversion(&self, n: u8) -> [u8; 12] {
        let mut out = self.inversion(n);
        out.reverse();
        out
    }

    /// Standard 12×12 serial matrix: row 0 is `P_0`, col 0 is `I_0`, main diagonal is constant `P_0[0]`.
    pub fn matrix(&self) -> [[u8; 12]; 12] {
        let inv0 = self.inversion(0);
        let mut mat = [[0u8; 12]; 12];
        for r in 0..12 {
            let shift = (inv0[r] as i16 - self.pcs[0] as i16).rem_euclid(12) as u8;
            mat[r] = self.prime(shift);
        }
        mat
    }

    /// Ordered directed mod-12 intervals between adjacent row elements (length 11).
    pub fn adjacent_intervals(&self) -> [u8; 11] {
        let mut ivs = [0u8; 11];
        for (dst, pair) in ivs.iter_mut().zip(self.pcs.windows(2)) {
            *dst = (pair[1] + 12 - pair[0]) % 12;
        }
        ivs
    }

    /// True if all 11 non-zero directed mod-12 intervals `1..=11` occur exactly once (all-interval row).
    pub fn is_all_interval(&self) -> bool {
        let mut mask = 0u16;
        for iv in self.adjacent_intervals() {
            if iv == 0 {
                return false;
            }
            mask |= 1u16 << iv;
        }
        mask == 0x0FFE
    }

    /// Analyze hexachordal combinatoriality across all 48 row forms (`P`, `I`, `R`, `RI`).
    pub fn hexachordal_combinatoriality(&self) -> CombinatorialityReport {
        let h0 = PCSet::from_pcs(self.pcs[0..6].iter().copied());
        let is_disjoint = |arr: [u8; 12]| -> bool {
            let h = PCSet::from_pcs(arr[0..6].iter().copied());
            (h0 & h).is_empty()
        };
        let prime_levels: Vec<u8> = (0..12u8).filter(|&n| is_disjoint(self.prime(n))).collect();
        let inversion_levels: Vec<u8> = (0..12u8).filter(|&n| is_disjoint(self.inversion(n))).collect();
        let retrograde_levels: Vec<u8> = (0..12u8).filter(|&n| is_disjoint(self.retrograde(n))).collect();
        let retrograde_inversion_levels: Vec<u8> = (0..12u8)
            .filter(|&n| is_disjoint(self.retrograde_inversion(n)))
            .collect();
        let is_all_combinatorial = !prime_levels.is_empty()
            && !inversion_levels.is_empty()
            && !retrograde_levels.is_empty()
            && !retrograde_inversion_levels.is_empty();

        CombinatorialityReport {
            first_hexachord_forte: h0.forte_name().map(str::to_string),
            prime_levels,
            inversion_levels,
            retrograde_levels,
            retrograde_inversion_levels,
            is_all_combinatorial,
        }
    }
}

fn compare_compactness(a: &[u8], b: &[u8]) -> std::cmp::Ordering {
    let n = a.len();
    for k in (1..n).rev() {
        let span_a = (a[k] + 12 - a[0]) % 12;
        let span_b = (b[k] + 12 - b[0]) % 12;
        match span_a.cmp(&span_b) {
            std::cmp::Ordering::Equal => continue,
            ord => return ord,
        }
    }
    a[0].cmp(&b[0])
}

impl BitOr for PCSet {
    type Output = Self;
    #[inline]
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl BitAnd for PCSet {
    type Output = Self;
    #[inline]
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl BitXor for PCSet {
    type Output = Self;
    #[inline]
    fn bitxor(self, rhs: Self) -> Self {
        Self((self.0 ^ rhs.0) & 0x0FFF)
    }
}

impl Not for PCSet {
    type Output = Self;
    #[inline]
    fn not(self) -> Self {
        Self((!self.0) & 0x0FFF)
    }
}

impl fmt::Display for PCSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{{")?;
        for (i, pc) in self.to_vec().into_iter().enumerate() {
            if i > 0 {
                write!(f, ", ")?;
            }
            write!(f, "{pc}")?;
        }
        write!(f, "}}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcset_interval_vectors_and_symmetries() {
        let maj = PCSet::from_pcs([0, 4, 7]);
        let min = PCSet::from_pcs([0, 3, 7]);
        assert_eq!(maj.interval_vector(), [0, 0, 1, 1, 1, 0]);
        assert_eq!(maj.prime_form(), vec![0, 3, 7]);
        assert_eq!(min.prime_form(), vec![0, 3, 7]);

        let dim7 = PCSet::from_pcs([0, 3, 6, 9]);
        assert_eq!(dim7.interval_vector(), [0, 0, 4, 0, 0, 2]);
        assert_eq!(dim7.transpositional_symmetries(), vec![0, 3, 6, 9]);

        let wt = PCSet::from_pcs([0, 2, 4, 6, 8, 10]);
        assert_eq!(wt.interval_vector(), [0, 6, 0, 6, 0, 3]);
        assert_eq!(wt.transpositional_symmetries(), vec![0, 2, 4, 6, 8, 10]);
        assert_eq!((!wt).to_vec(), vec![1, 3, 5, 7, 9, 11]);
    }

    #[test]
    fn all_4096_masks_have_valid_forte_names_and_symmetric_z_mates() {
        assert_eq!(FORTE_TABLE.len(), 224);
        for mask in 0..4096u16 {
            let s = PCSet::from_mask(mask);
            let name = s.forte_name().expect("every 12-bit PCSet must map to one of the 224 Forte classes");
            let roundtrip = PCSet::from_forte(name).unwrap();
            assert_eq!(roundtrip.prime_form(), s.prime_form());
        }

        // Verify all Z-mates are involutions with identical ICV & distinct prime form
        let mut z_count = 0usize;
        for &(mask, name) in FORTE_TABLE {
            let s = PCSet::from_mask(mask);
            if let Some(mate) = s.z_mate() {
                z_count += 1;
                assert!(name.contains('Z'), "expected Z marker on {name}");
                assert_ne!(s, mate);
                assert_eq!(s.interval_vector(), mate.interval_vector());
                assert_eq!(mate.z_mate(), Some(s));
            } else {
                assert!(!name.contains('Z'), "missing Z-mate for {name}");
            }
        }
        assert_eq!(z_count, 46, "23 symmetric Z-pairs = 46 Z-related set classes");

        // Spot-check classic post-tonal relations
        let s4z15 = PCSet::from_forte("4-Z15").unwrap();
        let s4z29 = PCSet::from_forte("4-z29").unwrap();
        assert_eq!(s4z15.z_mate(), Some(s4z29));

        let s6z19 = PCSet::from_forte("6-Z19").unwrap();
        let s6z44 = PCSet::from_forte("6-Z44").unwrap();
        assert_eq!(s6z19.z_mate(), Some(s6z44));

        // M5 maps chromatic cluster 7-1 to diatonic 7-35!
        let chromatic7 = PCSet::from_forte("7-1").unwrap();
        assert_eq!(chromatic7.multiply(5).forte_name(), Some("7-35"));
        assert_eq!(chromatic7.multiply(7).forte_name(), Some("7-35"));

        // Kh complex: 3-11 (triad) is in Kh(6-Z19) because 3-11 is a subset of both 6-Z19 and 6-Z44!
        let triad = PCSet::from_forte("3-11").unwrap();
        assert!(triad.is_in_k_complex(s6z19));
        assert!(triad.is_in_kh_complex(s6z19));
        assert!((s4z15.icv_cosine_similarity(s4z29) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn twelve_tone_row_matrix_combinatoriality_and_all_interval() {
        // Schoenberg Op. 33a: famous I5-combinatorial row
        let op33a = ToneRow::new([10, 5, 0, 11, 9, 6, 1, 3, 7, 8, 2, 4]).unwrap();
        let comb = op33a.hexachordal_combinatoriality();
        assert_eq!(comb.first_hexachord_forte.as_deref(), Some("6-5"));
        assert!(comb.inversion_levels.contains(&5), "Op. 33a must be I5-combinatorial: {comb:?}");

        let mat = op33a.matrix();
        let inv0 = op33a.inversion(0);
        for (i, row) in mat.iter().enumerate() {
            assert_eq!(row[i], 10, "main diagonal must be constant P0[0]");
            assert_eq!(mat[0][i], op33a.pcs()[i]);
            assert_eq!(row[0], inv0[i]);
        }

        // Webern Op. 24 Concerto row: all-combinatorial 6-20 (hexatonic) hexachord!
        let op24 = ToneRow::new([11, 10, 2, 3, 7, 6, 8, 4, 5, 0, 1, 9]).unwrap();
        let comb24 = op24.hexachordal_combinatoriality();
        assert_eq!(comb24.first_hexachord_forte.as_deref(), Some("6-20"));
        assert!(comb24.is_all_combinatorial);

        // Classic Klein / Berg-family all-interval row
        let all_iv = ToneRow::new([0, 11, 7, 4, 2, 9, 3, 8, 10, 1, 5, 6]).unwrap();
        assert!(all_iv.is_all_interval());
        assert!(!op24.is_all_interval());
    }
}
