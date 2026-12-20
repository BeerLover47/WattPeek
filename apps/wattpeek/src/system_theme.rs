//! OS light/dark theme detection.

use battmon_core::UiTheme;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[cfg(target_os = "windows")]
const SYSTEM_THEME_CACHE_TTL: Duration = Duration::from_secs(2);
#[cfg(not(target_os = "windows"))]
const SYSTEM_THEME_CACHE_TTL: Duration = Duration::from_secs(10);

/// Resolves `UiTheme::System` into a concrete light or dark theme (`Light` or `Graphite`).
pub fn resolve_theme(theme: UiTheme) -> UiTheme {
    match theme {
        UiTheme::System => {
            if is_system_light() {
                UiTheme::Light
            } else {
                UiTheme::Graphite
            }
        }
        other => other,
    }
}

/// Returns `true` if the OS currently prefers a light application theme (cached for 2s).
pub fn is_system_light() -> bool {
    static CACHE: OnceLock<Mutex<(Instant, bool)>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new((Instant::now() - SYSTEM_THEME_CACHE_TTL, false)));
    if let Ok(mut guard) = cache.lock() {
        if guard.0.elapsed() < SYSTEM_THEME_CACHE_TTL {
            return guard.1;
        }
        let detected = detect_system_light_uncached();
        *guard = (Instant::now(), detected);
        return detected;
    }
    detect_system_light_uncached()
}

#[cfg(target_os = "windows")]
fn detect_system_light_uncached() -> bool {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_DWORD,
    };

    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
        .encode_utf16()
        .collect();
    let value: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();

    unsafe {
        let mut hkey: HKEY = null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return false;
        }
        let mut data: u32 = 0;
        let mut data_len = std::mem::size_of::<u32>() as u32;
        let mut reg_type = 0u32;
        let rc = RegQueryValueExW(
            hkey,
            value.as_ptr(),
            null(),
            &mut reg_type,
            (&mut data as *mut u32).cast::<u8>(),
            &mut data_len,
        );
        RegCloseKey(hkey);
        rc == 0 && reg_type == REG_DWORD && data != 0
    }
}

#[cfg(not(target_os = "windows"))]
fn detect_system_light_uncached() -> bool {
    if let Ok(out) = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .output()
    {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
            if s.contains("prefer-dark") {
                return false;
            }
            if s.contains("prefer-light") {
                return true;
            }
            if s.contains("default") {
                if let Ok(theme_out) = std::process::Command::new("gsettings")
                    .args(["get", "org.gnome.desktop.interface", "gtk-theme"])
                    .output()
                {
                    if theme_out.status.success() {
                        let t = String::from_utf8_lossy(&theme_out.stdout).to_ascii_lowercase();
                        if t.contains("dark") {
                            return false;
                        }
                    }
                }
                if let Ok(gtk_theme) = std::env::var("GTK_THEME") {
                    if gtk_theme.to_ascii_lowercase().contains("dark") {
                        return false;
                    }
                }
                return true;
            }
        }
    }
    if let Ok(gtk_theme) = std::env::var("GTK_THEME") {
        let lower = gtk_theme.to_ascii_lowercase();
        if lower.contains("dark") {
            return false;
        }
    }
    false
}
