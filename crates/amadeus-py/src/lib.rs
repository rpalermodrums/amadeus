//! Python bindings (`PyO3` `abi3-py311`) for `amadeus`.

use amadeus_audio::{
    chord_to_timeline, play_buffer, progression_to_timeline, render_chord, render_progression,
    render_scale, scale_to_timeline, AuditionConfig, SynthPatch,
};
use amadeus_core::{
    analyze_chord_in_key as core_analyze_chord, analyze_voice_leading as core_analyze_vl,
    detect_chords as core_detect_chords, find_key as core_find_key,
    neo_riemannian_shortest_path as core_neo_riemannian_path,
    voice_lead_progression as core_voice_lead, Chord as CoreChord, Fretboard,
    Interval as CoreInterval, Key as CoreKey, Meter, Pitch as CorePitch, Rational,
    Scale as CoreScale, SymbolStyle, VoiceLeadConfig, Voicing as CoreVoicing, VoicingStyle,
};
use amadeus_io::{
    encode_lilypond, encode_midi_bytes, encode_musicxml, encode_wav_bytes, MidiOptions,
};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::PyBytes;

fn to_py_err(e: impl std::fmt::Display) -> PyErr {
    PyValueError::new_err(e.to_string())
}

#[pyclass(name = "Interval", frozen)]
#[derive(Clone, Copy)]
pub struct PyInterval {
    pub inner: CoreInterval,
}

#[pymethods]
impl PyInterval {
    #[new]
    fn new(spec: &str) -> PyResult<Self> {
        Ok(Self {
            inner: spec.parse().map_err(to_py_err)?,
        })
    }

    #[getter]
    fn semitones(&self) -> i16 {
        self.inner.semitones()
    }

    #[getter]
    fn generic_number(&self) -> u16 {
        self.inner.generic_number()
    }

    #[getter]
    fn quality(&self) -> String {
        self.inner.quality()
    }

    fn invert(&self) -> Self {
        Self {
            inner: self.inner.invert(),
        }
    }

    fn __neg__(&self) -> Self {
        Self { inner: -self.inner }
    }

    fn __add__(&self, other: &PyInterval) -> Self {
        Self {
            inner: self.inner + other.inner,
        }
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }

    fn __repr__(&self) -> String {
        format!("Interval('{}')", self.inner)
    }

    fn __eq__(&self, other: &PyInterval) -> bool {
        self.inner == other.inner
    }
}

#[pyclass(name = "Pitch", frozen)]
#[derive(Clone, Copy)]
pub struct PyPitch {
    pub inner: CorePitch,
}

#[pymethods]
impl PyPitch {
    #[new]
    fn new(spec: &str) -> PyResult<Self> {
        Ok(Self {
            inner: spec.parse().map_err(to_py_err)?,
        })
    }

    #[getter]
    fn midi(&self) -> Option<u8> {
        self.inner.midi()
    }

    #[getter]
    fn fifths(&self) -> i16 {
        self.inner.fifths
    }

    #[getter]
    fn octaves(&self) -> i16 {
        self.inner.octaves
    }

    #[getter]
    fn octave(&self) -> i16 {
        self.inner.octave()
    }

    #[getter]
    fn alter(&self) -> i16 {
        self.inner.alter()
    }

    #[getter]
    fn chroma(&self) -> u8 {
        self.inner.chroma()
    }

    fn respell(&self, k: i16) -> Self {
        Self {
            inner: self.inner.respell(k),
        }
    }

    fn is_enharmonic(&self, other: &PyPitch) -> bool {
        self.inner.is_enharmonic(other.inner)
    }

    fn __add__(&self, interval: &PyInterval) -> Self {
        Self {
            inner: self.inner + interval.inner,
        }
    }

    fn __sub__(&self, other: &PyPitch) -> PyInterval {
        PyInterval {
            inner: self.inner - other.inner,
        }
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }

    fn __repr__(&self) -> String {
        format!("Pitch('{}')", self.inner)
    }

    fn __eq__(&self, other: &PyPitch) -> bool {
        self.inner == other.inner
    }
}

#[pyclass(name = "Chord", frozen)]
#[derive(Clone)]
pub struct PyChord {
    pub inner: CoreChord,
}

#[pymethods]
impl PyChord {
    #[new]
    fn new(symbol: &str) -> PyResult<Self> {
        Ok(Self {
            inner: symbol.parse().map_err(to_py_err)?,
        })
    }

    #[getter]
    fn notes(&self) -> Vec<String> {
        self.inner
            .pitch_classes()
            .iter()
            .map(|p| p.to_string())
            .collect()
    }

    #[getter]
    fn intervals(&self) -> Vec<String> {
        self.inner.intervals().iter().map(|i| i.to_string()).collect()
    }

    #[getter]
    fn guide_tones(&self) -> Vec<String> {
        self.inner
            .guide_tones()
            .iter()
            .map(|p| p.to_string())
            .collect()
    }

    #[getter]
    fn tensions(&self) -> Vec<String> {
        self.inner
            .tensions()
            .iter()
            .map(|p| p.to_string())
            .collect()
    }

    #[getter]
    fn unicode(&self) -> String {
        self.inner.format(SymbolStyle::Unicode)
    }

    fn transpose(&self, interval: &str) -> PyResult<Self> {
        let iv: CoreInterval = interval.parse().map_err(to_py_err)?;
        Ok(Self {
            inner: self.inner.transpose(iv),
        })
    }

    #[pyo3(signature = (octave=3))]
    fn voicing(&self, octave: i16) -> PyResult<PyVoicing> {
        Ok(PyVoicing {
            inner: CoreVoicing::from_chord(&self.inner, octave).map_err(to_py_err)?,
        })
    }

    #[pyo3(signature = (octave=3, bpm=120.0, piano=false))]
    fn play(&self, octave: i16, bpm: f64, piano: bool) -> PyResult<()> {
        let cfg = AuditionConfig {
            bpm,
            patch: if piano {
                SynthPatch::WarmPiano
            } else {
                SynthPatch::ElectricPiano
            },
            ..Default::default()
        };
        let buf = render_chord(&self.inner, octave, Rational::from_int(2), &cfg);
        play_buffer(&buf).map_err(to_py_err)
    }

    #[pyo3(signature = (octave=3, bpm=120.0))]
    fn to_wav_bytes<'py>(&self, py: Python<'py>, octave: i16, bpm: f64) -> PyResult<Bound<'py, PyBytes>> {
        let buf = render_chord(
            &self.inner,
            octave,
            Rational::from_int(2),
            &AuditionConfig { bpm, ..Default::default() },
        );
        let wav = encode_wav_bytes(&buf.samples, buf.sample_rate, 2).map_err(to_py_err)?;
        Ok(PyBytes::new(py, &wav))
    }

    #[pyo3(signature = (octave=3, bpm=120.0))]
    fn to_midi_bytes<'py>(&self, py: Python<'py>, octave: i16, bpm: f64) -> PyResult<Bound<'py, PyBytes>> {
        let tl = chord_to_timeline(&self.inner, octave, Rational::from_int(2));
        let mid = encode_midi_bytes(&tl, &MidiOptions { bpm, ..Default::default() }).map_err(to_py_err)?;
        Ok(PyBytes::new(py, &mid))
    }

    #[pyo3(signature = (octave=3))]
    fn to_musicxml(&self, octave: i16) -> String {
        let tl = chord_to_timeline(&self.inner, octave, Rational::from_int(4));
        encode_musicxml(&tl, &self.inner.to_string(), Meter::COMMON, 0)
    }

    #[pyo3(signature = (octave=3, bpm=120))]
    fn to_lilypond(&self, octave: i16, bpm: u16) -> String {
        let tl = chord_to_timeline(&self.inner, octave, Rational::from_int(4));
        encode_lilypond(&tl, &self.inner.to_string(), Meter::COMMON, bpm)
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }

    fn __repr__(&self) -> String {
        format!("Chord('{}')", self.inner)
    }
}

#[pyclass(name = "Voicing", frozen)]
#[derive(Clone)]
pub struct PyVoicing {
    pub inner: CoreVoicing,
}

#[pymethods]
impl PyVoicing {
    #[new]
    fn new(pitches: Vec<String>) -> PyResult<Self> {
        let parsed: Vec<CorePitch> = pitches
            .iter()
            .map(|s| s.parse())
            .collect::<Result<_, _>>()
            .map_err(to_py_err)?;
        Ok(Self {
            inner: CoreVoicing::new(parsed).map_err(to_py_err)?,
        })
    }

    #[getter]
    fn pitches(&self) -> Vec<PyPitch> {
        self.inner.pitches().iter().map(|&p| PyPitch { inner: p }).collect()
    }

    fn close(&self) -> Self {
        Self { inner: self.inner.close() }
    }

    fn invert(&self, steps: i32) -> Self {
        Self { inner: self.inner.invert(steps) }
    }

    fn drop2(&self) -> PyResult<Self> {
        Ok(Self { inner: self.inner.drop2().map_err(to_py_err)? })
    }

    fn drop3(&self) -> PyResult<Self> {
        Ok(Self { inner: self.inner.drop3().map_err(to_py_err)? })
    }

    fn drop24(&self) -> PyResult<Self> {
        Ok(Self { inner: self.inner.drop24().map_err(to_py_err)? })
    }

    fn minor_ninth_rubs(&self) -> Vec<(usize, usize)> {
        self.inner.minor_ninth_rubs()
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

#[pyclass(name = "Scale", frozen)]
#[derive(Clone)]
pub struct PyScale {
    pub inner: CoreScale,
}

#[pymethods]
impl PyScale {
    #[new]
    fn new(spec: &str) -> PyResult<Self> {
        Ok(Self {
            inner: CoreScale::parse(spec).map_err(to_py_err)?,
        })
    }

    #[getter]
    fn notes(&self) -> Vec<String> {
        self.inner.pitch_classes().iter().map(|p| p.to_string()).collect()
    }

    fn mode(&self, degree: usize) -> PyResult<Self> {
        Ok(Self {
            inner: self.inner.mode(degree).map_err(to_py_err)?,
        })
    }

    #[pyo3(signature = (octave=4, bpm=160.0, swing=0.58))]
    fn play(&self, octave: i16, bpm: f64, swing: f64) -> PyResult<()> {
        let cfg = AuditionConfig {
            bpm,
            swing_ratio: swing,
            strum_ms: 0.0,
            ..Default::default()
        };
        let buf = render_scale(&self.inner, octave, true, &cfg);
        play_buffer(&buf).map_err(to_py_err)
    }

    #[pyo3(signature = (octave=4, bpm=140))]
    fn to_lilypond(&self, octave: i16, bpm: u16) -> String {
        let tl = scale_to_timeline(&self.inner, octave, true);
        encode_lilypond(&tl, &self.inner.to_string(), Meter::COMMON, bpm)
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

#[pyclass(name = "Key", frozen)]
#[derive(Clone, Copy)]
pub struct PyKey {
    pub inner: CoreKey,
}

#[pymethods]
impl PyKey {
    #[new]
    fn new(spec: &str) -> PyResult<Self> {
        Ok(Self {
            inner: spec.parse().map_err(to_py_err)?,
        })
    }

    #[getter]
    fn signature_fifths(&self) -> i16 {
        self.inner.signature_fifths()
    }

    fn diatonic_seventh(&self, degree: u8) -> PyResult<PyChord> {
        Ok(PyChord {
            inner: self.inner.diatonic_seventh(degree).map_err(to_py_err)?,
        })
    }

    fn relative(&self) -> Self {
        Self { inner: self.inner.relative() }
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

#[pyfunction]
#[pyo3(signature = (pitches, allow_rootless=false))]
pub fn detect_chords(pitches: Vec<String>, allow_rootless: bool) -> PyResult<Vec<(String, i32)>> {
    let parsed: Vec<CorePitch> = pitches
        .iter()
        .map(|s| s.parse())
        .collect::<Result<_, _>>()
        .map_err(to_py_err)?;
    Ok(core_detect_chords(&parsed, allow_rootless)
        .into_iter()
        .take(10)
        .map(|m| (m.chord.to_string(), m.score))
        .collect())
}

#[pyfunction]
pub fn analyze_chord_in_key(chord: &PyChord, key: &PyKey) -> (String, String, bool, bool) {
    let a = core_analyze_chord(&chord.inner, &key.inner);
    (a.roman, format!("{:?}", a.function), a.is_diatonic, a.is_tritone_sub)
}

#[pyfunction]
pub fn analyze_voice_leading(v1: &PyVoicing, v2: &PyVoicing) -> (u32, usize, usize, Vec<i16>) {
    let r = core_analyze_vl(&v1.inner, &v2.inner);
    (r.l1_semitones, r.contrary_pairs, r.common_tones, r.voice_motions)
}

#[pyfunction]
#[pyo3(signature = (symbols, octave=3, beats=2, bpm=140.0, swing=0.62, piano=false))]
pub fn play_progression(
    symbols: Vec<String>,
    octave: i16,
    beats: i64,
    bpm: f64,
    swing: f64,
    piano: bool,
) -> PyResult<()> {
    let chords: Vec<CoreChord> = symbols
        .iter()
        .map(|s| s.parse())
        .collect::<Result<_, _>>()
        .map_err(to_py_err)?;
    let cfg = AuditionConfig {
        bpm,
        swing_ratio: swing,
        patch: if piano { SynthPatch::WarmPiano } else { SynthPatch::ElectricPiano },
        ..Default::default()
    };
    let buf = render_progression(&chords, octave, Rational::from_int(beats.max(1)), &cfg);
    play_buffer(&buf).map_err(to_py_err)
}

#[pyfunction]
#[pyo3(signature = (symbols, octave=3, beats=2, bpm=140.0, swing=0.62))]
pub fn progression_to_midi<'py>(
    py: Python<'py>,
    symbols: Vec<String>,
    octave: i16,
    beats: i64,
    bpm: f64,
    swing: f64,
) -> PyResult<Bound<'py, PyBytes>> {
    let chords: Vec<CoreChord> = symbols
        .iter()
        .map(|s| s.parse())
        .collect::<Result<_, _>>()
        .map_err(to_py_err)?;
    let tl = progression_to_timeline(&chords, octave, Rational::from_int(beats.max(1)));
    let bytes = encode_midi_bytes(&tl, &MidiOptions { bpm, swing_ratio: swing, ..Default::default() })
        .map_err(to_py_err)?;
    Ok(PyBytes::new(py, &bytes))
}

#[pyfunction]
#[pyo3(signature = (symbols, style="rootless"))]
pub fn voice_lead(symbols: Vec<String>, style: &str) -> PyResult<Vec<Vec<String>>> {
    let chords: Vec<CoreChord> = symbols
        .iter()
        .map(|s| s.parse())
        .collect::<Result<_, _>>()
        .map_err(to_py_err)?;
    let cfg = match style.to_ascii_lowercase().as_str() {
        "rootless" => VoiceLeadConfig::rootless(),
        "satb" => VoiceLeadConfig::satb(),
        "close" => VoiceLeadConfig { style: VoicingStyle::Close, ..Default::default() },
        "drop3" => VoiceLeadConfig { style: VoicingStyle::Drop3, ..Default::default() },
        "shell" => VoiceLeadConfig { style: VoicingStyle::Shell37PlusBass, ..Default::default() },
        "quartal" => VoiceLeadConfig { style: VoicingStyle::Quartal, ..Default::default() },
        _ => VoiceLeadConfig::default(),
    };
    let res = core_voice_lead(&chords, &cfg).map_err(to_py_err)?;
    Ok(res
        .voicings
        .into_iter()
        .map(|v| v.pitches().iter().map(|p| p.to_string()).collect())
        .collect())
}

#[pyfunction]
#[pyo3(signature = (symbol, octave=3, drop2=true))]
pub fn guitar_fingerings(symbol: &str, octave: i16, drop2: bool) -> PyResult<Vec<String>> {
    let chord: CoreChord = symbol.parse().map_err(to_py_err)?;
    let mut v = CoreVoicing::from_chord(&chord, octave).map_err(to_py_err)?.close();
    if drop2 && v.len() >= 4 {
        v = v.drop2().map_err(to_py_err)?;
    }
    Ok(Fretboard::guitar_standard()
        .find_voicings(&v, 4, false)
        .into_iter()
        .take(8)
        .map(|f| f.chord_box)
        .collect())
}

#[pyfunction]
pub fn find_key(pitches: Vec<String>) -> PyResult<Vec<(String, f64)>> {
    let weighted: Vec<(CorePitch, f64)> = pitches
        .iter()
        .map(|s| s.parse::<CorePitch>().map(|p| (p, 1.0)))
        .collect::<Result<_, _>>()
        .map_err(to_py_err)?;
    Ok(core_find_key(&weighted)
        .into_iter()
        .take(6)
        .map(|e| (e.key.to_string(), e.correlation))
        .collect())
}

#[pyfunction]
pub fn neo_riemannian_path(
    from_chord: &str,
    to_chord: &str,
) -> PyResult<Option<(String, String, String, usize, Option<String>)>> {
    let a: CoreChord = from_chord.parse().map_err(to_py_err)?;
    let b: CoreChord = to_chord.parse().map_err(to_py_err)?;
    Ok(core_neo_riemannian_path(&a, &b).map(|p| {
        (p.from_triad, p.to_triad, p.ops, p.distance, p.named_compound)
    }))
}

/// Register all `amadeus` classes and functions onto any PyO3 module (reusable by `barry-py`!).
pub fn register_amadeus(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyInterval>()?;
    m.add_class::<PyPitch>()?;
    m.add_class::<PyChord>()?;
    m.add_class::<PyVoicing>()?;
    m.add_class::<PyScale>()?;
    m.add_class::<PyKey>()?;
    m.add_function(wrap_pyfunction!(detect_chords, m)?)?;
    m.add_function(wrap_pyfunction!(analyze_chord_in_key, m)?)?;
    m.add_function(wrap_pyfunction!(analyze_voice_leading, m)?)?;
    m.add_function(wrap_pyfunction!(play_progression, m)?)?;
    m.add_function(wrap_pyfunction!(progression_to_midi, m)?)?;
    m.add_function(wrap_pyfunction!(voice_lead, m)?)?;
    m.add_function(wrap_pyfunction!(guitar_fingerings, m)?)?;
    m.add_function(wrap_pyfunction!(find_key, m)?)?;
    m.add_function(wrap_pyfunction!(neo_riemannian_path, m)?)?;
    Ok(())
}

#[pymodule]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    register_amadeus(m)
}
