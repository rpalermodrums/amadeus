//! `amadeus-plug` — Native CLAP & VST3 real-time MIDI-FX processor powered by `amadeus-core`.
//!
//! Receives live MIDI in a DAW and outputs real-time harmonized diatonic triads, rootless jazz
//! voicings, Neo-Riemannian `P`/`L`/`R` Tonnetz transforms, or sample-accurate microtonal MPE
//! pitch-bend streams (5-Limit JI, Quarter-Comma Meantone, 19-EDO, 31-EDO) with zero stuck notes,
//! a lock-free native `Editor` GUI (Tonnetz + Chew 3D Spiral Array tensile strain), and live
//! ODDSound `MTS-ESP` Master IPC broadcasting.

#![allow(
    unknown_lints,
    semicolon_in_expressions_from_macros,
    semicolon_in_expressions_from_non_local_macros
)]

pub mod gui;
pub mod mts_master;

use std::num::NonZeroU32;
use std::sync::Arc;

use amadeus_core::{
    apply_neo_riemannian, Chord, ChordQuality, EqualTemperament, FiveLimitJI, Key,
    NeoRiemannianOp, Pitch, QuarterCommaMeantone, SpelledEdo, SpelledPitchClass,
    SpellingPreference, TuningSystem, WellTemperament,
};
use amadeus_io::MtsTuningTable;
use nih_plug::prelude::*;

pub use gui::{
    render_plug_gui_rgba, render_plug_gui_svg, AmadeusGuiSnapshot, AmadeusPlugEditor, GuiState,
    GUI_HEIGHT, GUI_WIDTH,
};
pub use mts_master::{MtsEspMaster, MtsMasterStatus};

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
    #[name = "Werckmeister III"]
    WerckmeisterIII,
    #[name = "Vallotti"]
    Vallotti,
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
    gui_state: Arc<GuiState>,
    mts_master: MtsEspMaster,
    last_mts_key_tuning: Option<(KeyTonic, TuningChoice)>,
    /// Active harmonized output voices indexed by `[input_channel][input_note]`.
    active_notes: [[ActiveNoteSlot; 128]; 16],
    /// Reference counts of currently sounding output notes indexed by `[out_channel][out_note]`,
    /// preventing overlapping chords that share a pitch from prematurely cutting off held notes.
    out_refcounts: [[u16; 128]; 16],
    next_mpe_channel: u8,
}

impl Default for AmadeusPlug {
    fn default() -> Self {
        Self {
            params: Arc::new(AmadeusPlugParams::default()),
            gui_state: Arc::new(GuiState::default()),
            mts_master: MtsEspMaster::new_standby(),
            last_mts_key_tuning: None,
            active_notes: [[ActiveNoteSlot::empty(); 128]; 16],
            out_refcounts: [[0; 128]; 16],
            next_mpe_channel: 1,
        }
    }
}

impl AmadeusPlug {
    fn emit_note_on(
        &mut self,
        timing: u32,
        voice_id: Option<i32>,
        out_ch: u8,
        out_n: u8,
        velocity: f32,
        emit: &mut impl FnMut(NoteEvent<()>),
    ) {
        let c = (out_ch as usize) & 0x0F;
        let n = (out_n as usize).min(127);
        self.out_refcounts[c][n] = self.out_refcounts[c][n].saturating_add(1);
        emit(NoteEvent::NoteOn {
            timing,
            voice_id,
            channel: out_ch,
            note: out_n,
            velocity,
        });
    }

    fn release_slot(
        &mut self,
        timing: u32,
        in_ch: u8,
        in_note: u8,
        velocity: f32,
        emit: &mut impl FnMut(NoteEvent<()>),
    ) -> bool {
        let ch_idx = (in_ch as usize) & 0x0F;
        let idx = (in_note as usize).min(127);
        let len = self.active_notes[ch_idx][idx].len;
        if len == 0 {
            return false;
        }
        let notes = self.active_notes[ch_idx][idx].notes;
        self.active_notes[ch_idx][idx].clear();
        for &(out_ch, out_n) in &notes[..len] {
            let c = (out_ch as usize) & 0x0F;
            let n = (out_n as usize).min(127);
            let rc = &mut self.out_refcounts[c][n];
            if *rc > 0 {
                *rc -= 1;
            }
            if *rc == 0 {
                emit(NoteEvent::NoteOff {
                    timing,
                    voice_id: None,
                    channel: out_ch,
                    note: out_n,
                    velocity,
                });
            }
        }
        true
    }

    fn release_all_on_channel(
        &mut self,
        timing: u32,
        in_ch: u8,
        emit: &mut impl FnMut(NoteEvent<()>),
    ) {
        let ch_idx = (in_ch as usize) & 0x0F;
        for note in 0..128u8 {
            if self.active_notes[ch_idx][note as usize].len > 0 {
                self.release_slot(timing, in_ch, note, 0.0, emit);
            }
        }
    }

    fn handle_event(
        &mut self,
        event: NoteEvent<()>,
        mode: HarmonyMode,
        key: Key,
        tuning: TuningChoice,
        bend_range: f64,
        emit: &mut impl FnMut(NoteEvent<()>),
    ) {
        match event {
            NoteEvent::NoteOn {
                timing,
                voice_id,
                channel,
                note,
                velocity,
            } => {
                // Standard MIDI running-status NoteOff: NoteOn with velocity <= 0.0
                if velocity <= 0.0 {
                    if !self.release_slot(timing, channel, note, 0.0, emit) {
                        emit(NoteEvent::NoteOff {
                            timing,
                            voice_id: None,
                            channel,
                            note,
                            velocity: 0.0,
                        });
                    }
                    return;
                }

                let ch_idx = (channel as usize) & 0x0F;
                let idx = (note as usize).min(127);
                // Release any stale voices on this (channel, key) first to guarantee zero stuck notes
                self.release_slot(timing, channel, note, 0.0, emit);

                if mode == HarmonyMode::Bypass {
                    self.active_notes[ch_idx][idx].push(channel, note);
                    self.emit_note_on(timing, voice_id, channel, note, velocity, emit);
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

                    emit(NoteEvent::MidiPitchBend {
                        timing,
                        channel: mpe_ch,
                        value: bend_norm,
                    });
                    self.active_notes[ch_idx][idx].push(mpe_ch, base_key);
                    self.emit_note_on(timing, None, mpe_ch, base_key, velocity, emit);
                } else {
                    let (chord_notes, count) = Self::compute_chord_notes(mode, key, note);
                    for &n in &chord_notes[..count] {
                        self.active_notes[ch_idx][idx].push(channel, n);
                        self.emit_note_on(timing, None, channel, n, velocity, emit);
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
                if !self.release_slot(timing, channel, note, velocity, emit) {
                    emit(NoteEvent::NoteOff {
                        timing,
                        voice_id: None,
                        channel,
                        note,
                        velocity,
                    });
                }
            }
            NoteEvent::MidiCC {
                timing,
                channel,
                cc,
                value,
            } => {
                // CC 120 (All Sound Off) / CC 123 (All Notes Off)
                if cc == 120 || cc == 123 {
                    self.release_all_on_channel(timing, channel, emit);
                }
                emit(NoteEvent::MidiCC {
                    timing,
                    channel,
                    cc,
                    value,
                });
            }
            other => {
                // Pass through remaining CCs, sustain pedal, pitch bend, etc.
                emit(other);
            }
        }
    }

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
            TuningChoice::WerckmeisterIII => WellTemperament::werckmeister_iii(440.0).freq_hz(pitch),
            TuningChoice::Vallotti => WellTemperament::vallotti(440.0).freq_hz(pitch),
            TuningChoice::Edo19 => SpelledEdo::edo19(440.0).freq_hz(pitch),
            TuningChoice::Edo31 => SpelledEdo::edo31(440.0).freq_hz(pitch),
        }
    }

    /// Build a live 128-note MTS / MTS-ESP tuning table for the requested tuning & key.
    pub fn build_mts_tuning_table(choice: TuningChoice, key: Key) -> MtsTuningTable {
        let tonic_pitch = key.tonic.in_octave(4);
        let pref = if key.signature_fifths() < 0 {
            SpellingPreference::Flat
        } else {
            SpellingPreference::Sharp
        };
        match choice {
            TuningChoice::TwelveTet => {
                MtsTuningTable::from_tuning("12-TET", &EqualTemperament::default(), pref)
            }
            TuningChoice::FiveLimitJi => MtsTuningTable::from_tuning(
                format!("5-Limit JI {}", key.tonic),
                &FiveLimitJI::from_tonic(tonic_pitch, 440.0),
                pref,
            ),
            TuningChoice::QuarterCommaMeantone => MtsTuningTable::from_tuning(
                "QC Meantone",
                &QuarterCommaMeantone::default(),
                pref,
            ),
            TuningChoice::WerckmeisterIII => MtsTuningTable::from_tuning(
                "Werckmeister III",
                &WellTemperament::werckmeister_iii(440.0),
                pref,
            ),
            TuningChoice::Vallotti => MtsTuningTable::from_tuning(
                "Vallotti 1754",
                &WellTemperament::vallotti(440.0),
                pref,
            ),
            TuningChoice::Edo19 => {
                MtsTuningTable::from_tuning("19-EDO", &SpelledEdo::edo19(440.0), pref)
            }
            TuningChoice::Edo31 => {
                MtsTuningTable::from_tuning("31-EDO", &SpelledEdo::edo31(440.0), pref)
            }
        }
    }

    /// Export a 128-note MTS-ESP frequency table (`[f64; 128]`) for the plugin's active tuning & key.
    pub fn export_mts_esp_hz_table(&self) -> [f64; 128] {
        let key = Key::major(self.params.key_tonic.value().spc());
        let table = Self::build_mts_tuning_table(self.params.tuning.value(), key);
        let mut arr = [440.0_f64; 128];
        for (dst, &hz) in arr.iter_mut().zip(table.freqs_hz.iter()) {
            *dst = hz;
        }
        arr
    }

    /// Export a standard 408-byte MTS Bulk Tuning Dump SysEx (`.syx`) for the plugin's active tuning.
    pub fn export_mts_bulk_sysex(&self) -> Vec<u8> {
        let key = Key::major(self.params.key_tonic.value().spc());
        Self::build_mts_tuning_table(self.params.tuning.value(), key).to_bulk_dump_sysex()
    }

    /// Return the current live `MTS-ESP` Master IPC connection status.
    pub fn mts_master_status(&self) -> MtsMasterStatus {
        self.mts_master.status()
    }

    /// Capture an immutable UI snapshot of the plugin's current Tonnetz, Spiral Array, and tuning state.
    pub fn gui_snapshot(&self) -> AmadeusGuiSnapshot {
        self.gui_state.snapshot()
    }

    /// Render the current plugin GUI as a crisp `560×340` vector SVG.
    pub fn render_gui_svg(&self) -> String {
        render_plug_gui_svg(&self.gui_state.snapshot())
    }

    /// Recompute the 128-bit active note mask and Chew Spiral Array strain into lock-free [`GuiState`].
    /// Strictly zero-allocation and lock-free for real-time audio-thread safety.
    fn sync_gui_active_notes(&self, key_root_pc: u8) {
        let mut mask_lo = 0u64;
        let mut mask_hi = 0u64;
        let mut active_pcs = [false; 12];
        for n in 0..128usize {
            let mut held = false;
            for ch_counts in &self.out_refcounts {
                if ch_counts[n] > 0 {
                    held = true;
                    break;
                }
            }
            if held {
                if n < 64 {
                    mask_lo |= 1u64 << n;
                } else {
                    mask_hi |= 1u64 << (n - 64);
                }
                active_pcs[n % 12] = true;
            }
        }
        let strain = AmadeusGuiSnapshot::estimate_spiral_strain(&active_pcs, key_root_pc);
        self.gui_state.store_active_notes(mask_lo, mask_hi, strain);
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

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        Some(Box::new(AmadeusPlugEditor::new(
            self.params.clone(),
            self.gui_state.clone(),
        )))
    }

    fn initialize(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        _buffer_config: &BufferConfig,
        _context: &mut impl InitContext<Self>,
    ) -> bool {
        let key_tonic = self.params.key_tonic.value();
        let tuning = self.params.tuning.value();
        let status = self.mts_master.try_register();
        match status {
            MtsMasterStatus::Active { clients } => {
                let table = Self::build_mts_tuning_table(tuning, Key::major(key_tonic.spc()));
                self.mts_master.broadcast_table(&table);
                self.last_mts_key_tuning = Some((key_tonic, tuning));
                self.gui_state.store_mts_status(true, clients);
            }
            MtsMasterStatus::Standby => {
                self.gui_state.store_mts_status(false, 0);
            }
        }
        self.gui_state.store_params(
            self.params.mode.value(),
            key_tonic,
            tuning,
            self.params.mpe_bend_range.value(),
        );
        true
    }

    fn reset(&mut self) {
        for ch in &mut self.active_notes {
            for slot in ch {
                slot.clear();
            }
        }
        self.out_refcounts = [[0; 128]; 16];
        self.next_mpe_channel = 1;
        self.gui_state.store_active_notes(0, 0, 0.0);
    }

    fn process(
        &mut self,
        _buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let mode = self.params.mode.value();
        let key_tonic = self.params.key_tonic.value();
        let key = Key::major(key_tonic.spc());
        let tuning = self.params.tuning.value();
        let bend_range_i = self.params.mpe_bend_range.value().clamp(1, 96);
        let bend_range = bend_range_i as f64;

        self.gui_state
            .store_params(mode, key_tonic, tuning, bend_range_i);

        let mut had_note_event = false;
        while let Some(event) = context.next_event() {
            if matches!(
                event,
                NoteEvent::NoteOn { .. } | NoteEvent::NoteOff { .. } | NoteEvent::MidiCC { .. }
            ) {
                had_note_event = true;
            }
            self.handle_event(event, mode, key, tuning, bend_range, &mut |ev| {
                context.send_event(ev);
            });
        }

        if had_note_event {
            self.sync_gui_active_notes(key.tonic.chroma());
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

#[cfg(test)]
mod tests {
    use super::*;

    fn c_major() -> Key {
        Key::major(SpelledPitchClass::C)
    }

    fn note_on(ch: u8, note: u8, vel: f32) -> NoteEvent<()> {
        NoteEvent::NoteOn {
            timing: 0,
            voice_id: None,
            channel: ch,
            note,
            velocity: vel,
        }
    }

    fn note_off(ch: u8, note: u8) -> NoteEvent<()> {
        NoteEvent::NoteOff {
            timing: 0,
            voice_id: None,
            channel: ch,
            note,
            velocity: 0.0,
        }
    }

    #[test]
    fn velocity_zero_note_on_releases_harmonized_chord() {
        let mut plug = AmadeusPlug::default();
        let mut out = Vec::new();
        plug.handle_event(
            note_on(0, 60, 0.8),
            HarmonyMode::VoiceLedTriad,
            c_major(),
            TuningChoice::TwelveTet,
            48.0,
            &mut |e| out.push(e),
        );
        let on_notes: Vec<u8> = out
            .iter()
            .filter_map(|e| match *e {
                NoteEvent::NoteOn { note, .. } => Some(note),
                _ => None,
            })
            .collect();
        assert_eq!(on_notes, vec![60, 64, 67], "C major triad expected");

        out.clear();
        // Running-status NoteOff (NoteOn with velocity == 0.0)
        plug.handle_event(
            note_on(0, 60, 0.0),
            HarmonyMode::VoiceLedTriad,
            c_major(),
            TuningChoice::TwelveTet,
            48.0,
            &mut |e| out.push(e),
        );
        let off_notes: Vec<u8> = out
            .iter()
            .filter_map(|e| match *e {
                NoteEvent::NoteOff { note, .. } => Some(note),
                _ => None,
            })
            .collect();
        assert_eq!(off_notes, vec![60, 64, 67]);
        assert!(out.iter().all(|e| matches!(e, NoteEvent::NoteOff { .. })));
    }

    #[test]
    fn overlapping_chords_refcount_shared_pitches() {
        let mut plug = AmadeusPlug::default();
        let mut out = Vec::new();
        // C4 -> C E G (60, 64, 67)
        plug.handle_event(
            note_on(0, 60, 0.8),
            HarmonyMode::VoiceLedTriad,
            c_major(),
            TuningChoice::TwelveTet,
            48.0,
            &mut |e| out.push(e),
        );
        // E4 -> E G B (64, 67, 71) — shares E4(64) and G4(67)!
        plug.handle_event(
            note_on(0, 64, 0.8),
            HarmonyMode::VoiceLedTriad,
            c_major(),
            TuningChoice::TwelveTet,
            48.0,
            &mut |e| out.push(e),
        );
        out.clear();
        // Releasing C4 must ONLY turn off C4(60); E4(64) & G4(67) stay held for the E minor triad!
        plug.handle_event(
            note_off(0, 60),
            HarmonyMode::VoiceLedTriad,
            c_major(),
            TuningChoice::TwelveTet,
            48.0,
            &mut |e| out.push(e),
        );
        let offs1: Vec<u8> = out
            .iter()
            .filter_map(|e| match *e {
                NoteEvent::NoteOff { note, .. } => Some(note),
                _ => None,
            })
            .collect();
        assert_eq!(offs1, vec![60]);

        out.clear();
        // Releasing E4 now turns off E4(64), G4(67), B4(71)
        plug.handle_event(
            note_off(0, 64),
            HarmonyMode::VoiceLedTriad,
            c_major(),
            TuningChoice::TwelveTet,
            48.0,
            &mut |e| out.push(e),
        );
        let offs2: Vec<u8> = out
            .iter()
            .filter_map(|e| match *e {
                NoteEvent::NoteOff { note, .. } => Some(note),
                _ => None,
            })
            .collect();
        assert_eq!(offs2, vec![64, 67, 71]);
    }

    #[test]
    fn multi_channel_same_pitch_isolated_and_mode_switch_clean() {
        let mut plug = AmadeusPlug::default();
        let mut out = Vec::new();
        // Ch 0 C4 in VoiceLedTriad, Ch 1 C4 in RootlessJazz
        plug.handle_event(
            note_on(0, 60, 0.8),
            HarmonyMode::VoiceLedTriad,
            c_major(),
            TuningChoice::TwelveTet,
            48.0,
            &mut |e| out.push(e),
        );
        plug.handle_event(
            note_on(1, 60, 0.8),
            HarmonyMode::RootlessJazz,
            c_major(),
            TuningChoice::TwelveTet,
            48.0,
            &mut |e| out.push(e),
        );
        out.clear();
        // Switch mode to Bypass while notes are held, then release Ch 0 C4
        plug.handle_event(
            note_off(0, 60),
            HarmonyMode::Bypass,
            c_major(),
            TuningChoice::TwelveTet,
            48.0,
            &mut |e| out.push(e),
        );
        let ch0_offs: Vec<(u8, u8)> = out
            .iter()
            .filter_map(|e| match *e {
                NoteEvent::NoteOff { channel, note, .. } => Some((channel, note)),
                _ => None,
            })
            .collect();
        assert_eq!(ch0_offs, vec![(0, 60), (0, 64), (0, 67)]);

        // Ch 1 should still have its RootlessJazz notes active and release cleanly via CC123
        out.clear();
        plug.handle_event(
            NoteEvent::MidiCC {
                timing: 0,
                channel: 1,
                cc: 123,
                value: 0.0,
            },
            HarmonyMode::Bypass,
            c_major(),
            TuningChoice::TwelveTet,
            48.0,
            &mut |e| out.push(e),
        );
        let ch1_offs: Vec<u8> = out
            .iter()
            .filter_map(|e| match *e {
                NoteEvent::NoteOff { channel: 1, note, .. } => Some(note),
                _ => None,
            })
            .collect();
        assert!(ch1_offs.len() >= 3, "CC123 must release held voices on ch 1: {ch1_offs:?}");
    }

    #[test]
    fn microtonal_mpe_allocates_member_channels_with_pitch_bend() {
        let mut plug = AmadeusPlug::default();
        let mut out = Vec::new();
        plug.handle_event(
            note_on(0, 64, 0.75), // E4 in C major 5-limit JI (~ -13.7 cents!)
            HarmonyMode::MicrotonalMpe,
            c_major(),
            TuningChoice::FiveLimitJi,
            48.0,
            &mut |e| out.push(e),
        );
        assert_eq!(out.len(), 2);
        match out[0] {
            NoteEvent::MidiPitchBend { channel, value, .. } => {
                assert_eq!(channel, 1);
                assert!(value < 0.5, "5-limit JI major 3rd E4 must bend flat of 12-TET: {value}");
            }
            other => panic!("expected MidiPitchBend first, got {other:?}"),
        }
        assert!(matches!(out[1], NoteEvent::NoteOn { channel: 1, note: 64, .. }));

        out.clear();
        plug.handle_event(
            note_off(0, 64),
            HarmonyMode::MicrotonalMpe,
            c_major(),
            TuningChoice::FiveLimitJi,
            48.0,
            &mut |e| out.push(e),
        );
        assert!(matches!(out[0], NoteEvent::NoteOff { channel: 1, note: 64, .. }));
    }

    #[test]
    fn live_mts_esp_table_and_bulk_sysex_export() {
        let plug = AmadeusPlug::default();
        // Default plugin tuning is 5-Limit JI anchored on C4 -> exact 5:4 major third C4:E4
        let hz = plug.export_mts_esp_hz_table();
        assert!((hz[64] / hz[60] - 1.25).abs() < 1e-6);
        let syx = plug.export_mts_bulk_sysex();
        assert_eq!(syx.len(), amadeus_io::MTS_BULK_DUMP_LEN);

        let et_table = AmadeusPlug::build_mts_tuning_table(TuningChoice::TwelveTet, c_major());
        assert!((et_table.freqs_hz[69] - 440.0).abs() < 1e-6);

        let ji_table = AmadeusPlug::build_mts_tuning_table(TuningChoice::FiveLimitJi, c_major());
        assert!((ji_table.cents_vs_12tet[64] - (-13.686)).abs() < 0.1);
        let decoded = MtsTuningTable::from_bulk_dump_sysex(&ji_table.to_bulk_dump_sysex()).unwrap();
        assert_eq!(decoded.freqs_hz.len(), 128);
    }
}
