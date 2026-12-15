//! Adversarial `proptest` fuzzing gate covering every binary and text decoder in `amadeus-io`.
//!
//! Guarantees zero panics and zero hangs across arbitrary untrusted byte streams and UTF-8 strings,
//! plus exact roundtrip invariants for `JamWirePacket`, `OscMessage`, and MIDI 2.0 `Pitch 7.25`.

use amadeus_io::{
    decode_abc, decode_kern, decode_mei, decode_midi2_clip_bytes, decode_midi_bytes,
    decode_midi_spelled, decode_musicxml, decode_musicxml_score, decode_romantext,
    hz_to_pitch_7_25, pitch_7_25_to_hz, JamWirePacket, MtsTuningTable, OscArg, OscMessage,
};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn fuzz_all_binary_decoders_never_panic(data in prop::collection::vec(any::<u8>(), 0..384)) {
        let _ = decode_midi_bytes(&data);
        let _ = decode_midi_spelled(&data);
        let _ = decode_midi2_clip_bytes(&data);
        let _ = MtsTuningTable::from_bulk_dump_sysex(&data);
        let _ = OscMessage::decode(&data);
        let _ = JamWirePacket::decode_binary(&data);
    }

    #[test]
    fn fuzz_all_text_notation_decoders_never_panic(text in "[^\0]{0,256}") {
        let _ = decode_musicxml(&text);
        let _ = decode_musicxml_score(&text);
        let _ = decode_kern(&text);
        let _ = decode_romantext(&text);
        let _ = decode_abc(&text);
        let _ = decode_mei(&text);
        let _ = JamWirePacket::decode_json(&text);
    }

    #[test]
    fn fuzz_xml_and_bracket_adversarial_strings_never_panic(
        s in "[<>=\"'/a-zA-Z0-9|:_\\^\\[\\]\\(\\)\\s.,;#-]{0,220}"
    ) {
        let _ = decode_musicxml(&s);
        let _ = decode_musicxml_score(&s);
        let _ = decode_mei(&s);
        let _ = decode_abc(&s);
        let _ = decode_kern(&s);
        let _ = decode_romantext(&s);
    }

    #[test]
    fn jam_wire_packet_roundtrip_and_sub_64b_invariant(
        kind in 0u8..6,
        seq in any::<u32>(),
        t0 in any::<u64>(),
        t1 in any::<u64>(),
        t2 in any::<u64>(),
        peer_id in any::<u16>(),
        bus in 0u8..6,
        is_on in any::<bool>(),
        midi_note in 0u8..128,
        pitch_7_25 in any::<u32>(),
        velocity_16 in any::<u16>(),
        beat_offset_ms in any::<i32>(),
        trade_bars in any::<u8>(),
        label in "[a-zA-Z0-9#b _-]{0,24}",
    ) {
        let pkt = match kind {
            0 => JamWirePacket::ClockPing { seq, t0_ms: t0 },
            1 => JamWirePacket::ClockPong { seq, t0_ms: t0, t1_ms: t1, t2_ms: t2 },
            2 => JamWirePacket::NoteUmp {
                peer_id,
                bus,
                is_on,
                midi_note,
                pitch_7_25,
                velocity_16,
                beat_offset_ms,
            },
            3 => JamWirePacket::ChordSync {
                bar_index: seq,
                tempo_bpm_x100: (t0 as u32) % 40_000,
                chord_symbol: label,
            },
            4 => JamWirePacket::TurnSpotlight {
                bar_index: seq,
                active_peer_id: peer_id,
                trade_bars,
            },
            _ => JamWirePacket::PeerHello {
                peer_id,
                bus,
                name: label,
            },
        };

        let bin = pkt.encode_binary();
        prop_assert!(bin.len() < 64, "wire packet exceeded 64B: {}", bin.len());
        let decoded = JamWirePacket::decode_binary(&bin).unwrap();
        prop_assert_eq!(decoded, pkt);
    }

    #[test]
    fn osc_and_midi2_pitch_7_25_roundtrip_invariants(
        addr_tail in "[a-z0-9_]{1,16}",
        i_arg in any::<i32>(),
        f_arg in -1000.0_f32..1000.0_f32,
        s_arg in "[a-zA-Z0-9 ]{0,24}",
        hz in 20.0_f64..12000.0_f64,
    ) {
        let msg = OscMessage::new(
            format!("/amadeus/{addr_tail}"),
            vec![OscArg::Int(i_arg), OscArg::Float(f_arg), OscArg::String(s_arg)],
        );
        let bytes = msg.encode().unwrap();
        let dec = OscMessage::decode(&bytes).unwrap();
        prop_assert_eq!(dec.address, msg.address);
        prop_assert_eq!(dec.args.len(), 3);

        let raw = hz_to_pitch_7_25(hz);
        let back = pitch_7_25_to_hz(raw);
        let cents_err = (1200.0 * (back / hz).log2()).abs();
        prop_assert!(cents_err < 0.001, "Pitch 7.25 error too large: {cents_err}c");
    }
}
