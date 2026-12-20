//! Cross-platform login autostart management (Linux XDG autostart + Windows HKCU Run).

/// Escapes an executable path for use inside double quotes in a Desktop Entry `Exec=` value
/// per the XDG Desktop Entry Specification (strips CR/LF/NUL, escapes `\`, `"`, `` ` ``, `$`, doubles `%`).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn escape_xdg_exec_arg(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\0' | '\r' | '\n' => {}
            '\\' | '"' | '`' | '$' => {
                out.push('\\');
                out.push(ch);
            }
            '%' => out.push_str("%%"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(target_os = "linux")]
mod platform {
    use std::path::PathBuf;

    const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

    fn desktop_path() -> Option<PathBuf> {
        Some(
            dirs::config_dir()?
                .join("autostart")
                .join("wattpeek.desktop"),
        )
    }

    fn legacy_desktop_path() -> Option<PathBuf> {
        Some(
            dirs::config_dir()?
                .join("autostart")
                .join("bazelevs.desktop"),
        )
    }

    fn installed_icon_path() -> Option<PathBuf> {
        Some(dirs::data_local_dir()?.join("icons").join("wattpeek.png"))
    }

    pub fn is_enabled() -> bool {
        let Some(path) = desktop_path() else {
            return false;
        };
        let Ok(content) = std::fs::read_to_string(path) else {
            return false;
        };
        let hidden = content.lines().any(|l| l.trim() == "Hidden=true");
        let disabled = content
            .lines()
            .any(|l| l.trim() == "X-GNOME-Autostart-enabled=false");
        !hidden && !disabled
    }

    pub fn set_enabled(enable: bool) -> Result<(), String> {
        if let Some(legacy) = legacy_desktop_path() {
            let _ = std::fs::remove_file(legacy);
        }
        let path = desktop_path().ok_or_else(|| "Не найден каталог автозапуска".to_string())?;
        if !enable {
            match std::fs::remove_file(&path) {
                Ok(()) => return Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                Err(e) => return Err(format!("Не удалось удалить автозапуск: {e}")),
            }
        }

        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Не удалось создать каталог autostart: {e}"))?;
        }

        let icon_line = if let Some(icon_path) = installed_icon_path() {
            if let Some(parent) = icon_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if std::fs::write(&icon_path, ICON_PNG).is_ok() {
                format!("Icon={}\n", icon_path.display())
            } else {
                String::new()
            }
        } else {
            String::new()
        };

        let exe = std::env::current_exe()
            .map_err(|e| format!("Не удалось определить путь к приложению: {e}"))?;
        let exe_str = super::escape_xdg_exec_arg(&exe.to_string_lossy());
        let desktop = format!(
            "[Desktop Entry]\nType=Application\nName=WattPeek\nComment=Мониторинг заряда беспроводных устройств\nExec=\"{exe_str}\" --tray\n{icon_line}Terminal=false\nStartupNotify=false\nX-GNOME-Autostart-enabled=true\nCategories=Utility;\n"
        );
        std::fs::write(&path, desktop).map_err(|e| format!("Не удалось записать автозапуск: {e}"))
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use std::ptr::null_mut;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
        HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
    };

    const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const VALUE_NAME: &str = "WattPeek";
    const LEGACY_VALUE_NAME: &str = "Bazelevs";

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

    pub fn is_enabled() -> bool {
        let subkey = to_wide_nul(RUN_SUBKEY);
        let value = to_wide_nul(VALUE_NAME);
        let mut hkey: HKEY = null_mut();
        let rc =
            unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) };
        if rc != 0 {
            return false;
        }
        let _guard = RegKeyGuard(hkey);
        let mut cb_data = 0u32;
        let q = unsafe {
            RegQueryValueExW(
                hkey,
                value.as_ptr(),
                null_mut(),
                null_mut(),
                null_mut(),
                &mut cb_data,
            )
        };
        q == 0 && cb_data > 2
    }

    pub fn set_enabled(enable: bool) -> Result<(), String> {
        let subkey = to_wide_nul(RUN_SUBKEY);
        let value = to_wide_nul(VALUE_NAME);
        let legacy = to_wide_nul(LEGACY_VALUE_NAME);
        let mut hkey: HKEY = null_mut();
        let rc =
            unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_WRITE, &mut hkey) };
        if rc != 0 {
            return Err(format!("RegOpenKeyExW failed with code {rc}"));
        }
        let _guard = RegKeyGuard(hkey);

        unsafe {
            let _ = RegDeleteValueW(hkey, legacy.as_ptr());
        }

        if !enable {
            let del = unsafe { RegDeleteValueW(hkey, value.as_ptr()) };
            if del == 0 || del == 2 {
                return Ok(());
            }
            return Err(format!("RegDeleteValueW failed with code {del}"));
        }

        let exe = std::env::current_exe()
            .map_err(|e| format!("Не удалось определить путь к приложению: {e}"))?;
        let exe_str = exe.to_string_lossy();
        let clean_exe = exe_str.strip_prefix(r"\\?\").unwrap_or(&exe_str);
        let cmd = format!("\"{clean_exe}\" --tray");
        let wide = to_wide_nul(&cmd);
        let bytes: Vec<u8> = wide.iter().flat_map(|w| w.to_le_bytes()).collect();
        let set = unsafe {
            RegSetValueExW(
                hkey,
                value.as_ptr(),
                0,
                REG_SZ,
                bytes.as_ptr(),
                bytes.len() as u32,
            )
        };
        if set == 0 {
            Ok(())
        } else {
            Err(format!("RegSetValueExW failed with code {set}"))
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod platform {
    pub fn is_enabled() -> bool {
        false
    }

    pub fn set_enabled(_enable: bool) -> Result<(), String> {
        Ok(())
    }
}

pub use platform::{is_enabled, set_enabled};

#[cfg(test)]
mod tests {
    use super::escape_xdg_exec_arg;

    #[test]
    fn escape_xdg_exec_arg_escapes_spec_metachars_and_strips_newlines() {
        assert_eq!(
            escape_xdg_exec_arg("/usr/bin/wattpeek"),
            "/usr/bin/wattpeek"
        );
        assert_eq!(
            escape_xdg_exec_arg("/opt/a\"b\\c$HOME`id`%u\nExec=evil\r\0"),
            "/opt/a\\\"b\\\\c\\$HOME\\`id\\`%%uExec=evil"
        );
    }
}
