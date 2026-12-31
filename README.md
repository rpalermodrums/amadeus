# `amadeus`

**`amadeus`** is a pure-Rust algebraic music theory engine with first-class **Python**, **TypeScript / WebAssembly**, **CLI**, **AudioWorklet**, and **DAW plugin (CLAP / VST3)** targets — complete with notation I/O and zero-asset instant audio auditioning.

Named after **Wolfgang Amadeus Mozart**, `amadeus` models pitch, harmony, voice leading, counterpoint, microtonal tuning, and score structure with exact mathematics — zero floating-point drift in rhythm, zero enharmonic confusion between `F♯` and `G♭`, and zero external audio assets required to hear every idea immediately.

> Looking for Barry Harris 6th-diminished jazz harmony, bebop melody synthesis, and interactive improvisation? See sister project **[`barry`](../barry)**, built directly on top of `amadeus`.

---

## Key Capabilities

- **Enharmonic-Exact Pitch & Rhythm Algebra (`amadeus-core`)**
  - $SL_2(\mathbb{Z})$ `(fifths, octaves)` spelled pitch lattice and abelian interval group (`C♯4 ≠ D♭4`, exact `respell`, exact `Rational` beats via `i128`-widened arithmetic).
  - **Contextual MIDI Pitch Spelling (`PS13s1`)**: O(N) sliding-window tonal center tracking + neighbor cleanup (`spell_midi_notes`).
  - **Complete Pitch-Class Set Theory & 12-Tone Serialism**: All **224 Forte set classes** (4,096 12-bit masks), prime/normal form, interval-class vector, Z-mates, K/Kh complexes, and 12×12 `ToneRow` matrices with hexachordal combinatoriality and all-interval detection.
  - **Harmony, Dual Dialects & Key Finding**: Recursive-descent chord parser/detector, Roman numeral analysis with explicit `Dialect::Classical` vs `Dialect::Jazz` semantics (`N6`, `It+6`/`Fr+6`/`Ger+6`, cadential `6/4`, secondary dominants), multi-profile key finding (Krumhansl-Kessler, Temperley-Kostka-Payne, Bellman-Budge), and Viterbi local modulation tracking.
  - **Voice Leading, Counterpoint & Figured Bass**: Viterbi DP voice leading (`Close`, `Drop2`, `Drop3`, `Rootless`, `Shell`, `Quartal`, `SATB`), Neo-Riemannian Tonnetz (`P`/`L`/`R` shortest paths), complete **Fux 1st–5th (Florid) species counterpoint** (passing/neighbor tones, *nota cambiata*, tied/ornamented suspensions), Baroque **figured bass** SATB realization, and ergonomic guitar/bass/ukulele fretboard solver.
  - **Chew Spiral Array 3D Tonal Tension, `VoSA` & GTTM/Schenkerian Structural Reduction**: Exact Chew (2000/2014) 3D pitch/chord/key helix coordinates (`Point3D`, Center of Effect, Cloud Diameter, Cloud Momentum, Tensile Strain), Chew & Wu contig-based polyphonic voice separation (`Soprano`/`Alto`/`Tenor`/`Bass`), and deterministic **GTTM Time-Span/Prolongational & Schenkerian Structural Reduction** (`reduction.rs`: *Urlinie* `^5..^1`/`^3..^1`, *Bassbrechung* `I–V–I`, continuous `reduce_at_threshold` depth zoom).
  - **Historical, Microtonal & Xenharmonic Tuning (`amadeus-core`, `amadeus-xenharmonic`)**: 12-TET, arbitrary EDO (`19-EDO`, `31-EDO`), Pythagorean, 5-Limit Just Intonation, quarter-comma meantone, Baroque well-temperaments (**Werckmeister III, Vallotti, Kirnberger III**), **Scala `.scl` + `.kbm`**, plus optional **`amadeus-xenharmonic`** (`u128` `EdoSet` for `5..=128`-EDO, Erv Wilson **MOS** scales, **Wilson CPS** Hexany/Eikosany, and rank-2 **Regular Temperaments** with exact comma-vanishing proofs).
- **Hierarchical Score DOM v2 & Multi-Format Notation / Telemetry I/O (`amadeus-score`, `amadeus-io`)**
  - Lossless `Score -> Part -> Measure -> Voice -> ScoreItem` tree with exact barline tie splitting (`Start`/`Continue`/`Stop`), `Score::unroll_repeats()` (voltas, `RepeatStart`/`RepeatEnd`, `D.C.`/`D.S.`/`Segno`/`ToCoda`/`Coda`/`Fine`), tuplets, slurs, hairpins, lyrics, chord symbols, dynamics, and articulations.
  - Pure-Rust codecs for **Standard MIDI** (including **MPE microtonal MIDI** and `PS13s1`-spelled decoding), **Native MIDI 2.0 UMP & Clip Files (`SMF2CLIP` / `.midi2`, Pitch 7.25 `~0.000003¢`)**, **MIDI Tuning Standard (MTS)** Bulk Tuning Dump (`.syx`) / Single-Note Retune / MTS-ESP 128-note Hz tables, **OSC 1.0** binary packets, **MusicXML 4.0**, **ABC Notation 2.1 (`.abc`)**, **MEI 5.0 XML (`.mei`)**, **Humdrum `**kern`**, **RomanText (`.rntxt`)**, **LilyPond (`.ly`)**, and **WAV (`.wav`)**.
- **Zero-Asset Audio, Real-Time WebAudio & DAW Plugin (`amadeus-audio`, `amadeus-worklet`, `amadeus-plug`)**
  - **Diamond saw pluck & glass chime** (`amadeus-audio::hyperpop`): band-limited `1/k` unison sawtooth chords (partials strictly below `min(15.5 kHz, Nyquist)`) shaped by a two-stage **non-resonant** 6th-order low-pass trajectory `fc(t) = fc_pillow + (fc_body - fc_pillow)·e^(-t/τ_body) + (fc_snap - fc_body)·e^(-t/τ_snap)` (default `11.8 kHz → ~1 kHz → 370 Hz`), a mono-focused chest voice under a wide 5-voice upper unison with a 5 ms micro-strum, and an FM `3.002:1` glass-chime cadence voice. CLI: `amadeus diamond-pluck Dm7 G7 Cmaj7 --wav out.wav --report`.
  - **Soundstage clarity analyzer** (`amadeus-audio::clarity`): deterministic mono-PA phase correlation (overall and `< 200 Hz`, flagged below `+0.35`), `220–450 Hz` low-mid mud ratio, `950–3200 Hz` vocal-pocket masking against an optional lead-vocal stem or time mask, and `> 6.5 kHz` Side/Mid air width. CLI: `amadeus soundstage-clarity mix.wav --vocal-stem vocal.wav`. These are signal measurements, not a listening verdict.
  - **7 zero-asset studio patches** (Rhodes EP, Warm Grand Piano, Upright Bass, Tenor Sax, Muted Trumpet, Jazz Guitar, Vibraphone), 4 acoustic drum grooves (`Swing`, `Bossa`, `BoomBap`, `BalladBrushes`), stereo room reverb, plus optional SoundFont2 (`.sf2`) rendering via `rustysynth`.
  - **Zero-allocation C-ABI Rust→WASM 6-Bus `AudioWorklet` v2** (`amadeus-worklet`, `< 64 KB`, `0` host imports): 32-voice polyphonic real-time jazz ensemble synthesizer (**Rhodes EP, Grand Piano, Plucked Upright Bass, Brush & Ride Jazz Drums, Hollowbody Guitar, 5-Horn Brass/Reed Dual-Formant**), 512-slot sample-accurate scheduled event queue, per-bus gain/pan/mute mixer, and live VU peak metering in any browser without COOP/COEP headers.
  - **Native CLAP & VST3 MIDI-FX Plugin** (`amadeus-plug`) via `nih-plug` with lock-free native `Editor` GUI (Neo-Riemannian Tonnetz + Chew 3D Spiral Array tensile strain RGBA/SVG renderer), live runtime `dlopen` ODDSound **`MTS-ESP` Master IPC** broadcaster (safe `Standby` fallback when `libMTS` is absent), Voice-Led Triads, Rootless Jazz, Neo-Riemannian `P`/`L`/`R`, Microtonal MPE, `scripts/bundle-plugins.sh`, and cross-platform CI (`.github/workflows/plugins.yml`).
- **Agentic Model Context Protocol & Out-of-Core Audio-to-Score Sidecar (`amadeus-mcp`, `amadeus-ml`)**
  - **Spec-Compliant MCP JSON-RPC 2.0 Server** (`amadeus-mcp`, `protocolVersion: "2024-11-05"`, `#![forbid(unsafe_code)]`, `stdio` binary + WASM): exposes **12 deterministic zero-hallucination tools** (the ten theory tools below plus `amadeus_synthesize_diamond_pluck` and `amadeus_analyze_soundstage_clarity`) (`amadeus_verify_counterpoint`, `amadeus_realize_figured_bass`, `amadeus_spell_and_separate_midi`, `amadeus_analyze_spiral_and_tonnetz`, `amadeus_reduce_gttm_hierarchy`, `amadeus_xenharmonic_explore`, `amadeus_analyze_pcset_and_row`, `amadeus_convert_notation`, `amadeus_export_midi2_and_mts`, `amadeus_parse_roman_dialect`), 3 built-in theory resources, and 3 prompts.
  - **Optional Out-of-Core Polyphonic Audio-to-Score Sidecar** (`amadeus-ml`, `#![forbid(unsafe_code)]`, ADR-010 weight-free `amadeus-core` guarantee): Hann-windowed log-frequency CQT + Klapuri iterative `2nd..6th` overtone peeling + hysteresis note tracker (plus pluggable `TranscriptionBackend` / `ExternalSidecarFrameSpec` JSON schema for ONNX/Candle/WebGPU posteriors) feeding directly into `PS13s1` spelling → `VoSA` voice separation → `Score` + MusicXML 4.0 + ABC 2.1.
- **Collaborative Jam Wire Codec, Four-Century Corpus & Adversarial Fuzzing (`amadeus-io`, `amadeus-corpus`, `v1.0.0` GA)**
  - **Symbolic WebRTC Jam Wire Packet Codec** (`amadeus-io::jam_packet`): `< 64 B` binary + JSON frames (`ClockPing`/`ClockPong` with NTP RTT & `estimate_clock_offset_ms`, `NoteUmp` MIDI 2.0 Pitch 7.25 + 6-bus routing, `ChordSync`, `TurnSpotlight`, `PeerHello`) for sub-2 KB/s peer-to-peer jamming.
  - **Four-Century Multi-Era Corpus Harness** (`amadeus-corpus`, `#![forbid(unsafe_code)]`): built-in **32-Work Clean-Room / Public-Domain Corpus** (`8` works × `4` eras: *Renaissance/Baroque*, *Classical/Romantic*, *Swing/Bebop*, *Post-Bop/Modal*) plus directory/text batch ingestion computing modulation counts, Neo-Riemannian PLR cost, Chew 3D Spiral Array tension, and GTTM 50%-Middleground reduction ratios.
  - **Adversarial `proptest` Parser Fuzzing Gate**: zero-panic randomized fuzz campaigns across every binary & text decoder in `amadeus-io` and `amadeus-core` (`v1.0.0` GA lockstep across all **13** crates).

---

## Architecture

```mermaid
flowchart LR
    Core["amadeus-core\n(Pure Rust, #![forbid(unsafe_code)])"]
    Xen["amadeus-xenharmonic\n(5..=128-EDO, MOS, Wilson CPS, Regular Temp.)"]
    Score["amadeus-score\n(ScoreTree DOM v2 & Repeat Unroller)"]
    IO["amadeus-io\n(MIDI/MPE, .midi2 UMP, MTS .syx, OSC, MusicXML, .abc, .mei, **kern, .rntxt, .ly, WAV, jam_packet)"]
    Audio["amadeus-audio\n(7-patch Synth, Drums, Reverb, SF2)"]
    ML["amadeus-ml\n(CQT + Overtone Peeling Audio-to-Score Sidecar)"]
    Corpus["amadeus-corpus\n(32-Work Four-Century Empirical Harness)"]
    MCP["amadeus-mcp\n(12-Tool MCP JSON-RPC 2.0 Server)"]
    CLI["amadeus-cli\n(26-Subcommand Terminal Tool)"]
    Wasm["amadeus-wasm\n+ packages/amadeus-ts"]
    Py["amadeus-py\n(PyO3 + .pyi stubs)"]
    Worklet["amadeus-worklet\n(6-Bus 32-Voice WASM Synth)"]
    Plug["amadeus-plug\n(CLAP + VST3 MIDI-FX, Editor GUI, MTS-ESP)"]

    Core --> Xen
    Core --> Score
    Core --> IO
    Score --> IO
    Core --> Audio
    IO --> Audio
    Core --> ML
    Score --> ML
    IO --> ML
    Core --> Corpus
    IO --> Corpus
    Core --> MCP
    Xen --> MCP
    IO --> MCP
    Audio --> CLI
    Xen --> CLI
    ML --> CLI
    Corpus --> CLI
    MCP --> CLI
    Audio --> Wasm
    Xen --> Wasm
    ML --> Wasm
    Corpus --> Wasm
    MCP --> Wasm
    Audio --> Py
    Xen --> Py
    ML --> Py
    Corpus --> Py
    MCP --> Py
    Core --> Plug
    IO --> Plug
    Worklet -. "6-Bus AudioWorklet Processor" .-> Wasm
```

## Workspace Map

| Crate / Package | Purpose | Safety / Target |
| :--- | :--- | :--- |
| [`crates/amadeus-core`](crates/amadeus-core) | Pure algebraic music theory (pitches, intervals, chords, scales, keys, harmony, counterpoint, figured bass, PCSet/Forte, PS13s1, Spiral Array, VoSA, GTTM/Schenker `reduction`, tunings, fretboard) | `#![forbid(unsafe_code)]`, native + `wasm32` |
| [`crates/amadeus-xenharmonic`](crates/amadeus-xenharmonic) | Optional xenharmonic theory (`u128` `5..=128`-EDO `EdoSet`, Erv Wilson MOS & CPS Hexany/Eikosany, rank-2 Regular Temperaments) | `#![forbid(unsafe_code)]`, native + `wasm32` |
| [`crates/amadeus-score`](crates/amadeus-score) | Hierarchical `ScoreTree` DOM v2 (`Score -> Part -> Measure -> Voice -> ScoreItem`) with exact tie chains & `unroll_repeats()` | `#![forbid(unsafe_code)]`, native + `wasm32` |
| [`crates/amadeus-io`](crates/amadeus-io) | Standard & MPE MIDI, **MIDI 2.0 UMP (`SMF2CLIP` / `.midi2`)**, MTS `.syx`, OSC 1.0, MusicXML 4.0, ABC 2.1 (`.abc`), MEI 5.0 (`.mei`), Humdrum `**kern`, RomanText (`.rntxt`), LilyPond, WAV, and `<64 B` WebRTC `jam_packet` codecs | `#![forbid(unsafe_code)]`, native + `wasm32` |
| [`crates/amadeus-audio`](crates/amadeus-audio) | Zero-asset 7-patch studio synthesizer, multi-groove drums, room reverb, optional SF2 (`rustysynth`), native `cpal`/`rodio` playback | Native + `wasm32` (`--no-default-features`) |
| [`crates/amadeus-cli`](crates/amadeus-cli) | 26-subcommand terminal CLI for instant playback, voice leading, Tonnetz, 1st–5th counterpoint, figured bass, PCSet/ToneRow, PS13s1, Spiral Array, VoSA, xenharmonic/MIDI 2.0/MTS export, GTTM `reduce`, `.abc`/`.mei` `convert`, WAV transcription, `mcp-call`, and `corpus-summary` | Native binary |
| [`crates/amadeus-wasm`](crates/amadeus-wasm) | `wasm-bindgen` bindings exposing core theory, score DOM, notation I/O, and audio PCM rendering to browsers & JS runtimes | `wasm32-unknown-unknown` |
| [`crates/amadeus-worklet`](crates/amadeus-worklet) | Ultra-lightweight (`~50 KB`, `0` imports) zero-allocation C-ABI Rust→WASM 32-voice **6-bus** jazz band `AudioWorklet` synth with 512-slot sample-accurate scheduler & VU peaks | `wasm32-unknown-unknown` + native tests |
| [`crates/amadeus-plug`](crates/amadeus-plug) | Native **CLAP & VST3** MIDI-FX plugin (`nih-plug`) with lock-free `Editor` GUI, live `MTS-ESP` Master IPC, Tonnetz `P`/`L`/`R`, and MPE | Native DAW plugin (`cdylib`) |
| [`crates/amadeus-mcp`](crates/amadeus-mcp) | Model Context Protocol (`2024-11-05`) JSON-RPC 2.0 server (`stdio` + WASM) exposing 12 deterministic tools, resources & prompts | `#![forbid(unsafe_code)]`, native + `wasm32` |
| [`crates/amadeus-ml`](crates/amadeus-ml) | Optional out-of-core polyphonic PCM/WAV audio-to-score transcriber (CQT + Klapuri overtone peeling + `ExternalSidecarFrameSpec` → `PS13s1` → `VoSA` → MusicXML/ABC) | `#![forbid(unsafe_code)]`, native + `wasm32` |
| [`crates/amadeus-corpus`](crates/amadeus-corpus) | Four-Century 32-work empirical musicology corpus harness (`8` × `4` eras) + external `.krn`/`.rntxt`/`.abc`/`.mei`/`.musicxml` batch analysis | `#![forbid(unsafe_code)]`, native + `wasm32` |
| [`crates/amadeus-py`](crates/amadeus-py) & [`python/amadeus`](python/amadeus) | Python bindings (`PyO3` + `abi3-py311`) with complete `.pyi` type stubs built via `maturin` | Python 3.11+ |
| [`packages/amadeus-ts`](packages/amadeus-ts) | TypeScript SDK, Web Audio player, `AudioWorklet` processor, and interactive browser studios (`demo/index.html`, `demo/lab.html`) | Browser / Node / TypeScript |

---

## Quickstart

### Rust

```rust
use amadeus_core::{
    analyze_chord_in_key, voice_lead_progression, Chord, Key, VoiceLeadConfig, VoicingStyle,
};

let key: Key = "C major".parse()?;
let chords: Vec<Chord> = ["Dm7", "G7", "Cmaj7"]
    .iter()
    .map(|s| s.parse().unwrap())
    .collect();

let analysis = analyze_chord_in_key(&chords[1], &key);
assert_eq!(analysis.roman, "V7");

let voiced = voice_lead_progression(
    &chords,
    &VoiceLeadConfig {
        style: VoicingStyle::Rootless,
        ..VoiceLeadConfig::default()
    },
)?;
println!("Voice-led ii–V–I (L1={}): {:?}", voiced.total_l1_semitones, voiced.voicings);
```

### CLI

```bash
# Play and voice-lead a ii-V-I with Bill Evans rootless voicings (exporting MusicXML)
cargo run -p amadeus-cli -- voice-lead --style rootless Dm7 G7 Cmaj7 --play --musicxml iivi.musicxml

# Shortest Neo-Riemannian Tonnetz path (Coltrane / Hexatonic pole)
cargo run -p amadeus-cli -- tonnetz C Ab

# Realize a Baroque figured bass line into 4-part SATB with zero parallels
cargo run -p amadeus-cli -- figured-bass --key "C major" "C3: F3:6 G3:64 G3:53 C3:" --play

# Inspect pitch-class set (all 224 Forte classes) or 12-tone serial matrix
cargo run -p amadeus-cli -- pc-set 0 1 4 8
cargo run -p amadeus-cli -- tone-row 10 5 0 11 9 6 1 3 7 8 2 4

# Solve Fux 5th (Florid) species counterpoint above a cantus firmus
cargo run -p amadeus-cli -- counterpoint --key "D dorian" --species fifth D4 F4 E4 D4 G4 F4 A4 G4 F4 E4 D4

# Compute Chew Spiral Array 3D tonal tension across a chord progression
cargo run -p amadeus-cli -- spiral-tension --key "C major" Cmaj7 Dm7 G7 F#7 Cmaj7

# Export a 408-byte MTS Bulk Tuning Dump (.syx) for 5-Limit Just Intonation
cargo run -p amadeus-cli -- export-mts --tuning ji5 --tonic C4 --out ji5.syx

# Analyze any MIDI, MusicXML, Humdrum **kern, or RomanText file (or separate voices via VoSA)
cargo run -p amadeus-cli -- analyze-file path/to/chorale.krn
cargo run -p amadeus-cli -- separate-voices path/to/chorale.krn --max-voices 4
```

### Python (`PyO3` / `maturin`, `amadeus-music` `v1.0.0` with Rayon Parallel Corpus Batch)

```bash
maturin develop --manifest-path crates/amadeus-py/Cargo.toml --release
```

```python
import amadeus

print(amadeus.voice_lead(["Dm7", "G7", "Cmaj7"], style="rootless"))
print(amadeus.neo_riemannian_path("C", "Ab"))
print(amadeus.spell_midi_notes([61, 64, 68, 72]))   # ['C#4', 'E4', 'G#4', 'B#4']
print(amadeus.analyze_pcset([0, 4, 7]))              # Forte '3-11'
print(amadeus.analyze_spiral_tension_chords(["Cmaj7", "Dm7", "G7", "F#7", "Cmaj7"], "C major"))
print(amadeus.analyze_corpus_batch([("chords", "Cmaj7 Dm7 G7 Cmaj7"), ("chords", "Am Dm7 E7 Am")]))
```

### TypeScript / WebAssembly & Interactive Demos

```bash
# Build main theory/audio WASM bundle
wasm-pack build crates/amadeus-wasm --target web --out-dir ../../packages/amadeus-ts/pkg

# Build real-time AudioWorklet WASM synthesizer
cargo build --manifest-path crates/amadeus-worklet/Cargo.toml --target wasm32-unknown-unknown --release
cp crates/amadeus-worklet/target/wasm32-unknown-unknown/release/amadeus_worklet.wasm packages/amadeus-ts/pkg/amadeus_worklet.wasm
```

Serve the repository over HTTP (e.g. `python3 -m http.server 8089`) and open:
- **[`packages/amadeus-ts/demo/index.html`](packages/amadeus-ts/demo/index.html)** — Interactive Chord, Voice-Leading, Fretboard & Score Explorer
- **[`packages/amadeus-ts/demo/lab.html`](packages/amadeus-ts/demo/lab.html)** — Tonnetz Composer, Species Counterpoint Engraver (Fux 1st–5th Florid species), 6-Bus Ensemble `AudioWorklet` v2 Strip, Chew 3D Spiral Array & `VoSA` Voice Separator, Xenharmonic MOS/CPS + `.midi2`/`.syx` Tuning Bench, SoundFont2 (`.sf2`) Auditioner, GTTM/Schenker Structural Reduction, ABC/MEI + Repeat Unroller, `amadeus-plug` GUI & `MTS-ESP` Preview, `amadeus-mcp` Tool Explorer, Polyphonic `.wav` Transcriber, and Forte Set-Class Explorer

### DAW Plugin (CLAP & VST3)

```bash
./scripts/bundle-plugins.sh
cargo test --manifest-path crates/amadeus-plug/Cargo.toml
```

---

## Development & Verification

```bash
# Run all workspace tests + AudioWorklet + DAW plugin tests
cargo test --workspace
cargo test --manifest-path crates/amadeus-worklet/Cargo.toml
cargo test --manifest-path crates/amadeus-plug/Cargo.toml

# Zero-warning lint & rustdoc checks across all targets
RUSTFLAGS="-D warnings" cargo clippy --workspace --all-targets
RUSTFLAGS="-D warnings" cargo clippy --manifest-path crates/amadeus-worklet/Cargo.toml --all-targets
RUSTFLAGS="-D warnings" cargo clippy --manifest-path crates/amadeus-plug/Cargo.toml --all-targets
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
```

## License

Dual-licensed under **MIT OR Apache-2.0**.
