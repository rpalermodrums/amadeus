# `amadeus-plug` — Native CLAP & VST3 MIDI-FX Plugin

Real-time DAW MIDI-FX processor powered directly by [`amadeus-core`](../amadeus-core) using [`nih-plug`](https://github.com/robbert-vdh/nih-plug).

## Features
- **Modes**:
  - `Bypass`: transparent MIDI passthrough
  - `Diatonic Triad`: key-aware diatonic triad harmonization
  - `Rootless Jazz 7th`: Bill Evans Type-A 4-note rootless voicing generator
  - `Neo-Riemannian P / L / R`: live Tonnetz triad transformations
  - `Microtonal MPE`: sample-accurate Lower-Zone MPE pitch-bend stream (`12–48 st` bend range) across **12-TET**, **5-Limit JI**, **Quarter-Comma Meantone**, **19-EDO**, and **31-EDO**
- **Zero stuck notes**: per-key fixed-capacity active voice table tracks every outgoing `(channel, note)` across mode/key changes.

## Build & Bundle

```bash
# Type-check / compile release cdylib
cargo check --manifest-path crates/amadeus-plug/Cargo.toml
cargo build --manifest-path crates/amadeus-plug/Cargo.toml --release
```

To package into installable `.clap` and `.vst3` bundles for Ableton Live, Logic Pro, Reaper, or Bitwig, use `nih_plug_xtask`:

```bash
# From a nih-plug xtask wrapper or directly copying the release library:
# macOS:
#   target/release/libamadeus_plug.dylib -> AmadeusPlug.clap/Contents/MacOS/AmadeusPlug
#   target/release/libamadeus_plug.dylib -> AmadeusPlug.vst3/Contents/MacOS/AmadeusPlug
cargo xtask bundle amadeus-plug --release
```
