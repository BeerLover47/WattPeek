use super::format_win_tooltip;
use super::icons::{
    render_app_logo_charging_rgba, render_app_logo_low_rgba, render_app_logo_rgba,
    render_tray_logo_sized,
};
use super::popup::{
    hide_flyout_hwnd, init_thread_resources, on_rbutton_down, open_flyout_at,
    refresh_flyout_if_visible, release_thread_resources, PopupAnchor, TrayFlyoutWindow,
    WM_QUIT_APP,
};
use crate::backend::DaemonBackend;
use crate::taskbar_widget::{wide_null, window_dpi};
use battmon_core::{ChargingState, DeviceBattery};
use std::sync::{Arc, Mutex};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, FindWindowW, GetMessageW, GetSystemMetrics, PostMessageW, TranslateMessage,
    MSG, SM_CXSMICON, WM_APP,
};

const WM_TRAY_REFRESH: u32 = WM_APP + 1;
const WM_OPEN_TRAY_MENU: u32 = WM_APP + 4;
const WM_HIDE_TRAY_MENU: u32 = WM_APP + 5;
const WM_RBUTTON_DOWN_TRAY: u32 = WM_APP + 7;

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

fn query_tray_icon_size() -> u32 {
    type GetSystemMetricsForDpiFn = unsafe extern "system" fn(i32, u32) -> i32;
    let mut dpi = 96u32;
    unsafe {
        let shell_cls = wide_null("Shell_TrayWnd");
        let shell_tray = FindWindowW(shell_cls.as_ptr(), std::ptr::null());
        if !shell_tray.is_null() {
            dpi = window_dpi(shell_tray);
        }

        let user32 = wide_null("user32.dll");
        let h_user32 = GetModuleHandleW(user32.as_ptr());
        if !h_user32.is_null() {
            if let Some(proc) = GetProcAddress(h_user32, c"GetSystemMetricsForDpi".as_ptr().cast())
            {
                let func: GetSystemMetricsForDpiFn = std::mem::transmute(proc);
                let sz = func(SM_CXSMICON, dpi);
                if sz > 0 {
                    return (sz as u32).clamp(16, 64);
                }
            }
        }

        let fallback = GetSystemMetrics(SM_CXSMICON);
        if fallback > 0 {
            return (fallback as u32).clamp(16, 64);
        }
    }
    ((16.0 * (dpi as f32 / 96.0)).round() as u32).clamp(16, 64)
}

fn render_logo_for_state(
    state: TrayLogoState,
    light_taskbar: bool,
    target_size: u32,
) -> (Vec<u8>, u32, u32) {
    let (rgba, w, h) = match state {
        TrayLogoState::Normal => render_app_logo_rgba(light_taskbar),
        TrayLogoState::Charging => render_app_logo_charging_rgba(light_taskbar),
        TrayLogoState::LowBattery => render_app_logo_low_rgba(light_taskbar),
    };
    render_tray_logo_sized(&rgba, w, h, target_size)
}

fn read_tray_icon_rect(tray: &TrayIcon) -> Option<[i32; 4]> {
    let r = tray.rect()?;
    rect_to_array(r)
}

fn rect_to_array(r: tray_icon::Rect) -> Option<[i32; 4]> {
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
    last_taskbar_light: &mut bool,
    last_logo_state: &mut TrayLogoState,
    last_icon_size: &mut u32,
) {
    backend.set_tray_icon_rect(read_tray_icon_rect(tray));
    let snap = backend.snapshot();
    let lang = snap.config.language;

    let taskbar_light = crate::system_theme::is_taskbar_light();
    let logo_state = resolve_tray_logo_state(&snap.devices, snap.config.low_threshold);
    let icon_size = query_tray_icon_size();
    if *last_logo_state != logo_state
        || *last_taskbar_light != taskbar_light
        || *last_icon_size != icon_size
    {
        let (rgba, w, h) = render_logo_for_state(logo_state, taskbar_light, icon_size);
        if let Ok(icon) = Icon::from_rgba(rgba, w, h) {
            let _ = tray.set_icon(Some(icon));
        }
        *last_logo_state = logo_state;
        *last_taskbar_light = taskbar_light;
        *last_icon_size = icon_size;
    }

    let tooltip = format_win_tooltip(&snap.devices, lang);
    if *last_tooltip != tooltip {
        let _ = tray.set_tooltip(Some(&tooltip));
        *last_tooltip = tooltip;
    }
}

pub fn spawn_tray(backend: Arc<DaemonBackend>) {
    let rt_handle = tokio::runtime::Handle::current();

    std::thread::spawn(move || {
        init_thread_resources();
        let snap = backend.snapshot();
        let lang = snap.config.language;

        let initial_tooltip = format_win_tooltip(&snap.devices, lang);
        let mut last_tooltip = initial_tooltip.clone();
        let mut last_taskbar_light = crate::system_theme::is_taskbar_light();
        let mut last_logo_state = resolve_tray_logo_state(&snap.devices, snap.config.low_threshold);
        let mut last_icon_size = query_tray_icon_size();

        let (rgba, w, h) =
            render_logo_for_state(last_logo_state, last_taskbar_light, last_icon_size);
        let mut builder = TrayIconBuilder::new().with_tooltip(&initial_tooltip);
        if let Ok(icon) = Icon::from_rgba(rgba, w, h) {
            builder = builder.with_icon(icon);
        }
        let tray = builder.build();
        let flyout = TrayFlyoutWindow::create(backend.clone());
        let flyout_hwnd_slot = Arc::new(Mutex::new(
            flyout.as_ref().map(|f| f.hwnd as isize).unwrap_or(0),
        ));
        let tray_hwnd_slot = Arc::new(Mutex::new(
            tray.as_ref()
                .map(|t| t.window_handle() as isize)
                .unwrap_or(0),
        ));
        let pending_anchor: Arc<Mutex<Option<PopupAnchor>>> = Arc::new(Mutex::new(None));

        let b_ev = backend.clone();
        let anchor_ev = pending_anchor.clone();
        let flyout_ev = flyout_hwnd_slot.clone();
        TrayIconEvent::set_event_handler(Some(move |ev: TrayIconEvent| match ev {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } => {
                if let Ok(mut g) = anchor_ev.lock() {
                    *g = None;
                }
                if let Ok(guard) = flyout_ev.lock() {
                    if *guard != 0 {
                        unsafe {
                            PostMessageW(*guard as HWND, WM_HIDE_TRAY_MENU, 0, 0);
                        }
                    }
                }
                b_ev.toggle_hud();
            }
            TrayIconEvent::Click {
                button: MouseButton::Right,
                button_state: MouseButtonState::Down,
                ..
            } => {
                if let Ok(guard) = flyout_ev.lock() {
                    if *guard != 0 {
                        unsafe {
                            PostMessageW(*guard as HWND, WM_RBUTTON_DOWN_TRAY, 0, 0);
                        }
                    }
                }
            }
            TrayIconEvent::Click {
                button: MouseButton::Right,
                button_state: MouseButtonState::Up,
                position,
                rect,
                ..
            } => {
                if let Ok(guard) = flyout_ev.lock() {
                    if *guard != 0 {
                        let ax = if position.x.is_finite() {
                            position.x.round().clamp(-32_768.0, 32_768.0) as i32
                        } else {
                            0
                        };
                        let ay = if position.y.is_finite() {
                            position.y.round().clamp(-32_768.0, 32_768.0) as i32
                        } else {
                            0
                        };
                        let anchor = PopupAnchor {
                            x: ax,
                            y: ay,
                            icon_rect: rect_to_array(rect),
                        };
                        if let Ok(mut a_guard) = anchor_ev.lock() {
                            *a_guard = Some(anchor);
                        }
                        unsafe {
                            PostMessageW(*guard as HWND, WM_OPEN_TRAY_MENU, 0, 0);
                        }
                    }
                }
            }
            _ => {}
        }));

        let wake_task = if let Ok(ref t) = tray {
            backend.set_tray_icon_rect(read_tray_icon_rect(t));
            let tray_slot = tray_hwnd_slot.clone();
            let b_wake = backend.clone();
            Some(rt_handle.spawn(async move {
                loop {
                    tokio::select! {
                        _ = b_wake.wait_tray_wake() => {}
                        _ = tokio::time::sleep(std::time::Duration::from_secs(10)) => {}
                    }
                    if let Ok(guard) = tray_slot.lock() {
                        if *guard != 0 {
                            unsafe {
                                PostMessageW(*guard as HWND, WM_TRAY_REFRESH, 0, 0);
                            }
                        } else {
                            break;
                        }
                    }
                }
            }))
        } else {
            None
        };

        let mut should_quit_app = false;
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                if msg.message == WM_QUIT_APP {
                    should_quit_app = true;
                    break;
                }
                if msg.message == WM_TRAY_REFRESH {
                    if let Ok(ref t) = tray {
                        refresh_windows_tray(
                            t,
                            &backend,
                            &mut last_tooltip,
                            &mut last_taskbar_light,
                            &mut last_logo_state,
                            &mut last_icon_size,
                        );
                    }
                    if let Some(ref f) = flyout {
                        refresh_flyout_if_visible(f.hwnd);
                    }
                    continue;
                }
                if msg.message == WM_RBUTTON_DOWN_TRAY {
                    if let Some(ref f) = flyout {
                        on_rbutton_down(f.hwnd);
                    }
                    continue;
                }
                if msg.message == WM_OPEN_TRAY_MENU {
                    if let Some(ref f) = flyout {
                        let anchor = pending_anchor.lock().ok().and_then(|mut g| g.take());
                        if let Some(a) = anchor {
                            open_flyout_at(f.hwnd, a);
                        }
                    }
                    continue;
                }
                if msg.message == WM_HIDE_TRAY_MENU {
                    if let Some(ref f) = flyout {
                        hide_flyout_hwnd(f.hwnd);
                    }
                    continue;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        // Synchronize HWND zeroing before dropping TrayFlyoutWindow / TrayIcon so no in-flight
        // wake task or event handler can PostMessageW to a recycled HWND.
        if let Ok(mut g) = tray_hwnd_slot.lock() {
            *g = 0;
        }
        if let Ok(mut g) = flyout_hwnd_slot.lock() {
            *g = 0;
        }
        if let Ok(mut g) = pending_anchor.lock() {
            *g = None;
        }
        TrayIconEvent::set_event_handler::<fn(TrayIconEvent)>(None);
        if let Some(task) = wake_task {
            task.abort();
        }
        drop(flyout);
        drop(tray);
        release_thread_resources();

        if should_quit_app {
            backend.quit_all();
        }
    });
}
