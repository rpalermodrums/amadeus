//! `amadeus-plug` — Native CLAP & VST3 real-time MIDI-FX processor powered by `amadeus-core`.
//!
//! Receives live MIDI in a DAW and outputs real-time harmonized diatonic triads, rootless jazz
//! voicings, Neo-Riemannian `P`/`L`/`R` Tonnetz transforms, or sample-accurate microtonal MPE
//! pitch-bend streams (5-Limit JI, Quarter-Comma Meantone, 19-EDO, 31-EDO) with zero stuck notes.

use std::num::NonZeroU32;
use std::sync::Arc;

use amadeus_core::{
    apply_neo_riemannian, Chord, ChordQuality, EqualTemperament, FiveLimitJI, Key,
    NeoRiemannianOp, Pitch, QuarterCommaMeantone, SpelledEdo, SpelledPitchClass,
    SpellingPreference, TuningSystem,
};
use nih_plug::prelude::*;

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum HarmonyMode {
    #[name = "Bypass"]
    Bypass,
    #[name = "Diatonic Triad"]
    VoiceLedTriad,
    #[name = "Rootless Jazz 7th"]
    RootlessJazz,
    #[name = "Neo-Riemannian P"]
    NeoRiemannianP,
    #[name = "Neo-Riemannian L"]
    NeoRiemannianL,
    #[name = "Neo-Riemannian R"]
    NeoRiemannianR,
    #[name = "Microtonal MPE"]
    MicrotonalMpe,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyTonic {
    C,
    Db,
    D,
    Eb,
    E,
    F,
    #[name = "F#"]
    Fs,
    G,
    Ab,
    A,
    Bb,
    B,
}

impl KeyTonic {
    const fn spc(self) -> SpelledPitchClass {
        match self {
            KeyTonic::C => SpelledPitchClass::C,
            KeyTonic::Db => SpelledPitchClass::DB,
            KeyTonic::D => SpelledPitchClass::D,
            KeyTonic::Eb => SpelledPitchClass::EB,
            KeyTonic::E => SpelledPitchClass::E,
            KeyTonic::F => SpelledPitchClass::F,
            KeyTonic::Fs => SpelledPitchClass::FS,
            KeyTonic::G => SpelledPitchClass::G,
            KeyTonic::Ab => SpelledPitchClass::AB,
            KeyTonic::A => SpelledPitchClass::A,
            KeyTonic::Bb => SpelledPitchClass::BB,
            KeyTonic::B => SpelledPitchClass::B,
        }
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum TuningChoice {
    #[name = "12-TET"]
    TwelveTet,
    #[name = "5-Limit JI"]
    FiveLimitJi,
    #[name = "QC Meantone"]
    QuarterCommaMeantone,
    #[name = "19-EDO"]
    Edo19,
    #[name = "31-EDO"]
    Edo31,
}

#[derive(Params)]
pub struct AmadeusPlugParams {
    #[id = "mode"]
    pub mode: EnumParam<HarmonyMode>,

    #[id = "key_tonic"]
    pub key_tonic: EnumParam<KeyTonic>,

    #[id = "tuning"]
    pub tuning: EnumParam<TuningChoice>,

    #[id = "mpe_bend"]
    pub mpe_bend_range: IntParam,
}

impl Default for AmadeusPlugParams {
    fn default() -> Self {
        Self {
            mode: EnumParam::new("Mode", HarmonyMode::VoiceLedTriad),
            key_tonic: EnumParam::new("Key", KeyTonic::C),
            tuning: EnumParam::new("Tuning", TuningChoice::FiveLimitJi),
            mpe_bend_range: IntParam::new(
                "MPE Bend Range",
                48,
                IntRange::Linear { min: 12, max: 48 },
            )
            .with_unit(" st"),
        }
    }
}

/// Fixed-size zero-allocation tracker of active outgoing `(channel, midi_note)` voices per incoming key.
#[derive(Clone, Copy)]
struct ActiveNoteSlot {
    len: usize,
    notes: [(u8, u8); 6],
}

impl ActiveNoteSlot {
    const fn empty() -> Self {
        Self {
            len: 0,
            notes: [(0, 0); 6],
        }
    }

    fn push(&mut self, channel: u8, note: u8) {
        if self.len < self.notes.len() {
            self.notes[self.len] = (channel, note);
            self.len += 1;
        }
    }

    fn clear(&mut self) {
        self.len = 0;
    }
}

pub struct AmadeusPlug {
    params: Arc<AmadeusPlugParams>,
    active_notes: [ActiveNoteSlot; 128],
    next_mpe_channel: u8,
}

impl Default for AmadeusPlug {
    fn default() -> Self {
        Self {
            params: Arc::new(AmadeusPlugParams::default()),
            active_notes: [ActiveNoteSlot::empty(); 128],
            next_mpe_channel: 1,
        }
    }
}

impl AmadeusPlug {
    fn compute_chord_notes(mode: HarmonyMode, key: Key, input_midi: u8) -> ([u8; 4], usize) {
        let mut out = [input_midi; 4];
        let spelled = key
            .spell_midi(input_midi)
            .unwrap_or_else(|_| Pitch::from_midi(input_midi, SpellingPreference::Neutral).unwrap_or(Pitch::C4));
        let scale_pcs = key.scale().pitch_classes();
        let degree_idx = scale_pcs
            .iter()
            .position(|p| p.chroma() == spelled.chroma());
        let oct = spelled.octave().clamp(1, 6);

        match mode {
            HarmonyMode::Bypass | HarmonyMode::MicrotonalMpe => (out, 1),
            HarmonyMode::VoiceLedTriad => {
                let chord = if let Some(idx) = degree_idx {
                    key.diatonic_triad((idx + 1) as u8)
                        .unwrap_or_else(|_| Chord::new(spelled.spc(), ChordQuality::Major))
                } else {
                    Chord::new(spelled.spc(), ChordQuality::Major)
                };
                let mut count = 0usize;
                for p in chord.default_voicing(oct) {
                    if let Some(m) = p.midi() {
                        if count < 4 {
                            out[count] = m;
                            count += 1;
                        }
                    }
                }
                (out, count.max(1))
            }
            HarmonyMode::RootlessJazz => {
                let chord = if let Some(idx) = degree_idx {
                    key.diatonic_seventh((idx + 1) as u8)
                        .unwrap_or_else(|_| Chord::new(spelled.spc(), ChordQuality::Dominant7))
                } else {
                    Chord::new(spelled.spc(), ChordQuality::Dominant7)
                };
                // Emit 3rd, 5th, 7th, and 9th (Bill Evans Type-A rootless shell)
                let voicing = chord.default_voicing(oct);
                let mut count = 0usize;
                for p in voicing.iter().skip(1) {
                    if let Some(m) = p.midi() {
                        if count < 3 {
                            out[count] = m;
                            count += 1;
                        }
                    }
                }
                // Add major 9th above chord root for lush 4-note rootless voicing
                if let Some(m9) = (chord.root.in_octave(oct) + amadeus_core::Interval::MAJOR_9).midi() {
                    if count < 4 {
                        out[count] = m9;
                        count += 1;
                    }
                }
                (out, count.max(1))
            }
            HarmonyMode::NeoRiemannianP | HarmonyMode::NeoRiemannianL | HarmonyMode::NeoRiemannianR => {
                let base_triad = if let Some(idx) = degree_idx {
                    let t = key
                        .diatonic_triad((idx + 1) as u8)
                        .unwrap_or_else(|_| Chord::new(spelled.spc(), ChordQuality::Major));
                    if matches!(t.quality, ChordQuality::Major | ChordQuality::Minor) {
                        t
                    } else {
                        Chord::new(spelled.spc(), ChordQuality::Minor)
                    }
                } else {
                    Chord::new(spelled.spc(), ChordQuality::Major)
                };
                let op = match mode {
                    HarmonyMode::NeoRiemannianP => NeoRiemannianOp::P,
                    HarmonyMode::NeoRiemannianL => NeoRiemannianOp::L,
                    _ => NeoRiemannianOp::R,
                };
                let transformed = apply_neo_riemannian(&base_triad, op).unwrap_or(base_triad);
                let mut count = 0usize;
                for p in transformed.default_voicing(oct) {
                    if let Some(m) = p.midi() {
                        if count < 4 {
                            out[count] = m;
                            count += 1;
                        }
                    }
                }
                (out, count.max(1))
            }
        }
    }

    fn freq_for_tuning(choice: TuningChoice, key: Key, pitch: Pitch) -> f64 {
        let tonic_pitch = key.tonic.in_octave(4);
        match choice {
            TuningChoice::TwelveTet => EqualTemperament::default().freq_hz(pitch),
            TuningChoice::FiveLimitJi => FiveLimitJI::from_tonic(tonic_pitch, 440.0).freq_hz(pitch),
            TuningChoice::QuarterCommaMeantone => QuarterCommaMeantone::default().freq_hz(pitch),
            TuningChoice::Edo19 => SpelledEdo::edo19(440.0).freq_hz(pitch),
            TuningChoice::Edo31 => SpelledEdo::edo31(440.0).freq_hz(pitch),
        }
    }
}

impl Plugin for AmadeusPlug {
    const NAME: &'static str = "Amadeus Theory MIDI-FX";
    const VENDOR: &'static str = "Amadeus Music";
    const URL: &'static str = "https://github.com/rpalermodrums/amadeus";
    const EMAIL: &'static str = "ryan@ryanpalermo.dev";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // Stereo passthrough buses so DAW hosts can insert AmadeusPlug as a MIDI-FX or Instrument track insert
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::MidiCCs;
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn reset(&mut self) {
        for slot in &mut self.active_notes {
            slot.clear();
        }
        self.next_mpe_channel = 1;
    }

    fn process(
        &mut self,
        _buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let mode = self.params.mode.value();
        let key = Key::major(self.params.key_tonic.value().spc());
        let tuning = self.params.tuning.value();
        let bend_range = self.params.mpe_bend_range.value().clamp(1, 96) as f64;

        while let Some(event) = context.next_event() {
            match event {
                NoteEvent::NoteOn {
                    timing,
                    voice_id,
                    channel,
                    note,
                    velocity,
                } => {
                    let idx = (note as usize).min(127);
                    // Release any stale voices on this key first to guarantee zero stuck notes
                    if self.active_notes[idx].len > 0 {
                        for k in 0..self.active_notes[idx].len {
                            let (old_ch, old_n) = self.active_notes[idx].notes[k];
                            context.send_event(NoteEvent::NoteOff {
                                timing,
                                voice_id: None,
                                channel: old_ch,
                                note: old_n,
                                velocity: 0.0,
                            });
                        }
                        self.active_notes[idx].clear();
                    }

                    if mode == HarmonyMode::Bypass {
                        self.active_notes[idx].push(channel, note);
                        context.send_event(NoteEvent::NoteOn {
                            timing,
                            voice_id,
                            channel,
                            note,
                            velocity,
                        });
                    } else if mode == HarmonyMode::MicrotonalMpe {
                        let spelled = key.spell_midi(note).unwrap_or_else(|_| {
                            Pitch::from_midi(note, SpellingPreference::Neutral).unwrap_or(Pitch::C4)
                        });
                        let hz = Self::freq_for_tuning(tuning, key, spelled);
                        let midi_f = 69.0 + 12.0 * (hz / 440.0).log2();
                        let base_key = midi_f.round().clamp(0.0, 127.0) as u8;
                        let delta = midi_f - base_key as f64;
                        // nih-plug MidiPitchBend value is normalized [0.0, 1.0] with 0.5 = center
                        let bend_norm = (0.5 + 0.5 * (delta / bend_range)).clamp(0.0, 1.0) as f32;

                        let mpe_ch = self.next_mpe_channel;
                        self.next_mpe_channel = if self.next_mpe_channel >= 15 {
                            1
                        } else {
                            self.next_mpe_channel + 1
                        };

                        context.send_event(NoteEvent::MidiPitchBend {
                            timing,
                            channel: mpe_ch,
                            value: bend_norm,
                        });
                        context.send_event(NoteEvent::NoteOn {
                            timing,
                            voice_id: None,
                            channel: mpe_ch,
                            note: base_key,
                            velocity,
                        });
                        self.active_notes[idx].push(mpe_ch, base_key);
                    } else {
                        let (chord_notes, count) = Self::compute_chord_notes(mode, key, note);
                        for &n in &chord_notes[..count] {
                            self.active_notes[idx].push(channel, n);
                            context.send_event(NoteEvent::NoteOn {
                                timing,
                                voice_id: None,
                                channel,
                                note: n,
                                velocity,
                            });
                        }
                    }
                }
                NoteEvent::NoteOff {
                    timing,
                    channel,
                    note,
                    velocity,
                    ..
                } => {
                    let idx = (note as usize).min(127);
                    if self.active_notes[idx].len > 0 {
                        for k in 0..self.active_notes[idx].len {
                            let (out_ch, out_n) = self.active_notes[idx].notes[k];
                            context.send_event(NoteEvent::NoteOff {
                                timing,
                                voice_id: None,
                                channel: out_ch,
                                note: out_n,
                                velocity,
                            });
                        }
                        self.active_notes[idx].clear();
                    } else {
                        context.send_event(NoteEvent::NoteOff {
                            timing,
                            voice_id: None,
                            channel,
                            note,
                            velocity,
                        });
                    }
                }
                other => {
                    // Pass through CCs, sustain pedal, pitch bend, etc.
                    context.send_event(other);
                }
            }
        }

        ProcessStatus::Normal
    }
}

impl ClapPlugin for AmadeusPlug {
    const CLAP_ID: &'static str = "dev.amadeus-music.amadeus-plug";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Algebraic music theory harmonizer, Neo-Riemannian Tonnetz & microtonal MPE MIDI-FX");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::NoteEffect,
        ClapFeature::Utility,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for AmadeusPlug {
    const VST3_CLASS_ID: [u8; 16] = *b"AmadeusMidiFxV01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Tools];
}

nih_export_clap!(AmadeusPlug);
nih_export_vst3!(AmadeusPlug);
