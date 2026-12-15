//! Instrument geometry: Fretted string instruments (guitar, bass, ukulele) & piano hand-span ergonomics.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::pitch::Pitch;
use crate::voicing::Voicing;

/// Open-string tuning for a fretted instrument, ordered lowest-pitch string (`index 0`) to highest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fretboard {
    pub name: String,
    pub open_strings: Vec<Pitch>,
    pub num_frets: u8,
}

impl Fretboard {
    pub fn guitar_standard() -> Self {
        Self::from_names("guitar_standard", &["E2", "A2", "D3", "G3", "B3", "E4"], 22)
    }

    pub fn guitar_drop_d() -> Self {
        Self::from_names("guitar_drop_d", &["D2", "A2", "D3", "G3", "B3", "E4"], 22)
    }

    pub fn guitar_7string() -> Self {
        Self::from_names(
            "guitar_7string",
            &["B1", "E2", "A2", "D3", "G3", "B3", "E4"],
            24,
        )
    }

    pub fn bass_standard() -> Self {
        Self::from_names("bass_standard", &["E1", "A1", "D2", "G2"], 21)
    }

    pub fn ukulele_standard() -> Self {
        Self::from_names("ukulele_standard", &["G4", "C4", "E4", "A4"], 15)
    }

    pub fn from_names(name: impl Into<String>, strings: &[&str], num_frets: u8) -> Self {
        Self {
            name: name.into(),
            open_strings: strings.iter().map(|s| s.parse().unwrap()).collect(),
            num_frets,
        }
    }

    /// Find playable fingerings for an exact `Voicing` (matching every sounding pitch in ascending string order),
    /// ranked by finger stretch, string contiguity, and neck comfort.
    pub fn find_voicings(
        &self,
        voicing: &Voicing,
        max_span: u8,
        allow_open: bool,
    ) -> Vec<FretboardVoicing> {
        let pitches = voicing.pitches();
        let n_str = self.open_strings.len();
        if pitches.is_empty() || pitches.len() > n_str {
            return Vec::new();
        }

        struct DfsCtx<'a> {
            fb: &'a Fretboard,
            pitches: &'a [Pitch],
            max_span: u8,
            allow_open: bool,
            cur: Vec<Option<u8>>,
            out: Vec<FretboardVoicing>,
        }

        fn dfs(
            ctx: &mut DfsCtx<'_>,
            p_idx: usize,
            str_start: usize,
            min_f: u8,
            max_f: u8,
            first_str: Option<usize>,
            last_str: usize,
        ) {
            if p_idx == ctx.pitches.len() {
                let (lo, hi, span) = if min_f == u8::MAX {
                    (0, 0, 0)
                } else {
                    (min_f, max_f, max_f - min_f)
                };
                if span <= ctx.max_span {
                    let used_count = ctx.pitches.len();
                    let internal_gaps = match first_str {
                        Some(first) if used_count >= 2 => (last_str - first + 1) - used_count,
                        _ => 0,
                    };
                    // Score favors compact span, adjacent string sets (Drop-2), and mid-neck (frets 2..10)
                    let center = (lo as i32 + hi as i32) / 2;
                    let neck_pen = (center - 6).abs();
                    let score =
                        100 - (span as i32) * 12 - (internal_gaps as i32) * 14 - neck_pen * 2;
                    let box_str = format_chord_box(&ctx.cur);
                    ctx.out.push(FretboardVoicing {
                        frets: ctx.cur.clone(),
                        span,
                        min_fret: lo,
                        max_fret: hi,
                        internal_string_gaps: internal_gaps,
                        playability_score: score,
                        chord_box: box_str,
                    });
                }
                return;
            }

            let target_semi = ctx.pitches[p_idx].semitones();
            let remaining_pitches = ctx.pitches.len() - p_idx;
            let n_str = ctx.fb.open_strings.len();
            if str_start + remaining_pitches > n_str {
                return;
            }

            for s in str_start..=(n_str - remaining_pitches) {
                let diff = target_semi - ctx.fb.open_strings[s].semitones();
                if diff >= 0 && diff <= ctx.fb.num_frets as i16 {
                    let fret = diff as u8;
                    if fret == 0 && !ctx.allow_open {
                        continue;
                    }
                    let (next_min, next_max) = if fret > 0 {
                        let lo = min_f.min(fret);
                        let hi = max_f.max(fret);
                        if hi - lo > ctx.max_span {
                            continue;
                        }
                        (lo, hi)
                    } else {
                        (min_f, max_f)
                    };
                    ctx.cur[s] = Some(fret);
                    dfs(
                        ctx,
                        p_idx + 1,
                        s + 1,
                        next_min,
                        next_max,
                        first_str.or(Some(s)),
                        s,
                    );
                    ctx.cur[s] = None;
                }
            }
        }

        let mut ctx = DfsCtx {
            fb: self,
            pitches,
            max_span,
            allow_open,
            cur: vec![None; n_str],
            out: Vec::new(),
        };
        dfs(&mut ctx, 0, 0, u8::MAX, 0, None, 0);
        let mut results = ctx.out;
        results.sort_by(|a, b| {
            b.playability_score
                .cmp(&a.playability_score)
                .then_with(|| a.min_fret.cmp(&b.min_fret))
        });
        results
    }
}

fn format_chord_box(frets: &[Option<u8>]) -> String {
    frets
        .iter()
        .map(|f| match f {
            Some(n) => n.to_string(),
            None => "x".to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FretboardVoicing {
    pub frets: Vec<Option<u8>>,
    pub span: u8,
    pub min_fret: u8,
    pub max_fret: u8,
    pub internal_string_gaps: usize,
    pub playability_score: i32,
    pub chord_box: String,
}

impl fmt::Display for FretboardVoicing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] (span={}, frets {}-{})", self.chord_box, self.span, self.min_fret, self.max_fret)
    }
}

/// Piano hand-span ergonomics evaluation (single-hand vs optimal LH/RH split).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PianoErgonomics {
    pub playable_one_hand: bool,
    pub playable_two_hands: bool,
    pub lh_count: usize,
    pub rh_count: usize,
    pub lh_span_semitones: i16,
    pub rh_span_semitones: i16,
}

/// Evaluate whether `voicing` fits comfortably within `max_hand_semitones` (typical adult reach: `12`–`14`, octave to major 9th).
pub fn check_piano_ergonomics(voicing: &Voicing, max_hand_semitones: i16) -> PianoErgonomics {
    let p = voicing.pitches();
    let total_span = voicing.span_semitones();
    if p.len() <= 5 && total_span <= max_hand_semitones {
        return PianoErgonomics {
            playable_one_hand: true,
            playable_two_hands: true,
            lh_count: 0,
            rh_count: p.len(),
            lh_span_semitones: 0,
            rh_span_semitones: total_span,
        };
    }

    let mut best: Option<PianoErgonomics> = None;
    for split in 1..p.len() {
        let lh = &p[..split];
        let rh = &p[split..];
        if lh.len() > 5 || rh.len() > 5 {
            continue;
        }
        let lh_span = lh[lh.len() - 1].semitones() - lh[0].semitones();
        let rh_span = rh[rh.len() - 1].semitones() - rh[0].semitones();
        if lh_span <= max_hand_semitones && rh_span <= max_hand_semitones {
            let cand = PianoErgonomics {
                playable_one_hand: false,
                playable_two_hands: true,
                lh_count: lh.len(),
                rh_count: rh.len(),
                lh_span_semitones: lh_span,
                rh_span_semitones: rh_span,
            };
            let better = match &best {
                None => true,
                Some(b) => (lh_span + rh_span) < (b.lh_span_semitones + b.rh_span_semitones),
            };
            if better {
                best = Some(cand);
            }
        }
    }

    best.unwrap_or(PianoErgonomics {
        playable_one_hand: false,
        playable_two_hands: false,
        lh_count: p.len() / 2,
        rh_count: p.len() - p.len() / 2,
        lh_span_semitones: total_span,
        rh_span_semitones: total_span,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chords::Chord;

    #[test]
    fn guitar_drop2_c6_fingerings() {
        let fb = Fretboard::guitar_standard();
        let c6: Chord = "C6".parse().unwrap();
        let drop2 = Voicing::from_chord(&c6, 3).unwrap().close().drop2().unwrap();
        let shapes = fb.find_voicings(&drop2, 4, false);
        assert!(!shapes.is_empty(), "expected playable Drop-2 C6 shapes on guitar");
        assert!(shapes[0].span <= 4);
    }

    #[test]
    fn piano_ergonomics_check() {
        let c6: Chord = "C6".parse().unwrap();
        let close = Voicing::from_chord(&c6, 4).unwrap().close();
        let erg = check_piano_ergonomics(&close, 12);
        assert!(erg.playable_one_hand);
    }
}
