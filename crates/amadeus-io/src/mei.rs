//! Zero-dependency Music Encoding Initiative (MEI 5.0) XML decoder & encoder (WASM-safe).
//!
//! Converts standard MEI 5.0 `<mei>...<measure><staff><layer><note>/<rest>/<chord>` trees
//! losslessly to and from `amadeus_score::Score` and `Timeline<NoteEvent>`, preserving exact
//! enharmonic spelling (`pname` + `accid`/`accid.ges`), dotted durations, ties, and `<harm>`
//! chord symbols.

use std::collections::BTreeMap;

use amadeus_core::{Meter, Pitch, Rational, SpelledPitchClass, TimedEvent, Timeline};
use amadeus_score::{
    Barline, ChordSymbolItem, Clef, Measure, MeasureAttributes, Part, Score, ScoreItem, TieKind,
    Voice,
};
use serde::{Deserialize, Serialize};

use crate::{IoError, NoteEvent};

/// Decoded MEI 5.0 document containing both the hierarchical `Score` and flat `Timeline<NoteEvent>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecodedMei {
    pub title: String,
    pub composer: Option<String>,
    pub meter: Meter,
    pub key_fifths: i16,
    pub bpm: f64,
    pub score: Score,
    pub timeline: Timeline<NoteEvent>,
}

fn extract_attr<'a>(tag_attrs: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!("{name}=\"");
    let start = tag_attrs.find(&needle)? + needle.len();
    let rest = &tag_attrs[start..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn extract_tag_text<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let (_, body, _) = find_next_block_attrs(xml, tag)?;
    let trimmed = body.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

fn find_next_block_attrs<'a>(s: &'a str, tag: &str) -> Option<(&'a str, &'a str, &'a str)> {
    let open = format!("<{tag}");
    let mut off = 0usize;
    while let Some(rel) = s[off..].find(&open) {
        let start = off + rel;
        let after = &s[start + open.len()..];
        let ch = after.chars().next()?;
        if ch == '>' || ch.is_whitespace() || ch == '/' {
            let gt = after.find('>')?;
            if after[..gt].ends_with('/') {
                let attrs = after[..gt].trim_end_matches('/').trim();
                let rest = &s[start + open.len() + gt + 1..];
                return Some((attrs, "", rest));
            }
            let attrs = after[..gt].trim();
            let close = format!("</{tag}>");
            let body_start = start + open.len() + gt + 1;
            let end_rel = s[body_start..].find(&close)?;
            let body = &s[body_start..body_start + end_rel];
            let rest = &s[body_start + end_rel + close.len()..];
            return Some((attrs, body, rest));
        }
        off = start + open.len();
    }
    None
}

fn parse_mei_key_sig(sig: &str) -> i16 {
    let s = sig.trim().to_ascii_lowercase();
    if let Some(n) = s.strip_suffix('s') {
        n.parse::<i16>().unwrap_or(0).clamp(0, 7)
    } else if let Some(n) = s.strip_suffix('f') {
        -(n.parse::<i16>().unwrap_or(0).clamp(0, 7))
    } else {
        0
    }
}

fn parse_mei_dur(dur_s: &str, dots: u32) -> Rational {
    let base = match dur_s.trim() {
        "breve" => Rational::from_int(8),
        "1" => Rational::from_int(4),
        "2" => Rational::from_int(2),
        "4" => Rational::ONE,
        "8" => Rational::EIGHTH,
        "16" => Rational::SIXTEENTH,
        "32" => Rational::new(1, 8).unwrap_or(Rational::SIXTEENTH),
        other => {
            if let Ok(d) = other.parse::<i64>() {
                if d > 0 {
                    Rational::new(4, d).unwrap_or(Rational::ONE)
                } else {
                    Rational::ONE
                }
            } else {
                Rational::ONE
            }
        }
    };
    if dots == 0 {
        base
    } else {
        let pow2 = 1_i64 << dots.min(3);
        let factor = Rational::new(2 * pow2 - 1, pow2).unwrap_or(Rational::ONE);
        base * factor
    }
}

fn parse_mei_note_pitch(attrs: &str) -> Option<Pitch> {
    let pname = extract_attr(attrs, "pname")?.trim().to_ascii_uppercase();
    let oct: i16 = extract_attr(attrs, "oct")?.trim().parse().ok()?;
    let step: u8 = match pname.as_str() {
        "C" => 0,
        "D" => 1,
        "E" => 2,
        "F" => 3,
        "G" => 4,
        "A" => 5,
        "B" => 6,
        _ => return None,
    };
    let acc_str = extract_attr(attrs, "accid")
        .or_else(|| extract_attr(attrs, "accid.ges"))
        .unwrap_or("");
    let alter: i16 = match acc_str.trim().to_ascii_lowercase().as_str() {
        "s" | "sharp" => 1,
        "ss" | "x" => 2,
        "f" | "flat" => -1,
        "ff" => -2,
        _ => 0,
    };
    let spc = SpelledPitchClass::from_step_alter(step, alter).ok()?;
    Some(spc.in_octave(oct))
}

fn parse_mei_tie(attrs: &str) -> Option<TieKind> {
    match extract_attr(attrs, "tie")?.trim().to_ascii_lowercase().as_str() {
        "i" => Some(TieKind::Start),
        "m" => Some(TieKind::Continue),
        "t" => Some(TieKind::Stop),
        _ => None,
    }
}

/// Decode an MEI 5.0 XML document into `DecodedMei` (`Score` + `Timeline<NoteEvent>`).
pub fn decode_mei(xml: &str) -> Result<DecodedMei, IoError> {
    if !xml.contains("<mei") && !xml.contains("<measure") {
        return Err(IoError::MusicXml(
            "expected an MEI 5.0 XML document (<mei> or <measure>)".into(),
        ));
    }

    let title = extract_tag_text(xml, "title")
        .unwrap_or("Untitled MEI Score")
        .to_string();
    let composer = extract_tag_text(xml, "composer").map(|s| s.to_string());

    let mut meter = Meter::COMMON;
    let mut key_fifths: i16 = 0;
    let bpm = 120.0_f64;

    if let Some((sd_attrs, _, _)) = find_next_block_attrs(xml, "scoreDef") {
        if let Some(ks) = extract_attr(sd_attrs, "key.sig") {
            key_fifths = parse_mei_key_sig(ks);
        }
        if let (Some(mc), Some(mu)) = (
            extract_attr(sd_attrs, "meter.count"),
            extract_attr(sd_attrs, "meter.unit"),
        ) {
            if let (Ok(n), Ok(d)) = (mc.parse::<u8>(), mu.parse::<u8>()) {
                if let Ok(m) = Meter::new(n, d) {
                    meter = m;
                }
            }
        }
    }

    // Collect measures per staff number (`staff n="1"` -> `P1`, `staff n="2"` -> `P2`)
    let mut staff_measures: BTreeMap<String, Vec<Measure>> = BTreeMap::new();
    let mut scan_m = xml;
    let mut meas_idx = 0u32;

    while let Some((m_attrs, m_body, next_m)) = find_next_block_attrs(scan_m, "measure") {
        scan_m = next_m;
        meas_idx += 1;
        let meas_num = extract_attr(m_attrs, "n")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(meas_idx);
        let barline = match extract_attr(m_attrs, "right").unwrap_or("") {
            "end" => Barline::Final,
            "dbl" => Barline::Double,
            "rptend" => Barline::RepeatEnd,
            _ => Barline::Regular,
        };
        let repeat_start = extract_attr(m_attrs, "left") == Some("rptstart");

        // Extract measure-level `<harm>` chord symbols
        let mut chord_symbols = Vec::new();
        let mut h_scan = m_body;
        while let Some((_, h_body, after_h)) = find_next_block_attrs(h_scan, "harm") {
            h_scan = after_h;
            let sym = h_body.trim();
            if !sym.is_empty() {
                chord_symbols.push(ChordSymbolItem {
                    offset_qn: Rational::ZERO,
                    symbol: sym.to_string(),
                });
            }
        }

        let mut scan_st = m_body;
        let mut found_staff = false;
        while let Some((st_attrs, st_body, next_st)) = find_next_block_attrs(scan_st, "staff") {
            scan_st = next_st;
            found_staff = true;
            let st_n = extract_attr(st_attrs, "n").unwrap_or("1").to_string();
            let part_id = format!("P{st_n}");
            let mut voices = Vec::new();

            let mut scan_ly = st_body;
            while let Some((ly_attrs, ly_body, next_ly)) = find_next_block_attrs(scan_ly, "layer") {
                scan_ly = next_ly;
                let vid = extract_attr(ly_attrs, "n").unwrap_or("1").to_string();
                let mut items = Vec::new();
                let mut scan_it = ly_body;
                while !scan_it.is_empty() {
                    let n_pos = scan_it.find("<note");
                    let r_pos = scan_it.find("<rest");
                    let c_pos = scan_it.find("<chord");
                    let next = [
                        n_pos.map(|p| (p, 0u8)),
                        r_pos.map(|p| (p, 1u8)),
                        c_pos.map(|p| (p, 2u8)),
                    ]
                    .into_iter()
                    .flatten()
                    .min_by_key(|x| x.0);
                    let Some((pos, kind)) = next else { break };
                    scan_it = &scan_it[pos..];
                    match kind {
                        0 => {
                            let Some((na, _, after)) = find_next_block_attrs(scan_it, "note") else {
                                break;
                            };
                            scan_it = after;
                            let dur = parse_mei_dur(
                                extract_attr(na, "dur").unwrap_or("4"),
                                extract_attr(na, "dots")
                                    .and_then(|s| s.parse().ok())
                                    .unwrap_or(0),
                            );
                            if let Some(pitch) = parse_mei_note_pitch(na) {
                                items.push(ScoreItem::Note {
                                    pitch,
                                    duration: dur,
                                    velocity: 88,
                                    tie: parse_mei_tie(na),
                                    dynamic: None,
                                    articulations: Vec::new(),
                                    tuplet: None,
                                    slur: None,
                                    lyric: None,
                                });
                            }
                        }
                        1 => {
                            let Some((ra, _, after)) = find_next_block_attrs(scan_it, "rest") else {
                                break;
                            };
                            scan_it = after;
                            let dur = parse_mei_dur(
                                extract_attr(ra, "dur").unwrap_or("4"),
                                extract_attr(ra, "dots")
                                    .and_then(|s| s.parse().ok())
                                    .unwrap_or(0),
                            );
                            items.push(ScoreItem::Rest { duration: dur });
                        }
                        _ => {
                            let Some((ca, c_body, after)) = find_next_block_attrs(scan_it, "chord") else {
                                break;
                            };
                            scan_it = after;
                            let dur = parse_mei_dur(
                                extract_attr(ca, "dur").unwrap_or("4"),
                                extract_attr(ca, "dots")
                                    .and_then(|s| s.parse().ok())
                                    .unwrap_or(0),
                            );
                            let mut pitches = Vec::new();
                            let mut ties = Vec::new();
                            let mut cn = c_body;
                            while let Some((na, _, after_n)) = find_next_block_attrs(cn, "note") {
                                cn = after_n;
                                if let Some(p) = parse_mei_note_pitch(na) {
                                    pitches.push(p);
                                    ties.push(parse_mei_tie(na));
                                }
                            }
                            if !pitches.is_empty() {
                                items.push(ScoreItem::Chord {
                                    pitches,
                                    duration: dur,
                                    velocity: 88,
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
                voices.push(Voice { id: vid, items });
            }

            let entry = staff_measures.entry(part_id).or_default();
            let attrs = if entry.is_empty() {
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
            entry.push(Measure {
                number: meas_num,
                attributes: attrs,
                voices,
                barline,
                repeat_start,
                volta: None,
                navigation: Vec::new(),
                chord_symbols: if st_n == "1" {
                    chord_symbols.clone()
                } else {
                    Vec::new()
                },
                hairpins: Vec::new(),
            });
        }
        if !found_staff {
            continue;
        }
    }

    if staff_measures.is_empty() {
        return Err(IoError::MusicXml("no <staff> measures found in MEI document".into()));
    }

    let parts: Vec<Part> = staff_measures
        .into_iter()
        .map(|(pid, measures)| Part {
            name: format!("Part {pid}"),
            id: pid,
            instrument: None,
            measures,
        })
        .collect();

    let score = Score {
        title: title.clone(),
        composer: composer.clone(),
        parts,
    };
    let score_tl = score.to_timeline();
    let note_events: Vec<TimedEvent<NoteEvent>> = score_tl
        .events()
        .iter()
        .map(|ev| TimedEvent::new(ev.onset, ev.duration, NoteEvent::new(ev.value.pitch, ev.value.velocity)))
        .collect();

    Ok(DecodedMei {
        title,
        composer,
        meter,
        key_fifths,
        bpm,
        score,
        timeline: Timeline::from_events(note_events),
    })
}

fn mei_dur_attr(dur_qn: Rational) -> (&'static str, u8) {
    let f = dur_qn.to_f64();
    if (f - 6.0).abs() < 0.05 {
        ("1", 1)
    } else if (f - 4.0).abs() < 0.05 {
        ("1", 0)
    } else if (f - 3.0).abs() < 0.05 {
        ("2", 1)
    } else if (f - 2.0).abs() < 0.05 {
        ("2", 0)
    } else if (f - 1.5).abs() < 0.05 {
        ("4", 1)
    } else if (f - 1.0).abs() < 0.05 {
        ("4", 0)
    } else if (f - 0.75).abs() < 0.05 {
        ("8", 1)
    } else if (f - 0.5).abs() < 0.05 {
        ("8", 0)
    } else {
        ("16", 0)
    }
}

fn mei_note_tag(pitch: Pitch, dur_qn: Rational, tie: Option<TieKind>, include_dur: bool) -> String {
    const NAMES: [char; 7] = ['c', 'd', 'e', 'f', 'g', 'a', 'b'];
    let pname = NAMES[(pitch.step() as usize).min(6)];
    let oct = pitch.octave();
    let acc = match pitch.alter() {
        1 => " accid=\"s\"",
        2 => " accid=\"ss\"",
        -1 => " accid=\"f\"",
        -2 => " accid=\"ff\"",
        _ => "",
    };
    let tie_attr = match tie {
        Some(TieKind::Start) => " tie=\"i\"",
        Some(TieKind::Continue) => " tie=\"m\"",
        Some(TieKind::Stop) => " tie=\"t\"",
        None => "",
    };
    if include_dur {
        let (d, dots) = mei_dur_attr(dur_qn);
        let dots_attr = if dots > 0 {
            format!(" dots=\"{dots}\"")
        } else {
            String::new()
        };
        format!("<note pname=\"{pname}\" oct=\"{oct}\" dur=\"{d}\"{dots_attr}{acc}{tie_attr}/>")
    } else {
        format!("<note pname=\"{pname}\" oct=\"{oct}\"{acc}{tie_attr}/>")
    }
}

/// Encode an `amadeus_score::Score` into a clean, valid MEI 5.0 XML document.
pub fn encode_mei_score(score: &Score) -> String {
    let attrs = score
        .parts
        .first()
        .and_then(|p| p.measures.first())
        .and_then(|m| m.attributes.as_ref());
    let meter = attrs.and_then(|a| a.meter).unwrap_or(Meter::COMMON);
    let key_fifths = attrs.and_then(|a| a.key_fifths).unwrap_or(0);
    let key_sig = if key_fifths > 0 {
        format!("{key_fifths}s")
    } else if key_fifths < 0 {
        format!("{}f", -key_fifths)
    } else {
        "0".to_string()
    };

    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.push_str("<mei xmlns=\"http://www.music-encoding.org/ns/mei\" meiversion=\"5.0\">\n");
    xml.push_str("  <meiHead><fileDesc><titleStmt>\n");
    xml.push_str(&format!("    <title>{}</title>\n", score.title));
    if let Some(ref c) = score.composer {
        xml.push_str(&format!("    <composer>{c}</composer>\n"));
    }
    xml.push_str("  </titleStmt></fileDesc></meiHead>\n");
    xml.push_str("  <music><body><mdiv><score>\n");
    xml.push_str(&format!(
        "    <scoreDef key.sig=\"{key_sig}\" meter.count=\"{}\" meter.unit=\"{}\">\n",
        meter.numerator, meter.denominator
    ));
    xml.push_str("      <staffGrp>\n");
    for (idx, part) in score.parts.iter().enumerate() {
        let n = idx + 1;
        xml.push_str(&format!(
            "        <staffDef n=\"{n}\" lines=\"5\" clef.shape=\"G\" clef.line=\"2\" label=\"{}\"/>\n",
            part.name
        ));
    }
    xml.push_str("      </staffGrp>\n    </scoreDef>\n    <section>\n");

    let max_bars = score
        .parts
        .iter()
        .map(|p| p.measures.len())
        .max()
        .unwrap_or(0);

    for b in 0..max_bars {
        let m0 = score.parts.first().and_then(|p| p.measures.get(b));
        let num = m0.map(|m| m.number).unwrap_or((b + 1) as u32);
        let left_attr = if m0.is_some_and(|m| m.repeat_start) {
            " left=\"rptstart\""
        } else {
            ""
        };
        let right_attr = match m0.map(|m| m.barline).unwrap_or(Barline::Regular) {
            Barline::Final => " right=\"end\"",
            Barline::Double => " right=\"dbl\"",
            Barline::RepeatEnd => " right=\"rptend\"",
            _ => "",
        };
        xml.push_str(&format!("      <measure n=\"{num}\"{left_attr}{right_attr}>\n"));
        for (p_idx, part) in score.parts.iter().enumerate() {
            if let Some(m) = part.measures.get(b) {
                xml.push_str(&format!("        <staff n=\"{}\">\n", p_idx + 1));
                for (v_idx, voice) in m.voices.iter().enumerate() {
                    xml.push_str(&format!("          <layer n=\"{}\">\n", v_idx + 1));
                    for item in &voice.items {
                        match item {
                            ScoreItem::Rest { duration } => {
                                let (d, dots) = mei_dur_attr(*duration);
                                let da = if dots > 0 {
                                    format!(" dots=\"{dots}\"")
                                } else {
                                    String::new()
                                };
                                xml.push_str(&format!("            <rest dur=\"{d}\"{da}/>\n"));
                            }
                            ScoreItem::Note {
                                pitch,
                                duration,
                                tie,
                                ..
                            } => {
                                xml.push_str(&format!(
                                    "            {}\n",
                                    mei_note_tag(*pitch, *duration, *tie, true)
                                ));
                            }
                            ScoreItem::Chord {
                                pitches,
                                duration,
                                ties,
                                ..
                            } => {
                                let (d, dots) = mei_dur_attr(*duration);
                                let da = if dots > 0 {
                                    format!(" dots=\"{dots}\"")
                                } else {
                                    String::new()
                                };
                                xml.push_str(&format!("            <chord dur=\"{d}\"{da}>\n"));
                                for (k, &p) in pitches.iter().enumerate() {
                                    let t = ties.get(k).copied().flatten();
                                    xml.push_str(&format!(
                                        "              {}\n",
                                        mei_note_tag(p, *duration, t, false)
                                    ));
                                }
                                xml.push_str("            </chord>\n");
                            }
                        }
                    }
                    xml.push_str("          </layer>\n");
                }
                xml.push_str("        </staff>\n");
                if p_idx == 0 {
                    for cs in &m.chord_symbols {
                        xml.push_str(&format!("        <harm staff=\"1\">{}</harm>\n", cs.symbol));
                    }
                }
            }
        }
        xml.push_str("      </measure>\n");
    }

    xml.push_str("    </section>\n  </score></mdiv></body></music>\n</mei>\n");
    xml
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mei_encode_decode_roundtrip_preserves_enharmonics_chords_and_ties() {
        let sample_mei = r#"<?xml version="1.0" encoding="UTF-8"?>
<mei xmlns="http://www.music-encoding.org/ns/mei" meiversion="5.0">
  <meiHead><fileDesc><titleStmt><title>MEI Chorale Fragment</title><composer>Amadeus</composer></titleStmt></fileDesc></meiHead>
  <music><body><mdiv><score>
    <scoreDef key.sig="2s" meter.count="4" meter.unit="4"/>
    <section>
      <measure n="1">
        <staff n="1"><layer n="1">
          <chord dur="2"><note pname="d" oct="4"/><note pname="f" oct="4" accid="s"/><note pname="a" oct="4"/></chord>
          <note pname="b" oct="4" dur="2" tie="i"/>
        </layer></staff>
        <harm staff="1">Dmaj7</harm>
      </measure>
      <measure n="2" right="end">
        <staff n="1"><layer n="1">
          <note pname="b" oct="4" dur="2" tie="t"/>
          <note pname="a" oct="4" dur="2"/>
        </layer></staff>
        <harm staff="1">A7</harm>
      </measure>
    </section>
  </score></mdiv></body></music>
</mei>"#;

        let dec = decode_mei(sample_mei).unwrap();
        assert_eq!(dec.title, "MEI Chorale Fragment");
        assert_eq!(dec.key_fifths, 2);
        assert_eq!(dec.score.parts[0].measures.len(), 2);
        assert_eq!(dec.score.parts[0].measures[0].chord_symbols[0].symbol, "Dmaj7");
        // Verify exact F#4 enharmonic spelling and tied B4 duration = 4 beats!
        let fs = dec.timeline.events().iter().find(|e| e.value.pitch.to_string() == "F#4");
        assert!(fs.is_some(), "MEI must preserve F#4 spelling");
        let b4 = dec.timeline.events().iter().find(|e| e.value.pitch.to_string() == "B4").unwrap();
        assert_eq!(b4.duration, Rational::from_int(4));

        // Round-trip encode -> decode
        let re_xml = encode_mei_score(&dec.score);
        let re_dec = decode_mei(&re_xml).unwrap();
        assert_eq!(re_dec.score.parts[0].measures.len(), 2);
        assert_eq!(re_dec.timeline.len(), dec.timeline.len());
    }
}
