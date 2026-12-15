//! Live ODDSound `MTS-ESP` Master IPC broadcaster via runtime dynamic loading (`dlopen`/`dlsym`).
//!
//! When the host machine has ODDSound's `libMTS.dylib` (macOS) or `libMTS.so` (Linux) installed,
//! [`MtsEspMaster`] registers as the session's live microtuning master and broadcasts 128-note
//! frequency tables (`[f64; 128]`) directly to every `MTS-ESP`-aware soft synth in the DAW.
//!
//! When `libMTS` is absent (or on platforms without `dlopen`), [`MtsEspMaster`] degrades cleanly
//! into [`MtsMasterStatus::Standby`] with zero panics and zero link-time dependency on `libMTS`.

use amadeus_io::MtsTuningTable;

/// Current connection state of the live ODDSound `MTS-ESP` Master IPC bridge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MtsMasterStatus {
    /// Connected to `libMTS` and registered as the active session tuning master.
    Active { clients: i32 },
    /// `libMTS` is not installed or another master already owns the session; MPE/SysEx remains active.
    Standby,
}

#[cfg(unix)]
mod imp {
    use super::*;
    use std::ffi::{c_char, c_int, c_void, CString};

    type FnCanRegister = unsafe extern "C" fn() -> bool;
    type FnRegister = unsafe extern "C" fn();
    type FnDeregister = unsafe extern "C" fn();
    type FnSetNoteTunings = unsafe extern "C" fn(*const f64);
    type FnSetScaleName = unsafe extern "C" fn(*const c_char);
    type FnGetNumClients = unsafe extern "C" fn() -> c_int;

    #[cfg(target_os = "macos")]
    const CANDIDATE_PATHS: &[&str] = &[
        "/Library/Application Support/MTS-ESP/libMTS.dylib",
        "/usr/local/lib/libMTS.dylib",
        "libMTS.dylib",
    ];

    #[cfg(not(target_os = "macos"))]
    const CANDIDATE_PATHS: &[&str] = &[
        "/usr/local/lib/libMTS.so",
        "/usr/lib/libMTS.so",
        "libMTS.so",
    ];

    struct LoadedMtsLib {
        handle: *mut c_void,
        registered: bool,
        can_register: FnCanRegister,
        register: FnRegister,
        deregister: FnDeregister,
        set_note_tunings: FnSetNoteTunings,
        set_scale_name: Option<FnSetScaleName>,
        get_num_clients: Option<FnGetNumClients>,
    }

    // SAFETY: `libMTS` C entry points are designed by ODDSound to be thread-safe for master
    // registration, tuning broadcasts, and deregistration across host threads.
    unsafe impl Send for LoadedMtsLib {}
    unsafe impl Sync for LoadedMtsLib {}

    pub struct MtsEspMaster {
        lib: Option<LoadedMtsLib>,
    }

    impl Default for MtsEspMaster {
        fn default() -> Self {
            Self::new_standby()
        }
    }

    impl MtsEspMaster {
        /// Create an unregistered standby handle without probing the filesystem.
        pub const fn new_standby() -> Self {
            Self { lib: None }
        }

        /// Attempt to dynamically open `libMTS` and register as the active `MTS-ESP` Master.
        ///
        /// Always returns safely: if `libMTS` is absent or another master is already active,
        /// the master remains in [`MtsMasterStatus::Standby`].
        pub fn try_register(&mut self) -> MtsMasterStatus {
            if self.lib.as_ref().is_some_and(|l| l.registered) {
                return self.status();
            }

            for &path in CANDIDATE_PATHS {
                let Ok(c_path) = CString::new(path) else {
                    continue;
                };
                // SAFETY: `c_path` is NUL-terminated; `dlopen` returns null cleanly if absent.
                let handle = unsafe { libc::dlopen(c_path.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
                if handle.is_null() {
                    continue;
                }

                unsafe fn load_sym<T>(handle: *mut c_void, name: &[u8]) -> Option<T> {
                    let sym = libc::dlsym(handle, name.as_ptr().cast::<c_char>());
                    if sym.is_null() {
                        None
                    } else {
                        Some(std::mem::transmute_copy(&sym))
                    }
                }

                // SAFETY: Loading documented ODDSound `libMTSMaster.h` C ABI function pointers.
                let loaded = unsafe {
                    let can_register = load_sym::<FnCanRegister>(handle, b"MTS_CanRegisterMaster\0");
                    let register = load_sym::<FnRegister>(handle, b"MTS_RegisterMaster\0");
                    let deregister = load_sym::<FnDeregister>(handle, b"MTS_DeregisterMaster\0");
                    let set_note_tunings =
                        load_sym::<FnSetNoteTunings>(handle, b"MTS_SetNoteTunings\0");
                    let set_scale_name = load_sym::<FnSetScaleName>(handle, b"MTS_SetScaleName\0");
                    let get_num_clients =
                        load_sym::<FnGetNumClients>(handle, b"MTS_GetNumClients\0");

                    match (can_register, register, deregister, set_note_tunings) {
                        (Some(can_register), Some(register), Some(deregister), Some(set_note_tunings)) => {
                            Some(LoadedMtsLib {
                                handle,
                                registered: false,
                                can_register,
                                register,
                                deregister,
                                set_note_tunings,
                                set_scale_name,
                                get_num_clients,
                            })
                        }
                        _ => {
                            libc::dlclose(handle);
                            None
                        }
                    }
                };

                if let Some(mut lib) = loaded {
                    // SAFETY: Verified symbol pointers from `libMTS`.
                    unsafe {
                        if (lib.can_register)() {
                            (lib.register)();
                            lib.registered = true;
                            self.lib = Some(lib);
                            return self.status();
                        } else {
                            libc::dlclose(lib.handle);
                        }
                    }
                }
            }

            MtsMasterStatus::Standby
        }

        /// Broadcast a 128-note [`MtsTuningTable`] over live `MTS-ESP` IPC.
        ///
        /// Returns `true` if the broadcast was delivered to an active `libMTS` session.
        pub fn broadcast_table(&self, table: &MtsTuningTable) -> bool {
            let mut freqs = [440.0_f64; 128];
            for (dst, &hz) in freqs.iter_mut().zip(table.freqs_hz.iter()) {
                *dst = hz;
            }
            self.broadcast_hz(&table.name, &freqs)
        }

        /// Broadcast raw 128-note frequencies (`[f64; 128]` in Hz) and a scale name over `MTS-ESP`.
        pub fn broadcast_hz(&self, scale_name: &str, freqs_hz: &[f64; 128]) -> bool {
            let Some(lib) = self.lib.as_ref().filter(|l| l.registered) else {
                return false;
            };
            // SAFETY: `freqs_hz` points to 128 contiguous `f64` values as required by `MTS_SetNoteTunings`.
            unsafe {
                (lib.set_note_tunings)(freqs_hz.as_ptr());
                if let Some(set_name) = lib.set_scale_name {
                    if let Ok(c_name) = CString::new(scale_name) {
                        set_name(c_name.as_ptr());
                    }
                }
            }
            true
        }

        /// Query the live `MTS-ESP` status and connected synth client count.
        pub fn status(&self) -> MtsMasterStatus {
            let Some(lib) = self.lib.as_ref().filter(|l| l.registered) else {
                return MtsMasterStatus::Standby;
            };
            let clients = lib
                .get_num_clients
                .map(|f| {
                    // SAFETY: Verified `MTS_GetNumClients` pointer.
                    unsafe { f() }
                })
                .unwrap_or(0)
                .max(0);
            MtsMasterStatus::Active { clients }
        }

        /// Returns `true` when registered with `libMTS`.
        pub fn is_active(&self) -> bool {
            matches!(self.status(), MtsMasterStatus::Active { .. })
        }

        /// Deregister as `MTS-ESP` Master and close the dynamic library handle.
        pub fn deregister(&mut self) {
            if let Some(mut lib) = self.lib.take() {
                // SAFETY: Deregister before closing the dynamic library handle.
                unsafe {
                    if lib.registered {
                        (lib.deregister)();
                        lib.registered = false;
                    }
                    libc::dlclose(lib.handle);
                }
            }
        }
    }

    impl Drop for MtsEspMaster {
        fn drop(&mut self) {
            self.deregister();
        }
    }
}

#[cfg(not(unix))]
mod imp {
    use super::*;

    #[derive(Default)]
    pub struct MtsEspMaster;

    impl MtsEspMaster {
        pub const fn new_standby() -> Self {
            Self
        }

        pub fn try_register(&mut self) -> MtsMasterStatus {
            MtsMasterStatus::Standby
        }

        pub fn broadcast_table(&self, _table: &MtsTuningTable) -> bool {
            false
        }

        pub fn broadcast_hz(&self, _scale_name: &str, _freqs_hz: &[f64; 128]) -> bool {
            false
        }

        pub fn status(&self) -> MtsMasterStatus {
            MtsMasterStatus::Standby
        }

        pub fn is_active(&self) -> bool {
            false
        }

        pub fn deregister(&mut self) {}
    }
}

pub use imp::MtsEspMaster;

#[cfg(test)]
mod tests {
    use super::*;
    use amadeus_core::{EqualTemperament, SpellingPreference};

    #[test]
    fn mts_esp_master_degrades_safely_when_libmts_is_absent_or_present() {
        let mut master = MtsEspMaster::new_standby();
        assert_eq!(master.status(), MtsMasterStatus::Standby);
        assert!(!master.is_active());

        let table = MtsTuningTable::from_tuning(
            "12-TET",
            &EqualTemperament::default(),
            SpellingPreference::Sharp,
        );
        // Standby broadcast must safely return false without crashing
        assert!(!master.broadcast_table(&table));

        // Live probe must never panic whether libMTS is installed or missing
        let status = master.try_register();
        match status {
            MtsMasterStatus::Standby => {
                assert!(!master.broadcast_table(&table));
            }
            MtsMasterStatus::Active { clients } => {
                assert!(clients >= 0);
                assert!(master.broadcast_table(&table));
            }
        }
        master.deregister();
        assert_eq!(master.status(), MtsMasterStatus::Standby);
    }
}
