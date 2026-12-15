//! MusicXML 4.0 score-partwise emitter & decoder preserving exact enharmonic pitch spelling.

use std::collections::{BTreeMap, HashMap};

use amadeus_core::{Meter, Pitch, Rational, TimedEvent, Timeline};
use amadeus_score::{
    Articulation, Barline, ChordSymbolItem, Clef, Dynamic, Hairpin, Measure, MeasureAttributes,
    Part, Score, ScoreItem, SlurMark, TieKind, TupletSpec, Voice,
};
use serde::{Deserialize, Serialize};

use crate::{IoError, NoteEvent};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecodedMusicXml {
    pub title: String,
    pub bpm: f64,
    pub meter: Meter,
    pub key_fifths: i16,
    pub timeline: Timeline<NoteEvent>,
}

/// Emit a valid MusicXML 4.0 document for a `Timeline<NoteEvent>`.
pub fn encode_musicxml(
    timeline: &Timeline<NoteEvent>,
    title: &str,
    meter: Meter,
    key_fifths: i16,
) -> String {
    let divisions: i64 = 24; // cleanly divides quarters, eighths, sixteenths, triplets
    let bar_qn = meter.bar_quarter_notes();
    let total_qn = timeline.total_duration().max(bar_qn);
    let num_bars = ((total_qn / bar_qn).to_f64().ceil() as i64).max(1);

    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.push_str("<!DOCTYPE score-partwise PUBLIC \"-//Recordare//DTD MusicXML 4.0 Partwise//EN\" \"http://www.musicxml.org/dtds/partwise.dtd\">\n");
    xml.push_str("<score-partwise version=\"4.0\">\n");
    xml.push_str(&format!(
        "  <work><work-title>{}</work-title></work>\n",
        escape_xml(title)
    ));
    xml.push_str("  <part-list><score-part id=\"P1\"><part-name>Piano</part-name></score-part></part-list>\n");
    xml.push_str("  <part id=\"P1\">\n");

    let events = timeline.events();
    for bar in 0..num_bars {
        let bar_start = Rational::from_int(bar) * bar_qn;
        let bar_end = bar_start + bar_qn;
        xml.push_str(&format!("    <measure number=\"{}\">\n", bar + 1));
        if bar == 0 {
            xml.push_str("      <attributes>\n");
            xml.push_str(&format!("        <divisions>{divisions}</divisions>\n"));
            xml.push_str(&format!("        <key><fifths>{key_fifths}</fifths></key>\n"));
            xml.push_str(&format!(
                "        <time><beats>{}</beats><beat-type>{}</beat-type></time>\n",
                meter.numerator, meter.denominator
            ));
            xml.push_str("        <clef><sign>G</sign><line>2</line></clef>\n");
            xml.push_str("      </attributes>\n");
        }

        let bar_events: Vec<_> = events
            .iter()
            .filter(|e| e.onset >= bar_start && e.onset < bar_end)
            .collect();

        let mut cursor = bar_start;
        let mut idx = 0;
        while idx < bar_events.len() {
            let onset = bar_events[idx].onset;
            if onset > cursor {
                let rest_divs = rational_to_divs(onset - cursor, divisions);
                if rest_divs > 0 {
                    xml.push_str(&format!(
                        "      <note><rest/><duration>{rest_divs}</duration></note>\n"
                    ));
                }
            }
            // Group simultaneous events into a chord
            let mut end_idx = idx + 1;
            while end_idx < bar_events.len() && bar_events[end_idx].onset == onset {
                end_idx += 1;
            }
            let group_dur = bar_events[idx].duration.min(bar_end - onset);
            let dur_divs = rational_to_divs(group_dur, divisions).max(1);
            for (k, ev) in bar_events[idx..end_idx].iter().enumerate() {
                xml.push_str("      <note>");
                if k > 0 {
                    xml.push_str("<chord/>");
                }
                write_pitch_xml(&mut xml, ev.value.pitch);
                xml.push_str(&format!("<duration>{dur_divs}</duration></note>\n"));
            }
            cursor = onset + group_dur;
            idx = end_idx;
        }

        if cursor < bar_end {
            let rem = rational_to_divs(bar_end - cursor, divisions);
            if rem > 0 {
                xml.push_str(&format!(
                    "      <note><rest/><duration>{rem}</duration></note>\n"
                ));
            }
        }
        xml.push_str("    </measure>\n");
    }

    xml.push_str("  </part>\n</score-partwise>\n");
    xml
}

fn write_pitch_xml(xml: &mut String, p: Pitch) {
    xml.push_str("<pitch>");
    xml.push_str(&format!("<step>{}</step>", p.letter()));
    if p.alter() != 0 {
        xml.push_str(&format!("<alter>{}</alter>", p.alter()));
    }
    xml.push_str(&format!("<octave>{}</octave>", p.octave()));
    xml.push_str("</pitch>");
}

fn rational_to_divs(r: Rational, divisions: i64) -> i64 {
    (r.to_f64() * divisions as f64).round() as i64
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn extract_tag_text<'a>(block: &'a str, tag: &str) -> Option<&'a str> {
    let open_prefix = format!("<{tag}");
    let start = block.find(&open_prefix)?;
    let after_open = &block[start + open_prefix.len()..];
    // Ensure tag boundary (`>` or whitespace)
    let first_ch = after_open.chars().next()?;
    if first_ch != '>' && !first_ch.is_whitespace() {
        return None;
    }
    let gt = after_open.find('>')?;
    let content = &after_open[gt + 1..];
    let close = format!("</{tag}>");
    let end = content.find(&close)?;
    Some(content[..end].trim())
}

fn find_next_block<'a>(s: &'a str, tag: &str) -> Option<(&'a str, &'a str)> {
    let open_prefix = format!("<{tag}");
    let mut search_offset = 0;
    while let Some(rel) = s[search_offset..].find(&open_prefix) {
        let start = search_offset + rel;
        let after = &s[start + open_prefix.len()..];
        let ch = after.chars().next()?;
        if ch == '>' || ch.is_whitespace() || ch == '/' {
            let gt = after.find('>')?;
            if after[..gt].ends_with('/') {
                search_offset = start + open_prefix.len() + gt + 1;
                continue;
            }
            let close = format!("</{tag}>");
            let body_start = start + open_prefix.len() + gt + 1;
            let end_rel = s[body_start..].find(&close)?;
            let body = &s[body_start..body_start + end_rel];
            let rest = &s[body_start + end_rel + close.len()..];
            return Some((body, rest));
        }
        search_offset = start + open_prefix.len();
    }
    None
}

/// Decode a MusicXML (`<score-partwise>`) document into a `DecodedMusicXml` preserving exact
/// enharmonic spelling, multi-voice `<backup>`/`<forward>` offsets, chords, and meter.
pub fn decode_musicxml(xml: &str) -> Result<DecodedMusicXml, IoError> {
    if !xml.contains("<score-partwise") && !xml.contains("<part") {
        return Err(IoError::MusicXml(
            "expected a <score-partwise> MusicXML document".into(),
        ));
    }

    let title = extract_tag_text(xml, "work-title")
        .or_else(|| extract_tag_text(xml, "movement-title"))
        .unwrap_or("Untitled MusicXML")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">");

    let mut bpm = 120.0_f64;
    if let Some(pos) = xml.find("tempo=\"") {
        let after = &xml[pos + 7..];
        if let Some(end) = after.find('"') {
            if let Ok(t) = after[..end].parse::<f64>() {
                if t > 10.0 && t < 400.0 {
                    bpm = t;
                }
            }
        }
    }

    let mut meter = Meter::COMMON;
    let mut key_fifths: i16 = 0;
    let mut events: Vec<TimedEvent<NoteEvent>> = Vec::new();

    let mut rest_parts = xml;
    let mut part_idx: usize = 0;
    while let Some((part_body, next_parts)) = find_next_block(rest_parts, "part") {
        rest_parts = next_parts;
        let mut divisions: i64 = 1;
        let mut measure_start = Rational::ZERO;
        let mut rest_measures = part_body;

        while let Some((meas_body, next_measures)) = find_next_block(rest_measures, "measure") {
            rest_measures = next_measures;

            if let Some((attr_body, _)) = find_next_block(meas_body, "attributes") {
                if let Some(div_s) = extract_tag_text(attr_body, "divisions") {
                    if let Ok(d) = div_s.parse::<i64>() {
                        if d > 0 {
                            divisions = d;
                        }
                    }
                }
                if let Some(f_s) = extract_tag_text(attr_body, "fifths") {
                    if let Ok(f) = f_s.parse::<i16>() {
                        key_fifths = f;
                    }
                }
                if let (Some(b_s), Some(bt_s)) = (
                    extract_tag_text(attr_body, "beats"),
                    extract_tag_text(attr_body, "beat-type"),
                ) {
                    if let (Ok(num), Ok(den)) = (b_s.parse::<u8>(), bt_s.parse::<u8>()) {
                        if let Ok(m) = Meter::new(num, den) {
                            meter = m;
                        }
                    }
                }
            }

            let mut cursor = measure_start;
            let mut last_note_onset = measure_start;
            let mut max_end = measure_start;

            // Scan sequentially through `<note>`, `<backup>`, and `<forward>` elements in document order.
            let mut scan = meas_body;
            while !scan.is_empty() {
                let next_note = scan.find("<note");
                let next_backup = scan.find("<backup");
                let next_forward = scan.find("<forward");
                let candidates = [
                    next_note.map(|i| (i, 0u8)),
                    next_backup.map(|i| (i, 1u8)),
                    next_forward.map(|i| (i, 2u8)),
                ];
                let Some((pos, kind)) = candidates.into_iter().flatten().min_by_key(|x| x.0) else {
                    break;
                };
                scan = &scan[pos..];

                let tag = match kind {
                    0 => "note",
                    1 => "backup",
                    _ => "forward",
                };
                let Some((body, after)) = find_next_block(scan, tag) else {
                    break;
                };
                scan = after;

                let dur_divs: i64 = extract_tag_text(body, "duration")
                    .and_then(|s| s.parse::<i64>().ok())
                    .unwrap_or(0);
                let dur_qn = if dur_divs > 0 {
                    Rational::new(dur_divs, divisions).unwrap_or(Rational::ZERO)
                } else {
                    Rational::ZERO
                };

                match kind {
                    1 => {
                        // <backup>
                        cursor = (cursor - dur_qn).max(measure_start);
                    }
                    2 => {
                        // <forward>
                        cursor = cursor + dur_qn;
                        if cursor > max_end {
                            max_end = cursor;
                        }
                    }
                    _ => {
                        // <note>
                        if body.contains("<grace") {
                            continue;
                        }
                        let is_chord = body.contains("<chord");
                        let is_rest = body.contains("<rest");
                        let onset = if is_chord { last_note_onset } else { cursor };

                        if !is_rest {
                            if let Some((pitch_body, _)) = find_next_block(body, "pitch") {
                                if let (Some(step), Some(oct_s)) = (
                                    extract_tag_text(pitch_body, "step"),
                                    extract_tag_text(pitch_body, "octave"),
                                ) {
                                    let alter: i32 = extract_tag_text(pitch_body, "alter")
                                        .and_then(|s| s.parse::<f64>().ok())
                                        .map(|f| f.round() as i32)
                                        .unwrap_or(0);
                                    let acc = match alter {
                                        -2 => "bb",
                                        -1 => "b",
                                        1 => "#",
                                        2 => "##",
                                        _ => "",
                                    };
                                    let sym = format!("{step}{acc}{oct_s}");
                                    if let Ok(pitch) = sym.parse::<Pitch>() {
                                        let voice_num: usize = extract_tag_text(body, "voice")
                                            .and_then(|s| s.parse::<usize>().ok())
                                            .unwrap_or(1)
                                            .saturating_sub(1);
                                        let note_dur = dur_qn.max(Rational::new(1, 16).unwrap());
                                        events.push(TimedEvent::new(
                                            onset,
                                            note_dur,
                                            NoteEvent::new(pitch, 88)
                                                .with_voice(part_idx * 4 + voice_num)
                                                .with_channel((part_idx % 16) as u8),
                                        ));
                                    }
                                }
                            }
                        }

                        if !is_chord {
                            last_note_onset = onset;
                            cursor = onset + dur_qn;
                            if cursor > max_end {
                                max_end = cursor;
                            }
                        }
                    }
                }
            }

            let expected_bar = measure_start + meter.bar_quarter_notes();
            measure_start = max_end.max(expected_bar);
        }
        part_idx += 1;
    }

    if events.is_empty() {
        return Err(IoError::MusicXml("no pitched notes found in MusicXML".into()));
    }

    Ok(DecodedMusicXml {
        title,
        bpm,
        meter,
        key_fifths,
        timeline: Timeline::from_events(events),
    })
}

fn find_next_block_with_attrs<'a>(s: &'a str, tag: &str) -> Option<(&'a str, &'a str, &'a str)> {
    let open_prefix = format!("<{tag}");
    let mut search_offset = 0;
    while let Some(rel) = s[search_offset..].find(&open_prefix) {
        let start = search_offset + rel;
        let after = &s[start + open_prefix.len()..];
        let ch = after.chars().next()?;
        if ch == '>' || ch.is_whitespace() || ch == '/' {
            let gt = after.find('>')?;
            if after[..gt].ends_with('/') {
                search_offset = start + open_prefix.len() + gt + 1;
                continue;
            }
            let attrs = after[..gt].trim();
            let close = format!("</{tag}>");
            let body_start = start + open_prefix.len() + gt + 1;
            let end_rel = s[body_start..].find(&close)?;
            let body = &s[body_start..body_start + end_rel];
            let rest = &s[body_start + end_rel + close.len()..];
            return Some((attrs, body, rest));
        }
        search_offset = start + open_prefix.len();
    }
    None
}

fn extract_attr<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!("{name}=\"");
    let pos = attrs.find(&needle)?;
    let after = &attrs[pos + needle.len()..];
    let end = after.find('"')?;
    Some(&after[..end])
}

fn parse_pitch_from_note_body(body: &str) -> Option<Pitch> {
    let (pitch_body, _) = find_next_block(body, "pitch")?;
    let step = extract_tag_text(pitch_body, "step")?;
    let oct_s = extract_tag_text(pitch_body, "octave")?;
    let alter: i32 = extract_tag_text(pitch_body, "alter")
        .and_then(|s| s.parse::<f64>().ok())
        .map(|f| f.round() as i32)
        .unwrap_or(0);
    let acc = match alter {
        -2 => "bb",
        -1 => "b",
        1 => "#",
        2 => "##",
        _ => "",
    };
    format!("{step}{acc}{oct_s}").parse::<Pitch>().ok()
}

fn parse_tie_from_note_body(body: &str) -> Option<TieKind> {
    let has_start = body.contains("type=\"start\"")
        && (body.contains("<tie ") || body.contains("<tied "));
    let has_stop = body.contains("type=\"stop\"")
        && (body.contains("<tie ") || body.contains("<tied "));
    match (has_stop, has_start) {
        (true, true) => Some(TieKind::Continue),
        (false, true) => Some(TieKind::Start),
        (true, false) => Some(TieKind::Stop),
        (false, false) => None,
    }
}

fn parse_articulations_from_note_body(body: &str) -> Vec<Articulation> {
    let mut arts = Vec::new();
    if body.contains("<staccato") {
        arts.push(Articulation::Staccato);
    }
    if body.contains("<accent") {
        arts.push(Articulation::Accent);
    }
    if body.contains("<tenuto") {
        arts.push(Articulation::Tenuto);
    }
    if body.contains("<strong-accent") {
        arts.push(Articulation::Marcato);
    }
    if body.contains("<fermata") {
        arts.push(Articulation::Fermata);
    }
    arts
}

fn parse_dynamic_from_direction(body: &str) -> Option<Dynamic> {
    let (dyn_body, _) = find_next_block(body, "dynamics")?;
    for (tag, val) in [
        ("<ppp", Dynamic::Ppp),
        ("<pp", Dynamic::Pp),
        ("<mp", Dynamic::Mp),
        ("<mf", Dynamic::Mf),
        ("<fff", Dynamic::Fff),
        ("<ff", Dynamic::Ff),
        ("<sfz", Dynamic::Sfz),
        ("<p", Dynamic::P),
        ("<f", Dynamic::F),
    ] {
        if dyn_body.contains(tag) {
            return Some(val);
        }
    }
    None
}

/// Decode a MusicXML (`<score-partwise>`) document into a lossless hierarchical `amadeus_score::Score`
/// (`Score -> Part -> Measure -> Voice -> ScoreItem`) preserving ties, dynamics, articulations,
/// clefs, barlines, multi-part/multi-voice structure, and exact enharmonic pitch spelling.
pub fn decode_musicxml_score(xml: &str) -> Result<Score, IoError> {
    if !xml.contains("<score-partwise") && !xml.contains("<part") {
        return Err(IoError::MusicXml(
            "expected a <score-partwise> MusicXML document".into(),
        ));
    }

    let title = extract_tag_text(xml, "work-title")
        .or_else(|| extract_tag_text(xml, "movement-title"))
        .unwrap_or("Untitled MusicXML")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">");

    let composer = {
        let mut comp = None;
        let mut scan = xml;
        while let Some((attrs, body, rest)) = find_next_block_with_attrs(scan, "creator") {
            scan = rest;
            if extract_attr(attrs, "type") == Some("composer") || comp.is_none() {
                comp = Some(body.trim().to_string());
                if extract_attr(attrs, "type") == Some("composer") {
                    break;
                }
            }
        }
        comp
    };

    // Parse <part-list> names keyed by part id
    let mut part_names: HashMap<String, String> = HashMap::new();
    if let Some((pl_body, _)) = find_next_block(xml, "part-list") {
        let mut scan = pl_body;
        while let Some((attrs, body, rest)) = find_next_block_with_attrs(scan, "score-part") {
            scan = rest;
            if let Some(id) = extract_attr(attrs, "id") {
                let name = extract_tag_text(body, "part-name")
                    .unwrap_or(id)
                    .to_string();
                part_names.insert(id.to_string(), name);
            }
        }
    }

    let mut parts = Vec::new();
    let mut rest_parts = xml;
    let mut part_counter = 1usize;

    while let Some((part_attrs, part_body, next_parts)) =
        find_next_block_with_attrs(rest_parts, "part")
    {
        rest_parts = next_parts;
        let part_id = extract_attr(part_attrs, "id")
            .map(str::to_string)
            .unwrap_or_else(|| format!("P{part_counter}"));
        let part_name = part_names
            .get(&part_id)
            .cloned()
            .unwrap_or_else(|| format!("Part {part_counter}"));
        part_counter += 1;

        let mut divisions: i64 = 1;
        let mut measures = Vec::new();
        let mut rest_measures = part_body;
        let mut meas_counter = 1u32;

        while let Some((meas_attrs, meas_body, next_measures)) =
            find_next_block_with_attrs(rest_measures, "measure")
        {
            rest_measures = next_measures;
            let meas_num = extract_attr(meas_attrs, "number")
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(meas_counter);
            meas_counter += 1;

            let mut attr_opt: Option<MeasureAttributes> = None;
            if let Some((attr_body, _)) = find_next_block(meas_body, "attributes") {
                let mut ma = MeasureAttributes::default();
                if let Some(div_s) = extract_tag_text(attr_body, "divisions") {
                    if let Ok(d) = div_s.parse::<i64>() {
                        if d > 0 {
                            divisions = d;
                            ma.divisions = Some(d as u32);
                        }
                    }
                }
                if let Some(f_s) = extract_tag_text(attr_body, "fifths") {
                    if let Ok(f) = f_s.parse::<i16>() {
                        ma.key_fifths = Some(f);
                    }
                }
                if let (Some(b_s), Some(bt_s)) = (
                    extract_tag_text(attr_body, "beats"),
                    extract_tag_text(attr_body, "beat-type"),
                ) {
                    if let (Ok(num), Ok(den)) = (b_s.parse::<u8>(), bt_s.parse::<u8>()) {
                        if let Ok(m) = Meter::new(num, den) {
                            ma.meter = Some(m);
                        }
                    }
                }
                if let Some((clef_body, _)) = find_next_block(attr_body, "clef") {
                    if let Some(sign) = extract_tag_text(clef_body, "sign") {
                        let line = extract_tag_text(clef_body, "line")
                            .and_then(|s| s.parse::<u8>().ok())
                            .unwrap_or(2);
                        ma.clef = Some(Clef::from_musicxml(sign, line));
                    }
                }
                attr_opt = Some(ma);
            }

            if let Some(pos) = meas_body.find("tempo=\"") {
                let after = &meas_body[pos + 7..];
                if let Some(end) = after.find('"') {
                    if let Ok(t) = after[..end].parse::<f64>() {
                        if t > 10.0 && t < 400.0 {
                            let ma = attr_opt.get_or_insert_with(MeasureAttributes::default);
                            ma.tempo_bpm = Some(t);
                        }
                    }
                }
            }

            let mut barline = Barline::Regular;
            if let Some((bl_body, _)) = find_next_block(meas_body, "barline") {
                if bl_body.contains("direction=\"backward\"") {
                    barline = Barline::RepeatEnd;
                } else if bl_body.contains("direction=\"forward\"") {
                    barline = Barline::RepeatStart;
                } else if let Some(style) = extract_tag_text(bl_body, "bar-style") {
                    barline = match style {
                        "light-heavy" => Barline::Final,
                        "light-light" => Barline::Double,
                        _ => Barline::Regular,
                    };
                }
            }

            // Collect per-voice ScoreItems in document order
            let mut voice_items: BTreeMap<String, Vec<ScoreItem>> = BTreeMap::new();
            let mut pending_dynamic: Option<Dynamic> = None;

            let mut scan = meas_body;
            while !scan.is_empty() {
                let next_note = scan.find("<note");
                let next_dir = scan.find("<direction");
                let candidates = [
                    next_note.map(|i| (i, 0u8)),
                    next_dir.map(|i| (i, 1u8)),
                ];
                let Some((pos, kind)) = candidates.into_iter().flatten().min_by_key(|x| x.0) else {
                    break;
                };
                scan = &scan[pos..];

                if kind == 1 {
                    let Some((dir_body, after)) = find_next_block(scan, "direction") else {
                        break;
                    };
                    scan = after;
                    if let Some(d) = parse_dynamic_from_direction(dir_body) {
                        pending_dynamic = Some(d);
                    }
                    continue;
                }

                let Some((body, after)) = find_next_block(scan, "note") else {
                    break;
                };
                scan = after;

                if body.contains("<grace") {
                    continue;
                }
                let voice_id = extract_tag_text(body, "voice")
                    .unwrap_or("1")
                    .to_string();
                let dur_divs: i64 = extract_tag_text(body, "duration")
                    .and_then(|s| s.parse::<i64>().ok())
                    .unwrap_or(divisions)
                    .max(1);
                let dur_qn = Rational::new(dur_divs, divisions).unwrap_or(Rational::ONE);
                let is_rest = body.contains("<rest");
                let is_chord = body.contains("<chord");

                if is_rest {
                    voice_items
                        .entry(voice_id)
                        .or_default()
                        .push(ScoreItem::Rest { duration: dur_qn });
                    continue;
                }

                let Some(pitch) = parse_pitch_from_note_body(body) else {
                    continue;
                };
                let tie = parse_tie_from_note_body(body);
                let articulations = parse_articulations_from_note_body(body);
                let tuplet = find_next_block(body, "time-modification").and_then(|(tm, _)| {
                    let act: u8 = extract_tag_text(tm, "actual-notes")?.parse().ok()?;
                    let norm: u8 = extract_tag_text(tm, "normal-notes")?.parse().ok()?;
                    if act > 0 && norm > 0 {
                        Some(TupletSpec {
                            actual: act,
                            normal: norm,
                        })
                    } else {
                        None
                    }
                });
                let slur = if body.contains("<slur") && body.contains("type=\"start\"") {
                    Some(SlurMark::Start)
                } else if body.contains("<slur") && body.contains("type=\"stop\"") {
                    Some(SlurMark::Stop)
                } else {
                    None
                };
                let lyric = find_next_block(body, "lyric")
                    .and_then(|(lb, _)| extract_tag_text(lb, "text"))
                    .map(|s| s.to_string());
                let dyn_val = pending_dynamic.take();
                let vel = dyn_val.map(Dynamic::default_velocity).unwrap_or(88);

                let items = voice_items.entry(voice_id).or_default();
                if is_chord {
                    match items.last_mut() {
                        Some(ScoreItem::Note {
                            pitch: p0,
                            duration: d0,
                            velocity: v0,
                            tie: t0,
                            dynamic: dy0,
                            articulations: a0,
                            tuplet: tup0,
                            slur: sl0,
                            lyric: ly0,
                        }) => {
                            let new_chord = ScoreItem::Chord {
                                pitches: vec![*p0, pitch],
                                duration: *d0,
                                velocity: *v0,
                                ties: vec![*t0, tie],
                                dynamic: *dy0,
                                articulations: a0.clone(),
                                tuplet: *tup0,
                                slur: *sl0,
                                lyric: ly0.clone(),
                            };
                            *items.last_mut().unwrap() = new_chord;
                        }
                        Some(ScoreItem::Chord { pitches, ties, .. }) => {
                            pitches.push(pitch);
                            ties.push(tie);
                        }
                        _ => {
                            items.push(ScoreItem::Note {
                                pitch,
                                duration: dur_qn,
                                velocity: vel,
                                tie,
                                dynamic: dyn_val,
                                articulations,
                                tuplet,
                                slur,
                                lyric,
                            });
                        }
                    }
                } else {
                    items.push(ScoreItem::Note {
                        pitch,
                        duration: dur_qn,
                        velocity: vel,
                        tie,
                        dynamic: dyn_val,
                        articulations,
                        tuplet,
                        slur,
                        lyric,
                    });
                }
            }

            let repeat_start = meas_body.contains("repeat direction=\"forward\"");
            let volta = meas_body.find("<ending").and_then(|pos| {
                let tail = &meas_body[pos..];
                let end = tail.find('>')?;
                extract_attr(&tail[..end], "number").and_then(|s| s.parse::<u8>().ok())
            });
            let mut chord_symbols = Vec::new();
            let mut h_scan = meas_body;
            while let Some((h_body, after_h)) = find_next_block(h_scan, "harmony") {
                h_scan = after_h;
                if let Some(root_step) = find_next_block(h_body, "root")
                    .and_then(|(rb, _)| extract_tag_text(rb, "root-step"))
                {
                    let root_alt = find_next_block(h_body, "root")
                        .and_then(|(rb, _)| extract_tag_text(rb, "root-alter"))
                        .and_then(|s| s.parse::<i32>().ok())
                        .unwrap_or(0);
                    let acc = match root_alt {
                        -1 => "b",
                        1 => "#",
                        _ => "",
                    };
                    let kind_text = extract_tag_text(h_body, "kind").unwrap_or("");
                    let suffix = match kind_text {
                        "minor" => "m",
                        "dominant" => "7",
                        "major-seventh" => "maj7",
                        "minor-seventh" => "m7",
                        "diminished" => "dim",
                        "diminished-seventh" => "dim7",
                        "half-diminished" => "m7b5",
                        "augmented" => "aug",
                        _ => "",
                    };
                    chord_symbols.push(ChordSymbolItem {
                        offset_qn: Rational::ZERO,
                        symbol: format!("{root_step}{acc}{suffix}"),
                    });
                }
            }
            let mut hairpins = Vec::new();
            if meas_body.contains("<wedge") && meas_body.contains("type=\"crescendo\"") {
                hairpins.push(Hairpin::CrescendoStart);
            }
            if meas_body.contains("<wedge") && meas_body.contains("type=\"diminuendo\"") {
                hairpins.push(Hairpin::DiminuendoStart);
            }
            if meas_body.contains("<wedge") && meas_body.contains("type=\"stop\"") {
                hairpins.push(Hairpin::Stop);
            }

            let voices: Vec<Voice> = voice_items
                .into_iter()
                .map(|(id, items)| Voice { id, items })
                .collect();

            measures.push(Measure {
                number: meas_num,
                attributes: attr_opt,
                voices,
                barline,
                repeat_start,
                volta,
                navigation: Vec::new(),
                chord_symbols,
                hairpins,
            });
        }

        parts.push(Part {
            id: part_id,
            name: part_name,
            instrument: None,
            measures,
        });
    }

    if parts.is_empty() {
        return Err(IoError::MusicXml("no <part> elements found in MusicXML".into()));
    }

    Ok(Score {
        title,
        composer,
        parts,
    })
}

/// Encode a hierarchical `amadeus_score::Score` into valid MusicXML 4.0 `<score-partwise>`,
/// preserving multi-part/multi-voice `<backup>` offsets, ties, dynamics, articulations,
/// clefs, barlines, tempos, and exact enharmonic pitch spelling.
pub fn encode_musicxml_score(score: &Score) -> String {
    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.push_str("<!DOCTYPE score-partwise PUBLIC \"-//Recordare//DTD MusicXML 4.0 Partwise//EN\" \"http://www.musicxml.org/dtds/partwise.dtd\">\n");
    xml.push_str("<score-partwise version=\"4.0\">\n");
    xml.push_str(&format!(
        "  <work><work-title>{}</work-title></work>\n",
        escape_xml(&score.title)
    ));
    if let Some(ref comp) = score.composer {
        xml.push_str(&format!(
            "  <identification><creator type=\"composer\">{}</creator></identification>\n",
            escape_xml(comp)
        ));
    }
    xml.push_str("  <part-list>\n");
    for part in &score.parts {
        xml.push_str(&format!(
            "    <score-part id=\"{}\"><part-name>{}</part-name></score-part>\n",
            escape_xml(&part.id),
            escape_xml(&part.name)
        ));
    }
    xml.push_str("  </part-list>\n");

    for part in &score.parts {
        xml.push_str(&format!("  <part id=\"{}\">\n", escape_xml(&part.id)));
        let mut divisions: i64 = 24;

        for meas in &part.measures {
            xml.push_str(&format!("    <measure number=\"{}\">\n", meas.number));
            if let Some(ref attr) = meas.attributes {
                if let Some(d) = attr.divisions {
                    divisions = (d as i64).max(1);
                }
                xml.push_str("      <attributes>\n");
                if let Some(d) = attr.divisions {
                    xml.push_str(&format!("        <divisions>{d}</divisions>\n"));
                }
                if let Some(kf) = attr.key_fifths {
                    xml.push_str(&format!("        <key><fifths>{kf}</fifths></key>\n"));
                }
                if let Some(m) = attr.meter {
                    xml.push_str(&format!(
                        "        <time><beats>{}</beats><beat-type>{}</beat-type></time>\n",
                        m.numerator, m.denominator
                    ));
                }
                if let Some(clef) = attr.clef {
                    let (sign, line) = clef.musicxml_sign_line();
                    xml.push_str(&format!(
                        "        <clef><sign>{sign}</sign><line>{line}</line></clef>\n"
                    ));
                }
                xml.push_str("      </attributes>\n");
                if let Some(bpm) = attr.tempo_bpm {
                    xml.push_str(&format!(
                        "      <direction><sound tempo=\"{bpm:.2}\"/></direction>\n"
                    ));
                }
            }

            let mut prev_voice_divs: i64 = 0;
            for (v_idx, voice) in meas.voices.iter().enumerate() {
                if v_idx > 0 && prev_voice_divs > 0 {
                    xml.push_str(&format!(
                        "      <backup><duration>{prev_voice_divs}</duration></backup>\n"
                    ));
                }
                let mut voice_total_divs: i64 = 0;
                for item in &voice.items {
                    let dur_divs = rational_to_divs(item.duration(), divisions).max(1);
                    voice_total_divs += dur_divs;
                    match item {
                        ScoreItem::Rest { .. } => {
                            xml.push_str(&format!(
                                "      <note><rest/><duration>{dur_divs}</duration><voice>{}</voice></note>\n",
                                escape_xml(&voice.id)
                            ));
                        }
                        ScoreItem::Note {
                            pitch,
                            tie,
                            dynamic,
                            articulations,
                            ..
                        } => {
                            if let Some(d) = dynamic {
                                xml.push_str(&format!(
                                    "      <direction><direction-type><dynamics><{}/></dynamics></direction-type></direction>\n",
                                    d.as_str()
                                ));
                            }
                            write_score_note_xml(
                                &mut xml,
                                *pitch,
                                dur_divs,
                                &voice.id,
                                false,
                                *tie,
                                articulations,
                            );
                        }
                        ScoreItem::Chord {
                            pitches,
                            ties,
                            dynamic,
                            articulations,
                            ..
                        } => {
                            if let Some(d) = dynamic {
                                xml.push_str(&format!(
                                    "      <direction><direction-type><dynamics><{}/></dynamics></direction-type></direction>\n",
                                    d.as_str()
                                ));
                            }
                            for (k, &pitch) in pitches.iter().enumerate() {
                                let tie = ties.get(k).copied().flatten();
                                let arts: &[Articulation] = if k == 0 { articulations } else { &[] };
                                write_score_note_xml(
                                    &mut xml,
                                    pitch,
                                    dur_divs,
                                    &voice.id,
                                    k > 0,
                                    tie,
                                    arts,
                                );
                            }
                        }
                    }
                }
                prev_voice_divs = voice_total_divs;
            }

            if meas.repeat_start {
                xml.push_str("      <barline location=\"left\"><repeat direction=\"forward\"/></barline>\n");
            }
            if let Some(v) = meas.volta {
                xml.push_str(&format!(
                    "      <barline location=\"left\"><ending number=\"{v}\" type=\"start\"/></barline>\n"
                ));
            }
            for cs in &meas.chord_symbols {
                let sym = cs.symbol.trim();
                if let Some(first) = sym.chars().next() {
                    if first.is_ascii_alphabetic() {
                        let rest = &sym[first.len_utf8()..];
                        let (alter_xml, kind_rest) = if let Some(r) = rest.strip_prefix('#') {
                            ("<root-alter>1</root-alter>", r)
                        } else if let Some(r) = rest.strip_prefix('b') {
                            ("<root-alter>-1</root-alter>", r)
                        } else {
                            ("", rest)
                        };
                        let kind = if kind_rest.starts_with("maj7") {
                            "major-seventh"
                        } else if kind_rest.starts_with("m7b5") {
                            "half-diminished"
                        } else if kind_rest.starts_with("m7") {
                            "minor-seventh"
                        } else if kind_rest.starts_with("dim7") {
                            "diminished-seventh"
                        } else if kind_rest.starts_with("dim") {
                            "diminished"
                        } else if kind_rest.starts_with("aug") {
                            "augmented"
                        } else if kind_rest.starts_with('m') {
                            "minor"
                        } else if kind_rest.starts_with('7') {
                            "dominant"
                        } else {
                            "major"
                        };
                        xml.push_str(&format!(
                            "      <harmony><root><root-step>{}</root-step>{alter_xml}</root><kind>{kind}</kind></harmony>\n",
                            first.to_ascii_uppercase()
                        ));
                    }
                }
            }
            for hp in &meas.hairpins {
                let wtype = match hp {
                    Hairpin::CrescendoStart => "crescendo",
                    Hairpin::DiminuendoStart => "diminuendo",
                    Hairpin::Stop => "stop",
                };
                xml.push_str(&format!(
                    "      <direction><direction-type><wedge type=\"{wtype}\"/></direction-type></direction>\n"
                ));
            }

            match meas.barline {
                Barline::Regular => {}
                Barline::Double => {
                    xml.push_str("      <barline location=\"right\"><bar-style>light-light</bar-style></barline>\n");
                }
                Barline::Final => {
                    xml.push_str("      <barline location=\"right\"><bar-style>light-heavy</bar-style></barline>\n");
                }
                Barline::RepeatStart => {
                    xml.push_str("      <barline location=\"left\"><repeat direction=\"forward\"/></barline>\n");
                }
                Barline::RepeatEnd => {
                    xml.push_str("      <barline location=\"right\"><bar-style>light-heavy</bar-style><repeat direction=\"backward\"/></barline>\n");
                }
            }
            xml.push_str("    </measure>\n");
        }
        xml.push_str("  </part>\n");
    }

    xml.push_str("</score-partwise>\n");
    xml
}

fn write_score_note_xml(
    xml: &mut String,
    pitch: Pitch,
    dur_divs: i64,
    voice_id: &str,
    is_chord: bool,
    tie: Option<TieKind>,
    articulations: &[Articulation],
) {
    xml.push_str("      <note>");
    if is_chord {
        xml.push_str("<chord/>");
    }
    write_pitch_xml(xml, pitch);
    xml.push_str(&format!("<duration>{dur_divs}</duration>"));
    match tie {
        Some(TieKind::Start) => xml.push_str("<tie type=\"start\"/>"),
        Some(TieKind::Stop) => xml.push_str("<tie type=\"stop\"/>"),
        Some(TieKind::Continue) => {
            xml.push_str("<tie type=\"stop\"/><tie type=\"start\"/>");
        }
        None => {}
    }
    xml.push_str(&format!("<voice>{}</voice>", escape_xml(voice_id)));
    if tie.is_some() || !articulations.is_empty() {
        xml.push_str("<notations>");
        match tie {
            Some(TieKind::Start) => xml.push_str("<tied type=\"start\"/>"),
            Some(TieKind::Stop) => xml.push_str("<tied type=\"stop\"/>"),
            Some(TieKind::Continue) => {
                xml.push_str("<tied type=\"stop\"/><tied type=\"start\"/>");
            }
            None => {}
        }
        if !articulations.is_empty() {
            let mut has_art_block = false;
            for a in articulations {
                if *a != Articulation::Fermata {
                    if !has_art_block {
                        xml.push_str("<articulations>");
                        has_art_block = true;
                    }
                    match a {
                        Articulation::Staccato => xml.push_str("<staccato/>"),
                        Articulation::Accent => xml.push_str("<accent/>"),
                        Articulation::Tenuto => xml.push_str("<tenuto/>"),
                        Articulation::Marcato => xml.push_str("<strong-accent/>"),
                        Articulation::Fermata => {}
                    }
                }
            }
            if has_art_block {
                xml.push_str("</articulations>");
            }
            if articulations.contains(&Articulation::Fermata) {
                xml.push_str("<fermata/>");
            }
        }
        xml.push_str("</notations>");
    }
    xml.push_str("</note>\n");
}

#[cfg(test)]
mod tests {
    use super::*;
    use amadeus_score::ScoreNote;

    #[test]
    fn musicxml_encode_decode_roundtrip_preserves_enharmonics() {
        let notes = vec![
            TimedEvent::new(Rational::ZERO, Rational::ONE, NoteEvent::new("Db4".parse().unwrap(), 90)),
            TimedEvent::new(Rational::ZERO, Rational::ONE, NoteEvent::new("F4".parse().unwrap(), 90)),
            TimedEvent::new(Rational::ZERO, Rational::ONE, NoteEvent::new("Ab4".parse().unwrap(), 90)),
            TimedEvent::new(Rational::ONE, Rational::ONE, NoteEvent::new("C#4".parse().unwrap(), 90)),
            TimedEvent::new(Rational::from_int(2), Rational::from_int(2), NoteEvent::new("G4".parse().unwrap(), 90)),
        ];
        let tl = Timeline::from_events(notes);
        let xml = encode_musicxml(&tl, "Roundtrip Study", Meter::COMMON, -4);
        let decoded = decode_musicxml(&xml).expect("must decode emitted MusicXML");
        assert_eq!(decoded.title, "Roundtrip Study");
        assert_eq!(decoded.key_fifths, -4);
        assert_eq!(decoded.timeline.len(), 5);
        assert_eq!(decoded.timeline.events()[0].value.pitch.to_string(), "Db4");
        assert_eq!(decoded.timeline.events()[3].value.pitch.to_string(), "C#4");
    }

    #[test]
    fn hierarchical_score_musicxml_roundtrip_preserves_ties_dynamics_and_voices() {
        let tl = Timeline::from_events(vec![
            TimedEvent::new(
                Rational::ZERO,
                Rational::from_int(2),
                ScoreNote::new("F#4".parse().unwrap(), 100)
                    .with_part("P1")
                    .with_voice("1")
                    .with_dynamic(Dynamic::F)
                    .with_articulation(Articulation::Staccato),
            ),
            TimedEvent::new(
                Rational::from_int(2),
                Rational::from_int(4), // Cross-barline tie!
                ScoreNote::new("Gb4".parse().unwrap(), 88)
                    .with_part("P1")
                    .with_voice("1"),
            ),
            TimedEvent::new(
                Rational::ZERO,
                Rational::from_int(4),
                ScoreNote::new("D3".parse().unwrap(), 80)
                    .with_part("P1")
                    .with_voice("2"),
            ),
        ]);
        let score = Score::from_timeline("ScoreTree XML Roundtrip", &tl, Meter::COMMON, 2, 112.0);
        let xml = encode_musicxml_score(&score);
        let rt_score = decode_musicxml_score(&xml).expect("must decode ScoreTree MusicXML");

        assert_eq!(rt_score.title, "ScoreTree XML Roundtrip");
        assert_eq!(rt_score.parts.len(), 1);
        assert_eq!(rt_score.parts[0].measures.len(), 2);
        assert_eq!(rt_score.parts[0].measures[1].barline, Barline::Final);

        let rt_tl = rt_score.to_timeline();
        assert_eq!(rt_tl.len(), 3);
        let rt_fs4 = rt_tl
            .events()
            .iter()
            .find(|e| e.value.pitch.to_string() == "F#4")
            .unwrap();
        assert_eq!(rt_fs4.value.dynamic, Some(Dynamic::F));
        assert_eq!(rt_fs4.value.articulations, vec![Articulation::Staccato]);

        let rt_gb4 = rt_tl
            .events()
            .iter()
            .find(|e| e.value.pitch.to_string() == "Gb4")
            .unwrap();
        assert_eq!(rt_gb4.onset, Rational::from_int(2));
        assert_eq!(rt_gb4.duration, Rational::from_int(4));
    }
}
