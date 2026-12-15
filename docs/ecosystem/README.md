# The Musical Ecosystem: Architecture & Tool Suite Reference

> [!NOTE]
> **In brief.** This guide documents our seven-part musical software ecosystem — **`AURAL`**, **`pocket`**, **`pocket-apps`** (over **`Clasp`**), **`amadeus`**, **`barry`**, **`kiln`**, and **`dsp-lab`** — explaining what each project owns, what it deliberately refuses to do, and how all seven compose cleanly across standard audio, MIDI, notation, and preset formats without cross-repo code entanglement or copyleft leaks.
>
> **Visual Companions:** Open [`index.html`](./index.html) for the interactive pan/zoom/drill-down & Web Audio studio, or [`musical-ecosystem-architecture-atlas.pdf`](./musical-ecosystem-architecture-atlas.pdf) for the static 8-sheet landscape architectural blueprint PDF (with external system integration placeholders).

---

## 1. Executive Overview & Why All Seven Fit Together

Modern music software usually collapses everything into one opaque monolith: audio bytes get confused with song titles, sample frames blur into musical bars, algorithmic guesses overwrite human edits, and sound synthesis is trapped behind closed plugin binaries.

Our musical ecosystem takes the opposite approach. It decomposes musical computing into **seven focused, composable layers** spanning two complementary hemispheres connected by open, content-addressed or standard interchange artifacts:

1. **Hemisphere A — Recording Evidence, Provenance & Studio Workflows (`AURAL` → `pocket` → `Clasp` → `pocket-apps`)**
   Treats recorded audio bytes, multi-clock coordinates, and human listening verdicts as immutable, auditable evidence. Everything is non-destructive, schema-validated, and exposed identically to Python scripts, CLI users, AI agents (`pocket-mcp`), and zero-build local browser workbenches (`pocket-apps`).
2. **Hemisphere B — Algebraic Music Theory, Jazz Doctrine, Physical Sound Design & Real-Time DSP (`amadeus` → `barry`, `kiln`, `dsp-lab`)**
   Clean-room, permissively licensed (`MIT` / `Apache-2.0`) engines built from mathematical and physical first principles: exact $SL_2(\mathbb{Z})$ pitch lattices, formally proved Barry Harris $Q_4$ harmonic geometry, zero-sample modal/formant instrument synthesis with quantitative ear-critique, and allocation-free C++20/Rust real-time synthesis verified to `< 1e-7` cross-language sample parity.

### Why `dsp-lab` Belongs in This Ecosystem

`dsp-lab` completes the vertical stack at the **real-time sample-processing floor**:

- **`amadeus` & `barry` generate expressive symbolic & microtonal control streams** (Standard MIDI, Microtonal MPE pitch-bend streams within `±0.35` cents, and CLAP/VST3 MIDI-FX note transforms) that need a real-time, MPE-capable audio engine — exactly what `dsp-lab`'s zero-allocation `PolySynth` (`setNoteExpression` across pitch bend, timbre, and pressure) and JUCE 8 AU/VST3/CLAP plugin provide.
- **`amadeus-worklet` shares `dsp-lab`'s real-time WASM DNA**, running zero-allocation Rust DSP inside browser `AudioWorklet` threads.
- **`kiln` and `pocket` handle offline DSP with different goals**: `kiln` runs rich NumPy/SciPy physical-modeling graphs (`foley_morph`, `hand_drums`, `velocity_rhodes`, `vocal_pad`, `techno_kick`) for iterative sound design and Multi-Res STFT self-critique, while `pocket` wraps provenance-sealed offline adapters (`libsoxr`, `librubberband`, zero-phase Butterworth stem carving). `dsp-lab` explores what happens when synthesis and nonlinear analog modeling (PolyBLEP SIMD unison, 4-pole ZDF Moog ladder filters, Wave Digital Filter diode clippers, Karplus-Strong waveguides, overlap-add STFT FX) must run under **hard real-time audio-thread constraints** (`0` heap allocations verified by Rust `rt_no_alloc` and Clang `RTSan`).

```mermaid
flowchart TB
    subgraph HemB["Hemisphere B · Symbolic Theory, Jazz Doctrine, Physical Sound & Real-Time DSP (MIT / Apache-2.0)"]
        AM["Amadeus (Rust / Py / WASM / CLAP)\nSL2(Z) Pitch Lattice · Rational Score IR\nCounterpoint · PS13s1 Speller · MPE"]
        BA["Barry (Rust / Py / WASM / CLAP)\nBarry Harris Q4 Hypercube · 6th-Dim\nMonk X-Ray · PCFG/Weimar · 8 Jazz Apps"]
        KI["Kiln (Python · MIT)\n5 Zero-Sample Physical/Modal/Formant Engines\n.vital JSON · Serum 2 Host · Multi-Res STFT Eval"]
        DL["DSP-Lab (C++20 + Rust + WASM + JUCE 8)\n<1e-7 Parity · Zero-Alloc RT · SIMD PolyBLEP\nZDF Ladder · WDF Clipper · MPE PolySynth"]
        AM -->|"Strict one-way dependency\n+ Dual-Lens head-to-head"| BA
        AM -.->|"MPE MIDI & C-ABI\nAudioWorklet patterns"| DL
        BA -.->|"10-Ch Web MIDI &\nCLAP/VST3 MIDI-FX"| KI
        BA -.->|"Live MIDI / MPE"| DL
    end

    subgraph Bridge["Zero-Coupling Standard Artifact & Protocol Seam"]
        ART["24-bit / Float64 WAV (SHA-256) · Standard & MPE MIDI (.mid) · MusicXML 4.0 / **kern / irealb://\n.vital 1.5.5 JSON · dsplab.preset/v1 · Ableton Live 12 (.als) · Portable .aural SQLite"]
    end

    subgraph HemA["Hemisphere A · Recording Evidence, Provenance & Local Studio Apps"]
        AU["Layer 1 · AURAL (pocket.aural/v1)\nPortable SQLite Recording Evidence\nSHA-256 Identity · [start_frame, end_frame)\n4 Basis Kinds · 30 Providers"]
        PK["Layer 2 · Pocket (AGPL-3.0 + Apache-2.0)\n152 Strict Capabilities · 211 MCP Tools\nPeek · Thread · Stitch · Baste · Pipette\nWeave · Whisker · Shuttle · Harmony · Stems"]
        CL["Layer 3 · Clasp (pocket.clasp/v1)\n127.0.0.1 Schema-Validated Loopback Gateway\nCSRF + Path Guards + Audit Log"]
        PA["Layer 4 · Pocket-Apps (MIT · Zero-Build ES Modules)\naural-lens · harmony-bench · stem-bench\npad-kit · explorer · audio-check"]
        AU -->|"Immutable evidence editions"| PK
        PK -->|"Draft 2020-12 JSON contracts"| CL
        CL -->|"ClaspClient (/clasp/v1/client.mjs)"| PA
    end

    KI ==>|"24-bit WAV + manifest.json + .vital"| ART
    DL ==>|"Rendered WAV + dsplab.preset/v1"| ART
    AM ==>|"SMF/MPE MIDI + MusicXML + **kern"| ART
    BA ==>|"Arrangements + MIDI + Charts"| ART
    ART ==>|"Ingest, hash, analyze, slice & assemble"| AU
    ART ==>|"Material import & set building"| PK
```

---

## 2. Master Ecosystem Roster

| Project | Primary Role | Languages & Targets | Scale & Surface | License |
| :--- | :--- | :--- | :--- | :--- |
| **[AURAL](https://github.com/rpalermodrums/pocket/blob/main/docs/aural.md)** | Layer 1 portable SQLite recording evidence format (`pocket.aural/v1`) & analysis engine | Python (`numpy`, `scipy`, `soundfile`, `sqlite3`) | 5 SQLite tables, 17+ evidence layers, 3 build profiles (`musical`, `signal`, `dj_prep`), **30 providers** | `AGPL-3.0-only AND Apache-2.0` |
| **[Pocket](https://github.com/rpalermodrums/pocket)** | Layer 2 composable musical toolkit for recordings, MIDI, harmony, Ableton Live 12 & crates | Python `>=3.11`, CLI (`pocket`), stdio MCP (`pocket-mcp`), Max for Live (`.amxd`), Swift/FFmpeg helpers | **152 strict capabilities**, **211 MCP tool registrations**, 8 named signature tools + 2 loopback pages | `AGPL-3.0-only AND Apache-2.0` *(user music exempt)* |
| **[Pocket-Apps](https://github.com/rpalermodrums/pocket-apps)** *(+ Clasp)* | Layer 4 zero-build local studio micro-apps mounted over Pocket's Layer 3 `Clasp` gateway | Vanilla HTML5, CSS3 (`pocket-ui.css`), ES Modules, 2D `<canvas>`, Web Audio API | **6 micro-apps** (`aural-lens`, `harmony-bench`, `stem-bench`, `pad-kit`, `explorer`, `audio-check`) | `MIT` |
| **[Amadeus](../../README.md)** | Doctrine-neutral algebraic music theory, hierarchical score IR, codecs & microtonal MPE | Rust (`#![forbid(unsafe_code)]`), PyO3 (`amadeus-music`), WASM/TS (`@rpalermodrums/amadeus`), AudioWorklet, `nih-plug` CLAP/VST3 | **9 Rust crates**, 14 CLI commands, 23 Python functions, 2 browser studios | `MIT OR Apache-2.0` |
| **[Barry](https://github.com/rpalermodrums/barry)** | Rule-complete Barry Harris harmonic/melodic jazz superset & live practice companion | Rust (`barry -> amadeus`), PyO3 (`barry-harmony`), WASM/TS (`@rpalermodrums/barry`), Strudel bridge, `nih-plug` CLAP/VST3 | **5 Rust crates** (25 core modules), 23 CLI commands, **8 browser jazz apps**, 10-Ch Web MIDI | `MIT OR Apache-2.0` |
| **[Kiln](https://github.com/rpalermodrums/kiln)** | Zero-sample physical, modal, formant & hybrid VST/open-synth sound-design laboratory | Python (`numpy`, `scipy`, `soundfile`), Vital 1.5.5 JSON emitter, optional `pedalboard` Serum 2 host | **5 synthesis engines**, 4 `.vital` presets, Multi-Res STFT `kiln.eval`, dark-studio `kiln room` HTML | `MIT` *(GPL `pedalboard` isolated to optional `[vst]`)* |
| **[DSP-Lab](https://github.com/rpalermodrums/dsp-lab)** | Polyglot real-time vs. offline DSP engine & strict audio-thread safety laboratory | C++20 (SIMD NEON/SSE2, CoreAudio, JUCE 8 AU/VST3/CLAP), Rust (`dsp-core`, FFI, WASM), Python `ctypes`, TS SAB AudioWorklet | Twin C++20 & Rust cores (`< 1e-7` parity), 4 factory `dsplab.preset/v1` patches, Clang `RTSan` + `rt_no_alloc` | Clean-room workspace *(zero-dep cores)* |

---

## 3. Deep Dive by Project

### 3.1 AURAL (`pocket.aural/v1`) — Portable Recording Evidence Backbone

> **Location:** [`pocket/docs/aural.md`](https://github.com/rpalermodrums/pocket/blob/main/docs/aural.md) · [`pocket/docs/aural-format.md`](https://github.com/rpalermodrums/pocket/blob/main/docs/aural-format.md) · [`pocket/docs/aural-analysis.md`](https://github.com/rpalermodrums/pocket/blob/main/docs/aural-analysis.md)

An `.aural` file is a single, self-contained **SQLite database** (`PRAGMA application_id = 1096110657`) pinned permanently to one audio file's complete **SHA-256 byte hash**, native sample rate, channel count, and total integer frame count. All temporal spans are half-open integer frame intervals `[start_frame, end_frame)` — eliminating floating-point drift across tools.

#### The Five SQLite Tables
1. **`meta`**: `source.sha256`, `source.sample_rate`, channel count, total frames, `recording_id`, parent edition lineage, and embedded `pocket.aural-vocabulary/v1`.
2. **`layers`**: Registered layer names (`signal.window`, `rhythm.grid`, `harmony.chord`, etc.) and `max_span` bounds for fast indexed range queries.
3. **`coverage`**: Exact `[start_frame, end_frame)` intervals analyzed by each `(layer, producer)` so unanalyzed regions are never confused with musical silence.
4. **`documents`**: Complete embedded JSON documents (full Peek crop payloads, `pocket.aural-score/v1` polyphonic scores, stem/note manifests).
5. **`records`**: Millisecond-queryable time-indexed JSON rows enforcing SQLite `CHECK(basis IN ('measurement', 'hypothesis', 'authored', 'listener'))`.

#### Four Strictly Separated Basis Kinds
| Basis | Meaning | Examples in `.aural` | Can Auto-Edit? |
| :--- | :--- | :--- | :---: |
| **`measurement`** | Repeatable physical/signal facts | File SHA-256, BS.1770-4 K-weighted LUFS, `true_peak_dbtp`, 100 ms 5-band power (`sub`, `low_mid`, `presence`, `brilliance`, `air`), stereo correlation, spectral-flux attacks | No |
| **`hypothesis`** | Algorithmic/model readings that may compete | `1x`/`1/2x`/`2x`/`4:3` pulse grids, tempo-fold autocorrelation warnings, split-register Brown-Puckette CQT/VQT jazz chords (`jazz_v1`), Basic Pitch notes | **Never** (`false`) |
| **`authored`** | Explicit human or score declarations | `"This frame is Bar 1 Beat 1"`, attached `pocket.aural-score/v1` polyphonic notation, rehearsal marks, key signatures | Explicit new edition |
| **`listener`** | Human listening notes pinned to frames | Frame-timed feedback, mix masking notes, vocal collision observations (`actor_kind: "human"`) | Explicit new edition |

#### Highlighted Capabilities Among AURAL's 30 Providers
- **Build & Live Capture:** `aural_build` (`musical`, `signal`, and single-pass `dj_prep` profiles), `aural-live-capture` (journals live `f32le` stdin streams with explicit `x.pocket.live_gap` dropout tracking), `aural_live_read`, and `aural_live_seal`.
- **Groove, Tempo Folds & Phase Parity:** `aural_tempo_summary`, `check_tempo_fold_sanity`, `detect_tempo_fold_autocorr` (`0.75x`, `1.0x`, `1.333x`, `1.5x`, `5:8` metric aliasing detection), `aural_groove_feel` (`four_on_floor_score`, `1.4–9 kHz` `triplet_ratio`, `brightness_db`), `score_bar1_beat1_parity`, `verify_kick_step0_lock`, `compute_beat_locked_warps`, and `compute_zero_phase_grid_lock`.
- **Split-Register Jazz Harmony & Multi-Source Audits:** `aural_enrich(harmony_profile="jazz_v1")` separates bass (`36.7–130.8 Hz`) from HPSS-filtered upper voicings (`164.8–2637 Hz`) across 144 extended templates with slash-bass detection; `aural_compare_editions` runs bar-by-bar sibling diffs; `aural_layer_audit` checks overdub phase/crowding; `aural_handoff` & `aural_handoff_batch` measure 4-band cross-deck transitions, `<150 Hz` kick-flam lag, and 0.5 s vocal collision cells.
- **Polyphonic Score & Core Bridges:** `aural_score_attach` / `aural_score_export` (`.mid`, `.abc`, `.musicxml`), `aural_passage_attach` / `aural_passage_search`, and bidirectional Pocket Core bridges (`aural_to_material` ↔ `material_to_aural_score`).

---

### 3.2 Pocket (`pocket-music`) — The Composable Musical Toolkit for Agents

> **Location:** [`pocket/README.md`](https://github.com/rpalermodrums/pocket/blob/main/README.md) · [`pocket/docs/architecture.md`](https://github.com/rpalermodrums/pocket/blob/main/docs/architecture.md) · [`pocket/docs/concepts.md`](https://github.com/rpalermodrums/pocket/blob/main/docs/concepts.md)

Pocket exposes **one Python implementation through three identical doors**: Python library calls (`pocket_music.*`), CLI commands (`pocket <hyphen-cmd> --spec ...`), and local stdio MCP tools (`pocket-mcp`, **211 registered tool names** wrapping **152 strict public capabilities** + selection/Live providers and compatibility aliases).

#### Pocket's Five Non-Negotiable Invariants
1. **A recording is its bytes** (`identify_audio` complete-file SHA-256), never a filename or streaming URI.
2. **Every clock has a name**: integer source frames `[start_frame, end_frame)`, source seconds, rational `arrangement_qn` (`{"n": 5, "d": 2}`), `onset`, `pulse`, `bar_one`, `phrase_start`, and distinct timeline `occurrence` IDs never collapse implicitly.
3. **Evidence stays separated**: saved `.als` sets describe **control intent**, rendered WAVs establish **output audio**, and only human listening establishes a **musical verdict**.
4. **Immutability & zero implicit DSP**: every write creates a fresh path or content-addressed artifact (`store_root/artifacts/<sha256>/`) with idempotent request journals (`requests/<request_id>/`). Zero hidden fades, normalization, dither, resampling, or crop expansion.
5. **Structured refusals**: out-of-profile requests fail cleanly with `pocket.error/v2` or `pocket.error/v3` corrective `hint` payloads.

#### Pocket's Signature Named Tools & Domain Suites

| Tool / Suite | Legacy Alias | Exact Responsibility |
| :--- | :--- | :--- |
| **`Peek`** | `track-map` / `analyze_region` | Zero-file, read-only inspection of one bounded passage (`<= 600 s`): RMS/peak, spectral-flux attacks, competing pulse grids, half/double tempo alternatives, 8 s drift, circular band phase modes, unresolved bar rotations, 4 s chroma, and repeated textures. |
| **`Thread`** | `set-map` / `inspect_set` | Offline reader for saved Ableton Live 12 `.als` projects: inventories tracks, clips, SampleRefs, warp markers, devices, EQ8, and automation; converts arrangement beats ↔ inward integer source frames with `0.1`-sample boundary snap logging. |
| **`Stitch`** | `lab` / `create_trial` | Cuts exact `DOUBLE`-WAV comparison excerpts with zero fades/gain; records variant/frame-scoped listener feedback; prepares relocated Ableton Live native trial projects (`pocket.native-trial/v2`) and attaches supervised Live float-WAV renders. |
| **`Baste`** | *(0.4 canonical)* | Momentary, strictly read-only observation (`pocket.live-observation/v1`) of an open (even unsaved) Ableton Live 12 Suite session via a generated Max for Live device (`Baste.amxd`) over bearer-authenticated IPv4 loopback. Releases every `LiveAPI` handle immediately after reading. |
| **`Pipette`** | *(0.4 canonical)* | Promotes an explicitly `keep`-attributed Stitch v2 native trial + verified render into a brand-new collected Ableton project (`promoted.als`, `Samples/`, `evidence/`, `lineage.json`), rewriting *only* declared dependency hints and validating via `Thread`. |
| **`Weave`** | `workshop` / `plan_set_routes` | Proposes 1–8 ordered crate routes from a sealed `Record Bag` and brief (`warm_up`, `peak_time`, `after_hours`, `open`), keeping a deterministic annotation-fit baseline alongside seeded creative perturbations (`0.004 + 0.035 * creativity²`). |
| **`Whisker`** | `on-deck` / `session_options` | Live next-record suggestion engine across three lanes (`hold`, `lift`, `left_turn`) with explicit reasons, unknowns, tempo options, and groove-chapter clustering (`cluster_groove_chapters`) inside a CAS revision-checked shared session (zero network/inference in the loop). |
| **`Shuttle`** | *(experimental)* | Supervised macOS crate improvisation bridge for Serato DJ Pro 5.0.0 + Pioneer DDJ-FLX4: APFS-clones crate state, reads deck/OCR + 48 kHz virtual audio levels, consults `Whisker`, and executes single revision-checked moves with instant physical FLX4 MIDI takeover revocation. |
| **Musical Context & Practice Review** | — | Step-tempo maps (`musical_time`), multi-anchor context resolution (`context_create`/`resolve`), non-destructive slips (`context_edit`), lossless `browser-pcm16-original-rate/v1` previews, and loopback `pocket practice-review` writing human `pocket.practice-feedback/v2` reports. |
| **Harmony, MIDI & Playable Materials** | — | Rational-time progressions (`harmony_progression_*`), 4 deterministic voicing profiles (`harmony_voicing_propose`, `winner_selected: false`), pure-Python `epiano_rhodes_trio_v1` reference synth, enharmonic MIDI material DAGs, MPE channel plans, and integer-frame sample zones (`playable_export` for Live 12.4.7 Drum Racks). |
| **Stems, Offline DSP & Set Builder** | — | Zero-phase Butterworth + Mid/Side EQ carver (`stem_extract_eq`), isolated offline Meta SAM Audio runner (`stem_separate_sam`), explicit `catmull_rom_cubic/v1` / `libsoxr_28bit/v1` / `librubberband_mixed_formant/v1` adapters, and declarative offline `.als` DJ-set assembly (`set_build_als`) across 9 four-band transition styles. |
| **Optional Bridges** | — | Single-URL archival `yt-dlp`+`ffmpeg` `Acquisition` (`ready_as_requested_recording: false`), catalog-only `Spotify Bridge` (`model_input_allowed: false`), and offline SHA-verified 512-D LAION CLAP `Local Music Embeddings`. |

---

### 3.3 Pocket-Apps & Clasp (`pocket.clasp/v1`) — Local Studio Workbenches

> **Location:** [`pocket-apps/README.md`](https://github.com/rpalermodrums/pocket-apps/blob/main/README.md) · [`pocket-apps/shared/pocket-ui.css`](https://github.com/rpalermodrums/pocket-apps/blob/main/shared/pocket-ui.css)

`pocket-apps` (`MIT`) delivers **Layer 4** of the Pocket architecture: **six zero-build, zero-CDN local browser micro-applications** served by Pocket's **`Clasp`** (`pocket clasp --workspace ./music --apps-dir ./pocket-apps/apps --port 0`) loopback gateway on `127.0.0.1`.

Every app is pure HTML5, CSS3 (`pocket-ui.css` archival paper/ink/terracotta palette with botanical-green `measurement`, ochre `hypothesis`, plum `authored`, and teal `listener` pills), 2D `<canvas>`, Web Audio, and native ES Modules importing only `/clasp/v1/client.mjs` (`ClaspClient`). Clasp enforces Draft 2020-12 strict schema validation, CSRF tokens (`X-Pocket-CSRF`), `Content-Security-Policy: default-src 'self'`, workspace root containment, and HTTP `206 Partial Content` media streaming.

| Micro-App | Badge | Studio Workflow & Interactive Canvas | Key Pocket Providers Invoked |
| :--- | :---: | :--- | :--- |
| **[`aural-lens`](https://github.com/rpalermodrums/pocket-apps/blob/main/apps/aural-lens/index.html)** | Official | Build (`signal`/`musical`/`dj_prep`), inspect, validate, and diff `.aural` files. 190 px 2D canvas plots low-end dropouts, RMS + sub energy bars, rhythm ticks, and chord spans synced to SHA-256 byte-matched `<audio>` seek. | `aural_build`, `aural_inspect`, `aural_validate`, `aural_query`, `aural_tempo_summary`, `aural_cue_candidates`, `aural_compare_editions`, `identify_audio` |
| **[`harmony-bench`](https://github.com/rpalermodrums/pocket-apps/blob/main/apps/harmony-bench/index.html)** | Official | Sketch rational-time progressions (3 presets + custom spans), compare all 4 deterministic voicing profiles (`winner_selected: false`) on a 220 px spelled-note piano-roll canvas, stream `epiano_rhodes_trio_v1` reference renders, and submit confirmed human `practice-feedback/v2` reports. | `harmony_progression_create`, `harmony_voicing_propose`, `musical_time`, `material_query`, `midi_reference_render`, `practice_preview`, `midi_reference_compare`, `practice_feedback` |
| **[`stem-bench`](https://github.com/rpalermodrums/pocket-apps/blob/main/apps/stem-bench/index.html)** | Official | 3-tab non-destructive DSP workbench: (1) Zero-phase Butterworth + Mid/Side EQ stem carver with live 20 Hz–20 kHz log-frequency response canvas; (2) `catmull_rom_cubic` / `libsoxr_28bit` resampler & `librubberband` pitch-locked warp; (3) isolated local SAM Audio separation + A/B player grid. | `inspect_dsp_capabilities`, `identify_audio`, `stem_extract_eq`, `resample_audio`, `warp_audio`, `stem_model_inspect`, `stem_separate_sam` |
| **[`pad-kit`](https://github.com/rpalermodrums/pocket-apps/blob/main/apps/pad-kit/index.html)** | Official | Slice recordings on exact integer `[start_frame, end_frame)` zones over a 170 px waveform canvas (`Click` start / `Shift+Click` end), play pads live via Web Audio or keys `1`–`8`, program a 16-step rational `onset_qn` sequencer, apply optimistic-concurrency shifts, and export Live 12.4.7 Drum Rack packages. | `identify_audio`, `sample_material_create`, `sample_material_query`, `sample_material_transform`, `playable_export` |
| **[`explorer`](https://github.com/rpalermodrums/pocket-apps/blob/main/apps/explorer/index.html)** | Official | Live developer workbench: filter all installed providers by domain/read-only policy, inspect Draft 2020-12 schemas, auto-generate test payloads, run calls via Clasp, inspect `pocket.error/v3` hints, copy `ClaspClient` snippets, and audit recent gateway traffic. | `clasp.info()`, `clasp.providers()`, `clasp.providerSchema()`, `clasp.audit()`, plus any allowed provider |
| **[`audio-check`](https://github.com/rpalermodrums/pocket-apps/blob/main/apps/audio-check/index.html)** | Example | Minimal ~50-line starter template demonstrating how anyone can author and mount a custom Clasp micro-app (`--app-dir`) to inspect `identify_audio` SHA-256 receipts and stream workspace audio. | `identify_audio` |

---

### 3.4 Amadeus (`amadeus`) — Algebraic Music Theory & Multi-Target Score Core

> **Location:** [`amadeus/README.md`](../../README.md) · [`amadeus/SPEC.md`](../../SPEC.md)

Named after Wolfgang Amadeus Mozart, **`amadeus`** (`MIT OR Apache-2.0`, `#![forbid(unsafe_code)]`) is a pure-Rust, zero-OS-dependency single source of truth for general music theory, score representation, notation codecs, and microtonal synthesis — compiled identically to Rust, Python (`amadeus-music`), WebAssembly (`@rpalermodrums/amadeus`), zero-allocation `AudioWorklet`, and native **CLAP + VST3** DAW plugins.

#### Core Mathematical & Algorithmic Foundations
- **$SL_2(\mathbb{Z})$ Spelled Pitch Lattice (`pitch.rs`):** Represents `Pitch { fifths: i16, octaves: i16 }` and `Interval { fifths: i16, octaves: i16 }` as 4-byte `Copy` structs (`C0 = (0, 0)`). Using the unimodular matrix $\det = +1$ bijection:
  $$\begin{pmatrix} s \\ d \end{pmatrix} = \begin{pmatrix} 7 & 12 \\ 4 & 7 \end{pmatrix} \begin{pmatrix} f \\ o \end{pmatrix}$$
  chromatic semitones $s$, diatonic steps $d$, letter names, unbounded accidentals, and 12-TET MIDI (`7f + 12o + 12`) resolve in $O(1)$ integer arithmetic with zero lookup tables and property-tested abelian group laws.
- **Complete Post-Tonal & Serial Algebra (`pcset.rs`):** 12-bit `PCSet(u16)` chroma bitmask with prime form, interval-class vector `[u8; 6]`, all **224 Allen Forte set classes**, all **23 Z-related pairs**, Morris `M5`/`M7` multiplication, $K$/$Kh$-complexes, and 12×12 `ToneRow` serial matrices.
- **Exact Rational Time & Dual-Layer Score IR (`rhythm.rs` + `amadeus-score`):** Normalized `Rational { num: i64, den: i64 }` timelines paired losslessly with a hierarchical notation DOM (`Score -> Part -> Measure -> Voice -> ScoreItem`) handling cross-barline `TieKind` splitting and resolution.
- **Dialect-Aware Harmony, Viterbi Solvers & Historical/Microtonal Tunings:**
  - David Meredith **`PS13s1`** contextual MIDI pitch speller and 24-state **Viterbi local key-modulation tracker**.
  - Explicit **`Dialect::{Classical, Jazz}`** (resolving `I6` first-inversion triad vs. major 6th chord), augmented 6ths (`It+6`, `Fr+6`, `Ger+6`), Neapolitan `N6`, and Neo-Riemannian `P/L/R/N/S/H` Tonnetz BFS paths.
  - Polynomial **Viterbi DP progression voice-leader**, **Fux 1st/2nd/4th Species Counterpoint solver**, and **Baroque Figured Bass SATB realizer** (0 parallel 5ths/8ves).
  - Full `TuningSystem` trait: 12-TET, $N$-EDO, spelled **19-EDO & 31-EDO**, Pythagorean, **5-Limit Just Intonation**, Quarter-Comma Meantone, Werckmeister III / Vallotti / Kirnberger III, and **Scala `.scl` + `.kbm`**.

#### The Nine Amadeus Crates
- **`amadeus-core`**: 15-module pure-Rust algebraic theory engine.
- **`amadeus-score`**: Hierarchical notation DOM ↔ flat `Timeline` converter.
- **`amadeus-io`**: Pure-Rust codecs for Standard & **Microtonal MPE MIDI** (`±0.35` cents), **MusicXML**, **Humdrum `**kern`**, **DCML RomanText (`.rntxt`)**, **LilyPond (`.ly`)**, and **WAV**.
- **`amadeus-audio`**: Zero-asset Chebyshev/FM polyphonic studio synth (7 patches: Rhodes, Warm Piano, Upright Bass, Tenor Sax, Muted Trumpet, Jazz Guitar, Vibraphone + 4 drum grooves + optional `.sf2` SoundFont2 & `rodio` playback).
- **`amadeus-worklet`**: Zero-dependency, zero-allocation C-ABI Rust→WASM 16-voice real-time `AudioWorklet` synth (`note_on_hz` microtonal support, requires **no `COOP`/`COEP` headers**).
- **`amadeus-plug`**: Native `nih-plug` **CLAP + VST3** MIDI-FX plugin (Diatonic Triad, Evans Rootless Jazz 7th, Neo-Riemannian P/L/R, and real-time Microtonal MPE).
- **`amadeus-cli`**: 14-subcommand CLI (`chord`, `play`, `play-prog`, `voice-lead`, `fret`, `find-key`, `analyze-prog`, `scale`, `detect`, `analyze-file`, `tonnetz`, `figured-bass`, `pc-set`, `tone-row`, `spell`).
- **`amadeus-py`** & **`amadeus-wasm` (`packages/amadeus-ts`)**: Native Python `abi3` wheel and TypeScript SDK + 2 browser studios (`demo/index.html`, `demo/lab.html`).

---

### 3.5 Barry (`barry`) — Barry Harris Harmonic & Melodic Jazz Superset

> **Location:** [`barry/README.md`](https://github.com/rpalermodrums/barry/blob/main/README.md) · [`barry/docs/decisions.md`](https://github.com/rpalermodrums/barry/blob/main/docs/decisions.md) · [`barry/docs/future-vision.md`](https://github.com/rpalermodrums/barry/blob/main/docs/future-vision.md)

Named after jazz master educator **Barry Harris**, **`barry`** (`MIT OR Apache-2.0`) layers a formally proved, 25-module computational realization of Barry Harris's unified harmonic and melodic system strictly one-way on top of `amadeus` (`barry -> amadeus`), broadened via **ADR-006 ("Barry as Rosetta Lens")** to encompass Thelonious Monk, Bill Evans, Charlie Parker, Miles Davis, John Coltrane, Woody Shaw, 5-Horn Supersax, Impro-Visor PCFGs, and Weimar Jazzomat empirical analysis.

#### Proved Harmonic & Melodic Pillars (`barry-core`)
1. **Chromatic Genesis & The $Q_4 = \{0,1\}^4$ Diminished Hypercube (`genesis.rs`, `lattice.rs`):**
   1 Chromatic Universe $\to$ 2 Whole-Tone Scales ($W_0, W_1$) $\to$ **3 Parent Diminished 7ths** ($D_0, D_1, D_2$) $\to$ 6 Tritones. Fixing a passing diminished chord $D_k$, lowering subset combinations of its 4 chord tones by a half-step partitions the 16 vertices of hypercube $Q_4$ by Hamming weight into:
   - Weight `0`: `1` Parent $\text{dim}7$
   - Weight `1` (lower 1 note): **`4` Dominant 7ths (*"Four Brothers"* tritone/minor-3rd family)**
   - Weight `2` (lower 2 notes): **`4` Minor 6ths** + **`2` $\text{Dom}7\flat5$ chords**
   - Weight `3` (lower 3 notes): **`4` Major 6ths**
   - Weight `4` (lower all 4): `1` Adjacent $\text{dim}7$ ($3 \times 16 = 48$ exhaustively proved vertices in `tests/proofs.rs`).
2. **Bipolar $\{-1, 0, +1\}^4$ Lattice & Monk X-Ray (`theory.rs`):** Generalizes $Q_4$ with `+1` upper neighbor raises and **Thelonious Monk's "Retained Borrow"** (keeping a parent diminished pitch stationary while borrowing its neighbor to create intentional semitone rubs), explaining any 2–10 note voicing (`explain_any_voicing`).
3. **Four 8-Note Scales of Chords, Borrowing & Movement Mini-DSL (`sixth_dim.rs`, `borrowing.rs`, `movement.rs`):** `Major6Dim`, `Minor6Dim`, `Dom7Dim`, and $T_6$-symmetric `Dom7b5Dim` in `Close`, `Drop2`, `Drop3`, `Drop24`, and Alan Kingstone guitar cycles; *Important Minor* (`m6` on 5th of `V7`) & *Tritone's Minor* (`m6` on `b2` of `V7alt`); 1/2/3-note `borrow`; Viterbi melody harmonizer; and a compact **Movement Mini-DSL** (`eval_movement_pattern`) + official **`@strudel/core` bridge**.
4. **Rhythmic Parity Bebop Engine, PCFG Grammars, Taste Critic & Weimar MLUs:**
   - Verified **half-step parity rules** locking chord tones onto downbeats across odd `{1, 3}` vs. even `{0, 2}` chromatic passing insertions, octave-drop `pivot_arpeggio`, `pattern_5432`, and enclosures.
   - 4 Impro-Visor PCFGs (`BarryBebop`, `BirdParker`, `MilesSpace`, `ColtraneDigital`), live `learn_grammar_from_notes` from player takes, `TasteProfile` critic, and Weimar Jazzomat `MLU` contour/entropy profiler.
5. **Dual-Lens Head-to-Head Studio (`dual_lens.rs`):** Runs `amadeus` (Roman numerals, Berklee chord-scales, Neo-Riemannian `PLR`, Tymoczko $L_1$) side-by-side against `barry` (6th-Dim, 3 Parents, `ii→V` dominant collapse, Rosetta) bar-by-bar on any score, classifying bars as `Convergent`, `BarryCollapse`, or `AmadeusInsight`.
6. **Multi-Target Delivery:** `barry-cli` (23 subcommands + `irealb://` & `.ls` chart interop), `barry-py` (single-import `barry-harmony` superset wheel), **`barry-plug`** (`nih-plug` CLAP/VST3 live Drop-2 6th-Dim, Borrow & 5-Horn Supersax harmonizer), **10-Channel Web MIDI Pro Mode**, and **8 interactive browser apps** (`index.html` Monk Studio, `radio.html` Endless Jazz Radio, `practice.html` Live Trading-4s Coach, `dual-lens.html`, `rosetta.html`, `story.html`, `vision.html`, `questions.html`).

---

### 3.6 Kiln (`kiln`) — Zero-Sample Sound-Design & Perceptual Critique Lab

> **Location:** [`kiln/README.md`](https://github.com/rpalermodrums/kiln/blob/main/README.md) · [`kiln/docs/architecture.md`](https://github.com/rpalermodrums/kiln/blob/main/docs/architecture.md) · [`kiln/docs/vision-and-roadmap.md`](https://github.com/rpalermodrums/kiln/blob/main/docs/vision-and-roadmap.md)

**`kiln`** (`MIT`, pure `numpy`/`scipy`/`soundfile` core) solves the open-source gap between blind sound generators and passive audio analyzers by unifying **first-principles physical/modal/formant synthesis**, **open/VST preset authoring**, **objective acoustic self-critique (`kiln eval`)**, and **human ear-audit listening rooms (`kiln room`)**.

Every voice follows a 5-stage physical graph steered by continuous macro/velocity curves:
$$\text{Exciter} \longrightarrow \text{Resonator (Modal / Helmholtz / Formant / FM Tine)} \longrightarrow \text{Nonlinear Stage} \longrightarrow \text{Space \& Analog Drift} \longrightarrow \text{24-bit WAV + Manifest}$$

#### Five Shipped Zero-Sample Synthesis Engines (`kiln.engines`)
1. **`foley_morph` (Macro-Evolving Foley-to-Harmony):** Hardwood/brass clockwork ticks & rain-on-glass micro-taps exciting a seamless 3-stage Q-morph modal bank (kalimba `~55 ms` → glass harp `~420 ms` → cathedral cloud `~1.95 s`), crossfading into a Serum 2 VST3 (or native) warm tape chord cloud.
2. **`hand_drums` (Physical-Modeling Hand Drums):** Articulation-shaped palm/edge impulses through damped modal banks: Djembe Bass with 4 ms delayed `~78 Hz` Helmholtz goblet boom, Djembe Tone, Muted Palm, Conga Open, and `<5 ms` rawhide whip-crack Conga Slap (zero metallic bell ring).
3. **`velocity_rhodes` (Velocity-Expressive Dusty Rhodes / Felt Piano):** One unified patch where MIDI velocity alone drives tine-excursion pickup physics from `18 ms` wool-felt whisper (`pp`, with separate hammer/damper mechanical bus) → glassy `7:1` suitcase bell (`mf`) → attack-only asymmetric Fender Twin pickup bark (`ff`) relaxing into clean sustain.
4. **`vocal_pad` (Sighing Human Vocal Pad):** Band-limited glottal pulse + *pre-formant* breath noise injected before a parallel animated `F1/F2/F3` vowel filter bank morphing `"ahh" → "ohh" → "uhh"`, with micro-detuned choir stagger and downward release pitch sigh.
5. **`techno_kick` (Pure Techno Kicks + Phase-Locked Subs):** Five club archetypes (`berghain_rumble` F1 134 BPM, `detroit_909_sub` G1 132 BPM, `industrial_overdrive` D#1 140 BPM, `hypnotic_dub_sub` E1 128 BPM, `modular_fm_bassline` F#1 136 BPM) using exact cumulative-phase integral handoff and sub-120 Hz mono correlation `>= 0.99`.

#### Synth Hosts, Perceptual Ears & Listening Room
- **`kiln.hosts.vital`:** Zero-dependency generator & validator for playable **Vital 1.5.5 `.vital` JSON presets** (`warm_tape_cloud`, `sighing_vocal_pad` using Vital Formant model `5.0`, `techno_sub_kick`, `dusty_rhodes_bell`) with exact MIDI-semitone cutoffs and quartic-root (`t ** 0.25`) envelope scaling.
- **`kiln.hosts.serum2`:** Reproducible Serum 2 VST3 headless renderer via lazy-imported optional `pedalboard` (`[vst]` extra) with automatic native fallback (`--no-serum2`).
- **`kiln.eval` & `kiln.listening_room`:** Pure NumPy/SciPy `AudioReport` (RMS/peak/crest, `attack_ms`, centroid/rolloff/flatness, harmonicity, `mono_correlation`, 5-band dB aligned with AURAL's vocabulary), `evaluate_velocity_expressiveness`, `auraloss`-style **Multi-Resolution STFT distance** (`fft_sizes=(256, 512, 1024, 2048)` — ready for `pycma` CMA-ES target matching), and zero-CORS dark-studio `index.html` generator (`kiln room`).

---

### 3.7 DSP-Lab (`dsp-lab`) — Polyglot Real-Time Audio Engine & Parity Monorepo

> **Location:** [`dsp-lab/README.md`](https://github.com/rpalermodrums/dsp-lab/blob/main/README.md) · [`dsp-lab/ROADMAP.md`](https://github.com/rpalermodrums/dsp-lab/blob/main/ROADMAP.md)

**`dsp-lab`** implements an identical real-time polyphonic synthesis, analog/physical modeling, and spectral FX architecture side-by-side in **zero-dependency C++20 (`cpp/core/`)** and **zero-dependency Rust (`rust/dsp-core/`)**, verified to **`< 1e-7` sample-level parity** across native macOS CoreAudio, JUCE 8 AU/VST3/CLAP plugins, C-ABI FFI, Python `ctypes`, and cross-origin-isolated `SharedArrayBuffer` browser `AudioWorklet`.

#### Implemented Real-Time Modules & Guarantees
- **Synthesis & MPE Expression:** Anti-aliased `PolyBlepOscillator` (Sine/Saw/Square), 1–7 voice stereo `UnisonOscillator` (golden-ratio phase spread, constant-power pan, 4-lane ARM NEON / SSE2 `SimdFloat4` in C++), release-stage-first voice stealing, compile-time POD `FixedModMatrix<8>`, and per-note **MPE expression** (`pitchBendSemis`, `timbre` ±2 octaves cutoff, `pressure` resonance/gain).
- **Zero-Delay & Wave Digital Analog Modeling:** 12 dB/oct `TptSvf`, 24 dB/oct 4-pole nonlinear ZDF Moog `LadderFilter` (Mystran `tanh` stages), generalized `Oversampler<N>` (`2x`/`4x`), and passive RC + antiparallel diode **`WdfDiodeClipper`** via wave scattering.
- **Physical & Spectral DSP:** Caller-buffered **`KarplusStrongString`** plucked-string waveguide (`FractionalDelayLine`), interpolated `StereoDelay`, and zero-allocation overlap-add **`StftProcessor`** (*Spectral Gate*, *Spectral Freeze*, *Robotize*).
- **Wait-Free Concurrency & Audio-Thread Verification:** Cache-line-padded `SpscRingBuffer<T, N>` & `TripleBuffer<T>`, Rust `DspNode` / zero-cost `Series<A, B>` / dynamic `FxChain`, custom `#[global_allocator]` **`rt_no_alloc` test harness** asserting `0` heap allocations on every render path, and C++ `[[clang::nonblocking]]` + **Clang RealtimeSanitizer (`RTSan`)**.
- **Shared Cross-Target Patch Schema (`dsplab.preset/v1`):** 4 factory JSON presets (`warm_pad`, `acid_lead`, `glass_freeze`, `detuned_brass`) load identically in C++, Rust, Python (`RenderEngine` / `ProcessorChain`), JUCE 8 plugins, and the WebMIDI + `Atomics` oscilloscope browser studio (`#patch=...` URL sharing).

---

## 4. Architectural Comparisons & Clean-Room Boundaries

### 4.1 Intentional Divergence: `Pocket Harmony` vs. `Amadeus + Barry`

`amadeus` and `barry` were intentionally engineered with **zero code or schema coupling** to `pocket` (`ADR-014` & `SPEC.md` Part V) to explore two contrasting philosophies of musical software:

| Dimension | `Pocket` + `Harmony-Bench` | `Amadeus` + `Barry` |
| :--- | :--- | :--- |
| **Pitch & Time Primitives** | JSON-schema `TypedDict` `{step, alter, octave}` (`material_spell`) and reduced rational `{n, d}` `arrangement_qn` dicts | 4-byte `Copy` Rust $SL_2(\mathbb{Z})$ structs `Pitch { fifths: i16, octaves: i16 }` (`O(1)` matrix math) + `Rational { num: i64, den: i64 }` & `amadeus-score` DOM |
| **Voicing & Taste Philosophy** | **Evidence-first neutrality:** `harmony_voicing_propose` emits 4 deterministic baselines + `no_addition` with `winner_selected: false`; never claims musical taste; requires confirmed human listening (`pocket.practice-feedback/v2`) | **Proved stylistic doctrine:** `barry` encodes Barry Harris $Q_4$ 6th-diminished rules, Monk bipolar borrows, Viterbi DP voice-leading, generative bebop PCFGs, and quantitative `TasteProfile` critiques |
| **Audition Synthesis** | Offline pure NumPy/SciPy `midi_reference_render` (`epiano_rhodes_trio_v1` `float64` WAV) streamed via Clasp | Real-time in-process Rust/WASM Chebyshev/FM 7-patch band synth (`amadeus-audio` / `amadeus-worklet`), `.sf2` SoundFonts, 10-Ch Web MIDI, and DAW CLAP/VST3 MIDI-FX |
| **Interchange Bridge** | Exports/imports Standard MIDI (`.mid`), MusicXML 4.0 (`.aural` scores), and WAV | Exports/imports Standard & Microtonal MPE MIDI (`.mid`), MusicXML, `**kern`, `.rntxt`, `irealb://`, `.ls`, and WAV |

### 4.2 Three Tiers of DSP: `DSP-Lab` vs. `Kiln` vs. `Pocket DSP`

| Dimension | `DSP-Lab` | `Kiln` | `Pocket` (`dsp_adapters` & `stem_isolation`) |
| :--- | :--- | :--- | :--- |
| **Execution Domain** | **Hard real-time audio threads** (CoreAudio, AU/VST3/CLAP, `AudioWorklet`) + bit-parity offline bench | **Offline creative sound-design loop** (*Synthesize → `kiln eval` → `kiln room` → Refine → Export Patch*) | **Provenance-sealed recording transformation** (stem carving, resampling, pitch-locked warping) |
| **Memory & Latency Rule** | `0` heap allocations, `0` locks, `0` syscalls after `prepare()` (`RTSan` + `rt_no_alloc`) | Vectorized NumPy/SciPy physical modal/formant arrays + optional headless Serum 2 renders | Immutable file-to-file transforms pinned to input/output SHA-256 receipts; zero implicit DSP |
| **Primary Outputs** | Live stereo audio streams, AU/VST3/CLAP plugins, WASM modules, `dsplab.preset/v1` JSON | 24-bit WAV renders, `manifest.json`, Vital 1.5.5 `.vital` presets, `AudioReport` STFT metrics, listening rooms | New non-overwriting WAV derivatives (`PCM_24` / `DOUBLE`) + content-addressed provenance receipts |

### 4.3 License & Dependency Isolation Matrix

```mermaid
flowchart LR
    subgraph Permissive["Permissive Zone (MIT / Apache-2.0 · Zero Copyleft)"]
        AM2["amadeus\n(MIT OR Apache-2.0)"] --> BA2["barry\n(MIT OR Apache-2.0)"]
        KI2["kiln core\n(MIT · numpy/scipy/soundfile)"]
        PA2["pocket-apps\n(MIT · static HTML/CSS/ESM)"]
        DL2["dsp-lab cores\n(Zero-dep C++20 & Rust)"]
    end

    subgraph OptionalGPL["Strictly Isolated Optional Plugin Targets (GPL-3.0)"]
        PB["spotify/pedalboard\n(kiln[vst] & pocket[dsp] lazy extras)"]
        JU["JUCE 8 VST3/AU target\n(dsp-lab -DDSP_LAB_BUILD_PLUGIN=ON)"]
    end

    subgraph CopyleftEvidence["Evidence & Provenance Core (AGPL-3.0-only AND Apache-2.0)"]
        PK2["pocket + AURAL + Clasp\n(LICENSE-EXCEPTION exempts user music)"]
    end

    KI2 -.->|"Lazy optional import"| PB
    DL2 -.->|"Separate CMake target"| JU
    PA2 -->|"HTTP loopback /clasp/v1 only\n(zero Python imports)"| PK2
```

- **Zero cross-repo code imports** exist between `pocket` (`AGPL-3.0`) and `kiln`, `amadeus`, `barry`, or `dsp-lab`.
- **`pocket-apps` remains clean `MIT`** because browser micro-apps talk exclusively to `Clasp`'s HTTP/JSON loopback boundary (`/clasp/v1/*`) rather than linking `pocket_music`.
- **User creations stay unencumbered**: `pocket`'s `LICENSE-EXCEPTION.md` explicitly exempts user audio, MIDI, `.aural` stores, Ableton projects, and listener reports from AGPL conditions, while `amadeus`/`barry` follow strict clean-room rules (`ADR-014`: zero bundled Real Book or copyrighted melody packs).

---

## 5. End-to-End Quickstart Commands Across the Suite

```bash
# 1. KILN — Synthesize a zero-sample physical/formant instrument, audit metrics & export .vital
cd ./kiln
PYTHONPATH=src python -m kiln.cli render vocal_pad --out ./renders/vocal_pad --room
PYTHONPATH=src python -m kiln.cli eval ./renders/vocal_pad/01_vowel_morph_ahh_ohh_uhh.wav
PYTHONPATH=src python -m kiln.cli export-vital sighing_vocal_pad --out ./presets/sighing_vocal_pad.vital

# 2. AMADEUS & BARRY — Algebraic voice-leading, Barry Harris Q4 hypercube & Dual-Lens comparison
cargo run --manifest-path ./amadeus/Cargo.toml -p amadeus-cli -- voice-lead "Dm9 G13 Cmaj9" --style drop2
cargo run --manifest-path ./barry/Cargo.toml -p barry-cli -- lattice G7
cargo run --manifest-path ./barry/Cargo.toml -p barry-cli -- compare --benchmark giant-steps

# 3. DSP-LAB — Run C++20 & Rust zero-allocation tests and <1e-7 cross-language parity suite
cd ./dsp-lab
(cd rust && cargo test)
node adapters/typescript/web-demo/serve.mjs   # Opens SAB AudioWorklet + WebMIDI + X/Y Pad studio on :8787

# 4. POCKET + AURAL + POCKET-APPS — Build .aural evidence & launch all 6 studio micro-apps over Clasp
pocket identify ./sketch.wav
pocket aural-build --spec '{"audio_path":"./sketch.wav","output_path":"./sketch-musical.aural","profile":"musical"}'
pocket clasp --workspace ./my-music --apps-dir ./pocket-apps/apps --port 0
```
