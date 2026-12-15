use amadeus_audio::{render_timeline, AuditionConfig, DrumGroove, StereoBuffer, SynthPatch};
use amadeus_core::{EqualTemperament, Pitch, Rational, TimedEvent, Timeline};
use amadeus_io::NoteEvent;

#[test]
fn audio_renderer_handles_nan_zero_sr_and_negative_tail_safely() {
    let tl = Timeline::from_events(vec![
        TimedEvent::new(Rational::ZERO, Rational::ONE, NoteEvent::new(Pitch::C4, 96)),
        TimedEvent::new(
            Rational::ONE,
            Rational::ONE,
            NoteEvent::new("E4".parse().unwrap(), 90),
        ),
    ]);
    let cfg = AuditionConfig {
        bpm: f64::NAN,
        swing_ratio: f64::INFINITY,
        strum_ms: f64::NAN,
        melody_boost_db: f64::NAN,
        voice_mask: None,
        sample_rate: 0,
        tail_seconds: -5.0,
        patch: SynthPatch::ElectricPiano,
        solo_patch: None,
        upright_bass_voice0: false,
        swing_drums: false,
        drum_groove: DrumGroove::Swing,
        min_total_beats: Some(f64::NAN),
        room_ambience: true,
        ..AuditionConfig::default()
    };
    let buf = render_timeline(&tl, &cfg, &EqualTemperament::default());
    assert!(buf.sample_rate >= 8_000);
    assert!(!buf.samples.is_empty());
    assert!(buf.samples.iter().all(|s| s.is_finite() && s.abs() <= 1.0));

    let zero_sr_buf = StereoBuffer {
        sample_rate: 0,
        samples: vec![0.0; 100],
    };
    assert_eq!(zero_sr_buf.duration_seconds(), 0.0);
}

#[test]
fn all_synth_patches_and_drums_render_finite_bounded_audio() {
    let patches = [
        SynthPatch::ElectricPiano,
        SynthPatch::WarmPiano,
        SynthPatch::UprightBass,
        SynthPatch::TenorSax,
        SynthPatch::MutedTrumpet,
        SynthPatch::JazzGuitar,
        SynthPatch::Vibraphone,
    ];
    let tl = Timeline::from_events(vec![
        TimedEvent::new(
            Rational::ZERO,
            Rational::from_int(2),
            NoteEvent::new("C3".parse().unwrap(), 92).with_voice(0),
        ),
        TimedEvent::new(
            Rational::ZERO,
            Rational::from_int(2),
            NoteEvent::new("E4".parse().unwrap(), 88).with_voice(1),
        ),
        TimedEvent::new(
            Rational::from_int(2),
            Rational::from_int(2),
            NoteEvent::new("G4".parse().unwrap(), 94).with_voice(5),
        ),
    ]);
    let et = EqualTemperament::default();
    let grooves = [
        DrumGroove::Swing,
        DrumGroove::Bossa,
        DrumGroove::BoomBap,
        DrumGroove::BalladBrushes,
    ];
    for (idx, patch) in patches.into_iter().enumerate() {
        let cfg = AuditionConfig {
            bpm: 132.0,
            swing_ratio: 0.62,
            sample_rate: 22_050,
            tail_seconds: 0.3,
            patch,
            solo_patch: Some(patch),
            upright_bass_voice0: false,
            swing_drums: true,
            drum_groove: grooves[idx % grooves.len()],
            room_ambience: true,
            ..AuditionConfig::default()
        };
        let buf = render_timeline(&tl, &cfg, &et);
        assert!(
            buf.samples.iter().all(|s| s.is_finite() && s.abs() <= 1.0),
            "non-finite or clipped sample for {patch:?}"
        );
        assert!(buf.rms() > 1e-4, "silent render for {patch:?}");
    }
}
