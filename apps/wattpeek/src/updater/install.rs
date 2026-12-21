use crate::backend::DaemonBackend;
use crate::url_open::open_https_url;
use std::sync::Arc;

#[cfg(any(target_os = "windows", target_os = "linux"))]
use super::checksum::{checksums_url_for_download, parse_sha256sums_entry, sha256_hex};
#[cfg(any(target_os = "windows", target_os = "linux"))]
use super::sanitize_download_url;
#[cfg(any(target_os = "windows", target_os = "linux"))]
use crate::ipc::UpdateStatus;
#[cfg(any(target_os = "windows", target_os = "linux"))]
use std::time::Duration;

#[cfg(any(target_os = "windows", target_os = "linux"))]
const MAX_ASSET_BYTES: u64 = 50 * 1024 * 1024;
#[cfg(target_os = "windows")]
const MAX_EXE_BYTES: u64 = 80 * 1024 * 1024;
#[cfg(any(target_os = "windows", target_os = "linux"))]
const MAX_SUMS_BYTES: u64 = 64 * 1024;
#[cfg(target_os = "windows")]
const MAX_ZIP_ENTRIES: usize = 64;

#[cfg(any(target_os = "linux", test))]
fn is_valid_deb_magic(bytes: &[u8]) -> bool {
    bytes.len() >= 8 && &bytes[..8] == b"!<arch>\n"
}

#[cfg(target_os = "windows")]
const APPLY_UPDATE_PS1: &str = "\
$target = $env:WATTPEEK_UPDATE_TARGET\r\n\
$staged = $env:WATTPEEK_UPDATE_STAGED\r\n\
$tmpDir = $env:WATTPEEK_UPDATE_TMPDIR\r\n\
$parentPid = [int]$env:WATTPEEK_UPDATE_PID\r\n\
try { Wait-Process -Id $parentPid -Timeout 15 -ErrorAction SilentlyContinue } catch {}\r\n\
Start-Sleep -Milliseconds 300\r\n\
for ($i = 0; $i -lt 30; $i++) {\r\n\
  try {\r\n\
    Move-Item -LiteralPath $staged -Destination $target -Force -ErrorAction Stop\r\n\
    break\r\n\
  } catch {\r\n\
    Start-Sleep -Milliseconds 300\r\n\
  }\r\n\
}\r\n\
if ($target -and (Test-Path -LiteralPath $target)) {\r\n\
  Start-Process -FilePath $target\r\n\
}\r\n\
Start-Sleep -Seconds 2\r\n\
if ($tmpDir -and (Test-Path -LiteralPath $tmpDir)) {\r\n\
  Remove-Item -LiteralPath $tmpDir -Recurse -Force -ErrorAction SilentlyContinue\r\n\
}\r\n";

#[cfg(target_os = "windows")]
struct PreparedUpdate {
    script_path: std::path::PathBuf,
    target_exe: std::path::PathBuf,
    staged_exe: std::path::PathBuf,
    update_dir: std::path::PathBuf,
    pid: u32,
}

/// Resolves `%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe` via `GetSystemDirectoryW`
/// so Windows never resolves a planted `powershell.exe` from the application or downloads directory.
#[cfg(target_os = "windows")]
fn resolve_system_powershell_exe() -> Result<std::path::PathBuf, String> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;

    let mut buf = vec![0u16; 260];
    let mut len = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if len == 0 {
        return Err("Failed to locate Windows System32 directory".to_string());
    }
    if len >= buf.len() {
        buf.resize(len + 1, 0);
        len = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
        if len == 0 || len >= buf.len() {
            return Err("Failed to locate Windows System32 directory".to_string());
        }
    }

    let sys_dir = std::path::PathBuf::from(OsString::from_wide(&buf[..len]));
    let ps_exe = sys_dir
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe");
    if !ps_exe.is_file() {
        return Err(format!(
            "System PowerShell executable not found at {}",
            ps_exe.display()
        ));
    }
    Ok(ps_exe)
}

/// Extracts only `WattPeek.exe` directly from an in-memory ZIP buffer with strict Zip Slip,
/// entry-count, symlink, PE-magic, and uncompressed size (Zip Bomb) checks.
#[cfg(target_os = "windows")]
fn extract_wattpeek_exe_from_zip(zip_bytes: &[u8]) -> Result<Vec<u8>, String> {
    use std::io::Read;

    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes))
        .map_err(|e| format!("Invalid ZIP archive: {e}"))?;
    if archive.len() > MAX_ZIP_ENTRIES {
        return Err("Downloaded archive contains too many entries".to_string());
    }

    for idx in 0..archive.len() {
        let entry = archive
            .by_index(idx)
            .map_err(|e| format!("Failed to read ZIP entry: {e}"))?;
        let Some(enclosed) = entry.enclosed_name() else {
            continue;
        };
        let is_unix_symlink = entry
            .unix_mode()
            .is_some_and(|m| (m & 0o170000) == 0o120000);
        if !entry.is_file() || entry.is_symlink() || is_unix_symlink {
            continue;
        }
        if enclosed.components().count() > 3 {
            continue;
        }
        let is_wattpeek_exe = enclosed
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("wattpeek.exe"));
        if !is_wattpeek_exe {
            continue;
        }
        if entry.size() > MAX_EXE_BYTES {
            return Err("Extracted executable exceeds maximum allowed size".to_string());
        }

        let mut exe_bytes = Vec::with_capacity((entry.size() as usize).min(16 * 1024 * 1024));
        let read_len = entry
            .take(MAX_EXE_BYTES + 1)
            .read_to_end(&mut exe_bytes)
            .map_err(|e| format!("Failed to extract WattPeek.exe: {e}"))?
            as u64;
        if read_len == 0 || read_len > MAX_EXE_BYTES {
            return Err("Extracted executable size is invalid".to_string());
        }
        if exe_bytes.len() < 2 || &exe_bytes[..2] != b"MZ" {
            return Err("Extracted WattPeek.exe is not a valid Windows executable".to_string());
        }
        return Ok(exe_bytes);
    }

    Err("WattPeek.exe not found inside downloaded archive".to_string())
}

#[cfg(target_os = "windows")]
fn download_and_prepare_windows_update(download_url: &str) -> Result<PreparedUpdate, String> {
    use std::io::Read;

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
    if !resp.get_url().starts_with("https://") {
        return Err("Refusing non-HTTPS redirect for update download".to_string());
    }

    let mut zip_bytes = Vec::new();
    let written = resp
        .into_reader()
        .take(MAX_ASSET_BYTES + 1)
        .read_to_end(&mut zip_bytes)
        .map_err(|e| format!("Failed to read zip payload: {e}"))? as u64;
    if written == 0 || written > MAX_ASSET_BYTES {
        return Err("Downloaded archive size is invalid".to_string());
    }
    if zip_bytes.len() < 4 || &zip_bytes[..4] != b"PK\x03\x04" {
        return Err("Downloaded file is not a valid ZIP archive".to_string());
    }

    // Verify SHA-256 against the release's official SHA256SUMS.txt before extracting anything.
    let sums_resp = agent
        .get(&sums_url)
        .set(
            "User-Agent",
            concat!("WattPeek/", env!("CARGO_PKG_VERSION")),
        )
        .call()
        .map_err(|e| format!("Release checksum verification failed: {e}"))?;
    if !sums_resp.get_url().starts_with("https://") {
        return Err("Refusing non-HTTPS redirect for SHA256SUMS.txt".to_string());
    }
    let mut sums_raw = Vec::new();
    let sums_len = sums_resp
        .into_reader()
        .take(MAX_SUMS_BYTES + 1)
        .read_to_end(&mut sums_raw)
        .map_err(|e| format!("Release checksum verification failed: {e}"))?
        as u64;
    if sums_len == 0 || sums_len > MAX_SUMS_BYTES {
        return Err("Release checksum file size is invalid".to_string());
    }
    let sums_body = String::from_utf8(sums_raw)
        .map_err(|_| "Release checksum file is not valid UTF-8".to_string())?;
    let expected_sha = parse_sha256sums_entry(&sums_body, "WattPeek.zip").ok_or_else(|| {
        "Release checksum verification failed: WattPeek.zip missing in SHA256SUMS.txt".to_string()
    })?;
    let actual_sha = sha256_hex(&zip_bytes);
    if !crate::ipc::constant_time_eq(actual_sha.as_bytes(), expected_sha.as_bytes()) {
        return Err("Release checksum verification failed: SHA-256 mismatch".to_string());
    }

    let exe_bytes = extract_wattpeek_exe_from_zip(&zip_bytes)?;
    drop(zip_bytes);

    // Verify we have write permission next to target_exe before shutting down.
    let staged_exe = target_exe.with_extension("exe.new");
    std::fs::write(&staged_exe, &exe_bytes)
        .map_err(|e| format!("Cannot write to install folder (try updating manually): {e}"))?;

    let script_path = update_dir.join("apply_update.ps1");
    std::fs::write(&script_path, APPLY_UPDATE_PS1)
        .map_err(|e| format!("Failed to write updater script: {e}"))?;

    cleanup_guard.0 = None;
    Ok(PreparedUpdate {
        script_path,
        target_exe,
        staged_exe,
        update_dir,
        pid: std::process::id(),
    })
}

#[cfg(target_os = "windows")]
pub fn spawn_install_update(backend: Arc<DaemonBackend>) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let Some(info) = backend.snapshot().update else {
        return;
    };
    let Some(download_url) = info.download_url else {
        open_https_url(&info.url);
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
            Ok(Ok(prepared)) => {
                let ps_exe = match resolve_system_powershell_exe() {
                    Ok(p) => p,
                    Err(err) => {
                        let _ = std::fs::remove_dir_all(&prepared.update_dir);
                        let _ = std::fs::remove_file(&prepared.staged_exe);
                        backend.finish_update_install();
                        backend.set_update_status(UpdateStatus::Error(err));
                        return;
                    }
                };
                tracing::info!("Update downloaded and staged; launching updater script");
                let spawn_res = std::process::Command::new(&ps_exe)
                    .args([
                        "-NoProfile",
                        "-NonInteractive",
                        "-ExecutionPolicy",
                        "Bypass",
                        "-WindowStyle",
                        "Hidden",
                        "-File",
                    ])
                    .arg(&prepared.script_path)
                    .env("WATTPEEK_UPDATE_TARGET", &prepared.target_exe)
                    .env("WATTPEEK_UPDATE_STAGED", &prepared.staged_exe)
                    .env("WATTPEEK_UPDATE_TMPDIR", &prepared.update_dir)
                    .env("WATTPEEK_UPDATE_PID", prepared.pid.to_string())
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn();
                match spawn_res {
                    Ok(_) => {
                        backend.quit_all();
                    }
                    Err(err) => {
                        let _ = std::fs::remove_dir_all(&prepared.update_dir);
                        let _ = std::fs::remove_file(&prepared.staged_exe);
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

#[cfg(target_os = "linux")]
pub(super) fn can_install_deb() -> bool {
    use std::path::Path;

    let installed_exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.canonicalize().ok());
    installed_exe.as_deref() == Some(Path::new("/usr/bin/wattpeek"))
        && Path::new("/usr/bin/pkexec").is_file()
        && Path::new("/usr/bin/dpkg").is_file()
}

#[cfg(target_os = "linux")]
fn download_and_verify_deb(
    download_url: &str,
) -> Result<(std::path::PathBuf, std::path::PathBuf), String> {
    use std::io::{Read, Write};
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};

    let valid_url = sanitize_download_url(download_url)
        .filter(|u| u.ends_with(".deb"))
        .ok_or_else(|| "Untrusted update download URL".to_string())?;
    let sums_url = checksums_url_for_download(&valid_url)
        .ok_or_else(|| "Failed to derive checksums URL".to_string())?;
    let filename = valid_url
        .rsplit_once('/')
        .map(|(_, name)| name)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| "Invalid update asset filename".to_string())?;

    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(30))
        .redirects(5)
        .build();

    let sums_resp = agent
        .get(&sums_url)
        .set(
            "User-Agent",
            concat!("WattPeek/", env!("CARGO_PKG_VERSION")),
        )
        .call()
        .map_err(|e| format!("Release checksum verification failed: {e}"))?;
    if !sums_resp.get_url().starts_with("https://") {
        return Err("Refusing non-HTTPS redirect for SHA256SUMS.txt".to_string());
    }
    let mut sums_bytes = Vec::new();
    let sums_read = sums_resp
        .into_reader()
        .take(MAX_SUMS_BYTES + 1)
        .read_to_end(&mut sums_bytes)
        .map_err(|e| format!("Release checksum verification failed: {e}"))?
        as u64;
    if sums_read == 0 || sums_read > MAX_SUMS_BYTES {
        return Err(
            "Release checksum verification failed: invalid SHA256SUMS.txt size".to_string(),
        );
    }
    let sums_body = String::from_utf8(sums_bytes)
        .map_err(|e| format!("Release checksum verification failed: {e}"))?;
    let expected_hash = parse_sha256sums_entry(&sums_body, filename).ok_or_else(|| {
        format!("Release checksum verification failed: {filename} missing in SHA256SUMS.txt")
    })?;

    let deb_resp = agent
        .get(&valid_url)
        .set(
            "User-Agent",
            concat!("WattPeek/", env!("CARGO_PKG_VERSION")),
        )
        .call()
        .map_err(|e| format!("Download failed: {e}"))?;
    if !deb_resp.get_url().starts_with("https://") {
        return Err("Refusing non-HTTPS redirect for update download".to_string());
    }
    let mut deb_bytes = Vec::new();
    let deb_read = deb_resp
        .into_reader()
        .take(MAX_ASSET_BYTES + 1)
        .read_to_end(&mut deb_bytes)
        .map_err(|e| format!("Failed to read package payload: {e}"))? as u64;
    if deb_read == 0 || deb_read > MAX_ASSET_BYTES {
        return Err("Downloaded package size is invalid".to_string());
    }
    if !is_valid_deb_magic(&deb_bytes) {
        return Err("Downloaded file is not a valid Debian package".to_string());
    }

    let actual_hash = sha256_hex(&deb_bytes);
    if !crate::ipc::constant_time_eq(actual_hash.as_bytes(), expected_hash.as_bytes()) {
        return Err("Release checksum verification failed: SHA-256 mismatch".to_string());
    }

    let temp_dir = std::env::temp_dir().join(format!(
        "wattpeek-update-{}-{}",
        std::process::id(),
        crate::ipc::generate_ipc_token()
    ));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&temp_dir)
        .map_err(|e| format!("Failed to create temp update dir: {e}"))?;
    let is_symlink = std::fs::symlink_metadata(&temp_dir)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(true);
    if is_symlink {
        let _ = std::fs::remove_dir_all(&temp_dir);
        return Err("Refusing to use symlinked temp update directory".to_string());
    }

    let deb_path = temp_dir.join(filename);
    let write_res = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&deb_path)
        .and_then(|mut f| f.write_all(&deb_bytes));
    if let Err(err) = write_res {
        let _ = std::fs::remove_dir_all(&temp_dir);
        return Err(format!("Failed to write downloaded package: {err}"));
    }

    Ok((temp_dir, deb_path))
}

#[cfg(target_os = "linux")]
pub fn spawn_install_update(backend: Arc<DaemonBackend>) {
    let Some(info) = backend.snapshot().update else {
        return;
    };
    let Some(download_url) = info.download_url else {
        open_https_url(&info.url);
        return;
    };
    if !can_install_deb() {
        open_https_url(&info.url);
        return;
    }
    if !backend.try_begin_update_install() {
        return;
    }
    backend.set_update_status(UpdateStatus::Downloading);

    tokio::spawn(async move {
        let dl_res =
            tokio::task::spawn_blocking(move || download_and_verify_deb(&download_url)).await;
        let (temp_dir, deb_path) = match dl_res {
            Ok(Ok(paths)) => paths,
            Ok(Err(err)) => {
                tracing::warn!("Linux .deb update download failed: {err}");
                backend.finish_update_install();
                backend.set_update_status(UpdateStatus::Error(err));
                return;
            }
            Err(err) => {
                tracing::warn!("Linux .deb update task panicked: {err}");
                backend.finish_update_install();
                backend.set_update_status(UpdateStatus::Error(format!("Update task error: {err}")));
                return;
            }
        };

        let install_res = tokio::task::spawn_blocking(move || {
            let out = std::process::Command::new("/usr/bin/pkexec")
                .args(["/usr/bin/dpkg", "-i", "--"])
                .arg(&deb_path)
                .output();
            let _ = std::fs::remove_dir_all(&temp_dir);
            out
        })
        .await;

        match install_res {
            Ok(Ok(out)) if out.status.success() => {
                tracing::info!("Linux .deb update installed successfully; restarting");
                let _ = std::process::Command::new("/bin/sh")
                    .args(["-c", "sleep 1; exec /usr/bin/wattpeek"])
                    .spawn();
                backend.quit_all();
            }
            Ok(Ok(out)) if matches!(out.status.code(), Some(126 | 127)) => {
                tracing::info!("Linux .deb update cancelled by user");
                backend.finish_update_install();
                backend.set_update_status(UpdateStatus::Available);
            }
            Ok(Ok(out)) => {
                let stderr = String::from_utf8_lossy(&out.stderr);
                let msg = if stderr.trim().is_empty() {
                    format!("Package installation failed ({})", out.status)
                } else {
                    stderr.trim().to_string()
                };
                tracing::warn!("Linux .deb update install failed: {msg}");
                backend.finish_update_install();
                backend.set_update_status(UpdateStatus::Error(msg));
            }
            Ok(Err(err)) => {
                tracing::warn!("Failed to launch /usr/bin/pkexec /usr/bin/dpkg: {err}");
                backend.finish_update_install();
                backend.set_update_status(UpdateStatus::Error(format!(
                    "Failed to launch installer: {err}"
                )));
            }
            Err(err) => {
                tracing::warn!("Linux .deb install task panicked: {err}");
                backend.finish_update_install();
                backend.set_update_status(UpdateStatus::Error(format!("Update task error: {err}")));
            }
        }
    });
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
pub fn spawn_install_update(backend: Arc<DaemonBackend>) {
    if let Some(info) = backend.snapshot().update {
        open_https_url(&info.url);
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

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::{extract_wattpeek_exe_from_zip, resolve_system_powershell_exe, MAX_ZIP_ENTRIES};
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn build_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut cursor = std::io::Cursor::new(Vec::new());
        {
            let mut writer = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();
            for (name, data) in entries {
                writer.start_file(*name, opts).unwrap();
                writer.write_all(data).unwrap();
            }
            writer.finish().unwrap();
        }
        cursor.into_inner()
    }

    #[test]
    fn extract_wattpeek_exe_accepts_valid_pe_and_rejects_malicious_zips() {
        let valid = build_zip(&[
            ("WattPeek/README.md", b"hello"),
            ("WattPeek/WattPeek.exe", b"MZ\x90\x00fake_pe"),
        ]);
        let extracted = extract_wattpeek_exe_from_zip(&valid).expect("valid zip should extract");
        assert_eq!(extracted, b"MZ\x90\x00fake_pe");

        let zip_slip = build_zip(&[("../WattPeek.exe", b"MZ\x90\x00evil")]);
        assert!(extract_wattpeek_exe_from_zip(&zip_slip).is_err());

        let non_pe = build_zip(&[("WattPeek/WattPeek.exe", b"not_a_pe_file")]);
        assert!(extract_wattpeek_exe_from_zip(&non_pe).is_err());

        let missing = build_zip(&[("WattPeek/README.md", b"no exe here")]);
        assert!(extract_wattpeek_exe_from_zip(&missing).is_err());

        let mut many_names = Vec::new();
        for i in 0..=MAX_ZIP_ENTRIES {
            many_names.push(format!("file_{i}.txt"));
        }
        let many_refs: Vec<(&str, &[u8])> = many_names
            .iter()
            .map(|s| (s.as_str(), b"x".as_slice()))
            .collect();
        let too_many = build_zip(&many_refs);
        assert!(extract_wattpeek_exe_from_zip(&too_many).is_err());
    }

    #[test]
    fn resolve_system_powershell_returns_absolute_existing_exe() {
        let ps = resolve_system_powershell_exe().expect("System32 PowerShell should resolve");
        assert!(ps.is_absolute());
        assert!(ps.is_file());
        assert!(ps
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("powershell.exe")));
    }

    #[test]
    fn validates_deb_ar_magic() {
        assert!(super::is_valid_deb_magic(b"!<arch>\ndebian-binary"));
        assert!(!super::is_valid_deb_magic(b"!<arch>"));
        assert!(!super::is_valid_deb_magic(b"PK\x03\x04not_a_deb"));
        assert!(!super::is_valid_deb_magic(b""));
    }
}
