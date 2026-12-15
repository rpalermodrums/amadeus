//! Zero-allocation C-ABI Rust -> WASM 6-bus real-time polyphonic `AudioWorklet` jazz band engine (v2).
//!
//! 32-voice polyphony across 6 dedicated zero-asset instrument buses (`0..=5`):
//! - Bus `0`: Suitcase Rhodes FM Tine Electric Piano (velocity bark + stereo tremolo)
//! - Bus `1`: Warm Acoustic Grand Piano (4-partial decay + unison string chorus)
//! - Bus `2`: Plucked Acoustic Upright Bass (woody pitch-envelope pluck + body LP filter)
//! - Bus `3`: Brush & Ride Jazz Drums (`36` Kick, `38/40` Snare/Brush, `42/44/46` Hi-Hat, `51/53/59` Ride)
//! - Bus `4`: Warm Hollowbody Archtop Jazz Guitar (plectrum transient + spruce body resonance)
//! - Bus `5`: 5-Horn Brass/Reed Dual-Formant Section (woody reed + brass bell SVF formants + vibrato)
//!
//! Features a zero-allocation 512-slot sample-accurate scheduled event queue (`schedule_bus_note_hz`,
//! `clear_schedule`), per-bus gain/pan/mute mixer (`set_bus_mix`), live VU peaks (`bus_peak`),
//! full v1 C-ABI backwards compatibility, `0` WASM host imports, and zero `exp()`/`sqrt()` inside `process()`.

use core::f32::consts::TAU;

pub const MAX_VOICES: usize = 32;
pub const NUM_BUSES: usize = 6;
pub const MAX_FRAMES: usize = 128;
pub const MAX_SCHEDULED: usize = 512;

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum DrumKind {
    Kick = 0,
    Snare = 1,
    HiHatClosed = 2,
    HiHatOpen = 3,
    Ride = 4,
}

#[derive(Clone, Copy)]
struct BusMix {
    gain: f32,
    pan_l: f32,
    pan_r: f32,
    muted: bool,
    peak: f32,
}

impl BusMix {
    const fn default_bus(gain: f32, pan: f32) -> Self {
        let pr = 0.5 * (1.0 + pan);
        let pl = 1.0 - pr;
        Self {
            gain,
            pan_l: pl,
            pan_r: pr,
            muted: false,
            peak: 0.0,
        }
    }
}

#[derive(Clone, Copy)]
struct ScheduledEvent {
    active: bool,
    is_note_on: bool,
    bus: u8,
    tag: u32,
    hz: f32,
    vel: f32,
    frames_left: u32,
}

impl ScheduledEvent {
    const fn empty() -> Self {
        Self {
            active: false,
            is_note_on: false,
            bus: 0,
            tag: 0,
            hz: 440.0,
            vel: 0.0,
            frames_left: 0,
        }
    }
}

#[derive(Clone, Copy)]
struct Voice {
    active: bool,
    held: bool,
    sustained: bool,
    releasing: bool,
    bus: u8,
    drum_kind: DrumKind,
    tag: u32,
    age: u64,
    velocity: f32,
    // Oscillators & phases
    phase1: f32,
    phase2: f32,
    phase3: f32,
    phase_detune: f32,
    phase_tine: f32,
    dp: f32,
    dp_aux: f32,
    dp_sweep_mul: f32,
    dp_floor: f32,
    // Envelopes (precomputed multiplicative steps — zero exp() in process!)
    attack_env: f32,
    attack_rate: f32,
    env: f32,
    tine_env: f32,
    bright_env: f32,
    decay_sustain: f32,
    decay_release: f32,
    tine_step: f32,
    bright_step: f32,
    // One-pole LP & Dual SVF Formant states (for Bass, Drums, Guitar, Brass/Reed)
    lp_state: f32,
    lp_alpha: f32,
    hp_prev_in: f32,
    hp_state: f32,
    svf1_low: f32,
    svf1_band: f32,
    svf1_f: f32,
    svf2_low: f32,
    svf2_band: f32,
    svf2_f: f32,
    // Horn vibrato phasor
    vib_phase: f32,
    vib_inc: f32,
    // Voice stereo pan
    pan_l: f32,
    pan_r: f32,
}

impl Voice {
    const fn empty() -> Self {
        Self {
            active: false,
            held: false,
            sustained: false,
            releasing: false,
            bus: 0,
            drum_kind: DrumKind::Ride,
            tag: 0,
            age: 0,
            velocity: 0.0,
            phase1: 0.0,
            phase2: 0.0,
            phase3: 0.0,
            phase_detune: 0.0,
            phase_tine: 0.0,
            dp: 0.0,
            dp_aux: 0.0,
            dp_sweep_mul: 1.0,
            dp_floor: 0.0,
            attack_env: 0.0,
            attack_rate: 0.01,
            env: 0.0,
            tine_env: 0.0,
            bright_env: 0.0,
            decay_sustain: 0.9999,
            decay_release: 0.999,
            tine_step: 0.999,
            bright_step: 0.999,
            lp_state: 0.0,
            lp_alpha: 0.25,
            hp_prev_in: 0.0,
            hp_state: 0.0,
            svf1_low: 0.0,
            svf1_band: 0.0,
            svf1_f: 0.1,
            svf2_low: 0.0,
            svf2_band: 0.0,
            svf2_f: 0.2,
            vib_phase: 0.0,
            vib_inc: 0.0,
            pan_l: 0.5,
            pan_r: 0.5,
        }
    }
}

/// Self-contained zero-allocation 6-bus, 32-voice polyphonic jazz band synthesizer.
pub struct SynthEngine {
    sample_rate: f32,
    inv_sr: f32,
    patch: u32, // v1 legacy active bus selector: 0 = Rhodes EP, 1 = Warm Piano
    sustain_down: bool,
    clock: u64,
    rng_state: u32,
    trem_re: f32,
    trem_im: f32,
    trem_step_re: f32,
    trem_step_im: f32,
    buses: [BusMix; NUM_BUSES],
    voices: [Voice; MAX_VOICES],
    sched: [ScheduledEvent; MAX_SCHEDULED],
    sched_count: usize,
    out_left: [f32; MAX_FRAMES],
    out_right: [f32; MAX_FRAMES],
}

impl SynthEngine {
    pub const fn new() -> Self {
        Self {
            sample_rate: 44100.0,
            inv_sr: 1.0 / 44100.0,
            patch: 0,
            sustain_down: false,
            clock: 0,
            rng_state: 0x1234_5678,
            trem_re: 1.0,
            trem_im: 0.0,
            trem_step_re: 1.0,
            trem_step_im: 0.0,
            buses: [
                BusMix::default_bus(0.95, -0.18), // 0: Suitcase Rhodes EP
                BusMix::default_bus(0.95, 0.14),  // 1: Warm Acoustic Grand Piano
                BusMix::default_bus(1.05, 0.0),   // 2: Plucked Upright Bass (centered)
                BusMix::default_bus(0.90, 0.08),  // 3: Brush & Ride Jazz Drums
                BusMix::default_bus(0.92, -0.26), // 4: Hollowbody Jazz Guitar
                BusMix::default_bus(0.95, 0.22),  // 5: 5-Horn Brass/Reed Section
            ],
            voices: [Voice::empty(); MAX_VOICES],
            sched: [ScheduledEvent::empty(); MAX_SCHEDULED],
            sched_count: 0,
            out_left: [0.0; MAX_FRAMES],
            out_right: [0.0; MAX_FRAMES],
        }
    }

    pub fn init(&mut self, sample_rate: f32) {
        let sr = if sample_rate.is_finite() && (8000.0..=192000.0).contains(&sample_rate) {
            sample_rate
        } else {
            44100.0
        };
        self.sample_rate = sr;
        self.inv_sr = 1.0 / sr;
        let trem_inc = TAU * 4.2 * self.inv_sr;
        self.trem_re = 1.0;
        self.trem_im = 0.0;
        self.trem_step_re = trem_inc.cos();
        self.trem_step_im = trem_inc.sin();
        self.panic();
    }

    /// v1 legacy patch switch (`0` = Rhodes EP bus, `1` = Grand Piano bus).
    pub fn set_patch(&mut self, patch_id: u32) {
        self.patch = if patch_id == 0 { 0 } else { 1 };
    }

    pub fn set_sustain(&mut self, down: bool) {
        self.sustain_down = down;
        if !down {
            for v in &mut self.voices {
                if v.active && v.sustained && !v.held {
                    v.sustained = false;
                    v.releasing = true;
                }
            }
        }
    }

    pub fn clear_schedule(&mut self) {
        for ev in &mut self.sched {
            ev.active = false;
        }
        self.sched_count = 0;
    }

    pub fn panic(&mut self) {
        self.sustain_down = false;
        self.clear_schedule();
        for v in &mut self.voices {
            *v = Voice::empty();
        }
        for b in &mut self.buses {
            b.peak = 0.0;
        }
        self.out_left = [0.0; MAX_FRAMES];
        self.out_right = [0.0; MAX_FRAMES];
    }

    /// Configure per-bus gain (`0.0..=2.0`), stereo pan (`-1.0..=1.0`), and mute (`0`/`1`).
    pub fn set_bus_mix(&mut self, bus: u32, gain: f32, pan: f32, muted: bool) {
        let idx = bus as usize;
        if idx >= NUM_BUSES {
            return;
        }
        let g = if gain.is_finite() {
            gain.clamp(0.0, 2.5)
        } else {
            1.0
        };
        let p = if pan.is_finite() {
            pan.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let pr = 0.5 * (1.0 + p);
        self.buses[idx].gain = g;
        self.buses[idx].pan_l = 1.0 - pr;
        self.buses[idx].pan_r = pr;
        self.buses[idx].muted = muted;
    }

    /// Read the smoothed live peak meter (`0.0..=1.0`) for `bus` (`0..=5`).
    pub fn bus_peak(&self, bus: u32) -> f32 {
        let idx = bus as usize;
        if idx < NUM_BUSES {
            self.buses[idx].peak
        } else {
            0.0
        }
    }

    /// v1 legacy `note_on` routed to the active `self.patch` bus (`0` = Rhodes, `1` = Piano).
    pub fn note_on(&mut self, midi: u32, velocity: f32) {
        let bus = if self.patch == 0 { 0 } else { 1 };
        self.bus_note_on(bus, midi, velocity);
    }

    /// v1 legacy `note_on_hz` routed to the active `self.patch` bus (`0` = Rhodes, `1` = Piano).
    pub fn note_on_hz(&mut self, voice_tag: u32, freq_hz: f32, velocity: f32) {
        let bus = if self.patch == 0 { 0 } else { 1 };
        self.bus_note_on_hz(bus, voice_tag, freq_hz, velocity);
    }

    /// v1 legacy `note_off` releasing any matching tag on buses `0` or `1` (or any bus).
    pub fn note_off(&mut self, midi_or_tag: u32) {
        for v in &mut self.voices {
            if v.active && v.tag == midi_or_tag {
                v.held = false;
                if self.sustain_down && v.bus <= 1 {
                    v.sustained = true;
                } else {
                    v.releasing = true;
                }
            }
        }
    }

    /// Trigger a 12-TET MIDI note on a specific instrument `bus` (`0..=5`).
    pub fn bus_note_on(&mut self, bus: u32, midi: u32, velocity: f32) {
        let m = midi.min(127);
        let freq_hz = 440.0 * 2.0_f32.powf((m as f32 - 69.0) / 12.0);
        self.bus_note_on_hz(bus, m, freq_hz, velocity);
    }

    /// Release a note by `(bus, tag)`.
    pub fn bus_note_off(&mut self, bus: u32, tag: u32) {
        let b = (bus as usize).min(NUM_BUSES - 1) as u8;
        if b == 3 {
            return; // Jazz drums are natural one-shot percussion decays
        }
        for v in &mut self.voices {
            if v.active && v.bus == b && v.tag == tag {
                v.held = false;
                if self.sustain_down && b <= 1 {
                    v.sustained = true;
                } else {
                    v.releasing = true;
                }
            }
        }
    }

    /// Schedule a sample-accurate microtonal note-on (and optional auto-note-off) on `bus`.
    pub fn schedule_bus_note_hz(
        &mut self,
        bus: u32,
        tag: u32,
        hz: f32,
        vel: f32,
        delay_frames: u32,
        duration_frames: u32,
    ) {
        let b = (bus as usize).min(NUM_BUSES - 1) as u8;
        if !hz.is_finite() || hz <= 10.0 || hz > 18000.0 {
            return;
        }
        self.push_scheduled(ScheduledEvent {
            active: true,
            is_note_on: true,
            bus: b,
            tag,
            hz,
            vel,
            frames_left: delay_frames,
        });
        if duration_frames > 0 && b != 3 {
            self.push_scheduled(ScheduledEvent {
                active: true,
                is_note_on: false,
                bus: b,
                tag,
                hz,
                vel: 0.0,
                frames_left: delay_frames.saturating_add(duration_frames),
            });
        }
    }

    fn push_scheduled(&mut self, ev: ScheduledEvent) {
        for slot in &mut self.sched {
            if !slot.active {
                *slot = ev;
                self.sched_count += 1;
                return;
            }
        }
        // Queue full: replace the farthest-in-future event so imminent beats always play cleanly
        let mut farthest = 0usize;
        let mut max_f = 0u32;
        for (i, slot) in self.sched.iter().enumerate() {
            if slot.frames_left >= max_f {
                max_f = slot.frames_left;
                farthest = i;
            }
        }
        self.sched[farthest] = ev;
    }

    /// Trigger a microtonal frequency on any bus `0..=5` (precomputes ALL DSP coefficients once).
    pub fn bus_note_on_hz(&mut self, bus: u32, voice_tag: u32, freq_hz: f32, velocity: f32) {
        let b = (bus as usize).min(NUM_BUSES - 1) as u8;
        if !freq_hz.is_finite() || freq_hz <= 10.0 || freq_hz > 18000.0 {
            return;
        }
        let vel = if velocity.is_finite() {
            velocity.clamp(0.0, 1.0)
        } else {
            0.75
        };
        if vel <= 0.001 {
            self.bus_note_off(b as u32, voice_tag);
            return;
        }

        // Reuse existing voice with same (bus, tag) — except drums which allow overlapping cymbal rings
        let mut slot = None;
        if b != 3 {
            for (i, v) in self.voices.iter().enumerate() {
                if v.active && v.bus == b && v.tag == voice_tag {
                    slot = Some(i);
                    break;
                }
            }
        }
        // Upright Bass (Bus 2) is monophonic by nature: smoothly release prior bass note to avoid mud
        if b == 2 {
            for v in &mut self.voices {
                if v.active && v.bus == 2 && v.tag != voice_tag {
                    v.held = false;
                    v.releasing = true;
                }
            }
        }
        if slot.is_none() {
            for (i, v) in self.voices.iter().enumerate() {
                if !v.active {
                    slot = Some(i);
                    break;
                }
            }
        }
        let idx = slot.unwrap_or_else(|| {
            let mut best = 0usize;
            let mut best_score = f32::INFINITY;
            for (i, v) in self.voices.iter().enumerate() {
                let score = v.env
                    + if v.releasing { -0.5 } else { 0.5 }
                    - self.clock.wrapping_sub(v.age) as f32 * 1e-6;
                if score < best_score {
                    best_score = score;
                    best = i;
                }
            }
            best
        });

        self.clock = self.clock.wrapping_add(1);
        let inv_sr = self.inv_sr;
        let dp = TAU * freq_hz * inv_sr;
        let pitch_scale = (freq_hz / 261.6256).sqrt().clamp(0.55, 2.6);

        // Gentle key-position stereo imaging
        let log_pos = ((freq_hz / 261.6256).log2() / 3.5).clamp(-1.0, 1.0);
        let pan = if b == 2 { 0.0 } else { log_pos * 0.36 };
        let pan_r = 0.5 * (1.0 + pan);
        let pan_l = 1.0 - pan_r;

        let mut v = Voice::empty();
        v.active = true;
        v.held = true;
        v.bus = b;
        v.tag = voice_tag;
        v.age = self.clock;
        v.velocity = vel;
        v.dp = dp;
        v.env = 0.0;
        v.tine_env = 1.0;
        v.bright_env = 1.0;
        v.pan_l = pan_l;
        v.pan_r = pan_r;

        match b {
            0 => {
                // Bus 0: Suitcase Rhodes FM Tine EP
                let tine_mult = if freq_hz * 7.0 < self.sample_rate * 0.42 {
                    7.0
                } else {
                    3.0
                };
                v.dp_aux = dp * tine_mult;
                v.attack_rate = 360.0 * inv_sr;
                v.decay_sustain = (-inv_sr * 0.72 * pitch_scale).exp();
                v.decay_release = (-inv_sr * 9.5).exp();
                v.tine_step = (-inv_sr * (14.0 + 6.0 * pitch_scale)).exp();
                v.bright_step = (-inv_sr * 3.8).exp();
            }
            1 => {
                // Bus 1: Warm Acoustic Grand Piano
                v.attack_rate = 520.0 * inv_sr;
                v.decay_sustain = (-inv_sr * 1.05 * pitch_scale).exp();
                v.decay_release = (-inv_sr * 13.0).exp();
                v.tine_step = (-inv_sr * (18.0 * pitch_scale)).exp();
                v.bright_step = (-inv_sr * (2.6 * pitch_scale)).exp();
            }
            2 => {
                // Bus 2: Plucked Acoustic Upright Bass (woody pitch bend attack + warm LP body)
                v.dp = dp * 1.06; // subtle finger-stretch pluck transient settling to fundamental
                v.dp_floor = dp;
                v.dp_sweep_mul = (-inv_sr * 38.0).exp();
                v.attack_rate = 280.0 * inv_sr;
                v.decay_sustain = (-inv_sr * (1.55 * pitch_scale.clamp(0.55, 1.4))).exp();
                v.decay_release = (-inv_sr * 18.0).exp();
                v.tine_step = (-inv_sr * 42.0).exp(); // finger-pluck thump burst
                v.bright_step = (-inv_sr * 5.2).exp();
                v.lp_alpha = (TAU * (freq_hz * 3.6).clamp(180.0, 1400.0) * inv_sr).clamp(0.02, 0.55);
            }
            3 => {
                // Bus 3: Brush & Ride Jazz Drums (GM MIDI note detection from tag or hz)
                let drum_note = classify_drum_note(voice_tag, freq_hz);
                v.drum_kind = drum_note;
                v.held = false;
                v.releasing = false;
                match drum_note {
                    DrumKind::Kick => {
                        v.dp = TAU * 128.0 * inv_sr;
                        v.dp_floor = TAU * 48.0 * inv_sr;
                        v.dp_sweep_mul = (-inv_sr * 36.0).exp();
                        v.attack_rate = 1200.0 * inv_sr;
                        v.decay_sustain = (-inv_sr * 7.8).exp();
                        v.tine_step = (-inv_sr * 95.0).exp();
                        v.lp_alpha = (TAU * 240.0 * inv_sr).clamp(0.02, 0.4);
                        v.pan_l = 0.5;
                        v.pan_r = 0.5;
                    }
                    DrumKind::Snare => {
                        // Jazz brush / warm coated snare
                        v.dp = TAU * 192.0 * inv_sr;
                        v.attack_rate = 600.0 * inv_sr;
                        v.decay_sustain = (-inv_sr * 11.5).exp();
                        v.tine_step = (-inv_sr * 24.0).exp();
                        v.svf1_f = (2.0 * (core::f32::consts::PI * 2400.0 * inv_sr).sin()).clamp(0.05, 0.9);
                        v.pan_l = 0.54;
                        v.pan_r = 0.46;
                    }
                    DrumKind::HiHatClosed | DrumKind::HiHatOpen => {
                        let is_open = drum_note == DrumKind::HiHatOpen;
                        v.dp = TAU * 6230.0 * inv_sr;
                        v.dp_aux = TAU * 8410.0 * inv_sr;
                        v.attack_rate = 1800.0 * inv_sr;
                        v.decay_sustain = (-inv_sr * if is_open { 6.5 } else { 34.0 }).exp();
                        v.tine_step = (-inv_sr * 80.0).exp();
                        v.pan_l = 0.62;
                        v.pan_r = 0.38;
                    }
                    DrumKind::Ride => {
                        // Shimmering jazz ride cymbal + woody bead ping
                        v.dp = TAU * 3140.0 * inv_sr;
                        v.dp_aux = TAU * 4730.0 * inv_sr;
                        v.attack_rate = 1500.0 * inv_sr;
                        v.decay_sustain = (-inv_sr * 3.1).exp();
                        v.tine_step = (-inv_sr * 52.0).exp();
                        v.bright_step = (-inv_sr * 8.5).exp();
                        v.pan_l = 0.34;
                        v.pan_r = 0.66;
                    }
                }
            }
            4 => {
                // Bus 4: Warm Hollowbody Archtop Jazz Guitar
                v.attack_rate = 680.0 * inv_sr;
                v.decay_sustain = (-inv_sr * (1.35 * pitch_scale)).exp();
                v.decay_release = (-inv_sr * 15.0).exp();
                v.tine_step = (-inv_sr * 58.0).exp(); // warm felt/tortoiseshell pick transient
                v.bright_step = (-inv_sr * (4.6 * pitch_scale)).exp();
                v.lp_alpha = (TAU * (freq_hz * 4.5).clamp(450.0, 2600.0) * inv_sr).clamp(0.03, 0.62);
            }
            _ => {
                // Bus 5: 5-Horn Brass/Reed Dual-Formant Section
                v.attack_rate = 42.0 * inv_sr; // lush ~24ms breathy horn swell
                v.decay_sustain = (-inv_sr * 0.22).exp(); // sustained breath
                v.decay_release = (-inv_sr * 12.5).exp();
                v.tine_step = (-inv_sr * 32.0).exp(); // subtle breath chiff on attack
                v.bright_step = (-inv_sr * 1.4).exp();
                let f1 = (2.0 * (core::f32::consts::PI * 760.0 * inv_sr).sin()).clamp(0.03, 0.7);
                let f2 = (2.0 * (core::f32::consts::PI * 1780.0 * inv_sr).sin()).clamp(0.05, 0.85);
                v.svf1_f = f1;
                v.svf2_f = f2;
                v.vib_inc = TAU * 5.2 * inv_sr;
            }
        }

        self.voices[idx] = v;
    }

    #[inline]
    fn next_noise(&mut self) -> f32 {
        // Fast zero-alloc Xorshift32 white noise in [-1.0, 1.0]
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng_state = x;
        (x as f32) * (1.0 / 2_147_483_648.0) - 1.0
    }

    fn drain_scheduled_at_sample(&mut self) {
        if self.sched_count == 0 {
            return;
        }
        let mut i = 0usize;
        while i < MAX_SCHEDULED {
            if self.sched[i].active {
                if self.sched[i].frames_left == 0 {
                    let ev = self.sched[i];
                    self.sched[i].active = false;
                    self.sched_count = self.sched_count.saturating_sub(1);
                    if ev.is_note_on {
                        self.bus_note_on_hz(ev.bus as u32, ev.tag, ev.hz, ev.vel);
                    } else {
                        self.bus_note_off(ev.bus as u32, ev.tag);
                    }
                } else {
                    self.sched[i].frames_left -= 1;
                }
            }
            i += 1;
        }
    }

    pub fn process(&mut self, frames: u32) {
        let n = (frames as usize).min(MAX_FRAMES);
        for i in 0..n {
            self.out_left[i] = 0.0;
            self.out_right[i] = 0.0;
        }

        // Ensure tremolo phasor step is initialized even if process() called before init()
        if self.trem_step_im == 0.0 {
            let trem_inc = TAU * 4.2 * self.inv_sr;
            self.trem_step_re = trem_inc.cos();
            self.trem_step_im = trem_inc.sin();
        }

        // Decay bus peaks smoothly per block so VU meters hold nicely between quanta
        let mut block_peaks = [0.0_f32; NUM_BUSES];
        for b in &mut self.buses {
            b.peak *= 0.86;
            if b.peak < 1e-4 {
                b.peak = 0.0;
            }
        }

        for i in 0..n {
            self.drain_scheduled_at_sample();

            let next_re = self.trem_re * self.trem_step_re - self.trem_im * self.trem_step_im;
            let next_im = self.trem_re * self.trem_step_im + self.trem_im * self.trem_step_re;
            self.trem_re = next_re;
            self.trem_im = next_im;
            let trem_l = 1.0 + 0.16 * next_im;
            let trem_r = 1.0 - 0.16 * next_im;

            let noise = self.next_noise();
            let mut bus_l = [0.0_f32; NUM_BUSES];
            let mut bus_r = [0.0_f32; NUM_BUSES];

            for v in &mut self.voices {
                if !v.active {
                    continue;
                }
                if v.attack_env < 1.0 {
                    v.attack_env = (v.attack_env + v.attack_rate).min(1.0);
                }
                let decay_coeff = if v.releasing {
                    v.decay_release
                } else {
                    v.decay_sustain
                };
                if v.env == 0.0 && !v.releasing {
                    v.env = 1.0;
                } else {
                    v.env *= decay_coeff;
                }
                if v.env < 1.2e-4 {
                    v.active = false;
                    continue;
                }

                let amp = v.env * v.attack_env * v.velocity;
                let bi = (v.bus as usize).min(NUM_BUSES - 1);

                let (sl, sr) = match v.bus {
                    0 => {
                        // Bus 0: Suitcase Rhodes FM Tine EP
                        v.tine_env *= v.tine_step;
                        v.bright_env *= v.bright_step;
                        let dp = v.dp;
                        v.phase1 = wrap_phase(v.phase1 + dp);
                        v.phase2 = wrap_phase(v.phase2 + dp * 2.0);
                        v.phase_detune = wrap_phase(v.phase_detune + dp * 1.0014);
                        v.phase_tine = wrap_phase(v.phase_tine + v.dp_aux);

                        let fm_index = (0.35 + 1.15 * v.velocity) * v.tine_env;
                        let body = (v.phase1 + fm_index * v.phase_tine.sin()).sin();
                        let chorus = 0.22 * v.phase_detune.sin();
                        let warm2 = (0.16 * v.velocity * v.bright_env) * v.phase2.sin();
                        let sample = (body + chorus + warm2) * 0.26 * amp;
                        (sample * v.pan_l * trem_l, sample * v.pan_r * trem_r)
                    }
                    1 => {
                        // Bus 1: Warm Acoustic Grand Piano
                        v.tine_env *= v.tine_step;
                        v.bright_env *= v.bright_step;
                        let dp = v.dp;
                        v.phase1 = wrap_phase(v.phase1 + dp);
                        v.phase2 = wrap_phase(v.phase2 + dp * 2.0005);
                        v.phase3 = wrap_phase(v.phase3 + dp * 3.0012);
                        v.phase_detune = wrap_phase(v.phase_detune + dp * 0.9988);
                        v.phase_tine = wrap_phase(v.phase_tine + dp * 4.002);

                        let h1 = 0.58 * v.phase1.sin() + 0.24 * v.phase_detune.sin();
                        let h2 = (0.28 * (0.45 + 0.55 * v.bright_env)) * v.phase2.sin();
                        let h3 = (0.14 * v.velocity * v.bright_env) * v.phase3.sin();
                        let h4 = (0.10 * v.velocity * v.tine_env) * v.phase_tine.sin();
                        let sample = (h1 + h2 + h3 + h4) * 0.30 * amp;
                        (sample * v.pan_l, sample * v.pan_r)
                    }
                    2 => {
                        // Bus 2: Plucked Acoustic Upright Bass
                        v.tine_env *= v.tine_step;
                        v.bright_env *= v.bright_step;
                        if v.dp > v.dp_floor {
                            v.dp = v.dp_floor + (v.dp - v.dp_floor) * v.dp_sweep_mul;
                        }
                        v.phase1 = wrap_phase(v.phase1 + v.dp);
                        v.phase2 = wrap_phase(v.phase2 + v.dp * 2.0);
                        v.phase3 = wrap_phase(v.phase3 + v.dp * 3.0);

                        let raw = 0.72 * v.phase1.sin()
                            + (0.34 * (0.35 + 0.65 * v.bright_env)) * v.phase2.sin()
                            + (0.14 * v.bright_env) * v.phase3.sin()
                            + (0.28 * v.tine_env) * noise;
                        v.lp_state += v.lp_alpha * (raw - v.lp_state);
                        let sample = v.lp_state * 0.52 * amp;
                        (sample * v.pan_l, sample * v.pan_r)
                    }
                    3 => {
                        // Bus 3: Brush & Ride Jazz Drums
                        v.tine_env *= v.tine_step;
                        v.bright_env *= v.bright_step;
                        let sample = match v.drum_kind {
                            DrumKind::Kick => {
                                if v.dp > v.dp_floor {
                                    v.dp = v.dp_floor + (v.dp - v.dp_floor) * v.dp_sweep_mul;
                                }
                                v.phase1 = wrap_phase(v.phase1 + v.dp);
                                let raw = v.phase1.sin() + 0.30 * v.tine_env * noise;
                                v.lp_state += v.lp_alpha * (raw - v.lp_state);
                                (0.72 * v.phase1.sin() + 0.35 * v.lp_state) * 0.58 * amp
                            }
                            DrumKind::Snare => {
                                v.phase1 = wrap_phase(v.phase1 + v.dp);
                                // Bandpass SVF for airy brush/snare wire sizzle
                                let high = noise - v.svf1_low - 0.65 * v.svf1_band;
                                v.svf1_band += v.svf1_f * high;
                                v.svf1_low += v.svf1_f * v.svf1_band;
                                (0.28 * v.tine_env * v.phase1.sin() + 0.68 * v.svf1_band)
                                    * 0.48
                                    * amp
                            }
                            DrumKind::HiHatClosed | DrumKind::HiHatOpen => {
                                v.phase1 = wrap_phase(v.phase1 + v.dp);
                                v.phase2 = wrap_phase(v.phase2 + v.dp_aux);
                                // One-pole high-pass noise + metallic ring
                                let hp = 0.82 * (v.hp_state + noise - v.hp_prev_in);
                                v.hp_prev_in = noise;
                                v.hp_state = hp;
                                let metal = 0.25 * (v.phase1.sin() * v.phase2.sin());
                                (0.70 * hp + metal) * 0.34 * amp
                            }
                            DrumKind::Ride => {
                                v.phase1 = wrap_phase(v.phase1 + v.dp);
                                v.phase2 = wrap_phase(v.phase2 + v.dp_aux);
                                v.phase3 = wrap_phase(v.phase3 + v.dp * 1.49);
                                let hp = 0.86 * (v.hp_state + noise - v.hp_prev_in);
                                v.hp_prev_in = noise;
                                v.hp_state = hp;
                                let bell = 0.32 * v.phase1.sin()
                                    + 0.24 * v.phase2.sin()
                                    + 0.18 * v.phase3.sin();
                                let ping = 0.45 * v.tine_env * (v.phase2.sin() + 0.5 * hp);
                                (bell * (0.45 + 0.55 * v.bright_env) + 0.38 * hp + ping)
                                    * 0.30
                                    * amp
                            }
                        };
                        (sample * v.pan_l, sample * v.pan_r)
                    }
                    4 => {
                        // Bus 4: Warm Hollowbody Archtop Jazz Guitar
                        v.tine_env *= v.tine_step;
                        v.bright_env *= v.bright_step;
                        let dp = v.dp;
                        v.phase1 = wrap_phase(v.phase1 + dp);
                        v.phase2 = wrap_phase(v.phase2 + dp * 2.0);
                        v.phase3 = wrap_phase(v.phase3 + dp * 3.0);
                        let raw = 0.62 * v.phase1.sin()
                            + (0.30 * (0.35 + 0.65 * v.bright_env)) * v.phase2.sin()
                            + (0.16 * v.bright_env) * v.phase3.sin()
                            + (0.20 * v.tine_env) * noise;
                        v.lp_state += v.lp_alpha * (raw - v.lp_state);
                        let sample = v.lp_state * 0.36 * amp;
                        (sample * v.pan_l, sample * v.pan_r)
                    }
                    _ => {
                        // Bus 5: 5-Horn Brass/Reed Dual-Formant Section
                        v.tine_env *= v.tine_step;
                        v.bright_env *= v.bright_step;
                        v.vib_phase = wrap_phase(v.vib_phase + v.vib_inc);
                        let vib = 1.0 + 0.0055 * v.vib_phase.sin() * (1.0 - v.tine_env);
                        let dp = v.dp * vib;
                        v.phase1 = wrap_phase(v.phase1 + dp);
                        v.phase2 = wrap_phase(v.phase2 + dp * 2.0);
                        v.phase3 = wrap_phase(v.phase3 + dp * 3.0);
                        v.phase_detune = wrap_phase(v.phase_detune + dp * 4.0);

                        let src = 0.48 * v.phase1.sin()
                            + 0.30 * v.phase2.sin()
                            + (0.22 * v.bright_env) * v.phase3.sin()
                            + (0.12 * v.bright_env) * v.phase_detune.sin()
                            + (0.16 * v.tine_env) * noise;

                        // Dual SVF formant resonators (woody sax throat ~760Hz + brass bell ~1780Hz)
                        let h1 = src - v.svf1_low - 0.55 * v.svf1_band;
                        v.svf1_band += v.svf1_f * h1;
                        v.svf1_low += v.svf1_f * v.svf1_band;

                        let h2 = src - v.svf2_low - 0.60 * v.svf2_band;
                        v.svf2_band += v.svf2_f * h2;
                        v.svf2_low += v.svf2_f * v.svf2_band;

                        let sample = (0.42 * src + 0.48 * v.svf1_band + 0.28 * v.svf2_band)
                            * 0.32
                            * amp;
                        (sample * v.pan_l, sample * v.pan_r)
                    }
                };

                bus_l[bi] += sl;
                bus_r[bi] += sr;
            }

            let mut acc_l = 0.0_f32;
            let mut acc_r = 0.0_f32;
            for b in 0..NUM_BUSES {
                let mix = &self.buses[b];
                if mix.muted || mix.gain <= 0.0 {
                    continue;
                }
                let gl = bus_l[b] * mix.gain * (mix.pan_l * 2.0).min(1.35);
                let gr = bus_r[b] * mix.gain * (mix.pan_r * 2.0).min(1.35);
                let pk = gl.abs().max(gr.abs());
                if pk > block_peaks[b] {
                    block_peaks[b] = pk;
                }
                acc_l += gl;
                acc_r += gr;
            }

            self.out_left[i] = soft_limit(acc_l);
            self.out_right[i] = soft_limit(acc_r);
        }

        for (b, &pk) in block_peaks.iter().enumerate() {
            let clamped = pk.min(1.0);
            if clamped > self.buses[b].peak {
                self.buses[b].peak = clamped;
            }
        }

        // Re-normalize tremolo phasor once per block to prevent long-session drift
        let norm2 = self.trem_re * self.trem_re + self.trem_im * self.trem_im;
        if norm2 > 0.0 {
            let inv_norm = 1.0 / norm2.sqrt();
            self.trem_re *= inv_norm;
            self.trem_im *= inv_norm;
        }
    }

    pub fn out_left(&self) -> &[f32; MAX_FRAMES] {
        &self.out_left
    }

    pub fn out_right(&self) -> &[f32; MAX_FRAMES] {
        &self.out_right
    }
}

impl Default for SynthEngine {
    fn default() -> Self {
        Self::new()
    }
}

fn classify_drum_note(tag: u32, freq_hz: f32) -> DrumKind {
    let key = if (35..=81).contains(&tag) {
        tag
    } else {
        let est = (69.0 + 12.0 * (freq_hz / 440.0).log2()).round();
        if est.is_finite() {
            est.clamp(0.0, 127.0) as u32
        } else {
            51
        }
    };
    match key {
        35 | 36 => DrumKind::Kick,
        37..=40 => DrumKind::Snare,
        42 | 44 => DrumKind::HiHatClosed,
        46 => DrumKind::HiHatOpen,
        _ => DrumKind::Ride,
    }
}

#[inline]
fn wrap_phase(p: f32) -> f32 {
    if p >= TAU {
        p - TAU * (p / TAU).floor()
    } else {
        p
    }
}

#[inline]
fn soft_limit(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    let y = x / (1.0 + 0.42 * x.abs());
    y.clamp(-0.98, 0.98)
}

// Single-threaded WASM AudioWorklet global instance + C-ABI exports
static mut ENGINE: SynthEngine = SynthEngine::new();

#[no_mangle]
pub extern "C" fn init(sample_rate: f32) {
    unsafe {
        (*core::ptr::addr_of_mut!(ENGINE)).init(sample_rate);
    }
}

#[no_mangle]
pub extern "C" fn note_on(midi: u32, velocity: f32) {
    unsafe {
        (*core::ptr::addr_of_mut!(ENGINE)).note_on(midi, velocity);
    }
}

#[no_mangle]
pub extern "C" fn note_on_hz(voice_tag: u32, freq_hz: f32, velocity: f32) {
    unsafe {
        (*core::ptr::addr_of_mut!(ENGINE)).note_on_hz(voice_tag, freq_hz, velocity);
    }
}

#[no_mangle]
pub extern "C" fn note_off(midi_or_tag: u32) {
    unsafe {
        (*core::ptr::addr_of_mut!(ENGINE)).note_off(midi_or_tag);
    }
}

#[no_mangle]
pub extern "C" fn set_sustain(down: u32) {
    unsafe {
        (*core::ptr::addr_of_mut!(ENGINE)).set_sustain(down != 0);
    }
}

#[no_mangle]
pub extern "C" fn set_patch(patch_id: u32) {
    unsafe {
        (*core::ptr::addr_of_mut!(ENGINE)).set_patch(patch_id);
    }
}

#[no_mangle]
pub extern "C" fn panic() {
    unsafe {
        (*core::ptr::addr_of_mut!(ENGINE)).panic();
    }
}

#[no_mangle]
pub extern "C" fn out_left_ptr() -> *const f32 {
    unsafe { (*core::ptr::addr_of!(ENGINE)).out_left().as_ptr() }
}

#[no_mangle]
pub extern "C" fn out_right_ptr() -> *const f32 {
    unsafe { (*core::ptr::addr_of!(ENGINE)).out_right().as_ptr() }
}

#[no_mangle]
pub extern "C" fn process(frames: u32) {
    unsafe {
        (*core::ptr::addr_of_mut!(ENGINE)).process(frames);
    }
}

// --- v2 6-Bus Multi-Instrument + Sample-Accurate Scheduler C-ABI Exports ---

#[no_mangle]
pub extern "C" fn bus_note_on(bus: u32, midi: u32, vel: f32) {
    unsafe {
        (*core::ptr::addr_of_mut!(ENGINE)).bus_note_on(bus, midi, vel);
    }
}

#[no_mangle]
pub extern "C" fn bus_note_on_hz(bus: u32, tag: u32, hz: f32, vel: f32) {
    unsafe {
        (*core::ptr::addr_of_mut!(ENGINE)).bus_note_on_hz(bus, tag, hz, vel);
    }
}

#[no_mangle]
pub extern "C" fn bus_note_off(bus: u32, tag: u32) {
    unsafe {
        (*core::ptr::addr_of_mut!(ENGINE)).bus_note_off(bus, tag);
    }
}

#[no_mangle]
pub extern "C" fn set_bus_mix(bus: u32, gain: f32, pan: f32, muted: u32) {
    unsafe {
        (*core::ptr::addr_of_mut!(ENGINE)).set_bus_mix(bus, gain, pan, muted != 0);
    }
}

#[no_mangle]
pub extern "C" fn schedule_bus_note_hz(
    bus: u32,
    tag: u32,
    hz: f32,
    vel: f32,
    delay_frames: u32,
    duration_frames: u32,
) {
    unsafe {
        (*core::ptr::addr_of_mut!(ENGINE)).schedule_bus_note_hz(
            bus,
            tag,
            hz,
            vel,
            delay_frames,
            duration_frames,
        );
    }
}

#[no_mangle]
pub extern "C" fn clear_schedule() {
    unsafe {
        (*core::ptr::addr_of_mut!(ENGINE)).clear_schedule();
    }
}

#[no_mangle]
pub extern "C" fn bus_peak(bus: u32) -> f32 {
    unsafe { (*core::ptr::addr_of!(ENGINE)).bus_peak(bus) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_clean_non_silent_non_clipping_stereo_both_patches_and_microtonal() {
        let mut eng = SynthEngine::new();
        eng.init(48000.0);

        for patch in [0u32, 1u32] {
            eng.panic();
            eng.set_patch(patch);
            eng.note_on(60, 0.85);
            eng.note_on_hz(1001, 261.6256 * 1.25, 0.80);
            eng.note_on(67, 0.78);
            eng.note_on(71, 0.75);
            eng.note_on(74, 0.72);

            let mut max_abs = 0.0_f32;
            let mut sum_sq = 0.0_f64;
            for _ in 0..20 {
                eng.process(128);
                for (&l, &r) in eng.out_left().iter().zip(eng.out_right().iter()) {
                    assert!(l.is_finite() && r.is_finite(), "NaN/Inf in audio buffer");
                    assert!(l.abs() <= 1.0 && r.abs() <= 1.0, "clipping detected: {l}, {r}");
                    max_abs = max_abs.max(l.abs()).max(r.abs());
                    sum_sq += (l as f64) * (l as f64) + (r as f64) * (r as f64);
                }
            }
            assert!(max_abs > 0.05, "patch {patch} produced silence (max={max_abs})");
            assert!(sum_sq > 1.0, "patch {patch} energy too low: {sum_sq}");
        }

        // Verify sustain pedal holds released note until lifted, then decays cleanly
        eng.panic();
        eng.set_sustain(true);
        eng.note_on(64, 0.9);
        eng.note_off(64);
        for _ in 0..10 {
            eng.process(128);
        }
        let held_peak = eng.out_left().iter().map(|x| x.abs()).fold(0.0_f32, f32::max);
        assert!(held_peak > 0.02, "sustain pedal must keep note ringing");

        eng.set_sustain(false);
        for _ in 0..300 {
            eng.process(128);
        }
        let released_peak = eng.out_left().iter().map(|x| x.abs()).fold(0.0_f32, f32::max);
        assert!(released_peak < 0.01, "note must decay after sustain release, got {released_peak}");
    }

    #[test]
    fn all_six_buses_render_clean_bounded_audio_and_bus_peaks() {
        let mut eng = SynthEngine::new();
        eng.init(44100.0);

        let bus_midis = [60u32, 64, 40, 51, 55, 69];
        for (bus, &midi) in bus_midis.iter().enumerate() {
            eng.panic();
            if bus == 3 {
                // Trigger kick, snare, hi-hat, and ride on bus 3
                for drum in [36u32, 38, 42, 51] {
                    eng.bus_note_on(3, drum, 0.85);
                }
            } else {
                eng.bus_note_on(bus as u32, midi, 0.85);
            }
            let mut peak_seen = 0.0_f32;
            for _ in 0..25 {
                eng.process(128);
                for (&l, &r) in eng.out_left().iter().zip(eng.out_right().iter()) {
                    assert!(l.is_finite() && r.is_finite(), "bus {bus} emitted NaN/Inf");
                    assert!(l.abs() <= 1.0 && r.abs() <= 1.0, "bus {bus} clipped");
                }
                peak_seen = peak_seen.max(eng.bus_peak(bus as u32));
            }
            assert!(
                peak_seen > 0.02,
                "bus {bus} peak too quiet: {peak_seen}"
            );
            // Other inactive buses must report 0.0 peak
            for other in 0..NUM_BUSES {
                if other != bus {
                    assert_eq!(eng.bus_peak(other as u32), 0.0);
                }
            }
        }
    }

    #[test]
    fn sample_accurate_scheduler_auto_release_clear_and_bus_mute() {
        let mut eng = SynthEngine::new();
        eng.init(44100.0);

        // Schedule a Rhodes note starting at exact frame 64, lasting 256 frames
        eng.schedule_bus_note_hz(0, 777, 440.0, 0.9, 64, 256);
        eng.process(128);

        // First 64 samples MUST be exact silence before delay_frames expires!
        for i in 0..64 {
            assert_eq!(eng.out_left()[i], 0.0, "sample {i} fired early");
            assert_eq!(eng.out_right()[i], 0.0);
        }
        // Samples 66..128 MUST have non-zero audio!
        let post_peak = eng.out_left()[66..128]
            .iter()
            .map(|x| x.abs())
            .fold(0.0_f32, f32::max);
        assert!(post_peak > 0.01, "scheduled note did not fire at frame 64");

        // Let auto-note-off trigger at frame 320 and decay to silence
        for _ in 0..260 {
            eng.process(128);
        }
        let after_decay = eng.out_left().iter().map(|x| x.abs()).fold(0.0_f32, f32::max);
        assert!(after_decay < 0.005, "scheduled auto-release failed: {after_decay}");

        // Verify clear_schedule prevents future events from firing
        eng.panic();
        eng.schedule_bus_note_hz(1, 888, 523.25, 0.9, 200, 400);
        eng.clear_schedule();
        for _ in 0..5 {
            eng.process(128);
            assert!(eng.out_left().iter().all(|&x| x == 0.0));
        }

        // Verify set_bus_mix mute silences output and pan steers stereo
        eng.panic();
        eng.set_bus_mix(4, 1.0, 1.0, false); // hard right pan on Guitar bus
        eng.bus_note_on(4, 60, 0.9);
        eng.process(128);
        let l_rms: f32 = eng.out_left().iter().map(|x| x * x).sum();
        let r_rms: f32 = eng.out_right().iter().map(|x| x * x).sum();
        assert!(r_rms > l_rms * 2.0, "hard-right pan failed: L={l_rms}, R={r_rms}");

        eng.set_bus_mix(4, 1.0, 0.0, true); // mute bus 4
        eng.process(128);
        assert!(eng.out_left().iter().all(|&x| x == 0.0));
        assert!(eng.out_right().iter().all(|&x| x == 0.0));
    }

    #[test]
    fn clock_wraparound_nan_inputs_and_32_voice_polyphony_are_safe() {
        let mut eng = SynthEngine::new();
        eng.init(f32::NAN);
        eng.init(0.0);
        eng.init(44100.0);

        // Force clock wrap-around while stealing voices across all 32 slots
        eng.clock = u64::MAX - 4;
        for i in 0..48u32 {
            eng.bus_note_on(i % 6, 36 + (i % 40), 0.75);
        }
        // Invalid frequency & velocity inputs must be ignored safely
        eng.bus_note_on_hz(0, 999, f32::NAN, 0.8);
        eng.bus_note_on_hz(2, 998, 0.0, 0.8);
        eng.bus_note_on_hz(5, 997, 440.0, f32::NAN);
        eng.set_bus_mix(0, f32::NAN, f32::INFINITY, false);

        for _ in 0..8 {
            eng.process(128);
            for (&l, &r) in eng.out_left().iter().zip(eng.out_right().iter()) {
                assert!(l.is_finite() && r.is_finite());
                assert!(l.abs() <= 1.0 && r.abs() <= 1.0);
            }
        }
    }
}
