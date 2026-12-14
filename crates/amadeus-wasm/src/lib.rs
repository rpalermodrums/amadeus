//! WebAssembly bindings (`wasm-bindgen`) for `amadeus`.

use amadeus_audio::{
    chord_to_timeline, progression_to_timeline, render_chord, render_progression, render_scale,
    render_timeline, scale_to_timeline, AuditionConfig, SynthPatch,
};
use amadeus_core::{
    analyze_chord_in_key, analyze_notes_full, analyze_voice_leading, detect_cadence, detect_chords,
    find_key, neo_riemannian_shortest_path, voice_lead_progression, Chord, EqualTemperament,
    Fretboard, Key, Meter, Pitch, Rational, Scale, SymbolStyle, TimedEvent, Timeline,
    VoiceLeadConfig, Voicing, VoicingStyle,
};
use amadeus_io::{
    decode_midi_pitched, decode_musicxml, encode_lilypond, encode_midi_bytes, encode_musicxml,
    encode_wav_bytes, MidiOptions, NoteEvent,
};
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
    forte: Option<String>,
    pcset: Vec<u8>,
    default_voicing: Vec<String>,
    default_midis: Vec<u8>,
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
    let voicing = chord.default_voicing(octave);
    let info = ChordInfo {
        symbol: chord.format(SymbolStyle::Ascii),
        unicode: chord.format(SymbolStyle::Unicode),
        notes: chord.pitch_classes().iter().map(|p| p.to_string()).collect(),
        intervals: chord.intervals().iter().map(|i| i.to_string()).collect(),
        guide_tones: chord.guide_tones().iter().map(|p| p.to_string()).collect(),
        tensions: chord.tensions().iter().map(|p| p.to_string()).collect(),
        forte: chord.pcset().forte_name().map(str::to_string),
        pcset: chord.pcset().to_vec(),
        default_voicing: voicing.iter().map(|p| p.to_string()).collect(),
        default_midis: voicing.iter().filter_map(|p| p.midi()).collect(),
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
    #[derive(Serialize)]
    struct KeyOut {
        key: String,
        correlation: f64,
    }
    let out: Vec<KeyOut> = estimates
        .into_iter()
        .take(6)
        .map(|e| KeyOut {
            key: e.key.to_string(),
            correlation: e.correlation,
        })
        .collect();
    serde_wasm_bindgen::to_value(&out).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "renderVoicingPcm")]
pub fn render_voicing_pcm(pitches: Vec<String>, bpm: f64, piano: bool) -> Result<js_sys::Float32Array, JsValue> {
    let parsed: Vec<Pitch> = pitches.iter().map(|s| s.parse()).collect::<Result<_, _>>().map_err(to_js_err)?;
    let evs = parsed
        .into_iter()
        .enumerate()
        .map(|(i, p)| TimedEvent::new(Rational::ZERO, Rational::from_int(2), NoteEvent::new(p, 96).with_voice(i)))
        .collect();
    let cfg = AuditionConfig {
        bpm,
        patch: if piano { SynthPatch::WarmPiano } else { SynthPatch::ElectricPiano },
        ..Default::default()
    };
    let buf = render_timeline(&Timeline::from_events(evs), &cfg, &EqualTemperament::default());
    Ok(js_sys::Float32Array::from(buf.samples.as_slice()))
}

#[wasm_bindgen(js_name = "renderVoiceLedPcm")]
pub fn render_voice_led_pcm(
    symbols: Vec<String>,
    style: &str,
    beats_per_chord: i32,
    bpm: f64,
    swing: f64,
    piano: bool,
) -> Result<js_sys::Float32Array, JsValue> {
    let chords: Vec<Chord> = symbols.iter().map(|s| s.parse()).collect::<Result<_, _>>().map_err(to_js_err)?;
    let cfg_vl = match style.to_ascii_lowercase().as_str() {
        "rootless" => VoiceLeadConfig::rootless(),
        "satb" => VoiceLeadConfig::satb(),
        "close" => VoiceLeadConfig { style: VoicingStyle::Close, ..Default::default() },
        "drop3" => VoiceLeadConfig { style: VoicingStyle::Drop3, ..Default::default() },
        "shell" => VoiceLeadConfig { style: VoicingStyle::Shell37PlusBass, ..Default::default() },
        "quartal" => VoiceLeadConfig { style: VoicingStyle::Quartal, ..Default::default() },
        _ => VoiceLeadConfig::default(),
    };
    let res = voice_lead_progression(&chords, &cfg_vl).map_err(to_js_err)?;
    let dur = Rational::from_int(beats_per_chord.max(1) as i64);
    let mut evs = Vec::new();
    for (ci, v) in res.voicings.iter().enumerate() {
        let onset = Rational::from_int(ci as i64) * dur;
        for (vi, &p) in v.pitches().iter().enumerate() {
            evs.push(TimedEvent::new(onset, dur, NoteEvent::new(p, 92).with_voice(vi)));
        }
    }
    let cfg = AuditionConfig {
        bpm,
        swing_ratio: swing,
        patch: if piano { SynthPatch::WarmPiano } else { SynthPatch::ElectricPiano },
        ..Default::default()
    };
    let buf = render_timeline(&Timeline::from_events(evs), &cfg, &EqualTemperament::default());
    Ok(js_sys::Float32Array::from(buf.samples.as_slice()))
}

#[wasm_bindgen(js_name = "voiceLeadSummary")]
pub fn voice_lead_summary_js(symbols: Vec<String>, style: &str) -> Result<JsValue, JsValue> {
    let chords: Vec<Chord> = symbols.iter().map(|s| s.parse()).collect::<Result<_, _>>().map_err(to_js_err)?;
    let cfg_vl = match style.to_ascii_lowercase().as_str() {
        "rootless" => VoiceLeadConfig::rootless(),
        "satb" => VoiceLeadConfig::satb(),
        "close" => VoiceLeadConfig { style: VoicingStyle::Close, ..Default::default() },
        "drop3" => VoiceLeadConfig { style: VoicingStyle::Drop3, ..Default::default() },
        "shell" => VoiceLeadConfig { style: VoicingStyle::Shell37PlusBass, ..Default::default() },
        "quartal" => VoiceLeadConfig { style: VoicingStyle::Quartal, ..Default::default() },
        _ => VoiceLeadConfig::default(),
    };
    let res = voice_lead_progression(&chords, &cfg_vl).map_err(to_js_err)?;
    #[derive(Serialize)]
    struct Row {
        chord: String,
        pitches: Vec<String>,
        midis: Vec<u8>,
    }
    #[derive(Serialize)]
    struct Out {
        total_l1: u32,
        contrary_pairs: usize,
        parallel_5ths_8ves: usize,
        rows: Vec<Row>,
    }
    let rows = res
        .chords
        .iter()
        .zip(res.voicings.iter())
        .map(|(c, v)| Row {
            chord: c.to_string(),
            pitches: v.pitches().iter().map(|p| p.to_string()).collect(),
            midis: v.pitches().iter().filter_map(|p| p.midi()).collect(),
        })
        .collect();
    serde_wasm_bindgen::to_value(&Out {
        total_l1: res.total_l1_semitones,
        contrary_pairs: res.total_contrary_pairs,
        parallel_5ths_8ves: res.total_parallel_fifths_octaves,
        rows,
    })
    .map_err(to_js_err)
}

#[wasm_bindgen(js_name = "analyzeProgressionInKey")]
pub fn analyze_progression_in_key_js(symbols: Vec<String>, key_str: &str) -> Result<JsValue, JsValue> {
    let key: Key = key_str.parse().map_err(to_js_err)?;
    let chords: Vec<Chord> = symbols.iter().map(|s| s.parse()).collect::<Result<_, _>>().map_err(to_js_err)?;
    #[derive(Serialize)]
    struct Row {
        chord: String,
        roman: String,
        function: String,
        diatonic: bool,
        tritone_sub: bool,
        cadence_from_prev: Option<String>,
    }
    let rows: Vec<Row> = chords
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let a = analyze_chord_in_key(c, &key);
            let cad = if i > 0 {
                detect_cadence(&chords[i - 1], c, &key).map(|k| format!("{k:?}"))
            } else {
                None
            };
            Row {
                chord: c.to_string(),
                roman: a.roman,
                function: format!("{:?}", a.function),
                diatonic: a.is_diatonic,
                tritone_sub: a.is_tritone_sub,
                cadence_from_prev: cad,
            }
        })
        .collect();
    serde_wasm_bindgen::to_value(&rows).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "neoRiemannianPath")]
pub fn neo_riemannian_path_js(from_chord: &str, to_chord: &str) -> Result<JsValue, JsValue> {
    let a: Chord = from_chord.parse().map_err(to_js_err)?;
    let b: Chord = to_chord.parse().map_err(to_js_err)?;
    serde_wasm_bindgen::to_value(&neo_riemannian_shortest_path(&a, &b)).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "analyzeScoreMidi")]
pub fn analyze_score_midi_js(bytes: &[u8], window_beats: Option<u32>) -> Result<JsValue, JsValue> {
    let (_, tl) = decode_midi_pitched(bytes).map_err(to_js_err)?;
    let pitch_tl = tl.map_values(|n| n.pitch);
    let win = Rational::from_int(window_beats.unwrap_or(2).clamp(1, 8) as i64);
    let (_, report) = analyze_notes_full(&pitch_tl, win, None);
    serde_wasm_bindgen::to_value(&report).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "analyzeScoreMusicXml")]
pub fn analyze_score_musicxml_js(xml: &str, window_beats: Option<u32>) -> Result<JsValue, JsValue> {
    let decoded = decode_musicxml(xml).map_err(to_js_err)?;
    let pitch_tl = decoded.timeline.map_values(|n| n.pitch);
    let win = Rational::from_int(window_beats.unwrap_or(2).clamp(1, 8) as i64);
    let (_, report) = analyze_notes_full(&pitch_tl, win, None);
    serde_wasm_bindgen::to_value(&report).map_err(to_js_err)
}
