use battmon_core::{ChargingState, UiTheme};
use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, Sense, Stroke, Vec2};

#[derive(Clone, Copy)]
pub(super) struct ThemePalette {
    pub(super) is_light: bool,
    pub(super) shell: Color32,
    pub(super) card: Color32,
    pub(super) card_hover: Color32,
    pub(super) border: Color32,
    pub(super) text: Color32,
    pub(super) muted: Color32,
    pub(super) btn_bg: Color32,
    pub(super) btn_hover: Color32,
    pub(super) bar_track: Color32,
    pub(super) primary: Color32,
    pub(super) primary_hover: Color32,
    pub(super) swatch: Color32,
}

impl ThemePalette {
    pub(super) fn from_theme(theme: UiTheme) -> Self {
        match crate::system_theme::resolve_theme(theme) {
            UiTheme::System | UiTheme::Graphite => Self {
                is_light: false,
                shell: Color32::from_rgb(18, 21, 29),
                card: Color32::from_rgb(26, 30, 41),
                card_hover: Color32::from_rgb(34, 39, 53),
                border: Color32::from_rgb(42, 47, 63),
                text: Color32::from_rgb(244, 246, 251),
                muted: Color32::from_rgb(154, 164, 184),
                btn_bg: Color32::from_rgb(30, 35, 47),
                btn_hover: Color32::from_rgb(43, 49, 65),
                bar_track: Color32::from_rgb(42, 47, 61),
                primary: Color32::from_rgb(13, 148, 136),
                primary_hover: Color32::from_rgb(20, 184, 166),
                swatch: Color32::from_rgb(20, 184, 166),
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
pub(super) struct LayoutStyle {
    pub(super) panel_radius: u8,
    pub(super) control_radius: u8,
    pub(super) switch_radius: u8,
    pub(super) icon_btn_size: f32,
    pub(super) btn_height: f32,
    pub(super) show_panel_bg: bool,
    pub(super) show_panel_border: bool,
    pub(super) show_btn_border: bool,
    pub(super) transparent_idle_btn: bool,
    pub(super) square_knob: bool,
    pub(super) use_mono_labels: bool,
    pub(super) compact_spacing: bool,
}

impl LayoutStyle {
    pub(super) fn tiles() -> Self {
        Self {
            panel_radius: 12,
            control_radius: 8,
            switch_radius: 10,
            icon_btn_size: 27.0,
            btn_height: 27.0,
            show_panel_bg: true,
            show_panel_border: true,
            show_btn_border: false,
            transparent_idle_btn: true,
            square_knob: false,
            use_mono_labels: false,
            compact_spacing: false,
        }
    }

    pub(super) fn panel_frame(self, pal: &ThemePalette, nested: bool) -> Frame {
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

    pub(super) fn draw_divider(ui: &mut egui::Ui, pal: &ThemePalette) {
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
        ui.painter().rect_filled(
            rect,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(pal.border.r(), pal.border.g(), pal.border.b(), 140),
        );
    }
}

pub(super) fn level_color(pct: Option<u8>, charging: ChargingState, is_light: bool) -> Color32 {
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
