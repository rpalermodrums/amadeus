//! Adversarial `proptest` fuzzing gate covering every text/theory parser in `amadeus-core`.
//!
//! Guarantees zero panics and zero hangs across untrusted chord symbols, Roman numerals
//! (Classical & Jazz dialects), Scala `.scl`/`.kbm` tuning files, pitch/key/scale specs, and
//! figured-bass lines.

use std::str::FromStr;

use amadeus_core::{
    parse_figured_bass_line, Chord, Dialect, Key, Pitch, RomanNumeral, Scale, ScalaKeymap,
    ScalaTuning,
};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn fuzz_all_core_theory_parsers_never_panic(s in "[^\0]{0,160}") {
        let _ = Chord::from_str(&s);
        let _ = RomanNumeral::parse_with_dialect(&s, Dialect::Classical);
        let _ = RomanNumeral::parse_with_dialect(&s, Dialect::Jazz);
        let _ = Pitch::from_str(&s);
        let _ = Key::from_str(&s);
        let _ = Scale::parse(&s);
        let _ = parse_figured_bass_line(&s);
        let _ = ScalaTuning::parse(&s, Pitch::A4, 440.0);
        let _ = ScalaKeymap::parse(&s);
    }

    #[test]
    fn fuzz_structured_chord_and_roman_tokens_never_panic(
        tok in "[A-Ga-gIvV#b0-9/+°øΔmsuaditj,:@()-]{0,48}"
    ) {
        let _ = Chord::from_str(&tok);
        let _ = RomanNumeral::parse_with_dialect(&tok, Dialect::Classical);
        let _ = RomanNumeral::parse_with_dialect(&tok, Dialect::Jazz);
        let _ = parse_figured_bass_line(&tok);
    }

    #[test]
    fn fuzz_scala_scl_and_kbm_adversarial_lines_never_panic(
        scl in "[!0-9./ \n\t-]{0,200}"
    ) {
        let _ = ScalaTuning::parse(&scl, Pitch::A4, 440.0);
        let _ = ScalaKeymap::parse(&scl);
    }
}
