use std::path::PathBuf;

use amadeus_audio::{
    chord_to_timeline, play_buffer, progression_to_timeline, render_timeline, scale_to_timeline,
    AuditionConfig, SynthPatch,
};
use amadeus_core::{
    analyze_chord_in_key, analyze_notes_full, detect_cadence, detect_chords, find_key,
    neo_riemannian_shortest_path, voice_lead_progression, Chord, EqualTemperament, Fretboard, Key,
    Meter, Pitch, Rational, Scale, SymbolStyle, TimedEvent, Timeline, VoiceLeadConfig, Voicing,
    VoicingStyle,
};
use amadeus_io::{
    decode_midi_pitched, decode_musicxml, encode_lilypond, encode_midi_bytes, encode_musicxml,
    write_wav_file, MidiOptions, NoteEvent,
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
    /// Analyze any Standard MIDI (`.mid`) or MusicXML (`.musicxml`/`.xml`) score: key, chords, Roman numerals, Tonnetz & NCTs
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
            let (label, bpm, tl) = if ext == "xml" || ext == "musicxml" {
                let text = std::fs::read_to_string(&file)?;
                let dec = decode_musicxml(&text)?;
                (dec.title, dec.bpm, dec.timeline)
            } else {
                let bytes = std::fs::read(&file)?;
                let (bpm, tl) = decode_midi_pitched(&bytes)?;
                (file.display().to_string(), bpm, tl)
            };
            let pitch_tl = tl.map_values(|n| n.pitch);
            let (_, report) = analyze_notes_full(
                &pitch_tl,
                Rational::from_int(window_beats.clamp(1, 8)),
                None,
            );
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
