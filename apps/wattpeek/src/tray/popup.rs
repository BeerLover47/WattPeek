use super::icons::{
    render_app_logo_charging_rgba, render_app_logo_low_rgba, render_app_logo_rgba,
    render_tray_logo_sized,
};
use super::windows::{resolve_tray_logo_state, TrayLogoState};
use crate::backend::DaemonBackend;
use crate::i18n;
use crate::taskbar_widget::{
    draw_battery_bar, draw_category_icon, draw_charging_bolt, draw_horizontal_divider, draw_text,
    format_item_percent, measure_text, present_layered_bitmap_opts, resolve_item_palette,
    sd_rounded_box, sd_segment, wide_null, Canvas, TextStyle, TextWeight,
};
use crate::ui::{flyout_theme_rgb, FlyoutThemeRgb};
use battmon_core::{ChargingState, DeviceBattery};
use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing::warn;
use windows_sys::Win32::Foundation::{
    FreeLibrary, HMODULE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, GetDC, GetMonitorInfoW, MonitorFromPoint, ReleaseDC, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleHandleW, GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE, VK_LBUTTON,
    VK_RBUTTON,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, GetForegroundWindow,
    GetWindowLongPtrW, KillTimer, LoadCursorW, PostMessageW, RegisterClassExW, SetCursor,
    SetForegroundWindow, SetTimer, SetWindowLongPtrW, ShowWindow, GWLP_USERDATA, HTCLIENT,
    IDC_ARROW, IDC_HAND, SW_HIDE, WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_DISPLAYCHANGE,
    WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCHITTEST,
    WM_SETCURSOR, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

const WM_MOUSELEAVE: u32 = 0x02A3;
pub(super) const WM_QUIT_APP: u32 = WM_APP + 6;
const TIMER_DISMISS_ID: usize = 91;
const TIMER_DISMISS_MS: u32 = 100;
const MAX_FLYOUT_DEVICES: usize = 8;
const MAX_FLYOUT_TEXT_CHARS: usize = 128;
const TOGGLE_DEBOUNCE: Duration = Duration::from_millis(120);
const FLYOUT_LOGICAL_WIDTH: f32 = 276.0;
const SHADOW_PAD_LOGICAL: f32 = 8.0;

type GetDpiForMonitorFn = unsafe extern "system" fn(*mut c_void, i32, *mut u32, *mut u32) -> i32;

struct ShcoreGuard {
    hmod: HMODULE,
    get_dpi: Option<GetDpiForMonitorFn>,
}

impl ShcoreGuard {
    fn load() -> Self {
        let name = wide_null("shcore.dll");
        unsafe {
            let hmod = LoadLibraryExW(name.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if hmod.is_null() {
                return Self {
                    hmod: null_mut(),
                    get_dpi: None,
                };
            }
            let get_dpi = GetProcAddress(hmod, c"GetDpiForMonitor".as_ptr().cast())
                .map(|p| std::mem::transmute::<_, GetDpiForMonitorFn>(p));
            Self { hmod, get_dpi }
        }
    }

    fn monitor_dpi(&self, hmon: *mut c_void) -> u32 {
        let Some(func) = self.get_dpi else {
            return 96;
        };
        let mut dx = 96u32;
        let mut dy = 96u32;
        if unsafe { func(hmon, 0, &mut dx, &mut dy) } == 0 && dx >= 96 {
            dx
        } else {
            96
        }
    }
}

impl Drop for ShcoreGuard {
    fn drop(&mut self) {
        if !self.hmod.is_null() {
            unsafe {
                FreeLibrary(self.hmod);
            }
        }
    }
}

thread_local! {
    static THREAD_SHCORE: RefCell<Option<ShcoreGuard>> = const { RefCell::new(None) };
}

pub(super) fn init_thread_resources() {
    THREAD_SHCORE.with(|cell| {
        if let Ok(mut g) = cell.try_borrow_mut() {
            if g.is_none() {
                *g = Some(ShcoreGuard::load());
            }
        }
    });
}

pub(super) fn release_thread_resources() {
    THREAD_SHCORE.with(|cell| {
        if let Ok(mut g) = cell.try_borrow_mut() {
            *g = None;
        }
    });
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PopupAnchor {
    pub x: i32,
    pub y: i32,
    pub icon_rect: Option<[i32; 4]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FlyoutAction {
    ToggleHud,
    ToggleOverlay,
    Quit,
}

#[derive(Clone, Copy, Debug)]
struct RowHit {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    action: FlyoutAction,
}

type LogoCacheKey = (TrayLogoState, bool, u32);
type CachedLogo = (LogoCacheKey, (Vec<u8>, u32, u32));

struct FlyoutState {
    backend: Arc<DaemonBackend>,
    visible: bool,
    suppress_next_rbutton_up: bool,
    last_hidden_at: Option<Instant>,
    anchor: PopupAnchor,
    hovered_idx: Option<usize>,
    pressed_idx: Option<usize>,
    tracking_leave: bool,
    rows: Vec<RowHit>,
    win_rect: (i32, i32, i32, i32),
    logo_cache: Option<CachedLogo>,
}

impl FlyoutState {
    fn new(backend: Arc<DaemonBackend>) -> Self {
        Self {
            backend,
            visible: false,
            suppress_next_rbutton_up: false,
            last_hidden_at: None,
            anchor: PopupAnchor {
                x: 0,
                y: 0,
                icon_rect: None,
            },
            hovered_idx: None,
            pressed_idx: None,
            tracking_leave: false,
            rows: Vec::new(),
            win_rect: (0, 0, 0, 0),
            logo_cache: None,
        }
    }
}

fn monitor_dpi_for_point(x: i32, y: i32) -> (RECT, RECT, u32) {
    let fallback_work = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };
    let fallback_mon = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    unsafe {
        let hmon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        if hmon.is_null() {
            return (fallback_work, fallback_mon, 96);
        }
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let (work, mon) = if GetMonitorInfoW(hmon, &mut mi) != 0 {
            (mi.rcWork, mi.rcMonitor)
        } else {
            (fallback_work, fallback_mon)
        };
        let dpi = THREAD_SHCORE.with(|cell| {
            cell.try_borrow()
                .ok()
                .and_then(|g| g.as_ref().map(|s| s.monitor_dpi(hmon)))
                .unwrap_or(96)
        });
        (work, mon, dpi)
    }
}

pub(super) fn compute_flyout_pos(
    anchor_pt: (i32, i32),
    icon_rect: Option<[i32; 4]>,
    work: RECT,
    monitor: RECT,
    width: i32,
    height: i32,
    scale: f32,
) -> (i32, i32) {
    let gap = (2.0 * scale).round() as i32;
    let margin = (2.0 * scale).round() as i32;
    let (ax, ay) = match icon_rect {
        Some([l, t, r, b]) if r > l && b > t => (
            l.saturating_add(r.saturating_sub(l) / 2),
            t.saturating_add(b.saturating_sub(t) / 2),
        ),
        _ => anchor_pt,
    };

    let bottom_tb = work.bottom < monitor.bottom.saturating_sub(2);
    let top_tb = work.top > monitor.top.saturating_add(2);
    let left_tb = work.left > monitor.left.saturating_add(2);
    let right_tb = work.right < monitor.right.saturating_sub(2);

    let (raw_x, raw_y) = if bottom_tb {
        (
            ax.saturating_sub(width / 2),
            work.bottom.saturating_sub(height).saturating_sub(gap),
        )
    } else if top_tb {
        (ax.saturating_sub(width / 2), work.top.saturating_add(gap))
    } else if left_tb {
        (work.left.saturating_add(gap), ay.saturating_sub(height / 2))
    } else if right_tb {
        (
            work.right.saturating_sub(width).saturating_sub(gap),
            ay.saturating_sub(height / 2),
        )
    } else if ay
        >= work
            .top
            .saturating_add(work.bottom.saturating_sub(work.top) / 2)
    {
        (
            ax.saturating_sub(width / 2),
            ay.saturating_sub(height).saturating_sub(gap),
        )
    } else {
        (ax.saturating_sub(width / 2), ay.saturating_add(gap))
    };

    let min_x = work.left.saturating_add(margin);
    let max_x = work
        .right
        .saturating_sub(width)
        .saturating_sub(margin)
        .max(min_x);
    let min_y = work.top.saturating_add(margin);
    let max_y = work
        .bottom
        .saturating_sub(height)
        .saturating_sub(margin)
        .max(min_y);
    (raw_x.clamp(min_x, max_x), raw_y.clamp(min_y, max_y))
}

fn hit_test_row(x: i32, y: i32, rows: &[RowHit]) -> Option<usize> {
    rows.iter()
        .position(|r| x >= r.x0 && x < r.x1 && y >= r.y0 && y < r.y1)
}

fn sanitize_label(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_control())
        .take(MAX_FLYOUT_TEXT_CHARS)
        .collect()
}

unsafe fn truncate_to_width(
    mem_dc: *mut c_void,
    style: TextStyle,
    text: &str,
    max_w: i32,
) -> (String, i32, i32) {
    if max_w <= 8 {
        return (String::new(), 0, 0);
    }
    let clean = sanitize_label(text);
    let (w, h) = measure_text(mem_dc, style, &clean);
    if w <= max_w {
        return (clean, w, h);
    }
    let (ell_w, ell_h) = measure_text(mem_dc, style, "…");
    if ell_w > max_w {
        return (String::new(), 0, ell_h);
    }
    let chars: Vec<char> = clean.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    let mut best = ("…".to_string(), ell_w, ell_h);
    while lo <= hi {
        let mid = (lo + hi) / 2;
        let mut candidate: String = chars[..mid].iter().collect();
        candidate.push('…');
        let (cw, ch) = measure_text(mem_dc, style, &candidate);
        if cw <= max_w {
            best = (candidate, cw, ch);
            lo = mid + 1;
        } else if mid == 0 {
            break;
        } else {
            hi = mid - 1;
        }
    }
    best
}

fn draw_rounded_rect(
    canvas: &mut Canvas<'_>,
    rect: (i32, i32, i32, i32),
    radius: f32,
    fill: [u8; 3],
    fill_alpha: f32,
) {
    let (x0, y0, w, h) = rect;
    let cx = x0 as f32 + w as f32 * 0.5;
    let cy = y0 as f32 + h as f32 * 0.5;
    let hx = (w as f32 * 0.5).max(1.0);
    let hy = (h as f32 * 0.5).max(1.0);
    let r = radius.min(hx).min(hy).max(0.0);
    let min_x = (x0 - 1).max(0);
    let max_x = (x0 + w + 1).min(canvas.width as i32);
    let min_y = (y0 - 1).max(0);
    let max_y = (y0 + h + 1).min(canvas.height as i32);

    for y in min_y..max_y {
        let py = y as f32 + 0.5;
        for x in min_x..max_x {
            let px = x as f32 + 0.5;
            let d = sd_rounded_box(px, py, cx, cy, hx, hy, r);
            if fill_alpha > 0.001 {
                let cov = (0.5 - d).clamp(0.0, 1.0) * fill_alpha;
                if cov > 0.001 {
                    canvas.blend(x, y, fill, cov);
                }
            }
        }
    }
}

fn draw_card_with_shadow(
    canvas: &mut Canvas<'_>,
    rect: (i32, i32, i32, i32),
    radius: f32,
    theme: FlyoutThemeRgb,
    scale: f32,
) {
    let (card_x, card_y, card_w, card_h) = rect;
    let cx = card_x as f32 + card_w as f32 * 0.5;
    let cy = card_y as f32 + card_h as f32 * 0.5;
    let hx = (card_w as f32 * 0.5).max(2.0);
    let hy = (card_h as f32 * 0.5).max(2.0);
    let shadow_spread = (7.0 * scale).max(4.0);
    let shadow_y = (2.0 * scale).max(1.0);
    let max_shadow_alpha = if theme.is_light { 0.16 } else { 0.42 };
    let border_w = (1.0 * scale).max(1.0);

    for y in 0..canvas.height {
        let py = y as f32 + 0.5;
        for x in 0..canvas.width {
            let px = x as f32 + 0.5;
            let ds = sd_rounded_box(px, py - shadow_y, cx, cy, hx, hy, radius);
            if ds > -1.0 && ds < shadow_spread {
                let t = (1.0 - ds.max(0.0) / shadow_spread).clamp(0.0, 1.0);
                let sa = t * t * max_shadow_alpha;
                if sa > 0.002 {
                    canvas.blend(x as i32, y as i32, [0, 0, 0], sa);
                }
            }
            let d = sd_rounded_box(px, py, cx, cy, hx, hy, radius);
            let fill_cov = (0.5 - d).clamp(0.0, 1.0);
            if fill_cov > 0.001 {
                canvas.blend(x as i32, y as i32, theme.shell, fill_cov);
            }
            let border_cov = (border_w * 0.5 + 0.5 - d.abs()).clamp(0.0, 1.0) * 0.95;
            if border_cov > 0.001 {
                canvas.blend(x as i32, y as i32, theme.border, border_cov);
            }
        }
    }
}

fn composite_rgba_icon(canvas: &mut Canvas<'_>, rgba: &[u8], w: u32, h: u32, ox: i32, oy: i32) {
    let expected = (w as usize)
        .checked_mul(h as usize)
        .and_then(|n| n.checked_mul(4));
    if Some(rgba.len()) != expected {
        return;
    }
    for y in 0..h {
        for x in 0..w {
            let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
            let a = rgba[idx + 3] as f32 / 255.0;
            if a > 0.004 {
                canvas.blend(
                    ox + x as i32,
                    oy + y as i32,
                    [rgba[idx], rgba[idx + 1], rgba[idx + 2]],
                    a,
                );
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FlyoutIcon {
    Window,
    MiniBar,
    Exit,
}

fn eval_flyout_icon(icon: FlyoutIcon, px: f32, py: f32, aa: f32) -> f32 {
    let min_hw = 0.54 * aa;
    let edge = (aa * 0.72).max(0.55);
    let stroke = |d: f32, half_w: f32| -> f32 {
        let hw = half_w.max(min_hw);
        ((hw + edge * 0.5 - d) / edge).clamp(0.0, 1.0)
    };
    match icon {
        FlyoutIcon::Window => {
            let frame = sd_rounded_box(px, py, 12.0, 12.0, 7.6, 6.2, 2.0).abs();
            let bar = sd_segment(px, py, 4.6, 9.0, 19.4, 9.0);
            stroke(frame, 0.95).max(stroke(bar, 0.85))
        }
        FlyoutIcon::MiniBar => {
            let pill = sd_rounded_box(px, py, 12.0, 12.0, 8.2, 4.8, 2.6).abs();
            let d1 = sd_segment(px, py, 7.2, 12.0, 10.6, 12.0);
            let d2 = sd_segment(px, py, 13.4, 12.0, 16.8, 12.0);
            stroke(pill, 0.95)
                .max(stroke(d1, 0.95))
                .max(stroke(d2, 0.95))
        }
        FlyoutIcon::Exit => {
            let door_v = sd_segment(px, py, 5.2, 5.4, 5.2, 18.6);
            let door_t = sd_segment(px, py, 5.2, 5.4, 11.4, 5.4);
            let door_b = sd_segment(px, py, 5.2, 18.6, 11.4, 18.6);
            let shaft = sd_segment(px, py, 10.2, 12.0, 18.8, 12.0);
            let tip_u = sd_segment(px, py, 15.2, 8.6, 18.8, 12.0);
            let tip_d = sd_segment(px, py, 15.2, 15.4, 18.8, 12.0);
            let d = door_v
                .min(door_t)
                .min(door_b)
                .min(shaft)
                .min(tip_u)
                .min(tip_d);
            stroke(d, 0.95)
        }
    }
}

fn draw_flyout_icon(
    canvas: &mut Canvas<'_>,
    origin: (i32, i32),
    icon_size: i32,
    icon: FlyoutIcon,
    fg: [u8; 3],
    alpha: f32,
) {
    let size_f = icon_size.max(8) as f32;
    let aa = (24.0 / size_f).max(0.8);
    for iy in 0..icon_size {
        for ix in 0..icon_size {
            let px = (ix as f32 + 0.5) * (24.0 / size_f);
            let py = (iy as f32 + 0.5) * (24.0 / size_f);
            let cov = eval_flyout_icon(icon, px, py, aa) * alpha;
            if cov > 0.001 {
                canvas.blend(origin.0 + ix, origin.1 + iy, fg, cov);
            }
        }
    }
}

fn draw_dot(canvas: &mut Canvas<'_>, cx: f32, cy: f32, radius: f32, fg: [u8; 3]) {
    let y0 = (cy - radius - 1.5).floor() as i32;
    let y1 = (cy + radius + 1.5).ceil() as i32;
    let x0 = (cx - radius - 1.5).floor() as i32;
    let x1 = (cx + radius + 1.5).ceil() as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) - radius;
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov > 0.001 {
                canvas.blend(x, y, fg, cov);
            }
        }
    }
}

fn format_sub_batteries(dev: &DeviceBattery) -> Option<String> {
    if dev.charging == ChargingState::Charging || dev.sub_batteries.is_empty() {
        return None;
    }
    let mut parts: Vec<String> = dev
        .sub_batteries
        .iter()
        .take(3)
        .map(|sb| format!("{} {}%", sanitize_label(&sb.label), sb.percent.min(100)))
        .collect();
    if dev.sub_batteries.len() > 3 {
        parts.push("…".to_string());
    }
    let s = parts.join(" · ");
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

struct RenderedFlyout {
    rows: Vec<RowHit>,
    win_rect: (i32, i32, i32, i32),
    logo_cache: CachedLogo,
}

fn render_flyout(
    hwnd: HWND,
    backend: &DaemonBackend,
    anchor: PopupAnchor,
    hovered_idx: Option<usize>,
    show_topmost: bool,
    existing_logo: Option<&CachedLogo>,
) -> Option<RenderedFlyout> {
    let snap = backend.snapshot();
    let cfg = &snap.config;
    let lang = cfg.language;
    let theme = flyout_theme_rgb(cfg.theme);
    let (work, mon, dpi) = monitor_dpi_for_point(anchor.x, anchor.y);
    let scale = (dpi as f32 / 96.0).clamp(1.0, 3.0);

    let shadow = (SHADOW_PAD_LOGICAL * scale).round() as i32;
    let card_w = (FLYOUT_LOGICAL_WIDTH * scale).round() as i32;
    let div_pad_x = (12.0 * scale).round() as i32;
    let div_x = shadow + div_pad_x;
    let div_w = (card_w - div_pad_x * 2).max(120);
    let pad_top = (8.0 * scale).round() as i32;
    let pad_bot = (6.0 * scale).round() as i32;
    let row_x = shadow + (6.0 * scale).round() as i32;
    let row_w = (card_w - (12.0 * scale).round() as i32).max(120);
    let row_pad_x = (8.0 * scale).round() as i32;
    let content_x = row_x + row_pad_x;
    let content_w = (row_w - row_pad_x * 2).max(40);
    let icon_sz = (13.0 * scale).round() as i32;
    let icon_text_gap = (8.0 * scale).round() as i32;
    let text_col_x = content_x + icon_sz + icon_text_gap;

    let header_h = (26.0 * scale).round() as i32;
    let div_gap = (5.0 * scale).round() as i32;
    let action_h = (28.0 * scale).round() as i32;
    let action_gap = (2.0 * scale).round() as i32;
    let dev_gap = (6.0 * scale).round() as i32;
    let empty_h = (36.0 * scale).round() as i32;
    let more_h = (20.0 * scale).round() as i32;

    let all_visible_devs: Vec<&DeviceBattery> = snap
        .devices
        .iter()
        .filter(|d| !d.hidden && !d.sleeping)
        .collect();
    let total_visible = all_visible_devs.len();

    let fixed_chrome_h = pad_top
        + header_h
        + div_gap
        + 1
        + div_gap
        + div_gap
        + 1
        + div_gap
        + action_h * 2
        + action_gap
        + div_gap
        + 1
        + div_gap
        + action_h
        + pad_bot
        + shadow * 2;
    let work_h = work.bottom.saturating_sub(work.top);
    let avail_devs_h = work_h
        .saturating_sub(fixed_chrome_h)
        .saturating_sub((16.0 * scale).round() as i32)
        .max(empty_h);

    let mut visible_devs: Vec<&DeviceBattery> = Vec::new();
    let mut dev_heights: Vec<i32> = Vec::new();
    let mut used_h = 0i32;
    for (i, d) in all_visible_devs.iter().take(MAX_FLYOUT_DEVICES).enumerate() {
        let h = if format_sub_batteries(d).is_some() {
            (47.0 * scale).round() as i32
        } else {
            (34.0 * scale).round() as i32
        };
        let extra_gap = if i > 0 { dev_gap } else { 0 };
        let reserve_more = if i + 1 < total_visible { more_h } else { 0 };
        if !visible_devs.is_empty() && used_h + extra_gap + h + reserve_more > avail_devs_h {
            break;
        }
        visible_devs.push(*d);
        dev_heights.push(h);
        used_h += extra_gap + h;
    }
    let overflow_devs = total_visible.saturating_sub(visible_devs.len());

    let devs_section_h = if visible_devs.is_empty() {
        empty_h
    } else {
        used_h + if overflow_devs > 0 { more_h } else { 0 }
    };

    let card_h = (fixed_chrome_h - shadow * 2) + devs_section_h;
    let win_w = card_w.saturating_add(shadow * 2);
    let win_h = card_h.saturating_add(shadow * 2);
    if win_w <= 0 || win_h <= 0 || win_w > 2048 || win_h > 2048 {
        return None;
    }
    let byte_len = (win_w as usize)
        .checked_mul(win_h as usize)
        .and_then(|n| n.checked_mul(4))?;

    let logo_sz = (16.0 * scale).round().clamp(12.0, 48.0) as u32;
    let logo_state = resolve_tray_logo_state(&snap.devices, cfg.low_threshold);
    let logo_key: LogoCacheKey = (logo_state, theme.is_light, logo_sz);
    let logo_cache: CachedLogo = if let Some((k, v)) = existing_logo.filter(|(k, _)| *k == logo_key)
    {
        (*k, v.clone())
    } else {
        let (raw_rgba, rw, rh) = match logo_state {
            TrayLogoState::Normal => render_app_logo_rgba(theme.is_light),
            TrayLogoState::Charging => render_app_logo_charging_rgba(theme.is_light),
            TrayLogoState::LowBattery => render_app_logo_low_rgba(theme.is_light),
        };
        (logo_key, render_tray_logo_sized(&raw_rgba, rw, rh, logo_sz))
    };

    let mut pixels = vec![0u8; byte_len];
    let mut rows: Vec<RowHit> = Vec::with_capacity(3);

    unsafe {
        let screen_dc = GetDC(null_mut());
        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.is_null() {
            if !screen_dc.is_null() {
                ReleaseDC(null_mut(), screen_dc);
            }
            return None;
        }

        let font_title = TextStyle {
            px: 14.0 * scale,
            weight: TextWeight::SemiBold,
        };
        let font_body = TextStyle {
            px: 13.5 * scale,
            weight: TextWeight::Regular,
        };
        let font_small = TextStyle {
            px: 11.5 * scale,
            weight: TextWeight::Regular,
        };
        let font_pct = TextStyle {
            px: 12.5 * scale,
            weight: TextWeight::SemiBold,
        };

        {
            let mut canvas = Canvas {
                pixels: &mut pixels,
                width: win_w as usize,
                height: win_h as usize,
            };
            draw_card_with_shadow(
                &mut canvas,
                (shadow, shadow, card_w, card_h),
                11.0 * scale,
                theme,
                scale,
            );

            let mut cur_y = shadow + pad_top;

            // Header: Raiju logo + "WattPeek" + version.
            let (ref logo_rgba, lw, lh) = logo_cache.1;
            let logo_x = content_x - (1.0 * scale).round() as i32;
            let logo_y = cur_y + (header_h - lh as i32) / 2;
            composite_rgba_icon(&mut canvas, logo_rgba, lw, lh, logo_x, logo_y);

            let title = "WattPeek";
            let (tw, th) = measure_text(mem_dc, font_title, title);
            draw_text(
                &mut canvas,
                screen_dc,
                font_title,
                title,
                (text_col_x, cur_y + (header_h - th) / 2),
                (tw, th),
                theme.text,
            );

            let ver = format!("v{}", env!("CARGO_PKG_VERSION"));
            let (vw, vh) = measure_text(mem_dc, font_small, &ver);
            draw_text(
                &mut canvas,
                screen_dc,
                font_small,
                &ver,
                (content_x + content_w - vw, cur_y + (header_h - vh) / 2),
                (vw, vh),
                theme.muted,
            );

            cur_y += header_h + div_gap;
            draw_horizontal_divider(&mut canvas, div_x, cur_y, div_w, theme.border, 0.75);
            cur_y += 1 + div_gap;

            // Devices section.
            let bolt_w = (7.0 * scale).round() as i32;
            let bolt_h = (10.0 * scale).round() as i32;
            let bolt_gap = (2.0 * scale).round() as i32;
            let bar_h = (4.0 * scale).round().max(3.0) as i32;
            let item_rad = 7.0 * scale;

            if visible_devs.is_empty() {
                let empty_label = i18n::tray_no_devices_found(lang);
                let (ew, eh) = measure_text(mem_dc, font_body, empty_label);
                draw_text(
                    &mut canvas,
                    screen_dc,
                    font_body,
                    empty_label,
                    (shadow + (card_w - ew) / 2, cur_y + (empty_h - eh) / 2),
                    (ew, eh),
                    theme.muted,
                );
                cur_y += empty_h;
            } else {
                for (i, dev) in visible_devs.iter().enumerate() {
                    let row_h = dev_heights[i];

                    let pct = dev.percent.map(|p| p.min(100));
                    let pal = resolve_item_palette(
                        pct.unwrap_or(50),
                        dev.charging,
                        theme.is_light,
                        cfg.low_threshold,
                    );
                    let pct_color = if pct.is_none() && dev.charging != ChargingState::Charging {
                        theme.muted
                    } else {
                        pal.text_fg
                    };
                    let pct_text = format_item_percent(pct);
                    let (pw, ph) = measure_text(mem_dc, font_pct, &pct_text);
                    let has_bolt = dev.charging == ChargingState::Charging;
                    let right_reserve = pw + if has_bolt { bolt_gap + bolt_w } else { 0 };

                    let max_name_w = (content_x + content_w
                        - right_reserve
                        - (8.0 * scale).round() as i32
                        - text_col_x)
                        .max(20);
                    let (short_name, nw, nh) =
                        truncate_to_width(mem_dc, font_body, dev.display_name(), max_name_w);

                    let top_y = cur_y + (4.0 * scale).round() as i32;
                    let top_h = ph.max(nh).max(icon_sz);

                    draw_category_icon(
                        &mut canvas,
                        (content_x, top_y + (top_h - icon_sz) / 2),
                        icon_sz,
                        dev.category,
                        theme.muted,
                        0.85,
                    );

                    draw_text(
                        &mut canvas,
                        screen_dc,
                        font_body,
                        &short_name,
                        (text_col_x, top_y + (top_h - nh) / 2),
                        (nw, nh),
                        theme.text,
                    );

                    let pct_x = content_x + content_w - right_reserve;
                    draw_text(
                        &mut canvas,
                        screen_dc,
                        font_pct,
                        &pct_text,
                        (pct_x, top_y + (top_h - ph) / 2),
                        (pw, ph),
                        pct_color,
                    );
                    if has_bolt {
                        draw_charging_bolt(
                            &mut canvas,
                            (pct_x + pw + bolt_gap, top_y + (top_h - bolt_h) / 2),
                            (bolt_w, bolt_h),
                            pal.bolt_fg,
                        );
                    }

                    let mut bar_y = top_y + top_h + (5.0 * scale).round() as i32;
                    if let Some(sub_text) = format_sub_batteries(dev) {
                        let (sub_short, sw, sh) =
                            truncate_to_width(mem_dc, font_small, &sub_text, content_w);
                        draw_text(
                            &mut canvas,
                            screen_dc,
                            font_small,
                            &sub_short,
                            (content_x, top_y + top_h + (1.0 * scale).round() as i32),
                            (sw, sh),
                            theme.muted,
                        );
                        bar_y = top_y + top_h + sh + (4.0 * scale).round() as i32;
                    }

                    draw_battery_bar(
                        &mut canvas,
                        content_x,
                        bar_y,
                        content_w,
                        bar_h,
                        pct.unwrap_or(0),
                        theme.bar_track,
                        0.95,
                        if pct.is_some() {
                            pal.bar_fg
                        } else {
                            theme.bar_track
                        },
                    );

                    cur_y += row_h
                        + if i + 1 < visible_devs.len() {
                            dev_gap
                        } else {
                            0
                        };
                }

                if overflow_devs > 0 {
                    let more_text = format!("+{overflow_devs}…");
                    let (mw, mh) = measure_text(mem_dc, font_small, &more_text);
                    draw_text(
                        &mut canvas,
                        screen_dc,
                        font_small,
                        &more_text,
                        (shadow + (card_w - mw) / 2, cur_y + (more_h - mh) / 2),
                        (mw, mh),
                        theme.muted,
                    );
                    cur_y += more_h;
                }
            }

            cur_y += div_gap;
            draw_horizontal_divider(&mut canvas, div_x, cur_y, div_w, theme.border, 0.75);
            cur_y += 1 + div_gap;

            // Actions section.
            let hud_label = if backend.is_hud_open() {
                i18n::tray_hide_to_tray(lang)
            } else {
                i18n::tray_show_window(lang)
            };
            let overlay_label = if cfg.mini_mode {
                i18n::tray_hide_overlay(lang)
            } else {
                i18n::tray_show_overlay(lang)
            };
            let exit_label = i18n::tray_exit(lang);

            let main_actions = [
                (
                    hud_label,
                    FlyoutAction::ToggleHud,
                    FlyoutIcon::Window,
                    false,
                ),
                (
                    overlay_label,
                    FlyoutAction::ToggleOverlay,
                    FlyoutIcon::MiniBar,
                    cfg.mini_mode,
                ),
            ];
            for (i, (label, action, icon, dot_on)) in main_actions.into_iter().enumerate() {
                let row_idx = rows.len();
                let hovered = hovered_idx == Some(row_idx);
                if hovered {
                    draw_rounded_rect(
                        &mut canvas,
                        (row_x, cur_y, row_w, action_h),
                        item_rad,
                        theme.card_hover,
                        1.0,
                    );
                }
                let (icon_fg, icon_alpha) = if dot_on {
                    (theme.primary, 0.95)
                } else if hovered {
                    (theme.text, 0.95)
                } else {
                    (theme.muted, 0.85)
                };
                draw_flyout_icon(
                    &mut canvas,
                    (content_x, cur_y + (action_h - icon_sz) / 2),
                    icon_sz,
                    icon,
                    icon_fg,
                    icon_alpha,
                );
                let (lw, lh) = measure_text(mem_dc, font_body, label);
                draw_text(
                    &mut canvas,
                    screen_dc,
                    font_body,
                    label,
                    (text_col_x, cur_y + (action_h - lh) / 2),
                    (lw, lh),
                    theme.text,
                );
                if dot_on {
                    draw_dot(
                        &mut canvas,
                        (content_x + content_w) as f32 - 4.0 * scale,
                        cur_y as f32 + action_h as f32 * 0.5,
                        3.5 * scale,
                        theme.primary,
                    );
                }
                rows.push(RowHit {
                    x0: row_x,
                    y0: cur_y,
                    x1: row_x + row_w,
                    y1: cur_y + action_h,
                    action,
                });
                cur_y += action_h
                    + if i + 1 < main_actions.len() {
                        action_gap
                    } else {
                        0
                    };
            }

            cur_y += div_gap;
            draw_horizontal_divider(&mut canvas, div_x, cur_y, div_w, theme.border, 0.75);
            cur_y += 1 + div_gap;

            // Exit row with calm destructive crimson hierarchy.
            let exit_idx = rows.len();
            let exit_hovered = hovered_idx == Some(exit_idx);
            let exit_hover_bg = if theme.is_light {
                [254, 226, 226]
            } else {
                [74, 34, 44]
            };
            let exit_fg = if exit_hovered {
                if theme.is_light {
                    [153, 27, 27]
                } else {
                    [253, 164, 175]
                }
            } else if theme.is_light {
                [185, 38, 46]
            } else {
                [240, 134, 148]
            };
            let exit_icon_alpha = if exit_hovered { 1.0 } else { 0.90 };
            if exit_hovered {
                draw_rounded_rect(
                    &mut canvas,
                    (row_x, cur_y, row_w, action_h),
                    item_rad,
                    exit_hover_bg,
                    1.0,
                );
            }
            draw_flyout_icon(
                &mut canvas,
                (content_x, cur_y + (action_h - icon_sz) / 2),
                icon_sz,
                FlyoutIcon::Exit,
                exit_fg,
                exit_icon_alpha,
            );
            let (ew, eh) = measure_text(mem_dc, font_body, exit_label);
            draw_text(
                &mut canvas,
                screen_dc,
                font_body,
                exit_label,
                (text_col_x, cur_y + (action_h - eh) / 2),
                (ew, eh),
                exit_fg,
            );
            rows.push(RowHit {
                x0: row_x,
                y0: cur_y,
                x1: row_x + row_w,
                y1: cur_y + action_h,
                action: FlyoutAction::Quit,
            });
        }

        let (x, y) = compute_flyout_pos(
            (anchor.x, anchor.y),
            anchor.icon_rect,
            work,
            mon,
            win_w,
            win_h,
            scale,
        );
        // Never activate synchronously inside SetWindowPos; caller activates explicitly after state update.
        let rect = present_layered_bitmap_opts(
            hwnd,
            mem_dc,
            win_w,
            win_h,
            x,
            y,
            &pixels,
            false,
            show_topmost,
        );

        DeleteDC(mem_dc);
        if !screen_dc.is_null() {
            ReleaseDC(null_mut(), screen_dc);
        }

        rect.map(|r| RenderedFlyout {
            rows,
            win_rect: r,
            logo_cache,
        })
    }
}

fn hide_flyout(cell: &RefCell<FlyoutState>, hwnd: HWND) {
    let was_visible = if let Ok(mut st) = cell.try_borrow_mut() {
        let prev = st.visible;
        st.visible = false;
        st.hovered_idx = None;
        st.pressed_idx = None;
        st.tracking_leave = false;
        if prev {
            st.last_hidden_at = Some(Instant::now());
        }
        prev
    } else {
        false
    };
    if was_visible {
        unsafe {
            KillTimer(hwnd, TIMER_DISMISS_ID);
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}

pub(super) fn on_rbutton_down(hwnd: HWND) {
    let state_ptr =
        unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<FlyoutState> };
    let Some(cell) = (unsafe { state_ptr.as_ref() }) else {
        return;
    };
    let is_vis = cell.try_borrow().is_ok_and(|st| st.visible);
    if is_vis {
        if let Ok(mut st) = cell.try_borrow_mut() {
            st.suppress_next_rbutton_up = true;
        }
        hide_flyout(cell, hwnd);
    }
}

pub(super) fn open_flyout_at(hwnd: HWND, anchor: PopupAnchor) {
    let state_ptr =
        unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<FlyoutState> };
    let Some(cell) = (unsafe { state_ptr.as_ref() }) else {
        return;
    };

    let (should_open, backend, logo_cache) = match cell.try_borrow_mut() {
        Ok(mut st) => {
            if st.suppress_next_rbutton_up {
                st.suppress_next_rbutton_up = false;
                if st
                    .last_hidden_at
                    .is_some_and(|t| t.elapsed() < Duration::from_millis(1500))
                {
                    return;
                }
            }
            if st.visible {
                (false, st.backend.clone(), None)
            } else if st
                .last_hidden_at
                .is_some_and(|t| t.elapsed() < TOGGLE_DEBOUNCE)
            {
                return;
            } else {
                // Mark visible ahead of SetWindowPos so a synchronous WA_INACTIVE hides cleanly.
                st.visible = true;
                st.anchor = anchor;
                st.hovered_idx = None;
                st.pressed_idx = None;
                (true, st.backend.clone(), st.logo_cache.clone())
            }
        }
        Err(_) => return,
    };

    if !should_open {
        hide_flyout(cell, hwnd);
        return;
    }

    let rendered = render_flyout(hwnd, &backend, anchor, None, true, logo_cache.as_ref());
    if let Some(res) = rendered {
        let still_visible = if let Ok(mut st) = cell.try_borrow_mut() {
            st.rows = res.rows;
            st.win_rect = res.win_rect;
            st.logo_cache = Some(res.logo_cache);
            st.visible
        } else {
            false
        };
        if still_visible {
            unsafe {
                let _ = SetForegroundWindow(hwnd);
                SetTimer(hwnd, TIMER_DISMISS_ID, TIMER_DISMISS_MS, None);
            }
        }
    } else {
        hide_flyout(cell, hwnd);
    }
}

pub(super) fn hide_flyout_hwnd(hwnd: HWND) {
    let state_ptr =
        unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<FlyoutState> };
    if let Some(cell) = unsafe { state_ptr.as_ref() } {
        hide_flyout(cell, hwnd);
    }
}

pub(super) fn refresh_flyout_if_visible(hwnd: HWND) {
    let state_ptr =
        unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<FlyoutState> };
    let Some(cell) = (unsafe { state_ptr.as_ref() }) else {
        return;
    };
    let (visible, backend, anchor, hovered, logo_cache) = match cell.try_borrow() {
        Ok(st) => (
            st.visible,
            st.backend.clone(),
            st.anchor,
            st.hovered_idx,
            st.logo_cache.clone(),
        ),
        Err(_) => return,
    };
    if !visible {
        return;
    }
    if let Some(res) = render_flyout(hwnd, &backend, anchor, hovered, false, logo_cache.as_ref()) {
        if let Ok(mut st) = cell.try_borrow_mut() {
            st.rows = res.rows;
            st.win_rect = res.win_rect;
            st.logo_cache = Some(res.logo_cache);
        }
    }
}

unsafe extern "system" fn flyout_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<FlyoutState>;
    match msg {
        WM_ERASEBKGND => 1,
        WM_DISPLAYCHANGE => {
            if let Some(cell) = state_ptr.as_ref() {
                if let Ok(st) = cell.try_borrow() {
                    st.backend.wake_tray();
                }
            }
            0
        }
        WM_SETTINGCHANGE if crate::taskbar_widget::is_relevant_setting_change(wparam) => {
            if let Some(cell) = state_ptr.as_ref() {
                if let Ok(st) = cell.try_borrow() {
                    st.backend.wake_tray();
                }
            }
            0
        }
        WM_NCHITTEST => HTCLIENT as isize,
        WM_SETCURSOR => {
            let over_action = state_ptr
                .as_ref()
                .and_then(|cell| cell.try_borrow().ok())
                .filter(|st| st.visible)
                .is_some_and(|st| {
                    let mut pt = POINT { x: 0, y: 0 };
                    if GetCursorPos(&mut pt) != 0 {
                        let lx = pt.x.saturating_sub(st.win_rect.0);
                        let ly = pt.y.saturating_sub(st.win_rect.1);
                        hit_test_row(lx, ly, &st.rows).is_some()
                    } else {
                        st.hovered_idx.is_some()
                    }
                });
            let cursor_id = if over_action { IDC_HAND } else { IDC_ARROW };
            let cursor = LoadCursorW(null_mut(), cursor_id);
            if !cursor.is_null() {
                SetCursor(cursor);
                return 1;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_TIMER if wparam == TIMER_DISMISS_ID => {
            if let Some(cell) = state_ptr.as_ref() {
                let win_rect = cell
                    .try_borrow()
                    .ok()
                    .filter(|s| s.visible)
                    .map(|s| s.win_rect);
                if let Some((rx, ry, rw, rh)) = win_rect {
                    let fg = GetForegroundWindow();
                    let lmb = (GetAsyncKeyState(VK_LBUTTON as i32) as u16) & 0x8000 != 0;
                    let rmb = (GetAsyncKeyState(VK_RBUTTON as i32) as u16) & 0x8000 != 0;
                    let mut outside_click = false;
                    if lmb || rmb {
                        let mut pt = POINT { x: 0, y: 0 };
                        if GetCursorPos(&mut pt) != 0 {
                            let inside = pt.x >= rx
                                && pt.x < rx.saturating_add(rw)
                                && pt.y >= ry
                                && pt.y < ry.saturating_add(rh);
                            outside_click = !inside;
                        }
                    }
                    if fg != hwnd || outside_click {
                        hide_flyout(cell, hwnd);
                    }
                } else {
                    KillTimer(hwnd, TIMER_DISMISS_ID);
                }
            }
            0
        }
        WM_ACTIVATE => {
            if (wparam & 0xFFFF) == WA_INACTIVE as usize {
                if let Some(cell) = state_ptr.as_ref() {
                    hide_flyout(cell, hwnd);
                }
            }
            0
        }
        WM_KEYDOWN => {
            if wparam == VK_ESCAPE as usize {
                if let Some(cell) = state_ptr.as_ref() {
                    hide_flyout(cell, hwnd);
                }
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEMOVE => {
            if let Some(cell) = state_ptr.as_ref() {
                let x = (lparam & 0xFFFF) as u16 as i16 as i32;
                let y = ((lparam >> 16) & 0xFFFF) as u16 as i16 as i32;
                let rerender = if let Ok(mut st) = cell.try_borrow_mut() {
                    if !st.tracking_leave {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        if TrackMouseEvent(&mut tme) != 0 {
                            st.tracking_leave = true;
                        }
                    }
                    let next = hit_test_row(x, y, &st.rows);
                    if st.hovered_idx != next && st.visible {
                        st.hovered_idx = next;
                        Some((st.backend.clone(), st.anchor, next, st.logo_cache.clone()))
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some((backend, anchor, hovered, logo_cache)) = rerender {
                    if let Some(res) =
                        render_flyout(hwnd, &backend, anchor, hovered, false, logo_cache.as_ref())
                    {
                        if let Ok(mut st) = cell.try_borrow_mut() {
                            st.rows = res.rows;
                            st.win_rect = res.win_rect;
                            st.logo_cache = Some(res.logo_cache);
                        }
                    }
                }
            }
            0
        }
        WM_MOUSELEAVE => {
            if let Some(cell) = state_ptr.as_ref() {
                let rerender = if let Ok(mut st) = cell.try_borrow_mut() {
                    st.tracking_leave = false;
                    st.pressed_idx = None;
                    if st.hovered_idx.is_some() && st.visible {
                        st.hovered_idx = None;
                        Some((st.backend.clone(), st.anchor, st.logo_cache.clone()))
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some((backend, anchor, logo_cache)) = rerender {
                    if let Some(res) =
                        render_flyout(hwnd, &backend, anchor, None, false, logo_cache.as_ref())
                    {
                        if let Ok(mut st) = cell.try_borrow_mut() {
                            st.rows = res.rows;
                            st.win_rect = res.win_rect;
                            st.logo_cache = Some(res.logo_cache);
                        }
                    }
                }
            }
            0
        }
        WM_LBUTTONDOWN => {
            if let Some(cell) = state_ptr.as_ref() {
                let x = (lparam & 0xFFFF) as u16 as i16 as i32;
                let y = ((lparam >> 16) & 0xFFFF) as u16 as i16 as i32;
                if let Ok(mut st) = cell.try_borrow_mut() {
                    st.pressed_idx = if st.visible {
                        hit_test_row(x, y, &st.rows)
                    } else {
                        None
                    };
                }
            }
            0
        }
        WM_LBUTTONUP => {
            if let Some(cell) = state_ptr.as_ref() {
                let x = (lparam & 0xFFFF) as u16 as i16 as i32;
                let y = ((lparam >> 16) & 0xFFFF) as u16 as i16 as i32;
                let hit = cell.try_borrow_mut().ok().and_then(|mut st| {
                    let pressed = st.pressed_idx.take();
                    if !st.visible {
                        return None;
                    }
                    let idx = hit_test_row(x, y, &st.rows)?;
                    if pressed != Some(idx) {
                        return None;
                    }
                    Some((st.rows[idx].action, st.backend.clone()))
                });
                if let Some((action, backend)) = hit {
                    hide_flyout(cell, hwnd);
                    match action {
                        FlyoutAction::ToggleHud => backend.toggle_hud(),
                        FlyoutAction::ToggleOverlay => backend.toggle_overlay(),
                        FlyoutAction::Quit => {
                            // Post to tray message loop so Drop runs NIM_DELETE before exiting.
                            PostMessageW(hwnd, WM_QUIT_APP, 0, 0);
                        }
                    }
                }
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub(super) struct TrayFlyoutWindow {
    pub hwnd: HWND,
    state_ptr: *mut RefCell<FlyoutState>,
}

impl TrayFlyoutWindow {
    pub(super) fn create(backend: Arc<DaemonBackend>) -> Option<Self> {
        unsafe {
            let class_name = wide_null("WattPeekTrayFlyout");
            let hinstance = GetModuleHandleW(null());
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(flyout_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: null_mut(),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: class_name.as_ptr(),
                hIconSm: null_mut(),
            };
            RegisterClassExW(&wc);

            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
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
                warn!("Failed to create WattPeekTrayFlyout window");
                return None;
            }
            let state_ptr = Box::into_raw(Box::new(RefCell::new(FlyoutState::new(backend))));
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
            Some(Self { hwnd, state_ptr })
        }
    }
}

impl Drop for TrayFlyoutWindow {
    fn drop(&mut self) {
        unsafe {
            KillTimer(self.hwnd, TIMER_DISMISS_ID);
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            DestroyWindow(self.hwnd);
            drop(Box::from_raw(self.state_ptr));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_flyout_pos_anchors_cleanly_on_all_edges_and_negative_monitors() {
        let mon = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let work_bot = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        };
        let (x, y) = compute_flyout_pos(
            (1780, 1056),
            Some([1770, 1044, 1794, 1068]),
            work_bot,
            mon,
            292,
            260,
            1.0,
        );
        // Right clamped to 1920 - 292 - 2 = 1626, sits 2px above work.bottom (1032 - 260 - 2 = 770).
        assert_eq!((x, y), (1626, 770));

        // Negative-coord secondary monitor with top taskbar.
        let neg_mon = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        };
        let neg_work_top = RECT {
            left: -1920,
            top: 48,
            right: 0,
            bottom: 1080,
        };
        let (nx, ny) = compute_flyout_pos((-1000, 24), None, neg_work_top, neg_mon, 292, 260, 1.0);
        assert_eq!((nx, ny), (-1146, 50));

        // Left vertical taskbar.
        let work_left = RECT {
            left: 62,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let (lx, ly) = compute_flyout_pos((31, 950), None, work_left, mon, 292, 260, 1.0);
        assert_eq!((lx, ly), (64, 818));
    }

    #[test]
    fn hit_test_row_matches_exact_bounds() {
        let rows = vec![
            RowHit {
                x0: 10,
                y0: 40,
                x1: 270,
                y1: 80,
                action: FlyoutAction::ToggleHud,
            },
            RowHit {
                x0: 10,
                y0: 90,
                x1: 270,
                y1: 120,
                action: FlyoutAction::Quit,
            },
        ];
        assert_eq!(hit_test_row(50, 50, &rows), Some(0));
        assert_eq!(hit_test_row(50, 85, &rows), None);
        assert_eq!(hit_test_row(269, 119, &rows), Some(1));
        assert_eq!(hit_test_row(270, 119, &rows), None);
    }

    #[test]
    fn sanitize_label_strips_control_chars_and_caps_length() {
        let raw = format!("Head\x00\n\tset {}", "x".repeat(200));
        let clean = sanitize_label(&raw);
        assert!(clean.starts_with("Headset "));
        assert!(!clean.chars().any(|c| c.is_control()));
        assert_eq!(clean.chars().count(), MAX_FLYOUT_TEXT_CHARS);
    }

    #[test]
    fn flyout_icons_render_visible_pixels() {
        for icon in [FlyoutIcon::Window, FlyoutIcon::MiniBar, FlyoutIcon::Exit] {
            let mut pixels = vec![0u8; 20 * 20 * 4];
            let mut canvas = Canvas {
                pixels: &mut pixels,
                width: 20,
                height: 20,
            };
            draw_flyout_icon(&mut canvas, (3, 3), 13, icon, [244, 247, 252], 1.0);
            let max_alpha = pixels
                .as_chunks::<4>()
                .0
                .iter()
                .map(|px| px[3])
                .max()
                .unwrap_or(0);
            assert!(
                max_alpha > 200,
                "expected crisp pixels for {icon:?}, got max_alpha={max_alpha}"
            );
        }
    }
}
