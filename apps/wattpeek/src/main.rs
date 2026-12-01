#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod backend;
mod ipc;
mod tray;
mod ui;

use backend::DaemonBackend;
use eframe::egui;
use ipc::HudClient;

pub(crate) const HUD_WIDTH: f32 = 360.0;
pub(crate) const HUD_HEIGHT: f32 = 480.0;

#[cfg(target_os = "windows")]
pub(crate) fn compute_hud_anchor_pos(pixels_per_point: f32) -> Option<[f32; 2]> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETWORKAREA};

    let scale = if pixels_per_point.is_finite() && pixels_per_point > 0.25 {
        pixels_per_point
    } else {
        1.0
    };
    let mut work: RECT = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0)
    };
    if ok == 0 {
        return None;
    }
    let right = work.right as f32 / scale;
    let bottom = work.bottom as f32 / scale;
    let x = (right - HUD_WIDTH - 12.0).max(8.0);
    let y = (bottom - HUD_HEIGHT - 12.0).max(8.0);
    Some([x, y])
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn compute_hud_anchor_pos(_pixels_per_point: f32) -> Option<[f32; 2]> {
    None
}

fn run_hud_process(port: u16) -> eframe::Result<()> {
    let client = match HudClient::connect(port) {
        Ok(c) => c,
        Err(err) => {
            eprintln!("Failed to connect to WattPeek daemon on port {port}: {err}");
            std::process::exit(1);
        }
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([HUD_WIDTH, HUD_HEIGHT])
        .with_transparent(false)
        .with_decorations(false)
        .with_resizable(false)
        .with_app_id("wattpeek")
        .with_title("WattPeek");

    if let Some([x, y]) = compute_hud_anchor_pos(1.0) {
        viewport = viewport.with_position([x, y]);
    }

    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "WattPeek",
        native_options,
        Box::new(move |cc| Ok(Box::new(ui::WattPeekApp::new(cc, client)))),
    )
}

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let mut start_with_hud = true;
    let mut run_diag_once = false;
    let mut args = std::env::args().skip(1);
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
        } else if flag == "--diag" {
            run_diag_once = true;
        }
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

    // Single-instance check: if daemon is already alive in tray, wake HUD unless started via --tray.
    if ipc::try_wake_existing_daemon(start_with_hud) {
        return Ok(());
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");

    rt.block_on(async move {
        let backend = DaemonBackend::new();
        tray::spawn_tray(backend.clone());
        backend.run_daemon_loop(start_with_hud).await;
    });

    Ok(())
}
