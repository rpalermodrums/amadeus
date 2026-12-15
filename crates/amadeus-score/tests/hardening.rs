use amadeus_core::{Meter, Pitch, Rational, TimedEvent, Timeline};
use amadeus_score::{
    Barline, ChordSymbolItem, Hairpin, Measure, NavigationMark, Part, Score, ScoreItem, ScoreNote,
    SlurMark, TupletSpec, Voice,
};

#[test]
fn score_unrolls_repeats_voltas_and_ds_al_coda() {
    let note_meas = |num: u32, p: &str, barline: Barline, repeat_start: bool, volta: Option<u8>, nav: Vec<NavigationMark>| Measure {
        number: num,
        attributes: None,
        voices: vec![Voice {
            id: "1".into(),
            items: vec![ScoreItem::Note {
                pitch: p.parse().unwrap(),
                duration: Rational::from_int(4),
                velocity: 88,
                tie: None,
                dynamic: None,
                articulations: Vec::new(),
                tuplet: Some(TupletSpec::TRIPLET),
                slur: Some(SlurMark::Start),
                lyric: Some(format!("m{num}")),
            }],
        }],
        barline,
        repeat_start,
        volta,
        navigation: nav,
        chord_symbols: vec![ChordSymbolItem {
            offset_qn: Rational::ZERO,
            symbol: "Cmaj7".into(),
        }],
        hairpins: vec![Hairpin::CrescendoStart],
    };

    // 4-measure repeat form: |: M1(C4) | [1 M2(D4) :| [2 M3(E4) | M4(G4)
    // Unrolled performance order MUST be: C4, D4, C4, E4, G4 (5 measures)!
    let score = Score {
        title: "Volta Repeat".into(),
        composer: None,
        parts: vec![Part {
            id: "P1".into(),
            name: "Lead".into(),
            instrument: None,
            measures: vec![
                note_meas(1, "C4", Barline::Regular, true, None, vec![]),
                note_meas(2, "D4", Barline::RepeatEnd, false, Some(1), vec![]),
                note_meas(3, "E4", Barline::Regular, false, Some(2), vec![]),
                note_meas(4, "G4", Barline::Final, false, None, vec![]),
            ],
        }],
    };
    let unrolled = score.unroll_repeats();
    let pitches: Vec<String> = unrolled
        .to_timeline()
        .events()
        .iter()
        .map(|e| e.value.pitch.to_string())
        .collect();
    assert_eq!(pitches, vec!["C4", "D4", "C4", "E4", "G4"]);
    assert_eq!(unrolled.parts[0].measures.len(), 5);

    // D.S. al Coda form: M1(C4) | [Segno] M2(D4, ToCoda) | M3(E4, DalSegno) | [Coda] M4(G4)
    // Unrolled: C4 -> D4 -> E4 -> (D.S.) D4 -> (ToCoda) G4 (5 measures)!
    let ds_score = Score {
        title: "DS al Coda".into(),
        composer: None,
        parts: vec![Part {
            id: "P1".into(),
            name: "Lead".into(),
            instrument: None,
            measures: vec![
                note_meas(1, "C4", Barline::Regular, false, None, vec![]),
                note_meas(
                    2,
                    "D4",
                    Barline::Regular,
                    false,
                    None,
                    vec![NavigationMark::Segno, NavigationMark::ToCoda],
                ),
                note_meas(
                    3,
                    "E4",
                    Barline::Double,
                    false,
                    None,
                    vec![NavigationMark::DalSegno],
                ),
                note_meas(
                    4,
                    "G4",
                    Barline::Final,
                    false,
                    None,
                    vec![NavigationMark::Coda],
                ),
            ],
        }],
    };
    let ds_unrolled = ds_score.unroll_repeats();
    let ds_pitches: Vec<String> = ds_unrolled
        .to_timeline()
        .events()
        .iter()
        .map(|e| e.value.pitch.to_string())
        .collect();
    assert_eq!(ds_pitches, vec!["C4", "D4", "E4", "D4", "G4"]);
}

#[test]
fn score_from_empty_timeline_and_zero_meter_never_panics() {
    let empty: Timeline<ScoreNote> = Timeline::from_events(Vec::new());
    let score = Score::from_timeline("Empty", &empty, Meter::COMMON, 0, 120.0);
    assert_eq!(score.parts.len(), 1);
    assert_eq!(score.parts[0].measures.len(), 1);

    // Zero denominator meter deserialized from untrusted JSON must not divide by zero
    let bad_meter = Meter {
        numerator: 0,
        denominator: 0,
    };
    let score_bad = Score::from_timeline("BadMeter", &empty, bad_meter, 0, 120.0);
    assert_eq!(score_bad.parts.len(), 1);
    assert!(!score_bad.parts[0].measures.is_empty());
}

#[test]
fn score_skips_zero_duration_and_ties_cross_bar_notes() {
    let events = vec![
        TimedEvent::new(Rational::ZERO, Rational::ZERO, ScoreNote::new(Pitch::C4, 80)),
        TimedEvent::new(
            Rational::from_int(3),
            Rational::from_int(3),
            ScoreNote::new("E4".parse().unwrap(), 90),
        ),
    ];
    let tl = Timeline::from_events(events);
    let score = Score::from_timeline("CrossBar", &tl, Meter::COMMON, 0, 120.0);
    assert_eq!(score.parts[0].measures.len(), 2);
}
