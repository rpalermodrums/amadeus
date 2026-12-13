//! Optional pure-Rust SoundFont2 (`.sf2`) rendering via `rustysynth` (native & WASM).

use std::io::Cursor;
use std::sync::Arc;

use amadeus_core::Timeline;
use amadeus_io::{apply_swing_qn, NoteEvent};
use rustysynth::{SoundFont, Synthesizer, SynthesizerSettings};

use crate::{AuditionConfig, AudioError, StereoBuffer};

/// Render a `Timeline<NoteEvent>` through any SoundFont2 (`.sf2`) byte buffer.
pub fn render_timeline_sf2(
    timeline: &Timeline<NoteEvent>,
    sf2_bytes: &[u8],
    config: &AuditionConfig,
    program: i32,
) -> Result<StereoBuffer, AudioError> {
    let mut cursor = Cursor::new(sf2_bytes);
    let sf = Arc::new(
        SoundFont::new(&mut cursor).map_err(|e| AudioError::SoundFont(e.to_string()))?,
    );
    let settings = SynthesizerSettings::new(config.sample_rate as i32);
    let mut synth =
        Synthesizer::new(&sf, &settings).map_err(|e| AudioError::SoundFont(e.to_string()))?;
    synth.process_midi_message(0, 0xC0, program.clamp(0, 127), 0);

    let bpm = config.bpm.clamp(20.0, 400.0);
    let sec_per_qn = 60.0 / bpm;
    let total_qn = apply_swing_qn(timeline.total_duration().to_f64(), config.swing_ratio);
    let total_sec = (total_qn * sec_per_qn + config.tail_seconds).max(0.25);
    let total_frames = (total_sec * config.sample_rate as f64).ceil() as usize;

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
        let s_qn = apply_swing_qn(ev.onset.to_f64(), config.swing_ratio);
        let e_qn = apply_swing_qn(ev.end().to_f64(), config.swing_ratio);
        let s_f = (s_qn.max(0.0) * sec_per_qn * config.sample_rate as f64).round() as usize;
        let e_f = (e_qn.max(s_qn + 0.02) * sec_per_qn * config.sample_rate as f64).round() as usize;
        sched.push(Scheduled {
            frame: s_f,
            is_on: true,
            ch: ev.value.channel as i32,
            key: key as i32,
            vel: ev.value.velocity as i32,
        });
        sched.push(Scheduled {
            frame: e_f.max(s_f + 1),
            is_on: false,
            ch: ev.value.channel as i32,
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
    Ok(StereoBuffer {
        sample_rate: config.sample_rate,
        samples,
    })
}
