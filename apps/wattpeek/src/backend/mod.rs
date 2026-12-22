mod ipc_server;

use crate::ipc::{
    daemon_port_file, generate_ipc_token, write_daemon_endpoint, ServerMsg, SnapshotDto,
    UpdateInfo, UpdateStatus,
};
use battmon_core::{
    AppConfig, BatteryProvider, ChargingState, DeviceAggregator, DeviceBattery, DiagnosticSnapshot,
    MockProvider, ProbeEntry, ProviderStatus,
};
use battmon_providers_hid::HidBatteryProvider;
use battmon_providers_linux::{BluezProvider, SysfsPowerProvider, UPowerProvider};
use battmon_providers_windows::{
    WindowsBleGattProvider, WindowsPnpProvider, WindowsXInputProvider,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tokio::net::TcpListener;
use tokio::sync::{broadcast, Notify};
use tracing::{debug, info, warn};

const HISTORY_SAVE_THROTTLE_SECS: u64 = 60;
const MAX_HISTORY_FILE_BYTES: u64 = 4 * 1024 * 1024;

pub struct DaemonBackend {
    config_path: PathBuf,
    history_path: PathBuf,
    last_history_save: Mutex<Option<Instant>>,
    history_dirty: AtomicBool,
    config: RwLock<AppConfig>,
    aggregator: Mutex<DeviceAggregator>,
    devices: RwLock<Vec<DeviceBattery>>,
    diagnostics: RwLock<DiagnosticSnapshot>,
    histories: RwLock<HashMap<String, Vec<(u64, u8)>>>,
    update: RwLock<Option<UpdateInfo>>,
    update_status: RwLock<UpdateStatus>,
    manual_update_check: AtomicBool,
    #[cfg_attr(not(any(target_os = "windows", target_os = "linux")), allow(dead_code))]
    installing_update: AtomicBool,
    taskbar_repositioning: AtomicBool,
    mini_repositioning: AtomicBool,
    #[cfg(target_os = "windows")]
    tray_icon_rect: Mutex<Option<[i32; 4]>>,
    hud_child: Mutex<Option<Child>>,
    ipc_port: Mutex<u16>,
    ipc_token: String,
    wake_poll: Notify,
    tray_wake: Notify,
    update_wake: Notify,
    server_tx: broadcast::Sender<ServerMsg>,
    mock: MockProvider,
    hid: HidBatteryProvider,
    upower: UPowerProvider,
    sysfs: SysfsPowerProvider,
    bluez: BluezProvider,
    win_pnp: WindowsPnpProvider,
    win_ble: WindowsBleGattProvider,
    win_xinput: WindowsXInputProvider,
    first_poll_logged: AtomicBool,
}

impl DaemonBackend {
    pub fn new() -> Arc<Self> {
        let data_dir = crate::ipc::app_data_dir();
        let config_path = data_dir.join("config.json");
        let history_path = data_dir.join("history.json");
        if let Some(base_cfg) = dirs::config_dir() {
            let bazelevs_path = base_cfg.join("bazelevs").join("config.json");
            if bazelevs_path.exists() {
                if let Some(parent) = config_path.parent() {
                    let _ = crate::ipc::ensure_private_dir(parent);
                }
                let _ = std::fs::copy(&bazelevs_path, &config_path);
                let _ = std::fs::remove_file(&bazelevs_path);
            }
        }
        let config = AppConfig::load_or_default(&config_path);
        let mut aggregator = DeviceAggregator::new();
        let now_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let history_size_ok = std::fs::metadata(&history_path)
            .map(|m| m.len() <= MAX_HISTORY_FILE_BYTES)
            .unwrap_or(false);
        if history_size_ok {
            if let Ok(raw) = std::fs::read_to_string(&history_path) {
                match serde_json::from_str::<HashMap<String, Vec<(u64, u8)>>>(&raw) {
                    Ok(data) => {
                        aggregator.import_history(data, now_epoch);
                    }
                    Err(err) => {
                        warn!(
                            "Ignoring corrupt history file {}: {err}",
                            history_path.display()
                        );
                    }
                }
            }
        } else if history_path.exists() {
            warn!("Ignoring oversized history file {}", history_path.display());
        }
        let initial_histories = aggregator.history_snapshot();
        let (server_tx, _) = broadcast::channel(32);

        Arc::new(Self {
            config_path,
            history_path,
            last_history_save: Mutex::new(None),
            history_dirty: AtomicBool::new(false),
            config: RwLock::new(config),
            aggregator: Mutex::new(aggregator),
            devices: RwLock::new(Vec::new()),
            diagnostics: RwLock::new(DiagnosticSnapshot::default()),
            histories: RwLock::new(initial_histories),
            update: RwLock::new(None),
            update_status: RwLock::new(UpdateStatus::Idle),
            manual_update_check: AtomicBool::new(false),
            installing_update: AtomicBool::new(false),
            taskbar_repositioning: AtomicBool::new(false),
            mini_repositioning: AtomicBool::new(false),
            #[cfg(target_os = "windows")]
            tray_icon_rect: Mutex::new(None),
            hud_child: Mutex::new(None),
            ipc_port: Mutex::new(0),
            ipc_token: generate_ipc_token(),
            wake_poll: Notify::new(),
            tray_wake: Notify::new(),
            update_wake: Notify::new(),
            server_tx,
            mock: MockProvider::new(),
            hid: HidBatteryProvider::new(),
            upower: UPowerProvider::new(),
            sysfs: SysfsPowerProvider::new(),
            bluez: BluezProvider::new(),
            win_pnp: WindowsPnpProvider::new(),
            win_ble: WindowsBleGattProvider::new(),
            win_xinput: WindowsXInputProvider::new(),
            first_poll_logged: AtomicBool::new(false),
        })
    }

    pub fn snapshot(&self) -> SnapshotDto {
        SnapshotDto {
            devices: self.devices.read().map(|g| g.clone()).unwrap_or_default(),
            config: self.config_snapshot(),
            autostart_enabled: crate::autostart::is_enabled(),
            diagnostics: self
                .diagnostics
                .read()
                .map(|g| g.clone())
                .unwrap_or_default(),
            histories: self.histories.read().map(|g| g.clone()).unwrap_or_default(),
            update: self.update.read().map(|g| g.clone()).unwrap_or_default(),
            update_status: self
                .update_status
                .read()
                .map(|g| g.clone())
                .unwrap_or_default(),
            taskbar_repositioning: self.is_taskbar_repositioning(),
            mini_repositioning: self.is_mini_repositioning(),
        }
    }

    pub fn is_taskbar_repositioning(&self) -> bool {
        if !self.taskbar_repositioning.load(Ordering::Relaxed) {
            return false;
        }
        let cfg = self.config_snapshot();
        let valid = cfg.taskbar_widget
            && cfg.taskbar_position == battmon_core::TaskbarPosition::Custom
            && self.is_hud_open();
        if !valid {
            self.taskbar_repositioning.store(false, Ordering::Relaxed);
        }
        valid
    }

    pub fn set_taskbar_repositioning(&self, active: bool) {
        let next = if active {
            let cfg = self.config_snapshot();
            cfg.taskbar_widget
                && cfg.taskbar_position == battmon_core::TaskbarPosition::Custom
                && self.is_hud_open()
        } else {
            false
        };
        let prev = self.taskbar_repositioning.swap(next, Ordering::Relaxed);
        if prev != next {
            self.tray_wake.notify_waiters();
            let _ = self
                .server_tx
                .send(ServerMsg::Snapshot(Box::new(self.snapshot())));
        }
    }

    pub fn is_mini_repositioning(&self) -> bool {
        if !self.mini_repositioning.load(Ordering::Relaxed) {
            return false;
        }
        let cfg = self.config_snapshot();
        let valid = cfg.mini_mode && self.is_hud_open();
        if !valid {
            self.mini_repositioning.store(false, Ordering::Relaxed);
        }
        valid
    }

    pub fn set_mini_repositioning(&self, active: bool) {
        let next = if active {
            let cfg = self.config_snapshot();
            cfg.mini_mode && self.is_hud_open()
        } else {
            false
        };
        let prev = self.mini_repositioning.swap(next, Ordering::Relaxed);
        if prev != next {
            self.tray_wake.notify_waiters();
            let _ = self
                .server_tx
                .send(ServerMsg::Snapshot(Box::new(self.snapshot())));
        }
    }

    #[cfg(target_os = "windows")]
    pub fn set_tray_icon_rect(&self, rect: Option<[i32; 4]>) {
        let changed = if let Ok(mut guard) = self.tray_icon_rect.lock() {
            if *guard != rect {
                *guard = rect;
                true
            } else {
                false
            }
        } else {
            false
        };
        if changed {
            self.tray_wake.notify_waiters();
        }
    }

    #[cfg(target_os = "windows")]
    pub fn tray_icon_rect(&self) -> Option<[i32; 4]> {
        self.tray_icon_rect.lock().ok().and_then(|g| *g)
    }

    #[cfg(target_os = "windows")]
    pub fn wake_tray(&self) {
        self.tray_wake.notify_waiters();
    }

    pub fn set_update_state(&self, info: Option<UpdateInfo>, status: UpdateStatus) {
        if let Ok(mut guard) = self.update.write() {
            *guard = info;
        }
        if let Ok(mut guard) = self.update_status.write() {
            *guard = status;
        }
        let _ = self
            .server_tx
            .send(ServerMsg::Snapshot(Box::new(self.snapshot())));
    }

    pub fn set_update_status(&self, status: UpdateStatus) {
        if let Ok(mut guard) = self.update_status.write() {
            *guard = status;
        }
        let _ = self
            .server_tx
            .send(ServerMsg::Snapshot(Box::new(self.snapshot())));
    }

    pub fn trigger_manual_update_check(&self) {
        self.manual_update_check.store(true, Ordering::Relaxed);
        self.update_wake.notify_one();
    }

    pub fn take_manual_update_check(&self) -> bool {
        self.manual_update_check.swap(false, Ordering::Relaxed)
    }

    #[cfg(any(target_os = "windows", target_os = "linux"))]
    pub fn try_begin_update_install(&self) -> bool {
        !self.installing_update.swap(true, Ordering::SeqCst)
    }

    #[cfg(any(target_os = "windows", target_os = "linux"))]
    pub fn finish_update_install(&self) {
        self.installing_update.store(false, Ordering::SeqCst);
    }

    pub fn config_snapshot(&self) -> AppConfig {
        self.config.read().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn set_config(&self, cfg: AppConfig) {
        let clean = cfg.sanitized();
        let (demo_changed, hotkey_changed, check_updates_changed, lang_changed, needs_poll) = self
            .config
            .read()
            .map(|g| {
                let demo = g.demo_mode != clean.demo_mode;
                let poll = demo
                    || g.show_sleeping != clean.show_sleeping
                    || g.show_device_names != clean.show_device_names
                    || g.fast_polling != clean.fast_polling
                    || g.poll_interval_secs != clean.poll_interval_secs
                    || g.low_threshold != clean.low_threshold
                    || g.critical_threshold != clean.critical_threshold
                    || g.notifications_enabled != clean.notifications_enabled
                    || g.notify_full_charge != clean.notify_full_charge
                    || g.hidden_devices != clean.hidden_devices
                    || g.device_aliases != clean.device_aliases
                    || g.device_categories != clean.device_categories
                    || g.hidden_in_widgets != clean.hidden_in_widgets;
                (
                    demo,
                    g.hotkey != clean.hotkey || g.hotkey_enabled != clean.hotkey_enabled,
                    g.check_updates != clean.check_updates,
                    g.language != clean.language,
                    poll,
                )
            })
            .unwrap_or((false, false, false, false, true));
        if let Ok(mut guard) = self.config.write() {
            *guard = clean.clone();
        }
        if !clean.taskbar_widget || clean.taskbar_position != battmon_core::TaskbarPosition::Custom
        {
            self.taskbar_repositioning.store(false, Ordering::Relaxed);
        }
        if !clean.mini_mode || clean.mini_position != battmon_core::OverlayPosition::Custom {
            self.mini_repositioning.store(false, Ordering::Relaxed);
        }
        if check_updates_changed {
            if clean.check_updates {
                self.update_wake.notify_one();
            } else {
                self.set_update_state(None, UpdateStatus::Idle);
            }
        } else if lang_changed
            && clean.check_updates
            && self.update.read().map(|g| g.is_some()).unwrap_or(false)
        {
            self.update_wake.notify_one();
        }
        if hotkey_changed {
            crate::hotkey::reload();
        }
        if demo_changed {
            if let Ok(mut devs) = self.devices.write() {
                if clean.demo_mode {
                    devs.retain(|d| d.id.starts_with("mock:"));
                } else {
                    devs.retain(|d| !d.id.starts_with("mock:"));
                }
            }
            if let Ok(mut hist) = self.histories.write() {
                hist.clear();
            }
            let _ = self
                .server_tx
                .send(ServerMsg::Snapshot(Box::new(self.snapshot())));
        }
        if let Err(err) = clean.save_to_file(&self.config_path) {
            warn!("Failed to persist config: {err}");
        }
        self.tray_wake.notify_waiters();
        if needs_poll {
            self.trigger_refresh();
        } else {
            let _ = self
                .server_tx
                .send(ServerMsg::Snapshot(Box::new(self.snapshot())));
        }
    }

    #[cfg(target_os = "windows")]
    pub fn update_config(&self, f: impl FnOnce(&mut AppConfig)) {
        let mut cfg = self.config_snapshot();
        f(&mut cfg);
        self.set_config(cfg);
    }

    pub fn trigger_refresh(&self) {
        self.wake_poll.notify_one();
    }

    pub async fn wait_tray_wake(&self) {
        self.tray_wake.notified().await;
    }

    pub async fn wait_update_wake(&self) {
        self.update_wake.notified().await;
    }

    pub fn is_hud_open(&self) -> bool {
        let Ok(mut guard) = self.hud_child.lock() else {
            return false;
        };
        if let Some(child) = guard.as_mut() {
            match child.try_wait() {
                Ok(None) => return true,
                _ => *guard = None,
            }
        }
        false
    }

    fn ensure_hud_or_send(&self, msg_if_open: ServerMsg) {
        let port = *self.ipc_port.lock().unwrap();
        let mut spawned = false;
        let already_open = {
            let Ok(mut guard) = self.hud_child.lock() else {
                return;
            };
            let alive = if let Some(child) = guard.as_mut() {
                match child.try_wait() {
                    Ok(None) => true,
                    _ => {
                        *guard = None;
                        false
                    }
                }
            } else {
                false
            };

            if alive {
                true
            } else {
                if port != 0 {
                    match std::env::current_exe() {
                        Ok(exe) => {
                            info!("Spawning HUD: {} --hud {port}", exe.display());
                            match Command::new(&exe)
                                .arg("--hud")
                                .arg(port.to_string())
                                .spawn()
                            {
                                Ok(child) => {
                                    info!("Spawned HUD process pid={}", child.id());
                                    *guard = Some(child);
                                    spawned = true;
                                }
                                Err(err) => {
                                    warn!("Failed to launch HUD window: {err}");
                                }
                            }
                        }
                        Err(err) => {
                            warn!("Cannot resolve current_exe() to spawn HUD: {err}");
                        }
                    }
                }
                false
            }
        };

        if already_open {
            let _ = self.server_tx.send(msg_if_open);
            self.tray_wake.notify_waiters();
        } else if spawned {
            self.tray_wake.notify_waiters();
        }
    }

    pub fn show_hud(&self) {
        self.ensure_hud_or_send(ServerMsg::FocusHud);
    }

    pub fn hide_hud(&self) {
        self.taskbar_repositioning.store(false, Ordering::Relaxed);
        self.mini_repositioning.store(false, Ordering::Relaxed);
        let _ = self.server_tx.send(ServerMsg::CloseHud);
        if let Ok(mut guard) = self.hud_child.lock() {
            if let Some(mut child) = guard.take() {
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(250));
                    if let Ok(None) = child.try_wait() {
                        let _ = child.kill();
                    }
                    let _ = child.wait();
                });
            }
        }
        self.tray_wake.notify_waiters();
    }

    pub fn toggle_hud(&self) {
        if self.is_hud_open() {
            self.hide_hud();
        } else {
            self.show_hud();
        }
    }

    #[cfg(target_os = "windows")]
    pub fn toggle_overlay(&self) {
        self.update_config(|c| {
            c.mini_mode = !c.mini_mode;
        });
    }

    fn save_history_if_needed(&self, force: bool) {
        if !self.history_dirty.load(Ordering::Relaxed) {
            return;
        }
        if !force {
            let Ok(last) = self.last_history_save.lock() else {
                return;
            };
            if let Some(prev) = *last {
                if prev.elapsed().as_secs() < HISTORY_SAVE_THROTTLE_SECS {
                    return;
                }
            }
        }
        let exported = {
            let Ok(agg) = self.aggregator.lock() else {
                return;
            };
            agg.export_history()
        };
        if let Some(parent) = self.history_path.parent() {
            if let Err(err) = std::fs::create_dir_all(parent) {
                warn!("Failed to create history dir: {err}");
                return;
            }
        }
        let json = match serde_json::to_string(&exported) {
            Ok(s) => s,
            Err(err) => {
                warn!("Failed to serialize battery history: {err}");
                return;
            }
        };
        let tmp_path = self.history_path.with_extension("json.tmp");
        let write_ok = match std::fs::write(&tmp_path, &json) {
            Ok(()) => match std::fs::rename(&tmp_path, &self.history_path) {
                Ok(()) => true,
                Err(_) => {
                    let _ = std::fs::remove_file(&tmp_path);
                    std::fs::write(&self.history_path, &json).is_ok()
                }
            },
            Err(err) => {
                warn!("Failed to write temp history file: {err}");
                false
            }
        };
        if write_ok {
            self.history_dirty.store(false, Ordering::Relaxed);
            if let Ok(mut last) = self.last_history_save.lock() {
                *last = Some(Instant::now());
            }
        } else {
            warn!(
                "Failed to persist battery history to {}",
                self.history_path.display()
            );
        }
    }

    pub fn quit_all(&self) {
        self.save_history_if_needed(true);
        let _ = self.server_tx.send(ServerMsg::CloseHud);
        if let Ok(mut guard) = self.hud_child.lock() {
            if let Some(mut child) = guard.take() {
                for _ in 0..10 {
                    if !matches!(child.try_wait(), Ok(None)) {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(30));
                }
                if let Ok(None) = child.try_wait() {
                    let _ = child.kill();
                }
                let _ = child.wait();
            }
        }
        let _ = std::fs::remove_file(daemon_port_file());
        std::process::exit(0);
    }

    async fn collect_provider(
        provider: &dyn BatteryProvider,
        log_lifecycle: bool,
    ) -> (Vec<DeviceBattery>, Vec<ProbeEntry>, ProviderStatus) {
        let name = provider.name();
        if log_lifecycle {
            info!("First poll: starting provider {name}");
        }
        let res = match tokio::time::timeout(
            std::time::Duration::from_secs(6),
            provider.poll_with_diagnostics(),
        )
        .await
        {
            Ok(Ok(outcome)) => {
                let status = ProviderStatus {
                    name: name.into(),
                    ok: true,
                    device_count: outcome.devices.len(),
                    error: None,
                };
                (outcome.devices, outcome.probes, status)
            }
            Ok(Err(err)) => {
                debug!("Provider {name} skipped: {err}");
                let status = ProviderStatus {
                    name: name.into(),
                    ok: false,
                    device_count: 0,
                    error: Some(err.to_string()),
                };
                (Vec::new(), Vec::new(), status)
            }
            Err(_) => {
                warn!("Provider {name} timed out after 6s");
                let status = ProviderStatus {
                    name: name.into(),
                    ok: false,
                    device_count: 0,
                    error: Some("Timed out after 6s".into()),
                };
                (Vec::new(), Vec::new(), status)
            }
        };
        if log_lifecycle {
            info!(
                "First poll: finished provider {name} (ok={}, devices={})",
                res.2.ok, res.2.device_count
            );
        }
        res
    }

    pub async fn refresh_once(&self) -> SnapshotDto {
        self.refresh_once_with_mode(false).await
    }

    pub async fn refresh_real_once(&self) -> SnapshotDto {
        self.refresh_once_with_mode(true).await
    }

    async fn refresh_once_with_mode(&self, force_real: bool) -> SnapshotDto {
        let cfg = self.config_snapshot();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let mut diag = DiagnosticSnapshot {
            providers: Vec::new(),
            probes: Vec::new(),
            updated_at_epoch: now,
        };

        let log_first = !self.first_poll_logged.swap(true, Ordering::Relaxed);
        if log_first {
            info!("First poll: starting provider collection");
        }

        let raw = if cfg.demo_mode && !force_real {
            let (devs, probes, status) = Self::collect_provider(&self.mock, log_first).await;
            diag.providers.push(status);
            diag.probes.extend(probes);
            devs
        } else {
            let (hid_res, upower_res, sysfs_res, bluez_res, pnp_res, ble_res, xinput_res) = tokio::join!(
                Self::collect_provider(&self.hid, log_first),
                Self::collect_provider(&self.upower, log_first),
                Self::collect_provider(&self.sysfs, log_first),
                Self::collect_provider(&self.bluez, log_first),
                Self::collect_provider(&self.win_pnp, log_first),
                Self::collect_provider(&self.win_ble, log_first),
                Self::collect_provider(&self.win_xinput, log_first),
            );
            let mut combined = Vec::new();
            let mut add_res =
                |(devs, probes, status): (Vec<DeviceBattery>, Vec<ProbeEntry>, ProviderStatus),
                 include_status: bool| {
                    combined.extend(devs);
                    if include_status {
                        diag.probes.extend(probes);
                        diag.providers.push(status);
                    }
                };
            add_res(hid_res, true);
            add_res(upower_res, cfg!(target_os = "linux"));
            add_res(sysfs_res, cfg!(target_os = "linux"));
            add_res(bluez_res, cfg!(target_os = "linux"));
            add_res(pnp_res, cfg!(target_os = "windows"));
            add_res(ble_res, cfg!(target_os = "windows"));
            add_res(xinput_res, cfg!(target_os = "windows"));
            combined
        };

        if log_first {
            info!(
                "First poll: finished provider collection (raw_devices={})",
                raw.len()
            );
        }

        // Discard stale poll results if demo_mode was toggled while providers were running.
        if !force_real && self.config_snapshot().demo_mode != cfg.demo_mode {
            return self.snapshot();
        }

        let ((devices, alerts), agg_histories, agg_dirty) = {
            let mut agg = self.aggregator.lock().unwrap();
            let res = agg.ingest_at(raw, &cfg, now);
            let hist = agg.history_snapshot();
            let dirty = agg.take_history_dirty();
            (res, hist, dirty)
        };
        if agg_dirty {
            self.history_dirty.store(true, Ordering::Relaxed);
        }
        if force_real || !cfg.demo_mode {
            self.save_history_if_needed(false);
        }

        let histories = if !force_real && cfg.demo_mode {
            let mut demo_map = HashMap::new();
            for dev in &devices {
                if dev.id.starts_with("mock:") && dev.charging != ChargingState::Charging {
                    if let Some(pct) = dev.percent {
                        demo_map.insert(dev.id.clone(), battmon_core::mock::demo_history(pct, now));
                    }
                }
            }
            demo_map
        } else {
            agg_histories
        };

        if let Ok(mut guard) = self.devices.write() {
            *guard = devices.clone();
        }
        if let Ok(mut guard) = self.diagnostics.write() {
            *guard = diag.clone();
        }
        if let Ok(mut guard) = self.histories.write() {
            *guard = histories.clone();
        }

        for alert in alerts {
            crate::notifications::dispatch(alert, cfg.language);
        }

        let dto = SnapshotDto {
            devices,
            config: cfg,
            autostart_enabled: crate::autostart::is_enabled(),
            diagnostics: diag,
            histories,
            update: self.update.read().map(|g| g.clone()).unwrap_or_default(),
            update_status: self
                .update_status
                .read()
                .map(|g| g.clone())
                .unwrap_or_default(),
            taskbar_repositioning: self.is_taskbar_repositioning(),
            mini_repositioning: self.is_mini_repositioning(),
        };
        let _ = self
            .server_tx
            .send(ServerMsg::Snapshot(Box::new(dto.clone())));
        self.tray_wake.notify_waiters();
        dto
    }

    pub async fn run_daemon_loop(self: Arc<Self>, open_hud_on_start: bool) {
        crate::notifications::init();
        crate::updater::sync_installed_display_version();
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind loopback IPC");
        let port = listener.local_addr().unwrap().port();
        *self.ipc_port.lock().unwrap() = port;

        if let Err(err) = write_daemon_endpoint(port, &self.ipc_token) {
            warn!("Failed to write IPC endpoint file: {err}");
        }
        info!("WattPeek daemon listening on 127.0.0.1:{port}");

        // Initial poll + optionally open HUD immediately on startup.
        self.refresh_once().await;
        if open_hud_on_start {
            self.show_hud();
        }

        // Background device polling task.
        let poll_self = self.clone();
        tokio::spawn(async move {
            loop {
                let secs = poll_self.config_snapshot().effective_poll_secs();
                tokio::select! {
                    _ = tokio::time::sleep(std::time::Duration::from_secs(secs)) => {}
                    _ = poll_self.wake_poll.notified() => {}
                }
                poll_self.refresh_once().await;
            }
        });

        // Reap exited HUD child processes so tray menu immediately switches to "Показать окно".
        let watch_self = self.clone();
        tokio::spawn(async move {
            let mut prev_open = open_hud_on_start;
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(350)).await;
                let now_open = watch_self.is_hud_open();
                if now_open != prev_open {
                    prev_open = now_open;
                    if !now_open {
                        watch_self.set_taskbar_repositioning(false);
                        watch_self.set_mini_repositioning(false);
                    }
                    watch_self.tray_wake.notify_waiters();
                }
            }
        });

        self.serve_ipc_loop(listener).await;
    }
}
