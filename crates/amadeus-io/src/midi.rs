//! Standard MIDI File (`.mid`) encoder and decoder built on `midly`.

use std::collections::HashMap;

use amadeus_core::{Pitch, Rational, SpellingPreference, TimedEvent, Timeline};
use midly::num::{u15, u24, u28, u4, u7};
use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
