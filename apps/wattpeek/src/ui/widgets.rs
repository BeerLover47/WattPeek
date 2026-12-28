use super::icons::{draw_header_icon, HeaderIcon};
use super::theme::{LayoutStyle, ThemePalette};
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Layout, Pos2, RichText, Sense, Stroke, Vec2,
};

#[derive(Default)]
pub(super) struct SmoothScrollState {
    offset_y: f32,
    target_y: f32,
    max_scroll_y: f32,
    last_rect: Option<egui::Rect>,
}

impl SmoothScrollState {
    pub(super) fn reset(&mut self) {
        self.offset_y = 0.0;
        self.target_y = 0.0;
    }

    pub(super) fn show<R>(
        &mut self,
        ui: &mut egui::Ui,
        id_salt: &str,
        max_height: f32,
        add_contents: impl FnOnce(&mut egui::Ui) -> R,
    ) {
        let hovered = self.last_rect.is_some_and(|rect| {
            ui.ctx()
                .input(|i| i.pointer.hover_pos().is_some_and(|pos| rect.contains(pos)))
        });

        if hovered {
            let wheel_y = ui.ctx().input_mut(|i| {
                let d = i.raw_scroll_delta.y;
                if d.abs() > 0.0 || i.smooth_scroll_delta.y.abs() > 0.0 {
                    i.raw_scroll_delta.y = 0.0;
                    i.smooth_scroll_delta.y = 0.0;
                }
                d
            });
            if wheel_y.abs() > 0.0 {
                self.target_y = (self.target_y - wheel_y * 1.35).clamp(0.0, self.max_scroll_y);
            }
        }

        let diff = self.target_y - self.offset_y;
        if diff.abs() > 0.25 {
            let dt = ui.ctx().input(|i| i.stable_dt).clamp(0.001, 0.05);
            let factor = 1.0 - (-18.0_f32 * dt).exp();
            self.offset_y += diff * factor;
            ui.ctx().request_repaint();
        } else {
            self.offset_y = self.target_y;
        }

        let applied_offset = self.offset_y;
        let out = egui::ScrollArea::vertical()
            .id_salt(id_salt)
            .max_height(max_height)
            .auto_shrink([false, false])
            .drag_to_scroll(false)
            .vertical_scroll_offset(applied_offset)
            .show(ui, add_contents);

        self.last_rect = Some(out.inner_rect);
        self.max_scroll_y = (out.content_size.y - out.inner_rect.height()).max(0.0);

        if (out.state.offset.y - applied_offset).abs() > 0.01 {
            self.offset_y = out.state.offset.y.clamp(0.0, self.max_scroll_y);
            self.target_y = self.offset_y;
        } else {
            self.target_y = self.target_y.clamp(0.0, self.max_scroll_y);
            self.offset_y = self.offset_y.clamp(0.0, self.max_scroll_y);
        }
    }
}

pub(super) fn header_icon_button(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    style: LayoutStyle,
    icon: HeaderIcon,
    active: bool,
    tooltip: &str,
) -> egui::Response {
    let size = Vec2::splat(style.icon_btn_size);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let bg = if active {
        pal.primary
    } else if resp.hovered() {
        pal.btn_hover
    } else {
        Color32::TRANSPARENT
    };
    let fg = if active {
        Color32::WHITE
    } else if resp.hovered() {
        pal.text
    } else {
        pal.muted
    };

    let p = ui.painter_at(rect);
    let rad = CornerRadius::same(style.control_radius);
    if bg != Color32::TRANSPARENT {
        p.rect_filled(rect, rad, bg);
    }
    if active {
        p.rect_stroke(
            rect,
            rad,
            Stroke::new(1.0_f32, pal.primary),
            egui::StrokeKind::Inside,
        );
    }

    draw_header_icon(&p, rect, icon, fg);

    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_ui(|ui| {
            ui.set_max_width(210.0);
            ui.add(egui::Label::new(tooltip).wrap());
        })
}

/// Narrow (~12px) dropdown chevron segment attached to a header icon button.
#[cfg(target_os = "windows")]
pub(super) fn header_chevron_button(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    style: LayoutStyle,
    open: bool,
    tooltip: &str,
) -> egui::Response {
    let size = Vec2::new(12.0, style.icon_btn_size);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter_at(rect);
    let rad = CornerRadius::same(style.control_radius.min(6));
    if open || resp.hovered() {
        p.rect_filled(rect, rad, pal.btn_hover);
    }
    let fg = if open || resp.hovered() {
        pal.text
    } else {
        pal.muted
    };
    let c = rect.center();
    let (hw, hh) = (3.2_f32, 2.2_f32);
    let pts = if open {
        vec![
            Pos2::new(c.x - hw, c.y + hh * 0.5),
            Pos2::new(c.x + hw, c.y + hh * 0.5),
            Pos2::new(c.x, c.y - hh * 1.1),
        ]
    } else {
        vec![
            Pos2::new(c.x - hw, c.y - hh * 0.5),
            Pos2::new(c.x + hw, c.y - hh * 0.5),
            Pos2::new(c.x, c.y + hh * 1.1),
        ]
    };
    p.add(egui::Shape::convex_polygon(pts, fg, Stroke::NONE));
    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_ui(|ui| {
            ui.set_max_width(210.0);
            ui.add(egui::Label::new(tooltip).wrap());
        })
}

#[derive(Clone, Copy)]
pub(super) struct ButtonColors {
    pub(super) bg: Color32,
    pub(super) hover: Color32,
    pub(super) border: Color32,
    pub(super) fg: Color32,
}

impl ButtonColors {
    pub(super) fn neutral(pal: &ThemePalette) -> Self {
        Self {
            bg: pal.btn_bg,
            hover: pal.btn_hover,
            border: pal.border,
            fg: pal.text,
        }
    }

    pub(super) fn primary(pal: &ThemePalette) -> Self {
        Self {
            bg: pal.primary,
            hover: pal.primary_hover,
            border: pal.primary,
            fg: Color32::WHITE,
        }
    }
}

pub(super) fn action_pill_button(
    ui: &mut egui::Ui,
    style: LayoutStyle,
    text: &str,
    colors: ButtonColors,
    width: Option<f32>,
) -> egui::Response {
    let font = egui::FontId::proportional(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font, colors.fg);
    let w = width.unwrap_or(galley.size().x + 22.0);
    let h = style.btn_height;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());

    let fill = if resp.hovered() {
        colors.hover
    } else if colors.bg != colors.border {
        Color32::TRANSPARENT
    } else {
        colors.bg
    };
    let rad = CornerRadius::same(style.control_radius);
    let p = ui.painter_at(rect);
    if fill != Color32::TRANSPARENT {
        p.rect_filled(rect, rad, fill);
    }
    let stroke_col = Color32::from_rgba_unmultiplied(
        colors.border.r(),
        colors.border.g(),
        colors.border.b(),
        120,
    );
    p.rect_stroke(
        rect,
        rad,
        Stroke::new(1.0_f32, stroke_col),
        egui::StrokeKind::Inside,
    );
    p.galley(
        Pos2::new(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        colors.fg,
    );

    resp.on_hover_cursor(CursorIcon::PointingHand)
}

pub(super) fn toggle_switch(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    style: LayoutStyle,
    label: &str,
    value: &mut bool,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(13.0).color(pal.text));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(36.0, 20.0), Sense::click());
            if resp.clicked() {
                *value = !*value;
                changed = true;
            }
            let bg = if *value {
                Color32::from_rgb(52, 211, 153)
            } else if resp.hovered() {
                pal.btn_hover
            } else {
                pal.bar_track
            };
            let p = ui.painter_at(rect);
            let rad = CornerRadius::same(style.switch_radius);
            p.rect_filled(rect, rad, bg);
            let r = (rect.height() - 6.0) * 0.5;
            let knob_x = if *value {
                rect.right() - r - 3.0
            } else {
                rect.left() + r + 3.0
            };
            p.circle_filled(Pos2::new(knob_x, rect.center().y), r, Color32::WHITE);
            if ui.is_enabled() {
                resp.on_hover_cursor(CursorIcon::PointingHand);
            }
        });
    });
    changed
}

pub(super) fn custom_checkbox(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    checked: &mut bool,
    label: &str,
) -> egui::Response {
    let font = egui::FontId::proportional(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, pal.text);
    let box_sz = 16.0_f32;
    let gap = 8.0_f32;
    let h = box_sz.max(galley.size().y).max(20.0);
    let w = (box_sz + gap + galley.size().x + 2.0).max(box_sz);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if resp.clicked() {
        *checked = !*checked;
    }

    let box_rect = egui::Rect::from_center_size(
        Pos2::new(rect.left() + box_sz * 0.5, rect.center().y),
        Vec2::splat(box_sz),
    );
    let rad = CornerRadius::same(4);
    let p = ui.painter_at(rect);
    if *checked {
        let fill = if resp.hovered() {
            pal.primary_hover
        } else {
            pal.primary
        };
        p.rect_filled(box_rect, rad, fill);
        let c = box_rect.center();
        let pts = vec![
            Pos2::new(c.x - 3.9, c.y + 0.1),
            Pos2::new(c.x - 1.1, c.y + 3.0),
            Pos2::new(c.x + 4.1, c.y - 2.9),
        ];
        p.add(egui::Shape::line(pts, Stroke::new(1.8_f32, Color32::WHITE)));
    } else {
        let bg = if resp.hovered() {
            pal.btn_hover
        } else {
            pal.shell
        };
        let border = if resp.hovered() {
            pal.primary
        } else {
            pal.border
        };
        p.rect_filled(box_rect, rad, bg);
        p.rect_stroke(
            box_rect,
            rad,
            Stroke::new(1.0_f32, border),
            egui::StrokeKind::Inside,
        );
    }

    let text_pos = Pos2::new(
        box_rect.right() + gap,
        rect.center().y - galley.size().y * 0.5,
    );
    p.galley(text_pos, galley, pal.text);

    resp.on_hover_cursor(CursorIcon::PointingHand)
}

pub(crate) fn sparkline_y_bounds(history: &[(u64, u8)]) -> (u8, u8) {
    if history.is_empty() {
        return (0, 100);
    }
    let (min_p, max_p) = history.iter().fold((100_u8, 0_u8), |(lo, hi), &(_, p)| {
        let p = p.min(100);
        (lo.min(p), hi.max(p))
    });
    let mut lo = min_p.saturating_sub(5);
    let mut hi = max_p.saturating_add(5).min(100);
    if hi.saturating_sub(lo) < 15 {
        let deficit = 15 - hi.saturating_sub(lo);
        let add_lo = deficit / 2;
        let add_hi = deficit - add_lo;
        lo = lo.saturating_sub(add_lo);
        hi = hi.saturating_add(add_hi).min(100);
        if hi.saturating_sub(lo) < 15 {
            if hi == 100 {
                lo = 100_u8.saturating_sub(15);
            } else if lo == 0 {
                hi = 15;
            }
        }
    }
    (lo, hi)
}

pub(crate) fn sparkline_points_scaled(
    history: &[(u64, u8)],
    rect: egui::Rect,
    y_min: u8,
    y_max: u8,
) -> Vec<egui::Pos2> {
    if history.is_empty() {
        return Vec::new();
    }

    let mut min_ts = u64::MAX;
    let mut max_ts = u64::MIN;
    for &(ts, _) in history {
        if ts < min_ts {
            min_ts = ts;
        }
        if ts > max_ts {
            max_ts = ts;
        }
    }

    let single_x = history.len() == 1 || max_ts == min_ts;
    let ts_span = (max_ts - min_ts) as f64;
    let height = rect.height();
    let y_span = f32::from(y_max.saturating_sub(y_min).max(1));

    history
        .iter()
        .map(|&(ts, pct)| {
            let x = if single_x {
                rect.center().x
            } else {
                let t = ((ts - min_ts) as f64 / ts_span) as f32;
                rect.left() + t * rect.width()
            };
            let clamped = f32::from(pct.min(100));
            let norm = ((clamped - f32::from(y_min)) / y_span).clamp(0.0, 1.0);
            let y = rect.bottom() - norm * height;
            Pos2::new(x, y)
        })
        .collect()
}

#[cfg(test)]
pub(crate) fn sparkline_points(history: &[(u64, u8)], rect: egui::Rect) -> Vec<egui::Pos2> {
    let (y_min, y_max) = sparkline_y_bounds(history);
    sparkline_points_scaled(history, rect, y_min, y_max)
}

pub(super) fn draw_sparkline_interactive(
    ui: &mut egui::Ui,
    history: &[(u64, u8)],
    accent: Color32,
    pal: &ThemePalette,
) -> Option<(u64, u8)> {
    let width = ui.available_width().max(60.0);
    let height = 54.0_f32;
    let (outer_rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let plot_rect = outer_rect.shrink2(Vec2::new(2.0, 4.0));
    let p = ui.painter_at(outer_rect);

    let grid_color = Color32::from_rgba_unmultiplied(
        pal.border.r(),
        pal.border.g(),
        pal.border.b(),
        if pal.is_light { 140 } else { 95 },
    );
    let grid_stroke = Stroke::new(1.0_f32, grid_color);
    for y in [plot_rect.top(), plot_rect.center().y, plot_rect.bottom()] {
        p.line_segment(
            [
                Pos2::new(plot_rect.left(), y),
                Pos2::new(plot_rect.right(), y),
            ],
            grid_stroke,
        );
    }

    let (y_min, y_max) = sparkline_y_bounds(history);
    let points = sparkline_points_scaled(history, plot_rect, y_min, y_max);

    match points.len() {
        0 => {}
        1 => {
            p.circle_filled(points[0], 3.0_f32, accent);
        }
        _ => {
            // Subtle translucent area fill beneath the curve.
            let fill_col = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 28);
            let mut mesh = egui::Mesh::default();
            for pair in points.windows(2) {
                let a = pair[0];
                let b = pair[1];
                let base = mesh.vertices.len() as u32;
                mesh.colored_vertex(a, fill_col);
                mesh.colored_vertex(b, fill_col);
                mesh.colored_vertex(Pos2::new(b.x, plot_rect.bottom()), fill_col);
                mesh.colored_vertex(Pos2::new(a.x, plot_rect.bottom()), fill_col);
                mesh.add_triangle(base, base + 1, base + 2);
                mesh.add_triangle(base, base + 2, base + 3);
            }
            p.add(egui::Shape::mesh(mesh));

            let last = *points.last().unwrap();
            p.add(egui::Shape::line(
                points.clone(),
                Stroke::new(1.8_f32, accent),
            ));
            p.circle_filled(last, 2.5_f32, accent);
        }
    }

    // Tiny corner Y-axis bounds labels.
    if !history.is_empty() {
        let label_col = Color32::from_rgba_unmultiplied(
            pal.muted.r(),
            pal.muted.g(),
            pal.muted.b(),
            if pal.is_light { 190 } else { 155 },
        );
        let label_font = egui::FontId::proportional(9.0);
        p.text(
            Pos2::new(plot_rect.left() + 2.0, plot_rect.top() + 1.0),
            egui::Align2::LEFT_TOP,
            format!("{y_max}%"),
            label_font.clone(),
            label_col,
        );
        p.text(
            Pos2::new(plot_rect.left() + 2.0, plot_rect.bottom() - 1.0),
            egui::Align2::LEFT_BOTTOM,
            format!("{y_min}%"),
            label_font,
            label_col,
        );
    }

    // Interactive hover readout: snap to nearest point by X.
    if resp.hovered() && !points.is_empty() {
        if let Some(hover_pos) = resp.hover_pos() {
            let mut best_idx = 0_usize;
            let mut best_dx = f32::INFINITY;
            for (idx, pt) in points.iter().enumerate() {
                let dx = (pt.x - hover_pos.x).abs();
                if dx < best_dx {
                    best_dx = dx;
                    best_idx = idx;
                }
            }
            let pt = points[best_idx];
            let hairline_col =
                Color32::from_rgba_unmultiplied(pal.muted.r(), pal.muted.g(), pal.muted.b(), 130);
            p.line_segment(
                [
                    Pos2::new(pt.x, plot_rect.top()),
                    Pos2::new(pt.x, plot_rect.bottom()),
                ],
                Stroke::new(1.0_f32, hairline_col),
            );
            let halo_col = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 72);
            p.circle_filled(pt, 4.8_f32, halo_col);
            p.circle_filled(pt, 3.0_f32, accent);
            p.circle_filled(pt, 1.3_f32, pal.card);
            return Some(history[best_idx]);
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::{sparkline_points, sparkline_y_bounds};
    use eframe::egui::{Pos2, Rect};

    fn test_rect() -> Rect {
        Rect::from_min_max(Pos2::new(10.0, 20.0), Pos2::new(110.0, 60.0))
    }

    #[test]
    fn sparkline_y_bounds_auto_scales_with_minimum_span() {
        assert_eq!(sparkline_y_bounds(&[]), (0, 100));
        // Small 2% drop (36 -> 34) expands to at least 15 percentage points.
        let (lo, hi) = sparkline_y_bounds(&[(100, 36), (200, 34)]);
        assert!(hi - lo >= 15);
        assert!(lo <= 34 && hi >= 36);
        assert_eq!((lo, hi), (28, 43));

        // Near 100% clamps upper bound to 100 and keeps 15-point span.
        assert_eq!(sparkline_y_bounds(&[(100, 100), (200, 99)]), (85, 100));
        // Near 0% clamps lower bound to 0 and keeps 15-point span.
        assert_eq!(sparkline_y_bounds(&[(100, 1), (200, 0)]), (0, 15));
        // Wide range pads by 5% on each side within 0..=100.
        assert_eq!(sparkline_y_bounds(&[(100, 20), (200, 80)]), (15, 85));
        assert_eq!(sparkline_y_bounds(&[(100, 0), (200, 100)]), (0, 100));
    }

    #[test]
    fn sparkline_points_empty() {
        let pts = sparkline_points(&[], test_rect());
        assert!(pts.is_empty());
    }

    #[test]
    fn sparkline_points_single_centered() {
        let rect = test_rect();
        for pct in [0_u8, 50, 100] {
            let pts = sparkline_points(&[(1_700_000_000, pct)], rect);
            assert_eq!(pts.len(), 1);
            assert!((pts[0].x - rect.center().x).abs() < 1e-4);
            assert!(pts[0].y >= rect.top() - 1e-4 && pts[0].y <= rect.bottom() + 1e-4);
        }
        // 0% sits at bottom, 100% sits at top.
        let low = sparkline_points(&[(10, 0)], rect);
        assert!((low[0].y - rect.bottom()).abs() < 1e-4);
        let high = sparkline_points(&[(10, 100)], rect);
        assert!((high[0].y - rect.top()).abs() < 1e-4);
    }

    #[test]
    fn sparkline_points_multiple_with_timestamps_and_auto_scale() {
        let rect = test_rect();
        // Full 0..=100 range keeps exact 0..100 mapping.
        let pts = sparkline_points(&[(100, 100), (150, 50), (200, 0)], rect);
        assert_eq!(pts.len(), 3);
        assert!((pts[0].x - rect.left()).abs() < 1e-4);
        assert!((pts[0].y - rect.top()).abs() < 1e-4);
        assert!((pts[1].x - rect.center().x).abs() < 1e-4);
        assert!((pts[1].y - rect.center().y).abs() < 1e-4);
        assert!((pts[2].x - rect.right()).abs() < 1e-4);
        assert!((pts[2].y - rect.bottom()).abs() < 1e-4);

        // Small 36% -> 34% drop has a clearly visible vertical slope (> 10% of plot height).
        let subtle = sparkline_points(&[(100, 36), (200, 34)], rect);
        assert!((subtle[0].x - rect.left()).abs() < 1e-4);
        assert!((subtle[1].x - rect.right()).abs() < 1e-4);
        let dy = subtle[1].y - subtle[0].y;
        assert!(
            dy > rect.height() * 0.1,
            "expected visible slope, got dy={dy}"
        );
    }

    #[test]
    fn sparkline_points_equal_timestamps_centered() {
        let rect = test_rect();
        let pts = sparkline_points(&[(500, 0), (500, 100)], rect);
        assert_eq!(pts.len(), 2);
        assert!((pts[0].x - rect.center().x).abs() < 1e-4);
        assert!((pts[0].y - rect.bottom()).abs() < 1e-4);
        assert!((pts[1].x - rect.center().x).abs() < 1e-4);
        assert!((pts[1].y - rect.top()).abs() < 1e-4);
    }

    #[test]
    fn sparkline_points_percent_over_100_clamped() {
        let rect = test_rect();
        let pts = sparkline_points(&[(10, 150), (20, 255)], rect);
        assert_eq!(pts.len(), 2);
        assert!((pts[0].y - rect.top()).abs() < 1e-4);
        assert!((pts[1].y - rect.top()).abs() < 1e-4);
    }

    #[test]
    fn sparkline_points_unsorted_and_duplicate_timestamps_are_safe() {
        let rect = test_rect();

        // Unsorted timestamps: min=100, max=300, must not underflow and stays in bounds.
        let unsorted = sparkline_points(&[(300, 20), (100, 100), (200, 50)], rect);
        assert_eq!(unsorted.len(), 3);
        assert!((unsorted[0].x - rect.right()).abs() < 1e-4);
        assert!((unsorted[1].x - rect.left()).abs() < 1e-4);
        assert!((unsorted[1].y - rect.top()).abs() < 1e-4);
        assert!((unsorted[2].x - rect.center().x).abs() < 1e-4);
        for pt in &unsorted {
            assert!(pt.x.is_finite() && pt.y.is_finite());
            assert!(pt.x >= rect.left() - 1e-4 && pt.x <= rect.right() + 1e-4);
            assert!(pt.y >= rect.top() - 1e-4 && pt.y <= rect.bottom() + 1e-4);
        }

        // Duplicate timestamps mixed with distinct timestamps.
        let dups = sparkline_points(&[(100, 80), (100, 60), (200, 40), (200, 20)], rect);
        assert_eq!(dups.len(), 4);
        assert!((dups[0].x - rect.left()).abs() < 1e-4);
        assert!((dups[1].x - rect.left()).abs() < 1e-4);
        assert!((dups[2].x - rect.right()).abs() < 1e-4);
        assert!((dups[3].x - rect.right()).abs() < 1e-4);
        assert!(dups[1].y > dups[0].y);
        assert!(dups[3].y > dups[2].y);
    }
}
