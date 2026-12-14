//! MusicXML 4.0 score-partwise emitter & decoder preserving exact enharmonic pitch spelling.

use amadeus_core::{Meter, Pitch, Rational, TimedEvent, Timeline};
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
        let Some(ch) = after.chars().next() else {
            return None;
        };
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
