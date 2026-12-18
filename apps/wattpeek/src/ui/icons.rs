use battmon_core::DeviceCategory;
#[cfg(target_os = "windows")]
use battmon_core::OverlayPosition;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use std::f32::consts::PI;

#[derive(Clone, Copy)]
pub(super) enum HeaderIcon {
    Refresh,
    #[cfg(target_os = "windows")]
    MiniBar(OverlayPosition),
    Check,
    Settings,
    Close,
}

pub(super) fn draw_header_icon(painter: &egui::Painter, rect: Rect, icon: HeaderIcon, fg: Color32) {
    let c = rect.center();
    let s = Stroke::new(1.6_f32, fg);
    match icon {
        HeaderIcon::Close => {
            painter.line_segment(
                [
                    Pos2::new(c.x - 4.2, c.y - 4.2),
                    Pos2::new(c.x + 4.2, c.y + 4.2),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + 4.2, c.y - 4.2),
                    Pos2::new(c.x - 4.2, c.y + 4.2),
                ],
                s,
            );
        }
        HeaderIcon::Settings => {
            // Classic 8-tooth gear: thick body ring with 8 square-ish teeth + hollow hub.
            let body_r = 4.6_f32;
            let tooth_inner = 4.0_f32;
            let tooth_outer = 6.6_f32;
            let tooth_stroke = Stroke::new(2.3_f32, fg);
            for i in 0..8 {
                let a = i as f32 * PI / 4.0;
                let (sin, cos) = a.sin_cos();
                painter.line_segment(
                    [
                        Pos2::new(c.x + tooth_inner * cos, c.y + tooth_inner * sin),
                        Pos2::new(c.x + tooth_outer * cos, c.y + tooth_outer * sin),
                    ],
                    tooth_stroke,
                );
            }
            painter.circle_stroke(c, body_r, Stroke::new(1.9_f32, fg));
            painter.circle_stroke(c, 1.7_f32, Stroke::new(1.3_f32, fg));
        }
        HeaderIcon::Refresh => {
            // ~290° clockwise arc with a filled arrowhead at its end (tangent direction).
            let r = 5.0_f32;
            let start = -PI / 2.0 + 0.62;
            let sweep = 290.0_f32.to_radians();
            let segs = 20;
            let pts: Vec<Pos2> = (0..=segs)
                .map(|i| {
                    let a = start + (i as f32 / segs as f32) * sweep;
                    Pos2::new(c.x + r * a.cos(), c.y + r * a.sin())
                })
                .collect();
            painter.add(egui::Shape::line(pts, s));

            let end_a = start + sweep;
            let tip_base = Pos2::new(c.x + r * end_a.cos(), c.y + r * end_a.sin());
            // Clockwise tangent (screen coords, y down) and outward radial direction.
            let tangent = Vec2::new(-end_a.sin(), end_a.cos());
            let radial = Vec2::new(end_a.cos(), end_a.sin());
            let head_len = 3.6_f32;
            let head_half = 2.9_f32;
            let tip = tip_base + tangent * head_len;
            let left = tip_base + radial * head_half - tangent * 0.4;
            let right = tip_base - radial * head_half - tangent * 0.4;
            painter.add(egui::Shape::convex_polygon(
                vec![tip, left, right],
                fg,
                Stroke::NONE,
            ));
        }
        #[cfg(target_os = "windows")]
        HeaderIcon::MiniBar(position) => {
            // Mini screen outline (13×9) with an indicator at the active overlay anchor.
            let screen = Rect::from_center_size(c, Vec2::new(13.0, 9.0));
            painter.rect_stroke(
                screen,
                CornerRadius::same(2),
                Stroke::new(1.3_f32, fg),
                egui::StrokeKind::Middle,
            );
            let inner = screen.shrink(2.2);
            let bar = Vec2::new(4.2, 1.9);
            let indicator = |x: f32, y: f32| Rect::from_center_size(Pos2::new(x, y), bar);
            let (lx, cx, rx) = (
                inner.left() + bar.x * 0.5,
                inner.center().x,
                inner.right() - bar.x * 0.5,
            );
            let (ty, by) = (inner.top() + bar.y * 0.5, inner.bottom() - bar.y * 0.5);
            let rect = match position {
                OverlayPosition::TopLeft => Some(indicator(lx, ty)),
                OverlayPosition::TopCenter => Some(indicator(cx, ty)),
                OverlayPosition::TopRight => Some(indicator(rx, ty)),
                OverlayPosition::BottomLeft => Some(indicator(lx, by)),
                OverlayPosition::BottomCenter => Some(indicator(cx, by)),
                OverlayPosition::BottomRight => Some(indicator(rx, by)),
                OverlayPosition::Custom => None,
            };
            let accent = Color32::from_rgb(96, 205, 255);
            match rect {
                Some(r) => {
                    painter.rect_filled(r, CornerRadius::same(1), accent);
                }
                None => {
                    let cs = Stroke::new(1.0_f32, fg);
                    painter
                        .line_segment([Pos2::new(c.x - 2.6, c.y), Pos2::new(c.x + 2.6, c.y)], cs);
                    painter
                        .line_segment([Pos2::new(c.x, c.y - 2.2), Pos2::new(c.x, c.y + 2.2)], cs);
                    painter.circle_filled(c, 1.3_f32, accent);
                }
            }
        }
        HeaderIcon::Check => {
            painter.line_segment(
                [
                    Pos2::new(c.x - 4.2, c.y + 0.2),
                    Pos2::new(c.x - 1.2, c.y + 3.4),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - 1.2, c.y + 3.4),
                    Pos2::new(c.x + 4.4, c.y - 3.2),
                ],
                s,
            );
        }
    }
}

pub(super) fn draw_category_icon_scaled(
    painter: &egui::Painter,
    rect: Rect,
    category: DeviceCategory,
    color: Color32,
    bg_cutout: Color32,
    k: f32,
) {
    let c = rect.center();
    match category {
        DeviceCategory::Mouse => {
            let body = Rect::from_center_size(c, Vec2::new(14.0 * k, 21.0 * k));
            painter.rect_filled(
                body,
                CornerRadius::same((7.0 * k).round().max(2.0) as u8),
                color,
            );
            let wheel = Rect::from_center_size(
                Pos2::new(c.x, body.top() + 5.8 * k),
                Vec2::new((2.2 * k).max(1.2), (4.6 * k).max(2.4)),
            );
            painter.rect_filled(
                wheel,
                CornerRadius::same((1.1 * k).round().max(1.0) as u8),
                bg_cutout,
            );
        }
        DeviceCategory::Keyboard => {
            let body = Rect::from_center_size(c, Vec2::new(22.0 * k, 14.0 * k));
            let body_rad = CornerRadius::same((2.6 * k).round().max(1.0) as u8);
            painter.rect_filled(body, body_rad, color);
            if k < 0.85 {
                // Compact scale: 1 crisp row of keys + spacebar so rows never blur together.
                let kw = (2.4 * k).max(1.4);
                let kh = (2.2 * k).max(1.3);
                for dx in [-6.4_f32, -2.15, 2.15, 6.4] {
                    let key_rect = Rect::from_center_size(
                        Pos2::new(c.x + dx * k, c.y - 2.3 * k),
                        Vec2::new(kw, kh),
                    );
                    painter.rect_filled(key_rect, CornerRadius::ZERO, bg_cutout);
                }
                let space_rect = Rect::from_center_size(
                    Pos2::new(c.x, c.y + 2.6 * k),
                    Vec2::new((11.5 * k).max(5.0), (2.0 * k).max(1.3)),
                );
                painter.rect_filled(space_rect, CornerRadius::ZERO, bg_cutout);
            } else {
                let key_size = Vec2::new(2.6 * k, 1.9 * k);
                for row_y in [c.y - 3.7 * k, c.y - 0.1 * k] {
                    for dx in [-6.6_f32, -2.2, 2.2, 6.6] {
                        let key_rect =
                            Rect::from_center_size(Pos2::new(c.x + dx * k, row_y), key_size);
                        painter.rect_filled(key_rect, CornerRadius::same(1), bg_cutout);
                    }
                }
                let space_rect = Rect::from_center_size(
                    Pos2::new(c.x, c.y + 3.6 * k),
                    Vec2::new(10.8 * k, 1.9 * k),
                );
                painter.rect_filled(space_rect, CornerRadius::same(1), bg_cutout);
            }
        }
        DeviceCategory::Headphones => {
            let r = 8.2_f32 * k;
            let band_stroke = Stroke::new((2.4_f32 * k).max(1.4_f32), color);
            let points: Vec<Pos2> = (0..=18)
                .map(|i| {
                    let a = std::f32::consts::PI + (i as f32 / 18.0) * std::f32::consts::PI;
                    Pos2::new(c.x + r * a.cos(), c.y + 1.5 * k + r * a.sin())
                })
                .collect();
            painter.add(egui::Shape::line(points, band_stroke));
            let cup_rad = CornerRadius::same((2.2 * k).round().max(1.0) as u8);
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(c.x - 10.2 * k, c.y - 0.5 * k),
                    Vec2::new(4.6 * k, 8.6 * k),
                ),
                cup_rad,
                color,
            );
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(c.x + 5.6 * k, c.y - 0.5 * k),
                    Vec2::new(4.6 * k, 8.6 * k),
                ),
                cup_rad,
                color,
            );
        }
        DeviceCategory::Earbuds => {
            let stem_w = (2.2_f32 * k).max(1.3_f32);
            let stem_stroke = Stroke::new(stem_w, color);
            // Left TWS earbud: filled head + eartip nub + angled stem
            let l_head = Pos2::new(c.x - 4.8 * k, c.y - 3.2 * k);
            painter.circle_filled(l_head, 3.4_f32 * k, color);
            painter.circle_filled(Pos2::new(c.x - 7.6 * k, c.y - 3.4 * k), 1.6_f32 * k, color);
            painter.circle_filled(l_head, (0.9_f32 * k).max(0.6_f32), bg_cutout);
            let l_tip = Pos2::new(c.x - 3.2 * k, c.y + 7.2 * k);
            painter.line_segment(
                [Pos2::new(c.x - 4.2 * k, c.y - 0.8 * k), l_tip],
                stem_stroke,
            );
            painter.circle_filled(l_tip, stem_w * 0.5, color);

            // Right TWS earbud: filled head + eartip nub + angled stem
            let r_head = Pos2::new(c.x + 4.8 * k, c.y - 3.2 * k);
            painter.circle_filled(r_head, 3.4_f32 * k, color);
            painter.circle_filled(Pos2::new(c.x + 7.6 * k, c.y - 3.4 * k), 1.6_f32 * k, color);
            painter.circle_filled(r_head, (0.9_f32 * k).max(0.6_f32), bg_cutout);
            let r_tip = Pos2::new(c.x + 3.2 * k, c.y + 7.2 * k);
            painter.line_segment(
                [Pos2::new(c.x + 4.2 * k, c.y - 0.8 * k), r_tip],
                stem_stroke,
            );
            painter.circle_filled(r_tip, stem_w * 0.5, color);
        }
        DeviceCategory::Gamepad => {
            let body = Rect::from_center_size(c, Vec2::new(22.0 * k, 14.0 * k));
            painter.rect_filled(
                body,
                CornerRadius::same((5.0 * k).round().max(2.0) as u8),
                color,
            );
            let dpad = Pos2::new(c.x - 5.2 * k, c.y);
            let arm_w = (1.8 * k).max(1.1);
            let arm_l = 5.2 * k;
            painter.rect_filled(
                Rect::from_center_size(dpad, Vec2::new(arm_l, arm_w)),
                CornerRadius::ZERO,
                bg_cutout,
            );
            painter.rect_filled(
                Rect::from_center_size(dpad, Vec2::new(arm_w, arm_l)),
                CornerRadius::ZERO,
                bg_cutout,
            );
            let rx = c.x + 5.2 * k;
            let ry = c.y;
            let dot_r = (1.05_f32 * k).max(0.75_f32);
            for (dx, dy) in [(0.0, -2.2), (0.0, 2.2), (-2.2, 0.0), (2.2, 0.0)] {
                painter.circle_filled(Pos2::new(rx + dx * k, ry + dy * k), dot_r, bg_cutout);
            }
        }
        DeviceCategory::Stylus => {
            // Diagonal stylus/pen pointing bottom-left with tapered nib and subtle cap seam.
            let half_w = (2.1 * k).max(1.2);
            let top = Pos2::new(c.x + 6.8 * k, c.y - 6.8 * k);
            let mid = Pos2::new(c.x - 3.4 * k, c.y + 3.4 * k);
            let tip = Pos2::new(c.x - 8.0 * k, c.y + 8.0 * k);
            // Unit perpendicular to (-1, +1) direction is (1/sqrt2, 1/sqrt2).
            let p_off = half_w * std::f32::consts::FRAC_1_SQRT_2;
            let barrel = vec![
                Pos2::new(top.x - p_off, top.y - p_off),
                Pos2::new(top.x + p_off, top.y + p_off),
                Pos2::new(mid.x + p_off, mid.y + p_off),
                Pos2::new(mid.x - p_off, mid.y - p_off),
            ];
            painter.add(egui::Shape::convex_polygon(barrel, color, Stroke::NONE));
            let nib = vec![
                Pos2::new(mid.x - p_off, mid.y - p_off),
                Pos2::new(mid.x + p_off, mid.y + p_off),
                tip,
            ];
            painter.add(egui::Shape::convex_polygon(nib, color, Stroke::NONE));
            // Subtle cap line near the top-right end.
            let cap = Pos2::new(c.x + 3.8 * k, c.y - 3.8 * k);
            painter.line_segment(
                [
                    Pos2::new(cap.x - p_off * 1.15, cap.y - p_off * 1.15),
                    Pos2::new(cap.x + p_off * 1.15, cap.y + p_off * 1.15),
                ],
                Stroke::new((1.2 * k).max(0.9), bg_cutout),
            );
        }
        DeviceCategory::Other => {
            // Crisp horizontal battery outline with right-side terminal nub and inner charge bar.
            let body = Rect::from_center_size(
                Pos2::new(c.x - 1.2 * k, c.y),
                Vec2::new(17.0 * k, 10.8 * k),
            );
            let stroke_w = (1.8 * k).max(1.2);
            let rad = CornerRadius::same((2.0 * k).round().max(1.0) as u8);
            painter.rect_stroke(
                body,
                rad,
                Stroke::new(stroke_w, color),
                egui::StrokeKind::Inside,
            );
            let nub = Rect::from_min_size(
                Pos2::new(body.right() + 0.6 * k, c.y - 2.4 * k),
                Vec2::new((2.2 * k).max(1.3), (4.8 * k).max(3.0)),
            );
            painter.rect_filled(nub, CornerRadius::same(1), color);
            let inner = body.shrink((3.0 * k).max(2.0));
            let fill = Rect::from_min_max(
                inner.min,
                Pos2::new(inner.left() + inner.width() * 0.65, inner.max.y),
            );
            painter.rect_filled(fill, CornerRadius::ZERO, color);
        }
    }
}
