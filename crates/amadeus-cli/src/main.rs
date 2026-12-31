use std::path::PathBuf;

use amadeus_audio::{
    analyze_soundstage_clarity, stereo_buffer_from_wav_bytes, synthesize_diamond_pluck_progression,
    DiamondProgressionConfig, VocalReference, chord_to_timeline, play_buffer, progression_to_timeline, render_timeline, scale_to_timeline,
    AuditionConfig, SynthPatch,
};
use amadeus_core::{
    analyze_chord_in_key, analyze_gttm_chord_reduction, analyze_gttm_reduction, analyze_notes_full,
    analyze_progression_full, analyze_spiral_tension_chords, detect_cadence, detect_chords,
    find_key, neo_riemannian_shortest_path, parse_figured_bass_line, realize_figured_bass,
    reduce_at_threshold, separate_voices_vosa, solve_species_counterpoint, spell_midi_notes,
    voice_lead_progression, Chord, CounterpointPosition, EqualTemperament, FiveLimitJI, Fretboard,
    Key, Meter, PCSet, Pitch, Ps13Config, Pythagorean, QuarterCommaMeantone, Rational, Scale,
    SpeciesKind, SpelledEdo, SpellingPreference, SymbolStyle, TimedEvent, Timeline, ToneRow,
    VoiceLeadConfig, Voicing, VoicingStyle, WellTemperament,
};
use amadeus_io::{
    decode_abc, decode_kern, decode_kern_score, decode_mei, decode_midi_spelled, decode_musicxml,
    decode_musicxml_score, decode_romantext, encode_abc, encode_lilypond, encode_mei_score,
    encode_midi2_clip_bytes, encode_midi_bytes, encode_musicxml, encode_musicxml_score,
    write_wav_file, Midi2Options, MidiOptions, MtsTuningTable, NoteEvent,
};
use amadeus_xenharmonic::{
    builtin_regular_temperaments, generate_cps, generate_mos,
};
use clap::{Parser, Subcommand, ValueEnum};

#[derive(Debug, Clone, Copy, ValueEnum)]
enum PatchArg {
    Rhodes,
    Piano,
}

impl From<PatchArg> for SynthPatch {
    fn from(p: PatchArg) -> Self {
        match p {
            PatchArg::Rhodes => SynthPatch::ElectricPiano,
            PatchArg::Piano => SynthPatch::WarmPiano,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum StyleArg {
    Close,
    Drop2,
    Drop3,
    Rootless,
    Shell,
    Quartal,
    Satb,
}

impl From<StyleArg> for VoicingStyle {
    fn from(s: StyleArg) -> Self {
        match s {
            StyleArg::Close => VoicingStyle::Close,
            StyleArg::Drop2 => VoicingStyle::Drop2,
            StyleArg::Drop3 => VoicingStyle::Drop3,
            StyleArg::Rootless => VoicingStyle::Rootless,
            StyleArg::Shell => VoicingStyle::Shell37PlusBass,
            StyleArg::Quartal => VoicingStyle::Quartal,
            StyleArg::Satb => VoicingStyle::SatbClassical,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum TuningArg {
    Guitar,
    DropD,
    Guitar7,
    Bass,
    Ukulele,
}

#[derive(Debug, Parser)]
#[command(name = "amadeus", about = "Algebraic music theory CLI with voice leading, fretboard, notation & audio")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Inspect (and optionally play/export) a chord symbol
    Chord {
        symbol: String,
        #[arg(long, default_value_t = 3)]
        octave: i16,
        #[arg(long)]
        play: bool,
        #[arg(long)]
        wav: Option<PathBuf>,
        #[arg(long)]
        midi: Option<PathBuf>,
        #[arg(long)]
        musicxml: Option<PathBuf>,
        #[arg(long)]
        lilypond: Option<PathBuf>,
        #[arg(long, default_value_t = 120.0)]
        bpm: f64,
        #[arg(long, default_value_t = 22.0)]
        strum: f64,
        #[arg(long, value_enum, default_value_t = PatchArg::Rhodes)]
        patch: PatchArg,
    },
    /// Immediately play a chord symbol on speakers
    Play {
        symbol: String,
        #[arg(long, default_value_t = 3)]
        octave: i16,
        #[arg(long, default_value_t = 2)]
        beats: i64,
        #[arg(long)]
        wav: Option<PathBuf>,
        #[arg(long)]
        midi: Option<PathBuf>,
        #[arg(long)]
        no_audio: bool,
        #[arg(long, default_value_t = 120.0)]
        bpm: f64,
        #[arg(long, default_value_t = 22.0)]
        strum: f64,
        #[arg(long, value_enum, default_value_t = PatchArg::Rhodes)]
        patch: PatchArg,
    },
    /// Play a chord progression with default voicings
    PlayProg {
        #[arg(required = true)]
        symbols: Vec<String>,
        #[arg(long, default_value_t = 3)]
        octave: i16,
        #[arg(long, default_value_t = 2)]
        beats: i64,
        #[arg(long, default_value_t = 140.0)]
        bpm: f64,
        #[arg(long, default_value_t = 0.62)]
        swing: f64,
        #[arg(long, default_value_t = 18.0)]
        strum: f64,
        #[arg(long)]
        wav: Option<PathBuf>,
        #[arg(long)]
        midi: Option<PathBuf>,
        #[arg(long)]
        musicxml: Option<PathBuf>,
        #[arg(long)]
        lilypond: Option<PathBuf>,
        #[arg(long)]
        no_audio: bool,
        #[arg(long, value_enum, default_value_t = PatchArg::Rhodes)]
        patch: PatchArg,
    },
    /// Smoothly voice-lead a chord progression using Viterbi DP (`drop2`, `rootless`, `shell`, `quartal`, `satb`)
    VoiceLead {
        #[arg(required = true)]
        symbols: Vec<String>,
        #[arg(long, value_enum, default_value_t = StyleArg::Rootless)]
        style: StyleArg,
        #[arg(long, default_value_t = 2)]
        beats: i64,
        #[arg(long, default_value_t = 132.0)]
        bpm: f64,
        #[arg(long, default_value_t = 0.60)]
        swing: f64,
        #[arg(long)]
        play: bool,
        #[arg(long)]
        wav: Option<PathBuf>,
        #[arg(long)]
        midi: Option<PathBuf>,
        #[arg(long)]
        musicxml: Option<PathBuf>,
        #[arg(long)]
        lilypond: Option<PathBuf>,
        #[arg(long, value_enum, default_value_t = PatchArg::Rhodes)]
        patch: PatchArg,
    },
    /// Find ergonomic guitar/bass/ukulele fretboard fingerings for a chord (Close or Drop-2/Drop-3)
    Fret {
        symbol: String,
        #[arg(long, value_enum, default_value_t = TuningArg::Guitar)]
        tuning: TuningArg,
        #[arg(long, default_value_t = 3)]
        octave: i16,
        #[arg(long)]
        drop2: bool,
        #[arg(long, default_value_t = 4)]
        max_span: u8,
        #[arg(long)]
        allow_open: bool,
    },
    /// Detect the most likely Major or Minor key from pitches (Krumhansl-Schmuckler correlation)
    FindKey {
        #[arg(required = true)]
        pitches: Vec<String>,
    },
    /// Roman-numeral, functional, and cadence analysis of a progression in a key
    AnalyzeProg {
        #[arg(long)]
        key: String,
        #[arg(required = true)]
        symbols: Vec<String>,
    },
    /// Inspect and optionally play a scale
    Scale {
        spec: String,
        #[arg(long, default_value_t = 4)]
        octave: i16,
        #[arg(long)]
        play: bool,
        #[arg(long, default_value_t = 160.0)]
        bpm: f64,
        #[arg(long, default_value_t = 0.58)]
        swing: f64,
        #[arg(long)]
        wav: Option<PathBuf>,
        #[arg(long)]
        midi: Option<PathBuf>,
        #[arg(long)]
        lilypond: Option<PathBuf>,
        #[arg(long)]
        no_audio: bool,
        #[arg(long, value_enum, default_value_t = PatchArg::Rhodes)]
        patch: PatchArg,
    },
    /// Detect candidate chord symbols from spelled pitches
    Detect {
        #[arg(required = true)]
        pitches: Vec<String>,
        #[arg(long)]
        rootless: bool,
    },
    /// Analyze any MIDI (`.mid`), MusicXML (`.musicxml`/`.xml`), Humdrum `**kern` (`.krn`), or RomanText (`.rntxt`) score
    AnalyzeFile {
        file: PathBuf,
        #[arg(long, default_value_t = 2)]
        window_beats: i64,
    },
    /// Find the shortest Neo-Riemannian PLR Tonnetz path between two chords
    Tonnetz {
        from: String,
        to: String,
    },
    /// Realize a Baroque figured bass line into 4-part SATB via Viterbi DP
    FiguredBass {
        #[arg(long)]
        key: String,
        spec: String,
        #[arg(long)]
        play: bool,
        #[arg(long, default_value_t = 84.0)]
        bpm: f64,
        #[arg(long, value_enum, default_value_t = PatchArg::Piano)]
        patch: PatchArg,
    },
    /// Inspect any pitch-class set (all 224 Forte classes, ICV, Z-mate, complement, symmetries)
    PcSet {
        #[arg(required = true)]
        pcs: Vec<u8>,
    },
    /// Build a 12x12 serial matrix and analyze hexachordal combinatoriality for a 12-tone row
    ToneRow {
        #[arg(required = true)]
        pcs: Vec<u8>,
    },
    /// Contextually spell MIDI note numbers using Meredith's PS13s1 pitch speller
    Spell {
        #[arg(required = true)]
        midis: Vec<u8>,
    },
    /// Solve Fux 1st, 2nd, 3rd, 4th, or 5th (Florid) species counterpoint above or below a cantus firmus
    Counterpoint {
        #[arg(long)]
        key: String,
        #[arg(long, default_value = "fifth")]
        species: String,
        #[arg(long, default_value = "above")]
        position: String,
        #[arg(required = true)]
        cantus: Vec<String>,
    },
    /// Compute Chew Spiral Array 3D tonal tension (Tensile Strain, Cloud Diameter, Cloud Momentum)
    SpiralTension {
        #[arg(long)]
        key: String,
        #[arg(required = true)]
        symbols: Vec<String>,
    },
    /// Separate a polyphonic MIDI, MusicXML, or **kern file into Soprano/Alto/Tenor/Bass streams via VoSA
    SeparateVoices {
        file: PathBuf,
        #[arg(long, default_value_t = 4)]
        max_voices: usize,
    },
    /// Export a 408-byte MIDI Tuning Standard (MTS) Bulk Tuning Dump (.syx) from any tuning system
    ExportMts {
        #[arg(long, default_value = "ji5")]
        tuning: String,
        #[arg(long, default_value = "C4")]
        tonic: String,
        #[arg(long, default_value_t = 0)]
        program: u8,
        #[arg(long)]
        out: PathBuf,
    },
    /// Inspect xenharmonic MOS scales, Wilson CPS (Hexany/Eikosany), and regular temperaments
    Xenharmonic {
        #[arg(long, default_value_t = 31)]
        edo: u8,
        #[arg(long, default_value_t = 18)]
        gen: u8,
        #[arg(long, default_value_t = 7)]
        size: u8,
        /// Optional comma-separated CPS factors (e.g. `1,3,5,7` for Hexany)
        #[arg(long)]
        cps: Option<String>,
        #[arg(long, default_value_t = 2)]
        choose: usize,
        #[arg(long)]
        temperaments: bool,
    },
    /// Export a chord progression as a native MIDI 2.0 UMP Clip File (.midi2 / SMF2CLIP)
    ExportMidi2 {
        #[arg(long, default_value = "ji5")]
        tuning: String,
        #[arg(long, default_value = "C4")]
        tonic: String,
        #[arg(long, default_value_t = 120.0)]
        bpm: f64,
        #[arg(long)]
        out: PathBuf,
        #[arg(required = true)]
        symbols: Vec<String>,
    },
    /// Hierarchical GTTM & Schenkerian structural reduction (Urlinie, Bassbrechung, threshold zoom)
    Reduce {
        #[arg(long, default_value = "C major")]
        key: String,
        #[arg(long, default_value_t = 0.40)]
        threshold: f64,
        #[arg(required = true)]
        symbols: Vec<String>,
    },
    /// Losslessly convert between ABC (.abc), MEI 5.0 (.mei), MusicXML (.musicxml/.xml), and **kern (.krn)
    Convert {
        input: PathBuf,
        #[arg(long, default_value = "musicxml")]
        to: String,
        #[arg(long)]
        unroll: bool,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Transcribe a polyphonic .wav file into PS13s1-spelled VoSA voices, Score, MusicXML & ABC
    TranscribeWav {
        file: PathBuf,
        #[arg(long, default_value_t = 120.0)]
        bpm: f64,
        #[arg(long)]
        musicxml: Option<PathBuf>,
        #[arg(long)]
        abc: Option<PathBuf>,
    },
    /// Render a chord progression as two-stage non-resonant diamond saw plucks (optional FM glass-chime coda) to WAV
    DiamondPluck {
        #[arg(required = true)]
        symbols: Vec<String>,
        /// Output 16-bit stereo WAV
        #[arg(long)]
        wav: PathBuf,
        #[arg(long, default_value_t = 3)]
        octave: i16,
        #[arg(long, default_value_t = 2.0)]
        beats: f64,
        #[arg(long, default_value_t = 100.0)]
        bpm: f64,
        #[arg(long, default_value_t = 44_100)]
        sample_rate: u32,
        /// Micro-strum between chord tones (milliseconds, 4-6 is subtle)
        #[arg(long, default_value_t = 5.0)]
        strum_ms: f64,
        #[arg(long, default_value_t = 11_800.0)]
        fc_snap: f64,
        #[arg(long, default_value_t = 1_020.0)]
        fc_body: f64,
        #[arg(long, default_value_t = 370.0)]
        fc_pillow: f64,
        /// Skip the glass-chime cadence voice on the final chord
        #[arg(long)]
        no_chime: bool,
        /// Print the soundstage clarity report of the render as JSON
        #[arg(long)]
        report: bool,
    },
    /// Inspect a WAV's mono-PA correlation, low-mid mud, vocal-pocket masking and air width
    SoundstageClarity {
        /// Accompaniment WAV (mono or stereo)
        file: PathBuf,
        /// Isolated lead-vocal stem WAV
        #[arg(long, conflicts_with = "vocal_mask")]
        vocal_stem: Option<PathBuf>,
        /// Seconds range `start:end` where the lead vocal is active (repeatable)
        #[arg(long)]
        vocal_mask: Vec<String>,
        /// Emit JSON instead of the formatted summary
        #[arg(long)]
        json: bool,
    },
    /// Invoke any of the 12 amadeus-mcp JSON-RPC 2.0 tools directly from the terminal
    McpCall {
        /// Tool name (omit to execute tools/list)
        #[arg(long)]
        tool: Option<String>,
        /// JSON arguments string for --tool
        #[arg(long, default_value = "{}")]
        args: String,
        /// Optional raw JSON-RPC 2.0 request line (overrides --tool/--args)
        #[arg(long)]
        request: Option<String>,
    },
    /// Run the 32-work Four-Century empirical corpus harness (or scan an external directory)
    CorpusSummary {
        /// Optional external directory containing .krn, .rntxt, .abc, .mei, or .musicxml scores
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Emit machine-readable JSON instead of the formatted table
        #[arg(long)]
        json: bool,
    },
}

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    match cli.command {
        Command::Chord {
            symbol,
            octave,
            play,
            wav,
            midi,
            musicxml,
            lilypond,
            bpm,
            strum,
            patch,
        } => {
            let chord: Chord = symbol.parse()?;
            print_chord(&chord, octave);
            if play || wav.is_some() || midi.is_some() || musicxml.is_some() || lilypond.is_some() {
                let tl = chord_to_timeline(&chord, octave, Rational::from_int(2));
                emit_all(&tl, bpm, 0.5, strum, patch.into(), play, wav, midi, musicxml, lilypond, &chord.to_string())?;
            }
        }
        Command::Play {
            symbol,
            octave,
            beats,
            wav,
            midi,
            no_audio,
            bpm,
            strum,
            patch,
        } => {
            let chord: Chord = symbol.parse()?;
            print_chord(&chord, octave);
            let tl = chord_to_timeline(&chord, octave, Rational::from_int(beats.max(1)));
            emit_all(&tl, bpm, 0.5, strum, patch.into(), !no_audio, wav, midi, None, None, &chord.to_string())?;
        }
        Command::PlayProg {
            symbols,
            octave,
            beats,
            bpm,
            swing,
            strum,
            wav,
            midi,
            musicxml,
            lilypond,
            no_audio,
            patch,
        } => {
            let chords: Vec<Chord> = symbols.iter().map(|s| s.parse()).collect::<Result<_, _>>()?;
            let summary: Vec<String> = chords.iter().map(|c| c.format(SymbolStyle::Unicode)).collect();
            println!("Progression: {}", summary.join("  |  "));
            let tl = progression_to_timeline(&chords, octave, Rational::from_int(beats.max(1)));
            emit_all(&tl, bpm, swing, strum, patch.into(), !no_audio, wav, midi, musicxml, lilypond, "progression")?;
        }
        Command::VoiceLead {
            symbols,
            style,
            beats,
            bpm,
            swing,
            play,
            wav,
            midi,
            musicxml,
            lilypond,
            patch,
        } => {
            let chords: Vec<Chord> = symbols.iter().map(|s| s.parse()).collect::<Result<_, _>>()?;
            let vstyle: VoicingStyle = style.into();
            let cfg = match vstyle {
                VoicingStyle::SatbClassical => VoiceLeadConfig::satb(),
                VoicingStyle::Rootless => VoiceLeadConfig::rootless(),
                other => VoiceLeadConfig {
                    style: other,
                    ..Default::default()
                },
            };
            let res = voice_lead_progression(&chords, &cfg)?;
            println!(
                "Voice-Led ({:?}) | total L1 = {} semitones | contrary pairs = {} | parallel 5ths/8ves = {}",
                vstyle, res.total_l1_semitones, res.total_contrary_pairs, res.total_parallel_fifths_octaves
            );
            let dur = Rational::from_int(beats.max(1));
            let mut events = Vec::new();
            for (i, (c, v)) in res.chords.iter().zip(res.voicings.iter()).enumerate() {
                println!("  {:<10} -> {}", c.format(SymbolStyle::Ascii), v);
                let onset = Rational::from_int(i as i64) * dur;
                for (vi, &p) in v.pitches().iter().enumerate() {
                    events.push(TimedEvent::new(onset, dur, NoteEvent::new(p, 92).with_voice(vi)));
                }
            }
            if play || wav.is_some() || midi.is_some() || musicxml.is_some() || lilypond.is_some() {
                let tl = Timeline::from_events(events);
                emit_all(&tl, bpm, swing, 18.0, patch.into(), play, wav, midi, musicxml, lilypond, "voice-lead")?;
            }
        }
        Command::Fret {
            symbol,
            tuning,
            octave,
            drop2,
            max_span,
            allow_open,
        } => {
            let chord: Chord = symbol.parse()?;
            let fb = match tuning {
                TuningArg::Guitar => Fretboard::guitar_standard(),
                TuningArg::DropD => Fretboard::guitar_drop_d(),
                TuningArg::Guitar7 => Fretboard::guitar_7string(),
                TuningArg::Bass => Fretboard::bass_standard(),
                TuningArg::Ukulele => Fretboard::ukulele_standard(),
            };
            let mut v = Voicing::from_chord(&chord, octave)?.close();
            if drop2 && v.len() >= 4 {
                v = v.drop2()?;
            }
            println!("Chord: {chord} | Voicing: {v} | Tuning: {}", fb.name);
            let shapes = fb.find_voicings(&v, max_span, allow_open);
            if shapes.is_empty() {
                println!("No playable shapes found within max_span={max_span}. Try --drop2 or adjusting --octave.");
            } else {
                for (i, sh) in shapes.iter().take(8).enumerate() {
                    println!("  {}. {sh}  (score={})", i + 1, sh.playability_score);
                }
            }
        }
        Command::FindKey { pitches } => {
            let parsed: Vec<(Pitch, f64)> = pitches
                .iter()
                .map(|s| s.parse::<Pitch>().map(|p| (p, 1.0)))
                .collect::<Result<_, _>>()?;
            for (i, est) in find_key(&parsed).iter().take(6).enumerate() {
                println!("  {}. {:<16} r = {:+.3}", i + 1, est.key.to_string(), est.correlation);
            }
        }
        Command::AnalyzeProg { key, symbols } => {
            let k: Key = key.parse()?;
            let chords: Vec<Chord> = symbols.iter().map(|s| s.parse()).collect::<Result<_, _>>()?;
            println!("Key: {k} (signature fifths = {:+})", k.signature_fifths());
            for (i, c) in chords.iter().enumerate() {
                let an = analyze_chord_in_key(c, &k);
                let cad = if i > 0 {
                    detect_cadence(&chords[i - 1], c, &k)
                        .map(|ck| format!("  <-- {ck:?} cadence"))
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                println!(
                    "  {:<10} | {:<8} | {:<11?} | diatonic={}{}",
                    c.to_string(),
                    an.roman,
                    an.function,
                    an.is_diatonic,
                    cad
                );
            }
        }
        Command::Scale {
            spec,
            octave,
            play,
            bpm,
            swing,
            wav,
            midi,
            lilypond,
            no_audio,
            patch,
        } => {
            let scale = Scale::parse(&spec)?;
            let pcs: Vec<String> = scale.pitch_classes().iter().map(|p| p.to_string()).collect();
            let ivs: Vec<String> = scale.spec.intervals.iter().map(|i| i.to_string()).collect();
            println!("Scale:     {scale}");
            println!("Notes:     {}", pcs.join(" "));
            println!("Intervals: {}", ivs.join(" "));
            println!(
                "PCSet:     {} (Forte: {})",
                scale.pcset(),
                scale.pcset().forte_name().unwrap_or("—")
            );
            if play || wav.is_some() || midi.is_some() || lilypond.is_some() {
                let tl = scale_to_timeline(&scale, octave, true);
                emit_all(&tl, bpm, swing, 0.0, patch.into(), play && !no_audio, wav, midi, None, lilypond, &scale.to_string())?;
            }
        }
        Command::Detect { pitches, rootless } => {
            let parsed: Vec<Pitch> = pitches
                .iter()
                .map(|s| s.parse::<Pitch>())
                .collect::<Result<_, _>>()?;
            let matches = detect_chords(&parsed, rootless);
            if matches.is_empty() {
                println!("No chord matches found.");
            } else {
                for (i, m) in matches.iter().take(10).enumerate() {
                    println!(
                        "{:>2}. {:<14} (score={}, exact={}, bass_is_root={})",
                        i + 1,
                        m.chord.format(SymbolStyle::Ascii),
                        m.score,
                        m.exact_match,
                        m.bass_is_root
                    );
                }
            }
        }
        Command::AnalyzeFile { file, window_beats } => {
            let ext = file
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let (label, bpm, report) = if ext == "rntxt" {
                let text = std::fs::read_to_string(&file)?;
                let score = decode_romantext(&text)?;
                let rep = analyze_progression_full(&score.timeline, None, None);
                (score.title, 120.0, rep)
            } else if ext == "krn" || ext == "kern" {
                let text = std::fs::read_to_string(&file)?;
                let dec = decode_kern(&text)?;
                let pitch_tl = dec.timeline.map_values(|n| n.pitch);
                let (_, rep) = analyze_notes_full(
                    &pitch_tl,
                    Rational::from_int(window_beats.clamp(1, 8)),
                    None,
                );
                (dec.title, dec.bpm, rep)
            } else if ext == "xml" || ext == "musicxml" {
                let text = std::fs::read_to_string(&file)?;
                let dec = decode_musicxml(&text)?;
                let pitch_tl = dec.timeline.map_values(|n| n.pitch);
                let (_, rep) = analyze_notes_full(
                    &pitch_tl,
                    Rational::from_int(window_beats.clamp(1, 8)),
                    None,
                );
                (dec.title, dec.bpm, rep)
            } else {
                let bytes = std::fs::read(&file)?;
                let (bpm, tl) = decode_midi_spelled(&bytes)?;
                let pitch_tl = tl.map_values(|n| n.pitch);
                let (_, rep) = analyze_notes_full(
                    &pitch_tl,
                    Rational::from_int(window_beats.clamp(1, 8)),
                    None,
                );
                (file.display().to_string(), bpm, rep)
            };
            println!(
                "Score: {} | Key: {} (r={:.2}) | {:.0} BPM | {} bars | {} chord spans",
                label,
                report.key_label,
                report.key_correlation,
                bpm,
                report.total_bars,
                report.spans.len()
            );
            println!(
                "Parsimony: {}/{} diatonic | {} chromatic exceptions | {} Berklee chord-scales | Avg VL L1: {:.2} st",
                report.parsimony.diatonic_count,
                report.parsimony.total_chords,
                report.parsimony.chromatic_exception_count,
                report.parsimony.distinct_chord_scales.len(),
                report.parsimony.avg_voice_leading_l1
            );
            for sp in &report.spans {
                let ton = sp
                    .tonnetz_from_prev
                    .as_ref()
                    .map(|p| p.ops.as_str())
                    .unwrap_or("—");
                let cad = sp
                    .cadence_from_prev
                    .map(|c| format!(" [{c:?}]"))
                    .unwrap_or_default();
                println!(
                    "  Bar {:>2} ({:>4.1}b) {:<10} | {:<8} ({:<11}) | {:<22} | PLR {:<4} | VL {:>2}st{}",
                    sp.bar_index + 1,
                    sp.duration_beats,
                    sp.chord_symbol,
                    sp.roman_numeral,
                    format!("{:?}", sp.function),
                    sp.berklee_chord_scale,
                    ton,
                    sp.voice_leading_l1,
                    cad
                );
            }
        }
        Command::Tonnetz { from, to } => {
            let a: Chord = from.parse()?;
            let b: Chord = to.parse()?;
            match neo_riemannian_shortest_path(&a, &b) {
                Some(p) => {
                    println!(
                        "Tonnetz: {} → {} | Path: {} (len {}) {}",
                        p.from_triad,
                        p.to_triad,
                        p.ops,
                        p.distance,
                        p.named_compound
                            .map(|n| format!("— {n}"))
                            .unwrap_or_default()
                    );
                }
                None => println!("No triadic Neo-Riemannian path for {from} → {to}."),
            }
        }
        Command::FiguredBass {
            key,
            spec,
            play,
            bpm,
            patch,
        } => {
            let k: Key = key.parse()?;
            let events = parse_figured_bass_line(&spec)?;
            let real = realize_figured_bass(&events, &k)?;
            println!(
                "Figured Bass in {} | L1 = {} st | contrary outer = {} | parallel 5ths/8ves = {}",
                real.key, real.total_l1_semitones, real.contrary_outer_count, real.parallel_fifths_octaves
            );
            let mut tl_evs = Vec::new();
            let mut cursor = Rational::ZERO;
            for (step, (ev, v)) in real.steps.iter().zip(events.iter().zip(real.voicings.iter())) {
                println!(
                    "  {:>2}. {:<4} {:<6} -> [{}]",
                    step.index + 1,
                    step.bass,
                    step.figures,
                    step.pitches.join(" ")
                );
                for (vi, &p) in v.pitches().iter().enumerate() {
                    tl_evs.push(TimedEvent::new(cursor, ev.duration, NoteEvent::new(p, 88).with_voice(vi)));
                }
                cursor = cursor + ev.duration;
            }
            if play {
                emit_all(
                    &Timeline::from_events(tl_evs),
                    bpm,
                    0.50,
                    8.0,
                    patch.into(),
                    true,
                    None,
                    None,
                    None,
                    None,
                    "figured-bass",
                )?;
            }
        }
        Command::PcSet { pcs } => {
            let set = PCSet::from_pcs(pcs);
            let info = set.describe();
            println!("PCSet:      {set}");
            println!("Forte:      {}", info.forte.as_deref().unwrap_or("—"));
            println!("Prime form: {:?}", info.prime_form);
            println!("Normal:     {:?}", info.normal_form);
            println!("ICV:        {:?}", info.interval_vector);
            println!("Z-mate:     {}", info.z_mate_forte.as_deref().unwrap_or("—"));
            println!("Complement: {}", info.complement_forte.as_deref().unwrap_or("—"));
            println!("T-sym / I-sym: {:?} / {:?}", info.t_symmetries, info.i_symmetries);
        }
        Command::ToneRow { pcs } => {
            if pcs.len() != 12 {
                return Err("tone row requires exactly 12 pitch classes (0..11)".into());
            }
            let mut arr = [0u8; 12];
            arr.copy_from_slice(&pcs);
            let tr = ToneRow::new(arr)?;
            let comb = tr.hexachordal_combinatoriality();
            println!(
                "ToneRow | all-interval={} | H0={} | all-comb={}",
                tr.is_all_interval(),
                comb.first_hexachord_forte.as_deref().unwrap_or("—"),
                comb.is_all_combinatorial
            );
            println!(
                "Combinatorial levels: P={:?} I={:?} R={:?} RI={:?}",
                comb.prime_levels, comb.inversion_levels, comb.retrograde_levels, comb.retrograde_inversion_levels
            );
            for row in tr.matrix() {
                let cols: Vec<String> = row.iter().map(|n| format!("{n:>2}")).collect();
                println!("  {}", cols.join(" "));
            }
        }
        Command::Spell { midis } => {
            let notes: Vec<(u8, f64)> = midis.into_iter().map(|m| (m, 1.0)).collect();
            let spelled = spell_midi_notes(&notes, &Ps13Config::default())?;
            let names: Vec<String> = spelled.into_iter().map(|p| p.to_string()).collect();
            println!("{}", names.join(" "));
        }
        Command::Counterpoint {
            key,
            species,
            position,
            cantus,
        } => {
            let k: Key = key.parse()?;
            let cf: Vec<Pitch> = cantus
                .iter()
                .map(|s| s.parse())
                .collect::<Result<_, _>>()?;
            let sp = match species.trim().to_ascii_lowercase().as_str() {
                "fifth" | "florid" | "5" => SpeciesKind::Fifth,
                "fourth" | "4" => SpeciesKind::Fourth,
                "third" | "3" => SpeciesKind::Third,
                "second" | "2" => SpeciesKind::Second,
                _ => SpeciesKind::First,
            };
            let pos = if position.eq_ignore_ascii_case("below") {
                CounterpointPosition::Below
            } else {
                CounterpointPosition::Above
            };
            let sol = solve_species_counterpoint(&cf, &k, sp, pos)?;
            println!("{}", sol.rule_summary);
            for st in &sol.steps {
                println!(
                    "  Bar {:>2} | CF={:<4} | CP=[{}] | IVs=[{}] | {}",
                    st.bar_index + 1,
                    st.cantus,
                    st.counterpoint.join(" "),
                    st.harmonic_intervals.join(" "),
                    st.weak_beat_role.as_deref().unwrap_or(&st.motion_from_prev),
                );
            }
        }
        Command::SpiralTension { key, symbols } => {
            let k: Key = key.parse()?;
            let chords: Vec<Chord> = symbols
                .iter()
                .map(|s| s.parse())
                .collect::<Result<_, _>>()?;
            let rep = analyze_spiral_tension_chords(&chords, &k);
            println!(
                "Spiral Array Tension in {} | mean strain={:.3} (max={:.3}) | mean diam={:.3} | mean mom={:.3}",
                rep.key,
                rep.mean_tensile_strain,
                rep.max_tensile_strain,
                rep.mean_cloud_diameter,
                rep.mean_cloud_momentum
            );
            for w in &rep.windows {
                println!(
                    "  {:>2}. {:<10} | strain={:.3} | diam={:.3} | mom={:.3} | nearest={}",
                    w.index + 1,
                    w.label,
                    w.tensile_strain,
                    w.cloud_diameter,
                    w.cloud_momentum,
                    w.closest_key
                );
            }
        }
        Command::SeparateVoices { file, max_voices } => {
            let ext = file
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let note_tl = match ext.as_str() {
                "mid" | "midi" => {
                    let bytes = std::fs::read(&file)?;
                    decode_midi_spelled(&bytes)?.1
                }
                "krn" | "kern" => {
                    let text = std::fs::read_to_string(&file)?;
                    decode_kern(&text)?.timeline
                }
                _ => {
                    let text = std::fs::read_to_string(&file)?;
                    decode_musicxml(&text)?.timeline
                }
            };
            let pitch_tl = Timeline::from_events(
                note_tl
                    .events()
                    .iter()
                    .map(|e| TimedEvent::new(e.onset, e.duration, e.value.pitch))
                    .collect(),
            );
            let res = separate_voices_vosa(&pitch_tl, Some(max_voices));
            println!(
                "VoSA separated {} voices across {} contigs:",
                res.voice_count, res.contig_count
            );
            for v in &res.voices {
                let sample: Vec<&str> = v.notes.iter().take(12).map(|n| n.pitch.as_str()).collect();
                println!(
                    "  {:<8} ({:>3} notes, mean MIDI {:>5.1}): {}",
                    v.label,
                    v.notes.len(),
                    v.mean_midi,
                    sample.join(" ")
                );
            }
        }
        Command::ExportMts {
            tuning,
            tonic,
            program,
            out,
        } => {
            let tonic_p: Pitch = tonic.parse()?;
            let pref = SpellingPreference::Neutral;
            let table = match tuning.trim().to_ascii_lowercase().as_str() {
                "ji5" | "5-limit" => MtsTuningTable::from_tuning(
                    format!("5-Limit JI ({tonic_p})"),
                    &FiveLimitJI::from_tonic(tonic_p, 440.0),
                    pref,
                ),
                "pythagorean" => {
                    MtsTuningTable::from_tuning("Pythagorean", &Pythagorean::default(), pref)
                }
                "meantone" => {
                    MtsTuningTable::from_tuning("QC Meantone", &QuarterCommaMeantone::default(), pref)
                }
                "werckmeister" => MtsTuningTable::from_tuning(
                    "Werckmeister III",
                    &WellTemperament::werckmeister_iii(440.0),
                    pref,
                ),
                "vallotti" => MtsTuningTable::from_tuning(
                    "Vallotti 1754",
                    &WellTemperament::vallotti(440.0),
                    pref,
                ),
                "kirnberger" => MtsTuningTable::from_tuning(
                    "Kirnberger III",
                    &WellTemperament::kirnberger_iii(440.0),
                    pref,
                ),
                "edo19" => MtsTuningTable::from_tuning("19-EDO", &SpelledEdo::edo19(440.0), pref),
                "edo31" => MtsTuningTable::from_tuning("31-EDO", &SpelledEdo::edo31(440.0), pref),
                _ => MtsTuningTable::from_tuning("12-TET", &EqualTemperament::default(), pref),
            }
            .with_program(program);
            let syx = table.to_bulk_dump_sysex();
            std::fs::write(&out, &syx)?;
            println!(
                "Wrote MTS Bulk Tuning Dump ({} bytes, program {}): {} ({})",
                syx.len(),
                table.program,
                out.display(),
                table.name
            );
        }
        Command::Xenharmonic {
            edo,
            gen,
            size,
            cps,
            choose,
            temperaments,
        } => {
            if temperaments {
                for t in builtin_regular_temperaments() {
                    println!(
                        "{:<26} | period={:.1}¢ | gen={:.2}¢ | commas=[{}] | EDOs={:?}",
                        t.name,
                        t.period_cents,
                        t.generator_cents,
                        t.vanished_commas.join(", "),
                        t.supported_edos
                    );
                }
            } else if let Some(cps_str) = cps {
                let factors: Vec<u32> = cps_str
                    .split(',')
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| s.trim().parse::<u32>())
                    .collect::<Result<_, _>>()?;
                let set = generate_cps(&factors, choose)?;
                println!(
                    "{} ({} pitches, {} polytope edges):",
                    set.name,
                    set.pitches.len(),
                    set.edges.len()
                );
                for p in &set.pitches {
                    println!(
                        "  {:>2}. {:<10} = {:>4}/{:<4} ({:>7.2}¢)",
                        p.index + 1,
                        p.label,
                        p.num,
                        p.den,
                        p.cents
                    );
                }
            } else {
                let mos = generate_mos(edo, gen, size)?;
                println!(
                    "{}-EDO MOS (gen={}, size={}) | is_mos={} | sig={} | pattern={} | steps={:?}",
                    mos.edo,
                    mos.generator_steps,
                    mos.size,
                    mos.is_mos,
                    mos.signature,
                    mos.ls_pattern,
                    mos.edo_set.steps()
                );
                for m in &mos.modes {
                    println!(
                        "  Mode #{} (deg {}, sum {:>3}): {}  steps={:?}",
                        m.brightness_rank, m.degree, m.brightness_sum, m.ls_pattern, m.steps
                    );
                }
            }
        }
        Command::ExportMidi2 {
            tuning,
            tonic,
            bpm,
            out,
            symbols,
        } => {
            let chords: Vec<Chord> = symbols
                .iter()
                .map(|s| s.parse())
                .collect::<Result<_, _>>()?;
            let tl = progression_to_timeline(&chords, 3, Rational::from_int(2));
            let tonic_p: Pitch = tonic.parse()?;
            let opts = Midi2Options {
                bpm,
                ..Midi2Options::default()
            };
            let bytes = match tuning.trim().to_ascii_lowercase().as_str() {
                "ji5" | "5-limit" => {
                    encode_midi2_clip_bytes(&tl, &FiveLimitJI::from_tonic(tonic_p, 440.0), &opts)?
                }
                "pythagorean" => encode_midi2_clip_bytes(&tl, &Pythagorean::default(), &opts)?,
                "meantone" => {
                    encode_midi2_clip_bytes(&tl, &QuarterCommaMeantone::default(), &opts)?
                }
                "werckmeister" => encode_midi2_clip_bytes(
                    &tl,
                    &WellTemperament::werckmeister_iii(440.0),
                    &opts,
                )?,
                "vallotti" => {
                    encode_midi2_clip_bytes(&tl, &WellTemperament::vallotti(440.0), &opts)?
                }
                "kirnberger" => encode_midi2_clip_bytes(
                    &tl,
                    &WellTemperament::kirnberger_iii(440.0),
                    &opts,
                )?,
                "edo19" => encode_midi2_clip_bytes(&tl, &SpelledEdo::edo19(440.0), &opts)?,
                "edo31" => encode_midi2_clip_bytes(&tl, &SpelledEdo::edo31(440.0), &opts)?,
                _ => encode_midi2_clip_bytes(&tl, &EqualTemperament::default(), &opts)?,
            };
            std::fs::write(&out, &bytes)?;
            println!(
                "Wrote MIDI 2.0 UMP Clip ({} bytes, SMF2CLIP, tuning={}): {}",
                bytes.len(),
                tuning,
                out.display()
            );
        }
        Command::Reduce {
            key,
            threshold,
            symbols,
        } => {
            let k: Key = key.parse()?;
            let all_pitches: Result<Vec<Pitch>, _> =
                symbols.iter().map(|s| s.parse::<Pitch>()).collect();
            let report = if let Ok(pitches) = all_pitches {
                let evs: Vec<TimedEvent<Pitch>> = pitches
                    .into_iter()
                    .enumerate()
                    .map(|(i, p)| TimedEvent::new(Rational::from_int(i as i64), Rational::ONE, p))
                    .collect();
                analyze_gttm_reduction(&Timeline::from_events(evs), &k, Meter::COMMON)
            } else {
                let chords: Vec<(Rational, Rational, Chord)> = symbols
                    .iter()
                    .enumerate()
                    .map(|(i, s)| {
                        let c: Chord = s.parse()?;
                        Ok::<_, Box<dyn std::error::Error>>((
                            Rational::from_int((i as i64) * 2),
                            Rational::from_int(2),
                            c,
                        ))
                    })
                    .collect::<Result<_, _>>()?;
                analyze_gttm_chord_reduction(&chords, &k, Meter::COMMON)
            };
            let reduced = reduce_at_threshold(&report, threshold);
            println!(
                "GTTM / Schenkerian Reduction in {} ({} -> {} events @ {:.0}%, {:.2}x compression)",
                report.key,
                reduced.total_events,
                reduced.retained_events,
                reduced.threshold * 100.0,
                reduced.compression_ratio
            );
            let urlinie_str: Vec<String> = report
                .urlinie_degrees
                .iter()
                .map(|d| format!("^{d}"))
                .collect();
            println!(
                "  Urlinie:      {} (indices {:?})",
                urlinie_str.join(" -> "),
                report.urlinie_indices
            );
            println!("  Bassbrechung: indices {:?}", report.bass_pillar_indices);
            println!("  Retained skeleton:");
            for nd in &reduced.nodes {
                let label = nd.chord_symbol.as_deref().unwrap_or(&nd.pitch_name);
                println!(
                    "    #{:<2} beat {:>4.1}  {:<10} sal={:.2}  {:?}  branch={:?}{}{}",
                    nd.index,
                    nd.onset_beats,
                    label,
                    nd.salience,
                    nd.level,
                    nd.branch_kind,
                    if nd.is_urlinie { " [URLINIE]" } else { "" },
                    if nd.is_bassbrechung { " [BASS]" } else { "" },
                );
            }
        }
        Command::Convert {
            input,
            to,
            unroll,
            out,
        } => {
            let text = std::fs::read_to_string(&input)?;
            let ext = input
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let mut score = match ext.as_str() {
                "abc" => decode_abc(&text)?.score,
                "mei" => decode_mei(&text)?.score,
                "krn" | "kern" => decode_kern_score(&text)?,
                _ => decode_musicxml_score(&text)?,
            };
            let orig_bars = score.parts.first().map(|p| p.measures.len()).unwrap_or(0);
            if unroll {
                score = score.unroll_repeats();
            }
            let out_bars = score.parts.first().map(|p| p.measures.len()).unwrap_or(0);
            let rendered = match to.trim().to_ascii_lowercase().as_str() {
                "abc" => encode_abc(&score),
                "mei" => encode_mei_score(&score),
                "musicxml" | "xml" => encode_musicxml_score(&score),
                other => return Err(format!("unsupported --to target format: {other}").into()),
            };
            if let Some(out_path) = out {
                std::fs::write(&out_path, &rendered)?;
                println!(
                    "Converted {} ({orig_bars} bars -> {out_bars} bars, unroll={unroll}) -> {} ({} bytes)",
                    input.display(),
                    out_path.display(),
                    rendered.len()
                );
            } else {
                println!("{rendered}");
            }
        }
        Command::TranscribeWav {
            file,
            bpm,
            musicxml,
            abc,
        } => {
            let bytes = std::fs::read(&file)?;
            let title = file
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Transcribed Audio")
                .to_string();
            let report = amadeus_ml::transcribe_wav_bytes_to_score(
                &bytes,
                &amadeus_ml::TranscribeConfig {
                    bpm,
                    title,
                    ..amadeus_ml::TranscribeConfig::default()
                },
            )?;
            println!(
                "Transcribed {} ({:.2}s @ {} Hz, backend={}): key={}, {} notes across {} VoSA voices",
                file.display(),
                report.duration_seconds,
                report.sample_rate,
                report.backend,
                report.detected_key,
                report.notes.len(),
                report.voices.len()
            );
            for n in report.notes.iter().take(24) {
                println!(
                    "  beat {:>5.2} (dur {:>4.2})  {:<4} (MIDI {:>3})  conf={:.2}  [{}]",
                    n.onset_beats, n.duration_beats, n.pitch, n.midi, n.confidence, n.voice_label
                );
            }
            if let Some(xml_p) = musicxml {
                std::fs::write(&xml_p, &report.musicxml)?;
                println!("Wrote MusicXML: {}", xml_p.display());
            }
            if let Some(abc_p) = abc {
                std::fs::write(&abc_p, &report.abc)?;
                println!("Wrote ABC:      {}", abc_p.display());
            }
        }
        Command::DiamondPluck {
            symbols,
            wav,
            octave,
            beats,
            bpm,
            sample_rate,
            strum_ms,
            fc_snap,
            fc_body,
            fc_pillow,
            no_chime,
            report,
        } => {
            let chords: Vec<Chord> = symbols.iter().map(|s| s.parse()).collect::<Result<_, _>>()?;
            let mut cfg = DiamondProgressionConfig {
                bpm,
                beats_per_chord: beats,
                root_octave: octave,
                coda_chime: !no_chime,
                ..DiamondProgressionConfig::default()
            };
            cfg.pluck.sample_rate = sample_rate;
            cfg.chime.sample_rate = sample_rate;
            cfg.pluck.strum_ms = strum_ms;
            cfg.pluck.fc_snap_hz = fc_snap;
            cfg.pluck.fc_body_hz = fc_body;
            cfg.pluck.fc_pillow_hz = fc_pillow;
            let buf = synthesize_diamond_pluck_progression(&chords, &cfg)?;
            write_wav_file(&wav, &buf.samples, buf.sample_rate, 2)?;
            println!("Wrote WAV:      {} ({:.2}s)", wav.display(), buf.duration_seconds());
            if report {
                let rep = analyze_soundstage_clarity(&buf, None)?;
                println!("{}", serde_json::to_string_pretty(&rep)?);
            }
        }
        Command::SoundstageClarity {
            file,
            vocal_stem,
            vocal_mask,
            json,
        } => {
            let buf = stereo_buffer_from_wav_bytes(&std::fs::read(&file)?)?;
            let stem = match vocal_stem {
                Some(p) => Some(stereo_buffer_from_wav_bytes(&std::fs::read(p)?)?),
                None => None,
            };
            let mask: Vec<(f64, f64)> = vocal_mask
                .iter()
                .map(|r| {
                    let (a, b) = r
                        .split_once(':')
                        .ok_or_else(|| format!("--vocal-mask `{r}` must look like START:END seconds"))?;
                    let parse = |x: &str| x.trim().parse::<f64>().map_err(|e| format!("--vocal-mask `{r}`: {e}"));
                    Ok((parse(a)?, parse(b)?))
                })
                .collect::<Result<_, String>>()?;
            let vocal = match (&stem, mask.is_empty()) {
                (Some(s), _) => Some(VocalReference::Stem(s)),
                (None, false) => Some(VocalReference::TimeMask(&mask)),
                (None, true) => None,
            };
            let rep = analyze_soundstage_clarity(&buf, vocal)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&rep)?);
            } else {
                println!("Soundstage clarity ({:.2}s @ {} Hz)", rep.duration_seconds, rep.sample_rate);
                println!("  mono phase correlation : {:+.3}", rep.mono_phase_correlation);
                println!("  <200 Hz correlation    : {:+.3}", rep.low_band_phase_correlation);
                println!("  mono fold-down level   : {:+.1} dB", rep.mono_fold_loss_db);
                println!("  low-mid mud (220-450)  : {:+.1} dB vs broadband Mid", rep.low_mid_mud_ratio_db);
                match (rep.vocal_pocket_masking_db, rep.vocal_reference) {
                    (Some(db), Some(kind)) => println!("  vocal pocket (950-3200): {db:+.1} dB ({kind:?})"),
                    _ => println!("  vocal pocket (950-3200): n/a (no vocal reference)"),
                }
                println!("  air width (>6.5 kHz)   : {:+.1} dB Side/Mid", rep.stereo_air_width_db);
                if rep.flags.is_empty() {
                    println!("  flags: none");
                } else {
                    println!("  flags: {:?}", rep.flags);
                }
            }
        }
        Command::McpCall {
            tool,
            args,
            request,
        } => {
            let req_str = if let Some(raw) = request {
                raw
            } else if let Some(tool_name) = tool {
                let parsed_args: serde_json::Value = serde_json::from_str(&args)?;
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "tools/call",
                    "params": {
                        "name": tool_name,
                        "arguments": parsed_args
                    }
                })
                .to_string()
            } else {
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "tools/list",
                    "params": {}
                })
                .to_string()
            };
            if let Some(reply) = amadeus_mcp::handle_mcp_jsonrpc(&req_str) {
                println!("{reply}");
            }
        }
        Command::CorpusSummary { dir, json } => {
            let report = if let Some(path) = dir {
                amadeus_corpus::analyze_corpus_directory(
                    &path,
                    amadeus_corpus::CorpusEra::ClassicalRomantic,
                )?
            } else {
                amadeus_corpus::analyze_builtin_corpus()?
            };
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "Amadeus Four-Century Corpus Summary ({} works across {} eras):",
                    report.total_works,
                    report.era_summaries.len()
                );
                println!(
                    "  {:<52} {:>5} {:>6} {:>7} {:>7} {:>7} {:>8}",
                    "Era", "Works", "Mods", "PLR", "Strain", "Diam", "GTTM50%"
                );
                for s in &report.era_summaries {
                    println!(
                        "  {:<52} {:>5} {:>6.2} {:>7.2} {:>7.3} {:>7.3} {:>7.2}x",
                        s.era_label,
                        s.work_count,
                        s.mean_modulations,
                        s.mean_plr_cost,
                        s.mean_tensile_strain,
                        s.mean_cloud_diameter,
                        s.mean_gttm_50_ratio
                    );
                }
            }
        }
    }
    Ok(())
}

fn print_chord(chord: &Chord, octave: i16) {
    let pcs: Vec<String> = chord.pitch_classes().iter().map(|p| p.to_string()).collect();
    let ivs: Vec<String> = chord.intervals().iter().map(|i| i.to_string()).collect();
    let guides: Vec<String> = chord.guide_tones().iter().map(|p| p.to_string()).collect();
    let tensions: Vec<String> = chord.tensions().iter().map(|p| p.to_string()).collect();
    let voicing: Vec<String> = chord.default_voicing(octave).iter().map(|p| p.to_string()).collect();
    println!("Chord:     {}  ({})", chord.format(SymbolStyle::Ascii), chord.format(SymbolStyle::Unicode));
    println!("Notes:     {}", pcs.join(" "));
    println!("Intervals: {}", ivs.join(" "));
    println!("Guides:    {}", guides.join(" "));
    if !tensions.is_empty() {
        println!("Tensions:  {}", tensions.join(" "));
    }
    println!(
        "Forte:     {}",
        chord.pcset().forte_name().unwrap_or("—")
    );
    println!("Voicing:   {}", voicing.join(" "));
}

#[allow(clippy::too_many_arguments)]
fn emit_all(
    timeline: &Timeline<NoteEvent>,
    bpm: f64,
    swing_ratio: f64,
    strum_ms: f64,
    patch: SynthPatch,
    do_play: bool,
    wav_path: Option<PathBuf>,
    midi_path: Option<PathBuf>,
    musicxml_path: Option<PathBuf>,
    lilypond_path: Option<PathBuf>,
    track_name: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(mid_p) = midi_path {
        let bytes = encode_midi_bytes(
            timeline,
            &MidiOptions {
                bpm,
                swing_ratio,
                track_name: track_name.to_string(),
                ..Default::default()
            },
        )?;
        std::fs::write(&mid_p, bytes)?;
        println!("Wrote MIDI:     {}", mid_p.display());
    }
    if let Some(xml_p) = musicxml_path {
        let xml = encode_musicxml(timeline, track_name, Meter::COMMON, 0);
        std::fs::write(&xml_p, xml)?;
        println!("Wrote MusicXML: {}", xml_p.display());
    }
    if let Some(ly_p) = lilypond_path {
        let ly = encode_lilypond(timeline, track_name, Meter::COMMON, bpm.round() as u16);
        std::fs::write(&ly_p, ly)?;
        println!("Wrote LilyPond: {}", ly_p.display());
    }

    if do_play || wav_path.is_some() {
        let cfg = AuditionConfig {
            bpm,
            swing_ratio,
            strum_ms,
            patch,
            ..Default::default()
        };
        let buf = render_timeline(timeline, &cfg, &EqualTemperament::default());
        if let Some(wav_p) = wav_path {
            write_wav_file(&wav_p, &buf.samples, buf.sample_rate, 2)?;
            println!("Wrote WAV:      {} ({:.2}s)", wav_p.display(), buf.duration_seconds());
        }
        if do_play {
            play_buffer(&buf)?;
        }
    }
    Ok(())
}
