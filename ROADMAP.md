# Multi-Phase Build Tracker: `amadeus` & `barry`

## Phases 1–5 (v0.1 Foundation — Complete & Pushed)
- [x] **Phase 1**: `amadeus` core ($SL_2(\mathbb{Z})$ pitch lattice, `PCSet`, scales, chords, rhythm, tuning), MIDI/WAV I/O, Rhodes/piano synth & native playback, CLI
- [x] **Phase 2**: `amadeus` keys, Roman numerals/cadences, voicing spreads/PLR, MusicXML/LilyPond, `rustysynth` SF2, PyO3 & WASM/TS crates
- [x] **Phase 3**: `barry` tandem core v1 (Chromatic Genesis, $Q_4$ hypercube, 4 scales of chords, borrowing, half-step parity engine, pivots, enclosures) + exhaustive proofs
- [x] **Phase 4**: `barry` tandem core v2 (movement, Viterbi DP harmonizer, 5-4-3-2, bebop line generator, auditor, reharmonizer)
- [x] **Phase 5**: `barry` PyO3 superset, WASM/TS crate, CI workflows, published to `rpalermodrums/amadeus` and `rpalermodrums/barry`

## Phase 6 — `amadeus` v0.2: Deep Theory, Voice-Leading Solver, & Instrument Geometry
- [x] `amadeus-core/src/pcset.rs`: Forte set-class naming (`forte_name()` across trichords, tetrachords, pentachords, hexachords, septachords, octachords)
- [x] `amadeus-core/src/keys.rs`: Krumhansl-Schmuckler / Temperley tonal profile `find_key()` across all 24 major/minor keys
- [x] `amadeus-core/src/counterpoint.rs`: Multi-style Viterbi DP progression voice-leader (`Close`, `Drop2`, `Drop3`, `Rootless`, `Shell37PlusBass`, `Quartal`, `SatbClassical` with parallel-5th/8ve & LIL enforcement)
- [x] `amadeus-core/src/instrument.rs`: Playable `Fretboard` engine (guitar, drop-D, 7-string, bass, ukulele; ergonomic voicing fingerings + ASCII chord diagrams) & `PianoSpan` hand-split checker
- [x] `amadeus-cli`: Add `voice-lead`, `fret`, `find-key`, `analyze-prog`, and `--musicxml` / `--lilypond` export flags
- [x] `amadeus-wasm` & `amadeus-py`: Expose voice-leading solver, fretboard diagrams, Forte names, and key finder; built optimized `.wasm` bundle via `wasm-pack`

## Phase 7 — `barry` v0.2: Counterpoint Mastery, Barline Bebop Craft, Jazz Standards Corpus, & Live Web Playground
- [x] `barry-core/src/movement.rs`: Static-melody inner-voice movement (`move_under_melody`), automated multi-step contrary-motion cycles (`contrary_motion_cycle`), and Alan Kingstone–style guitar Drop-2/Drop-3 fretboard mapping (`guitar_drop_cycle`)
- [x] `barry-core/src/melody.rs`: Barline guide-tone connector (resolving into beat-1 3rd/7th of next chord), parent diminished 7th arpeggio device (`diminished_arpeggio_on_dom`), and 3-part jazz trio arrangement builder (`build_trio_arrangement`: walking bass + Drop-2 comping + bebop solo)
- [x] `barry-core/src/standards.rs`: Built-in Barry Harris pedagogical corpus (`autumn-leaves`, `rhythm-changes`, `all-the-things`, `jazz-blues`, `cherokee-bridge`)
- [x] `barry-cli`: Add `standard`, `contrary`, `under-melody`, `fret-cycle`, plus `--solo-voice` (`all | melody | comp | bass`) and MusicXML/LilyPond export
- [x] `barry-wasm`, `barry-py`, & Interactive Browser Studio (`packages/barry-ts/demo/index.html`): Built optimized `.wasm` bundle via `wasm-pack`, verified all tests & proofs, committed & pushed both repos
