# `amadeus-music` — Python Bindings for `amadeus` (`v1.0.0`)

Native `PyO3` (`abi3-py311`) Python wheel with complete `.pyi` type stubs (`python/amadeus/__init__.pyi`) for the [`amadeus`](../README.md) pure-Rust algebraic music theory, notation I/O, and zero-asset audio engine.

## Build & Install (`maturin`)

```bash
# From the amadeus repository root inside a Python 3.11+ virtual environment:
maturin develop --manifest-path crates/amadeus-py/Cargo.toml --release
```

## Quick Example

```python
import amadeus

print(amadeus.voice_lead(["Dm7", "G7", "Cmaj7"], style="rootless"))
print(amadeus.neo_riemannian_path("C", "Ab"))
print(amadeus.spell_midi_notes([61, 64, 68, 72]))
print(amadeus.analyze_pcset([0, 4, 7]))
print(amadeus.analyze_spiral_tension_chords(["Cmaj7", "Dm7", "G7", "Cmaj7"], "C major"))
print(amadeus.analyze_corpus_batch([("chords", "Cmaj7 Dm7 G7 Cmaj7"), ("chords", "Am Dm7 E7 Am")]))
```

## License

Dual-licensed under **MIT OR Apache-2.0**.
