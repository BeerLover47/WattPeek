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

/// Returns `true` if the OS currently prefers a light taskbar/system shell theme (cached for 2s).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn is_taskbar_light() -> bool {
    #[cfg(target_os = "windows")]
    {
        static CACHE: OnceLock<Mutex<(Instant, bool)>> = OnceLock::new();
        let cache =
            CACHE.get_or_init(|| Mutex::new((Instant::now() - SYSTEM_THEME_CACHE_TTL, false)));
        if let Ok(mut guard) = cache.lock() {
            if guard.0.elapsed() < SYSTEM_THEME_CACHE_TTL {
                return guard.1;
            }
            let detected = read_personalize_dword("SystemUsesLightTheme");
            *guard = (Instant::now(), detected);
            return detected;
        }
        read_personalize_dword("SystemUsesLightTheme")
    }
    #[cfg(not(target_os = "windows"))]
    {
        is_system_light()
    }
}

#[cfg(target_os = "windows")]
fn taskbar_alignment_setting() -> Option<u32> {
    static CACHE: OnceLock<Mutex<(Instant, Option<u32>)>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new((Instant::now() - SYSTEM_THEME_CACHE_TTL, None)));
    if let Ok(mut guard) = cache.lock() {
        if guard.0.elapsed() < SYSTEM_THEME_CACHE_TTL {
            return guard.1;
        }
        let detected = read_hkcu_dword(
            "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced",
            "TaskbarAl",
        );
        *guard = (Instant::now(), detected);
        return detected;
    }
    read_hkcu_dword(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced",
        "TaskbarAl",
    )
}

/// Returns `true` only when the Windows taskbar is horizontal and icons are centered
/// (so the far-left edge of the taskbar is actually free for the "Left" widget preset).
#[cfg(target_os = "windows")]
pub fn is_taskbar_left_available() -> bool {
    const CHECK_TTL: Duration = Duration::from_secs(1);
    static CACHE: OnceLock<Mutex<(Instant, bool)>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new((Instant::now() - CHECK_TTL, true)));
    if let Ok(mut guard) = cache.lock() {
        if guard.0.elapsed() < CHECK_TTL {
            return guard.1;
        }
        let detected = detect_taskbar_left_available_uncached();
        *guard = (Instant::now(), detected);
        return detected;
    }
    detect_taskbar_left_available_uncached()
}

#[cfg(target_os = "windows")]
fn detect_taskbar_left_available_uncached() -> bool {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, FindWindowW, GetWindowRect};

    let shell_cls: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
    unsafe {
        let shell_tray = FindWindowW(shell_cls.as_ptr(), null());
        if shell_tray.is_null() {
            return false;
        }
        let mut tray_rect: RECT = std::mem::zeroed();
        if GetWindowRect(shell_tray, &mut tray_rect) == 0 {
            return false;
        }
        let tray_w = tray_rect.right.saturating_sub(tray_rect.left);
        let tray_h = tray_rect.bottom.saturating_sub(tray_rect.top);
        if tray_w < tray_h {
            return false;
        }

        match taskbar_alignment_setting() {
            Some(0) => false,
            Some(_) => true,
            None => {
                let start_cls: Vec<u16> = "Start\0".encode_utf16().collect();
                let start_hwnd = FindWindowExW(shell_tray, null_mut(), start_cls.as_ptr(), null());
                if start_hwnd.is_null() {
                    return false;
                }
                let mut start_rect: RECT = std::mem::zeroed();
                GetWindowRect(start_hwnd, &mut start_rect) != 0
                    && start_rect.left > tray_rect.left.saturating_add(80)
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn detect_system_light_uncached() -> bool {
    read_personalize_dword("AppsUseLightTheme")
}

#[cfg(target_os = "windows")]
fn read_personalize_dword(value_name: &str) -> bool {
    read_hkcu_dword(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
        value_name,
    )
    .is_some_and(|v| v != 0)
}

#[cfg(target_os = "windows")]
fn read_hkcu_dword(subkey_name: &str, value_name: &str) -> Option<u32> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_DWORD,
    };

    let subkey: Vec<u16> = subkey_name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let value: Vec<u16> = value_name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        let mut hkey: HKEY = null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return None;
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
        if rc == 0 && reg_type == REG_DWORD {
            Some(data)
        } else {
            None
        }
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
