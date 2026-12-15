use amadeus_io::{decode_kern, decode_midi_bytes, decode_musicxml, decode_romantext};

#[test]
fn midi_zero_ppq_header_returns_error_not_panic() {
    // Valid SMF header chunk "MThd" with length 6, format 0, 1 track, division = 0x0000 (ppq = 0)
    // followed by a minimal empty track chunk "MTrk"
    let bad_mid: &[u8] = &[
        b'M', b'T', b'h', b'd', 0, 0, 0, 6, // header chunk, len 6
        0, 0, // format 0
        0, 1, // 1 track
        0, 0, // ppq = 0!
        b'M', b'T', b'r', b'k', 0, 0, 0, 4, // track chunk, len 4
        0x00, 0xFF, 0x2F, 0x00, // End of Track
    ];
    let res = decode_midi_bytes(bad_mid);
    assert!(res.is_err(), "zero ppq MIDI must return Err, not panic");
    assert!(decode_midi_bytes(&[]).is_err());
    assert!(decode_midi_bytes(b"MThd\x00\x00").is_err());
}

#[test]
fn romantext_long_fractional_and_negative_beats_do_not_panic() {
    let text = "\
Title: Adversarial Test
Time Signature: 4/4
m1 C: I b2.12345678901234567890123456789 V
m2 b-1.5 IV b3.5 V7
";
    let score = decode_romantext(text).unwrap();
    assert!(!score.spans.is_empty());
    // Verify negative decimal `-1.5` wasn't miscomputed as `-0.5`
    let neg_span = score.spans.iter().find(|s| s.roman == "IV").unwrap();
    assert!((neg_span.beat - (-1.5)).abs() < 1e-6, "got {}", neg_span.beat);
}

#[test]
fn kern_adversarial_repeated_letters_and_accidentals_do_not_overflow() {
    let long_letters = "c".repeat(40_000);
    let long_sharps = "#".repeat(40_000);
    let kern = format!("**kern\n*M4/4\n4{long_letters}{long_sharps}\n*-\n");
    // Must not panic on i16 overflow (either Ok with clamped values or clean Err)
    let _ = decode_kern(&kern);
    assert!(decode_kern("").is_err());
    assert!(decode_kern("**kern\n*-\n").is_err());
}

#[test]
fn musicxml_malformed_inputs_return_error() {
    assert!(decode_musicxml("").is_err());
    assert!(decode_musicxml("<score-partwise><part><measure><note><pitch><step>C</step>").is_err());
    assert!(decode_musicxml("<score-partwise><part><measure><attributes><divisions>0</divisions></attributes></measure></part></score-partwise>").is_err());
}
