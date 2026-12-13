//! LilyPond (`.ly`) notation emitter preserving exact pitch spelling and chord stacks.

use amadeus_core::{Meter, Pitch, Rational, Timeline};

use crate::NoteEvent;

/// Format a `Pitch` in absolute LilyPond syntax (`C4 -> c'`, `F#3 -> fis`, `Bb4 -> bes'`).
pub fn pitch_to_lilypond(p: Pitch) -> String {
    let base = p.letter().to_ascii_lowercase();
    let alt = p.alter();
    let acc = if alt > 0 {
        "is".repeat(alt as usize)
    } else if alt < 0 {
        "es".repeat((-alt) as usize)
    } else {
        String::new()
    };
    let oct_diff = p.octave() - 3;
    let oct_marks = if oct_diff > 0 {
        "'".repeat(oct_diff as usize)
    } else if oct_diff < 0 {
        ",".repeat((-oct_diff) as usize)
    } else {
        String::new()
    };
    format!("{base}{acc}{oct_marks}")
}

fn duration_to_lilypond(dur_qn: Rational) -> &'static str {
    let f = dur_qn.to_f64();
    if (f - 4.0).abs() < 0.05 {
        "1"
    } else if (f - 3.0).abs() < 0.05 {
        "2."
    } else if (f - 2.0).abs() < 0.05 {
        "2"
    } else if (f - 1.5).abs() < 0.05 {
        "4."
    } else if (f - 1.0).abs() < 0.05 {
        "4"
    } else if (f - 0.75).abs() < 0.05 {
        "8."
    } else if (f - 0.5).abs() < 0.05 {
        "8"
    } else if (f - 0.25).abs() < 0.05 {
        "16"
    } else {
        "4"
    }
}

/// Emit a complete, compilable LilyPond (`.ly`) score for a `Timeline<NoteEvent>`.
pub fn encode_lilypond(
    timeline: &Timeline<NoteEvent>,
    title: &str,
    meter: Meter,
    bpm: u16,
) -> String {
    let mut out = String::new();
    out.push_str("\\version \"2.24.0\"\n");
    out.push_str(&format!("\\header {{ title = \"{}\" }}\n", title.replace('"', "\\\"")));
    out.push_str("\\score {\n  \\new Staff {\n");
    out.push_str(&format!("    \\time {}/{}\n", meter.numerator, meter.denominator));
    out.push_str(&format!("    \\tempo 4 = {bpm}\n    "));

    let events = timeline.events();
    let mut i = 0;
    let mut cursor = Rational::ZERO;
    while i < events.len() {
        let onset = events[i].onset;
        if onset > cursor {
            out.push_str(&format!("r{} ", duration_to_lilypond(onset - cursor)));
        }
        let mut j = i + 1;
        while j < events.len() && events[j].onset == onset {
            j += 1;
        }
        let dur_str = duration_to_lilypond(events[i].duration);
        if j - i == 1 {
            out.push_str(&format!("{}{} ", pitch_to_lilypond(events[i].value.pitch), dur_str));
        } else {
            let mut pitches: Vec<Pitch> = events[i..j].iter().map(|e| e.value.pitch).collect();
            pitches.sort();
            let names: Vec<String> = pitches.into_iter().map(pitch_to_lilypond).collect();
            out.push_str(&format!("<{}>{} ", names.join(" "), dur_str));
        }
        cursor = onset + events[i].duration;
        i = j;
    }

    out.push_str("\n  }\n  \\layout {}\n  \\midi {}\n}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lilypond_pitch_spelling() {
        assert_eq!(pitch_to_lilypond("C4".parse().unwrap()), "c'");
        assert_eq!(pitch_to_lilypond("F#3".parse().unwrap()), "fis");
        assert_eq!(pitch_to_lilypond("Bb4".parse().unwrap()), "bes'");
        assert_eq!(pitch_to_lilypond("G2".parse().unwrap()), "g,");
    }
}
