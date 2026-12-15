# `amadeus-plug` — Native CLAP & VST3 MIDI-FX Plugin (`v1.0.0`)

Real-time DAW MIDI-FX processor powered directly by [`amadeus-core`](../amadeus-core) and [`amadeus-io`](../amadeus-io) using [`nih-plug`](https://github.com/robbert-vdh/nih-plug).

## Features
- **Harmony & Tuning Modes**:
  - `Bypass`: transparent MIDI passthrough
  - `Diatonic Triad`: key-aware diatonic triad harmonization
  - `Rootless Jazz 7th`: Bill Evans Type-A 4-note rootless voicing generator (`3rd`, `5th`, `7th`, `9th`)
  - `Neo-Riemannian P / L / R`: live Tonnetz triad transformations
  - `Microtonal MPE`: sample-accurate Lower-Zone MPE pitch-bend stream (`12–48 st` bend range) across **7 tuning systems**: **12-TET**, **5-Limit JI**, **Quarter-Comma Meantone**, **Werckmeister III**, **Vallotti (1754)**, **19-EDO**, and **31-EDO**
- **Lock-Free Native `Editor` GUI (`src/gui.rs`)**:
  - `560×340` zero-dependency 60 FPS RGBA/SVG software renderer displaying live Neo-Riemannian Tonnetz active pitch nodes, Chew 3D Spiral Array tensile strain meter, active mode/key/tuning controls, and `MTS-ESP` client telemetry — backed by atomic `GuiState` with zero locks or allocations on the audio thread.
- **Live ODDSound `MTS-ESP` Master IPC (`src/mts_master.rs`)**:
  - Optional runtime `dlopen` integration with `libMTS` (`MTS_RegisterMaster` / `MTS_SetNoteTunings`) broadcasting 128-note microtonal frequency tables system-wide across MTS-ESP client synths, with graceful `Standby` fallback and 408-byte MTS Bulk Tuning Dump (`.syx`) export when `libMTS` is absent.
- **Zero stuck notes**: per-key fixed-capacity active voice table and `[out_channel][out_note]` reference counts track overlapping chords and running-status `NoteOff` / `CC 120` / `CC 123` events across live mode or key changes.

## Build, Bundle & Test

```bash
# Run unit tests (note refcounting, MPE bend math, MTS-ESP table export, RGBA/SVG GUI snapshots)
cargo test --manifest-path crates/amadeus-plug/Cargo.toml

# Package installable .clap and .vst3 bundles into dist/plugins/
./scripts/bundle-plugins.sh
```

Running `./scripts/bundle-plugins.sh` compiles the release `cdylib` and emits ready-to-install DAW bundles for Ableton Live, Logic Pro, Reaper, or Bitwig:
- `dist/plugins/Amadeus Theory MIDI-FX.clap`
- `dist/plugins/Amadeus Theory MIDI-FX.vst3`
