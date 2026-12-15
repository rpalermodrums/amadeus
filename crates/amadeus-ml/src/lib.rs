#![forbid(unsafe_code)]
//! `amadeus-ml` — Optional out-of-core polyphonic PCM / WAV Audio-to-Score transcription &
//! external neural sidecar bridge layered *atop* `amadeus-core`, `amadeus-score`, and `amadeus-io`
//! (ADR-010: `amadeus-core` stays 100% pure, deterministic, and weight-free).
//!
//! Pipeline:
//! 1. Multi-frame Hann-windowed log-frequency Constant-Q Transform (CQT) + **Klapuri iterative
//!    overtone peeling** (`2nd..6th` partials) — OR pluggable [`ExternalSidecarFrameSpec`] frame
//!    posteriors from an optional ONNX/Candle/WebGPU model.
//! 2. Onset / sustain / offset hysteresis polyphonic note tracker with beat quantization.
//! 3. **`PS13s1`** contextual enharmonic pitch spelling (`amadeus_core::spell_midi_notes`).
//! 4. **`VoSA`** contig-based polyphonic voice separation (`amadeus_core::separate_voices_vosa`).
//! 5. Hierarchical [`amadeus_score::Score`] + **MusicXML 4.0** + **ABC 2.1** engraving output!

use std::collections::BTreeMap;
use std::io::Cursor;

use amadeus_core::{
    find_key, separate_voices_vosa, spell_midi_notes, Meter, Pitch, Ps13Config, Rational,
    TimedEvent, Timeline, VoiceStream,
};
use amadeus_io::{encode_abc, encode_musicxml_score};
use amadeus_score::{Score, ScoreNote};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors returned by `amadeus-ml` transcription or sidecar decoding.
#[derive(Debug, Error)]
pub enum MlError {
    #[error("invalid audio input: {0}")]
    InvalidAudio(String),
    #[error("WAV decoding error: {0}")]
    WavDecode(String),
    #[error("invalid external sidecar frame spec: {0}")]
    SidecarSpec(String),
}

/// Configuration for polyphonic audio-to-score transcription.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TranscribeConfig {
    /// Tempo in BPM used to quantize detected note onsets and durations to exact [`Rational`] beats.
    pub bpm: f64,
    /// Lowest MIDI pitch to track (inclusive, default `36` = C2).
    pub min_midi: u8,
    /// Highest MIDI pitch to track (inclusive, default `84` = C6).
    pub max_midi: u8,
    /// Frame hop size in milliseconds (default `40.0` ms).
    pub hop_ms: f64,
    /// Normalized posterior threshold `[0..1]` required to open a new note onset.
    pub onset_threshold: f32,
    /// Lower normalized posterior threshold `[0..1]` to sustain an active note (hysteresis).
    pub sustain_threshold: f32,
    /// Minimum duration in milliseconds for a tracked note to be kept (filters transient glitches).
    pub min_note_ms: f64,
    /// Maximum simultaneous fundamentals kept per frame (default `6`).
    pub max_polyphony: usize,
    /// Klapuri iterative overtone peeling attenuation factor for `2nd..6th` partials (`0.0..=1.0`).
    pub overtone_peel_strength: f32,
    /// Maximum number of `VoSA` polyphonic voice streams (`Some(4)` = SATB).
    pub max_voices: Option<usize>,
    /// Beat grid subdivision denominator for quantization (`4` = sixteenth notes, `2` = eighths).
    pub quantize_subdivision: i64,
    /// Title embedded in the generated [`Score`], MusicXML 4.0, and ABC 2.1 output.
    pub title: String,
}

impl Default for TranscribeConfig {
    fn default() -> Self {
        Self {
            bpm: 120.0,
            min_midi: 36,
            max_midi: 84,
            hop_ms: 40.0,
            onset_threshold: 0.22,
            sustain_threshold: 0.12,
            min_note_ms: 80.0,
            max_polyphony: 6,
            overtone_peel_strength: 0.72,
            max_voices: Some(4),
            quantize_subdivision: 4,
            title: "Transcribed Audio".to_string(),
        }
    }
}

/// Frame-by-frame pitch salience / posterior matrix produced by any [`TranscriptionBackend`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FramePosteriors {
    pub frame_hop_sec: f64,
    pub min_midi: u8,
    pub max_midi: u8,
    /// `frames[t][midi - min_midi]` in `[0.0, 1.0]`.
    pub frames: Vec<Vec<f32>>,
}

/// JSON-serializable schema allowing external ONNX / Candle / WebGPU neural models to feed
/// frame posteriors directly into `amadeus-ml`'s deterministic note-tracker + `PS13s1` + `VoSA` pipeline.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalSidecarFrameSpec {
    pub backend_name: String,
    pub model_id: String,
    pub sample_rate: u32,
    pub frame_hop_sec: f64,
    pub min_midi: u8,
    pub max_midi: u8,
    pub frames: Vec<Vec<f32>>,
}

/// Pluggable front-end acoustic salience / neural posterior backend (ADR-010).
pub trait TranscriptionBackend {
    fn name(&self) -> &'static str;
    fn compute_frame_posteriors(
        &self,
        mono: &[f32],
        sample_rate: u32,
        cfg: &TranscribeConfig,
    ) -> Result<FramePosteriors, MlError>;
}

/// Default pure-Rust zero-weight backend: Hann-windowed log-frequency CQT + Klapuri iterative
/// overtone peeling (`2nd..6th` partials).
#[derive(Debug, Clone, Copy, Default)]
pub struct CqtKlapuriBackend;

impl TranscriptionBackend for CqtKlapuriBackend {
    fn name(&self) -> &'static str {
        "cqt-klapuri-v1"
    }

    fn compute_frame_posteriors(
        &self,
        mono: &[f32],
        sample_rate: u32,
        cfg: &TranscribeConfig,
    ) -> Result<FramePosteriors, MlError> {
        if !(4_000..=384_000).contains(&sample_rate) {
            return Err(MlError::InvalidAudio(format!(
                "unsupported sample_rate {sample_rate}"
            )));
        }
        let min_m = cfg.min_midi.min(cfg.max_midi);
        let max_m = cfg.max_midi.max(cfg.min_midi).min(108);
        let n_bins = (max_m - min_m + 1) as usize;
        let sr = sample_rate as f64;
        let hop_samples = ((cfg.hop_ms.clamp(10.0, 200.0) / 1000.0) * sr).round() as usize;
        let hop_samples = hop_samples.max(64);
        let frame_hop_sec = (hop_samples as f64) / sr;

        if mono.len() < 128 {
            return Ok(FramePosteriors {
                frame_hop_sec,
                min_midi: min_m,
                max_midi: max_m,
                frames: Vec::new(),
            });
        }

        // Precompute Hann-windowed CQT quadrature kernels for each semitone bin (capped at 4096 samples for WASM speed)
        // Q ≈ 1 / (2^(1/12) - 1) ≈ 16.817 -> use 14 cycles per bin clamped to [256, 4096]
        let mut kernels: Vec<(usize, Vec<f32>, Vec<f32>)> = Vec::with_capacity(n_bins);
        for bi in 0..n_bins {
            let midi = min_m + (bi as u8);
            let freq = 440.0 * 2.0_f64.powf((midi as f64 - 69.0) / 12.0);
            let ideal_len = ((14.0 * sr) / freq).round() as usize;
            let win_len = ideal_len.clamp(256, 4096).min(mono.len());
            let mut cos_k = Vec::with_capacity(win_len);
            let mut sin_k = Vec::with_capacity(win_len);
            let norm = 2.0 / (win_len as f64);
            let omega = std::f64::consts::TAU * freq / sr;
            let denom = (win_len.saturating_sub(1)).max(1) as f64;
            for n in 0..win_len {
                let hann = 0.5 * (1.0 - (std::f64::consts::TAU * (n as f64) / denom).cos());
                let w = hann * norm;
                let phase = omega * (n as f64);
                cos_k.push((w * phase.cos()) as f32);
                sin_k.push((w * phase.sin()) as f32);
            }
            kernels.push((win_len, cos_k, sin_k));
        }

        // Harmonic offsets in semitones & weights for Klapuri iterative salience + overtone peeling:
        // 2nd (+12), 3rd (+19), 4th (+24), 5th (+28), 6th (+31)
        const PARTIALS: [(usize, f32); 5] = [
            (12, 0.50),
            (19, 0.34),
            (24, 0.24),
            (28, 0.16),
            (31, 0.12),
        ];

        let peel = cfg.overtone_peel_strength.clamp(0.0, 1.0);
        let max_poly = cfg.max_polyphony.clamp(1, 12);

        let mut raw_frames: Vec<Vec<f32>> = Vec::new();
        let mut global_peak = 1e-6_f32;
        let mut center = hop_samples / 2;

        while center < mono.len() {
            // 1. Compute CQT magnitude per semitone bin centered at `center`
            let mut spec = vec![0.0_f32; n_bins];
            for (bi, (win_len, cos_k, sin_k)) in kernels.iter().enumerate() {
                let half = win_len / 2;
                let start = center.saturating_sub(half);
                let end = (start + win_len).min(mono.len());
                let slice = &mono[start..end];
                let mut re = 0.0_f32;
                let mut im = 0.0_f32;
                for (i, &x) in slice.iter().enumerate() {
                    let s = if x.is_finite() { x } else { 0.0 };
                    re += s * cos_k[i];
                    im += s * sin_k[i];
                }
                spec[bi] = (re * re + im * im).sqrt();
            }

            // 2. Klapuri iterative fundamental extraction & 2nd..6th overtone peeling
            let mut residual = spec;
            let mut salience = vec![0.0_f32; n_bins];
            let frame_floor = residual
                .iter()
                .copied()
                .fold(0.0_f32, f32::max)
                * 0.14;

            if frame_floor > 1e-5 {
                for _ in 0..max_poly {
                    let mut best_bi = None;
                    let mut best_score = 0.0_f32;
                    for bi in 0..n_bins {
                        let f0_mag = residual[bi];
                        if f0_mag < frame_floor {
                            continue;
                        }
                        // Require local spectral peak vs immediate semitone neighbors so skirt bleed doesn't spuriously fire
                        let left = if bi > 0 { residual[bi - 1] } else { 0.0 };
                        let right = if bi + 1 < n_bins { residual[bi + 1] } else { 0.0 };
                        if f0_mag < left * 0.92 || f0_mag < right * 0.92 {
                            continue;
                        }
                        let mut score = f0_mag;
                        for &(semi, w) in &PARTIALS {
                            if bi + semi < n_bins {
                                score += w * 0.32 * residual[bi + semi];
                            }
                        }
                        if score > best_score {
                            best_score = score;
                            best_bi = Some(bi);
                        }
                    }

                    let Some(bi) = best_bi else {
                        break;
                    };
                    let f0_mag = residual[bi];
                    salience[bi] = salience[bi].max(best_score);
                    if best_score > global_peak {
                        global_peak = best_score;
                    }

                    // Peel fundamental and immediate skirt plus 2nd..6th partials
                    residual[bi] = 0.0;
                    if bi > 0 {
                        residual[bi - 1] *= 0.25;
                    }
                    if bi + 1 < n_bins {
                        residual[bi + 1] *= 0.25;
                    }
                    for &(semi, w) in &PARTIALS {
                        if bi + semi < n_bins {
                            let sub = f0_mag * w * peel;
                            residual[bi + semi] = (residual[bi + semi] - sub).max(0.0);
                        }
                    }
                }
            }

            raw_frames.push(salience);
            center += hop_samples;
        }

        // Normalize all frame posteriors to [0.0, 1.0] against global_peak
        let inv_peak = 1.0 / global_peak.max(1e-6);
        for f in &mut raw_frames {
            for v in f.iter_mut() {
                *v = (*v * inv_peak).clamp(0.0, 1.0);
            }
        }

        Ok(FramePosteriors {
            frame_hop_sec,
            min_midi: min_m,
            max_midi: max_m,
            frames: raw_frames,
        })
    }
}

/// One transcribed, enharmonically spelled, voice-assigned musical note.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscribedNote {
    pub onset_beats: f64,
    pub duration_beats: f64,
    pub midi: u8,
    pub pitch: String,
    pub velocity: u8,
    pub confidence: f32,
    pub voice_index: usize,
    pub voice_label: String,
}

/// Complete polyphonic Audio-to-Score transcription report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioTranscriptionReport {
    pub backend: String,
    pub sample_rate: u32,
    pub duration_seconds: f64,
    pub bpm: f64,
    pub detected_key: String,
    pub key_fifths: i16,
    pub frame_count: usize,
    pub notes: Vec<TranscribedNote>,
    pub voices: Vec<VoiceStream>,
    pub score: Score,
    pub musicxml: String,
    pub abc: String,
}

/// Transcribe interleaved multi-channel PCM (`f32` in `[-1.0, 1.0]`) to a spelled, VoSA-separated
/// [`AudioTranscriptionReport`] using the default [`CqtKlapuriBackend`].
pub fn transcribe_pcm_to_score(
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
    cfg: &TranscribeConfig,
) -> Result<AudioTranscriptionReport, MlError> {
    transcribe_pcm_with_backend(samples, sample_rate, channels, cfg, &CqtKlapuriBackend)
}

/// Transcribe interleaved PCM using any custom [`TranscriptionBackend`].
pub fn transcribe_pcm_with_backend(
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
    cfg: &TranscribeConfig,
    backend: &dyn TranscriptionBackend,
) -> Result<AudioTranscriptionReport, MlError> {
    if channels == 0 {
        return Err(MlError::InvalidAudio("channels must be >= 1".to_string()));
    }
    if sample_rate < 4_000 {
        return Err(MlError::InvalidAudio(format!(
            "sample_rate {sample_rate} too low"
        )));
    }
    let ch = channels as usize;
    let n_frames = samples.len() / ch;
    let mut mono = Vec::with_capacity(n_frames);
    let inv_ch = 1.0 / (ch as f32);
    for frame in samples.chunks_exact(ch) {
        let mut sum = 0.0_f32;
        for &s in frame {
            if s.is_finite() {
                sum += s;
            }
        }
        mono.push(sum * inv_ch);
    }

    let posteriors = backend.compute_frame_posteriors(&mono, sample_rate, cfg)?;
    let duration_seconds = (n_frames as f64) / (sample_rate as f64);
    posteriors_to_report(
        backend.name(),
        sample_rate,
        duration_seconds,
        &posteriors,
        cfg,
    )
}

/// Decode raw `.wav` bytes (16/24/32-bit PCM or 32-bit float via `hound`) and transcribe them
/// end-to-end into an [`AudioTranscriptionReport`].
pub fn transcribe_wav_bytes_to_score(
    wav_bytes: &[u8],
    cfg: &TranscribeConfig,
) -> Result<AudioTranscriptionReport, MlError> {
    let reader = hound::WavReader::new(Cursor::new(wav_bytes))
        .map_err(|e| MlError::WavDecode(e.to_string()))?;
    let spec = reader.spec();
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader
            .into_samples::<f32>()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| MlError::WavDecode(e.to_string()))?,
        hound::SampleFormat::Int => {
            let bits = spec.bits_per_sample.clamp(8, 32);
            let scale = ((1_i64 << (bits - 1)) as f32).max(1.0);
            reader
                .into_samples::<i32>()
                .map(|r| r.map(|s| (s as f32) / scale))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| MlError::WavDecode(e.to_string()))?
        }
    };

    transcribe_pcm_to_score(&samples, spec.sample_rate, spec.channels, cfg)
}

/// Feed precomputed frame posteriors from an external ONNX / Candle / WebGPU sidecar directly into
/// `amadeus-ml`'s deterministic hysteresis tracker → `PS13s1` → `VoSA` → `Score` pipeline.
pub fn transcribe_external_posteriors(
    spec: &ExternalSidecarFrameSpec,
    cfg: &TranscribeConfig,
) -> Result<AudioTranscriptionReport, MlError> {
    if spec.frame_hop_sec <= 0.0 || !spec.frame_hop_sec.is_finite() {
        return Err(MlError::SidecarSpec(
            "frame_hop_sec must be positive and finite".to_string(),
        ));
    }
    let expected_bins = (spec.max_midi.saturating_sub(spec.min_midi) + 1) as usize;
    for (ti, frame) in spec.frames.iter().enumerate() {
        if frame.len() != expected_bins {
            return Err(MlError::SidecarSpec(format!(
                "frame {ti} length {} does not match expected bin count {expected_bins}",
                frame.len()
            )));
        }
    }
    let posteriors = FramePosteriors {
        frame_hop_sec: spec.frame_hop_sec,
        min_midi: spec.min_midi,
        max_midi: spec.max_midi,
        frames: spec.frames.clone(),
    };
    let duration_seconds = (spec.frames.len() as f64) * spec.frame_hop_sec;
    let label = format!("{}:{}", spec.backend_name, spec.model_id);
    posteriors_to_report(&label, spec.sample_rate.max(44_100), duration_seconds, &posteriors, cfg)
}

fn posteriors_to_report(
    backend_name: &str,
    sample_rate: u32,
    duration_seconds: f64,
    posteriors: &FramePosteriors,
    cfg: &TranscribeConfig,
) -> Result<AudioTranscriptionReport, MlError> {
    let bpm = cfg.bpm.clamp(30.0, 300.0);
    let beats_per_sec = bpm / 60.0;
    let hop_sec = posteriors.frame_hop_sec.max(1e-4);
    let min_frames = ((cfg.min_note_ms.max(20.0) / 1000.0) / hop_sec).ceil() as usize;
    let min_frames = min_frames.max(1);
    let onset_th = cfg.onset_threshold.clamp(0.02, 0.98);
    let sustain_th = cfg.sustain_threshold.clamp(0.01, onset_th);
    let n_bins = (posteriors.max_midi.saturating_sub(posteriors.min_midi) + 1) as usize;

    #[derive(Clone, Copy)]
    struct ActiveTrack {
        start_frame: usize,
        peak_val: f32,
        prev_val: f32,
    }

    struct RawNote {
        onset_sec: f64,
        dur_sec: f64,
        midi: u8,
        confidence: f32,
    }

    let mut active: Vec<Option<ActiveTrack>> = vec![None; n_bins];
    let mut raw_notes: Vec<RawNote> = Vec::new();

    for (ti, frame) in posteriors.frames.iter().enumerate() {
        for bi in 0..n_bins.min(frame.len()) {
            let val = frame[bi];
            match active[bi] {
                None => {
                    if val >= onset_th {
                        active[bi] = Some(ActiveTrack {
                            start_frame: ti,
                            peak_val: val,
                            prev_val: val,
                        });
                    }
                }
                Some(mut tr) => {
                    // Re-onset detection: sharp upward jump after decaying below 65% of peak
                    let is_reonset = val >= onset_th
                        && tr.prev_val < tr.peak_val * 0.55
                        && val > tr.prev_val * 1.65
                        && (ti - tr.start_frame) >= min_frames;
                    if is_reonset {
                        raw_notes.push(RawNote {
                            onset_sec: (tr.start_frame as f64) * hop_sec,
                            dur_sec: ((ti - tr.start_frame) as f64) * hop_sec,
                            midi: posteriors.min_midi + (bi as u8),
                            confidence: tr.peak_val,
                        });
                        active[bi] = Some(ActiveTrack {
                            start_frame: ti,
                            peak_val: val,
                            prev_val: val,
                        });
                    } else if val >= sustain_th {
                        tr.peak_val = tr.peak_val.max(val);
                        tr.prev_val = val;
                        active[bi] = Some(tr);
                    } else {
                        if ti.saturating_sub(tr.start_frame) >= min_frames {
                            raw_notes.push(RawNote {
                                onset_sec: (tr.start_frame as f64) * hop_sec,
                                dur_sec: ((ti - tr.start_frame) as f64) * hop_sec,
                                midi: posteriors.min_midi + (bi as u8),
                                confidence: tr.peak_val,
                            });
                        }
                        active[bi] = None;
                    }
                }
            }
        }
    }

    // Flush trailing active notes
    let end_frame = posteriors.frames.len();
    for (bi, slot) in active.into_iter().enumerate() {
        if let Some(tr) = slot {
            if end_frame.saturating_sub(tr.start_frame) >= min_frames {
                raw_notes.push(RawNote {
                    onset_sec: (tr.start_frame as f64) * hop_sec,
                    dur_sec: ((end_frame - tr.start_frame) as f64) * hop_sec,
                    midi: posteriors.min_midi + (bi as u8),
                    confidence: tr.peak_val,
                });
            }
        }
    }

    raw_notes.sort_by(|a, b| {
        a.onset_sec
            .total_cmp(&b.onset_sec)
            .then_with(|| a.midi.cmp(&b.midi))
    });

    if raw_notes.is_empty() {
        let empty_tl: Timeline<ScoreNote> = Timeline::from_events(Vec::new());
        let empty_score = Score::from_timeline(&cfg.title, &empty_tl, Meter::COMMON, 0, bpm);
        let musicxml = encode_musicxml_score(&empty_score);
        let abc = encode_abc(&empty_score);
        return Ok(AudioTranscriptionReport {
            backend: backend_name.to_string(),
            sample_rate,
            duration_seconds,
            bpm,
            detected_key: "C major".to_string(),
            key_fifths: 0,
            frame_count: posteriors.frames.len(),
            notes: Vec::new(),
            voices: Vec::new(),
            score: empty_score,
            musicxml,
            abc,
        });
    }

    // Quantize to exact Rational beat grid
    let subdiv = cfg.quantize_subdivision.clamp(1, 16);
    let quantized: Vec<(Rational, Rational, u8, f32)> = raw_notes
        .iter()
        .map(|n| {
            let on_q = (n.onset_sec * beats_per_sec * (subdiv as f64)).round().max(0.0) as i64;
            let dur_q = (n.dur_sec * beats_per_sec * (subdiv as f64)).round().max(1.0) as i64;
            let onset = Rational::new(on_q, subdiv).unwrap();
            let dur = Rational::new(dur_q, subdiv).unwrap();
            (onset, dur, n.midi, n.confidence)
        })
        .collect();

    // 1. Contextual PS13s1 pitch spelling
    let ps_in: Vec<(u8, f64)> = quantized
        .iter()
        .map(|&(_, dur, midi, _)| (midi, dur.to_f64()))
        .collect();
    let spelled: Vec<Pitch> = spell_midi_notes(&ps_in, &Ps13Config::default())
        .map_err(|e| MlError::InvalidAudio(e.to_string()))?;

    // 2. Detect global key for Score metadata
    let weighted_pitches: Vec<(Pitch, f64)> = spelled
        .iter()
        .zip(quantized.iter())
        .map(|(&p, &(_, dur, _, _))| (p, dur.to_f64()))
        .collect();
    let (detected_key, key_fifths) = find_key(&weighted_pitches)
        .into_iter()
        .next()
        .map(|e| (e.key.to_string(), e.key.signature_fifths()))
        .unwrap_or_else(|| ("C major".to_string(), 0));

    // 3. Chew & Wu VoSA polyphonic voice separation
    let pitch_tl = Timeline::from_events(
        quantized
            .iter()
            .zip(spelled.iter())
            .map(|(&(on, dur, _, _), &p)| TimedEvent::new(on, dur, p))
            .collect(),
    );
    let vosa = separate_voices_vosa(&pitch_tl, cfg.max_voices);

    // Map each (onset_quantized_key, midi) -> (voice_index, voice_label) from VoSA streams
    let mut voice_lookup: BTreeMap<(i64, u8), (usize, String)> = BTreeMap::new();
    for (vi, stream) in vosa.voices.iter().enumerate() {
        for vn in &stream.notes {
            let on_key = (vn.onset_beat * (subdiv as f64)).round() as i64;
            let m = (vn.midi.clamp(0, 127)) as u8;
            voice_lookup
                .entry((on_key, m))
                .or_insert_with(|| (vi, stream.label.clone()));
        }
    }

    let mut notes = Vec::with_capacity(quantized.len());
    let mut note_events = Vec::with_capacity(quantized.len());
    for (&(on, dur, midi, conf), &p) in quantized.iter().zip(spelled.iter()) {
        let on_key = (on.to_f64() * (subdiv as f64)).round() as i64;
        let (voice_index, voice_label) = voice_lookup
            .get(&(on_key, midi))
            .cloned()
            .unwrap_or_else(|| (0, "Voice 1".to_string()));
        let velocity = (56.0 + conf * 62.0).round().clamp(40.0, 122.0) as u8;
        notes.push(TranscribedNote {
            onset_beats: on.to_f64(),
            duration_beats: dur.to_f64(),
            midi,
            pitch: p.to_string(),
            velocity,
            confidence: conf,
            voice_index,
            voice_label,
        });
        note_events.push(TimedEvent::new(
            on,
            dur,
            ScoreNote::new(p, velocity)
                .with_part("P1")
                .with_voice(format!("{}", voice_index + 1)),
        ));
    }

    // 4. Hierarchical Score + MusicXML 4.0 + ABC 2.1 engraving
    let score = Score::from_timeline(
        &cfg.title,
        &Timeline::from_events(note_events),
        Meter::COMMON,
        key_fifths,
        bpm,
    );
    let musicxml = encode_musicxml_score(&score);
    let abc = encode_abc(&score);

    Ok(AudioTranscriptionReport {
        backend: backend_name.to_string(),
        sample_rate,
        duration_seconds,
        bpm,
        detected_key,
        key_fifths,
        frame_count: posteriors.frames.len(),
        notes,
        voices: vosa.voices,
        score,
        musicxml,
        abc,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use amadeus_audio::{progression_to_timeline, render_timeline, AuditionConfig, SynthPatch};
    use amadeus_core::{Chord, EqualTemperament};
    use amadeus_io::encode_wav_bytes;
    use std::collections::BTreeSet;

    #[test]
    fn synthesize_polyphonic_triads_to_wav_and_transcribe_back_with_high_recall() {
        // Synthesize C -> F -> G -> C major triads to raw WAV bytes via amadeus-audio
        let chords: Vec<Chord> = ["C", "F", "G", "C"]
            .iter()
            .map(|s| s.parse().unwrap())
            .collect();
        let tl = progression_to_timeline(&chords, 4, Rational::from_int(2));
        let audio_cfg = AuditionConfig {
            bpm: 120.0,
            swing_ratio: 0.50,
            strum_ms: 0.0,
            sample_rate: 44_100,
            patch: SynthPatch::ElectricPiano,
            tail_seconds: 0.4,
            room_ambience: false,
            ..Default::default()
        };
        let buf = render_timeline(&tl, &audio_cfg, &EqualTemperament::default());
        let wav_bytes = encode_wav_bytes(&buf.samples, buf.sample_rate, 2).unwrap();

        let report = transcribe_wav_bytes_to_score(
            &wav_bytes,
            &TranscribeConfig {
                bpm: 120.0,
                title: "Polyphonic Triad Roundtrip".to_string(),
                ..TranscribeConfig::default()
            },
        )
        .unwrap();

        assert_eq!(report.backend, "cqt-klapuri-v1");
        assert!(!report.notes.is_empty());
        assert!(!report.voices.is_empty());
        assert!(report.musicxml.contains("<score-partwise"));
        assert!(report.abc.contains("T:Polyphonic Triad Roundtrip"));

        // Expected pitch classes across C(0,4,7), F(5,9,0), G(7,11,2) = {0,2,4,5,7,9,11}
        let expected_pcs: BTreeSet<u8> = [0, 2, 4, 5, 7, 9, 11].into_iter().collect();
        let detected_pcs: BTreeSet<u8> = report.notes.iter().map(|n| n.midi % 12).collect();
        let hits = expected_pcs.intersection(&detected_pcs).count();
        let recall = (hits as f64) / (expected_pcs.len() as f64);
        assert!(
            recall >= 0.85,
            "expected pitch-class recall >= 85%, got {:.1}% (detected={detected_pcs:?}, expected={expected_pcs:?})",
            recall * 100.0
        );
    }

    #[test]
    fn external_sidecar_posteriors_feed_cleanly_into_ps13_vosa_and_score() {
        // 12 frames (480ms at 40ms hop) holding C4(60), E4(64), G4(67)
        let min_midi = 48u8;
        let max_midi = 72u8;
        let bins = (max_midi - min_midi + 1) as usize;
        let mut frame = vec![0.0_f32; bins];
        frame[(60 - min_midi) as usize] = 0.95;
        frame[(64 - min_midi) as usize] = 0.90;
        frame[(67 - min_midi) as usize] = 0.92;
        let spec = ExternalSidecarFrameSpec {
            backend_name: "onnx-basicpitch".to_string(),
            model_id: "basic-pitch-v1".to_string(),
            sample_rate: 44_100,
            frame_hop_sec: 0.04,
            min_midi,
            max_midi,
            frames: vec![frame; 12],
        };
        let rep = transcribe_external_posteriors(&spec, &TranscribeConfig::default()).unwrap();
        assert_eq!(rep.notes.len(), 3);
        let midis: Vec<u8> = rep.notes.iter().map(|n| n.midi).collect();
        assert_eq!(midis, vec![60, 64, 67]);
        assert!(rep.musicxml.contains("<score-partwise"));
    }
}
