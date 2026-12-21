use battmon_core::{AppConfig, DeviceBattery, DiagnosticSnapshot};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateInfo {
    pub version: String,
    pub url: String,
    #[serde(default)]
    pub download_url: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "state", content = "detail", rename_all = "snake_case")]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Error(String),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SnapshotDto {
    pub devices: Vec<DeviceBattery>,
    pub config: AppConfig,
    #[serde(default)]
    pub autostart_enabled: bool,
    #[serde(default)]
    pub diagnostics: DiagnosticSnapshot,
    #[serde(default)]
    pub histories: HashMap<String, Vec<(u64, u8)>>,
    #[serde(default)]
    pub update: Option<UpdateInfo>,
    #[serde(default)]
    pub update_status: UpdateStatus,
    #[serde(default)]
    pub taskbar_repositioning: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum ClientMsg {
    Auth(String),
    Subscribe,
    ShowHud,
    ToggleHud,
    UpdateConfig(Box<AppConfig>),
    SetAutostart(bool),
    SetTaskbarReposition(bool),
    RefreshNow,
    CheckUpdatesNow,
    InstallUpdate,
    HideToTray,
    QuitAll,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum ServerMsg {
    AuthOk,
    Snapshot(Box<SnapshotDto>),
    CloseHud,
    FocusHud,
    EnterMiniMode,
}

#[cfg(unix)]
fn unix_uid_suffix() -> String {
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("Uid:") {
                if let Some(uid) = rest.split_whitespace().next() {
                    if !uid.is_empty() && uid.bytes().all(|b| b.is_ascii_digit()) {
                        return uid.to_string();
                    }
                }
            }
        }
    }
    if let Ok(user) = std::env::var("USER") {
        let clean: String = user
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
            .take(32)
            .collect();
        if !clean.is_empty() {
            return clean;
        }
    }
    format!("pid-{}", std::process::id())
}

/// Returns WattPeek's per-user data directory (`%AppData%\wattpeek` or `~/.config/wattpeek`),
/// falling back to a UID-scoped temp directory on Unix instead of a shared `/tmp/wattpeek`.
pub fn app_data_dir() -> PathBuf {
    if let Some(cfg) = dirs::config_dir() {
        return cfg.join("wattpeek");
    }
    #[cfg(unix)]
    {
        std::env::temp_dir().join(format!("wattpeek-{}", unix_uid_suffix()))
    }
    #[cfg(not(unix))]
    {
        std::env::temp_dir().join("wattpeek")
    }
}

/// Creates a per-user directory if missing, refusing symlinks and setting `0700` on Unix.
pub fn ensure_private_dir(dir: &std::path::Path) -> std::io::Result<()> {
    if let Ok(meta) = std::fs::symlink_metadata(dir) {
        if meta.file_type().is_symlink() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "Refusing to use symlinked data directory",
            ));
        }
    }
    std::fs::create_dir_all(dir)?;
    let meta = std::fs::symlink_metadata(dir)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "Invalid data directory",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

pub fn daemon_port_file() -> PathBuf {
    app_data_dir().join("daemon.port")
}

/// Generates a 128-bit cryptographically random hex token using the OS CSPRNG.
pub fn generate_ipc_token() -> String {
    let mut bytes = [0u8; 16];
    fill_os_random(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Constant-time byte slice comparison to avoid leaking secrets via timing.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(target_os = "windows")]
fn fill_os_random(buf: &mut [u8]) {
    #[link(name = "bcrypt")]
    extern "system" {
        fn BCryptGenRandom(
            h_algorithm: *mut std::ffi::c_void,
            pb_buffer: *mut u8,
            cb_buffer: u32,
            dw_flags: u32,
        ) -> i32;
    }
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            buf.as_mut_ptr(),
            buf.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status != 0 {
        fallback_entropy(buf);
    }
}

#[cfg(unix)]
fn fill_os_random(buf: &mut [u8]) {
    use std::io::Read;
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        if f.read_exact(buf).is_ok() {
            return;
        }
    }
    fallback_entropy(buf);
}

#[cfg(not(any(target_os = "windows", unix)))]
fn fill_os_random(buf: &mut [u8]) {
    fallback_entropy(buf);
}

fn fallback_entropy(buf: &mut [u8]) {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut i = 0;
    while i < buf.len() {
        let mut h = RandomState::new().build_hasher();
        h.write_usize(i);
        h.write_u32(std::process::id());
        let val = h.finish().to_le_bytes();
        let take = (buf.len() - i).min(val.len());
        buf[i..i + take].copy_from_slice(&val[..take]);
        i += take;
    }
}

fn refuse_symlink(path: &std::path::Path) -> std::io::Result<()> {
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "Refusing to write to symlinked file",
            ));
        }
    }
    Ok(())
}

fn write_private_file(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    refuse_symlink(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(bytes)?;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, bytes)?;
    }
    Ok(())
}

pub fn write_daemon_endpoint(port: u16, token: &str) -> std::io::Result<()> {
    let path = daemon_port_file();
    if let Some(parent) = path.parent() {
        ensure_private_dir(parent)?;
    }
    refuse_symlink(&path)?;
    let payload = format!("{port}:{token}");
    let tmp_path = path.with_extension("port.tmp");
    write_private_file(&tmp_path, payload.as_bytes())?;
    if std::fs::rename(&tmp_path, &path).is_err() {
        let _ = std::fs::remove_file(&tmp_path);
        write_private_file(&path, payload.as_bytes())?;
    }
    Ok(())
}

pub fn parse_daemon_endpoint(raw: &str) -> Option<(u16, String)> {
    let (port_str, token_str) = raw.trim().split_once(':')?;
    let port = port_str.trim().parse::<u16>().ok()?;
    let token = token_str.trim();
    if port == 0 || token.len() < 16 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some((port, token.to_string()))
}

pub fn read_daemon_endpoint() -> Option<(u16, String)> {
    let raw = std::fs::read_to_string(daemon_port_file()).ok()?;
    parse_daemon_endpoint(&raw)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WakeAction {
    None,
    Show,
    Toggle,
}

fn send_json_line(stream: &mut TcpStream, msg: &ClientMsg) -> bool {
    let Ok(line) = serde_json::to_string(msg) else {
        return false;
    };
    stream.write_all(line.as_bytes()).is_ok()
        && stream.write_all(b"\n").is_ok()
        && stream.flush().is_ok()
}

const IPC_ACK_MAX_LINE_BYTES: usize = 4 * 1024;
const IPC_SNAPSHOT_MAX_LINE_BYTES: usize = 512 * 1024;

/// Reads one LF-terminated UTF-8 line capped at `max_bytes` so a rogue peer
/// cannot exhaust memory by streaming megabytes without a newline.
fn read_capped_line_sync<R: BufRead>(
    reader: &mut R,
    max_bytes: usize,
) -> std::io::Result<Option<String>> {
    let mut buf = Vec::new();
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            if buf.is_empty() {
                return Ok(None);
            }
            break;
        }
        if let Some(nl_pos) = available.iter().position(|&b| b == b'\n') {
            let to_take = nl_pos + 1;
            if buf.len() + to_take > max_bytes {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "IPC line exceeded maximum allowed size",
                ));
            }
            buf.extend_from_slice(&available[..nl_pos]);
            reader.consume(to_take);
            break;
        }
        let len = available.len();
        if buf.len() + len > max_bytes {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "IPC line exceeded maximum allowed size",
            ));
        }
        buf.extend_from_slice(available);
        reader.consume(len);
    }
    if buf.last() == Some(&b'\r') {
        buf.pop();
    }
    String::from_utf8(buf)
        .map(Some)
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "Invalid UTF-8 in IPC"))
}

/// If an existing WattPeek daemon is already alive, authenticates with its IPC token,
/// performs the requested wake action, and returns `true`.
pub fn try_wake_existing_daemon_with(action: WakeAction) -> bool {
    let Some((port, token)) = read_daemon_endpoint() else {
        return false;
    };
    let Ok(mut stream) = TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_millis(350),
    ) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));

    if !send_json_line(&mut stream, &ClientMsg::Auth(token)) {
        return false;
    }

    // Confirm the listener is actually our authenticated WattPeek daemon (protects against
    // stale daemon.port files whose ephemeral port was later reused by another app).
    let Ok(read_stream) = stream.try_clone() else {
        return false;
    };
    let mut reader = BufReader::new(read_stream);
    let Ok(Some(ack)) = read_capped_line_sync(&mut reader, IPC_ACK_MAX_LINE_BYTES) else {
        return false;
    };
    if !matches!(
        serde_json::from_str::<ServerMsg>(&ack),
        Ok(ServerMsg::AuthOk)
    ) {
        return false;
    }

    let msg = match action {
        WakeAction::None => return true,
        WakeAction::Show => ClientMsg::ShowHud,
        WakeAction::Toggle => ClientMsg::ToggleHud,
    };
    send_json_line(&mut stream, &msg)
}

/// Connects to a running WattPeek daemon (if any), authenticates, subscribes once,
/// and returns the initial [`SnapshotDto`]. Returns `None` if no daemon is listening.
pub fn fetch_daemon_snapshot() -> Option<SnapshotDto> {
    let (port, token) = read_daemon_endpoint()?;
    let mut stream = TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_millis(350),
    )
    .ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1000)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(1000)));

    if !send_json_line(&mut stream, &ClientMsg::Auth(token)) {
        return None;
    }

    let read_stream = stream.try_clone().ok()?;
    let mut reader = BufReader::new(read_stream);
    let ack = read_capped_line_sync(&mut reader, IPC_ACK_MAX_LINE_BYTES)
        .ok()
        .flatten()?;
    if !matches!(
        serde_json::from_str::<ServerMsg>(&ack),
        Ok(ServerMsg::AuthOk)
    ) {
        return None;
    }

    if !send_json_line(&mut stream, &ClientMsg::Subscribe) {
        return None;
    }

    for _ in 0..4 {
        let line = read_capped_line_sync(&mut reader, IPC_SNAPSHOT_MAX_LINE_BYTES)
            .ok()
            .flatten()?;
        if let Ok(ServerMsg::Snapshot(snap)) = serde_json::from_str::<ServerMsg>(&line) {
            return Some(*snap);
        }
    }
    None
}

/// Lightweight client used by the `--hud <port>` UI subprocess.
pub struct HudClient {
    writer: Mutex<TcpStream>,
    snapshot: RwLock<SnapshotDto>,
    ctx: Mutex<Option<egui::Context>>,
    restore_full_hud: AtomicBool,
    enter_mini_mode: AtomicBool,
    closing: AtomicBool,
}

impl HudClient {
    pub fn connect(port: u16) -> std::io::Result<Arc<Self>> {
        let Some((ep_port, token)) = read_daemon_endpoint() else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "Missing WattPeek IPC auth token",
            ));
        };
        if ep_port != port {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "IPC port mismatch",
            ));
        }

        let stream = TcpStream::connect(("127.0.0.1", port))?;
        let reader_stream = stream.try_clone()?;

        let client = Arc::new(Self {
            writer: Mutex::new(stream),
            snapshot: RwLock::new(SnapshotDto {
                devices: Vec::new(),
                config: AppConfig::default(),
                autostart_enabled: crate::autostart::is_enabled(),
                diagnostics: DiagnosticSnapshot::default(),
                histories: HashMap::new(),
                update: None,
                update_status: UpdateStatus::Idle,
                taskbar_repositioning: false,
            }),
            ctx: Mutex::new(None),
            restore_full_hud: AtomicBool::new(false),
            enter_mini_mode: AtomicBool::new(false),
            closing: AtomicBool::new(false),
        });

        let c_reader = client.clone();
        std::thread::spawn(move || {
            let reader = BufReader::new(reader_stream);
            for line in reader.lines().map_while(Result::ok) {
                let Ok(msg) = serde_json::from_str::<ServerMsg>(&line) else {
                    continue;
                };
                match msg {
                    ServerMsg::AuthOk => {}
                    ServerMsg::Snapshot(dto) => {
                        if let Ok(mut guard) = c_reader.snapshot.write() {
                            *guard = *dto;
                        }
                        c_reader.request_repaint();
                    }
                    ServerMsg::CloseHud => {
                        c_reader.closing.store(true, Ordering::Release);
                        if let Ok(guard) = c_reader.ctx.lock() {
                            if let Some(ctx) = guard.as_ref() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                ctx.request_repaint();
                                continue;
                            }
                        }
                        std::process::exit(0);
                    }
                    ServerMsg::FocusHud => {
                        c_reader.restore_full_hud.store(true, Ordering::SeqCst);
                        c_reader.enter_mini_mode.store(false, Ordering::SeqCst);
                        if let Ok(guard) = c_reader.ctx.lock() {
                            if let Some(ctx) = guard.as_ref() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(
                                    false,
                                ));
                                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                                ctx.request_repaint();
                            }
                        }
                    }
                    ServerMsg::EnterMiniMode => {
                        c_reader.enter_mini_mode.store(true, Ordering::SeqCst);
                        c_reader.restore_full_hud.store(false, Ordering::SeqCst);
                        c_reader.request_repaint();
                    }
                }
            }
            // Daemon shut down
            std::process::exit(0);
        });

        client.send(ClientMsg::Auth(token));
        client.send(ClientMsg::Subscribe);
        Ok(client)
    }

    pub fn bind_egui_ctx(&self, ctx: egui::Context) {
        if let Ok(mut guard) = self.ctx.lock() {
            *guard = Some(ctx);
        }
    }

    pub fn take_restore_full_hud(&self) -> bool {
        self.restore_full_hud.swap(false, Ordering::SeqCst)
    }

    pub fn take_enter_mini_mode(&self) -> bool {
        self.enter_mini_mode.swap(false, Ordering::SeqCst)
    }

    pub fn is_closing(&self) -> bool {
        self.closing.load(Ordering::Acquire)
    }

    fn request_repaint(&self) {
        if let Ok(guard) = self.ctx.lock() {
            if let Some(ctx) = guard.as_ref() {
                ctx.request_repaint();
            }
        }
    }

    pub fn snapshot(&self) -> SnapshotDto {
        self.snapshot.read().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn set_autostart(&self, enable: bool) {
        if let Ok(mut guard) = self.snapshot.write() {
            guard.autostart_enabled = enable;
        }
        self.send(ClientMsg::SetAutostart(enable));
    }

    pub fn update_config(&self, f: impl FnOnce(&mut AppConfig)) {
        let mut cfg = self.snapshot().config;
        let prev_demo = cfg.demo_mode;
        f(&mut cfg);
        cfg = cfg.sanitized();
        if let Ok(mut guard) = self.snapshot.write() {
            if prev_demo != cfg.demo_mode {
                if cfg.demo_mode {
                    guard.devices.retain(|d| d.id.starts_with("mock:"));
                    guard.histories.retain(|id, _| id.starts_with("mock:"));
                } else {
                    guard.devices.retain(|d| !d.id.starts_with("mock:"));
                    guard.histories.retain(|id, _| !id.starts_with("mock:"));
                }
            }
            if !cfg.check_updates {
                guard.update = None;
            }
            guard.config = cfg.clone();
        }
        self.request_repaint();
        self.send(ClientMsg::UpdateConfig(Box::new(cfg)));
    }

    pub fn send(&self, msg: ClientMsg) {
        if matches!(msg, ClientMsg::HideToTray | ClientMsg::QuitAll) {
            self.closing.store(true, Ordering::Release);
        }
        let Ok(line) = serde_json::to_string(&msg) else {
            return;
        };
        if let Ok(mut w) = self.writer.lock() {
            let _ = w.write_all(line.as_bytes());
            let _ = w.write_all(b"\n");
            let _ = w.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_dto_deserializes_legacy_json_without_histories_and_update() {
        let legacy_json = r#"{
            "devices": [],
            "config": {},
            "autostart_enabled": true
        }"#;

        let dto: SnapshotDto =
            serde_json::from_str(legacy_json).expect("legacy SnapshotDto should deserialize");
        assert!(dto.devices.is_empty());
        assert!(dto.autostart_enabled);
        assert!(dto.histories.is_empty());
        assert_eq!(dto.update, None);
        assert!(!dto.taskbar_repositioning);
    }

    #[test]
    fn snapshot_dto_round_trips_with_histories_and_update() {
        let mut histories = HashMap::new();
        histories.insert(
            "hid:m1".to_string(),
            vec![(1000, 90), (1600, 88), (2200, 85)],
        );
        histories.insert("hid:k1".to_string(), vec![(1000, 40)]);

        let update = UpdateInfo {
            version: "v0.3.0".to_string(),
            url: "https://github.com/BeerLover47/WattPeek/releases/tag/v0.3.0".to_string(),
            download_url: Some(
                "https://github.com/BeerLover47/WattPeek/releases/download/v0.3.0/WattPeek.zip"
                    .to_string(),
            ),
            notes: Some("• Faster polling\n• Bug fixes".to_string()),
        };

        let original = SnapshotDto {
            devices: Vec::new(),
            config: AppConfig::default(),
            autostart_enabled: true,
            diagnostics: DiagnosticSnapshot::default(),
            histories: histories.clone(),
            update: Some(update.clone()),
            update_status: UpdateStatus::Available,
            taskbar_repositioning: true,
        };

        let json = serde_json::to_string(&original).expect("SnapshotDto should serialize");
        let decoded: SnapshotDto =
            serde_json::from_str(&json).expect("SnapshotDto should deserialize");

        assert_eq!(decoded.autostart_enabled, original.autostart_enabled);
        assert_eq!(decoded.config, original.config);
        assert_eq!(decoded.histories, histories);
        assert_eq!(decoded.update, Some(update.clone()));

        // Also verify ServerMsg::Snapshot wrapper round-trip.
        let msg = ServerMsg::Snapshot(Box::new(original));
        let msg_json = serde_json::to_string(&msg).expect("ServerMsg::Snapshot should serialize");
        let decoded_msg: ServerMsg =
            serde_json::from_str(&msg_json).expect("ServerMsg::Snapshot should deserialize");
        match decoded_msg {
            ServerMsg::Snapshot(inner) => {
                assert_eq!(inner.histories, histories);
                assert_eq!(inner.update, Some(update));
            }
            other => panic!("expected ServerMsg::Snapshot, got {other:?}"),
        }
    }

    #[test]
    fn client_msg_toggle_hud_round_trips() {
        let json = serde_json::to_string(&ClientMsg::ToggleHud)
            .expect("ClientMsg::ToggleHud should serialize");
        let decoded: ClientMsg =
            serde_json::from_str(&json).expect("ClientMsg::ToggleHud should deserialize");
        assert!(matches!(decoded, ClientMsg::ToggleHud));

        let repo_json = serde_json::to_string(&ClientMsg::SetTaskbarReposition(true))
            .expect("ClientMsg::SetTaskbarReposition should serialize");
        let repo_decoded: ClientMsg = serde_json::from_str(&repo_json)
            .expect("ClientMsg::SetTaskbarReposition should deserialize");
        assert!(matches!(
            repo_decoded,
            ClientMsg::SetTaskbarReposition(true)
        ));
    }

    #[test]
    fn ipc_token_and_endpoint_parsing_validate_strictly() {
        let tok = generate_ipc_token();
        assert_eq!(tok.len(), 32);
        assert!(tok.bytes().all(|b| b.is_ascii_hexdigit()));
        assert!(constant_time_eq(tok.as_bytes(), tok.as_bytes()));
        assert!(!constant_time_eq(b"abcd", b"abce"));
        assert!(!constant_time_eq(b"abcd", b"abc"));

        assert_eq!(
            parse_daemon_endpoint(&format!("51234:{tok}\n")),
            Some((51234, tok))
        );
        assert_eq!(parse_daemon_endpoint("51234"), None);
        assert_eq!(parse_daemon_endpoint("0:0123456789abcdef"), None);
        assert_eq!(parse_daemon_endpoint("51234:short"), None);
        assert_eq!(parse_daemon_endpoint("51234:not-a-hex-token-1234"), None);
    }

    #[test]
    fn read_capped_line_sync_accepts_normal_and_rejects_oversized() {
        let mut cursor =
            std::io::BufReader::new(std::io::Cursor::new(b"hello\nworld\r\n".as_slice()));
        assert_eq!(
            super::read_capped_line_sync(&mut cursor, 32).unwrap(),
            Some("hello".to_string())
        );
        assert_eq!(
            super::read_capped_line_sync(&mut cursor, 32).unwrap(),
            Some("world".to_string())
        );
        assert_eq!(super::read_capped_line_sync(&mut cursor, 32).unwrap(), None);

        let mut big =
            std::io::BufReader::new(std::io::Cursor::new(b"0123456789abcdef\n".as_slice()));
        assert!(super::read_capped_line_sync(&mut big, 8).is_err());
    }
}
