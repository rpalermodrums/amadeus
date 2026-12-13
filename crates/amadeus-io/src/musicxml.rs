//! MusicXML 4.0 scorepartwise emitter preserving exact enharmonic pitch spelling.

use amadeus_core::{Meter, Pitch, Rational, Timeline};

use crate::NoteEvent;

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
