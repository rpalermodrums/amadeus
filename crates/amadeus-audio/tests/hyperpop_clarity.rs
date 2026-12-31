//! End-to-end: synthesized diamond plucks measured by the soundstage clarity analyzer.

use std::f64::consts::TAU;

use amadeus_audio::{
    analyze_soundstage_clarity, synthesize_diamond_pluck_chord, synthesize_diamond_pluck_note,
    synthesize_diamond_pluck_progression, synthesize_glass_chime, ClarityFlag,
    DiamondProgressionConfig, DiamondSawPluckParams, GlassChimeParams, PluckRole, StereoBuffer,
    VocalReference,
};
use amadeus_core::Chord;

fn flip_right(buf: &StereoBuffer) -> StereoBuffer {
    let mut out = buf.clone();
    for f in out.samples.chunks_exact_mut(2) {
        f[1] = -f[1];
    }
    out
}

#[test]
fn rendered_chord_is_mono_safe_clean_and_wide_in_the_air() {
    let p = DiamondSawPluckParams::default();
    let buf = synthesize_diamond_pluck_chord(&p, &[110.0, 164.81, 220.0, 277.18, 329.63], 1.2).unwrap();
    let rep = analyze_soundstage_clarity(&buf, None).unwrap();
    assert!(rep.mono_phase_correlation > 0.35, "{rep:?}");
    // Upper tones add some wide low harmonics, but the chest voice keeps the lows coherent.
    assert!(rep.low_band_phase_correlation > 0.7, "{rep:?}");
    assert!(!rep.flags.contains(&ClarityFlag::MonoCollapseRisk));
    assert!(!rep.flags.contains(&ClarityFlag::OutOfPhase));
    assert!(rep.mono_fold_loss_db > -3.0);
    assert!(rep.stereo_air_width_db > -25.0 && rep.stereo_air_width_db < 25.0);
}

#[test]
fn polarity_flipped_render_is_flagged_out_of_phase() {
    let p = DiamondSawPluckParams::default();
    let buf = synthesize_diamond_pluck_chord(&p, &[130.81, 196.0, 261.63], 0.6).unwrap();
    // Only the chest voice is mono-focused; flipping one channel's polarity must be caught.
    let rep = analyze_soundstage_clarity(&flip_right(&buf), None).unwrap();
    assert!(rep.mono_phase_correlation < 0.0, "{rep:?}");
    assert!(rep.low_band_phase_correlation < 0.0);
    assert!(rep.flags.contains(&ClarityFlag::OutOfPhase));
    assert!(rep.flags.contains(&ClarityFlag::MonoCollapseRisk));
}

#[test]
fn chest_voice_is_narrower_than_wide_upper_unison_at_every_register_we_use() {
    let p = DiamondSawPluckParams::default();
    for f in [98.0, 130.81, 164.81] {
        let chest = synthesize_diamond_pluck_note(&p, f, PluckRole::Chest, 0.5).unwrap();
        let upper = synthesize_diamond_pluck_note(&p, f * 2.0, PluckRole::Upper, 0.5).unwrap();
        let c = analyze_soundstage_clarity(&chest, None).unwrap();
        let u = analyze_soundstage_clarity(&upper, None).unwrap();
        assert!(c.mono_phase_correlation > 0.85, "chest {f}: {c:?}");
        assert!(u.mono_phase_correlation < c.mono_phase_correlation, "upper {f}: {u:?}");
    }
}

#[test]
fn progression_with_coda_chime_stays_finite_and_unclipped_at_several_rates() {
    let chords: Vec<Chord> = ["Dm7", "G7", "Cmaj7"].iter().map(|s| s.parse().unwrap()).collect();
    for sr in [22_050_u32, 44_100, 48_000] {
        let mut cfg = DiamondProgressionConfig { bpm: 200.0, beats_per_chord: 1.0, ..Default::default() };
        cfg.pluck.sample_rate = sr;
        cfg.chime.sample_rate = sr;
        let buf = synthesize_diamond_pluck_progression(&chords, &cfg).unwrap();
        assert_eq!(buf.sample_rate, sr);
        let peak = buf.samples.iter().fold(0.0_f32, |a, s| a.max(s.abs()));
        assert!(buf.samples.iter().all(|s| s.is_finite()));
        assert!(peak > 0.1 && peak <= 0.89 + 1e-6, "sr={sr} peak={peak}");
    }
    let mut cfg = DiamondProgressionConfig::default();
    cfg.chime.sample_rate = 48_000;
    assert!(synthesize_diamond_pluck_progression(&chords, &cfg).is_err());
}

#[test]
fn glass_chime_is_finite_for_the_whole_useful_range() {
    let p = GlassChimeParams::default();
    for f in [110.0, 440.0, 1046.5, 2093.0, 4186.0, 7900.0] {
        let b = synthesize_glass_chime(&p, f, 0.3).unwrap();
        assert!(b.samples.iter().all(|s| s.is_finite() && s.abs() <= 0.89 + 1e-6), "f={f}");
    }
    assert!(synthesize_glass_chime(&p, 10.0, 0.3).is_err());
    assert!(synthesize_glass_chime(&GlassChimeParams { mod_ratio: -1.0, ..p }, 440.0, 0.3).is_err());
}

#[test]
fn muddy_plus_masking_scenario_is_reported_end_to_end() {
    // Backing bus: lots of 250-400 Hz and 1-3 kHz against a vocal stem in the pocket.
    let sr = 44_100_u32;
    let n = sr as usize;
    let synth = |parts: &[(f64, f64)]| {
        let mut samples = Vec::with_capacity(2 * n);
        for i in 0..n {
            let t = i as f64 / f64::from(sr);
            let v: f64 = parts.iter().map(|&(f, a)| a * (TAU * f * t).sin()).sum();
            samples.push(v as f32);
            samples.push(v as f32);
        }
        StereoBuffer { sample_rate: sr, samples }
    };
    let backing = synth(&[(80.0, 0.1), (280.0, 0.3), (350.0, 0.3), (1200.0, 0.3), (2600.0, 0.3), (9000.0, 0.02)]);
    let vocal = synth(&[(1600.0, 0.15), (2300.0, 0.1)]);
    let rep = analyze_soundstage_clarity(&backing, Some(VocalReference::Stem(&vocal))).unwrap();
    assert!(rep.low_mid_mud_ratio_db > -6.0, "{rep:?}");
    assert!(rep.vocal_pocket_masking_db.unwrap() > -6.0, "{rep:?}");
    assert!(rep.flags.contains(&ClarityFlag::LowMidMud));
    assert!(rep.flags.contains(&ClarityFlag::VocalPocketMasking));
}
