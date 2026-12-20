use crate::backend::DaemonBackend;
use std::sync::Arc;

#[cfg(not(target_os = "windows"))]
pub fn spawn_taskbar_widget(_backend: Arc<DaemonBackend>) {}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use battmon_core::{ChargingState, DeviceBattery, DeviceCategory, TaskbarPosition};
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use tracing::{info, warn};
    use windows_sys::Win32::Foundation::{
        ERROR_SUCCESS, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, GetDC,
        GetMonitorInfoW, GetTextExtentPoint32W, MonitorFromWindow, ReleaseDC, SelectObject,
        SetBkMode, SetTextColor, TextOutW, AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY,
        BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET,
        DEFAULT_PITCH, DIB_RGB_COLORS, FF_SWISS, FW_MEDIUM, HFONT, MONITORINFO,
        MONITOR_DEFAULTTONEAREST, OUT_DEFAULT_PRECIS, TRANSPARENT,
    };
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_DWORD,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowExW, FindWindowW,
        GetClassNameW, GetCursorPos, GetForegroundWindow, GetMessageW, GetWindowLongPtrW,
        GetWindowRect, IsWindowVisible, LoadCursorW, PostMessageW, RegisterClassExW, SetCursor,
        SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage,
        UpdateLayeredWindow, GWLP_USERDATA, HTCLIENT, HWND_TOPMOST, IDC_HAND, MSG, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, ULW_ALPHA, WM_APP, WM_CAPTURECHANGED,
        WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCHITTEST, WM_SETCURSOR, WM_TIMER,
        WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    };

    const WM_WIDGET_REFRESH: u32 = WM_APP + 2;
    const TIMER_ID: usize = 1;
    const TIMER_INTERVAL_MS: u32 = 400;
    const MAX_WIDGET_DEVICES: usize = 4;

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(super) struct WidgetItem {
        pub category: DeviceCategory,
        pub percent: Option<u8>,
        pub charging: ChargingState,
    }

    pub(super) fn collect_widget_items(
        devices: &[DeviceBattery],
        hidden_in_widgets: &std::collections::HashSet<String>,
    ) -> Vec<WidgetItem> {
        devices
            .iter()
            .filter(|d| !d.hidden && !d.sleeping && !hidden_in_widgets.contains(&d.id))
            .take(MAX_WIDGET_DEVICES)
            .map(|d| WidgetItem {
                category: d.category,
                percent: d.percent.map(|p| p.min(100)),
                charging: d.charging,
            })
            .collect()
    }

    pub(super) fn format_item_percent(percent: Option<u8>) -> String {
        match percent {
            Some(p) => format!("{}%", p.min(100)),
            None => "--%".to_string(),
        }
    }

    fn wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn is_taskbar_light_theme() -> bool {
        let subkey = wide_null(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let value_name = wide_null("SystemUsesLightTheme");
        unsafe {
            let mut hkey: HKEY = null_mut();
            if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey)
                != ERROR_SUCCESS
            {
                return false;
            }
            let mut data: u32 = 0;
            let mut data_len: u32 = std::mem::size_of::<u32>() as u32;
            let mut reg_type: u32 = 0;
            let status = RegQueryValueExW(
                hkey,
                value_name.as_ptr(),
                null(),
                &mut reg_type,
                (&mut data as *mut u32).cast::<u8>(),
                &mut data_len,
            );
            RegCloseKey(hkey);
            status == ERROR_SUCCESS && reg_type == REG_DWORD && data == 1
        }
    }

    fn window_dpi(hwnd: HWND) -> u32 {
        type GetDpiForWindowFn = unsafe extern "system" fn(HWND) -> u32;
        let module_name = wide_null("user32.dll");
        unsafe {
            let hmod = GetModuleHandleW(module_name.as_ptr());
            if !hmod.is_null() {
                if let Some(proc) = GetProcAddress(hmod, c"GetDpiForWindow".as_ptr().cast()) {
                    let func: GetDpiForWindowFn = std::mem::transmute(proc);
                    let dpi = func(hwnd);
                    if dpi >= 96 {
                        return dpi;
                    }
                }
            }
        }
        96
    }

    fn window_class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 128];
        let len = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if len <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..len as usize])
    }

    pub(super) struct TaskbarGeometry {
        pub tray_rect: RECT,
        pub notify_rect: RECT,
        pub dpi: u32,
    }

    pub(super) fn custom_x_bounds(tray_rect: &RECT, widget_w: i32, scale: f32) -> (i32, i32) {
        let pad = (8.0 * scale) as i32;
        let min_x = tray_rect.left + pad;
        let max_x = (tray_rect.right - widget_w - pad).max(min_x);
        (min_x, max_x)
    }

    pub(super) fn x_to_custom_ratio(x: i32, min_x: i32, max_x: i32) -> f32 {
        ((x - min_x) as f32 / (max_x - min_x).max(1) as f32).clamp(0.0, 1.0)
    }

    pub(super) fn compute_widget_x(
        geom: &TaskbarGeometry,
        widget_w: i32,
        pos: TaskbarPosition,
        custom_x: Option<f32>,
    ) -> i32 {
        let scale = (geom.dpi as f32 / 96.0).clamp(1.0, 3.0);
        let raw_x = match pos {
            TaskbarPosition::NearTray => geom.notify_rect.left - widget_w - (6.0 * scale) as i32,
            TaskbarPosition::Left => geom.tray_rect.left + (12.0 * scale) as i32,
            TaskbarPosition::Custom => {
                let (min_x, max_x) = custom_x_bounds(&geom.tray_rect, widget_w, scale);
                let ratio = custom_x.unwrap_or(0.5).clamp(0.0, 1.0);
                min_x + ((max_x - min_x) as f32 * ratio).round() as i32
            }
        };
        let clamp_min = geom.tray_rect.left;
        let clamp_max = (geom.tray_rect.right - widget_w).max(clamp_min);
        raw_x.clamp(clamp_min, clamp_max)
    }

    fn query_taskbar_geometry(self_hwnd: HWND) -> Option<TaskbarGeometry> {
        unsafe {
            let shell_cls = wide_null("Shell_TrayWnd");
            let shell_tray = FindWindowW(shell_cls.as_ptr(), null());
            if shell_tray.is_null() || IsWindowVisible(shell_tray) == 0 {
                return None;
            }

            let notify_cls = wide_null("TrayNotifyWnd");
            let tray_notify = FindWindowExW(shell_tray, null_mut(), notify_cls.as_ptr(), null());
            if tray_notify.is_null() {
                return None;
            }

            let mut tray_rect: RECT = std::mem::zeroed();
            let mut notify_rect: RECT = std::mem::zeroed();
            if GetWindowRect(shell_tray, &mut tray_rect) == 0
                || GetWindowRect(tray_notify, &mut notify_rect) == 0
            {
                return None;
            }

            let tray_w = tray_rect.right - tray_rect.left;
            let tray_h = tray_rect.bottom - tray_rect.top;
            // Skip vertical or collapsed/auto-hidden taskbars.
            if tray_h < 20 || tray_w < 120 || tray_w < tray_h {
                return None;
            }

            let hmon = MonitorFromWindow(shell_tray, MONITOR_DEFAULTTONEAREST);
            if !hmon.is_null() {
                let mut mi: MONITORINFO = std::mem::zeroed();
                mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                if GetMonitorInfoW(hmon, &mut mi) != 0 {
                    let mr = mi.rcMonitor;
                    // Auto-hidden taskbar pushed off monitor edges.
                    if tray_rect.top >= mr.bottom - 4 || tray_rect.bottom <= mr.top + 4 {
                        return None;
                    }

                    // Fullscreen app covering the taskbar's monitor.
                    let fg = GetForegroundWindow();
                    if !fg.is_null() && fg != shell_tray && fg != self_hwnd {
                        let cls = window_class_name(fg);
                        let is_desktop_or_shell = matches!(
                            cls.as_str(),
                            "Progman"
                                | "WorkerW"
                                | "Shell_TrayWnd"
                                | "Shell_SecondaryTrayWnd"
                                | "NotifyIconOverflowWindow"
                        );
                        if !is_desktop_or_shell {
                            let mut fg_rect: RECT = std::mem::zeroed();
                            if GetWindowRect(fg, &mut fg_rect) != 0
                                && fg_rect.left <= mr.left
                                && fg_rect.top <= mr.top
                                && fg_rect.right >= mr.right
                                && fg_rect.bottom >= mr.bottom
                            {
                                return None;
                            }
                        }
                    }
                }
            }

            Some(TaskbarGeometry {
                tray_rect,
                notify_rect,
                dpi: window_dpi(shell_tray),
            })
        }
    }

    // ---- Anti-aliased SDF icon & bolt rasterizer (premultiplied BGRA) ----

    struct Canvas<'a> {
        pixels: &'a mut [u8],
        width: usize,
        height: usize,
    }

    impl Canvas<'_> {
        fn blend(&mut self, x: i32, y: i32, fg: [u8; 3], cov: f32) {
            if x < 0
                || y < 0
                || x as usize >= self.width
                || y as usize >= self.height
                || cov <= 0.001
            {
                return;
            }
            let sa = (cov.clamp(0.0, 1.0) * 255.0).round() as u32;
            if sa == 0 {
                return;
            }
            let idx = (y as usize * self.width + x as usize) * 4;
            let inv = 255 - sa;

            let sr = (fg[0] as u32 * sa + 127) / 255;
            let sg = (fg[1] as u32 * sa + 127) / 255;
            let sb = (fg[2] as u32 * sa + 127) / 255;

            let db = self.pixels[idx] as u32;
            let dg = self.pixels[idx + 1] as u32;
            let dr = self.pixels[idx + 2] as u32;
            let da = self.pixels[idx + 3] as u32;

            self.pixels[idx] = (sb + (db * inv + 127) / 255).min(255) as u8;
            self.pixels[idx + 1] = (sg + (dg * inv + 127) / 255).min(255) as u8;
            self.pixels[idx + 2] = (sr + (dr * inv + 127) / 255).min(255) as u8;
            self.pixels[idx + 3] = (sa + (da * inv + 127) / 255).min(255) as u8;
        }
    }

    fn sd_segment(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
        let vx = x1 - x0;
        let vy = y1 - y0;
        let len2 = vx * vx + vy * vy;
        let t = if len2 > 1e-6 {
            (((px - x0) * vx + (py - y0) * vy) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let dx = px - (x0 + t * vx);
        let dy = py - (y0 + t * vy);
        (dx * dx + dy * dy).sqrt()
    }

    fn sd_rounded_box(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
        let qx = (px - cx).abs() - (hx - r);
        let qy = (py - cy).abs() - (hy - r);
        qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
    }

    /// Evaluates anti-aliased coverage [0..1] for a device category glyph at normalized 24x24 coordinates.
    pub(super) fn eval_category_glyph(cat: DeviceCategory, px: f32, py: f32, aa: f32) -> f32 {
        let stroke =
            |d: f32, half_w: f32| -> f32 { ((half_w + aa * 0.5 - d) / aa).clamp(0.0, 1.0) };
        let fill = |d: f32| -> f32 { ((aa * 0.5 - d) / aa).clamp(0.0, 1.0) };

        let mut cov = 0.0_f32;
        match cat {
            DeviceCategory::Headphones => {
                // Smooth top headband arc centered at (12.0, 12.2), radius 7.2, upper semicircle.
                let dx = px - 12.0;
                let dy = py - 12.2;
                let dist_arc = if dy <= 0.5 {
                    ((dx * dx + dy * dy).sqrt() - 7.2).abs()
                } else {
                    let dl = ((px - 4.8).powi(2) + (py - 12.2).powi(2)).sqrt();
                    let dr = ((px - 19.2).powi(2) + (py - 12.2).powi(2)).sqrt();
                    dl.min(dr)
                };
                cov = cov.max(stroke(dist_arc, 0.95));
                // Left & right earcups (rounded pills).
                let d_left = sd_rounded_box(px, py, 5.2, 15.6, 1.9, 3.6, 1.5);
                let d_right = sd_rounded_box(px, py, 18.8, 15.6, 1.9, 3.6, 1.5);
                cov = cov.max(fill(d_left)).max(fill(d_right));
            }
            DeviceCategory::Earbuds => {
                // Left earbud head + tip + stem.
                let dl_head = ((px - 7.5).powi(2) + (py - 8.2).powi(2)).sqrt() - 2.6;
                let dl_tip = ((px - 4.8).powi(2) + (py - 8.0).powi(2)).sqrt() - 1.3;
                let dl_stem = sd_segment(px, py, 7.9, 10.6, 8.5, 18.8);
                cov = cov
                    .max(stroke(dl_head.abs(), 0.9))
                    .max(fill(dl_tip))
                    .max(stroke(dl_stem, 0.95));
                // Right earbud head + tip + stem.
                let dr_head = ((px - 16.5).powi(2) + (py - 8.2).powi(2)).sqrt() - 2.6;
                let dr_tip = ((px - 19.2).powi(2) + (py - 8.0).powi(2)).sqrt() - 1.3;
                let dr_stem = sd_segment(px, py, 16.1, 10.6, 15.5, 18.8);
                cov = cov
                    .max(stroke(dr_head.abs(), 0.9))
                    .max(fill(dr_tip))
                    .max(stroke(dr_stem, 0.95));
            }
            DeviceCategory::Mouse => {
                // Sleek rounded vertical mouse outline.
                let body = sd_rounded_box(px, py, 12.0, 12.2, 5.2, 8.0, 4.8).abs();
                cov = cov.max(stroke(body, 0.95));
                // Scroll wheel tick.
                let wheel = sd_segment(px, py, 12.0, 7.2, 12.0, 10.6);
                cov = cov.max(stroke(wheel, 0.95));
            }
            DeviceCategory::Keyboard => {
                let body = sd_rounded_box(px, py, 12.0, 12.0, 8.6, 5.4, 1.8).abs();
                cov = cov.max(stroke(body, 0.9));
                for kx in [7.2_f32, 10.4, 13.6, 16.8] {
                    let dot = ((px - kx).powi(2) + (py - 10.2).powi(2)).sqrt() - 0.9;
                    cov = cov.max(fill(dot));
                }
                let space = sd_segment(px, py, 8.2, 14.0, 15.8, 14.0);
                cov = cov.max(stroke(space, 0.85));
            }
            DeviceCategory::Gamepad => {
                let body = sd_rounded_box(px, py, 12.0, 12.0, 8.4, 5.0, 3.2).abs();
                cov = cov.max(stroke(body, 0.95));
                // D-pad.
                let dh = sd_segment(px, py, 6.4, 12.0, 9.8, 12.0);
                let dv = sd_segment(px, py, 8.1, 10.3, 8.1, 13.7);
                cov = cov.max(stroke(dh, 0.85)).max(stroke(dv, 0.85));
                // Face buttons.
                let b1 = ((px - 15.2).powi(2) + (py - 10.8).powi(2)).sqrt() - 0.95;
                let b2 = ((px - 17.0).powi(2) + (py - 13.0).powi(2)).sqrt() - 0.95;
                cov = cov.max(fill(b1)).max(fill(b2));
            }
            DeviceCategory::Stylus => {
                let shaft = sd_segment(px, py, 6.5, 17.5, 17.8, 6.2);
                cov = cov.max(stroke(shaft, 1.25));
                let tip = sd_segment(px, py, 4.8, 19.2, 6.5, 17.5);
                cov = cov.max(stroke(tip, 0.75));
            }
            DeviceCategory::Other => {
                // Minimal battery icon.
                let body = sd_rounded_box(px, py, 11.2, 12.0, 7.0, 4.6, 1.5).abs();
                cov = cov.max(stroke(body, 0.95));
                let cap = sd_rounded_box(px, py, 19.6, 12.0, 1.0, 2.0, 0.6);
                cov = cov.max(fill(cap));
                let bar = sd_rounded_box(px, py, 10.2, 12.0, 3.8, 2.2, 0.6);
                cov = cov.max(fill(bar));
            }
        }
        cov
    }

    fn draw_category_icon(
        canvas: &mut Canvas<'_>,
        origin: (i32, i32),
        icon_size: i32,
        cat: DeviceCategory,
        fg: [u8; 3],
    ) {
        let size_f = icon_size.max(8) as f32;
        let aa = (24.0 / size_f).max(0.8);
        for iy in 0..icon_size {
            for ix in 0..icon_size {
                let px = (ix as f32 + 0.5) * (24.0 / size_f);
                let py = (iy as f32 + 0.5) * (24.0 / size_f);
                let cov = eval_category_glyph(cat, px, py, aa);
                if cov > 0.001 {
                    canvas.blend(origin.0 + ix, origin.1 + iy, fg, cov);
                }
            }
        }
    }

    fn draw_charging_bolt(
        canvas: &mut Canvas<'_>,
        origin: (i32, i32),
        size: (i32, i32),
        fg: [u8; 3],
    ) {
        let (bolt_w, bolt_h) = size;
        let wf = bolt_w.max(6) as f32;
        let hf = bolt_h.max(10) as f32;
        let aa = (12.0 / wf).max(0.9);
        for iy in 0..bolt_h {
            for ix in 0..bolt_w {
                let px = (ix as f32 + 0.5) * (12.0 / wf);
                let py = (iy as f32 + 0.5) * (18.0 / hf);
                // Crisp lightning zigzag in 12x18 space.
                let s1 = sd_segment(px, py, 7.6, 2.0, 3.2, 9.2);
                let s2 = sd_segment(px, py, 3.2, 9.2, 7.8, 9.2);
                let s3 = sd_segment(px, py, 7.8, 9.2, 4.4, 16.0);
                let d = s1.min(s2).min(s3);
                let cov = ((1.05 + aa * 0.5 - d) / aa).clamp(0.0, 1.0);
                if cov > 0.001 {
                    canvas.blend(origin.0 + ix, origin.1 + iy, fg, cov);
                }
            }
        }
    }

    unsafe fn create_segoe_font(font_px: i32) -> HFONT {
        let face = wide_null("Segoe UI");
        CreateFontW(
            -font_px,
            0,
            0,
            0,
            FW_MEDIUM as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            ANTIALIASED_QUALITY as u32,
            (DEFAULT_PITCH | FF_SWISS) as u32,
            face.as_ptr(),
        )
    }

    unsafe fn composite_gdi_text(
        canvas: &mut Canvas<'_>,
        screen_dc: *mut c_void,
        font: HFONT,
        text: &str,
        origin: (i32, i32),
        size: (i32, i32),
        fg: [u8; 3],
    ) {
        let tmp_w = (size.0 + 4).max(1);
        let tmp_h = (size.1 + 4).max(1);
        let tmp_dc = CreateCompatibleDC(screen_dc);
        if tmp_dc.is_null() {
            return;
        }

        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = tmp_w;
        bmi.bmiHeader.biHeight = -tmp_h;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;

        let mut bits: *mut c_void = null_mut();
        let hbm = CreateDIBSection(tmp_dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if hbm.is_null() || bits.is_null() {
            DeleteDC(tmp_dc);
            return;
        }

        let old_bm = SelectObject(tmp_dc, hbm);
        let old_font = SelectObject(tmp_dc, font);
        SetBkMode(tmp_dc, TRANSPARENT as i32);
        SetTextColor(tmp_dc, 0x00FF_FFFF); // Pure white on black background.

        let utf16: Vec<u16> = text.encode_utf16().collect();
        TextOutW(tmp_dc, 0, 0, utf16.as_ptr(), utf16.len() as i32);

        let src = std::slice::from_raw_parts(bits.cast::<u8>(), (tmp_w * tmp_h * 4) as usize);
        for ty in 0..tmp_h {
            for tx in 0..tmp_w {
                let sidx = (ty as usize * tmp_w as usize + tx as usize) * 4;
                let lum = src[sidx].max(src[sidx + 1]).max(src[sidx + 2]);
                if lum > 0 {
                    canvas.blend(origin.0 + tx, origin.1 + ty, fg, lum as f32 / 255.0);
                }
            }
        }

        SelectObject(tmp_dc, old_font);
        SelectObject(tmp_dc, old_bm);
        DeleteObject(hbm);
        DeleteDC(tmp_dc);
    }

    fn render_and_present(
        hwnd: HWND,
        items: &[WidgetItem],
        geom: &TaskbarGeometry,
        light_theme: bool,
        pos: TaskbarPosition,
        custom_x: Option<f32>,
    ) -> Option<(i32, i32, i32, i32)> {
        let scale = (geom.dpi as f32 / 96.0).clamp(1.0, 3.0);
        let fg = if light_theme {
            [24u8, 28, 36]
        } else {
            [242u8, 245, 250]
        };

        let icon_size = (16.0 * scale).round() as i32;
        let icon_text_gap = (5.0 * scale).round() as i32;
        let item_gap = (14.0 * scale).round() as i32;
        let pad_x = (8.0 * scale).round() as i32;
        let bolt_w = (8.0 * scale).round() as i32;
        let bolt_h = (12.0 * scale).round() as i32;
        let bolt_gap = (1.5 * scale).round() as i32;
        let font_px = (13.0 * scale).round() as i32;

        unsafe {
            let screen_dc = GetDC(null_mut());
            let mem_dc = CreateCompatibleDC(screen_dc);
            if mem_dc.is_null() {
                if !screen_dc.is_null() {
                    ReleaseDC(null_mut(), screen_dc);
                }
                return None;
            }

            let font = create_segoe_font(font_px);
            let old_font_measure = SelectObject(mem_dc, font);

            // Measure each item's text.
            let mut texts: Vec<(String, i32, i32)> = Vec::with_capacity(items.len());
            let mut max_text_h = icon_size;
            let mut total_w = pad_x * 2;
            for (idx, item) in items.iter().enumerate() {
                let text = format_item_percent(item.percent);
                let utf16: Vec<u16> = text.encode_utf16().collect();
                let mut sz = SIZE { cx: 0, cy: 0 };
                GetTextExtentPoint32W(mem_dc, utf16.as_ptr(), utf16.len() as i32, &mut sz);
                max_text_h = max_text_h.max(sz.cy);
                total_w += icon_size + icon_text_gap + sz.cx;
                if item.charging == ChargingState::Charging {
                    total_w += bolt_gap + bolt_w;
                }
                if idx + 1 < items.len() {
                    total_w += item_gap;
                }
                texts.push((text, sz.cx, sz.cy));
            }
            SelectObject(mem_dc, old_font_measure);

            let tray_h = (geom.tray_rect.bottom - geom.tray_rect.top).max(20);
            let widget_w = total_w.max(32);
            let widget_h = ((28.0 * scale).round() as i32)
                .max(max_text_h + 4)
                .min((tray_h - 2).max(20));

            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = widget_w;
            bmi.bmiHeader.biHeight = -widget_h;
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB;

            let mut bits: *mut c_void = null_mut();
            let hbm = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if hbm.is_null() || bits.is_null() {
                DeleteObject(font);
                DeleteDC(mem_dc);
                if !screen_dc.is_null() {
                    ReleaseDC(null_mut(), screen_dc);
                }
                return None;
            }

            let old_bm = SelectObject(mem_dc, hbm);
            let buf_w = widget_w as usize;
            let buf_h = widget_h as usize;
            let pixels = std::slice::from_raw_parts_mut(bits.cast::<u8>(), buf_w * buf_h * 4);

            // Fill with alpha=1 (visually 100% transparent, RGB=0) so the entire widget rect
            // receives WM_LBUTTONUP / WM_SETCURSOR smoothly even in gaps between icons and text.
            for px in pixels.as_chunks_mut::<4>().0 {
                *px = [0, 0, 0, 1];
            }

            let mut canvas = Canvas {
                pixels,
                width: buf_w,
                height: buf_h,
            };

            let mut cur_x = pad_x;
            for (idx, (item, (text, tw, th))) in items.iter().zip(texts.iter()).enumerate() {
                let icon_y = (widget_h - icon_size) / 2;
                draw_category_icon(&mut canvas, (cur_x, icon_y), icon_size, item.category, fg);
                cur_x += icon_size + icon_text_gap;

                let text_y = (widget_h - *th) / 2;
                composite_gdi_text(
                    &mut canvas,
                    screen_dc,
                    font,
                    text,
                    (cur_x, text_y),
                    (*tw, *th),
                    fg,
                );
                cur_x += *tw;

                if item.charging == ChargingState::Charging {
                    cur_x += bolt_gap;
                    let bolt_y = (widget_h - bolt_h) / 2;
                    draw_charging_bolt(&mut canvas, (cur_x, bolt_y), (bolt_w, bolt_h), fg);
                    cur_x += bolt_w;
                }

                if idx + 1 < items.len() {
                    cur_x += item_gap;
                }
            }

            let x = compute_widget_x(geom, widget_w, pos, custom_x);
            let y = geom.tray_rect.top + (tray_h - widget_h) / 2;

            let pt_dst = POINT { x, y };
            let pt_src = POINT { x: 0, y: 0 };
            let sz = SIZE {
                cx: widget_w,
                cy: widget_h,
            };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };

            UpdateLayeredWindow(
                hwnd,
                null_mut(),
                &pt_dst,
                &sz,
                mem_dc,
                &pt_src,
                0,
                &blend,
                ULW_ALPHA,
            );
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                x,
                y,
                widget_w,
                widget_h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );

            SelectObject(mem_dc, old_bm);
            DeleteObject(hbm);
            DeleteObject(font);
            DeleteDC(mem_dc);
            if !screen_dc.is_null() {
                ReleaseDC(null_mut(), screen_dc);
            }

            Some((x, y, widget_w, widget_h))
        }
    }

    struct WidgetState {
        backend: Arc<DaemonBackend>,
        visible: bool,
        last_items: Vec<WidgetItem>,
        last_light: bool,
        last_dpi: u32,
        last_rect: (i32, i32, i32, i32),
        empty_since: Option<std::time::Instant>,
        mouse_down: bool,
        dragging: bool,
        drag_down_cursor_x: i32,
        drag_start_win_x: i32,
        drag_min_x: i32,
        drag_max_x: i32,
    }

    impl WidgetState {
        fn new(backend: Arc<DaemonBackend>) -> Self {
            Self {
                backend,
                visible: false,
                last_items: Vec::new(),
                last_light: false,
                last_dpi: 0,
                last_rect: (0, 0, 0, 0),
                empty_since: None,
                mouse_down: false,
                dragging: false,
                drag_down_cursor_x: 0,
                drag_start_win_x: 0,
                drag_min_x: 0,
                drag_max_x: 0,
            }
        }

        fn hide(&mut self, hwnd: HWND) {
            if self.visible {
                unsafe {
                    ShowWindow(hwnd, SW_HIDE);
                }
                self.visible = false;
            }
        }

        fn refresh(&mut self, hwnd: HWND) {
            if self.mouse_down {
                return;
            }

            let snap = self.backend.snapshot();
            if !snap.config.taskbar_widget {
                self.hide(hwnd);
                return;
            }

            let items = collect_widget_items(&snap.devices, &snap.config.hidden_in_widgets);
            if items.is_empty() {
                // Grace period (~1.2s) before hiding so transient empty states (e.g. toggling
                // Demo mode off while real providers refresh) never cause the widget to flicker.
                let since = *self.empty_since.get_or_insert_with(std::time::Instant::now);
                if since.elapsed() >= std::time::Duration::from_millis(1200) {
                    self.hide(hwnd);
                }
                return;
            }
            self.empty_since = None;

            let Some(geom) = query_taskbar_geometry(hwnd) else {
                self.hide(hwnd);
                return;
            };

            let light_theme = is_taskbar_light_theme();
            let content_changed = !self.visible
                || self.last_items != items
                || self.last_light != light_theme
                || self.last_dpi != geom.dpi;

            if content_changed {
                if let Some(rect) = render_and_present(
                    hwnd,
                    &items,
                    &geom,
                    light_theme,
                    snap.config.taskbar_position,
                    snap.config.taskbar_custom_x,
                ) {
                    self.visible = true;
                    self.last_items = items;
                    self.last_light = light_theme;
                    self.last_dpi = geom.dpi;
                    self.last_rect = rect;
                }
                return;
            }

            // Content unchanged: check if taskbar/tray_notify or position config moved/resized.
            let (_, _, w, h) = self.last_rect;
            let tray_h = (geom.tray_rect.bottom - geom.tray_rect.top).max(20);
            let new_x = compute_widget_x(
                &geom,
                w,
                snap.config.taskbar_position,
                snap.config.taskbar_custom_x,
            );
            let new_y = geom.tray_rect.top + (tray_h - h) / 2;

            unsafe {
                if (new_x, new_y) != (self.last_rect.0, self.last_rect.1) {
                    SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        new_x,
                        new_y,
                        w,
                        h,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                    self.last_rect.0 = new_x;
                    self.last_rect.1 = new_y;
                } else {
                    // Keep Z-order above taskbar after taskbar clicks.
                    SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                    );
                }
            }
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WidgetState;
        match msg {
            WM_TIMER | WM_WIDGET_REFRESH => {
                if let Some(state) = state_ptr.as_mut() {
                    state.refresh(hwnd);
                }
                0
            }
            WM_LBUTTONDOWN => {
                if let Some(state) = state_ptr.as_mut() {
                    let mut pt = POINT { x: 0, y: 0 };
                    if GetCursorPos(&mut pt) != 0 {
                        let (win_x, _, w, _) = state.last_rect;
                        let (min_x, max_x) = if let Some(geom) = query_taskbar_geometry(hwnd) {
                            let scale = (geom.dpi as f32 / 96.0).clamp(1.0, 3.0);
                            custom_x_bounds(&geom.tray_rect, w, scale)
                        } else {
                            (win_x, win_x)
                        };
                        state.mouse_down = true;
                        state.dragging = false;
                        state.drag_down_cursor_x = pt.x;
                        state.drag_start_win_x = win_x;
                        state.drag_min_x = min_x;
                        state.drag_max_x = max_x;
                        SetCapture(hwnd);
                    }
                }
                0
            }
            WM_MOUSEMOVE => {
                if let Some(state) = state_ptr.as_mut() {
                    if state.mouse_down {
                        let mut pt = POINT { x: 0, y: 0 };
                        if GetCursorPos(&mut pt) != 0 {
                            let dx = pt.x - state.drag_down_cursor_x;
                            if !state.dragging && dx.abs() > 4 {
                                state.dragging = true;
                            }
                            if state.dragging {
                                let (_, y, w, h) = state.last_rect;
                                let new_x = (state.drag_start_win_x + dx)
                                    .clamp(state.drag_min_x, state.drag_max_x);
                                if new_x != state.last_rect.0 {
                                    SetWindowPos(
                                        hwnd,
                                        HWND_TOPMOST,
                                        new_x,
                                        y,
                                        w,
                                        h,
                                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                                    );
                                    state.last_rect.0 = new_x;
                                }
                            }
                        }
                    }
                }
                0
            }
            WM_LBUTTONUP => {
                if let Some(state) = state_ptr.as_mut() {
                    if state.mouse_down {
                        let was_dragging = state.dragging;
                        let final_x = state.last_rect.0;
                        let min_x = state.drag_min_x;
                        let max_x = state.drag_max_x;
                        state.mouse_down = false;
                        state.dragging = false;
                        ReleaseCapture();
                        if was_dragging {
                            let ratio = x_to_custom_ratio(final_x, min_x, max_x);
                            state.backend.update_config(|c| {
                                c.taskbar_position = TaskbarPosition::Custom;
                                c.taskbar_custom_x = Some(ratio);
                            });
                        } else {
                            state.backend.toggle_hud();
                        }
                    }
                }
                0
            }
            WM_CAPTURECHANGED => {
                if let Some(state) = state_ptr.as_mut() {
                    state.mouse_down = false;
                    state.dragging = false;
                }
                0
            }
            WM_SETCURSOR => {
                let hand = LoadCursorW(null_mut(), IDC_HAND);
                if !hand.is_null() {
                    SetCursor(hand);
                    return 1;
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_NCHITTEST => HTCLIENT as isize,
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    pub fn spawn_taskbar_widget(backend: Arc<DaemonBackend>) {
        let rt_handle = tokio::runtime::Handle::current();

        std::thread::spawn(move || unsafe {
            let class_name = wide_null("WattPeekTaskbarWidget");
            let hinstance = GetModuleHandleW(null());

            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: null_mut(),
                hCursor: LoadCursorW(null_mut(), IDC_HAND),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: class_name.as_ptr(),
                hIconSm: null_mut(),
            };
            RegisterClassExW(&wc);

            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                class_name.as_ptr(),
                class_name.as_ptr(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                hinstance,
                null(),
            );
            if hwnd.is_null() {
                warn!("Failed to create WattPeekTaskbarWidget window");
                return;
            }

            let state = Box::into_raw(Box::new(WidgetState::new(backend.clone())));
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as isize);

            info!("Native Windows taskbar battery widget initialized");
            if let Some(st) = state.as_mut() {
                st.refresh(hwnd);
            }

            SetTimer(hwnd, TIMER_ID, TIMER_INTERVAL_MS, None);

            let hwnd_raw = hwnd as isize;
            let b_wake = backend.clone();
            rt_handle.spawn(async move {
                loop {
                    b_wake.wait_tray_wake().await;
                    if hwnd_raw != 0 {
                        PostMessageW(hwnd_raw as HWND, WM_WIDGET_REFRESH, 0, 0);
                    }
                }
            });

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            drop(Box::from_raw(state));
        });
    }
}

#[cfg(target_os = "windows")]
pub use platform::spawn_taskbar_widget;

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::platform::{
        collect_widget_items, compute_widget_x, custom_x_bounds, eval_category_glyph,
        format_item_percent, x_to_custom_ratio, TaskbarGeometry,
    };
    use battmon_core::{
        ChargingState, ConnectionKind, DeviceBattery, DeviceCategory, TaskbarPosition,
    };
    use windows_sys::Win32::Foundation::RECT;

    fn make_dev(
        id: &str,
        cat: DeviceCategory,
        pct: Option<u8>,
        hidden: bool,
        sleeping: bool,
    ) -> DeviceBattery {
        DeviceBattery {
            id: id.into(),
            name: id.into(),
            raw_name: None,
            category: cat,
            connection: ConnectionKind::UsbDongle,
            percent: pct,
            sub_batteries: Vec::new(),
            charging: ChargingState::Discharging,
            voltage_mv: None,
            source: "test".into(),
            updated_at_epoch: 0,
            estimated_hours_left: None,
            hidden,
            sleeping,
        }
    }

    #[test]
    fn filters_active_devices_and_caps_at_four() {
        let devs = vec![
            make_dev("h", DeviceCategory::Headphones, Some(72), false, false),
            make_dev("hidden", DeviceCategory::Mouse, Some(50), true, false),
            make_dev("sleep", DeviceCategory::Keyboard, Some(40), false, true),
            make_dev(
                "widget_hidden",
                DeviceCategory::Stylus,
                Some(55),
                false,
                false,
            ),
            make_dev("m", DeviceCategory::Mouse, Some(71), false, false),
            make_dev("k", DeviceCategory::Keyboard, Some(88), false, false),
            make_dev("g", DeviceCategory::Gamepad, Some(64), false, false),
            make_dev("extra", DeviceCategory::Earbuds, Some(99), false, false),
        ];
        let mut hidden_in_widgets = std::collections::HashSet::new();
        hidden_in_widgets.insert("widget_hidden".to_string());

        let items = collect_widget_items(&devs, &hidden_in_widgets);
        assert_eq!(items.len(), 4);
        assert_eq!(items[0].percent, Some(72));
        assert_eq!(items[1].percent, Some(71));
        assert_eq!(items[2].percent, Some(88));
        assert_eq!(items[3].percent, Some(64));
        assert!(items.iter().all(|i| i.category != DeviceCategory::Stylus));
    }

    #[test]
    fn formats_percentages_cleanly() {
        assert_eq!(format_item_percent(Some(72)), "72%");
        assert_eq!(format_item_percent(Some(120)), "100%");
        assert_eq!(format_item_percent(None), "--%");
    }

    #[test]
    fn all_category_glyphs_produce_visible_pixels() {
        for cat in [
            DeviceCategory::Headphones,
            DeviceCategory::Earbuds,
            DeviceCategory::Mouse,
            DeviceCategory::Keyboard,
            DeviceCategory::Gamepad,
            DeviceCategory::Stylus,
            DeviceCategory::Other,
        ] {
            let mut max_cov = 0.0_f32;
            for y in 0..24 {
                for x in 0..24 {
                    max_cov = max_cov.max(eval_category_glyph(
                        cat,
                        x as f32 + 0.5,
                        y as f32 + 0.5,
                        1.0,
                    ));
                }
            }
            assert!(max_cov > 0.8, "glyph {cat:?} should have visible strokes");
        }
    }

    #[test]
    fn computes_taskbar_positions_and_clamps() {
        let geom = TaskbarGeometry {
            tray_rect: RECT {
                left: 0,
                top: 1032,
                right: 1920,
                bottom: 1080,
            },
            notify_rect: RECT {
                left: 1620,
                top: 1032,
                right: 1920,
                bottom: 1080,
            },
            dpi: 96,
        };
        let w = 120;
        assert_eq!(
            compute_widget_x(&geom, w, TaskbarPosition::NearTray, None),
            1494
        );
        assert_eq!(compute_widget_x(&geom, w, TaskbarPosition::Left, None), 12);

        let (min_x, max_x) = custom_x_bounds(&geom.tray_rect, w, 1.0);
        assert_eq!((min_x, max_x), (8, 1792));
        assert_eq!(
            compute_widget_x(&geom, w, TaskbarPosition::Custom, Some(0.0)),
            min_x
        );
        assert_eq!(
            compute_widget_x(&geom, w, TaskbarPosition::Custom, Some(1.0)),
            max_x
        );
        assert_eq!(
            compute_widget_x(&geom, w, TaskbarPosition::Custom, Some(0.5)),
            900
        );

        let ratio = x_to_custom_ratio(900, min_x, max_x);
        assert!((ratio - 0.5).abs() < 1e-4);
    }
}
