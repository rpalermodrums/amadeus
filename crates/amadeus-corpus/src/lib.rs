#![forbid(unsafe_code)]
//! `amadeus-corpus` — Four-Century Multi-Era Empirical Musicology Corpus Harness.
//!
//! Ships a deterministic **32-Work Four-Century Clean-Room / Public-Domain Corpus** (`8` works ×
//! `4` historical eras) plus directory and text batch ingestion for Humdrum `**kern`, RomanText
//! (`.rntxt`), ABC 2.1 (`.abc`), MEI 5.0 (`.mei`), and MusicXML 4.0 (`.musicxml`/`.xml`).
//!
//! For every work and era aggregate, computes:
//! - Modulation count (`analyze_progression_full`)
//! - Mean Neo-Riemannian PLR Tonnetz step cost (`neo_riemannian_shortest_path`)
//! - Chew 3D Spiral Array (`mean_tensile_strain`, `mean_cloud_diameter`, `mean_cloud_momentum`)
//! - GTTM 50%-Middleground structural reduction ratio & Schenkerian *Urlinie* (`analyze_gttm_chord_reduction`)

use std::path::Path;

use amadeus_core::{
    analyze_gttm_chord_reduction, analyze_notes_full, analyze_spiral_tension_chords,
    neo_riemannian_shortest_path, reduce_at_threshold, track_local_keys, Chord, ChordQuality, Key,
    KeyProfile, Meter, Pitch, Rational, TimedEvent, Timeline,
};
use amadeus_io::{decode_abc, decode_kern, decode_mei, decode_musicxml, decode_romantext};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors raised during external file or directory corpus ingestion.
#[derive(Debug, Error)]
pub enum CorpusError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("notation parse error: {0}")]
    Parse(String),
}

/// The four historical eras covered by the 32-work empirical corpus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CorpusEra {
    RenaissanceBaroque,
    ClassicalRomantic,
    SwingBebop,
    PostBopModal,
}

impl CorpusEra {
    /// Human-readable display title for tables and monographs.
    pub const fn label(self) -> &'static str {
        match self {
            Self::RenaissanceBaroque => "I. Renaissance & High Baroque (1550-1750)",
            Self::ClassicalRomantic => "II. Classical & High Romantic (1750-1900)",
            Self::SwingBebop => "III. Golden-Age Swing & Bebop (1930-1955)",
            Self::PostBopModal => "IV. Hard-Bop, Post-Bop & Modal Modernism (1955-1975)",
        }
    }

    /// Short slug identifier for CLI and JSON filtering.
    pub const fn slug(self) -> &'static str {
        match self {
            Self::RenaissanceBaroque => "renaissance-baroque",
            Self::ClassicalRomantic => "classical-romantic",
            Self::SwingBebop => "swing-bebop",
            Self::PostBopModal => "postbop-modal",
        }
    }

    /// All four historical eras in chronological order.
    pub const ALL: [Self; 4] = [
        Self::RenaissanceBaroque,
        Self::ClassicalRomantic,
        Self::SwingBebop,
        Self::PostBopModal,
    ];
}

/// One clean-room / public-domain harmonic progression entry in the built-in 32-work corpus.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorpusWork {
    pub id: String,
    pub title: String,
    pub style: String,
    pub era: CorpusEra,
    pub year: u16,
    pub key: String,
    pub chords: Vec<String>,
}

/// Empirical multi-theory analysis metrics computed for a single work.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkMetrics {
    pub id: String,
    pub title: String,
    pub style: String,
    pub era: CorpusEra,
    pub era_label: String,
    pub year: u16,
    pub key: String,
    pub chord_count: usize,
    pub modulation_count: usize,
    pub mean_plr_cost: f64,
    pub mean_tensile_strain: f64,
    pub mean_cloud_diameter: f64,
    pub mean_cloud_momentum: f64,
    pub gttm_50_retained: usize,
    pub gttm_50_reduction_ratio: f64,
    pub urlinie_degrees: Vec<u8>,
}

/// Aggregate empirical metrics averaged across all works in one historical era.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EraSummary {
    pub era: CorpusEra,
    pub era_label: String,
    pub work_count: usize,
    pub mean_modulations: f64,
    pub mean_plr_cost: f64,
    pub mean_tensile_strain: f64,
    pub mean_cloud_diameter: f64,
    pub mean_cloud_momentum: f64,
    pub mean_gttm_50_ratio: f64,
}

/// Full empirical corpus report covering all analyzed works and per-era summaries.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorpusReport {
    pub total_works: usize,
    pub era_summaries: Vec<EraSummary>,
    pub works: Vec<WorkMetrics>,
}

/// Return the built-in **32-Work Four-Century Clean-Room / Public-Domain Corpus** (`8` × `4` eras).
pub fn builtin_four_century_corpus() -> Vec<CorpusWork> {
    fn w(
        id: &str,
        title: &str,
        style: &str,
        era: CorpusEra,
        year: u16,
        key: &str,
        chords: &[&str],
    ) -> CorpusWork {
        CorpusWork {
            id: id.to_string(),
            title: title.to_string(),
            style: style.to_string(),
            era,
            year,
            key: key.to_string(),
            chords: chords.iter().map(|s| (*s).to_string()).collect(),
        }
    }

    vec![
        // ---------------------------------------------------------------------
        // I. Renaissance & High Baroque (1550–1750) — 8 works
        // ---------------------------------------------------------------------
        w(
            "rb-01",
            "Palestrina Modal Cadence",
            "High Renaissance Polyphony",
            CorpusEra::RenaissanceBaroque,
            1567,
            "D minor",
            &["Dm", "C", "F", "Gm", "Dm", "A", "Dm", "C", "F", "A", "Dm"],
        ),
        w(
            "rb-02",
            "Monteverdi Lamento Tetrachord",
            "Early Baroque Ostinato",
            CorpusEra::RenaissanceBaroque,
            1638,
            "A minor",
            &["Am", "G", "F", "E7", "Am", "G", "Dm", "E7", "Am"],
        ),
        w(
            "rb-03",
            "Corelli Folia Sequence",
            "Baroque Trio Sonata",
            CorpusEra::RenaissanceBaroque,
            1700,
            "D minor",
            &["Dm", "A7", "Dm", "C", "F", "C", "Dm", "A7", "Dm"],
        ),
        w(
            "rb-04",
            "Pachelbel Canon Ground",
            "Baroque Ground Bass",
            CorpusEra::RenaissanceBaroque,
            1680,
            "D major",
            &["D", "A", "Bm", "F#m", "G", "D", "G", "A", "D"],
        ),
        w(
            "rb-05",
            "Vivaldi Minor Concerto Circle",
            "Italian Baroque Concerto",
            CorpusEra::RenaissanceBaroque,
            1711,
            "A minor",
            &["Am", "Dm", "G", "C", "F", "Bdim", "E7", "Am", "Dm", "E7", "Am"],
        ),
        w(
            "rb-06",
            "Bach Chorale Cadential Study",
            "High Baroque SATB Chorale",
            CorpusEra::RenaissanceBaroque,
            1725,
            "C major",
            &["C", "Am", "Dm", "G7", "C", "F", "D7", "G", "Em", "F", "G7", "C"],
        ),
        w(
            "rb-07",
            "Bach C-Minor Lament Prelude",
            "Well-Tempered Clavier Study",
            CorpusEra::RenaissanceBaroque,
            1722,
            "C minor",
            &["Cm", "Fm", "G7", "Cm", "Ab", "Fm", "Ddim", "G7", "Cm", "G7", "Cm"],
        ),
        w(
            "rb-08",
            "Handel Keyboard Passacaglia",
            "Late Baroque Variations",
            CorpusEra::RenaissanceBaroque,
            1720,
            "G minor",
            &["Gm", "Cm", "F", "Bb", "Eb", "Adim", "D7", "Gm", "Cm", "D7", "Gm"],
        ),
        // ---------------------------------------------------------------------
        // II. Classical & High Romantic (1750–1900) — 8 works
        // ---------------------------------------------------------------------
        w(
            "cr-01",
            "Haydn Sonata Exposition",
            "High Classical Sonata",
            CorpusEra::ClassicalRomantic,
            1780,
            "G major",
            &["G", "D7", "G", "C", "A7", "D", "G", "A7", "D", "D7", "G"],
        ),
        w(
            "cr-02",
            "Mozart Galant Period",
            "Classical Keyboard Period",
            CorpusEra::ClassicalRomantic,
            1784,
            "C major",
            &["C", "G7", "C", "F", "C", "G7", "Am", "D7", "G", "F", "G7", "C"],
        ),
        w(
            "cr-03",
            "Beethoven Heroic Modulation",
            "Middle-Period Symphonic",
            CorpusEra::ClassicalRomantic,
            1804,
            "Eb major",
            &["Eb", "Bb7", "Eb", "C7", "Fm", "Db", "Bb7", "Eb", "Ab", "Bb7", "Eb"],
        ),
        w(
            "cr-04",
            "Schubert Hexatonic Mediant Shift",
            "Early Romantic Lieder",
            CorpusEra::ClassicalRomantic,
            1827,
            "C major",
            &["C", "Ab", "Fm", "G7", "C", "E", "Am", "F", "Ab", "G7", "C"],
        ),
        w(
            "cr-05",
            "Chopin Chromatic Prelude",
            "High Romantic Piano",
            CorpusEra::ClassicalRomantic,
            1839,
            "E minor",
            &["Em", "B7", "Em", "Am", "D7", "G", "C", "F#dim", "B7", "Em"],
        ),
        w(
            "cr-06",
            "Schumann Romantic Sequence",
            "Romantic Character Piece",
            CorpusEra::ClassicalRomantic,
            1838,
            "F major",
            &["F", "Dm", "Gm7", "C7", "A7", "Dm", "Bb", "Gm7", "C7", "F"],
        ),
        w(
            "cr-07",
            "Brahms Third-Relation Ballade",
            "Late Romantic Chamber",
            CorpusEra::ClassicalRomantic,
            1878,
            "D major",
            &["D", "Bm", "F#m", "D7", "G", "Bb", "Gm", "A7", "D", "F#m", "A7", "D"],
        ),
        w(
            "cr-08",
            "Liszt Chromatic Mediants",
            "Late Romantic Chromaticism",
            CorpusEra::ClassicalRomantic,
            1860,
            "A minor",
            &["Am", "F", "Db", "E7", "Am", "C#m", "E", "G#dim", "A", "E7", "Am"],
        ),
        // ---------------------------------------------------------------------
        // III. Golden-Age Swing & Bebop (1930–1955) — 8 works
        // ---------------------------------------------------------------------
        w(
            "sb-01",
            "Rhythm Changes A-Section",
            "Swing / Bebop Contrafact",
            CorpusEra::SwingBebop,
            1930,
            "Bb major",
            &["Bbmaj7", "G7", "Cm7", "F7", "Dm7", "G7", "Cm7", "F7", "Fm7", "Bb7", "Ebmaj7", "Edim7", "Bbmaj7", "F7", "Bbmaj7"],
        ),
        w(
            "sb-02",
            "Autumn Minor-Major Cycle",
            "Standard Fourths Cycle",
            CorpusEra::SwingBebop,
            1945,
            "G minor",
            &["Cm7", "F7", "Bbmaj7", "Ebmaj7", "Am7b5", "D7", "Gm7", "Cm7", "F7", "Bbmaj7", "Am7b5", "D7", "Gm6"],
        ),
        w(
            "sb-03",
            "Five-Key Standard Cycle",
            "Golden-Age Broadway Jazz",
            CorpusEra::SwingBebop,
            1939,
            "Ab major",
            &["Fm7", "Bbm7", "Eb7", "Abmaj7", "Dbmaj7", "G7", "Cmaj7", "Cm7", "Fm7", "Bb7", "Ebmaj7", "Abmaj7", "D7", "Gmaj7"],
        ),
        w(
            "sb-04",
            "Cherokee Bridge Cycle",
            "High-Tempo Bebop Bridge",
            CorpusEra::SwingBebop,
            1938,
            "Bb major",
            &["C#m7", "F#7", "Bmaj7", "Bm7", "E7", "Amaj7", "Am7", "D7", "Gmaj7", "Gm7", "C7", "Cm7", "F7", "Bbmaj7"],
        ),
        w(
            "sb-05",
            "Bebop Bird Changes",
            "Classic Bebop",
            CorpusEra::SwingBebop,
            1946,
            "F major",
            &["Fmaj7", "Em7b5", "A7", "Dm7", "G7", "Cm7", "F7", "Bb7", "Am7", "D7", "G7", "Gm7", "C7", "Fmaj7"],
        ),
        w(
            "sb-06",
            "Bird Blues Descent",
            "Bebop 12-Bar Blues",
            CorpusEra::SwingBebop,
            1951,
            "F major",
            &["Fmaj7", "Em7b5", "A7", "Dm7", "G7", "Cm7", "F7", "Bb7", "Bbm7", "Eb7", "Am7", "D7", "Abm7", "Db7", "Gm7", "C7"],
        ),
        w(
            "sb-07",
            "Dim-to-ii-V Descent",
            "Jazz Ballad Standard",
            CorpusEra::SwingBebop,
            1944,
            "Bb major",
            &["Em7b5", "A7", "Cm7", "F7", "Fm7", "Bb7", "Ebmaj7", "Ab7", "Bbmaj7", "Em7b5", "A7", "Dm7", "Cm7", "F7", "Bbmaj7"],
        ),
        w(
            "sb-08",
            "Ballad Half-Step Bridge",
            "Swing Ballad Modulation",
            CorpusEra::SwingBebop,
            1930,
            "Db major",
            &["Ebm7", "Bb7", "Ebm7", "Ab7", "Dbmaj7", "Dmaj7", "Em7", "A7", "Dmaj7", "Dm7", "G7", "Cmaj7", "Cm7", "F7", "Ebm7", "Ab7"],
        ),
        // ---------------------------------------------------------------------
        // IV. Hard-Bop, Post-Bop & Modal Modernism (1955–1975) — 8 works
        // ---------------------------------------------------------------------
        w(
            "pm-01",
            "Three-Tonic Major-Third Matrix",
            "Coltrane Changes",
            CorpusEra::PostBopModal,
            1959,
            "B major",
            &["Bmaj7", "D7", "Gmaj7", "Bb7", "Ebmaj7", "Am7", "D7", "Gmaj7", "Bb7", "Ebmaj7", "F#7", "Bmaj7", "Fm7", "Bb7", "Ebmaj7"],
        ),
        w(
            "pm-02",
            "Coltrane Substitution Cycle",
            "Hard-Bop Reharmonization",
            CorpusEra::PostBopModal,
            1959,
            "D major",
            &["Em7", "F7", "Bbmaj7", "Db7", "Gbmaj7", "A7", "Dmaj7", "Dm7", "Eb7", "Abmaj7", "B7", "Emaj7", "G7", "Cmaj7"],
        ),
        w(
            "pm-03",
            "Dorian Half-Step Modal Shift",
            "Modal Jazz",
            CorpusEra::PostBopModal,
            1959,
            "D minor",
            &["Dm7", "Em7", "Dm7", "Em7", "Ebm7", "Fm7", "Ebm7", "Fm7", "Dm7", "Em7", "Dm7"],
        ),
        w(
            "pm-04",
            "Modal Planing Dialogue",
            "Modal Post-Bop",
            CorpusEra::PostBopModal,
            1961,
            "D minor",
            &["Dm7", "Em7", "Fmaj7", "Em7", "Dm7", "Ebm7", "Fm7", "Gbmaj7", "Fm7", "Ebm7", "Dm7"],
        ),
        w(
            "pm-05",
            "Quartal Suspended Cycle",
            "Post-Bop Modal",
            CorpusEra::PostBopModal,
            1965,
            "D major",
            &["D7sus4", "F7sus4", "Eb7sus4", "Dbm7", "D7sus4", "F7sus4", "Eb7sus4", "D7sus4"],
        ),
        w(
            "pm-06",
            "Non-Functional Pivot Dance",
            "Post-Bop Chromatic",
            CorpusEra::PostBopModal,
            1965,
            "Eb major",
            &["Ebmaj7", "Cm7", "Abmaj7", "Fm7", "Em7", "A7", "Dmaj7", "F#m7", "B7", "Emaj7", "Cm7", "F7", "Ebmaj7"],
        ),
        w(
            "pm-07",
            "Lydian-Minor Chromatic Urge",
            "Post-Bop Tenor Modernism",
            CorpusEra::PostBopModal,
            1964,
            "F# minor",
            &["F#m7b5", "Fmaj7", "Ebmaj7", "Dbmaj7", "Cmaj7", "Bm7", "E7", "Amaj7", "Abm7", "Db7", "Gbmaj7", "F#m7b5"],
        ),
        w(
            "pm-08",
            "Chromatic Minor-Major Noir",
            "Post-Bop Shorter Harmony",
            CorpusEra::PostBopModal,
            1964,
            "C minor",
            &["Cm7", "Dbmaj7", "Cm7", "Fm7", "Ebm7", "Ab7", "Dbmaj7", "B7", "Emaj7", "Gm7", "C7", "Fm7", "G7", "Cm7"],
        ),
    ]
}

/// Analyze a single [`CorpusWork`] across modulation, Tonnetz PLR, Chew Spiral Array, and GTTM reduction.
pub fn analyze_work(work: &CorpusWork) -> Result<WorkMetrics, CorpusError> {
    let key: Key = work
        .key
        .parse()
        .map_err(|e: amadeus_core::TheoryError| CorpusError::Parse(e.to_string()))?;
    let chords: Vec<Chord> = work
        .chords
        .iter()
        .map(|s| {
            s.parse::<Chord>()
                .map_err(|e| CorpusError::Parse(format!("chord `{s}` in {}: {e}", work.id)))
        })
        .collect::<Result<_, _>>()?;
    if chords.is_empty() {
        return Err(CorpusError::Parse(format!("empty chord list in {}", work.id)));
    }

    // 1. Modulation count via Viterbi local key tracking across chord tones
    let mut pitch_evs: Vec<TimedEvent<Pitch>> = Vec::with_capacity(chords.len() * 4);
    for (i, c) in chords.iter().enumerate() {
        let on = Rational::from_int((i as i64) * 2);
        for p in c.default_voicing(4) {
            pitch_evs.push(TimedEvent::new(on, Rational::from_int(2), p));
        }
    }
    let key_regions = track_local_keys(
        &Timeline::from_events(pitch_evs),
        Rational::from_int(4),
        KeyProfile::TemperleyKostkaPayne,
        0.18,
    );
    let modulation_count = key_regions.len().saturating_sub(1);

    // 2. Mean Neo-Riemannian PLR cost across consecutive triadic projections
    let triads: Vec<Chord> = chords.iter().map(project_to_triad).collect();
    let mut plr_sum = 0.0_f64;
    let mut plr_steps = 0usize;
    for pair in triads.windows(2) {
        if let Some(path) = neo_riemannian_shortest_path(&pair[0], &pair[1]) {
            plr_sum += path.distance as f64;
            plr_steps += 1;
        }
    }
    let mean_plr_cost = if plr_steps > 0 {
        plr_sum / (plr_steps as f64)
    } else {
        0.0
    };

    // 3. Chew 3D Spiral Array tonal tension
    let spiral = analyze_spiral_tension_chords(&chords, &key);

    // 4. GTTM 50%-Middleground structural reduction
    let gttm_in: Vec<(Rational, Rational, Chord)> = chords
        .iter()
        .enumerate()
        .map(|(i, c)| {
            (
                Rational::from_int((i as i64) * 2),
                Rational::from_int(2),
                c.clone(),
            )
        })
        .collect();
    let gttm_rep = analyze_gttm_chord_reduction(&gttm_in, &key, Meter::COMMON);
    let gttm_50 = reduce_at_threshold(&gttm_rep, 0.50);

    Ok(WorkMetrics {
        id: work.id.clone(),
        title: work.title.clone(),
        style: work.style.clone(),
        era: work.era,
        era_label: work.era.label().to_string(),
        year: work.year,
        key: work.key.clone(),
        chord_count: chords.len(),
        modulation_count,
        mean_plr_cost,
        mean_tensile_strain: spiral.mean_tensile_strain,
        mean_cloud_diameter: spiral.mean_cloud_diameter,
        mean_cloud_momentum: spiral.mean_cloud_momentum,
        gttm_50_retained: gttm_50.retained_events,
        gttm_50_reduction_ratio: gttm_50.compression_ratio,
        urlinie_degrees: gttm_rep.urlinie_degrees,
    })
}

/// Analyze any slice of [`CorpusWork`] entries and aggregate per-era summaries.
pub fn analyze_corpus(works: &[CorpusWork]) -> Result<CorpusReport, CorpusError> {
    let mut metrics = Vec::with_capacity(works.len());
    for w in works {
        metrics.push(analyze_work(w)?);
    }

    let mut era_summaries = Vec::new();
    for era in CorpusEra::ALL {
        let slice: Vec<&WorkMetrics> = metrics.iter().filter(|m| m.era == era).collect();
        if slice.is_empty() {
            continue;
        }
        let n = slice.len() as f64;
        era_summaries.push(EraSummary {
            era,
            era_label: era.label().to_string(),
            work_count: slice.len(),
            mean_modulations: slice.iter().map(|m| m.modulation_count as f64).sum::<f64>() / n,
            mean_plr_cost: slice.iter().map(|m| m.mean_plr_cost).sum::<f64>() / n,
            mean_tensile_strain: slice.iter().map(|m| m.mean_tensile_strain).sum::<f64>() / n,
            mean_cloud_diameter: slice.iter().map(|m| m.mean_cloud_diameter).sum::<f64>() / n,
            mean_cloud_momentum: slice.iter().map(|m| m.mean_cloud_momentum).sum::<f64>() / n,
            mean_gttm_50_ratio: slice.iter().map(|m| m.gttm_50_reduction_ratio).sum::<f64>() / n,
        });
    }

    Ok(CorpusReport {
        total_works: metrics.len(),
        era_summaries,
        works: metrics,
    })
}

/// Analyze the complete built-in 32-work Four-Century corpus (`8` works × `4` eras).
pub fn analyze_builtin_corpus() -> Result<CorpusReport, CorpusError> {
    let works = builtin_four_century_corpus();
    analyze_corpus(&works)
}

/// Ingest a single external notation text (`.krn`, `.rntxt`, `.abc`, `.mei`, `.musicxml`/`.xml`)
/// into a [`CorpusWork`] and analyze it using the same empirical metrics pipeline.
pub fn analyze_text_score(
    id: &str,
    title: &str,
    era: CorpusEra,
    format: &str,
    content: &str,
) -> Result<WorkMetrics, CorpusError> {
    let fmt = format.trim().to_ascii_lowercase();
    let (key_str, chord_strs): (String, Vec<String>) = match fmt.as_str() {
        "rntxt" | "romantext" => {
            let rt = decode_romantext(content).map_err(|e| CorpusError::Parse(e.to_string()))?;
            let key_s = rt
                .spans
                .first()
                .map(|s| s.key.clone())
                .unwrap_or_else(|| "C major".to_string());
            let cs: Vec<String> = rt
                .timeline
                .events()
                .iter()
                .map(|e| e.value.to_string())
                .collect();
            (key_s, cs)
        }
        "abc" => {
            let dec = decode_abc(content).map_err(|e| CorpusError::Parse(e.to_string()))?;
            let pitch_tl = dec.timeline.map_values(|n| n.pitch);
            let (chords_tl, rep) = analyze_notes_full(&pitch_tl, Rational::from_int(2), Some(dec.key));
            let cs: Vec<String> = chords_tl
                .events()
                .iter()
                .map(|e| e.value.to_string())
                .collect();
            (rep.key_label, cs)
        }
        "mei" => {
            let dec = decode_mei(content).map_err(|e| CorpusError::Parse(e.to_string()))?;
            let pitch_tl = dec.timeline.map_values(|n| n.pitch);
            let (chords_tl, rep) = analyze_notes_full(&pitch_tl, Rational::from_int(2), None);
            let cs: Vec<String> = chords_tl
                .events()
                .iter()
                .map(|e| e.value.to_string())
                .collect();
            (rep.key_label, cs)
        }
        "krn" | "kern" => {
            let dec = decode_kern(content).map_err(|e| CorpusError::Parse(e.to_string()))?;
            let pitch_tl = dec.timeline.map_values(|n| n.pitch);
            let (chords_tl, rep) = analyze_notes_full(&pitch_tl, Rational::from_int(2), None);
            let cs: Vec<String> = chords_tl
                .events()
                .iter()
                .map(|e| e.value.to_string())
                .collect();
            (rep.key_label, cs)
        }
        "musicxml" | "xml" => {
            let dec = decode_musicxml(content).map_err(|e| CorpusError::Parse(e.to_string()))?;
            let pitch_tl = dec.timeline.map_values(|n| n.pitch);
            let (chords_tl, rep) = analyze_notes_full(&pitch_tl, Rational::from_int(2), None);
            let cs: Vec<String> = chords_tl
                .events()
                .iter()
                .map(|e| e.value.to_string())
                .collect();
            (rep.key_label, cs)
        }
        other => {
            return Err(CorpusError::Parse(format!(
                "unsupported corpus notation format: {other}"
            )));
        }
    };

    let work = CorpusWork {
        id: id.to_string(),
        title: title.to_string(),
        style: format!("External ({fmt})"),
        era,
        year: 2026,
        key: key_str,
        chords: if chord_strs.is_empty() {
            vec!["C".to_string()]
        } else {
            chord_strs
        },
    };
    analyze_work(&work)
}

/// Recursively scan a directory for `.krn`, `.rntxt`, `.abc`, `.mei`, and `.musicxml`/`.xml` files
/// and analyze every parseable score into a [`CorpusReport`].
pub fn analyze_corpus_directory(dir: &Path, default_era: CorpusEra) -> Result<CorpusReport, CorpusError> {
    let mut works_metrics = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(dir)?.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        let ext_l = ext.to_ascii_lowercase();
        if !matches!(
            ext_l.as_str(),
            "krn" | "kern" | "rntxt" | "abc" | "mei" | "musicxml" | "xml"
        ) {
            continue;
        }
        let content = std::fs::read_to_string(&path)?;
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("work");
        if let Ok(m) = analyze_text_score(stem, stem, default_era, &ext_l, &content) {
            works_metrics.push(m);
        }
    }

    let n = works_metrics.len();
    let era_summaries = if n > 0 {
        let nf = n as f64;
        vec![EraSummary {
            era: default_era,
            era_label: default_era.label().to_string(),
            work_count: n,
            mean_modulations: works_metrics.iter().map(|m| m.modulation_count as f64).sum::<f64>() / nf,
            mean_plr_cost: works_metrics.iter().map(|m| m.mean_plr_cost).sum::<f64>() / nf,
            mean_tensile_strain: works_metrics.iter().map(|m| m.mean_tensile_strain).sum::<f64>() / nf,
            mean_cloud_diameter: works_metrics.iter().map(|m| m.mean_cloud_diameter).sum::<f64>() / nf,
            mean_cloud_momentum: works_metrics.iter().map(|m| m.mean_cloud_momentum).sum::<f64>() / nf,
            mean_gttm_50_ratio: works_metrics.iter().map(|m| m.gttm_50_reduction_ratio).sum::<f64>() / nf,
        }]
    } else {
        Vec::new()
    };

    Ok(CorpusReport {
        total_works: n,
        era_summaries,
        works: works_metrics,
    })
}

/// Project any jazz/classical chord quality to its nearest Major or Minor triad for Tonnetz PLR distance.
fn project_to_triad(chord: &Chord) -> Chord {
    let minor_like = matches!(
        chord.quality,
        ChordQuality::Minor
            | ChordQuality::Minor6
            | ChordQuality::Minor7
            | ChordQuality::MinorMajor7
            | ChordQuality::HalfDiminished7
            | ChordQuality::Diminished
            | ChordQuality::Diminished7
    );
    Chord::new(
        chord.root,
        if minor_like {
            ChordQuality::Minor
        } else {
            ChordQuality::Major
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_four_century_corpus_has_32_works_across_4_eras_and_analyzes_cleanly() {
        let works = builtin_four_century_corpus();
        assert_eq!(works.len(), 32);
        for era in CorpusEra::ALL {
            assert_eq!(
                works.iter().filter(|w| w.era == era).count(),
                8,
                "expected 8 works in {era:?}"
            );
        }

        let report = analyze_builtin_corpus().unwrap();
        assert_eq!(report.total_works, 32);
        assert_eq!(report.era_summaries.len(), 4);
        for s in &report.era_summaries {
            assert_eq!(s.work_count, 8);
            assert!(s.mean_tensile_strain.is_finite() && s.mean_tensile_strain > 0.0);
            assert!(s.mean_plr_cost.is_finite() && s.mean_plr_cost > 0.0);
            assert!(s.mean_gttm_50_ratio >= 1.5);
        }

        // Empirical musicological sanity: Post-Bop/Modal mean tensile strain exceeds Renaissance/Baroque!
        let rb = &report.era_summaries[0];
        let pm = &report.era_summaries[3];
        assert!(
            pm.mean_tensile_strain > rb.mean_tensile_strain,
            "expected Post-Bop/Modal tensile strain ({:.3}) > Renaissance/Baroque ({:.3})",
            pm.mean_tensile_strain,
            rb.mean_tensile_strain
        );
    }

    #[test]
    fn external_abc_and_romantext_corpus_ingestion_succeeds() {
        let abc = "X:1\nT:Test Folk\nM:4/4\nL:1/4\nK:C\nC E G c | F A c A | G B d B | c4 |]\n";
        let m1 = analyze_text_score("folk-1", "Test Folk", CorpusEra::ClassicalRomantic, "abc", abc).unwrap();
        assert!(m1.chord_count >= 1);
        assert!(m1.mean_tensile_strain.is_finite());

        let rntxt = "Composer: Bach\nTime Signature: 4/4\nm1 C: I b3 vi\nm2 ii b3 V7\nm3 I\n";
        let m2 = analyze_text_score("bach-rt", "Chorale", CorpusEra::RenaissanceBaroque, "rntxt", rntxt).unwrap();
        assert!(m2.chord_count >= 4);
    }
}
