//! Native MIDI 2.0 Universal MIDI Packet (UMP) & Clip File (`SMF2CLIP` / `.midi2`) engine.
//!
//! Pure Rust (`#![forbid(unsafe_code)]`, WASM-safe) implementing:
//! - **64-bit MIDI 2.0 Channel Voice Messages (`MT = 0x4`)**:
//!   - Note On (`status = 0x9`) with 16-bit velocity & **Attribute `0x03` Pitch 7.9**
//!   - Note Off (`status = 0x8`) with 16-bit velocity
//!   - Per-Note Pitch Management / Pitch Bend (`status = 0x6`) with **32-bit Pitch 7.25**
//!     (`100 / 2^25 ≈ 0.00000298¢` microtonal resolution!)
//! - **MIDI 2.0 Clip File (`SMF2CLIP` / `.midi2`, M2-116-UM)** encoder & decoder supporting
//!   arbitrary `amadeus_core::TuningSystem`s and raw microtonal Hz timelines (e.g. Xenharmonic
//!   MOS / Wilson CPS scales).

use std::collections::{HashMap, VecDeque};

use amadeus_core::{Rational, Timeline, TuningSystem};
use serde::{Deserialize, Serialize};

use crate::midi::{apply_swing_qn, NoteEvent};
use crate::IoError;

/// Exact 8-byte MIDI 2.0 Clip File header (`SMF2CLIP`, M2-116-UM).
pub const SMF2CLIP_MAGIC: &[u8; 8] = b"SMF2CLIP";

/// Note On/Off Attribute Type `0x03`: Pitch 7.9 direct note pitch override.
pub const MIDI2_ATTR_PITCH_7_9: u8 = 0x03;

/// Convert a frequency in Hz into exact 32-bit MIDI 2.0 **Pitch 7.25** fixed-point semitones.
///
/// Format: upper 7 bits = MIDI semitone (`0..=127`), lower 25 bits = fractional semitone
/// (`0..2^25`), yielding `~0.00000298` cents resolution.
pub fn hz_to_pitch_7_25(hz: f64) -> u32 {
    if !hz.is_finite() || hz <= 0.0 {
        return 0;
    }
    let midi_f = (69.0 + 12.0 * (hz / 440.0).log2()).clamp(0.0, 127.999_999_97);
    let mut semi = midi_f.floor() as u32;
    let mut frac = ((midi_f - semi as f64) * ((1u64 << 25) as f64)).round() as u64;
    if frac >= (1u64 << 25) {
        if semi < 127 {
            semi += 1;
            frac = 0;
        } else {
            frac = (1u64 << 25) - 1;
        }
    }
    ((semi & 0x7F) << 25) | (frac as u32 & 0x01FF_FFFF)
}

/// Convert a 32-bit MIDI 2.0 **Pitch 7.25** fixed-point value back to Hz.
pub fn pitch_7_25_to_hz(raw: u32) -> f64 {
    let semi = ((raw >> 25) & 0x7F) as f64;
    let frac = (raw & 0x01FF_FFFF) as f64 / ((1u64 << 25) as f64);
    let midi_f = semi + frac;
    440.0 * 2.0_f64.powf((midi_f - 69.0) / 12.0)
}

/// Convert a frequency in Hz into 16-bit MIDI 2.0 **Pitch 7.9** (Note On Attribute Type `0x03`).
///
/// Format: upper 7 bits = MIDI semitone (`0..=127`), lower 9 bits = fractional semitone (`1/512`).
pub fn hz_to_pitch_7_9(hz: f64) -> u16 {
    if !hz.is_finite() || hz <= 0.0 {
        return 0;
    }
    let midi_f = (69.0 + 12.0 * (hz / 440.0).log2()).clamp(0.0, 127.998_046_875);
    let mut semi = midi_f.floor() as u16;
    let mut frac = ((midi_f - semi as f64) * 512.0).round() as u32;
    if frac >= 512 {
        if semi < 127 {
            semi += 1;
            frac = 0;
        } else {
            frac = 511;
        }
    }
    ((semi & 0x7F) << 9) | (frac as u16 & 0x01FF)
}

/// Convert a 16-bit MIDI 2.0 **Pitch 7.9** value back to Hz.
pub fn pitch_7_9_to_hz(raw: u16) -> f64 {
    let semi = ((raw >> 9) & 0x7F) as f64;
    let frac = (raw & 0x01FF) as f64 / 512.0;
    let midi_f = semi + frac;
    440.0 * 2.0_f64.powf((midi_f - 69.0) / 12.0)
}

/// Upscale a 7-bit MIDI 1.0 velocity (`0..=127`) cleanly to 16-bit MIDI 2.0 velocity (`0..=65535`).
#[inline]
pub const fn vel7_to_vel16(vel7: u8) -> u16 {
    let v = (vel7 & 0x7F) as u16;
    if v == 0 {
        0
    } else {
        (v << 9) | (v << 2) | (v >> 5)
    }
}

/// Structured Universal MIDI Packet (UMP) messages emitted and parsed by `amadeus-io`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UmpMessage {
    /// Utility `MT = 0x0, status = 0x3`: Delta Clockstamp Ticks Per Quarter Note (DCTPQ, 32-bit).
    Dctpq { ticks_per_quarter: u16 },
    /// Utility `MT = 0x0, status = 0x4`: Delta Clockstamp (DC, 20-bit delta ticks, 32-bit).
    DeltaClockstamp { ticks: u32 },
    /// MIDI 2.0 Channel Voice `MT = 0x4, status = 0x9`: 64-bit Note On (16-bit vel + attr).
    NoteOn {
        group: u8,
        channel: u8,
        note: u8,
        velocity_16: u16,
        attr_type: u8,
        attr_data: u16,
    },
    /// MIDI 2.0 Channel Voice `MT = 0x4, status = 0x8`: 64-bit Note Off (16-bit vel + attr).
    NoteOff {
        group: u8,
        channel: u8,
        note: u8,
        velocity_16: u16,
        attr_type: u8,
        attr_data: u16,
    },
    /// MIDI 2.0 Channel Voice `MT = 0x4, status = 0x6`: 64-bit Per-Note Pitch Management (32-bit Pitch 7.25).
    PerNotePitch {
        group: u8,
        channel: u8,
        note: u8,
        pitch_7_25: u32,
    },
    /// Flex Data `MT = 0xD`: 128-bit Set Tempo (`10 ns` units per quarter note, M2-104-UM).
    SetTempo {
        group: u8,
        ten_ns_per_qn: u32,
    },
    /// Stream Message `MT = 0xF, status = 0x0020`: 128-bit Start of Clip (M2-116-UM).
    StartOfClip,
    /// Stream Message `MT = 0xF, status = 0x0021`: 128-bit End of Clip (M2-116-UM).
    EndOfClip,
}

impl UmpMessage {
    /// Encode this UMP message into big-endian 32-bit UMP words appended to `out`.
    pub fn push_words(&self, out: &mut Vec<u32>) {
        match *self {
            UmpMessage::Dctpq { ticks_per_quarter } => {
                out.push((0x3u32 << 20) | (ticks_per_quarter as u32));
            }
            UmpMessage::DeltaClockstamp { ticks } => {
                let mut rem = ticks;
                while rem > 0x000F_FFFF {
                    out.push((0x4u32 << 20) | 0x000F_FFFF);
                    rem -= 0x000F_FFFF;
                }
                out.push((0x4u32 << 20) | (rem & 0x000F_FFFF));
            }
            UmpMessage::NoteOn {
                group,
                channel,
                note,
                velocity_16,
                attr_type,
                attr_data,
            } => {
                let w0 = (0x4u32 << 28)
                    | (((group & 0x0F) as u32) << 24)
                    | (0x9u32 << 20)
                    | (((channel & 0x0F) as u32) << 16)
                    | (((note & 0x7F) as u32) << 8)
                    | (attr_type as u32);
                let w1 = ((velocity_16 as u32) << 16) | (attr_data as u32);
                out.push(w0);
                out.push(w1);
            }
            UmpMessage::NoteOff {
                group,
                channel,
                note,
                velocity_16,
                attr_type,
                attr_data,
            } => {
                let w0 = (0x4u32 << 28)
                    | (((group & 0x0F) as u32) << 24)
                    | (0x8u32 << 20)
                    | (((channel & 0x0F) as u32) << 16)
                    | (((note & 0x7F) as u32) << 8)
                    | (attr_type as u32);
                let w1 = ((velocity_16 as u32) << 16) | (attr_data as u32);
                out.push(w0);
                out.push(w1);
            }
            UmpMessage::PerNotePitch {
                group,
                channel,
                note,
                pitch_7_25,
            } => {
                let w0 = (0x4u32 << 28)
                    | (((group & 0x0F) as u32) << 24)
                    | (0x6u32 << 20)
                    | (((channel & 0x0F) as u32) << 16)
                    | (((note & 0x7F) as u32) << 8);
                out.push(w0);
                out.push(pitch_7_25);
            }
            UmpMessage::SetTempo {
                group,
                ten_ns_per_qn,
            } => {
                // MT=0xD, format=0, addr=1 (group), status_bank=0x00, status=0x00 (Set Tempo)
                let w0 = (0xDu32 << 28) | (((group & 0x0F) as u32) << 24) | (0x1u32 << 20);
                out.push(w0);
                out.push(ten_ns_per_qn);
                out.push(0);
                out.push(0);
            }
            UmpMessage::StartOfClip => {
                out.push((0xFu32 << 28) | (0x0020u32 << 16));
                out.push(0);
                out.push(0);
                out.push(0);
            }
            UmpMessage::EndOfClip => {
                out.push((0xFu32 << 28) | (0x0021u32 << 16));
                out.push(0);
                out.push(0);
                out.push(0);
            }
        }
    }
}

/// Word count (32-bit words) for each UMP Message Type `MT` (`0x0..=0xF`) per M2-104-UM.
#[inline]
const fn ump_word_count(mt: u8) -> usize {
    match mt {
        0x0..=0x2 | 0x6 | 0x7 => 1,
        0x3 | 0x4 | 0x8..=0xA => 2,
        0xB | 0xC => 3,
        0x5 | 0xD..=0xF => 4,
        _ => 1,
    }
}

/// Encoding options for MIDI 2.0 Clip Files (`.midi2` / `SMF2CLIP`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Midi2Options {
    pub bpm: f64,
    pub ppq: u16,
    pub swing_ratio: f64,
    pub group: u8,
}

impl Default for Midi2Options {
    fn default() -> Self {
        Self {
            bpm: 120.0,
            ppq: 480,
            swing_ratio: 0.5,
            group: 0,
        }
    }
}

/// A decoded microtonal MIDI 2.0 note event with exact Pitch 7.25 frequency and 16-bit velocity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Midi2NoteEvent {
    pub onset: Rational,
    pub duration: Rational,
    pub midi_note: u8,
    pub freq_hz: f64,
    pub velocity_16: u16,
    pub channel: u8,
}

/// Result of decoding a MIDI 2.0 Clip File (`SMF2CLIP` / `.midi2`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecodedMidi2Clip {
    pub ppq: u16,
    pub bpm: f64,
    pub notes: Vec<Midi2NoteEvent>,
    pub ump_word_count: usize,
}

/// Encode a `Timeline<NoteEvent>` under any `TuningSystem` into a standard MIDI 2.0 Clip File
/// (`SMF2CLIP` / `.midi2`) with 16-bit velocity, Note On Attribute `0x03` (Pitch 7.9), and
/// Per-Note Pitch Management (`status = 0x6`, exact 32-bit Pitch 7.25).
pub fn encode_midi2_clip_bytes(
    timeline: &Timeline<NoteEvent>,
    tuning: &dyn TuningSystem,
    opts: &Midi2Options,
) -> Result<Vec<u8>, IoError> {
    let swing = if opts.swing_ratio.is_finite() {
        opts.swing_ratio.clamp(0.5, 0.75)
    } else {
        0.5
    };
    let mut raw_notes: Vec<(f64, f64, f64, u8, u8)> = Vec::with_capacity(timeline.len());
    for ev in timeline.events() {
        let hz = tuning.freq_hz(ev.value.pitch);
        if !hz.is_finite() || hz <= 0.0 {
            continue;
        }
        let s_qn = apply_swing_qn(ev.onset.to_f64(), swing);
        let e_qn = apply_swing_qn(ev.end().to_f64(), swing);
        let dur_qn = (e_qn - s_qn).max(0.01);
        raw_notes.push((s_qn, dur_qn, hz, ev.value.velocity, ev.value.channel & 0x0F));
    }
    encode_midi2_hz_clip_bytes(&raw_notes, opts)
}

/// Encode arbitrary microtonal `(onset_beat, duration_beat, freq_hz, velocity_7bit, channel)`
/// tuples into a MIDI 2.0 Clip File (`SMF2CLIP` / `.midi2`) with exact Pitch 7.25 tuning!
pub fn encode_midi2_hz_clip_bytes(
    notes: &[(f64, f64, f64, u8, u8)],
    opts: &Midi2Options,
) -> Result<Vec<u8>, IoError> {
    let ppq = opts.ppq.max(24);
    let bpm = if opts.bpm.is_finite() {
        opts.bpm.clamp(20.0, 400.0)
    } else {
        120.0
    };
    let group = opts.group & 0x0F;

    #[derive(Clone, Copy)]
    struct RawEvt {
        tick: u64,
        order: u8, // 0 = NoteOff, 1 = NoteOn (preceded by PerNotePitch)
        ch: u8,
        note: u8,
        vel16: u16,
        pitch_7_9: u16,
        pitch_7_25: u32,
    }

    let mut scheduled = Vec::with_capacity(notes.len() * 2);
    for &(onset_b, dur_b, hz, vel7, ch) in notes {
        if !onset_b.is_finite() || !dur_b.is_finite() || !hz.is_finite() || hz <= 0.0 {
            continue;
        }
        let s_tick = (onset_b.max(0.0) * ppq as f64).round() as u64;
        let d_tick = (dur_b.max(0.01) * ppq as f64).round().max(1.0) as u64;
        let e_tick = s_tick + d_tick;

        let p725 = hz_to_pitch_7_25(hz);
        let p79 = hz_to_pitch_7_9(hz);
        let nearest_key = ((69.0 + 12.0 * (hz / 440.0).log2()).round().clamp(0.0, 127.0)) as u8;
        let vel16 = vel7_to_vel16(vel7.max(1));

        scheduled.push(RawEvt {
            tick: s_tick,
            order: 1,
            ch: ch & 0x0F,
            note: nearest_key,
            vel16,
            pitch_7_9: p79,
            pitch_7_25: p725,
        });
        scheduled.push(RawEvt {
            tick: e_tick,
            order: 0,
            ch: ch & 0x0F,
            note: nearest_key,
            vel16: 0,
            pitch_7_9: 0,
            pitch_7_25: 0,
        });
    }
    scheduled.sort_by_key(|e| (e.tick, e.order, e.ch, e.note));

    let mut words: Vec<u32> = Vec::with_capacity(16 + scheduled.len() * 6);
    // Clip header metadata UMPs (M2-116-UM)
    UmpMessage::Dctpq {
        ticks_per_quarter: ppq,
    }
    .push_words(&mut words);
    UmpMessage::DeltaClockstamp { ticks: 0 }.push_words(&mut words);
    UmpMessage::StartOfClip.push_words(&mut words);

    let ten_ns_per_qn = ((60_000_000_000.0 / bpm).round() / 10.0)
        .clamp(1.0, u32::MAX as f64) as u32;
    UmpMessage::DeltaClockstamp { ticks: 0 }.push_words(&mut words);
    UmpMessage::SetTempo {
        group,
        ten_ns_per_qn,
    }
    .push_words(&mut words);

    let mut last_tick = 0u64;
    for ev in scheduled {
        let delta = ev.tick.saturating_sub(last_tick);
        last_tick = ev.tick;
        let delta_u32 = delta.min(u32::MAX as u64) as u32;
        if ev.order == 1 {
            // Emit exact 32-bit Pitch 7.25 Per-Note Pitch Management immediately followed by Note On (Pitch 7.9 attr)
            UmpMessage::DeltaClockstamp { ticks: delta_u32 }.push_words(&mut words);
            UmpMessage::PerNotePitch {
                group,
                channel: ev.ch,
                note: ev.note,
                pitch_7_25: ev.pitch_7_25,
            }
            .push_words(&mut words);

            UmpMessage::DeltaClockstamp { ticks: 0 }.push_words(&mut words);
            UmpMessage::NoteOn {
                group,
                channel: ev.ch,
                note: ev.note,
                velocity_16: ev.vel16,
                attr_type: MIDI2_ATTR_PITCH_7_9,
                attr_data: ev.pitch_7_9,
            }
            .push_words(&mut words);
        } else {
            UmpMessage::DeltaClockstamp { ticks: delta_u32 }.push_words(&mut words);
            UmpMessage::NoteOff {
                group,
                channel: ev.ch,
                note: ev.note,
                velocity_16: 0,
                attr_type: 0,
                attr_data: 0,
            }
            .push_words(&mut words);
        }
    }

    UmpMessage::DeltaClockstamp { ticks: 0 }.push_words(&mut words);
    UmpMessage::EndOfClip.push_words(&mut words);

    let mut out = Vec::with_capacity(SMF2CLIP_MAGIC.len() + words.len() * 4);
    out.extend_from_slice(SMF2CLIP_MAGIC);
    for w in words {
        out.extend_from_slice(&w.to_be_bytes());
    }
    Ok(out)
}

/// Decode a MIDI 2.0 Clip File (`SMF2CLIP` / `.midi2`) into timed microtonal `Midi2NoteEvent`s.
pub fn decode_midi2_clip_bytes(bytes: &[u8]) -> Result<DecodedMidi2Clip, IoError> {
    if bytes.len() < SMF2CLIP_MAGIC.len() || &bytes[..8] != SMF2CLIP_MAGIC {
        return Err(IoError::Midi(
            "invalid MIDI 2.0 Clip File: missing SMF2CLIP header".into(),
        ));
    }
    let payload = &bytes[8..];
    if !payload.len().is_multiple_of(4) {
        return Err(IoError::Midi(
            "invalid MIDI 2.0 Clip File: UMP payload is not 32-bit word aligned".into(),
        ));
    }

    let words: Vec<u32> = payload
        .chunks_exact(4)
        .map(|c| u32::from_be_bytes([c[0], c[1], c[2], c[3]]))
        .collect();

    let mut ppq: u16 = 480;
    let mut bpm: f64 = 120.0;
    let mut tick: i64 = 0;
    type ActiveNote = (i64, u16, f64);
    let mut pending_pitch_7_25: HashMap<(u8, u8), VecDeque<u32>> = HashMap::new();
    let mut active: HashMap<(u8, u8), VecDeque<ActiveNote>> = HashMap::new();
    let mut notes: Vec<Midi2NoteEvent> = Vec::new();

    let mut i = 0usize;
    while i < words.len() {
        let w0 = words[i];
        let mt = ((w0 >> 28) & 0x0F) as u8;
        let wc = ump_word_count(mt);
        if i + wc > words.len() {
            return Err(IoError::Midi("truncated UMP packet in MIDI 2.0 Clip File".into()));
        }
        match mt {
            0x0 => {
                let status = ((w0 >> 20) & 0x0F) as u8;
                match status {
                    0x3 => {
                        let parsed_ppq = (w0 & 0xFFFF) as u16;
                        if parsed_ppq == 0 {
                            return Err(IoError::Midi("MIDI 2.0 DCTPQ must be positive".into()));
                        }
                        ppq = parsed_ppq;
                    }
                    0x4 => {
                        tick = tick.saturating_add((w0 & 0x000F_FFFF) as i64);
                    }
                    _ => {}
                }
            }
            0x4 => {
                let w1 = words[i + 1];
                let status = ((w0 >> 20) & 0x0F) as u8;
                let ch = ((w0 >> 16) & 0x0F) as u8;
                let note = ((w0 >> 8) & 0x7F) as u8;
                let attr_type = (w0 & 0xFF) as u8;
                match status {
                    0x6 => {
                        // Per-Note Pitch Management (32-bit Pitch 7.25)
                        pending_pitch_7_25
                            .entry((ch, note))
                            .or_default()
                            .push_back(w1);
                    }
                    0x9 => {
                        let vel16 = ((w1 >> 16) & 0xFFFF) as u16;
                        let attr_data = (w1 & 0xFFFF) as u16;
                        let hz = if let Some(p725) = pending_pitch_7_25
                            .get_mut(&(ch, note))
                            .and_then(VecDeque::pop_front)
                        {
                            pitch_7_25_to_hz(p725)
                        } else if attr_type == MIDI2_ATTR_PITCH_7_9 {
                            pitch_7_9_to_hz(attr_data)
                        } else {
                            440.0 * 2.0_f64.powf((note as f64 - 69.0) / 12.0)
                        };
                        active
                            .entry((ch, note))
                            .or_default()
                            .push_back((tick, vel16, hz));
                    }
                    0x8 => {
                        if let Some((start_t, vel16, hz)) = active
                            .get_mut(&(ch, note))
                            .and_then(VecDeque::pop_front)
                        {
                            let dur_t = (tick - start_t).max(1);
                            let onset = Rational::new(start_t, ppq as i64)
                                .map_err(|e| IoError::Midi(e.to_string()))?;
                            let duration = Rational::new(dur_t, ppq as i64)
                                .map_err(|e| IoError::Midi(e.to_string()))?;
                            notes.push(Midi2NoteEvent {
                                onset,
                                duration,
                                midi_note: note,
                                freq_hz: hz,
                                velocity_16: vel16,
                                channel: ch,
                            });
                        }
                    }
                    _ => {}
                }
            }
            0xD => {
                let status_bank = ((w0 >> 8) & 0xFF) as u8;
                let status = (w0 & 0xFF) as u8;
                if status_bank == 0x00 && status == 0x00 {
                    let ten_ns = words[i + 1];
                    if ten_ns > 0 {
                        bpm = 6_000_000_000.0 / (ten_ns as f64);
                    }
                }
            }
            _ => {}
        }
        i += wc;
    }

    notes.sort_by_key(|n| (n.onset, n.channel, n.midi_note));
    Ok(DecodedMidi2Clip {
        ppq,
        bpm,
        notes,
        ump_word_count: words.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use amadeus_core::{FiveLimitJI, Pitch, SpelledEdo, TimedEvent};

    #[test]
    fn pitch_7_25_achieves_sub_millicent_roundtrip_accuracy() {
        for hz in [27.5, 261.6256 * 1.25, 432.0, 440.0, 1234.5678, 4186.01] {
            let enc = hz_to_pitch_7_25(hz);
            let dec = pitch_7_25_to_hz(enc);
            let err_cents = 1200.0 * (dec / hz).log2();
            assert!(
                err_cents.abs() < 0.0001,
                "Pitch 7.25 error {err_cents:.6}c exceeded 0.0001c for {hz} Hz"
            );
        }
    }

    #[test]
    fn midi2_clip_roundtrips_5limit_ji_and_31edo_microtuning_exactly() {
        let tl = Timeline::from_events(vec![
            TimedEvent::new(Rational::ZERO, Rational::from_int(2), NoteEvent::new(Pitch::C4, 100)),
            TimedEvent::new(
                Rational::ZERO,
                Rational::from_int(2),
                NoteEvent::new("E4".parse().unwrap(), 92),
            ),
            TimedEvent::new(
                Rational::from_int(2),
                Rational::from_int(2),
                NoteEvent::new("C#4".parse().unwrap(), 96),
            ),
            TimedEvent::new(
                Rational::from_int(2),
                Rational::from_int(2),
                NoteEvent::new("Db4".parse().unwrap(), 88),
            ),
        ]);

        // 5-Limit JI: E4 is pure 5:4 (-13.686 cents from 12-TET)
        let ji = FiveLimitJI::from_tonic(Pitch::C4, 440.0);
        let opts = Midi2Options {
            bpm: 132.0,
            ppq: 480,
            swing_ratio: 0.5,
            group: 0,
        };
        let bytes = encode_midi2_clip_bytes(&tl, &ji, &opts).unwrap();
        assert_eq!(&bytes[..8], SMF2CLIP_MAGIC);
        let dec = decode_midi2_clip_bytes(&bytes).unwrap();
        assert_eq!(dec.ppq, 480);
        assert!((dec.bpm - 132.0).abs() < 0.01);
        assert_eq!(dec.notes.len(), 4);

        let expected_e4 = ji.freq_hz("E4".parse().unwrap());
        let e4_ev = dec.notes.iter().find(|n| n.midi_note == 64).unwrap();
        let err_c = 1200.0 * (e4_ev.freq_hz / expected_e4).log2();
        assert!(err_c.abs() < 0.001, "5-Limit JI E4 MIDI 2.0 err = {err_c:.6}c");
        assert!(e4_ev.velocity_16 > 40_000);

        // 31-EDO: C#4 and Db4 have distinct microtonal Hz (~38.7 cents diesis apart)!
        let edo31 = SpelledEdo::edo31(440.0);
        let bytes31 = encode_midi2_clip_bytes(&tl, &edo31, &opts).unwrap();
        let dec31 = decode_midi2_clip_bytes(&bytes31).unwrap();
        assert_eq!(dec31.notes.len(), 4);
        let diesis: Vec<f64> = dec31
            .notes
            .iter()
            .filter(|n| n.midi_note == 61)
            .map(|n| n.freq_hz)
            .collect();
        assert_eq!(diesis.len(), 2);
        let diff_cents = (1200.0 * (diesis[1] / diesis[0]).log2()).abs();
        assert!(diff_cents > 30.0, "31-EDO C#4 vs Db4 must differ by ~38.7c, got {diff_cents:.2}c");
    }

    #[test]
    fn midi2_decoder_rejects_malformed_inputs_safely() {
        assert!(decode_midi2_clip_bytes(&[]).is_err());
        assert!(decode_midi2_clip_bytes(b"MThd\x00\x00\x00\x06").is_err());
        assert!(decode_midi2_clip_bytes(b"SMF2CLIP\x00\x01").is_err());
        // Truncated 64-bit MT=4 packet (only 1 word)
        let mut trunc = SMF2CLIP_MAGIC.to_vec();
        trunc.extend_from_slice(&0x4090_3C00_u32.to_be_bytes());
        assert!(decode_midi2_clip_bytes(&trunc).is_err());
    }
}
