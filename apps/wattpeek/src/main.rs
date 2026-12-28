#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod backend;
mod cli_status;
mod hotkey;
mod i18n;
mod ipc;
mod notifications;
mod overlay_widget;
mod system_theme;
mod taskbar_widget;
mod tray;
#[cfg(any(target_os = "linux", test))]
mod udev_check;
mod ui;
mod updater;
mod url_open;

use backend::DaemonBackend;
use eframe::egui;
use ipc::HudClient;

pub(crate) const HUD_WIDTH: f32 = 368.0;
pub(crate) const HUD_HEIGHT: f32 = 590.0;

fn log_file_path() -> std::path::PathBuf {
    ipc::app_data_dir().join("wattpeek.log")
}

fn is_symlink_path(path: &std::path::Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

fn append_panic_line(msg: &str) {
    let path = log_file_path();
    if let Some(parent) = path.parent() {
        if ipc::ensure_private_dir(parent).is_err() {
            return;
        }
    }
    if is_symlink_path(&path) {
        return;
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        use std::io::Write;
        let _ = writeln!(f, "{msg}");
    }
}

fn init_logging(is_hud: bool) {
    let path = log_file_path();
    let dir_ok = path
        .parent()
        .map(|p| ipc::ensure_private_dir(p).is_ok())
        .unwrap_or(true);

    let file = if dir_ok && !is_symlink_path(&path) {
        let truncate = !is_hud
            && std::fs::metadata(&path)
                .map(|m| m.len() > 512 * 1024)
                .unwrap_or(false);
        if truncate {
            let _ = std::fs::write(&path, b"");
        }

        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .ok()
    } else {
        None
    };

    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let pid = std::process::id();
        append_panic_line(&format!("PANIC [pid={pid}, hud={is_hud}]: {info}"));
        prev_hook(info);
    }));

    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        tracing_subscriber::EnvFilter::new("info,wgpu_hal=warn,wgpu_core=warn,naga=warn")
    });

    if let Some(f) = file {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_ansi(false)
            .with_writer(std::sync::Mutex::new(f))
            .try_init();
    } else {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_ansi(false)
            .try_init();
    }
}

#[cfg(target_os = "windows")]
fn configure_windows_wgpu(native_options: &mut eframe::NativeOptions) {
    use eframe::egui_wgpu::{WgpuSetup, WgpuSetupCreateNew};
    use std::sync::Arc;

    let mut setup = WgpuSetupCreateNew::default();
    setup.instance_descriptor.backends =
        wgpu::Backends::DX12 | wgpu::Backends::VULKAN | wgpu::Backends::GL;
    setup.native_adapter_selector = Some(Arc::new(|adapters, surface| {
        for a in adapters {
            let info = a.get_info();
            let compat = match surface {
                Some(s) => a.is_surface_supported(s),
                None => true,
            };
            tracing::info!(
                "wgpu adapter: name={:?}, backend={:?}, type={:?}, surface_ok={}",
                info.name,
                info.backend,
                info.device_type,
                compat
            );
        }

        let is_compat = |a: &wgpu::Adapter| match surface {
            Some(s) => a.is_surface_supported(s),
            None => true,
        };
        let is_hw = |a: &wgpu::Adapter| {
            matches!(
                a.get_info().device_type,
                wgpu::DeviceType::DiscreteGpu
                    | wgpu::DeviceType::IntegratedGpu
                    | wgpu::DeviceType::VirtualGpu
            )
        };

        let tiers = [
            (
                "hardware DX12",
                adapters.iter().find(|a| {
                    is_compat(a) && is_hw(a) && a.get_info().backend == wgpu::Backend::Dx12
                }),
            ),
            (
                "DX12",
                adapters
                    .iter()
                    .find(|a| is_compat(a) && a.get_info().backend == wgpu::Backend::Dx12),
            ),
            (
                "hardware",
                adapters.iter().find(|a| is_compat(a) && is_hw(a)),
            ),
            ("fallback", adapters.iter().find(|a| is_compat(a))),
        ];

        for (kind, found) in tiers {
            if let Some(adapter) = found {
                let info = adapter.get_info();
                tracing::info!(
                    "Selected {} wgpu adapter: {:?} ({:?})",
                    kind,
                    info.name,
                    info.backend
                );
                return Ok(adapter.clone());
            }
        }

        Err("No compatible wgpu adapter found (checked DX12/WARP, Vulkan, GL)".to_string())
    }));
    native_options.wgpu_options.wgpu_setup = WgpuSetup::CreateNew(setup);
}

#[cfg(target_os = "windows")]
fn show_windows_error_box(msg: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    let text: Vec<u16> = msg.encode_utf16().chain(std::iter::once(0)).collect();
    let caption: Vec<u16> = "WattPeek — ошибка запуска окна"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            caption.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn run_hud_process(port: u16) -> eframe::Result<()> {
    tracing::info!(
        "HUD process starting (pid={}) -> 127.0.0.1:{port}",
        std::process::id()
    );
    let client = match HudClient::connect(port) {
        Ok(c) => c,
        Err(err) => {
            tracing::error!("Failed to connect to WattPeek daemon on port {port}: {err}");
            eprintln!("Failed to connect to WattPeek daemon on port {port}: {err}");
            std::process::exit(1);
        }
    };
    tracing::info!("HUD connected to daemon IPC, initializing eframe window");

    let initial_cfg = client.snapshot().config;
    // Window sizes are stored in egui points; the builder takes logical pixels before the
    // egui zoom factor is applied, so scale them by the configured UI scale.
    let scale = initial_cfg.clamped_ui_scale();
    let [w, h] = initial_cfg
        .clamped_hud_size()
        .unwrap_or([HUD_WIDTH, HUD_HEIGHT]);
    let initial_size = [w * scale, h * scale];
    let min_size = [
        battmon_core::config::HUD_MIN_WIDTH * scale,
        battmon_core::config::HUD_MIN_HEIGHT * scale,
    ];
    let max_size = [
        battmon_core::config::HUD_MAX_WIDTH * scale,
        battmon_core::config::HUD_MAX_HEIGHT * scale,
    ];

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(initial_size)
        .with_min_inner_size(min_size)
        .with_max_inner_size(max_size)
        .with_transparent(false)
        .with_decorations(false)
        .with_resizable(true)
        .with_active(true)
        .with_app_id("wattpeek")
        .with_title("WattPeek");

    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    #[cfg_attr(not(target_os = "windows"), allow(unused_mut))]
    let mut native_options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    #[cfg(target_os = "windows")]
    configure_windows_wgpu(&mut native_options);

    let res = eframe::run_native(
        "WattPeek",
        native_options,
        Box::new(move |cc| {
            tracing::info!(
                "eframe CreationContext ready (pixels_per_point={})",
                cc.egui_ctx.pixels_per_point()
            );
            Ok(Box::new(ui::WattPeekApp::new(cc, client)))
        }),
    );
    if let Err(ref err) = res {
        tracing::error!("eframe::run_native exited with error: {err:?}");
        #[cfg(target_os = "windows")]
        show_windows_error_box(&format!(
            "Не удалось открыть окно WattPeek:\n{err:?}\n\nПодробности в логе:\n{}",
            log_file_path().display()
        ));
    } else {
        tracing::info!("eframe::run_native exited cleanly");
    }
    res
}

#[cfg(target_os = "windows")]
fn harden_dll_search_order() {
    use windows_sys::Win32::System::LibraryLoader::{
        SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32,
    };
    unsafe {
        let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
    }
}

#[cfg(target_os = "windows")]
fn enable_dpi_awareness() {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::FreeLibrary;
    use windows_sys::Win32::System::LibraryLoader::{
        GetModuleHandleW, GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
    };

    type SetProcessDpiAwarenessContextFn = unsafe extern "system" fn(*mut c_void) -> i32;
    type SetProcessDpiAwarenessFn = unsafe extern "system" fn(i32) -> i32;
    type SetProcessDpiAwareLegacyFn = unsafe extern "system" fn() -> i32;

    const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: *mut c_void = -4isize as *mut c_void;
    const PROCESS_PER_MONITOR_DPI_AWARE: i32 = 2;

    unsafe {
        let user32: Vec<u16> = "user32.dll\0".encode_utf16().collect();
        let h_user32 = GetModuleHandleW(user32.as_ptr());
        if !h_user32.is_null() {
            if let Some(proc) =
                GetProcAddress(h_user32, c"SetProcessDpiAwarenessContext".as_ptr().cast())
            {
                let func: SetProcessDpiAwarenessContextFn = std::mem::transmute(proc);
                if func(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) != 0 {
                    return;
                }
            }
        }

        let shcore: Vec<u16> = "shcore.dll\0".encode_utf16().collect();
        let h_shcore = LoadLibraryExW(
            shcore.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if !h_shcore.is_null() {
            let mut ok = false;
            if let Some(proc) = GetProcAddress(h_shcore, c"SetProcessDpiAwareness".as_ptr().cast())
            {
                let func: SetProcessDpiAwarenessFn = std::mem::transmute(proc);
                // S_OK (0) or E_ACCESSDENIED (already set)
                let hr = func(PROCESS_PER_MONITOR_DPI_AWARE);
                ok = hr == 0 || hr == -2147024891;
            }
            FreeLibrary(h_shcore);
            if ok {
                return;
            }
        }

        if !h_user32.is_null() {
            if let Some(proc) = GetProcAddress(h_user32, c"SetProcessDPIAware".as_ptr().cast()) {
                let func: SetProcessDpiAwareLegacyFn = std::mem::transmute(proc);
                let _ = func();
            }
        }
    }
}

fn main() -> eframe::Result<()> {
    #[cfg(target_os = "windows")]
    {
        harden_dll_search_order();
        enable_dpi_awareness();
    }

    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let is_hud = raw_args.first().map(String::as_str) == Some("--hud");
    init_logging(is_hud);

    let mut start_with_hud = true;
    let mut wake_action = ipc::WakeAction::Show;
    let mut run_diag_once = false;
    let mut run_test_notify = false;
    let mut status_format: Option<cli_status::StatusFormat> = None;
    let mut args = raw_args.into_iter();
    while let Some(flag) = args.next() {
        if flag == "--hud" {
            if let Some(port_str) = args.next() {
                if let Ok(port) = port_str.parse::<u16>() {
                    return run_hud_process(port);
                }
            }
            eprintln!("Usage: wattpeek --hud <port>");
            std::process::exit(2);
        } else if flag == "--tray" {
            start_with_hud = false;
            wake_action = ipc::WakeAction::None;
        } else if flag == "--toggle" {
            start_with_hud = true;
            wake_action = ipc::WakeAction::Toggle;
        } else if flag == "--diag" {
            run_diag_once = true;
        } else if flag == "--test-notify" {
            run_test_notify = true;
        } else if flag == "--status" {
            status_format = Some(cli_status::StatusFormat::Json);
        } else if flag == "--waybar" {
            status_format = Some(cli_status::StatusFormat::Waybar);
        } else if flag == "--polybar" {
            status_format = Some(cli_status::StatusFormat::Polybar);
        }
    }

    if let Some(fmt) = status_format {
        let snap = if let Some(live) = ipc::fetch_daemon_snapshot() {
            live
        } else {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("tokio runtime");
            rt.block_on(async move {
                let backend = DaemonBackend::new();
                backend.refresh_real_once().await
            })
        };
        println!("{}", cli_status::format_status(&snap, fmt));
        return Ok(());
    }

    if run_test_notify {
        let cfg = DaemonBackend::new().config_snapshot();
        let sample = battmon_core::NotificationEvent::FullCharge {
            device_id: "test:wattpeek".into(),
            device_name: "WattPeek".into(),
        };
        if let Err(err) = notifications::show_sync(&sample, cfg.language) {
            eprintln!("Notification failed: {err}");
            std::process::exit(1);
        }
        return Ok(());
    }

    if run_diag_once {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");
        rt.block_on(async move {
            let backend = DaemonBackend::new();
            let snap = backend.refresh_real_once().await;
            println!(
                "{}",
                serde_json::to_string_pretty(&snap).unwrap_or_default()
            );
        });
        return Ok(());
    }

    // Single-instance check: if daemon is already alive in tray, wake/toggle HUD unless started via --tray.
    if ipc::try_wake_existing_daemon_with(wake_action) {
        return Ok(());
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");

    rt.block_on(async move {
        let backend = DaemonBackend::new();
        tray::spawn_tray(backend.clone());
        updater::spawn_update_checker(backend.clone());
        taskbar_widget::spawn_taskbar_widget(backend.clone());
        overlay_widget::spawn_overlay_widget(backend.clone());
        hotkey::spawn_global_hotkey(backend.clone());
        backend.run_daemon_loop(start_with_hud).await;
    });

    Ok(())
}
