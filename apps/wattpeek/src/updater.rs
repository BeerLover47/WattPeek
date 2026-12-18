use crate::backend::DaemonBackend;
use crate::ipc::{UpdateInfo, UpdateStatus};
use battmon_core::UiLanguage;
use std::sync::Arc;
use std::time::Duration;

const RELEASES_LATEST_URL: &str = "https://github.com/BeerLover47/WattPeek/releases/latest";
const RELEASES_PAGE_URL: &str = "https://github.com/BeerLover47/WattPeek/releases";
const RELEASES_TAG_PREFIX: &str = "https://github.com/BeerLover47/WattPeek/releases/tag/";
const DOWNLOAD_URL_PREFIX: &str = "https://github.com/BeerLover47/WattPeek/releases/download/";
const RAW_REPO_PREFIX: &str = "https://raw.githubusercontent.com/BeerLover47/WattPeek/";
const STARTUP_DELAY_SECS: u64 = 10;
const FAKE_UPDATE_STARTUP_DELAY_SECS: u64 = 1;
const CHECK_INTERVAL_SECS: u64 = 2 * 60 * 60;
#[cfg(target_os = "windows")]
const MAX_ZIP_BYTES: u64 = 50 * 1024 * 1024;

pub(crate) fn parse_version(raw: &str) -> Option<(u64, u64, u64, bool)> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);

    let without_build = stripped.split('+').next()?;
    let (core, is_prerelease) = match without_build.split_once('-') {
        Some((core, suffix)) => (core, !suffix.is_empty()),
        None => (without_build, false),
    };

    let mut parts = core.split('.');
    let parse_part = |part: Option<&str>| -> Option<u64> {
        let p = part?;
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        p.parse::<u64>().ok()
    };

    let major = parse_part(parts.next())?;
    let minor = parse_part(parts.next())?;
    let patch = parse_part(parts.next())?;
    if parts.next().is_some() {
        return None;
    }

    Some((major, minor, patch, is_prerelease))
}

pub(crate) fn is_newer(latest: &str, current: &str) -> bool {
    let (Some((l_maj, l_min, l_pat, l_pre)), Some((c_maj, c_min, c_pat, c_pre))) =
        (parse_version(latest), parse_version(current))
    else {
        return false;
    };

    (l_maj, l_min, l_pat, !l_pre) > (c_maj, c_min, c_pat, !c_pre)
}

fn fake_update_override() -> Option<String> {
    std::env::var("WATTPEEK_FAKE_UPDATE")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub(crate) fn extract_tag_from_redirect_url(url: &str) -> Option<String> {
    let rest = url.strip_prefix(RELEASES_TAG_PREFIX)?;
    let tag = rest
        .split(['?', '#', '/'])
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    parse_version(tag)?;
    Some(tag.to_string())
}

pub(crate) fn sanitize_download_url(url: &str) -> Option<String> {
    if url.starts_with(DOWNLOAD_URL_PREFIX) && url.ends_with(".zip") {
        Some(url.to_string())
    } else {
        None
    }
}

pub(crate) fn extract_changelog_section(changelog: &str, tag: &str) -> Option<String> {
    let clean_tag = tag.trim();
    let tag_no_v = clean_tag
        .strip_prefix('v')
        .or_else(|| clean_tag.strip_prefix('V'))
        .unwrap_or(clean_tag);
    let hdr_v = format!("## [v{tag_no_v}]");
    let hdr_plain = format!("## [{tag_no_v}]");

    let mut in_section = false;
    let mut lines: Vec<String> = Vec::new();
    let mut total_chars = 0usize;

    for raw in changelog.lines() {
        let line = raw.trim();
        if !in_section {
            if line.starts_with(&hdr_v) || line.starts_with(&hdr_plain) {
                in_section = true;
            }
            continue;
        }
        if line.starts_with("## [") {
            break;
        }
        if line.is_empty() || line.starts_with("### ") {
            continue;
        }
        let item = line
            .strip_prefix("- ")
            .or_else(|| line.strip_prefix("* "))
            .unwrap_or(line);
        let cleaned = item.replace("**", "").replace('`', "");
        let formatted = format!("• {cleaned}");
        if lines.len() >= 8 || total_chars + formatted.len() > 700 {
            break;
        }
        total_chars += formatted.len();
        lines.push(formatted);
    }

    (!lines.is_empty()).then(|| lines.join("\n"))
}

fn fetch_release_notes(agent: &ureq::Agent, tag: &str, lang: UiLanguage) -> Option<String> {
    let files: &[&str] = match lang {
        UiLanguage::Ru => &["CHANGELOG.ru.md", "CHANGELOG.md"],
        UiLanguage::En => &["CHANGELOG.md"],
    };
    for file in files {
        let url = format!("{RAW_REPO_PREFIX}{tag}/{file}");
        let Ok(resp) = agent
            .get(&url)
            .set(
                "User-Agent",
                concat!("WattPeek/", env!("CARGO_PKG_VERSION")),
            )
            .call()
        else {
            continue;
        };
        if let Ok(body) = resp.into_string() {
            if let Some(notes) = extract_changelog_section(&body, tag) {
                return Some(notes);
            }
        }
    }
    None
}

fn fetch_latest(lang: UiLanguage) -> Result<UpdateInfo, String> {
    // Use GitHub's public web redirect (`/releases/latest` -> `/releases/tag/vX.Y.Z`)
    // instead of `api.github.com` to avoid unauthenticated 60 req/hr IP/VPN 403 rate limits.
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(10))
        .redirects(5)
        .build();

    let head_res = agent
        .head(RELEASES_LATEST_URL)
        .set(
            "User-Agent",
            concat!("WattPeek/", env!("CARGO_PKG_VERSION")),
        )
        .call();
    let resp = match head_res {
        Ok(r) => r,
        Err(_) => agent
            .get(RELEASES_LATEST_URL)
            .set(
                "User-Agent",
                concat!("WattPeek/", env!("CARGO_PKG_VERSION")),
            )
            .call()
            .map_err(|err| format!("HTTP request failed: {err}"))?,
    };

    let final_url = resp.get_url().to_string();
    let tag = extract_tag_from_redirect_url(&final_url)
        .ok_or_else(|| format!("Unexpected release redirect URL: {final_url}"))?;

    let url = format!("{RELEASES_TAG_PREFIX}{tag}");
    let download_url = sanitize_download_url(&format!("{DOWNLOAD_URL_PREFIX}{tag}/WattPeek.zip"));
    let notes = if is_newer(&tag, env!("CARGO_PKG_VERSION")) {
        fetch_release_notes(&agent, &tag, lang)
    } else {
        None
    };

    Ok(UpdateInfo {
        version: tag,
        url,
        download_url,
        notes,
    })
}

pub async fn run_check_once(backend: &Arc<DaemonBackend>, manual: bool) {
    let current_version = env!("CARGO_PKG_VERSION");
    let lang = backend.config_snapshot().language;
    if manual {
        backend.set_update_status(UpdateStatus::Checking);
    }

    let fetched = if let Some(fake_tag) = fake_update_override() {
        Ok(UpdateInfo {
            version: fake_tag,
            url: RELEASES_PAGE_URL.to_string(),
            download_url: None,
            notes: Some("• Sample release note item\n• Improved device support".to_string()),
        })
    } else {
        match tokio::task::spawn_blocking(move || fetch_latest(lang)).await {
            Ok(res) => res,
            Err(err) => Err(format!("Update check task failed: {err}")),
        }
    };

    match fetched {
        Ok(info) => {
            if is_newer(&info.version, current_version) {
                tracing::info!(
                    "Update available: latest={} current={}",
                    info.version,
                    current_version
                );
                backend.set_update_state(Some(info), UpdateStatus::Available);
            } else {
                tracing::debug!(
                    "No newer update: latest={} current={}",
                    info.version,
                    current_version
                );
                let status = if manual {
                    UpdateStatus::UpToDate
                } else {
                    UpdateStatus::Idle
                };
                backend.set_update_state(None, status);
            }
        }
        Err(err) => {
            tracing::debug!("Update check skipped/failed: {err}");
            if manual {
                backend.set_update_status(UpdateStatus::Error(err));
            }
        }
    }
}

pub fn spawn_update_checker(backend: Arc<DaemonBackend>) {
    tokio::spawn(async move {
        let initial_delay = if fake_update_override().is_some() {
            Duration::from_secs(FAKE_UPDATE_STARTUP_DELAY_SECS)
        } else {
            Duration::from_secs(STARTUP_DELAY_SECS)
        };
        tokio::select! {
            _ = tokio::time::sleep(initial_delay) => {}
            _ = backend.wait_update_wake() => {}
        }

        loop {
            let manual = backend.take_manual_update_check();
            if manual || backend.config_snapshot().check_updates {
                run_check_once(&backend, manual).await;
            } else if backend.snapshot().update.is_some() {
                backend.set_update_state(None, UpdateStatus::Idle);
            }

            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(CHECK_INTERVAL_SECS)) => {}
                _ = backend.wait_update_wake() => {}
            }
        }
    });
}

#[cfg(target_os = "windows")]
fn find_extracted_exe(dir: &std::path::Path) -> Option<std::path::PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if name.eq_ignore_ascii_case("wattpeek.exe") {
                    return Some(path);
                }
            }
        } else if path.is_dir() {
            if let Some(found) = find_extracted_exe(&path) {
                return Some(found);
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn download_and_prepare_windows_update(download_url: &str) -> Result<std::path::PathBuf, String> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let validated_url = sanitize_download_url(download_url)
        .ok_or_else(|| "Untrusted update download URL".to_string())?;
    let target_exe =
        std::env::current_exe().map_err(|e| format!("Failed to locate current executable: {e}"))?;

    let update_dir = std::env::temp_dir().join("wattpeek_update");
    let _ = std::fs::remove_dir_all(&update_dir);
    std::fs::create_dir_all(&update_dir)
        .map_err(|e| format!("Failed to create temp update dir: {e}"))?;

    let zip_path = update_dir.join("WattPeek.zip");
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(60))
        .build();
    let resp = agent
        .get(&validated_url)
        .set(
            "User-Agent",
            concat!("WattPeek/", env!("CARGO_PKG_VERSION")),
        )
        .call()
        .map_err(|e| format!("Download failed: {e}"))?;

    let mut file =
        std::fs::File::create(&zip_path).map_err(|e| format!("Failed to create zip file: {e}"))?;
    let mut reader = resp.into_reader().take(MAX_ZIP_BYTES + 1);
    let written =
        std::io::copy(&mut reader, &mut file).map_err(|e| format!("Failed to write zip: {e}"))?;
    drop(file);
    if written == 0 || written > MAX_ZIP_BYTES {
        return Err("Downloaded archive size is invalid".to_string());
    }

    let mut magic = [0u8; 4];
    {
        let mut f =
            std::fs::File::open(&zip_path).map_err(|e| format!("Cannot read zip file: {e}"))?;
        f.read_exact(&mut magic)
            .map_err(|e| format!("Zip file truncated: {e}"))?;
    }
    if &magic != b"PK\x03\x04" {
        return Err("Downloaded file is not a valid ZIP archive".to_string());
    }

    let extract_dir = update_dir.join("extract");
    let ps_extract = format!(
        "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
        zip_path.display().to_string().replace('\'', "''"),
        extract_dir.display().to_string().replace('\'', "''"),
    );
    let status = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &ps_extract,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("Failed to extract archive: {e}"))?;
    if !status.success() {
        return Err("Archive extraction failed".to_string());
    }

    let new_exe = find_extracted_exe(&extract_dir)
        .ok_or_else(|| "WattPeek.exe not found inside downloaded archive".to_string())?;

    // Verify we have write permission next to target_exe before shutting down.
    let staged_exe = target_exe.with_extension("exe.new");
    std::fs::copy(&new_exe, &staged_exe)
        .map_err(|e| format!("Cannot write to install folder (try updating manually): {e}"))?;

    let pid = std::process::id();
    let script_path = update_dir.join("apply_update.ps1");
    let esc_target = target_exe.display().to_string().replace('\'', "''");
    let esc_staged = staged_exe.display().to_string().replace('\'', "''");
    let esc_dir = update_dir.display().to_string().replace('\'', "''");
    let script = format!(
        "$target = '{esc_target}'\n\
         $staged = '{esc_staged}'\n\
         $tmpDir = '{esc_dir}'\n\
         try {{ Wait-Process -Id {pid} -Timeout 15 -ErrorAction SilentlyContinue }} catch {{}}\n\
         Start-Sleep -Milliseconds 300\n\
         for ($i = 0; $i -lt 20; $i++) {{\n\
           try {{\n\
             Move-Item -LiteralPath $staged -Destination $target -Force -ErrorAction Stop\n\
             break\n\
           }} catch {{\n\
             Start-Sleep -Milliseconds 300\n\
           }}\n\
         }}\n\
         if (Test-Path -LiteralPath $target) {{\n\
           Start-Process -FilePath $target\n\
         }}\n\
         Start-Sleep -Seconds 2\n\
         Remove-Item -LiteralPath $tmpDir -Recurse -Force -ErrorAction SilentlyContinue\n"
    );
    std::fs::write(&script_path, script)
        .map_err(|e| format!("Failed to write updater script: {e}"))?;

    Ok(script_path)
}

#[cfg(target_os = "windows")]
pub fn spawn_install_update(backend: Arc<DaemonBackend>) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let Some(info) = backend.snapshot().update else {
        return;
    };
    let Some(download_url) = info.download_url else {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", &info.url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
        return;
    };
    if !backend.try_begin_update_install() {
        return;
    }
    backend.set_update_status(UpdateStatus::Downloading);

    tokio::spawn(async move {
        let res =
            tokio::task::spawn_blocking(move || download_and_prepare_windows_update(&download_url))
                .await;

        match res {
            Ok(Ok(script_path)) => {
                tracing::info!("Update downloaded and staged; launching updater script");
                let spawn_res = std::process::Command::new("powershell.exe")
                    .args([
                        "-NoProfile",
                        "-ExecutionPolicy",
                        "Bypass",
                        "-WindowStyle",
                        "Hidden",
                        "-File",
                    ])
                    .arg(&script_path)
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn();
                match spawn_res {
                    Ok(_) => {
                        backend.quit_all();
                    }
                    Err(err) => {
                        backend.finish_update_install();
                        backend.set_update_status(UpdateStatus::Error(format!(
                            "Failed to launch updater: {err}"
                        )));
                    }
                }
            }
            Ok(Err(err)) => {
                tracing::warn!("Update install failed: {err}");
                backend.finish_update_install();
                backend.set_update_status(UpdateStatus::Error(err));
            }
            Err(err) => {
                tracing::warn!("Update install task panicked: {err}");
                backend.finish_update_install();
                backend.set_update_status(UpdateStatus::Error(format!("Update task error: {err}")));
            }
        }
    });
}

#[cfg(not(target_os = "windows"))]
pub fn spawn_install_update(backend: Arc<DaemonBackend>) {
    if let Some(info) = backend.snapshot().update {
        let _ = std::process::Command::new("xdg-open")
            .arg(&info.url)
            .spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::{
        extract_changelog_section, extract_tag_from_redirect_url, is_newer, parse_version,
        sanitize_download_url,
    };

    #[test]
    fn extract_tag_from_redirect_url_validates_repo_prefix_and_semver() {
        assert_eq!(
            extract_tag_from_redirect_url(
                "https://github.com/BeerLover47/WattPeek/releases/tag/v1.0.0"
            )
            .as_deref(),
            Some("v1.0.0")
        );
        assert_eq!(
            extract_tag_from_redirect_url(
                "https://github.com/BeerLover47/WattPeek/releases/tag/v0.2.1?ref=latest"
            )
            .as_deref(),
            Some("v0.2.1")
        );
        assert_eq!(
            extract_tag_from_redirect_url("https://evil.example/WattPeek/releases/tag/v1.0.0"),
            None
        );
        assert_eq!(
            extract_tag_from_redirect_url(
                "https://github.com/BeerLover47/WattPeek/releases/tag/not-a-version"
            ),
            None
        );
    }

    #[test]
    fn sanitize_download_url_requires_repo_release_zip() {
        let ok = "https://github.com/BeerLover47/WattPeek/releases/download/v1.0.0/WattPeek.zip";
        assert_eq!(sanitize_download_url(ok).as_deref(), Some(ok));
        assert_eq!(
            sanitize_download_url("https://evil.example/WattPeek.zip"),
            None
        );
        assert_eq!(
            sanitize_download_url(
                "https://github.com/BeerLover47/WattPeek/releases/download/v1.0.0/WattPeek.exe"
            ),
            None
        );
    }

    #[test]
    fn parse_version_handles_valid_and_invalid_inputs() {
        assert_eq!(parse_version("0.2.0"), Some((0, 2, 0, false)));
        assert_eq!(parse_version("v0.2.0"), Some((0, 2, 0, false)));
        assert_eq!(parse_version("V1.0.0"), Some((1, 0, 0, false)));
        assert_eq!(parse_version(" V1.2.3 "), Some((1, 2, 3, false)));
        assert_eq!(parse_version("v0.2.0-beta.1"), Some((0, 2, 0, true)));
        assert_eq!(parse_version("0.2.0+build.42"), Some((0, 2, 0, false)));
        assert_eq!(parse_version("v0.2.0-rc1+abc"), Some((0, 2, 0, true)));
        assert_eq!(parse_version("0.2.0-"), Some((0, 2, 0, false)));
        assert_eq!(parse_version("0.2"), None);
        assert_eq!(parse_version("1"), None);
        assert_eq!(parse_version("0.2.0.1"), None);
        assert_eq!(parse_version("0.2."), None);
        assert_eq!(parse_version("0.a.0"), None);
        assert_eq!(parse_version("-1.0.0"), None);
        assert_eq!(parse_version("v"), None);
        assert_eq!(parse_version("garbage"), None);
        assert_eq!(parse_version(""), None);
    }

    #[test]
    fn is_newer_compares_semver_and_prereleases() {
        assert!(is_newer("V1.0.0", "0.9.9"));
        assert!(is_newer("v0.2.0", "0.1.9"));
        assert!(is_newer("0.2.1", "0.2.0"));
        assert!(!is_newer("0.9.9", "V1.0.0"));
        assert!(!is_newer("0.1.9", "0.2.0"));
        assert!(!is_newer("0.2.0", "0.2.1"));

        assert!(is_newer("v0.2.0", "0.2.0-beta"));
        assert!(!is_newer("v0.2.0-beta", "0.2.0"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("v0.2.0", "0.2.0"));
        assert!(!is_newer("v0.2.0-beta", "0.2.0-beta"));
        assert!(!is_newer("0.2.0-rc1", "0.2.0-beta"));
        assert!(is_newer("0.2.1-alpha", "0.2.0"));

        assert!(!is_newer("0.2.0+build.2", "0.2.0+build.1"));
        assert!(is_newer("0.2.1+build.1", "0.2.0+build.99"));
        assert!(is_newer("V1.0.0+exp.sha", "1.0.0-rc.1+exp.sha"));

        assert!(!is_newer("garbage", "0.2.0"));
        assert!(!is_newer("v0.2.0", "garbage"));
        assert!(!is_newer("0.2", "0.1.9"));
        assert!(!is_newer("0.2.0", "0.1"));
        assert!(!is_newer("", "0.2.0"));
    }

    #[test]
    fn extract_changelog_section_parses_bilingual_and_strips_markdown() {
        let md = "\
# История изменений

## [Unreleased]

## [v1.1.0] - 2026-12-19

### Добавлено
- Установщик **Windows** (`WattPeek-Setup.exe`) без прав админа.
- Авто-тема «Как в системе».

### Исправлено
- Уведомления теперь со звуком.

## [v1.0.2] - 2026-12-18
- Старое изменение
";
        let notes = extract_changelog_section(md, "v1.1.0").expect("should find v1.1.0");
        assert!(notes.contains("• Установщик Windows (WattPeek-Setup.exe) без прав админа."));
        assert!(notes.contains("• Авто-тема «Как в системе»."));
        assert!(notes.contains("• Уведомления теперь со звуком."));
        assert!(!notes.contains("Старое изменение"));
        assert_eq!(extract_changelog_section(md, "v9.9.9"), None);
    }
}
