use crate::backend::DaemonBackend;
use std::sync::Arc;

#[cfg(not(windows))]
pub fn spawn_global_hotkey(_backend: Arc<DaemonBackend>) {}

#[cfg(not(windows))]
pub fn reload() {}

#[cfg(windows)]
mod platform {
    use super::*;
    use battmon_core::{AppConfig, HotkeySpec};
    use std::ptr::null_mut;
    use std::sync::atomic::{AtomicU32, Ordering};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_APP, WM_HOTKEY,
    };

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
    }

    static HOTKEY_TID: AtomicU32 = AtomicU32::new(0);
    const HOTKEY_ID: i32 = 1;
    const WM_RELOAD_HOTKEY: u32 = WM_APP + 1;

    fn register_from_config(cfg: &AppConfig) {
        unsafe {
            UnregisterHotKey(null_mut(), HOTKEY_ID);
        }
        if !cfg.hotkey_enabled {
            tracing::info!("Global hotkey disabled");
            return;
        }
        let spec = match HotkeySpec::parse(&cfg.hotkey) {
            Ok(spec) => spec,
            Err(err) => {
                tracing::warn!("Invalid global hotkey '{}': {err}", cfg.hotkey);
                return;
            }
        };
        let mut mods = MOD_NOREPEAT;
        if spec.ctrl {
            mods |= MOD_CONTROL;
        }
        if spec.shift {
            mods |= MOD_SHIFT;
        }
        if spec.alt {
            mods |= MOD_ALT;
        }
        if spec.win {
            mods |= MOD_WIN;
        }
        let ok = unsafe { RegisterHotKey(null_mut(), HOTKEY_ID, mods, spec.windows_vk()) };
        if ok == 0 {
            tracing::warn!(
                "Failed to register global hotkey '{}': combo may already be in use",
                spec
            );
        } else {
            tracing::info!("Registered global hotkey: {}", spec);
        }
    }

    pub fn spawn_global_hotkey(backend: Arc<DaemonBackend>) {
        let spawn_res = std::thread::Builder::new()
            .name("wattpeek-hotkey".into())
            .spawn(move || {
                let mut msg: MSG = unsafe { std::mem::zeroed() };
                // Force creation of the thread's Win32 message queue before publishing its TID.
                unsafe {
                    PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
                    let tid = GetCurrentThreadId();
                    HOTKEY_TID.store(tid, Ordering::SeqCst);
                }

                register_from_config(&backend.config_snapshot());

                while unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0 {
                    if msg.message == WM_HOTKEY && msg.wParam == HOTKEY_ID as usize {
                        backend.toggle_hud();
                    } else if msg.message == WM_RELOAD_HOTKEY {
                        register_from_config(&backend.config_snapshot());
                    }
                }

                unsafe {
                    UnregisterHotKey(null_mut(), HOTKEY_ID);
                }
                HOTKEY_TID.store(0, Ordering::SeqCst);
            });

        if let Err(err) = spawn_res {
            tracing::warn!("Failed to spawn global hotkey thread: {err}");
        }
    }

    pub fn reload() {
        let tid = HOTKEY_TID.load(Ordering::SeqCst);
        if tid != 0 {
            let ok = unsafe { PostThreadMessageW(tid, WM_RELOAD_HOTKEY, 0, 0) };
            if ok == 0 {
                tracing::debug!("PostThreadMessageW(WM_RELOAD_HOTKEY) failed for tid={tid}");
            }
        }
    }
}

#[cfg(windows)]
pub use platform::{reload, spawn_global_hotkey};
