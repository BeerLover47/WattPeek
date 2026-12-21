use super::WattPeekApp;
use eframe::egui::{self, Vec2, ViewportCommand};

#[cfg(target_os = "windows")]
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: *mut std::ffi::c_void,
        dwattribute: u32,
        pvattribute: *const std::ffi::c_void,
        cbattribute: u32,
    ) -> i32;
}

#[cfg(target_os = "windows")]
pub(super) fn extract_win32_hwnd(cc: &eframe::CreationContext<'_>) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle() {
        Ok(handle) => match handle.as_raw() {
            RawWindowHandle::Win32(win32) => win32.hwnd.get(),
            _ => 0,
        },
        Err(_) => 0,
    }
}

#[cfg(not(target_os = "windows"))]
pub(super) fn extract_win32_hwnd(_cc: &eframe::CreationContext<'_>) -> isize {
    0
}

#[cfg(target_os = "windows")]
pub(super) fn apply_win32_hud_style(hwnd_raw: isize, focus: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
    let hwnd = hwnd_raw as *mut std::ffi::c_void;
    if hwnd.is_null() {
        return;
    }
    unsafe {
        let corner_pref: u32 = 2; // DWMWCP_ROUND
        let _ = DwmSetWindowAttribute(
            hwnd,
            33, // DWMWA_WINDOW_CORNER_PREFERENCE
            (&corner_pref as *const u32).cast::<std::ffi::c_void>(),
            std::mem::size_of::<u32>() as u32,
        );
        if focus {
            SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub(super) fn apply_win32_hud_style(_hwnd_raw: isize, _focus: bool) {}

impl WattPeekApp {
    /// Applies the full-HUD min/max size limits and resizes the window to `size`
    /// (clamped; `None` = default HUD size). Sizes are in egui points (zoom-aware).
    pub(super) fn apply_hud_window_size(ctx: &egui::Context, size: Option<[f32; 2]>) {
        use battmon_core::config::{
            clamp_hud_size, HUD_MAX_HEIGHT, HUD_MAX_WIDTH, HUD_MIN_HEIGHT, HUD_MIN_WIDTH,
        };
        let [w, h] = size
            .and_then(clamp_hud_size)
            .unwrap_or([crate::HUD_WIDTH, crate::HUD_HEIGHT]);
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(Vec2::new(
            HUD_MIN_WIDTH,
            HUD_MIN_HEIGHT,
        )));
        ctx.send_viewport_cmd(ViewportCommand::MaxInnerSize(Vec2::new(
            HUD_MAX_WIDTH,
            HUD_MAX_HEIGHT,
        )));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(w, h)));
    }
}
