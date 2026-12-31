# Changelog

All notable changes to **Amadeus** are documented in this file.

## Unreleased

### Added

- **Diamond saw pluck & glass chime (`amadeus-audio`):** `DiamondSawPluckParams`, `GlassChimeParams`, `synthesize_diamond_pluck_chord`, `synthesize_diamond_pluck_note`, `synthesize_diamond_pluck_progression` and `synthesize_glass_chime`. Band-limited `1/k` unison saw harmonics under `min(15.5 kHz, Nyquist)`, a two-stage non-resonant 6th-order cutoff trajectory, mono-focused chest voice plus wide upper unison with micro-strum, and an FM `3.002:1` cadence chime.
- **Soundstage clarity analyzer (`amadeus-audio`):** `analyze_soundstage_clarity` / `SoundstageClarityReport` with overall and `< 200 Hz` phase correlation, mono fold-down level, `220–450 Hz` mud ratio, `950–3200 Hz` vocal-pocket masking (lead-vocal stem or time mask) and `> 6.5 kHz` Side/Mid air width, plus `ClarityFlag` findings.
- **`amadeus-io`:** `decode_wav_bytes` / `DecodedWav`.
- **CLI:** `diamond-pluck` and `soundstage-clarity` subcommands.
- **MCP:** `amadeus_synthesize_diamond_pluck` and `amadeus_analyze_soundstage_clarity` (12 tools total).

## 1.1.0

Feature release (`v1.1.0`) adding the isomorphic scale grid and trackpad voicing engine (`amadeus-pad`) alongside ecosystem showcase updates.

### Highlights

- **`amadeus-pad` (`crates/amadeus-pad`, #3):** Pure-Rust isomorphic scale grid and trackpad chord/voicing expression engine with zero-allocation C FFI bindings (`include/amadeus_pad.h`) for native touch/trackpad surfaces.
- **Ecosystem Showcase & Lab Fixes (#4):** Weighted Lab B FFT spectral centroid by linear magnitude (`10^(dB/20)`) and synced the seven-pillar ecosystem mirror (`docs/ecosystem/`) to `pocket` `0.6.0` (`176` strict capabilities / `236` `pocket-mcp` tools) and `8` `pocket-apps` workbenches.

## 1.0.0

General Availability release (`v1.0.0`) of **Amadeus** (`MIT OR Apache-2.0`): a `#![forbid(unsafe_code)]` Rust, WebAssembly, Python, and DAW MIDI-FX foundation for exact algebraic music theory, xenharmonics, corpus analysis, and polyphonic notation I/O.

### Highlights

- **Algebraic Pitch, Time & Solvers (`amadeus-core`):** 4-byte `SL₂(ℤ)` `(fifths, octaves)` spelled pitch vectors, exact `i128` rational metric timelines, Meredith `PS13s1` pitch spelling, 24-state Viterbi modulating key tracking, all 224 Allen Forte set classes & 12-tone matrices, Fux first-through-fifth (florid) species counterpoint verification, polynomial Viterbi figured-bass realization, Neo-Riemannian `P`/`L`/`R` Tonnetz pathfinding, Chew 3D Spiral Array, Voice-Leading Spaces (`VoSA`), and GTTM / Schenkerian time-span reduction.
- **Xenharmonics & Live Tuning (`amadeus-xenharmonic`):** General `5..128`-EDO lattices, Erv Wilson Moment of Symmetry (`MOS`) scales, Combination Product Sets (`CPS`), 5-limit & 7-limit Just Intonation, historical temperaments, Scala `.scl`/`.kbm` support, and live ODDSound `MTS-ESP` Master IPC broadcasting.
- **Hierarchical Notation DOM & Multi-Format Codecs (`amadeus-score`, `amadeus-io`, `amadeus-corpus`):** Lossless cross-barline `Score` v2 DOM, pure-Rust WASM-safe codecs for SMF MIDI 1.0, Native MIDI 2.0 UMP (`.midi2`), Microtonal MPE (`±0.35` cents), MusicXML 4.0, MEI 5.0, ABC 2.1, Humdrum `**kern`, DCML RomanText (`.rntxt`), LilyPond, `< 64 B` WebRTC `JamWirePacket`, and a built-in 32-work four-century corpus (`1550–1975`).
- **Synthesis, Transcription, SDKs, MCP & Native DAW Plugins (`amadeus-audio`, `amadeus-worklet`, `amadeus-ml`, `amadeus-mcp`, `amadeus-py`, `amadeus-wasm`, `amadeus-plug`):** Zero-asset polyphonic studio synthesizer, `49.8 KB` 6-bus 32-voice WASM `AudioWorklet`, weight-free CQT + Klapuri overtone-peeling WAV-to-Score transcriber, 10-tool stdio/WASM JSON-RPC 2.0 MCP server, PyO3 `abi3-py311` wheel (`amadeus-music`), TypeScript/WASM SDK (`@rpalermodrums/amadeus`), and 60 fps `nih-plug` CLAP & VST3 MIDI-FX plugins across macOS Universal, Linux, and Windows.
