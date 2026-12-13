//! 12-bit pitch-class set algebra (`PCSet`).

use std::fmt;
use std::ops::{BitAnd, BitOr, BitXor, Not};

use serde::{Deserialize, Serialize};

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
}
