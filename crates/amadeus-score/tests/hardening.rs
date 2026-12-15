use amadeus_core::{Meter, Pitch, Rational, TimedEvent, Timeline};
use amadeus_score::{Score, ScoreNote};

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
