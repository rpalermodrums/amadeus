//! Humdrum `**kern` multi-spine score decoder and encoder preserving exact enharmonic pitch spelling.
//!
//! Unlocks the 100,000+ works in KernScores / Bach Chorales / Josquin Research Project natively
//! in pure Rust and WebAssembly.

use std::collections::HashMap;

use amadeus_core::{Meter, Pitch, Rational, SpelledPitchClass, TimedEvent, Timeline};
use amadeus_score::{
    Barline, Clef, Measure, MeasureAttributes, Part, Score, ScoreItem, TieKind, Voice,
};
use serde::{Deserialize, Serialize};

use crate::{IoError, NoteEvent};

/// Decoded Humdrum `**kern` score with metadata and exact enharmonic `Timeline<NoteEvent>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecodedKern {
    pub title: String,
    pub composer: String,
    pub bpm: f64,
    pub meter: Meter,
    pub key_fifths: i16,
    pub num_spines: usize,
    pub timeline: Timeline<NoteEvent>,
}

/// Convert an `amadeus` `Pitch` into exact Humdrum `**kern` pitch notation (`C4` -> `"c"`,
/// `C3` -> `"C"`, `C2` -> `"CC"`, `C5` -> `"cc"`, `F#4` -> `"f#"`, `Gb4` -> `"g-"`).
pub fn pitch_to_kern(p: Pitch) -> String {
    let oct = p.octave();
    let letter = p.letter();
    let mut s = if oct >= 4 {
        let count = (oct - 3).clamp(1, 6) as usize;
        letter.to_ascii_lowercase().to_string().repeat(count)
    } else {
        let count = (4 - oct).clamp(1, 6) as usize;
        letter.to_ascii_uppercase().to_string().repeat(count)
    };
    let alt = p.alter();
    if alt > 0 {
        s.push_str(&"#".repeat(alt as usize));
    } else if alt < 0 {
        s.push_str(&"-".repeat((-alt) as usize));
    }
    s
}

/// Parsed Humdrum `**kern` subtoken (`duration_qn`, `pitch`, `tie_start`, `tie_cont_or_end`).
type ParsedKernSubtoken = (Rational, Option<Pitch>, bool, bool);

/// Parse a single Humdrum `**kern` subtoken into `(duration_qn, Option<Pitch>, tie_flags)`.
/// Returns `Ok(None)` for grace notes (`q`/`Q`) or non-rhythmic tokens.
fn parse_kern_subtoken(tok: &str) -> Result<Option<ParsedKernSubtoken>, IoError> {
    if tok.is_empty() || tok == "." {
        return Ok(None);
    }
    // Skip grace notes cleanly
    if tok.contains('q') || tok.contains('Q') {
        return Ok(None);
    }

    let tie_start = tok.contains('[');
    let tie_cont_or_end = tok.contains('_') || tok.contains(']');

    // Extract leading/embedded reciprocal duration digits and dots
    let bytes = tok.as_bytes();
    let mut i = 0;
    while i < bytes.len() && !bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i >= bytes.len() {
        return Ok(None);
    }
    let dur_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    let recip: i64 = tok[dur_start..i]
        .parse()
        .map_err(|_| IoError::Kern(format!("invalid duration in `{tok}`")))?;
    let mut dots = 0u32;
    while i < bytes.len() && bytes[i] == b'.' {
        dots += 1;
        i += 1;
    }

    let base_qn = if recip == 0 {
        Rational::from_int(8) // breve
    } else {
        Rational::new(4, recip).map_err(|e| IoError::Kern(e.to_string()))?
    };
    let dur_qn = if dots == 0 {
        base_qn
    } else {
        let pow2 = 1_i64 << dots.min(4);
        let factor = Rational::new(2 * pow2 - 1, pow2).unwrap_or(Rational::ONE);
        base_qn * factor
    };

    // Rest?
    if tok[i..].contains('r') {
        return Ok(Some((dur_qn, None, false, false)));
    }

    // Parse pitch letters (run of identical A-G or a-g) + accidentals (#, -, n)
    let rem = &tok[i..];
    let mut letter_char: Option<char> = None;
    let mut letter_count: i16 = 0;
    let mut alter: i16 = 0;
    for ch in rem.chars() {
        if let Some(lc) = letter_char {
            if ch == lc {
                letter_count = letter_count.saturating_add(1).min(8);
            } else if ch == '#' {
                alter = alter.saturating_add(1).min(4);
            } else if ch == '-' {
                alter = alter.saturating_sub(1).max(-4);
            } else if ch == 'n' {
                alter = 0;
            }
        } else if matches!(ch, 'a'..='g' | 'A'..='G') {
            letter_char = Some(ch);
            letter_count = 1;
        }
    }

    let Some(lc) = letter_char else {
        return Ok(Some((dur_qn, None, false, false)));
    };
    let step: u8 = match lc.to_ascii_uppercase() {
        'C' => 0,
        'D' => 1,
        'E' => 2,
        'F' => 3,
        'G' => 4,
        'A' => 5,
        'B' => 6,
        _ => unreachable!(),
    };
    let octave = if lc.is_ascii_lowercase() {
        3 + letter_count
    } else {
        4 - letter_count
    };
    let pitch = Pitch::from_step_alter_octave(step, alter, octave)
        .map_err(|e| IoError::Kern(format!("pitch `{tok}`: {e}")))?;

    Ok(Some((dur_qn, Some(pitch), tie_start, tie_cont_or_end)))
}

fn parse_kern_keysig(tok: &str) -> Option<i16> {
    let inner = tok.strip_prefix("*k[")?.strip_suffix(']')?;
    if inner.is_empty() {
        return Some(0);
    }
    let sharps = inner.matches('#').count() as i16;
    let flats = inner.matches('-').count() as i16;
    if sharps > 0 {
        Some(sharps)
    } else if flats > 0 {
        Some(-flats)
    } else {
        Some(0)
    }
}

/// Decode a Humdrum `**kern` file (single- or multi-spine) into a `DecodedKern`.
pub fn decode_kern(text: &str) -> Result<DecodedKern, IoError> {
    let mut title = String::from("Untitled Kern");
    let mut composer = String::new();
    let mut bpm = 120.0_f64;
    let mut meter = Meter::COMMON;
    let mut key_fifths: i16 = 0;

    #[derive(Clone)]
    struct SpineState {
        is_kern: bool,
        voice_id: usize,
        cursor: Rational,
        /// Active tied note start/accumulated duration keyed by exact `Pitch`
        open_ties: HashMap<Pitch, (Rational, Rational)>,
    }

    let mut spines: Vec<SpineState> = Vec::new();
    let mut max_kern_spines = 0usize;
    let mut next_voice_id = 0usize;
    let mut events: Vec<TimedEvent<NoteEvent>> = Vec::new();

    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            continue;
        }
        // Global / reference comments
        if let Some(rest) = line.strip_prefix("!!!OTL:") {
            title = rest.trim().to_string();
            continue;
        }
        if let Some(rest) = line.strip_prefix("!!!COM:") {
            composer = rest.trim().to_string();
            continue;
        }
        if line.starts_with('!') {
            continue;
        }

        let cols: Vec<&str> = line.split('\t').collect();

        // Exclusive interpretation header (`**kern`, `**text`, ...)
        if cols.iter().any(|c| c.starts_with("**")) {
            spines.clear();
            for col in &cols {
                let is_kern = *col == "**kern";
                let vid = if is_kern {
                    let v = next_voice_id;
                    next_voice_id += 1;
                    v
                } else {
                    0
                };
                spines.push(SpineState {
                    is_kern,
                    voice_id: vid,
                    cursor: Rational::ZERO,
                    open_ties: HashMap::new(),
                });
            }
            let kcount = spines.iter().filter(|s| s.is_kern).count();
            max_kern_spines = max_kern_spines.max(kcount);
            continue;
        }

        // Barlines (`=1`, `==`, etc.): sync all active spine cursors to max cursor
        if cols[0].starts_with('=') {
            if let Some(max_c) = spines.iter().filter(|s| s.is_kern).map(|s| s.cursor).max() {
                for sp in &mut spines {
                    if sp.is_kern && sp.cursor < max_c {
                        sp.cursor = max_c;
                    }
                }
            }
            continue;
        }

        // Tandem interpretations & spine path manipulators (`*...`)
        if cols[0].starts_with('*') {
            for col in &cols {
                if let Some(kf) = parse_kern_keysig(col) {
                    key_fifths = kf;
                } else if let Some(mm_str) = col.strip_prefix("*MM") {
                    if let Ok(t) = mm_str.trim().parse::<f64>() {
                        if t > 15.0 && t < 400.0 {
                            bpm = t;
                        }
                    }
                } else if let Some(m_str) = col.strip_prefix("*M") {
                    if let Some((n_s, d_s)) = m_str.split_once('/') {
                        let d_digits: String = d_s.chars().take_while(|c| c.is_ascii_digit()).collect();
                        if let (Ok(n), Ok(d)) = (n_s.parse::<u8>(), d_digits.parse::<u8>()) {
                            if let Ok(m) = Meter::new(n, d) {
                                meter = m;
                            }
                        }
                    }
                }
            }

            // Handle spine split (`*^`), join (`*v`), and termination (`*-`)
            if cols.iter().any(|c| *c == "*^" || *c == "*v" || *c == "*-") {
                let mut next_spines: Vec<SpineState> = Vec::with_capacity(spines.len() + 2);
                let mut i = 0;
                while i < spines.len() && i < cols.len() {
                    match cols[i] {
                        "*-" => {
                            // Flush any open ties on terminating spine
                            let vid = spines[i].voice_id;
                            for (pitch, (onset, dur)) in spines[i].open_ties.drain() {
                                events.push(TimedEvent::new(
                                    onset,
                                    dur,
                                    NoteEvent::new(pitch, 86).with_voice(vid),
                                ));
                            }
                            i += 1;
                        }
                        "*^" => {
                            let orig = spines[i].clone();
                            let mut split = orig.clone();
                            split.open_ties.clear();
                            if split.is_kern {
                                split.voice_id = next_voice_id;
                                next_voice_id += 1;
                            }
                            next_spines.push(orig);
                            next_spines.push(split);
                            i += 1;
                        }
                        "*v" => {
                            let mut merged = spines[i].clone();
                            let mut j = i + 1;
                            while j < spines.len() && j < cols.len() && cols[j] == "*v" {
                                merged.cursor = merged.cursor.max(spines[j].cursor);
                                let vid = spines[j].voice_id;
                                for (pitch, (onset, dur)) in spines[j].open_ties.drain() {
                                    events.push(TimedEvent::new(
                                        onset,
                                        dur,
                                        NoteEvent::new(pitch, 86).with_voice(vid),
                                    ));
                                }
                                j += 1;
                            }
                            next_spines.push(merged);
                            i = j;
                        }
                        _ => {
                            next_spines.push(spines[i].clone());
                            i += 1;
                        }
                    }
                }
                spines = next_spines;
                let kcount = spines.iter().filter(|s| s.is_kern).count();
                max_kern_spines = max_kern_spines.max(kcount);
            }
            continue;
        }

        // Data record
        for (si, col) in cols.iter().enumerate() {
            if si >= spines.len() || !spines[si].is_kern {
                continue;
            }
            let cell = col.trim();
            if cell.is_empty() || cell == "." {
                continue;
            }
            let onset = spines[si].cursor;
            let mut step_dur: Option<Rational> = None;

            for subtok in cell.split_whitespace() {
                if let Some((dur, maybe_pitch, tie_start, tie_cont_or_end)) = parse_kern_subtoken(subtok)? {
                    step_dur = Some(match step_dur {
                        Some(prev) => prev.min(dur),
                        None => dur,
                    });
                    if let Some(pitch) = maybe_pitch {
                        if tie_start {
                            spines[si].open_ties.insert(pitch, (onset, dur));
                        } else if tie_cont_or_end {
                            let is_end = subtok.contains(']');
                            if let Some((t_on, t_dur)) = spines[si].open_ties.remove(&pitch) {
                                let combined = t_dur + dur;
                                if is_end {
                                    events.push(TimedEvent::new(
                                        t_on,
                                        combined,
                                        NoteEvent::new(pitch, 86).with_voice(spines[si].voice_id),
                                    ));
                                } else {
                                    spines[si].open_ties.insert(pitch, (t_on, combined));
                                }
                            } else {
                                events.push(TimedEvent::new(
                                    onset,
                                    dur,
                                    NoteEvent::new(pitch, 86).with_voice(spines[si].voice_id),
                                ));
                            }
                        } else {
                            events.push(TimedEvent::new(
                                onset,
                                dur,
                                NoteEvent::new(pitch, 86).with_voice(spines[si].voice_id),
                            ));
                        }
                    }
                }
            }
            if let Some(d) = step_dur {
                spines[si].cursor = onset + d;
            }
        }
    }

    // Flush any unterminated ties cleanly
    for sp in &mut spines {
        for (pitch, (onset, dur)) in sp.open_ties.drain() {
            events.push(TimedEvent::new(
                onset,
                dur,
                NoteEvent::new(pitch, 86).with_voice(sp.voice_id),
            ));
        }
    }

    if events.is_empty() {
        return Err(IoError::Kern("no pitched notes found in **kern input".into()));
    }

    Ok(DecodedKern {
        title,
        composer,
        bpm,
        meter,
        key_fifths,
        num_spines: max_kern_spines.max(1),
        timeline: Timeline::from_events(events),
    })
}

fn duration_to_kern(dur_qn: Rational) -> String {
    // Check common exact reciprocal durations & single-dotted equivalents
    let table: &[(Rational, &str)] = &[
        (Rational::from_int(8), "0"),
        (Rational::from_int(6), "1."),
        (Rational::from_int(4), "1"),
        (Rational::from_int(3), "2."),
        (Rational::from_int(2), "2"),
        (Rational::new(3, 2).unwrap(), "4."),
        (Rational::ONE, "4"),
        (Rational::new(3, 4).unwrap(), "8."),
        (Rational::EIGHTH, "8"),
        (Rational::TRIPLET_EIGHTH, "12"),
        (Rational::new(3, 8).unwrap(), "16."),
        (Rational::SIXTEENTH, "16"),
        (Rational::new(1, 8).unwrap(), "32"),
    ];
    for &(r, tok) in table {
        if dur_qn == r {
            return tok.to_string();
        }
    }
    // General reciprocal fallback: 4 / dur_qn
    let qn_f = dur_qn.to_f64().max(0.125);
    let recip = (4.0 / qn_f).round().max(1.0) as i64;
    recip.to_string()
}

fn key_fifths_to_kern(key_fifths: i16) -> String {
    let mut inner = String::new();
    if key_fifths > 0 {
        for i in 0..key_fifths.min(7) {
            let spc = SpelledPitchClass::from_fifths(6 + i);
            inner.push(spc.letter().to_ascii_lowercase());
            inner.push('#');
        }
    } else if key_fifths < 0 {
        for i in 0..(-key_fifths).min(7) {
            let spc = SpelledPitchClass::from_fifths(-2 - i);
            inner.push(spc.letter().to_ascii_lowercase());
            inner.push('-');
        }
    }
    format!("*k[{inner}]")
}

/// Encode a `Timeline<NoteEvent>` into valid Humdrum `**kern` preserving exact enharmonic spellings.
pub fn encode_kern(timeline: &Timeline<NoteEvent>, meter: Meter, key_fifths: i16) -> String {
    let mut out = String::new();
    out.push_str("**kern\n");
    out.push_str(&format!("{}\n", key_fifths_to_kern(key_fifths)));
    out.push_str(&format!("*M{}/{}\n", meter.numerator, meter.denominator));

    let bar_qn = meter.bar_quarter_notes();
    let total_qn = timeline.total_duration().max(bar_qn);
    let num_bars = ((total_qn / bar_qn).to_f64().ceil() as i64).max(1);
    let events = timeline.events();

    for bar in 0..num_bars {
        let bar_start = Rational::from_int(bar) * bar_qn;
        let bar_end = bar_start + bar_qn;
        out.push_str(&format!("={}\n", bar + 1));

        let bar_events: Vec<_> = events
            .iter()
            .filter(|e| e.onset >= bar_start && e.onset < bar_end)
            .collect();

        let mut cursor = bar_start;
        let mut idx = 0;
        while idx < bar_events.len() {
            let onset = bar_events[idx].onset;
            if onset > cursor {
                out.push_str(&format!("{}r\n", duration_to_kern(onset - cursor)));
            }
            let mut end_idx = idx + 1;
            while end_idx < bar_events.len() && bar_events[end_idx].onset == onset {
                end_idx += 1;
            }
            let group_dur = bar_events[idx].duration.min(bar_end - onset);
            let d_tok = duration_to_kern(group_dur);
            let chord_tokens: Vec<String> = bar_events[idx..end_idx]
                .iter()
                .map(|ev| format!("{}{}", d_tok, pitch_to_kern(ev.value.pitch)))
                .collect();
            out.push_str(&chord_tokens.join(" "));
            out.push('\n');
            cursor = onset + group_dur;
            idx = end_idx;
        }
        if cursor < bar_end {
            out.push_str(&format!("{}r\n", duration_to_kern(bar_end - cursor)));
        }
    }
    out.push_str("==\n*-\n");
    out
}

/// Decode a Humdrum `**kern` score directly into a hierarchical `amadeus_score::Score`
/// (`Part` per `**kern` spine, `Measure` per barline, `ScoreItem::Note`/`Chord`/`Rest`
/// with exact `TieKind` and `MeasureAttributes`).
pub fn decode_kern_score(text: &str) -> Result<Score, IoError> {
    let mut title = String::from("Untitled Kern");
    let mut composer: Option<String> = None;
    let mut bpm = 120.0_f64;
    let mut meter = Meter::COMMON;
    let mut key_fifths: i16 = 0;

    struct PartBuilder {
        id: String,
        name: String,
        clef: Clef,
        measures: Vec<Measure>,
        cur_items: Vec<ScoreItem>,
        cur_measure_num: u32,
        cur_attrs: Option<MeasureAttributes>,
        has_started_measure: bool,
    }

    impl PartBuilder {
        fn flush_measure(&mut self, barline: Barline) {
            if !self.has_started_measure && self.cur_items.is_empty() {
                return;
            }
            let items = std::mem::take(&mut self.cur_items);
            let attrs = self.cur_attrs.take();
            self.measures.push(Measure {
                number: self.cur_measure_num,
                attributes: attrs,
                voices: vec![Voice {
                    id: "1".to_string(),
                    items,
                }],
                barline,
                repeat_start: false,
                volta: None,
                navigation: Vec::new(),
                chord_symbols: Vec::new(),
                hairpins: Vec::new(),
            });
            self.cur_measure_num += 1;
            self.has_started_measure = false;
        }
    }

    let mut spine_to_part: Vec<Option<usize>> = Vec::new();
    let mut builders: Vec<PartBuilder> = Vec::new();
    let mut pending_attrs = MeasureAttributes {
        key_fifths: Some(0),
        meter: Some(Meter::COMMON),
        tempo_bpm: Some(120.0),
        divisions: Some(24),
        clef: None,
    };
    let mut attrs_dirty = true;

    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("!!!OTL:") {
            title = rest.trim().to_string();
            continue;
        }
        if let Some(rest) = line.strip_prefix("!!!COM:") {
            composer = Some(rest.trim().to_string());
            continue;
        }
        if line.starts_with('!') {
            continue;
        }

        let cols: Vec<&str> = line.split('\t').collect();

        if cols.iter().any(|c| c.starts_with("**")) {
            spine_to_part.clear();
            for col in &cols {
                if *col == "**kern" {
                    let idx = builders.len();
                    let id = format!("P{}", idx + 1);
                    builders.push(PartBuilder {
                        id: id.clone(),
                        name: format!("Spine {}", idx + 1),
                        clef: Clef::Treble,
                        measures: Vec::new(),
                        cur_items: Vec::new(),
                        cur_measure_num: 1,
                        cur_attrs: None,
                        has_started_measure: false,
                    });
                    spine_to_part.push(Some(idx));
                } else {
                    spine_to_part.push(None);
                }
            }
            continue;
        }

        // Barlines (`=1`, `==`)
        if cols[0].starts_with('=') {
            let is_final = cols[0].starts_with("==");
            let parsed_num: Option<u32> = cols[0]
                .trim_start_matches('=')
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse()
                .ok();
            for b in &mut builders {
                if b.has_started_measure || !b.cur_items.is_empty() {
                    b.flush_measure(if is_final {
                        Barline::Final
                    } else {
                        Barline::Regular
                    });
                }
                if !is_final {
                    if let Some(n) = parsed_num {
                        b.cur_measure_num = n;
                    }
                    b.has_started_measure = true;
                    if attrs_dirty {
                        let mut ma = pending_attrs.clone();
                        ma.clef = Some(b.clef);
                        b.cur_attrs = Some(ma);
                    }
                }
            }
            if !is_final {
                attrs_dirty = false;
            }
            continue;
        }

        // Tandem interpretations (`*k[...]`, `*M...`, `*MM...`, `*clef...`, `*-`)
        if cols[0].starts_with('*') {
            for (si, col) in cols.iter().enumerate() {
                if let Some(kf) = parse_kern_keysig(col) {
                    key_fifths = kf;
                    pending_attrs.key_fifths = Some(kf);
                    attrs_dirty = true;
                } else if let Some(mm_str) = col.strip_prefix("*MM") {
                    if let Ok(t) = mm_str.trim().parse::<f64>() {
                        if t > 15.0 && t < 400.0 {
                            bpm = t;
                            pending_attrs.tempo_bpm = Some(t);
                            attrs_dirty = true;
                        }
                    }
                } else if let Some(m_str) = col.strip_prefix("*M") {
                    if let Some((n_s, d_s)) = m_str.split_once('/') {
                        let d_digits: String = d_s.chars().take_while(|c| c.is_ascii_digit()).collect();
                        if let (Ok(n), Ok(d)) = (n_s.parse::<u8>(), d_digits.parse::<u8>()) {
                            if let Ok(m) = Meter::new(n, d) {
                                meter = m;
                                pending_attrs.meter = Some(m);
                                attrs_dirty = true;
                            }
                        }
                    }
                } else if let Some(clef_s) = col.strip_prefix("*clef") {
                    if let Some(Some(pidx)) = spine_to_part.get(si) {
                        builders[*pidx].clef = match clef_s {
                            s if s.starts_with('F') => Clef::Bass,
                            "C3" => Clef::Alto,
                            "C4" => Clef::Tenor,
                            _ => Clef::Treble,
                        };
                    }
                }
            }
            continue;
        }

        // Data records
        for (si, col) in cols.iter().enumerate() {
            let Some(Some(pidx)) = spine_to_part.get(si) else {
                continue;
            };
            let cell = col.trim();
            if cell.is_empty() || cell == "." {
                continue;
            }
            let b = &mut builders[*pidx];
            if !b.has_started_measure {
                b.has_started_measure = true;
                if attrs_dirty || b.measures.is_empty() {
                    let mut ma = MeasureAttributes {
                        key_fifths: Some(key_fifths),
                        meter: Some(meter),
                        tempo_bpm: Some(bpm),
                        divisions: Some(24),
                        clef: Some(b.clef),
                    };
                    if let Some(prev) = b.cur_attrs.take() {
                        ma = prev;
                    }
                    b.cur_attrs = Some(ma);
                }
            }

            let mut pitches: Vec<Pitch> = Vec::new();
            let mut ties: Vec<Option<TieKind>> = Vec::new();
            let mut dur: Option<Rational> = None;

            for subtok in cell.split_whitespace() {
                if let Some((d, maybe_pitch, tie_start, tie_cont_or_end)) = parse_kern_subtoken(subtok)? {
                    dur = Some(match dur {
                        Some(prev) => prev.min(d),
                        None => d,
                    });
                    if let Some(p) = maybe_pitch {
                        let tie = if tie_start {
                            Some(TieKind::Start)
                        } else if subtok.contains('_') {
                            Some(TieKind::Continue)
                        } else if tie_cont_or_end {
                            Some(TieKind::Stop)
                        } else {
                            None
                        };
                        pitches.push(p);
                        ties.push(tie);
                    }
                }
            }

            if let Some(d) = dur {
                if pitches.is_empty() {
                    b.cur_items.push(ScoreItem::Rest { duration: d });
                } else if pitches.len() == 1 {
                    b.cur_items.push(ScoreItem::Note {
                        pitch: pitches[0],
                        duration: d,
                        velocity: 86,
                        tie: ties[0],
                        dynamic: None,
                        articulations: Vec::new(),
                        tuplet: None,
                        slur: None,
                        lyric: None,
                    });
                } else {
                    b.cur_items.push(ScoreItem::Chord {
                        pitches,
                        duration: d,
                        velocity: 86,
                        ties,
                        dynamic: None,
                        articulations: Vec::new(),
                        tuplet: None,
                        slur: None,
                        lyric: None,
                    });
                }
            }
        }
    }

    let mut parts = Vec::with_capacity(builders.len());
    for mut b in builders {
        if !b.cur_items.is_empty() {
            b.flush_measure(Barline::Final);
        }
        if !b.measures.is_empty() {
            parts.push(Part {
                id: b.id,
                name: b.name,
                instrument: None,
                measures: b.measures,
            });
        }
    }

    if parts.is_empty() {
        return Err(IoError::Kern("no pitched parts found in **kern score".into()));
    }

    Ok(Score {
        title,
        composer,
        parts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kern_encode_decode_roundtrip_preserves_enharmonics() {
        let tl = Timeline::from_events(vec![
            TimedEvent::new(Rational::ZERO, Rational::ONE, NoteEvent::new("F#4".parse().unwrap(), 88)),
            TimedEvent::new(Rational::ONE, Rational::ONE, NoteEvent::new("Gb4".parse().unwrap(), 88)),
            TimedEvent::new(Rational::from_int(2), Rational::from_int(2), NoteEvent::new("C3".parse().unwrap(), 88)),
            TimedEvent::new(Rational::from_int(2), Rational::from_int(2), NoteEvent::new("E4".parse().unwrap(), 88)),
            TimedEvent::new(Rational::from_int(2), Rational::from_int(2), NoteEvent::new("G5".parse().unwrap(), 88)),
        ]);
        let kern = encode_kern(&tl, Meter::COMMON, 2);
        assert!(kern.contains("4f#"));
        assert!(kern.contains("4g-"));
        assert!(kern.contains("*k[f#c#]"));

        let decoded = decode_kern(&kern).unwrap();
        assert_eq!(decoded.key_fifths, 2);
        assert_eq!(decoded.timeline.len(), 5);
        assert_eq!(decoded.timeline.events()[0].value.pitch.to_string(), "F#4");
        assert_eq!(decoded.timeline.events()[1].value.pitch.to_string(), "Gb4");
        assert_eq!(decoded.timeline.events()[2].value.pitch.to_string(), "C3");
        assert_eq!(decoded.timeline.events()[4].value.pitch.to_string(), "G5");
    }

    #[test]
    fn decode_bach_chorale_four_spine_kern_with_ties_and_dots() {
        let chorale = "\
!!!COM: Bach, Johann Sebastian
!!!OTL: Chorale Snippet
**kern\t**kern\t**kern\t**kern
*k[f#]\t*k[f#]\t*k[f#]\t*k[f#]
*M4/4\t*M4/4\t*M4/4\t*M4/4
*MM96\t*MM96\t*MM96\t*MM96
=1\t=1\t=1\t=1
4G\t4B\t4d\t4g
4D\t4A\t4f#\t4a
[2G\t4B\t4g\t4.b
.\t4c\t4e\t8cc
=2\t=2\t=2\t=2
2G]\t2B\t2d\t2b
2r\t2r\t2r\t2r
==\t==\t==\t==
*-\t*-\t*-\t*-
";
        let dec = decode_kern(chorale).unwrap();
        assert_eq!(dec.title, "Chorale Snippet");
        assert_eq!(dec.composer, "Bach, Johann Sebastian");
        assert_eq!(dec.key_fifths, 1);
        assert_eq!(dec.num_spines, 4);
        assert!((dec.bpm - 96.0).abs() < 1e-6);

        // Verify tied G3 ([2G + 2G]) merged into a single 4-beat whole note starting at beat 2!
        let tied_g = dec
            .timeline
            .events()
            .iter()
            .find(|e| e.value.pitch.to_string() == "G3" && e.onset == Rational::from_int(2))
            .expect("tied G3 must exist at beat 2");
        assert_eq!(tied_g.duration, Rational::from_int(4));

        // Verify F#4 preserved exact enharmonic spelling
        assert!(dec.timeline.events().iter().any(|e| e.value.pitch.to_string() == "F#4"));

        // Also verify hierarchical decode_kern_score -> ScoreTree DOM -> to_timeline() tie resolution!
        let score = decode_kern_score(chorale).unwrap();
        assert_eq!(score.parts.len(), 4);
        assert_eq!(score.parts[0].measures.len(), 2);
        assert_eq!(score.parts[0].measures[1].barline, Barline::Final);
        let tl = score.to_timeline();
        let score_tied_g = tl
            .events()
            .iter()
            .find(|e| e.value.pitch.to_string() == "G3" && e.onset == Rational::from_int(2))
            .expect("Score::to_timeline must resolve tied G3 across barline");
        assert_eq!(score_tied_g.duration, Rational::from_int(4));
    }
}
