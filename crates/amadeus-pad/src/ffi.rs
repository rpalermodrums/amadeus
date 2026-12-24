use std::ffi::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;

use crate::{PadEngine, VoicingSlot};

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AmadeusPadState {
    pub tonal_center: i32,
    pub octave: i32,
    pub velocity: i32,
    pub chord_degree: i32,
    pub chord_is_seventh: bool,
}

impl Default for AmadeusPadState {
    fn default() -> Self {
        Self {
            tonal_center: 0,
            octave: 3,
            velocity: 100,
            chord_degree: 0,
            chord_is_seventh: true,
        }
    }
}

/// Writes a valid UTF-8 prefix of `s` into `dst` (up to `cap - 1` bytes without splitting a
/// multi-byte UTF-8 codepoint) and always appends a trailing NUL byte when `dst` is non-null
/// and `cap > 0`.
///
/// # Safety
/// If `dst` is non-null and `cap > 0`, `dst` must be valid for writes of `cap` bytes.
unsafe fn write_cstr(dst: *mut c_char, cap: usize, s: &str) {
    if dst.is_null() || cap == 0 {
        return;
    }
    let bytes = s.as_bytes();
    let mut n = bytes.len().min(cap - 1);
    while n > 0 && !s.is_char_boundary(n) {
        n -= 1;
    }
    // SAFETY: Caller guarantees `dst` is valid for `cap` bytes (`n + 1 <= cap`),
    // and `s` resides in a distinct Rust allocation so regions do not overlap.
    unsafe {
        if n > 0 {
            ptr::copy_nonoverlapping(bytes.as_ptr(), dst.cast::<u8>(), n);
        }
        *dst.add(n) = 0;
    }
}

/// Allocates a new [`PadEngine`] on the heap. Free with [`amadeus_pad_free`].
#[no_mangle]
pub extern "C" fn amadeus_pad_new() -> *mut PadEngine {
    catch_unwind(|| Box::into_raw(Box::new(PadEngine::new()))).unwrap_or(ptr::null_mut())
}

/// Frees a [`PadEngine`] returned by [`amadeus_pad_new`]. Passing null is a no-op.
///
/// # Safety
/// `engine` must either be null or a valid, uniquely-owned pointer returned by
/// [`amadeus_pad_new`] that has not yet been freed.
#[no_mangle]
pub unsafe extern "C" fn amadeus_pad_free(engine: *mut PadEngine) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !engine.is_null() {
            // SAFETY: Caller upholds unique ownership from `amadeus_pad_new`.
            unsafe {
                drop(Box::from_raw(engine));
            }
        }
    }));
}

/// Transposes the tonal center by `delta` semitones modulo 12.
///
/// # Safety
/// `engine` must either be null or a valid exclusive pointer to a [`PadEngine`].
#[no_mangle]
pub unsafe extern "C" fn amadeus_pad_transpose(engine: *mut PadEngine, delta: i32) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Caller guarantees `engine` is null or a valid exclusive pointer.
        if let Some(e) = unsafe { engine.as_mut() } {
            let wrapped = delta.rem_euclid(12) as i16;
            e.transpose_semitone(wrapped);
        }
    }));
}

/// Shifts the base octave by `delta`, clamped to `0..=7`.
///
/// # Safety
/// `engine` must either be null or a valid exclusive pointer to a [`PadEngine`].
#[no_mangle]
pub unsafe extern "C" fn amadeus_pad_shift_octave(engine: *mut PadEngine, delta: i32) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Caller guarantees `engine` is null or a valid exclusive pointer.
        if let Some(e) = unsafe { engine.as_mut() } {
            let clamped = delta.clamp(-128, 128) as i16;
            e.shift_octave(clamped);
        }
    }));
}

/// Shifts MIDI velocity by `delta`, clamped to `1..=127`.
///
/// # Safety
/// `engine` must either be null or a valid exclusive pointer to a [`PadEngine`].
#[no_mangle]
pub unsafe extern "C" fn amadeus_pad_shift_velocity(engine: *mut PadEngine, delta: i32) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Caller guarantees `engine` is null or a valid exclusive pointer.
        if let Some(e) = unsafe { engine.as_mut() } {
            let clamped = delta.clamp(-256, 256) as i16;
            e.shift_velocity(clamped);
        }
    }));
}

/// Cycles the active scale by `delta` steps across [`crate::SCALE_NAMES`].
///
/// # Safety
/// `engine` must either be null or a valid exclusive pointer to a [`PadEngine`].
#[no_mangle]
pub unsafe extern "C" fn amadeus_pad_cycle_scale(engine: *mut PadEngine, delta: i32) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Caller guarantees `engine` is null or a valid exclusive pointer.
        if let Some(e) = unsafe { engine.as_mut() } {
            e.cycle_scale(delta);
        }
    }));
}

/// Cycles the active diatonic chord degree by `delta` steps.
///
/// # Safety
/// `engine` must either be null or a valid exclusive pointer to a [`PadEngine`].
#[no_mangle]
pub unsafe extern "C" fn amadeus_pad_cycle_chord(engine: *mut PadEngine, delta: i32) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Caller guarantees `engine` is null or a valid exclusive pointer.
        if let Some(e) = unsafe { engine.as_mut() } {
            e.cycle_chord_degree(delta);
        }
    }));
}

/// Toggles between 7th-chord and triad voicings.
///
/// # Safety
/// `engine` must either be null or a valid exclusive pointer to a [`PadEngine`].
#[no_mangle]
pub unsafe extern "C" fn amadeus_pad_toggle_seventh(engine: *mut PadEngine) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Caller guarantees `engine` is null or a valid exclusive pointer.
        if let Some(e) = unsafe { engine.as_mut() } {
            e.toggle_seventh();
        }
    }));
}

/// Sets both the tonal center (`tonal_center` mod 12) and scale index (`scale_index` mod len).
///
/// # Safety
/// `engine` must either be null or a valid exclusive pointer to a [`PadEngine`].
#[no_mangle]
pub unsafe extern "C" fn amadeus_pad_set_key_and_scale(
    engine: *mut PadEngine,
    tonal_center: i32,
    scale_index: usize,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Caller guarantees `engine` is null or a valid exclusive pointer.
        if let Some(e) = unsafe { engine.as_mut() } {
            e.set_key_and_scale(tonal_center, scale_index);
        }
    }));
}

/// Reads a snapshot of the engine state (returns [`AmadeusPadState::default`] if `engine` is null).
///
/// # Safety
/// `engine` must either be null or a valid shared pointer to a [`PadEngine`].
#[no_mangle]
pub unsafe extern "C" fn amadeus_pad_get_state(engine: *const PadEngine) -> AmadeusPadState {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Caller guarantees `engine` is null or a valid shared pointer.
        if let Some(e) = unsafe { engine.as_ref() } {
            AmadeusPadState {
                tonal_center: e.tonal_center as i32,
                octave: e.octave as i32,
                velocity: e.velocity as i32,
                chord_degree: e.chord_degree as i32,
                chord_is_seventh: e.chord_is_seventh,
            }
        } else {
            AmadeusPadState::default()
        }
    }))
    .unwrap_or_default()
}

/// Writes the NUL-terminated spelled tonic name (e.g. `"C"`, `"Eb"`) into `out_buf`.
///
/// # Safety
/// `engine` must be null or a valid shared pointer to [`PadEngine`]. If `out_buf` is non-null
/// and `cap > 0`, `out_buf` must be valid for writes of `cap` bytes.
#[no_mangle]
pub unsafe extern "C" fn amadeus_pad_tonic_name(
    engine: *const PadEngine,
    out_buf: *mut c_char,
    cap: usize,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Caller guarantees `engine` and `(out_buf, cap)` satisfy pointer validity.
        unsafe {
            if let Some(e) = engine.as_ref() {
                write_cstr(out_buf, cap, &e.tonic_spc().to_string());
            } else {
                write_cstr(out_buf, cap, "");
            }
        }
    }));
}

/// Writes the NUL-terminated scale identifier (e.g. `"major"`, `"bebop_major"`) into `out_buf`.
///
/// # Safety
/// `engine` must be null or a valid shared pointer to [`PadEngine`]. If `out_buf` is non-null
/// and `cap > 0`, `out_buf` must be valid for writes of `cap` bytes.
#[no_mangle]
pub unsafe extern "C" fn amadeus_pad_scale_name(
    engine: *const PadEngine,
    out_buf: *mut c_char,
    cap: usize,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Caller guarantees `engine` and `(out_buf, cap)` satisfy pointer validity.
        unsafe {
            if let Some(e) = engine.as_ref() {
                write_cstr(out_buf, cap, e.scale_name());
            } else {
                write_cstr(out_buf, cap, "");
            }
        }
    }));
}

/// Writes the NUL-terminated active chord symbol (e.g. `"Cmaj7"`) into `out_buf`.
///
/// # Safety
/// `engine` must be null or a valid shared pointer to [`PadEngine`]. If `out_buf` is non-null
/// and `cap > 0`, `out_buf` must be valid for writes of `cap` bytes.
#[no_mangle]
pub unsafe extern "C" fn amadeus_pad_chord_name(
    engine: *const PadEngine,
    out_buf: *mut c_char,
    cap: usize,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Caller guarantees `engine` and `(out_buf, cap)` satisfy pointer validity.
        unsafe {
            if let Some(e) = engine.as_ref() {
                write_cstr(out_buf, cap, &e.active_chord_label());
            } else {
                write_cstr(out_buf, cap, "");
            }
        }
    }));
}

/// Returns MIDI note `0..=127` or `-1` if `engine` is null or `(row, col)` is out of bounds.
/// Writes the NUL-terminated note label (e.g. `"C3"`, or `""` on error) to `out_label`.
///
/// # Safety
/// - `engine` must be null or a valid shared pointer to [`PadEngine`].
/// - If `out_label` is non-null and `cap > 0`, `out_label` must be valid for writes of `cap` bytes.
/// - If `out_degree` is non-null, it must be valid for a single aligned `i32` write.
#[no_mangle]
pub unsafe extern "C" fn amadeus_pad_key_info(
    engine: *const PadEngine,
    row: usize,
    col: usize,
    out_label: *mut c_char,
    cap: usize,
    out_degree: *mut i32,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Caller guarantees `out_label` is valid for `cap` bytes when non-null.
        unsafe { write_cstr(out_label, cap, "") };

        // SAFETY: Caller guarantees `engine` is null or a valid shared pointer.
        let Some(e) = (unsafe { engine.as_ref() }) else {
            return -1;
        };
        let Some(info) = e.pad_key_info(row, col) else {
            return -1;
        };
        // SAFETY: Validated by caller contract on `out_label`/`cap` and `out_degree`.
        unsafe {
            write_cstr(out_label, cap, &info.note_name);
            if !out_degree.is_null() {
                *out_degree = info.degree_number as i32;
            }
        }
        info.midi_note as i32
    }))
    .unwrap_or(-1)
}

/// Writes the NUL-terminated display label for 3x3 trackpad cell `(row, col)` into `out_buf`.
///
/// # Safety
/// If `out_buf` is non-null and `cap > 0`, `out_buf` must be valid for writes of `cap` bytes.
#[no_mangle]
pub unsafe extern "C" fn amadeus_pad_voicing_label(
    row: usize,
    col: usize,
    out_buf: *mut c_char,
    cap: usize,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let label = VoicingSlot::from_cell(row, col)
            .map(|s| s.label())
            .unwrap_or("");
        // SAFETY: Caller guarantees `out_buf` is valid for `cap` bytes when non-null.
        unsafe { write_cstr(out_buf, cap, label) };
    }));
}

/// Writes up to `max_notes` MIDI notes for trackpad cell `(row, col)` into `out_notes` and
/// returns the number of notes written (or available up to `max_notes`; `0` if `out_notes` is null
/// or `(row, col)` is out of bounds).
///
/// # Safety
/// - `engine` must be null or a valid shared pointer to [`PadEngine`].
/// - If `out_notes` is non-null and `max_notes > 0`, `out_notes` must be valid for writes of
///   `max_notes` bytes.
#[no_mangle]
pub unsafe extern "C" fn amadeus_pad_voicing_notes(
    engine: *const PadEngine,
    row: usize,
    col: usize,
    out_notes: *mut u8,
    max_notes: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Caller guarantees `engine` is null or a valid shared pointer.
        let Some(e) = (unsafe { engine.as_ref() }) else {
            return 0;
        };
        if out_notes.is_null() || max_notes == 0 {
            return 0;
        }
        let notes = e.voicing_midi_notes(row, col);
        let count = notes.len().min(max_notes);
        if count > 0 {
            // SAFETY: `out_notes` is non-null and valid for `max_notes >= count` bytes.
            unsafe {
                ptr::copy_nonoverlapping(notes.as_ptr(), out_notes, count);
            }
        }
        count
    }))
    .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use std::ffi::CStr;

    use super::*;

    fn read_buf(buf: &[c_char]) -> &str {
        // SAFETY: Test buffers are NUL-terminated by `write_cstr`.
        unsafe { CStr::from_ptr(buf.as_ptr()) }
            .to_str()
            .expect("FFI string output must be valid UTF-8")
    }

    #[test]
    fn ffi_null_pointer_guards_and_symmetry() {
        let mut buf = [0x7fi8 as c_char; 16];
        let mut degree: i32 = 99;
        let mut notes = [0u8; 8];

        // SAFETY: Exercising explicit null-pointer contracts with valid stack buffers.
        unsafe {
            amadeus_pad_free(ptr::null_mut());
            amadeus_pad_transpose(ptr::null_mut(), 3);
            amadeus_pad_shift_octave(ptr::null_mut(), 1);
            amadeus_pad_shift_velocity(ptr::null_mut(), 10);
            amadeus_pad_cycle_scale(ptr::null_mut(), 1);
            amadeus_pad_cycle_chord(ptr::null_mut(), 1);
            amadeus_pad_toggle_seventh(ptr::null_mut());
            amadeus_pad_set_key_and_scale(ptr::null_mut(), 5, 2);

            assert_eq!(
                amadeus_pad_get_state(ptr::null()),
                AmadeusPadState::default()
            );

            // Null engine must still NUL-terminate non-null output buffers
            amadeus_pad_tonic_name(ptr::null(), buf.as_mut_ptr(), buf.len());
            assert_eq!(read_buf(&buf), "");

            buf[0] = 0x7fi8 as c_char;
            amadeus_pad_scale_name(ptr::null(), buf.as_mut_ptr(), buf.len());
            assert_eq!(read_buf(&buf), "");

            buf[0] = 0x7fi8 as c_char;
            amadeus_pad_chord_name(ptr::null(), buf.as_mut_ptr(), buf.len());
            assert_eq!(read_buf(&buf), "");

            buf[0] = 0x7fi8 as c_char;
            assert_eq!(
                amadeus_pad_key_info(ptr::null(), 0, 0, buf.as_mut_ptr(), buf.len(), &mut degree),
                -1
            );
            assert_eq!(read_buf(&buf), "");
            assert_eq!(degree, 99);

            assert_eq!(
                amadeus_pad_voicing_notes(ptr::null(), 0, 0, notes.as_mut_ptr(), notes.len()),
                0
            );
        }
    }

    #[test]
    fn ffi_lifecycle_large_i32_deltas_and_utf8_truncation() {
        let engine = amadeus_pad_new();
        assert!(!engine.is_null());

        // SAFETY: `engine` is uniquely owned and freed once at the end of this scope.
        unsafe {
            // 65_537 % 12 == 5 (F), whereas naive `65_537 as i16` truncates to 1 (Db)!
            amadeus_pad_transpose(engine, 65_537);
            let st = amadeus_pad_get_state(engine);
            assert_eq!(st.tonal_center, 5);

            // Extreme i32 deltas on octave and velocity must clamp cleanly without overflow
            amadeus_pad_shift_octave(engine, i32::MAX);
            assert_eq!(amadeus_pad_get_state(engine).octave, 7);
            amadeus_pad_shift_octave(engine, i32::MIN);
            assert_eq!(amadeus_pad_get_state(engine).octave, 0);
            amadeus_pad_shift_octave(engine, 3);
            assert_eq!(amadeus_pad_get_state(engine).octave, 3);

            amadeus_pad_shift_velocity(engine, i32::MAX);
            assert_eq!(amadeus_pad_get_state(engine).velocity, 127);
            amadeus_pad_shift_velocity(engine, i32::MIN);
            assert_eq!(amadeus_pad_get_state(engine).velocity, 1);

            // Check UTF-8 char-boundary safe truncation on Unicode chord labels (e.g. D♭maj7 / Bø7)
            amadeus_pad_set_key_and_scale(engine, 0, 0); // C major
            amadeus_pad_cycle_chord(engine, 6); // VII = Bø7 (contains multi-byte 'ø')
            for cap in 1..=12 {
                let mut small = vec![0x7fi8 as c_char; cap];
                amadeus_pad_chord_name(engine, small.as_mut_ptr(), cap);
                let s = read_buf(&small);
                assert!(s.len() < cap);
            }

            // Key info and voicing notes with null/capped output buffers
            let mut label = [0 as c_char; 16];
            let mut deg = 0i32;
            let midi =
                amadeus_pad_key_info(engine, 0, 0, label.as_mut_ptr(), label.len(), &mut deg);
            assert_eq!(midi, 48);
            assert_eq!(deg, 1);
            assert_eq!(read_buf(&label), "C3");
            assert_eq!(
                amadeus_pad_key_info(engine, 0, 0, ptr::null_mut(), 0, ptr::null_mut()),
                48
            );
            assert_eq!(
                amadeus_pad_key_info(engine, 9, 9, label.as_mut_ptr(), label.len(), &mut deg),
                -1
            );
            assert_eq!(read_buf(&label), "");

            let mut vlabel = [0 as c_char; 32];
            amadeus_pad_voicing_label(0, 0, vlabel.as_mut_ptr(), vlabel.len());
            assert_eq!(read_buf(&vlabel), "Close");
            amadeus_pad_voicing_label(9, 9, vlabel.as_mut_ptr(), vlabel.len());
            assert_eq!(read_buf(&vlabel), "");

            let mut notes = [0u8; 2];
            let written = amadeus_pad_voicing_notes(engine, 0, 0, notes.as_mut_ptr(), notes.len());
            assert_eq!(written, 2);
            assert_eq!(
                amadeus_pad_voicing_notes(engine, 0, 0, ptr::null_mut(), 8),
                0
            );

            amadeus_pad_free(engine);
        }
    }
}
