# The Musical Ecosystem: Architecture & Tool Suite Reference (`v1.0` / `v0.5` Edition)

> [!NOTE]
> **In brief.** This guide documents our seven-part musical software ecosystem — **`AURAL`**, **`pocket`** (+ **`Chalk`** & **Ecosystem Adoption**), **`pocket-apps`** (over **`Clasp`**), **`amadeus` (`v1.0.0` GA)**, **`barry` (`v1.0.0` GA)**, **`kiln` (`v0.5.0`)**, and **`dsp-lab` (Waves 1–7 Complete)** — explaining what each project owns, what it deliberately refuses to do, and how all seven compose cleanly across open audio, MIDI 1.0/2.0, notation, sample-kit, and preset formats (**267 MCP tools** and **28 Rust crates** total) with zero cross-repo code entanglement or copyleft leaks.

---

## 1. Executive Overview & Why All Seven Fit Together

Modern music software usually collapses everything into one opaque monolith: audio bytes get confused with song titles, sample frames blur into musical bars, algorithmic guesses overwrite human edits, and sound synthesis is trapped behind closed plugin binaries.

Our musical ecosystem takes the opposite approach. Rather than aiming at a single end-state use case or genre, its North Star is an **ever-evolving, genre-agnostic suite of tools built to give music makers superpowers — leveling you up to produce incredible music on a computer while staying in flow.** It decomposes musical computing into **seven focused, composable layers** spanning two complementary hemispheres connected by open, content-addressed or standard interchange artifacts:

1. **Hemisphere A — Recording Evidence, Transcription, Provenance & Studio Workbenches (`AURAL` → `pocket` + `Chalk` → `Clasp` → `pocket-apps`)**
   Treats recorded audio bytes, multi-clock coordinates, multi-stem score hypotheses (`Chalk`), physical transition/grid/ALS/delivery audits, and human listening verdicts as immutable, auditable evidence. Everything is non-destructive, Draft 2020-12 schema-validated, and exposed identically to Python scripts, CLI users, AI agents (`pocket-mcp`, **236 tools**), and zero-build local browser workbenches (`pocket-apps` v2 over `pocket clasp`).
2. **Hemisphere B — Algebraic Music Theory, Jazz Doctrine, Physical Sound Design & Real-Time DSP (`amadeus v1.0.0` → `barry v1.0.0`, `kiln v0.5.0`, `dsp-lab Waves 1–7`)**
   Clean-room, permissively licensed (`MIT` / `Apache-2.0`) engines built from mathematical and physical first principles: exact $SL_2(\mathbb{Z})$ pitch lattices across a 4-century corpus (`amadeus`), formally proved Barry Harris $Q_4$ harmonic geometry + WebRTC collaborative jamming (`barry`), 11 zero-sample physical/waveguide/modal/formant instruments with CMA-ES target matching and native Rust CLAP/VST3 plugins (`kiln`), and allocation-free C++20/Rust real-time synthesis, 8×8 FDN FX, Kaiser sinc/phase-vocoder DSP, and "glass-box" qualification gates `E3`–`E9` verified to `< 1e-7` cross-language sample parity (`dsp-lab`).

### Why `dsp-lab` Belongs in This Ecosystem

`dsp-lab` (now completed through **all 7 Waves**) anchors both the **real-time sample-processing floor** and the **"glass-box" qualification & sealed DSP bridge** across the suite:

- **`amadeus` & `barry` (`v1.0.0`) generate expressive symbolic, microtonal & collaborative streams** (MIDI 1.0, Native MIDI 2.0 UMP `.midi2` Pitch 7.25, channel-isolated Microtonal MPE, MTS-ESP, and CLAP/VST3 MIDI-FX) that pair directly with `dsp-lab`'s channel-isolated MPE `PolySynth` (`note_on_ch` / `set_ch_expression`, Gate `E5`), 16-zone `SampleZoneEngine`, and zero-drift dual-clock rational `MusicalTransport` (Gate `E9`).
- **Four zero-latency `AudioWorklet` engines share real-time WASM/WebAudio patterns**: `amadeus-worklet` v2 (`49.8 KB` 6-bus 32-voice jazz band), `kiln.worklet` (`< 3 ms` physical Patch Playground), `dsp-wasm` (`SharedArrayBuffer` `Atomics` 60 fps scope + FDN reverb), and `dsp-lab`'s Layer-4 `clasp-bench` Voicing & Pad-Kit Audition Workbench.
- **Complementary offline DSP & measurement verification**: `kiln` (`v0.5.0`) runs closed-loop physical modeling, CMA-ES target-WAV patch optimization, and cross-stem mix critique; `pocket` orchestrates provenance-sealed studio workflows; and `dsp-lab` Waves 5–6 supply zero-`ffmpeg` 28-bit Kaiser sinc resampling (`dsplab_sinc/v1`), transient-reset phase-vocoder warping (`dsplab_pvoc_transient/v1`), ITU-R BS.1770-4 + 4× True-Peak `dBTP` AURAL `measurement` kernels (`dsplab_aural_measure/v1`), multi-timbral reference rendering (`dsplab_reference/v1`), and closed-form DAW qualification fixtures (`E3`–`E7`).

```mermaid
flowchart TB
    subgraph HemB["Hemisphere B · Symbolic Theory, Jazz Doctrine, Physical Sound & Real-Time DSP (MIT / Apache-2.0)"]
        AM["Amadeus v1.0.0 GA (13 Rust Crates · 10 MCP Tools)\nSL2(Z) · Florid Fux · Chew 3D Spiral · VoSA · GTTM\n5..128-EDO MOS/CPS · 32-Work Corpus · amadeus-ml WAV\nMIDI 2.0 UMP · ABC/MEI · 6-Bus Worklet · MTS-ESP GUI Plug"]
        BA["Barry v1.0.0 GA (7 Crates · 12 PWA Studios · 10 MCP Tools)\nQ4 Hypercube · 4-Century Monograph · barry-ml Sidecar\nWebRTC Jam Room · CQT Mic X-Ray · @barry-jazz/strudel\n60fps Q4 GUI Plug · <15 MB Tauri v2 Desktop/iPad"]
        KI["Kiln v0.5.0 (Python + Rust · 11 Engines · 11 MCP Tools)\nWaveguide/Bessel/Formant/B20 · 5-Stem Ensemble Critic\nCMA-ES Match · Vital↔Serum2 Translate · .sfz v2 Baker\nKilnSynth.clap/.vst3 · <3ms AudioWorklet + kiln serve"]
        DL["DSP-Lab Waves 1–7 (Twin C++20 & Rust · <1e-7 Parity)\n0-Alloc Ch-MPE Synth · 8x8 FDN FX · 16-Zone Sampler\nKaiser Sinc · PhaseVoc · BS.1770-4 AURAL · Dual-Clock E9\nCoreAudio · cpal · JUCE 8 · Gates E3–E9 · Clasp Bench"]
        AM -->|"1-way v1.0 lockstep\n+ Dual-Lens & 6-Bus Worklet"| BA
        AM -.->|"Ch-MPE, .midi2 &\nrational QN streams"| DL
        BA -.->|"10-Ch MIDI, .mid\n& CLAP MIDI-FX"| KI
        BA -.->|"Live MIDI & Takeover"| DL
    end

    subgraph Bridge["Zero-Coupling Standard Artifact & Protocol Seam"]
        ART["SHA-256 WAV (24-bit / Float64) · MIDI 1.0 / MIDI 2.0 (.midi2) / MPE / MTS .syx · MusicXML 4.0 / MEI 5.0 / ABC 2.1 / irealb://\nCustom-WT .vital 1.5.5 · .sfz v2 + kiln.baked-kit/v1 · dsplab.preset/v1 · Ableton Live 12 (.als) · Portable .aural SQLite"]
    end

    subgraph HemA["Hemisphere A · Recording Evidence, Chalk, Clasp & Local Studio Workbenches"]
        AU["Layer 1 · AURAL (pocket.aural/v1)\nPortable SQLite Recording Evidence\nSHA-256 Identity · [start_frame, end_frame)\n4 Basis Kinds · 40+ Providers"]
        PK["Layer 2 · Pocket v0.5.0 (AGPL-3.0 + Apache-2.0)\n176 Strict Capabilities · 236 MCP Tools\nPeek · Chalk · Thread · Stitch · Baste · Pipette\nWeave · Whisker · Shuttle · Harmony · Stems"]
        CL["Layer 3 · Clasp (pocket.clasp/v1 · Shipped on main)\n127.0.0.1 Zero-Dep Draft 2020-12 Gateway\nCSRF + CSP + Path Guards + HTTP 206 + Audit"]
        PA["Layer 4 · Pocket-Apps v2 (MIT · 8 Zero-Build ES Modules)\naural-lens v2 · harmony-bench · jazz-ear · stem-bench v2\npad-kit v2 · set-audit v0.2 · explorer · audio-check"]
        AU -->|"Immutable editions & Chalk clocks"| PK
        PK -->|"Strict Draft 2020-12 JSON RPC"| CL
        CL -->|"ClaspClient (/clasp/v1/client.mjs)"| PA
    end

    KI ==>|"24-bit WAV + .sfz + .vital + kit_manifest"| ART
    DL ==>|"dsplab_reference + Sinc/PVoc + BS.1770-4"| ART
    AM ==>|"MIDI 2.0 / MPE + MusicXML / MEI / ABC"| ART
    BA ==>|"Group MusicXML 4.0 + MIDI + Charts"| ART
    ART ==>|"Ingest, hash, reconcile, slice & audit"| AU
    ART ==>|"Chalk, material import & set building"| PK
```

---

## 2. Master Ecosystem Roster

| Project | Version & Role | Languages & Targets | Scale & Surface | License |
| :--- | :--- | :--- | :--- | :--- |
| **`AURAL`** | `pocket.aural/v1` · Layer 1 portable SQLite recording evidence backbone | Python (`numpy`, `scipy`, `soundfile`, `sqlite3`) | 5 SQLite tables, 18+ evidence layers, 3 build profiles (`musical`, `signal`, `dj_prep`), **40+ providers** | `AGPL-3.0-only AND Apache-2.0` |
| **`Pocket`** | `v0.5.0` · Layer 2 composable toolkit for recordings, **Chalk** transcription, MIDI, Live 12 & crates | Python `>=3.11`, CLI (`pocket`), stdio MCP (`pocket-mcp`), Clasp HTTP (`pocket clasp`), Max for Live (`.amxd`) | **176 strict capabilities** (**23 domains**), **236 MCP tools**, **9 signature named tools** (`Chalk`, `Clasp`, Live 12 & 5-axis render/delivery gates all on `main`) | `AGPL-3.0-only AND Apache-2.0` *(user music exempt)* |
| **`Pocket-Apps`** *(+ Clasp)* | `v0.2` · Layer 4 zero-build local studio workbenches over Layer 3 `Clasp` | Vanilla HTML5, CSS3 (`pocket-ui.css`), ES Modules, multi-lane 2D `<canvas>`, Web Audio FFT & choke pads | **8 micro-apps** (`aural-lens` v2, `harmony-bench`, `jazz-ear`, `stem-bench` v2, `pad-kit` v2, `set-audit` v0.2, `explorer`, `audio-check`) | `MIT` |
| **`Amadeus`** | **`v1.0.0` GA** · Algebraic music theory, 4-century corpus, Score v2, xenharmonics, ML & MCP | Rust (`#![forbid(unsafe_code)]`), PyO3 (`amadeus-music`), WASM/TS, `49.8 KB` 6-Bus `AudioWorklet` v2, 60fps GUI CLAP/VST3 + `MTS-ESP` | **13 Rust crates**, **105 tests** + 8 `proptest` fuzz suites, **10 MCP tools**, 32-work corpus, 2 web studios | `MIT OR Apache-2.0` |
| **`Barry`** | **`v1.0.0` GA** · Barry Harris $Q_4$ jazz superset, WebRTC Jam Room, 4-Century Monograph & Tauri | Rust (`barry -> amadeus`), PyO3 (`barry-harmony`), WASM/TS, `@barry-jazz/strudel`, 60fps GUI CLAP/VST3, Tauri v2 | **7 Rust crates** (**37** core modules, `70` tests + 9 fuzz suites), **10 MCP tools**, **12 Offline-PWA studios** | `MIT OR Apache-2.0` |
| **`Kiln`** | **`v0.5.0`** · Zero-sample physical/waveguide/modal/formant sound-design lab, optimizer & plugins | Python (`numpy`, `scipy`, `soundfile`), zero-dep **Rust CLAP 1.2.2 / VST3 3.7** (`kiln-synth`), 48 kHz `AudioWorklet`, Vital/Serum 2/SFZ v2 | **11 synthesis engines**, 5-stem ensemble critic, CMA-ES `kiln match`, `kiln translate`, **11 MCP tools**, `kiln serve` | `MIT` *(GPL `pedalboard` isolated to optional `[vst]`)* |
| **`DSP-Lab`** | **Waves 1–7 Complete** · Polyglot real-time C++20/Rust audio engine & Pocket `E3`–`E9` fixture | C++20 (SIMD NEON/SSE2, CoreAudio, JUCE 8), Rust (`dsp-core`, `dsp-rt` `cpal`, `dsp-ffi`, `dsp-wasm`), Python, SAB Worklet & Clasp Bench | Twin C++20 & Rust cores (`< 1e-7` parity, `0` RT allocs), 8×8 FDN FX, 16-zone sampler, Kaiser sinc/pvoc, BS.1770-4, Gates `E3`–`E9` | Clean-room workspace *(zero-dep cores)* |

---

## 3. Deep Dive by Project

### 3.1 AURAL (`pocket.aural/v1`) — Portable Recording Evidence Backbone

> **Location:** `aural.md` · `aural-format.md` · `aural-analysis.md`

An `.aural` file is a single, self-contained **SQLite database** (`PRAGMA application_id = 1096110657`) pinned permanently to one audio file's complete **SHA-256 byte hash**, native sample rate, channel count, and total integer frame count. All temporal spans are half-open integer frame intervals ``start_frame, end_frame)` — eliminating floating-point drift across tools.

- **Five SQLite Tables:** `meta` (source SHA-256, SR, frames, parent lineage, vocabulary v1), `layers` (`signal.window`, `rhythm.grid`, `harmony.chord`, etc.), `coverage` (explicit `[start_frame, end_frame)` unions so unanalyzed spans are never mistaken for silence), `documents` (embedded Peek crops, `pocket.aural-score/v1` polyphonic scores, Chalk drafts), and `records` (`CHECK(basis IN ('measurement', 'hypothesis', 'authored', 'listener'))`).
- **40+ Providers, Multi-Scale Zoom-Out, Drift Warps & Cross-Repo Parity:** Single-pass `dj_prep`, 100 ms 5-band spectra, ITU-R BS.1770-4 LUFS + `dBTP` (independently mirrored in `dsp-lab` Wave 5's `dsplab_aural_measure/v1`), tempo-fold autocorrelation (`0.75x`, `1.333x`, `5:8`), `aural_groove_feel`, rolling phase-continuity & cue downbeat/phrase zoom-out (`scan_grid_phase_continuity`, `resolve_cue_downbeat_zoom_out`, `certify_recording_phrase_grid`), 48-bin `estimate_phase_histogram_bpm`, `lock_kick_and_clap_grid`, segmented `compute_drift_tracked_warps`, 24-bin/octave Brown-Puckette split-register jazz harmony (`jazz_v1`), multi-scale `resolve_tonal_context_zoom_out`, null-safe `aural_harmonic_compatibility` + naturalness-biased **`recommend_harmonic_pitch_shift`**, genre-agnostic **`analyze_grid_stability`**, **`measure_overlap_flams`**, independent-offset **`aural_layer_audit`**, `aural_contrast` A/B region probes, and multi-voice polyphonic score exports (`.mid`, `.abc`, `.musicxml`).

---

### 3.2 Pocket (`pocket-music` `v0.5.0.dev0`) — Composable Toolkit, Clasp, Chalk & Integrity Gates

> **Location:** [README.md` · `architecture.md` · `clasp.md` · `chalk.md`

Pocket exposes **one Python implementation through four identical doors**: Python library calls (`pocket_music.*`), CLI commands (`pocket <cmd> --spec ...`), local stdio MCP tools (`pocket-mcp`, **236 registered tools** wrapping **176 strict capabilities** across **23 capability domains** + selection/Live providers and aliases), and the **`pocket clasp`** HTTP loopback gateway (`pocket.clasp/v1`, shipped on `main` alongside `Chalk`, Live 12, portal-warp, and 5-axis render/delivery gates).

#### Signature Named Tools (Including **`Chalk`** & **Live 12 / Delivery Gates on `main`**)
- **`Peek`** (`analyze_region`): Zero-file, read-only passage inspection (`<= 600 s`) + 2-hour streaming `audio_region_capture` and background `BeatThis`/`Basic Pitch` workers.
- **`Chalk`** (`chalk_separate`, `chalk_transcribe`, `chalk_inspect`, `chalk_export`, `chalk_promote` — dedicated `chalk` domain, merged on `main` in #36): Multi-part audio stem separation, role-routed deterministic & Basic Pitch ONNX transcription (`monophonic`, 36-bin/octave VQT `iter_harm_sub_v1` polyphonic comb subtraction, `multiband_decay_v1` drums, `tonal_focus` Lead/Comp/Bass peeling, and `horns_focus` monophonic brass/woodwind voice splitting), **AURAL-first stem-vs-residual coherence reconciliation (`aural_reconcile` / `chalk_reconcile.py`)** with **cached `.aural` SHA-256 source-byte identity verification** and **cropped-excerpt timeline rebasing** snapping onsets to physical `rhythm.attack` frames, and draft SMF/ABC/MusicXML score engraving with attributed promotion to `pocket.aural-score/v1`.
- **`Thread` (+ `validate_als_integrity`)**, **`Stitch`**, **`Baste`** & **`Pipette`**: Momentary read-only Live 12 `Baste.amxd` observation, offline `.als` ↔ integer frame mapping + **4-gate Live 12 `.als` XML structural verification (`validate_als_integrity`, merged on `main` in #37: non-leaf `<Value>` guard, duplicate sibling `Id`s, `NextPointeeId >= 5000` headroom & media/overlap checks)**, zero-fade `DOUBLE`-WAV & relocated Live 12 native trials (`Stitch`), and `keep`-attributed collected project promotion (`Pipette`).
- **`Weave`**, **`Whisker`**, **`Set Builder`**, **Delivery Verification** & **`Shuttle`**: Read-only crate hygiene scanning (**`audit_crate_candidates`** flagging byte-SHA duplicates, junk titles & duration outliers), deterministic + seeded crate routing, CAS-locked `hold`/`lift`/`left_turn` live suggestion lanes, expressive zero-hole 4-band phase-locked `.als` DJ set assembly (`set_build_als` with `staging_mode="hardlink"`, `gap_before_beats` breath windows, `harmonic_echo_clear` / `echo_tail_breath`, `low_mid_carve_db`, automatic `als_integrity` gates & composable envelope splicers), single-bounce **`master_only` energy-hole auditing** (with strict **`master_render_sha256` tamper verification**) + **`reconcile_als` XML clip-bound & master tempo-curve reconciliation (`als_reconcile_summary`)** (`set_audition_plan` / `set_audition_review`), start-to-EOF **`verify_render_delivery`** (peak ceiling, interior silence, 32-bit `> 2 GiB` FLAC safety, CoreAudio tail-seek & clean mid-stream `ffmpeg` fallback accumulator resets), and supervised Serato DJ Pro 5 + Pioneer DDJ-FLX4 crate improvisation with instant physical MIDI takeover revocation.
- **Harmony, Deterministic Reference Audio & Sample Zones**: Rational `arrangement_qn` progressions, 4 neutral voicing profiles (`winner_selected: false`), timestamp-free deterministic `DOUBLE` WAV `epiano_rhodes_trio_v1` renders, 16-pad choke/revision `sample_material_*`, and Live 12.4.7 Drum Rack `playable_export`.

---

### 3.3 Pocket-Apps (`v2`) & Clasp (`pocket.clasp/v1`) — Local Studio Workbenches

> **Location:** `pocket-apps/README.md` · `clasp.py`

With **`Clasp`** merged on `pocket` `main` (zero-dependency `clasp_schemas.py` Draft 2020-12 validator, `X-Pocket-CSRF`, `Content-Security-Policy: default-src 'self'`, all-parameter workspace path guards, HTTP `206 Partial Content` streaming, and `/clasp/v1/client.mjs`), `pocket-apps` delivers eight `MIT` studio workbenches:

1. **`aural-lens` v2:** Zoomable multi-lane `.aural` workbench with paginated spectral bands (v1/v2), loudness, dropouts, before/after A/B contrast probes (`aural_contrast`), groove feel & brightness (`aural_groove_feel`), interactive SQLite layer/detail inspector (`aural_query` + `aural_detail`), cue candidates, chords, passages, and edition diffs with harmonic compatibility.
2. **`harmony-bench`:** Rational-time progression editor, 4-profile spelled-note piano roll (`winner_selected: false`), deterministic Rhodes reference streaming, and confirmed human `pocket.practice-feedback/v2` reports.
3. **`jazz-ear`:** Progressive 8-module jazz ear-training studio with SM-2 spaced repetition, 40-skill functional and 6th-diminished drill catalog, Grand Staff SVG notation, and Clasp synthesis audition.
4. **`stem-bench` v2:** Bounded integer-frame range carving (`stem_extract_eq` with HPF/LPF order, presence Q & attack-snapping), live synced A/B Web Audio audition deck, real-time Original-vs-Derivative FFT spectrum overlay, versioned resampling, quantized pre-roll slice warping (`warp_slice_with_quantized_preroll`), physical layer audits (`aural_layer_audit`), and offline SAM Audio preflight.
5. **`pad-kit` v2:** Zoomable waveform with draggable integer-frame handles, opt-in deterministic attack hypotheses (`audio_hypotheses`), up to 16 pads with live choke groups, 16th/triplet rational-time groove sequencer with swing & velocity cycling, immutable revision studio (`sample_material_replace_pattern` & `shift`/`duplicate`/`reassign`/`delete`), and bit-exact Drum Rack exports (`playable_export`).
6. **`set-audit` v0.2:** Rhythm-profile-aware 5-axis post-render DJ set triage and seam workbench (`set_render_audit` + `check_seam_energy`) with 16-step kick/hat phase polar views, synced Clasp seam audition, and reviewable `phase_trim_ms` / `beat_shift` JSON export.
7. **`explorer`** (live 176-provider schema runner, `pocket.error/v3` hints & gateway audit log) and **8. `audio-check`** (~50-line community starter template).

---

### 3.4 Amadeus (`v1.0.0` GA) — 13-Crate Algebraic Theory, Xenharmonics, Corpus, ML & MCP

> **Location:** `amadeus/README.md`

Now at **`v1.0.0` General Availability** (Horizons 1–5 complete: **13 Rust crates**, **105/105 passing tests** + **8 `proptest` adversarial fuzz suites**), `amadeus` (`MIT OR Apache-2.0`) covers four centuries of music theory, notation, microtonality, synthesis, and agentic tooling:

- **Algebra, Florid Counterpoint, Spiral Array, `VoSA` & GTTM Reduction (`amadeus-core`):** 4-byte $SL_2(\mathbb{Z})$ `Pitch(fifths, octaves)` + `i128`-widened `Rational` beats; `PS13s1` contextual MIDI speller; all 224 Forte PCSets & 12×12 `ToneRow`; `Dialect::{Classical, Jazz}`; complete **Fux 1st–5th Florid species counterpoint** & Baroque figured bass; **Chew 3D Spiral Array** tonal tension; **Chew & Wu `VoSA`** polyphonic voice separation; and deterministic **GTTM Time-Span / Schenkerian *Urlinie* reduction** (`reduction.rs`).
- **Xenharmonics (`amadeus-xenharmonic`) & 4-Century Corpus (`amadeus-corpus`):** `u128` `EdoSet` (`5..=128`-EDO), Erv Wilson **MOS** scales, **Wilson CPS** Hexany/Eikosany, rank-2 **Regular Temperaments** with comma-vanishing proofs, plus a built-in **32-Work Clean-Room / Public-Domain Corpus** (`8` works × `4` eras, `1550–1975`).
- **Score DOM v2 & Universal Codecs (`amadeus-score`, `amadeus-io`):** `Score::unroll_repeats()` (voltas, `D.C.`/`D.S.`/`Coda`), tuplets, slurs, hairpins, lyrics, chord symbols; codecs for Standard & MPE MIDI, **Native MIDI 2.0 UMP (`.midi2` Pitch 7.25)**, **408-byte MTS `.syx`**, **OSC 1.0**, **MusicXML 4.0**, **ABC 2.1**, **MEI 5.0**, `**kern`, `.rntxt`, LilyPond, WAV, and **`< 64 B` WebRTC `JamWirePacket`** frames.
- **6-Bus `AudioWorklet` v2, 60 FPS Visual DAW Plugin, MCP & ML (`amadeus-worklet`, `amadeus-plug`, `amadeus-mcp`, `amadeus-ml`):** **`49.8 KB` 6-bus 32-voice** WASM jazz ensemble worklet (Rhodes, Piano, Upright Bass, Brush/Ride Drums, Hollowbody Guitar, 5-Horn Formant + 512-slot sample-accurate scheduler & VU meters); `nih-plug` CLAP/VST3 MIDI-FX with **60 FPS native `Editor` GUI** & live `dlopen` **ODDSound `MTS-ESP` Master IPC**; **10-tool JSON-RPC 2.0 `amadeus-mcp`** server (`stdio` + WASM); and weight-free **`amadeus-ml`** polyphonic CQT + Klapuri overtone-peeling WAV-to-Score transcriber.

---

### 3.5 Barry (`v1.0.0` GA) — 7-Crate Barry Harris Superset, 12 PWA Studios, WebRTC Jam & Tauri

> **Location:** `barry/README.md` · `theory-of-theories-monograph.md` · `mcp-and-sidecars.md`

Shipped in lockstep **`v1.0.0` GA** atop `amadeus` (**7 Rust crates**, **37 `barry-core` modules**, `70/70` tests + 9 `proptest` fuzz campaigns = **20 crates & 175/175 tests combined**), `barry` realizes Barry Harris's harmonic/melodic universe across desktop, web, mobile PWA, live coding, AI agents, and DAWs:

- **Dual Genesis, $Q_4$ Hypercube, Voicing X-Ray & 4-Century Monograph (`barry-core`):** 3 Diminished + 4 Augmented Parents, 48-vertex $Q_4$ hypercube, Monk Bipolar `{-1,0,+1}^4` retained borrows, all **6 Scales of Chords** (adding Melodic & Harmonic Minor 6th-Dim), Alan Kingstone guitar drops, SM-2 daily trainer, **Polyphonic CQT Acoustic Mic Voicing X-Ray (`poly-chord-mic.js`, 100% match)**, 4 Two-Hand Piano Masters, multi-chorus `MotifMemory`, Dual-Lens GTTM vs. 3-Parent prolongation, and the **32-Work Four-Century *Theory of Theories* Monograph** (`2.06×` Barry parsimony & `3.08 st` Drop-2 $L_1$ in Swing/Bebop).
- **Official `barry-mcp` (10 Tools) & Hard-Masked `barry-ml` Sidecar:** 10 deterministic jazz MCP tools (`20` combined with `amadeus-mcp`) plus `< 32 KB` `ConstrainedMarkovSidecar` hard-masked at every step by the 6th-Dim lattice (`guard_verified: true`, zero-dep HTTP server on `127.0.0.1:9124`).
- **12 Offline-PWA Web Studios, WebRTC Jam Room, `@barry-jazz/strudel`, 60 FPS `BarryPlug` & Tauri v2:** Includes **12th Studio `jam.html`** (`< 2 KB/s` symbolic MIDI 2.0 WebRTC `RTCDataChannel` + 4-seat Trading-4s + Group MusicXML 4.0), **`radio.html`** (`< 0.5 ms`/bar 6-Stem Live Console Mixer), **`geometry.html`** (3D Chew Spiral ↔ 4D $Q_4$ Hypercube), **`dual-lens.html`** (`.wav` transcriber + GTTM slider + plugin SVG preview), publishable **`@barry-jazz/strudel`** combinators (`6/6` tests), **60 FPS native `BarryPlug` CLAP/VST3 GUI** (`[16][128]` refcounted `NoteOff`), and **`< 15 MB` `desktop-tauri/`** Desktop/iPad companion!

---

### 3.6 Kiln (`v0.5.0`) — 11 Physical Engines, Native Rust CLAP/VST3, CMA-ES, Worklet & `kiln-mcp`

> **Location:** `kiln/README.md` · `kiln/docs/architecture.md`

Expanded to **`v0.5.0`** (`MIT`, Python + zero-dependency Rust), **`kiln`** is a full closed-loop physical sound-design, patch-optimization, and cross-DAW instrument laboratory:

- **11 Zero-Sample Physical, Waveguide, Modal & Formant Engines (`kiln.engines`):**
  `01 foley_morph`, `02 hand_drums` (v3 14-mode split-doublet Bessel skin), `03 velocity_rhodes`, `04 vocal_pad`, `05 techno_kick` (5 phase-locked club subs), **`06 plucked_strings`** (dual-polarization waveguide Upright Bass / Calabash Kora / Spanish Nylon Guitar), **`07 bowed_strings`** (Helmholtz rosin stick-slip cello/viola/violin + Strings-to-Vox), **`08 brass_swell`** (lip-reed `cuivré` Flugelhorn / Felt Cup / Miles Harmon Mute), **`09 metallophone`** (arch-undercut Vibraphone & Balinese bronze `ombak`), **`10 microsound_field`** (Poisson droplets/wind exciting open waveguides), and **`11 acoustic_drums`** (felt-beater maple kick, 20-strand coiled snare rattle, toms, and non-harmonic Chladni B20 bronze cymbals with choke).
- **Multi-Stem Ensemble Composer & Cross-Stem Critic (`kiln compose`, `kiln.ensemble`):** Renders 5-stem zero-sample Jazz-Hop arrangements (`"midnight_blue_pocket"`), auditing `< 120 Hz` kick/bass sub-phase alignment and `140–420 Hz` low-mid mud overlap (`evaluate_stem_mix`).
- **SynPlant-Style CMA-ES Patch Matching & Bidirectional Translation (`kiln.opt`, `kiln.translate`):** `kiln match` fits normalized `PatchSpec` `[0,1]^D` vectors to any target `.wav` via **Latin-Hypercube warm-start + `(μ/μ_w, λ)`-CMA-ES** (`kiln.match-receipt/v1`); `kiln translate` converts bidirectionally between `PatchSpec`, custom 2048-sample IEEE-754 wavetable **Vital 1.5.5 `.vital`** presets, and **`SERUM2_PATCHES`**.
- **Native Rust `.clap`/`.vst3` Plugins, `< 3 ms` `AudioWorklet`, `.sfz` v2 Baker & `kiln-mcp`:** Zero-dependency Rust 16-voice **`KilnSynth.clap` (CLAP 1.2.2) & `KilnSynth.vst3` (VST3 3.7)** (`kiln build-plugin`); `< 3 ms` 48 kHz browser **`AudioWorklet`** Patch Playground inside `kiln serve` (with Mono/`< 120 Hz` Sub-Solo/20-bar FFT Studio Monitor); `kiln play` SMF renderer; `kiln bake` multi-velocity × round-robin **`.sfz` v2** + `kiln.baked-kit/v1` exporter; and an **11-tool `kiln mcp` server**.

---

### 3.7 DSP-Lab (Waves 1–7 Complete) — Twin C++20/Rust Real-Time Engine & Pocket Gates `E3`–`E9`

> **Location:** `dsp-lab/README.md` · `dsp-lab/ROADMAP.md`

With **all seven roadmap waves complete**, **`dsp-lab`** pairs zero-dependency C++20 (`cpp/core/`, ARM NEON/SSE2 `SimdFloat4`, `[[clang::nonblocking]]` RTSan) and zero-dependency Rust (`rust/dsp-core/`, `rt_no_alloc` 0-byte gate) at **`< 1e-7` sample parity** across real-time synthesis, stereo FX, sample zones, sealed offline Pocket kernels, and qualification gates:

- **Channel-Isolated MPE `PolySynth`, 16-Zone `SampleZoneEngine` & 8×8 FDN Stereo FX (Waves 1–4):** 1–7 voice SIMD PolyBLEP unison, ~3 ms anti-click voice stealing, `CC64` sustain, `panic()` vs. `seek_flush()`, `FixedModMatrix<8>`, 12 dB `TptSvf`, 24 dB ZDF Moog `LadderFilter`, `WdfDiodeClipper`, `KarplusStrongString`, `StftProcessor`, **16-zone/16-voice `SampleZoneEngine`** (`[start_frame, end_frame)`, Hermite pitch-ratio, choke groups, explicit `velocity_sensitivity`), **2-in/2-out `DspEffectProcessor`** (`StereoChorus` → `StereoPhaser` → `LookaheadCompressorLimiter` → **8×8 Householder `FdnReverb8`**), and both macOS CoreAudio (`dsp_rt_engine`) and cross-platform Rust `cpal` (`dsp-rt`) real-time hosts.
- **Sealed Offline Resampling, Phase-Vocoder Warping & BS.1770-4 AURAL Kernel (Wave 5):** Zero-`ffmpeg` 28-bit Kaiser 32×256 polyphase sinc resampler (`dsplab_sinc/v1`), 1024-pt transient-reset phase-vocoder time-stretcher (`dsplab_pvoc_transient/v1`), ITU-R BS.1770-4 LUFS + 4× polyphase True-Peak `dBTP` AURAL `measurement` kernel (`dsplab_aural_measure/v1`), and zero-phase `filtfilt` Mid/Side stem EQ (`dsplab_stem_eq/v1`, `> 40 dB` isolation) exposed via `pocket_adapters.py` and `dsp_pocket_cli`.
- **Multi-Timbral Reference Renderer & Glass-Box Pocket Gates `E3`–`E7` (Wave 6):** Exact `fractions.Fraction` step-tempo `dsplab_reference/v1` renderer + dual-backend qualification across **`E3`** closed-form `[0,1] ↔ physical` parameter laws, **`E4`** sample-accurate sub-block event scheduling, **`E5`** channel-isolated MPE (`note_on_ch` / `set_ch_expression` bending two simultaneous MIDI note 60 voices `+12 st` vs `-12 st`), **`E6`** lossless 20-float `DspLabPresetSnapshot` round-trip, and **`E7`** dynamic FX bypass `72 → 0` PDC impulse alignment.
- **Zero-Drift Dual-Clock `MusicalTransport` (`Gate E9`) & Clasp Audition Workbench (Wave 7):** Allocation-free dual-clock transport (`hardware_frames` + integer rational `arrangement_milli_qn`) with bar-quantized accompaniment handoff, live Ch0 human MIDI takeover, and fault-injected XRUN recovery — plus `clasp_gateway.py` (`:8788`) and `adapters/typescript/clasp-bench/` enforcing sealed offline WAV renders before recording human listening verdicts (`dsplab.clasp-listening-report/v1`).

---

## 4. Architectural Comparisons & Clean-Room Boundaries

### 4.1 Intentional Divergence: `Pocket Harmony` vs. `Amadeus + Barry v1.0.0`

| Dimension | `Pocket` + `Harmony-Bench` (+ `dsp-lab` Clasp Bench) | `Amadeus v1.0.0` + `Barry v1.0.0` |
| :--- | :--- | :--- |
| **Pitch & Time Primitives** | Strict Draft 2020-12 `TypedDict` `{step, alter, octave}` and rational `{n, d}` `arrangement_qn` dicts | 4-byte `Copy` Rust $SL_2(\mathbb{Z})$ `Pitch(fifths, octaves)` + `i128` `Rational` timelines & `amadeus-score` v2 DOM |
| **Voicing & Taste Philosophy** | **Evidence-first neutrality:** emits 4 geometric baselines + `no_addition` with `winner_selected: false`; requires sealed WAV render + confirmed human `actor_kind: "human"` verdict | **Proved stylistic & empirical doctrine:** encodes Barry Harris $Q_4$ 6th-Dim rules, hard-masked `barry-ml` Markov sidecar, GTTM reduction, and a 32-work 4-Century *Theory of Theories* Monograph |
| **Audition & Collaboration** | Deterministic timestamp-free `DOUBLE` WAV (`epiano_rhodes_trio_v1` or `dsplab_reference/v1`) streamed via HTTP `206` Clasp | `49.8 KB` 6-bus 32-voice real-time WASM `AudioWorklet` v2, `< 2 KB/s` WebRTC symbolic MIDI 2.0 Jam Room (`jam.html`), 60 FPS GUI CLAP/VST3 plugins + `MTS-ESP`, and `< 15 MB` Tauri v2 |
| **Agentic MCP Surface** | `pocket-mcp` (**236 tools**) governing audio bytes, `.aural` stores, Chalk transcription, ALS/render/delivery gates, Live 12 & crates | `amadeus-mcp` (**10 tools**) + `barry-mcp` (**10 tools**) providing zero-hallucination symbolic verification & X-Ray |

### 4.2 Three Complementary Tiers of DSP & License Isolation

- **Hard Real-Time & Qualification Kernels (`dsp-lab` Waves 1–7):** `0` heap allocations on audio callbacks (`RTSan` + `rt_no_alloc`), `< 1e-7` C++20/Rust parity, channel-scoped MPE, 8×8 FDN FX, 16-zone sampler, dual-clock `E9` transport, and sealed Kaiser sinc/pvoc/BS.1770-4 kernels.
- **Physical Sound-Design, Optimization & Plugin Lab (`kiln v0.5.0`, `MIT`):** 11 zero-sample physical/waveguide/formant engines, 5-stem ensemble mix critic, CMA-ES target-WAV patch matching, Vital ↔ Serum 2 translation, `.sfz` v2 baking, `< 3 ms` `AudioWorklet`, zero-dep Rust `KilnSynth.clap`/`.vst3`, and 11-tool `kiln-mcp`.
- **Provenance-Sealed Recording & DAW Workflows (`pocket` + `AURAL`, `AGPL-3.0 + Apache-2.0`):** Byte-addressed `.aural` SQLite editions, `Chalk` multi-stem reconciliation, non-destructive stem carving, supervised Ableton Live 12 trials/promotions, and `MIT` zero-build `pocket-apps` decoupled cleanly across `Clasp`'s HTTP loopback boundary (`LICENSE-EXCEPTION.md` exempts all user music).
