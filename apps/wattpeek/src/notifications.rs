//! Cross-platform desktop notification dispatch.
//!
//! On Windows, `notify-rust` ignores `.appname()` and defaults to `Toast::POWERSHELL_APP_ID`
//! unless an explicit `AppUserModelID` is registered and passed via `.app_id()`.
//! We register `WattPeek.App` under `HKCU\Software\Classes\AppUserModelId\WattPeek.App`
//! (no admin privileges required) with the Raiju icon so Windows 10/11 displays toasts
//! under the WattPeek name and icon instead of Windows PowerShell.

use crate::i18n;
use battmon_core::{NotificationEvent, UiLanguage};
use notify_rust::{Notification, Urgency};
use tracing::{info, warn};

#[cfg(target_os = "windows")]
pub const WINDOWS_APP_ID: &str = "WattPeek.App";

#[cfg(target_os = "windows")]
mod windows_aumid {
    use super::WINDOWS_APP_ID;
    use std::path::PathBuf;
    use std::ptr::{null, null_mut};
    use std::sync::Once;
    use tracing::warn;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_WRITE,
        REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ,
    };
    use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;

    const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");
    const AUMID_SUBKEY: &str = "Software\\Classes\\AppUserModelId\\WattPeek.App";

    static INIT_ONCE: Once = Once::new();

    fn to_wide_nul(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    struct RegKeyGuard(HKEY);
    impl Drop for RegKeyGuard {
        fn drop(&mut self) {
            unsafe {
                RegCloseKey(self.0);
            }
        }
    }

    fn cached_icon_path() -> Option<PathBuf> {
        let dir = dirs::config_dir()?.join("wattpeek");
        if std::fs::create_dir_all(&dir).is_err() {
            return None;
        }
        let path = dir.join("icon.png");
        let needs_write = std::fs::read(&path)
            .map(|bytes| bytes != ICON_PNG)
            .unwrap_or(true);
        if needs_write {
            if let Err(err) = std::fs::write(&path, ICON_PNG) {
                warn!("Failed to cache WattPeek toast icon: {err}");
                return None;
            }
        }
        Some(path)
    }

    fn set_reg_sz(hkey: HKEY, name: &str, value: &str) {
        let name_w = to_wide_nul(name);
        let val_w = to_wide_nul(value);
        let bytes = (val_w.len() * std::mem::size_of::<u16>()) as u32;
        let rc = unsafe {
            RegSetValueExW(
                hkey,
                name_w.as_ptr(),
                0,
                REG_SZ,
                val_w.as_ptr() as *const u8,
                bytes,
            )
        };
        if rc != 0 {
            warn!("Failed to set AUMID registry value '{name}' (code={rc})");
        }
    }

    fn set_reg_dword(hkey: HKEY, name: &str, value: u32) {
        let name_w = to_wide_nul(name);
        let bytes = value.to_le_bytes();
        let rc = unsafe {
            RegSetValueExW(
                hkey,
                name_w.as_ptr(),
                0,
                REG_DWORD,
                bytes.as_ptr(),
                bytes.len() as u32,
            )
        };
        if rc != 0 {
            warn!("Failed to set AUMID DWORD value '{name}' (code={rc})");
        }
    }

    pub fn ensure_registered() {
        INIT_ONCE.call_once(|| {
            let subkey = to_wide_nul(AUMID_SUBKEY);
            let mut hkey: HKEY = null_mut();
            let mut disposition = 0u32;
            let rc = unsafe {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    subkey.as_ptr(),
                    0,
                    null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_WRITE,
                    null(),
                    &mut hkey,
                    &mut disposition,
                )
            };
            if rc == 0 && !hkey.is_null() {
                let _guard = RegKeyGuard(hkey);
                set_reg_sz(hkey, "DisplayName", "WattPeek");
                set_reg_sz(hkey, "IconBackgroundColor", "FF0D1117");
                set_reg_dword(hkey, "ShowInSettings", 1);
                if let Some(icon_path) = cached_icon_path() {
                    set_reg_sz(hkey, "IconUri", &icon_path.to_string_lossy());
                }
            } else {
                warn!("Failed to register WattPeek AUMID in HKCU (code={rc})");
            }

            let app_id_w = to_wide_nul(WINDOWS_APP_ID);
            let hr = unsafe { SetCurrentProcessExplicitAppUserModelID(app_id_w.as_ptr()) };
            if hr < 0 {
                warn!("SetCurrentProcessExplicitAppUserModelID failed (hr=0x{hr:08X})");
            }
        });
    }
}

/// Ensures OS-level notification registration (Windows AUMID in HKCU) is ready.
pub fn init() {
    #[cfg(target_os = "windows")]
    windows_aumid::ensure_registered();
}

/// Dispatches a notification asynchronously on a dedicated OS thread so WinRT / D-Bus
/// calls never block Tokio workers or conflict with another thread's COM apartment.
pub fn dispatch(event: NotificationEvent, lang: UiLanguage) {
    let _ = std::thread::Builder::new()
        .name("wattpeek-notify".into())
        .spawn(move || {
            if let Err(err) = show_sync(&event, lang) {
                warn!("Failed to display desktop notification: {err}");
            }
        });
}

/// Displays a desktop notification synchronously on the calling thread.
pub fn show_sync(event: &NotificationEvent, lang: UiLanguage) -> Result<(), String> {
    init();

    let (summary, body) = i18n::notification_text(event, lang);
    let urgency = match event {
        NotificationEvent::LowBattery {
            is_critical: true, ..
        } => Urgency::Critical,
        NotificationEvent::LowBattery {
            is_critical: false, ..
        }
        | NotificationEvent::FullCharge { .. } => Urgency::Normal,
    };

    #[cfg(target_os = "windows")]
    {
        let mut primary = Notification::new();
        primary
            .app_id(WINDOWS_APP_ID)
            .summary(&summary)
            .subtitle(&body)
            .sound_name("Default")
            .urgency(urgency);

        match primary.show() {
            Ok(_) => {
                info!("Desktop notification shown ({WINDOWS_APP_ID}): {summary}");
                Ok(())
            }
            Err(primary_err) => {
                warn!("Primary WattPeek toast failed ({primary_err}); retrying fallback AUMID");
                let mut fallback = Notification::new();
                fallback
                    .summary(&summary)
                    .subtitle(&body)
                    .sound_name("Default")
                    .urgency(urgency);
                fallback
                    .show()
                    .map(|_| {
                        info!("Desktop notification shown (fallback): {summary}");
                    })
                    .map_err(|fallback_err| {
                        format!("primary={primary_err}; fallback={fallback_err}")
                    })
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let mut n = Notification::new();
        n.appname("WattPeek")
            .icon("wattpeek")
            .hint(notify_rust::Hint::DesktopEntry("wattpeek".to_string()))
            .summary(&summary)
            .body(&body)
            .urgency(urgency);

        n.show()
            .map(|_| {
                info!("Desktop notification shown: {summary}");
            })
            .map_err(|e| e.to_string())
    }
}
