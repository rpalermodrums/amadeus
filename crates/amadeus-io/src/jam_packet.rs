//! Compact `< 64 B` binary + JSON symbolic WebRTC Jam Wire Packet codec (`amadeus-io`).
//!
//! Designed for sub-2 KB/s collaborative peer-to-peer jamming over `RTCDataChannel` /
//! `BroadcastChannel` with MIDI 2.0 Pitch 7.25 microtonal fidelity (`~0.000003¢`), 6-bus
//! `amadeus-worklet` v2 routing (`bus: 0..=5`), and NTP-style 4-timestamp clock offset estimation.

use serde::{Deserialize, Serialize};

use crate::midi2::{hz_to_pitch_7_25, pitch_7_25_to_hz};
use crate::IoError;

const MAGIC: [u8; 4] = *b"AJAM";
const VERSION: u8 = 1;
const MAX_WIRE_STRING_LEN: usize = 36;

/// Result of an NTP-style 4-timestamp clock synchronization exchange.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ClockSyncEstimate {
    /// Measured round-trip network latency in milliseconds: `(t3 - t0) - (t2 - t1)`.
    pub rtt_ms: f64,
    /// Estimated clock offset `(remote - local)` in milliseconds: `((t1 - t0) + (t2 - t3)) / 2`.
    pub offset_ms: f64,
}

/// Compute NTP-style round-trip time and clock offset in milliseconds from 4 timestamps:
/// - `t0_ms`: local send time of `ClockPing`
/// - `t1_ms`: remote receive time of `ClockPing`
/// - `t2_ms`: remote send time of `ClockPong`
/// - `t3_ms`: local receive time of `ClockPong`
pub fn estimate_clock_offset_ms(
    t0_ms: u64,
    t1_ms: u64,
    t2_ms: u64,
    t3_ms: u64,
) -> ClockSyncEstimate {
    let t0 = t0_ms as f64;
    let t1 = t1_ms as f64;
    let t2 = t2_ms as f64;
    let t3 = t3_ms as f64;
    let rtt_ms = ((t3 - t0) - (t2 - t1)).max(0.0);
    let offset_ms = 0.5 * ((t1 - t0) + (t2 - t3));
    ClockSyncEstimate { rtt_ms, offset_ms }
}

/// Compact symbolic jam wire packet (`< 64 B` in binary encoding).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum JamWirePacket {
    /// Initiates a 4-timestamp NTP clock-sync exchange (`18 B` binary).
    ClockPing { seq: u32, t0_ms: u64 },
    /// Responds to a `ClockPing` with remote receive/send timestamps (`34 B` binary).
    ClockPong {
        seq: u32,
        t0_ms: u64,
        t1_ms: u64,
        t2_ms: u64,
    },
    /// Real-time symbolic MIDI 2.0 note event routed to one of the 6 `amadeus-worklet` buses (`20 B` binary).
    NoteUmp {
        peer_id: u16,
        /// `amadeus-worklet` v2 bus index (`0..=5`).
        bus: u8,
        is_on: bool,
        midi_note: u8,
        /// MIDI 2.0 unsigned 7.25 fixed-point semitone pitch (or `0` when using equal-tempered `midi_note`).
        pitch_7_25: u32,
        /// MIDI 2.0 16-bit velocity (`0..=65535`).
        velocity_16: u16,
        /// Signed scheduling offset in milliseconds relative to room clock.
        beat_offset_ms: i32,
    },
    /// Synchronizes current bar, tempo (`bpm * 100`), and active chord symbol (`<= 52 B` binary).
    ChordSync {
        bar_index: u32,
        tempo_bpm_x100: u32,
        chord_symbol: String,
    },
    /// Broadcasts the active Trading-4s soloist peer spotlight (`13 B` binary).
    TurnSpotlight {
        bar_index: u32,
        active_peer_id: u16,
        trade_bars: u8,
    },
    /// Announces a joining peer's seat ID, default instrument bus (`0..=5`), and display name (`<= 46 B` binary).
    PeerHello {
        peer_id: u16,
        bus: u8,
        name: String,
    },
}

impl JamWirePacket {
    /// Construct a `NoteUmp` event from an exact acoustic frequency in Hz (`MIDI 2.0 Pitch 7.25`).
    pub fn note_from_hz(
        peer_id: u16,
        bus: u8,
        is_on: bool,
        freq_hz: f64,
        velocity_norm: f32,
        beat_offset_ms: i32,
    ) -> Self {
        let safe_hz = if freq_hz.is_finite() && freq_hz > 1.0 {
            freq_hz
        } else {
            440.0
        };
        let midi_f = (69.0 + 12.0 * (safe_hz / 440.0).log2()).clamp(0.0, 127.999999);
        let midi_note = midi_f.round().clamp(0.0, 127.0) as u8;
        let pitch_7_25 = hz_to_pitch_7_25(safe_hz);
        let velocity_16 = (velocity_norm.clamp(0.0, 1.0) * 65535.0).round() as u16;
        Self::NoteUmp {
            peer_id,
            bus: bus.min(5),
            is_on,
            midi_note,
            pitch_7_25,
            velocity_16,
            beat_offset_ms,
        }
    }

    /// Recover the exact frequency in Hz for a `NoteUmp` packet (returns `None` for non-note packets).
    pub fn note_hz(&self) -> Option<f64> {
        match *self {
            Self::NoteUmp {
                midi_note,
                pitch_7_25,
                ..
            } => {
                if pitch_7_25 > 0 {
                    Some(pitch_7_25_to_hz(pitch_7_25))
                } else {
                    Some(440.0 * 2.0_f64.powf((midi_note as f64 - 69.0) / 12.0))
                }
            }
            _ => None,
        }
    }

    /// Encode this `NoteUmp` packet into a canonical 64-bit MIDI 2.0 Channel Voice UMP word pair
    /// (MT=`0x4`, Note On=`0x9` / Note Off=`0x8`, Attribute Type `0x03` Pitch 7.9 approximation
    /// or Pitch 7.25 word payload). Returns `None` for non-note packets.
    pub fn to_ump64_words(&self) -> Option<[u32; 2]> {
        match *self {
            Self::NoteUmp {
                bus,
                is_on,
                midi_note,
                pitch_7_25,
                velocity_16,
                ..
            } => {
                let status: u32 = if is_on { 0x9 } else { 0x8 };
                let ch: u32 = (bus.min(5)) as u32;
                let w0 = (0x4u32 << 28)
                    | (status << 20)
                    | (ch << 16)
                    | (((midi_note & 0x7F) as u32) << 8)
                    | 0x03; // Attribute Type 0x03 = Pitch 7.9
                let pitch_7_9 = (pitch_7_25 >> 16) & 0xFFFF;
                let w1 = ((velocity_16 as u32) << 16) | pitch_7_9;
                Some([w0, w1])
            }
            _ => None,
        }
    }

    /// Encode into a compact `< 64 B` big-endian binary wire frame (`AJAM` magic + version + tag + payload).
    pub fn encode_binary(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(32);
        out.extend_from_slice(&MAGIC);
        out.push(VERSION);
        match self {
            Self::ClockPing { seq, t0_ms } => {
                out.push(1);
                out.extend_from_slice(&seq.to_be_bytes());
                out.extend_from_slice(&t0_ms.to_be_bytes());
            }
            Self::ClockPong {
                seq,
                t0_ms,
                t1_ms,
                t2_ms,
            } => {
                out.push(2);
                out.extend_from_slice(&seq.to_be_bytes());
                out.extend_from_slice(&t0_ms.to_be_bytes());
                out.extend_from_slice(&t1_ms.to_be_bytes());
                out.extend_from_slice(&t2_ms.to_be_bytes());
            }
            Self::NoteUmp {
                peer_id,
                bus,
                is_on,
                midi_note,
                pitch_7_25,
                velocity_16,
                beat_offset_ms,
            } => {
                out.push(3);
                out.extend_from_slice(&peer_id.to_be_bytes());
                let flags = ((*bus).min(5) & 0x0F) | if *is_on { 0x80 } else { 0x00 };
                out.push(flags);
                out.push((*midi_note).min(127));
                out.extend_from_slice(&pitch_7_25.to_be_bytes());
                out.extend_from_slice(&velocity_16.to_be_bytes());
                out.extend_from_slice(&beat_offset_ms.to_be_bytes());
            }
            Self::ChordSync {
                bar_index,
                tempo_bpm_x100,
                chord_symbol,
            } => {
                out.push(4);
                out.extend_from_slice(&bar_index.to_be_bytes());
                out.extend_from_slice(&tempo_bpm_x100.to_be_bytes());
                let bytes = truncate_utf8(chord_symbol, MAX_WIRE_STRING_LEN);
                out.push(bytes.len() as u8);
                out.extend_from_slice(bytes);
            }
            Self::TurnSpotlight {
                bar_index,
                active_peer_id,
                trade_bars,
            } => {
                out.push(5);
                out.extend_from_slice(&bar_index.to_be_bytes());
                out.extend_from_slice(&active_peer_id.to_be_bytes());
                out.push(*trade_bars);
            }
            Self::PeerHello {
                peer_id,
                bus,
                name,
            } => {
                out.push(6);
                out.extend_from_slice(&peer_id.to_be_bytes());
                out.push(bus.min(&5).to_owned());
                let bytes = truncate_utf8(name, MAX_WIRE_STRING_LEN);
                out.push(bytes.len() as u8);
                out.extend_from_slice(bytes);
            }
        }
        out
    }

    /// Decode a binary `AJAM` wire frame safely without panicking on malformed or truncated input.
    pub fn decode_binary(bytes: &[u8]) -> Result<Self, IoError> {
        if bytes.len() < 6 {
            return Err(IoError::Format("jam packet too short (< 6 bytes)".into()));
        }
        if bytes[0..4] != MAGIC {
            return Err(IoError::Format("invalid jam packet magic (expected AJAM)".into()));
        }
        if bytes[4] != VERSION {
            return Err(IoError::Format(format!(
                "unsupported jam packet version {}",
                bytes[4]
            )));
        }
        let kind = bytes[5];
        let body = &bytes[6..];

        let read_u16 = |s: &[u8], off: usize| -> Result<u16, IoError> {
            let sl: [u8; 2] = s
                .get(off..off + 2)
                .ok_or_else(|| IoError::Format("truncated jam packet u16".into()))?
                .try_into()
                .map_err(|_| IoError::Format("truncated jam packet u16".into()))?;
            Ok(u16::from_be_bytes(sl))
        };
        let read_u32 = |s: &[u8], off: usize| -> Result<u32, IoError> {
            let sl: [u8; 4] = s
                .get(off..off + 4)
                .ok_or_else(|| IoError::Format("truncated jam packet u32".into()))?
                .try_into()
                .map_err(|_| IoError::Format("truncated jam packet u32".into()))?;
            Ok(u32::from_be_bytes(sl))
        };
        let read_i32 = |s: &[u8], off: usize| -> Result<i32, IoError> {
            let sl: [u8; 4] = s
                .get(off..off + 4)
                .ok_or_else(|| IoError::Format("truncated jam packet i32".into()))?
                .try_into()
                .map_err(|_| IoError::Format("truncated jam packet i32".into()))?;
            Ok(i32::from_be_bytes(sl))
        };
        let read_u64 = |s: &[u8], off: usize| -> Result<u64, IoError> {
            let sl: [u8; 8] = s
                .get(off..off + 8)
                .ok_or_else(|| IoError::Format("truncated jam packet u64".into()))?
                .try_into()
                .map_err(|_| IoError::Format("truncated jam packet u64".into()))?;
            Ok(u64::from_be_bytes(sl))
        };

        match kind {
            1 => {
                if body.len() != 12 {
                    return Err(IoError::Format("invalid ClockPing payload length".into()));
                }
                Ok(Self::ClockPing {
                    seq: read_u32(body, 0)?,
                    t0_ms: read_u64(body, 4)?,
                })
            }
            2 => {
                if body.len() != 28 {
                    return Err(IoError::Format("invalid ClockPong payload length".into()));
                }
                Ok(Self::ClockPong {
                    seq: read_u32(body, 0)?,
                    t0_ms: read_u64(body, 4)?,
                    t1_ms: read_u64(body, 12)?,
                    t2_ms: read_u64(body, 20)?,
                })
            }
            3 => {
                if body.len() != 14 {
                    return Err(IoError::Format("invalid NoteUmp payload length".into()));
                }
                let peer_id = read_u16(body, 0)?;
                let flags = body[2];
                let bus = (flags & 0x0F).min(5);
                let is_on = (flags & 0x80) != 0;
                let midi_note = body[3].min(127);
                let pitch_7_25 = read_u32(body, 4)?;
                let velocity_16 = read_u16(body, 8)?;
                let beat_offset_ms = read_i32(body, 10)?;
                Ok(Self::NoteUmp {
                    peer_id,
                    bus,
                    is_on,
                    midi_note,
                    pitch_7_25,
                    velocity_16,
                    beat_offset_ms,
                })
            }
            4 => {
                if body.len() < 9 {
                    return Err(IoError::Format("truncated ChordSync payload".into()));
                }
                let bar_index = read_u32(body, 0)?;
                let tempo_bpm_x100 = read_u32(body, 4)?;
                let slen = body[8] as usize;
                if slen > MAX_WIRE_STRING_LEN || body.len() != 9 + slen {
                    return Err(IoError::Format("invalid ChordSync string length".into()));
                }
                let chord_symbol = std::str::from_utf8(&body[9..9 + slen])
                    .map_err(|_| IoError::Format("invalid UTF-8 in ChordSync".into()))?
                    .to_string();
                Ok(Self::ChordSync {
                    bar_index,
                    tempo_bpm_x100,
                    chord_symbol,
                })
            }
            5 => {
                if body.len() != 7 {
                    return Err(IoError::Format("invalid TurnSpotlight payload length".into()));
                }
                Ok(Self::TurnSpotlight {
                    bar_index: read_u32(body, 0)?,
                    active_peer_id: read_u16(body, 4)?,
                    trade_bars: body[6],
                })
            }
            6 => {
                if body.len() < 4 {
                    return Err(IoError::Format("truncated PeerHello payload".into()));
                }
                let peer_id = read_u16(body, 0)?;
                let bus = body[2].min(5);
                let slen = body[3] as usize;
                if slen > MAX_WIRE_STRING_LEN || body.len() != 4 + slen {
                    return Err(IoError::Format("invalid PeerHello string length".into()));
                }
                let name = std::str::from_utf8(&body[4..4 + slen])
                    .map_err(|_| IoError::Format("invalid UTF-8 in PeerHello".into()))?
                    .to_string();
                Ok(Self::PeerHello { peer_id, bus, name })
            }
            other => Err(IoError::Format(format!("unknown jam packet kind {other}"))),
        }
    }

    /// Encode this packet as compact JSON text.
    pub fn encode_json(&self) -> Result<String, IoError> {
        serde_json::to_string(self).map_err(|e| IoError::Format(e.to_string()))
    }

    /// Decode a packet from JSON text.
    pub fn decode_json(text: &str) -> Result<Self, IoError> {
        serde_json::from_str(text).map_err(|e| IoError::Format(e.to_string()))
    }
}

fn truncate_utf8(s: &str, max_bytes: usize) -> &[u8] {
    if s.len() <= max_bytes {
        return s.as_bytes();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s.as_bytes()[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_jam_wire_packets_stay_under_64_bytes_and_roundtrip_exactly() {
        let packets = vec![
            JamWirePacket::ClockPing {
                seq: 7,
                t0_ms: 1_700_000_001_000,
            },
            JamWirePacket::ClockPong {
                seq: 7,
                t0_ms: 1_700_000_001_000,
                t1_ms: 1_700_000_001_042,
                t2_ms: 1_700_000_001_044,
            },
            JamWirePacket::note_from_hz(3, 5, true, 329.627_556_9, 0.85, -12),
            JamWirePacket::ChordSync {
                bar_index: 16,
                tempo_bpm_x100: 14250,
                chord_symbol: "G7alt".to_string(),
            },
            JamWirePacket::TurnSpotlight {
                bar_index: 20,
                active_peer_id: 2,
                trade_bars: 4,
            },
            JamWirePacket::PeerHello {
                peer_id: 2,
                bus: 4,
                name: "Wes Guitar".to_string(),
            },
        ];

        for pkt in &packets {
            let bin = pkt.encode_binary();
            assert!(bin.len() < 64, "packet exceeded 64B: {} bytes ({pkt:?})", bin.len());
            let dec = JamWirePacket::decode_binary(&bin).unwrap();
            assert_eq!(&dec, pkt);

            let j = pkt.encode_json().unwrap();
            let jdec = JamWirePacket::decode_json(&j).unwrap();
            assert_eq!(&jdec, pkt);
        }

        // Verify NTP clock offset math
        // Local sends at 1000, remote clock is +30ms ahead so receives at 1040, sends at 1042, local receives at 1022
        let sync = estimate_clock_offset_ms(1000, 1040, 1042, 1022);
        assert!((sync.rtt_ms - 20.0).abs() < 1e-6);
        assert!((sync.offset_ms - 30.0).abs() < 1e-6);

        // Verify MIDI 2.0 Hz precision on NoteUmp
        let note = JamWirePacket::note_from_hz(1, 0, true, 261.6256 * 1.25, 0.9, 0);
        let hz = note.note_hz().unwrap();
        assert!((hz - 261.6256 * 1.25).abs() < 1e-4);
        assert!(note.to_ump64_words().is_some());
    }
}
