# `amadeus`

A pure-Rust general music theory core with first-class **Python (`PyO3` / `maturin`)**, **WebAssembly (`wasm-bindgen` / `tsify`)**, and **TypeScript** bindings, plus built-in MIDI, MusicXML, LilyPond, WAV export, and zero-asset immediate audio auditioning.

Named after **Wolfgang Amadeus Mozart**.

## Architecture

- **`crates/amadeus-core`**: Pure Rust algebraic music theory — $SL_2(\mathbb{Z})$ `(fifths, octaves)` spelled pitch lattice, interval group algebra, 12-bit `PCSet`, scales & modes, recursive-descent chord parser & detector, functional harmony & Roman numerals, voicing spreads & voice-leading geometry, exact rational time, and pluggable tuning systems. Zero OS or FFI dependencies; compiles identically to native and `wasm32-unknown-unknown`.
- **`crates/amadeus-io`**: Pure-Rust Standard MIDI File (`.mid`), MusicXML (`.musicxml`), LilyPond (`.ly`), and WAV (`.wav`) serialization.
- **`crates/amadeus-audio`**: Built-in zero-asset electric-piano/piano audition synth + optional SoundFont2 (`rustysynth`) backend, jazz swing microtiming, voice-part soloing, and native speaker playback (`cpal`/`rodio`).
- **`crates/amadeus-cli`**: Instant terminal audition and analysis tool.
- **`crates/amadeus-py`**: Python bindings (`PyO3` + `abi3-py311`) built with `maturin`.
- **`crates/amadeus-wasm` & `packages/amadeus-ts`**: WebAssembly bindings (`wasm-bindgen` + `tsify`) and ergonomic TypeScript SDK with Web Audio playback.

## License

Dual-licensed under **MIT OR Apache-2.0**.
