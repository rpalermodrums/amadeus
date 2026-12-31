#![forbid(unsafe_code)]
//! `amadeus-mcp` — Spec-compliant Model Context Protocol (`2024-11-05`) JSON-RPC 2.0 server
//! exposing **12 deterministic tools** (10 algebraic music-theory tools plus diamond-pluck synthesis and
//! soundstage clarity analysis), 3 read-only theory resources, and
//! 3 structured musicology prompts over both `stdio` and WebAssembly.

mod audio_tools;

use amadeus_core::{
    analyze_gttm_chord_reduction, analyze_gttm_reduction, analyze_progression_full,
    analyze_spiral_tension_chords, builtin_cantus_firmi, neo_riemannian_shortest_path,
    parse_figured_bass_line, realize_figured_bass, reduce_at_threshold, separate_voices_vosa,
    solve_species_counterpoint, spell_midi_notes, track_local_keys, Chord, CounterpointPosition,
    Dialect, EqualTemperament, FiveLimitJI, Key, KeyProfile, Meter, PCSet, Pitch, Ps13Config,
    Pythagorean, QuarterCommaMeantone, Rational, RomanNumeral, SpeciesKind, SpelledEdo,
    SpellingPreference, TimedEvent, Timeline, ToneRow, TuningSystem, WellTemperament,
};
use amadeus_io::{
    decode_abc, decode_kern_score, decode_mei, decode_musicxml_score, decode_romantext, encode_abc,
    encode_mei_score, encode_midi2_clip_bytes, encode_musicxml, encode_musicxml_score,
    encode_romantext, Midi2Options, MtsTuningTable, NoteEvent,
};
use amadeus_score::Score;
use amadeus_xenharmonic::{
    builtin_mos_presets, builtin_regular_temperaments, generate_cps, generate_mos, EdoSet,
};
use serde_json::{json, Value};

/// Supported Model Context Protocol revision.
pub const MCP_PROTOCOL_VERSION: &str = "2024-11-05";

/// Canonical list of all 12 deterministic `amadeus-mcp` tool names.
pub const TOOL_NAMES: [&str; 12] = [
    "amadeus_verify_counterpoint",
    "amadeus_realize_figured_bass",
    "amadeus_spell_and_separate_midi",
    "amadeus_analyze_spiral_and_tonnetz",
    "amadeus_reduce_gttm_hierarchy",
    "amadeus_xenharmonic_explore",
    "amadeus_analyze_pcset_and_row",
    "amadeus_convert_notation",
    "amadeus_export_midi2_and_mts",
    "amadeus_parse_roman_dialect",
    "amadeus_synthesize_diamond_pluck",
    "amadeus_analyze_soundstage_clarity",
];

/// Return the MCP `tools/list` JSON array describing all 12 deterministic `amadeus-mcp` tools.
pub fn list_tools() -> Value {
    let mut tools = json!([
        {
            "name": "amadeus_verify_counterpoint",
            "description": "Solve and audit Fux 1st, 2nd, 3rd, 4th, or 5th (Florid) species counterpoint above or below a cantus firmus with zero parallel fifths/octaves.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "cantus": { "type": "array", "items": { "type": "string" }, "description": "Spelled cantus firmus pitches (e.g. [\"D4\",\"F4\",\"E4\",\"D4\",\"G4\",\"F4\",\"A4\",\"G4\",\"F4\",\"E4\",\"D4\"])" },
                    "key": { "type": "string", "description": "Tonal center (e.g. \"D dorian\", \"C major\")" },
                    "species": { "type": "string", "enum": ["first", "second", "third", "fourth", "fifth"], "default": "fifth" },
                    "position": { "type": "string", "enum": ["above", "below"], "default": "above" }
                },
                "required": ["cantus", "key"]
            }
        },
        {
            "name": "amadeus_realize_figured_bass",
            "description": "Realize a Baroque figured bass line into 4-part SATB via Viterbi DP with zero parallel fifths/octaves.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "spec": { "type": "string", "description": "Comma-separated figured bass line (e.g. \"C3, B2:6, C3, F2:65, G2:7, C3\")" },
                    "key": { "type": "string", "description": "Key context (e.g. \"C major\", \"A minor\")" }
                },
                "required": ["spec", "key"]
            }
        },
        {
            "name": "amadeus_spell_and_separate_midi",
            "description": "Contextually spell MIDI note numbers with Meredith's PS13s1 pitch speller, separate polyphonic streams via Chew & Wu VoSA, and track local keys via Viterbi DP.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "notes": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "onset": { "type": "number" },
                                "duration": { "type": "number" },
                                "midi": { "type": "integer" }
                            },
                            "required": ["midi"]
                        }
                    },
                    "midis": { "type": "array", "items": { "type": "integer" }, "description": "Optional flat list of MIDI note numbers when note timings are omitted" },
                    "max_voices": { "type": "integer", "default": 4 },
                    "window_beats": { "type": "integer", "default": 4 }
                }
            }
        },
        {
            "name": "amadeus_analyze_spiral_and_tonnetz",
            "description": "Compute Chew 3D Spiral Array tonal tension (Tensile Strain, Cloud Diameter, Cloud Momentum) across chords and shortest Neo-Riemannian PLR Tonnetz paths.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "chords": { "type": "array", "items": { "type": "string" } },
                    "key": { "type": "string", "default": "C major" },
                    "from_chord": { "type": "string", "description": "Optional start triad for Neo-Riemannian PLR path" },
                    "to_chord": { "type": "string", "description": "Optional target triad for Neo-Riemannian PLR path" }
                },
                "required": ["chords"]
            }
        },
        {
            "name": "amadeus_reduce_gttm_hierarchy",
            "description": "Compute deterministic GTTM Time-Span/Prolongational & Schenkerian structural reduction (Urlinie, Bassbrechung, and threshold zoom).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": { "description": "Whitespace-separated chord symbols/pitches string OR array of chord/pitch strings" },
                    "key": { "type": "string", "default": "C major" },
                    "threshold": { "type": "number", "default": 0.40 }
                },
                "required": ["input"]
            }
        },
        {
            "name": "amadeus_xenharmonic_explore",
            "description": "Explore N-EDO bitmask sets (5..=128-EDO), Erv Wilson MOS scales, Wilson CPS Hexany/Eikosany polytopes, and rank-2 Regular Temperaments.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "mode": { "type": "string", "enum": ["mos", "cps", "temperaments", "edo_set"], "default": "mos" },
                    "edo": { "type": "integer", "default": 31 },
                    "generator": { "type": "integer", "default": 18 },
                    "size": { "type": "integer", "default": 7 },
                    "factors": { "type": "array", "items": { "type": "integer" }, "default": [1, 3, 5, 7] },
                    "choose_k": { "type": "integer", "default": 2 },
                    "root_hz": { "type": "number", "default": 261.6256 },
                    "steps": { "type": "array", "items": { "type": "integer" } }
                }
            }
        },
        {
            "name": "amadeus_analyze_pcset_and_row",
            "description": "Analyze any pitch-class set (all 224 Forte set classes, prime/normal form, ICV, Z-mate, symmetries) and optional 12x12 serial ToneRow matrix with hexachordal combinatoriality.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "pcs": { "type": "array", "items": { "type": "integer" } },
                    "forte": { "type": "string" },
                    "tone_row": { "type": "array", "items": { "type": "integer" }, "description": "Optional 12-element permutation of 0..11" }
                }
            }
        },
        {
            "name": "amadeus_convert_notation",
            "description": "Losslessly convert between ABC 2.1 (.abc), MEI 5.0 (.mei), MusicXML 4.0 (.musicxml), Humdrum **kern (.krn), and RomanText (.rntxt), with optional repeat/volta unrolling.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "content": { "type": "string" },
                    "from": { "type": "string", "enum": ["abc", "mei", "musicxml", "kern", "romantext"] },
                    "to": { "type": "string", "enum": ["abc", "mei", "musicxml", "score_json", "romantext"] },
                    "unroll_repeats": { "type": "boolean", "default": false }
                },
                "required": ["content", "from", "to"]
            }
        },
        {
            "name": "amadeus_export_midi2_and_mts",
            "description": "Export a chord progression as a native MIDI 2.0 UMP Clip File (.midi2 / SMF2CLIP, Pitch 7.25) plus a 408-byte MIDI Tuning Standard (MTS) Bulk Tuning Dump (.syx) in base64.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "chords": { "type": "array", "items": { "type": "string" }, "default": ["Dm7", "G7", "Cmaj7"] },
                    "tuning": { "type": "string", "default": "ji5" },
                    "tonic": { "type": "string", "default": "C4" },
                    "bpm": { "type": "number", "default": 120.0 }
                }
            }
        },
        {
            "name": "amadeus_parse_roman_dialect",
            "description": "Parse and realize a Roman numeral under explicit Dialect::Classical (figured-bass inversions, N6, +6) vs. Dialect::Jazz (chord-quality shorthand) semantics.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "roman": { "type": "string", "description": "Roman numeral (e.g. \"I6\", \"N6\", \"Ger+6\", \"V64\")" },
                    "key": { "type": "string", "default": "C major" },
                    "dialect": { "type": "string", "enum": ["classical", "jazz"], "default": "classical" }
                },
                "required": ["roman", "key"]
            }
        }
    ]);
    if let Some(list) = tools.as_array_mut() {
        list.extend(audio_tools::tool_schemas());
    }
    tools
}

/// Dispatch one of the 12 deterministic `amadeus-mcp` tools by name and JSON arguments.
pub fn call_tool(name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "amadeus_verify_counterpoint" => tool_verify_counterpoint(args),
        "amadeus_realize_figured_bass" => tool_realize_figured_bass(args),
        "amadeus_spell_and_separate_midi" => tool_spell_and_separate_midi(args),
        "amadeus_analyze_spiral_and_tonnetz" => tool_analyze_spiral_and_tonnetz(args),
        "amadeus_reduce_gttm_hierarchy" => tool_reduce_gttm_hierarchy(args),
        "amadeus_xenharmonic_explore" => tool_xenharmonic_explore(args),
        "amadeus_analyze_pcset_and_row" => tool_analyze_pcset_and_row(args),
        "amadeus_convert_notation" => tool_convert_notation(args),
        "amadeus_export_midi2_and_mts" => tool_export_midi2_and_mts(args),
        "amadeus_parse_roman_dialect" => tool_parse_roman_dialect(args),
        "amadeus_synthesize_diamond_pluck" => audio_tools::tool_synthesize_diamond_pluck(args),
        "amadeus_analyze_soundstage_clarity" => audio_tools::tool_analyze_soundstage_clarity(args),
        other => Err(format!("unknown amadeus-mcp tool: {other}")),
    }
}

/// Process a single JSON-RPC 2.0 MCP request string and return an optional JSON-RPC 2.0 reply.
///
/// Returns `None` for notifications (e.g. `notifications/initialized`) as mandated by JSON-RPC 2.0.
pub fn handle_mcp_jsonrpc(request_json: &str) -> Option<String> {
    let req: Value = match serde_json::from_str(request_json) {
        Ok(v) => v,
        Err(err) => {
            return Some(
                json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("Parse error: {err}") }
                })
                .to_string(),
            );
        }
    };

    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let id = req.get("id").cloned();

    // JSON-RPC 2.0 notifications omit `id` or use `notifications/*`
    if method.starts_with("notifications/") || id.is_none() {
        return None;
    }
    let id = id.unwrap_or(Value::Null);
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    let reply = match method {
        "initialize" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "subscribe": false, "listChanged": false },
                    "prompts": { "listChanged": false }
                },
                "serverInfo": {
                    "name": "amadeus-mcp",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }
        }),
        "ping" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {}
        }),
        "tools/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "tools": list_tools()
            }
        }),
        "tools/call" => {
            let tool_name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match call_tool(tool_name, &arguments) {
                Ok(structured) => {
                    let pretty = serde_json::to_string_pretty(&structured).unwrap_or_default();
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": pretty }],
                            "structuredContent": structured,
                            "isError": false
                        }
                    })
                }
                Err(msg) => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{ "type": "text", "text": msg }],
                        "isError": true
                    }
                }),
            }
        }
        "resources/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "resources": [
                    {
                        "uri": "amadeus://theory/cantus-firmi",
                        "name": "Historical Fux Cantus Firmi",
                        "description": "Built-in modal cantus firmi for Fux 1st–5th species counterpoint",
                        "mimeType": "application/json"
                    },
                    {
                        "uri": "amadeus://theory/mos-presets",
                        "name": "Erv Wilson MOS Scale Presets",
                        "description": "Built-in Moment of Symmetry presets across 12/19/22/31/53-EDO",
                        "mimeType": "application/json"
                    },
                    {
                        "uri": "amadeus://theory/regular-temperaments",
                        "name": "Rank-2 Regular Temperaments",
                        "description": "Meantone, Porcupine, Miracle, and Blackwood comma-vanishing maps",
                        "mimeType": "application/json"
                    }
                ]
            }
        }),
        "resources/read" => {
            let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
            let payload: Option<Value> = match uri {
                "amadeus://theory/cantus-firmi" => serde_json::to_value(builtin_cantus_firmi()).ok(),
                "amadeus://theory/mos-presets" => serde_json::to_value(builtin_mos_presets()).ok(),
                "amadeus://theory/regular-temperaments" => {
                    serde_json::to_value(builtin_regular_temperaments()).ok()
                }
                _ => None,
            };
            match payload {
                Some(data) => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "contents": [{
                            "uri": uri,
                            "mimeType": "application/json",
                            "text": serde_json::to_string_pretty(&data).unwrap_or_default()
                        }]
                    }
                }),
                None => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32602, "message": format!("Unknown resource URI: {uri}") }
                }),
            }
        }
        "prompts/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "prompts": [
                    {
                        "name": "counterpoint_tutor",
                        "description": "Verify and explain a Fux species counterpoint solution step by step",
                        "arguments": [
                            { "name": "key", "required": true },
                            { "name": "species", "required": false }
                        ]
                    },
                    {
                        "name": "harmonic_reduction_audit",
                        "description": "Run GTTM/Schenkerian structural reduction and Spiral Array tension audit on a progression",
                        "arguments": [
                            { "name": "chords", "required": true },
                            { "name": "key", "required": false }
                        ]
                    },
                    {
                        "name": "microtonal_tuning_design",
                        "description": "Explore a xenharmonic MOS/CPS scale and export MIDI 2.0 + MTS tuning tables",
                        "arguments": [
                            { "name": "edo", "required": false }
                        ]
                    }
                ]
            }
        }),
        "prompts/get" => {
            let prompt_name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let prompt_args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match prompt_name {
                "counterpoint_tutor" => {
                    let key = prompt_args
                        .get("key")
                        .and_then(Value::as_str)
                        .unwrap_or("D dorian");
                    let species = prompt_args
                        .get("species")
                        .and_then(Value::as_str)
                        .unwrap_or("fifth");
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "description": "Fux species counterpoint verification prompt",
                            "messages": [{
                                "role": "user",
                                "content": {
                                    "type": "text",
                                    "text": format!("Call `amadeus_verify_counterpoint` in {key} ({species} species) and explain every suspension, passing tone, and cadential clausula vera without hallucinating intervals.")
                                }
                            }]
                        }
                    })
                }
                "harmonic_reduction_audit" => {
                    let chords = prompt_args
                        .get("chords")
                        .and_then(Value::as_str)
                        .unwrap_or("Cmaj7 Am7 Dm7 G7 Cmaj7");
                    let key = prompt_args
                        .get("key")
                        .and_then(Value::as_str)
                        .unwrap_or("C major");
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "description": "GTTM/Schenkerian reduction + Spiral Array tension audit",
                            "messages": [{
                                "role": "user",
                                "content": {
                                    "type": "text",
                                    "text": format!("Call `amadeus_reduce_gttm_hierarchy` and `amadeus_analyze_spiral_and_tonnetz` on `{chords}` in {key}, then summarize the Urlinie, Bassbrechung, and peak tensile strain.")
                                }
                            }]
                        }
                    })
                }
                "microtonal_tuning_design" => {
                    let edo = prompt_args
                        .get("edo")
                        .and_then(Value::as_str)
                        .unwrap_or("31");
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "description": "Xenharmonic MOS/CPS + MIDI 2.0 export workflow",
                            "messages": [{
                                "role": "user",
                                "content": {
                                    "type": "text",
                                    "text": format!("Call `amadeus_xenharmonic_explore` for {edo}-EDO MOS and `amadeus_export_midi2_and_mts` to produce exact microtonal tables.")
                                }
                            }]
                        }
                    })
                }
                other => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32602, "message": format!("Unknown prompt: {other}") }
                }),
            }
        }
        other => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": format!("Method not found: {other}") }
        }),
    };

    Some(reply.to_string())
}

fn tool_verify_counterpoint(args: &Value) -> Result<Value, String> {
    let cantus_arr = args
        .get("cantus")
        .and_then(Value::as_array)
        .ok_or_else(|| "missing required `cantus` pitch array".to_string())?;
    let cantus: Vec<Pitch> = cantus_arr
        .iter()
        .map(|v| {
            let s = v.as_str().ok_or_else(|| "cantus elements must be strings".to_string())?;
            s.parse::<Pitch>().map_err(|e| e.to_string())
        })
        .collect::<Result<_, _>>()?;
    let key_str = args
        .get("key")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing required `key`".to_string())?;
    let key: Key = key_str.parse().map_err(|e: amadeus_core::TheoryError| e.to_string())?;
    let species_str = args
        .get("species")
        .and_then(Value::as_str)
        .unwrap_or("fifth");
    let species = match species_str.to_ascii_lowercase().as_str() {
        "first" | "1" => SpeciesKind::First,
        "second" | "2" => SpeciesKind::Second,
        "third" | "3" => SpeciesKind::Third,
        "fourth" | "4" => SpeciesKind::Fourth,
        _ => SpeciesKind::Fifth,
    };
    let pos_str = args
        .get("position")
        .and_then(Value::as_str)
        .unwrap_or("above");
    let position = if pos_str.eq_ignore_ascii_case("below") {
        CounterpointPosition::Below
    } else {
        CounterpointPosition::Above
    };

    let sol = solve_species_counterpoint(&cantus, &key, species, position)
        .map_err(|e| e.to_string())?;

    let mut evs = Vec::new();
    for (i, &cf) in cantus.iter().enumerate() {
        let bar_start = Rational::from_int((i as i64) * 4);
        evs.push(TimedEvent::new(
            bar_start,
            Rational::from_int(4),
            NoteEvent::new(cf, 84).with_voice(1),
        ));
    }
    for (i, step) in sol.steps.iter().enumerate() {
        let bar_start = Rational::from_int((i as i64) * 4);
        let n = step.counterpoint.len().max(1) as i64;
        let default_dur = Rational::new(4, n).unwrap_or(Rational::ONE);
        let mut cur = bar_start;
        for (j, cp_str) in step.counterpoint.iter().enumerate() {
            let dur = step
                .durations_beats
                .get(j)
                .map(|&d| Rational::new((d * 4.0).round().max(1.0) as i64, 4).unwrap())
                .unwrap_or(default_dur);
            if let Ok(cp) = cp_str.parse::<Pitch>() {
                evs.push(TimedEvent::new(cur, dur, NoteEvent::new(cp, 92).with_voice(0)));
            }
            cur = cur + dur;
        }
    }
    let musicxml = encode_musicxml(
        &Timeline::from_events(evs),
        &format!("Fux {species:?} Species ({key})"),
        Meter::COMMON,
        key.signature_fifths(),
    );

    Ok(json!({
        "species": format!("{:?}", sol.species),
        "position": format!("{:?}", sol.position),
        "key": sol.key,
        "parallel_5ths_8ves": sol.parallel_5ths_8ves,
        "contrary_count": sol.contrary_count,
        "rule_summary": sol.rule_summary,
        "cantus": cantus.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "steps": sol.steps,
        "musicxml": musicxml
    }))
}

fn tool_realize_figured_bass(args: &Value) -> Result<Value, String> {
    let spec = args
        .get("spec")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing required `spec`".to_string())?;
    let key_str = args
        .get("key")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing required `key`".to_string())?;
    let key: Key = key_str.parse().map_err(|e: amadeus_core::TheoryError| e.to_string())?;
    let events = parse_figured_bass_line(spec).map_err(|e| e.to_string())?;
    let real = realize_figured_bass(&events, &key).map_err(|e| e.to_string())?;
    let voicings: Vec<Vec<String>> = real
        .voicings
        .iter()
        .map(|v| v.pitches().iter().map(ToString::to_string).collect())
        .collect();
    Ok(json!({
        "key": key.to_string(),
        "voicings": voicings,
        "total_l1_semitones": real.total_l1_semitones,
        "parallel_fifths_octaves": real.parallel_fifths_octaves,
        "contrary_outer_count": real.contrary_outer_count
    }))
}

fn tool_spell_and_separate_midi(args: &Value) -> Result<Value, String> {
    let max_voices = args
        .get("max_voices")
        .and_then(Value::as_u64)
        .map(|v| v.clamp(1, 8) as usize);
    let window_beats = args
        .get("window_beats")
        .and_then(Value::as_i64)
        .unwrap_or(4)
        .clamp(1, 32);

    let mut raw_events: Vec<(f64, f64, u8)> = Vec::new();
    if let Some(arr) = args.get("notes").and_then(Value::as_array) {
        for (i, item) in arr.iter().enumerate() {
            let midi = item
                .get("midi")
                .and_then(Value::as_u64)
                .ok_or_else(|| "each note requires integer `midi`".to_string())?
                .min(127) as u8;
            let onset = item
                .get("onset")
                .and_then(Value::as_f64)
                .unwrap_or(i as f64);
            let duration = item
                .get("duration")
                .and_then(Value::as_f64)
                .unwrap_or(1.0)
                .max(0.05);
            raw_events.push((onset, duration, midi));
        }
    } else if let Some(arr) = args.get("midis").and_then(Value::as_array) {
        for (i, v) in arr.iter().enumerate() {
            let midi = v
                .as_u64()
                .ok_or_else(|| "midis elements must be integers".to_string())?
                .min(127) as u8;
            raw_events.push((i as f64, 1.0, midi));
        }
    } else {
        return Err("provide either `notes` or `midis`".to_string());
    }

    let ps_input: Vec<(u8, f64)> = raw_events.iter().map(|&(_, d, m)| (m, d)).collect();
    let spelled = spell_midi_notes(&ps_input, &Ps13Config::default()).map_err(|e| e.to_string())?;
    let tl_evs: Vec<TimedEvent<Pitch>> = raw_events
        .iter()
        .zip(spelled.iter())
        .map(|(&(on, dur, _), &p)| {
            let on_r = Rational::new((on * 24.0).round() as i64, 24).unwrap();
            let dur_r = Rational::new((dur * 24.0).round().max(1.0) as i64, 24).unwrap();
            TimedEvent::new(on_r, dur_r, p)
        })
        .collect();
    let tl = Timeline::from_events(tl_evs);
    let vosa = separate_voices_vosa(&tl, max_voices);
    let local_keys = track_local_keys(
        &tl,
        Rational::from_int(window_beats),
        KeyProfile::TemperleyKostkaPayne,
        0.15,
    );

    Ok(json!({
        "spelled_pitches": spelled.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "vosa": vosa,
        "local_keys": local_keys.into_iter().map(|r| json!({
            "start_beat": r.start_beat,
            "end_beat": r.end_beat,
            "key": r.key.to_string(),
            "correlation": r.correlation
        })).collect::<Vec<_>>()
    }))
}

fn tool_analyze_spiral_and_tonnetz(args: &Value) -> Result<Value, String> {
    let key_str = args
        .get("key")
        .and_then(Value::as_str)
        .unwrap_or("C major");
    let key: Key = key_str.parse().map_err(|e: amadeus_core::TheoryError| e.to_string())?;
    let chord_arr = args
        .get("chords")
        .and_then(Value::as_array)
        .ok_or_else(|| "missing required `chords` array".to_string())?;
    let chords: Vec<Chord> = chord_arr
        .iter()
        .map(|v| {
            let s = v.as_str().ok_or_else(|| "chord symbols must be strings".to_string())?;
            s.parse::<Chord>().map_err(|e| e.to_string())
        })
        .collect::<Result<_, _>>()?;
    let spiral = analyze_spiral_tension_chords(&chords, &key);

    let tonnetz = match (
        args.get("from_chord").and_then(Value::as_str),
        args.get("to_chord").and_then(Value::as_str),
    ) {
        (Some(from_s), Some(to_s)) => {
            let from_c: Chord = from_s.parse().map_err(|e: amadeus_core::TheoryError| e.to_string())?;
            let to_c: Chord = to_s.parse().map_err(|e: amadeus_core::TheoryError| e.to_string())?;
            neo_riemannian_shortest_path(&from_c, &to_c).map(|p| {
                json!({
                    "from": p.from_triad.to_string(),
                    "to": p.to_triad.to_string(),
                    "ops": p.ops,
                    "steps": p.distance,
                    "named_relation": p.named_compound
                })
            })
        }
        _ => None,
    };

    Ok(json!({
        "key": key.to_string(),
        "spiral_tension": spiral,
        "tonnetz_path": tonnetz
    }))
}

fn tool_reduce_gttm_hierarchy(args: &Value) -> Result<Value, String> {
    let key_str = args
        .get("key")
        .and_then(Value::as_str)
        .unwrap_or("C major");
    let key: Key = key_str.parse().map_err(|e: amadeus_core::TheoryError| e.to_string())?;
    let threshold = args
        .get("threshold")
        .and_then(Value::as_f64)
        .unwrap_or(0.40);

    let tokens: Vec<String> = if let Some(s) = args.get("input").and_then(Value::as_str) {
        s.split(|c: char| c.is_whitespace() || c == '|' || c == ',')
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(ToString::to_string)
            .collect()
    } else if let Some(arr) = args.get("input").and_then(Value::as_array) {
        arr.iter()
            .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty())
            .collect()
    } else {
        return Err("missing required `input` string or array".to_string());
    };
    if tokens.is_empty() {
        return Err("input cannot be empty".to_string());
    }

    let all_pitches: Result<Vec<Pitch>, _> = tokens.iter().map(|s| s.parse::<Pitch>()).collect();
    let report = if let Ok(pitches) = all_pitches {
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
                let c: Chord = s.parse().map_err(|e: amadeus_core::TheoryError| e.to_string())?;
                Ok((
                    Rational::from_int((i as i64) * 2),
                    Rational::from_int(2),
                    c,
                ))
            })
            .collect::<Result<_, String>>()?;
        analyze_gttm_chord_reduction(&chords, &key, Meter::COMMON)
    };
    let reduced = reduce_at_threshold(&report, threshold);
    Ok(json!({
        "report": report,
        "reduced": reduced
    }))
}

fn tool_xenharmonic_explore(args: &Value) -> Result<Value, String> {
    let mode = args
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("mos")
        .to_ascii_lowercase();
    let root_hz = args
        .get("root_hz")
        .and_then(Value::as_f64)
        .unwrap_or(261.6256);

    match mode.as_str() {
        "cps" => {
            let factors: Vec<u32> = args
                .get("factors")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(|v| v.as_u64().map(|x| x as u32)).collect())
                .unwrap_or_else(|| vec![1, 3, 5, 7]);
            let choose_k = args
                .get("choose_k")
                .and_then(Value::as_u64)
                .unwrap_or(2) as usize;
            let cps = generate_cps(&factors, choose_k).map_err(|e| e.to_string())?;
            let freqs = cps.freqs_hz(root_hz, true);
            Ok(json!({
                "mode": "cps",
                "name": cps.name,
                "factors": cps.factors,
                "choose_k": cps.choose_k,
                "pitches": cps.pitches,
                "edge_count": cps.edges.len(),
                "freqs_hz": freqs
            }))
        }
        "temperaments" => Ok(json!({
            "mode": "temperaments",
            "regular_temperaments": builtin_regular_temperaments()
        })),
        "edo_set" => {
            let edo = args.get("edo").and_then(Value::as_u64).unwrap_or(31) as u8;
            let steps: Vec<u8> = args
                .get("steps")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(|v| v.as_u64().map(|x| x as u8)).collect())
                .unwrap_or_else(|| vec![0, 5, 10, 13, 18, 23, 28]);
            let set = EdoSet::from_steps(edo, &steps).map_err(|e| e.to_string())?;
            Ok(json!({
                "mode": "edo_set",
                "edo": set.edo,
                "steps": set.steps(),
                "cardinality": set.cardinality(),
                "interval_vector": set.interval_vector(),
                "freqs_hz": set.freqs_hz(root_hz, true)
            }))
        }
        _ => {
            let edo = args.get("edo").and_then(Value::as_u64).unwrap_or(31) as u8;
            let generator = args.get("generator").and_then(Value::as_u64).unwrap_or(18) as u8;
            let size = args.get("size").and_then(Value::as_u64).unwrap_or(7) as u8;
            let mos = generate_mos(edo, generator, size).map_err(|e| e.to_string())?;
            Ok(json!({
                "mode": "mos",
                "edo": mos.edo,
                "generator_steps": mos.generator_steps,
                "size": mos.size,
                "is_mos": mos.is_mos,
                "signature": mos.signature,
                "ls_pattern": mos.ls_pattern,
                "steps": mos.edo_set.steps(),
                "cents": mos.cents,
                "freqs_hz": mos.edo_set.freqs_hz(root_hz, true),
                "modes": mos.modes
            }))
        }
    }
}

fn tool_analyze_pcset_and_row(args: &Value) -> Result<Value, String> {
    let pcset_val = if let Some(forte) = args.get("forte").and_then(Value::as_str) {
        Some(serde_json::to_value(PCSet::from_forte(forte).map_err(|e| e.to_string())?.describe()).unwrap_or(Value::Null))
    } else if let Some(pcs_arr) = args.get("pcs").and_then(Value::as_array) {
        let pcs: Vec<u8> = pcs_arr
            .iter()
            .filter_map(|v| v.as_u64().map(|x| (x % 12) as u8))
            .collect();
        Some(serde_json::to_value(PCSet::from_pcs(pcs).describe()).unwrap_or(Value::Null))
    } else {
        None
    };

    let row_val = if let Some(row_arr) = args.get("tone_row").and_then(Value::as_array) {
        if row_arr.len() != 12 {
            return Err("`tone_row` must have exactly 12 pitch classes".to_string());
        }
        let mut row = [0u8; 12];
        for (i, v) in row_arr.iter().enumerate() {
            row[i] = v
                .as_u64()
                .ok_or_else(|| "tone_row entries must be integers 0..11".to_string())?
                as u8;
        }
        let tr = ToneRow::new(row).map_err(|e| e.to_string())?;
        Some(json!({
            "matrix": tr.matrix().iter().map(|r| r.to_vec()).collect::<Vec<_>>(),
            "adjacent_intervals": tr.adjacent_intervals().to_vec(),
            "is_all_interval": tr.is_all_interval(),
            "combinatoriality": tr.hexachordal_combinatoriality()
        }))
    } else {
        None
    };

    if pcset_val.is_none() && row_val.is_none() {
        return Err("provide `pcs`, `forte`, and/or `tone_row`".to_string());
    }

    Ok(json!({
        "pcset": pcset_val,
        "tone_row": row_val
    }))
}

fn tool_convert_notation(args: &Value) -> Result<Value, String> {
    let content = args
        .get("content")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing required `content`".to_string())?;
    let from = args
        .get("from")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing required `from` format".to_string())?
        .to_ascii_lowercase();
    let to = args
        .get("to")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing required `to` format".to_string())?
        .to_ascii_lowercase();
    let unroll = args
        .get("unroll_repeats")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    if from == "romantext" {
        let rt = decode_romantext(content).map_err(|e| e.to_string())?;
        return Ok(json!({
            "from": "romantext",
            "to": to,
            "romantext": rt
        }));
    }

    let mut score: Score = match from.as_str() {
        "abc" => decode_abc(content).map_err(|e| e.to_string())?.score,
        "mei" => decode_mei(content).map_err(|e| e.to_string())?.score,
        "musicxml" | "xml" => decode_musicxml_score(content).map_err(|e| e.to_string())?,
        "kern" | "krn" => decode_kern_score(content).map_err(|e| e.to_string())?,
        other => return Err(format!("unsupported `from` format: {other}")),
    };

    let original_measures = score.parts.first().map(|p| p.measures.len()).unwrap_or(0);
    if unroll {
        score = score.unroll_repeats();
    }
    let output_measures = score.parts.first().map(|p| p.measures.len()).unwrap_or(0);

    let output = match to.as_str() {
        "abc" => encode_abc(&score),
        "mei" => encode_mei_score(&score),
        "musicxml" | "xml" => encode_musicxml_score(&score),
        "score_json" | "json" => serde_json::to_string_pretty(&score).map_err(|e| e.to_string())?,
        "romantext" => {
            let tl = score.to_timeline();
            let chord_evs: Vec<TimedEvent<Chord>> = tl
                .events()
                .iter()
                .map(|ev| {
                    TimedEvent::new(
                        ev.onset,
                        ev.duration,
                        Chord::new(ev.value.pitch.spc(), amadeus_core::ChordQuality::Major),
                    )
                })
                .collect();
            let rep = analyze_progression_full(&Timeline::from_events(chord_evs), None, None);
            encode_romantext(&rep, &score.title, Meter::COMMON)
        }
        other => return Err(format!("unsupported `to` format: {other}")),
    };

    Ok(json!({
        "from": from,
        "to": to,
        "unrolled": unroll,
        "original_measures": original_measures,
        "output_measures": output_measures,
        "output": output
    }))
}

fn tool_export_midi2_and_mts(args: &Value) -> Result<Value, String> {
    let chord_strs: Vec<String> = args
        .get("chords")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(ToString::to_string))
                .collect()
        })
        .unwrap_or_else(|| vec!["Dm7".to_string(), "G7".to_string(), "Cmaj7".to_string()]);
    let tuning_id = args
        .get("tuning")
        .and_then(Value::as_str)
        .unwrap_or("ji5");
    let tonic_str = args
        .get("tonic")
        .and_then(Value::as_str)
        .unwrap_or("C4");
    let bpm = args
        .get("bpm")
        .and_then(Value::as_f64)
        .unwrap_or(120.0)
        .clamp(30.0, 300.0);

    let tonic: Pitch = tonic_str
        .parse()
        .map_err(|e: amadeus_core::TheoryError| e.to_string())?;
    let chords: Vec<Chord> = chord_strs
        .iter()
        .map(|s| s.parse::<Chord>().map_err(|e| e.to_string()))
        .collect::<Result<_, _>>()?;

    let mut evs = Vec::new();
    for (ci, c) in chords.iter().enumerate() {
        let onset = Rational::from_int((ci as i64) * 2);
        for (vi, p) in c.default_voicing(3).into_iter().enumerate() {
            evs.push(TimedEvent::new(
                onset,
                Rational::from_int(2),
                NoteEvent::new(p, 92).with_voice(vi),
            ));
        }
    }
    let tl = Timeline::from_events(evs);
    let tuning: Box<dyn TuningSystem> = match tuning_id.trim().to_ascii_lowercase().as_str() {
        "ji5" | "5-limit" | "just" => Box::new(FiveLimitJI::from_tonic(tonic, 440.0)),
        "pythagorean" | "pyth" => Box::new(Pythagorean::default()),
        "meantone" => Box::new(QuarterCommaMeantone::default()),
        "werckmeister" | "werckmeister3" => Box::new(WellTemperament::werckmeister_iii(440.0)),
        "vallotti" => Box::new(WellTemperament::vallotti(440.0)),
        "kirnberger" | "kirnberger3" => Box::new(WellTemperament::kirnberger_iii(440.0)),
        "19edo" | "edo19" => Box::new(SpelledEdo::edo19(440.0)),
        "31edo" | "edo31" => Box::new(SpelledEdo::edo31(440.0)),
        _ => Box::new(EqualTemperament::default()),
    };

    let mts = MtsTuningTable::from_tuning(tuning_id, tuning.as_ref(), SpellingPreference::Sharp);
    let syx = mts.to_bulk_dump_sysex();
    let midi2 = encode_midi2_clip_bytes(
        &tl,
        tuning.as_ref(),
        &Midi2Options {
            bpm,
            ..Midi2Options::default()
        },
    )
    .map_err(|e| e.to_string())?;

    Ok(json!({
        "tuning": tuning_id,
        "tonic": tonic.to_string(),
        "bpm": bpm,
        "midi2_bytes_len": midi2.len(),
        "mts_bytes_len": syx.len(),
        "midi2_base64": base64_encode(&midi2),
        "mts_sysex_base64": base64_encode(&syx),
        "sample_freqs_hz": {
            "C4": mts.freqs_hz[60],
            "E4": mts.freqs_hz[64],
            "G4": mts.freqs_hz[67],
            "A4": mts.freqs_hz[69]
        }
    }))
}

fn tool_parse_roman_dialect(args: &Value) -> Result<Value, String> {
    let roman_str = args
        .get("roman")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing required `roman`".to_string())?;
    let key_str = args
        .get("key")
        .and_then(Value::as_str)
        .unwrap_or("C major");
    let dialect_str = args
        .get("dialect")
        .and_then(Value::as_str)
        .unwrap_or("classical");
    let dialect = if dialect_str.eq_ignore_ascii_case("jazz") {
        Dialect::Jazz
    } else {
        Dialect::Classical
    };
    let key: Key = key_str
        .parse()
        .map_err(|e: amadeus_core::TheoryError| e.to_string())?;
    let rn = RomanNumeral::parse_with_dialect(roman_str, dialect).map_err(|e| e.to_string())?;
    let chord = rn.realize(&key).map_err(|e| e.to_string())?;
    Ok(json!({
        "roman": roman_str,
        "key": key.to_string(),
        "dialect": format!("{dialect:?}"),
        "inversion": rn.inversion,
        "chord": chord.to_string(),
        "notes": chord.pitch_classes().iter().map(ToString::to_string).collect::<Vec<_>>(),
        "bass": chord.bass.map(|b| b.to_string())
    }))
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rpc(method: &str, params: Value) -> Value {
        let req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": method,
            "params": params
        });
        let raw = handle_mcp_jsonrpc(&req.to_string()).expect("request must produce reply");
        serde_json::from_str(&raw).expect("valid json reply")
    }

    #[test]
    fn mcp_lifecycle_resources_prompts_and_twelve_tools_list() {
        let init = rpc("initialize", json!({}));
        assert_eq!(init["result"]["protocolVersion"], MCP_PROTOCOL_VERSION);
        assert_eq!(init["result"]["serverInfo"]["name"], "amadeus-mcp");

        // Notification must emit no response
        assert!(handle_mcp_jsonrpc(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());

        let ping = rpc("ping", json!({}));
        assert!(ping["result"].is_object());

        let tools = rpc("tools/list", json!({}));
        let arr = tools["result"]["tools"].as_array().unwrap();
        assert_eq!(arr.len(), 12);
        assert_eq!(TOOL_NAMES.len(), 10 + audio_tools::AUDIO_TOOL_NAMES.len());
        for name in TOOL_NAMES {
            assert!(arr.iter().any(|t| t["name"] == name), "missing tool {name}");
        }

        let res_list = rpc("resources/list", json!({}));
        assert_eq!(res_list["result"]["resources"].as_array().unwrap().len(), 3);
        let res_read = rpc("resources/read", json!({ "uri": "amadeus://theory/mos-presets" }));
        assert!(res_read["result"]["contents"][0]["text"].as_str().unwrap().contains("31"));

        let prompts = rpc("prompts/list", json!({}));
        assert_eq!(prompts["result"]["prompts"].as_array().unwrap().len(), 3);
        let prompt_get = rpc("prompts/get", json!({ "name": "counterpoint_tutor", "arguments": { "key": "D dorian" } }));
        assert!(prompt_get["result"]["messages"][0]["content"]["text"].as_str().unwrap().contains("D dorian"));
    }

    #[test]
    fn all_twelve_amadeus_mcp_tools_execute_cleanly() {
        let cases: Vec<(&str, Value)> = vec![
            (
                "amadeus_verify_counterpoint",
                json!({
                    "cantus": ["D4","F4","E4","D4","G4","F4","A4","G4","F4","E4","D4"],
                    "key": "D dorian",
                    "species": "fifth",
                    "position": "above"
                }),
            ),
            (
                "amadeus_realize_figured_bass",
                json!({ "spec": "C3, B2:6, C3, F2:65, G2:7, C3", "key": "C major" }),
            ),
            (
                "amadeus_spell_and_separate_midi",
                json!({ "midis": [60, 64, 67, 72, 65, 69, 72] }),
            ),
            (
                "amadeus_analyze_spiral_and_tonnetz",
                json!({
                    "chords": ["Dm7", "G7", "Cmaj7"],
                    "key": "C major",
                    "from_chord": "C",
                    "to_chord": "Ab"
                }),
            ),
            (
                "amadeus_reduce_gttm_hierarchy",
                json!({ "input": "Cmaj7 Am7 Dm7 G7 Em7 A7 Dm7 G7 Cmaj7", "key": "C major", "threshold": 0.40 }),
            ),
            (
                "amadeus_xenharmonic_explore",
                json!({ "mode": "mos", "edo": 31, "generator": 18, "size": 7 }),
            ),
            (
                "amadeus_analyze_pcset_and_row",
                json!({ "pcs": [0, 1, 4, 8], "tone_row": [10, 5, 0, 11, 9, 6, 1, 3, 7, 8, 2, 4] }),
            ),
            (
                "amadeus_convert_notation",
                json!({
                    "content": "X:1\nT:Volta\nM:4/4\nL:1/4\nK:G\n|: G B d g | [1 f e d c :| [2 f a g2 |]",
                    "from": "abc",
                    "to": "mei",
                    "unroll_repeats": true
                }),
            ),
            (
                "amadeus_export_midi2_and_mts",
                json!({ "chords": ["Dm7", "G7", "Cmaj7"], "tuning": "ji5", "tonic": "C4" }),
            ),
            (
                "amadeus_parse_roman_dialect",
                json!({ "roman": "I6", "key": "C major", "dialect": "classical" }),
            ),
            (
                "amadeus_synthesize_diamond_pluck",
                json!({ "chords": ["Dm7", "G7"], "bpm": 240.0, "beats_per_chord": 1.0, "sample_rate": 22050 }),
            ),
        ];

        for (tool_name, args) in cases {
            let reply = rpc("tools/call", json!({ "name": tool_name, "arguments": args }));
            assert_eq!(
                reply["result"]["isError"],
                json!(false),
                "tool {tool_name} returned error: {reply}"
            );
            assert!(reply["result"]["structuredContent"].is_object());
        }
    }

    #[test]
    fn diamond_pluck_tool_round_trips_into_soundstage_analysis() {
        let synth = rpc(
            "tools/call",
            json!({ "name": "amadeus_synthesize_diamond_pluck", "arguments": {
                "chords": ["Am7", "Dm7"], "bpm": 240.0, "beats_per_chord": 1.0,
                "sample_rate": 22050, "coda_chime": false, "include_wav_base64": true
            }}),
        );
        assert_eq!(synth["result"]["isError"], json!(false), "{synth}");
        let sc = &synth["result"]["structuredContent"];
        assert_eq!(sc["sample_rate"], json!(22050));
        assert!(sc["peak"].as_f64().unwrap() <= 0.89 + 1e-6);
        assert!(sc["soundstage_clarity"]["mono_phase_correlation"].as_f64().unwrap() > 0.35);
        let b64 = sc["wav_base64"].as_str().unwrap().to_string();

        let analysis = rpc(
            "tools/call",
            json!({ "name": "amadeus_analyze_soundstage_clarity", "arguments": {
                "wav_base64": b64, "vocal_mask": [[0.1, 0.4]]
            }}),
        );
        assert_eq!(analysis["result"]["isError"], json!(false), "{analysis}");
        let r = &analysis["result"]["structuredContent"];
        assert_eq!(r["vocal_reference"], json!("TimeMask"));
        assert!(r["vocal_pocket_masking_db"].is_number());
        assert!(r["flags"].is_array());
    }

    #[test]
    fn audio_tools_reject_bad_arguments() {
        for (name, args) in [
            ("amadeus_synthesize_diamond_pluck", json!({ "chords": ["Xyz9"] })),
            ("amadeus_synthesize_diamond_pluck", json!({ "bpm": "fast" })),
            ("amadeus_synthesize_diamond_pluck", json!({ "sample_rate": 10 })),
            ("amadeus_synthesize_diamond_pluck", json!({ "fc_pillow_hz": 99999.0 })),
            ("amadeus_analyze_soundstage_clarity", json!({})),
            ("amadeus_analyze_soundstage_clarity", json!({ "wav_base64": "!!!" })),
            ("amadeus_analyze_soundstage_clarity", json!({ "wav_base64": "AAAA", "wav_path": "x.wav" })),
        ] {
            let reply = rpc("tools/call", json!({ "name": name, "arguments": args }));
            assert_eq!(reply["result"]["isError"], json!(true), "{name} accepted bad args: {reply}");
        }
    }
}
