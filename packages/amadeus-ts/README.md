# `@rpalermodrums/amadeus` (`v1.0.0`)

TypeScript + WebAssembly SDK, 6-Bus `AudioWorklet` v2 real-time jazz band processor, and interactive browser studios for the [`amadeus`](../../README.md) algebraic music theory engine.

## Features

- **Zero-Drift Algebraic Theory in WASM (`crates/amadeus-wasm`)**: $SL_2(\mathbb{Z})$ enharmonic-exact pitch/interval algebra, all 224 Forte pitch-class set classes & 12-tone matrices, Roman numeral analysis (Classical & Jazz dialects), Viterbi DP voice leading, Fux 1st–5th Florid counterpoint, Baroque figured bass, `PS13s1` MIDI spelling, Chew 3D Spiral Array, `VoSA` voice separation, GTTM/Schenker structural reduction, xenharmonic MOS/CPS/regular temperaments, and full notation/MIDI 2.0 UMP/MTS/ABC/MEI codecs.
- **6-Bus Real-Time `AudioWorklet` v2 (`amadeus-worklet-processor.js` + `amadeus_worklet.wasm`)**: `< 64 KB` zero-allocation C-ABI Rust→WASM 32-voice synthesizer across 6 buses (*Rhodes EP, Grand Piano, Plucked Upright Bass, Brush & Ride Jazz Drums, Hollowbody Guitar, 5-Horn Brass/Reed Formant*) with 512-slot sample-accurate scheduling and live VU peak metering (`0` host imports, no COOP/COEP headers required).
- **Interactive Browser Studios**:
  - [`demo/index.html`](demo/index.html) — Chord, Voice-Leading, Fretboard & Score Explorer
  - [`demo/lab.html`](demo/lab.html) — Tonnetz, 1st–5th Counterpoint Engraver, 6-Bus Worklet Strip, Spiral Array, `VoSA`, Xenharmonic + `.midi2`, `.sf2`, GTTM Reduction, ABC/MEI Unroller, `amadeus-plug` GUI/MTS-ESP Preview, `amadeus-mcp` Explorer, `.wav` Transcriber & Forte Explorer

## Build

```bash
npm run build
# Plus the 6-bus AudioWorklet WASM binary from repo root:
cargo build --manifest-path crates/amadeus-worklet/Cargo.toml --target wasm32-unknown-unknown --release
cp crates/amadeus-worklet/target/wasm32-unknown-unknown/release/amadeus_worklet.wasm packages/amadeus-ts/pkg/amadeus_worklet.wasm
```

## License

Dual-licensed under **MIT OR Apache-2.0**.
