//! `amadeus-score` — Hierarchical ScoreTree DOM (`Score -> Part -> Measure -> Voice -> ScoreItem`)
//! preserving notation-level metadata (ties, dynamics, articulations, clefs, barlines,
//! measure attributes, multi-part/multi-voice structure) with lossless bidirectional conversion
//! to and from `amadeus-core`'s flat `Timeline<ScoreNote>`.
//!
//! Pure Rust (`#![forbid(unsafe_code)]`), zero OS/FFI dependencies, WASM-safe.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, HashMap};

use amadeus_core::{Meter, Pitch, Rational, TimedEvent, Timeline};
use serde::{Deserialize, Serialize};

/// Tie state attached to a notated pitch inside a `Measure`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TieKind {
    Start,
    Continue,
    Stop,
}

/// Standard musical dynamic marking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Dynamic {
    Ppp,
    Pp,
    P,
    Mp,
    Mf,
    F,
    Ff,
    Fff,
    Sfz,
}

impl Dynamic {
    pub fn as_str(self) -> &'static str {
        match self {
            Dynamic::Ppp => "ppp",
            Dynamic::Pp => "pp",
            Dynamic::P => "p",
            Dynamic::Mp => "mp",
            Dynamic::Mf => "mf",
            Dynamic::F => "f",
            Dynamic::Ff => "ff",
            Dynamic::Fff => "fff",
            Dynamic::Sfz => "sfz",
        }
    }

    pub fn parse_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "ppp" => Some(Dynamic::Ppp),
            "pp" => Some(Dynamic::Pp),
            "p" => Some(Dynamic::P),
            "mp" => Some(Dynamic::Mp),
            "mf" => Some(Dynamic::Mf),
            "f" => Some(Dynamic::F),
            "ff" => Some(Dynamic::Ff),
            "fff" => Some(Dynamic::Fff),
            "sfz" | "sf" => Some(Dynamic::Sfz),
            _ => None,
        }
    }

    /// Suggested MIDI velocity for auditioning.
    pub const fn default_velocity(self) -> u8 {
        match self {
            Dynamic::Ppp => 24,
            Dynamic::Pp => 38,
            Dynamic::P => 54,
            Dynamic::Mp => 68,
            Dynamic::Mf => 84,
            Dynamic::F => 100,
            Dynamic::Ff => 114,
            Dynamic::Fff => 124,
            Dynamic::Sfz => 118,
        }
    }
}

/// Note-level articulation marking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Articulation {
    Staccato,
    Accent,
    Tenuto,
    Marcato,
    Fermata,
}

/// Staff clef.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Clef {
    #[default]
    Treble,
    Bass,
    Alto,
    Tenor,
}

impl Clef {
    /// MusicXML `(sign, line)` representation.
    pub const fn musicxml_sign_line(self) -> (&'static str, u8) {
        match self {
            Clef::Treble => ("G", 2),
            Clef::Bass => ("F", 4),
            Clef::Alto => ("C", 3),
            Clef::Tenor => ("C", 4),
        }
    }

    pub fn from_musicxml(sign: &str, line: u8) -> Self {
        match (sign.trim().to_ascii_uppercase().as_str(), line) {
            ("F", _) => Clef::Bass,
            ("C", 3) => Clef::Alto,
            ("C", 4) => Clef::Tenor,
            _ => Clef::Treble,
        }
    }
}

/// Measure-ending barline style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Barline {
    #[default]
    Regular,
    Double,
    Final,
    RepeatStart,
    RepeatEnd,
}

/// General rhythmic tuplet ratio (`actual` notes in the time of `normal`, e.g. `3:2`, `5:4`, `7:4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TupletSpec {
    pub actual: u8,
    pub normal: u8,
}

impl TupletSpec {
    pub const TRIPLET: Self = Self {
        actual: 3,
        normal: 2,
    };
    pub const QUINTUPLET: Self = Self {
        actual: 5,
        normal: 4,
    };
    pub const SEPTUPLET: Self = Self {
        actual: 7,
        normal: 4,
    };

    /// Multiplicative duration ratio (`normal / actual`, e.g. `2/3` for triplets).
    pub fn duration_factor(self) -> Rational {
        if self.actual == 0 || self.normal == 0 {
            return Rational::ONE;
        }
        Rational::new(self.normal as i64, self.actual as i64).unwrap_or(Rational::ONE)
    }
}

/// Phrase slur boundary attached to a note or chord.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SlurMark {
    Start,
    Stop,
}

/// Hairpin dynamic wedge marking inside a measure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Hairpin {
    CrescendoStart,
    DiminuendoStart,
    Stop,
}

/// Form navigation jump/anchor mark attached to a measure (`D.C.`, `D.S.`, `Segno`, `Coda`, `Fine`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NavigationMark {
    DaCapo,
    DalSegno,
    Segno,
    Coda,
    ToCoda,
    Fine,
}

/// Chord symbol anchored at an exact beat offset within a `Measure`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ChordSymbolItem {
    pub offset_qn: Rational,
    pub symbol: String,
}

/// Notation attributes introduced or changed at the start of a `Measure`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct MeasureAttributes {
    pub key_fifths: Option<i16>,
    pub meter: Option<Meter>,
    pub tempo_bpm: Option<f64>,
    pub divisions: Option<u32>,
    pub clef: Option<Clef>,
}

/// Flattened sounded note payload produced by `Score::to_timeline()` and accepted by `Score::from_timeline()`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ScoreNote {
    pub pitch: Pitch,
    pub velocity: u8,
    pub tie: Option<TieKind>,
    pub dynamic: Option<Dynamic>,
    pub articulations: Vec<Articulation>,
    pub part_id: String,
    pub voice_id: String,
}

impl ScoreNote {
    pub fn new(pitch: Pitch, velocity: u8) -> Self {
        Self {
            pitch,
            velocity,
            tie: None,
            dynamic: None,
            articulations: Vec::new(),
            part_id: "P1".to_string(),
            voice_id: "1".to_string(),
        }
    }

    pub fn with_part(mut self, part_id: impl Into<String>) -> Self {
        self.part_id = part_id.into();
        self
    }

    pub fn with_voice(mut self, voice_id: impl Into<String>) -> Self {
        self.voice_id = voice_id.into();
        self
    }

    pub fn with_dynamic(mut self, dynamic: Dynamic) -> Self {
        self.dynamic = Some(dynamic);
        self
    }

    pub fn with_articulation(mut self, art: Articulation) -> Self {
        self.articulations.push(art);
        self
    }
}

/// A single notated rhythmic item inside a `Voice`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum ScoreItem {
    Note {
        pitch: Pitch,
        duration: Rational,
        velocity: u8,
        tie: Option<TieKind>,
        dynamic: Option<Dynamic>,
        articulations: Vec<Articulation>,
        #[serde(default)]
        tuplet: Option<TupletSpec>,
        #[serde(default)]
        slur: Option<SlurMark>,
        #[serde(default)]
        lyric: Option<String>,
    },
    Chord {
        pitches: Vec<Pitch>,
        duration: Rational,
        velocity: u8,
        ties: Vec<Option<TieKind>>,
        dynamic: Option<Dynamic>,
        articulations: Vec<Articulation>,
        #[serde(default)]
        tuplet: Option<TupletSpec>,
        #[serde(default)]
        slur: Option<SlurMark>,
        #[serde(default)]
        lyric: Option<String>,
    },
    Rest {
        duration: Rational,
    },
}

impl ScoreItem {
    pub const fn duration(&self) -> Rational {
        match self {
            ScoreItem::Note { duration, .. }
            | ScoreItem::Chord { duration, .. }
            | ScoreItem::Rest { duration } => *duration,
        }
    }
}

/// An independent rhythmic voice inside a `Measure`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Voice {
    pub id: String,
    pub items: Vec<ScoreItem>,
}

/// A single notated measure belonging to a `Part`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Measure {
    pub number: u32,
    pub attributes: Option<MeasureAttributes>,
    pub voices: Vec<Voice>,
    pub barline: Barline,
    /// True if a forward repeat barline (`|:`) opens this measure.
    #[serde(default)]
    pub repeat_start: bool,
    /// Optional volta ending bracket number (`Some(1)` = 1st ending, `Some(2)` = 2nd ending).
    #[serde(default)]
    pub volta: Option<u8>,
    /// Form navigation marks (`Segno`, `Coda`, `ToCoda`, `DalSegno`, `DaCapo`, `Fine`).
    #[serde(default)]
    pub navigation: Vec<NavigationMark>,
    /// Chord symbols (`<harmony>` / `"Cmaj7"`) anchored inside this measure.
    #[serde(default)]
    pub chord_symbols: Vec<ChordSymbolItem>,
    /// Hairpin dynamic wedges (`crescendo`/`diminuendo`) in this measure.
    #[serde(default)]
    pub hairpins: Vec<Hairpin>,
}

/// An instrumental or vocal part consisting of ordered `Measure`s.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub id: String,
    pub name: String,
    pub instrument: Option<String>,
    pub measures: Vec<Measure>,
}

/// Top-level hierarchical ScoreTree DOM (`Score -> Part -> Measure -> Voice -> ScoreItem`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Score {
    pub title: String,
    pub composer: Option<String>,
    pub parts: Vec<Part>,
}

impl Score {
    /// Construct a hierarchical `Score` from a flat `Timeline<ScoreNote>`, splitting notes across
    /// barlines with exact `TieKind::Start`/`Continue`/`Stop` chains, grouping simultaneous
    /// same-voice notes into `ScoreItem::Chord`, and inserting exact `ScoreItem::Rest` gaps.
    pub fn from_timeline(
        title: impl Into<String>,
        tl: &Timeline<ScoreNote>,
        meter: Meter,
        key_fifths: i16,
        bpm: f64,
    ) -> Self {
        let raw_bar_qn = meter.bar_quarter_notes();
        let bar_qn = if raw_bar_qn <= Rational::ZERO {
            Rational::from_int(4)
        } else {
            raw_bar_qn
        };
        let total_qn = tl.total_duration().max(bar_qn);
        let num_bars = ((total_qn / bar_qn).to_f64().ceil() as usize).max(1);

        // Group events by part_id -> voice_id
        let mut by_part: BTreeMap<String, BTreeMap<String, Vec<&TimedEvent<ScoreNote>>>> =
            BTreeMap::new();
        for ev in tl.events() {
            let pid = if ev.value.part_id.is_empty() {
                "P1".to_string()
            } else {
                ev.value.part_id.clone()
            };
            let vid = if ev.value.voice_id.is_empty() {
                "1".to_string()
            } else {
                ev.value.voice_id.clone()
            };
            by_part.entry(pid).or_default().entry(vid).or_default().push(ev);
        }
        if by_part.is_empty() {
            by_part
                .entry("P1".to_string())
                .or_default()
                .insert("1".to_string(), Vec::new());
        }

        let mut parts = Vec::with_capacity(by_part.len());
        for (part_id, voices_map) in by_part {
            // Pick treble or bass clef from median sounding pitch
            let mut all_semis: Vec<i16> = voices_map
                .values()
                .flat_map(|v| v.iter().map(|e| e.value.pitch.semitones()))
                .collect();
            all_semis.sort_unstable();
            let clef = if let Some(&med) = all_semis.get(all_semis.len() / 2) {
                if med < Pitch::C4.semitones() {
                    Clef::Bass
                } else {
                    Clef::Treble
                }
            } else {
                Clef::Treble
            };

            // Pre-slice every voice's events across barlines with exact TieKind annotations
            #[derive(Clone)]
            struct SlicedNote {
                onset: Rational,
                duration: Rational,
                pitch: Pitch,
                velocity: u8,
                tie: Option<TieKind>,
                dynamic: Option<Dynamic>,
                articulations: Vec<Articulation>,
            }

            let mut per_bar_voice: Vec<BTreeMap<String, Vec<SlicedNote>>> =
                vec![BTreeMap::new(); num_bars];

            for (vid, evs) in &voices_map {
                for bar_map in &mut per_bar_voice {
                    bar_map.entry(vid.clone()).or_default();
                }
                for ev in evs {
                    let ev_start = ev.onset;
                    let ev_end = ev.end();
                    if ev_end <= ev_start {
                        continue;
                    }
                    let first_bar = ((ev_start / bar_qn).to_f64().floor() as isize).max(0) as usize;
                    let last_bar = (((ev_end - Rational::new(1, 1024).unwrap()) / bar_qn)
                        .to_f64()
                        .floor() as isize)
                        .max(first_bar as isize) as usize;
                    let last_clamped = last_bar.min(num_bars.saturating_sub(1));

                    for (bar, bar_map) in per_bar_voice
                        .iter_mut()
                        .enumerate()
                        .take(last_clamped + 1)
                        .skip(first_bar)
                    {
                        let b_start = Rational::from_int(bar as i64) * bar_qn;
                        let b_end = b_start + bar_qn;
                        let seg_start = ev_start.max(b_start);
                        let seg_end = ev_end.min(b_end);
                        if seg_end <= seg_start {
                            continue;
                        }
                        let spans_before = seg_start > ev_start;
                        let spans_after = seg_end < ev_end;
                        let tie = match (spans_before, spans_after) {
                            (false, true) => Some(TieKind::Start),
                            (true, true) => Some(TieKind::Continue),
                            (true, false) => Some(TieKind::Stop),
                            (false, false) => ev.value.tie,
                        };
                        bar_map.entry(vid.clone()).or_default().push(SlicedNote {
                            onset: seg_start,
                            duration: seg_end - seg_start,
                            pitch: ev.value.pitch,
                            velocity: ev.value.velocity,
                            tie,
                            dynamic: if !spans_before { ev.value.dynamic } else { None },
                            articulations: if !spans_before {
                                ev.value.articulations.clone()
                            } else {
                                Vec::new()
                            },
                        });
                    }
                }
            }

            let mut measures = Vec::with_capacity(num_bars);
            for (bar, voice_map) in per_bar_voice.into_iter().enumerate() {
                let b_start = Rational::from_int(bar as i64) * bar_qn;
                let b_end = b_start + bar_qn;
                let mut voices = Vec::new();

                for (vid, mut slices) in voice_map {
                    slices.sort_by_key(|s| (s.onset, s.pitch));
                    let mut items = Vec::new();
                    let mut cursor = b_start;
                    let mut idx = 0;

                    while idx < slices.len() {
                        let onset = slices[idx].onset;
                        if onset > cursor {
                            items.push(ScoreItem::Rest {
                                duration: onset - cursor,
                            });
                            cursor = onset;
                        }
                        // Group simultaneous notes with identical onset & duration into Chord
                        let dur = slices[idx].duration;
                        let mut end_idx = idx + 1;
                        while end_idx < slices.len()
                            && slices[end_idx].onset == onset
                            && slices[end_idx].duration == dur
                        {
                            end_idx += 1;
                        }
                        let group = &slices[idx..end_idx];
                        if group.len() == 1 {
                            let s = &group[0];
                            items.push(ScoreItem::Note {
                                pitch: s.pitch,
                                duration: s.duration,
                                velocity: s.velocity,
                                tie: s.tie,
                                dynamic: s.dynamic,
                                articulations: s.articulations.clone(),
                                tuplet: None,
                                slur: None,
                                lyric: None,
                            });
                        } else {
                            let dyn_val = group.iter().find_map(|s| s.dynamic);
                            let arts = group
                                .iter()
                                .find(|s| !s.articulations.is_empty())
                                .map(|s| s.articulations.clone())
                                .unwrap_or_default();
                            items.push(ScoreItem::Chord {
                                pitches: group.iter().map(|s| s.pitch).collect(),
                                duration: dur,
                                velocity: group[0].velocity,
                                ties: group.iter().map(|s| s.tie).collect(),
                                dynamic: dyn_val,
                                articulations: arts,
                                tuplet: None,
                                slur: None,
                                lyric: None,
                            });
                        }
                        cursor = (onset + dur).max(cursor);
                        idx = end_idx;
                    }
                    if cursor < b_end {
                        items.push(ScoreItem::Rest {
                            duration: b_end - cursor,
                        });
                    }
                    voices.push(Voice { id: vid, items });
                }

                let attributes = if bar == 0 {
                    Some(MeasureAttributes {
                        key_fifths: Some(key_fifths),
                        meter: Some(meter),
                        tempo_bpm: Some(bpm),
                        divisions: Some(24),
                        clef: Some(clef),
                    })
                } else {
                    None
                };
                let barline = if bar + 1 == num_bars {
                    Barline::Final
                } else {
                    Barline::Regular
                };
                measures.push(Measure {
                    number: (bar + 1) as u32,
                    attributes,
                    voices,
                    barline,
                    repeat_start: false,
                    volta: None,
                    navigation: Vec::new(),
                    chord_symbols: Vec::new(),
                    hairpins: Vec::new(),
                });
            }

            parts.push(Part {
                id: part_id.clone(),
                name: format!("Part {part_id}"),
                instrument: None,
                measures,
            });
        }

        Score {
            title: title.into(),
            composer: None,
            parts,
        }
    }

    /// Unroll all repeat barlines (`RepeatStart`/`RepeatEnd`), 1st/2nd+ `volta` endings,
    /// and form navigation jumps (`DaCapo`, `DalSegno`, `Segno`, `ToCoda`, `Coda`, `Fine`)
    /// into a linear performance-order `Score` with sequential measure numbers `1..=N`.
    pub fn unroll_repeats(&self) -> Self {
        let mut out_parts = Vec::with_capacity(self.parts.len());

        for part in &self.parts {
            let ms = &part.measures;
            if ms.is_empty() {
                out_parts.push(part.clone());
                continue;
            }

            let segno_idx = ms
                .iter()
                .position(|m| m.navigation.contains(&NavigationMark::Segno))
                .unwrap_or(0);
            let coda_idx = ms
                .iter()
                .position(|m| m.navigation.contains(&NavigationMark::Coda));

            let max_steps = ms.len().saturating_mul(8).saturating_add(16);
            let mut unrolled: Vec<Measure> = Vec::with_capacity(ms.len() * 2);
            let mut repeat_start_idx: usize = 0;
            let mut repeat_passes: HashMap<usize, u8> = HashMap::new();
            let mut did_dc_or_ds = false;
            let mut idx: usize = 0;

            while idx < ms.len() && unrolled.len() < max_steps {
                let m = &ms[idx];
                if m.repeat_start || m.barline == Barline::RepeatStart {
                    repeat_start_idx = idx;
                }

                // Current repeat section pass number (1-based)
                let pass = repeat_passes.get(&repeat_start_idx).copied().unwrap_or(1);

                // Volta skipping: if this measure belongs to a different ending than `pass`, skip it
                if let Some(v) = m.volta {
                    if v != pass {
                        idx += 1;
                        continue;
                    }
                }

                // Clone measure into unrolled performance sequence (clearing repeat/volta brackets)
                let mut cloned = m.clone();
                cloned.number = (unrolled.len() + 1) as u32;
                cloned.repeat_start = false;
                cloned.volta = None;
                cloned.navigation.clear();
                cloned.barline = Barline::Regular;
                if unrolled.is_empty() && cloned.attributes.is_none() {
                    cloned.attributes = ms[0].attributes.clone();
                }
                unrolled.push(cloned);

                // After D.C. / D.S., honor Fine and ToCoda jumps!
                if did_dc_or_ds {
                    if m.navigation.contains(&NavigationMark::Fine) {
                        break;
                    }
                    if m.navigation.contains(&NavigationMark::ToCoda) {
                        if let Some(ci) = coda_idx {
                            idx = ci;
                            continue;
                        }
                    }
                }

                // RepeatEnd: loop back once (pass 1 -> pass 2) unless already repeated
                if m.barline == Barline::RepeatEnd && pass < 2 {
                    repeat_passes.insert(repeat_start_idx, pass + 1);
                    idx = repeat_start_idx;
                    continue;
                }

                // DaCapo / DalSegno jump once
                if !did_dc_or_ds && m.navigation.contains(&NavigationMark::DaCapo) {
                    did_dc_or_ds = true;
                    repeat_start_idx = 0;
                    idx = 0;
                    continue;
                }
                if !did_dc_or_ds && m.navigation.contains(&NavigationMark::DalSegno) {
                    did_dc_or_ds = true;
                    repeat_start_idx = segno_idx;
                    idx = segno_idx;
                    continue;
                }

                idx += 1;
            }

            if let Some(last) = unrolled.last_mut() {
                last.barline = Barline::Final;
            }
            out_parts.push(Part {
                id: part.id.clone(),
                name: part.name.clone(),
                instrument: part.instrument.clone(),
                measures: unrolled,
            });
        }

        Score {
            title: self.title.clone(),
            composer: self.composer.clone(),
            parts: out_parts,
        }
    }

    /// Project this hierarchical `Score` into a sounded `Timeline<ScoreNote>`, resolving all
    /// `TieKind::Start -> Continue -> Stop` chains into unified note durations!
    pub fn to_timeline(&self) -> Timeline<ScoreNote> {
        let mut out: Vec<TimedEvent<ScoreNote>> = Vec::new();

        for part in &self.parts {
            let mut active_meter = Meter::COMMON;
            let mut measure_start = Rational::ZERO;
            // Open ties keyed by `(voice_id, exact Pitch)` -> `(onset, accumulated_dur, ScoreNote)`
            let mut open_ties: HashMap<(String, Pitch), (Rational, Rational, ScoreNote)> =
                HashMap::new();

            for meas in &part.measures {
                if let Some(ref attr) = meas.attributes {
                    if let Some(m) = attr.meter {
                        active_meter = m;
                    }
                }
                let mut max_voice_end = measure_start;

                for voice in &meas.voices {
                    let mut cursor = measure_start;
                    for item in &voice.items {
                        match item {
                            ScoreItem::Rest { duration } => {
                                cursor = cursor + *duration;
                            }
                            ScoreItem::Note {
                                pitch,
                                duration,
                                velocity,
                                tie,
                                dynamic,
                                articulations,
                                ..
                            } => {
                                handle_tied_note(
                                    &mut open_ties,
                                    &mut out,
                                    &part.id,
                                    &voice.id,
                                    cursor,
                                    *duration,
                                    *pitch,
                                    *velocity,
                                    *tie,
                                    *dynamic,
                                    articulations,
                                );
                                cursor = cursor + *duration;
                            }
                            ScoreItem::Chord {
                                pitches,
                                duration,
                                velocity,
                                ties,
                                dynamic,
                                articulations,
                                ..
                            } => {
                                for (idx, &pitch) in pitches.iter().enumerate() {
                                    let tie = ties.get(idx).copied().flatten();
                                    handle_tied_note(
                                        &mut open_ties,
                                        &mut out,
                                        &part.id,
                                        &voice.id,
                                        cursor,
                                        *duration,
                                        pitch,
                                        *velocity,
                                        tie,
                                        *dynamic,
                                        articulations,
                                    );
                                }
                                cursor = cursor + *duration;
                            }
                        }
                    }
                    if cursor > max_voice_end {
                        max_voice_end = cursor;
                    }
                }

                let bar_len = active_meter.bar_quarter_notes();
                measure_start = max_voice_end.max(measure_start + bar_len);
            }

            // Flush any unterminated ties cleanly
            for (_, (onset, dur, note)) in open_ties.drain() {
                out.push(TimedEvent::new(onset, dur, note));
            }
        }

        Timeline::from_events(out)
    }

    /// Return the first declared tempo BPM in the score (defaulting to `120.0`).
    pub fn initial_bpm(&self) -> f64 {
        for p in &self.parts {
            for m in &p.measures {
                if let Some(bpm) = m.attributes.as_ref().and_then(|a| a.tempo_bpm) {
                    return bpm;
                }
            }
        }
        120.0
    }

    /// Return the first declared meter in the score (defaulting to `4/4`).
    pub fn initial_meter(&self) -> Meter {
        for p in &self.parts {
            for m in &p.measures {
                if let Some(meter) = m.attributes.as_ref().and_then(|a| a.meter) {
                    return meter;
                }
            }
        }
        Meter::COMMON
    }

    /// Return the first declared key signature fifths in the score (defaulting to `0`).
    pub fn initial_key_fifths(&self) -> i16 {
        for p in &self.parts {
            for m in &p.measures {
                if let Some(kf) = m.attributes.as_ref().and_then(|a| a.key_fifths) {
                    return kf;
                }
            }
        }
        0
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_tied_note(
    open_ties: &mut HashMap<(String, Pitch), (Rational, Rational, ScoreNote)>,
    out: &mut Vec<TimedEvent<ScoreNote>>,
    part_id: &str,
    voice_id: &str,
    onset: Rational,
    duration: Rational,
    pitch: Pitch,
    velocity: u8,
    tie: Option<TieKind>,
    dynamic: Option<Dynamic>,
    articulations: &[Articulation],
) {
    let key = (voice_id.to_string(), pitch);
    match tie {
        Some(TieKind::Start) => {
            if let Some((prev_on, prev_dur, prev_note)) = open_ties.remove(&key) {
                out.push(TimedEvent::new(prev_on, prev_dur, prev_note));
            }
            let note = ScoreNote {
                pitch,
                velocity,
                tie: None,
                dynamic,
                articulations: articulations.to_vec(),
                part_id: part_id.to_string(),
                voice_id: voice_id.to_string(),
            };
            open_ties.insert(key, (onset, duration, note));
        }
        Some(TieKind::Continue) => {
            if let Some((_, acc_dur, _)) = open_ties.get_mut(&key) {
                *acc_dur = *acc_dur + duration;
            } else {
                let note = ScoreNote {
                    pitch,
                    velocity,
                    tie: None,
                    dynamic,
                    articulations: articulations.to_vec(),
                    part_id: part_id.to_string(),
                    voice_id: voice_id.to_string(),
                };
                open_ties.insert(key, (onset, duration, note));
            }
        }
        Some(TieKind::Stop) => {
            if let Some((orig_on, acc_dur, note)) = open_ties.remove(&key) {
                out.push(TimedEvent::new(orig_on, acc_dur + duration, note));
            } else {
                out.push(TimedEvent::new(
                    onset,
                    duration,
                    ScoreNote {
                        pitch,
                        velocity,
                        tie: None,
                        dynamic,
                        articulations: articulations.to_vec(),
                        part_id: part_id.to_string(),
                        voice_id: voice_id.to_string(),
                    },
                ));
            }
        }
        None => {
            if let Some((prev_on, prev_dur, prev_note)) = open_ties.remove(&key) {
                out.push(TimedEvent::new(prev_on, prev_dur, prev_note));
            }
            out.push(TimedEvent::new(
                onset,
                duration,
                ScoreNote {
                    pitch,
                    velocity,
                    tie: None,
                    dynamic,
                    articulations: articulations.to_vec(),
                    part_id: part_id.to_string(),
                    voice_id: voice_id.to_string(),
                },
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lossless_timeline_to_score_and_tie_resolution_roundtrip() {
        // Cross-barline tied whole note (starts at beat 2, duration 4 => splits across m1 b3-4 + m2 b1-2!)
        // plus simultaneous 2-note chord with dynamic & articulation, and a second voice!
        let c4: Pitch = "C4".parse().unwrap();
        let e4: Pitch = "E4".parse().unwrap();
        let fs4: Pitch = "F#4".parse().unwrap();
        let g3: Pitch = "G3".parse().unwrap();

        let tl = Timeline::from_events(vec![
            TimedEvent::new(
                Rational::ZERO,
                Rational::from_int(2),
                ScoreNote::new(c4, 92)
                    .with_part("P1")
                    .with_voice("1")
                    .with_dynamic(Dynamic::Mf)
                    .with_articulation(Articulation::Accent),
            ),
            TimedEvent::new(
                Rational::ZERO,
                Rational::from_int(2),
                ScoreNote::new(e4, 92).with_part("P1").with_voice("1"),
            ),
            // Note crossing bar 1 -> bar 2 -> bar 3 (6 beats starting at beat 2!)
            TimedEvent::new(
                Rational::from_int(2),
                Rational::from_int(6),
                ScoreNote::new(fs4, 88).with_part("P1").with_voice("1"),
            ),
            // Second independent voice in the same part
            TimedEvent::new(
                Rational::ZERO,
                Rational::from_int(4),
                ScoreNote::new(g3, 80).with_part("P1").with_voice("2"),
            ),
        ]);

        let score = Score::from_timeline("Tie Study", &tl, Meter::COMMON, 1, 108.0);
        assert_eq!(score.parts.len(), 1);
        assert_eq!(score.parts[0].measures.len(), 2);
        assert_eq!(score.parts[0].measures[1].barline, Barline::Final);

        // Verify Measure 1 Voice 1 has Chord(C4,E4) + tied Note(F#4, Start)
        let v1_m1 = &score.parts[0].measures[0].voices[0];
        assert!(matches!(v1_m1.items[0], ScoreItem::Chord { .. }));
        assert!(matches!(
            v1_m1.items[1],
            ScoreItem::Note {
                tie: Some(TieKind::Start),
                ..
            }
        ));
        // Verify Measure 2 Voice 1 has tied Note(F#4, Stop) of 4 beats!
        let v1_m2 = &score.parts[0].measures[1].voices[0];
        assert!(matches!(
            v1_m2.items[0],
            ScoreItem::Note {
                tie: Some(TieKind::Stop),
                ..
            }
        ));

        // Round-trip back to Timeline and assert EXACT equality of sounded onset, duration, pitch, dynamics!
        let roundtrip = score.to_timeline();
        assert_eq!(roundtrip.len(), 4);
        let rt_fs4 = roundtrip
            .events()
            .iter()
            .find(|e| e.value.pitch == fs4)
            .expect("F#4 must survive roundtrip");
        assert_eq!(rt_fs4.onset, Rational::from_int(2));
        assert_eq!(rt_fs4.duration, Rational::from_int(6));
        assert_eq!(rt_fs4.value.tie, None);

        let rt_c4 = roundtrip
            .events()
            .iter()
            .find(|e| e.value.pitch == c4)
            .unwrap();
        assert_eq!(rt_c4.value.dynamic, Some(Dynamic::Mf));
        assert_eq!(rt_c4.value.articulations, vec![Articulation::Accent]);
    }

    #[test]
    fn score_three_bar_continue_tie_resolves_cleanly() {
        let a4: Pitch = "A4".parse().unwrap();
        let tl = Timeline::from_events(vec![TimedEvent::new(
            Rational::from_int(2),
            Rational::from_int(8), // m1 b3-4 (Start) + m2 b1-4 (Continue) + m3 b1-2 (Stop)
            ScoreNote::new(a4, 90),
        )]);
        let score = Score::from_timeline("3-Bar Tie", &tl, Meter::COMMON, 0, 120.0);
        assert_eq!(score.parts[0].measures.len(), 3);
        assert!(matches!(
            score.parts[0].measures[1].voices[0].items[0],
            ScoreItem::Note {
                tie: Some(TieKind::Continue),
                ..
            }
        ));
        let rt = score.to_timeline();
        assert_eq!(rt.len(), 1);
        assert_eq!(rt.events()[0].onset, Rational::from_int(2));
        assert_eq!(rt.events()[0].duration, Rational::from_int(8));
    }
}
