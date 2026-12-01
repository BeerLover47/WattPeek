use crate::ipc::{ClientMsg, HudClient};
use battmon_core::{
    AppConfig, ChargingState, ConnectionKind, DeviceBattery, DeviceCategory, UiTheme,
};
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, Frame,
    Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2, ViewportCommand,
};
use std::sync::Arc;

#[derive(Clone, Copy)]
struct ThemePalette {
    is_light: bool,
    shell: Color32,
    card: Color32,
    card_hover: Color32,
    border: Color32,
    text: Color32,
    muted: Color32,
    btn_bg: Color32,
    btn_hover: Color32,
    bar_track: Color32,
    primary: Color32,
    primary_hover: Color32,
    swatch: Color32,
}

impl ThemePalette {
    fn from_theme(theme: UiTheme) -> Self {
        match theme {
            UiTheme::Graphite => Self {
                is_light: false,
                shell: Color32::from_rgb(20, 22, 30),
                card: Color32::from_rgb(28, 31, 42),
                card_hover: Color32::from_rgb(36, 40, 54),
                border: Color32::from_rgb(44, 48, 64),
                text: Color32::from_rgb(244, 246, 251),
                muted: Color32::from_rgb(154, 164, 184),
                btn_bg: Color32::from_rgb(32, 36, 48),
                btn_hover: Color32::from_rgb(45, 50, 66),
                bar_track: Color32::from_rgb(44, 48, 62),
                primary: Color32::from_rgb(62, 94, 208),
                primary_hover: Color32::from_rgb(78, 112, 228),
                swatch: Color32::from_rgb(84, 96, 132),
            },
            UiTheme::Obsidian => Self {
                is_light: false,
                shell: Color32::from_rgb(13, 14, 18),
                card: Color32::from_rgb(21, 23, 29),
                card_hover: Color32::from_rgb(29, 32, 41),
                border: Color32::from_rgb(38, 42, 54),
                text: Color32::from_rgb(243, 246, 250),
                muted: Color32::from_rgb(142, 152, 168),
                btn_bg: Color32::from_rgb(26, 29, 37),
                btn_hover: Color32::from_rgb(38, 42, 54),
                bar_track: Color32::from_rgb(35, 39, 49),
                primary: Color32::from_rgb(6, 182, 212),
                primary_hover: Color32::from_rgb(34, 211, 238),
                swatch: Color32::from_rgb(34, 211, 238),
            },
            UiTheme::Ocean => Self {
                is_light: false,
                shell: Color32::from_rgb(15, 23, 38),
                card: Color32::from_rgb(22, 33, 54),
                card_hover: Color32::from_rgb(29, 43, 69),
                border: Color32::from_rgb(40, 58, 92),
                text: Color32::from_rgb(241, 245, 251),
                muted: Color32::from_rgb(147, 167, 201),
                btn_bg: Color32::from_rgb(27, 40, 64),
                btn_hover: Color32::from_rgb(38, 56, 88),
                bar_track: Color32::from_rgb(38, 54, 84),
                primary: Color32::from_rgb(37, 99, 235),
                primary_hover: Color32::from_rgb(59, 130, 246),
                swatch: Color32::from_rgb(59, 130, 246),
            },
            UiTheme::Nord => Self {
                is_light: false,
                shell: Color32::from_rgb(36, 42, 54),
                card: Color32::from_rgb(46, 52, 64),
                card_hover: Color32::from_rgb(56, 64, 78),
                border: Color32::from_rgb(67, 76, 94),
                text: Color32::from_rgb(236, 239, 244),
                muted: Color32::from_rgb(174, 185, 204),
                btn_bg: Color32::from_rgb(53, 61, 76),
                btn_hover: Color32::from_rgb(67, 76, 94),
                bar_track: Color32::from_rgb(63, 72, 88),
                primary: Color32::from_rgb(94, 129, 172),
                primary_hover: Color32::from_rgb(129, 161, 193),
                swatch: Color32::from_rgb(136, 192, 208),
            },
            UiTheme::Emerald => Self {
                is_light: false,
                shell: Color32::from_rgb(14, 27, 24),
                card: Color32::from_rgb(21, 40, 35),
                card_hover: Color32::from_rgb(28, 52, 46),
                border: Color32::from_rgb(38, 69, 60),
                text: Color32::from_rgb(236, 253, 245),
                muted: Color32::from_rgb(148, 190, 175),
                btn_bg: Color32::from_rgb(25, 48, 42),
                btn_hover: Color32::from_rgb(34, 65, 57),
                bar_track: Color32::from_rgb(34, 62, 54),
                primary: Color32::from_rgb(16, 185, 129),
                primary_hover: Color32::from_rgb(52, 211, 153),
                swatch: Color32::from_rgb(52, 211, 153),
            },
            UiTheme::Violet => Self {
                is_light: false,
                shell: Color32::from_rgb(23, 19, 34),
                card: Color32::from_rgb(33, 27, 48),
                card_hover: Color32::from_rgb(43, 35, 62),
                border: Color32::from_rgb(58, 48, 84),
                text: Color32::from_rgb(245, 243, 255),
                muted: Color32::from_rgb(167, 158, 196),
                btn_bg: Color32::from_rgb(40, 33, 58),
                btn_hover: Color32::from_rgb(54, 44, 78),
                bar_track: Color32::from_rgb(54, 45, 76),
                primary: Color32::from_rgb(124, 58, 237),
                primary_hover: Color32::from_rgb(139, 92, 246),
                swatch: Color32::from_rgb(139, 92, 246),
            },
            UiTheme::Crimson => Self {
                is_light: false,
                shell: Color32::from_rgb(29, 17, 23),
                card: Color32::from_rgb(42, 24, 32),
                card_hover: Color32::from_rgb(56, 32, 42),
                border: Color32::from_rgb(77, 42, 56),
                text: Color32::from_rgb(255, 241, 245),
                muted: Color32::from_rgb(202, 157, 171),
                btn_bg: Color32::from_rgb(51, 29, 39),
                btn_hover: Color32::from_rgb(68, 39, 52),
                bar_track: Color32::from_rgb(66, 37, 49),
                primary: Color32::from_rgb(225, 29, 72),
                primary_hover: Color32::from_rgb(244, 63, 94),
                swatch: Color32::from_rgb(244, 63, 94),
            },
            UiTheme::Charcoal => Self {
                is_light: false,
                shell: Color32::from_rgb(24, 23, 26),
                card: Color32::from_rgb(34, 32, 37),
                card_hover: Color32::from_rgb(44, 41, 48),
                border: Color32::from_rgb(60, 56, 66),
                text: Color32::from_rgb(247, 245, 242),
                muted: Color32::from_rgb(168, 162, 158),
                btn_bg: Color32::from_rgb(42, 39, 46),
                btn_hover: Color32::from_rgb(56, 52, 60),
                bar_track: Color32::from_rgb(54, 50, 58),
                primary: Color32::from_rgb(217, 119, 6),
                primary_hover: Color32::from_rgb(245, 158, 11),
                swatch: Color32::from_rgb(245, 158, 11),
            },
            UiTheme::MintLight => Self {
                is_light: true,
                shell: Color32::from_rgb(235, 245, 241),
                card: Color32::from_rgb(252, 255, 254),
                card_hover: Color32::from_rgb(222, 238, 232),
                border: Color32::from_rgb(186, 214, 204),
                text: Color32::from_rgb(18, 38, 32),
                muted: Color32::from_rgb(78, 110, 99),
                btn_bg: Color32::from_rgb(216, 234, 227),
                btn_hover: Color32::from_rgb(198, 222, 213),
                bar_track: Color32::from_rgb(207, 227, 219),
                primary: Color32::from_rgb(5, 150, 105),
                primary_hover: Color32::from_rgb(4, 120, 87),
                swatch: Color32::from_rgb(167, 243, 208),
            },
            UiTheme::Light => Self {
                is_light: true,
                shell: Color32::from_rgb(243, 245, 250),
                card: Color32::from_rgb(255, 255, 255),
                card_hover: Color32::from_rgb(235, 240, 248),
                border: Color32::from_rgb(213, 220, 232),
                text: Color32::from_rgb(22, 27, 38),
                muted: Color32::from_rgb(100, 112, 136),
                btn_bg: Color32::from_rgb(232, 236, 245),
                btn_hover: Color32::from_rgb(218, 224, 236),
                bar_track: Color32::from_rgb(226, 231, 240),
                primary: Color32::from_rgb(37, 99, 235),
                primary_hover: Color32::from_rgb(29, 78, 216),
                swatch: Color32::from_rgb(240, 244, 252),
            },
        }
    }
}

pub struct WattPeekApp {
    client: Arc<HudClient>,
    show_settings: bool,
    show_close_modal: bool,
    editing_id: Option<String>,
    editing_buf: String,
    applied_theme: Option<UiTheme>,
    logo_texture: Option<egui::TextureHandle>,
}

impl WattPeekApp {
    pub fn new(cc: &eframe::CreationContext<'_>, client: Arc<HudClient>) -> Self {
        install_cyrillic_font(&cc.egui_ctx);
        let initial_theme = client.snapshot().config.theme;
        configure_visuals(&cc.egui_ctx, initial_theme);
        client.bind_egui_ctx(cc.egui_ctx.clone());

        let logo_texture = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon_64.png"))
            .ok()
            .map(|icon| {
                let img = egui::ColorImage::from_rgba_unmultiplied(
                    [icon.width as usize, icon.height as usize],
                    &icon.rgba,
                );
                cc.egui_ctx
                    .load_texture("wattpeek_logo", img, egui::TextureOptions::LINEAR)
            });

        Self {
            client,
            show_settings: false,
            show_close_modal: false,
            editing_id: None,
            editing_buf: String::new(),
            applied_theme: Some(initial_theme),
            logo_texture,
        }
    }
}

fn configure_visuals(ctx: &egui::Context, theme: UiTheme) {
    let pal = ThemePalette::from_theme(theme);
    let mut visuals = if pal.is_light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    visuals.window_fill = pal.shell;
    visuals.panel_fill = pal.shell;
    visuals.widgets.noninteractive.bg_stroke = Stroke::NONE;
    ctx.set_visuals(visuals);

    ctx.style_mut(|style| {
        style.interaction.selectable_labels = false;
    });
}

fn install_cyrillic_font(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "liberation".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/LiberationSans-Regular.ttf"
        ))),
    );
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "liberation".to_owned());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .push("liberation".to_owned());
    ctx.set_fonts(fonts);
}

fn level_color(pct: Option<u8>, charging: ChargingState, is_light: bool) -> Color32 {
    if charging == ChargingState::Charging {
        return if is_light {
            Color32::from_rgb(37, 99, 235)
        } else {
            Color32::from_rgb(96, 165, 250)
        };
    }
    match pct {
        None => Color32::from_rgb(148, 158, 180),
        Some(p) if p <= 25 => {
            if is_light {
                Color32::from_rgb(225, 29, 72)
            } else {
                Color32::from_rgb(251, 113, 133)
            }
        }
        Some(p) if p <= 40 => {
            if is_light {
                Color32::from_rgb(217, 119, 6)
            } else {
                Color32::from_rgb(251, 191, 36)
            }
        }
        _ => {
            if is_light {
                Color32::from_rgb(5, 150, 105)
            } else {
                Color32::from_rgb(52, 211, 153)
            }
        }
    }
}

fn connection_label(kind: ConnectionKind) -> &'static str {
    match kind {
        ConnectionKind::Bluetooth => "Bluetooth",
        ConnectionKind::BluetoothLE => "BLE",
        ConnectionKind::UsbDongle => "Беспроводная",
        ConnectionKind::WiredUsb => "USB",
        ConnectionKind::Unknown => "Система",
    }
}

fn build_device_subtitle(dev: &DeviceBattery, cfg: &AppConfig) -> String {
    if !dev.sub_batteries.is_empty() {
        return dev
            .sub_batteries
            .iter()
            .map(|s| format!("{} {}%", s.label, s.percent))
            .collect::<Vec<_>>()
            .join("  ·  ");
    }

    let mut parts = vec![connection_label(dev.connection).to_string()];
    match dev.charging {
        ChargingState::Charging => parts.push("заряжается".into()),
        ChargingState::Full => parts.push("заряжено".into()),
        ChargingState::Discharging => {
            if dev.percent.is_some_and(|p| p <= cfg.low_threshold) {
                parts.push("низкий заряд".into());
            } else if cfg.show_telemetry {
                if let Some(hrs) = dev.estimated_hours_left {
                    parts.push(format!("~{hrs:.1} ч"));
                }
            }
        }
        ChargingState::Unknown => {}
    }

    if cfg.show_telemetry {
        if let Some(mv) = dev.voltage_mv {
            parts.push(format!("{:.2}V", mv as f32 / 1000.0));
        }
        parts.push(dev.source.clone());
    }

    parts.join("  ·  ")
}

#[derive(Clone, Copy)]
enum HeaderIcon {
    Refresh,
    Settings,
    Close,
}

fn header_icon_button(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    icon: HeaderIcon,
    active: bool,
    tooltip: &str,
) -> egui::Response {
    let size = Vec2::splat(28.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let bg = if active {
        pal.primary
    } else if resp.hovered() {
        pal.btn_hover
    } else {
        pal.btn_bg
    };
    let border = if active { pal.primary } else { pal.border };
    let fg = if active {
        Color32::WHITE
    } else if resp.hovered() {
        pal.text
    } else {
        pal.muted
    };

    let p = ui.painter_at(rect);
    p.rect_filled(rect, CornerRadius::same(8), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );

    let c = rect.center();
    let s = Stroke::new(1.6_f32, fg);
    match icon {
        HeaderIcon::Close => {
            p.line_segment([Pos2::new(c.x - 4.2, c.y - 4.2), Pos2::new(c.x + 4.2, c.y + 4.2)], s);
            p.line_segment([Pos2::new(c.x + 4.2, c.y - 4.2), Pos2::new(c.x - 4.2, c.y + 4.2)], s);
        }
        HeaderIcon::Settings => {
            p.circle_stroke(c, 3.8_f32, s);
            for (dx, dy) in [(0.0, -6.0), (0.0, 6.0), (-6.0, 0.0), (6.0, 0.0)] {
                p.circle_filled(Pos2::new(c.x + dx, c.y + dy), 1.05_f32, fg);
            }
        }
        HeaderIcon::Refresh => {
            let pts: Vec<Pos2> = (0..=14)
                .map(|i| {
                    let a = -0.5 + (i as f32 / 14.0) * 5.0;
                    Pos2::new(c.x + 5.0 * a.cos(), c.y + 5.0 * a.sin())
                })
                .collect();
            p.add(egui::Shape::line(pts, s));
        }
    }

    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}

fn action_pill_button(
    ui: &mut egui::Ui,
    text: &str,
    bg: Color32,
    bg_hover: Color32,
    border: Color32,
    fg: Color32,
    width: Option<f32>,
) -> egui::Response {
    let font = egui::FontId::proportional(12.0);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, fg);
    let w = width.unwrap_or(galley.size().x + 24.0);
    let h = 30.0_f32;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());

    let fill = if resp.hovered() { bg_hover } else { bg };
    let p = ui.painter_at(rect);
    p.rect_filled(rect, CornerRadius::same(10), fill);
    p.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    p.galley(
        Pos2::new(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        fg,
    );

    resp.on_hover_cursor(CursorIcon::PointingHand)
}

fn draw_category_icon(painter: &egui::Painter, rect: Rect, category: DeviceCategory, color: Color32) {
    let c = rect.center();
    let stroke = Stroke::new(1.6_f32, color);
    match category {
        DeviceCategory::Mouse => {
            let body = Rect::from_center_size(c, Vec2::new(12.0, 17.0));
            painter.rect_stroke(body, CornerRadius::same(6), stroke, egui::StrokeKind::Middle);
            painter.line_segment(
                [Pos2::new(c.x, body.top() + 3.5), Pos2::new(c.x, body.top() + 7.5)],
                stroke,
            );
        }
        DeviceCategory::Keyboard => {
            let body = Rect::from_center_size(c, Vec2::new(18.0, 12.0));
            painter.rect_stroke(body, CornerRadius::same(3), stroke, egui::StrokeKind::Middle);
            for dx in [-4.5, 0.0, 4.5] {
                painter.circle_filled(Pos2::new(c.x + dx, c.y - 1.5), 0.95_f32, color);
            }
            painter.line_segment(
                [Pos2::new(c.x - 4.0, c.y + 2.4), Pos2::new(c.x + 4.0, c.y + 2.4)],
                stroke,
            );
        }
        DeviceCategory::Headphones => {
            let r = 7.5_f32;
            let points: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let a = std::f32::consts::PI + (i as f32 / 16.0) * std::f32::consts::PI;
                    Pos2::new(c.x + r * a.cos(), c.y + 1.0 + r * a.sin())
                })
                .collect();
            painter.add(egui::Shape::line(points, stroke));
            painter.rect_stroke(
                Rect::from_min_size(Pos2::new(c.x - 9.0, c.y + 0.5), Vec2::new(3.8, 7.0)),
                CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.rect_stroke(
                Rect::from_min_size(Pos2::new(c.x + 5.2, c.y + 0.5), Vec2::new(3.8, 7.0)),
                CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Middle,
            );
        }
        DeviceCategory::Earbuds => {
            // Left TWS earbud: capsule head + eartip + downward stem
            painter.circle_stroke(Pos2::new(c.x - 4.4, c.y - 3.0), 2.7_f32, stroke);
            painter.circle_filled(Pos2::new(c.x - 7.1, c.y - 3.3), 1.35_f32, color);
            painter.line_segment(
                [Pos2::new(c.x - 4.1, c.y - 0.3), Pos2::new(c.x - 3.6, c.y + 7.2)],
                stroke,
            );
            // Right TWS earbud: capsule head + eartip + downward stem
            painter.circle_stroke(Pos2::new(c.x + 4.4, c.y - 3.0), 2.7_f32, stroke);
            painter.circle_filled(Pos2::new(c.x + 7.1, c.y - 3.3), 1.35_f32, color);
            painter.line_segment(
                [Pos2::new(c.x + 4.1, c.y - 0.3), Pos2::new(c.x + 3.6, c.y + 7.2)],
                stroke,
            );
        }
        DeviceCategory::Gamepad => {
            let body = Rect::from_center_size(c, Vec2::new(18.0, 11.5));
            painter.rect_stroke(body, CornerRadius::same(4), stroke, egui::StrokeKind::Middle);
            painter.line_segment([Pos2::new(c.x - 5.5, c.y), Pos2::new(c.x - 2.5, c.y)], stroke);
            painter.line_segment([Pos2::new(c.x - 4.0, c.y - 1.5), Pos2::new(c.x - 4.0, c.y + 1.5)], stroke);
            painter.circle_filled(Pos2::new(c.x + 4.0, c.y - 1.0), 1.1_f32, color);
            painter.circle_filled(Pos2::new(c.x + 5.8, c.y + 1.0), 1.1_f32, color);
        }
        DeviceCategory::Stylus | DeviceCategory::Other => {
            let body = Rect::from_center_size(c, Vec2::new(10.5, 17.0));
            painter.rect_stroke(body, CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
            painter.circle_filled(Pos2::new(c.x, body.bottom() - 3.0), 1.0_f32, color);
        }
    }
}

fn toggle_switch(ui: &mut egui::Ui, pal: &ThemePalette, label: &str, value: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(12.0).color(pal.text));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let desired = Vec2::new(36.0, 20.0);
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
            p.rect_filled(rect, CornerRadius::same(10), bg);
            let knob_x = if *value {
                rect.right() - 10.0
            } else {
                rect.left() + 10.0
            };
            p.circle_filled(Pos2::new(knob_x, rect.center().y), 7.0_f32, Color32::WHITE);
            resp.on_hover_cursor(CursorIcon::PointingHand);
        });
    });
    changed
}

impl eframe::App for WattPeekApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let pal = ThemePalette::from_theme(self.client.snapshot().config.theme);
        pal.shell.to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.show_close_modal {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.show_close_modal = true;
        }

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && self.show_close_modal {
            self.show_close_modal = false;
        }

        let snap = self.client.snapshot();
        let cfg = &snap.config;
        let autostart_enabled = snap.autostart_enabled;
        let pal = ThemePalette::from_theme(cfg.theme);

        if self.applied_theme != Some(cfg.theme) {
            configure_visuals(ctx, cfg.theme);
            self.applied_theme = Some(cfg.theme);
        }

        let shell_frame = Frame::NONE
            .fill(pal.shell)
            .stroke(Stroke::new(1.0_f32, pal.border))
            .inner_margin(Margin::symmetric(16, 14));

        egui::CentralPanel::default()
            .frame(shell_frame)
            .show(ctx, |ui| {
                self.render_header(ui, &pal, cfg);
                ui.add_space(10.0);

                if self.show_settings {
                    egui::ScrollArea::vertical()
                        .max_height(356.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            self.render_settings(ui, &pal, cfg, autostart_enabled);
                            ui.add_space(10.0);
                            self.render_device_list(ui, &pal, cfg, &snap.devices, false);
                        });
                } else {
                    self.render_device_list(ui, &pal, cfg, &snap.devices, true);
                }

                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    self.render_footer(ui, &pal, cfg, &snap.devices);
                });
            });

        if self.show_close_modal {
            self.render_close_modal(ctx, &pal);
        }
    }
}

impl WattPeekApp {
    fn render_header(&mut self, ui: &mut egui::Ui, pal: &ThemePalette, cfg: &AppConfig) {
        ui.horizontal(|ui| {
            if let Some(tex) = &self.logo_texture {
                ui.add(
                    egui::Image::new((tex.id(), Vec2::splat(20.0)))
                        .corner_radius(CornerRadius::same(5)),
                );
                ui.add_space(2.0);
            }
            ui.label(
                RichText::new("WattPeek")
                    .size(15.5)
                    .strong()
                    .color(pal.text),
            );

            ui.add_space(4.0);

            let (demo_text, bg, bg_hover, border, fg) = if cfg.demo_mode {
                (
                    "Демо: Вкл",
                    Color32::from_rgb(66, 52, 24),
                    Color32::from_rgb(84, 65, 28),
                    Color32::from_rgb(217, 159, 34),
                    Color32::from_rgb(252, 211, 77),
                )
            } else {
                (
                    "Демо: Выкл",
                    pal.btn_bg,
                    pal.btn_hover,
                    pal.border,
                    pal.muted,
                )
            };

            let demo_btn = action_pill_button(ui, demo_text, bg, bg_hover, border, fg, None)
                .on_hover_text("Тестовые устройства для просмотра интерфейса без реальных гаджетов");
            if demo_btn.clicked() {
                self.client.update_config(|c| c.demo_mode = !c.demo_mode);
            }

            // Drag spacer
            let drag_w = (ui.available_width() - 98.0).max(8.0);
            let (_, drag_resp) = ui.allocate_exact_size(Vec2::new(drag_w, 28.0), Sense::drag());
            if drag_resp.drag_started() {
                ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if header_icon_button(ui, pal, HeaderIcon::Close, false, "Свернуть или закрыть")
                    .clicked()
                {
                    self.show_close_modal = true;
                }
                if header_icon_button(
                    ui,
                    pal,
                    HeaderIcon::Settings,
                    self.show_settings,
                    "Настройки",
                )
                .clicked()
                {
                    self.show_settings = !self.show_settings;
                }
                if header_icon_button(ui, pal, HeaderIcon::Refresh, false, "Обновить устройства")
                    .clicked()
                {
                    self.client.send(ClientMsg::RefreshNow);
                }
            });
        });
    }

    fn render_settings(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        cfg: &AppConfig,
        autostart_enabled: bool,
    ) {
        Frame::NONE
            .fill(pal.card)
            .stroke(Stroke::new(1.0_f32, pal.border))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 7.0;

                let mut notify = cfg.notifications_enabled;
                if toggle_switch(ui, pal, "Тихие уведомления о разряде", &mut notify) {
                    self.client
                        .update_config(|c| c.notifications_enabled = notify);
                }
                ui.label(
                    RichText::new(format!(
                        "Приходят без звука в центр уведомлений при заряде ниже {}%.",
                        cfg.low_threshold
                    ))
                    .size(10.5)
                    .color(pal.muted),
                );

                ui.add_space(2.0);

                let mut dev_mode = cfg.dev_mode;
                if toggle_switch(ui, pal, "Режим разработчика", &mut dev_mode) {
                    self.client.update_config(|c| c.dev_mode = dev_mode);
                }

                if cfg.dev_mode {
                    ui.add_space(4.0);
                    Frame::NONE
                        .fill(pal.shell)
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(10, 10))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 7.0;
                            ui.label(
                                RichText::new("НАСТРОЙКИ И ЭКСПЕРИМЕНТЫ")
                                    .size(10.0)
                                    .strong()
                                    .color(pal.muted),
                            );

                            // Theme palette selector (2 columns x 5 rows)
                            ui.label(RichText::new("Цвет интерфейса").size(12.0).color(pal.text));
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                let pill_w = ((ui.available_width() - 6.0) * 0.5).floor().max(110.0);
                                for theme in UiTheme::ALL {
                                    let t_pal = ThemePalette::from_theme(theme);
                                    let selected = cfg.theme == theme;
                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(pill_w, 25.0),
                                        Sense::click(),
                                    );
                                    let p = ui.painter_at(rect);
                                    let bg = if selected {
                                        pal.primary
                                    } else if resp.hovered() {
                                        pal.btn_hover
                                    } else {
                                        pal.btn_bg
                                    };
                                    p.rect_filled(rect, CornerRadius::same(8), bg);
                                    p.rect_stroke(
                                        rect,
                                        CornerRadius::same(8),
                                        Stroke::new(
                                            1.0_f32,
                                            if selected { pal.primary } else { pal.border },
                                        ),
                                        egui::StrokeKind::Inside,
                                    );
                                    p.circle_filled(
                                        Pos2::new(rect.left() + 13.0, rect.center().y),
                                        5.5_f32,
                                        t_pal.swatch,
                                    );
                                    p.text(
                                        Pos2::new(rect.left() + 24.0, rect.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        theme.label_ru(),
                                        egui::FontId::proportional(10.5),
                                        if selected { Color32::WHITE } else { pal.text },
                                    );
                                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                        self.client.update_config(|c| c.theme = theme);
                                    }
                                }
                            });

                            // Cross-platform login autostart toggle
                            let mut auto = autostart_enabled;
                            if toggle_switch(ui, pal, "Автозапуск при входе", &mut auto) {
                                self.client.set_autostart(auto);
                            }

                            // Notification threshold
                            let mut low_thresh = cfg.low_threshold;
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Порог уведомлений")
                                        .size(12.0)
                                        .color(pal.text),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add(egui::Slider::new(&mut low_thresh, 5..=50).suffix("%"))
                                        .changed()
                                    {
                                        self.client
                                            .update_config(|c| c.low_threshold = low_thresh);
                                    }
                                });
                            });

                            // Experimental features
                            let mut show_names = cfg.show_device_names;
                            if toggle_switch(ui, pal, "Названия моделей (эксп.)", &mut show_names)
                            {
                                self.client
                                    .update_config(|c| c.show_device_names = show_names);
                            }

                            let mut show_tel = cfg.show_telemetry;
                            if toggle_switch(
                                ui,
                                pal,
                                "Вольтаж и источник (эксп.)",
                                &mut show_tel,
                            ) {
                                self.client.update_config(|c| c.show_telemetry = show_tel);
                            }

                            let mut fast = cfg.fast_polling;
                            if toggle_switch(ui, pal, "Быстрый опрос 5 сек (эксп.)", &mut fast) {
                                self.client.update_config(|c| c.fast_polling = fast);
                            }
                        });
                }

                if !cfg.hidden_devices.is_empty() {
                    ui.add_space(4.0);
                    if action_pill_button(
                        ui,
                        "Показать скрытые устройства",
                        pal.btn_bg,
                        pal.btn_hover,
                        pal.border,
                        pal.text,
                        Some(ui.available_width()),
                    )
                    .clicked()
                    {
                        self.client.update_config(|c| c.hidden_devices.clear());
                    }
                }
            });
    }

    fn render_device_list(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        cfg: &AppConfig,
        devices: &[DeviceBattery],
        wrap_scroll: bool,
    ) {
        let visible: Vec<&DeviceBattery> = devices.iter().filter(|d| !d.hidden).collect();
        if visible.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(56.0);
                ui.label(
                    RichText::new("Беспроводные устройства не найдены")
                        .size(13.5)
                        .strong()
                        .color(pal.text),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(
                        "Подключите наушники, мышь или клавиатуру,\nлибо включите демо-режим в шапке.",
                    )
                    .size(11.5)
                    .color(pal.muted),
                );
                ui.add_space(16.0);
                if action_pill_button(
                    ui,
                    "Включить демо-режим",
                    pal.btn_bg,
                    pal.btn_hover,
                    pal.border,
                    pal.text,
                    None,
                )
                .clicked()
                {
                    self.client.update_config(|c| c.demo_mode = true);
                }
            });
            return;
        }

        if wrap_scroll {
            let scroll_height = (ui.available_height() - 24.0).max(120.0);
            egui::ScrollArea::vertical()
                .max_height(scroll_height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for dev in visible {
                        self.render_device_card(ui, pal, cfg, dev);
                        ui.add_space(10.0);
                    }
                });
        } else {
            for dev in visible {
                self.render_device_card(ui, pal, cfg, dev);
                ui.add_space(10.0);
            }
        }
    }

    fn render_device_card(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        cfg: &AppConfig,
        dev: &DeviceBattery,
    ) {
        let accent = level_color(dev.percent, dev.charging, pal.is_light);
        let pct_text = match dev.percent {
            Some(p) => format!("{p}%"),
            None => "--%".into(),
        };
        let subtitle = build_device_subtitle(dev, cfg);

        let card_resp = Frame::NONE
            .fill(pal.card)
            .stroke(Stroke::new(1.0_f32, pal.border))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                    draw_category_icon(ui.painter(), icon_rect, dev.category, pal.text);

                    ui.add_space(6.0);

                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 88.0).max(110.0));
                        let is_editing = self.editing_id.as_deref() == Some(dev.id.as_str());
                        if is_editing {
                            let resp = ui.text_edit_singleline(&mut self.editing_buf);
                            if resp.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                let dev_id = dev.id.clone();
                                let new_alias = self.editing_buf.trim().to_string();
                                self.editing_id = None;
                                self.client.update_config(|c| {
                                    if new_alias.is_empty() {
                                        c.aliases.remove(&dev_id);
                                    } else {
                                        c.aliases.insert(dev_id, new_alias);
                                    }
                                });
                            }
                        } else {
                            let name_resp = ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(dev.display_name())
                                            .size(14.5)
                                            .strong()
                                            .color(pal.text),
                                    )
                                    .sense(Sense::click()),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text("Нажмите, чтобы задать своё имя");
                            if name_resp.clicked() {
                                self.editing_id = Some(dev.id.clone());
                                self.editing_buf = dev.display_name().to_string();
                            }
                        }

                        ui.label(RichText::new(subtitle).size(11.0).color(pal.muted));
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(pct_text).size(19.0).strong().color(accent));
                    });
                });

                ui.add_space(10.0);

                let bar_w = ui.available_width();
                let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 5.5), Sense::hover());
                ui.painter()
                    .rect_filled(bar_rect, CornerRadius::same(3), pal.bar_track);
                if let Some(pct) = dev.percent {
                    let fill_w = (bar_rect.width() * (pct.min(100) as f32 / 100.0)).max(6.0);
                    let fill_rect =
                        Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, bar_rect.height()));
                    ui.painter()
                        .rect_filled(fill_rect, CornerRadius::same(3), accent);
                }
            })
            .response;

        card_resp.context_menu(|ui| {
            if ui.button("Переименовать").clicked() {
                self.editing_id = Some(dev.id.clone());
                self.editing_buf = dev.display_name().to_string();
                ui.close_menu();
            }
            if ui.button("Скрыть устройство").clicked() {
                let id = dev.id.clone();
                self.client.update_config(|c| {
                    c.hidden_devices.insert(id);
                });
                ui.close_menu();
            }
        });
    }

    fn render_footer(
        &self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        cfg: &AppConfig,
        devices: &[DeviceBattery],
    ) {
        let count = devices.iter().filter(|d| !d.hidden).count();
        let os_label = if cfg!(target_os = "windows") {
            "Windows"
        } else {
            "Ubuntu"
        };
        let mode_tag = if cfg.dev_mode { " · DEV" } else { "" };
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("Устройств: {count}{mode_tag}"))
                    .size(10.5)
                    .color(pal.muted),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(os_label).size(10.5).color(pal.muted));
            });
        });
    }

    fn render_close_modal(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("close_confirm_modal"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (full_rect, backdrop_resp) =
                    ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(
                    full_rect,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(8, 10, 14, 195),
                );

                let modal_rect =
                    Rect::from_center_size(full_rect.center(), Vec2::new(290.0, 128.0));

                if backdrop_resp.clicked() {
                    if let Some(pos) = backdrop_resp.interact_pointer_pos() {
                        if !modal_rect.contains(pos) {
                            self.show_close_modal = false;
                            return;
                        }
                    }
                }

                ui.scope_builder(egui::UiBuilder::new().max_rect(modal_rect), |ui| {
                    Frame::NONE
                        .fill(pal.card_hover)
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .corner_radius(CornerRadius::same(16))
                        .inner_margin(Margin::symmetric(16, 16))
                        .show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new("Скрыть или завершить?")
                                        .size(14.5)
                                        .strong()
                                        .color(pal.text),
                                );
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("В трее приложение продолжит следить за зарядом.")
                                        .size(11.0)
                                        .color(pal.muted),
                                );
                                ui.add_space(16.0);

                                ui.columns(2, |cols| {
                                    let w = cols[0].available_width();
                                    if action_pill_button(
                                        &mut cols[0],
                                        "Свернуть в трей",
                                        pal.primary,
                                        pal.primary_hover,
                                        pal.primary,
                                        Color32::WHITE,
                                        Some(w),
                                    )
                                    .clicked()
                                    {
                                        self.show_close_modal = false;
                                        self.client.send(ClientMsg::HideToTray);
                                        ctx.send_viewport_cmd(ViewportCommand::Close);
                                    }

                                    let w2 = cols[1].available_width();
                                    if action_pill_button(
                                        &mut cols[1],
                                        "Завершить",
                                        Color32::from_rgb(74, 34, 44),
                                        Color32::from_rgb(98, 42, 54),
                                        Color32::from_rgb(168, 68, 86),
                                        Color32::from_rgb(253, 164, 175),
                                        Some(w2),
                                    )
                                    .clicked()
                                    {
                                        self.client.send(ClientMsg::QuitAll);
                                        ctx.send_viewport_cmd(ViewportCommand::Close);
                                    }
                                });
                            });
                        });
                });
            });
    }
}
