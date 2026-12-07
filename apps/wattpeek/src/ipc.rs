use battmon_core::{AppConfig, DeviceBattery, DiagnosticSnapshot};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotDto {
    pub devices: Vec<DeviceBattery>,
    pub config: AppConfig,
    #[serde(default)]
    pub autostart_enabled: bool,
    #[serde(default)]
    pub diagnostics: DiagnosticSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum ClientMsg {
    Subscribe,
    ShowHud,
    UpdateConfig(AppConfig),
    SetAutostart(bool),
    RefreshNow,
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

/// If an existing WattPeek daemon is already alive, optionally asks it to open the HUD and returns `true`.
pub fn try_wake_existing_daemon(show_hud: bool) -> bool {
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
    if !show_hud {
        return true;
    }
    let Ok(line) = serde_json::to_string(&ClientMsg::ShowHud) else {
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
            }),
            ctx: Mutex::new(None),
            restore_full_hud: AtomicBool::new(false),
            enter_mini_mode: AtomicBool::new(false),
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
                                ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(false));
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

    fn request_repaint(&self) {
        if let Ok(guard) = self.ctx.lock() {
            if let Some(ctx) = guard.as_ref() {
                ctx.request_repaint();
            }
        }
    }

    pub fn snapshot(&self) -> SnapshotDto {
        self.snapshot.read().map(|g| g.clone()).unwrap_or_else(|_| SnapshotDto {
            devices: Vec::new(),
            config: AppConfig::default(),
            autostart_enabled: false,
            diagnostics: DiagnosticSnapshot::default(),
        })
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
                } else {
                    guard.devices.retain(|d| !d.id.starts_with("mock:"));
                }
            }
            guard.config = cfg.clone();
        }
        self.request_repaint();
        self.send(ClientMsg::UpdateConfig(cfg));
    }

    pub fn send(&self, msg: ClientMsg) {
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
