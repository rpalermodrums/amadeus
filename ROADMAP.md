# Multi-Phase Build Tracker: `amadeus` & `barry`

## Phase 1 — `amadeus` Core + Immediate Auditioning (`amadeus-core`, `amadeus-io`, `amadeus-audio`, `amadeus-cli`)
- [ ] Scaffold `amadeus` Cargo workspace (`/Users/ryanpalermo/projects/experiments/amadeus`) and `barry` workspace stub (`/Users/ryanpalermo/projects/experiments/barry`)
- [ ] `amadeus-core`: `error.rs`, `pitch.rs` ($SL_2(\mathbb{Z})$ fifths-octave lattice + `Interval` algebra), `pcset.rs` (12-bit mask, Forte/prime/symmetry), `scales.rs` (full catalog + detector), `chords.rs` (recursive-descent parser + formatter + detector), `rhythm.rs` (`Rational`, `Meter`, `Timeline`), `tuning.rs` (12-TET, EDO, Pythagorean, 5-limit JI)
- [ ] `amadeus-core` tests: `proptest` algebraic group proofs, $SL_2(\mathbb{Z})$ bijection proofs, chord round-trip tests
- [ ] `amadeus-io`: Pure-Rust MIDI (`.mid` via `midly`) & WAV (`.wav` via `hound`) codecs
- [ ] `amadeus-audio`: Built-in zero-asset polyphonic Rhodes/electric-piano synth, swing/strum/melody-boost/voice-mask renderer, native speaker playback (`rodio`/`cpal`)
- [ ] `amadeus-cli`: `play`, `play-prog`, `scale`, `chord`, `detect` with immediate speaker playback + `--wav`/`--midi` export
- [ ] Verify `cargo test --workspace`, `cargo check --target wasm32-unknown-unknown -p amadeus-core -p amadeus-io -p amadeus-audio --no-default-features`, and CLI WAV/MIDI audition output

## Phase 2 — `amadeus` Full Harmony, Voicing, Notation & Python/WASM/TS Bindings
- [ ] `amadeus-core`: `keys.rs`, `harmony.rs` (Roman numerals, secondary dominants, cadences), `voicing.rs` (`close`, `drop2`, `drop3`, `drop24`, `spread`, m9 rubs, low-interval limits, $L_1$/$L_2$/contrary voice-leading, Neo-Riemannian `P/L/R`)
- [ ] `amadeus-io`: MusicXML & LilyPond exporters + optional `rustysynth` SF2 backend in `amadeus-audio`
- [ ] `amadeus-py`: PyO3 (`abi3-py311`) + Maturin + `.pyi` stubs + `pytest` parity suite
- [ ] `amadeus-wasm` & `packages/amadeus-ts`: `wasm-bindgen` + `tsify` + TypeScript SDK + Web Audio player + `vitest` parity suite

## Phase 3 — `barry` Tandem Core v1 (Harmonic + Melodic) + CLI Auditioning
- [ ] `barry-core` Harmonic: `genesis.rs` (2 whole-tone, 3 dim parents, 16-vertex $Q_4$ hypercube, Four Brothers), `sixth_dim.rs` (4 scales of chords + chord-to-scale mapping + Important/Tritone's Minor), `borrowing.rs` (1/2/3-note borrows + analytical chord decomposition)
- [ ] `barry-core` Melodic: `melody.rs` (verified rhythmic parity half-step engine, octave-drop pivots, chords-up/scale-down, chromatic enclosures)
- [ ] `barry-cli`: Play 6th-diminished cycles, borrows, and swinging bebop half-step lines immediately
- [ ] Exhaustive proofs: 48-vertex $Q_4$ classification, all 12-key diatonic borrowings, all 12-key/degree descending parity proofs

## Phase 4 — `barry` Tandem Core v2 (Movement, DP Harmonizer, Full Bebop Solver, Analysis, Reharm)
- [ ] `barry-core` Harmonic: `movement.rs` (parallel, contrary, partial-voice, 2/3-voice reductions, Viterbi DP melody harmonizer)
- [ ] `barry-core` Melodic: `pattern_5432` degree triggers + multi-bar `generate_bebop_line` solver
- [ ] `barry-core` Analysis & Reharm: `analysis.rs` (melody rule auditor + progression analyzer), `reharm.rs` (multi-candidate Barry Harris reharmonizer)
- [ ] Golden jazz-standard audition corpus (*Rhythm Changes*, *All the Things You Are*, *How High the Moon*, *Cherokee*, *Autumn Leaves*, *Bb Blues*)

## Phase 5 — `barry` Python + WASM/TypeScript Superset Bindings & Web Playground
- [ ] `barry-py`: Single-import PyO3 superset re-exporting `amadeus` primitives + `pytest` parity suite
- [ ] `barry-wasm` & `packages/barry-ts`: TypeScript superset SDK + Web Audio swing player + voice-part soloing
- [ ] Cross-repo CI & release verification
