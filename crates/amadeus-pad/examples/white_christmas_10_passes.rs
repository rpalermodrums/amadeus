use std::fs;
use std::path::PathBuf;

use amadeus_core::chords::{Chord, ChordQuality};
use amadeus_core::pitch::{Pitch, SpelledPitchClass, SpellingPreference};
use amadeus_core::rhythm::{Rational, TimedEvent, Timeline};
use amadeus_core::scales::Scale;
use amadeus_core::voicing::Voicing;
use amadeus_io::midi::{apply_swing_qn, encode_midi_bytes, MidiOptions, NoteEvent};
use serde::Serialize;

#[derive(Serialize)]
struct AlsNote {
    time: f64,
    duration: f64,
    midi: u8,
    velocity: u8,
}

#[derive(Serialize)]
struct AlsTrack {
    name: String,
    description: String,
    notes: Vec<AlsNote>,
}

#[derive(Serialize)]
struct PassesManifest {
    title: String,
    bpm: f64,
    bars: usize,
    total_beats: f64,
    tracks: Vec<AlsTrack>,
}

fn midi_pitch(midi: u8) -> Pitch {
    Pitch::from_midi(midi, SpellingPreference::Sharp).expect("valid midi")
}

fn rat(num: i64, den: i64) -> Rational {
    Rational::new(num, den).expect("valid rational")
}

fn push_note(
    events: &mut Vec<TimedEvent<NoteEvent>>,
    onset_num: i64,
    dur_num: i64,
    den: i64,
    midi: u8,
    vel: u8,
) {
    let p = midi_pitch(midi.clamp(24, 108));
    events.push(TimedEvent::new(
        rat(onset_num, den),
        rat(dur_num, den),
        NoteEvent::new(p, vel),
    ));
}

fn push_chord(
    events: &mut Vec<TimedEvent<NoteEvent>>,
    onset_num: i64,
    dur_num: i64,
    den: i64,
    midis: &[u8],
    vel: u8,
) {
    for &m in midis {
        push_note(events, onset_num, dur_num, den, m, vel);
    }
}

fn voicing_midis(chord: &Chord, oct: i16, kind: &str) -> Vec<u8> {
    let base = Voicing::from_chord(chord, oct).expect("valid chord voicing");
    let v = match kind {
        "drop2" => base.drop2().unwrap_or(base),
        "drop3" => base.drop3().unwrap_or(base),
        "drop24" => base.drop24().unwrap_or(base),
        "spread" => base.spread(),
        _ => base,
    };
    v.pitches()
        .iter()
        .map(|&p| (p.semitones() + 12).clamp(24, 108) as u8)
        .collect()
}

fn spc(chroma: u8) -> SpelledPitchClass {
    SpelledPitchClass::from_chroma(chroma % 12, SpellingPreference::Sharp)
}

/// 32-bar White Christmas form in G Major (4 beats/bar = 128 beats).
/// Returns `(bar_idx 0..32, chord_root_chroma, ChordQuality)`.
fn white_christmas_changes() -> Vec<(usize, u8, ChordQuality)> {
    // 32 bars: A1 (0..8), B1 (8..16), A2 (16..24), B2 (24..32)
    vec![
        (0, 7, ChordQuality::Major7),     // Gmaj7
        (1, 7, ChordQuality::Major6),     // G6
        (2, 9, ChordQuality::Minor7),     // Am7
        (3, 2, ChordQuality::Dominant7),  // D7
        (4, 9, ChordQuality::Minor7),     // Am7
        (5, 2, ChordQuality::Dominant7),  // D7
        (6, 7, ChordQuality::Major7),     // Gmaj7
        (7, 2, ChordQuality::Dominant7),  // D7
        (8, 7, ChordQuality::Major7),     // Gmaj7
        (9, 7, ChordQuality::Dominant7),  // G7
        (10, 0, ChordQuality::Major7),    // Cmaj7
        (11, 0, ChordQuality::Minor6),    // Cm6
        (12, 7, ChordQuality::Major7),    // Gmaj7
        (13, 4, ChordQuality::Minor7),    // Em7
        (14, 9, ChordQuality::Minor7),    // Am7
        (15, 2, ChordQuality::Dominant7), // D7
        (16, 7, ChordQuality::Major7),    // Gmaj7
        (17, 7, ChordQuality::Major6),    // G6
        (18, 9, ChordQuality::Minor7),    // Am7
        (19, 2, ChordQuality::Dominant7), // D7
        (20, 9, ChordQuality::Minor7),    // Am7
        (21, 2, ChordQuality::Dominant7), // D7
        (22, 7, ChordQuality::Major7),    // Gmaj7
        (23, 2, ChordQuality::Dominant7), // D7
        (24, 7, ChordQuality::Major7),    // Gmaj7
        (25, 7, ChordQuality::Dominant7), // G7
        (26, 0, ChordQuality::Major7),    // Cmaj7
        (27, 0, ChordQuality::Minor6),    // Cm6
        (28, 7, ChordQuality::Major7),    // Gmaj7
        (29, 4, ChordQuality::Minor7),    // Em7
        (30, 9, ChordQuality::Minor7),    // Am7
        (31, 7, ChordQuality::Major6),    // G6
    ]
}

/// Core melody anchor notes per bar (1..=4 beats) in G Major.
fn melody_skeleton(bar: usize) -> Vec<(i64, i64, u8)> {
    // (beat_offset_in_half_beats, dur_half_beats, midi)
    match bar % 16 {
        0 => vec![(0, 4, 71), (4, 2, 72), (6, 2, 71)], // B4, C5, B4
        1 => vec![(0, 2, 70), (2, 2, 71), (4, 2, 72), (6, 2, 73)], // A#4, B4, C5, C#5
        2 => vec![(0, 8, 74)],                         // D5
        3 => vec![(4, 2, 76), (6, 2, 78)],             // E5, F#5
        4 => vec![(0, 4, 79), (4, 2, 78), (6, 2, 76)], // G5, F#5, E5
        5 => vec![(0, 4, 74), (4, 2, 72), (6, 2, 71)], // D5, C5, B4
        6 => vec![(0, 8, 71)],                         // B4
        7 => vec![(4, 4, 69)],                         // A4 turnaround
        8 => vec![(0, 2, 67), (2, 2, 69), (4, 4, 71)], // G4, A4, B4
        9 => vec![(0, 2, 71), (2, 2, 71), (4, 2, 74), (6, 2, 72)], // B4, B4, D5, C5
        10 => vec![(0, 6, 72), (6, 2, 67)],            // C5, G4
        11 => vec![(0, 4, 69), (4, 4, 63)],            // A4, Eb4
        12 => vec![(0, 2, 67), (2, 2, 69), (4, 4, 71)], // G4, A4, B4
        13 => vec![(0, 2, 71), (2, 2, 74), (4, 2, 72), (6, 2, 71)], // B4, D5, C5, B4
        14 => vec![(0, 2, 69), (2, 2, 69), (4, 2, 71), (6, 2, 69)], // A4, A4, B4, A4
        _ => vec![(0, 8, 67)],                         // G4
    }
}

fn build_backing_track() -> Timeline<NoteEvent> {
    let mut events = Vec::new();
    for (bar, root, qual) in white_christmas_changes() {
        let chord = Chord::new(spc(root), qual);
        let midis = voicing_midis(&chord, 3, "drop2");
        let onset = (bar as i64) * 8;
        push_chord(&mut events, onset, 7, 2, &midis, 74);
        // Bass root on beat 1 & 5th on beat 3
        let bass = 36 + (root as i16).rem_euclid(12) as u8;
        push_note(&mut events, onset, 3, 2, bass, 84);
        push_note(&mut events, onset + 4, 3, 2, bass + 7, 76);
    }
    Timeline::from_events(events)
}

fn build_pass(pass_idx: usize) -> (String, String, Timeline<NoteEvent>) {
    let changes = white_christmas_changes();
    let g_bebop = Scale::from_name(spc(7), "bebop_major").unwrap();
    let mut events = Vec::new();

    match pass_idx {
        1 => {
            // Pass 1: Lyrical Melody + R-3-7 Shell Comp
            for (bar, root, qual) in &changes {
                let chord = Chord::new(spc(*root), *qual);
                let pcs = chord.pitch_classes();
                let shell: Vec<u8> = [0, 1, 3.min(pcs.len() - 1)]
                    .iter()
                    .map(|&i| (pcs[i].in_octave(3).semitones() + 12) as u8)
                    .collect();
                push_chord(&mut events, (*bar as i64) * 8, 6, 2, &shell, 68);
                for (off, dur, m) in melody_skeleton(*bar) {
                    push_note(&mut events, (*bar as i64) * 8 + off, dur, 2, m, 96);
                }
            }
            (
                "01 Lyrical + Shell".into(),
                "Faithful melody with R-3-7 shell comping".into(),
                Timeline::from_events(events),
            )
        }
        2 => {
            // Pass 2: Chord-Melody (Drop 2)
            for (bar, root, qual) in &changes {
                let chord = Chord::new(spc(*root), *qual);
                let drop2 = voicing_midis(&chord, 3, "drop2");
                for (off, dur, m) in melody_skeleton(*bar) {
                    let mut cm = drop2.clone();
                    cm.push(m);
                    push_chord(&mut events, (*bar as i64) * 8 + off, dur, 2, &cm, 88);
                }
            }
            (
                "02 Chord-Melody Drop 2".into(),
                "Melody harmonized on top of Drop 2 voicings".into(),
                Timeline::from_events(events),
            )
        }
        3 => {
            // Pass 3: Melodic Variations (Anticipations & Triplet Ornamentation)
            for (bar, _, _) in &changes {
                let skel = melody_skeleton(*bar);
                for (idx, (off, dur, m)) in skel.iter().enumerate() {
                    let base = (*bar as i64) * 8 + off;
                    if idx % 2 == 0 && *dur >= 4 {
                        // Triplet turn around the melody note
                        push_note(&mut events, base, 1, 2, m + 2, 86);
                        push_note(&mut events, base + 1, 1, 2, *m, 96);
                        push_note(&mut events, base + 2, 1, 2, m - 1, 84);
                        push_note(&mut events, base + 3, dur - 3, 2, *m, 94);
                    } else {
                        // Anticipated eighth
                        let ant = (base - 1).max(0);
                        push_note(&mut events, ant, *dur, 2, *m, 92);
                    }
                }
            }
            (
                "03 Melodic Variations".into(),
                "Syncopated anticipations and triplet turn ornaments".into(),
                Timeline::from_events(events),
            )
        }
        4 => {
            // Pass 4: Barry Harris 6th-Diminished Scale & Borrowing (G6 <-> F#dim7)
            let g6 = [55u8, 59, 62, 64]; // G3, B3, D4, E4
            let fsharp_dim = [54u8, 57, 60, 63]; // F#3, A3, C4, Eb4
            let scale_pcs = g_bebop.pitch_classes();
            for bar in 0..32 {
                let onset = (bar as i64) * 8;
                // Alternate G6 and F#dim7 blocks on beats 1 and 3
                let block1 = if bar % 2 == 0 { &g6 } else { &fsharp_dim };
                let block2 = if bar % 2 == 0 { &fsharp_dim } else { &g6 };
                push_chord(&mut events, onset, 3, 2, block1, 76);
                push_chord(&mut events, onset + 4, 3, 2, block2, 74);
                // 8-note 6th-diminished scalar line
                for step in 0..8 {
                    let deg = (bar * 2 + step) % scale_pcs.len();
                    let note = (scale_pcs[deg].in_octave(5).semitones() + 12) as u8;
                    push_note(&mut events, onset + step as i64, 1, 2, note, 92);
                }
            }
            (
                "04 Barry 6th-Dim".into(),
                "Barry Harris G6 <-> F#dim7 borrowing & 8-note scale".into(),
                Timeline::from_events(events),
            )
        }
        5 => {
            // Pass 5: Barry Harris Triadic & Pivoted Arpeggio Lines
            let scale_pcs = g_bebop.pitch_classes();
            for bar in 0..32 {
                let onset = (bar as i64) * 8;
                let root_deg = (bar * 2) % 7;
                // Triad built on scale degree (1, 3, 5) with octave pivot down on 4th note
                let n1 = (scale_pcs[root_deg % scale_pcs.len()]
                    .in_octave(4)
                    .semitones()
                    + 12) as u8;
                let n2 = (scale_pcs[(root_deg + 2) % scale_pcs.len()]
                    .in_octave(4)
                    .semitones()
                    + 12) as u8;
                let n3 = (scale_pcs[(root_deg + 4) % scale_pcs.len()]
                    .in_octave(4)
                    .semitones()
                    + 12) as u8;
                let n4 = (scale_pcs[(root_deg + 6) % scale_pcs.len()]
                    .in_octave(3)
                    .semitones()
                    + 12) as u8; // pivot!
                let phrase = [n1, n2, n3, n4, n1 + 12, n2 + 12, n3 + 12 - 1, n2 + 12];
                for (i, &m) in phrase.iter().enumerate() {
                    push_note(&mut events, onset + i as i64, 1, 2, m, 94);
                }
            }
            (
                "05 Barry Triadic Pivots".into(),
                "Barry Harris diatonic triads with octave pivots & half-step rules".into(),
                Timeline::from_events(events),
            )
        }
        6 => {
            // Pass 6: Bebop Enclosures & Chromatic Approaches
            for (bar, root, qual) in &changes {
                let onset = (*bar as i64) * 8;
                let chord = Chord::new(spc(*root), *qual);
                let guides = chord.guide_tones();
                let target = if !guides.is_empty() {
                    (guides[0].in_octave(4).semitones() + 12) as u8
                } else {
                    67
                };
                // Upper-lower chromatic enclosure into the 3rd, then arpeggio up
                let line = [
                    target + 2,
                    target + 1,
                    target - 1,
                    target,
                    target + 3,
                    target + 7,
                    target + 10,
                    target + 7,
                ];
                for (i, &m) in line.iter().enumerate() {
                    push_note(&mut events, onset + i as i64, 1, 2, m, 95);
                }
            }
            (
                "06 Bebop Enclosures".into(),
                "Chromatic enclosures targeting 3rds & 7ths on every change".into(),
                Timeline::from_events(events),
            )
        }
        7 => {
            // Pass 7: Reharmed Chordal (Tritone Subs & Backdoor bVII7)
            let reharm: &[(u8, ChordQuality)] = &[
                (7, ChordQuality::Major7),     // Gmaj7
                (10, ChordQuality::Dominant7), // Bb7 (bIII7)
                (9, ChordQuality::Minor7),     // Am7
                (8, ChordQuality::Dominant7),  // Ab7 (tritone sub for D7!)
                (7, ChordQuality::Major6),     // G6
                (5, ChordQuality::Dominant7),  // F7 (backdoor bVII7!)
                (0, ChordQuality::Major7),     // Cmaj7
                (5, ChordQuality::Dominant7),  // F7
            ];
            for bar in 0..32 {
                let (r, q) = reharm[bar % reharm.len()];
                let chord = Chord::new(spc(r), q);
                let d24 = voicing_midis(&chord, 3, "drop24");
                let onset = (bar as i64) * 8;
                push_chord(&mut events, onset, 4, 2, &d24, 84);
                push_chord(&mut events, onset + 4, 3, 2, &d24, 76);
            }
            (
                "07 Reharm Tritone+Backdoor".into(),
                "Tritone subs (Ab7) & backdoor bVII7 (F7) in Drop 2&4".into(),
                Timeline::from_events(events),
            )
        }
        8 => {
            // Pass 8: Coltrane / Major-Third Symmetric Cycle
            let coltrane: &[(u8, ChordQuality)] = &[
                (7, ChordQuality::Major7),     // Gmaj7
                (10, ChordQuality::Dominant7), // Bb7
                (3, ChordQuality::Major7),     // Ebmaj7
                (6, ChordQuality::Dominant7),  // F#7
                (11, ChordQuality::Major7),    // Bmaj7
                (2, ChordQuality::Dominant7),  // D7
                (7, ChordQuality::Major7),     // Gmaj7
                (2, ChordQuality::Dominant7),  // D7
            ];
            for bar in 0..32 {
                let (r, q) = coltrane[bar % coltrane.len()];
                let chord = Chord::new(spc(r), q);
                let drop3 = voicing_midis(&chord, 3, "drop3");
                let onset = (bar as i64) * 8;
                push_chord(&mut events, onset, 3, 2, &drop3, 78);
                // 1-2-3-5 Coltrane digital pattern
                let root_m = 60 + r;
                let pat = [root_m, root_m + 2, root_m + 4, root_m + 7];
                for (i, &m) in pat.iter().enumerate() {
                    push_note(&mut events, onset + 4 + i as i64, 1, 2, m, 96);
                }
            }
            (
                "08 Coltrane Cycle".into(),
                "Major-third cycle (G-Eb-B) with 1-2-3-5 digital patterns".into(),
                Timeline::from_events(events),
            )
        }
        9 => {
            // Pass 9: Quartal & Modal McCoy Tyner Voicings
            let g_pent = Scale::from_name(spc(7), "major_pentatonic").unwrap();
            let pcs = g_pent.pitch_classes();
            for bar in 0..32 {
                let onset = (bar as i64) * 8;
                let root_m = 43 + ((bar % 4) as u8) * 5;
                let quartal = [root_m, root_m + 5, root_m + 10, root_m + 15];
                push_chord(&mut events, onset, 6, 2, &quartal, 82);
                for i in 0..4 {
                    let p = (pcs[(bar + i) % pcs.len()].in_octave(5).semitones() + 12) as u8;
                    push_note(&mut events, onset + (i as i64) * 2, 2, 2, p, 94);
                }
            }
            (
                "09 Quartal McCoy".into(),
                "Stacked-4th quartal voicings + pentatonic solo lines".into(),
                Timeline::from_events(events),
            )
        }
        _ => {
            // Pass 10: Double-Time Bebop Climax + Spread Coda
            let scale_pcs = g_bebop.pitch_classes();
            for (bar, root, qual) in &changes {
                let onset_16th = (*bar as i64) * 16; // denominator 4 = 16th notes
                let chord = Chord::new(spc(*root), *qual);
                if *bar == 31 {
                    let spread = voicing_midis(&chord, 3, "spread");
                    for &m in &spread {
                        let p = midi_pitch(m);
                        events.push(TimedEvent::new(
                            rat(onset_16th, 4),
                            rat(16, 4),
                            NoteEvent::new(p, 90),
                        ));
                    }
                } else {
                    for s in 0..16 {
                        let deg = (*bar * 3 + s) % scale_pcs.len();
                        let oct = if s % 8 < 4 { 4 } else { 5 };
                        let m = (scale_pcs[deg].in_octave(oct).semitones() + 12) as u8;
                        let p = midi_pitch(m);
                        events.push(TimedEvent::new(
                            rat(onset_16th + s as i64, 4),
                            rat(1, 4),
                            NoteEvent::new(p, 96),
                        ));
                    }
                }
            }
            (
                "10 Double-Time + Spread".into(),
                "Double-time bebop 16ths resolving to Spread coda".into(),
                Timeline::from_events(events),
            )
        }
    }
}

fn timeline_to_als_notes(tl: &Timeline<NoteEvent>, swing_ratio: f64) -> Vec<AlsNote> {
    tl.events()
        .iter()
        .map(|ev| {
            let t = apply_swing_qn(ev.onset.to_f64(), swing_ratio);
            let d = ev.duration.to_f64().max(0.125);
            let m = (ev.value.pitch.semitones() + 12).clamp(0, 127) as u8;
            AlsNote {
                time: (t * 1000.0).round() / 1000.0,
                duration: (d * 1000.0).round() / 1000.0,
                midi: m,
                velocity: ev.value.velocity,
            }
        })
        .collect()
}

fn main() {
    let out_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../tools/amadeus-pad/practice_sessions/white_christmas")
        });
    let midi_dir = out_dir.join("midi");
    fs::create_dir_all(&midi_dir).expect("create midi dir");

    let bpm = 89.0;
    let swing = 0.667;
    let mut als_tracks = Vec::new();

    // 00 Backing
    let backing = build_backing_track();
    let backing_bytes = encode_midi_bytes(
        &backing,
        &MidiOptions {
            bpm,
            ppq: 480,
            swing_ratio: swing,
            track_name: "00 Backing - White Christmas (G)".into(),
        },
    )
    .expect("encode backing midi");
    fs::write(midi_dir.join("00_backing_changes.mid"), backing_bytes).expect("write backing midi");
    als_tracks.push(AlsTrack {
        name: "00 Backing (G Maj)".into(),
        description: "32-bar White Christmas G Major changes (Drop 2 + bass)".into(),
        notes: timeline_to_als_notes(&backing, swing),
    });

    // 01..10 Solo Passes
    for idx in 1..=10 {
        let (name, desc, tl) = build_pass(idx);
        let bytes = encode_midi_bytes(
            &tl,
            &MidiOptions {
                bpm,
                ppq: 480,
                swing_ratio: swing,
                track_name: name.clone(),
            },
        )
        .expect("encode solo midi");
        let filename = format!("{:02}_pass.mid", idx);
        fs::write(midi_dir.join(filename), bytes).expect("write solo midi");
        als_tracks.push(AlsTrack {
            name,
            description: desc,
            notes: timeline_to_als_notes(&tl, swing),
        });
    }

    let manifest = PassesManifest {
        title: "White Christmas - 10 Solo Passes (G Major)".into(),
        bpm,
        bars: 32,
        total_beats: 128.0,
        tracks: als_tracks,
    };
    let json = serde_json::to_string_pretty(&manifest).expect("serialize manifest");
    fs::write(out_dir.join("passes.json"), json).expect("write passes.json");
    println!(
        "Generated 11 MIDI files + passes.json in {}",
        out_dir.display()
    );
}
