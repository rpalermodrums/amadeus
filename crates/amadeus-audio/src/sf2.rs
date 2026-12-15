//! Optional pure-Rust SoundFont2 (`.sf2`) rendering via `rustysynth` (native & WASM).

use std::io::Cursor;
use std::sync::Arc;

use amadeus_core::Timeline;
use amadeus_io::{apply_swing_qn, NoteEvent};
use rustysynth::{SoundFont, Synthesizer, SynthesizerSettings};

use crate::synth::soft_limit;
use crate::{AuditionConfig, AudioError, StereoBuffer};

/// Render a `Timeline<NoteEvent>` through any SoundFont2 (`.sf2`) byte buffer.
pub fn render_timeline_sf2(
    timeline: &Timeline<NoteEvent>,
    sf2_bytes: &[u8],
    config: &AuditionConfig,
    program: i32,
) -> Result<StereoBuffer, AudioError> {
    let sample_rate = config.sample_rate.clamp(8_000, 192_000);
    let mut cursor = Cursor::new(sf2_bytes);
    let sf = Arc::new(
        SoundFont::new(&mut cursor).map_err(|e| AudioError::SoundFont(e.to_string()))?,
    );
    let settings = SynthesizerSettings::new(sample_rate as i32);
    let mut synth =
        Synthesizer::new(&sf, &settings).map_err(|e| AudioError::SoundFont(e.to_string()))?;
    let clamped_program = program.clamp(0, 127);
    // Apply program change across all non-percussion channels (plus any active channel)
    let mut active_channels = [false; 16];
    active_channels[0] = true;
    for ev in timeline.events() {
        let ch = (ev.value.channel as usize) & 0x0F;
        if ch != 9 {
            active_channels[ch] = true;
        }
    }
    for (ch, &used) in active_channels.iter().enumerate() {
        if used {
            synth.process_midi_message(ch as i32, 0xC0, clamped_program, 0);
        }
    }

    let bpm = if config.bpm.is_finite() {
        config.bpm.clamp(20.0, 400.0)
    } else {
        120.0
    };
    let swing_ratio = if config.swing_ratio.is_finite() {
        config.swing_ratio.clamp(0.5, 0.75)
    } else {
        0.5
    };
    let tail_seconds = if config.tail_seconds.is_finite() {
        config.tail_seconds.clamp(0.0, 10.0)
    } else {
        0.65
    };
    let sec_per_qn = 60.0 / bpm;
    let raw_beats = timeline
        .total_duration()
        .to_f64()
        .max(config.min_total_beats.filter(|b| b.is_finite()).unwrap_or(0.0))
        .max(0.0);
    let total_qn = apply_swing_qn(raw_beats, swing_ratio);
    let total_sec = (total_qn * sec_per_qn + tail_seconds).clamp(0.25, 600.0);
    let total_frames = (total_sec * sample_rate as f64).ceil() as usize;

    #[derive(Clone, Copy)]
    struct Scheduled {
        frame: usize,
        is_on: bool,
        ch: i32,
        key: i32,
        vel: i32,
    }
    let mut sched = Vec::with_capacity(timeline.len() * 2);
    for ev in timeline.events() {
        let Some(key) = ev.value.pitch.midi() else { continue };
        let s_qn = apply_swing_qn(ev.onset.to_f64(), swing_ratio);
        let e_qn = apply_swing_qn(ev.end().to_f64(), swing_ratio);
        let s_f = (s_qn.max(0.0) * sec_per_qn * sample_rate as f64).round() as usize;
        let e_f = (e_qn.max(s_qn + 0.02) * sec_per_qn * sample_rate as f64).round() as usize;
        sched.push(Scheduled {
            frame: s_f,
            is_on: true,
            ch: (ev.value.channel & 0x0F) as i32,
            key: key as i32,
            vel: ev.value.velocity as i32,
        });
        sched.push(Scheduled {
            frame: e_f.max(s_f + 1),
            is_on: false,
            ch: (ev.value.channel & 0x0F) as i32,
            key: key as i32,
            vel: 0,
        });
    }
    sched.sort_by_key(|m| (m.frame, m.is_on));

    let mut left = vec![0.0_f32; total_frames];
    let mut right = vec![0.0_f32; total_frames];
    let mut cursor_frame = 0usize;
    for msg in sched {
        let target = msg.frame.min(total_frames);
        if target > cursor_frame {
            synth.render(&mut left[cursor_frame..target], &mut right[cursor_frame..target]);
            cursor_frame = target;
        }
        if msg.is_on {
            synth.note_on(msg.ch, msg.key, msg.vel);
        } else {
            synth.note_off(msg.ch, msg.key);
        }
    }
    if cursor_frame < total_frames {
        synth.render(&mut left[cursor_frame..], &mut right[cursor_frame..]);
    }

    let mut samples = Vec::with_capacity(total_frames * 2);
    for i in 0..total_frames {
        samples.push(left[i]);
        samples.push(right[i]);
    }
    soft_limit(&mut samples);
    Ok(StereoBuffer {
        sample_rate,
        samples,
    })
}
