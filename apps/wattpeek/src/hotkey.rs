use crate::backend::DaemonBackend;
use std::sync::Arc;

#[cfg(any(not(windows), test))]
fn format_toggle_command(exe_path: &str) -> String {
    let clean = exe_path.strip_suffix(" (deleted)").unwrap_or(exe_path);
    if clean.is_empty() {
        return "wattpeek --toggle".to_string();
    }
    let is_safe_bare = clean
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'/' | b':' | b'-'));
    if is_safe_bare {
        format!("{clean} --toggle")
    } else {
        let escaped = clean.replace('\'', "'\\''");
        format!("'{escaped}' --toggle")
    }
}

#[cfg(any(not(windows), test))]
fn parse_gsettings_str_array(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    let inner = trimmed
        .strip_prefix("@as")
        .map(str::trim)
        .unwrap_or(trimmed);
    let Some(content) = inner.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
        return Vec::new();
    };
    let content = content.trim();
    if content.is_empty() {
        return Vec::new();
    }

    let mut items = Vec::new();
    let mut chars = content.chars();
    while let Some(ch) = chars.next() {
        if ch != '\'' {
            continue;
        }
        let mut item = String::new();
        let mut closed = false;
        while let Some(c) = chars.next() {
            match c {
                '\\' => {
                    if let Some(esc) = chars.next() {
                        item.push(esc);
                    }
                }
                '\'' => {
                    closed = true;
                    break;
                }
                other => item.push(other),
            }
        }
        if closed {
            items.push(item);
        } else {
            break;
        }
    }
    items
}

#[cfg(any(not(windows), test))]
fn format_gsettings_str_array(items: &[String]) -> String {
    if items.is_empty() {
        return "@as []".to_string();
    }
    let joined = items
        .iter()
        .map(|s| {
            let escaped = s.replace('\\', "\\\\").replace('\'', "\\'");
            format!("'{escaped}'")
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!("[{joined}]")
}

#[cfg(not(windows))]
mod platform {
    use super::*;
    use battmon_core::{AppConfig, HotkeySpec};
    use std::path::Path;
    use std::process::Command;
    use std::sync::{Mutex, OnceLock};

    const MEDIA_KEYS_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys";
    const WATTPEEK_BINDING_PATH: &str =
        "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/wattpeek/";
    const CUSTOM_BINDING_SCHEMA: &str =
        "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding:/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/wattpeek/";

    static BACKEND: OnceLock<Arc<DaemonBackend>> = OnceLock::new();
    static SYNC_LOCK: Mutex<()> = Mutex::new(());
    static NATIVE_SUPPORTED: OnceLock<bool> = OnceLock::new();

    fn gsettings_cmd() -> Command {
        if Path::new("/usr/bin/gsettings").is_file() {
            Command::new("/usr/bin/gsettings")
        } else {
            Command::new("gsettings")
        }
    }

    fn is_gnome_session() -> bool {
        ["XDG_CURRENT_DESKTOP", "DESKTOP_SESSION"]
            .iter()
            .any(|var| {
                std::env::var(var)
                    .map(|val| val.to_ascii_lowercase().contains("gnome"))
                    .unwrap_or(false)
            })
    }

    pub fn is_native_hotkey_supported() -> bool {
        *NATIVE_SUPPORTED.get_or_init(|| {
            if !is_gnome_session() {
                return false;
            }
            gsettings_cmd()
                .args(["get", MEDIA_KEYS_SCHEMA, "custom-keybindings"])
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false)
        })
    }

    fn resolve_toggle_command() -> String {
        if let Ok(exe) = std::env::current_exe() {
            let raw = exe.to_string_lossy();
            let stripped = raw.strip_suffix(" (deleted)").unwrap_or(&raw);
            if stripped == "/usr/bin/wattpeek" && Path::new("/usr/bin/wattpeek").is_file() {
                return "/usr/bin/wattpeek --toggle".to_string();
            }
            return format_toggle_command(&raw);
        }
        "wattpeek --toggle".to_string()
    }

    fn gsettings_set(schema: &str, key: &str, value: &str) -> bool {
        match gsettings_cmd().args(["set", schema, key, value]).output() {
            Ok(out) if out.status.success() => true,
            Ok(out) => {
                let stderr = String::from_utf8_lossy(&out.stderr);
                tracing::warn!(
                    "gsettings set {schema} {key} failed ({}): {}",
                    out.status,
                    stderr.trim()
                );
                false
            }
            Err(err) => {
                tracing::warn!("Failed to run gsettings set {schema} {key}: {err}");
                false
            }
        }
    }

    fn sync_gnome_hotkey(cfg: &AppConfig) {
        if !is_native_hotkey_supported() {
            return;
        }
        let _guard = SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        let existing_out = match gsettings_cmd()
            .args(["get", MEDIA_KEYS_SCHEMA, "custom-keybindings"])
            .output()
        {
            Ok(out) if out.status.success() => out,
            Ok(out) => {
                let stderr = String::from_utf8_lossy(&out.stderr);
                tracing::warn!(
                    "gsettings get {MEDIA_KEYS_SCHEMA} custom-keybindings failed ({}): {}",
                    out.status,
                    stderr.trim()
                );
                return;
            }
            Err(err) => {
                tracing::warn!("Failed to read GNOME custom-keybindings: {err}");
                return;
            }
        };

        let raw_list = String::from_utf8_lossy(&existing_out.stdout);
        let mut bindings = parse_gsettings_str_array(&raw_list);

        if !cfg.hotkey_enabled {
            let before = bindings.len();
            bindings.retain(|p| p != WATTPEEK_BINDING_PATH);
            if bindings.len() != before {
                let formatted = format_gsettings_str_array(&bindings);
                let _ = gsettings_set(MEDIA_KEYS_SCHEMA, "custom-keybindings", &formatted);
            }
            let _ = gsettings_cmd()
                .args(["reset-recursively", CUSTOM_BINDING_SCHEMA])
                .output();
            tracing::info!("GNOME global hotkey disabled");
            return;
        }

        let spec = match HotkeySpec::parse(&cfg.hotkey) {
            Ok(spec) => spec,
            Err(err) => {
                tracing::warn!("Invalid global hotkey '{}': {err}", cfg.hotkey);
                return;
            }
        };

        let command = resolve_toggle_command();
        let binding = spec.to_gnome_accelerator();

        if !(gsettings_set(CUSTOM_BINDING_SCHEMA, "name", "WattPeek")
            && gsettings_set(CUSTOM_BINDING_SCHEMA, "command", &command)
            && gsettings_set(CUSTOM_BINDING_SCHEMA, "binding", &binding))
        {
            return;
        }

        if !bindings.iter().any(|p| p == WATTPEEK_BINDING_PATH) {
            bindings.push(WATTPEEK_BINDING_PATH.to_string());
            let formatted = format_gsettings_str_array(&bindings);
            if !gsettings_set(MEDIA_KEYS_SCHEMA, "custom-keybindings", &formatted) {
                return;
            }
        }

        tracing::info!("Registered GNOME global hotkey: {spec} ({binding}) -> {command}");
    }

    fn spawn_sync(cfg: AppConfig) {
        let res = std::thread::Builder::new()
            .name("wattpeek-hotkey".into())
            .spawn(move || sync_gnome_hotkey(&cfg));
        if let Err(err) = res {
            tracing::warn!("Failed to spawn GNOME hotkey sync thread: {err}");
        }
    }

    pub fn spawn_global_hotkey(backend: Arc<DaemonBackend>) {
        let _ = BACKEND.set(backend.clone());
        spawn_sync(backend.config_snapshot());
    }

    pub fn reload() {
        if let Some(backend) = BACKEND.get() {
            spawn_sync(backend.config_snapshot());
        }
    }
}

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

    pub fn is_native_hotkey_supported() -> bool {
        true
    }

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

pub use platform::{is_native_hotkey_supported, reload, spawn_global_hotkey};

#[cfg(test)]
mod tests {
    use super::{format_gsettings_str_array, format_toggle_command, parse_gsettings_str_array};

    #[test]
    fn formats_toggle_command_safely() {
        assert_eq!(
            format_toggle_command("/usr/bin/wattpeek"),
            "/usr/bin/wattpeek --toggle"
        );
        assert_eq!(
            format_toggle_command("/usr/bin/wattpeek (deleted)"),
            "/usr/bin/wattpeek --toggle"
        );
        assert_eq!(
            format_toggle_command("/home/user/My Apps/wattpeek"),
            "'/home/user/My Apps/wattpeek' --toggle"
        );
        assert_eq!(
            format_toggle_command("/home/user/a'b$c`d/wattpeek (deleted)"),
            "'/home/user/a'\\''b$c`d/wattpeek' --toggle"
        );
        assert_eq!(format_toggle_command(""), "wattpeek --toggle");
        assert_eq!(format_toggle_command(" (deleted)"), "wattpeek --toggle");
    }

    #[test]
    fn parses_and_formats_gsettings_string_arrays_with_escapes() {
        assert_eq!(parse_gsettings_str_array("@as []\n"), Vec::<String>::new());
        assert_eq!(parse_gsettings_str_array("[]"), Vec::<String>::new());
        let items = vec![
            "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/custom0/".to_string(),
            "/org/gnome/custom/it\\'s\\dir/".to_string(),
        ];
        let formatted = format_gsettings_str_array(&items);
        assert_eq!(parse_gsettings_str_array(&formatted), items);
        assert_eq!(format_gsettings_str_array(&[]), "@as []");
    }
}
