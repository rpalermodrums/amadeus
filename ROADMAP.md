# Multi-Phase Build Tracker: `amadeus` & `barry`

## Phase 1 — `amadeus` Core + Immediate Auditioning (`amadeus-core`, `amadeus-io`, `amadeus-audio`, `amadeus-cli`)
- [x] Scaffold `amadeus` Cargo workspace (`/Users/ryanpalermo/projects/experiments/amadeus`) and `barry` workspace (`/Users/ryanpalermo/projects/experiments/barry`)
- [x] `amadeus-core`: `error.rs`, `pitch.rs` ($SL_2(\mathbb{Z})$ fifths-octave lattice + `Interval` algebra), `pcset.rs` (12-bit mask, prime form, interval vector, symmetries), `scales.rs` (27 built-in scales + modal rotation + detector), `chords.rs` (recursive-descent parser + formatter + detector), `rhythm.rs` (`Rational`, `Meter`, `Timeline`), `tuning.rs` (12-TET, EDO, Pythagorean, 5-limit JI)
- [x] `amadeus-core` tests: `proptest` algebraic group proofs, $SL_2(\mathbb{Z})$ bijection proofs, chord round-trip tests
- [x] `amadeus-io`: Pure-Rust MIDI (`.mid` via `midly`) & WAV (`.wav` via `hound`) codecs
- [x] `amadeus-audio`: Built-in zero-asset polyphonic Rhodes/Warm Piano synth, swing/strum/melody-boost/voice-mask renderer, native speaker playback (`rodio`/`cpal`)
- [x] `amadeus-cli`: `play`, `play-prog`, `scale`, `chord`, `detect` with immediate speaker playback + `--wav`/`--midi` export
- [x] Verify `cargo test --workspace` and `wasm32-unknown-unknown` builds

## Phase 2 — `amadeus` Full Harmony, Voicing, Notation & Python/WASM/TS Bindings
- [x] `amadeus-core`: `keys.rs`, `harmony.rs` (Roman numerals, secondary dominants, tritone subs, cadences), `voicing.rs` (`close`, `drop2`, `drop3`, `drop24`, `spread`, m9 rubs, low-interval limits, $L_1$/$L_2$/contrary voice-leading, Neo-Riemannian `P/L/R/N/S/H`)
- [x] `amadeus-io`: MusicXML 4.0 & LilyPond emitters + optional `rustysynth` SF2 backend in `amadeus-audio` (verified zero warnings)
- [x] `amadeus-py`: PyO3 (`abi3-py311`) + `pyproject.toml` + `.pyi` stubs (verified clean compilation)
- [x] `amadeus-wasm` & `packages/amadeus-ts`: `wasm-bindgen` + TypeScript SDK + Web Audio player (verified `wasm32-unknown-unknown` zero warnings)

## Phase 3 — `barry` Tandem Core v1 (Harmonic + Melodic) + CLI Auditioning
- [x] `barry-core` Harmonic: `genesis.rs` (2 whole-tone, 3 dim parents, 16-vertex $Q_4$ hypercube, Four Brothers), `sixth_dim.rs` (4 scales of chords + chord-to-scale mapping + Important/Tritone's Minor), `borrowing.rs` (1/2/3-note borrows + analytical chord decomposition)
- [x] `barry-core` Melodic: `melody.rs` (verified rhythmic parity half-step engine, octave-drop pivots, chords-up/scale-down, chromatic enclosures)
- [x] `barry-cli`: `cycle`, `map`, `borrow`, `descend`, `line`, `reharm` with instant Rhodes/swing playback
- [x] Exhaustive proofs: 48-vertex $Q_4$ classification, all 12-key diatonic borrowings, all 12-key/degree descending parity proofs (5/5 passing, zero warnings)

## Phase 4 — `barry` Tandem Core v2 (Movement, DP Harmonizer, Full Bebop Solver, Analysis, Reharm)
- [x] `barry-core` Harmonic: `movement.rs` (parallel, contrary, partial-voice, 2/3-voice reductions, Viterbi DP melody harmonizer)
- [x] `barry-core` Melodic: `pattern_5432` degree triggers + multi-bar `generate_bebop_line` solver
- [x] `barry-core` Analysis & Reharm: `analysis.rs` (melody rule auditor + progression analyzer), `reharm.rs` (multi-candidate Barry Harris reharmonizer)
- [x] Golden ii-V-I harmonization + bebop solo + audit + reharm test passing

## Phase 5 — `barry` Python + WASM/TypeScript Superset Bindings & GitHub Repos
- [x] `barry-py`: Single-import PyO3 superset re-exporting `amadeus` primitives cleanly (verified clean compilation)
- [x] `barry-wasm` & `packages/barry-ts`: TypeScript superset SDK + Web Audio swing player (verified `wasm32-unknown-unknown` zero warnings)
- [x] GitHub Actions CI workflows & MIT license added to both repositories
- [ ] Initialize git repos and publish under `github.com/rpalermodrums/{amadeus,barry}`
