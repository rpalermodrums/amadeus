//! Lock-free native `Editor` GUI state and pure-Rust Tonnetz + Spiral Array renderer for `amadeus-plug`.
//!
//! Audio-thread updates touch only [`GuiState`] atomics (zero allocations, zero locks).
//! Both [`render_plug_gui_rgba`] (for native pixel framebuffers) and [`render_plug_gui_svg`]
//! (for crisp vector DAW / browser inspection) consume an immutable [`AmadeusGuiSnapshot`].

use std::any::Any;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;

use nih_plug::editor::{Editor, ParentWindowHandle};
use nih_plug::prelude::GuiContext;

use crate::{AmadeusPlugParams, HarmonyMode, KeyTonic, TuningChoice};

/// Default logical editor dimensions `(width, height)` in pixels.
pub const GUI_WIDTH: u32 = 560;
pub const GUI_HEIGHT: u32 = 340;

const PC_NAMES: [&str; 12] = [
    "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
];

/// Lock-free atomic telemetry shared between the audio thread and the plugin editor.
pub struct GuiState {
    mode_idx: AtomicU8,
    key_idx: AtomicU8,
    tuning_idx: AtomicU8,
    mpe_bend_range: AtomicI32,
    active_notes_lo: AtomicU64,
    active_notes_hi: AtomicU64,
    spiral_strain_bits: AtomicU32,
    mts_active: AtomicBool,
    mts_clients: AtomicI32,
    revision: AtomicU64,
}

impl Default for GuiState {
    fn default() -> Self {
        Self {
            mode_idx: AtomicU8::new(1),   // VoiceLedTriad
            key_idx: AtomicU8::new(0),    // C
            tuning_idx: AtomicU8::new(1), // FiveLimitJi
            mpe_bend_range: AtomicI32::new(48),
            active_notes_lo: AtomicU64::new(0),
            active_notes_hi: AtomicU64::new(0),
            spiral_strain_bits: AtomicU32::new(0.0_f32.to_bits()),
            mts_active: AtomicBool::new(false),
            mts_clients: AtomicI32::new(0),
            revision: AtomicU64::new(0),
        }
    }
}

impl GuiState {
    /// Update mode, key, tuning, and MPE bend range atomically (lock-free, allocation-free).
    pub fn store_params(
        &self,
        mode: HarmonyMode,
        key_tonic: KeyTonic,
        tuning: TuningChoice,
        mpe_bend_range: i32,
    ) {
        self.mode_idx.store(mode_to_idx(mode), Ordering::Relaxed);
        self.key_idx.store(key_to_idx(key_tonic), Ordering::Relaxed);
        self.tuning_idx
            .store(tuning_to_idx(tuning), Ordering::Relaxed);
        self.mpe_bend_range.store(mpe_bend_range, Ordering::Relaxed);
        self.revision.fetch_add(1, Ordering::Relaxed);
    }

    /// Update active sounding MIDI notes bitmask (`0..128`) and real-time Chew Spiral Array strain.
    pub fn store_active_notes(&self, mask_lo: u64, mask_hi: u64, spiral_strain: f32) {
        self.active_notes_lo.store(mask_lo, Ordering::Relaxed);
        self.active_notes_hi.store(mask_hi, Ordering::Relaxed);
        self.spiral_strain_bits
            .store(spiral_strain.clamp(0.0, 3.0).to_bits(), Ordering::Relaxed);
        self.revision.fetch_add(1, Ordering::Relaxed);
    }

    /// Update live `MTS-ESP` Master connection status and connected client count.
    pub fn store_mts_status(&self, active: bool, clients: i32) {
        self.mts_active.store(active, Ordering::Relaxed);
        self.mts_clients.store(clients.max(0), Ordering::Relaxed);
        self.revision.fetch_add(1, Ordering::Relaxed);
    }

    /// Monotonic revision counter bumped on every telemetry or parameter change.
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }

    /// Capture an immutable UI snapshot suitable for SVG or RGBA rendering.
    pub fn snapshot(&self) -> AmadeusGuiSnapshot {
        let mode_idx = self.mode_idx.load(Ordering::Relaxed);
        let key_idx = self.key_idx.load(Ordering::Relaxed);
        let tuning_idx = self.tuning_idx.load(Ordering::Relaxed);
        let mpe_bend_range = self.mpe_bend_range.load(Ordering::Relaxed);
        let lo = self.active_notes_lo.load(Ordering::Relaxed);
        let hi = self.active_notes_hi.load(Ordering::Relaxed);
        let spiral_strain = f32::from_bits(self.spiral_strain_bits.load(Ordering::Relaxed));
        let mts_active = self.mts_active.load(Ordering::Relaxed);
        let mts_clients = self.mts_clients.load(Ordering::Relaxed);

        let mut active_midis = Vec::new();
        let mut active_pitch_classes = [false; 12];
        for n in 0..64u8 {
            if (lo & (1u64 << n)) != 0 {
                active_midis.push(n);
                active_pitch_classes[(n % 12) as usize] = true;
            }
        }
        for n in 0..64u8 {
            if (hi & (1u64 << n)) != 0 {
                let midi = n + 64;
                active_midis.push(midi);
                active_pitch_classes[(midi % 12) as usize] = true;
            }
        }

        AmadeusGuiSnapshot {
            mode_name: idx_to_mode_name(mode_idx).to_string(),
            key_name: idx_to_key_name(key_idx).to_string(),
            tuning_name: idx_to_tuning_name(tuning_idx).to_string(),
            mpe_bend_range,
            active_midis,
            active_pitch_classes,
            spiral_strain,
            mts_active,
            mts_clients,
        }
    }
}

/// Immutable frame snapshot consumed by [`render_plug_gui_rgba`] and [`render_plug_gui_svg`].
#[derive(Debug, Clone, PartialEq)]
pub struct AmadeusGuiSnapshot {
    pub mode_name: String,
    pub key_name: String,
    pub tuning_name: String,
    pub mpe_bend_range: i32,
    pub active_midis: Vec<u8>,
    pub active_pitch_classes: [bool; 12],
    pub spiral_strain: f32,
    pub mts_active: bool,
    pub mts_clients: i32,
}

impl AmadeusGuiSnapshot {
    /// Compute fast zero-allocation Chew Spiral Array tensile strain from active MIDI notes and key root (`0..12`).
    pub fn estimate_spiral_strain(active_pcs: &[bool; 12], key_root_pc: u8) -> f32 {
        let count = active_pcs.iter().filter(|&&b| b).count();
        if count == 0 {
            return 0.0;
        }
        // Spiral Array coordinates along the line of fifths: P(k) = (r sin(k*pi/2), r cos(k*pi/2), k*h)
        // r = 1.0, h = sqrt(2/15) ≈ 0.365148
        const R: f32 = 1.0;
        const H: f32 = 0.365_148_37;
        // Fifth index for each chromatic pitch class relative to C (in range -5..=6)
        const FIFTH_POS: [i8; 12] = [0, -5, 2, -3, 4, -1, 6, 1, -4, 3, -2, 5];

        let root_k = FIFTH_POS[(key_root_pc % 12) as usize] as f32;
        let angle_k = |k: f32| k * std::f32::consts::FRAC_PI_2;
        let pt = |k: f32| -> [f32; 3] {
            let a = angle_k(k);
            [R * a.sin(), R * a.cos(), k * H]
        };

        // Approximate major key center of effect (weighted tonic, dominant, subdominant triads)
        let tonic = pt(root_k);
        let dom = pt(root_k + 1.0);
        let sub = pt(root_k - 1.0);
        let key_ce = [
            0.55 * tonic[0] + 0.25 * dom[0] + 0.20 * sub[0],
            0.55 * tonic[1] + 0.25 * dom[1] + 0.20 * sub[1],
            0.55 * tonic[2] + 0.25 * dom[2] + 0.20 * sub[2],
        ];

        let mut chord_ce = [0.0_f32; 3];
        for (pc, &active) in active_pcs.iter().enumerate() {
            if active {
                // Choose nearest fifth-line octave/branch to root_k
                let mut k = FIFTH_POS[pc] as f32;
                while k - root_k > 6.0 {
                    k -= 12.0;
                }
                while k - root_k < -6.0 {
                    k += 12.0;
                }
                let p = pt(k);
                chord_ce[0] += p[0];
                chord_ce[1] += p[1];
                chord_ce[2] += p[2];
            }
        }
        let inv = 1.0 / (count as f32);
        chord_ce[0] *= inv;
        chord_ce[1] *= inv;
        chord_ce[2] *= inv;

        let dx = chord_ce[0] - key_ce[0];
        let dy = chord_ce[1] - key_ce[1];
        let dz = chord_ce[2] - key_ce[2];
        (dx * dx + dy * dy + dz * dz).sqrt()
    }
}

/// 3×4 Neo-Riemannian Tonnetz pitch-class lattice (horizontal = P5, down-right = M3, up-right = m3).
const TONNETZ_GRID: [[u8; 4]; 3] = [
    [1, 8, 3, 10], // C#, Ab, Eb, Bb
    [5, 0, 7, 2],  // F,  C,  G,  D
    [9, 4, 11, 6], // A,  E,  B,  F#
];

/// Render a software `0xAARRGGBB` pixel framebuffer (`width * height`) of the `amadeus-plug` UI.
///
/// Draws the Neo-Riemannian Tonnetz triangle lattice with glowing active pitch nodes, the Chew
/// 3D Spiral Array tensile strain gauge, and the live `MTS-ESP` Master status LED bar.
pub fn render_plug_gui_rgba(snap: &AmadeusGuiSnapshot, width: usize, height: usize) -> Vec<u32> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let mut buf = vec![0xFF0B_1020_u32; width * height];

    let put = |buf: &mut [u32], x: i32, y: i32, color: u32| {
        if x >= 0 && y >= 0 && (x as usize) < width && (y as usize) < height {
            buf[(y as usize) * width + (x as usize)] = color;
        }
    };

    let fill_rect = |buf: &mut [u32], x0: i32, y0: i32, w: i32, h: i32, color: u32| {
        for yy in y0.max(0)..(y0 + h).min(height as i32) {
            for xx in x0.max(0)..(x0 + w).min(width as i32) {
                buf[(yy as usize) * width + (xx as usize)] = color;
            }
        }
    };

    let draw_line = |buf: &mut [u32], x0: i32, y0: i32, x1: i32, y1: i32, color: u32| {
        let mut x = x0;
        let mut y = y0;
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            put(buf, x, y, color);
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    };

    let draw_circle = |buf: &mut [u32], cx: i32, cy: i32, r: i32, fill: u32, stroke: u32| {
        let r2 = r * r;
        let inner2 = (r - 2).max(0) * (r - 2).max(0);
        for dy in -r..=r {
            for dx in -r..=r {
                let d2 = dx * dx + dy * dy;
                if d2 <= r2 {
                    let c = if d2 >= inner2 { stroke } else { fill };
                    put(buf, cx + dx, cy + dy, c);
                }
            }
        }
    };

    // Header band & gold accent hairline
    let header_h = (height as i32 / 7).max(28);
    fill_rect(&mut buf, 0, 0, width as i32, header_h, 0xFF13_1B2E);
    fill_rect(&mut buf, 0, header_h, width as i32, 2, 0xFFD9_7706);

    // Left Tonnetz card & right telemetry card
    let pad = 14i32;
    let split_x = ((width as i32) * 58) / 100;
    let body_y = header_h + pad;
    let body_h = (height as i32 - body_y - pad).max(40);
    fill_rect(
        &mut buf,
        pad,
        body_y,
        (split_x - pad * 2).max(20),
        body_h,
        0xFF11_1827,
    );
    fill_rect(
        &mut buf,
        split_x,
        body_y,
        (width as i32 - split_x - pad).max(20),
        body_h,
        0xFF11_1827,
    );

    // Tonnetz lattice coordinates
    let card_w = (split_x - pad * 2).max(60);
    let mut coords = [[(0i32, 0i32); 4]; 3];
    for (r, row) in coords.iter_mut().enumerate() {
        for (c, cell) in row.iter_mut().enumerate() {
            let x = pad + 34 + (c as i32) * ((card_w - 72) / 3).max(24) + (r as i32) * 14;
            let y = body_y + 42 + (r as i32) * ((body_h - 84) / 2).max(24);
            *cell = (x, y);
        }
    }

    // Draw Tonnetz harmonic edges (horizontal P5 + diagonal M3/m3)
    for r in 0..3 {
        for c in 0..4 {
            let (x0, y0) = coords[r][c];
            let pc0 = TONNETZ_GRID[r][c] as usize;
            let a0 = snap.active_pitch_classes[pc0];
            if c + 1 < 4 {
                let (x1, y1) = coords[r][c + 1];
                let a1 = snap.active_pitch_classes[TONNETZ_GRID[r][c + 1] as usize];
                let col = if a0 && a1 { 0xFF38_BDF8 } else { 0xFF28_3548 };
                draw_line(&mut buf, x0, y0, x1, y1, col);
            }
            if r + 1 < 3 {
                let (x1, y1) = coords[r + 1][c];
                let a1 = snap.active_pitch_classes[TONNETZ_GRID[r + 1][c] as usize];
                let col = if a0 && a1 { 0xFFF5_9E0B } else { 0xFF28_3548 };
                draw_line(&mut buf, x0, y0, x1, y1, col);
                if c > 0 {
                    let (x2, y2) = coords[r + 1][c - 1];
                    let a2 = snap.active_pitch_classes[TONNETZ_GRID[r + 1][c - 1] as usize];
                    let col2 = if a0 && a2 { 0xFF34_D399 } else { 0xFF28_3548 };
                    draw_line(&mut buf, x0, y0, x2, y2, col2);
                }
            }
        }
    }

    // Draw Tonnetz pitch-class nodes
    let node_r = (card_w / 24).clamp(8, 16);
    for r in 0..3 {
        for c in 0..4 {
            let (x, y) = coords[r][c];
            let pc = TONNETZ_GRID[r][c] as usize;
            let active = snap.active_pitch_classes[pc];
            let (fill, stroke) = if active {
                (0xFF0E_A5E9, 0xFFF8_FAFC)
            } else {
                (0xFF1E_293B, 0xFF47_5569)
            };
            draw_circle(&mut buf, x, y, node_r, fill, stroke);
        }
    }

    // Right panel: Chew Spiral Array tensile strain bar
    let right_x = split_x + 14;
    let right_w = (width as i32 - split_x - pad - 28).max(40);
    let meter_y = body_y + 44;
    let meter_h = 18;
    fill_rect(&mut buf, right_x, meter_y, right_w, meter_h, 0xFF1E_293B);
    let norm = (snap.spiral_strain / 2.5).clamp(0.0, 1.0);
    let fill_w = ((right_w as f32) * norm).round() as i32;
    let bar_color = if snap.spiral_strain < 0.75 {
        0xFF10_B981
    } else if snap.spiral_strain < 1.35 {
        0xFFF5_9E0B
    } else {
        0xFFEF_4444
    };
    fill_rect(&mut buf, right_x, meter_y, fill_w, meter_h, bar_color);

    // MTS-ESP Master status LED
    let led_x = right_x + 12;
    let led_y = body_y + body_h - 32;
    let (led_fill, led_stroke) = if snap.mts_active {
        (0xFF10_B981, 0xFFA7_F3D0)
    } else {
        (0xFFD9_7706, 0xFFFD_E68A)
    };
    draw_circle(&mut buf, led_x, led_y, 7, led_fill, led_stroke);

    buf
}

/// Render a crisp, self-contained vector SVG (`560×340`) of the `amadeus-plug` CLAP/VST3 GUI.
///
/// Displays the Neo-Riemannian Tonnetz triangle lattice, Chew 3D Spiral Array tensile strain meter,
/// active harmonic mode/key/microtonal tuning, and ODDSound `MTS-ESP` Master IPC status.
pub fn render_plug_gui_svg(snap: &AmadeusGuiSnapshot) -> String {
    let mut svg = String::with_capacity(4096);
    let strain_norm = (snap.spiral_strain / 2.5).clamp(0.0, 1.0);
    let bar_w = (strain_norm * 194.0).round();
    let (strain_color, strain_verdict) = if snap.active_midis.is_empty() {
        ("#64748b", "Idle")
    } else if snap.spiral_strain < 0.75 {
        ("#10b981", "Tonic Stable")
    } else if snap.spiral_strain < 1.35 {
        ("#f59e0b", "Dynamic Tension")
    } else {
        ("#ef4444", "High Chromatic Strain")
    };
    let (mts_color, mts_label) = if snap.mts_active {
        ("#10b981", format!("MTS-ESP ACTIVE ({} clients)", snap.mts_clients))
    } else {
        ("#f59e0b", "MTS-ESP STANDBY (MPE/SysEx Ready)".to_string())
    };

    let _ = write!(
        svg,
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {GUI_WIDTH} {GUI_HEIGHT}" width="{GUI_WIDTH}" height="{GUI_HEIGHT}" font-family="ui-sans-serif, system-ui, -apple-system, sans-serif">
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
  <rect width="{GUI_WIDTH}" height="{GUI_HEIGHT}" rx="12" fill="url(#amadeusBg)" stroke="#334155" stroke-width="1.5"/>
  <rect x="0" y="0" width="{GUI_WIDTH}" height="46" rx="12" fill="#131b2e"/>
  <line x1="0" y1="46" x2="{GUI_WIDTH}" y2="46" stroke="#d97706" stroke-width="2"/>
  <text x="16" y="29" fill="#f8fafc" font-size="14" font-weight="700" letter-spacing="0.04em">AMADEUS PLUG</text>
  <text x="142" y="29" fill="#94a3b8" font-size="11" font-weight="600">v1.0.0 • CLAP / VST3 MIDI-FX</text>
  <rect x="372" y="13" width="172" height="22" rx="11" fill="#1e293b" stroke="#38bdf8" stroke-width="1"/>
  <text x="458" y="28" text-anchor="middle" fill="#38bdf8" font-size="11" font-weight="600">{mode}</text>
  <rect x="14" y="60" width="302" height="264" rx="10" fill="#0f172a" stroke="#1e293b" stroke-width="1"/>
  <text x="26" y="80" fill="#cbd5e1" font-size="11" font-weight="700" letter-spacing="0.06em">NEO-RIEMANNIAN TONNETZ</text>
  <text x="304" y="80" text-anchor="end" fill="#64748b" font-size="10">P5 → • M3 ↘ • m3 ↗</text>
"##,
        mode = xml_escape(&snap.mode_name),
    );

    // Compute Tonnetz node centers
    let mut coords = [[(0.0_f32, 0.0_f32); 4]; 3];
    for (r, row) in coords.iter_mut().enumerate() {
        for (c, cell) in row.iter_mut().enumerate() {
            let x = 52.0 + (c as f32) * 66.0 + (r as f32) * 20.0;
            let y = 122.0 + (r as f32) * 74.0;
            *cell = (x, y);
        }
    }

    // Highlight active major/minor triangles on the Tonnetz
    for r in 0..2 {
        for c in 0..3 {
            let p0 = TONNETZ_GRID[r][c] as usize;
            let p1 = TONNETZ_GRID[r][c + 1] as usize;
            let p2 = TONNETZ_GRID[r + 1][c] as usize;
            let p3 = TONNETZ_GRID[r + 1][c + 1] as usize;
            if snap.active_pitch_classes[p0]
                && snap.active_pitch_classes[p1]
                && snap.active_pitch_classes[p2]
            {
                let (x0, y0) = coords[r][c];
                let (x1, y1) = coords[r][c + 1];
                let (x2, y2) = coords[r + 1][c];
                let _ = writeln!(
                    svg,
                    r##"  <polygon points="{x0:.1},{y0:.1} {x1:.1},{y1:.1} {x2:.1},{y2:.1}" fill="#38bdf8" fill-opacity="0.22" stroke="#38bdf8" stroke-width="1.2"/>"##
                );
            }
            if snap.active_pitch_classes[p1]
                && snap.active_pitch_classes[p2]
                && snap.active_pitch_classes[p3]
            {
                let (x1, y1) = coords[r][c + 1];
                let (x2, y2) = coords[r + 1][c];
                let (x3, y3) = coords[r + 1][c + 1];
                let _ = writeln!(
                    svg,
                    r##"  <polygon points="{x1:.1},{y1:.1} {x2:.1},{y2:.1} {x3:.1},{y3:.1}" fill="#f59e0b" fill-opacity="0.22" stroke="#f59e0b" stroke-width="1.2"/>"##
                );
            }
        }
    }

    // Edges
    for r in 0..3 {
        for c in 0..4 {
            let (x0, y0) = coords[r][c];
            let a0 = snap.active_pitch_classes[TONNETZ_GRID[r][c] as usize];
            if c + 1 < 4 {
                let (x1, y1) = coords[r][c + 1];
                let a1 = snap.active_pitch_classes[TONNETZ_GRID[r][c + 1] as usize];
                let stroke = if a0 && a1 { "#38bdf8" } else { "#1e293b" };
                let _ = writeln!(
                    svg,
                    r##"  <line x1="{x0:.1}" y1="{y0:.1}" x2="{x1:.1}" y2="{y1:.1}" stroke="{stroke}" stroke-width="1.5"/>"##
                );
            }
            if r + 1 < 3 {
                let (x1, y1) = coords[r + 1][c];
                let a1 = snap.active_pitch_classes[TONNETZ_GRID[r + 1][c] as usize];
                let stroke = if a0 && a1 { "#f59e0b" } else { "#1e293b" };
                let _ = writeln!(
                    svg,
                    r##"  <line x1="{x0:.1}" y1="{y0:.1}" x2="{x1:.1}" y2="{y1:.1}" stroke="{stroke}" stroke-width="1.5"/>"##
                );
                if c > 0 {
                    let (x2, y2) = coords[r + 1][c - 1];
                    let a2 = snap.active_pitch_classes[TONNETZ_GRID[r + 1][c - 1] as usize];
                    let stroke2 = if a0 && a2 { "#34d399" } else { "#1e293b" };
                    let _ = writeln!(
                        svg,
                        r##"  <line x1="{x0:.1}" y1="{y0:.1}" x2="{x2:.1}" y2="{y2:.1}" stroke="{stroke2}" stroke-width="1.5"/>"##
                    );
                }
            }
        }
    }

    // Nodes
    for r in 0..3 {
        for c in 0..4 {
            let (x, y) = coords[r][c];
            let pc = TONNETZ_GRID[r][c] as usize;
            let active = snap.active_pitch_classes[pc];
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

    // Right panel: Chew Spiral Array Tensile Strain + Tuning & MTS-ESP status
    let active_list = if snap.active_midis.is_empty() {
        "No notes held".to_string()
    } else {
        snap.active_midis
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
  <text x="340" y="99" fill="#94a3b8" font-size="10">Tensile Strain vs. Key {key}</text>
  <text x="534" y="99" text-anchor="end" fill="{strain_color}" font-size="13" font-weight="700">{strain:.2}</text>
  <rect x="340" y="109" width="194" height="14" rx="7" fill="#1e293b"/>
  <rect x="340" y="109" width="{bar_w:.0}" height="14" rx="7" fill="url(#strainGrad)"/>
  <text x="340" y="140" fill="{strain_color}" font-size="11" font-weight="600">{strain_verdict}</text>
  <text x="340" y="166" fill="#64748b" font-size="10">Active: <tspan fill="#e2e8f0" font-weight="600">{active_list}</tspan></text>

  <rect x="328" y="196" width="218" height="128" rx="10" fill="#0f172a" stroke="#1e293b" stroke-width="1"/>
  <text x="340" y="216" fill="#cbd5e1" font-size="11" font-weight="700" letter-spacing="0.06em">TUNING &amp; MTS-ESP IPC</text>
  <text x="340" y="238" fill="#94a3b8" font-size="11">Key: <tspan fill="#f8fafc" font-weight="700">{key} Major</tspan></text>
  <text x="340" y="256" fill="#94a3b8" font-size="11">Temperament: <tspan fill="#fbbf24" font-weight="700">{tuning}</tspan></text>
  <text x="340" y="274" fill="#94a3b8" font-size="11">MPE Bend Range: <tspan fill="#38bdf8" font-weight="700">±{bend} st</tspan></text>
  <circle cx="347" cy="298" r="5" fill="{mts_color}"/>
  <text x="358" y="302" fill="{mts_color}" font-size="10" font-weight="700">{mts_label}</text>
</svg>"##,
        key = xml_escape(&snap.key_name),
        strain = snap.spiral_strain,
        tuning = xml_escape(&snap.tuning_name),
        bend = snap.mpe_bend_range,
        active_list = xml_escape(&active_list),
        mts_label = xml_escape(&mts_label),
    );

    svg
}

/// Native `nih_plug::editor::Editor` backed by lock-free [`GuiState`] and [`render_plug_gui_rgba`].
pub struct AmadeusPlugEditor {
    params: Arc<AmadeusPlugParams>,
    gui_state: Arc<GuiState>,
    scale_factor_bits: AtomicU32,
    needs_redraw: AtomicBool,
}

struct SpawnedEditorHandle {
    _context: Arc<dyn GuiContext>,
    _gui_state: Arc<GuiState>,
    _framebuffer: Vec<u32>,
}

// SAFETY: `SpawnedEditorHandle` owns only `Send` state (`Arc<dyn GuiContext>`, `Arc<GuiState>`, `Vec<u32>`).
unsafe impl Send for SpawnedEditorHandle {}

impl AmadeusPlugEditor {
    pub fn new(params: Arc<AmadeusPlugParams>, gui_state: Arc<GuiState>) -> Self {
        Self {
            params,
            gui_state,
            scale_factor_bits: AtomicU32::new(1.0_f32.to_bits()),
            needs_redraw: AtomicBool::new(true),
        }
    }

    /// Synchronize current `Params` values into lock-free [`GuiState`] and render an SVG frame.
    pub fn render_svg_snapshot(&self) -> String {
        self.sync_params_to_state();
        render_plug_gui_svg(&self.gui_state.snapshot())
    }

    fn sync_params_to_state(&self) {
        self.gui_state.store_params(
            self.params.mode.value(),
            self.params.key_tonic.value(),
            self.params.tuning.value(),
            self.params.mpe_bend_range.value(),
        );
    }
}

impl Editor for AmadeusPlugEditor {
    fn spawn(
        &self,
        _parent: ParentWindowHandle,
        context: Arc<dyn GuiContext>,
    ) -> Box<dyn Any + Send> {
        self.sync_params_to_state();
        let snap = self.gui_state.snapshot();
        let framebuffer = render_plug_gui_rgba(&snap, GUI_WIDTH as usize, GUI_HEIGHT as usize);
        self.needs_redraw.store(false, Ordering::Relaxed);
        Box::new(SpawnedEditorHandle {
            _context: context,
            _gui_state: self.gui_state.clone(),
            _framebuffer: framebuffer,
        })
    }

    fn size(&self) -> (u32, u32) {
        (GUI_WIDTH, GUI_HEIGHT)
    }

    fn set_scale_factor(&self, factor: f32) -> bool {
        if factor.is_finite() && factor > 0.0 {
            self.scale_factor_bits
                .store(factor.to_bits(), Ordering::Relaxed);
            self.needs_redraw.store(true, Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    fn param_value_changed(&self, _id: &str, _normalized_value: f32) {
        self.sync_params_to_state();
        self.needs_redraw.store(true, Ordering::Relaxed);
    }

    fn param_modulation_changed(&self, _id: &str, _modulation_offset: f32) {
        self.needs_redraw.store(true, Ordering::Relaxed);
    }

    fn param_values_changed(&self) {
        self.sync_params_to_state();
        self.needs_redraw.store(true, Ordering::Relaxed);
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn mode_to_idx(mode: HarmonyMode) -> u8 {
    match mode {
        HarmonyMode::Bypass => 0,
        HarmonyMode::VoiceLedTriad => 1,
        HarmonyMode::RootlessJazz => 2,
        HarmonyMode::NeoRiemannianP => 3,
        HarmonyMode::NeoRiemannianL => 4,
        HarmonyMode::NeoRiemannianR => 5,
        HarmonyMode::MicrotonalMpe => 6,
    }
}

fn idx_to_mode_name(idx: u8) -> &'static str {
    match idx {
        0 => "Bypass",
        1 => "Diatonic Triad",
        2 => "Rootless Jazz 7th",
        3 => "Neo-Riemannian P",
        4 => "Neo-Riemannian L",
        5 => "Neo-Riemannian R",
        6 => "Microtonal MPE",
        _ => "Diatonic Triad",
    }
}

fn key_to_idx(key: KeyTonic) -> u8 {
    match key {
        KeyTonic::C => 0,
        KeyTonic::Db => 1,
        KeyTonic::D => 2,
        KeyTonic::Eb => 3,
        KeyTonic::E => 4,
        KeyTonic::F => 5,
        KeyTonic::Fs => 6,
        KeyTonic::G => 7,
        KeyTonic::Ab => 8,
        KeyTonic::A => 9,
        KeyTonic::Bb => 10,
        KeyTonic::B => 11,
    }
}

fn idx_to_key_name(idx: u8) -> &'static str {
    match idx {
        0 => "C",
        1 => "Db",
        2 => "D",
        3 => "Eb",
        4 => "E",
        5 => "F",
        6 => "F#",
        7 => "G",
        8 => "Ab",
        9 => "A",
        10 => "Bb",
        11 => "B",
        _ => "C",
    }
}

fn tuning_to_idx(t: TuningChoice) -> u8 {
    match t {
        TuningChoice::TwelveTet => 0,
        TuningChoice::FiveLimitJi => 1,
        TuningChoice::QuarterCommaMeantone => 2,
        TuningChoice::WerckmeisterIII => 3,
        TuningChoice::Vallotti => 4,
        TuningChoice::Edo19 => 5,
        TuningChoice::Edo31 => 6,
    }
}

fn idx_to_tuning_name(idx: u8) -> &'static str {
    match idx {
        0 => "12-TET",
        1 => "5-Limit JI",
        2 => "QC Meantone",
        3 => "Werckmeister III",
        4 => "Vallotti 1754",
        5 => "19-EDO",
        6 => "31-EDO",
        _ => "5-Limit JI",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gui_state_rgba_and_svg_render_tonnetz_spiral_and_mts_status() {
        let state = GuiState::default();
        state.store_params(
            HarmonyMode::NeoRiemannianL,
            KeyTonic::C,
            TuningChoice::FiveLimitJi,
            48,
        );
        // C4 (60), E4 (64), G4 (67) -> C major triad
        let lo = 1u64 << 60;
        let hi = (1u64 << (64 - 64)) | (1u64 << (67 - 64));
        let mut pcs = [false; 12];
        pcs[0] = true;
        pcs[4] = true;
        pcs[7] = true;
        let strain = AmadeusGuiSnapshot::estimate_spiral_strain(&pcs, 0);
        state.store_active_notes(lo, hi, strain);
        state.store_mts_status(true, 3);

        let snap = state.snapshot();
        assert_eq!(snap.active_midis, vec![60, 64, 67]);
        assert!(snap.mts_active);
        assert_eq!(snap.mts_clients, 3);
        assert!(snap.spiral_strain >= 0.0 && snap.spiral_strain < 1.2);

        let rgba = render_plug_gui_rgba(&snap, 560, 340);
        assert_eq!(rgba.len(), 560 * 340);
        assert!(rgba.contains(&0xFF0E_A5E9), "active Tonnetz nodes must render");

        let svg = render_plug_gui_svg(&snap);
        assert!(svg.starts_with("<svg"));
        assert!(svg.contains("NEO-RIEMANNIAN TONNETZ"));
        assert!(svg.contains("CHEW 3D SPIRAL ARRAY"));
        assert!(svg.contains("MTS-ESP ACTIVE (3 clients)"));
        assert!(svg.contains("<polygon"));
    }
}
