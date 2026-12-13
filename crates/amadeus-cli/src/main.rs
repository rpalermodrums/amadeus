use std::path::PathBuf;

use amadeus_audio::{
    chord_to_timeline, play_buffer, progression_to_timeline, render_timeline, scale_to_timeline,
    AuditionConfig, SynthPatch,
};
use amadeus_core::{detect_chords, Chord, EqualTemperament, Pitch, Rational, Scale, SymbolStyle};
use amadeus_io::{encode_midi_bytes, write_wav_file, MidiOptions};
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

#[derive(Debug, Parser)]
#[command(name = "amadeus", about = "Algebraic music theory CLI with instant audio auditioning")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Inspect (and optionally play) a chord symbol, e.g. `amadeus chord "Cmaj9#11" --play`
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
        #[arg(long, default_value_t = 120.0)]
        bpm: f64,
        #[arg(long, default_value_t = 22.0)]
        strum: f64,
        #[arg(long, value_enum, default_value_t = PatchArg::Rhodes)]
        patch: PatchArg,
    },
    /// Immediately play a chord symbol on speakers (shortcut for `chord --play`)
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
    /// Play a chord progression, e.g. `amadeus play-prog Dm9 G13b9 Cmaj9 A7alt`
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
        no_audio: bool,
        #[arg(long, value_enum, default_value_t = PatchArg::Rhodes)]
        patch: PatchArg,
    },
    /// Inspect and optionally play a scale, e.g. `amadeus scale "C lydian_dominant" --play`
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
        no_audio: bool,
        #[arg(long, value_enum, default_value_t = PatchArg::Rhodes)]
        patch: PatchArg,
    },
    /// Detect candidate chord symbols from spelled pitches, e.g. `amadeus detect C3 E3 G3 B3 D4 F#4`
    Detect {
        #[arg(required = true)]
        pitches: Vec<String>,
        #[arg(long)]
        rootless: bool,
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
            bpm,
            strum,
            patch,
        } => {
            let chord: Chord = symbol.parse()?;
            print_chord(&chord, octave);
            if play || wav.is_some() || midi.is_some() {
                let tl = chord_to_timeline(&chord, octave, Rational::from_int(2));
                emit_audition(&tl, bpm, 0.5, strum, patch.into(), play, wav, midi, &chord.to_string())?;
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
            emit_audition(&tl, bpm, 0.5, strum, patch.into(), !no_audio, wav, midi, &chord.to_string())?;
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
            no_audio,
            patch,
        } => {
            let mut chords = Vec::with_capacity(symbols.len());
            for sym in &symbols {
                chords.push(sym.parse::<Chord>()?);
            }
            let summary: Vec<String> = chords.iter().map(|c| c.format(SymbolStyle::Unicode)).collect();
            println!("Progression: {}", summary.join("  |  "));
            let tl = progression_to_timeline(&chords, octave, Rational::from_int(beats.max(1)));
            emit_audition(&tl, bpm, swing, strum, patch.into(), !no_audio, wav, midi, "progression")?;
        }
        Command::Scale {
            spec,
            octave,
            play,
            bpm,
            swing,
            wav,
            midi,
            no_audio,
            patch,
        } => {
            let scale = Scale::parse(&spec)?;
            let pcs: Vec<String> = scale.pitch_classes().iter().map(|p| p.to_string()).collect();
            let ivs: Vec<String> = scale.spec.intervals.iter().map(|i| i.to_string()).collect();
            println!("Scale:     {scale}");
            println!("Notes:     {}", pcs.join(" "));
            println!("Intervals: {}", ivs.join(" "));
            println!("PCSet:     {}", scale.pcset());
            if play || wav.is_some() || midi.is_some() {
                let tl = scale_to_timeline(&scale, octave, true);
                emit_audition(&tl, bpm, swing, 0.0, patch.into(), play && !no_audio, wav, midi, &scale.to_string())?;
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
    }
    Ok(())
}

fn print_chord(chord: &Chord, octave: i16) {
    let pcs: Vec<String> = chord.pitch_classes().iter().map(|p| p.to_string()).collect();
    let ivs: Vec<String> = chord.intervals().iter().map(|i| i.to_string()).collect();
    let guides: Vec<String> = chord.guide_tones().iter().map(|p| p.to_string()).collect();
    let tensions: Vec<String> = chord.tensions().iter().map(|p| p.to_string()).collect();
    let voicing: Vec<String> = chord.default_voicing(octave).iter().map(|p| p.to_string()).collect();
    println!("Chord:    {}  ({})", chord.format(SymbolStyle::Ascii), chord.format(SymbolStyle::Unicode));
    println!("Notes:    {}", pcs.join(" "));
    println!("Intervals:{}", format!(" {}", ivs.join(" ")));
    println!("Guides:   {}", guides.join(" "));
    if !tensions.is_empty() {
        println!("Tensions: {}", tensions.join(" "));
    }
    println!("Voicing:  {}", voicing.join(" "));
}

#[allow(clippy::too_many_arguments)]
fn emit_audition(
    timeline: &amadeus_core::Timeline<amadeus_io::NoteEvent>,
    bpm: f64,
    swing_ratio: f64,
    strum_ms: f64,
    patch: SynthPatch,
    do_play: bool,
    wav_path: Option<PathBuf>,
    midi_path: Option<PathBuf>,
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
        println!("Wrote MIDI: {}", mid_p.display());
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
            println!("Wrote WAV:  {} ({:.2}s)", wav_p.display(), buf.duration_seconds());
        }
        if do_play {
            play_buffer(&buf)?;
        }
    }
    Ok(())
}
