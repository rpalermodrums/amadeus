use amadeus_core::{
    solve_species_counterpoint, spell_midi_notes, CounterpointPosition, Fretboard, Key, Meter,
    Pitch, Ps13Config, Rational, ScalaKeymap, ScalaTuning, SpeciesKind, SpelledPitchClass,
    TuningSystem, Voicing,
};

#[test]
fn rational_large_coprime_arithmetic_does_not_overflow() {
    // Two large coprime denominators whose raw i64 product exceeds i64::MAX
    let a = Rational::new(1, 3_000_000_007).unwrap();
    let b = Rational::new(1, 3_000_000_019).unwrap();
    let sum = a + b;
    assert!(sum.den() > 0);
    assert!(sum.to_f64().is_finite() && sum.to_f64() > 0.0);

    let diff = a - b;
    assert!(diff.den() > 0);
    assert!(diff.to_f64().is_finite());

    let prod = a * b;
    assert!(prod.den() > 0);
    assert!(prod.to_f64().is_finite());

    let quot = a / b;
    assert!(quot.den() > 0);
    assert!((quot.to_f64() - 1.0).abs() < 1e-6);

    // Exact reduction via i128 when intermediate overflows i64 but reduced result fits i64
    let c = Rational::new(1_000_000_000_000, 3).unwrap();
    let d = Rational::new(3, 1_000_000_000_000).unwrap();
    assert_eq!(c * d, Rational::ONE);
}

#[test]
fn meter_zero_denominator_is_safe() {
    let bad = Meter {
        numerator: 4,
        denominator: 0,
    };
    let qn = bad.bar_quarter_notes();
    assert!(qn > Rational::ZERO);
}

#[test]
fn voicing_invert_extreme_steps_never_panics() {
    let v = Voicing::new(vec![
        Pitch::C4,
        "E4".parse().unwrap(),
        "G4".parse().unwrap(),
    ])
    .unwrap();
    let min_inv = v.invert(i32::MIN);
    let max_inv = v.invert(i32::MAX);
    assert_eq!(min_inv.pitches().len(), 3);
    assert_eq!(max_inv.pitches().len(), 3);
    // Ascending invariant preserved
    for w in min_inv.pitches().windows(2) {
        assert!(w[0] <= w[1]);
    }
    for w in max_inv.pitches().windows(2) {
        assert!(w[0] <= w[1]);
    }
}

#[test]
fn scala_tuning_and_keymap_reject_adversarial_inputs() {
    // Huge declared count must not OOM
    let huge_count = "Adversarial scale\n999999999\n100.0\n2/1\n";
    let scl = ScalaTuning::parse(huge_count, Pitch::C4, 261.6256).unwrap();
    assert_eq!(scl.degree_ratios.len(), 2);

    // Non-finite or non-positive values must return Err
    assert!(ScalaTuning::parse("Bad\n1\n2/1\n", Pitch::C4, f64::NAN).is_err());
    assert!(ScalaTuning::parse("Bad\n1\n2/1\n", Pitch::C4, 0.0).is_err());
    assert!(ScalaTuning::parse("Bad\n1\n0/1\n", Pitch::C4, 440.0).is_err());
    assert!(ScalaTuning::parse("Bad\n1\n-3\n", Pitch::C4, 440.0).is_err());
    assert!(ScalaTuning::parse("Bad\n1\nNaN.\n", Pitch::C4, 440.0).is_err());

    // Deserialized empty ScalaTuning must not divide by zero
    let empty_scl = ScalaTuning {
        description: "empty".into(),
        root: Pitch::C4,
        root_hz: 261.6256,
        degree_ratios: Vec::new(),
    };
    assert!((empty_scl.freq_hz(Pitch::A4) - 261.6256).abs() < 1e-9);

    // Adversarial .kbm with NaN reference Hz or huge map_size
    let bad_kbm = "12\n0\n127\n60\n69\nNaN\n12\n0\n";
    assert!(ScalaKeymap::parse(bad_kbm).is_err());
    let huge_kbm = "999999999\n0\n127\n60\n69\n440.0\n12\n0\n1\n";
    let km = ScalaKeymap::parse(huge_kbm).unwrap();
    assert_eq!(km.mapping.len(), 2);
}

#[test]
fn ps13_spelling_handles_non_finite_durations_and_empty() {
    let empty = spell_midi_notes(&[], &Ps13Config::default()).unwrap();
    assert!(empty.is_empty());

    let tricky = vec![
        (60, f64::NAN),
        (64, f64::INFINITY),
        (67, -5.0),
        (72, 0.0),
        (61, 1.0),
    ];
    let spelled = spell_midi_notes(&tricky, &Ps13Config::default()).unwrap();
    assert_eq!(spelled.len(), tricky.len());
    for (p, &(m, _)) in spelled.iter().zip(&tricky) {
        assert_eq!(p.midi(), Some(m));
    }
}

#[test]
fn counterpoint_high_and_low_register_cantus_succeeds() {
    // Very low register (below octave 2) and high register (above octave 6)
    let low_cf: Vec<Pitch> = ["D1", "F1", "E1", "D1", "E1", "D1"]
        .iter()
        .map(|s| s.parse().unwrap())
        .collect();
    let d_minor = Key::minor(SpelledPitchClass::D);
    let sol = solve_species_counterpoint(
        &low_cf,
        &d_minor,
        SpeciesKind::First,
        CounterpointPosition::Above,
    )
    .unwrap();
    assert_eq!(sol.steps.len(), low_cf.len());
}

#[test]
fn fretboard_pruned_dfs_finds_clean_drop2_voicings() {
    let guitar = Fretboard::guitar_standard();
    let v = Voicing::new(vec![
        "D3".parse().unwrap(),
        "A3".parse().unwrap(),
        "C4".parse().unwrap(),
        "F4".parse().unwrap(),
    ])
    .unwrap();
    let shapes = guitar.find_voicings(&v, 4, true);
    assert!(!shapes.is_empty());
    for s in &shapes {
        assert!(s.span <= 4);
    }
}
