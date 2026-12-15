//! WebAssembly bindings (`wasm-bindgen`) for `amadeus`.

use amadeus_audio::{
    chord_to_timeline, progression_to_timeline, render_chord, render_progression, render_scale,
    render_timeline, render_timeline_sf2, scale_to_timeline, AuditionConfig, SynthPatch,
};
use amadeus_core::{
    analyze_chord_in_key, analyze_gttm_chord_reduction, analyze_gttm_reduction, analyze_notes_full,
    analyze_progression_full, analyze_spiral_tension, analyze_spiral_tension_chords,
    analyze_voice_leading, apply_neo_riemannian, builtin_cantus_firmi, compare_tunings,
    detect_cadence, detect_chords, find_key, find_key_with_profile, neo_riemannian_shortest_path,
    parse_figured_bass_line, realize_figured_bass, reduce_at_threshold, separate_voices_vosa,
    solve_species_counterpoint, spell_midi_notes, track_local_keys, voice_lead_progression, Chord,
    CounterpointPosition, Dialect, EqualTemperament, FiveLimitJI, Fretboard, Key, KeyProfile,
    Meter, NeoRiemannianOp, PCSet, Pitch, Ps13Config, Pythagorean, QuarterCommaMeantone, Rational,
    RomanNumeral, Scale, SpeciesKind, SpelledEdo, SpellingPreference, SymbolStyle, TimedEvent,
    Timeline, ToneRow, TuningSystem, VoiceLeadConfig, Voicing, VoicingStyle, WellTemperament,
};
use amadeus_io::{
    decode_abc, decode_kern, decode_kern_score, decode_mei, decode_midi2_clip_bytes,
    decode_midi_spelled, decode_musicxml, decode_musicxml_score, decode_romantext, encode_abc,
    encode_lilypond, encode_mei_score, encode_midi2_clip_bytes, encode_midi2_hz_clip_bytes,
    encode_midi_bytes, encode_mpe_midi_bytes, encode_musicxml, encode_musicxml_score,
    encode_romantext, encode_wav_bytes, osc_tension_message, Midi2Options, MidiOptions, MpeOptions,
    MtsTuningTable, NoteEvent,
};
use amadeus_score::{Score, ScoreNote};
use amadeus_xenharmonic::{
    builtin_mos_presets, builtin_regular_temperaments, generate_cps, generate_mos, EdoSet,
    RegularTemperament,
};
use serde::{Deserialize, Serialize};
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
    let (_, tl) = decode_midi_spelled(bytes).map_err(to_js_err)?;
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

#[wasm_bindgen(js_name = "applyNeoRiemannian")]
pub fn apply_neo_riemannian_js(chord_symbol: &str, op: &str) -> Result<String, JsValue> {
    let ch: Chord = chord_symbol.parse().map_err(to_js_err)?;
    let nr_op = match op.trim().to_ascii_uppercase().as_str() {
        "P" => NeoRiemannianOp::P,
        "L" => NeoRiemannianOp::L,
        "R" => NeoRiemannianOp::R,
        "N" => NeoRiemannianOp::N,
        "S" => NeoRiemannianOp::S,
        "H" => NeoRiemannianOp::H,
        _ => return Err(JsValue::from_str("op must be P, L, R, N, S, or H")),
    };
    let out = apply_neo_riemannian(&ch, nr_op).map_err(to_js_err)?;
    Ok(out.format(SymbolStyle::Ascii))
}

#[wasm_bindgen(js_name = "cantusFirmi")]
pub fn cantus_firmi_js() -> Result<JsValue, JsValue> {
    serde_wasm_bindgen::to_value(&builtin_cantus_firmi()).map_err(to_js_err)
}

fn parse_species_str(species: &str) -> SpeciesKind {
    match species.trim().to_ascii_lowercase().as_str() {
        "fifth" | "florid" | "5" => SpeciesKind::Fifth,
        "fourth" | "4" => SpeciesKind::Fourth,
        "third" | "3" => SpeciesKind::Third,
        "second" | "2" => SpeciesKind::Second,
        _ => SpeciesKind::First,
    }
}

fn rational_from_beats_f64(beats: f64) -> Rational {
    let q = (beats * 4.0).round().max(1.0) as i64;
    Rational::new(q, 4).unwrap_or(Rational::ONE)
}

#[wasm_bindgen(js_name = "solveCounterpoint")]
pub fn solve_counterpoint_js(
    cantus_notes: Vec<String>,
    key_str: &str,
    species: &str,
    position: &str,
    bpm: f64,
    piano: bool,
) -> Result<JsValue, JsValue> {
    let cf: Vec<Pitch> = cantus_notes
        .iter()
        .map(|s| s.parse::<Pitch>())
        .collect::<Result<_, _>>()
        .map_err(to_js_err)?;
    let key: Key = key_str.parse().map_err(to_js_err)?;
    let sp = parse_species_str(species);
    let pos = if position.eq_ignore_ascii_case("below") {
        CounterpointPosition::Below
    } else {
        CounterpointPosition::Above
    };
    let sol = solve_species_counterpoint(&cf, &key, sp, pos).map_err(to_js_err)?;

    let mut evs = Vec::new();
    for (idx, step) in sol.steps.iter().enumerate() {
        let bar_onset = Rational::from_int((step.bar_index as i64) * 2);
        let cf_p: Pitch = step.cantus.parse().map_err(to_js_err)?;
        evs.push(TimedEvent::new(
            bar_onset,
            Rational::from_int(2),
            NoteEvent::new(cf_p, 82).with_voice(0),
        ));
        let mut cursor = bar_onset;
        let n_notes = step.counterpoint.len().max(1);
        for (k, p_s) in step.counterpoint.iter().enumerate() {
            let p: Pitch = p_s.parse().map_err(to_js_err)?;
            let dur_4 = step
                .durations_beats
                .get(k)
                .copied()
                .unwrap_or(4.0 / n_notes as f64);
            let dur = rational_from_beats_f64(dur_4 * 0.5);
            let tied_from_prev = matches!(sp, SpeciesKind::Fourth | SpeciesKind::Fifth)
                && k == 0
                && idx > 0
                && sol.steps[idx - 1].counterpoint.last().map(String::as_str) == Some(p_s.as_str());
            if tied_from_prev {
                if let Some(prev_ev) = evs.iter_mut().rev().find(|e| e.value.voice_index == 1) {
                    prev_ev.duration = prev_ev.duration + dur;
                }
            } else {
                let vel = if k == 0 { 96 } else { 90 };
                evs.push(TimedEvent::new(
                    cursor,
                    dur,
                    NoteEvent::new(p, vel).with_voice(1),
                ));
            }
            cursor = cursor + dur;
        }
    }
    let tl = Timeline::from_events(evs);
    let eff_bpm = bpm.clamp(50.0, 200.0);
    let cfg = AuditionConfig {
        bpm: eff_bpm,
        swing_ratio: 0.50,
        strum_ms: 0.0,
        sample_rate: 32_000,
        patch: if piano { SynthPatch::WarmPiano } else { SynthPatch::ElectricPiano },
        tail_seconds: 0.85,
        room_ambience: true,
        ..Default::default()
    };
    let buf = render_timeline(&tl, &cfg, &EqualTemperament::default());

    let obj = js_sys::Object::new();
    let set = |k: &str, v: JsValue| -> Result<(), JsValue> {
        js_sys::Reflect::set(&obj, &JsValue::from_str(k), &v).map(|_| ())
    };
    set("solution", serde_wasm_bindgen::to_value(&sol).map_err(to_js_err)?)?;
    set("pcm", js_sys::Float32Array::from(buf.samples.as_slice()).into())?;
    set("sampleRate", JsValue::from_f64(buf.sample_rate as f64))?;
    set("durationSec", JsValue::from_f64((sol.steps.len() as f64 * 2.0) * (60.0 / eff_bpm)))?;
    Ok(obj.into())
}

#[wasm_bindgen(js_name = "compareTunings")]
pub fn compare_tunings_js(pitch_names: Vec<String>, tonic_name: &str) -> Result<JsValue, JsValue> {
    let pitches: Vec<Pitch> = pitch_names
        .iter()
        .map(|s| s.parse::<Pitch>())
        .collect::<Result<_, _>>()
        .map_err(to_js_err)?;
    let tonic: Pitch = tonic_name.parse().map_err(to_js_err)?;
    serde_wasm_bindgen::to_value(&compare_tunings(&pitches, tonic)).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "renderTunedPitchesPcm")]
pub fn render_tuned_pitches_pcm_js(
    pitch_names: Vec<String>,
    tuning_id: &str,
    tonic_name: &str,
    bpm: f64,
    piano: bool,
) -> Result<js_sys::Float32Array, JsValue> {
    let pitches: Vec<Pitch> = pitch_names
        .iter()
        .map(|s| s.parse::<Pitch>())
        .collect::<Result<_, _>>()
        .map_err(to_js_err)?;
    let tonic: Pitch = tonic_name.parse().map_err(to_js_err)?;

    // Play arpeggiated entry then sustained pure block chord so acoustic beating (or beatlessness!) is crystal clear!
    let mut evs = Vec::new();
    for (i, &p) in pitches.iter().enumerate() {
        evs.push(TimedEvent::new(
            Rational::new(i as i64, 2).unwrap(),
            Rational::new(5, 2).unwrap(),
            NoteEvent::new(p, 84).with_voice(i),
        ));
    }
    let block_start = Rational::from_int(((pitches.len() as i64) + 1) / 2 + 1);
    for (i, &p) in pitches.iter().enumerate() {
        evs.push(TimedEvent::new(
            block_start,
            Rational::from_int(4),
            NoteEvent::new(p, 92).with_voice(i),
        ));
    }
    let tl = Timeline::from_events(evs);
    let cfg = AuditionConfig {
        bpm: bpm.clamp(50.0, 180.0),
        swing_ratio: 0.50,
        strum_ms: 0.0,
        sample_rate: 44_100,
        patch: if piano { SynthPatch::WarmPiano } else { SynthPatch::ElectricPiano },
        tail_seconds: 1.1,
        room_ambience: true,
        ..Default::default()
    };

    let tuning_box: Box<dyn TuningSystem> = build_tuning_box(tuning_id, tonic);
    let buf = render_timeline(&tl, &cfg, tuning_box.as_ref());
    Ok(js_sys::Float32Array::from(buf.samples.as_slice()))
}

fn build_tuning_box(tuning_id: &str, tonic: Pitch) -> Box<dyn TuningSystem> {
    match tuning_id.to_ascii_lowercase().as_str() {
        "ji5" | "ji" | "just" => Box::new(FiveLimitJI::from_tonic(tonic, 440.0)),
        "pyth" | "pythagorean" => Box::new(Pythagorean::default()),
        "meantone" => Box::new(QuarterCommaMeantone::default()),
        "werckmeister3" | "werckmeister" => Box::new(WellTemperament::werckmeister_iii(440.0)),
        "vallotti" => Box::new(WellTemperament::vallotti(440.0)),
        "kirnberger3" | "kirnberger" => Box::new(WellTemperament::kirnberger_iii(440.0)),
        "19edo" => Box::new(SpelledEdo::edo19(440.0)),
        "31edo" => Box::new(SpelledEdo::edo31(440.0)),
        _ => Box::new(EqualTemperament::default()),
    }
}

fn parse_key_profile(name: &str) -> KeyProfile {
    match name.to_ascii_lowercase().as_str() {
        "temperley" | "tkp" | "temperley_kostka_payne" => KeyProfile::TemperleyKostkaPayne,
        "bellman" | "bb" | "bellman_budge" => KeyProfile::BellmanBudge,
        _ => KeyProfile::KrumhanslKessler,
    }
}

#[wasm_bindgen(js_name = "renderProgressionSf2Pcm")]
pub fn render_progression_sf2_pcm_js(
    symbols: Vec<String>,
    sf2_bytes: &[u8],
    program: i32,
    bpm: f64,
) -> Result<js_sys::Float32Array, JsValue> {
    let chords: Vec<Chord> = symbols
        .iter()
        .map(|s| s.parse())
        .collect::<Result<_, _>>()
        .map_err(to_js_err)?;
    let tl = progression_to_timeline(&chords, 3, Rational::from_int(2));
    let cfg = AuditionConfig {
        bpm: bpm.clamp(45.0, 240.0),
        swing_ratio: 0.50,
        sample_rate: 44_100,
        tail_seconds: 1.0,
        ..Default::default()
    };
    let buf = render_timeline_sf2(&tl, sf2_bytes, &cfg, program).map_err(to_js_err)?;
    Ok(js_sys::Float32Array::from(buf.samples.as_slice()))
}

#[wasm_bindgen(js_name = "spellMidiNotes")]
pub fn spell_midi_notes_js(midis: Vec<u8>, durations: Option<Vec<f64>>) -> Result<JsValue, JsValue> {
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
    let spelled = spell_midi_notes(&notes, &Ps13Config::default()).map_err(to_js_err)?;
    let names: Vec<String> = spelled.into_iter().map(|p| p.to_string()).collect();
    serde_wasm_bindgen::to_value(&names).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "findKeyWithProfile")]
pub fn find_key_with_profile_js(pitches: Vec<String>, profile: &str) -> Result<JsValue, JsValue> {
    let weighted: Vec<(Pitch, f64)> = pitches
        .iter()
        .map(|s| s.parse::<Pitch>().map(|p| (p, 1.0)))
        .collect::<Result<_, _>>()
        .map_err(to_js_err)?;
    let prof = parse_key_profile(profile);
    #[derive(Serialize)]
    struct KeyOut {
        key: String,
        correlation: f64,
    }
    let out: Vec<KeyOut> = find_key_with_profile(&weighted, prof)
        .into_iter()
        .take(6)
        .map(|e| KeyOut {
            key: e.key.to_string(),
            correlation: e.correlation,
        })
        .collect();
    serde_wasm_bindgen::to_value(&out).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "trackLocalKeys")]
pub fn track_local_keys_js(
    pitches: Vec<String>,
    onsets: Vec<f64>,
    durations: Vec<f64>,
    window_beats: i32,
    profile: &str,
    switch_penalty: f64,
) -> Result<JsValue, JsValue> {
    let mut evs = Vec::with_capacity(pitches.len());
    for (i, s) in pitches.iter().enumerate() {
        let p: Pitch = s.parse().map_err(to_js_err)?;
        let on_num = (onsets.get(i).copied().unwrap_or(i as f64) * 24.0).round() as i64;
        let dur_num = (durations.get(i).copied().unwrap_or(1.0).max(0.05) * 24.0).round().max(1.0) as i64;
        evs.push(TimedEvent::new(
            Rational::new(on_num, 24).unwrap(),
            Rational::new(dur_num, 24).unwrap(),
            p,
        ));
    }
    let tl = Timeline::from_events(evs);
    let regions = track_local_keys(
        &tl,
        Rational::from_int(window_beats.clamp(1, 32) as i64),
        parse_key_profile(profile),
        switch_penalty.max(0.0),
    );
    #[derive(Serialize)]
    struct RegionOut {
        start_beat: f64,
        end_beat: f64,
        key: String,
        correlation: f64,
    }
    let out: Vec<RegionOut> = regions
        .into_iter()
        .map(|r| RegionOut {
            start_beat: r.start_beat,
            end_beat: r.end_beat,
            key: r.key.to_string(),
            correlation: r.correlation,
        })
        .collect();
    serde_wasm_bindgen::to_value(&out).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "analyzePcSet")]
pub fn analyze_pcset_js(pcs: Vec<u8>) -> Result<JsValue, JsValue> {
    let info = PCSet::from_pcs(pcs).describe();
    serde_wasm_bindgen::to_value(&info).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "pcSetFromForte")]
pub fn pcset_from_forte_js(name: &str) -> Result<JsValue, JsValue> {
    let set = PCSet::from_forte(name).map_err(to_js_err)?;
    serde_wasm_bindgen::to_value(&set.describe()).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "twelveToneMatrix")]
pub fn twelve_tone_matrix_js(row: Vec<u8>) -> Result<JsValue, JsValue> {
    if row.len() != 12 {
        return Err(JsValue::from_str("twelve-tone row must have exactly 12 pitch classes"));
    }
    let mut arr = [0u8; 12];
    arr.copy_from_slice(&row);
    let tr = ToneRow::new(arr).map_err(to_js_err)?;
    #[derive(Serialize)]
    struct RowOut {
        matrix: Vec<Vec<u8>>,
        adjacent_intervals: Vec<u8>,
        is_all_interval: bool,
        combinatoriality: amadeus_core::CombinatorialityReport,
    }
    let out = RowOut {
        matrix: tr.matrix().iter().map(|r| r.to_vec()).collect(),
        adjacent_intervals: tr.adjacent_intervals().to_vec(),
        is_all_interval: tr.is_all_interval(),
        combinatoriality: tr.hexachordal_combinatoriality(),
    };
    serde_wasm_bindgen::to_value(&out).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "decodeRomanText")]
pub fn decode_romantext_js(text: &str) -> Result<JsValue, JsValue> {
    let score = decode_romantext(text).map_err(to_js_err)?;
    serde_wasm_bindgen::to_value(&score).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "exportRomanText")]
pub fn export_romantext_js(symbols: Vec<String>, title: &str, beats_per_chord: i32) -> Result<String, JsValue> {
    let chords: Vec<Chord> = symbols
        .iter()
        .map(|s| s.parse())
        .collect::<Result<_, _>>()
        .map_err(to_js_err)?;
    let dur = Rational::from_int(beats_per_chord.max(1) as i64);
    let evs: Vec<TimedEvent<Chord>> = chords
        .into_iter()
        .enumerate()
        .map(|(i, c)| TimedEvent::new(Rational::from_int(i as i64) * dur, dur, c))
        .collect();
    let report = analyze_progression_full(&Timeline::from_events(evs), None, None);
    Ok(encode_romantext(&report, title, Meter::COMMON))
}

#[wasm_bindgen(js_name = "decodeKern")]
pub fn decode_kern_js(text: &str) -> Result<JsValue, JsValue> {
    let dec = decode_kern(text).map_err(to_js_err)?;
    serde_wasm_bindgen::to_value(&dec).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "analyzeScoreKern")]
pub fn analyze_score_kern_js(text: &str, window_beats: Option<u32>) -> Result<JsValue, JsValue> {
    let dec = decode_kern(text).map_err(to_js_err)?;
    let pitch_tl = dec.timeline.map_values(|n| n.pitch);
    let win = Rational::from_int(window_beats.unwrap_or(2).clamp(1, 8) as i64);
    let (_, report) = analyze_notes_full(&pitch_tl, win, None);
    serde_wasm_bindgen::to_value(&report).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "realizeFiguredBass")]
pub fn realize_figured_bass_js(spec: &str, key_str: &str) -> Result<JsValue, JsValue> {
    let key: Key = key_str.parse().map_err(to_js_err)?;
    let events = parse_figured_bass_line(spec).map_err(to_js_err)?;
    let real = realize_figured_bass(&events, &key).map_err(to_js_err)?;
    serde_wasm_bindgen::to_value(&real).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "renderFiguredBassPcm")]
pub fn render_figured_bass_pcm_js(
    spec: &str,
    key_str: &str,
    bpm: f64,
    piano: bool,
) -> Result<js_sys::Float32Array, JsValue> {
    let key: Key = key_str.parse().map_err(to_js_err)?;
    let events = parse_figured_bass_line(spec).map_err(to_js_err)?;
    let real = realize_figured_bass(&events, &key).map_err(to_js_err)?;
    let mut tl_evs = Vec::new();
    let mut cursor = Rational::ZERO;
    for (ev, voicing) in events.iter().zip(real.voicings.iter()) {
        for (vi, &p) in voicing.pitches().iter().enumerate() {
            tl_evs.push(TimedEvent::new(cursor, ev.duration, NoteEvent::new(p, 88).with_voice(vi)));
        }
        cursor = cursor + ev.duration;
    }
    let cfg = AuditionConfig {
        bpm: bpm.clamp(45.0, 200.0),
        swing_ratio: 0.50,
        strum_ms: 8.0,
        patch: if piano { SynthPatch::WarmPiano } else { SynthPatch::ElectricPiano },
        ..Default::default()
    };
    let buf = render_timeline(&Timeline::from_events(tl_evs), &cfg, &EqualTemperament::default());
    Ok(js_sys::Float32Array::from(buf.samples.as_slice()))
}

#[wasm_bindgen(js_name = "encodeMpeMidi")]
pub fn encode_mpe_midi_js(
    pitch_names: Vec<String>,
    tuning_id: &str,
    tonic_name: &str,
    bpm: f64,
) -> Result<js_sys::Uint8Array, JsValue> {
    let pitches: Vec<Pitch> = pitch_names
        .iter()
        .map(|s| s.parse::<Pitch>())
        .collect::<Result<_, _>>()
        .map_err(to_js_err)?;
    let tonic: Pitch = tonic_name.parse().map_err(to_js_err)?;
    let evs: Vec<TimedEvent<NoteEvent>> = pitches
        .into_iter()
        .enumerate()
        .map(|(i, p)| TimedEvent::new(Rational::ZERO, Rational::from_int(4), NoteEvent::new(p, 92).with_voice(i)))
        .collect();
    let tuning_box = build_tuning_box(tuning_id, tonic);
    let opts = MpeOptions {
        midi: MidiOptions {
            bpm: bpm.clamp(30.0, 300.0),
            track_name: format!("amadeus-mpe-{tuning_id}"),
            ..Default::default()
        },
        ..Default::default()
    };
    let bytes = encode_mpe_midi_bytes(&Timeline::from_events(evs), tuning_box.as_ref(), &opts)
        .map_err(to_js_err)?;
    Ok(js_sys::Uint8Array::from(bytes.as_slice()))
}

#[wasm_bindgen(js_name = "musicXmlToScoreJson")]
pub fn musicxml_to_score_json_js(xml: &str) -> Result<JsValue, JsValue> {
    let score = decode_musicxml_score(xml).map_err(to_js_err)?;
    serde_wasm_bindgen::to_value(&score).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "scoreJsonToMusicXml")]
pub fn score_json_to_musicxml_js(score_val: JsValue) -> Result<String, JsValue> {
    let score: Score = serde_wasm_bindgen::from_value(score_val).map_err(to_js_err)?;
    Ok(encode_musicxml_score(&score))
}

#[wasm_bindgen(js_name = "kernToScoreJson")]
pub fn kern_to_score_json_js(text: &str) -> Result<JsValue, JsValue> {
    let score = decode_kern_score(text).map_err(to_js_err)?;
    serde_wasm_bindgen::to_value(&score).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "counterpointToMusicXml")]
pub fn counterpoint_to_musicxml_js(
    cantus_notes: Vec<String>,
    key_str: &str,
    species: &str,
    position: &str,
    title: &str,
) -> Result<String, JsValue> {
    let cf: Vec<Pitch> = cantus_notes
        .iter()
        .map(|s| s.parse::<Pitch>())
        .collect::<Result<_, _>>()
        .map_err(to_js_err)?;
    let key: Key = key_str.parse().map_err(to_js_err)?;
    let sp = parse_species_str(species);
    let pos = if position.eq_ignore_ascii_case("below") {
        CounterpointPosition::Below
    } else {
        CounterpointPosition::Above
    };
    let sol = solve_species_counterpoint(&cf, &key, sp, pos).map_err(to_js_err)?;

    let mut evs: Vec<TimedEvent<ScoreNote>> = Vec::new();
    for (idx, step) in sol.steps.iter().enumerate() {
        let onset = Rational::from_int((idx as i64) * 4);
        let cf_p: Pitch = step.cantus.parse().map_err(to_js_err)?;
        evs.push(TimedEvent::new(
            onset,
            Rational::from_int(4),
            ScoreNote::new(cf_p, 84).with_part("P2").with_voice("1"),
        ));
        let mut cursor = onset;
        let n_notes = step.counterpoint.len().max(1);
        for (k, p_s) in step.counterpoint.iter().enumerate() {
            let p: Pitch = p_s.parse().map_err(to_js_err)?;
            let dur_beats = step
                .durations_beats
                .get(k)
                .copied()
                .unwrap_or(4.0 / n_notes as f64);
            let dur = rational_from_beats_f64(dur_beats);
            let tied_from_prev = matches!(sp, SpeciesKind::Fourth | SpeciesKind::Fifth)
                && k == 0
                && idx > 0
                && sol.steps[idx - 1].counterpoint.last().map(String::as_str) == Some(p_s.as_str());
            if tied_from_prev {
                if let Some(prev_ev) = evs.iter_mut().rev().find(|e| e.value.part_id == "P1") {
                    prev_ev.duration = prev_ev.duration + dur;
                }
            } else {
                evs.push(TimedEvent::new(
                    cursor,
                    dur,
                    ScoreNote::new(p, if k == 0 { 94 } else { 90 })
                        .with_part("P1")
                        .with_voice("1"),
                ));
            }
            cursor = cursor + dur;
        }
    }

    let mut score = Score::from_timeline(
        if title.trim().is_empty() {
            format!("Fux Counterpoint ({key})")
        } else {
            title.to_string()
        },
        &Timeline::from_events(evs),
        Meter::COMMON,
        key.signature_fifths(),
        104.0,
    );
    if let Some(p1) = score.parts.get_mut(0) {
        p1.name = "Counterpoint".to_string();
    }
    if let Some(p2) = score.parts.get_mut(1) {
        p2.name = "Cantus Firmus".to_string();
    }
    Ok(encode_musicxml_score(&score))
}

#[wasm_bindgen(js_name = "parseRomanWithDialect")]
pub fn parse_roman_with_dialect_js(
    roman: &str,
    key_str: &str,
    dialect: &str,
) -> Result<JsValue, JsValue> {
    let d = if dialect.eq_ignore_ascii_case("classical") {
        Dialect::Classical
    } else {
        Dialect::Jazz
    };
    let rn = RomanNumeral::parse_with_dialect(roman, d).map_err(to_js_err)?;
    let key: Key = key_str.parse().map_err(to_js_err)?;
    let chord = rn.realize(&key).map_err(to_js_err)?;
    let pcs = rn.realize_pitch_classes(&key).map_err(to_js_err)?;
    #[derive(Serialize)]
    struct RomanOut {
        dialect: String,
        formatted: String,
        degree: u8,
        accidental: i8,
        inversion: u8,
        quality: String,
        chord_symbol: String,
        chord_dialect_symbol: String,
        pitch_classes: Vec<String>,
    }
    let out = RomanOut {
        dialect: format!("{d:?}"),
        formatted: rn.format_with_dialect(d),
        degree: rn.degree,
        accidental: rn.accidental,
        inversion: rn.inversion_index(),
        quality: format!("{:?}", rn.quality),
        chord_symbol: chord.format(SymbolStyle::Ascii),
        chord_dialect_symbol: chord.format_with_dialect(SymbolStyle::Ascii, d),
        pitch_classes: pcs.into_iter().map(|p| p.to_string()).collect(),
    };
    serde_wasm_bindgen::to_value(&out).map_err(to_js_err)
}

#[derive(Deserialize)]
struct PitchEventInput {
    onset: f64,
    duration: f64,
    pitch: String,
}

#[wasm_bindgen(js_name = "analyzeSpiralTensionChords")]
pub fn analyze_spiral_tension_chords_js(
    symbols: Vec<String>,
    key_str: &str,
) -> Result<JsValue, JsValue> {
    let key: Key = key_str.parse().map_err(to_js_err)?;
    let chords: Vec<Chord> = symbols
        .iter()
        .map(|s| s.parse::<Chord>())
        .collect::<Result<_, _>>()
        .map_err(to_js_err)?;
    let report = analyze_spiral_tension_chords(&chords, &key);
    serde_wasm_bindgen::to_value(&report).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "analyzeSpiralTensionNotes")]
pub fn analyze_spiral_tension_notes_js(
    events_json: &str,
    key_str: &str,
    window_beats: f64,
) -> Result<JsValue, JsValue> {
    let key: Key = key_str.parse().map_err(to_js_err)?;
    let raw: Vec<PitchEventInput> = serde_json::from_str(events_json).map_err(to_js_err)?;
    let mut evs = Vec::with_capacity(raw.len());
    for item in raw {
        let p: Pitch = item.pitch.parse().map_err(to_js_err)?;
        let onset = Rational::new((item.onset * 16.0).round() as i64, 16).unwrap_or(Rational::ZERO);
        let dur = Rational::new((item.duration * 16.0).round().max(1.0) as i64, 16)
            .unwrap_or(Rational::ONE);
        evs.push(TimedEvent::new(onset, dur, p));
    }
    let step = Rational::new((window_beats.max(0.25) * 4.0).round() as i64, 4)
        .unwrap_or(Rational::from_int(4));
    let report = analyze_spiral_tension(&Timeline::from_events(evs), &key, step);
    serde_wasm_bindgen::to_value(&report).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "separateVoicesVosa")]
pub fn separate_voices_vosa_js(
    events_json: &str,
    max_voices: Option<usize>,
) -> Result<JsValue, JsValue> {
    let raw: Vec<PitchEventInput> = serde_json::from_str(events_json).map_err(to_js_err)?;
    let mut evs = Vec::with_capacity(raw.len());
    for item in raw {
        let p: Pitch = item.pitch.parse().map_err(to_js_err)?;
        let onset = Rational::new((item.onset * 16.0).round() as i64, 16).unwrap_or(Rational::ZERO);
        let dur = Rational::new((item.duration * 16.0).round().max(1.0) as i64, 16)
            .unwrap_or(Rational::ONE);
        evs.push(TimedEvent::new(onset, dur, p));
    }
    let res = separate_voices_vosa(&Timeline::from_events(evs), max_voices);
    serde_wasm_bindgen::to_value(&res).map_err(to_js_err)
}

fn build_mts_table_for_id(tuning_id: &str, tonic_name: &str) -> Result<MtsTuningTable, JsValue> {
    let tonic: Pitch = tonic_name.parse().map_err(to_js_err)?;
    let pref = SpellingPreference::Neutral;
    let table = match tuning_id.trim().to_ascii_lowercase().as_str() {
        "ji5" | "5-limit" | "5limit" => MtsTuningTable::from_tuning(
            format!("5-Limit JI ({tonic})"),
            &FiveLimitJI::from_tonic(tonic, 440.0),
            pref,
        ),
        "pythagorean" | "pyth" => MtsTuningTable::from_tuning(
            "Pythagorean",
            &Pythagorean::default(),
            pref,
        ),
        "meantone" | "qc-meantone" => MtsTuningTable::from_tuning(
            "QC Meantone",
            &QuarterCommaMeantone::default(),
            pref,
        ),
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
        "edo19" | "19-edo" | "19edo" => MtsTuningTable::from_tuning(
            "19-EDO",
            &SpelledEdo::edo19(440.0),
            pref,
        ),
        "edo31" | "31-edo" | "31edo" => MtsTuningTable::from_tuning(
            "31-EDO",
            &SpelledEdo::edo31(440.0),
            pref,
        ),
        _ => MtsTuningTable::from_tuning("12-TET", &EqualTemperament::default(), pref),
    };
    Ok(table)
}

#[wasm_bindgen(js_name = "exportMtsSysex")]
pub fn export_mts_sysex_js(
    tuning_id: &str,
    tonic_name: &str,
    program: u8,
) -> Result<Vec<u8>, JsValue> {
    let table = build_mts_table_for_id(tuning_id, tonic_name)?.with_program(program);
    Ok(table.to_bulk_dump_sysex())
}

#[wasm_bindgen(js_name = "exportMtsTable")]
pub fn export_mts_table_js(tuning_id: &str, tonic_name: &str) -> Result<JsValue, JsValue> {
    let table = build_mts_table_for_id(tuning_id, tonic_name)?;
    serde_wasm_bindgen::to_value(&table).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "encodeOscTension")]
pub fn encode_osc_tension_js(
    tensile_strain: f32,
    cloud_diameter: f32,
    cloud_momentum: f32,
) -> Result<Vec<u8>, JsValue> {
    osc_tension_message(tensile_strain, cloud_diameter, cloud_momentum)
        .encode()
        .map_err(to_js_err)
}

#[wasm_bindgen(js_name = "analyzeEdoSet")]
pub fn analyze_edo_set_js(edo: u8, steps: Vec<u8>, root_hz: f64) -> Result<JsValue, JsValue> {
    let set = EdoSet::from_steps(edo, &steps).map_err(to_js_err)?;
    #[derive(Serialize)]
    struct EdoSetOut {
        edo: u8,
        cardinality: u8,
        steps: Vec<u8>,
        step_pattern: Vec<u8>,
        cents: Vec<f64>,
        freqs_hz: Vec<f64>,
        interval_vector: Vec<u16>,
    }
    let out = EdoSetOut {
        edo: set.edo,
        cardinality: set.cardinality(),
        steps: set.steps(),
        step_pattern: set.step_pattern(),
        cents: set.cents(),
        freqs_hz: set.freqs_hz(root_hz, true),
        interval_vector: set.interval_vector(),
    };
    serde_wasm_bindgen::to_value(&out).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "generateMosScale")]
pub fn generate_mos_scale_js(
    edo: u8,
    generator_steps: u8,
    size: u8,
    root_hz: f64,
) -> Result<JsValue, JsValue> {
    let mos = generate_mos(edo, generator_steps, size).map_err(to_js_err)?;
    #[derive(Serialize)]
    struct MosOut {
        edo: u8,
        generator_steps: u8,
        size: u8,
        is_mos: bool,
        large_step: u8,
        small_step: u8,
        signature: String,
        ls_pattern: String,
        step_pattern: Vec<u8>,
        steps: Vec<u8>,
        cents: Vec<f64>,
        freqs_hz: Vec<f64>,
        interval_vector: Vec<u16>,
        modes: Vec<amadeus_xenharmonic::MosMode>,
    }
    let freqs_hz = mos.edo_set.freqs_hz(root_hz, true);
    let steps = mos.edo_set.steps();
    let out = MosOut {
        edo: mos.edo,
        generator_steps: mos.generator_steps,
        size: mos.size,
        is_mos: mos.is_mos,
        large_step: mos.large_step,
        small_step: mos.small_step,
        signature: mos.signature,
        ls_pattern: mos.ls_pattern,
        step_pattern: mos.step_pattern,
        steps,
        cents: mos.cents,
        freqs_hz,
        interval_vector: mos.interval_vector,
        modes: mos.modes,
    };
    serde_wasm_bindgen::to_value(&out).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "mosPresets")]
pub fn mos_presets_js() -> Result<JsValue, JsValue> {
    serde_wasm_bindgen::to_value(&builtin_mos_presets()).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "generateCpsSet")]
pub fn generate_cps_set_js(
    factors: Vec<u32>,
    choose_k: usize,
    root_hz: f64,
) -> Result<JsValue, JsValue> {
    let cps = generate_cps(&factors, choose_k).map_err(to_js_err)?;
    let freqs_hz = cps.freqs_hz(root_hz, true);
    #[derive(Serialize)]
    struct CpsOut {
        name: String,
        factors: Vec<u32>,
        choose_k: usize,
        pitches: Vec<amadeus_xenharmonic::CpsPitch>,
        edges: Vec<amadeus_xenharmonic::CpsEdge>,
        freqs_hz: Vec<f64>,
    }
    let out = CpsOut {
        name: cps.name,
        factors: cps.factors,
        choose_k: cps.choose_k,
        pitches: cps.pitches,
        edges: cps.edges,
        freqs_hz,
    };
    serde_wasm_bindgen::to_value(&out).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "regularTemperaments")]
pub fn regular_temperaments_js() -> Result<JsValue, JsValue> {
    serde_wasm_bindgen::to_value(&builtin_regular_temperaments()).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "checkCommaVanishes")]
pub fn check_comma_vanishes_js(temperament_id: &str, exponents: Vec<i32>) -> bool {
    let temp = match temperament_id.trim().to_ascii_lowercase().as_str() {
        "porcupine" => RegularTemperament::porcupine(),
        "miracle" => RegularTemperament::miracle(),
        "blackwood" => RegularTemperament::blackwood(),
        _ => RegularTemperament::meantone(),
    };
    temp.vanishes_comma(&exponents)
}

#[wasm_bindgen(js_name = "exportMidi2ClipHz")]
pub fn export_midi2_clip_hz_js(
    freqs_hz: Vec<f64>,
    beat_dur: f64,
    bpm: f64,
) -> Result<Vec<u8>, JsValue> {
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
    encode_midi2_hz_clip_bytes(
        &notes,
        &Midi2Options {
            bpm,
            ..Midi2Options::default()
        },
    )
    .map_err(to_js_err)
}

#[wasm_bindgen(js_name = "exportMidi2Progression")]
pub fn export_midi2_progression_js(
    symbols: Vec<String>,
    tuning_id: &str,
    tonic_name: &str,
    bpm: f64,
) -> Result<Vec<u8>, JsValue> {
    let chords: Vec<Chord> = symbols
        .iter()
        .map(|s| s.parse::<Chord>())
        .collect::<Result<_, _>>()
        .map_err(to_js_err)?;
    let tl = progression_to_timeline(&chords, 3, Rational::from_int(2));
    let tonic: Pitch = tonic_name.parse().map_err(to_js_err)?;
    let opts = Midi2Options {
        bpm,
        ..Midi2Options::default()
    };
    let bytes = match tuning_id.trim().to_ascii_lowercase().as_str() {
        "ji5" | "5-limit" => {
            encode_midi2_clip_bytes(&tl, &FiveLimitJI::from_tonic(tonic, 440.0), &opts)
        }
        "pythagorean" => encode_midi2_clip_bytes(&tl, &Pythagorean::default(), &opts),
        "meantone" => encode_midi2_clip_bytes(&tl, &QuarterCommaMeantone::default(), &opts),
        "werckmeister" => {
            encode_midi2_clip_bytes(&tl, &WellTemperament::werckmeister_iii(440.0), &opts)
        }
        "vallotti" => encode_midi2_clip_bytes(&tl, &WellTemperament::vallotti(440.0), &opts),
        "kirnberger" => {
            encode_midi2_clip_bytes(&tl, &WellTemperament::kirnberger_iii(440.0), &opts)
        }
        "edo19" => encode_midi2_clip_bytes(&tl, &SpelledEdo::edo19(440.0), &opts),
        "edo31" => encode_midi2_clip_bytes(&tl, &SpelledEdo::edo31(440.0), &opts),
        _ => encode_midi2_clip_bytes(&tl, &EqualTemperament::default(), &opts),
    };
    bytes.map_err(to_js_err)
}

#[wasm_bindgen(js_name = "decodeMidi2Clip")]
pub fn decode_midi2_clip_js(bytes: &[u8]) -> Result<JsValue, JsValue> {
    let dec = decode_midi2_clip_bytes(bytes).map_err(to_js_err)?;
    serde_wasm_bindgen::to_value(&dec).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "reduceTimelineGttm")]
pub fn reduce_timeline_gttm_js(
    input: &str,
    key_str: &str,
    threshold: f64,
) -> Result<JsValue, JsValue> {
    let key: Key = key_str.parse().map_err(to_js_err)?;
    let trimmed = input.trim();

    #[derive(Deserialize)]
    struct JsonPitchEvent {
        onset: f64,
        duration: f64,
        pitch: String,
    }

    let report = if trimmed.starts_with('[') {
        let items: Vec<JsonPitchEvent> = serde_json::from_str(trimmed).map_err(to_js_err)?;
        let mut evs = Vec::with_capacity(items.len());
        for it in items {
            let p: Pitch = it.pitch.parse().map_err(to_js_err)?;
            let on = Rational::new((it.onset * 24.0).round() as i64, 24).unwrap();
            let dur = Rational::new((it.duration.max(0.05) * 24.0).round().max(1.0) as i64, 24)
                .unwrap();
            evs.push(TimedEvent::new(on, dur, p));
        }
        analyze_gttm_reduction(&Timeline::from_events(evs), &key, Meter::COMMON)
    } else {
        let tokens: Vec<&str> = trimmed
            .split(|c: char| c.is_whitespace() || c == '|' || c == ',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if tokens.is_empty() {
            return Err(JsValue::from_str("empty input for GTTM reduction"));
        }
        let all_pitches: Result<Vec<Pitch>, _> = tokens.iter().map(|s| s.parse::<Pitch>()).collect();
        if let Ok(pitches) = all_pitches {
            let evs: Vec<TimedEvent<Pitch>> = pitches
                .into_iter()
                .enumerate()
                .map(|(i, p)| TimedEvent::new(Rational::from_int(i as i64), Rational::ONE, p))
                .collect();
            analyze_gttm_reduction(&Timeline::from_events(evs), &key, Meter::COMMON)
        } else {
            let chords: Vec<(Rational, Rational, Chord)> = tokens
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let c: Chord = s.parse().map_err(to_js_err)?;
                    Ok((
                        Rational::from_int((i as i64) * 2),
                        Rational::from_int(2),
                        c,
                    ))
                })
                .collect::<Result<_, JsValue>>()?;
            analyze_gttm_chord_reduction(&chords, &key, Meter::COMMON)
        }
    };

    let reduced = reduce_at_threshold(&report, threshold);
    #[derive(Serialize)]
    struct GttmOut {
        report: amadeus_core::ReductionReport,
        reduced: amadeus_core::ReducedTimeline,
    }
    serde_wasm_bindgen::to_value(&GttmOut { report, reduced }).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "decodeAbc")]
pub fn decode_abc_js(text: &str) -> Result<JsValue, JsValue> {
    let dec = decode_abc(text).map_err(to_js_err)?;
    let unrolled = dec.unrolled_score;
    #[derive(Serialize)]
    struct AbcOut {
        title: String,
        bpm: f64,
        key: String,
        key_fifths: i16,
        measure_count: usize,
        unrolled_measure_count: usize,
        note_count: usize,
        score_json: String,
        unrolled_score_json: String,
        musicxml: String,
        mei: String,
    }
    let measure_count = dec.score.parts.first().map(|p| p.measures.len()).unwrap_or(0);
    let unrolled_measure_count = unrolled.parts.first().map(|p| p.measures.len()).unwrap_or(0);
    let out = AbcOut {
        title: dec.title,
        bpm: dec.bpm,
        key: dec.key.to_string(),
        key_fifths: dec.key.signature_fifths(),
        measure_count,
        unrolled_measure_count,
        note_count: dec.timeline.events().len(),
        score_json: serde_json::to_string(&dec.score).map_err(to_js_err)?,
        unrolled_score_json: serde_json::to_string(&unrolled).map_err(to_js_err)?,
        musicxml: encode_musicxml_score(&unrolled),
        mei: encode_mei_score(&unrolled),
    };
    serde_wasm_bindgen::to_value(&out).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "encodeAbc")]
pub fn encode_abc_js(score_json: &str) -> Result<String, JsValue> {
    let score: Score = serde_json::from_str(score_json).map_err(to_js_err)?;
    Ok(encode_abc(&score))
}

#[wasm_bindgen(js_name = "decodeMei")]
pub fn decode_mei_js(xml: &str) -> Result<JsValue, JsValue> {
    let dec = decode_mei(xml).map_err(to_js_err)?;
    let unrolled = dec.score.unroll_repeats();
    #[derive(Serialize)]
    struct MeiOut {
        title: String,
        bpm: f64,
        key_fifths: i16,
        measure_count: usize,
        unrolled_measure_count: usize,
        note_count: usize,
        score_json: String,
        musicxml: String,
        abc: String,
    }
    let measure_count = dec.score.parts.first().map(|p| p.measures.len()).unwrap_or(0);
    let unrolled_measure_count = unrolled.parts.first().map(|p| p.measures.len()).unwrap_or(0);
    let out = MeiOut {
        title: dec.title,
        bpm: dec.bpm,
        key_fifths: dec.key_fifths,
        measure_count,
        unrolled_measure_count,
        note_count: dec.timeline.events().len(),
        score_json: serde_json::to_string(&dec.score).map_err(to_js_err)?,
        musicxml: encode_musicxml_score(&unrolled),
        abc: encode_abc(&unrolled),
    };
    serde_wasm_bindgen::to_value(&out).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "encodeMei")]
pub fn encode_mei_js(score_json: &str) -> Result<String, JsValue> {
    let score: Score = serde_json::from_str(score_json).map_err(to_js_err)?;
    Ok(encode_mei_score(&score))
}

#[wasm_bindgen(js_name = "unrollScoreRepeats")]
pub fn unroll_score_repeats_js(score_json: &str) -> Result<String, JsValue> {
    let score: Score = serde_json::from_str(score_json).map_err(to_js_err)?;
    let unrolled = score.unroll_repeats();
    serde_json::to_string(&unrolled).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "renderAmadeusPlugGuiSvg")]
pub fn render_amadeus_plug_gui_svg_js(
    mode_name: &str,
    key_str: &str,
    tuning_name: &str,
    active_midis: Vec<u8>,
    mts_active: bool,
) -> Result<String, JsValue> {
    use std::fmt::Write as _;

    const PC_NAMES: [&str; 12] = [
        "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
    ];
    const TONNETZ_GRID: [[u8; 4]; 3] = [
        [1, 8, 3, 10],
        [5, 0, 7, 2],
        [9, 4, 11, 6],
    ];

    let key: Key = key_str
        .parse()
        .unwrap_or_else(|_| Key::major(amadeus_core::SpelledPitchClass::C));

    let mut active_pcs = [false; 12];
    let mut pitches = Vec::with_capacity(active_midis.len());
    for &m in &active_midis {
        active_pcs[(m % 12) as usize] = true;
        if let Ok(p) = key
            .spell_midi(m)
            .or_else(|_| Pitch::from_midi(m, SpellingPreference::Neutral))
        {
            pitches.push(p);
        }
    }

    let strain = if pitches.is_empty() {
        0.0
    } else {
        let evs: Vec<TimedEvent<Pitch>> = pitches
            .iter()
            .map(|&p| TimedEvent::new(Rational::ZERO, Rational::from_int(2), p))
            .collect();
        analyze_spiral_tension(&Timeline::from_events(evs), &key, Rational::from_int(2))
            .windows
            .first()
            .map(|w| w.tensile_strain)
            .unwrap_or(0.0)
    };

    let strain_norm = (strain / 2.5).clamp(0.0, 1.0);
    let bar_w = (strain_norm * 194.0).round();
    let (strain_color, strain_verdict) = if active_midis.is_empty() {
        ("#64748b", "Idle")
    } else if strain < 0.75 {
        ("#10b981", "Tonic Stable")
    } else if strain < 1.35 {
        ("#f59e0b", "Dynamic Tension")
    } else {
        ("#ef4444", "High Chromatic Strain")
    };
    let (mts_color, mts_label) = if mts_active {
        ("#10b981", "MTS-ESP ACTIVE (DAW IPC)")
    } else {
        ("#f59e0b", "MTS-ESP STANDBY (MPE/SysEx Ready)")
    };

    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };

    let mut svg = String::with_capacity(4096);
    let _ = write!(
        svg,
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 560 340" width="560" height="340" font-family="ui-sans-serif, system-ui, -apple-system, sans-serif">
  <defs>
    <linearGradient id="amadeusBg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#0b1020"/>
      <stop offset="100%" stop-color="#131b2e"/>
    </linearGradient>
    <linearGradient id="strainGrad" x1="0" y1="0" x2="1" y2="0">
      <stop offset="0%" stop-color="#10b981"/>
      <stop offset="55%" stop-color="#f59e0b"/>
      <stop offset="100%" stop-color="#ef4444"/>
    </linearGradient>
  </defs>
  <rect width="560" height="340" rx="12" fill="url(#amadeusBg)" stroke="#334155" stroke-width="1.5"/>
  <rect x="0" y="0" width="560" height="46" rx="12" fill="#131b2e"/>
  <line x1="0" y1="46" x2="560" y2="46" stroke="#d97706" stroke-width="2"/>
  <text x="16" y="29" fill="#f8fafc" font-size="14" font-weight="700" letter-spacing="0.04em">AMADEUS PLUG</text>
  <text x="142" y="29" fill="#94a3b8" font-size="11" font-weight="600">v1.0.0 • CLAP / VST3 MIDI-FX</text>
  <rect x="372" y="13" width="172" height="22" rx="11" fill="#1e293b" stroke="#38bdf8" stroke-width="1"/>
  <text x="458" y="28" text-anchor="middle" fill="#38bdf8" font-size="11" font-weight="600">{mode}</text>
  <rect x="14" y="60" width="302" height="264" rx="10" fill="#0f172a" stroke="#1e293b" stroke-width="1"/>
  <text x="26" y="80" fill="#cbd5e1" font-size="11" font-weight="700" letter-spacing="0.06em">NEO-RIEMANNIAN TONNETZ</text>
  <text x="304" y="80" text-anchor="end" fill="#64748b" font-size="10">P5 → • M3 ↘ • m3 ↗</text>
"##,
        mode = esc(mode_name),
    );

    let mut coords = [[(0.0_f32, 0.0_f32); 4]; 3];
    for (r, row) in coords.iter_mut().enumerate() {
        for (c, cell) in row.iter_mut().enumerate() {
            *cell = (52.0 + (c as f32) * 66.0 + (r as f32) * 20.0, 122.0 + (r as f32) * 74.0);
        }
    }

    for r in 0..2 {
        for c in 0..3 {
            let p0 = TONNETZ_GRID[r][c] as usize;
            let p1 = TONNETZ_GRID[r][c + 1] as usize;
            let p2 = TONNETZ_GRID[r + 1][c] as usize;
            let p3 = TONNETZ_GRID[r + 1][c + 1] as usize;
            if active_pcs[p0] && active_pcs[p1] && active_pcs[p2] {
                let ((x0, y0), (x1, y1), (x2, y2)) = (coords[r][c], coords[r][c + 1], coords[r + 1][c]);
                let _ = writeln!(svg, r##"  <polygon points="{x0:.1},{y0:.1} {x1:.1},{y1:.1} {x2:.1},{y2:.1}" fill="#38bdf8" fill-opacity="0.22" stroke="#38bdf8" stroke-width="1.2"/>"##);
            }
            if active_pcs[p1] && active_pcs[p2] && active_pcs[p3] {
                let ((x1, y1), (x2, y2), (x3, y3)) = (coords[r][c + 1], coords[r + 1][c], coords[r + 1][c + 1]);
                let _ = writeln!(svg, r##"  <polygon points="{x1:.1},{y1:.1} {x2:.1},{y2:.1} {x3:.1},{y3:.1}" fill="#f59e0b" fill-opacity="0.22" stroke="#f59e0b" stroke-width="1.2"/>"##);
            }
        }
    }

    for r in 0..3 {
        for c in 0..4 {
            let (x0, y0) = coords[r][c];
            let a0 = active_pcs[TONNETZ_GRID[r][c] as usize];
            if c + 1 < 4 {
                let (x1, y1) = coords[r][c + 1];
                let a1 = active_pcs[TONNETZ_GRID[r][c + 1] as usize];
                let stroke = if a0 && a1 { "#38bdf8" } else { "#1e293b" };
                let _ = writeln!(svg, r##"  <line x1="{x0:.1}" y1="{y0:.1}" x2="{x1:.1}" y2="{y1:.1}" stroke="{stroke}" stroke-width="1.5"/>"##);
            }
            if r + 1 < 3 {
                let (x1, y1) = coords[r + 1][c];
                let a1 = active_pcs[TONNETZ_GRID[r + 1][c] as usize];
                let stroke = if a0 && a1 { "#f59e0b" } else { "#1e293b" };
                let _ = writeln!(svg, r##"  <line x1="{x0:.1}" y1="{y0:.1}" x2="{x1:.1}" y2="{y1:.1}" stroke="{stroke}" stroke-width="1.5"/>"##);
                if c > 0 {
                    let (x2, y2) = coords[r + 1][c - 1];
                    let a2 = active_pcs[TONNETZ_GRID[r + 1][c - 1] as usize];
                    let stroke2 = if a0 && a2 { "#34d399" } else { "#1e293b" };
                    let _ = writeln!(svg, r##"  <line x1="{x0:.1}" y1="{y0:.1}" x2="{x2:.1}" y2="{y2:.1}" stroke="{stroke2}" stroke-width="1.5"/>"##);
                }
            }
        }
    }

    for r in 0..3 {
        for c in 0..4 {
            let (x, y) = coords[r][c];
            let pc = TONNETZ_GRID[r][c] as usize;
            let active = active_pcs[pc];
            let (fill, stroke, text_fill) = if active {
                ("#0ea5e9", "#f8fafc", "#ffffff")
            } else {
                ("#1e293b", "#475569", "#94a3b8")
            };
            let _ = writeln!(
                svg,
                r##"  <circle cx="{x:.1}" cy="{y:.1}" r="16" fill="{fill}" stroke="{stroke}" stroke-width="1.6"/>
  <text x="{x:.1}" y="{ty:.1}" text-anchor="middle" fill="{text_fill}" font-size="11" font-weight="700">{label}</text>"##,
                ty = y + 4.0,
                label = PC_NAMES[pc],
            );
        }
    }

    let active_list = if active_midis.is_empty() {
        "No notes held".to_string()
    } else {
        active_midis
            .iter()
            .take(6)
            .map(|&m| format!("{}{}", PC_NAMES[(m % 12) as usize], (m as i32 / 12) - 1))
            .collect::<Vec<_>>()
            .join(" · ")
    };

    let _ = write!(
        svg,
        r##"  <rect x="328" y="60" width="218" height="124" rx="10" fill="#0f172a" stroke="#1e293b" stroke-width="1"/>
  <text x="340" y="80" fill="#cbd5e1" font-size="11" font-weight="700" letter-spacing="0.06em">CHEW 3D SPIRAL ARRAY</text>
  <text x="340" y="99" fill="#94a3b8" font-size="10">Tensile Strain vs. {key_disp}</text>
  <text x="534" y="99" text-anchor="end" fill="{strain_color}" font-size="13" font-weight="700">{strain:.2}</text>
  <rect x="340" y="109" width="194" height="14" rx="7" fill="#1e293b"/>
  <rect x="340" y="109" width="{bar_w:.0}" height="14" rx="7" fill="url(#strainGrad)"/>
  <text x="340" y="140" fill="{strain_color}" font-size="11" font-weight="600">{strain_verdict}</text>
  <text x="340" y="166" fill="#64748b" font-size="10">Active: <tspan fill="#e2e8f0" font-weight="600">{active_list}</tspan></text>

  <rect x="328" y="196" width="218" height="128" rx="10" fill="#0f172a" stroke="#1e293b" stroke-width="1"/>
  <text x="340" y="216" fill="#cbd5e1" font-size="11" font-weight="700" letter-spacing="0.06em">TUNING &amp; MTS-ESP IPC</text>
  <text x="340" y="238" fill="#94a3b8" font-size="11">Key: <tspan fill="#f8fafc" font-weight="700">{key_disp}</tspan></text>
  <text x="340" y="256" fill="#94a3b8" font-size="11">Temperament: <tspan fill="#fbbf24" font-weight="700">{tuning}</tspan></text>
  <text x="340" y="274" fill="#94a3b8" font-size="11">MPE Bend Range: <tspan fill="#38bdf8" font-weight="700">±48 st</tspan></text>
  <circle cx="347" cy="298" r="5" fill="{mts_color}"/>
  <text x="358" y="302" fill="{mts_color}" font-size="10" font-weight="700">{mts_label}</text>
</svg>"##,
        key_disp = esc(&key.to_string()),
        tuning = esc(tuning_name),
        active_list = esc(&active_list),
    );

    Ok(svg)
}

#[wasm_bindgen(js_name = "callAmadeusMcpJson")]
pub fn call_amadeus_mcp_json_js(request_json: &str) -> String {
    amadeus_mcp::handle_mcp_jsonrpc(request_json).unwrap_or_default()
}

#[wasm_bindgen(js_name = "listAmadeusMcpToolsJson")]
pub fn list_amadeus_mcp_tools_json_js() -> String {
    serde_json::to_string(&amadeus_mcp::list_tools()).unwrap_or_else(|_| "[]".to_string())
}

#[wasm_bindgen(js_name = "transcribeWavToScoreJson")]
pub fn transcribe_wav_to_score_json_js(wav_bytes: &[u8], bpm: f64) -> Result<String, JsValue> {
    let cfg = amadeus_ml::TranscribeConfig {
        bpm: if bpm.is_finite() && bpm >= 30.0 { bpm } else { 120.0 },
        ..amadeus_ml::TranscribeConfig::default()
    };
    let report = amadeus_ml::transcribe_wav_bytes_to_score(wav_bytes, &cfg).map_err(to_js_err)?;
    serde_json::to_string(&report).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "transcribePcmToScoreJson")]
pub fn transcribe_pcm_to_score_json_js(
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
    bpm: f64,
) -> Result<String, JsValue> {
    let cfg = amadeus_ml::TranscribeConfig {
        bpm: if bpm.is_finite() && bpm >= 30.0 { bpm } else { 120.0 },
        ..amadeus_ml::TranscribeConfig::default()
    };
    let report =
        amadeus_ml::transcribe_pcm_to_score(samples, sample_rate, channels, &cfg).map_err(to_js_err)?;
    serde_json::to_string(&report).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "synthesizeProgressionWav")]
pub fn synthesize_progression_wav_js(symbols: Vec<String>, bpm: f64) -> Result<Vec<u8>, JsValue> {
    let chords: Vec<Chord> = symbols
        .iter()
        .map(|s| s.parse::<Chord>())
        .collect::<Result<_, _>>()
        .map_err(to_js_err)?;
    let tl = progression_to_timeline(&chords, 4, Rational::from_int(2));
    let cfg = AuditionConfig {
        bpm: bpm.clamp(45.0, 220.0),
        swing_ratio: 0.50,
        strum_ms: 0.0,
        sample_rate: 44_100,
        patch: SynthPatch::ElectricPiano,
        tail_seconds: 0.4,
        room_ambience: false,
        ..Default::default()
    };
    let buf = render_timeline(&tl, &cfg, &EqualTemperament::default());
    encode_wav_bytes(&buf.samples, buf.sample_rate, 2).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "analyzeBuiltinCorpusJson")]
pub fn analyze_builtin_corpus_json_js() -> Result<String, JsValue> {
    let report = amadeus_corpus::analyze_builtin_corpus().map_err(to_js_err)?;
    serde_json::to_string(&report).map_err(to_js_err)
}

#[wasm_bindgen(js_name = "encodeJamPacketBinary")]
pub fn encode_jam_packet_binary_js(packet_json: &str) -> Result<Vec<u8>, JsValue> {
    let pkt = amadeus_io::JamWirePacket::decode_json(packet_json).map_err(to_js_err)?;
    Ok(pkt.encode_binary())
}

#[wasm_bindgen(js_name = "decodeJamPacketBinary")]
pub fn decode_jam_packet_binary_js(bytes: &[u8]) -> Result<String, JsValue> {
    let pkt = amadeus_io::JamWirePacket::decode_binary(bytes).map_err(to_js_err)?;
    pkt.encode_json().map_err(to_js_err)
}

#[wasm_bindgen(js_name = "estimateJamClockOffset")]
pub fn estimate_jam_clock_offset_js(
    t0_ms: f64,
    t1_ms: f64,
    t2_ms: f64,
    t3_ms: f64,
) -> Result<JsValue, JsValue> {
    let est = amadeus_io::estimate_clock_offset_ms(
        t0_ms.max(0.0).round() as u64,
        t1_ms.max(0.0).round() as u64,
        t2_ms.max(0.0).round() as u64,
        t3_ms.max(0.0).round() as u64,
    );
    serde_wasm_bindgen::to_value(&est).map_err(to_js_err)
}
