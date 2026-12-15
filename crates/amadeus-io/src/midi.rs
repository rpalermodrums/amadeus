//! Standard MIDI File (`.mid`) encoder and decoder built on `midly`.

use std::collections::HashMap;

use amadeus_core::{
    spell_midi_notes, Pitch, Ps13Config, Rational, SpellingPreference, TimedEvent, Timeline,
    TuningSystem,
};
use midly::num::{u14, u15, u24, u28, u4, u7};
use midly::{
    Format, Header, MetaMessage, MidiMessage, PitchBend, Smf, Timing, TrackEvent, TrackEventKind,
};
use serde::{Deserialize, Serialize};

use crate::IoError;

/// A single symbolic note event ready for MIDI export or audio auditioning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NoteEvent {
    pub pitch: Pitch,
    pub velocity: u8,
    pub channel: u8,
    pub voice_index: usize,
}

impl NoteEvent {
    pub const fn new(pitch: Pitch, velocity: u8) -> Self {
        Self {
            pitch,
            velocity,
            channel: 0,
            voice_index: 0,
        }
    }

    pub const fn with_voice(mut self, voice_index: usize) -> Self {
        self.voice_index = voice_index;
        self
    }

    pub const fn with_channel(mut self, channel: u8) -> Self {
        self.channel = channel;
        self
    }
}

/// Options controlling Standard MIDI File export.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MidiOptions {
    pub bpm: f64,
    pub ppq: u16,
    /// Eighth-note swing ratio (`0.50` = straight, `0.62` = medium swing, `0.667` = triplet).
    pub swing_ratio: f64,
    pub track_name: String,
}

impl Default for MidiOptions {
    fn default() -> Self {
        Self {
            bpm: 120.0,
            ppq: 480,
            swing_ratio: 0.5,
            track_name: "amadeus".to_string(),
        }
    }
}

/// Apply eighth-note swing mapping to a quarter-note beat time.
/// Maps integer beats identically and shifts fractional `0.5` to `swing_ratio`.
pub fn apply_swing_qn(qn: f64, swing_ratio: f64) -> f64 {
    let ratio = swing_ratio.clamp(0.5, 0.75);
    if (ratio - 0.5).abs() < 1e-6 {
        return qn;
    }
    let beat = qn.floor();
    let frac = qn - beat;
    let swung_frac = if frac <= 0.5 {
        (frac / 0.5) * ratio
    } else {
        ratio + ((frac - 0.5) / 0.5) * (1.0 - ratio)
    };
    beat + swung_frac
}

/// Encode a `Timeline<NoteEvent>` into Standard MIDI File (`.mid`) bytes.
pub fn encode_midi_bytes(
    timeline: &Timeline<NoteEvent>,
    opts: &MidiOptions,
) -> Result<Vec<u8>, IoError> {
    let ppq = opts.ppq.clamp(24, 9600);
    let bpm = opts.bpm.clamp(20.0, 400.0);
    let tempo_us = (60_000_000.0 / bpm).round() as u32;

    #[derive(Clone, Copy)]
    struct RawMsg {
        tick: u64,
        order: u8, // 0 = NoteOff, 1 = NoteOn (clean same-tick rearticulation)
        channel: u8,
        key: u8,
        vel: u8,
    }

    let mut raw: Vec<RawMsg> = Vec::with_capacity(timeline.len() * 2);
    for ev in timeline.events() {
        let Some(midi_key) = ev.value.pitch.midi() else {
            continue;
        };
        let start_qn = apply_swing_qn(ev.onset.to_f64(), opts.swing_ratio);
        let end_qn = apply_swing_qn(ev.end().to_f64(), opts.swing_ratio);
        let start_tick = (start_qn.max(0.0) * ppq as f64).round() as u64;
        let end_tick = (end_qn.max(start_qn + 0.01) * ppq as f64).round() as u64;
        let ch = ev.value.channel.min(15);
        let vel = ev.value.velocity.clamp(1, 127);

        raw.push(RawMsg {
            tick: start_tick,
            order: 1,
            channel: ch,
            key: midi_key,
            vel,
        });
        raw.push(RawMsg {
            tick: end_tick.max(start_tick + 1),
            order: 0,
            channel: ch,
            key: midi_key,
            vel: 0,
        });
    }

    raw.sort_by_key(|m| (m.tick, m.order, m.key));

    let track_name_bytes = opts.track_name.as_bytes();
    let mut track: Vec<TrackEvent<'_>> = Vec::with_capacity(raw.len() + 3);
    track.push(TrackEvent {
        delta: u28::new(0),
        kind: TrackEventKind::Meta(MetaMessage::TrackName(track_name_bytes)),
    });
    track.push(TrackEvent {
        delta: u28::new(0),
        kind: TrackEventKind::Meta(MetaMessage::Tempo(u24::new(tempo_us.min(0x00FF_FFFF)))),
    });

    let mut last_tick = 0u64;
    for msg in raw {
        let delta = msg.tick.saturating_sub(last_tick).min(0x0FFF_FFFF) as u32;
        last_tick = msg.tick;
        let midi_msg = if msg.order == 1 {
            MidiMessage::NoteOn {
                key: u7::new(msg.key),
                vel: u7::new(msg.vel),
            }
        } else {
            MidiMessage::NoteOff {
                key: u7::new(msg.key),
                vel: u7::new(0),
            }
        };
        track.push(TrackEvent {
            delta: u28::new(delta),
            kind: TrackEventKind::Midi {
                channel: u4::new(msg.channel),
                message: midi_msg,
            },
        });
    }
    track.push(TrackEvent {
        delta: u28::new(0),
        kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
    });

    let smf = Smf {
        header: Header {
            format: Format::SingleTrack,
            timing: Timing::Metrical(u15::new(ppq)),
        },
        tracks: vec![track],
    };

    let mut out = Vec::new();
    smf.write_std(&mut out)
        .map_err(|e| IoError::Midi(e.to_string()))?;
    Ok(out)
}

/// Decode Standard MIDI File bytes into `(bpm, Timeline<NoteEvent>)`.
pub fn decode_midi_bytes(bytes: &[u8]) -> Result<(f64, Timeline<NoteEvent>), IoError> {
    let smf = Smf::parse(bytes).map_err(|e| IoError::Midi(e.to_string()))?;
    let ppq = match smf.header.timing {
        Timing::Metrical(t) => t.as_int() as i64,
        Timing::Timecode(_, _) => {
            return Err(IoError::Midi("SMPTE timecode MIDI is not supported".into()))
        }
    };
    if ppq <= 0 {
        return Err(IoError::Midi(
            "MIDI header ticks_per_quarter must be positive".into(),
        ));
    }
    let mut bpm = 120.0;
    let mut events = Vec::new();

    for track in smf.tracks {
        let mut tick: i64 = 0;
        let mut active: HashMap<(u8, u8), (i64, u8)> = HashMap::new();
        for ev in track {
            tick += ev.delta.as_int() as i64;
            match ev.kind {
                TrackEventKind::Meta(MetaMessage::Tempo(us)) => {
                    let v = us.as_int();
                    if v > 0 {
                        bpm = 60_000_000.0 / v as f64;
                    }
                }
                TrackEventKind::Midi { channel, message } => {
                    let ch = channel.as_int();
                    match message {
                        MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => {
                            active.insert((ch, key.as_int()), (tick, vel.as_int()));
                        }
                        MidiMessage::NoteOff { key, .. }
                        | MidiMessage::NoteOn { key, .. } => {
                            if let Some((start, vel)) = active.remove(&(ch, key.as_int())) {
                                let dur = (tick - start).max(1);
                                let pitch = Pitch::from_midi(key.as_int(), SpellingPreference::Neutral)
                                    .map_err(|e| IoError::Midi(e.to_string()))?;
                                let onset = Rational::new(start, ppq).unwrap();
                                let duration = Rational::new(dur, ppq).unwrap();
                                events.push(TimedEvent::new(
                                    onset,
                                    duration,
                                    NoteEvent {
                                        pitch,
                                        velocity: vel,
                                        channel: ch,
                                        voice_index: 0,
                                    },
                                ));
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }

    Ok((bpm, Timeline::from_events(events)))
}

/// Decode Standard MIDI File bytes filtering out GM percussion (channel 9 / MIDI Ch 10)
/// for clean harmonic & melodic analysis.
pub fn decode_midi_pitched(bytes: &[u8]) -> Result<(f64, Timeline<NoteEvent>), IoError> {
    let (bpm, tl) = decode_midi_bytes(bytes)?;
    let pitched: Vec<TimedEvent<NoteEvent>> = tl
        .events()
        .iter()
        .filter(|e| e.value.channel != 9)
        .cloned()
        .collect();
    Ok((bpm, Timeline::from_events(pitched)))
}

/// Decode Standard MIDI File bytes (filtering GM percussion ch 9) and contextually spell
/// every pitched note using Meredith's `PS13s1` line-of-fifths pitch speller.
pub fn decode_midi_spelled(bytes: &[u8]) -> Result<(f64, Timeline<NoteEvent>), IoError> {
    let (bpm, tl) = decode_midi_pitched(bytes)?;
    let evs = tl.events();
    if evs.is_empty() {
        return Ok((bpm, tl));
    }
    let midi_notes: Vec<(u8, f64)> = evs
        .iter()
        .map(|ev| (ev.value.pitch.midi().unwrap_or(60), ev.duration.to_f64().max(0.05)))
        .collect();
    let spelled = spell_midi_notes(&midi_notes, &Ps13Config::default())
        .map_err(|e| IoError::Midi(e.to_string()))?;
    let new_events: Vec<TimedEvent<NoteEvent>> = evs
        .iter()
        .zip(spelled)
        .map(|(ev, p)| {
            let mut ne = ev.value;
            ne.pitch = p;
            TimedEvent::new(ev.onset, ev.duration, ne)
        })
        .collect();
    Ok((bpm, Timeline::from_events(new_events)))
}

/// Options controlling MIDI Polyphonic Expression (MPE) microtonal `.mid` export.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MpeOptions {
    pub midi: MidiOptions,
    /// Per-note pitch bend range in semitones (MPE standard default: `48`, resolution ±0.293 cents).
    pub bend_range_semitones: u8,
    /// Number of Lower Zone member channels (`1..=15`; channels `1..=member_channels`, 0-indexed).
    pub member_channels: u8,
}

impl Default for MpeOptions {
    fn default() -> Self {
        Self {
            midi: MidiOptions::default(),
            bend_range_semitones: 48,
            member_channels: 15,
        }
    }
}

/// Encode a `Timeline<NoteEvent>` into a microtonal MPE (MIDI Polyphonic Expression) Standard
/// MIDI File using any `TuningSystem` (5-Limit JI, Meantone, Well-Temperament, 19/31-EDO, Scala `.scl`).
///
/// Emits Lower Zone MCM RPN (`00 06`) on master channel 0, per-member Pitch Bend Sensitivity
/// RPN (`00 00`) on channels `1..=member_channels`, and collision-free per-note 14-bit pitch bends
/// strictly ordered before each note-on (`0=NoteOff, 1=PitchBend, 2=NoteOn`).
pub fn encode_mpe_midi_bytes(
    timeline: &Timeline<NoteEvent>,
    tuning: &dyn TuningSystem,
    opts: &MpeOptions,
) -> Result<Vec<u8>, IoError> {
    let ppq = opts.midi.ppq.clamp(24, 9600);
    let bpm = opts.midi.bpm.clamp(20.0, 400.0);
    let tempo_us = (60_000_000.0 / bpm).round() as u32;
    let bend_range = opts.bend_range_semitones.clamp(1, 96);
    let num_members = opts.member_channels.clamp(1, 15);

    #[derive(Clone, Copy)]
    enum MpeKind {
        NoteOff { key: u8 },
        PitchBend { value: u16 },
        NoteOn { key: u8, vel: u8 },
    }
    #[derive(Clone, Copy)]
    struct RawMpeMsg {
        tick: u64,
        order: u8, // 0=NoteOff, 1=PitchBend, 2=NoteOn
        channel: u8,
        kind: MpeKind,
    }

    // Track free tick per member channel (1..=num_members) for collision-free round-robin allocation
    let mut chan_end_tick = vec![0u64; num_members as usize];
    let mut next_rr: usize = 0;

    let mut raw: Vec<RawMpeMsg> = Vec::with_capacity(timeline.len() * 3);

    for ev in timeline.events() {
        let hz = tuning.freq_hz(ev.value.pitch);
        if !hz.is_finite() || hz <= 0.0 {
            continue;
        }
        let midi_f = 69.0 + 12.0 * (hz / 440.0).log2();
        let base_key = midi_f.round().clamp(0.0, 127.0) as u8;
        let delta = midi_f - base_key as f64;
        let pb = (8192.0 + 8192.0 * (delta / bend_range as f64))
            .round()
            .clamp(0.0, 16383.0) as u16;

        let start_qn = apply_swing_qn(ev.onset.to_f64(), opts.midi.swing_ratio);
        let end_qn = apply_swing_qn(ev.end().to_f64(), opts.midi.swing_ratio);
        let start_tick = (start_qn.max(0.0) * ppq as f64).round() as u64;
        let end_tick = ((end_qn.max(start_qn + 0.01) * ppq as f64).round() as u64).max(start_tick + 1);
        let vel = ev.value.velocity.clamp(1, 127);

        // Find first free member channel starting from next_rr (fallback to earliest-ending channel)
        let mut chosen_slot = None;
        for step in 0..(num_members as usize) {
            let slot = (next_rr + step) % (num_members as usize);
            if chan_end_tick[slot] <= start_tick {
                chosen_slot = Some(slot);
                break;
            }
        }
        let slot = chosen_slot.unwrap_or_else(|| {
            chan_end_tick
                .iter()
                .enumerate()
                .min_by_key(|&(_, &t)| t)
                .map(|(i, _)| i)
                .unwrap_or(0)
        });
        chan_end_tick[slot] = end_tick;
        next_rr = (slot + 1) % (num_members as usize);
        let ch = (slot + 1) as u8; // Member channels are 1..=num_members (0-indexed)

        raw.push(RawMpeMsg {
            tick: start_tick,
            order: 1,
            channel: ch,
            kind: MpeKind::PitchBend { value: pb },
        });
        raw.push(RawMpeMsg {
            tick: start_tick,
            order: 2,
            channel: ch,
            kind: MpeKind::NoteOn { key: base_key, vel },
        });
        raw.push(RawMpeMsg {
            tick: end_tick,
            order: 0,
            channel: ch,
            kind: MpeKind::NoteOff { key: base_key },
        });
    }

    raw.sort_by_key(|m| (m.tick, m.order, m.channel));

    let track_name_bytes = opts.midi.track_name.as_bytes();
    let mut track: Vec<TrackEvent<'_>> = Vec::with_capacity(raw.len() + 64);
    track.push(TrackEvent {
        delta: u28::new(0),
        kind: TrackEventKind::Meta(MetaMessage::TrackName(track_name_bytes)),
    });
    track.push(TrackEvent {
        delta: u28::new(0),
        kind: TrackEventKind::Meta(MetaMessage::Tempo(u24::new(tempo_us.min(0x00FF_FFFF)))),
    });

    let push_cc = |track: &mut Vec<TrackEvent<'_>>, ch: u8, controller: u8, value: u8| {
        track.push(TrackEvent {
            delta: u28::new(0),
            kind: TrackEventKind::Midi {
                channel: u4::new(ch),
                message: MidiMessage::Controller {
                    controller: u7::new(controller),
                    value: u7::new(value),
                },
            },
        });
    };

    // Lower Zone MPE Configuration Message (MCM): Master Ch 0, RPN 00 06 = num_members
    push_cc(&mut track, 0, 101, 0);
    push_cc(&mut track, 0, 100, 6);
    push_cc(&mut track, 0, 6, num_members);

    // Per-member Pitch Bend Sensitivity RPN 00 00 = (bend_range semitones, 0 cents)
    for ch in 1..=num_members {
        push_cc(&mut track, ch, 101, 0);
        push_cc(&mut track, ch, 100, 0);
        push_cc(&mut track, ch, 6, bend_range);
        push_cc(&mut track, ch, 38, 0);
    }

    let mut last_tick = 0u64;
    for msg in raw {
        let delta = msg.tick.saturating_sub(last_tick).min(0x0FFF_FFFF) as u32;
        last_tick = msg.tick;
        let midi_msg = match msg.kind {
            MpeKind::NoteOff { key } => MidiMessage::NoteOff {
                key: u7::new(key),
                vel: u7::new(0),
            },
            MpeKind::PitchBend { value } => MidiMessage::PitchBend {
                bend: PitchBend(u14::new(value)),
            },
            MpeKind::NoteOn { key, vel } => MidiMessage::NoteOn {
                key: u7::new(key),
                vel: u7::new(vel),
            },
        };
        track.push(TrackEvent {
            delta: u28::new(delta),
            kind: TrackEventKind::Midi {
                channel: u4::new(msg.channel),
                message: midi_msg,
            },
        });
    }

    track.push(TrackEvent {
        delta: u28::new(0),
        kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
    });

    let smf = Smf {
        header: Header {
            format: Format::SingleTrack,
            timing: Timing::Metrical(u15::new(ppq)),
        },
        tracks: vec![track],
    };

    let mut out = Vec::new();
    smf.write_std(&mut out)
        .map_err(|e| IoError::Midi(e.to_string()))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use amadeus_core::{FiveLimitJI, SpelledEdo};

    #[test]
    fn midi_encode_decode_roundtrip() {
        let c4: Pitch = "C4".parse().unwrap();
        let e4: Pitch = "E4".parse().unwrap();
        let g4: Pitch = "G4".parse().unwrap();
        let tl = Timeline::from_events(vec![
            TimedEvent::new(Rational::ZERO, Rational::ONE, NoteEvent::new(c4, 96)),
            TimedEvent::new(Rational::ZERO, Rational::ONE, NoteEvent::new(e4, 90)),
            TimedEvent::new(Rational::ZERO, Rational::ONE, NoteEvent::new(g4, 92)),
        ]);
        let bytes = encode_midi_bytes(&tl, &MidiOptions { bpm: 140.0, ..Default::default() }).unwrap();
        assert!(bytes.starts_with(b"MThd"));

        let (bpm, decoded) = decode_midi_bytes(&bytes).unwrap();
        assert!((bpm - 140.0).abs() < 0.1);
        assert_eq!(decoded.len(), 3);
    }

    #[test]
    fn midi_spelled_uses_ps13_context() {
        // Encode a C# minor melody (where naive Neutral would spell Db/Eb/Ab!)
        let names = ["C#4", "D#4", "E4", "F#4", "G#4", "A4", "G#4", "F#4", "E4", "D#4", "C#4"];
        let evs: Vec<TimedEvent<NoteEvent>> = names
            .iter()
            .enumerate()
            .map(|(i, s)| {
                TimedEvent::new(
                    Rational::from_int(i as i64),
                    Rational::ONE,
                    NoteEvent::new(s.parse().unwrap(), 90),
                )
            })
            .collect();
        let bytes = encode_midi_bytes(&Timeline::from_events(evs), &MidiOptions::default()).unwrap();
        let (_, spelled_tl) = decode_midi_spelled(&bytes).unwrap();
        let got: Vec<String> = spelled_tl
            .events()
            .iter()
            .map(|e| e.value.pitch.to_string())
            .collect();
        assert_eq!(got, names);
    }

    #[test]
    fn mpe_midi_preserves_ji5_and_31edo_microtuning_within_035_cents() {
        // 1. 5-Limit JI C4-E4-G4 triad (E4 is -13.686 cents vs 12-TET!)
        let ji = FiveLimitJI::from_tonic(Pitch::C4, 440.0);
        let tl = Timeline::from_events(vec![
            TimedEvent::new(Rational::ZERO, Rational::from_int(2), NoteEvent::new("C4".parse().unwrap(), 90)),
            TimedEvent::new(Rational::ZERO, Rational::from_int(2), NoteEvent::new("E4".parse().unwrap(), 90)),
            TimedEvent::new(Rational::ZERO, Rational::from_int(2), NoteEvent::new("G4".parse().unwrap(), 90)),
        ]);
        let opts = MpeOptions::default();
        let bytes = encode_mpe_midi_bytes(&tl, &ji, &opts).unwrap();
        let smf = Smf::parse(&bytes).unwrap();

        // Extract per-channel pitch bend immediately before each NoteOn
        let mut last_bend: HashMap<u8, u16> = HashMap::new();
        let mut note_cents: Vec<(u8, u8, f64)> = Vec::new();
        let mut saw_mcm = false;
        for ev in &smf.tracks[0] {
            if let TrackEventKind::Midi { channel, message } = ev.kind {
                let ch = channel.as_int();
                match message {
                    MidiMessage::Controller { controller, value } if ch == 0 && controller.as_int() == 100 && value.as_int() == 6 => {
                        saw_mcm = true;
                    }
                    MidiMessage::PitchBend { bend } => {
                        last_bend.insert(ch, bend.0.as_int());
                    }
                    MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => {
                        let pb = *last_bend.get(&ch).expect("pitch bend must precede NoteOn");
                        let semi_offset = ((pb as f64 - 8192.0) / 8192.0) * (opts.bend_range_semitones as f64);
                        note_cents.push((ch, key.as_int(), semi_offset * 100.0));
                    }
                    _ => {}
                }
            }
        }
        assert!(saw_mcm, "MPE MCM RPN 00 06 must be emitted on master channel 0");
        assert_eq!(note_cents.len(), 3);
        // Distinct member channels for simultaneous chord notes!
        assert_ne!(note_cents[0].0, note_cents[1].0);
        assert_ne!(note_cents[1].0, note_cents[2].0);
        // E4 (MIDI 64) bend must be -13.686 cents within 0.35 cents
        let e4_bend = note_cents.iter().find(|x| x.1 == 64).unwrap().2;
        assert!(
            (e4_bend - (-13.686)).abs() < 0.35,
            "expected JI5 E4 bend ~ -13.69c, got {e4_bend:.3}c"
        );

        // 2. 31-EDO C#4 vs Db4 true enharmonic diesis!
        let edo31 = SpelledEdo::edo31(440.0);
        let tl_diesis = Timeline::from_events(vec![
            TimedEvent::new(Rational::ZERO, Rational::ONE, NoteEvent::new("C#4".parse().unwrap(), 90)),
            TimedEvent::new(Rational::ONE, Rational::ONE, NoteEvent::new("Db4".parse().unwrap(), 90)),
        ]);
        let bytes31 = encode_mpe_midi_bytes(&tl_diesis, &edo31, &opts).unwrap();
        let smf31 = Smf::parse(&bytes31).unwrap();
        let mut bends = Vec::new();
        let mut cur_b: HashMap<u8, u16> = HashMap::new();
        for ev in &smf31.tracks[0] {
            if let TrackEventKind::Midi { channel, message } = ev.kind {
                match message {
                    MidiMessage::PitchBend { bend } => {
                        cur_b.insert(channel.as_int(), bend.0.as_int());
                    }
                    MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => {
                        let pb = cur_b[&channel.as_int()];
                        let midi_exact = key.as_int() as f64
                            + ((pb as f64 - 8192.0) / 8192.0) * (opts.bend_range_semitones as f64);
                        bends.push(midi_exact);
                    }
                    _ => {}
                }
            }
        }
        assert_eq!(bends.len(), 2);
        let expected_cs = 69.0 + 12.0 * (edo31.freq_hz("C#4".parse().unwrap()) / 440.0).log2();
        let expected_db = 69.0 + 12.0 * (edo31.freq_hz("Db4".parse().unwrap()) / 440.0).log2();
        assert!(((bends[0] - expected_cs) * 100.0).abs() < 0.35);
        assert!(((bends[1] - expected_db) * 100.0).abs() < 0.35);
        assert!(((bends[1] - bends[0]) * 100.0).abs() > 35.0, "31-EDO C#4 vs Db4 must differ by ~38.7 cents!");
    }
}
