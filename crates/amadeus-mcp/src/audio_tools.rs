//! MCP tools exposing the diamond saw pluck / glass chime synthesizer and the soundstage clarity
//! analyzer from `amadeus-audio`.

use amadeus_audio::{
    analyze_soundstage_clarity, stereo_buffer_from_wav_bytes, synthesize_diamond_pluck_progression,
    DiamondProgressionConfig, StereoBuffer, VocalReference,
};
use amadeus_core::Chord;
use amadeus_io::encode_wav_bytes;
use serde_json::{json, Value};

use crate::base64_encode;

/// Names of the audio tools, in `tools/list` order.
#[cfg(test)]
pub(crate) const AUDIO_TOOL_NAMES: [&str; 2] = [
    "amadeus_synthesize_diamond_pluck",
    "amadeus_analyze_soundstage_clarity",
];

pub(crate) fn tool_schemas() -> Vec<Value> {
    vec![
        json!({
            "name": "amadeus_synthesize_diamond_pluck",
            "description": "Synthesize a chord progression as two-stage non-resonant 'diamond' saw plucks (band-limited 1/k harmonics, fc(t) = fc_pillow + (fc_body - fc_pillow)*exp(-t/tau_body) + (fc_snap - fc_body)*exp(-t/tau_snap), mono-focused chest voice + wide upper unison + micro-strum) with an optional FM 3.002:1 glass-chime coda. Returns render stats and a soundstage clarity report; optionally writes a WAV file or returns it as base64.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "chords": { "type": "array", "items": { "type": "string" }, "default": ["Dm7", "G7", "Cmaj7"] },
                    "bpm": { "type": "number", "default": 100.0 },
                    "beats_per_chord": { "type": "number", "default": 2.0 },
                    "root_octave": { "type": "integer", "default": 3 },
                    "sample_rate": { "type": "integer", "default": 44100 },
                    "coda_chime": { "type": "boolean", "default": true },
                    "fc_snap_hz": { "type": "number", "default": 11800.0 },
                    "fc_body_hz": { "type": "number", "default": 1020.0 },
                    "fc_pillow_hz": { "type": "number", "default": 370.0 },
                    "tau_snap_ms": { "type": "number", "default": 26.0 },
                    "tau_body_ms": { "type": "number", "default": 230.0 },
                    "strum_ms": { "type": "number", "default": 5.0 },
                    "upper_unison_voices": { "type": "integer", "minimum": 1, "maximum": 9, "default": 5 },
                    "out_path": { "type": "string", "description": "Write a 16-bit stereo WAV here (native only)." },
                    "include_wav_base64": { "type": "boolean", "default": false }
                }
            }
        }),
        json!({
            "name": "amadeus_analyze_soundstage_clarity",
            "description": "Deterministic stereo soundstage clarity report: mono phase correlation (overall and <200 Hz; < +0.35 flags mono-PA collapse risk), 220-450 Hz low-mid mud ratio, 950-3200 Hz vocal-pocket masking against an optional lead-vocal stem or time mask, and >6.5 kHz Side-to-Mid air width. The analysed WAV is the accompaniment bus.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "wav_path": { "type": "string", "description": "Path to a mono/stereo WAV (native only)." },
                    "wav_base64": { "type": "string" },
                    "vocal_stem_path": { "type": "string" },
                    "vocal_stem_base64": { "type": "string" },
                    "vocal_mask": {
                        "type": "array",
                        "description": "Seconds ranges [start, end] where the lead vocal is active.",
                        "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 }
                    }
                }
            }
        }),
    ]
}

fn f64_arg(args: &Value, key: &str, default: f64) -> Result<f64, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v
            .as_f64()
            .filter(|x| x.is_finite())
            .ok_or_else(|| format!("`{key}` must be a finite number")),
    }
}

fn int_arg(args: &Value, key: &str, default: i64) -> Result<i64, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v.as_i64().ok_or_else(|| format!("`{key}` must be an integer")),
    }
}

fn bool_arg(args: &Value, key: &str, default: bool) -> Result<bool, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v.as_bool().ok_or_else(|| format!("`{key}` must be a boolean")),
    }
}

pub(crate) fn tool_synthesize_diamond_pluck(args: &Value) -> Result<Value, String> {
    let chord_strs: Vec<String> = match args.get("chords") {
        None | Some(Value::Null) => vec!["Dm7".into(), "G7".into(), "Cmaj7".into()],
        Some(v) => v
            .as_array()
            .ok_or("`chords` must be an array of chord symbols")?
            .iter()
            .map(|c| {
                c.as_str()
                    .map(ToString::to_string)
                    .ok_or_else(|| "`chords` entries must be strings".to_string())
            })
            .collect::<Result<_, _>>()?,
    };
    let chords: Vec<Chord> = chord_strs
        .iter()
        .map(|s| s.parse::<Chord>().map_err(|e| e.to_string()))
        .collect::<Result<_, _>>()?;

    let sample_rate = u32::try_from(int_arg(args, "sample_rate", 44_100)?)
        .map_err(|_| "`sample_rate` is out of range".to_string())?;
    let root_octave = i16::try_from(int_arg(args, "root_octave", 3)?)
        .map_err(|_| "`root_octave` is out of range".to_string())?;
    let mut cfg = DiamondProgressionConfig {
        bpm: f64_arg(args, "bpm", 100.0)?,
        beats_per_chord: f64_arg(args, "beats_per_chord", 2.0)?,
        root_octave,
        coda_chime: bool_arg(args, "coda_chime", true)?,
        ..DiamondProgressionConfig::default()
    };
    cfg.pluck.sample_rate = sample_rate;
    cfg.chime.sample_rate = sample_rate;
    let p = &mut cfg.pluck;
    p.fc_snap_hz = f64_arg(args, "fc_snap_hz", p.fc_snap_hz)?;
    p.fc_body_hz = f64_arg(args, "fc_body_hz", p.fc_body_hz)?;
    p.fc_pillow_hz = f64_arg(args, "fc_pillow_hz", p.fc_pillow_hz)?;
    p.tau_snap_s = f64_arg(args, "tau_snap_ms", p.tau_snap_s * 1e3)? * 1e-3;
    p.tau_body_s = f64_arg(args, "tau_body_ms", p.tau_body_s * 1e3)? * 1e-3;
    p.strum_ms = f64_arg(args, "strum_ms", p.strum_ms)?;
    p.upper_unison_voices = usize::try_from(int_arg(
        args,
        "upper_unison_voices",
        p.upper_unison_voices as i64,
    )?)
    .map_err(|_| "`upper_unison_voices` is out of range".to_string())?;

    let buf = synthesize_diamond_pluck_progression(&chords, &cfg).map_err(|e| e.to_string())?;
    let report = analyze_soundstage_clarity(&buf, None).map_err(|e| e.to_string())?;
    let wav = encode_wav_bytes(&buf.samples, buf.sample_rate, 2).map_err(|e| e.to_string())?;
    let peak = buf.samples.iter().fold(0.0_f32, |a, s| a.max(s.abs()));

    let mut out = json!({
        "chords": chord_strs,
        "bpm": cfg.bpm,
        "beats_per_chord": cfg.beats_per_chord,
        "coda_chime": cfg.coda_chime,
        "sample_rate": buf.sample_rate,
        "duration_seconds": buf.duration_seconds(),
        "peak": peak,
        "wav_bytes_len": wav.len(),
        "soundstage_clarity": serde_json::to_value(&report).map_err(|e| e.to_string())?,
    });
    if let Some(path) = args.get("out_path").and_then(Value::as_str) {
        std::fs::write(path, &wav).map_err(|e| format!("cannot write `{path}`: {e}"))?;
        out["wav_path"] = json!(path);
    }
    if bool_arg(args, "include_wav_base64", false)? {
        out["wav_base64"] = json!(base64_encode(&wav));
    }
    Ok(out)
}

fn base64_decode(s: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let mut acc = 0u32;
    let mut bits = 0u32;
    let mut padding = false;
    for c in s.bytes().filter(|c| !c.is_ascii_whitespace()) {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => {
                padding = true;
                continue;
            }
            _ => return Err(format!("invalid base64 character `{}`", c as char)),
        };
        if padding {
            return Err("base64 data after padding".into());
        }
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

fn load_wav(args: &Value, path_key: &str, b64_key: &str) -> Result<Option<StereoBuffer>, String> {
    let bytes = match (args.get(path_key).and_then(Value::as_str), args.get(b64_key).and_then(Value::as_str)) {
        (Some(_), Some(_)) => return Err(format!("provide only one of `{path_key}` or `{b64_key}`")),
        (Some(p), None) => std::fs::read(p).map_err(|e| format!("cannot read `{p}`: {e}"))?,
        (None, Some(b)) => base64_decode(b)?,
        (None, None) => return Ok(None),
    };
    stereo_buffer_from_wav_bytes(&bytes).map(Some).map_err(|e| e.to_string())
}

pub(crate) fn tool_analyze_soundstage_clarity(args: &Value) -> Result<Value, String> {
    let buf = load_wav(args, "wav_path", "wav_base64")?
        .ok_or("provide `wav_path` or `wav_base64`")?;
    let stem = load_wav(args, "vocal_stem_path", "vocal_stem_base64")?;
    let mask: Option<Vec<(f64, f64)>> = match args.get("vocal_mask") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_array()
                .ok_or("`vocal_mask` must be an array of [start, end] pairs")?
                .iter()
                .map(|r| {
                    let pair = r.as_array().filter(|a| a.len() == 2);
                    match pair.map(|a| (a[0].as_f64(), a[1].as_f64())) {
                        Some((Some(a), Some(b))) => Ok((a, b)),
                        _ => Err("`vocal_mask` entries must be [start, end] numbers".to_string()),
                    }
                })
                .collect::<Result<_, _>>()?,
        ),
    };
    let vocal = match (&stem, &mask) {
        (Some(_), Some(_)) => return Err("provide only one of a vocal stem or `vocal_mask`".into()),
        (Some(s), None) => Some(VocalReference::Stem(s)),
        (None, Some(m)) => Some(VocalReference::TimeMask(m)),
        (None, None) => None,
    };
    let report = analyze_soundstage_clarity(&buf, vocal).map_err(|e| e.to_string())?;
    serde_json::to_value(&report).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_roundtrip() {
        for len in 0..40usize {
            let data: Vec<u8> = (0..len).map(|i| (i * 37 + 11) as u8).collect();
            assert_eq!(base64_decode(&base64_encode(&data)).unwrap(), data);
        }
        assert!(base64_decode("@@@@").is_err());
        assert!(base64_decode("AA==AA").is_err());
    }
}
