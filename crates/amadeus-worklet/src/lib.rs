//! Minimal zero-allocation C-ABI Rust -> WASM real-time polyphonic `AudioWorklet` synthesizer.
//!
//! 16-voice polyphony, two lush zero-asset patches:
//! - Patch `0`: Suitcase Rhodes FM Tine Electric Piano (with velocity bark & stereo tremolo)
//! - Patch `1`: Warm Acoustic Grand Piano (multi-partial decay, unison string chorus, key stereo spread)
//!
//! Supports standard 12-TET (`note_on`) and exact microtonal frequencies (`note_on_hz`),
//! CC64 sustain pedal (`set_sustain`), and zero-COOP/COEP `MessagePort` WASM instantiation.

use core::f32::consts::TAU;

pub const MAX_VOICES: usize = 16;
pub const MAX_FRAMES: usize = 128;

#[derive(Clone, Copy)]
struct Voice {
    active: bool,
    held: bool,
    sustained: bool,
    tag: u32,
    age: u64,
    velocity: f32,
    phase1: f32,
    phase2: f32,
    phase3: f32,
    phase_detune: f32,
    phase_tine: f32,
    dp: f32,
    dp_tine_ep: f32,
    decay_sustain_ep: f32,
    decay_release_ep: f32,
    tine_step_ep: f32,
    bright_step_ep: f32,
    decay_sustain_piano: f32,
    decay_release_piano: f32,
    tine_step_piano: f32,
    bright_step_piano: f32,
    env: f32,
    tine_env: f32,
    bright_env: f32,
    attack_env: f32,
    releasing: bool,
    pan_l: f32,
    pan_r: f32,
}

impl Voice {
    const fn empty() -> Self {
        Self {
            active: false,
            held: false,
            sustained: false,
            tag: 0,
            age: 0,
            velocity: 0.0,
            phase1: 0.0,
            phase2: 0.0,
            phase3: 0.0,
            phase_detune: 0.0,
            phase_tine: 0.0,
            dp: 0.0,
            dp_tine_ep: 0.0,
            decay_sustain_ep: 0.9999,
            decay_release_ep: 0.999,
            tine_step_ep: 0.999,
            bright_step_ep: 0.999,
            decay_sustain_piano: 0.9999,
            decay_release_piano: 0.999,
            tine_step_piano: 0.999,
            bright_step_piano: 0.999,
            env: 0.0,
            tine_env: 0.0,
            bright_env: 0.0,
            attack_env: 0.0,
            releasing: false,
            pan_l: 0.5,
            pan_r: 0.5,
        }
    }
}

/// Self-contained zero-allocation polyphonic synthesizer state.
pub struct SynthEngine {
    sample_rate: f32,
    inv_sr: f32,
    patch: u32, // 0 = Rhodes EP, 1 = Warm Piano
    sustain_down: bool,
    clock: u64,
    trem_re: f32,
    trem_im: f32,
    trem_step_re: f32,
    trem_step_im: f32,
    voices: [Voice; MAX_VOICES],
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
            trem_re: 1.0,
            trem_im: 0.0,
            trem_step_re: 1.0,
            trem_step_im: 0.0,
            voices: [Voice::empty(); MAX_VOICES],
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

    pub fn panic(&mut self) {
        self.sustain_down = false;
        for v in &mut self.voices {
            *v = Voice::empty();
        }
        self.out_left = [0.0; MAX_FRAMES];
        self.out_right = [0.0; MAX_FRAMES];
    }

    pub fn note_on(&mut self, midi: u32, velocity: f32) {
        let m = midi.min(127);
        let freq_hz = 440.0 * 2.0_f32.powf((m as f32 - 69.0) / 12.0);
        self.note_on_hz(m, freq_hz, velocity);
    }

    pub fn note_on_hz(&mut self, voice_tag: u32, freq_hz: f32, velocity: f32) {
        if !freq_hz.is_finite() || freq_hz <= 10.0 || freq_hz > 16000.0 {
            return;
        }
        let vel = if velocity.is_finite() {
            velocity.clamp(0.0, 1.0)
        } else {
            0.75
        };
        if vel <= 0.001 {
            self.note_off(voice_tag);
            return;
        }

        // Reuse existing voice with same tag, or first inactive, or steal quietest/oldest
        let mut slot = None;
        for (i, v) in self.voices.iter().enumerate() {
            if v.active && v.tag == voice_tag {
                slot = Some(i);
                break;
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
        // Gentle key-position stereo imaging (-0.42 bass .. +0.42 treble)
        let log_pos = ((freq_hz / 261.6256).log2() / 3.5).clamp(-1.0, 1.0);
        let pan = log_pos * 0.42;
        let pan_r = 0.5 * (1.0 + pan);
        let pan_l = 1.0 - pan_r;

        // Precompute pitch-dependent phase increments & exponential envelope steps once per note
        let inv_sr = self.inv_sr;
        let dp = TAU * freq_hz * inv_sr;
        let tine_mult = if freq_hz * 7.0 < self.sample_rate * 0.42 {
            7.0
        } else {
            3.0
        };
        let pitch_scale = (freq_hz / 261.6256).sqrt().clamp(0.55, 2.6);

        self.voices[idx] = Voice {
            active: true,
            held: true,
            sustained: false,
            tag: voice_tag,
            age: self.clock,
            velocity: vel,
            phase1: 0.0,
            phase2: 0.0,
            phase3: 0.0,
            phase_detune: 0.0,
            phase_tine: 0.0,
            dp,
            dp_tine_ep: dp * tine_mult,
            decay_sustain_ep: (-inv_sr * 0.72 * pitch_scale).exp(),
            decay_release_ep: (-inv_sr * 9.5).exp(),
            tine_step_ep: (-inv_sr * (14.0 + 6.0 * pitch_scale)).exp(),
            bright_step_ep: (-inv_sr * 3.8).exp(),
            decay_sustain_piano: (-inv_sr * 1.05 * pitch_scale).exp(),
            decay_release_piano: (-inv_sr * 13.0).exp(),
            tine_step_piano: (-inv_sr * (18.0 * pitch_scale)).exp(),
            bright_step_piano: (-inv_sr * (2.6 * pitch_scale)).exp(),
            env: 0.0,
            tine_env: 1.0,
            bright_env: 1.0,
            attack_env: 0.0,
            releasing: false,
            pan_l,
            pan_r,
        };
    }

    pub fn note_off(&mut self, midi_or_tag: u32) {
        for v in &mut self.voices {
            if v.active && v.tag == midi_or_tag {
                v.held = false;
                if self.sustain_down {
                    v.sustained = true;
                } else {
                    v.releasing = true;
                }
            }
        }
    }

    pub fn process(&mut self, frames: u32) {
        let n = (frames as usize).min(MAX_FRAMES);
        for i in 0..n {
            self.out_left[i] = 0.0;
            self.out_right[i] = 0.0;
        }

        let is_piano = self.patch != 0;
        let atk_rate = if is_piano {
            520.0 * self.inv_sr
        } else {
            360.0 * self.inv_sr
        };

        // Ensure tremolo step is initialized even if `process` is called before `init`
        if self.trem_step_im == 0.0 {
            let trem_inc = TAU * 4.2 * self.inv_sr;
            self.trem_step_re = trem_inc.cos();
            self.trem_step_im = trem_inc.sin();
        }

        for i in 0..n {
            let next_re = self.trem_re * self.trem_step_re - self.trem_im * self.trem_step_im;
            let next_im = self.trem_re * self.trem_step_im + self.trem_im * self.trem_step_re;
            self.trem_re = next_re;
            self.trem_im = next_im;
            let trem = next_im;
            let trem_l = 1.0 + 0.16 * trem;
            let trem_r = 1.0 - 0.16 * trem;

            let mut acc_l = 0.0_f32;
            let mut acc_r = 0.0_f32;

            if !is_piano {
                // Patch 0: Rhodes FM Tine EP (zero exp()/sqrt() per sample)
                for v in &mut self.voices {
                    if !v.active {
                        continue;
                    }
                    if v.attack_env < 1.0 {
                        v.attack_env = (v.attack_env + atk_rate).min(1.0);
                    }
                    let decay_coeff = if v.releasing {
                        v.decay_release_ep
                    } else {
                        v.decay_sustain_ep
                    };
                    if v.env == 0.0 && !v.releasing {
                        v.env = 1.0;
                    } else {
                        v.env *= decay_coeff;
                    }
                    if v.env < 1e-4 {
                        v.active = false;
                        continue;
                    }

                    let amp = v.env * v.attack_env * v.velocity;
                    let dp = v.dp;
                    v.tine_env *= v.tine_step_ep;
                    v.bright_env *= v.bright_step_ep;

                    v.phase1 = wrap_phase(v.phase1 + dp);
                    v.phase2 = wrap_phase(v.phase2 + dp * 2.0);
                    v.phase_detune = wrap_phase(v.phase_detune + dp * 1.0014);
                    v.phase_tine = wrap_phase(v.phase_tine + v.dp_tine_ep);

                    let fm_index = (0.35 + 1.15 * v.velocity) * v.tine_env;
                    let body = (v.phase1 + fm_index * v.phase_tine.sin()).sin();
                    let chorus = 0.22 * v.phase_detune.sin();
                    let warm2 = (0.16 * v.velocity * v.bright_env) * v.phase2.sin();
                    let sample = (body + chorus + warm2) * 0.26 * amp;

                    acc_l += sample * v.pan_l * trem_l;
                    acc_r += sample * v.pan_r * trem_r;
                }
            } else {
                // Patch 1: Warm Acoustic Piano (zero exp()/sqrt() per sample)
                for v in &mut self.voices {
                    if !v.active {
                        continue;
                    }
                    if v.attack_env < 1.0 {
                        v.attack_env = (v.attack_env + atk_rate).min(1.0);
                    }
                    let decay_coeff = if v.releasing {
                        v.decay_release_piano
                    } else {
                        v.decay_sustain_piano
                    };
                    if v.env == 0.0 && !v.releasing {
                        v.env = 1.0;
                    } else {
                        v.env *= decay_coeff;
                    }
                    if v.env < 1e-4 {
                        v.active = false;
                        continue;
                    }

                    let amp = v.env * v.attack_env * v.velocity;
                    let dp = v.dp;
                    v.tine_env *= v.tine_step_piano;
                    v.bright_env *= v.bright_step_piano;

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

                    acc_l += sample * v.pan_l;
                    acc_r += sample * v.pan_r;
                }
            }

            self.out_left[i] = soft_limit(acc_l);
            self.out_right[i] = soft_limit(acc_r);
        }

        // Periodically re-normalize tremolo phasor to prevent long-session drift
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
    let y = x / (1.0 + 0.45 * x.abs());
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
            // Play a lush Cmaj9 chord + microtonal 5-limit JI E4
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
    fn clock_wraparound_nan_inputs_and_mid_note_patch_toggle_are_safe() {
        let mut eng = SynthEngine::new();
        eng.init(f32::NAN);
        eng.init(0.0);
        eng.init(44100.0);

        // Force clock wrap-around while stealing voices across all 16 slots
        eng.clock = u64::MAX - 4;
        for i in 0..24u32 {
            eng.note_on(48 + (i % 24), 0.75);
        }
        // Invalid frequency & velocity inputs must be ignored safely
        eng.note_on_hz(999, f32::NAN, 0.8);
        eng.note_on_hz(998, 0.0, 0.8);
        eng.note_on_hz(997, 440.0, f32::NAN);

        eng.process(128);
        eng.set_patch(1);
        eng.process(128);
        eng.set_patch(0);
        eng.process(128);
        for (&l, &r) in eng.out_left().iter().zip(eng.out_right().iter()) {
            assert!(l.is_finite() && r.is_finite());
            assert!(l.abs() <= 1.0 && r.abs() <= 1.0);
        }
    }
}
