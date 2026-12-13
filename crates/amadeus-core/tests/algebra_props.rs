use amadeus_core::{Interval, PCSet, Pitch, SpelledPitchClass};
use proptest::prelude::*;

proptest! {
    #[test]
    fn sl2z_roundtrip_step_alter_octave(
        step in 0u8..=6,
        alter in -5i16..=5,
        octave in -2i16..=12,
    ) {
        let p = Pitch::from_step_alter_octave(step, alter, octave).unwrap();
        prop_assert_eq!(p.step(), step);
        prop_assert_eq!(p.alter(), alter);
        prop_assert_eq!(p.octave(), octave);
        let reparsed: Pitch = p.to_string().parse().unwrap();
        prop_assert_eq!(reparsed, p);
    }

    #[test]
    fn pitch_interval_abelian_group_axioms(
        f1 in -20i16..=20,
        o1 in -5i16..=10,
        df1 in -15i16..=15,
        do1 in -3i16..=3,
        df2 in -15i16..=15,
        do2 in -3i16..=3,
    ) {
        let p = Pitch::from_coords(f1, o1);
        let i1 = Interval::from_coords(df1, do1);
        let i2 = Interval::from_coords(df2, do2);

        // Associativity
        prop_assert_eq!((p + i1) + i2, p + (i1 + i2));
        // Identity
        prop_assert_eq!(p + Interval::P1, p);
        // Inverse
        prop_assert_eq!(i1 + (-i1), Interval::P1);
        // Subtraction recovers displacement
        let q = p + i1;
        prop_assert_eq!(q - p, i1);
        prop_assert_eq!(p + (q - p), q);
    }

    #[test]
    fn enharmonic_respell_preserves_semitones(
        step in 0u8..=6,
        alter in -2i16..=2,
        octave in 0i16..=8,
        k in -2i16..=2,
    ) {
        let p = Pitch::from_step_alter_octave(step, alter, octave).unwrap();
        let q = p.respell(k);
        prop_assert!(p.is_enharmonic(q));
        prop_assert_eq!(p.semitones(), q.semitones());
        prop_assert_eq!(q.respell(-k), p);
    }

    #[test]
    fn pcset_transposition_invariance(mask in 1u16..=0x0FFF, t in -12i8..=12) {
        let s = PCSet::from_mask(mask);
        let st = s.transpose(t);
        prop_assert_eq!(s.len(), st.len());
        prop_assert_eq!(s.prime_form(), st.prime_form());
        prop_assert_eq!(s.interval_vector(), st.interval_vector());
    }

    #[test]
    fn spc_parse_display_roundtrip(fifths in -20i16..=25) {
        let spc = SpelledPitchClass::from_fifths(fifths);
        let reparsed: SpelledPitchClass = spc.to_string().parse().unwrap();
        prop_assert_eq!(reparsed, spc);
    }
}
