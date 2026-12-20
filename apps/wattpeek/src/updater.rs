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
    if url.starts_with(DOWNLOAD_URL_PREFIX)
        && url.ends_with(".zip")
        && !url.contains("..")
        && !url.contains(['?', '#'])
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        Some(url.to_string())
    } else {
        None
    }
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn checksums_url_for_download(download_url: &str) -> Option<String> {
    let valid = sanitize_download_url(download_url)?;
    let (base, _) = valid.rsplit_once('/')?;
    Some(format!("{base}/SHA256SUMS.txt"))
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn parse_sha256sums_entry(body: &str, filename: &str) -> Option<String> {
    for raw_line in body.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        if hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
            && name.eq_ignore_ascii_case(filename)
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Pure-Rust FIPS 180-4 SHA-256 returning 64 lowercase hex characters.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0x00);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        let _ = write!(&mut out, "{word:08x}");
    }
    out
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
fn find_extracted_exe(
    dir: &std::path::Path,
    root_canon: &std::path::Path,
    depth: usize,
) -> Option<std::path::PathBuf> {
    if depth > 3 {
        return None;
    }
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let path = entry.path();
        if ft.is_file() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if name.eq_ignore_ascii_case("wattpeek.exe") {
                    if let Ok(canon) = path.canonicalize() {
                        if canon.starts_with(root_canon) {
                            return Some(canon);
                        }
                    }
                }
            }
        } else if ft.is_dir() {
            if let Some(found) = find_extracted_exe(&path, root_canon, depth + 1) {
                return Some(found);
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn open_https_url_windows(url: &str) {
    if !url.starts_with("https://") || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return;
    }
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

#[cfg(target_os = "windows")]
fn download_and_prepare_windows_update(download_url: &str) -> Result<std::path::PathBuf, String> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let validated_url = sanitize_download_url(download_url)
        .ok_or_else(|| "Untrusted update download URL".to_string())?;
    let sums_url = checksums_url_for_download(&validated_url)
        .ok_or_else(|| "Failed to derive checksums URL".to_string())?;
    let target_exe =
        std::env::current_exe().map_err(|e| format!("Failed to locate current executable: {e}"))?;

    let unique_name = format!(
        "wattpeek_update_{}_{}",
        std::process::id(),
        crate::ipc::generate_ipc_token()
    );
    let update_dir = std::env::temp_dir().join(unique_name);
    std::fs::create_dir(&update_dir)
        .map_err(|e| format!("Failed to create temp update dir: {e}"))?;
    let is_symlink = std::fs::symlink_metadata(&update_dir)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(true);
    if is_symlink {
        return Err("Refusing to use symlinked temp update directory".to_string());
    }

    struct TempDirGuard(Option<std::path::PathBuf>);
    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            if let Some(dir) = &self.0 {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }
    let mut cleanup_guard = TempDirGuard(Some(update_dir.clone()));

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

    let mut zip_bytes = Vec::new();
    let written = resp
        .into_reader()
        .take(MAX_ZIP_BYTES + 1)
        .read_to_end(&mut zip_bytes)
        .map_err(|e| format!("Failed to read zip payload: {e}"))? as u64;
    if written == 0 || written > MAX_ZIP_BYTES {
        return Err("Downloaded archive size is invalid".to_string());
    }
    if zip_bytes.len() < 4 || &zip_bytes[..4] != b"PK\x03\x04" {
        return Err("Downloaded file is not a valid ZIP archive".to_string());
    }

    // Verify SHA-256 against the release's official SHA256SUMS.txt before extracting anything.
    let sums_body = agent
        .get(&sums_url)
        .set(
            "User-Agent",
            concat!("WattPeek/", env!("CARGO_PKG_VERSION")),
        )
        .call()
        .map_err(|e| format!("Release checksum verification failed: {e}"))?
        .into_string()
        .map_err(|e| format!("Release checksum verification failed: {e}"))?;
    let expected_sha = parse_sha256sums_entry(&sums_body, "WattPeek.zip").ok_or_else(|| {
        "Release checksum verification failed: WattPeek.zip missing in SHA256SUMS.txt".to_string()
    })?;
    let actual_sha = sha256_hex(&zip_bytes);
    if !crate::ipc::constant_time_eq(actual_sha.as_bytes(), expected_sha.as_bytes()) {
        return Err("Release checksum verification failed: SHA-256 mismatch".to_string());
    }

    std::fs::write(&zip_path, &zip_bytes).map_err(|e| format!("Failed to write zip file: {e}"))?;
    drop(zip_bytes);

    let extract_dir = update_dir.join("extract");
    std::fs::create_dir(&extract_dir).map_err(|e| format!("Failed to create extract dir: {e}"))?;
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

    let extract_canon = extract_dir
        .canonicalize()
        .map_err(|e| format!("Failed to resolve extract dir: {e}"))?;
    let new_exe = find_extracted_exe(&extract_dir, &extract_canon, 0)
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
         for ($i = 0; $i -lt 30; $i++) {{\n\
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

    cleanup_guard.0 = None;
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
        open_https_url_windows(&info.url);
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
        if info.url.starts_with("https://")
            && !info
                .url
                .chars()
                .any(|c| c.is_whitespace() || c.is_control())
        {
            let _ = std::process::Command::new("xdg-open")
                .arg(&info.url)
                .spawn();
        }
    }
}

/// Keeps the Inno Setup per-user `Uninstall\...\DisplayVersion` registry value in sync
/// with the running binary after an in-app 1-click self-update so Windows Apps & Winget
/// never report a stale version. No-op for portable copies or dev builds.
#[cfg(target_os = "windows")]
pub fn sync_installed_display_version() {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_READ, KEY_WRITE, REG_SZ,
    };

    const UNINSTALL_SUBKEY: &str =
        "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{8E9A2F1C-5B44-4D3C-A7E1-6D93B0E42C11}_is1";

    fn to_wide_nul(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn read_reg_sz(hkey: HKEY, name: &str) -> Option<String> {
        let name_w = to_wide_nul(name);
        let mut reg_type = 0u32;
        let mut byte_len = 0u32;
        let rc = unsafe {
            RegQueryValueExW(
                hkey,
                name_w.as_ptr(),
                null(),
                &mut reg_type,
                null_mut(),
                &mut byte_len,
            )
        };
        if rc != 0 || reg_type != REG_SZ || !(2..=8192).contains(&byte_len) {
            return None;
        }
        let mut buf = vec![0u16; (byte_len as usize).div_ceil(2)];
        let rc = unsafe {
            RegQueryValueExW(
                hkey,
                name_w.as_ptr(),
                null(),
                &mut reg_type,
                buf.as_mut_ptr().cast::<u8>(),
                &mut byte_len,
            )
        };
        if rc != 0 {
            return None;
        }
        let wlen = (byte_len as usize / 2).min(buf.len());
        let nul = buf[..wlen].iter().position(|&c| c == 0).unwrap_or(wlen);
        Some(String::from_utf16_lossy(&buf[..nul]))
    }

    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let exe_dir = exe
        .parent()
        .map(|p| {
            let s = p.to_string_lossy();
            s.strip_prefix(r"\\?\")
                .unwrap_or(&s)
                .trim_end_matches('\\')
                .to_lowercase()
        })
        .unwrap_or_default();

    let subkey_w = to_wide_nul(UNINSTALL_SUBKEY);
    let mut hkey: HKEY = null_mut();
    let rc = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey_w.as_ptr(),
            0,
            KEY_READ | KEY_WRITE,
            &mut hkey,
        )
    };
    if rc != 0 || hkey.is_null() {
        return;
    }

    let installed_dir = read_reg_sz(hkey, "InstallLocation")
        .map(|s| s.trim_end_matches('\\').to_lowercase())
        .unwrap_or_default();
    let current_ver = env!("CARGO_PKG_VERSION");

    if !installed_dir.is_empty()
        && installed_dir == exe_dir
        && read_reg_sz(hkey, "DisplayVersion").as_deref() != Some(current_ver)
    {
        let name_w = to_wide_nul("DisplayVersion");
        let val_w = to_wide_nul(current_ver);
        let bytes = (val_w.len() * std::mem::size_of::<u16>()) as u32;
        unsafe {
            let _ = RegSetValueExW(
                hkey,
                name_w.as_ptr(),
                0,
                REG_SZ,
                val_w.as_ptr().cast::<u8>(),
                bytes,
            );
        }
    }

    unsafe {
        RegCloseKey(hkey);
    }
}

#[cfg(not(target_os = "windows"))]
pub fn sync_installed_display_version() {}

#[cfg(test)]
mod tests {
    use super::{
        checksums_url_for_download, extract_changelog_section, extract_tag_from_redirect_url,
        is_newer, parse_sha256sums_entry, parse_version, sanitize_download_url, sha256_hex,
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

    #[test]
    fn sha256_hex_matches_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn parse_sha256sums_and_url_derivation() {
        let sums = "\
7494FF50FC58BD039BE9118441EEB57861D947C64181745D78F77B30CF138760  WattPeek-Setup.exe
f20dbeb2abb5d5ef4f33270a567fc80e5bc70f9f546a431aa8e1f5f857d11fbc *WattPeek.zip
short  WattPeek.deb
";
        assert_eq!(
            parse_sha256sums_entry(sums, "WattPeek.zip").as_deref(),
            Some("f20dbeb2abb5d5ef4f33270a567fc80e5bc70f9f546a431aa8e1f5f857d11fbc")
        );
        assert_eq!(
            parse_sha256sums_entry(sums, "wattpeek-setup.exe").as_deref(),
            Some("7494ff50fc58bd039be9118441eeb57861d947c64181745d78f77b30cf138760")
        );
        assert_eq!(parse_sha256sums_entry(sums, "WattPeek.deb"), None);
        assert_eq!(parse_sha256sums_entry(sums, "missing.zip"), None);

        assert_eq!(
            checksums_url_for_download(
                "https://github.com/BeerLover47/WattPeek/releases/download/v1.1.1/WattPeek.zip"
            )
            .as_deref(),
            Some("https://github.com/BeerLover47/WattPeek/releases/download/v1.1.1/SHA256SUMS.txt")
        );
        assert_eq!(
            sanitize_download_url(
                "https://github.com/BeerLover47/WattPeek/releases/download/v1.1.1/../evil.zip"
            ),
            None
        );
        assert_eq!(
            sanitize_download_url(
                "https://github.com/BeerLover47/WattPeek/releases/download/v1.1.1/WattPeek.zip?x=1"
            ),
            None
        );
    }
}
