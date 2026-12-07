use super::icons::{draw_header_icon, HeaderIcon};
use super::theme::{LayoutStyle, ThemePalette};
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Layout, Pos2, Rect, RichText, Sense, Stroke,
    Vec2,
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
    } else if style.transparent_idle_btn {
        Color32::TRANSPARENT
    } else {
        pal.btn_bg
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
    if style.show_btn_border || active {
        let border = if active { pal.primary } else { pal.border };
        p.rect_stroke(
            rect,
            rad,
            Stroke::new(1.0_f32, border),
            egui::StrokeKind::Inside,
        );
    }

    draw_header_icon(&p, rect, icon, fg);

    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tooltip)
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
    let font_size = if style.compact_spacing { 11.0 } else { 11.5 };
    let font = if style.use_mono_labels {
        egui::FontId::monospace(font_size)
    } else {
        egui::FontId::proportional(font_size)
    };
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, colors.fg);
    let pad = if style.compact_spacing { 16.0 } else { 22.0 };
    let w = width.unwrap_or(galley.size().x + pad);
    let h = style.btn_height;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());

    let fill = if resp.hovered() {
        colors.hover
    } else if style.transparent_idle_btn && colors.bg != colors.border {
        Color32::TRANSPARENT
    } else {
        colors.bg
    };
    let rad = CornerRadius::same(style.control_radius);
    let p = ui.painter_at(rect);
    if fill != Color32::TRANSPARENT {
        p.rect_filled(rect, rad, fill);
    }
    if style.show_btn_border || style.transparent_idle_btn {
        let stroke_col = if style.transparent_idle_btn && !style.show_btn_border {
            Color32::from_rgba_unmultiplied(
                colors.border.r(),
                colors.border.g(),
                colors.border.b(),
                120,
            )
        } else {
            colors.border
        };
        p.rect_stroke(
            rect,
            rad,
            Stroke::new(1.0_f32, stroke_col),
            egui::StrokeKind::Inside,
        );
    }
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
    let label_size = if style.compact_spacing { 11.5 } else { 12.0 };
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(label_size).color(pal.text));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let desired = if style.compact_spacing {
                Vec2::new(32.0, 17.0)
            } else {
                Vec2::new(36.0, 20.0)
            };
            let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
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
            if style.show_btn_border && !*value {
                p.rect_stroke(
                    rect,
                    rad,
                    Stroke::new(1.0_f32, pal.border),
                    egui::StrokeKind::Inside,
                );
            }
            if style.square_knob {
                let k_size = rect.height() - 6.0;
                let kx = if *value {
                    rect.right() - k_size - 3.0
                } else {
                    rect.left() + 3.0
                };
                let k_rect = Rect::from_min_size(
                    Pos2::new(kx, rect.top() + 3.0),
                    Vec2::splat(k_size),
                );
                p.rect_filled(k_rect, CornerRadius::same(1), Color32::WHITE);
            } else {
                let r = (rect.height() - 6.0) * 0.5;
                let knob_x = if *value {
                    rect.right() - r - 3.0
                } else {
                    rect.left() + r + 3.0
                };
                p.circle_filled(Pos2::new(knob_x, rect.center().y), r, Color32::WHITE);
            }
            resp.on_hover_cursor(CursorIcon::PointingHand);
        });
    });
    changed
}
