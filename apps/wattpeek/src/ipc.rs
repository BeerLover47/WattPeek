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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum ClientMsg {
    Subscribe,
    ShowHud,
    ToggleHud,
    UpdateConfig(AppConfig),
    SetAutostart(bool),
    RefreshNow,
    CheckUpdatesNow,
    InstallUpdate,
    HideToTray,
    QuitAll,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum ServerMsg {
    Snapshot(Box<SnapshotDto>),
    CloseHud,
    FocusHud,
    EnterMiniMode,
}

pub fn daemon_port_file() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("wattpeek")
        .join("daemon.port")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WakeAction {
    None,
    Show,
    Toggle,
}

/// If an existing WattPeek daemon is already alive, performs the requested wake action and returns `true`.
pub fn try_wake_existing_daemon_with(action: WakeAction) -> bool {
    let path = daemon_port_file();
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return false;
    };
    let Ok(port) = raw.trim().parse::<u16>() else {
        return false;
    };
    let Ok(mut stream) = TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_millis(350),
    ) else {
        return false;
    };
    let msg = match action {
        WakeAction::None => return true,
        WakeAction::Show => ClientMsg::ShowHud,
        WakeAction::Toggle => ClientMsg::ToggleHud,
    };
    let Ok(line) = serde_json::to_string(&msg) else {
        return false;
    };
    stream.write_all(line.as_bytes()).is_ok()
        && stream.write_all(b"\n").is_ok()
        && stream.flush().is_ok()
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
        self.send(ClientMsg::UpdateConfig(cfg));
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
    }
}
