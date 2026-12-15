# Multi-Phase Build Tracker: `amadeus` & `barry`

> All foundational Phases 1–5 plus subsequent Wave 1 (Hierarchical ScoreTree DOM, Dual Classical/Jazz Dialects, Lockstep CI) and Wave 2 (Real-Time Rust/WASM `AudioWorklet`, `nih-plug` CLAP/VST3 DAW MIDI-FX, Engraved Species Counterpoint Studio) are complete.

## Phase 1 — `amadeus` Core + Immediate Auditioning (`amadeus-core`, `amadeus-io`, `amadeus-audio`, `amadeus-cli`)
- [x] Scaffold `amadeus` Cargo workspace and `barry` workspace
- [x] `amadeus-core`: `error.rs`, `pitch.rs` ($SL_2(\mathbb{Z})$ fifths-octave lattice + `Interval` algebra), `pcset.rs` (12-bit mask, all 224 Forte classes, `ToneRow`), `scales.rs`, `chords.rs`, `rhythm.rs` (`Rational`, `Meter`, `Timeline`), `tuning.rs` (12-TET, EDO, Pythagorean, 5-limit JI, Baroque well-temperaments, Scala `.scl`/`.kbm`)
- [x] `amadeus-core` tests: `proptest` algebraic group proofs, $SL_2(\mathbb{Z})$ bijection proofs, chord round-trip tests, adversarial hardening suite
- [x] `amadeus-io`: Pure-Rust MIDI & MPE MIDI (`midly`), MusicXML, Humdrum `**kern`, RomanText (`.rntxt`), LilyPond, and WAV (`hound`) codecs
- [x] `amadeus-audio`: Built-in zero-asset 7-patch studio synth, 4 drum grooves, room reverb, swing/strum/melody-boost/voice-mask renderer, native speaker playback (`rodio`/`cpal`), optional SoundFont2 (`rustysynth`)
- [x] `amadeus-cli`: `play`, `play-prog`, `voice-lead`, `scale`, `chord`, `detect`, `fret`, `find-key`, `analyze-prog`, `analyze-file`, `tonnetz`, `figured-bass`, `pc-set`, `tone-row`, `spell`
- [x] Verify `cargo test --workspace`, `wasm32-unknown-unknown` builds, and CLI audition/export output

## Phase 2 — `amadeus` Full Harmony, Voicing, Score DOM, AudioWorklet, DAW Plugin & Bindings
- [x] `amadeus-core`: `keys.rs` (multi-profile + Viterbi local key tracking), `harmony.rs` (Roman numerals, Classical/Jazz dialects, secondary dominants, `N6`/`+6`, cadences), `voicing.rs` (`close`, `drop2`, `drop3`, `drop24`, `spread`, m9 rubs, low-interval limits, Neo-Riemannian `P/L/R`), `counterpoint.rs` (Viterbi voice leading + 1st/2nd/4th species), `figured_bass.rs`, `spelling.rs` (`PS13s1`), `instrument.rs`
- [x] `amadeus-score`: Hierarchical `Score -> Part -> Measure -> Voice -> ScoreItem` DOM with exact barline ties
- [x] `amadeus-worklet`: Zero-allocation C-ABI Rust→WASM 16-voice real-time polyphonic microtonal `AudioWorklet` synthesizer
- [x] `amadeus-plug`: Native CLAP & VST3 MIDI-FX plugin (`nih-plug`) with channel-isolated refcounted harmonization and MPE
- [x] `amadeus-py`: PyO3 (`abi3-py311`) + Maturin + complete `.pyi` stubs
- [x] `amadeus-wasm` & `packages/amadeus-ts`: `wasm-bindgen` + TypeScript SDK + Web Audio / AudioWorklet demos (`index.html`, `lab.html`)

## Horizon 2 (`v0.2.0`) — Studio, DAW & Ecosystem Craft
- [x] Fux 3rd (4:1 quarters & *nota cambiata*) & 5th (Florid) Species Counterpoint (`amadeus-core`, `amadeus-wasm`, `amadeus-py`, `amadeus-cli`, `lab.html`)
- [x] Chew Spiral Array 3D Tonal Tension (`spiral_array.rs`: Center of Effect, Cloud Diameter, Cloud Momentum, Tensile Strain + live SVG chart in `lab.html`)
- [x] Chew & Wu `VoSA` Contig-Based Polyphonic Voice Separation (`voice_sep.rs` + live inspector in `lab.html`)
- [x] MIDI Tuning Standard (MTS) Bulk Tuning Dump / Single-Note Retune / MTS-ESP 128-note Hz tables (`mts.rs`, `.syx` download in `lab.html`, live plugin export in `amadeus-plug`) + OSC 1.0 binary encoder/decoder (`osc.rs`)
- [x] Lockstep `v0.2.0` release metadata across all crates/packages, `rayon` parallel `analyze_corpus_batch` in `amadeus-py`, and `scripts/bundle-plugins.sh` CLAP/VST3 packager

## Horizon 3 (`v0.3.0`) — Xenharmonic Theory & Native MIDI 2.0 UMP
- [x] Optional `crates/amadeus-xenharmonic` crate (`u128` `EdoSet` for `5..=128`-EDO, Erv Wilson MOS with bright-to-dark modes & 12/19/22/31/53-EDO presets, Wilson CPS Hexany/Eikosany with polytope edges, rank-2 Regular Temperaments with exact comma-vanishing checks)
- [x] Native MIDI 2.0 UMP & Clip File (`SMF2CLIP` / `.midi2`) engine (`crates/amadeus-io/src/midi2.rs`, Pitch 7.25 `~0.000003¢` + Attribute `0x03` Pitch 7.9 + 16-bit velocity)
- [x] Lockstep `v0.3.0` bump across all crates/packages, CLI (`xenharmonic`, `export-midi2`), Python, WASM/TS, `lab.html` Xenharmonic + `.midi2` Explorer, and 11-studio cross-repo navbar linking `geometry.html`

## Horizon 4 (`v0.4.0`, Wave 4A & 4B) — 6-Bus Real-Time AudioWorklet v2 Band Engine
- [x] Wave 4A: Upgraded `crates/amadeus-worklet` to **32 polyphonic voices** across **6 instrument buses** (Rhodes EP, Grand Piano, Plucked Upright Bass, Brush & Ride Jazz Drums, Warm Hollowbody Guitar, 5-Horn Brass/Reed Dual-Formant) with a 512-slot sample-accurate scheduled event queue (`schedule_bus_note_hz`, `clear_schedule`), per-bus mixer (`set_bus_mix`), live VU metering (`bus_peak`), `< 64 KB` binary size, and `0` WASM host imports
- [x] Wave 4B: Upgraded `amadeus-worklet-processor.js` for v2 6-bus commands + throttled `busPeaks` telemetry, added the 6-Bus Ensemble Audition Strip to `demo/lab.html`, and completed lockstep `v0.4.0` release bump across all 10 crates + Python + TypeScript packages

## Phases 3–5 — `barry` Tandem Engine & Cross-Repo Verification
- [x] `barry-core` Harmonic & Melodic engines, Viterbi harmonizer, TasteCritic soloist, interactive Jam/Radio studio, `barry-plug` CLAP/VST3, `barry-py`, `barry-wasm` & `packages/barry-ts`
- [x] Cross-repo lockstep CI (`.github/workflows/ci.yml`) & end-to-end verification

## Horizon 4 (`v0.4.0`–`v0.5.0`) — The Living Instrument, Visual DAW Plugins & Structural Musicology
> Full cross-repo wave plan: [`../barry/docs/roadmap-horizons-4-5.md`](../barry/docs/roadmap-horizons-4-5.md)

- [x] **Wave 4A (`v0.4.0`)**: 6-bus multi-timbral real-time ensemble `amadeus-worklet` v2 (`<64 KB`, `0` imports: Rhodes, Piano, Waveguide Upright Bass, Brush/Ride Jazz Drums, Hollowbody Guitar, Brass/Reed Formant) + sub-10ms beat-lookahead streaming scheduler
- [x] **Wave 4B (`v0.4.0`)**: Polyphonic MIDI + CQT Chromagram Voicing X-Ray Coach, independent LH/RH two-handed solo/trio piano & two-feel/pedal bass, and multi-chorus `MotifMemory` thematic development in `barry`
- [x] **Wave 4C (`v0.5.0`)**: Hierarchical GTTM Time-Span / Prolongational & Schenkerian structural reduction (`amadeus-core::reduction`) + `amadeus-score` v2 (`Score::unroll_repeats`, voltas, D.C./D.S. al Coda, tuplets, slurs/hairpins, lyrics, chord symbols) + zero-dep `.abc` & `.mei` 5.0 codecs
- [x] **Wave 4D (`v0.5.0`)**: Native `nih_plug::editor::Editor` lock-free GUI (`amadeus-plug`: Tonnetz + Chew 3D Spiral Array + RGBA/SVG renderer), live runtime `dlopen` ODDSound `MTS-ESP` IPC Master broadcaster (`mts_master.rs`), and cross-platform macOS/Linux/Windows plugin CI (`.github/workflows/plugins.yml`)

## Horizon 5 (`v0.6.0` → `v1.0.0` GA) — Agentic MCP, Constrained Neural Sidecars, Collaborative Jam & `1.0`
- [x] **Wave 5A (`v0.7.0`)**: `amadeus-mcp` & `barry-mcp` Model Context Protocol (`2024-11-05`) JSON-RPC 2.0 `stdio` + WASM servers exposing 20 deterministic music-theory tools (`10` in `amadeus-mcp`, `10` in `barry-mcp`) for zero-hallucination AI verification, arrangement & engraving
- [x] **Wave 5B (`v0.7.0`)**: Optional out-of-core `amadeus-ml` (Hann-windowed CQT + Klapuri iterative overtone peeling + hysteresis note tracker + pluggable `ExternalSidecarFrameSpec` → `PS13s1` → `VoSA` → `Score`/MusicXML/ABC) & `barry-ml` constrained sidecars gated by deterministic symbolic guards (ADR-010)
- [x] **Wave 5C (`v1.0.0`)**: Peer-to-peer WebRTC symbolic MIDI 2.0 UMP Jam Room (`jam.html` — 12th studio, cross-linked across all 12 studios) backed by `< 64 B` `amadeus-io::jam_packet` wire codec (MIDI 2.0 Pitch 7.25 + NTP clock-offset sync) and synthesized locally via `amadeus_worklet.wasm`
- [x] **Wave 5D (`v1.0.0`)**: Four-Century 32-work empirical corpus harness (`crates/amadeus-corpus`: `8` works × `4` eras + external `.krn`/`.rntxt`/`.abc`/`.mei`/`.musicxml` batch ingestion) & interactive *Theory of Theories* monograph
- [x] **Wave 5E (`v1.0.0` GA)**: Adversarial `proptest` parser fuzzing gates across every binary & text decoder (`crates/amadeus-io/tests/fuzz_parsers.rs` & `crates/amadeus-core/tests/fuzz_theory.rs`), desktop Tauri v2 companion scaffold, and lockstep **`v1.0.0` GA** across all 13 `amadeus` crates, Python, and npm packages
