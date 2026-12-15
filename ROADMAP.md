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

## Phases 3–5 — `barry` Tandem Engine & Cross-Repo Verification
- [x] `barry-core` Harmonic & Melodic engines, Viterbi harmonizer, TasteCritic soloist, interactive Jam/Radio studio, `barry-plug` CLAP/VST3, `barry-py`, `barry-wasm` & `packages/barry-ts`
- [x] Cross-repo lockstep CI (`.github/workflows/ci.yml`) & end-to-end verification
