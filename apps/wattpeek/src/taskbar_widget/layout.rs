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
    /// `true` only on horizontal taskbars with centered icons (where the far-left edge is free).
    pub left_available: bool,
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
                TaskbarPosition::Left => {
                    if geom.left_available {
                        geom.tray_rect.left.saturating_add((12.0 * scale) as i32)
                    } else {
                        geom.notify_rect
                            .left
                            .saturating_sub(widget_w)
                            .saturating_sub((6.0 * scale) as i32)
                    }
                }
                TaskbarPosition::Custom => {
                    let (min_x, max_x) = custom_axis_bounds(geom, widget_w, widget_h);
                    let ratio = custom_ratio.unwrap_or(0.5).clamp(0.0, 1.0);
                    min_x + ((max_x - min_x) as f32 * ratio).round() as i32
                }
            };
            let clamp_min = geom.tray_rect.left;
            let clamp_max = (geom.tray_rect.right - widget_w).max(clamp_min);
            let x = raw_x.clamp(clamp_min, clamp_max);
            let y = geom.tray_rect.top + (geom.tray_height() - widget_h) / 2;
            (x, y)
        }
        TaskbarOrientation::Vertical => {
            let raw_y = match pos {
                TaskbarPosition::NearTray | TaskbarPosition::Left => geom
                    .notify_rect
                    .top
                    .saturating_sub(widget_h)
                    .saturating_sub((6.0 * scale) as i32),
                TaskbarPosition::Custom => {
                    let (min_y, max_y) = custom_axis_bounds(geom, widget_w, widget_h);
                    let ratio = custom_ratio.unwrap_or(0.5).clamp(0.0, 1.0);
                    min_y + ((max_y - min_y) as f32 * ratio).round() as i32
                }
            };
            let clamp_min = geom.tray_rect.top;
            let clamp_max = (geom.tray_rect.bottom - widget_h).max(clamp_min);
            let y = raw_y.clamp(clamp_min, clamp_max);
            let x = geom.tray_rect.left + (geom.tray_width() - widget_w) / 2;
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
            left_available: true,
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
            left_available: false,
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
        assert_eq!(
            compute_widget_pos(&geom, w, h, TaskbarPosition::Left, None),
            (12, 1038)
        );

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
        // Vertical taskbars always fall back Left to NearTray so Start at the top is never covered.
        assert_eq!(
            compute_widget_pos(&left_bar, w, h, TaskbarPosition::Left, None),
            (3, 758)
        );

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
    fn left_preset_falls_back_to_near_tray_when_left_edge_is_occupied() {
        // Centered Win 11 horizontal taskbar: Left stays at far left (12px).
        let centered = horiz_geom(48, 96);
        assert_eq!(
            compute_widget_pos(&centered, 120, 36, TaskbarPosition::Left, None),
            (12, 1038)
        );

        // Left-aligned horizontal taskbar: Left cleanly falls back to NearTray (1494px).
        let mut left_aligned = horiz_geom(48, 96);
        left_aligned.left_available = false;
        assert_eq!(
            compute_widget_pos(&left_aligned, 120, 36, TaskbarPosition::Left, None),
            (1494, 1038)
        );

        // Vertical taskbar: Left cleanly falls back to NearTray above TrayNotifyWnd (758px).
        let vert_left = vert_geom(62, 96, false);
        assert_eq!(
            compute_widget_pos(&vert_left, 56, 136, TaskbarPosition::Left, None),
            (3, 758)
        );
    }
}
