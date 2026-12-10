use battmon_core::DeviceCategory;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};

#[derive(Clone, Copy)]
pub(super) enum HeaderIcon {
    Refresh,
    #[cfg(target_os = "windows")]
    MiniBar,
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
            painter.circle_stroke(c, 3.8_f32, s);
            for (dx, dy) in [(0.0, -6.0), (0.0, 6.0), (-6.0, 0.0), (6.0, 0.0)] {
                painter.circle_filled(Pos2::new(c.x + dx, c.y + dy), 1.05_f32, fg);
            }
        }
        HeaderIcon::Refresh => {
            let pts: Vec<Pos2> = (0..=14)
                .map(|i| {
                    let a = -0.5 + (i as f32 / 14.0) * 5.0;
                    Pos2::new(c.x + 5.0 * a.cos(), c.y + 5.0 * a.sin())
                })
                .collect();
            painter.add(egui::Shape::line(pts, s));
        }
        #[cfg(target_os = "windows")]
        HeaderIcon::MiniBar => {
            let pill = Rect::from_center_size(c, Vec2::new(12.0, 6.2));
            painter.rect_stroke(pill, CornerRadius::same(3), s, egui::StrokeKind::Middle);
            painter.circle_filled(Pos2::new(c.x - 2.8, c.y), 1.0_f32, fg);
            painter.line_segment(
                [Pos2::new(c.x - 0.3, c.y), Pos2::new(c.x + 3.4, c.y)],
                Stroke::new(1.4_f32, fg),
            );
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
            painter.rect_filled(
                body,
                CornerRadius::same((3.0 * k).round().max(1.0) as u8),
                color,
            );
            let key_size = Vec2::new((2.8 * k).max(1.4), (2.0 * k).max(1.1));
            for row_y in [c.y - 3.6 * k, c.y - 0.2 * k] {
                for dx in [-6.6_f32, -2.2, 2.2, 6.6] {
                    let key_rect = Rect::from_center_size(Pos2::new(c.x + dx * k, row_y), key_size);
                    painter.rect_filled(key_rect, CornerRadius::same(1), bg_cutout);
                }
            }
            let space_rect = Rect::from_center_size(
                Pos2::new(c.x, c.y + 3.4 * k),
                Vec2::new((10.5 * k).max(4.5), (2.0 * k).max(1.1)),
            );
            painter.rect_filled(space_rect, CornerRadius::same(1), bg_cutout);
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
        DeviceCategory::Stylus | DeviceCategory::Other => {
            let nub =
                Rect::from_center_size(Pos2::new(c.x, c.y - 9.2 * k), Vec2::new(5.0 * k, 2.2 * k));
            painter.rect_filled(nub, CornerRadius::same(1), color);
            let body = Rect::from_center_size(
                Pos2::new(c.x, c.y + 0.8 * k),
                Vec2::new(11.5 * k, 17.5 * k),
            );
            painter.rect_filled(
                body,
                CornerRadius::same((3.0 * k).round().max(1.0) as u8),
                color,
            );
            let detail = Rect::from_center_size(
                Pos2::new(c.x, c.y + 0.8 * k),
                Vec2::new(5.5 * k, (2.2 * k).max(1.2)),
            );
            painter.rect_filled(detail, CornerRadius::same(1), bg_cutout);
        }
    }
}
