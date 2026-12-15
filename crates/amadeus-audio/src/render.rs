//! Musical audition renderer with swing microtiming, chord strum, melody boost, and voice masking.

use amadeus_core::{Chord, EqualTemperament, Rational, Scale, TimedEvent, Timeline, TuningSystem};
use amadeus_io::{apply_swing_qn, NoteEvent};
use serde::{Deserialize, Serialize};

use crate::synth::{apply_room_ambience, mix_groove_drums, mix_voice, soft_limit, DrumGroove, SynthPatch};

/// Interleaved stereo floating-point PCM buffer (`L, R, L, R...`).
#[derive(Debug, Clone)]
pub struct StereoBuffer {
    pub sample_rate: u32,
    pub samples: Vec<f32>,
}

impl StereoBuffer {
    pub fn duration_seconds(&self) -> f64 {
        if self.sample_rate == 0 {
            return 0.0;
        }
        (self.samples.len() / 2) as f64 / self.sample_rate as f64
    }

    pub fn rms(&self) -> f32 {
        if self.samples.is_empty() {
            return 0.0;
        }
        let sum: f32 = self.samples.iter().map(|&s| s * s).sum();
        (sum / self.samples.len() as f32).sqrt()
    }
}

/// Configuration for immediate ear auditioning.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditionConfig {
    pub bpm: f64,
    /// Eighth-note swing ratio (`0.50` = straight, `0.62` = classic jazz swing).
    pub swing_ratio: f64,
    /// Subtle upward arpeggiation roll across simultaneous chord tones (milliseconds).
    pub strum_ms: f64,
    /// Extra gain (dB) applied to the highest simultaneous voice (melody clarity).
    pub melody_boost_db: f64,
    /// Optional per-voice mute/solo mask (`Some(vec![true, false, false, true])` solos outer voices).
    pub voice_mask: Option<Vec<bool>>,
    pub sample_rate: u32,
    pub tail_seconds: f64,
    pub patch: SynthPatch,
    /// Optional separate lead instrument patch for `voice_index == 5` (e.g. `TenorSax`, `JazzGuitar`, `Vibraphone`),
    /// turning the trio into a realistic stereo Jazz Quartet with crystal-clear timbre separation!
    pub solo_patch: Option<SynthPatch>,
    /// Optional per-voice instrument overrides `(voice_index, SynthPatch)` for multi-horn / multi-frontline
    /// jazz ensembles (e.g. `5 => TenorSax`, `6 => MutedTrumpet`, `7 => JazzGuitar`).
    #[serde(default)]
    pub voice_patches: Vec<(usize, SynthPatch)>,
    /// Optional per-voice stereo stage panning `(voice_index, pan in -1.0..=1.0)` for crystal-clear
    /// left/right separation between contrapuntal front-line horns!
    #[serde(default)]
    pub voice_pans: Vec<(usize, f32)>,
    /// Optional subtle acoustic jazz ride cymbal + 2/4 hi-hat swing pulse.
    pub swing_drums: bool,
    /// Drum groove style when `swing_drums` is enabled.
    pub drum_groove: DrumGroove,
    /// Optional exact minimum musical length (in beats) so continuous barline loops stay sample-accurate.
    pub min_total_beats: Option<f64>,
    /// Render `voice_index == 0` using acoustic `UprightBass` for real jazz trio separation.
    pub upright_bass_voice0: bool,
    /// Subtle stereo concert-room warmth.
    pub room_ambience: bool,
}

impl Default for AuditionConfig {
    fn default() -> Self {
        Self {
            bpm: 120.0,
            swing_ratio: 0.5,
            strum_ms: 18.0,
            melody_boost_db: 2.0,
            voice_mask: None,
            sample_rate: 44_100,
            tail_seconds: 0.65,
            patch: SynthPatch::ElectricPiano,
            solo_patch: None,
            voice_patches: Vec::new(),
            voice_pans: Vec::new(),
            swing_drums: false,
            drum_groove: DrumGroove::Swing,
            min_total_beats: None,
            upright_bass_voice0: false,
            room_ambience: true,
        }
    }
}

impl AuditionConfig {
    pub fn jazz() -> Self {
        Self {
            bpm: 144.0,
            swing_ratio: 0.62,
            strum_ms: 20.0,
            melody_boost_db: 2.5,
            ..Default::default()
        }
    }
}

/// Apply silky jazz double-time 16th feel (`54%` swing inside each half-beat) so 16th-note
/// flurries flow smoothly while keeping every beat & half-beat dead-locked to the pocket.
#[inline]
fn double_time_16th_qn(qn: f64, swing_ratio: f64) -> f64 {
    if swing_ratio <= 0.51 {
        return qn;
    }
    let half_idx = (qn * 2.0).floor();
    let sub = qn * 2.0 - half_idx; // 0.0..1.0 inside each eighth-note slot
    let dt_ratio = 0.54;
    let swung_sub = if sub <= 0.5 {
        (sub / 0.5) * dt_ratio
    } else {
        dt_ratio + ((sub - 0.5) / 0.5) * (1.0 - dt_ratio)
    };
    (half_idx + swung_sub) * 0.5
}

/// Apply swing mapping to a `Rational` beat position WITHOUT double-swinging true triplets
/// or lurching double-time 16th-note runs!
#[inline]
fn swing_rational(r: Rational, is_double_time_16th: bool, swing_ratio: f64) -> f64 {
    if r.den() % 3 == 0 {
        r.to_f64()
    } else if is_double_time_16th {
        double_time_16th_qn(r.to_f64(), swing_ratio)
    } else {
        apply_swing_qn(r.to_f64(), swing_ratio)
    }
}

/// Render an arbitrary `Timeline<NoteEvent>` into stereo PCM using the supplied tuning system.
pub fn render_timeline(
    timeline: &Timeline<NoteEvent>,
    config: &AuditionConfig,
    tuning: &dyn TuningSystem,
) -> StereoBuffer {
    let sample_rate = config.sample_rate.clamp(8_000, 192_000);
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
    let mut samples = vec![0.0_f32; total_frames * 2];

    let strum_sec = if config.strum_ms.is_finite() {
        config.strum_ms.clamp(0.0, 250.0) / 1000.0
    } else {
        0.0
    };
    let boost_db = if config.melody_boost_db.is_finite() {
        config.melody_boost_db.clamp(-12.0, 12.0)
    } else {
        0.0
    };
    let melody_mult = 10.0_f32.powf((boost_db as f32) / 20.0);

    // Group simultaneous onsets reusing one scratch buffer (zero per-onset Vec allocations)
    let events = timeline.events();
    let mut group: Vec<&TimedEvent<NoteEvent>> = Vec::with_capacity(16);
    let mut i = 0;
    while i < events.len() {
        let onset = events[i].onset;
        let mut j = i + 1;
        while j < events.len() && events[j].onset == onset {
            j += 1;
        }
        group.clear();
        group.extend(events[i..j].iter());
        group.sort_by_key(|e| e.value.pitch);

        let group_len = group.len();
        let frontline_simul = group.iter().filter(|e| e.value.voice_index >= 5).count();
        let mut comp_rank = 0usize;

        for (rank, &ev) in group.iter().enumerate() {
            if let Some(mask) = &config.voice_mask {
                if !mask.get(ev.value.voice_index).copied().unwrap_or(true) {
                    continue;
                }
            }
            let is_dt16 = ev.duration <= Rational::SIXTEENTH
                && ev.onset.den() <= 4
                && ev.end().den() <= 4;
            let start_qn = swing_rational(ev.onset, is_dt16, swing_ratio);
            let end_qn = swing_rational(ev.end(), is_dt16, swing_ratio);
            let role_offset_sec = if config.upright_bass_voice0 {
                match ev.value.voice_index {
                    0 => 0.0, // Bass locked sample-accurately to drums!
                    v if v >= 5 => {
                        // Expressive jazz frontline pocket (with subtle ±2ms independent humanization per player
                        // so 2-horn & 3-horn sections feel like live humans breathing together, NEVER robotic!):
                        let h = ((ev
                            .onset
                            .num()
                            .wrapping_mul(2654435761)
                            .wrapping_add((v as i64).wrapping_mul(104_729)))
                            & 0xFF) as f64;
                        let jitter = ((h / 255.0) - 0.5) * 0.0036;
                        if is_dt16 {
                            0.0025 + jitter * 0.45
                        } else if ev.value.velocity >= 96 {
                            // Accented "doo-DAT" upbeats & phrase peaks relax slightly for juicy swing layback!
                            0.0085 + jitter
                        } else {
                            0.0055 + jitter
                        }
                    }
                    _ => {
                        // Crisp gentle chord roll ONLY across comping fingers (0, 5.5, 11, 16.5 ms)
                        let r = comp_rank;
                        comp_rank += 1;
                        let comp_strum = strum_sec.min(0.006);
                        r as f64 * comp_strum + 0.002
                    }
                }
            } else {
                rank as f64 * strum_sec
            };
            let start_sec = (start_qn * sec_per_qn + role_offset_sec).max(0.0);
            let dur_sec = ((end_qn - start_qn) * sec_per_qn).max(0.045);
            let freq = tuning.freq_hz(ev.value.pitch);

            let mut gain = (ev.value.velocity as f32 / 127.0) * 0.24;
            let explicit_patch = config
                .voice_patches
                .iter()
                .find(|&&(vi, _)| vi == ev.value.voice_index)
                .map(|&(_, p)| p);
            let voice_patch = if let Some(p) = explicit_patch {
                p
            } else if config.upright_bass_voice0 && ev.value.voice_index == 0 {
                SynthPatch::UprightBass
            } else if ev.value.voice_index >= 5 {
                config.solo_patch.unwrap_or(config.patch)
            } else {
                config.patch
            };

            let explicit_pan = config
                .voice_pans
                .iter()
                .find(|&&(vi, _)| vi == ev.value.voice_index)
                .map(|&(_, pan)| pan);

            let pan = if config.upright_bass_voice0 {
                match ev.value.voice_index {
                    0 => {
                        // Upright bass: warm, centered, solid foundation
                        gain *= 1.32;
                        explicit_pan.unwrap_or(-0.06)
                    }
                    v if v >= 5 => {
                        // Singing front-line soloist / multi-horn section:
                        // Balanced per instrument + gentle simultaneous-horn headroom scaling!
                        gain *= match voice_patch {
                            SynthPatch::TenorSax => 1.34,
                            SynthPatch::MutedTrumpet => 1.28,
                            SynthPatch::JazzGuitar => 1.46,
                            SynthPatch::Vibraphone => 1.32,
                            _ => 1.44,
                        };
                        if frontline_simul >= 2 {
                            // Clean multi-horn blend (Lead slightly brighter, inner/lower harmony tucked smoothly!)
                            gain *= if v == 5 {
                                0.94
                            } else if frontline_simul >= 3 {
                                0.78
                            } else {
                                0.86
                            };
                        }
                        explicit_pan.unwrap_or(match v {
                            5 => 0.12,
                            6 => -0.26,
                            7 => 0.30,
                            _ => 0.0,
                        })
                    }
                    _ => {
                        // Comping piano/Rhodes: velvety, warm, tucked cleanly underneath soloist!
                        gain *= 0.66;
                        if group_len > 1 && rank + 1 == group_len {
                            gain *= 1.12;
                        }
                        explicit_pan.unwrap_or(
                            (((ev.value.pitch.semitones() as f32 - 58.0) / 36.0) - 0.16)
                                .clamp(-0.46, 0.14),
                        )
                    }
                }
            } else {
                if group_len > 1 && rank + 1 == group_len {
                    gain *= melody_mult;
                }
                // Piano-bench stereo image: lower notes slightly left, upper notes slightly right
                explicit_pan.unwrap_or(((ev.value.pitch.semitones() as f32 - 48.0) / 36.0).clamp(-0.55, 0.55))
            };
            mix_voice(
                &mut samples,
                sample_rate,
                start_sec,
                dur_sec,
                freq,
                gain,
                pan,
                voice_patch,
            );
        }
        i = j;
    }

    if config.swing_drums {
        mix_groove_drums(
            &mut samples,
            sample_rate,
            raw_beats,
            bpm,
            swing_ratio,
            config.drum_groove,
        );
    }
    if config.room_ambience {
        apply_room_ambience(&mut samples, sample_rate);
    }

    soft_limit(&mut samples);
    StereoBuffer {
        sample_rate,
        samples,
    }
}

/// Build a playable `Timeline<NoteEvent>` for a single `Chord`.
pub fn chord_to_timeline(chord: &Chord, root_octave: i16, beats: Rational) -> Timeline<NoteEvent> {
    let pitches = chord.default_voicing(root_octave);
    let events = pitches
        .into_iter()
        .enumerate()
        .map(|(idx, p)| TimedEvent::new(Rational::ZERO, beats, NoteEvent::new(p, 96).with_voice(idx)))
        .collect();
    Timeline::from_events(events)
}

/// Render a single chord directly to stereo PCM.
pub fn render_chord(chord: &Chord, root_octave: i16, beats: Rational, config: &AuditionConfig) -> StereoBuffer {
    let tl = chord_to_timeline(chord, root_octave, beats);
    render_timeline(&tl, config, &EqualTemperament::default())
}

/// Build an ascending-then-descending eighth-note `Timeline<NoteEvent>` for a `Scale`.
pub fn scale_to_timeline(scale: &Scale, start_octave: i16, include_descending: bool) -> Timeline<NoteEvent> {
    let mut seq = scale.one_octave(start_octave);
    if include_descending && seq.len() > 1 {
        let mut desc = seq[..seq.len() - 1].to_vec();
        desc.reverse();
        seq.extend(desc);
    }
    let step = Rational::EIGHTH;
    let events = seq
        .into_iter()
        .enumerate()
        .map(|(idx, p)| {
            let onset = Rational::from_int(idx as i64) * step;
            let vel = if idx % 2 == 0 { 102 } else { 86 };
            TimedEvent::new(onset, step, NoteEvent::new(p, vel))
        })
        .collect();
    Timeline::from_events(events)
}

/// Render a scale ascending (and optionally descending) to stereo PCM.
pub fn render_scale(
    scale: &Scale,
    start_octave: i16,
    include_descending: bool,
    config: &AuditionConfig,
) -> StereoBuffer {
    let tl = scale_to_timeline(scale, start_octave, include_descending);
    render_timeline(&tl, config, &EqualTemperament::default())
}

/// Build a chord progression `Timeline<NoteEvent>`.
pub fn progression_to_timeline(
    chords: &[Chord],
    root_octave: i16,
    beats_per_chord: Rational,
) -> Timeline<NoteEvent> {
    let mut events = Vec::new();
    for (ci, chord) in chords.iter().enumerate() {
        let onset = Rational::from_int(ci as i64) * beats_per_chord;
        for (vi, p) in chord.default_voicing(root_octave).into_iter().enumerate() {
            events.push(TimedEvent::new(
                onset,
                beats_per_chord,
                NoteEvent::new(p, 92).with_voice(vi),
            ));
        }
    }
    Timeline::from_events(events)
}

/// Render a chord progression directly to stereo PCM.
pub fn render_progression(
    chords: &[Chord],
    root_octave: i16,
    beats_per_chord: Rational,
    config: &AuditionConfig,
) -> StereoBuffer {
    let tl = progression_to_timeline(chords, root_octave, beats_per_chord);
    render_timeline(&tl, config, &EqualTemperament::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_audible_non_clipping_chord() {
        let chord: Chord = "Cmaj9#11".parse().unwrap();
        let buf = render_chord(&chord, 3, Rational::from_int(2), &AuditionConfig::default());
        assert!(buf.duration_seconds() > 1.0);
        assert!(buf.rms() > 0.05, "expected audible RMS, got {}", buf.rms());
        assert!(buf.samples.iter().all(|&s| s.abs() <= 1.0));
    }
}
