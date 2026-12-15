//! Elaine Chew's 3D Spiral Array model of tonality and tonal tension (Chew 2000, 2014).
//!
//! Maps enharmonically spelled pitch classes onto a 3D helix along the line of fifths:
//!
//! $$P(k) = \left(r \sin\frac{k\pi}{2},\; r \cos\frac{k\pi}{2},\; k h\right)$$
//!
//! where $k$ is the fifths coordinate (`C = 0, G = 1, F = -1, ...`), $r = 1$, and
//! $h = \sqrt{2/15}$ (Chew's optimal aspect ratio). Triads, chords, and major/minor keys
//! are convex combinations inside the helix, yielding three orthogonal real-time tension
//! measures (Herremans & Chew 2016):
//! - **Cloud Diameter**: harmonic dispersion / dissonance within a slice
//! - **Cloud Momentum**: harmonic velocity between consecutive Centers of Effect (CE)
//! - **Tensile Strain**: Euclidean distance from the current Center of Effect to the global key center

use std::f64::consts::FRAC_PI_2;

use serde::{Deserialize, Serialize};

use crate::chords::Chord;
use crate::keys::{Key, KeyMode};
use crate::pitch::{Pitch, SpelledPitchClass};
use crate::rhythm::{Rational, Timeline};

/// Helix radius ($r = 1.0$).
pub const SPIRAL_RADIUS: f64 = 1.0;
/// Vertical spacing per fifth ($h = \sqrt{2/15} \approx 0.36514837$, Chew 2000).
pub const SPIRAL_HEIGHT: f64 = 0.365_148_371_670_110_7;
/// Standard chord convex weights `[root, fifth, third]` (Chew / Herremans).
pub const CHORD_WEIGHTS: [f64; 3] = [0.536, 0.274, 0.190];
/// Standard key convex weights `[tonic, dominant, subdominant]`.
pub const KEY_WEIGHTS: [f64; 3] = [0.536, 0.274, 0.190];
/// Minor-key harmonic/melodic blending weights ($\alpha, \beta$).
pub const MINOR_ALPHA: f64 = 0.75;
pub const MINOR_BETA: f64 = 0.75;

/// 3D point inside Chew's Spiral Array.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point3D {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Point3D {
    pub const ORIGIN: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    #[inline]
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub fn plus(self, other: Self) -> Self {
        Self {
            x: self.x + other.x,
            y: self.y + other.y,
            z: self.z + other.z,
        }
    }

    #[inline]
    pub fn scale(self, s: f64) -> Self {
        Self {
            x: self.x * s,
            y: self.y * s,
            z: self.z * s,
        }
    }

    #[inline]
    pub fn distance(self, other: Self) -> f64 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        let dz = self.z - other.z;
        (dx * dx + dy * dy + dz * dz).sqrt()
    }
}

/// Exact 3D pitch-class position $P(k)$ on Chew's helix for an enharmonically spelled pitch class.
#[inline]
pub fn spiral_pitch_point(spc: SpelledPitchClass) -> Point3D {
    let k = spc.fifths() as f64;
    let angle = k * FRAC_PI_2;
    Point3D::new(
        SPIRAL_RADIUS * angle.sin(),
        SPIRAL_RADIUS * angle.cos(),
        k * SPIRAL_HEIGHT,
    )
}

/// Chew major triad center $C_M(k) = w_1 P(k) + w_2 P(k+1) + w_3 P(k+4)$.
pub fn spiral_major_triad_center(root: SpelledPitchClass) -> Point3D {
    let k = root.fifths();
    let p_root = spiral_pitch_point(SpelledPitchClass::from_fifths(k));
    let p_fifth = spiral_pitch_point(SpelledPitchClass::from_fifths(k + 1));
    let p_third = spiral_pitch_point(SpelledPitchClass::from_fifths(k + 4));
    p_root
        .scale(CHORD_WEIGHTS[0])
        .plus(p_fifth.scale(CHORD_WEIGHTS[1]))
        .plus(p_third.scale(CHORD_WEIGHTS[2]))
}

/// Chew minor triad center $C_m(k) = w_1 P(k) + w_2 P(k+1) + w_3 P(k-3)$.
pub fn spiral_minor_triad_center(root: SpelledPitchClass) -> Point3D {
    let k = root.fifths();
    let p_root = spiral_pitch_point(SpelledPitchClass::from_fifths(k));
    let p_fifth = spiral_pitch_point(SpelledPitchClass::from_fifths(k + 1));
    let p_third = spiral_pitch_point(SpelledPitchClass::from_fifths(k - 3));
    p_root
        .scale(CHORD_WEIGHTS[0])
        .plus(p_fifth.scale(CHORD_WEIGHTS[1]))
        .plus(p_third.scale(CHORD_WEIGHTS[2]))
}

/// Weighted 3D Center of Effect (CE) for an arbitrary spelled chord (triads, 7ths, altered/extended chords).
pub fn spiral_chord_center(chord: &Chord) -> Point3D {
    let pcs = chord.pitch_classes();
    if pcs.is_empty() {
        return spiral_pitch_point(chord.root);
    }
    let mut sum = Point3D::ORIGIN;
    let mut total_w = 0.0_f64;
    for (idx, &spc) in pcs.iter().enumerate() {
        // Prioritize root, 3rd/5th core, then extensions with descending convex weights
        let w = match idx {
            0 => 0.44,
            1 => 0.24,
            2 => 0.18,
            3 => 0.10,
            _ => 0.05,
        };
        sum = sum.plus(spiral_pitch_point(spc).scale(w));
        total_w += w;
    }
    if total_w > 0.0 {
        sum.scale(1.0 / total_w)
    } else {
        spiral_pitch_point(chord.root)
    }
}

/// Exact 3D Chew key center $T_M(k)$ or $T_m(k)$ for a major or minor/modal key.
pub fn spiral_key_center(key: &Key) -> Point3D {
    let k = key.tonic.fifths();
    let tonic = SpelledPitchClass::from_fifths(k);
    let dom = SpelledPitchClass::from_fifths(k + 1);
    let sub = SpelledPitchClass::from_fifths(k - 1);

    match key.mode {
        KeyMode::Major | KeyMode::Lydian | KeyMode::Mixolydian => {
            let c_i = spiral_major_triad_center(tonic);
            let c_v = spiral_major_triad_center(dom);
            let c_iv = spiral_major_triad_center(sub);
            c_i.scale(KEY_WEIGHTS[0])
                .plus(c_v.scale(KEY_WEIGHTS[1]))
                .plus(c_iv.scale(KEY_WEIGHTS[2]))
        }
        KeyMode::Minor
        | KeyMode::HarmonicMinor
        | KeyMode::MelodicMinor
        | KeyMode::Dorian
        | KeyMode::Phrygian
        | KeyMode::Locrian => {
            let c_i = spiral_minor_triad_center(tonic);
            let c_v = spiral_major_triad_center(dom)
                .scale(MINOR_ALPHA)
                .plus(spiral_minor_triad_center(dom).scale(1.0 - MINOR_ALPHA));
            let c_iv = spiral_minor_triad_center(sub)
                .scale(MINOR_BETA)
                .plus(spiral_major_triad_center(sub).scale(1.0 - MINOR_BETA));
            c_i.scale(KEY_WEIGHTS[0])
                .plus(c_v.scale(KEY_WEIGHTS[1]))
                .plus(c_iv.scale(KEY_WEIGHTS[2]))
        }
    }
}

/// Duration-weighted Center of Effect (CE) for a cloud of spelled pitch classes.
pub fn center_of_effect(weighted_pcs: &[(SpelledPitchClass, f64)]) -> Point3D {
    let mut sum = Point3D::ORIGIN;
    let mut total_w = 0.0_f64;
    for &(spc, w) in weighted_pcs {
        if !w.is_finite() || w <= 0.0 {
            continue;
        }
        sum = sum.plus(spiral_pitch_point(spc).scale(w));
        total_w += w;
    }
    if total_w > 0.0 {
        sum.scale(1.0 / total_w)
    } else {
        Point3D::ORIGIN
    }
}

/// Cloud Diameter: maximum pairwise 3D Euclidean distance among pitch classes in a cloud.
pub fn cloud_diameter(pcs: &[SpelledPitchClass]) -> f64 {
    if pcs.len() <= 1 {
        return 0.0;
    }
    let pts: Vec<Point3D> = pcs.iter().map(|&spc| spiral_pitch_point(spc)).collect();
    let mut max_d = 0.0_f64;
    for i in 0..pts.len() {
        for j in (i + 1)..pts.len() {
            let d = pts[i].distance(pts[j]);
            if d > max_d {
                max_d = d;
            }
        }
    }
    max_d
}

/// Tensile Strain: Euclidean distance from a Center of Effect to a reference key center.
#[inline]
pub fn tensile_strain(ce: Point3D, key: &Key) -> f64 {
    ce.distance(spiral_key_center(key))
}

/// Find the closest major or minor key center in the Spiral Array to `ce` (Chew CE key-finding).
pub fn closest_spiral_key(ce: Point3D) -> (Key, f64) {
    let mut best_key = Key::major(SpelledPitchClass::C);
    let mut best_dist = f64::INFINITY;
    // Search standard line-of-fifths keys (-6..=+6 for major, -5..=+7 for minor)
    for f in -6..=6_i16 {
        let k_maj = Key::major(SpelledPitchClass::from_fifths(f));
        let d_maj = ce.distance(spiral_key_center(&k_maj));
        if d_maj < best_dist {
            best_dist = d_maj;
            best_key = k_maj;
        }
        let k_min = Key::minor(SpelledPitchClass::from_fifths(f + 1));
        let d_min = ce.distance(spiral_key_center(&k_min));
        if d_min < best_dist {
            best_dist = d_min;
            best_key = k_min;
        }
    }
    (best_key, best_dist)
}

/// Per-window Spiral Array tonal tension metrics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpiralWindowMetrics {
    pub index: usize,
    pub label: String,
    pub start_beat: f64,
    pub end_beat: f64,
    pub center_of_effect: Point3D,
    pub cloud_diameter: f64,
    pub cloud_momentum: f64,
    pub tensile_strain: f64,
    pub closest_key: String,
    pub pitch_count: usize,
}

/// Complete Spiral Array tension trajectory across a note timeline or chord progression.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpiralTensionReport {
    pub key: String,
    pub key_center: Point3D,
    pub windows: Vec<SpiralWindowMetrics>,
    pub mean_tensile_strain: f64,
    pub max_tensile_strain: f64,
    pub mean_cloud_diameter: f64,
    pub mean_cloud_momentum: f64,
}

/// Compute Chew Spiral Array tonal tension metrics over fixed beat windows of a `Timeline<Pitch>`.
pub fn analyze_spiral_tension(
    timeline: &Timeline<Pitch>,
    key: &Key,
    window_beats: Rational,
) -> SpiralTensionReport {
    let key_pt = spiral_key_center(key);
    let step = if window_beats <= Rational::ZERO {
        Rational::from_int(4)
    } else {
        window_beats
    };
    let total = timeline.total_duration();
    if timeline.is_empty() || total <= Rational::ZERO {
        return SpiralTensionReport {
            key: key.to_string(),
            key_center: key_pt,
            windows: Vec::new(),
            mean_tensile_strain: 0.0,
            max_tensile_strain: 0.0,
            mean_cloud_diameter: 0.0,
            mean_cloud_momentum: 0.0,
        };
    }

    let num_windows = ((total / step).to_f64().ceil() as usize).max(1);
    let mut windows = Vec::with_capacity(num_windows);
    let mut prev_ce: Option<Point3D> = None;

    for w in 0..num_windows {
        let w_start = Rational::from_int(w as i64) * step;
        let w_end = w_start + step;
        let mut weighted: Vec<(SpelledPitchClass, f64)> = Vec::new();
        let mut unique_pcs: Vec<SpelledPitchClass> = Vec::new();

        for ev in timeline.events() {
            let ev_end = ev.end();
            if ev_end <= w_start || ev.onset >= w_end {
                continue;
            }
            let ov_start = ev.onset.max(w_start);
            let ov_end = ev_end.min(w_end);
            let dur = (ov_end - ov_start).to_f64().max(0.05);
            let spc = ev.value.spc();
            weighted.push((spc, dur));
            if !unique_pcs.contains(&spc) {
                unique_pcs.push(spc);
            }
        }

        let (ce, diam, mom, strain, closest) = if weighted.is_empty() {
            let fallback = prev_ce.unwrap_or(key_pt);
            (
                fallback,
                0.0,
                0.0,
                fallback.distance(key_pt),
                closest_spiral_key(fallback).0.to_string(),
            )
        } else {
            let ce = center_of_effect(&weighted);
            let diam = cloud_diameter(&unique_pcs);
            let mom = prev_ce.map_or(0.0, |p| p.distance(ce));
            let strain = ce.distance(key_pt);
            let (ck, _) = closest_spiral_key(ce);
            prev_ce = Some(ce);
            (ce, diam, mom, strain, ck.to_string())
        };

        windows.push(SpiralWindowMetrics {
            index: w,
            label: format!("W{}", w + 1),
            start_beat: w_start.to_f64(),
            end_beat: w_end.to_f64(),
            center_of_effect: ce,
            cloud_diameter: diam,
            cloud_momentum: mom,
            tensile_strain: strain,
            closest_key: closest,
            pitch_count: weighted.len(),
        });
    }

    summarize_report(key, key_pt, windows)
}

/// Compute Chew Spiral Array tonal tension trajectory across a sequence of chords (1 window per chord).
pub fn analyze_spiral_tension_chords(chords: &[Chord], key: &Key) -> SpiralTensionReport {
    let key_pt = spiral_key_center(key);
    let mut windows = Vec::with_capacity(chords.len());
    let mut prev_ce: Option<Point3D> = None;

    for (idx, chord) in chords.iter().enumerate() {
        let pcs = chord.pitch_classes();
        let ce = spiral_chord_center(chord);
        let diam = cloud_diameter(&pcs);
        let mom = prev_ce.map_or(0.0, |p| p.distance(ce));
        let strain = ce.distance(key_pt);
        let (ck, _) = closest_spiral_key(ce);
        prev_ce = Some(ce);

        windows.push(SpiralWindowMetrics {
            index: idx,
            label: chord.to_string(),
            start_beat: (idx * 2) as f64,
            end_beat: ((idx + 1) * 2) as f64,
            center_of_effect: ce,
            cloud_diameter: diam,
            cloud_momentum: mom,
            tensile_strain: strain,
            closest_key: ck.to_string(),
            pitch_count: pcs.len(),
        });
    }

    summarize_report(key, key_pt, windows)
}

fn summarize_report(
    key: &Key,
    key_pt: Point3D,
    windows: Vec<SpiralWindowMetrics>,
) -> SpiralTensionReport {
    if windows.is_empty() {
        return SpiralTensionReport {
            key: key.to_string(),
            key_center: key_pt,
            windows,
            mean_tensile_strain: 0.0,
            max_tensile_strain: 0.0,
            mean_cloud_diameter: 0.0,
            mean_cloud_momentum: 0.0,
        };
    }
    let n = windows.len() as f64;
    let mean_tensile_strain = windows.iter().map(|w| w.tensile_strain).sum::<f64>() / n;
    let max_tensile_strain = windows
        .iter()
        .map(|w| w.tensile_strain)
        .fold(0.0_f64, f64::max);
    let mean_cloud_diameter = windows.iter().map(|w| w.cloud_diameter).sum::<f64>() / n;
    let mom_count = windows.len().saturating_sub(1);
    let mean_cloud_momentum = if mom_count > 0 {
        windows.iter().skip(1).map(|w| w.cloud_momentum).sum::<f64>() / (mom_count as f64)
    } else {
        0.0
    };

    SpiralTensionReport {
        key: key.to_string(),
        key_center: key_pt,
        windows,
        mean_tensile_strain,
        max_tensile_strain,
        mean_cloud_diameter,
        mean_cloud_momentum,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rhythm::TimedEvent;

    #[test]
    fn tonic_chord_has_lower_tensile_strain_than_tritone_sub_or_distant_chord() {
        let c_maj = Key::major(SpelledPitchClass::C);
        let chords: Vec<Chord> = ["Cmaj7", "Dm7", "G7", "F#7", "Cmaj7"]
            .iter()
            .map(|s| s.parse().unwrap())
            .collect();
        let report = analyze_spiral_tension_chords(&chords, &c_maj);
        assert_eq!(report.windows.len(), 5);
        let c_strain = report.windows[0].tensile_strain;
        let g7_strain = report.windows[2].tensile_strain;
        let fs7_strain = report.windows[3].tensile_strain;
        assert!(
            c_strain < g7_strain && g7_strain < fs7_strain,
            "expected Cmaj7 ({c_strain:.3}) < G7 ({g7_strain:.3}) < F#7 ({fs7_strain:.3})"
        );
        // Cloud momentum peaks on the chromatic leap to F#7 and resolution back to Cmaj7
        assert!(report.windows[3].cloud_momentum > report.windows[1].cloud_momentum);
        assert!(report.windows[0].cloud_diameter > 0.0);
    }

    #[test]
    fn closest_spiral_key_recovers_exact_major_and_minor_centers() {
        let eb_maj = Key::major(SpelledPitchClass::EB);
        let (found_eb, d1) = closest_spiral_key(spiral_key_center(&eb_maj));
        assert_eq!(found_eb, eb_maj);
        assert!(d1 < 1e-12);

        let a_min = Key::minor(SpelledPitchClass::A);
        let (found_a, d2) = closest_spiral_key(spiral_key_center(&a_min));
        assert_eq!(found_a, a_min);
        assert!(d2 < 1e-12);
    }

    #[test]
    fn timeline_spiral_tension_tracks_modulation_strain() {
        let c_maj = Key::major(SpelledPitchClass::C);
        let tl = Timeline::from_events(vec![
            // Bar 1: C major triad
            TimedEvent::new(Rational::from_int(0), Rational::from_int(4), Pitch::C4),
            TimedEvent::new(Rational::from_int(0), Rational::from_int(4), "E4".parse().unwrap()),
            TimedEvent::new(Rational::from_int(0), Rational::from_int(4), "G4".parse().unwrap()),
            // Bar 2: F# major triad (tritone away!)
            TimedEvent::new(Rational::from_int(4), Rational::from_int(4), "F#4".parse().unwrap()),
            TimedEvent::new(Rational::from_int(4), Rational::from_int(4), "A#4".parse().unwrap()),
            TimedEvent::new(Rational::from_int(4), Rational::from_int(4), "C#5".parse().unwrap()),
        ]);
        let report = analyze_spiral_tension(&tl, &c_maj, Rational::from_int(4));
        assert_eq!(report.windows.len(), 2);
        assert!(report.windows[1].tensile_strain > report.windows[0].tensile_strain * 2.0);
        assert!(report.windows[1].cloud_momentum > 1.0);
    }
}
