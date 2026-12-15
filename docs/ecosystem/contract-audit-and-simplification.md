# Musical Ecosystem Contract Audit & Simplification Blueprint

An adversarial, source-verified audit across all seven components of the musical ecosystem — **`AURAL`**, **`pocket`**, **`pocket-apps`**, **`amadeus`**, **`barry`**, **`kiln`**, and **`dsp-lab`** — comparing our stated architectural contracts (`AGENTS.md`, `SPEC.md`, `decisions.md` ADRs, `architecture.md`, `ROADMAP.md`, and ecosystem docs) against what actually runs on `main` today.

> [!IMPORTANT]
> Every finding below was verified directly against source files on disk during the baseline contract audit. Part I surfaces **28 concrete contract violations** grouped by architectural seam; Part II proposes **10 high-leverage simplifications** that cut roughly **35–50% of duplicated surface area** while making the remaining contract dramatically easier to uphold.

> [!TIP]
> **Post-Audit Upstream Resolution Status (`v1.0 GA / v0.5 / Waves 4–7`):** Many of the highest-severity findings cataloged below have since been fixed upstream:
> - **`pocket` (`main` PR #35 + PR #36):** Merged `Clasp` (`pocket.clasp/v1`) and deterministic timestamp-free `DOUBLE` WAV writing onto `main` (eliminating Finding #1's split-brain and timestamped `PEAK` chunks), and added `Chalk` multi-part transcription + AURAL clock reconciliation.
> - **`amadeus v1.0.0` & `barry v1.0.0`:** Shipped 60fps `nih-plug` GUIs with `[16][128]` reference-counted `NoteOff` tracking & `MTS-ESP` Master IPC, bundled `49.8 KB` 6-bus 32-voice `amadeus-worklet` v2 inside `barry`'s 12 offline-PWA studios, added `amadeus-mcp` & `barry-mcp`, and formalized the 32-work four-century clean-room corpus.
> - **`kiln v0.5.0`:** Added `LICENSE`, live bidirectional `PatchSpec` ↔ custom-wavetable Vital 1.5.5 ↔ Serum 2 translation (`kiln translate`), CMA-ES target-WAV inversion (`kiln match`), 11 physical engines, `<3 ms` browser `AudioWorklet`, 11-tool `kiln-mcp`, and zero-dependency Rust `KilnSynth.clap`/`.vst3`.
> - **`dsp-lab` (Waves 4–7):** Fixed channel-isolated MPE (`Gate E5`), added ~3 ms anti-click voice stealing, `CC64` sustain/panic/seek, 16-zone `SampleZoneEngine`, 8×8 Householder `FdnReverb8`, cross-OS Rust `cpal`, sealed 28-bit Kaiser sinc + transient phase vocoder + BS.1770-4 `dBTP` AURAL kernel, Glass-Box Pocket Gates `E3`–`E9`, dual-clock `MusicalTransport`, and `clasp-bench`.

---

## Executive Scorecard

| System | Stated Core Contract | Highest-Severity Gaps Found | Biggest Simplification Lever |
| :--- | :--- | :--- | :--- |
| **`pocket` + `AURAL`** | Byte-addressed audio (`sha256`), immutable experiment dirs, zero implicit fades/norm/resampling/crop expansion, separate evidence tiers, 1:1 CLI/MCP parity | `prepare_pitch_locked_slot_media` unlinks/overwrites WAVs, hashes filenames, & silently falls back to pitch-shifting `np.interp`; mandatory `-1 dBFS` peak norm & `280 Hz` HPF in `stem_isolation.py`; agents can pass `actor_kind="human"`; 59 MCP tools bypass strict schemas & `v3` errors | Collapse **210 MCP tools → ~70** unified strict capabilities, merge **3 trial/promotion generations → 1**, fold `store_root` audio hypotheses into `.aural`, and extract/retire the 8.7k-LOC offline DJ-bounce subsystem |
| **`pocket-apps`** | 6 zero-build browser micro-apps running over `pocket clasp` (`/clasp/v1`) | **Split-brain:** `pocket` `main` has **no `clasp.py`** (`pytest` fails with `ModuleNotFoundError`, masked because `check.yml` never runs `pytest`); `aural-lens` renders every chord as `"[object Object]"` and queries non-existent `"signal.low_end_dropout"` | Merge `feat/clasp-local-gateway`, serve `pocket-ui.css` once from Clasp (deleting 6 committed copies + `sync_shared.py`), and migrate `pocket workspace` & `practice-review` onto Clasp |
| **`amadeus`** | `#![forbid(unsafe_code)]`, 0-alloc AudioWorklet & CLAP/VST3 plugin, `tsify` WASM types, complete Python/TS parity | `amadeus-worklet` uses `static mut ENGINE` + **10 `unsafe` blocks**; `amadeus-plug` allocates `Vec`s on `NoteOn`, cuts shared chord tones on `NoteOff`, & collides MPE channels without RPN MCM; `tsify` is unused (`0` deps) | Move zero-alloc voice engine into `amadeus-audio` (`#![forbid(unsafe_code)]`), drive offline render + worklet from 1 synth, and use a precomputed `128`-key table in `amadeus-plug` |
| **`barry`** | True superset of `amadeus` across Rust/Py/TS, 0-alloc DAW plugin, 14 locked ADRs (VexFlow+Verovio, lockstep publishing, clean-room CC0 contrafacts) | `barry-plug` runs combinatorial `all_borrows()` + brute-force `detect_chords()` + `String` allocs on the RT audio thread; `barry-ts` exports **0 `amadeus` symbols**; `barry/__init__.py` drops 34 compiled functions; `solo_piano.rs` quotes Coltrane's *Giant Steps* melody; VexFlow is absent & Verovio import fails; standalone `cargo metadata` fails without `../amadeus` | Merge `amadeus` + `barry` into **one Cargo/uv/npm workspace**, shrink 4,658-LOC `barry-wasm` monolith to ~400 LOC, and unify the 2 duplicate Viterbi voice-leading engines |
| **`kiln`** | MIT-licensed, declarative `recipes/*.json` separated from engines, deterministic seeded WAVs, 5-band vocabulary aligned with `AURAL`, immutable render dirs | **No `LICENSE` file on disk**; `recipes/*.json` are **never read anywhere in Python** (100% dead decorative files); 5-band edges/names mismatch `AURAL` on every band; `studio_room` switches DSP if `pedalboard` is installed; `kiln render` overwrites files in place; `kiln eval --ref` skips resampling on SR mismatch | Make `PatchSpec` + `recipes/*.json` the actual parameter source for engines & Vital/Serum2 translators, adopt `AURAL`'s exact band table, and enforce content-addressed render subdirectories |
| **`dsp-lab`** | Real-time safe (`0` RT allocs), bit-matched C++20 & Rust cores, MPE + Unison + ZDF Ladder + Spectral Freeze across CLI, Python, WebAudio, & JUCE AU/VST3/CLAP | **No `LICENSE` file** (while linking GPL-3.0 JUCE 8); JUCE plugin drops MPE, Unison, ZDF Ladder, Spectral FX, & `dsplab.preset/v1`; Python `load_preset("glass_freeze.json")` silently drops `spectral_*` keys; MPE keys voices by `midi_note` instead of `channel`; `WdfDiodeClipper`, `KarplusStrong`, `FixedModMatrix`, & `Oversampler<4>` are dead test-only islands | **Drop the duplicate C++20 DSP mirror:** compile a single Rust `dsp-core` to `dsp-ffi` (`cbindgen` C-ABI for JUCE + Python) and `dsp-wasm` (WebAudio), cutting core DSP maintenance by **50%** |

---

## Part I — Where We Are Not Living Up to the Contract

### 1. Cross-Repo Split-Brain & Broken Build Seams

1. **Clasp Split-Brain Between `pocket` (`main`) and `pocket-apps` (`main`):**
   - **Stated contract:** All six micro-apps in `pocket-apps/README.md:4-31` and `pocket-apps/tests/test_apps_integration.py:17-22` require `pocket clasp` (`from pocket_music.clasp import ClaspConfig, ClaspWorkspace, discover_apps_dir, make_clasp_server`) and `/clasp/v1/client.mjs`.
   - **Actual state:** On `pocket` `main` (`5785f89`), `src/pocket_music/clasp.py` **does not exist** (it sits unmerged on `feat/clasp-local-gateway`), and `pocket/docs/architecture.md:47-63` explicitly states *"Layer 3 · Clasp (planned — does not exist yet)"*. Running `pytest` in `pocket-apps` against `pocket` `main` fails immediately at collection with `ModuleNotFoundError: No module named 'pocket_music.clasp'`. This is hidden in CI because `pocket-apps/.github/workflows/check.yml:1-46` never installs `pocket` and never runs `pytest`.
   - **Stranded determinism fix:** Commit `cc509a1` on `feat/clasp-local-gateway` fixes a real content-addressing bug where `libsndfile` `subtype="DOUBLE"` WAV headers embed a wall-clock Unix timestamp `PEAK` chunk in `midi_reference_render.py`; on `main`, `pocket/src/pocket_music/midi_reference_render.py:394-396`, `pocket/src/pocket_music/practice_audio.py:166`, and `pocket/src/pocket_music/practice_envelopes.py:113` still write non-deterministic timestamped `DOUBLE` WAVs.

2. **`barry` Cannot Build Standalone & Hardcodes Cross-Repo Browser Paths (ADR-002 & ADR-013 Violated):**
   - `barry/Cargo.toml:30-34`, `barry/crates/barry-py/Cargo.toml:13-16`, and `barry/crates/barry-wasm/Cargo.toml:15` hardcode relative `../amadeus/crates/...` paths with **no `version` specifiers** (making every crate unpublishable to `crates.io` and breaking `cargo metadata` whenever `barry` is checked out outside a flat sibling layout, such as git worktrees).
   - In the browser demo, `barry/packages/barry-ts/demo/practice.html:369` hardcodes `const WORKLET_WASM_URL = "../../../../amadeus/packages/amadeus-ts/pkg/amadeus_worklet.wasm";` — climbing four directories *above* `barry` into a sibling repo folder that cannot exist on GitHub Pages (violating ADR-002 in `barry/docs/decisions.md:34-37`), while neither `amadeus/packages/amadeus-ts/package.json:8-12` nor `amadeus/.github/workflows/ci.yml:1-79` ever builds `amadeus_worklet.wasm`.
   - **5 of 14 Rust crates are excluded from Cargo workspaces & CI:** `amadeus/Cargo.toml:11-15` excludes `amadeus-py`, `amadeus-worklet`, and `amadeus-plug`; `barry/Cargo.toml:8-11` excludes `barry-py` and `barry-plug`. Neither repo has a single `pytest` or `vitest` test file, and `amadeus/.github/workflows/ci.yml:57-66` references `${{ steps.setup-python.outputs.python-path }}` on a step missing `id: setup-python`.

---

### 2. Real-Time Audio, `#![forbid(unsafe_code)]`, and MIDI Voice-Safety Violations

3. **`amadeus-worklet` Violates the Workspace `#![forbid(unsafe_code)]` Contract:**
   - **Stated contract:** *"Single `#![forbid(unsafe_code)]` Rust single source of truth"* (`barry/docs/future-vision.md:17`).
   - **Actual state:** Only **5 of 14** crates across `amadeus` and `barry` carry `#![forbid(unsafe_code)]`. Worse, `amadeus/crates/amadeus-worklet/src/lib.rs:360-426` declares `static mut ENGINE: SynthEngine = SynthEngine::new();` and uses **10 `unsafe` blocks** mutating global state without synchronization while also compiling as a native `rlib` (`amadeus/crates/amadeus-worklet/Cargo.toml:9`).

4. **Heavy Heap Allocations & Panic Paths Inside `barry-plug` & `amadeus-plug` Real-Time `process()`:**
   - **Stated contract:** `barry/crates/barry-plug/src/lib.rs:173` explicitly claims `zero audio-thread allocs`.
   - **Actual state:** On every MIDI `NoteOn` inside the real-time DAW audio callback, `barry/crates/barry-plug/src/lib.rs:58-74` string-parses the tonic via `name.parse().expect(...)` (`line 73`), allocates multiple `Vec<Interval>` / `Vec<SpelledPitchClass>` / `Voicing(Vec<Pitch>)` (`barry/crates/barry-plug/src/lib.rs:224-265`), and in `OneNoteBorrow` / `TwoNoteBorrow` modes (`barry/crates/barry-plug/src/lib.rs:267-276`) calls `barry/crates/barry-core/src/borrowing.rs:78-113` — recursively allocating `Vec<Vec<usize>>` combinations, running brute-force 12×25 `detect_chords()` (`BTreeSet` + `Vec`), formatting `String` chord labels, and discarding every result except `.into_iter().next()`! `amadeus/crates/amadeus-plug/src/lib.rs:160-249` similarly heap-allocates `ScaleSpec` and `Voicing` `Vec`s on every `NoteOn`.

5. **Per-Quantum JS Heap Allocations Inside Browser `AudioWorkletProcessor.process()`:**
   - Both `barry/packages/barry-ts/demo/rhodes-worklet.js:138-139` (`new Float32Array(buf, ptr, frames)`) and `dsp-lab`'s `dsp-lab/adapters/typescript/web-demo/worklet.js:144-147` (`this.viewL.subarray(0, n)`) allocate two new JS `Float32Array` view objects every 128-frame render quantum (~750 heap objects/sec at 48 kHz), inviting GC pauses on the audio thread.

6. **Broken MIDI `NoteOff` Reference-Counting & MPE Channel Collisions Across `amadeus-plug`, `barry-plug`, and `dsp-lab`:**
   - **Premature chord-tone cutoff:** Neither `amadeus/crates/amadeus-plug/src/lib.rs:394-405` nor `barry/crates/barry-plug/src/lib.rs:398-420` reference-counts active output pitches across simultaneously held input keys; releasing one melody key immediately kills shared chord tones still held by another key.
   - **MPE channel collision & missing RPN MCM:** `amadeus/crates/amadeus-plug/src/lib.rs:351-370` rotates `next_mpe_channel` `1..=15` blindly without checking active voices or sending MPE Configuration (`RPN 00 06`).
   - **Non-standard note-keyed MPE in `dsp-lab`:** `dsp-lab/cpp/core/include/dsplab/c_api.h:38`, `dsp-lab/cpp/core/include/dsplab/poly_synth.hpp:223-234`, and `dsp-lab/rust/dsp-core/src/poly_synth.rs:298-315` key `setNoteExpression(int midiNote, ...)` by `midi_note` rather than MPE member channel — so two microtonal/bent voices sharing the same base `midi_note` on different MPE channels overwrite each other.

---

### 3. Immutability, Byte-Identity, and "Zero Implicit DSP" Violations (`pocket` & `kiln`)

7. **`prepare_pitch_locked_slot_media` Violates Four Core `pocket/AGENTS.md` Rules in 55 Lines:**
   - In `pocket/src/pocket_music/set_build_als.py:1837-1893`:
     1. **Hashes filename instead of audio bytes:** `key_raw = f"imp35|{src_p.name}|..."` (`line 1839`).
     2. **Deletes and overwrites existing media in place:** `out_dir.mkdir(..., exist_ok=True)` + `if out_wav.exists(): out_wav.unlink()` (`lines 1838, 1846–1847`).
     3. **Applies implicit resampling, crop expansion, stereo duplication, hard-clipping, & `PCM_24` quantization:** `tail_pad_beats=16.0`, `target_sr=48000` (`lines 1856–1857`), mono→stereo `np.repeat` (`line 1885`), and `np.clip(warped_pcm, -0.99, 0.99)` (`line 1892`).
     4. **Silently breaks pitch-lock:** Catches `(ImportError, PocketError, OSError, RuntimeError, ValueError)` with `pass` (`lines 1871–1873`) and falls back to `np.interp` linear **varispeed** resampling (`lines 1887–1892`), shifting pitch!

8. **Hidden Normalization, Destructive `280 Hz` HPF, Non-Zero-Phase EQ, & Crop Expansion in `pocket`:**
   - `pocket/src/pocket_music/stem_isolation.py:216-338` (`stem_extract_eq`): Clamps `peak_ceiling_dbfs` into `[-24.0, -0.1]` (`line 280`, impossible to disable peak normalization), defaults to `PCM_24`, expands `start_frame` backward up to `1000 ms` when `snap_to_attack=True` (`lines 132, 258`), and runs causal `sosfilt` on the `presence_hz` band even when `zero_phase=True` (`lines 313–315`).
   - `pocket/src/pocket_music/stem_isolation.py:766-892` (`stem_separate_sam`): Checking the single `"Trim & polish"` checkbox in `pocket-apps/apps/stem-bench/index.html:241` silently applies a **4th-order `280 Hz` high-pass filter** (`lines 807–810, 885` — destroying bass or kick stems!), `-42 dBFS` RMS crop trimming, and `-1.0 dBFS` peak limiting.
   - `pocket/src/pocket_music/dsp_adapters.py:694-766` (`warp_slice_with_quantized_preroll`): Defaults to `target_sr=48000` (implicit resampling from 44.1 kHz), `preferred_pre_beats=8` + `tail_pad_beats=24.0` crop expansion, mono→stereo duplication, and `PCM_24`.
   - `pocket/src/pocket_music/set_audition.py:1854-2124`: Directly implements `render_full_set` (`full_set_render.wav`) with automatic dub-reverb washes, synthesized shaker cues, `-1.5 dBFS` / `-18 dBFS` normalization, and hard clipping — despite `pocket/AGENTS.md:5` stating *"full-set bounce automation remain follow-up decisions"*.
   - `pocket/src/pocket_music/thread_queries.py:166-174`: Every MCP `thread` call writes a fresh UUID-suffixed `.json.gz` into `~/.cache/pocket/set-maps/` with zero deduplication or eviction.

9. **`kiln` In-Place Overwrites, Environment-Dependent Reverb Nondeterminism, & Unresampled STFT Evaluation:**
   - **Overwrites in place:** Despite claiming *"immutable render directories"* (`kiln/docs/vision-and-roadmap.md:90`), `kiln/src/kiln/cli.py:108-128` and `kiln/src/kiln/dsp.py:405-442` write directly into `--out` (`./renders`) with `sf.write` and `ffmpeg -y`, overwriting prior `.wav`, `.mp3`, and `manifest.json` files.
   - **Breaks cross-machine bit-determinism:** `kiln/src/kiln/dsp.py:354-380` (`studio_room` and `apply_pedalboard_or_identity`) branches on `try: import pedalboard`. Installing `kiln[vst]` silently swaps Kiln's 64-bit SciPy Schroeder reverb for 32-bit `pedalboard.Reverb`, changing output audio bytes for the exact same `(engine, seed)`.
   - **Corrupted cross-SR `kiln eval --ref`:** When `ref_sr != cand_sr`, `kiln/src/kiln/cli.py:139-147` logs a warning and passes `ref_audio` **unresampled** into `kiln/src/kiln/eval.py:255-301`, comparing mismatched sample rates frame-for-frame (+1.47 semitone pitch/time skew between 44.1 kHz and 48 kHz).

---

### 4. Attribution, Provenance, & Security Boundary Gaps (`pocket` & `pocket-apps`)

10. **Agents Can Mint `"attributed_human_listening"` and `"attributed_human_keep"` Directly Over CLI & MCP:**
    - Over `pocket-mcp` or `pocket` CLI, nothing prevents an AI agent from passing `actor_kind="human"` to `pocket/src/pocket_music/practice_audio.py:278-319`, `pocket/src/pocket_music/auditions.py:261-280`, `pocket/src/pocket_music/auditions.py:314-381`, or `pocket/src/pocket_music/pipette.py:138-163` (which doesn't even require a feedback handle!).
    - Meanwhile, `pocket/src/pocket_music/stitch.py:321-367` unconditionally stamps `"evidence": "listener_supplied"`, `pocket/src/pocket_music/aural_passages.py:184-229` unconditionally stamps `basis="authored"`, and `pocket/src/pocket_music/record_bag.py:287-344` (`create_aural_record_bag`) stamps algorithmic BPM and key **hypotheses** as `"provenance": "measured"` (`lines 519, 531`).

11. **Clasp `--read-only` Subprocess Execution & Secondary Manifest Path-Scoping Bypass (`feat/clasp-local-gateway`):**
    - `stem_model_inspect` is marked `read_only=True` in `pocket/src/pocket_music/capabilities.py:102`, yet `pocket/src/pocket_music/stem_isolation.py:492-499` spawns `subprocess.run([str(exe), "-B", str(runner), ...])` with caller-supplied `executable_path` / `custom_runner_path`.
    - Clasp's `_scope_container` only validates top-level HTTP JSON arguments — it does not scope secondary paths inside on-disk manifest JSONs read by `pocket/src/pocket_music/aural_enrich.py:62` (`stems_path` → `item["path"]`), `aural_handoff_batch`, or `set_audition_review`.

---

### 5. Feature, Target & Transport Parity Gaps

12. **`pocket` CLI vs. MCP vs. Clasp Transport Fractures:**
    - **59 of 210 MCP tools** (39 primaries — including `peek`, `thread*`, `stitch*`, `baste*`, `pipette*`, `record_bag*`, `weave*`, `whisker*` — plus 20 aliases in `pocket/src/pocket_music/mcp_server.py:244-319`) sit **outside** `PUBLIC_CAPABILITIES` (`strict_providers`): they lack `additionalProperties: false`, allow non-strict FastMCP type coercion, **ignore `POCKET_ERROR_FORMAT=v2/v3`**, are omitted from `capabilities_list`, and (except `identify_audio`) are **completely unreachable from Clasp**.
    - `thread_arrangement_position` exists on MCP (`pocket/src/pocket_music/mcp_server.py:263`) with **no CLI command**; `pocket thread --full`, `aural-live-capture`, `workspace`, and `practice-review` exist on CLI (`pocket/src/pocket_music/cli.py:131-224`) with **no MCP tools**; CLI unpacks `--spec` JSON with **zero strict type validation** (`pocket/src/pocket_music/cli.py:231-235`); and all 6 `shuttle` operations are registered **twice** on CLI with conflicting `--output` semantics (`pocket/src/pocket_music/cli.py:174-198`).

13. **`dsp-lab` Target Parity Breaks Across JUCE Plugin, Python FFI, C++ Core, & Disconnected DSP Islands:**
    - **JUCE 8 DAW plugin (`AU`/`VST3`/`CLAP`) is stuck at Wave 0:** `dsp-lab/cpp/plugin/PluginProcessor.cpp:12-185` omits `filterType` (24 dB ZDF Ladder), `unisonVoices`, `unisonDetuneCents`, and `spectral_*`; ignores all MIDI Pitch Bend, CC74, and Channel/Poly Pressure (`setNoteExpression` is never called in `processBlock` at `lines 126–134`, so **MPE does not work in DAWs**); and saves JUCE XML instead of `dsplab.preset/v1`.
    - **`dsplab.preset/v1` silently drops Spectral Freeze in C++ & Python:** `dsp-lab/presets/glass_freeze.json:21-23` relies on `"spectral_mode": 2, "spectral_threshold": 0.08, "spectral_mix": 0.72`, yet `SpectralProcessor` is **only** wired into `dsp-lab/rust/dsp-wasm/src/lib.rs:14-18` — neither `dsp-lab/cpp/core/include/dsplab/poly_synth.hpp:28-47`, `dsp-lab/rust/dsp-core/src/poly_synth.rs:31-50`, `dsp-lab/cpp/core/include/dsplab/c_api.h:12-30`, nor `dsp-lab/adapters/python/dsplab_py/engine.py:325-329` implements those parameters (`load_preset` silently discards unknown keys!).
    - **5 advertised DSP modules are dead test-only islands:** `WdfDiodeClipper`, `KarplusStrongString`, `FixedModMatrix<8>` (`#include`d at `dsp-lab/cpp/core/include/dsplab/poly_synth.hpp:13` and never instantiated!), `Oversampler<4>`, and the `Series`/`Parallel` `DspNode` graph combinators are **unreachable** from `PolySynth`, C-ABI, Python, WebAudio, and JUCE.

14. **`barry` Breaks Its `amadeus` Superset Contract in TypeScript & Python (`SPEC.md:389`):**
    - `barry/packages/barry-ts/src/index.ts:1-97` exports **zero** `amadeus` functions (`barry-wasm` doesn't even depend on `amadeus-wasm`).
    - `barry/python/barry/__init__.py:1-46` manually omits **14 of 29** `amadeus_py` exports and **20 of 47** `barry_py` functions compiled into `barry._native` (`barry/crates/barry-py/src/lib.rs:840-888`).
    - `amadeus/python/amadeus/__init__.pyi:78-89` types only 9 of 23 functions; `barry` has **no `.pyi` file at all**; and neither repo uses `tsify` despite claiming it in 9 places (`amadeus/README.md:14`, `barry/README.md:15`).

15. **Locked `barry` ADRs & Proofs That Don't Match Code:**
    - **ADR-012 (VexFlow + Verovio + Playback Cursor, `barry/docs/decisions.md:84-87`):** `VexFlow` is completely absent; `barry/packages/barry-ts/demo/notation-engine.js:42-176` implements the explicitly rejected minimal `<ellipse>` dot plotter (no stems, beams, rests, or durations, truncating bars to 4–6 items), its dynamic `import("https://www.verovio.org/.../verovio-toolkit-wasm.js")` (`line 165`) fails on Verovio's non-ESM script bundle, and there is zero playback cursor logic.
    - **ADR-003 (`@strudel/core` bridge, `barry/docs/decisions.md:40-41`):** `barry/packages/barry-ts/src/strudel-bridge.ts:104-120` has zero `@strudel/core` integration and quantizes events via `Math.floor(r.onset_beat + 1e-6)` into integer beats, corrupting syncopation.
    - **ADR-004 (`Dialect::{Classical, Jazz}` with zero hidden defaults, `barry/docs/decisions.md:45-47`):** `Dialect` derives `#[default] Jazz` (`amadeus/crates/amadeus-core/src/harmony.rs:34-40`), drops extensions in `Dialect::Classical` (`amadeus/crates/amadeus-core/src/chords.rs:386-420`), and is used **0 times** in `romantext.rs` or anywhere in `barry` (`dual_lens.rs`). Also `Chord::from_str` (`amadeus/crates/amadeus-core/src/chords.rs:477`) fails on `"CMA7"` by stripping `"M"` before `"MA7"`.
    - **Watered-down Barry Rhythmic Parity Proof (`barry/SPEC.md:476` vs. `barry/crates/barry-core/tests/proofs.rs:128-191`):** `SPEC.md:476` requires 100% of structural chord tones on downbeats across all keys/scales/degrees/half-step rules; `proofs.rs:143–186` inflates `Major` chord tones to 5 of 7 scale degrees (`1,3,5,6,7`) and weakens non-1-HS assertions to `downbeat_hits >= 4` of 9 (44.4%).

---

### 6. Dead Declarative Files, Schema Collisions, & Vocabulary Drift

16. **`kiln`'s `recipes/*.json` Are 100% Dead Decorative Files:**
    - **Stated contract:** `kiln/docs/architecture.md:55-76` claims Kiln *"separates engine code from declarative sound recipes"* and diagrams `recipes/*.json` driving `kiln.engines`.
    - **Actual state:** **Zero lines of Python in `kiln` ever read or parse `recipes/*.json`.** Each engine merely stores a static string `recipe_file="recipes/<name>.json"` on `EngineSpec` (e.g., `kiln/src/kiln/engines/techno_kick.py:52`) while hardcoding all synthesis parameters in Python. (Docs also still say *"4 engines"* while 5 ship on disk.)

17. **`kiln` vs. `AURAL` 5-Band Frequency Vocabulary Mismatch:**
    - `kiln/docs/architecture.md:128` claims Kiln's 5-band report is *"aligned with Pocket's AURAL frequency vocabulary (`sub`, `low_mid`, `mid`, `presence`, `air`)"*.
    - Compare `kiln/src/kiln/eval.py:24-30` vs. `pocket/src/pocket_music/aural_signal.py:24-31`:
      - `kiln`: `sub (20–80)`, `low_mid (80–350)`, `mid (350–2000)`, `presence (2000–6000)`, `air (6000–20000 Hz)`.
      - `AURAL`: `sub (35–180)`, `low_mid (180–500)`, *(500–1000 Hz unmeasured gap!)*, `presence (1000–4000)`, `brilliance (4800–10000)`, `air (10000–18000 Hz)`.
      - Every single cutoff boundary and the middle band name (`mid` vs. `brilliance`) disagree.

18. **`pocket-apps` `AURAL Lens` UI Broken Against `AURAL` Layer & Row Schemas:**
    - **`"[object Object]"` chord bug:** `pocket-apps/apps/aural-lens/app.js:275` and `pocket-apps/apps/aural-lens/app.js:431` evaluate `c.value.symbol || c.value.chord || c.value.label`. In `AURAL` (`pocket/src/pocket_music/aural_jazz_harmony.py:546-558`), `c.value.chord` is a nested **object** (`{"kind": "chord", ...}`) and the string symbol lives in `c.value.label` — so JavaScript picks the truthy object `c.value.chord` and renders **`[object Object]`** on every chord!
    - **Wrong layer & summary keys:** `pocket-apps/apps/aural-lens/app.js:324` queries `"signal.low_end_dropout"` instead of `"x.pocket.low_end_dropouts"` (`pocket/src/pocket_music/aural_signal.py:21`) and reads `tempo.tempo_fold_warnings` (`line 386`) instead of `tempo.tempo_fold_check` (`pocket/src/pocket_music/aural_drum_grid.py:2085`), so dropouts and fold warnings permanently read `0`.

19. **Internal `pocket` Schema Collisions & Unreachable `whisker` Fields:**
    - **Live schema collision:** Both `pocket/src/pocket_music/workspace.py:52-61` (selection workspace) and `pocket/src/pocket_music/native_candidates.py:239-296` (Live `.als` candidate workspace) write `workspace.json` stamped `"schema": "pocket.workspace/v1"` with incompatible payloads.
    - **Unreachable groove fields:** `pocket/src/pocket_music/whisker.py:139-145` and `cluster_groove_chapters` (`lines 662–692`) score `four_on_floor_score`, `triplet_ratio`, and `brightness_db` on `track["profile"]`, yet `pocket/src/pocket_music/selection_types.py:17-37` (`MusicalProfile`, `extra="forbid"`) and `pocket/src/pocket_music/record_bag.py:20` **reject those exact keys**!

---

### 7. Licensing & Clean-Room Copyright Hygiene

20. **Missing License Files Across 4 Repositories & Copyrighted Melody Quotation in `barry`:**
    - **`kiln`:** Claims *"MIT-licensed Python toolkit"* (`kiln/README.md:4`), yet `kiln/` has **no `LICENSE` file** on disk.
    - **`dsp-lab`:** Has **no `LICENSE` file** on disk at `dsp-lab/`, while `cpp/plugin` links **JUCE 8** (GPL-3.0 / commercial).
    - **`amadeus` & `barry`:** Declare `MIT OR Apache-2.0` across all `Cargo.toml` and `README.md` files, yet only `LICENSE-MIT` exists (`LICENSE-APACHE` is missing from both repos).
    - **ADR-014 clean-room violation in `barry`:** `barry/docs/copyright-and-boundaries.md:9-14` pledges zero copyrighted melodies and audited CC0 contrafact `provenance`, yet `barry/crates/barry-core/src/solo_piano.rs:168-214` (`"coltrane-lattice"`, no `provenance` field) encodes `(0, 4, "F#5"), (4, 4, "D5"), (8, 4, "B4"), (12, 4, "G4"), (16, 4, "Bb4")` over the *Giant Steps* changes — quoting John Coltrane's copyrighted 1959 *Giant Steps* melody verbatim. And `wjazzd.db` importer cited in ADR-014 (`barry/docs/decisions.md:96`) does not exist (`0` matches).

---

## Part II — How to Dramatically Simplify the Ecosystem Contract

Right now, the ecosystem pays an enormous complexity tax by duplicating transports, synthesis engines, theory models, trial lifecycles, and language mirrors across 7 repos. Below is the simplified target architecture:

```mermaid
flowchart TB
    subgraph Theory["1 · Unified Symbolic Workspace (amadeus + barry monorepo)"]
        AC["amadeus-core + amadeus-score + amadeus-io\n(1 Viterbi solver · 1 Dialect-aware chord parser)"]
        BC["barry-core (pure 6th-dim + Dual-Lens + story builders)"]
        FFI1["Thin auto-generated FFI\n(tsify-next WASM + pythonize PyO3 + 128-key 0-alloc nih-plug)"]
        AC --> BC --> FFI1
    end

    subgraph DSP["2 · Single Rust Real-Time DSP Core (dsp-lab)"]
        RC["dsp-core (Rust only — drop duplicate C++20 mirror)\nChannel-addressed MPE · ZDF · Unison · Spectral · WDF/KS"]
        CABI["dsp-ffi (cbindgen C-ABI)\n→ JUCE 8 Plugin + Python ctypes"]
        WASM["dsp-wasm\n→ Shared Browser AudioWorklet (dsp-lab + amadeus + barry)"]
        RC --> CABI
        RC --> WASM
    end

    subgraph Sound["3 · Declarative PatchSpec & Acoustic Eval (kiln)"]
        PS["PatchSpec [0,1]^D + live recipes/*.json"]
        ENG["Kiln Engines + Vital / Serum 2 Translators"]
        BANDS["Shared aural.bands/v1 6-Band Table"]
        PS --> ENG --> BANDS
    end

    subgraph Studio["4 · Pocket + AURAL + Clasp + Pocket-Apps"]
        AUR[".aural SQLite Container\n(absorbs bounded audio_hypotheses store_root)"]
        REG["Single Strict Capability Registry (~70 tools)\n→ Python · CLI · MCP · Clasp (/clasp/v1) · pocket.error/v3"]
        APPS["pocket-apps (8 micro-apps)\n6 existing + Selection Workspace + Practice Review"]
        AUR --> REG --> APPS
    end

    FFI1 -. "amadeus-music Py wheel\nreplaces duplicate Python theory" .-> REG
    BANDS -. "exact band parity" .-> AUR
    WASM -. "1 shared worklet" .-> FFI1
```

### Top 10 High-Leverage Simplifications

| # | Simplification | What Disappears | Contract Gain |
| :-: | :--- | :--- | :--- |
| **1** | **Collapse `pocket`'s 210 MCP tools / 181 CLI commands into ~70 canonical strict capabilities** | 39 non-strict MCP outliers, 20 legacy MCP aliases + 9 CLI aliases + 6 shim modules (gate behind `POCKET_COMPAT_ALIASES=1`), duplicate `pocket shuttle` subcommands, 4→1 DSP discovery tools, 9→3 groove/fold/parity duplicates, 8→1 generic `job_submit(provider, args)` async wrapper, 3→0 `serum_*` duplicates | **One** registry (`PUBLIC_CAPABILITIES`) drives Python, CLI, MCP, `capabilities_list`, and Clasp with uniform `strict=True` validation and `pocket.error/v3` everywhere |
| **2** | **Collapse `pocket`'s 3 trial/candidate/promotion generations into 1 audio A/B path + 1 `.als` Pipette path** | Overlapping Stitch v1 (`trial.json`), Stitch v2 + Pipette v1 (`native-trial/v2`), and Native Candidates v3 + Promotion v2 (`native-trial/v3`, ~2,200 LOC), plus the `pocket.workspace/v1` schema collision | One audio comparison family (`practice_compare` / `practice_feedback`) and one `.als` candidate → render-attach → Pipette lifecycle |
| **3** | **Merge `feat/clasp-local-gateway` & retire `pocket workspace` + `pocket practice-review` HTTP servers** | **2 bespoke `ThreadingHTTPServer`/CSRF/CSP stacks** (~1,100 LOC in `pocket`), **6 duplicate `pocket-ui.css` copies** + `sync_shared.py` in `pocket-apps` | Clasp serves `/clasp/v1/pocket-ui.css`, hosts all micro-apps, and enforces **one** server-verified human-listening token (`listened=True` + preview SHA) so agents can never spoof `actor_kind="human"` |
| **4** | **Fold `store_root` audio hypothesis tools into `.aural` & quarantine the 8,742-LOC offline DJ-bounce suite** | Parallel `store_root/{artifacts,requests}` bounded-audio hypothesis store (15 tools), UUID spam in `~/.cache/pocket/set-maps`, and out-of-scope implicit-DSP renderers (`set_build_als.py` + `set_audition.py` = 5,750 LOC) | Two clean persistence tiers (`.aural` SQLite for track/stem evidence + content-addressed project dirs for DAW/session work), restoring 100% compliance with `pocket/AGENTS.md` |
| **5** | **Drop `dsp-lab`'s duplicate C++20 `cpp/core` mirror — keep Rust `dsp-core` as the single DSP kernel** | **~50% of `dsp-lab` core code** (15 duplicate C++20 headers + `c_api.cpp` + cross-language float-drift tests) | Rust `dsp-core` already compiles to C-ABI (`rust/dsp-ffi` for JUCE 8 C++ & Python `ctypes`) and `wasm32` (`rust/dsp-wasm` for WebAudio). Wire `SpectralProcessor`, `WdfDiodeClipper`, `KarplusStrong`, & `FixedModMatrix` once in Rust `PolySynth` and every target gets 100% parity automatically |
| **6** | **Collapse 6 ecosystem synths / 3 AudioWorklets into 1 shared Rust voice core** | Duplicate synths in `amadeus-worklet` (`static mut` + 10 `unsafe`), `barry`'s JS `rhodes-worklet.js` (91 LOC), and incompatible worklet message protocols | A single zero-`unsafe` streaming voice engine (either in `amadeus-audio` or `dsp-lab`'s `dsp-wasm`) powers offline renders and browser AudioWorklets across `amadeus`, `barry`, and `dsp-lab` |
| **7** | **Merge `amadeus` + `barry` into one Cargo / `uv` / `npm` workspace** | All broken `../../../amadeus` Cargo paths, `../../../../amadeus` browser WASM URLs, triple cross-repo checkouts in CI, and byte-duplicated 489-line `SPEC.md` / `ROADMAP.md` | Instant `cargo metadata` / `cargo publish` readiness, all 14 crates compiled & tested in one CI pipeline, and a DAG lint enforcing `amadeus-*` never imports `barry-*` |
| **8** | **Dismantle the 4,658-LOC `barry-wasm` monolith & unify duplicate Viterbi / Chord / DTO layers** | ~3,500 LOC of hardcoded Story chapter prose & `thread_local!` state inside `barry-wasm/src/lib.rs`, **~750 LOC** of duplicate Viterbi DP (`amadeus-core/counterpoint.rs` vs `barry-core/voicings.rs`) + chord-token normalizers, and 3× manual Py/WASM/TS wrappers | Move pure music builders to `barry-core`, chapter copy to `story.html` JSON, use `tsify-next` + `pythonize` + `from ._native import *`, and make `barry-wasm`/`barry-ts` re-export `amadeus` automatically |
| **9** | **Replace RT dynamic harmonization in `amadeus-plug` & `barry-plug` with a precomputed `128`-note table + ref-counted `NoteOff`** | All `Vec`/`BTreeSet`/`String` allocations and `all_borrows` combinatorial searches on the DAW audio thread | Recompute `[([u8; 8], u8); 128]` only on parameter change; `Plugin::process` becomes a 30-line, **truly 0-allocation `O(1)` table lookup** with per-channel output pitch reference counting and channel-keyed MPE |
| **10** | **Share `aural.bands/v1`, `PatchSpec`, and `amadeus-music` across Python tools (`pocket` ↔ `kiln` ↔ `amadeus`)** | Disconnected `kiln/recipes/*.json`, conflicting 5-band vs 6-band frequency tables, and `pocket`'s duplicate Python chord/interval theory code | `kiln` engines read `recipes/*.json` through a real `[0,1]^D` `PatchSpec` (driving Python DSP, `.vital`, and Serum 2), `kiln eval` uses `AURAL`'s exact band edges, and `pocket` delegates symbolic harmony to `amadeus-music` |
