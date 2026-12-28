use battmon_core::TaskbarPosition;
use windows_sys::Win32::Foundation::RECT;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TaskbarOrientation {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LayoutMode {
    HorizontalStandard, // logical_h >= 42.0
    HorizontalSmall,    // logical_h < 42.0
    VerticalStandard,   // logical_w >= 58.0
    VerticalNarrow,     // logical_w < 58.0
}

#[derive(Clone, Copy)]
pub(super) struct TaskbarGeometry {
    pub tray_rect: RECT,
    pub notify_rect: RECT,
    pub dpi: u32,
    pub orientation: TaskbarOrientation,
    /// `true` on horizontal taskbars with centered icons (used to size horizontal span budget).
    pub icons_centered: bool,
}

impl TaskbarGeometry {
    pub(super) fn scale(&self) -> f32 {
        (self.dpi as f32 / 96.0).clamp(1.0, 3.0)
    }

    pub(super) fn tray_width(&self) -> i32 {
        (self.tray_rect.right - self.tray_rect.left).max(1)
    }

    pub(super) fn tray_height(&self) -> i32 {
        (self.tray_rect.bottom - self.tray_rect.top).max(1)
    }

    /// Thickness along the cross axis (height for horizontal taskbars, width for vertical ones).
    pub(super) fn thickness(&self) -> i32 {
        match self.orientation {
            TaskbarOrientation::Horizontal => self.tray_height(),
            TaskbarOrientation::Vertical => self.tray_width(),
        }
    }

    pub(super) fn logical_thickness(&self) -> f32 {
        self.thickness() as f32 / self.scale()
    }
}

pub(super) fn effective_notify_rect(
    tray_rect: &RECT,
    notify_rect: &RECT,
    tray_icon_rect: Option<[i32; 4]>,
    orientation: TaskbarOrientation,
    scale: f32,
) -> RECT {
    let mut out = *notify_rect;
    let Some([il, it, ir, ib]) = tray_icon_rect else {
        return out;
    };
    if ir <= il
        || ib <= it
        || ir <= tray_rect.left
        || il >= tray_rect.right
        || ib <= tray_rect.top
        || it >= tray_rect.bottom
    {
        return out;
    }

    let icon_pad = (4.0 * scale).round() as i32;
    let chevron_slot = (34.0 * scale).round() as i32;
    match orientation {
        TaskbarOrientation::Horizontal => {
            let icon_bound = if il < notify_rect.left {
                il.saturating_sub(chevron_slot)
            } else {
                il.saturating_sub(icon_pad)
            };
            out.left = out.left.min(icon_bound).max(tray_rect.left);
        }
        TaskbarOrientation::Vertical => {
            let icon_bound = if it < notify_rect.top {
                it.saturating_sub(chevron_slot)
            } else {
                it.saturating_sub(icon_pad)
            };
            out.top = out.top.min(icon_bound).max(tray_rect.top);
        }
    }
    out
}

pub(super) fn compute_secondary_notify_rect(
    tray_rect: RECT,
    clock_rect: Option<RECT>,
    is_win11_xaml: bool,
    orientation: TaskbarOrientation,
    scale: f32,
) -> RECT {
    if let Some(cr) = clock_rect {
        let valid = match orientation {
            TaskbarOrientation::Horizontal => {
                cr.right > cr.left
                    && cr.left > tray_rect.left
                    && cr.left < tray_rect.right
                    && cr.bottom > tray_rect.top
                    && cr.top < tray_rect.bottom
            }
            TaskbarOrientation::Vertical => {
                cr.bottom > cr.top
                    && cr.top > tray_rect.top
                    && cr.top < tray_rect.bottom
                    && cr.right > tray_rect.left
                    && cr.left < tray_rect.right
            }
        };
        if valid {
            return cr;
        }
    }

    let reserve = match (orientation, is_win11_xaml) {
        (TaskbarOrientation::Horizontal, true) => (100.0 * scale).round() as i32,
        (TaskbarOrientation::Vertical, true) => (56.0 * scale).round() as i32,
        (_, false) => (8.0 * scale).round() as i32,
    };

    match orientation {
        TaskbarOrientation::Horizontal => RECT {
            left: tray_rect.right.saturating_sub(reserve).max(tray_rect.left),
            top: tray_rect.top,
            right: tray_rect.right,
            bottom: tray_rect.bottom,
        },
        TaskbarOrientation::Vertical => RECT {
            left: tray_rect.left,
            top: tray_rect.bottom.saturating_sub(reserve).max(tray_rect.top),
            right: tray_rect.right,
            bottom: tray_rect.bottom,
        },
    }
}

pub(super) fn classify_layout(geom: &TaskbarGeometry) -> LayoutMode {
    let logical = geom.logical_thickness();
    match geom.orientation {
        TaskbarOrientation::Horizontal => {
            if logical >= 42.0 {
                LayoutMode::HorizontalStandard
            } else {
                LayoutMode::HorizontalSmall
            }
        }
        TaskbarOrientation::Vertical => {
            if logical >= 58.0 {
                LayoutMode::VerticalStandard
            } else {
                LayoutMode::VerticalNarrow
            }
        }
    }
}

pub(super) fn max_widget_span(geom: &TaskbarGeometry) -> i32 {
    let scale = geom.scale();
    match geom.orientation {
        TaskbarOrientation::Horizontal => {
            let avail = geom
                .notify_rect
                .left
                .saturating_sub(geom.tray_rect.left)
                .max(0);
            let ratio = if geom.icons_centered { 0.38 } else { 0.50 };
            let cap = avail.saturating_sub((16.0 * scale).round() as i32).max(36);
            ((avail as f32 * ratio).round() as i32)
                .max((220.0 * scale).round() as i32)
                .min(cap)
        }
        TaskbarOrientation::Vertical => {
            let avail = geom
                .notify_rect
                .top
                .saturating_sub(geom.tray_rect.top)
                .max(0);
            let cap = avail.saturating_sub((16.0 * scale).round() as i32).max(32);
            ((avail as f32 * 0.45).round() as i32)
                .max((120.0 * scale).round() as i32)
                .min(cap)
        }
    }
}

/// Computes `(visible_count, total_overflow)` so rendered slots (plus optional `+N` badge)
/// stay within `max_span`, while always keeping at least one visible item when `slot_sizes`
/// is non-empty.
pub(super) fn fit_visible_count(
    slot_sizes: &[i32],
    item_gap: i32,
    pad_both: i32,
    max_span: i32,
    base_overflow: usize,
    badge_size: i32,
) -> (usize, usize) {
    let n = slot_sizes.len();
    if n == 0 {
        return (0, base_overflow);
    }
    let item_gap = item_gap.max(0);
    let pad_both = pad_both.max(0);
    let badge_size = badge_size.max(0);

    let mut total = pad_both;
    for (i, &sz) in slot_sizes.iter().enumerate() {
        total = total.saturating_add(sz.max(0));
        if i + 1 < n {
            total = total.saturating_add(item_gap);
        }
    }
    let all_need = if base_overflow > 0 {
        total.saturating_add(item_gap).saturating_add(badge_size)
    } else {
        total
    };
    if all_need <= max_span {
        return (n, base_overflow);
    }

    let mut best_k = 1usize;
    let mut acc = pad_both;
    for (i, &sz) in slot_sizes.iter().enumerate() {
        let k = i + 1;
        if i > 0 {
            acc = acc.saturating_add(item_gap);
        }
        acc = acc.saturating_add(sz.max(0));
        let overflow = base_overflow.saturating_add(n.saturating_sub(k));
        let needed = if overflow > 0 {
            acc.saturating_add(item_gap).saturating_add(badge_size)
        } else {
            acc
        };
        if needed <= max_span {
            best_k = k;
        } else {
            break;
        }
    }

    let total_overflow = base_overflow.saturating_add(n.saturating_sub(best_k));
    (best_k, total_overflow)
}

pub(super) fn custom_axis_bounds(
    geom: &TaskbarGeometry,
    widget_w: i32,
    widget_h: i32,
) -> (i32, i32) {
    let scale = geom.scale();
    let pad = (8.0 * scale) as i32;
    let tray_gap = (6.0 * scale) as i32;
    match geom.orientation {
        TaskbarOrientation::Horizontal => {
            let min_x = geom.tray_rect.left + pad;
            let right_limit = (geom.notify_rect.left - widget_w - tray_gap)
                .min(geom.tray_rect.right - widget_w - pad);
            let max_x = right_limit.max(min_x);
            (min_x, max_x)
        }
        TaskbarOrientation::Vertical => {
            let min_y = geom.tray_rect.top + pad;
            let bottom_limit = (geom.notify_rect.top - widget_h - tray_gap)
                .min(geom.tray_rect.bottom - widget_h - pad);
            let max_y = bottom_limit.max(min_y);
            (min_y, max_y)
        }
    }
}

pub(super) fn axis_to_custom_ratio(pos: i32, min_pos: i32, max_pos: i32) -> f32 {
    ((pos - min_pos) as f32 / (max_pos - min_pos).max(1) as f32).clamp(0.0, 1.0)
}

pub(super) fn compute_widget_pos(
    geom: &TaskbarGeometry,
    widget_w: i32,
    widget_h: i32,
    pos: TaskbarPosition,
    custom_ratio: Option<f32>,
) -> (i32, i32) {
    let scale = geom.scale();
    match geom.orientation {
        TaskbarOrientation::Horizontal => {
            let raw_x = match pos {
                TaskbarPosition::NearTray => geom
                    .notify_rect
                    .left
                    .saturating_sub(widget_w)
                    .saturating_sub((6.0 * scale) as i32),
                TaskbarPosition::Custom => {
                    let (min_x, max_x) = custom_axis_bounds(geom, widget_w, widget_h);
                    let ratio = custom_ratio
                        .filter(|v| v.is_finite())
                        .unwrap_or(0.5)
                        .clamp(0.0, 1.0);
                    min_x
                        .saturating_add((max_x.saturating_sub(min_x) as f32 * ratio).round() as i32)
                }
            };
            let clamp_min = geom.tray_rect.left;
            let clamp_max = geom.tray_rect.right.saturating_sub(widget_w).max(clamp_min);
            let x = raw_x.clamp(clamp_min, clamp_max);
            let y = geom
                .tray_rect
                .top
                .saturating_add(geom.tray_height().saturating_sub(widget_h) / 2);
            (x, y)
        }
        TaskbarOrientation::Vertical => {
            let raw_y = match pos {
                TaskbarPosition::NearTray => geom
                    .notify_rect
                    .top
                    .saturating_sub(widget_h)
                    .saturating_sub((6.0 * scale) as i32),
                TaskbarPosition::Custom => {
                    let (min_y, max_y) = custom_axis_bounds(geom, widget_w, widget_h);
                    let ratio = custom_ratio
                        .filter(|v| v.is_finite())
                        .unwrap_or(0.5)
                        .clamp(0.0, 1.0);
                    min_y
                        .saturating_add((max_y.saturating_sub(min_y) as f32 * ratio).round() as i32)
                }
            };
            let clamp_min = geom.tray_rect.top;
            let clamp_max = geom
                .tray_rect
                .bottom
                .saturating_sub(widget_h)
                .max(clamp_min);
            let y = raw_y.clamp(clamp_min, clamp_max);
            let x = geom
                .tray_rect
                .left
                .saturating_add(geom.tray_width().saturating_sub(widget_w) / 2);
            (x, y)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn horiz_geom(height: i32, dpi: u32) -> TaskbarGeometry {
        TaskbarGeometry {
            tray_rect: RECT {
                left: 0,
                top: 1080 - height,
                right: 1920,
                bottom: 1080,
            },
            notify_rect: RECT {
                left: 1620,
                top: 1080 - height,
                right: 1920,
                bottom: 1080,
            },
            dpi,
            orientation: TaskbarOrientation::Horizontal,
            icons_centered: true,
        }
    }

    fn vert_geom(width: i32, dpi: u32, right_edge: bool) -> TaskbarGeometry {
        let (left, right) = if right_edge {
            (1920 - width, 1920)
        } else {
            (0, width)
        };
        TaskbarGeometry {
            tray_rect: RECT {
                left,
                top: 0,
                right,
                bottom: 1080,
            },
            notify_rect: RECT {
                left,
                top: 900,
                right,
                bottom: 1080,
            },
            dpi,
            orientation: TaskbarOrientation::Vertical,
            icons_centered: false,
        }
    }

    #[test]
    fn classifies_horizontal_standard_and_small_across_dpis() {
        assert_eq!(
            classify_layout(&horiz_geom(48, 96)),
            LayoutMode::HorizontalStandard
        );
        assert_eq!(
            classify_layout(&horiz_geom(40, 96)),
            LayoutMode::HorizontalSmall
        );
        assert_eq!(
            classify_layout(&horiz_geom(32, 96)),
            LayoutMode::HorizontalSmall
        );
        // 150% DPI: 72px physical == 48px logical (standard), 54px physical == 36px logical (small).
        assert_eq!(
            classify_layout(&horiz_geom(72, 144)),
            LayoutMode::HorizontalStandard
        );
        assert_eq!(
            classify_layout(&horiz_geom(54, 144)),
            LayoutMode::HorizontalSmall
        );
        // 200% DPI: 96px physical == 48px logical (standard), 72px physical == 36px logical (small).
        assert_eq!(
            classify_layout(&horiz_geom(96, 192)),
            LayoutMode::HorizontalStandard
        );
        assert_eq!(
            classify_layout(&horiz_geom(72, 192)),
            LayoutMode::HorizontalSmall
        );
    }

    #[test]
    fn classifies_vertical_standard_and_narrow_across_dpis() {
        assert_eq!(
            classify_layout(&vert_geom(62, 96, false)),
            LayoutMode::VerticalStandard
        );
        assert_eq!(
            classify_layout(&vert_geom(76, 96, true)),
            LayoutMode::VerticalStandard
        );
        assert_eq!(
            classify_layout(&vert_geom(52, 96, false)),
            LayoutMode::VerticalNarrow
        );
        assert_eq!(
            classify_layout(&vert_geom(40, 96, true)),
            LayoutMode::VerticalNarrow
        );
        // 150% DPI: 93px physical == 62px logical (standard), 72px physical == 48px logical (narrow).
        assert_eq!(
            classify_layout(&vert_geom(93, 144, false)),
            LayoutMode::VerticalStandard
        );
        assert_eq!(
            classify_layout(&vert_geom(72, 144, false)),
            LayoutMode::VerticalNarrow
        );
    }

    #[test]
    fn computes_horizontal_positions_and_clamps() {
        let geom = horiz_geom(48, 96);
        let (w, h) = (120, 36);
        assert_eq!(
            compute_widget_pos(&geom, w, h, TaskbarPosition::NearTray, None),
            (1494, 1038)
        );
        // Legacy "left" JSON alias resolves identically to NearTray.
        let legacy: TaskbarPosition = serde_json::from_str("\"left\"").unwrap();
        assert_eq!(legacy, TaskbarPosition::NearTray);
        assert_eq!(compute_widget_pos(&geom, w, h, legacy, None), (1494, 1038));

        let (min_x, max_x) = custom_axis_bounds(&geom, w, h);
        // Right limit stops cleanly before TrayNotifyWnd (never overlaps tray icons or clock).
        assert_eq!((min_x, max_x), (8, 1494));
        assert_eq!(
            compute_widget_pos(&geom, w, h, TaskbarPosition::Custom, Some(0.0)),
            (min_x, 1038)
        );
        assert_eq!(
            compute_widget_pos(&geom, w, h, TaskbarPosition::Custom, Some(1.0)),
            (1494, 1038)
        );
        let mid_x = compute_widget_pos(&geom, w, h, TaskbarPosition::Custom, Some(0.5)).0;
        assert_eq!(mid_x, 751);

        let ratio = axis_to_custom_ratio(mid_x, min_x, max_x);
        assert!((ratio - 0.5).abs() < 1e-3);
    }

    #[test]
    fn computes_vertical_positions_and_clamps_on_left_and_right_taskbars() {
        let left_bar = vert_geom(62, 96, false);
        let (w, h) = (56, 136);
        assert_eq!(
            compute_widget_pos(&left_bar, w, h, TaskbarPosition::NearTray, None),
            (3, 758)
        );
        // Vertical taskbars keep legacy "left" mapped to NearTray so Start is never covered.
        let legacy: TaskbarPosition = serde_json::from_str("\"left\"").unwrap();
        assert_eq!(compute_widget_pos(&left_bar, w, h, legacy, None), (3, 758));

        let (min_y, max_y) = custom_axis_bounds(&left_bar, w, h);
        // Bottom limit stops cleanly above TrayNotifyWnd on vertical taskbars too.
        assert_eq!((min_y, max_y), (8, 758));
        assert_eq!(
            compute_widget_pos(&left_bar, w, h, TaskbarPosition::Custom, Some(0.0)),
            (3, min_y)
        );
        assert_eq!(
            compute_widget_pos(&left_bar, w, h, TaskbarPosition::Custom, Some(1.0)),
            (3, 758)
        );
        let mid_y = compute_widget_pos(&left_bar, w, h, TaskbarPosition::Custom, Some(0.5)).1;
        assert!((axis_to_custom_ratio(mid_y, min_y, max_y) - 0.5).abs() < 1e-3);

        // Right-docked narrow vertical taskbar + edge clamping when notify_rect is near top.
        let mut right_bar = vert_geom(44, 96, true);
        right_bar.notify_rect.top = 20;
        let (x, y) = compute_widget_pos(&right_bar, 40, 150, TaskbarPosition::NearTray, None);
        assert_eq!(x, 1920 - 44 + 2);
        assert_eq!(y, 0);
    }

    #[test]
    fn effective_notify_rect_guards_against_stale_tray_bounds_on_orientation_flip() {
        let tray = RECT {
            left: 0,
            top: 0,
            right: 2560,
            bottom: 48,
        };
        // Normal taskbar: TrayNotifyWnd already covers chevron + Raiju icon (2334 <= 2368).
        let normal_notify = RECT {
            left: 2334,
            top: 0,
            right: 2560,
            bottom: 48,
        };
        let eff_normal = effective_notify_rect(
            &tray,
            &normal_notify,
            Some([2368, 12, 2392, 36]),
            TaskbarOrientation::Horizontal,
            1.0,
        );
        assert_eq!(eff_normal.left, 2334);

        // Fast Vertical -> Horizontal flip: TrayNotifyWnd lagged at 2358 while Raiju sits at 2342.
        let stale_notify = RECT {
            left: 2358,
            top: 0,
            right: 2560,
            bottom: 48,
        };
        let eff_stale = effective_notify_rect(
            &tray,
            &stale_notify,
            Some([2342, 12, 2366, 36]),
            TaskbarOrientation::Horizontal,
            1.0,
        );
        assert_eq!(eff_stale.left, 2308);

        // Out-of-taskbar icon rect is ignored.
        let eff_outside = effective_notify_rect(
            &tray,
            &stale_notify,
            Some([2342, 1400, 2366, 1424]),
            TaskbarOrientation::Horizontal,
            1.0,
        );
        assert_eq!(eff_outside.left, 2358);
    }

    #[test]
    fn legacy_left_preset_always_maps_to_near_tray_across_all_layouts() {
        let legacy: TaskbarPosition = serde_json::from_str("\"left\"").unwrap();
        assert_eq!(legacy, TaskbarPosition::NearTray);

        // Centered Win 11 horizontal taskbar: legacy "left" resolves to NearTray (1494px).
        let centered = horiz_geom(48, 96);
        assert_eq!(
            compute_widget_pos(&centered, 120, 36, legacy, None),
            (1494, 1038)
        );

        // Left-aligned horizontal taskbar: legacy "left" resolves to NearTray (1494px).
        let mut left_aligned = horiz_geom(48, 96);
        left_aligned.icons_centered = false;
        assert_eq!(
            compute_widget_pos(&left_aligned, 120, 36, legacy, None),
            (1494, 1038)
        );

        // Vertical taskbar: legacy "left" resolves to NearTray above TrayNotifyWnd (758px).
        let vert_left = vert_geom(62, 96, false);
        assert_eq!(
            compute_widget_pos(&vert_left, 56, 136, legacy, None),
            (3, 758)
        );
    }

    #[test]
    fn fits_all_six_devices_on_1080p_and_1440p_without_overflow() {
        // 1920x1080 centered taskbar: avail = 1620 -> max_span = 616px.
        let geom_1080 = horiz_geom(48, 96);
        let span_1080 = max_widget_span(&geom_1080);
        assert_eq!(span_1080, 616);

        // 6 MiniRing-sized slots (~60px each) + 14px gaps + 18px padding = 448px <= 616px.
        let six_slots = [60; 6];
        assert_eq!(
            fit_visible_count(&six_slots, 14, 18, span_1080, 0, 22),
            (6, 0)
        );

        // 2560x1440 centered taskbar: avail = 2260 -> max_span = 859px, fits all 8 slots.
        let geom_1440 = TaskbarGeometry {
            tray_rect: RECT {
                left: 0,
                top: 1392,
                right: 2560,
                bottom: 1440,
            },
            notify_rect: RECT {
                left: 2260,
                top: 1392,
                right: 2560,
                bottom: 1440,
            },
            dpi: 96,
            orientation: TaskbarOrientation::Horizontal,
            icons_centered: true,
        };
        let eight_slots = [62; 8];
        assert_eq!(
            fit_visible_count(&eight_slots, 14, 18, max_widget_span(&geom_1440), 0, 22),
            (8, 0)
        );
    }

    #[test]
    fn trims_narrow_taskbar_and_reserves_badge_space() {
        // 1366x768 centered taskbar: avail = 1100 -> max_span = 418px.
        let narrow_1366 = TaskbarGeometry {
            tray_rect: RECT {
                left: 0,
                top: 720,
                right: 1366,
                bottom: 768,
            },
            notify_rect: RECT {
                left: 1100,
                top: 720,
                right: 1366,
                bottom: 768,
            },
            dpi: 96,
            orientation: TaskbarOrientation::Horizontal,
            icons_centered: true,
        };
        let span = max_widget_span(&narrow_1366);
        assert_eq!(span, 418);

        // 8 slots of 60px + 14px gaps + 18px pad = 596px > 418px.
        // 5 slots + 5 gaps + 22px badge + 18px pad = 300 + 70 + 22 + 18 = 410px <= 418px.
        let eight_slots = [60; 8];
        assert_eq!(fit_visible_count(&eight_slots, 14, 18, span, 0, 22), (5, 3));

        // Base overflow reserves badge space even when items alone would barely fit.
        // 5 slots alone = 18 + 300 + 56 = 374px <= 400px,
        // but with base_overflow=2 and badge=22 -> 374 + 14 + 22 = 410px > 400px -> drops to 4 (+3).
        let five_slots = [60; 5];
        assert_eq!(fit_visible_count(&five_slots, 14, 18, 400, 2, 22), (4, 3));

        // Extremely small budget still guarantees at least 1 visible item.
        assert_eq!(fit_visible_count(&eight_slots, 14, 18, 40, 1, 22), (1, 8));
        assert_eq!(fit_visible_count(&[], 14, 18, 400, 0, 22), (0, 0));
    }

    #[test]
    fn vertical_max_span_scales_and_trims_cleanly() {
        let vert_1080 = vert_geom(62, 96, false);
        assert_eq!(max_widget_span(&vert_1080), 405);
        // 8 vertical slots of 38px + 7*10px gaps + 16px pad = 390px <= 405px.
        assert_eq!(
            fit_visible_count(&[38; 8], 10, 16, max_widget_span(&vert_1080), 0, 15),
            (8, 0)
        );
        // Shorter vertical budget (250px): 4 slots + 4*10 + 15 + 16 = 223 <= 250; 5 slots = 271 > 250.
        assert_eq!(fit_visible_count(&[38; 8], 10, 16, 250, 0, 15), (4, 4));
    }

    #[test]
    fn secondary_notify_rect_handles_clock_win11_and_negative_monitors() {
        // Negative-coord 1920x1080 monitor left of primary, Win11 XAML at 100% DPI.
        let left_tray = RECT {
            left: -1920,
            top: 1032,
            right: 0,
            bottom: 1080,
        };
        let win11_no_clock = compute_secondary_notify_rect(
            left_tray,
            None,
            true,
            TaskbarOrientation::Horizontal,
            1.0,
        );
        assert_eq!(win11_no_clock.left, -100);
        assert_eq!(win11_no_clock.right, 0);

        // Mixed DPI (125%): 100 * 1.25 = 125px reserved.
        let scaled_tray = RECT {
            left: 0,
            top: 1380,
            right: 2560,
            bottom: 1440,
        };
        let win11_125 = compute_secondary_notify_rect(
            scaled_tray,
            None,
            true,
            TaskbarOrientation::Horizontal,
            1.25,
        );
        assert_eq!(win11_125.left, 2435);

        // Win10 secondary without clock reserves only 8px.
        let win10 = compute_secondary_notify_rect(
            left_tray,
            None,
            false,
            TaskbarOrientation::Horizontal,
            1.0,
        );
        assert_eq!(win10.left, -8);

        // Valid child clock window wins over fallback estimate.
        let clock = RECT {
            left: -74,
            top: 1032,
            right: 0,
            bottom: 1080,
        };
        let from_clock = compute_secondary_notify_rect(
            left_tray,
            Some(clock),
            true,
            TaskbarOrientation::Horizontal,
            1.0,
        );
        assert_eq!(from_clock.left, -74);

        // Disjoint/bogus clock rect falls back cleanly.
        let bogus = RECT {
            left: 200,
            top: 1032,
            right: 300,
            bottom: 1080,
        };
        let fallback = compute_secondary_notify_rect(
            left_tray,
            Some(bogus),
            true,
            TaskbarOrientation::Horizontal,
            1.0,
        );
        assert_eq!(fallback.left, -100);

        // Vertical Win11 secondary taskbar reserves 56 * scale on bottom edge.
        let vert_tray = RECT {
            left: -62,
            top: 0,
            right: 0,
            bottom: 1080,
        };
        let vert = compute_secondary_notify_rect(
            vert_tray,
            None,
            true,
            TaskbarOrientation::Vertical,
            1.25,
        );
        assert_eq!(vert.top, 1080 - 70);
    }
}
