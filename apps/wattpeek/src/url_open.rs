//! Safe cross-platform launcher for `https://` URLs.

const MAX_URL_LEN: usize = 4096;

/// Validates that `url` is an `https://` URL within length limits and free of whitespace,
/// control characters, or shell/HTML quote delimiters.
pub(crate) fn is_safe_https_url(url: &str) -> bool {
    url.starts_with("https://")
        && url.len() <= MAX_URL_LEN
        && !url.chars().any(|c| {
            c.is_whitespace() || c.is_control() || matches!(c, '"' | '<' | '>' | '\\' | '`')
        })
}

/// Opens an `https://` URL in the default browser after validating the scheme and characters.
pub fn open_https_url(url: &str) {
    if !is_safe_https_url(url) {
        return;
    }

    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let verb: Vec<u16> = OsStr::new("open")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let target: Vec<u16> = OsStr::new(url)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            );
        }
    }

    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::{is_safe_https_url, MAX_URL_LEN};

    #[test]
    fn is_safe_https_url_validates_scheme_length_and_chars() {
        assert!(is_safe_https_url(
            "https://github.com/BeerLover47/WattPeek/releases/tag/v1.1.1"
        ));
        assert!(!is_safe_https_url("http://github.com/BeerLover47/WattPeek"));
        assert!(!is_safe_https_url("file:///C:/Windows/win.ini"));
        assert!(!is_safe_https_url("https://example.com/a b"));
        assert!(!is_safe_https_url("https://example.com/\"evil\""));
        assert!(!is_safe_https_url("https://example.com/`whoami`"));
        assert!(!is_safe_https_url("https://example.com/a\\b"));
        assert!(!is_safe_https_url("https://example.com/\n"));
        let too_long = format!("https://example.com/{}", "a".repeat(MAX_URL_LEN));
        assert!(!is_safe_https_url(&too_long));
    }
}
