//! Python bindings (`PyO3` `abi3-py311`) for `amadeus`.

use amadeus_audio::{
    chord_to_timeline, play_buffer, progression_to_timeline, render_chord, render_progression,
    render_scale, scale_to_timeline, AuditionConfig, SynthPatch,
};
use amadeus_core::{
    analyze_chord_in_key as core_analyze_chord,
    analyze_gttm_chord_reduction as core_gttm_chord_reduction,
    analyze_spiral_tension_chords as core_spiral_tension_chords,
    analyze_voice_leading as core_analyze_vl, compare_tunings as core_compare_tunings,
    detect_chords as core_detect_chords, find_key as core_find_key,
    find_key_with_profile as core_find_key_with_profile,
    neo_riemannian_shortest_path as core_neo_riemannian_path, parse_figured_bass_line,
    realize_figured_bass as core_realize_fb, reduce_at_threshold as core_reduce_at_threshold,
    separate_voices_vosa as core_separate_vosa, solve_species_counterpoint as core_solve_cp,
    spell_midi_notes as core_spell_midi, voice_lead_progression as core_voice_lead,
    Chord as CoreChord, CounterpointPosition, Dialect, EqualTemperament, FiveLimitJI, Fretboard,
    Interval as CoreInterval, Key as CoreKey, KeyProfile, Meter, PCSet, Pitch as CorePitch,
    Ps13Config, Pythagorean, QuarterCommaMeantone, Rational, RomanNumeral, Scale as CoreScale,
    SpeciesKind, SpelledEdo, SpellingPreference, SymbolStyle, TimedEvent, Timeline, ToneRow,
    VoiceLeadConfig, Voicing as CoreVoicing, VoicingStyle, WellTemperament,
};
use amadeus_io::{
    decode_abc as core_decode_abc, decode_kern as core_decode_kern, decode_mei as core_decode_mei,
    decode_midi2_clip_bytes, decode_midi_spelled as core_decode_midi_spelled,
    decode_musicxml as core_decode_musicxml, decode_musicxml_score,
    decode_romantext as core_decode_romantext, encode_abc as core_encode_abc, encode_lilypond,
    encode_mei_score as core_encode_mei_score, encode_midi2_hz_clip_bytes, encode_midi_bytes,
    encode_musicxml, encode_musicxml_score, encode_wav_bytes, Midi2Options, MidiOptions,
    MtsTuningTable,
};
use amadeus_score::Score;
use amadeus_xenharmonic::{
    generate_cps as core_generate_cps, generate_mos as core_generate_mos, RegularTemperament,
};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::PyBytes;
use rayon::prelude::*;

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

type NeoRiemannianPathTuple = (String, String, String, usize, Option<String>);
type PcSetInfoTuple = (
    Option<String>,
    Vec<u8>,
    Vec<u8>,
    [u8; 6],
    Option<String>,
    Option<String>,
);
type TimedNoteTuple = (f64, f64, String);
type DecodedMidiSpelled = (f64, Vec<TimedNoteTuple>);
type DecodedKernTuple = (String, f64, i16, Vec<TimedNoteTuple>);
type RomanSpanTuple = (i32, f64, String, String, Option<String>);
type DecodedRomanTextTuple = (String, Vec<RomanSpanTuple>);
type TuningRowTuple = (String, String, Vec<(String, f64, f64)>);

#[pyfunction]
pub fn neo_riemannian_path(
    from_chord: &str,
    to_chord: &str,
) -> PyResult<Option<NeoRiemannianPathTuple>> {
    let a: CoreChord = from_chord.parse().map_err(to_py_err)?;
    let b: CoreChord = to_chord.parse().map_err(to_py_err)?;
    Ok(core_neo_riemannian_path(&a, &b).map(|p| {
        (p.from_triad, p.to_triad, p.ops, p.distance, p.named_compound)
    }))
}

#[pyfunction]
#[pyo3(signature = (midis, durations=None))]
pub fn spell_midi_notes(midis: Vec<u8>, durations: Option<Vec<f64>>) -> PyResult<Vec<String>> {
    let notes: Vec<(u8, f64)> = midis
        .into_iter()
        .enumerate()
        .map(|(i, m)| {
            let d = durations
                .as_ref()
                .and_then(|v| v.get(i).copied())
                .unwrap_or(1.0);
            (m, d)
        })
        .collect();
    let spelled = core_spell_midi(&notes, &Ps13Config::default()).map_err(to_py_err)?;
    Ok(spelled.into_iter().map(|p| p.to_string()).collect())
}

#[pyfunction]
#[pyo3(signature = (pitches, profile="temperley"))]
pub fn find_key_with_profile(pitches: Vec<String>, profile: &str) -> PyResult<Vec<(String, f64)>> {
    let weighted: Vec<(CorePitch, f64)> = pitches
        .iter()
        .map(|s| s.parse::<CorePitch>().map(|p| (p, 1.0)))
        .collect::<Result<_, _>>()
        .map_err(to_py_err)?;
    let prof = match profile.to_ascii_lowercase().as_str() {
        "temperley" | "tkp" | "temperley_kostka_payne" => KeyProfile::TemperleyKostkaPayne,
        "bellman" | "bb" | "bellman_budge" => KeyProfile::BellmanBudge,
        _ => KeyProfile::KrumhanslKessler,
    };
    Ok(core_find_key_with_profile(&weighted, prof)
        .into_iter()
        .take(6)
        .map(|e| (e.key.to_string(), e.correlation))
        .collect())
}

#[pyfunction]
pub fn analyze_pcset(pcs: Vec<u8>) -> PcSetInfoTuple {
    let info = PCSet::from_pcs(pcs).describe();
    (
        info.forte,
        info.prime_form,
        info.normal_form,
        info.interval_vector,
        info.z_mate_forte,
        info.complement_forte,
    )
}

#[pyfunction]
pub fn twelve_tone_matrix(row: Vec<u8>) -> PyResult<(Vec<Vec<u8>>, bool, bool)> {
    if row.len() != 12 {
        return Err(PyValueError::new_err("tone row must have exactly 12 pitch classes"));
    }
    let mut arr = [0u8; 12];
    arr.copy_from_slice(&row);
    let tr = ToneRow::new(arr).map_err(to_py_err)?;
    let comb = tr.hexachordal_combinatoriality();
    Ok((
        tr.matrix().iter().map(|r| r.to_vec()).collect(),
        tr.is_all_interval(),
        comb.is_all_combinatorial,
    ))
}

#[pyfunction]
#[pyo3(signature = (cantus_notes, key_str, species="first", position="above"))]
pub fn solve_species_counterpoint(
    cantus_notes: Vec<String>,
    key_str: &str,
    species: &str,
    position: &str,
) -> PyResult<(Vec<Vec<String>>, usize, String)> {
    let cf: Vec<CorePitch> = cantus_notes
        .iter()
        .map(|s| s.parse::<CorePitch>())
        .collect::<Result<_, _>>()
        .map_err(to_py_err)?;
    let key: CoreKey = key_str.parse().map_err(to_py_err)?;
    let sp = match species.trim().to_ascii_lowercase().as_str() {
        "fifth" | "florid" | "5" => SpeciesKind::Fifth,
        "fourth" | "4" => SpeciesKind::Fourth,
        "third" | "3" => SpeciesKind::Third,
        "second" | "2" => SpeciesKind::Second,
        _ => SpeciesKind::First,
    };
    let pos = if position.eq_ignore_ascii_case("below") {
        CounterpointPosition::Below
    } else {
        CounterpointPosition::Above
    };
    let sol = core_solve_cp(&cf, &key, sp, pos).map_err(to_py_err)?;
    let lines = sol.steps.into_iter().map(|s| s.counterpoint).collect();
    Ok((lines, sol.parallel_5ths_8ves, sol.rule_summary))
}

#[pyfunction]
pub fn realize_figured_bass(
    spec: &str,
    key_str: &str,
) -> PyResult<(Vec<Vec<String>>, u32, usize)> {
    let key: CoreKey = key_str.parse().map_err(to_py_err)?;
    let events = parse_figured_bass_line(spec).map_err(to_py_err)?;
    let real = core_realize_fb(&events, &key).map_err(to_py_err)?;
    let satb = real.steps.into_iter().map(|s| s.pitches).collect();
    Ok((satb, real.total_l1_semitones, real.parallel_fifths_octaves))
}

#[pyfunction]
pub fn decode_midi_spelled(bytes: &[u8]) -> PyResult<DecodedMidiSpelled> {
    let (bpm, tl) = core_decode_midi_spelled(bytes).map_err(to_py_err)?;
    let notes = tl
        .events()
        .iter()
        .map(|ev| (ev.onset.to_f64(), ev.duration.to_f64(), ev.value.pitch.to_string()))
        .collect();
    Ok((bpm, notes))
}

#[pyfunction]
pub fn decode_kern(text: &str) -> PyResult<DecodedKernTuple> {
    let dec = core_decode_kern(text).map_err(to_py_err)?;
    let notes = dec
        .timeline
        .events()
        .iter()
        .map(|ev| (ev.onset.to_f64(), ev.duration.to_f64(), ev.value.pitch.to_string()))
        .collect();
    Ok((dec.title, dec.bpm, dec.key_fifths, notes))
}

#[pyfunction]
pub fn decode_romantext(text: &str) -> PyResult<DecodedRomanTextTuple> {
    let score = core_decode_romantext(text).map_err(to_py_err)?;
    let spans = score
        .spans
        .into_iter()
        .map(|s| (s.measure, s.beat, s.key, s.roman, s.chord_symbol))
        .collect();
    Ok((score.title, spans))
}

#[pyfunction]
#[pyo3(signature = (pitch_names, tonic_name="C4"))]
pub fn compare_tunings(
    pitch_names: Vec<String>,
    tonic_name: &str,
) -> PyResult<Vec<TuningRowTuple>> {
    let pitches: Vec<CorePitch> = pitch_names
        .iter()
        .map(|s| s.parse::<CorePitch>())
        .collect::<Result<_, _>>()
        .map_err(to_py_err)?;
    let tonic: CorePitch = tonic_name.parse().map_err(to_py_err)?;
    Ok(core_compare_tunings(&pitches, tonic)
        .into_iter()
        .map(|row| {
            let notes = row
                .notes
                .into_iter()
                .map(|m| (m.pitch, m.hz, m.cents_vs_12tet))
                .collect();
            (row.id, row.name, notes)
        })
        .collect())
}

#[pyfunction]
#[pyo3(signature = (roman, key_str, dialect="classical"))]
pub fn parse_roman_with_dialect(
    roman: &str,
    key_str: &str,
    dialect: &str,
) -> PyResult<(String, u8, String, Vec<String>)> {
    let d = if dialect.eq_ignore_ascii_case("classical") {
        Dialect::Classical
    } else {
        Dialect::Jazz
    };
    let rn = RomanNumeral::parse_with_dialect(roman, d).map_err(to_py_err)?;
    let key: CoreKey = key_str.parse().map_err(to_py_err)?;
    let chord = rn.realize(&key).map_err(to_py_err)?;
    let pcs = rn
        .realize_pitch_classes(&key)
        .map_err(to_py_err)?
        .into_iter()
        .map(|p| p.to_string())
        .collect();
    Ok((
        rn.format_with_dialect(d),
        rn.inversion_index(),
        chord.format_with_dialect(SymbolStyle::Ascii, d),
        pcs,
    ))
}

#[pyfunction]
pub fn musicxml_to_score_json(xml: &str) -> PyResult<String> {
    let score = decode_musicxml_score(xml).map_err(to_py_err)?;
    serde_json::to_string(&score).map_err(to_py_err)
}

#[pyfunction]
pub fn score_json_to_musicxml(score_json: &str) -> PyResult<String> {
    let score: Score = serde_json::from_str(score_json).map_err(to_py_err)?;
    Ok(encode_musicxml_score(&score))
}

type SpiralWindowTuple = (String, f64, f64, f64, String);
type SpiralTensionTuple = (f64, f64, f64, f64, Vec<SpiralWindowTuple>);
type VoiceStreamTuple = (String, f64, Vec<TimedNoteTuple>);
type CorpusItemResult = (usize, String, f64, usize, String);

#[pyfunction]
pub fn analyze_spiral_tension_chords(
    symbols: Vec<String>,
    key_str: &str,
) -> PyResult<SpiralTensionTuple> {
    let key: CoreKey = key_str.parse().map_err(to_py_err)?;
    let chords: Vec<CoreChord> = symbols
        .iter()
        .map(|s| s.parse::<CoreChord>())
        .collect::<Result<_, _>>()
        .map_err(to_py_err)?;
    let rep = core_spiral_tension_chords(&chords, &key);
    let windows = rep
        .windows
        .into_iter()
        .map(|w| {
            (
                w.label,
                w.tensile_strain,
                w.cloud_diameter,
                w.cloud_momentum,
                w.closest_key,
            )
        })
        .collect();
    Ok((
        rep.mean_tensile_strain,
        rep.max_tensile_strain,
        rep.mean_cloud_diameter,
        rep.mean_cloud_momentum,
        windows,
    ))
}

#[pyfunction]
#[pyo3(signature = (notes, max_voices=None))]
pub fn separate_voices_vosa(
    notes: Vec<(f64, f64, String)>,
    max_voices: Option<usize>,
) -> PyResult<Vec<VoiceStreamTuple>> {
    let mut evs = Vec::with_capacity(notes.len());
    for (onset_f, dur_f, pitch_s) in notes {
        let p: CorePitch = pitch_s.parse().map_err(to_py_err)?;
        let onset = Rational::new((onset_f * 16.0).round() as i64, 16).unwrap_or(Rational::ZERO);
        let dur = Rational::new((dur_f * 16.0).round().max(1.0) as i64, 16).unwrap_or(Rational::ONE);
        evs.push(TimedEvent::new(onset, dur, p));
    }
    let res = core_separate_vosa(&Timeline::from_events(evs), max_voices);
    Ok(res
        .voices
        .into_iter()
        .map(|v| {
            let vnotes = v
                .notes
                .into_iter()
                .map(|n| (n.onset_beat, n.duration_beat, n.pitch))
                .collect();
            (v.label, v.mean_midi, vnotes)
        })
        .collect())
}

#[pyfunction]
#[pyo3(signature = (tuning_id, tonic_name="C4", program=0))]
pub fn export_mts_sysex<'py>(
    py: Python<'py>,
    tuning_id: &str,
    tonic_name: &str,
    program: u8,
) -> PyResult<Bound<'py, PyBytes>> {
    let tonic: CorePitch = tonic_name.parse().map_err(to_py_err)?;
    let pref = SpellingPreference::Neutral;
    let table = match tuning_id.trim().to_ascii_lowercase().as_str() {
        "ji5" | "5-limit" | "5limit" => MtsTuningTable::from_tuning(
            format!("5-Limit JI ({tonic})"),
            &FiveLimitJI::from_tonic(tonic, 440.0),
            pref,
        ),
        "pythagorean" | "pyth" => {
            MtsTuningTable::from_tuning("Pythagorean", &Pythagorean::default(), pref)
        }
        "meantone" | "qc-meantone" => {
            MtsTuningTable::from_tuning("QC Meantone", &QuarterCommaMeantone::default(), pref)
        }
        "werckmeister" | "werckmeister-iii" => MtsTuningTable::from_tuning(
            "Werckmeister III",
            &WellTemperament::werckmeister_iii(440.0),
            pref,
        ),
        "vallotti" => MtsTuningTable::from_tuning(
            "Vallotti 1754",
            &WellTemperament::vallotti(440.0),
            pref,
        ),
        "kirnberger" | "kirnberger-iii" => MtsTuningTable::from_tuning(
            "Kirnberger III",
            &WellTemperament::kirnberger_iii(440.0),
            pref,
        ),
        "edo19" | "19-edo" | "19edo" => {
            MtsTuningTable::from_tuning("19-EDO", &SpelledEdo::edo19(440.0), pref)
        }
        "edo31" | "31-edo" | "31edo" => {
            MtsTuningTable::from_tuning("31-EDO", &SpelledEdo::edo31(440.0), pref)
        }
        _ => MtsTuningTable::from_tuning("12-TET", &EqualTemperament::default(), pref),
    }
    .with_program(program);
    Ok(PyBytes::new(py, &table.to_bulk_dump_sysex()))
}

/// Parallel Rayon batch corpus analyzer over `(format, payload)` pairs.
///
/// Supported formats: `"chords"` (whitespace-separated chord symbols), `"kern"` (Humdrum `**kern`),
/// `"musicxml"` (MusicXML document), or `"romantext"` (RomanText `.rntxt`).
/// Releases the Python GIL and processes all corpus items in parallel via `rayon`.
#[pyfunction]
pub fn analyze_corpus_batch(
    py: Python<'_>,
    items: Vec<(String, String)>,
) -> PyResult<Vec<CorpusItemResult>> {
    let results = py.allow_threads(|| {
        items
            .par_iter()
            .enumerate()
            .map(|(idx, (fmt, payload))| analyze_single_corpus_item(idx, fmt, payload))
            .collect::<Vec<_>>()
    });
    Ok(results)
}

fn analyze_single_corpus_item(idx: usize, fmt: &str, payload: &str) -> CorpusItemResult {
    match fmt.trim().to_ascii_lowercase().as_str() {
        "chords" => {
            let chords: Vec<CoreChord> = payload
                .split_whitespace()
                .filter_map(|tok| tok.parse::<CoreChord>().ok())
                .collect();
            if chords.is_empty() {
                return (idx, "C major".into(), 0.0, 0, "{\"error\":\"no valid chords\"}".into());
            }
            let weighted: Vec<(CorePitch, f64)> = chords
                .iter()
                .flat_map(|c| c.pitch_classes().into_iter().map(|spc| (spc.in_octave(4), 1.0)))
                .collect();
            let key = core_find_key(&weighted)
                .into_iter()
                .next()
                .map(|e| e.key)
                .unwrap_or_else(|| CoreKey::major(amadeus_core::SpelledPitchClass::C));
            let tension = core_spiral_tension_chords(&chords, &key);
            let json = serde_json::to_string(&tension).unwrap_or_else(|_| "{}".into());
            (
                idx,
                key.to_string(),
                tension.mean_tensile_strain,
                chords.len(),
                json,
            )
        }
        "kern" => match core_decode_kern(payload) {
            Ok(dec) => {
                let weighted: Vec<(CorePitch, f64)> = dec
                    .timeline
                    .events()
                    .iter()
                    .map(|e| (e.value.pitch, e.duration.to_f64().max(0.1)))
                    .collect();
                let key = core_find_key(&weighted)
                    .into_iter()
                    .next()
                    .map(|e| e.key)
                    .unwrap_or_else(|| CoreKey::major(amadeus_core::SpelledPitchClass::C));
                let pitch_tl = Timeline::from_events(
                    dec.timeline
                        .events()
                        .iter()
                        .map(|e| TimedEvent::new(e.onset, e.duration, e.value.pitch))
                        .collect(),
                );
                let tension = amadeus_core::analyze_spiral_tension(
                    &pitch_tl,
                    &key,
                    Rational::from_int(4),
                );
                let json = serde_json::to_string(&tension).unwrap_or_else(|_| "{}".into());
                (
                    idx,
                    key.to_string(),
                    tension.mean_tensile_strain,
                    dec.timeline.len(),
                    json,
                )
            }
            Err(e) => (idx, "error".into(), 0.0, 0, format!("{{\"error\":\"{e}\"}}")),
        },
        "musicxml" | "xml" => match core_decode_musicxml(payload) {
            Ok(dec) => {
                let weighted: Vec<(CorePitch, f64)> = dec
                    .timeline
                    .events()
                    .iter()
                    .map(|e| (e.value.pitch, e.duration.to_f64().max(0.1)))
                    .collect();
                let key = core_find_key(&weighted)
                    .into_iter()
                    .next()
                    .map(|e| e.key)
                    .unwrap_or_else(|| CoreKey::major(amadeus_core::SpelledPitchClass::C));
                let pitch_tl = Timeline::from_events(
                    dec.timeline
                        .events()
                        .iter()
                        .map(|e| TimedEvent::new(e.onset, e.duration, e.value.pitch))
                        .collect(),
                );
                let tension = amadeus_core::analyze_spiral_tension(
                    &pitch_tl,
                    &key,
                    Rational::from_int(4),
                );
                let json = serde_json::to_string(&tension).unwrap_or_else(|_| "{}".into());
                (
                    idx,
                    key.to_string(),
                    tension.mean_tensile_strain,
                    dec.timeline.len(),
                    json,
                )
            }
            Err(e) => (idx, "error".into(), 0.0, 0, format!("{{\"error\":\"{e}\"}}")),
        },
        "romantext" | "rntxt" => match core_decode_romantext(payload) {
            Ok(rt) => {
                let chords: Vec<CoreChord> =
                    rt.timeline.events().iter().map(|e| e.value.clone()).collect();
                let key: CoreKey = rt
                    .spans
                    .first()
                    .and_then(|s| s.key.parse().ok())
                    .unwrap_or_else(|| CoreKey::major(amadeus_core::SpelledPitchClass::C));
                let tension = core_spiral_tension_chords(&chords, &key);
                let json = serde_json::to_string(&tension).unwrap_or_else(|_| "{}".into());
                (
                    idx,
                    key.to_string(),
                    tension.mean_tensile_strain,
                    chords.len(),
                    json,
                )
            }
            Err(e) => (idx, "error".into(), 0.0, 0, format!("{{\"error\":\"{e}\"}}")),
        },
        other => (
            idx,
            "error".into(),
            0.0,
            0,
            format!("{{\"error\":\"unsupported corpus format: {other}\"}}"),
        ),
    }
}

type MosSummaryTuple = (u8, u8, u8, bool, String, String, Vec<u8>, Vec<f64>);
type CpsPitchTuple = (Vec<u32>, u64, u64, f64, String);
type CpsSummaryTuple = (String, Vec<CpsPitchTuple>, usize);
type Midi2NoteTuple = (f64, f64, u8, f64, u16, u8);
type DecodedMidi2Tuple = (u16, f64, Vec<Midi2NoteTuple>);

#[pyfunction]
pub fn generate_mos(edo: u8, generator_steps: u8, size: u8) -> PyResult<MosSummaryTuple> {
    let mos = core_generate_mos(edo, generator_steps, size).map_err(to_py_err)?;
    Ok((
        mos.edo,
        mos.generator_steps,
        mos.size,
        mos.is_mos,
        mos.signature,
        mos.ls_pattern,
        mos.edo_set.steps(),
        mos.cents,
    ))
}

#[pyfunction]
pub fn generate_cps(factors: Vec<u32>, choose_k: usize) -> PyResult<CpsSummaryTuple> {
    let cps = core_generate_cps(&factors, choose_k).map_err(to_py_err)?;
    let pitches = cps
        .pitches
        .into_iter()
        .map(|p| (p.factors, p.num, p.den, p.cents, p.label))
        .collect();
    Ok((cps.name, pitches, cps.edges.len()))
}

#[pyfunction]
pub fn check_regular_temperament_comma(temperament_id: &str, prime_exponents: Vec<i32>) -> bool {
    let temp = match temperament_id.trim().to_ascii_lowercase().as_str() {
        "porcupine" => RegularTemperament::porcupine(),
        "miracle" => RegularTemperament::miracle(),
        "blackwood" => RegularTemperament::blackwood(),
        _ => RegularTemperament::meantone(),
    };
    temp.vanishes_comma(&prime_exponents)
}

#[pyfunction]
#[pyo3(signature = (freqs_hz, beat_dur=1.0, bpm=120.0))]
pub fn encode_midi2_hz_clip<'py>(
    py: Python<'py>,
    freqs_hz: Vec<f64>,
    beat_dur: f64,
    bpm: f64,
) -> PyResult<Bound<'py, PyBytes>> {
    let dur = if beat_dur.is_finite() && beat_dur > 0.05 {
        beat_dur
    } else {
        1.0
    };
    let notes: Vec<(f64, f64, f64, u8, u8)> = freqs_hz
        .into_iter()
        .enumerate()
        .map(|(i, hz)| (i as f64 * dur, dur * 0.92, hz, 96, 0))
        .collect();
    let bytes = encode_midi2_hz_clip_bytes(
        &notes,
        &Midi2Options {
            bpm,
            ..Midi2Options::default()
        },
    )
    .map_err(to_py_err)?;
    Ok(PyBytes::new(py, &bytes))
}

#[pyfunction]
pub fn decode_midi2_clip(bytes: &[u8]) -> PyResult<DecodedMidi2Tuple> {
    let dec = decode_midi2_clip_bytes(bytes).map_err(to_py_err)?;
    let notes = dec
        .notes
        .into_iter()
        .map(|n| {
            (
                n.onset.to_f64(),
                n.duration.to_f64(),
                n.midi_note,
                n.freq_hz,
                n.velocity_16,
                n.channel,
            )
        })
        .collect();
    Ok((dec.ppq, dec.bpm, notes))
}

#[pyfunction]
#[pyo3(signature = (symbols, key_str="C major", threshold=0.40))]
pub fn reduce_chords_gttm(
    symbols: Vec<String>,
    key_str: &str,
    threshold: f64,
) -> PyResult<String> {
    let key: CoreKey = key_str.parse().map_err(to_py_err)?;
    let chords: Vec<(Rational, Rational, CoreChord)> = symbols
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let c: CoreChord = s.parse().map_err(to_py_err)?;
            Ok((Rational::from_int((i as i64) * 2), Rational::from_int(2), c))
        })
        .collect::<PyResult<_>>()?;
    let report = core_gttm_chord_reduction(&chords, &key, Meter::COMMON);
    let reduced = core_reduce_at_threshold(&report, threshold);
    serde_json::to_string(&serde_json::json!({
        "report": report,
        "reduced": reduced,
    }))
    .map_err(to_py_err)
}

#[pyfunction]
pub fn decode_abc(text: &str) -> PyResult<String> {
    let dec = core_decode_abc(text).map_err(to_py_err)?;
    serde_json::to_string(&dec.score).map_err(to_py_err)
}

#[pyfunction]
pub fn encode_abc(score_json: &str) -> PyResult<String> {
    let score: Score = serde_json::from_str(score_json).map_err(to_py_err)?;
    Ok(core_encode_abc(&score))
}

#[pyfunction]
pub fn decode_mei(xml: &str) -> PyResult<String> {
    let dec = core_decode_mei(xml).map_err(to_py_err)?;
    serde_json::to_string(&dec.score).map_err(to_py_err)
}

#[pyfunction]
pub fn encode_mei(score_json: &str) -> PyResult<String> {
    let score: Score = serde_json::from_str(score_json).map_err(to_py_err)?;
    Ok(core_encode_mei_score(&score))
}

#[pyfunction]
pub fn unroll_score_repeats(score_json: &str) -> PyResult<String> {
    let score: Score = serde_json::from_str(score_json).map_err(to_py_err)?;
    let unrolled = score.unroll_repeats();
    serde_json::to_string(&unrolled).map_err(to_py_err)
}

#[pyfunction]
pub fn call_amadeus_mcp_json(request_json: &str) -> Option<String> {
    amadeus_mcp::handle_mcp_jsonrpc(request_json)
}

#[pyfunction]
pub fn list_amadeus_mcp_tools_json() -> String {
    serde_json::to_string(&amadeus_mcp::list_tools()).unwrap_or_else(|_| "[]".to_string())
}

#[pyfunction]
#[pyo3(signature = (wav_bytes, bpm=120.0))]
pub fn transcribe_wav_to_score_json(wav_bytes: &[u8], bpm: f64) -> PyResult<String> {
    let cfg = amadeus_ml::TranscribeConfig {
        bpm,
        ..amadeus_ml::TranscribeConfig::default()
    };
    let report = amadeus_ml::transcribe_wav_bytes_to_score(wav_bytes, &cfg).map_err(to_py_err)?;
    serde_json::to_string(&report).map_err(to_py_err)
}

#[pyfunction]
#[pyo3(signature = (samples, sample_rate=44100, channels=1, bpm=120.0))]
pub fn transcribe_pcm_to_score_json(
    samples: Vec<f32>,
    sample_rate: u32,
    channels: u16,
    bpm: f64,
) -> PyResult<String> {
    let cfg = amadeus_ml::TranscribeConfig {
        bpm,
        ..amadeus_ml::TranscribeConfig::default()
    };
    let report = amadeus_ml::transcribe_pcm_to_score(&samples, sample_rate, channels, &cfg)
        .map_err(to_py_err)?;
    serde_json::to_string(&report).map_err(to_py_err)
}

#[pyfunction]
pub fn analyze_builtin_corpus_json() -> PyResult<String> {
    let report = amadeus_corpus::analyze_builtin_corpus().map_err(to_py_err)?;
    serde_json::to_string(&report).map_err(to_py_err)
}

#[pyfunction]
pub fn encode_jam_packet_binary<'py>(
    py: Python<'py>,
    packet_json: &str,
) -> PyResult<Bound<'py, PyBytes>> {
    let pkt = amadeus_io::JamWirePacket::decode_json(packet_json).map_err(to_py_err)?;
    Ok(PyBytes::new(py, &pkt.encode_binary()))
}

#[pyfunction]
pub fn decode_jam_packet_binary(bytes: &[u8]) -> PyResult<String> {
    let pkt = amadeus_io::JamWirePacket::decode_binary(bytes).map_err(to_py_err)?;
    pkt.encode_json().map_err(to_py_err)
}

#[pyfunction]
pub fn estimate_jam_clock_offset(t0_ms: u64, t1_ms: u64, t2_ms: u64, t3_ms: u64) -> (f64, f64) {
    let est = amadeus_io::estimate_clock_offset_ms(t0_ms, t1_ms, t2_ms, t3_ms);
    (est.rtt_ms, est.offset_ms)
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
    m.add_function(wrap_pyfunction!(find_key_with_profile, m)?)?;
    m.add_function(wrap_pyfunction!(neo_riemannian_path, m)?)?;
    m.add_function(wrap_pyfunction!(spell_midi_notes, m)?)?;
    m.add_function(wrap_pyfunction!(analyze_pcset, m)?)?;
    m.add_function(wrap_pyfunction!(twelve_tone_matrix, m)?)?;
    m.add_function(wrap_pyfunction!(solve_species_counterpoint, m)?)?;
    m.add_function(wrap_pyfunction!(realize_figured_bass, m)?)?;
    m.add_function(wrap_pyfunction!(decode_midi_spelled, m)?)?;
    m.add_function(wrap_pyfunction!(decode_kern, m)?)?;
    m.add_function(wrap_pyfunction!(decode_romantext, m)?)?;
    m.add_function(wrap_pyfunction!(compare_tunings, m)?)?;
    m.add_function(wrap_pyfunction!(parse_roman_with_dialect, m)?)?;
    m.add_function(wrap_pyfunction!(musicxml_to_score_json, m)?)?;
    m.add_function(wrap_pyfunction!(score_json_to_musicxml, m)?)?;
    m.add_function(wrap_pyfunction!(analyze_spiral_tension_chords, m)?)?;
    m.add_function(wrap_pyfunction!(separate_voices_vosa, m)?)?;
    m.add_function(wrap_pyfunction!(export_mts_sysex, m)?)?;
    m.add_function(wrap_pyfunction!(analyze_corpus_batch, m)?)?;
    m.add_function(wrap_pyfunction!(generate_mos, m)?)?;
    m.add_function(wrap_pyfunction!(generate_cps, m)?)?;
    m.add_function(wrap_pyfunction!(check_regular_temperament_comma, m)?)?;
    m.add_function(wrap_pyfunction!(encode_midi2_hz_clip, m)?)?;
    m.add_function(wrap_pyfunction!(decode_midi2_clip, m)?)?;
    m.add_function(wrap_pyfunction!(reduce_chords_gttm, m)?)?;
    m.add_function(wrap_pyfunction!(decode_abc, m)?)?;
    m.add_function(wrap_pyfunction!(encode_abc, m)?)?;
    m.add_function(wrap_pyfunction!(decode_mei, m)?)?;
    m.add_function(wrap_pyfunction!(encode_mei, m)?)?;
    m.add_function(wrap_pyfunction!(unroll_score_repeats, m)?)?;
    m.add_function(wrap_pyfunction!(call_amadeus_mcp_json, m)?)?;
    m.add_function(wrap_pyfunction!(list_amadeus_mcp_tools_json, m)?)?;
    m.add_function(wrap_pyfunction!(transcribe_wav_to_score_json, m)?)?;
    m.add_function(wrap_pyfunction!(transcribe_pcm_to_score_json, m)?)?;
    m.add_function(wrap_pyfunction!(analyze_builtin_corpus_json, m)?)?;
    m.add_function(wrap_pyfunction!(encode_jam_packet_binary, m)?)?;
    m.add_function(wrap_pyfunction!(decode_jam_packet_binary, m)?)?;
    m.add_function(wrap_pyfunction!(estimate_jam_clock_offset, m)?)?;
    Ok(())
}

#[pymodule]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    register_amadeus(m)
}
