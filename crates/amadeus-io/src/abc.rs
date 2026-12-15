//! Zero-dependency ABC Notation (2.1) decoder & encoder for `amadeus-io` (WASM-safe).
//!
//! Parses standard ABC headers (`X:`, `T:`, `C:`, `M:`, `L:`, `Q:`, `K:` including modes),
//! pitch accidentals (`^`/`^^`/`_`/`__`/`=`), octaves (`'`/`,`), lengths (`A2`, `A/2`, `A3/2`),
//! barline repeats & voltas (`|:`, `:|`, `::`, `[1`, `[2`), chord symbols (`"Cmaj7"`),
//! simultaneous chords (`[CEG]`), ties (`-`), and general tuplets (`(3ABC`, `(5...`) into
//! both a structural `amadeus_score::Score` (with repeat/volta metadata) and an unrolled
//! performance `Timeline<NoteEvent>`.

use amadeus_core::{Key, KeyMode, Meter, Pitch, Rational, SpelledPitchClass, TimedEvent, Timeline};
use amadeus_score::{
    Barline, ChordSymbolItem, Clef, Measure, MeasureAttributes, Part, Score, ScoreItem, TieKind,
    TupletSpec, Voice,
};
use serde::{Deserialize, Serialize};

use crate::{IoError, NoteEvent};

/// Result of decoding an ABC Notation document.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecodedAbc {
    pub title: String,
    pub composer: Option<String>,
    pub key: Key,
    pub meter: Meter,
    pub bpm: f64,
    pub score: Score,
    pub unrolled_score: Score,
    pub timeline: Timeline<NoteEvent>,
    pub chord_symbols: Vec<(Rational, String)>,
}

fn parse_abc_meter(s: &str) -> Meter {
    let t = s.trim();
    if t == "C" {
        return Meter::COMMON;
    }
    if t == "C|" {
        return Meter::new(2, 2).unwrap_or(Meter::COMMON);
    }
    if let Some((a, b)) = t.split_once('/') {
        if let (Ok(n), Ok(d)) = (a.trim().parse::<u8>(), b.trim().parse::<u8>()) {
            if let Ok(m) = Meter::new(n, d) {
                return m;
            }
        }
    }
    Meter::COMMON
}

fn parse_abc_unit_length(s: &str) -> Rational {
    let t = s.trim();
    if let Some((a, b)) = t.split_once('/') {
        if let (Ok(n), Ok(d)) = (a.trim().parse::<i64>(), b.trim().parse::<i64>()) {
            if n > 0 && d > 0 {
                // Convert whole-note fraction (e.g. 1/8) to quarter-note beats (4 * n / d)
                return Rational::new(4 * n, d).unwrap_or(Rational::EIGHTH);
            }
        }
    }
    Rational::EIGHTH
}

fn parse_abc_tempo(s: &str) -> f64 {
    let t = s.trim();
    if let Some((_, rhs)) = t.split_once('=') {
        if let Ok(v) = rhs.trim().parse::<f64>() {
            if v.is_finite() && (20.0..=400.0).contains(&v) {
                return v;
            }
        }
    }
    if let Ok(v) = t.parse::<f64>() {
        if v.is_finite() && (20.0..=400.0).contains(&v) {
            return v;
        }
    }
    120.0
}

fn parse_abc_key(s: &str) -> Key {
    let tok = s.split_whitespace().next().unwrap_or("C").trim();
    if tok.is_empty() {
        return Key::major(SpelledPitchClass::C);
    }
    let bytes = tok.as_bytes();
    let letter = (bytes[0] as char).to_ascii_uppercase();
    let mut idx = 1usize;
    let mut tonic_str = String::new();
    tonic_str.push(letter);
    if idx < bytes.len() && (bytes[idx] == b'#' || bytes[idx] == b'b') {
        tonic_str.push(bytes[idx] as char);
        idx += 1;
    }
    let mode_s = tok[idx..].trim().to_ascii_lowercase();
    let mode = if mode_s.starts_with("dor") {
        KeyMode::Dorian
    } else if mode_s.starts_with("mix") {
        KeyMode::Mixolydian
    } else if mode_s.starts_with("lyd") {
        KeyMode::Lydian
    } else if mode_s.starts_with("phr") {
        KeyMode::Phrygian
    } else if mode_s.starts_with("loc") {
        KeyMode::Locrian
    } else if mode_s == "m" || mode_s.starts_with("min") || mode_s.starts_with("aeo") {
        KeyMode::Minor
    } else {
        KeyMode::Major
    };
    let tonic: SpelledPitchClass = tonic_str.parse().unwrap_or(SpelledPitchClass::C);
    Key::new(tonic, mode)
}

fn key_signature_alters(fifths: i16) -> [i16; 7] {
    // Steps: C=0, D=1, E=2, F=3, G=4, A=5, B=6
    const SHARP_ORDER: [usize; 7] = [3, 0, 4, 1, 5, 2, 6]; // F C G D A E B
    const FLAT_ORDER: [usize; 7] = [6, 2, 5, 1, 4, 0, 3]; // B E A D G C F
    let mut alts = [0i16; 7];
    if fifths > 0 {
        for &st in SHARP_ORDER.iter().take((fifths as usize).min(7)) {
            alts[st] = 1;
        }
    } else if fifths < 0 {
        for &st in FLAT_ORDER.iter().take(((-fifths) as usize).min(7)) {
            alts[st] = -1;
        }
    }
    alts
}

fn parse_abc_duration_suffix(bytes: &[u8], i: &mut usize, unit_qn: Rational) -> Rational {
    let mut num: i64 = 1;
    let mut den: i64 = 1;
    let num_start = *i;
    while *i < bytes.len() && bytes[*i].is_ascii_digit() {
        *i += 1;
    }
    if *i > num_start {
        if let Ok(n) = std::str::from_utf8(&bytes[num_start..*i])
            .unwrap_or("1")
            .parse::<i64>()
        {
            if n > 0 {
                num = n.min(64);
            }
        }
    }
    if *i < bytes.len() && bytes[*i] == b'/' {
        let mut slash_count = 0u32;
        while *i < bytes.len() && bytes[*i] == b'/' {
            slash_count += 1;
            *i += 1;
        }
        let den_start = *i;
        while *i < bytes.len() && bytes[*i].is_ascii_digit() {
            *i += 1;
        }
        if *i > den_start {
            if let Ok(d) = std::str::from_utf8(&bytes[den_start..*i])
                .unwrap_or("2")
                .parse::<i64>()
            {
                if d > 0 {
                    den = d.min(64);
                }
            }
        } else {
            den = 1i64 << slash_count.min(4);
        }
    }
    unit_qn * Rational::new(num, den).unwrap_or(Rational::ONE)
}

fn parse_abc_pitch(
    bytes: &[u8],
    i: &mut usize,
    key_alters: &[i16; 7],
    bar_alters: &mut [Option<i16>; 7],
) -> Option<Pitch> {
    let mut explicit_alter: Option<i16> = None;
    let mut acc_sum: i16 = 0;
    let mut saw_acc = false;
    while *i < bytes.len() {
        match bytes[*i] {
            b'^' => {
                acc_sum = (acc_sum + 1).min(2);
                saw_acc = true;
                *i += 1;
            }
            b'_' => {
                acc_sum = (acc_sum - 1).max(-2);
                saw_acc = true;
                *i += 1;
            }
            b'=' => {
                acc_sum = 0;
                saw_acc = true;
                *i += 1;
            }
            _ => break,
        }
    }
    if saw_acc {
        explicit_alter = Some(acc_sum);
    }
    if *i >= bytes.len() {
        return None;
    }
    let ch = bytes[*i] as char;
    let step: u8 = match ch.to_ascii_uppercase() {
        'C' => 0,
        'D' => 1,
        'E' => 2,
        'F' => 3,
        'G' => 4,
        'A' => 5,
        'B' => 6,
        _ => return None,
    };
    *i += 1;
    let mut octave: i16 = if ch.is_ascii_lowercase() { 5 } else { 4 };
    while *i < bytes.len() {
        match bytes[*i] {
            b'\'' => {
                octave = (octave + 1).min(8);
                *i += 1;
            }
            b',' => {
                octave = (octave - 1).max(0);
                *i += 1;
            }
            _ => break,
        }
    }
    let alter = if let Some(a) = explicit_alter {
        bar_alters[step as usize] = Some(a);
        a
    } else if let Some(a) = bar_alters[step as usize] {
        a
    } else {
        key_alters[step as usize]
    };
    let spc = SpelledPitchClass::from_step_alter(step, alter).ok()?;
    Some(spc.in_octave(octave))
}

/// Decode an ABC Notation 2.1 string into a `DecodedAbc` containing both structural and unrolled `Score`s.
pub fn decode_abc(text: &str) -> Result<DecodedAbc, IoError> {
    let mut title = String::from("Untitled ABC Tune");
    let mut composer: Option<String> = None;
    let mut meter = Meter::COMMON;
    let mut unit_qn: Option<Rational> = None;
    let mut bpm = 120.0_f64;
    let mut key = Key::major(SpelledPitchClass::C);
    let mut body = String::new();

    for raw_line in text.lines() {
        let line = raw_line.split('%').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.len() >= 2 && line.as_bytes()[0].is_ascii_alphabetic() && line.as_bytes()[1] == b':' {
            let field = line.as_bytes()[0] as char;
            let val = line[2..].trim();
            match field {
                'T' => {
                    if title == "Untitled ABC Tune" && !val.is_empty() {
                        title = val.to_string();
                    }
                }
                'C' => {
                    if !val.is_empty() {
                        composer = Some(val.to_string());
                    }
                }
                'M' => meter = parse_abc_meter(val),
                'L' => unit_qn = Some(parse_abc_unit_length(val)),
                'Q' => bpm = parse_abc_tempo(val),
                'K' => key = parse_abc_key(val),
                _ => {}
            }
        } else {
            body.push_str(line);
            body.push(' ');
        }
    }

    if body.trim().is_empty() {
        return Err(IoError::MusicXml("ABC document has no musical body".into()));
    }

    let eff_unit = unit_qn.unwrap_or_else(|| {
        if meter.bar_quarter_notes() < Rational::from_int(3) {
            Rational::SIXTEENTH
        } else {
            Rational::EIGHTH
        }
    });
    let key_fifths = key.signature_fifths();
    let key_alters = key_signature_alters(key_fifths);

    let mut measures: Vec<Measure> = Vec::new();
    let mut cur_items: Vec<ScoreItem> = Vec::new();
    let mut cur_chords: Vec<ChordSymbolItem> = Vec::new();
    let mut cur_repeat_start = false;
    let mut cur_volta: Option<u8> = None;
    let mut bar_cursor = Rational::ZERO;
    let mut bar_alters = [None; 7];
    let mut prev_tied = false;
    let mut tuplet_rem: usize = 0;
    let mut active_tuplet: Option<TupletSpec> = None;

    let flush_measure = |measures: &mut Vec<Measure>,
                         cur_items: &mut Vec<ScoreItem>,
                         cur_chords: &mut Vec<ChordSymbolItem>,
                         cur_repeat_start: &mut bool,
                         cur_volta: &mut Option<u8>,
                         bar_cursor: &mut Rational,
                         bar_alters: &mut [Option<i16>; 7],
                         barline: Barline| {
        if cur_items.is_empty() && cur_chords.is_empty() {
            return;
        }
        let num = (measures.len() + 1) as u32;
        let attrs = if num == 1 {
            Some(MeasureAttributes {
                key_fifths: Some(key_fifths),
                meter: Some(meter),
                tempo_bpm: Some(bpm),
                divisions: Some(24),
                clef: Some(Clef::Treble),
            })
        } else {
            None
        };
        measures.push(Measure {
            number: num,
            attributes: attrs,
            voices: vec![Voice {
                id: "1".into(),
                items: std::mem::take(cur_items),
            }],
            barline,
            repeat_start: *cur_repeat_start,
            volta: *cur_volta,
            navigation: Vec::new(),
            chord_symbols: std::mem::take(cur_chords),
            hairpins: Vec::new(),
        });
        *cur_repeat_start = false;
        *cur_volta = None;
        *bar_cursor = Rational::ZERO;
        *bar_alters = [None; 7];
    };

    let bytes = body.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // Quoted chord symbol `"Cmaj7"`
        if b == b'"' {
            i += 1;
            let start = i;
            while i < bytes.len() && bytes[i] != b'"' {
                i += 1;
            }
            let sym = std::str::from_utf8(&bytes[start..i]).unwrap_or("").trim();
            if !sym.is_empty() {
                cur_chords.push(ChordSymbolItem {
                    offset_qn: bar_cursor,
                    symbol: sym.to_string(),
                });
            }
            if i < bytes.len() {
                i += 1;
            }
            continue;
        }
        // Barlines, repeats, and voltas (`|:`, `:|`, `::`, `|1`, `|2`, `[1`, `[2`, `|]`, `||`, `|`)
        if b == b':' && i + 1 < bytes.len() && (bytes[i + 1] == b'|' || bytes[i + 1] == b':') {
            let is_double = bytes[i + 1] == b':';
            flush_measure(
                &mut measures,
                &mut cur_items,
                &mut cur_chords,
                &mut cur_repeat_start,
                &mut cur_volta,
                &mut bar_cursor,
                &mut bar_alters,
                Barline::RepeatEnd,
            );
            i += 2;
            if is_double {
                cur_repeat_start = true;
            } else if i < bytes.len() && bytes[i] == b':' {
                cur_repeat_start = true;
                i += 1;
            }
            continue;
        }
        if b == b'|' {
            i += 1;
            if i < bytes.len() && bytes[i] == b':' {
                flush_measure(
                    &mut measures,
                    &mut cur_items,
                    &mut cur_chords,
                    &mut cur_repeat_start,
                    &mut cur_volta,
                    &mut bar_cursor,
                    &mut bar_alters,
                    Barline::Regular,
                );
                cur_repeat_start = true;
                i += 1;
            } else if i < bytes.len() && bytes[i] == b']' {
                flush_measure(
                    &mut measures,
                    &mut cur_items,
                    &mut cur_chords,
                    &mut cur_repeat_start,
                    &mut cur_volta,
                    &mut bar_cursor,
                    &mut bar_alters,
                    Barline::Final,
                );
                i += 1;
            } else if i < bytes.len() && bytes[i] == b'|' {
                flush_measure(
                    &mut measures,
                    &mut cur_items,
                    &mut cur_chords,
                    &mut cur_repeat_start,
                    &mut cur_volta,
                    &mut bar_cursor,
                    &mut bar_alters,
                    Barline::Double,
                );
                i += 1;
            } else {
                flush_measure(
                    &mut measures,
                    &mut cur_items,
                    &mut cur_chords,
                    &mut cur_repeat_start,
                    &mut cur_volta,
                    &mut bar_cursor,
                    &mut bar_alters,
                    Barline::Regular,
                );
            }
            if i < bytes.len() && bytes[i].is_ascii_digit() {
                cur_volta = Some(bytes[i] - b'0');
                i += 1;
            }
            continue;
        }
        // Volta bracket `[1`, `[2` OR simultaneous chord `[CEG]`
        if b == b'[' {
            if i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
                cur_volta = Some(bytes[i + 1] - b'0');
                i += 2;
                continue;
            }
            // Simultaneous chord `[CEG]2`
            i += 1;
            let mut pitches = Vec::new();
            while i < bytes.len() && bytes[i] != b']' {
                if bytes[i].is_ascii_whitespace() {
                    i += 1;
                    continue;
                }
                if let Some(p) = parse_abc_pitch(bytes, &mut i, &key_alters, &mut bar_alters) {
                    pitches.push(p);
                } else {
                    i += 1;
                }
            }
            if i < bytes.len() && bytes[i] == b']' {
                i += 1;
            }
            let mut dur = parse_abc_duration_suffix(bytes, &mut i, eff_unit);
            let tup = if tuplet_rem > 0 {
                tuplet_rem -= 1;
                if let Some(t) = active_tuplet {
                    dur = dur * t.duration_factor();
                    Some(t)
                } else {
                    None
                }
            } else {
                None
            };
            if !pitches.is_empty() {
                let ties = vec![None; pitches.len()];
                cur_items.push(ScoreItem::Chord {
                    pitches,
                    duration: dur,
                    velocity: 88,
                    ties,
                    dynamic: None,
                    articulations: Vec::new(),
                    tuplet: tup,
                    slur: None,
                    lyric: None,
                });
                bar_cursor = bar_cursor + dur;
            }
            continue;
        }
        // Tuplet `(3`, `(5`, `(7`
        if b == b'(' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
            let actual = (bytes[i + 1] - b'0').clamp(2, 9);
            let normal = match actual {
                2 => 3,
                3 => 2,
                4 => 3,
                5..=7 => 4,
                _ => 2,
            };
            active_tuplet = Some(TupletSpec { actual, normal });
            tuplet_rem = actual as usize;
            i += 2;
            continue;
        }
        // Rest `z` / `Z`
        if b == b'z' || b == b'Z' {
            i += 1;
            let dur = if b == b'Z' {
                meter.bar_quarter_notes()
            } else {
                parse_abc_duration_suffix(bytes, &mut i, eff_unit)
            };
            cur_items.push(ScoreItem::Rest { duration: dur });
            bar_cursor = bar_cursor + dur;
            prev_tied = false;
            continue;
        }
        // Pitch note
        let save_i = i;
        if let Some(pitch) = parse_abc_pitch(bytes, &mut i, &key_alters, &mut bar_alters) {
            let mut dur = parse_abc_duration_suffix(bytes, &mut i, eff_unit);
            let tup = if tuplet_rem > 0 {
                tuplet_rem -= 1;
                if let Some(t) = active_tuplet {
                    dur = dur * t.duration_factor();
                    Some(t)
                } else {
                    None
                }
            } else {
                None
            };
            let tie_out = if i < bytes.len() && bytes[i] == b'-' {
                i += 1;
                true
            } else {
                false
            };
            let tie = match (prev_tied, tie_out) {
                (false, true) => Some(TieKind::Start),
                (true, true) => Some(TieKind::Continue),
                (true, false) => Some(TieKind::Stop),
                (false, false) => None,
            };
            prev_tied = tie_out;
            cur_items.push(ScoreItem::Note {
                pitch,
                duration: dur,
                velocity: 88,
                tie,
                dynamic: None,
                articulations: Vec::new(),
                tuplet: tup,
                slur: None,
                lyric: None,
            });
            bar_cursor = bar_cursor + dur;
            continue;
        }
        // Unrecognized decoration/symbol — advance safely without stalling
        i = save_i + 1;
    }

    flush_measure(
        &mut measures,
        &mut cur_items,
        &mut cur_chords,
        &mut cur_repeat_start,
        &mut cur_volta,
        &mut bar_cursor,
        &mut bar_alters,
        Barline::Final,
    );

    if measures.is_empty() {
        return Err(IoError::MusicXml("no notes decoded from ABC notation".into()));
    }

    let score = Score {
        title: title.clone(),
        composer: composer.clone(),
        parts: vec![Part {
            id: "P1".into(),
            name: "Lead".into(),
            instrument: None,
            measures,
        }],
    };
    let unrolled_score = score.unroll_repeats();
    let score_tl = unrolled_score.to_timeline();
    let note_events: Vec<TimedEvent<NoteEvent>> = score_tl
        .events()
        .iter()
        .map(|ev| TimedEvent::new(ev.onset, ev.duration, NoteEvent::new(ev.value.pitch, ev.value.velocity)))
        .collect();

    // Collect unrolled chord symbols with exact timeline beat offsets
    let mut chord_symbols = Vec::new();
    if let Some(p0) = unrolled_score.parts.first() {
        let mut meas_onset = Rational::ZERO;
        let bar_qn = meter.bar_quarter_notes();
        for m in &p0.measures {
            for cs in &m.chord_symbols {
                chord_symbols.push((meas_onset + cs.offset_qn, cs.symbol.clone()));
            }
            meas_onset = meas_onset + bar_qn;
        }
    }

    Ok(DecodedAbc {
        title,
        composer,
        key,
        meter,
        bpm,
        score,
        unrolled_score,
        timeline: Timeline::from_events(note_events),
        chord_symbols,
    })
}

fn pitch_to_abc(p: Pitch) -> String {
    let mut s = String::new();
    match p.alter() {
        2 => s.push_str("^^"),
        1 => s.push('^'),
        -1 => s.push('_'),
        -2 => s.push_str("__"),
        _ => {}
    }
    const LETTERS: [char; 7] = ['C', 'D', 'E', 'F', 'G', 'A', 'B'];
    let base = LETTERS[(p.step() as usize).min(6)];
    let oct = p.octave();
    if oct >= 5 {
        s.push(base.to_ascii_lowercase());
        for _ in 5..oct {
            s.push('\'');
        }
    } else {
        s.push(base);
        for _ in oct..4 {
            s.push(',');
        }
    }
    s
}

fn dur_to_abc_suffix(dur_qn: Rational) -> String {
    // Unit L:1/8 => 1 unit = 1/2 quarter note -> mult = dur_qn * 2
    let mult = dur_qn * Rational::from_int(2);
    if mult == Rational::ONE {
        String::new()
    } else if mult.den() == 1 {
        format!("{}", mult.num())
    } else if mult.num() == 1 {
        format!("/{}", mult.den())
    } else {
        format!("{}/{}", mult.num(), mult.den())
    }
}

/// Encode an `amadeus_score::Score` (part 0, voice 0) into standard ABC Notation 2.1.
pub fn encode_abc(score: &Score) -> String {
    let mut out = String::new();
    out.push_str("X:1\n");
    out.push_str(&format!("T:{}\n", score.title));
    if let Some(ref c) = score.composer {
        out.push_str(&format!("C:{c}\n"));
    }
    let attrs = score
        .parts
        .first()
        .and_then(|p| p.measures.first())
        .and_then(|m| m.attributes.as_ref());
    let meter = attrs.and_then(|a| a.meter).unwrap_or(Meter::COMMON);
    let bpm = attrs.and_then(|a| a.tempo_bpm).unwrap_or(120.0);
    let key_fifths = attrs.and_then(|a| a.key_fifths).unwrap_or(0);
    let key = Key::major(SpelledPitchClass::from_fifths(key_fifths));

    out.push_str(&format!("M:{}/{}\n", meter.numerator, meter.denominator));
    out.push_str("L:1/8\n");
    out.push_str(&format!("Q:1/4={}\n", bpm.round() as u32));
    out.push_str(&format!("K:{}\n", key.tonic));

    if let Some(part) = score.parts.first() {
        for m in &part.measures {
            if m.repeat_start {
                out.push_str("|: ");
            }
            if let Some(v) = m.volta {
                out.push_str(&format!("[{v} "));
            }
            for cs in &m.chord_symbols {
                out.push_str(&format!("\"{}\" ", cs.symbol));
            }
            if let Some(voice) = m.voices.first() {
                for item in &voice.items {
                    match item {
                        ScoreItem::Rest { duration } => {
                            out.push_str(&format!("z{} ", dur_to_abc_suffix(*duration)));
                        }
                        ScoreItem::Note {
                            pitch,
                            duration,
                            tie,
                            ..
                        } => {
                            let tie_s = match tie {
                                Some(TieKind::Start) | Some(TieKind::Continue) => "-",
                                _ => "",
                            };
                            out.push_str(&format!(
                                "{}{}{} ",
                                pitch_to_abc(*pitch),
                                dur_to_abc_suffix(*duration),
                                tie_s
                            ));
                        }
                        ScoreItem::Chord {
                            pitches, duration, ..
                        } => {
                            out.push('[');
                            for &p in pitches {
                                out.push_str(&pitch_to_abc(p));
                            }
                            out.push_str(&format!("]{} ", dur_to_abc_suffix(*duration)));
                        }
                    }
                }
            }
            match m.barline {
                Barline::RepeatEnd => out.push_str(":| "),
                Barline::Final => out.push_str("|]\n"),
                Barline::Double => out.push_str("|| "),
                _ => out.push_str("| "),
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abc_decodes_repeats_voltas_chords_tuplets_and_unrolls_cleanly() {
        let abc = "\
X:1
T:Jazz Etude in D Dorian
C:Amadeus Test
M:4/4
L:1/4
Q:1/4=132
K:Ddor
|: \"Dm7\" D F A c | [1 \"G7\" (3BAG F E :| [2 \"Cmaj7\" [CEG]2 c2 |]
";
        let dec = decode_abc(abc).unwrap();
        assert_eq!(dec.title, "Jazz Etude in D Dorian");
        assert_eq!(dec.score.parts[0].measures.len(), 3);
        // Unrolled: Bar 1 (Dm7) -> Bar 2 ([1 G7) -> Bar 1 (Dm7) -> Bar 3 ([2 Cmaj7) = 4 measures!
        assert_eq!(dec.unrolled_score.parts[0].measures.len(), 4);
        assert_eq!(dec.chord_symbols.len(), 4);
        assert_eq!(dec.chord_symbols[0].1, "Dm7");
        assert_eq!(dec.chord_symbols[1].1, "G7");
        assert_eq!(dec.chord_symbols[2].1, "Dm7");
        assert_eq!(dec.chord_symbols[3].1, "Cmaj7");
        assert!(dec.timeline.len() >= 14);

        // Round-trip encode -> decode
        let re_abc = encode_abc(&dec.unrolled_score);
        let re_dec = decode_abc(&re_abc).unwrap();
        assert_eq!(re_dec.unrolled_score.parts[0].measures.len(), 4);
    }
}
