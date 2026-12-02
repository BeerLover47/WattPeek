use crate::i18n;
use crate::ipc::{ClientMsg, HudClient};
use battmon_core::{
    AppConfig, ChargingState, ConnectionKind, DeviceBattery, DeviceCategory, DiagnosticSnapshot,
    ProbeOutcome, UiLanguage, UiLayout, UiTheme,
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

#[derive(Clone, Copy)]
struct LayoutStyle {
    layout: UiLayout,
    panel_radius: u8,
    control_radius: u8,
    switch_radius: u8,
    icon_btn_size: f32,
    btn_height: f32,
    show_panel_bg: bool,
    show_panel_border: bool,
    show_btn_border: bool,
    transparent_idle_btn: bool,
    square_knob: bool,
    use_mono_labels: bool,
    compact_spacing: bool,
}

impl LayoutStyle {
    fn from_layout(layout: UiLayout) -> Self {
        match layout {
            UiLayout::Flyout => Self {
                layout,
                panel_radius: 8,
                control_radius: 7,
                switch_radius: 10,
                icon_btn_size: 28.0,
                btn_height: 28.0,
                show_panel_bg: false,
                show_panel_border: false,
                show_btn_border: false,
                transparent_idle_btn: false,
                square_knob: false,
                use_mono_labels: false,
                compact_spacing: false,
            },
            UiLayout::Minimal => Self {
                layout,
                panel_radius: 0,
                control_radius: 3,
                switch_radius: 2,
                icon_btn_size: 26.0,
                btn_height: 26.0,
                show_panel_bg: false,
                show_panel_border: false,
                show_btn_border: false,
                transparent_idle_btn: true,
                square_knob: true,
                use_mono_labels: false,
                compact_spacing: false,
            },
            UiLayout::Compact => Self {
                layout,
                panel_radius: 5,
                control_radius: 4,
                switch_radius: 4,
                icon_btn_size: 24.0,
                btn_height: 24.0,
                show_panel_bg: true,
                show_panel_border: true,
                show_btn_border: true,
                transparent_idle_btn: false,
                square_knob: false,
                use_mono_labels: true,
                compact_spacing: true,
            },
            UiLayout::Meter => Self {
                layout,
                panel_radius: 12,
                control_radius: 12,
                switch_radius: 10,
                icon_btn_size: 28.0,
                btn_height: 28.0,
                show_panel_bg: true,
                show_panel_border: false,
                show_btn_border: false,
                transparent_idle_btn: false,
                square_knob: false,
                use_mono_labels: false,
                compact_spacing: false,
            },
            UiLayout::Studio => Self {
                layout,
                panel_radius: 4,
                control_radius: 3,
                switch_radius: 2,
                icon_btn_size: 26.0,
                btn_height: 26.0,
                show_panel_bg: true,
                show_panel_border: true,
                show_btn_border: true,
                transparent_idle_btn: false,
                square_knob: true,
                use_mono_labels: true,
                compact_spacing: false,
            },
        }
    }

    fn panel_frame(self, pal: &ThemePalette, nested: bool) -> Frame {
        let fill = if !self.show_panel_bg {
            Color32::TRANSPARENT
        } else if nested {
            pal.shell
        } else {
            pal.card
        };
        let stroke = if self.show_panel_border {
            Stroke::new(1.0_f32, pal.border)
        } else {
            Stroke::NONE
        };
        let margin = if !self.show_panel_bg {
            Margin::symmetric(2, 4)
        } else if self.compact_spacing {
            Margin::symmetric(10, 8)
        } else {
            Margin::symmetric(12, 10)
        };
        Frame::NONE
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(self.panel_radius))
            .inner_margin(margin)
    }

    fn draw_divider(ui: &mut egui::Ui, pal: &ThemePalette) {
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
        ui.painter().rect_filled(
            rect,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(pal.border.r(), pal.border.g(), pal.border.b(), 140),
        );
    }
}

pub struct WattPeekApp {
    client: Arc<HudClient>,
    show_settings: bool,
    show_diagnostics: bool,
    diag_copied_until: Option<f64>,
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
            show_diagnostics: false,
            diag_copied_until: None,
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

fn format_diagnostic_report(diag: &DiagnosticSnapshot) -> String {
    let mut lines = Vec::new();
    lines.push(format!("WattPeek Diagnostics (os={})", std::env::consts::OS));
    for p in &diag.providers {
        match &p.error {
            Some(err) => lines.push(format!("provider {} => ERR: {err}", p.name)),
            None => lines.push(format!("provider {} => ok ({} devices)", p.name, p.device_count)),
        }
    }
    for pr in &diag.probes {
        let vid_pid = match (pr.vendor_id, pr.product_id) {
            (Some(v), Some(p)) => format!("{v:04X}:{p:04X}"),
            _ => "-".into(),
        };
        let up = match (pr.usage_page, pr.usage) {
            (Some(up), Some(u)) => format!("{up:04X}:{u:04X}"),
            (Some(up), None) => format!("{up:04X}"),
            _ => "-".into(),
        };
        lines.push(format!(
            "[{}] {} vid_pid={} up_u={} outcome={:?} detail={}",
            pr.provider, pr.label, vid_pid, up, pr.outcome, pr.detail
        ));
    }
    lines.join("\n")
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

fn build_device_subtitle(dev: &DeviceBattery, cfg: &AppConfig) -> String {
    let lang = cfg.language;
    if !dev.sub_batteries.is_empty() {
        return dev
            .sub_batteries
            .iter()
            .map(|s| format!("{} {}%", s.label, s.percent))
            .collect::<Vec<_>>()
            .join("  ·  ");
    }

    if dev.percent.is_none() {
        return i18n::connected_no_battery_data(lang).to_string();
    }

    let mut parts = vec![i18n::connection_label(dev.connection, lang).to_string()];
    match dev.charging {
        ChargingState::Charging => parts.push(i18n::state_charging(lang).into()),
        ChargingState::Full => parts.push(i18n::state_full(lang).into()),
        ChargingState::Discharging => {
            if dev.percent.is_some_and(|p| p <= cfg.low_threshold) {
                parts.push(i18n::state_low_battery(lang).into());
            } else if let Some(hrs) = dev.estimated_hours_left {
                parts.push(i18n::state_hours_left(lang, hrs));
            }
        }
        ChargingState::Unknown => {}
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
        p.rect_stroke(rect, rad, Stroke::new(1.0_f32, border), egui::StrokeKind::Inside);
    }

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

#[derive(Clone, Copy)]
struct ButtonColors {
    bg: Color32,
    hover: Color32,
    border: Color32,
    fg: Color32,
}

impl ButtonColors {
    fn neutral(pal: &ThemePalette) -> Self {
        Self {
            bg: pal.btn_bg,
            hover: pal.btn_hover,
            border: pal.border,
            fg: pal.text,
        }
    }

    fn primary(pal: &ThemePalette) -> Self {
        Self {
            bg: pal.primary,
            hover: pal.primary_hover,
            border: pal.primary,
            fg: Color32::WHITE,
        }
    }
}

fn action_pill_button(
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
            Color32::from_rgba_unmultiplied(colors.border.r(), colors.border.g(), colors.border.b(), 120)
        } else {
            colors.border
        };
        p.rect_stroke(rect, rad, Stroke::new(1.0_f32, stroke_col), egui::StrokeKind::Inside);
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

fn toggle_switch(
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
                if style.layout == UiLayout::Studio {
                    pal.primary
                } else {
                    Color32::from_rgb(52, 211, 153)
                }
            } else if resp.hovered() {
                pal.btn_hover
            } else {
                pal.bar_track
            };
            let p = ui.painter_at(rect);
            let rad = CornerRadius::same(style.switch_radius);
            p.rect_filled(rect, rad, bg);
            if style.show_btn_border && !*value {
                p.rect_stroke(rect, rad, Stroke::new(1.0_f32, pal.border), egui::StrokeKind::Inside);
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
        let style = LayoutStyle::from_layout(cfg.layout);

        if self.applied_theme != Some(cfg.theme) {
            configure_visuals(ctx, cfg.theme);
            self.applied_theme = Some(cfg.theme);
        }

        let shell_margin = if style.compact_spacing {
            Margin::symmetric(14, 12)
        } else {
            Margin::symmetric(16, 14)
        };
        let shell_frame = Frame::NONE
            .fill(pal.shell)
            .stroke(Stroke::new(1.0_f32, pal.border))
            .inner_margin(shell_margin);

        egui::CentralPanel::default()
            .frame(shell_frame)
            .show(ctx, |ui| {
                self.render_header(ui, &pal, style, cfg);
                ui.add_space(if style.compact_spacing { 8.0 } else { 10.0 });

                if self.show_settings {
                    egui::ScrollArea::vertical()
                        .max_height(356.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            self.render_settings(
                                ui,
                                &pal,
                                style,
                                cfg,
                                autostart_enabled,
                                &snap.diagnostics,
                            );
                            ui.add_space(10.0);
                            self.render_device_list(ui, &pal, style, cfg, &snap.devices, false);
                        });
                } else {
                    self.render_device_list(ui, &pal, style, cfg, &snap.devices, true);
                }

                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    self.render_footer(ui, &pal, style, cfg, &snap.devices);
                });
            });

        if self.show_close_modal {
            self.render_close_modal(ctx, &pal, style, cfg.language);
        }
    }
}

impl WattPeekApp {
    fn render_header(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        style: LayoutStyle,
        cfg: &AppConfig,
    ) {
        ui.horizontal(|ui| {
            if let Some(tex) = &self.logo_texture {
                let logo_sz = if style.compact_spacing { 18.0 } else { 20.0 };
                ui.add(
                    egui::Image::new((tex.id(), Vec2::splat(logo_sz)))
                        .corner_radius(CornerRadius::same(style.control_radius.min(6))),
                );
                ui.add_space(2.0);
            }
            let title_text = if style.layout == UiLayout::Studio {
                "WATTPEEK"
            } else {
                "WattPeek"
            };
            let mut title_rt = RichText::new(title_text)
                .size(if style.compact_spacing { 14.0 } else { 15.5 })
                .strong()
                .color(pal.text);
            if style.use_mono_labels {
                title_rt = title_rt.monospace();
            }
            ui.label(title_rt);

            ui.add_space(4.0);

            let lang = cfg.language;
            let (demo_text, demo_colors) = if cfg.demo_mode {
                (
                    i18n::demo_on(lang),
                    ButtonColors {
                        bg: Color32::from_rgb(66, 52, 24),
                        hover: Color32::from_rgb(84, 65, 28),
                        border: Color32::from_rgb(217, 159, 34),
                        fg: Color32::from_rgb(252, 211, 77),
                    },
                )
            } else {
                (
                    i18n::demo_off(lang),
                    ButtonColors {
                        fg: pal.muted,
                        ..ButtonColors::neutral(pal)
                    },
                )
            };

            let demo_btn = action_pill_button(ui, style, demo_text, demo_colors, None)
                .on_hover_text(i18n::demo_tooltip(lang));
            if demo_btn.clicked() {
                self.client.update_config(|c| c.demo_mode = !c.demo_mode);
            }

            let drag_w = (ui.available_width() - (style.icon_btn_size * 3.0 + 14.0)).max(8.0);
            let (_, drag_resp) =
                ui.allocate_exact_size(Vec2::new(drag_w, style.icon_btn_size), Sense::drag());
            if drag_resp.drag_started() {
                ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if header_icon_button(
                    ui,
                    pal,
                    style,
                    HeaderIcon::Close,
                    false,
                    i18n::tooltip_close(lang),
                )
                .clicked()
                {
                    self.show_close_modal = true;
                }
                if header_icon_button(
                    ui,
                    pal,
                    style,
                    HeaderIcon::Settings,
                    self.show_settings,
                    i18n::tooltip_settings(lang),
                )
                .clicked()
                {
                    self.show_settings = !self.show_settings;
                }
                if header_icon_button(
                    ui,
                    pal,
                    style,
                    HeaderIcon::Refresh,
                    false,
                    i18n::tooltip_refresh(lang),
                )
                .clicked()
                {
                    self.client.send(ClientMsg::RefreshNow);
                }
            });
        });

        if matches!(style.layout, UiLayout::Minimal | UiLayout::Flyout) {
            ui.add_space(6.0);
            LayoutStyle::draw_divider(ui, pal);
        }
    }

    fn render_settings(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        style: LayoutStyle,
        cfg: &AppConfig,
        autostart_enabled: bool,
        diagnostics: &DiagnosticSnapshot,
    ) {
        let lang = cfg.language;
        style.panel_frame(pal, false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = if style.compact_spacing { 5.0 } else { 7.0 };

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(i18n::language_label(lang))
                        .size(if style.compact_spacing { 11.5 } else { 12.0 })
                        .color(pal.text),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x =
                        if style.compact_spacing { 4.0 } else { 5.0 };
                    for option in UiLanguage::ALL.into_iter().rev() {
                        let selected = cfg.language == option;
                        let colors = if selected {
                            ButtonColors::primary(pal)
                        } else {
                            ButtonColors::neutral(pal)
                        };
                        if action_pill_button(ui, style, option.label(), colors, None).clicked() {
                            self.client.update_config(|c| c.language = option);
                        }
                    }
                });
            });

            ui.add_space(2.0);

            let mut notify = cfg.notifications_enabled;
            if toggle_switch(
                ui,
                pal,
                style,
                i18n::silent_notifications(lang),
                &mut notify,
            ) {
                self.client
                    .update_config(|c| c.notifications_enabled = notify);
            }
            ui.label(
                RichText::new(i18n::notifications_hint(lang, cfg.low_threshold))
                    .size(10.5)
                    .color(pal.muted),
            );

            ui.add_space(2.0);

            let mut tray_pct = cfg.tray_show_percent;
            if toggle_switch(ui, pal, style, i18n::tray_percent(lang), &mut tray_pct) {
                self.client
                    .update_config(|c| c.tray_show_percent = tray_pct);
            }

            ui.add_space(2.0);

            let layout_title = if style.use_mono_labels {
                RichText::new(i18n::layout_header(lang, true))
                    .size(10.0)
                    .monospace()
                    .color(pal.muted)
            } else {
                RichText::new(i18n::layout_header(lang, false))
                    .size(11.0)
                    .color(pal.muted)
            };
            ui.label(layout_title);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(if style.compact_spacing { 4.0 } else { 5.0 });
                for layout in UiLayout::ALL {
                    let selected = cfg.layout == layout;
                    let colors = if selected {
                        ButtonColors::primary(pal)
                    } else {
                        ButtonColors::neutral(pal)
                    };
                    if action_pill_button(ui, style, layout.label(lang), colors, None).clicked() {
                        self.client.update_config(|c| c.layout = layout);
                    }
                }
            });

            ui.add_space(2.0);

            let mut dev_mode = cfg.dev_mode;
            if toggle_switch(ui, pal, style, i18n::dev_mode(lang), &mut dev_mode) {
                self.client.update_config(|c| c.dev_mode = dev_mode);
            }

            if cfg.dev_mode {
                ui.add_space(4.0);
                if !style.show_panel_bg {
                    LayoutStyle::draw_divider(ui, pal);
                    ui.add_space(4.0);
                }
                style.panel_frame(pal, true).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = if style.compact_spacing { 5.0 } else { 7.0 };
                    let mut dev_hdr = RichText::new(i18n::dev_section_header(lang))
                        .size(10.0)
                        .strong()
                        .color(pal.muted);
                    if style.use_mono_labels {
                        dev_hdr = dev_hdr.monospace();
                    }
                    ui.label(dev_hdr);

                    ui.label(RichText::new(i18n::theme_label(lang)).size(12.0).color(pal.text));
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        let pill_w = ((ui.available_width() - 6.0) * 0.5).floor().max(110.0);
                        for theme in UiTheme::ALL {
                            let t_pal = ThemePalette::from_theme(theme);
                            let selected = cfg.theme == theme;
                            let row_h = if style.compact_spacing { 22.0 } else { 25.0 };
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(pill_w, row_h), Sense::click());
                            let p = ui.painter_at(rect);
                            let bg = if selected {
                                pal.primary
                            } else if resp.hovered() {
                                pal.btn_hover
                            } else if style.transparent_idle_btn {
                                Color32::TRANSPARENT
                            } else {
                                pal.btn_bg
                            };
                            let rad = CornerRadius::same(style.control_radius);
                            if bg != Color32::TRANSPARENT {
                                p.rect_filled(rect, rad, bg);
                            }
                            if style.show_btn_border || selected || style.transparent_idle_btn {
                                let stroke_col = if selected {
                                    pal.primary
                                } else if style.transparent_idle_btn && !style.show_btn_border {
                                    Color32::from_rgba_unmultiplied(
                                        pal.border.r(),
                                        pal.border.g(),
                                        pal.border.b(),
                                        110,
                                    )
                                } else {
                                    pal.border
                                };
                                p.rect_stroke(
                                    rect,
                                    rad,
                                    Stroke::new(1.0_f32, stroke_col),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            p.circle_filled(
                                Pos2::new(rect.left() + 13.0, rect.center().y),
                                5.0_f32,
                                t_pal.swatch,
                            );
                            let font = if style.use_mono_labels {
                                egui::FontId::monospace(10.0)
                            } else {
                                egui::FontId::proportional(10.5)
                            };
                            p.text(
                                Pos2::new(rect.left() + 24.0, rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                theme.label(lang),
                                font,
                                if selected { Color32::WHITE } else { pal.text },
                            );
                            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                self.client.update_config(|c| c.theme = theme);
                            }
                        }
                    });

                    let mut auto = autostart_enabled;
                    if toggle_switch(ui, pal, style, i18n::autostart(lang), &mut auto) {
                        self.client.set_autostart(auto);
                    }

                    let mut low_thresh = cfg.low_threshold;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(i18n::alert_threshold(lang))
                                .size(if style.compact_spacing { 11.5 } else { 12.0 })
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

                    let mut show_names = cfg.show_device_names;
                    if toggle_switch(ui, pal, style, i18n::exp_model_names(lang), &mut show_names) {
                        self.client
                            .update_config(|c| c.show_device_names = show_names);
                    }

                    let mut fast = cfg.fast_polling;
                    if toggle_switch(ui, pal, style, i18n::exp_fast_polling(lang), &mut fast) {
                        self.client.update_config(|c| c.fast_polling = fast);
                    }

                    let mut show_diag = self.show_diagnostics;
                    if toggle_switch(
                        ui,
                        pal,
                        style,
                        i18n::exp_diagnostics(lang),
                        &mut show_diag,
                    ) {
                        self.show_diagnostics = show_diag;
                    }

                    if self.show_diagnostics {
                        self.render_diagnostics(ui, pal, style, lang, diagnostics);
                    }
                });
            }

            if !cfg.hidden_devices.is_empty() {
                ui.add_space(4.0);
                if action_pill_button(
                    ui,
                    style,
                    i18n::show_hidden_devices(lang),
                    ButtonColors::neutral(pal),
                    Some(ui.available_width()),
                )
                .clicked()
                {
                    self.client.update_config(|c| c.hidden_devices.clear());
                }
            }
        });
    }

    fn render_diagnostics(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        style: LayoutStyle,
        lang: UiLanguage,
        diag: &DiagnosticSnapshot,
    ) {
        style.panel_frame(pal, false).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(i18n::diag_providers(lang))
                        .size(9.5)
                        .strong()
                        .color(pal.muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let now = ui.input(|i| i.time);
                    let copied = self
                        .diag_copied_until
                        .map(|until| now < until)
                        .unwrap_or(false);
                    let btn_text = if copied {
                        i18n::diag_copied(lang)
                    } else {
                        i18n::diag_copy_report(lang)
                    };
                    if action_pill_button(
                        ui,
                        style,
                        btn_text,
                        ButtonColors::neutral(pal),
                        None,
                    )
                    .clicked()
                    {
                        ui.ctx().copy_text(format_diagnostic_report(diag));
                        self.diag_copied_until = Some(now + 2.0);
                    }
                });
            });

            ui.add_space(4.0);
            if diag.providers.is_empty() {
                ui.label(
                    RichText::new(i18n::diag_empty_summary(lang))
                        .size(10.0)
                        .color(pal.muted),
                );
            } else {
                let summary = diag
                    .providers
                    .iter()
                    .map(|p| {
                        if p.ok {
                            format!("{}: {}", p.name, p.device_count)
                        } else {
                            format!("{}: err", p.name)
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" · ");
                ui.label(RichText::new(summary).size(10.0).color(pal.text));
            }

            if !diag.probes.is_empty() {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(i18n::diag_interfaces(lang, diag.probes.len()))
                        .size(9.5)
                        .strong()
                        .color(pal.muted),
                );
                ui.add_space(2.0);
                for probe in diag.probes.iter().take(24) {
                    let ids = match (probe.vendor_id, probe.product_id) {
                        (Some(v), Some(p)) => format!("{v:04X}:{p:04X}"),
                        _ => probe.provider.clone(),
                    };
                    let up_info = match (probe.usage_page, probe.usage) {
                        (Some(up), Some(u)) => format!(" UP:{up:04X}/U:{u:04X}"),
                        (Some(up), None) => format!(" UP:{up:04X}"),
                        _ => String::new(),
                    };
                    let outcome_color = match probe.outcome {
                        ProbeOutcome::Matched => Color32::from_rgb(74, 222, 128),
                        ProbeOutcome::Sleeping => Color32::from_rgb(250, 204, 21),
                        ProbeOutcome::UnsupportedProtocol => Color32::from_rgb(251, 146, 60),
                        ProbeOutcome::AccessDenied | ProbeOutcome::Skipped => pal.muted,
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!("[{ids}{up_info}]"))
                                .size(9.5)
                                .monospace()
                                .color(pal.muted),
                        );
                        ui.label(
                            RichText::new(&probe.label)
                                .size(10.0)
                                .color(pal.text),
                        );
                        ui.label(
                            RichText::new(format!("· {}", probe.outcome.label(lang)))
                                .size(9.5)
                                .color(outcome_color),
                        );
                    });
                    if !probe.detail.is_empty() {
                        ui.label(
                            RichText::new(format!("  {}", probe.detail))
                                .size(9.0)
                                .color(pal.muted),
                        );
                    }
                }
            }
        });
    }

    fn render_device_list(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        style: LayoutStyle,
        cfg: &AppConfig,
        devices: &[DeviceBattery],
        wrap_scroll: bool,
    ) {
        let lang = cfg.language;
        let visible: Vec<&DeviceBattery> = devices.iter().filter(|d| !d.hidden).collect();
        if visible.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(56.0);
                ui.label(
                    RichText::new(i18n::empty_devices_title(lang))
                        .size(13.5)
                        .strong()
                        .color(pal.text),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(i18n::empty_devices_hint(lang))
                        .size(11.5)
                        .color(pal.muted),
                );
                ui.add_space(16.0);
                if action_pill_button(
                    ui,
                    style,
                    i18n::enable_demo_mode(lang),
                    ButtonColors::neutral(pal),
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
            let scroll_height = (ui.available_height() - 28.0).max(120.0);
            egui::ScrollArea::vertical()
                .max_height(scroll_height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    self.render_devices_in_layout(ui, pal, cfg, &visible);
                });
        } else {
            self.render_devices_in_layout(ui, pal, cfg, &visible);
        }
    }

    fn render_devices_in_layout(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        cfg: &AppConfig,
        visible: &[&DeviceBattery],
    ) {
        let count = visible.len();
        for (idx, dev) in visible.iter().enumerate() {
            match cfg.layout {
                UiLayout::Flyout => {
                    self.render_device_flyout(ui, pal, cfg, dev);
                    if idx + 1 < count {
                        ui.add_space(4.0);
                        let (sep_rect, _) =
                            ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                        ui.painter().rect_filled(
                            sep_rect,
                            CornerRadius::ZERO,
                            Color32::from_rgba_unmultiplied(
                                pal.border.r(),
                                pal.border.g(),
                                pal.border.b(),
                                135,
                            ),
                        );
                        ui.add_space(4.0);
                    }
                }
                UiLayout::Minimal => {
                    self.render_device_minimal(ui, pal, cfg, dev);
                    ui.add_space(14.0);
                }
                UiLayout::Compact => {
                    self.render_device_compact(ui, pal, cfg, dev);
                    ui.add_space(4.0);
                }
                UiLayout::Meter => {
                    self.render_device_meter(ui, pal, cfg, dev);
                    ui.add_space(8.0);
                }
                UiLayout::Studio => {
                    self.render_device_studio(ui, pal, cfg, dev);
                    ui.add_space(8.0);
                }
            }
        }
    }

    fn render_device_name_field(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        lang: UiLanguage,
        dev: &DeviceBattery,
        font_size: f32,
        strong: bool,
    ) {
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
            let mut rt = RichText::new(dev.display_name())
                .size(font_size)
                .color(pal.text);
            if strong {
                rt = rt.strong();
            }
            let name_resp = ui
                .add(egui::Label::new(rt).truncate().sense(Sense::click()))
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(i18n::click_to_rename(lang));
            if name_resp.clicked() {
                self.editing_id = Some(dev.id.clone());
                self.editing_buf = dev.display_name().to_string();
            }
        }
    }

    fn attach_device_context_menu(
        &mut self,
        resp: &egui::Response,
        cfg: &AppConfig,
        dev: &DeviceBattery,
    ) {
        let lang = cfg.language;
        resp.context_menu(|ui| {
            let is_tray_pinned = cfg.tray_device_id.as_deref() == Some(dev.id.as_str());
            let pin_label = if is_tray_pinned {
                i18n::ctx_auto_tray(lang)
            } else {
                i18n::ctx_show_in_tray(lang)
            };
            if ui.button(pin_label).clicked() {
                let id = dev.id.clone();
                self.client.update_config(|c| {
                    c.tray_device_id = if is_tray_pinned { None } else { Some(id) };
                });
                ui.close_menu();
            }
            if ui.button(i18n::ctx_rename(lang)).clicked() {
                self.editing_id = Some(dev.id.clone());
                self.editing_buf = dev.display_name().to_string();
                ui.close_menu();
            }
            if ui.button(i18n::ctx_hide_device(lang)).clicked() {
                let id = dev.id.clone();
                self.client.update_config(|c| {
                    c.hidden_devices.insert(id);
                });
                ui.close_menu();
            }
        });
    }

    /// Variant 1: Clean borderless Windows 11 flyout row.
    fn render_device_flyout(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        cfg: &AppConfig,
        dev: &DeviceBattery,
    ) {
        let accent = level_color(dev.percent, dev.charging, pal.is_light);
        let pct_text = dev
            .percent
            .map(|p| format!("{p}%"))
            .unwrap_or_else(|| "--%".into());
        let subtitle = build_device_subtitle(dev, cfg);

        let resp = Frame::NONE
            .fill(Color32::TRANSPARENT)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(8, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                    draw_category_icon(ui.painter(), icon_rect, dev.category, pal.text);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 68.0).max(110.0));
                        self.render_device_name_field(ui, pal, cfg.language, dev, 14.0, true);
                        ui.label(RichText::new(subtitle).size(10.5).color(pal.muted));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(pct_text).size(17.5).strong().color(accent));
                    });
                });
                ui.add_space(7.0);
                let (bar_rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 3.0), Sense::hover());
                ui.painter()
                    .rect_filled(bar_rect, CornerRadius::same(2), pal.bar_track);
                if let Some(pct) = dev.percent {
                    let fill_w = (bar_rect.width() * (pct.min(100) as f32 / 100.0)).max(4.0);
                    ui.painter().rect_filled(
                        Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, bar_rect.height())),
                        CornerRadius::same(2),
                        accent,
                    );
                }
            })
            .response;

        if resp.hovered() {
            ui.painter().rect_stroke(
                resp.rect,
                CornerRadius::same(8),
                Stroke::new(1.0_f32, pal.border),
                egui::StrokeKind::Inside,
            );
        }
        self.attach_device_context_menu(&resp, cfg, dev);
    }

    /// Variant 2: Pure typographic minimal layout with zero boxes.
    fn render_device_minimal(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        cfg: &AppConfig,
        dev: &DeviceBattery,
    ) {
        let accent = level_color(dev.percent, dev.charging, pal.is_light);
        let pct_text = dev
            .percent
            .map(|p| format!("{p}%"))
            .unwrap_or_else(|| "--%".into());
        let subtitle = build_device_subtitle(dev, cfg);

        let resp = Frame::NONE
            .inner_margin(Margin::symmetric(2, 2))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(10.0, 18.0), Sense::hover());
                    ui.painter()
                        .circle_filled(dot_rect.center(), 3.8, accent);
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 78.0).max(110.0));
                        self.render_device_name_field(ui, pal, cfg.language, dev, 15.0, false);
                        ui.label(RichText::new(subtitle).size(10.5).color(pal.muted));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(pct_text).size(22.0).color(pal.text));
                    });
                });
                ui.add_space(6.0);
                let (bar_rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.5), Sense::hover());
                ui.painter()
                    .rect_filled(bar_rect, CornerRadius::ZERO, pal.bar_track);
                if let Some(pct) = dev.percent {
                    let fill_w = (bar_rect.width() * (pct.min(100) as f32 / 100.0)).max(4.0);
                    ui.painter().rect_filled(
                        Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, bar_rect.height())),
                        CornerRadius::ZERO,
                        accent,
                    );
                }
            })
            .response;

        self.attach_device_context_menu(&resp, cfg, dev);
    }

    /// Variant 3: High-density single-row utility layout.
    fn render_device_compact(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        cfg: &AppConfig,
        dev: &DeviceBattery,
    ) {
        let accent = level_color(dev.percent, dev.charging, pal.is_light);
        let pct_text = dev
            .percent
            .map(|p| format!("{p:>3}%"))
            .unwrap_or_else(|| " --%".into());
        let conn_short = match dev.connection {
            ConnectionKind::UsbDongle => "2.4G",
            ConnectionKind::BluetoothLE => "BLE",
            ConnectionKind::Bluetooth => "BT",
            ConnectionKind::WiredUsb => "USB",
            ConnectionKind::Unknown => "SYS",
        };

        let resp = Frame::NONE
            .fill(pal.card)
            .stroke(Stroke::new(1.0_f32, pal.border))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(Margin::symmetric(9, 7))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    draw_category_icon(ui.painter(), icon_rect, dev.category, pal.text);
                    ui.add_space(4.0);
                    ui.scope(|ui| {
                        ui.set_width((ui.available_width() - 138.0).max(80.0));
                        self.render_device_name_field(ui, pal, cfg.language, dev, 12.5, true);
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(pct_text)
                                .size(13.0)
                                .monospace()
                                .strong()
                                .color(accent),
                        );
                        ui.add_space(6.0);
                        let (bar_rect, _) =
                            ui.allocate_exact_size(Vec2::new(48.0, 5.0), Sense::hover());
                        ui.painter()
                            .rect_filled(bar_rect, CornerRadius::same(2), pal.bar_track);
                        if let Some(pct) = dev.percent {
                            let fill_w =
                                (bar_rect.width() * (pct.min(100) as f32 / 100.0)).max(3.0);
                            ui.painter().rect_filled(
                                Rect::from_min_size(
                                    bar_rect.min,
                                    Vec2::new(fill_w, bar_rect.height()),
                                ),
                                CornerRadius::same(2),
                                accent,
                            );
                        }
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(conn_short)
                                .size(9.5)
                                .monospace()
                                .color(pal.muted),
                        );
                    });
                });
            })
            .response;

        self.attach_device_context_menu(&resp, cfg, dev);
    }

    /// Variant 4: Full-width horizontal level-meter strip.
    fn render_device_meter(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        cfg: &AppConfig,
        dev: &DeviceBattery,
    ) {
        let accent = level_color(dev.percent, dev.charging, pal.is_light);
        let pct_text = dev
            .percent
            .map(|p| format!("{p}%"))
            .unwrap_or_else(|| "--%".into());
        let subtitle = build_device_subtitle(dev, cfg);

        let w = ui.available_width();
        let (outer_rect, _) = ui.allocate_exact_size(Vec2::new(w, 54.0), Sense::hover());
        let bg = pal.card;
        ui.painter()
            .rect_filled(outer_rect, CornerRadius::same(10), bg);
        if let Some(pct) = dev.percent {
            let fill_w = (outer_rect.width() * (pct.min(100) as f32 / 100.0)).max(8.0);
            let fill_rect =
                Rect::from_min_size(outer_rect.min, Vec2::new(fill_w, outer_rect.height()));
            let alpha = if pal.is_light { 42 } else { 38 };
            ui.painter().rect_filled(
                fill_rect,
                CornerRadius::same(10),
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), alpha),
            );
            let stripe_rect = Rect::from_min_size(
                Pos2::new(outer_rect.left(), outer_rect.bottom() - 3.0),
                Vec2::new(fill_w, 3.0),
            );
            ui.painter()
                .rect_filled(stripe_rect, CornerRadius::same(2), accent);
        }

        let inner_rect = outer_rect.shrink2(Vec2::new(12.0, 8.0));
        let resp = ui
            .scope_builder(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
                ui.horizontal_centered(|ui| {
                    let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                    draw_category_icon(ui.painter(), icon_rect, dev.category, pal.text);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 68.0).max(100.0));
                        self.render_device_name_field(ui, pal, cfg.language, dev, 14.0, true);
                        ui.label(RichText::new(subtitle).size(10.5).color(pal.muted));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(pct_text).size(18.5).strong().color(accent));
                    });
                });
            })
            .response
            .interact(Sense::click());

        self.attach_device_context_menu(&resp, cfg, dev);
    }

    /// Variant 5: Hardware console style with circular arc gauge and 10-tick meter.
    fn render_device_studio(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        cfg: &AppConfig,
        dev: &DeviceBattery,
    ) {
        let accent = level_color(dev.percent, dev.charging, pal.is_light);
        let pct_text = dev
            .percent
            .map(|p| format!("{p:02}%"))
            .unwrap_or_else(|| "--%".into());
        let subtitle = build_device_subtitle(dev, cfg).to_uppercase();

        let resp = Frame::NONE
            .fill(pal.card)
            .stroke(Stroke::new(1.0_f32, pal.border))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Circular arc battery ring gauge
                    let (ring_rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                    let center = ring_rect.center();
                    let r = 13.5_f32;
                    let steps = 28;
                    for i in 0..steps {
                        let a0 = -std::f32::consts::FRAC_PI_2
                            + (i as f32 / steps as f32) * std::f32::consts::TAU;
                        let a1 = -std::f32::consts::FRAC_PI_2
                            + ((i + 1) as f32 / steps as f32) * std::f32::consts::TAU;
                        let p0 = Pos2::new(center.x + r * a0.cos(), center.y + r * a0.sin());
                        let p1 = Pos2::new(center.x + r * a1.cos(), center.y + r * a1.sin());
                        let active = dev
                            .percent
                            .map(|pct| (i as f32 / steps as f32) < (pct.min(100) as f32 / 100.0))
                            .unwrap_or(false);
                        ui.painter().line_segment(
                            [p0, p1],
                            Stroke::new(2.5_f32, if active { accent } else { pal.bar_track }),
                        );
                    }
                    let icon_box = Rect::from_center_size(center, Vec2::splat(16.0));
                    draw_category_icon(ui.painter(), icon_box, dev.category, pal.text);

                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 78.0).max(100.0));
                        self.render_device_name_field(ui, pal, cfg.language, dev, 13.5, true);
                        ui.label(
                            RichText::new(subtitle)
                                .size(9.0)
                                .monospace()
                                .color(pal.muted),
                        );
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(pct_text)
                                .size(17.5)
                                .monospace()
                                .strong()
                                .color(accent),
                        );
                    });
                });

                ui.add_space(7.0);
                // 10-segment hardware LED scale
                let total_w = ui.available_width();
                let (seg_row, _) = ui.allocate_exact_size(Vec2::new(total_w, 4.0), Sense::hover());
                let gap = 3.0_f32;
                let seg_w = ((total_w - gap * 9.0) / 10.0).max(4.0);
                let filled_segs = dev
                    .percent
                    .map(|p| ((p.min(100) as f32 / 10.0).ceil() as usize).min(10))
                    .unwrap_or(0);
                for s in 0..10 {
                    let x = seg_row.left() + s as f32 * (seg_w + gap);
                    let r = Rect::from_min_size(Pos2::new(x, seg_row.top()), Vec2::new(seg_w, 4.0));
                    let col = if s < filled_segs {
                        accent
                    } else {
                        pal.bar_track
                    };
                    ui.painter().rect_filled(r, CornerRadius::same(1), col);
                }
            })
            .response;

        self.attach_device_context_menu(&resp, cfg, dev);
    }

    fn render_footer(
        &self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        style: LayoutStyle,
        cfg: &AppConfig,
        devices: &[DeviceBattery],
    ) {
        let lang = cfg.language;
        let count = devices.iter().filter(|d| !d.hidden).count();
        ui.horizontal(|ui| {
            let mut count_rt = RichText::new(i18n::footer_devices_count(lang, count, cfg.dev_mode))
                .size(10.5)
                .color(pal.muted);
            if style.use_mono_labels {
                count_rt = count_rt.monospace();
            }
            ui.label(count_rt);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for layout in UiLayout::ALL.into_iter().rev() {
                    let selected = cfg.layout == layout;
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(19.0, 18.0), Sense::click());
                    let bg = if selected {
                        pal.primary
                    } else if resp.hovered() {
                        pal.btn_hover
                    } else if style.transparent_idle_btn {
                        Color32::TRANSPARENT
                    } else {
                        pal.btn_bg
                    };
                    let rad = CornerRadius::same(style.control_radius.min(6));
                    if bg != Color32::TRANSPARENT {
                        ui.painter().rect_filled(rect, rad, bg);
                    }
                    if style.show_btn_border && !selected {
                        ui.painter().rect_stroke(
                            rect,
                            rad,
                            Stroke::new(1.0_f32, pal.border),
                            egui::StrokeKind::Inside,
                        );
                    }
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        layout.short_num(),
                        if style.use_mono_labels {
                            egui::FontId::monospace(10.0)
                        } else {
                            egui::FontId::proportional(10.0)
                        },
                        if selected { Color32::WHITE } else { pal.muted },
                    );
                    if resp
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(layout.label(lang))
                        .clicked()
                    {
                        self.client.update_config(|c| c.layout = layout);
                    }
                }
            });
        });
    }

    fn render_close_modal(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
        style: LayoutStyle,
        lang: UiLanguage,
    ) {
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
                        .corner_radius(CornerRadius::same(style.panel_radius.max(4)))
                        .inner_margin(Margin::symmetric(16, 16))
                        .show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new(i18n::close_modal_title(lang))
                                        .size(14.5)
                                        .strong()
                                        .color(pal.text),
                                );
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(i18n::close_modal_desc(lang))
                                        .size(11.0)
                                        .color(pal.muted),
                                );
                                ui.add_space(16.0);

                                ui.columns(2, |cols| {
                                    let w = cols[0].available_width();
                                    if action_pill_button(
                                        &mut cols[0],
                                        style,
                                        i18n::minimize_to_tray(lang),
                                        ButtonColors::primary(pal),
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
                                        style,
                                        i18n::exit_app(lang),
                                        ButtonColors {
                                            bg: Color32::from_rgb(74, 34, 44),
                                            hover: Color32::from_rgb(98, 42, 54),
                                            border: Color32::from_rgb(168, 68, 86),
                                            fg: Color32::from_rgb(253, 164, 175),
                                        },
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
