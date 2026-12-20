use super::icons::{render_app_logo_charging_rgba, render_app_logo_low_rgba, render_app_logo_rgba};
use super::{format_tray_device_label, format_win_tooltip};
use crate::backend::DaemonBackend;
use crate::i18n;
use battmon_core::{ChargingState, DeviceBattery, UiLanguage, UiTheme};
use std::sync::Arc;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
use windows_sys::Win32::Foundation::FreeLibrary;
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, PostMessageW, TranslateMessage, MSG, WM_APP,
};

const WM_TRAY_REFRESH: u32 = WM_APP + 1;

fn is_light_theme(theme: UiTheme) -> bool {
    matches!(
        crate::system_theme::resolve_theme(theme),
        UiTheme::Light | UiTheme::MintLight
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TrayLogoState {
    Normal,
    Charging,
    LowBattery,
}

pub(super) fn resolve_tray_logo_state(
    devices: &[DeviceBattery],
    low_threshold: u8,
) -> TrayLogoState {
    let has_low = devices.iter().any(|d| {
        !d.hidden
            && !d.sleeping
            && d.charging != ChargingState::Charging
            && d.percent.is_some_and(|p| p <= low_threshold)
    });
    if has_low {
        return TrayLogoState::LowBattery;
    }
    let has_charging = devices
        .iter()
        .any(|d| !d.hidden && !d.sleeping && d.charging == ChargingState::Charging);
    if has_charging {
        TrayLogoState::Charging
    } else {
        TrayLogoState::Normal
    }
}

fn render_logo_for_state(state: TrayLogoState, light_taskbar: bool) -> (Vec<u8>, u32, u32) {
    match state {
        TrayLogoState::Normal => render_app_logo_rgba(light_taskbar),
        TrayLogoState::Charging => render_app_logo_charging_rgba(light_taskbar),
        TrayLogoState::LowBattery => render_app_logo_low_rgba(light_taskbar),
    }
}

/// Syncs the native Win32 tray context menu (`TrackPopupMenu`) with WattPeek's dark/light theme
/// via undocumented `uxtheme.dll` ordinals 135 (`SetPreferredAppMode`) and 136 (`FlushMenuThemes`).
fn apply_win32_menu_theme(is_light: bool) {
    type SetPreferredAppModeFn = unsafe extern "system" fn(i32) -> i32;
    type FlushMenuThemesFn = unsafe extern "system" fn();

    // PreferredAppMode: 2 = ForceDark, 3 = ForceLight
    let mode: i32 = if is_light { 3 } else { 2 };
    let dll_name: Vec<u16> = "uxtheme.dll\0".encode_utf16().collect();
    unsafe {
        let hmod = LoadLibraryExW(
            dll_name.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if hmod.is_null() {
            return;
        }
        if let Some(proc) = GetProcAddress(hmod, 135usize as *const u8) {
            let set_mode: SetPreferredAppModeFn = std::mem::transmute(proc);
            let _ = set_mode(mode);
        }
        if let Some(proc) = GetProcAddress(hmod, 136usize as *const u8) {
            let flush: FlushMenuThemesFn = std::mem::transmute(proc);
            flush();
        }
        FreeLibrary(hmod);
    }
}

fn build_windows_menu(
    devices: &[DeviceBattery],
    hud_open: bool,
    mini_mode: bool,
    lang: UiLanguage,
) -> (Menu, Vec<String>) {
    let menu = Menu::new();
    let mut sig = Vec::new();
    let visible_devs: Vec<&DeviceBattery> = devices
        .iter()
        .filter(|d| !d.hidden && !d.sleeping)
        .collect();

    if visible_devs.is_empty() {
        let empty_label = i18n::tray_no_devices_found(lang);
        let empty_item = MenuItem::new(empty_label, false, None);
        let _ = menu.append(&empty_item);
        sig.push(empty_label.to_string());
    } else {
        for dev in visible_devs {
            let label = format_tray_device_label(dev, lang);
            sig.push(label.clone());
            let item = MenuItem::with_id("show_hud", label, true, None);
            let _ = menu.append(&item);
        }
    }

    let main_hud_open = hud_open && !mini_mode;
    let overlay_open = hud_open && mini_mode;

    let sep1 = PredefinedMenuItem::separator();
    let toggle_label = if main_hud_open {
        i18n::tray_hide_to_tray(lang)
    } else {
        i18n::tray_show_window(lang)
    };
    let overlay_label = if overlay_open {
        i18n::tray_hide_overlay(lang)
    } else {
        i18n::tray_show_overlay(lang)
    };
    let refresh_label = i18n::tray_refresh_now(lang);
    let exit_label = i18n::tray_exit(lang);
    sig.push(toggle_label.to_string());
    sig.push(overlay_label.to_string());
    sig.push(refresh_label.to_string());
    sig.push(exit_label.to_string());

    let show = MenuItem::with_id("toggle", toggle_label, true, None);
    let overlay = MenuItem::with_id("toggle_overlay", overlay_label, true, None);
    let refresh = MenuItem::with_id("refresh", refresh_label, true, None);
    let sep2 = PredefinedMenuItem::separator();
    let quit = MenuItem::with_id("quit", exit_label, true, None);
    let _ = menu.append_items(&[&sep1, &show, &overlay, &refresh, &sep2, &quit]);

    (menu, sig)
}

fn read_tray_icon_rect(tray: &TrayIcon) -> Option<[i32; 4]> {
    let r = tray.rect()?;
    let x = r.position.x;
    let y = r.position.y;
    if !x.is_finite()
        || !y.is_finite()
        || r.size.width == 0
        || r.size.height == 0
        || r.size.width > 512
        || r.size.height > 512
    {
        return None;
    }
    let left = x.round().clamp(-32_768.0, 32_768.0) as i32;
    let top = y.round().clamp(-32_768.0, 32_768.0) as i32;
    let right = left.saturating_add(r.size.width as i32);
    let bottom = top.saturating_add(r.size.height as i32);
    Some([left, top, right, bottom])
}

fn refresh_windows_tray(
    tray: &TrayIcon,
    backend: &DaemonBackend,
    last_tooltip: &mut String,
    last_menu_sig: &mut Vec<String>,
    last_light_theme: &mut bool,
    last_taskbar_light: &mut bool,
    last_logo_state: &mut TrayLogoState,
) {
    backend.set_tray_icon_rect(read_tray_icon_rect(tray));
    let snap = backend.snapshot();
    let lang = snap.config.language;
    let light = is_light_theme(snap.config.theme);
    if *last_light_theme != light {
        apply_win32_menu_theme(light);
        *last_light_theme = light;
    }

    let taskbar_light = crate::system_theme::is_taskbar_light();
    let logo_state = resolve_tray_logo_state(&snap.devices, snap.config.low_threshold);
    if *last_logo_state != logo_state || *last_taskbar_light != taskbar_light {
        let (rgba, w, h) = render_logo_for_state(logo_state, taskbar_light);
        if let Ok(icon) = Icon::from_rgba(rgba, w, h) {
            let _ = tray.set_icon(Some(icon));
        }
        *last_logo_state = logo_state;
        *last_taskbar_light = taskbar_light;
    }

    let tooltip = format_win_tooltip(&snap.devices, lang);
    if *last_tooltip != tooltip {
        let _ = tray.set_tooltip(Some(&tooltip));
        *last_tooltip = tooltip;
    }

    let (menu, menu_sig) = build_windows_menu(
        &snap.devices,
        backend.is_hud_open(),
        snap.config.mini_mode,
        lang,
    );
    if *last_menu_sig != menu_sig {
        tray.set_menu(Some(Box::new(menu)));
        *last_menu_sig = menu_sig;
    }
}

pub fn spawn_tray(backend: Arc<DaemonBackend>) {
    let rt_handle = tokio::runtime::Handle::current();

    std::thread::spawn(move || {
        let b_menu = backend.clone();
        MenuEvent::set_event_handler(Some(move |ev: MenuEvent| match ev.id.0.as_str() {
            "show_hud" => b_menu.show_hud(),
            "toggle" => b_menu.toggle_hud(),
            "toggle_overlay" => b_menu.toggle_overlay(),
            "refresh" => b_menu.trigger_refresh(),
            "quit" => b_menu.quit_all(),
            _ => {}
        }));

        let snap = backend.snapshot();
        let lang = snap.config.language;
        let mut last_light_theme = is_light_theme(snap.config.theme);
        apply_win32_menu_theme(last_light_theme);

        let initial_tooltip = format_win_tooltip(&snap.devices, lang);
        let (initial_menu, mut last_menu_sig) = build_windows_menu(
            &snap.devices,
            backend.is_hud_open(),
            snap.config.mini_mode,
            lang,
        );
        let mut last_tooltip = initial_tooltip.clone();
        let mut last_taskbar_light = crate::system_theme::is_taskbar_light();
        let mut last_logo_state = resolve_tray_logo_state(&snap.devices, snap.config.low_threshold);

        let (rgba, w, h) = render_logo_for_state(last_logo_state, last_taskbar_light);
        let mut builder = TrayIconBuilder::new()
            .with_menu(Box::new(initial_menu))
            .with_menu_on_left_click(true)
            .with_tooltip(&initial_tooltip);
        if let Ok(icon) = Icon::from_rgba(rgba, w, h) {
            builder = builder.with_icon(icon);
        }
        let tray = builder.build();

        if let Ok(ref t) = tray {
            backend.set_tray_icon_rect(read_tray_icon_rect(t));
            let hwnd_raw = t.window_handle() as isize;
            let b_wake = backend.clone();
            rt_handle.spawn(async move {
                loop {
                    tokio::select! {
                        _ = b_wake.wait_tray_wake() => {}
                        _ = tokio::time::sleep(std::time::Duration::from_secs(10)) => {}
                    }
                    if hwnd_raw != 0 {
                        unsafe {
                            PostMessageW(hwnd_raw as _, WM_TRAY_REFRESH, 0, 0);
                        }
                    }
                }
            });
        }

        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                if msg.message == WM_TRAY_REFRESH {
                    if let Ok(ref t) = tray {
                        refresh_windows_tray(
                            t,
                            &backend,
                            &mut last_tooltip,
                            &mut last_menu_sig,
                            &mut last_light_theme,
                            &mut last_taskbar_light,
                            &mut last_logo_state,
                        );
                    }
                    continue;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    });
}
