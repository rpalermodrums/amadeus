# Research & Architectural Specification (v2.1): `amadeus` & `barry` — Two-Layer Rust-Core Music Theory & Barry Harris Stack

> [!IMPORTANT]
> **Historical Pre-Implementation Blueprint (`v2.1`) → Shipped `v1.0.0` GA Reference**:
> This document preserves the initial Phase 1–5 design specification that established the mathematical invariants, two-repository boundary (`barry → amadeus`), and Comparative Divergence Agenda. Both repositories have since shipped **`v1.0.0` GA** across **13 `amadeus` crates** and **7 `barry` crates** (adding `amadeus-score` v2, `amadeus-xenharmonic`, 6-bus `amadeus-worklet` v2, `amadeus-plug` / `barry-plug` with native `Editor` GUIs & `MTS-ESP`, `amadeus-mcp` / `barry-mcp`, `amadeus-ml` / `barry-ml`, `amadeus-corpus`, all **6** Barry Harris Scales of Chords via `Major7Dim` & `MinorMaj7Dim`, and `serde-wasm-bindgen` WASM marshalling). For current `v1.0.0` APIs and crate topologies, see [`README.md`](README.md) and [`ROADMAP.md`](ROADMAP.md).

> [!NOTE]
> **Architecture Lock-In (v2.1)**:
> - **Repository Names**:
>   - **Layer 1**: **`amadeus`** *(Wolfgang Amadeus Mozart)* — General Music Theory Core
>   - **Layer 2**: **`barry`** *(Barry Harris)* — Barry Harris Harmonic & Melodic Superset
> - **License**: Dual **`MIT OR Apache-2.0`**
> - **Implementation**: Pure **Rust core** with first-class **Python (`PyO3` + `maturin`)**, **WebAssembly (`wasm-bindgen` + `tsify`)**, and **TypeScript** bindings.
> - **Immediate Auditioning ("Hear It By Ear")**: Full I/O stack included from Phase 1—pure-Rust MIDI, MusicXML, LilyPond, WAV export, built-in zero-asset Rhodes/piano synth + optional SoundFont2 (`rustysynth`), native speaker playback (`cpal`/`rodio`), and browser Web Audio playback in TypeScript with jazz swing & voice-part soloing.
> - **Tandem Barry Harris Build**: Harmonic/voicing engine and single-note bebop melodic engine built together in parallel.
> - **Strict Decoupling**: Completely standalone from Pocket—no Pocket adapters or shared schemas—with an explicit **Comparative Divergence Agenda** to study how independent designs differ.

---

## Executive Summary & Architectural Thesis

Building **`amadeus`** and **`barry`** as **two completely standalone, adjacent repositories** with a strict one-way dependency (`barry → amadeus`) solves two distinct engineering problems cleanly:

1. **Layer 1 — `amadeus` (General Music Theory Core)**: Neutral, algebraic, enharmonic-exact, immutable, zero-FFI Rust core providing the universal substrate—spelled pitch lattices, interval algebra, pitch-class set theory, scales, chords, functional harmony, voicing geometry, rational meter, tuning protocols, notation exporters, and immediate audio auditioning—without baking in any single stylistic doctrine.
2. **Layer 2 — `barry` (Barry Harris Superset)**: Opinionated, rule-complete, mathematically rigorous formalization of Barry Harris's unified harmonic-melodic system—chromatic genesis, the 3 diminished parents and $Q_4$ hypercube, the 4 scales of chords, 1/2/3-note borrowing, horizontal movement & contrary-motion harmonization, and the single-note bebop half-step parity laws, pivots, 5-4-3-2 triggers, and enclosures—built strictly atop `amadeus`'s public Rust API.

Using **Rust as the single source of truth** gives us:
- **Zero-cost algebraic correctness**: `Pitch`, `Interval`, and `PCSet(u16)` are stack-allocated `Copy` value types with compile-time exhaustiveness over ADTs.
- **Identical semantics across 4 runtimes**: Rust CLI/library, Python (`PyO3`/`abi3`), WebAssembly (`wasm32-unknown-unknown`), and ergonomic TypeScript—no drift between Python and web theory engines.
- **Real-time & offline audio from one synth**: A pure-Rust audition synthesizer compiles identically to native audio (`cpal`/`rodio`), offline WAV (`hound`), Python `play()`, and browser `AudioWorklet` / `AudioContext`.

```mermaid
flowchart TD
    subgraph Repo1["Repo 1: amadeus — General Music Theory"]
        L1C["amadeus-core<br/>Pure Rust Algebraic Theory"]
        L1IO["amadeus-io<br/>MIDI / MusicXML / LilyPond / WAV"]
        L1AU["amadeus-audio<br/>Pure-Rust Synth + SF2 + Native Playback"]
        L1PY["amadeus-py (PyO3 + Maturin)<br/>Python Package + .pyi"]
        L1WS["amadeus-wasm (wasm-bindgen + tsify)<br/>+ TypeScript Wrapper + Web Audio"]
        L1CLI["amadeus-cli<br/>Instant Terminal Audition"]
    end

    subgraph Repo2["Repo 2: barry — Barry Harris Superset"]
        L2C["barry-core<br/>Genesis, Q4, 4 Scales, Borrowing,<br/>Movement + Bebop Melody (Tandem)"]
        L2PY["barry-py (PyO3 + Maturin)<br/>Python Superset Package"]
        L2WS["barry-wasm + TypeScript<br/>Web/TS Superset + Swing Player"]
        L2CLI["barry-cli<br/>Interactive Bebop & 6th-Dim Audition"]
    end

    L1IO --> L1C
    L1AU --> L1C
    L1AU --> L1IO
    L1PY --> L1C
    L1PY --> L1IO
    L1PY --> L1AU
    L1WS --> L1C
    L1WS --> L1IO
    L1WS --> L1AU
    L1CLI --> L1AU

    L2C --> L1C
    L2PY --> L2C
    L2PY --> L1AU
    L2WS --> L2C
    L2WS --> L1AU
    L2CLI --> L2C
    L2CLI --> L1AU
```

---

## Part I: Comparative Research — Music Theory Libraries

### 1. Deep Teardown of `bspaans/python-mingus`

`python-mingus` got one foundational architectural idea right: separating a **stateless theory layer** (`mingus.core`) from a **compositional container layer** (`mingus.containers`) and **external backends** (`mingus.midi`, `mingus.extra.lilypond`).

| Sub-package | Role in `python-mingus` | What Aged Well | Structural Failure Modes |
| :--- | :--- | :--- | :--- |
| `mingus.core` | Stateless modules (`notes`, `intervals`, `chords`, `scales`, `keys`, `meter`, `value`, `progressions`) | Fast mental model; concise scripting (`chords.from_shorthand("Am7")`) | **Stringly-typed primitives** (`"C#"`, `["A", "C", "E", "G"]`); brittle string parsing throws raw `IndexError`/`ValueError`; no unified pitch/interval algebra; weak chord/scale detection; hardcodes 12-TET |
| `mingus.containers` | OO hierarchy (`Note`, `NoteContainer`, `Bar`, `Track`, `Composition`, `Suite`) | Familiar score metaphor | **Implicit mutable state** (`Bar` tracks remaining beat capacity mutably; out-of-order edits desynchronize internal cursors); conflates symbolic theory with timeline sequencing |
| `mingus.midi` & `mingus.extra` | FluidSynth, MIDI I/O, LilyPond export, `StringTuning` | Decoupled playback/engraving philosophy | Stagnant maintenance; depends on external native FluidSynth/LilyPond installs for basic auditioning; pre-type-annotation Python design |

**Core Lesson from `python-mingus`**: Preserve its *ergonomic simplicity* and *clean layering*, eliminate stringly-typed internals and mutable `Bar` cursors, and make immediate audio auditioning work **zero-setup out of the box** via pure-Rust synthesis.

---

### 2. Survey of Modern Alternatives Across Ecosystems

| Library | Ecosystem | Paradigm | Pitch Representation | Strengths to Adopt | Pitfalls to Avoid |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`tonal` (`@tonaljs`)** | TypeScript / JS | Pure functional, immutable, modular packages | 2D lattice `[fifths, octaves]` + 12-bit `chroma` bitmask | **Gold-standard core math**: coordinate-based pitch/interval arithmetic, stateless transforms, `pcset` bitmasks | String-only runtime API lacks compile-time domain safety |
| **`music21`** | Python (MIT) | Deeply OO, mutable `Stream` hierarchy | Rich `Pitch` (step, accidental, octave, microtone) + `Interval` + `Key` | Exhaustive musicological coverage (Roman numerals, MusicXML/MEI, key-finding, enharmonic spelling) | Slow import time, heavy mutable `Stream` boilerplate for pure theory tasks |
| **`musthe`** | Python | Minimalist OO with operator overloading | `Note`, `Interval`, `Scale`, `Chord` classes | Ergonomic algebraic operators (`Pitch("C4") + Interval("M3")`) | Narrow scope; no voice leading, set theory, or functional harmony |
| **`abjad` / `partitura`** | Python | LilyPond score control / MIR `note_array` | Engraving containers / NumPy note matrices | Clean separation of symbolic score vs performance rendering | Tied to external LilyPond runtime (`abjad`) or corpus MIR (`partitura`) |
| **`kord` / `rust-music-theory` / `flux-algebra`** | Rust | Strongly typed ADTs, zero-cost abstractions | Enums/structs for pitch class, intervals, chords, PLR algebra | Compile-time domain invariants; explicit `Result<T, E>` error handling; blazing speed; WASM-ready | Fragmented ecosystems; none combine full tonal spelling, functional harmony, voice leading, AND built-in auditioning + Python/TS bindings |
| **`Euterpea` / `Mezzo`** | Haskell | Algebraic combinators (`:+:`, `:=:`) & type-level verification | Algebraic pitch/duration trees | Compositional algebra; `Mezzo`'s insight that musical rules can be **formally verified** | Niche runtime; hard to embed in Python/web workflows |

---

### 3. Existing Barry Harris Computational Work (Gap Analysis)

- **`pedromsantos/HarrisMusic`** (Kotlin): Named after Barry Harris, provides standard scales/chords and guitar tab generation, but does not formalize the diminished hypercube, borrowing algebra, horizontal voice-leading movement rules, or bebop half-step parity laws.
- **Web Companion Tools & Scripts**: Static chord/scale reference charts without generative borrowing, DP contrary-motion melody harmonizers, or bebop line rule auditors.
- **Musicological Bridges**: Barry Harris's pedagogy maps directly onto **Ernő Lendvai's Axis System**, **Dmitri Tymoczko's *A Geometry of Music*** (voice-leading orbifolds and parsimonious single-semitone graphs), and **Neo-Riemannian theory**—yet no open-source library unifies this formal rigor with Barry Harris's actual rules and terminology across Rust, Python, and TypeScript.

---

## Part II: Mathematical & Musicological Foundations

### 1. Pitch Representation: The $SL_2(\mathbb{Z})$ Fifths-Octave Lattice

Every music theory library lives or dies by its pitch representation:
- **MIDI integers (`0..127`)** destroy enharmonic identity (`C#4 == Db4`), breaking scale spelling, interval quality (`m3` vs `A2`), and functional analysis.
- **Raw strings (`"F#4"`)** turn transposition and interval arithmetic into brittle parsing and lookup tables.
- **Hewlett's Base-40** enables integer math, but caps accidentals at double-sharps/double-flats (`[-2, +2]`).

The cleanest exact solution—unifying `tonaljs`'s `[fifths, octaves]` coordinates with MusicXML's `(step, alter, octave)`—is the **2D integer lattice** $\mathbb{Z}^2$ indexed by `(fifths: i16, octaves: i16)` with `C0 = (0, 0)`.

#### Exact Unimodular Isomorphism

A written pitch $(f, o) \in \mathbb{Z}^2$ maps to total chromatic semitones $s$ above `C0` and total diatonic steps $d$ above `C0` via a unimodular matrix in $SL_2(\mathbb{Z})$ ($\det = 7 \cdot 7 - 12 \cdot 4 = +1$):

$$
\begin{pmatrix} s \\ d \end{pmatrix}
=
\begin{pmatrix} 7 & 12 \\ 4 & 7 \end{pmatrix}
\begin{pmatrix} f \\ o \end{pmatrix},
\qquad
\begin{pmatrix} f \\ o \end{pmatrix}
=
\begin{pmatrix} 7 & -12 \\ -4 & 7 \end{pmatrix}
\begin{pmatrix} s \\ d \end{pmatrix}
$$

From `(f, o)` alone, every representation follows in $O(1)$ integer math (4 bytes total in Rust, `#[derive(Copy, Clone, Eq, PartialEq, Hash)]`) with **zero lookup tables** and **unbounded accidentals**:
- **Diatonic octave & letter step**: `let d = 4 * f + 7 * o; let octave = d.div_euclid(7); let step = d.rem_euclid(7);` (`0..=6 → C, D, E, F, G, A, B`)
- **Accidental alteration**: `let alter = (f + 1).div_euclid(7);` (exact for all $f \in \mathbb{Z}$: `-1..=5 → 0`, `6..=12 → +1`, `-8..=-2 → -1`, `13 → +2`, `-9 → -2`)
- **Sounding MIDI (12-TET)**: `midi = 7 * f + 12 * o + 12` (`C4 = (0, 4) → 60`, `A4 = (3, 3) → 69`, `Cb4 = (-7, 8) → 59`)
- **Chroma / Pitch Class (mod 12)**: `pc = (7 * f).rem_euclid(12)`
- **Tonal Pitch Class (TPC / Line of Fifths)**: simply `f` itself!

#### Intervals as Displacement Vectors

An **Interval** is a displacement vector `(df: i16, do_: i16)` in $\mathbb{Z}^2$:
- `P1 = (0, 0)`, `P8 = (0, 1)`, `P5 = (1, 0)`, `P4 = (-1, 1)`
- `M2 = (2, -1)`, `M3 = (4, -2)`, `M6 = (3, -1)`, `M7 = (5, -2)`
- `m2 = (-5, 3)`, `m3 = (-3, 2)`, `m6 = (-4, 3)`, `m7 = (-2, 2)`
- `A1` (`C → C#`) `= (7, -4)` (`Δs = +1, Δd = 0`)
- `d2` (enharmonic shift `C# → Db`) `= (-12, 7)` (`Δs = 0, Δd = +1`)

Because $\mathbb{Z}^2$ is a free abelian group, `Pitch + Interval`, `Pitch - Pitch`, `Interval + Interval`, `-Interval`, `Interval::invert()`, and enharmonic respelling (`+ k * (-12, 7)`) obey exact group axioms unconditionally.

#### Complementing the Lattice: 12-Bit `PCSet(u16)` & `TuningSystem`

1. **`PCSet(u16)` (12-bit Chroma Mask)**: Enables single-instruction CPU/WASM operations for union (`|`), intersection (`&`), complement (`!mask & 0x0FFF`), transposition (12-bit cyclic rotation), cardinality (`count_ones()`), symmetry groups, Forte set classes, and Barry Harris's diminished-orbit partition.
2. **Tuning / Microtonal Decoupling**: `Pitch` carries no hardcoded Hz. A `TuningSystem` trait resolves `Pitch → f64` Hz (`EqualTemperament::twelve_tet(440.0)`, `EqualTemperament::edo(n, ref_hz)`, `Pythagorean`, `FiveLimitJI`, or custom `cents` offsets). Notably, `(f, o)` directly encodes **Pythagorean tuning** via $2^o \cdot (3/2)^f$.

---

### 2. Complete Mathematical Formalization of the Barry Harris System

Every pillar of Barry Harris's pedagogy—documented across Howard Rees, Alan Kingstone, Chris Parks, Bill Graham, and Roni Ben-Hur—maps onto exact algebraic structures.

#### Pillar A: Chromatic Genesis (The Structural Hierarchy)

1. **1 Chromatic Scale**: $\mathbb{Z}_{12}$ (all 12 pitch classes).
2. **2 Whole-Tone Scales** ("Parents"): Cosets of $2\mathbb{Z}_{12}$:
   - $W_0 = \{0, 2, 4, 6, 8, 10\}$ (`C, D, E, F#, Ab, Bb`)
   - $W_1 = \{1, 3, 5, 7, 9, 11\}$ (`Db, Eb, F, G, A, B`)
3. **3 Diminished 7th Chords** ("Creators / Mother Chords"): Cosets of $3\mathbb{Z}_{12}$:
   - $D_0 = \{0, 3, 6, 9\}$ (`C, Eb, Gb, A`)
   - $D_1 = \{1, 4, 7, 10\}$ (`Db, E, G, Bb`)
   - $D_2 = \{2, 5, 8, 11\}$ (`D, F, Ab, B`)
   - Each $D_k$ draws exactly **2 notes from $W_0$** and **2 notes from $W_1$**.
4. **6 Tritones**: Cosets of $6\mathbb{Z}_{12}$, partitioning each $D_k$ into two orthogonal tritones.

#### Pillar B: The Diminished Hypercube Theorem ($Q_4$) — Why Exactly Four Scales of Chords Exist

Fix any passing diminished 7th chord, say $D_2 = \{2, 5, 8, 11\}$ (`B°7`). Its complement in $\mathbb{Z}_{12}$ consists of four consecutive minor-third gaps, each holding one pitch class from $D_0$ and one from $D_1$:

| Gap (between tones of $D_2$) | Bit `0` ($\in D_0$) | Bit `1` ($\in D_1$) |
| :---: | :---: | :---: |
| Between `11 (B)` and `2 (D)` | `0 (C)` | `1 (Db)` |
| Between `2 (D)` and `5 (F)` | `3 (Eb)` | `4 (E)` |
| Between `5 (F)` and `8 (Ab)` | `6 (Gb)` | `7 (G)` |
| Between `8 (Ab)` and `11 (B)` | `9 (A)` | `10 (Bb)` |

Any 4-note chord **disjoint from $D_2$** that **strictly interleaves 1-to-1 with $D_2$** picks one bit $b_i \in \{0, 1\}$ per gap—yielding **exactly $2^4 = 16$ chords** forming the 4-dimensional hypercube $Q_4 = \{0, 1\}^4$. Classifying all 16 vertices by Hamming weight modulo $T_3$ rotation yields a **complete, exhaustive classification**:

| Hamming Weight | Operation from $D_0$ / $D_1$ | Count | Resulting Chord Family | Concrete Chords (all paired with $D_2 = \text{B}^\circ 7$) |
| :---: | :--- | :---: | :--- | :--- |
| **0** | $D_0$ unchanged | 1 | **Diminished 7th** | `C°7` ($\cup D_2$ = Octatonic) |
| **1** | **Raise 1 note** of $D_0$ | 4 | **Minor 6th (`m6` $\equiv$ `m7b5`)** | `Cm6`, `Ebm6`, `F#m6`, `Am6` |
| **2 (adjacent)** | **Raise 2 adjacent** of $D_0$ / **Lower 2 adjacent** of $D_1$ | 4 | **Major 6th (`6` $\equiv$ `m7`)** | `C6`, `Eb6`, `F#6`, `A6` |
| **2 (opposite)** | **Raise/Lower 2 opposite (tritone)** notes | 2 | **Dominant 7b5 (`7b5`)** | `C7b5` ($\equiv$ `F#7b5`), `Eb7b5` ($\equiv$ `A7b5`) |
| **3** | **Lower 1 note** of $D_1$ | 4 | **Dominant 7th (`7`)** *(Four Brothers)* | `C7`, `Eb7`, `F#7`, `A7` |
| **4** | $D_1$ unchanged | 1 | **Diminished 7th** | `Db°7` ($\cup D_2$ = Octatonic) |
| **Total** | | **16** | **Complete classification** | **Every non-diminished vertex is one of Barry's exact 4 chord families** |

> [!IMPORTANT]
> Moving **any single voice** by $\pm 1$ semitone among these 16 chords is literally traversing an edge of $Q_4$—keeping the paired passing diminished chord $D_2$ invariant! And lowering each note of $D_1$ yields Barry's **Family of Four Dominants (Four Brothers)**: `{C7, Eb7, F#7, A7}`, whose roots form $D_0$ and which all share $D_2$ as their passing diminished chord.

#### Pillar C: The Four Scales of Chords (Exact Specification)

Every scale of chords on tonic root $r$ pairs one of the four tonic tetrads with the **same** diminished 7th chord $D = \{r - 1, r + 2, r + 5, r + 8\} \pmod{12}$:

| Scale Name | Tonic Chord $T$ (on C) | Passing Dim $D$ (on C) | Ordered Scale Degrees | Step Vector (Semitones) | Symmetry |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **1. Major 6th Diminished** | `C6` `{C, E, G, A}` | `B°7` `{B, D, F, Ab}` | `1, 2, 3, 4, 5, b6, 6, 7` | `[2, 2, 1, 2, 1, 1, 2, 1]` | None ($T_0$) |
| **2. Minor 6th Diminished** | `Cm6` `{C, Eb, G, A}` | `B°7` `{B, D, F, Ab}` | `1, 2, b3, 4, 5, b6, 6, 7` | `[2, 1, 2, 2, 1, 1, 2, 1]` | None ($T_0$) |
| **3. Dominant 7th Diminished** | `C7` `{C, E, G, Bb}` | `B°7` `{B, D, F, Ab}` | `1, 2, 3, 4, 5, b6, b7, 7` | `[2, 2, 1, 2, 1, 2, 1, 1]` | None ($T_0$) |
| **4. Dominant 7b5 Diminished** | `C7b5` `{C, E, Gb, Bb}` | `B°7` `{B, D, F, Ab}` | `1, 2, 3, 4, b5, b6, b7, 7` | `[2, 2, 1, 1, 2, 2, 1, 1]` | **$T_6$-symmetric** (`C7b5 Dim == Gb7b5 Dim`) |

Harmonizing in alternating scale tones (`[i, i+2, i+4, i+6] mod 8`) yields 8 alternating 4-note voicings (even indices = 4 inversions of $T$; odd indices = 4 inversions of $D$), guaranteeing 1–2 semitone stepwise motion in all 4 voices across close, Drop 2, Drop 3, and Drop 2+4 spreads.

#### Pillar D: The Borrowing Algebra (0-, 1-, 2-, and 3-Note Borrowing)

Within any 8-note scale $S = T \sqcup D$, a **borrow** of order $k \in \{1, 2, 3\}$ replaces $k$ voices of $T$ with voices from $D$ (or vice versa), assigning every 4-note subset of $S$ a unique borrow signature $(|V \cap T|, |V \cap D|) = (4 - k, k)$.

In **C Major 6th Diminished** (`T = {C, E, G, A}`, `D = {B, D, F, Ab}`), borrowing recovers the entire diatonic 7th-chord palette plus modal-interchange colors:

| Borrow Order $k$ | Replaced Tone(s) in `C6` | Borrowed Tone(s) from `B°7` | Resulting Pitch Set | Standard Jazz Chord Identity |
| :---: | :--- | :--- | :--- | :--- |
| **0** | — | — | `{C, E, G, A}` | **`C6`** / **`Am7`** |
| **1** | `A` | `B` | `{C, E, G, B}` | **`Cmaj7`** |
| **1** | `G` | `F` | `{C, E, F, A}` | **`Fmaj7`** |
| **1** | `G` | `Ab` | `{C, E, Ab, A}` | **`Am(maj7)`** |
| **1** | `C` | `D` | `{D, E, G, A}` | **`C6/9` (rootless)** / **`Em7(add4)`** |
| **1** | `E` | `D` | `{C, D, G, A}` | **`C6/9` (no 3)** / **`D9sus4`** |
| **1** | `A` | `Ab` | `{C, E, G, Ab}` | **`Abmaj7#5`** / **`C(b6)`** |
| **2** | `E, G` | `D, F` | `{C, D, F, A}` | **`Dm7`** / **`F6`** |
| **2** | `C, A` | `D, B` | `{D, E, G, B}` | **`Em7`** / **`G6`** |
| **2** | `G, A` | `F, Ab` | `{C, E, F, Ab}` | **`Fm(maj7)`** |
| **3** | `C, E, A` | `B, D, F` | `{G, B, D, F}` | **`G7`** *(lowering `Ab` of `B°7`)* |
| **3** | `C, G, A` | `B, D, Ab` | `{E, G#, B, D}` | **`E7`** *(lowering `F` of `B°7`)* |
| **3** | `C, E, G` | `B, D, F` | `{B, D, F, A}` | **`Bm7b5`** / **`Dm6`** |
| **3** | `E, G, A` | `D, F, Ab` | `{D, F, Ab, C}` | **`Dm7b5`** / **`Fm6`** |

#### Pillar E: Chord-to-6th-Diminished Mapping Table ("Important Minor", "Tritone's Minor", & Substitutions)

| Lead-Sheet Chord (on Root `R`) | Barry Harris Scale Choice | Degree Built On | Concrete Example (`R = C`) | Resulting Harmonic Color / Tensions |
| :--- | :--- | :--- | :--- | :--- |
| **`Maj6` / `Maj7`** | Major 6th Dim | `1` (root) | `C6 Dim` (`C E G A + B°7`) | Tonic major, `Maj6`, `Maj7` (1-note borrow) |
| **`Maj7` / `Maj9` / `Maj7#11`** | Major 6th Dim | `5` (fifth) | `G6 Dim` (`G B D E + F#°7`) | Rootless `Cmaj9`, Lydian `#11` & `13` via passing dim |
| **`m7`** | Major 6th Dim | `b3` (relative major) | `Eb6 Dim` (`Eb G Bb C + D°7`) | Exact `Cm7` tones + Dorian/Aeolian passing tones |
| **`m6` / `m(maj7)` / `m7`** | Minor 6th Dim | `1` (root) | `Cm6 Dim` (`C Eb G A + B°7`) | Tonic minor / melodic minor (`6, 7, 9, 11`) |
| **`m7b5`** | Minor 6th Dim | `b3` (minor third) | `Ebm6 Dim` (`Eb Gb Bb C + D°7`) | Exact `Cm7b5` tones (`1, b3, b5, b7`) + Locrian $\natural 2$ |
| **`7` (Mixolydian / `9` / `13`)** | **Minor 6th Dim** *("Important Minor")* | **`5`** (fifth) | `Gm6 Dim` (`G Bb D E + F#°7`) | Rootless `C9` (`5, b7, 9, 3`) + `#11, 13, 1, #9` passing dim |
| **`7alt` (`b9, #9, #11, b13`)** | **Minor 6th Dim** *("Tritone's Minor")* | **`b2`** (5th of tritone sub) | `Dbm6 Dim` (`Db E Ab Bb + C°7`) | Rootless `C7(b9, b13)` + `1, #9, #11, 13` passing dim |
| **`7sus4` / `9sus4` / `13sus4`** | Major 6th Dim | **`b7`** (flat seventh) | `Bb6 Dim` (`Bb D F G + A°7`) | Rootless `C9sus4` (`b7, 9, 11, 5`) + `13, 1, #9, b5` |
| **`7` (Direct / Blues / Bebop)** | Dominant 7th Dim | `1` (root) | `C7 Dim` (`C E G Bb + B°7`) | Direct `C7` + `B°7` passing motion |
| **`7b5` / `7#11` / Tritone Pair** | Dominant 7b5 Dim | `1` (or `#4`) | `C7b5 Dim` (`C E Gb Bb + B°7`) | Symmetric dominant / tritone-sub scale |
| **`7` (Family of 4 Brothers)** | Any Sibling's Dom / Important Minor | `1, b3, #4, 6` | `C7, Eb7, F#7, A7` | All 4 dominants share parent `Db°7` |

Barry's **"Make the ii a V" / "Put the V in the ii"** rule treats `ii7 → V7` as a single dominant field (since on `G7`, the Important Minor built on the 5th is `Dm6`—rooted on `ii`!).

#### Pillar F: Voicing Spreads & Horizontal Movement ("Movers vs. Hitters")

1. **Voicing Spreads** (from close `[v0, v1, v2, v3]`): `close`, `drop2` (`[v2-12, v0, v1, v3]`), `drop3` (`[v1-12, v0, v2, v3]`), `drop24` (`[v0-12, v2-12, v1, v3]`), `spread` (with low-interval limits).
2. **Movement Operators**:
   - **Parallel Scale Motion**: all 4 voices shift $\pm 1$ scale step ($T \leftrightarrow D$).
   - **Contrary Motion**: upper/lower voice partitions move in opposite scale directions (`+1` vs `-1`).
   - **Partial-Voice Motion (1-, 2-, or 3-Voice Movement)**: hold anchor voices (e.g., static melody) while 1–3 inner voices move through borrows/inversions (`6 → b6 → 5`).
   - **2- & 3-Voice Reductions**: moving 3rds, 6ths, 10ths, or shell + moving inner voice.

#### Pillar G: The Single-Note Bebop System & Rhythmic Parity Theorem

Barry Harris's single-note method is a **rhythmic parity law**: in continuous 8th-note lines, **structural chord tones land on downbeats** (`subdivision % 2 == 0`) while non-chord and chromatic passing tones land on upbeats (`subdivision % 2 == 1`).

Because a 7-note scale has **odd** cardinality (7 steps/octave), inserting $k$ half-steps yields $7 + k$ steps:
- Starting on a **downbeat chord tone**: $k \in \{1, 3\}$ (odd) makes $7 + k$ even, keeping chord tones locked to downbeats.
- Starting on a **downbeat non-chord tone**: $k \in \{0, 2\}$ (even) flips parity once onto downbeat chord tones.

| Scale Context | Chord Tones (Strong) | Non-Chord Tones (Weak) | Starting on Chord Tone (`k ∈ {1, 3}`) | Starting on Non-Chord Tone (`k ∈ {0, 2}`) |
| :--- | :--- | :--- | :--- | :--- |
| **Dominant 7th (Mixolydian)** | `1, 3, 5, b7` | `2, 4, 6` | **1 HS**: `1–b7` (`♮7`)<br>**3 HS**: `3–2`, `2–1`, `1–b7` | **0 HS**: pure Mixolydian<br>**2 HS**: `2–1` and `1–b7` |
| **Major (Ionian / Maj6)** | `1, 3, 5, 6` *(C6 tones)* | `2, 4, 7` *(see note below)* | **1 HS**: `6–5` (`b6`)<br>**3 HS**: `3–2`, `2–1`, `6–5` | **0 HS**: pure Major (`7` or `2` lands `7,5,3,1` on downbeats)<br>**2 HS**: `2–1` and `6–5` (`2` or `4` lands `1,6,5,3` on downbeats) |
| **Minor (Min6 / Dorian)** | `1, b3, 5, 6` (Min6) / `1, b3, 5, b7` (m7) | `2, 4, 7` (Min6) / `2, 4, 6` (m7) | **Min6 (1 HS)**: `6–5` (`b6`)<br>**Dorian (1 HS)**: `1–b7` (`♮7`) or **3 HS** (`5–4, 4–b3, 1–b7`) | **0 HS**: pure scale<br>**2 HS**: `2–1` + primary half-step |

> [!TIP]
> **Parity Verification Note**: In C Major with the `6–5` (`Ab`) half-step, the downbeat chord tones are **`C6` (`1, 3, 5, 6`)**—aligning 1-to-1 with the Major 6th Diminished scale. Descending from `B (7)` with `Ab` breaks parity (landing `Ab` on beat 2); descending from `B (7)` with **0 half-steps** (`B A G F E D C`) lands **`Cmaj7` (`7, 5, 3, 1`)** cleanly on downbeats. Our Rust engine enforces this exact verified beat-parity math.

Complementary devices built into Layer 2:
1. **Chords Up, Scale Down**: Ascend via arpeggiated diatonic 7th chords/triads from any scale degree, descend via half-step rules.
2. **Pivots**: Ascending 4-note arpeggio `[p0, p1, p2, p3]` transformed to `[p0, p1 - 12, p2 - 12, p3 - 12]` (octave-drop contour).
3. **5-4-3-2 Degree Triggers**: Melodic cells initiated on degrees `5, 4, 3, 2, 1` combining turns, chromatic approaches, and enclosures.
4. **Triads, 3rds, 6ths, & Chromatic Enclosures ("Extras")**: 2-, 3-, and 4-note target-tone enclosures timed to lock the target onto a downbeat.

---

## Part III: Layer 1 Specification — `amadeus` (General Music Theory Core)

### 1. Rust Workspace Topology (`amadeus/`)

```text
amadeus/
├── Cargo.toml                     # Workspace manifest (resolver = "2")
├── pyproject.toml                 # Maturin build root for Python wheels
├── crates/
│   ├── amadeus-core/              # Pure Rust symbolic theory (WASM-safe, zero OS/FFI deps)
│   ├── amadeus-io/                # MIDI (midly), MusicXML, LilyPond, ABC, WAV (hound)
│   ├── amadeus-audio/             # Built-in Rhodes/Piano synth + optional SF2 (rustysynth)
│   │                              # + native playback (cpal/rodio gated via cfg(not(wasm32)))
│   ├── amadeus-py/                # PyO3 (abi3-py311) bindings + .pyi stub generation
│   ├── amadeus-wasm/              # wasm-bindgen + tsify bindings
│   └── amadeus-cli/               # Instant terminal play/analyze/export CLI
└── packages/
    └── amadeus-ts/                # Ergonomic TypeScript SDK + Web Audio / Web MIDI player
```

### 2. Core Crate (`amadeus-core`) Modules & Rust APIs

- **`pitch.rs`**:
  - `#[derive(Copy, Clone, Eq, PartialEq, Hash, Serialize, Deserialize)]`
  - `pub struct SpelledPitchClass(i16);` (line-of-fifths TPC)
  - `pub struct Pitch { fifths: i16, octaves: i16 }`
  - `pub struct Interval { fifths: i16, octaves: i16 }`
  - Implements `Add<Interval> for Pitch`, `Sub<Pitch> for Pitch`, `Add<Interval> for Interval`, `Neg for Interval`, `FromStr`, `Display`, `enharmonics(max_alter)`, `simplify()`, `from_midi(u8, SpellingPreference)`.
- **`pcset.rs`**:
  - `#[derive(Copy, Clone, Eq, PartialEq, Hash)] pub struct PCSet(u16);` (masked to 12 bits)
  - Bitwise `BitOr`, `BitAnd`, `Not`, `transpose(i8)`, `invert(u8)`, `normal_form()`, `prime_form()`, `forte_name()`, `interval_vector() -> [u8; 6]`, `transpositional_symmetries()`, `inversional_symmetries()`, `subsets(k)`.
- **`scales.rs`**:
  - `ScaleSpec` (exact `Vec<Interval>`, never semitone-only), `Scale { tonic: SpelledPitchClass, spec: ScaleSpec }`.
  - `.pitch_classes()`, `.pcset()`, `.degree(i32)`, `.mode(usize)`, `.pitches_in_range(low, high)`, `.harmonize_tertian(size)`.
  - Comprehensive built-in catalog (diatonic, melodic minor, harmonic minor, harmonic major, symmetric/Messiaen, pentatonic, blues, bebop, exotic) + `detect_scales(PCSet, Option<SpelledPitchClass>)`.
- **`chords.rs`**:
  - `Chord { root, quality, extensions, alterations, omissions, bass }`.
  - **Zero-regex recursive-descent parser** (`Chord::from_str`) handling jazz/classical/pop ASCII & Unicode (`Δ`, `ø`, `°`, `♭`, `♯`, `alt`, `sus`, `add`, slash bass) with typed `ParseError { position, message }`.
  - Canonical formatter (`format(SymbolStyle)`), `.intervals()`, `.pitch_classes()`, `.guide_tones()`, `.tensions()`, `detect_chords(&[Pitch], DetectOptions)`.
- **`keys.rs` & `harmony.rs`**:
  - `Key { tonic, mode }`, key signatures (`-7..=7`), diatonic chords, key-aware MIDI spelling.
  - `RomanNumeral` parser/realizer (`V7/ii`, `bII6`, `vii°7/vi`, modal interchange), functional tags (`Tonic`, `Subdominant`, `Dominant`), cadence detection (`Authentic`, `Plagal`, `Half`, `Deceptive`, `Backdoor`).
- **`voicing.rs`**:
  - `Voicing(Vec<Pitch>)` (invariant: strictly ascending).
  - Spreads: `.close()`, `.invert(i32)`, `.drop2()`, `.drop3()`, `.drop24()`, `.spread()`.
  - Diagnostics: `.span_semitones()`, `.minor_ninth_rubs()`, `.low_interval_violations(LowIntervalProfile)`.
  - Voice-leading: `analyze_voice_leading(&Voicing, &Voicing) -> VoiceLeadingReport` ($L_1$, $L_2$, max leap, common tones, parallel/similar/contrary/oblique pair counts, parallel 5ths/8ves, Neo-Riemannian `P/L/R/N/S/H`).
- **`rhythm.rs`**:
  - `Rational { num: i64, den: i64 }` (normalized, exact arithmetic—zero float drift).
  - `Meter { num: u8, den: u8, grouping: Vec<u8> }`, `MetricPosition`, `.metric_strength(&Meter)`, `.is_downbeat_subdivision(Rational)`.
  - Immutable `TimedEvent<T> { onset: Rational, duration: Rational, value: T }` and `Timeline<T>` (pure sorted sequence; slicing, shifting, stretching, quantization—zero mutable `Bar` state).
- **`tuning.rs`**:
  - `pub trait TuningSystem { fn freq_hz(&self, pitch: Pitch) -> f64; }`
  - `EqualTemperament` (12-TET + arbitrary $N$-EDO), `Pythagorean`, `FiveLimitJI`, `CentsOffset`.

### 3. Notation & Immediate Audio Auditioning (`amadeus-io` & `amadeus-audio`)

To guarantee you can **hear every output by ear immediately** across Rust, Python, and Browser/TypeScript:

1. **Notation & File Export (`amadeus-io`, WASM-compatible)**:
   - **Standard MIDI File (`.mid`)**: Pure-Rust encoder/decoder via `midly` (supports multi-track, tempo/meter meta events, swing microtiming, velocity shaping, chord-symbol text markers).
   - **MusicXML (`.musicxml`)**: Clean XML emitter preserving exact enharmonic spellings (`<step>`, `<alter>`, `<octave>`), chords, and rational durations for instant inspection in MuseScore / Dorico / Sibelius.
   - **LilyPond (`.ly`)**: Clean LilyPond emitter for crisp engraving.
   - **WAV (`.wav`)**: Pure-Rust PCM writer via `hound`.
2. **Audition Synth & Playback (`amadeus-audio`)**:
   - **Render Engine (`AuditionConfig`)**:
     - `bpm: f64`, `swing_ratio: f64` (`0.50` straight to `0.66` triplet swing — essential for jazz/bebop!)
     - `strum_ms: f64` (subtle piano roll so dense voicings breathe clearly)
     - `melody_boost_db: f64` (brings out top voice in chord-melody harmonizations)
     - `voice_mask: Option<Vec<bool>>` (solo/mute individual voices, e.g. listen only to inner voice movement or outer contrary motion!)
     - `tuning: Box<dyn TuningSystem>` (audition 12-TET vs Pythagorean vs Just Intonation directly!)
   - **Built-in Zero-Asset Synth (`ElectricPianoSynth` / `WarmPianoSynth`)**: Lightweight pure-Rust polyphonic FM/additive Rhodes & mellow piano synthesizer with velocity-sensitive tine/brightness, gentle damper release, and soft limiting—works **immediately with zero `.sf2` download** on native AND WASM.
   - **Optional SoundFont2 Upgrade (`rustysynth`)**: Pass any `.sf2` path (native/Python) or `Uint8Array` (WASM) to swap to full sampled grand piano / upright bass / vibraphone.
   - **Native Speaker Output (`#[cfg(not(target_arch = "wasm32"))]`)**: Direct non-blocking or blocking playback via `cpal`/`rodio`:
     - Rust: `chord.play(&AuditionConfig::jazz())?;`
     - Python: `Chord("G13b9").play()` / `phrase.play(bpm=190, swing=0.62)` / `timeline.save_wav("out.wav")`
     - TypeScript (Browser): `await phrase.play({ bpm: 190, swing: 0.62 })` (WASM renders `Float32Array` PCM directly into Web Audio `AudioBufferSourceNode` / `AudioWorklet`, plus optional Web MIDI output).

---

## Part IV: Layer 2 Specification — `barry` (Barry Harris Superset)

### 1. Rust Workspace Topology (`barry/`) & Cross-Layer Binding Strategy

```text
barry/
├── Cargo.toml                     # Workspace depending on amadeus-core, amadeus-io, amadeus-audio
├── pyproject.toml                 # Maturin build root for Python superset wheel
├── crates/
│   ├── barry-core/                # Pure Rust Barry Harris engine (Harmonic + Melodic in tandem)
│   ├── barry-py/                  # PyO3 (abi3-py311) bindings (re-exports amadeus types cleanly)
│   ├── barry-wasm/                # wasm-bindgen + tsify bindings
│   └── barry-cli/                 # Interactive CLI (`barry scale`, `barry borrow`, `barry line --play`)
└── packages/
    └── barry-ts/                  # TypeScript superset SDK + Web Audio swing player
```

> [!WARNING]
> **Critical PyO3 / WASM Cross-Repo Binding Detail**: In Python (`PyO3`), two separate compiled `.so`/`.pyd` extension modules cannot directly downcast each other's `#[pyclass]` Rust structs across `cdylib` boundaries. Similarly, in WASM, two independent `.wasm` binaries have separate linear memories.
> **Clean Solution**:
> 1. `barry-core` depends directly on `amadeus-core` (and `amadeus-io`/`amadeus-audio`) as normal Cargo crates—100% zero-overhead native Rust composition.
> 2. `barry-py` and `barry-wasm` **compile `amadeus`'s binding layer directly inside the superset binary** and re-export the exact `amadeus` types (`Pitch`, `Chord`, `Scale`, `Voicing`, `Timeline`, `AuditionConfig`), making `barry` a **true single-import superset** in Python (`import barry as bh`) and TypeScript (`import * as bh from "barry"`).
> 3. Additionally, `barry-py` / `barry-ts` accept protocol-compatible inputs (strings like `"G7"`, tuples, or `.to_dict()` / JSON representations from a standalone `amadeus` installation) so users who install *both* packages independently still enjoy seamless interop.

### 2. Core Crate (`barry-core`) Modules (Harmonic & Melodic Built in Tandem)

#### Harmonic Pillar Modules
- **`genesis.rs`**:
  - `WholeToneFamily` (`W0`, `W1`), `DiminishedParent` (`D0`, `D1`, `D2`).
  - `.dominant_family() -> [Chord; 4]` (Four Brothers), `.minor6_family() -> [Chord; 4]`, `.major6_family(Direction) -> [Chord; 4]`, `.dom7b5_family() -> [Chord; 2]`, `.transform(raise_mask: u8, lower_mask: u8)`.
  - `DiminishedHypercube(DiminishedParent)`: 16-vertex $Q_4$ graph (`vertex_of(Chord) -> u8`, `neighbors(Chord)`, `shortest_path(Chord, Chord)`).
  - `diminished_parent_of(&Chord)`, `four_brothers(&Chord)`, `are_brothers(&Chord, &Chord)`.
- **`sixth_dim.rs`**:
  - `SixthDimKind::{Major6Dim, Minor6Dim, Dom7Dim, Dom7b5Dim}`.
  - `SixthDimScale { tonic: SpelledPitchClass, kind: SixthDimKind }` (implements `Into<Scale>`, `.as_scale()`).
  - `.tonic_chord()`, `.diminished_chord()`, `.degree_role(idx) -> DegreeRole::{Tonic, Diminished}`, `.chord_at(idx, spread, top_pitch)`, `.harmonized_cycle(spread, range)`.
  - `map_chord_to_scales(&Chord, Option<&Key>) -> Vec<ScaleMapping>` (ranked with exact `MappingRole` tags: `TonicMajor6`, `Major6On5th`, `RelativeMajor6OnB3`, `TonicMinor6`, `Minor6OnB3HalfDim`, `ImportantMinorOn5th`, `TritonesMinorOnB2`, `Major6OnB7Sus`, `DirectDom7`, `DirectDom7b5`, `BrotherSubstitution`).
  - Shortcuts: `important_minor(&Chord)`, `tritones_minor(&Chord)`.
- **`borrowing.rs`**:
  - `BorrowSpec { direction: BorrowDirection, voice_indices: Vec<usize>, step_dir: StepDirection }`.
  - `borrow(&Voicing, &SixthDimScale, &BorrowSpec) -> BorrowedVoicing` (with `borrow_count ∈ 1..=3`, detected standard chords, and resolution targets).
  - `all_borrows(&Voicing, &SixthDimScale, count: u8) -> Vec<BorrowedVoicing>`.
  - `explain_as_borrow(PCSet, &SixthDimScale) -> Option<BorrowExplanation>`.
  - `expand_static_chord(&Chord, &SixthDimScale, steps, BorrowStyle) -> Timeline<BorrowedVoicing>`.
- **`movement.rs`**:
  - `step_parallel(&Voicing, &SixthDimScale, delta: i32) -> Voicing`.
  - `step_contrary(&Voicing, &SixthDimScale, upper_delta: i32, lower_delta: i32, split: usize) -> Result<Voicing, MovementError>`.
  - `move_voices(&Voicing, &SixthDimScale, deltas: &[i32]) -> Result<Voicing, MovementError>`.
  - `reduce_voices(&Voicing, Texture::{Thirds, Sixths, Tenths, ShellPlusMover, TriadTop}) -> Voicing`.
  - `harmonize_melody(&Timeline<Pitch>, &Timeline<Chord>, &HarmonizeConfig) -> HarmonizationResult`:
    - Viterbi DP solver over Barry Harris states matching each melody pitch as the top voice (with configurable weights for contrary motion, stepwise smoothness, borrow budget, range, m9 avoidance, and chromatic passing diminished chords).
    - Returns top-$K$ competing harmonizations with full per-slice provenance—immediately playable via `.play(bpm, swing)`!

#### Melodic Pillar Modules (Built Alongside Harmonic Pillar)
- **`melody.rs`**:
  - `HalfStepRuleSpec { scale_family, start_is_chord_tone, half_step_count, locations }`.
  - `valid_half_step_rules(ScaleFamily, start_degree: u8) -> Vec<HalfStepRuleSpec>` (strictly enforcing verified beat-parity laws).
  - `descend_with_half_steps(tonic, scale_family, start_pitch, len, hs_count, start_on_downbeat) -> BebopPhrase` (returns `Timeline<AnnotatedPitch>` with per-note role `ChordTone | ScaleTone | HalfStepExtra` and verified `downbeat_chord_tone_ratio`).
  - `pivot_arpeggio(&Chord, start_pitch, Direction, drop_from_index) -> BebopPhrase`.
  - `chords_up_scale_down(tonic, scale_family, start_degree, hs_count) -> BebopPhrase`.
  - `enclose(target: Pitch, &Scale, EnclosurePattern) -> BebopPhrase`.
  - `pattern_5432(&Chord, trigger_degree: u8) -> BebopPhrase`.
  - `generate_bebop_line(&Timeline<Chord>, &Meter, start_pitch, &BebopLineConfig) -> BebopLine` (deterministic seedable solver weaving arpeggios, pivots, descending half-step scales, 5-4-3-2 cells, enclosures, and Important/Tritone's Minor shifts across changes while locking chord tones onto downbeats).

#### Unified Analysis & Reharmonization Modules
- **`analysis.rs`**:
  - `audit_melody(&Timeline<Pitch>, &Timeline<Chord>, &Meter) -> MelodyAuditReport` (scores downbeat chord-tone alignment, tags Barry Harris devices, flags parity breaks, proposes exact minimal half-step fixes).
  - `analyze_progression(&Timeline<Chord>, Option<&Key>) -> ProgressionAnalysis` (maps diminished parents, Four-Brother links, `ii-as-V` groupings, minimal-switch 6th-diminished spans).
- **`reharm.rs`**:
  - Multi-candidate deterministic reharmonizer returning labeled competing proposals alongside the unchanged baseline: `SixthDimExpansion`, `FourBrothersSub`, `MakeIiAV`, `ExpandVToIiV`, `TritonesMinorAlt`, `DiminishedPassingBridge`.

---

## Part V: Repository Placement, Comparative Learning Agenda, & Roadmap

### 1. Finalized Repositories & Toolchain

| Repository | Disk Location | Influence | License | Local Toolchain Status |
| :--- | :--- | :--- | :--- | :--- |
| **`amadeus`** | `../amadeus` (sibling workspace) | Wolfgang Amadeus Mozart | `MIT OR Apache-2.0` | `rustc`, `cargo`, `rustup`, `wasm-pack`, `python3`, `node`, `npm`, `maturin` |
| **`barry`** | `../barry` (sibling workspace) | Barry Harris | `MIT OR Apache-2.0` | Depends on `amadeus` via relative path during dev (`../amadeus/crates/...`) and versioned crates on release |

---

### 2. Intentional Decoupling & Comparative Divergence Agenda

Keeping `amadeus` and `barry` **completely decoupled** from Pocket creates a controlled experiment. Below are the exact architectural seams to compare later once both systems are battle-tested:

| Design Axis | Standalone Rust Stack (`amadeus` / `barry`) | Existing Pocket Approach | Learning Question to Evaluate Later |
| :--- | :--- | :--- | :--- |
| **Pitch Representation** | $SL_2(\mathbb{Z})$ `(fifths: i16, octaves: i16)` 4-byte `Copy` struct + `PCSet(u16)` | JSON-serializable `TypedDict` `{step, alter, octave}` + integer `0..11` | How much cleaner is algebraic transposition/spelling in `(f, o)` vs explicit `step/alter`, and what friction occurs at JSON/MCP schema boundaries? |
| **Chord Grammar** | Recursive-descent parser + rich Rust AST (`Chord`) | Strict `Literal`-validated `NamedChord` `TypedDict` | Where do free-form jazz chord symbols conflict with strict schema validation? |
| **Voicing Philosophy** | Algebraic movement (`SixthDimScale`, `BorrowOp`, contrary motion, $Q_4$ hypercube, Viterbi DP) | Profile heuristics (`shell_3_7`, `rootless_type_a_b`, `drop2_closed`, `quartal_modal`) minimizing L1 | When does rule-driven horizontal movement sound more musical than general L1 voice-leading minimization—and when does it over-constrain? |
| **Melodic Modeling** | Rhythmic parity theorem + explicit bebop device grammar (half-steps, pivots, enclosures) | General MIDI analysis / generation | Which parts of Barry's melodic parity law generalize to non-bebop styles? |
| **Auditioning Loop** | Built-in zero-asset Rust synth + swing renderer in-process (sub-millisecond iteration across CLI/Python/Browser) | DAW/FluidSynth/reference-render artifact pipeline | How much faster does instant zero-setup ear feedback accelerate music-theory library design and bug discovery? |

---

### 3. Verification & Testing Strategy

1. **Layer 1 (`amadeus`) — Property-Based Proofs (`proptest` in Rust + `pytest`/`vitest` binding parity)**:
   - Abelian group axioms on `(fifths, octaves)`: `(p + i1) + i2 == p + (i1 + i2)`, `p + (q - p) == q`, `i + (-i) == P1`.
   - Exact $SL_2(\mathbb{Z})$ bijection round-trip against `(step, alter, octave)` across `alter ∈ [-5, +5]`, `octave ∈ [-2, 12]`.
   - Chord `parse → format → parse` idempotence over 500+ jazz/classical/pop chord symbols.
   - Cross-binding parity test suite: identical JSON test vectors executed against Rust, Python (`PyO3`), and TypeScript (`WASM`) asserting bit-for-bit identical outputs (including MIDI bytes and PCM RMS/checksums!).
2. **Layer 2 (`barry`) — Exhaustive Mathematical Proofs & Ear Verification**:
   - **48-Vertex $Q_4$ Theorem Proof**: Assert all $3 \times 16 = 48$ hypercube vertices across $D_0, D_1, D_2$ partition exhaustively into `6 dim7 + 12 m6 + 12 Maj6 + 6 Dom7b5 + 12 Dom7`.
   - **Exhaustive Borrowing Proof**: Assert all 7 diatonic seventh chords of all 12 major keys are recovered by `explain_as_borrow` with exact borrow orders `(1, 2, 2, 1, 3, 0, 3)`.
   - **Exhaustive Rhythmic Parity Proof**: Across all 12 keys × all scale families × all 7 starting degrees × all valid half-step counts, assert `descend_with_half_steps` locks 100% of structural chord tones onto downbeats.
   - **Golden Jazz Standards Audition Suite**: Render WAV/MIDI fixtures for *Rhythm Changes*, *All the Things You Are*, *How High the Moon*, *Cherokee*, *Autumn Leaves*, and *Bb Blues* so every milestone is verified both mathematically AND by ear.

---

### 4. Phased Build Roadmap (Tandem Execution + Ear Feedback From Phase 1)

| Phase | Repo(s) | Deliverables | Audition & Verification Exit Criteria |
| :---: | :--- | :--- | :--- |
| **Phase 1** | `amadeus` | Workspace scaffold; `amadeus-core` (`pitch`, `pcset`, `scales`, `chords` parser/detector, `rhythm`, `tuning`); `amadeus-io` (MIDI + WAV); `amadeus-audio` (built-in Rhodes/piano synth + native `cpal`/`rodio` playback); `amadeus-cli` | `proptest` algebraic proofs green; run `amadeus play "Cmaj9#11"` and hear chords/scales immediately on speakers and WAV |
| **Phase 2** | `amadeus` | `amadeus-core` (`keys`, `harmony` Roman numerals/cadences, `voicing` spreads/voice-leading/PLR); `amadeus-io` (MusicXML + LilyPond + SF2 `rustysynth`); **`amadeus-py` (PyO3/Maturin)** + **`amadeus-wasm` + `amadeus-ts` (Web Audio player)** | Cross-binding parity suite passing across Rust, Python, and TypeScript/WASM; playable in Python REPL & browser |
| **Phase 3** | `barry` | Workspace scaffold; **Tandem Core v1**: **Harmonic** (`genesis` + $Q_4$ hypercube, `sixth_dim` 4 scales + chord-to-scale mapping, `borrowing` 1/2/3-note) **+** **Melodic** (`melody` half-step parity engine, pivots, chords-up/scale-down, enclosures); `barry-cli` | 48-vertex $Q_4$ proof, borrowing proof, and full rhythmic parity proof green; hear 6th-dim cycles, borrows, and swinging bebop half-step lines via CLI immediately |
| **Phase 4** | `barry` | **Tandem Core v2**: **Harmonic** (`movement` parallel/contrary/partial-voice + Viterbi DP melody harmonizer) **+** **Melodic** (`pattern_5432`, full multi-bar `generate_bebop_line` solver); `analysis` (melody auditor + progression analyzer) + `reharm` | Golden jazz-standard harmonizations & bebop solos generated, audited, and verified by ear (with swing + voice-part soloing) |
| **Phase 5** | `barry` | **`barry-py` (PyO3/Maturin superset)** + **`barry-wasm` + `barry-ts` (Web Audio swing player + interactive web playground)**; CI release matrix (crates.io, PyPI `abi3` wheels, npm) | Full Rust/Python/TypeScript parity suite passing; zero-setup `pip install` & `npm install` ready to play and inspect |
