//! RomanText (`.rntxt`) harmonic analysis corpus decoder and encoder.
//!
//! Supports standard Temperley / Tymoczko / DCML RomanText files: headers (`Title:`, `Composer:`,
//! `Time Signature:`), pickup measures (`m0`), beat markers (`b1`, `b2.5`), inline key changes
//! (`C:`, `g:`, `Bb:`, `f#:`), pivot chords (`vi G: ii`), secondary dominants (`V7/V`),
//! classical inversions (`I6`, `V65`, `I64`, `N6`, `It+6`, `Fr+6`, `Ger+6`), and `NC`.

use amadeus_core::{
    Chord, Key, Meter, Rational, RomanNumeral, ScoreHarmonyReport, SpelledPitchClass, SymbolStyle,
    TimedEvent, Timeline,
};
use serde::{Deserialize, Serialize};

use crate::IoError;

/// One annotated chord span decoded from a RomanText (`.rntxt`) file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RomanTextSpan {
    pub measure: i32,
    pub beat: f64,
    pub start_qn: f64,
    pub duration_qn: f64,
    pub key: String,
    pub roman: String,
    pub pivot_from_roman: Option<String>,
    pub chord_symbol: Option<String>,
}

/// Complete decoded RomanText score with metadata, annotated spans, and realized `Timeline<Chord>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RomanTextScore {
    pub title: String,
    pub composer: String,
    pub meter: Meter,
    pub spans: Vec<RomanTextSpan>,
    pub timeline: Timeline<Chord>,
}

fn parse_rntxt_key(tok: &str) -> Option<Key> {
    let raw = tok.strip_suffix(':')?;
    if raw.is_empty() {
        return None;
    }
    let mut chars = raw.chars();
    let first = chars.next()?;
    if !first.is_ascii_alphabetic() {
        return None;
    }
    let is_major = first.is_ascii_uppercase();
    let rest: String = chars.collect();
    let pitch_str = format!("{}{}", first.to_ascii_uppercase(), rest);
    let tonic: SpelledPitchClass = pitch_str.parse().ok()?;
    Some(if is_major {
        Key::major(tonic)
    } else {
        Key::minor(tonic)
    })
}

fn parse_beat_rational(s: &str) -> Option<Rational> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some((a, b)) = trimmed.split_once('/') {
        let num: i64 = a.parse().ok()?;
        let den: i64 = b.parse().ok()?;
        return Rational::new(num, den).ok();
    }
    if let Some((int_s, frac_s)) = trimmed.split_once('.') {
        if frac_s.is_empty() || !frac_s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let is_neg = int_s.starts_with('-');
        let abs_int_s = int_s.strip_prefix('-').or_else(|| int_s.strip_prefix('+')).unwrap_or(int_s);
        let whole_abs: i64 = if abs_int_s.is_empty() {
            0
        } else {
            abs_int_s.parse().ok()?
        };
        // Truncate fractional precision beyond 9 digits to avoid i64 overflow
        let frac_trunc = &frac_s[..frac_s.len().min(9)];
        let frac: i64 = frac_trunc.parse().ok()?;
        let scale = 10_i64.checked_pow(frac_trunc.len() as u32)?;
        let mag = whole_abs.checked_mul(scale)?.checked_add(frac)?;
        let num = if is_neg { mag.checked_neg()? } else { mag };
        return Rational::new(num, scale).ok();
    }
    let whole: i64 = trimmed.parse().ok()?;
    Some(Rational::from_int(whole))
}

fn parse_meter_str(s: &str) -> Option<Meter> {
    let (n, d) = s.trim().split_once('/')?;
    Meter::new(n.trim().parse().ok()?, d.trim().parse().ok()?).ok()
}

/// Decode a RomanText (`.rntxt`) document into annotated harmonic spans and a realized `Timeline<Chord>`.
pub fn decode_romantext(text: &str) -> Result<RomanTextScore, IoError> {
    let mut title = String::from("Untitled RomanText");
    let mut composer = String::new();
    let mut meter = Meter::COMMON;
    let mut current_key = Key::major(SpelledPitchClass::C);

    struct RawEntry {
        measure: i32,
        beat_1based: Rational,
        onset_qn: Rational,
        key: Key,
        roman: String,
        pivot_from: Option<String>,
        chord: Option<Chord>,
    }

    let mut raw_entries: Vec<RawEntry> = Vec::new();
    let mut has_m0 = false;
    let mut m0_pickup_qn = Rational::ZERO;

    for raw_line in text.lines() {
        // Strip inline comments (`Note:` lines or `%` comments)
        let line = raw_line.split('%').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("Title:") {
            title = rest.trim().to_string();
            continue;
        }
        if let Some(rest) = line.strip_prefix("Composer:") {
            composer = rest.trim().to_string();
            continue;
        }
        if let Some(rest) = line.strip_prefix("Time Signature:") {
            if let Some(m) = parse_meter_str(rest) {
                meter = m;
            }
            continue;
        }
        if line.starts_with("Analyst:")
            || line.starts_with("Proofreader:")
            || line.starts_with("Note:")
            || line.starts_with("Movement:")
            || line.starts_with("Piece:")
            || line.starts_with("Form:")
            || line.starts_with("Pedal:")
        {
            continue;
        }

        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.is_empty() {
            continue;
        }

        // Measure line must start with `m<number>` (e.g. `m0`, `m1`, `m12`, `m4a`)
        let first_tok = tokens[0];
        let Some(m_rest) = first_tok.strip_prefix('m') else {
            continue;
        };
        let digits: String = m_rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        let Ok(measure_num) = digits.parse::<i32>() else {
            continue;
        };

        let bar_qn = meter.bar_quarter_notes();
        let beat_unit_qn = Rational::new(4, meter.denominator as i64).unwrap_or(Rational::ONE);
        let mut cur_beat = Rational::ONE;

        // Track beat-local tokens to detect pivot chords (`vi G: ii` at the same beat!)
        let mut idx = 1usize;
        while idx < tokens.len() {
            let tok = tokens[idx];
            if let Some(b_str) = tok.strip_prefix('b') {
                if let Some(b_val) = parse_beat_rational(b_str) {
                    cur_beat = b_val;
                    idx += 1;
                    continue;
                }
            }

            if let Some(new_key) = parse_rntxt_key(tok) {
                current_key = new_key;
                idx += 1;
                continue;
            }

            // Compute quarter-note onset
            let beat_offset_qn = (cur_beat - Rational::ONE) * beat_unit_qn;
            if measure_num == 0 && !has_m0 {
                has_m0 = true;
                m0_pickup_qn = (bar_qn - beat_offset_qn).max(beat_unit_qn);
            }
            let onset_qn = if measure_num == 0 {
                (beat_offset_qn - (bar_qn - m0_pickup_qn)).max(Rational::ZERO)
            } else {
                m0_pickup_qn + Rational::from_int((measure_num - 1).max(0) as i64) * bar_qn + beat_offset_qn
            };

            // Check for pivot-chord syntax: `<roman_old> <NewKey:> <roman_new>` at the SAME beat
            let mut pivot_from = None;
            let mut active_tok = tok;
            if idx + 2 < tokens.len() {
                if let Some(pivot_key) = parse_rntxt_key(tokens[idx + 1]) {
                    let next_tok = tokens[idx + 2];
                    if !next_tok.starts_with('b') {
                        pivot_from = Some(format!("{}: {}", current_key, tok));
                        current_key = pivot_key;
                        active_tok = next_tok;
                        idx += 2;
                    }
                }
            }

            // Strip optional DCML/RomanText annotations like `[no3]`, `(4)`, `{`, `}`
            let cleaned = active_tok
                .trim_matches(|c| matches!(c, '{' | '}' | '|' | ',' | ';'))
                .split('[')
                .next()
                .unwrap_or(active_tok);

            if cleaned.eq_ignore_ascii_case("NC") || cleaned == "." || cleaned.is_empty() {
                raw_entries.push(RawEntry {
                    measure: measure_num,
                    beat_1based: cur_beat,
                    onset_qn,
                    key: current_key,
                    roman: "NC".to_string(),
                    pivot_from: None,
                    chord: None,
                });
            } else {
                let rn = RomanNumeral::parse_classical(cleaned).map_err(|e| {
                    IoError::RomanText(format!("m{measure_num} token `{active_tok}`: {e}"))
                })?;
                let chord = rn.realize(&current_key).map_err(|e| {
                    IoError::RomanText(format!("m{measure_num} realize `{active_tok}`: {e}"))
                })?;
                raw_entries.push(RawEntry {
                    measure: measure_num,
                    beat_1based: cur_beat,
                    onset_qn,
                    key: current_key,
                    roman: cleaned.to_string(),
                    pivot_from,
                    chord: Some(chord),
                });
            }

            idx += 1;
        }
    }

    if raw_entries.is_empty() {
        return Err(IoError::RomanText("no harmonic measure entries found".into()));
    }

    let bar_qn = meter.bar_quarter_notes();
    let mut spans = Vec::with_capacity(raw_entries.len());
    let mut chord_events: Vec<TimedEvent<Chord>> = Vec::new();

    for i in 0..raw_entries.len() {
        let cur = &raw_entries[i];
        let dur_qn = if i + 1 < raw_entries.len() {
            let next_on = raw_entries[i + 1].onset_qn;
            if next_on > cur.onset_qn {
                next_on - cur.onset_qn
            } else {
                Rational::ONE
            }
        } else {
            // Final chord sustains to end of its measure
            let bar_end = if cur.measure == 0 {
                m0_pickup_qn
            } else {
                m0_pickup_qn + Rational::from_int(cur.measure as i64) * bar_qn
            };
            (bar_end - cur.onset_qn).max(Rational::ONE)
        };

        spans.push(RomanTextSpan {
            measure: cur.measure,
            beat: cur.beat_1based.to_f64(),
            start_qn: cur.onset_qn.to_f64(),
            duration_qn: dur_qn.to_f64(),
            key: cur.key.to_string(),
            roman: cur.roman.clone(),
            pivot_from_roman: cur.pivot_from.clone(),
            chord_symbol: cur.chord.as_ref().map(|c| c.format(SymbolStyle::Ascii)),
        });

        if let Some(ref ch) = cur.chord {
            chord_events.push(TimedEvent::new(cur.onset_qn, dur_qn, ch.clone()));
        }
    }

    Ok(RomanTextScore {
        title,
        composer,
        meter,
        spans,
        timeline: Timeline::from_events(chord_events),
    })
}

/// Export any analyzed `ScoreHarmonyReport` into standard RomanText (`.rntxt`) syntax.
pub fn encode_romantext(report: &ScoreHarmonyReport, title: &str, meter: Meter) -> String {
    let mut out = String::new();
    out.push_str(&format!("Title: {title}\n"));
    out.push_str("Analyst: amadeus\n");
    out.push_str(&format!("Time Signature: {}/{}\n\n", meter.numerator, meter.denominator));

    let key_prefix = match report.key_mode {
        amadeus_core::KeyMode::Minor
        | amadeus_core::KeyMode::HarmonicMinor
        | amadeus_core::KeyMode::MelodicMinor => {
            format!("{}:", report.key_tonic.to_ascii_lowercase())
        }
        _ => format!("{}:", report.key_tonic),
    };

    let bar_beats = meter.bar_quarter_notes().to_f64();
    let beat_unit = 4.0 / meter.denominator as f64;

    let mut by_measure: std::collections::BTreeMap<usize, Vec<(f64, &str)>> =
        std::collections::BTreeMap::new();
    for sp in &report.spans {
        let m = (sp.start_beat / bar_beats).floor() as usize + 1;
        let beat_in_bar = ((sp.start_beat - (m - 1) as f64 * bar_beats) / beat_unit) + 1.0;
        by_measure
            .entry(m)
            .or_default()
            .push((beat_in_bar, sp.roman_numeral.as_str()));
    }

    let mut emitted_key = false;
    for (m, items) in by_measure {
        out.push_str(&format!("m{m}"));
        for (i, (beat, rn)) in items.iter().enumerate() {
            if !emitted_key {
                out.push_str(&format!(" {key_prefix}"));
                emitted_key = true;
            }
            if i > 0 || (*beat - 1.0).abs() > 1e-4 {
                if (beat - beat.round()).abs() < 1e-4 {
                    out.push_str(&format!(" b{}", beat.round() as i64));
                } else {
                    out.push_str(&format!(" b{:.2}", beat));
                }
            }
            out.push_str(&format!(" {rn}"));
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use amadeus_core::analyze_progression_full;

    #[test]
    fn decode_multi_key_pivot_and_classical_romantext() {
        let rntxt = r#"
Title: Pivot Modulation Study
Composer: Classical Corpus
Time Signature: 4/4

m0 b4 C: V
m1 I b3 V65
m2 vi G: ii b3 V7
m3 I b3 N6
m4 Ger+6 b3 V7
m5 I
"#;
        let score = decode_romantext(rntxt).unwrap();
        assert_eq!(score.title, "Pivot Modulation Study");
        assert_eq!(score.composer, "Classical Corpus");
        assert_eq!(score.spans.len(), 10);

        // Verify realized chords across the C major -> G major pivot modulation!
        let syms: Vec<&str> = score
            .spans
            .iter()
            .filter_map(|s| s.chord_symbol.as_deref())
            .collect();
        assert_eq!(syms[0], "G"); // m0 b4 C: V
        assert_eq!(syms[1], "C"); // m1 C: I
        assert_eq!(syms[2], "G7/B"); // m1 b3 C: V65
        assert_eq!(syms[3], "Am"); // m2 pivot vi (C) = ii (G)!
        assert!(score.spans[3].pivot_from_roman.is_some());
        assert_eq!(syms[4], "D7"); // m2 b3 G: V7
        assert_eq!(syms[5], "G"); // m3 G: I
        assert_eq!(syms[6], "Ab/C"); // m3 b3 G: N6!
        assert_eq!(syms[7], "Eb7"); // m4 G: Ger+6 (Eb-G-Bb-C# -> Eb7)
        assert_eq!(syms[8], "D7"); // m4 b3 G: V7
        assert_eq!(syms[9], "G"); // m5 G: I

        // Round-trip export from ScoreHarmonyReport
        let report = analyze_progression_full(&score.timeline, None, None);
        let exported = encode_romantext(&report, "Exported Study", Meter::COMMON);
        assert!(exported.contains("Title: Exported Study"));
        assert!(exported.contains("m1 "));
    }
}
