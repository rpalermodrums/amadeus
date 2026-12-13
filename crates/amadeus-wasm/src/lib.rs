//! WebAssembly bindings (`wasm-bindgen`) for `amadeus`.

use amadeus_audio::{
    chord_to_timeline, progression_to_timeline, render_chord, render_progression, render_scale,
    scale_to_timeline, AuditionConfig, SynthPatch,
};
use amadeus_core::{
    analyze_chord_in_key, analyze_voice_leading, detect_chords, find_key, voice_lead_progression,
    Chord, Fretboard, Key, Meter, Pitch, Rational, Scale, SymbolStyle, VoiceLeadConfig, Voicing,
    VoicingStyle,
};
use amadeus_io::{encode_lilypond, encode_midi_bytes, encode_musicxml, encode_wav_bytes, MidiOptions};
use serde::Serialize;
use wasm_bindgen::prelude::*;

#[derive(Serialize)]
struct ChordInfo {
    symbol: String,
    unicode: String,
    notes: Vec<String>,
    intervals: Vec<String>,
    guide_tones: Vec<String>,
    tensions: Vec<String>,
    pcset: Vec<u8>,
    default_voicing: Vec<String>,
}

#[derive(Serialize)]
struct ScaleInfo {
    name: String,
    notes: Vec<String>,
    intervals: Vec<String>,
    pcset: Vec<u8>,
}

fn to_js_err(e: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&e.to_string())
}

#[wasm_bindgen(js_name = "parseChord")]
pub fn parse_chord(symbol: &str, octave: i16) -> Result<JsValue, JsValue> {
    let chord: Chord = symbol.parse().map_err(to_js_err)?;
    let info = ChordInfo {
        symbol: chord.format(SymbolStyle::Ascii),
        unicode: chord.format(SymbolStyle::Unicode),
        notes: chord.pitch_classes().iter().map(|p| p.to_string()).collect(),
        intervals: chord.intervals().iter().map(|i| i.to_string()).collect(),
        guide_tones: chord.guide_tones().iter().map(|p| p.to_string()).collect(),
        tensions: chord.tensions().iter().map(|p| p.to_string()).collect(),
        pcset: chord.pcset().to_vec(),
        default_voicing: chord.default_voicing(octave).iter().map(|p| p.to_string()).collect(),
    };
    serde_wasm_bindgen::to_value(&info).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "parseScale")]
pub fn parse_scale(spec: &str) -> Result<JsValue, JsValue> {
    let scale = Scale::parse(spec).map_err(to_js_err)?;
    let info = ScaleInfo {
        name: scale.to_string(),
        notes: scale.pitch_classes().iter().map(|p| p.to_string()).collect(),
        intervals: scale.spec.intervals.iter().map(|i| i.to_string()).collect(),
        pcset: scale.pcset().to_vec(),
    };
    serde_wasm_bindgen::to_value(&info).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "detectChords")]
pub fn detect_chords_js(pitches: Vec<String>, allow_rootless: bool) -> Result<JsValue, JsValue> {
    let parsed: Vec<Pitch> = pitches
        .iter()
        .map(|s| s.parse::<Pitch>())
        .collect::<Result<_, _>>()
        .map_err(to_js_err)?;
    let matches = detect_chords(&parsed, allow_rootless);
    #[derive(Serialize)]
    struct MatchOut {
        symbol: String,
        unicode: String,
        exact: bool,
        bass_is_root: bool,
        score: i32,
    }
    let out: Vec<MatchOut> = matches
        .into_iter()
        .take(12)
        .map(|m| MatchOut {
            symbol: m.chord.format(SymbolStyle::Ascii),
            unicode: m.chord.format(SymbolStyle::Unicode),
            exact: m.exact_match,
            bass_is_root: m.bass_is_root,
            score: m.score,
        })
        .collect();
    serde_wasm_bindgen::to_value(&out).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "analyzeChordInKey")]
pub fn analyze_chord_in_key_js(chord_sym: &str, key_str: &str) -> Result<JsValue, JsValue> {
    let chord: Chord = chord_sym.parse().map_err(to_js_err)?;
    let key: Key = key_str.parse().map_err(to_js_err)?;
    let analysis = analyze_chord_in_key(&chord, &key);
    serde_wasm_bindgen::to_value(&analysis).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "analyzeVoiceLeading")]
pub fn analyze_voice_leading_js(v1: Vec<String>, v2: Vec<String>) -> Result<JsValue, JsValue> {
    let p1: Vec<Pitch> = v1.iter().map(|s| s.parse()).collect::<Result<_, _>>().map_err(to_js_err)?;
    let p2: Vec<Pitch> = v2.iter().map(|s| s.parse()).collect::<Result<_, _>>().map_err(to_js_err)?;
    let report = analyze_voice_leading(
        &Voicing::new(p1).map_err(to_js_err)?,
        &Voicing::new(p2).map_err(to_js_err)?,
    );
    serde_wasm_bindgen::to_value(&report).map_err(to_js_err)
}

/// Render a chord to interleaved stereo Float32 PCM (44100 Hz) for direct Web Audio playback.
#[wasm_bindgen(js_name = "renderChordPcm")]
pub fn render_chord_pcm(symbol: &str, octave: i16, bpm: f64, piano: bool) -> Result<js_sys::Float32Array, JsValue> {
    let chord: Chord = symbol.parse().map_err(to_js_err)?;
    let cfg = AuditionConfig {
        bpm,
        patch: if piano { SynthPatch::WarmPiano } else { SynthPatch::ElectricPiano },
        ..Default::default()
    };
    let buf = render_chord(&chord, octave, Rational::from_int(2), &cfg);
    Ok(js_sys::Float32Array::from(buf.samples.as_slice()))
}

/// Render a chord progression to interleaved stereo Float32 PCM (44100 Hz).
#[wasm_bindgen(js_name = "renderProgressionPcm")]
pub fn render_progression_pcm(
    symbols: Vec<String>,
    octave: i16,
    beats_per_chord: i32,
    bpm: f64,
    swing: f64,
    piano: bool,
) -> Result<js_sys::Float32Array, JsValue> {
    let chords: Vec<Chord> = symbols
        .iter()
        .map(|s| s.parse())
        .collect::<Result<_, _>>()
        .map_err(to_js_err)?;
    let cfg = AuditionConfig {
        bpm,
        swing_ratio: swing,
        patch: if piano { SynthPatch::WarmPiano } else { SynthPatch::ElectricPiano },
        ..Default::default()
    };
    let buf = render_progression(&chords, octave, Rational::from_int(beats_per_chord.max(1) as i64), &cfg);
    Ok(js_sys::Float32Array::from(buf.samples.as_slice()))
}

/// Render a scale ascending & descending to interleaved stereo Float32 PCM (44100 Hz).
#[wasm_bindgen(js_name = "renderScalePcm")]
pub fn render_scale_pcm(spec: &str, octave: i16, bpm: f64, swing: f64) -> Result<js_sys::Float32Array, JsValue> {
    let scale = Scale::parse(spec).map_err(to_js_err)?;
    let cfg = AuditionConfig {
        bpm,
        swing_ratio: swing,
        strum_ms: 0.0,
        ..Default::default()
    };
    let buf = render_scale(&scale, octave, true, &cfg);
    Ok(js_sys::Float32Array::from(buf.samples.as_slice()))
}

#[wasm_bindgen(js_name = "progressionToMidi")]
pub fn progression_to_midi(symbols: Vec<String>, octave: i16, beats_per_chord: i32, bpm: f64, swing: f64) -> Result<js_sys::Uint8Array, JsValue> {
    let chords: Vec<Chord> = symbols.iter().map(|s| s.parse()).collect::<Result<_, _>>().map_err(to_js_err)?;
    let tl = progression_to_timeline(&chords, octave, Rational::from_int(beats_per_chord.max(1) as i64));
    let bytes = encode_midi_bytes(&tl, &MidiOptions { bpm, swing_ratio: swing, ..Default::default() }).map_err(to_js_err)?;
    Ok(js_sys::Uint8Array::from(bytes.as_slice()))
}

#[wasm_bindgen(js_name = "chordToWav")]
pub fn chord_to_wav(symbol: &str, octave: i16, bpm: f64) -> Result<js_sys::Uint8Array, JsValue> {
    let chord: Chord = symbol.parse().map_err(to_js_err)?;
    let buf = render_chord(&chord, octave, Rational::from_int(2), &AuditionConfig { bpm, ..Default::default() });
    let wav = encode_wav_bytes(&buf.samples, buf.sample_rate, 2).map_err(to_js_err)?;
    Ok(js_sys::Uint8Array::from(wav.as_slice()))
}

#[wasm_bindgen(js_name = "chordToMusicXml")]
pub fn chord_to_musicxml(symbol: &str, octave: i16) -> Result<String, JsValue> {
    let chord: Chord = symbol.parse().map_err(to_js_err)?;
    let tl = chord_to_timeline(&chord, octave, Rational::from_int(4));
    Ok(encode_musicxml(&tl, &chord.to_string(), Meter::COMMON, 0))
}

#[wasm_bindgen(js_name = "scaleToLilypond")]
pub fn scale_to_lilypond(spec: &str, octave: i16, bpm: u16) -> Result<String, JsValue> {
    let scale = Scale::parse(spec).map_err(to_js_err)?;
    let tl = scale_to_timeline(&scale, octave, true);
    Ok(encode_lilypond(&tl, &scale.to_string(), Meter::COMMON, bpm))
}

#[wasm_bindgen(js_name = "voiceLeadProgression")]
pub fn voice_lead_progression_js(symbols: Vec<String>, style: &str) -> Result<JsValue, JsValue> {
    let chords: Vec<Chord> = symbols
        .iter()
        .map(|s| s.parse())
        .collect::<Result<_, _>>()
        .map_err(to_js_err)?;
    let cfg = match style.to_ascii_lowercase().as_str() {
        "rootless" => VoiceLeadConfig::rootless(),
        "satb" => VoiceLeadConfig::satb(),
        "close" => VoiceLeadConfig { style: VoicingStyle::Close, ..Default::default() },
        "drop3" => VoiceLeadConfig { style: VoicingStyle::Drop3, ..Default::default() },
        "shell" => VoiceLeadConfig { style: VoicingStyle::Shell37PlusBass, ..Default::default() },
        "quartal" => VoiceLeadConfig { style: VoicingStyle::Quartal, ..Default::default() },
        _ => VoiceLeadConfig::default(),
    };
    let res = voice_lead_progression(&chords, &cfg).map_err(to_js_err)?;
    serde_wasm_bindgen::to_value(&res).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "guitarFingerings")]
pub fn guitar_fingerings_js(symbol: &str, octave: i16, drop2: bool) -> Result<JsValue, JsValue> {
    let chord: Chord = symbol.parse().map_err(to_js_err)?;
    let mut v = Voicing::from_chord(&chord, octave).map_err(to_js_err)?.close();
    if drop2 && v.len() >= 4 {
        v = v.drop2().map_err(to_js_err)?;
    }
    let shapes = Fretboard::guitar_standard().find_voicings(&v, 4, false);
    serde_wasm_bindgen::to_value(&shapes).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "findKey")]
pub fn find_key_js(pitches: Vec<String>) -> Result<JsValue, JsValue> {
    let weighted: Vec<(Pitch, f64)> = pitches
        .iter()
        .map(|s| s.parse::<Pitch>().map(|p| (p, 1.0)))
        .collect::<Result<_, _>>()
        .map_err(to_js_err)?;
    let estimates = find_key(&weighted);
    serde_wasm_bindgen::to_value(&estimates[..estimates.len().min(6)]).map_err(to_js_err)
}
