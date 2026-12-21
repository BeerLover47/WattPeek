use crate::backend::DaemonBackend;
use std::sync::Arc;

#[cfg(not(target_os = "windows"))]
pub fn spawn_overlay_widget(_backend: Arc<DaemonBackend>) {}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use crate::i18n;
    use crate::taskbar_widget::{
        composite_gdi_text, create_segoe_font, draw_category_icon, draw_charging_bolt,
        draw_vertical_divider, measure_single_text, measure_texts, overflow_badge_fg,
        present_layered_bitmap, resolve_item_palette, sd_rounded_box, sd_segment, wide_null,
        window_dpi, Canvas, WidgetItem,
    };
    use crate::ui::{overlay_theme_rgb, OverlayThemeRgb};
    use battmon_core::{ChargingState, DeviceBattery, OverlayPosition, UiLanguage};
    use std::cell::RefCell;
    use std::collections::HashSet;
    use std::ptr::{null, null_mut};
    use tracing::{info, warn};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetMonitorInfoW, MonitorFromPoint,
        ReleaseDC, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos,
        GetMessageW, GetWindowLongPtrW, GetWindowRect, KillTimer, LoadCursorW, PostMessageW,
        RegisterClassExW, SetCursor, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
        TranslateMessage, GWLP_USERDATA, GWL_EXSTYLE, HTCLIENT, HTTRANSPARENT, HWND_TOPMOST,
        IDC_HAND, IDC_SIZEALL, MSG, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_SHOWWINDOW, SW_HIDE, WM_APP, WM_CAPTURECHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP,
        WM_MOUSEMOVE, WM_NCHITTEST, WM_SETCURSOR, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };

    const WM_OVERLAY_REFRESH: u32 = WM_APP + 3;
    const WM_MOUSELEAVE: u32 = 0x02A3;
    const TIMER_ID: usize = 2;
    const TIMER_INTERVAL_MS: u32 = 500;
    const MAX_OVERLAY_DEVICES: usize = 6;
    const OVERLAY_BASE_HEIGHT: f32 = 30.0;
    const OVERLAY_MIN_WIDTH: f32 = 72.0;
    const OVERLAY_MAX_WIDTH: f32 = 560.0;

    fn collect_overlay_items(
        devices: &[DeviceBattery],
        hidden_in_widgets: &HashSet<String>,
    ) -> (Vec<WidgetItem>, usize) {
        let mut items = Vec::with_capacity(MAX_OVERLAY_DEVICES);
        let mut overflow = 0usize;
        for d in devices
            .iter()
            .filter(|d| !d.hidden && !d.sleeping && !hidden_in_widgets.contains(&d.id))
        {
            if items.len() < MAX_OVERLAY_DEVICES {
                items.push(WidgetItem {
                    category: d.category,
                    percent: d.percent.map(|p| p.min(100)),
                    charging: d.charging,
                });
            } else {
                overflow = overflow.saturating_add(1);
            }
        }
        (items, overflow)
    }

    fn clamp_to_rect(
        bounds: RECT,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        margin: i32,
    ) -> (i32, i32) {
        let min_x = bounds.left.saturating_add(margin);
        let max_x = bounds
            .right
            .saturating_sub(width)
            .saturating_sub(margin)
            .max(min_x);
        let min_y = bounds.top.saturating_add(margin);
        let max_y = bounds
            .bottom
            .saturating_sub(height)
            .saturating_sub(margin)
            .max(min_y);
        (x.clamp(min_x, max_x), y.clamp(min_y, max_y))
    }

    fn compute_preset_pos(
        work: RECT,
        width: i32,
        height: i32,
        preset: OverlayPosition,
        scale: f32,
    ) -> (i32, i32) {
        let mx = (16.0 * scale).round() as i32;
        let my = (14.0 * scale).round() as i32;
        let work_w = work.right.saturating_sub(work.left);

        let x = match preset {
            OverlayPosition::TopLeft | OverlayPosition::BottomLeft => work.left.saturating_add(mx),
            OverlayPosition::TopCenter | OverlayPosition::BottomCenter => {
                work.left.saturating_add((work_w.saturating_sub(width)) / 2)
            }
            OverlayPosition::TopRight | OverlayPosition::BottomRight | OverlayPosition::Custom => {
                work.right.saturating_sub(width).saturating_sub(mx)
            }
        };
        let y = match preset {
            OverlayPosition::TopLeft
            | OverlayPosition::TopCenter
            | OverlayPosition::TopRight
            | OverlayPosition::Custom => work.top.saturating_add(my),
            OverlayPosition::BottomLeft
            | OverlayPosition::BottomCenter
            | OverlayPosition::BottomRight => work.bottom.saturating_sub(height).saturating_sub(my),
        };
        clamp_to_rect(work, x, y, width, height, (8.0 * scale).round() as i32)
    }

    fn point_in_rect(px: i32, py: i32, r: (i32, i32, i32, i32)) -> bool {
        px >= r.0 && px < r.0.saturating_add(r.2) && py >= r.1 && py < r.1.saturating_add(r.3)
    }

    fn primary_work_rect() -> RECT {
        unsafe {
            let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
            if !hmon.is_null() {
                let mut mi: MONITORINFO = std::mem::zeroed();
                mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                if GetMonitorInfoW(hmon, &mut mi) != 0 {
                    return mi.rcWork;
                }
            }
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
            }
        }
    }

    fn monitor_rect_for_point(x: i32, y: i32) -> RECT {
        unsafe {
            let hmon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            if !hmon.is_null() {
                let mut mi: MONITORINFO = std::mem::zeroed();
                mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                if GetMonitorInfoW(hmon, &mut mi) != 0 {
                    return mi.rcMonitor;
                }
            }
            primary_work_rect()
        }
    }

    fn resolve_overlay_pos(
        width: i32,
        height: i32,
        preset: OverlayPosition,
        custom: Option<[f32; 2]>,
        scale: f32,
    ) -> (i32, i32) {
        if preset == OverlayPosition::Custom {
            if let Some([fx, fy]) = custom {
                if fx.is_finite() && fy.is_finite() {
                    let x = fx.round().clamp(-32_768.0, 32_768.0) as i32;
                    let y = fy.round().clamp(-32_768.0, 32_768.0) as i32;
                    let cx = x.saturating_add(width / 2);
                    let cy = y.saturating_add(height / 2);
                    let bounds = monitor_rect_for_point(cx, cy);
                    let margin = (8.0 * scale).round() as i32;
                    return clamp_to_rect(bounds, x, y, width, height, margin);
                }
            }
        }
        compute_preset_pos(primary_work_rect(), width, height, preset, scale)
    }

    fn brighten(rgb: [u8; 3], delta: u8) -> [u8; 3] {
        [
            rgb[0].saturating_add(delta),
            rgb[1].saturating_add(delta),
            rgb[2].saturating_add(delta),
        ]
    }

    fn draw_pill_backdrop(
        canvas: &mut Canvas<'_>,
        theme: OverlayThemeRgb,
        repositioning: bool,
        scale: f32,
    ) {
        let w = canvas.width as f32;
        let h = canvas.height as f32;
        let border_w = if repositioning {
            (1.5 * scale).max(1.2)
        } else {
            (1.0 * scale).max(1.0)
        };
        let inset = border_w * 0.5 + 0.25;
        let cx = w * 0.5;
        let cy = h * 0.5;
        let hx = (w * 0.5 - inset).max(2.0);
        let hy = (h * 0.5 - inset).max(2.0);
        let r = (9.0 * scale).min(hx).min(hy);
        let fill_alpha = if repositioning { 0.94 } else { 0.80 };
        let (border_fg, border_alpha) = if repositioning {
            (theme.primary, 0.95)
        } else {
            (theme.border, 0.65)
        };
        let half_border = border_w * 0.5;

        for y in 0..canvas.height {
            for x in 0..canvas.width {
                let d = sd_rounded_box(x as f32 + 0.5, y as f32 + 0.5, cx, cy, hx, hy, r);
                let fill_cov = (0.5 - d).clamp(0.0, 1.0) * fill_alpha;
                if fill_cov > 0.001 {
                    canvas.blend(x as i32, y as i32, theme.shell, fill_cov);
                }
                let border_cov = (half_border + 0.5 - d.abs()).clamp(0.0, 1.0) * border_alpha;
                if border_cov > 0.001 {
                    canvas.blend(x as i32, y as i32, border_fg, border_cov);
                }
            }
        }
    }

    fn draw_lock_button(
        canvas: &mut Canvas<'_>,
        rect: (i32, i32, i32, i32),
        fill_rgb: [u8; 3],
        scale: f32,
    ) {
        let (rx, ry, rw, rh) = rect;
        let cx = rx as f32 + rw as f32 * 0.5;
        let cy = ry as f32 + rh as f32 * 0.5;
        let hx = (rw as f32 * 0.5).max(2.0);
        let hy = (rh as f32 * 0.5).max(2.0);
        let rad = (6.0 * scale).min(hx).min(hy);

        let y0 = (ry - 1).max(0);
        let y1 = (ry + rh + 1).min(canvas.height as i32);
        let x0 = (rx - 1).max(0);
        let x1 = (rx + rw + 1).min(canvas.width as i32);

        for y in y0..y1 {
            for x in x0..x1 {
                let d = sd_rounded_box(x as f32 + 0.5, y as f32 + 0.5, cx, cy, hx, hy, rad);
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.001 {
                    canvas.blend(x, y, fill_rgb, cov);
                }
            }
        }

        // Anti-aliased white checkmark centered inside the button.
        let p0x = cx - 4.0 * scale;
        let p0y = cy + 0.3 * scale;
        let p1x = cx - 1.1 * scale;
        let p1y = cy + 3.2 * scale;
        let p2x = cx + 4.2 * scale;
        let p2y = cy - 2.9 * scale;
        let half_stroke = (0.9 * scale).max(0.75);
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let d = sd_segment(px, py, p0x, p0y, p1x, p1y)
                    .min(sd_segment(px, py, p1x, p1y, p2x, p2y));
                let cov = (half_stroke + 0.5 - d).clamp(0.0, 1.0);
                if cov > 0.001 {
                    canvas.blend(x, y, [255, 255, 255], cov);
                }
            }
        }
    }

    struct OverlayRenderParams<'a> {
        items: &'a [WidgetItem],
        overflow_count: usize,
        theme: OverlayThemeRgb,
        lang: UiLanguage,
        low_threshold: u8,
        repositioning: bool,
        lock_hovered: bool,
        preset: OverlayPosition,
        custom_pos: Option<[f32; 2]>,
        scale: f32,
    }

    struct RenderedOverlay {
        rect: (i32, i32, i32, i32),
        lock_btn_rect: Option<(i32, i32, i32, i32)>,
    }

    fn render_overlay_and_present(
        hwnd: HWND,
        params: &OverlayRenderParams<'_>,
    ) -> Option<RenderedOverlay> {
        let s = params.scale.clamp(0.85, 3.0);
        let height = ((OVERLAY_BASE_HEIGHT * s).round() as i32).clamp(26, 120);
        let pad_x = (9.0 * s).round() as i32;
        let item_gap = (6.0 * s).round() as i32;
        let icon_sz = (14.0 * s).round() as i32;
        let icon_text_gap = (3.0 * s).round() as i32;
        let bolt_w = (7.0 * s).round() as i32;
        let bolt_h = (10.0 * s).round() as i32;
        let bolt_gap = (2.0 * s).round() as i32;
        let sep_h = (12.0 * s).round() as i32;
        let lock_sz = (20.0 * s).round() as i32;
        let font_px = (12.5 * s).round() as i32;
        let small_font_px = (11.5 * s).round() as i32;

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
            let small_font = create_segoe_font(small_font_px);
            if font.is_null() || small_font.is_null() {
                if !font.is_null() {
                    DeleteObject(font);
                }
                if !small_font.is_null() {
                    DeleteObject(small_font);
                }
                DeleteDC(mem_dc);
                if !screen_dc.is_null() {
                    ReleaseDC(null_mut(), screen_dc);
                }
                return None;
            }

            let texts = measure_texts(mem_dc, font, params.items);
            let empty_text = i18n::mini_empty(params.lang);
            let (empty_w, empty_h) = measure_single_text(mem_dc, small_font, empty_text);
            let badge = if params.overflow_count > 0 {
                let label = format!("+{}", params.overflow_count);
                let (bw, bh) = measure_single_text(mem_dc, small_font, &label);
                Some((label, bw, bh))
            } else {
                None
            };

            let content_w = if params.items.is_empty() {
                empty_w
            } else {
                let mut w = 0i32;
                for (idx, (item, (_, tw, _))) in params.items.iter().zip(texts.iter()).enumerate() {
                    if idx > 0 {
                        // gap + 1px divider + gap
                        w = w.saturating_add(item_gap.saturating_mul(2).saturating_add(1));
                    }
                    let extra_bolt = if item.charging == ChargingState::Charging {
                        bolt_gap.saturating_add(bolt_w)
                    } else {
                        0
                    };
                    w = w
                        .saturating_add(icon_sz)
                        .saturating_add(icon_text_gap)
                        .saturating_add(*tw)
                        .saturating_add(extra_bolt);
                }
                if let Some((_, bw, _)) = &badge {
                    w = w.saturating_add(item_gap).saturating_add(*bw);
                }
                w
            };

            let lock_reserve = if params.repositioning {
                item_gap.saturating_add(lock_sz)
            } else {
                0
            };
            let min_w = (OVERLAY_MIN_WIDTH * s).round() as i32;
            let max_w = (OVERLAY_MAX_WIDTH * s).round() as i32;
            let width = pad_x
                .saturating_mul(2)
                .saturating_add(content_w)
                .saturating_add(lock_reserve)
                .clamp(min_w, max_w);

            let byte_len = (width as usize)
                .checked_mul(height as usize)
                .and_then(|n| n.checked_mul(4));
            let Some(byte_len) = byte_len else {
                DeleteObject(font);
                DeleteObject(small_font);
                DeleteDC(mem_dc);
                if !screen_dc.is_null() {
                    ReleaseDC(null_mut(), screen_dc);
                }
                return None;
            };

            let mut pixels = vec![0u8; byte_len];
            let lock_btn_rect = if params.repositioning {
                let lx = width.saturating_sub(pad_x).saturating_sub(lock_sz);
                let ly = (height.saturating_sub(lock_sz)) / 2;
                Some((lx, ly, lock_sz, lock_sz))
            } else {
                None
            };

            {
                let mut canvas = Canvas {
                    pixels: &mut pixels,
                    width: width as usize,
                    height: height as usize,
                };
                draw_pill_backdrop(&mut canvas, params.theme, params.repositioning, s);

                let mut x = pad_x;
                if params.items.is_empty() {
                    let ty = (height.saturating_sub(empty_h)) / 2;
                    composite_gdi_text(
                        &mut canvas,
                        screen_dc,
                        small_font,
                        empty_text,
                        (x, ty),
                        (empty_w, empty_h),
                        params.theme.muted,
                    );
                } else {
                    for (idx, (item, (text, tw, th))) in
                        params.items.iter().zip(texts.iter()).enumerate()
                    {
                        if idx > 0 {
                            let div_x = x.saturating_add(item_gap);
                            let div_y = (height.saturating_sub(sep_h)) / 2;
                            draw_vertical_divider(
                                &mut canvas,
                                div_x,
                                div_y,
                                sep_h,
                                params.theme.border,
                                0.65,
                            );
                            x = div_x.saturating_add(1).saturating_add(item_gap);
                        }

                        let (icon_fg, icon_alpha, text_fg, bolt_fg) = match item.percent {
                            Some(pct) => {
                                let pal = resolve_item_palette(
                                    pct,
                                    item.charging,
                                    params.theme.is_light,
                                    params.low_threshold,
                                );
                                (pal.icon_fg, pal.icon_alpha, pal.text_fg, pal.bolt_fg)
                            }
                            None => (
                                params.theme.muted,
                                0.85,
                                params.theme.muted,
                                if params.theme.is_light {
                                    [12, 136, 90]
                                } else {
                                    [52, 211, 153]
                                },
                            ),
                        };

                        let iy = (height.saturating_sub(icon_sz)) / 2;
                        draw_category_icon(
                            &mut canvas,
                            (x, iy),
                            icon_sz,
                            item.category,
                            icon_fg,
                            icon_alpha,
                        );
                        x = x.saturating_add(icon_sz).saturating_add(icon_text_gap);

                        let ty = (height.saturating_sub(*th)) / 2;
                        composite_gdi_text(
                            &mut canvas,
                            screen_dc,
                            font,
                            text,
                            (x, ty),
                            (*tw, *th),
                            text_fg,
                        );
                        x = x.saturating_add(*tw);

                        if item.charging == ChargingState::Charging {
                            let bx = x.saturating_add(bolt_gap);
                            let by = (height.saturating_sub(bolt_h)) / 2;
                            draw_charging_bolt(&mut canvas, (bx, by), (bolt_w, bolt_h), bolt_fg);
                            x = bx.saturating_add(bolt_w);
                        }
                    }

                    if let Some((badge_text, bw, bh)) = &badge {
                        x = x.saturating_add(item_gap);
                        let by = (height.saturating_sub(*bh)) / 2;
                        composite_gdi_text(
                            &mut canvas,
                            screen_dc,
                            small_font,
                            badge_text,
                            (x, by),
                            (*bw, *bh),
                            overflow_badge_fg(params.theme.is_light),
                        );
                    }
                }

                if let Some(lock_rect) = lock_btn_rect {
                    let fill = if params.lock_hovered {
                        brighten(params.theme.primary, 20)
                    } else {
                        params.theme.primary
                    };
                    draw_lock_button(&mut canvas, lock_rect, fill, s);
                }
            }

            let (win_x, win_y) =
                resolve_overlay_pos(width, height, params.preset, params.custom_pos, s);
            let presented =
                present_layered_bitmap(hwnd, mem_dc, width, height, win_x, win_y, &pixels);

            DeleteObject(font);
            DeleteObject(small_font);
            DeleteDC(mem_dc);
            if !screen_dc.is_null() {
                ReleaseDC(null_mut(), screen_dc);
            }

            let rect = presented?;
            Some(RenderedOverlay {
                rect,
                lock_btn_rect,
            })
        }
    }

    unsafe fn sync_click_through_style(hwnd: HWND, click_through: bool) {
        let cur_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let next_ex = if click_through {
            cur_ex | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE
        } else {
            (cur_ex | WS_EX_LAYERED | WS_EX_NOACTIVATE) & !WS_EX_TRANSPARENT
        };
        if next_ex != cur_ex {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next_ex as isize);
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }

    struct OverlayState {
        backend: Arc<DaemonBackend>,
        visible: bool,
        click_through: bool,
        last_items: Vec<WidgetItem>,
        last_overflow: usize,
        last_theme: Option<OverlayThemeRgb>,
        last_lang: UiLanguage,
        last_low_threshold: u8,
        last_repositioning: bool,
        lock_hovered: bool,
        last_lock_hovered: bool,
        tracking_leave: bool,
        last_preset: OverlayPosition,
        last_custom_pos: Option<[f32; 2]>,
        last_scale: f32,
        last_rect: (i32, i32, i32, i32),
        lock_btn_rect: Option<(i32, i32, i32, i32)>,
        mouse_down: bool,
        pressed_lock: bool,
        dragging: bool,
        drag_cursor_start: (i32, i32),
        drag_win_start: (i32, i32),
    }

    impl OverlayState {
        fn new(backend: Arc<DaemonBackend>) -> Self {
            Self {
                backend,
                visible: false,
                click_through: true,
                last_items: Vec::new(),
                last_overflow: 0,
                last_theme: None,
                last_lang: UiLanguage::En,
                last_low_threshold: 25,
                last_repositioning: false,
                lock_hovered: false,
                last_lock_hovered: false,
                tracking_leave: false,
                last_preset: OverlayPosition::TopRight,
                last_custom_pos: None,
                last_scale: 1.0,
                last_rect: (0, 0, 0, 0),
                lock_btn_rect: None,
                mouse_down: false,
                pressed_lock: false,
                dragging: false,
                drag_cursor_start: (0, 0),
                drag_win_start: (0, 0),
            }
        }
    }

    fn refresh_overlay(cell: &RefCell<OverlayState>, hwnd: HWND) {
        let mut need_release_capture = false;
        let mut need_hide = false;
        let mut sync_style: Option<bool> = None;

        let backend = {
            let Ok(state) = cell.try_borrow() else {
                return;
            };
            state.backend.clone()
        };

        let snap = backend.snapshot();
        if !snap.config.mini_mode {
            if let Ok(mut state) = cell.try_borrow_mut() {
                if state.mouse_down {
                    state.mouse_down = false;
                    state.pressed_lock = false;
                    state.dragging = false;
                    need_release_capture = true;
                }
                if state.visible {
                    state.visible = false;
                    state.lock_btn_rect = None;
                    state.last_repositioning = false;
                    state.lock_hovered = false;
                    state.last_lock_hovered = false;
                    state.tracking_leave = false;
                    need_hide = true;
                }
            }
            if need_release_capture {
                unsafe { ReleaseCapture() };
            }
            if need_hide {
                unsafe { ShowWindow(hwnd, SW_HIDE) };
            }
            return;
        }

        if let Ok(state) = cell.try_borrow() {
            if state.dragging {
                return;
            }
        } else {
            return;
        }

        let (items, overflow_count) =
            collect_overlay_items(&snap.devices, &snap.config.hidden_in_widgets);
        let theme = overlay_theme_rgb(snap.config.theme);
        let lang = snap.config.language;
        let low_threshold = snap.config.low_threshold;
        let repositioning = backend.is_mini_repositioning();
        let preset = snap.config.mini_position;
        let custom_pos = snap.config.mini_pos;
        let dpi = window_dpi(hwnd);
        let scale = (dpi as f32 / 96.0).clamp(1.0, 3.0) * snap.config.clamped_ui_scale();
        let scale = scale.clamp(0.85, 3.0);

        let desired_click_through = !repositioning;

        let (should_render, lock_hovered, last_rect, prev_preset, prev_custom_pos) = {
            let Ok(mut state) = cell.try_borrow_mut() else {
                return;
            };
            if !repositioning {
                state.lock_hovered = false;
                if state.mouse_down {
                    state.mouse_down = false;
                    state.pressed_lock = false;
                    state.dragging = false;
                    need_release_capture = true;
                }
            }
            if state.click_through != desired_click_through {
                state.click_through = desired_click_through;
                sync_style = Some(desired_click_through);
            }
            let lock_hovered = repositioning && state.lock_hovered;
            let content_changed = !state.visible
                || state.last_items != items
                || state.last_overflow != overflow_count
                || state.last_theme != Some(theme)
                || state.last_lang != lang
                || state.last_low_threshold != low_threshold
                || state.last_repositioning != repositioning
                || state.last_lock_hovered != lock_hovered
                || (state.last_scale - scale).abs() > 0.01;
            (
                content_changed,
                lock_hovered,
                state.last_rect,
                state.last_preset,
                state.last_custom_pos,
            )
        };

        // Always update Win32 styles and capture outside RefCell borrows.
        if need_release_capture {
            unsafe { ReleaseCapture() };
        }
        if let Some(ct) = sync_style {
            unsafe { sync_click_through_style(hwnd, ct) };
        }

        if should_render {
            let params = OverlayRenderParams {
                items: &items,
                overflow_count,
                theme,
                lang,
                low_threshold,
                repositioning,
                lock_hovered,
                preset,
                custom_pos,
                scale,
            };
            if let Some(rendered) = render_overlay_and_present(hwnd, &params) {
                if let Ok(mut state) = cell.try_borrow_mut() {
                    state.visible = true;
                    state.last_items = items;
                    state.last_overflow = overflow_count;
                    state.last_theme = Some(theme);
                    state.last_lang = lang;
                    state.last_low_threshold = low_threshold;
                    state.last_repositioning = repositioning;
                    state.last_lock_hovered = lock_hovered;
                    state.last_preset = preset;
                    state.last_custom_pos = custom_pos;
                    state.last_scale = scale;
                    state.last_rect = rendered.rect;
                    state.lock_btn_rect = rendered.lock_btn_rect;
                }
            }
            return;
        }

        let (_, _, w, h) = last_rect;
        let (target_x, target_y) = resolve_overlay_pos(w, h, preset, custom_pos, scale);
        let pos_changed = preset != prev_preset
            || custom_pos != prev_custom_pos
            || (target_x, target_y) != (last_rect.0, last_rect.1);

        unsafe {
            let mut actual: RECT = std::mem::zeroed();
            let actual_drifted = GetWindowRect(hwnd, &mut actual) != 0
                && (actual.left, actual.top) != (target_x, target_y);
            if pos_changed || actual_drifted {
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    target_x,
                    target_y,
                    w,
                    h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                if let Ok(mut state) = cell.try_borrow_mut() {
                    state.last_preset = preset;
                    state.last_custom_pos = custom_pos;
                    state.last_rect.0 = target_x;
                    state.last_rect.1 = target_y;
                }
            } else {
                // Keep Z-order above borderless games/apps without stealing focus.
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

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<OverlayState>;
        match msg {
            WM_TIMER | WM_OVERLAY_REFRESH => {
                if let Some(cell) = state_ptr.as_ref() {
                    refresh_overlay(cell, hwnd);
                }
                0
            }
            WM_NCHITTEST => {
                let repositioning = state_ptr
                    .as_ref()
                    .and_then(|cell| cell.try_borrow().ok())
                    .is_some_and(|s| s.last_repositioning);
                if repositioning {
                    HTCLIENT as isize
                } else {
                    HTTRANSPARENT as isize
                }
            }
            WM_SETCURSOR => {
                let cursor_id = state_ptr
                    .as_ref()
                    .and_then(|cell| cell.try_borrow().ok())
                    .filter(|s| s.last_repositioning)
                    .map(|s| {
                        let mut pt = POINT { x: 0, y: 0 };
                        let over_lock = GetCursorPos(&mut pt) != 0
                            && s.lock_btn_rect.is_some_and(|r| {
                                point_in_rect(pt.x - s.last_rect.0, pt.y - s.last_rect.1, r)
                            });
                        if over_lock {
                            IDC_HAND
                        } else {
                            IDC_SIZEALL
                        }
                    });
                if let Some(id) = cursor_id {
                    let cursor = LoadCursorW(null_mut(), id);
                    if !cursor.is_null() {
                        SetCursor(cursor);
                        return 1;
                    }
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_LBUTTONDOWN => {
                if let Some(cell) = state_ptr.as_ref() {
                    let mut pt = POINT { x: 0, y: 0 };
                    if GetCursorPos(&mut pt) != 0 {
                        let captured = if let Ok(mut state) = cell.try_borrow_mut() {
                            if state.last_repositioning {
                                let local_x = pt.x - state.last_rect.0;
                                let local_y = pt.y - state.last_rect.1;
                                let on_lock = state
                                    .lock_btn_rect
                                    .is_some_and(|r| point_in_rect(local_x, local_y, r));
                                state.mouse_down = true;
                                state.pressed_lock = on_lock;
                                state.dragging = false;
                                state.drag_cursor_start = (pt.x, pt.y);
                                state.drag_win_start = (state.last_rect.0, state.last_rect.1);
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        };
                        if captured {
                            // RefCell borrow dropped before SetCapture.
                            SetCapture(hwnd);
                        }
                    }
                }
                0
            }
            WM_MOUSEMOVE => {
                if let Some(cell) = state_ptr.as_ref() {
                    let mut pt = POINT { x: 0, y: 0 };
                    if GetCursorPos(&mut pt) != 0 {
                        let mut move_target: Option<(i32, i32, i32, i32)> = None;
                        let mut hover_changed = false;
                        if let Ok(mut state) = cell.try_borrow_mut() {
                            if state.last_repositioning {
                                if !state.tracking_leave {
                                    let mut tme = TRACKMOUSEEVENT {
                                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                                        dwFlags: TME_LEAVE,
                                        hwndTrack: hwnd,
                                        dwHoverTime: 0,
                                    };
                                    if TrackMouseEvent(&mut tme) != 0 {
                                        state.tracking_leave = true;
                                    }
                                }
                                let local_x = pt.x - state.last_rect.0;
                                let local_y = pt.y - state.last_rect.1;
                                let on_lock = state
                                    .lock_btn_rect
                                    .is_some_and(|r| point_in_rect(local_x, local_y, r));
                                if !state.dragging && state.lock_hovered != on_lock {
                                    state.lock_hovered = on_lock;
                                    hover_changed = true;
                                }
                                if state.mouse_down && !state.pressed_lock {
                                    let dx = pt.x - state.drag_cursor_start.0;
                                    let dy = pt.y - state.drag_cursor_start.1;
                                    if !state.dragging && (dx.abs() > 4 || dy.abs() > 4) {
                                        state.dragging = true;
                                    }
                                    if state.dragging {
                                        let (_, _, w, h) = state.last_rect;
                                        let bounds = monitor_rect_for_point(pt.x, pt.y);
                                        let margin = (8.0 * state.last_scale.clamp(0.85, 3.0))
                                            .round()
                                            as i32;
                                        let (nx, ny) = clamp_to_rect(
                                            bounds,
                                            state.drag_win_start.0.saturating_add(dx),
                                            state.drag_win_start.1.saturating_add(dy),
                                            w,
                                            h,
                                            margin,
                                        );
                                        if (nx, ny) != (state.last_rect.0, state.last_rect.1) {
                                            state.last_rect.0 = nx;
                                            state.last_rect.1 = ny;
                                            move_target = Some((nx, ny, w, h));
                                        }
                                    }
                                }
                            }
                        }
                        if let Some((nx, ny, w, h)) = move_target {
                            SetWindowPos(
                                hwnd,
                                HWND_TOPMOST,
                                nx,
                                ny,
                                w,
                                h,
                                SWP_NOACTIVATE | SWP_SHOWWINDOW,
                            );
                        } else if hover_changed {
                            refresh_overlay(cell, hwnd);
                        }
                    }
                }
                0
            }
            WM_MOUSELEAVE => {
                if let Some(cell) = state_ptr.as_ref() {
                    let mut hover_changed = false;
                    if let Ok(mut state) = cell.try_borrow_mut() {
                        state.tracking_leave = false;
                        if state.lock_hovered {
                            state.lock_hovered = false;
                            hover_changed = true;
                        }
                    }
                    if hover_changed {
                        refresh_overlay(cell, hwnd);
                    }
                }
                0
            }
            WM_LBUTTONUP => {
                if let Some(cell) = state_ptr.as_ref() {
                    let release = if let Ok(mut state) = cell.try_borrow_mut() {
                        if state.mouse_down {
                            let was_dragging = state.dragging;
                            let pressed_lock = state.pressed_lock;
                            let rect = state.last_rect;
                            let lock_rect = state.lock_btn_rect;
                            let backend = state.backend.clone();
                            state.mouse_down = false;
                            state.pressed_lock = false;
                            state.dragging = false;
                            if was_dragging {
                                state.last_preset = OverlayPosition::Custom;
                                state.last_custom_pos = Some([rect.0 as f32, rect.1 as f32]);
                            }
                            Some((was_dragging, pressed_lock, rect, lock_rect, backend))
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some((was_dragging, pressed_lock, rect, lock_rect, backend)) = release {
                        ReleaseCapture();
                        if was_dragging {
                            let saved = [rect.0 as f32, rect.1 as f32];
                            backend.update_config(|c| {
                                c.mini_position = OverlayPosition::Custom;
                                c.mini_pos = Some(saved);
                            });
                        } else if pressed_lock {
                            let mut pt = POINT { x: 0, y: 0 };
                            let inside = GetCursorPos(&mut pt) != 0
                                && lock_rect.is_some_and(|r| {
                                    point_in_rect(pt.x - rect.0, pt.y - rect.1, r)
                                });
                            if inside {
                                backend.set_mini_repositioning(false);
                            }
                        }
                        refresh_overlay(cell, hwnd);
                    }
                }
                0
            }
            WM_CAPTURECHANGED => {
                if let Some(cell) = state_ptr.as_ref() {
                    if let Ok(mut state) = cell.try_borrow_mut() {
                        state.mouse_down = false;
                        state.pressed_lock = false;
                        state.dragging = false;
                    }
                }
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    pub fn spawn_overlay_widget(backend: Arc<DaemonBackend>) {
        let rt_handle = tokio::runtime::Handle::current();

        std::thread::spawn(move || unsafe {
            let class_name = wide_null("WattPeekMiniOverlay");
            let hinstance = GetModuleHandleW(null());

            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: null_mut(),
                hCursor: LoadCursorW(null_mut(), IDC_SIZEALL),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: class_name.as_ptr(),
                hIconSm: null_mut(),
            };
            RegisterClassExW(&wc);

            let hwnd = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOPMOST
                    | WS_EX_TRANSPARENT,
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
                warn!("Failed to create WattPeekMiniOverlay window");
                return;
            }

            let state = Box::into_raw(Box::new(RefCell::new(OverlayState::new(backend.clone()))));
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as isize);

            info!("Native Windows mini-bar overlay initialized");
            if let Some(cell) = state.as_ref() {
                refresh_overlay(cell, hwnd);
            }

            SetTimer(hwnd, TIMER_ID, TIMER_INTERVAL_MS, None);

            let hwnd_raw = hwnd as isize;
            let b_wake = backend.clone();
            let wake_task = rt_handle.spawn(async move {
                loop {
                    b_wake.wait_tray_wake().await;
                    if hwnd_raw != 0 {
                        PostMessageW(hwnd_raw as HWND, WM_OVERLAY_REFRESH, 0, 0);
                    }
                }
            });

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            wake_task.abort();
            KillTimer(hwnd, TIMER_ID);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            DestroyWindow(hwnd);
            drop(Box::from_raw(state));
        });
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use battmon_core::{ConnectionKind, DeviceCategory};

        fn dev(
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
        fn overlay_filters_and_caps_at_six_keeping_unknown_percent() {
            let mut hidden_in_widgets = HashSet::new();
            hidden_in_widgets.insert("w_hid".to_string());
            let list = vec![
                dev("d1", DeviceCategory::Mouse, Some(50), false, false),
                dev("hid", DeviceCategory::Mouse, Some(60), true, false),
                dev("slp", DeviceCategory::Mouse, Some(70), false, true),
                dev("w_hid", DeviceCategory::Mouse, Some(80), false, false),
                dev("d2", DeviceCategory::Keyboard, None, false, false),
                dev("d3", DeviceCategory::Headphones, Some(90), false, false),
                dev("d4", DeviceCategory::Gamepad, Some(40), false, false),
                dev("d5", DeviceCategory::Earbuds, Some(30), false, false),
                dev("d6", DeviceCategory::Stylus, Some(15), false, false),
                dev("d7", DeviceCategory::Other, Some(99), false, false),
            ];
            let (items, overflow) = collect_overlay_items(&list, &hidden_in_widgets);
            assert_eq!(items.len(), 6);
            assert_eq!(overflow, 1);
            assert_eq!(items[1].percent, None);
            assert_eq!(
                crate::taskbar_widget::format_item_percent(items[1].percent),
                "--%"
            );
        }

        #[test]
        fn preset_positions_respect_non_zero_work_rect_for_all_six_corners() {
            let work = RECT {
                left: 60,
                top: 40,
                right: 1920,
                bottom: 1032,
            };
            let (w, h) = (200, 30);
            assert_eq!(
                compute_preset_pos(work, w, h, OverlayPosition::TopLeft, 1.0),
                (76, 54)
            );
            assert_eq!(
                compute_preset_pos(work, w, h, OverlayPosition::TopCenter, 1.0),
                (890, 54)
            );
            assert_eq!(
                compute_preset_pos(work, w, h, OverlayPosition::TopRight, 1.0),
                (1704, 54)
            );
            assert_eq!(
                compute_preset_pos(work, w, h, OverlayPosition::BottomLeft, 1.0),
                (76, 988)
            );
            assert_eq!(
                compute_preset_pos(work, w, h, OverlayPosition::BottomCenter, 1.0),
                (890, 988)
            );
            assert_eq!(
                compute_preset_pos(work, w, h, OverlayPosition::BottomRight, 1.0),
                (1704, 988)
            );
        }

        #[test]
        fn clamp_to_rect_handles_negative_and_huge_coords() {
            let bounds = RECT {
                left: -1920,
                top: 0,
                right: 0,
                bottom: 1080,
            };
            assert_eq!(clamp_to_rect(bounds, -5000, -100, 200, 30, 8), (-1912, 8));
            assert_eq!(clamp_to_rect(bounds, 5000, 5000, 200, 30, 8), (-208, 1042));
            assert_eq!(clamp_to_rect(bounds, -1000, 500, 200, 30, 8), (-1000, 500));
        }

        #[test]
        fn pill_backdrop_and_lock_button_render_visible_pixels() {
            let (w, h) = (180usize, 30usize);
            let mut pixels = vec![0u8; w * h * 4];
            let theme = OverlayThemeRgb {
                is_light: false,
                shell: [18, 21, 29],
                border: [42, 47, 63],
                muted: [154, 164, 184],
                primary: [13, 148, 136],
            };
            {
                let mut canvas = Canvas {
                    pixels: &mut pixels,
                    width: w,
                    height: h,
                };
                draw_pill_backdrop(&mut canvas, theme, true, 1.0);
                draw_lock_button(&mut canvas, (151, 5, 20, 20), theme.primary, 1.0);
            }
            // Corner pixel stays transparent outside pill radius.
            assert_eq!(pixels[3], 0);
            // White checkmark pixels inside lock button exist.
            let white_px = pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|px| px[0] > 200 && px[1] > 200 && px[2] > 200 && px[3] > 200)
                .count();
            assert!(white_px >= 8, "expected checkmark pixels, got {white_px}");
        }
    }
}

#[cfg(target_os = "windows")]
pub use platform::spawn_overlay_widget;
