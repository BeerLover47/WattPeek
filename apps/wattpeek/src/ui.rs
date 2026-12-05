use crate::i18n;
use crate::ipc::{ClientMsg, HudClient};
use battmon_core::{
    AppConfig, ChargingState, DeviceBattery, DeviceCategory, DiagnosticSnapshot, OverlayPosition,
    ProbeOutcome, UiLanguage, UiTheme,
};
#[cfg(target_os = "windows")]
use battmon_core::TaskbarPosition;
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, Frame,
    Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2, ViewportCommand,
};
use std::sync::Arc;

#[cfg(target_os = "windows")]
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: *mut std::ffi::c_void,
        dwattribute: u32,
        pvattribute: *const std::ffi::c_void,
        cbattribute: u32,
    ) -> i32;
}

#[cfg(target_os = "windows")]
fn apply_win32_window_mode(topmost: bool, click_through: bool, focus: bool, alpha: u8) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetWindowLongPtrW, SetForegroundWindow, SetLayeredWindowAttributes,
        SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_NOTOPMOST, HWND_TOPMOST,
        LWA_ALPHA, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
        SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    };
    let title: Vec<u16> = "WattPeek\0".encode_utf16().collect();
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if hwnd.is_null() {
            return;
        }
        let corner_pref: u32 = 2; // DWMWCP_ROUND
        let _ = DwmSetWindowAttribute(
            hwnd,
            33, // DWMWA_WINDOW_CORNER_PREFERENCE
            (&corner_pref as *const u32).cast::<std::ffi::c_void>(),
            std::mem::size_of::<u32>() as u32,
        );
        let cur_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let mut ex = cur_ex;
        if topmost {
            ex &= !WS_EX_APPWINDOW;
            ex |= WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
            if click_through {
                ex |= WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
            } else {
                ex &= !(WS_EX_TRANSPARENT | WS_EX_NOACTIVATE);
            }
        } else {
            ex &= !(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE);
            ex |= WS_EX_APPWINDOW;
        }
        if alpha < 255 || click_through {
            ex |= WS_EX_LAYERED;
        }

        let taskbar_mask = WS_EX_TOOLWINDOW | WS_EX_APPWINDOW;
        let taskbar_changed = (cur_ex & taskbar_mask) != (ex & taskbar_mask);

        if taskbar_changed {
            ShowWindow(hwnd, SW_HIDE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex as isize);
            if (ex & WS_EX_LAYERED) != 0 {
                SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
            }
            ShowWindow(hwnd, if focus { SW_SHOW } else { SW_SHOWNOACTIVATE });
        } else {
            if ex != cur_ex {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex as isize);
            }
            if (ex & WS_EX_LAYERED) != 0 {
                SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
            }
        }

        let insert_after = if topmost {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        let flags = SWP_NOMOVE
            | SWP_NOSIZE
            | SWP_FRAMECHANGED
            | SWP_SHOWWINDOW
            | if focus { 0 } else { SWP_NOACTIVATE };
        SetWindowPos(hwnd, insert_after, 0, 0, 0, 0, flags);
        if focus {
            SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn apply_win32_window_mode(_topmost: bool, _click_through: bool, _focus: bool, _alpha: u8) {}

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
    fn tiles() -> Self {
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

#[derive(Default)]
struct SmoothScrollState {
    offset_y: f32,
    target_y: f32,
    max_scroll_y: f32,
    last_rect: Option<egui::Rect>,
}

impl SmoothScrollState {
    fn reset(&mut self) {
        self.offset_y = 0.0;
        self.target_y = 0.0;
    }

    fn show<R>(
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
    settings_scroll: SmoothScrollState,
    devices_scroll: SmoothScrollState,
    mini_mode: bool,
    mini_repositioning: bool,
    pending_passthrough_frames: u8,
    last_topmost_refresh: f64,
    last_mini_width: f32,
    last_applied_preset: Option<OverlayPosition>,
    last_saved_mini_pos: Option<[f32; 2]>,
    saved_hud_pos: Option<Pos2>,
    animated_pct: std::collections::HashMap<String, f32>,
}

impl WattPeekApp {
    pub fn new(cc: &eframe::CreationContext<'_>, client: Arc<HudClient>) -> Self {
        install_cyrillic_font(&cc.egui_ctx);
        let initial_cfg = client.snapshot().config;
        let initial_theme = initial_cfg.theme;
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
            settings_scroll: SmoothScrollState::default(),
            devices_scroll: SmoothScrollState::default(),
            mini_mode: initial_cfg.mini_mode,
            mini_repositioning: false,
            pending_passthrough_frames: if initial_cfg.mini_mode { 2 } else { 0 },
            last_topmost_refresh: 0.0,
            last_mini_width: 240.0,
            last_applied_preset: None,
            last_saved_mini_pos: initial_cfg.mini_pos,
            saved_hud_pos: None,
            animated_pct: std::collections::HashMap::new(),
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

#[derive(Clone, Copy)]
enum HeaderIcon {
    Refresh,
    #[cfg(target_os = "windows")]
    MiniBar,
    Check,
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
        #[cfg(target_os = "windows")]
        HeaderIcon::MiniBar => {
            let pill = Rect::from_center_size(c, Vec2::new(12.0, 6.2));
            p.rect_stroke(pill, CornerRadius::same(3), s, egui::StrokeKind::Middle);
            p.circle_filled(Pos2::new(c.x - 2.8, c.y), 1.0_f32, fg);
            p.line_segment(
                [Pos2::new(c.x - 0.3, c.y), Pos2::new(c.x + 3.4, c.y)],
                Stroke::new(1.4_f32, fg),
            );
        }
        HeaderIcon::Check => {
            p.line_segment([Pos2::new(c.x - 4.2, c.y + 0.2), Pos2::new(c.x - 1.2, c.y + 3.4)], s);
            p.line_segment([Pos2::new(c.x - 1.2, c.y + 3.4), Pos2::new(c.x + 4.4, c.y - 3.2)], s);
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

fn draw_category_icon_scaled(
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
                    let key_rect =
                        Rect::from_center_size(Pos2::new(c.x + dx * k, row_y), key_size);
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
            painter.line_segment([Pos2::new(c.x - 4.2 * k, c.y - 0.8 * k), l_tip], stem_stroke);
            painter.circle_filled(l_tip, stem_w * 0.5, color);

            // Right TWS earbud: filled head + eartip nub + angled stem
            let r_head = Pos2::new(c.x + 4.8 * k, c.y - 3.2 * k);
            painter.circle_filled(r_head, 3.4_f32 * k, color);
            painter.circle_filled(Pos2::new(c.x + 7.6 * k, c.y - 3.4 * k), 1.6_f32 * k, color);
            painter.circle_filled(r_head, (0.9_f32 * k).max(0.6_f32), bg_cutout);
            let r_tip = Pos2::new(c.x + 3.2 * k, c.y + 7.2 * k);
            painter.line_segment([Pos2::new(c.x + 4.2 * k, c.y - 0.8 * k), r_tip], stem_stroke);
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
            let nub = Rect::from_center_size(
                Pos2::new(c.x, c.y - 9.2 * k),
                Vec2::new(5.0 * k, 2.2 * k),
            );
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
        if self.client.take_restore_full_hud() {
            if self.mini_mode {
                self.exit_mini_mode(ctx);
            } else {
                apply_win32_window_mode(false, false, true, 255);
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            }
        }
        if self.client.take_enter_mini_mode() && !self.mini_mode {
            let cfg_snap = self.client.snapshot().config;
            self.enter_mini_mode(ctx, &cfg_snap, false);
        }

        if ctx.input(|i| i.viewport().close_requested()) && !self.show_close_modal {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.show_close_modal = true;
        }

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.show_close_modal {
                self.show_close_modal = false;
            } else if self.mini_mode {
                self.exit_mini_mode(ctx);
            } else if self.show_settings {
                self.show_settings = false;
            }
        }

        if self.mini_mode && self.mini_repositioning && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.lock_mini_position(ctx);
        }

        let snap = self.client.snapshot();
        let cfg = &snap.config;
        let autostart_enabled = snap.autostart_enabled;
        let pal = ThemePalette::from_theme(cfg.theme);
        let style = LayoutStyle::tiles();

        if self.applied_theme != Some(cfg.theme) {
            configure_visuals(ctx, cfg.theme);
            self.applied_theme = Some(cfg.theme);
        }

        if self.mini_mode {
            self.render_mini_bar(ctx, &pal, style, cfg, &snap.devices);
            return;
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
                    let lang = cfg.language;
                    ui.horizontal(|ui| {
                        if action_pill_button(
                            ui,
                            style,
                            i18n::back_button(lang),
                            ButtonColors::neutral(&pal),
                            None,
                        )
                        .clicked()
                        {
                            self.show_settings = false;
                        }
                        ui.add_space(6.0);
                        let mut heading = RichText::new(i18n::tooltip_settings(lang))
                            .size(13.0)
                            .strong()
                            .color(pal.text);
                        if style.use_mono_labels {
                            heading = heading.monospace();
                        }
                        ui.label(heading);
                    });
                    ui.add_space(if style.compact_spacing { 6.0 } else { 8.0 });

                    let scroll_height = (ui.available_height() - 28.0).max(160.0);
                    let mut settings_scroll = std::mem::take(&mut self.settings_scroll);
                    settings_scroll.show(ui, "settings_scroll", scroll_height, |ui| {
                        self.render_settings(
                            ui,
                            &pal,
                            style,
                            cfg,
                            autostart_enabled,
                            &snap.diagnostics,
                        );
                    });
                    self.settings_scroll = settings_scroll;
                } else {
                    self.render_device_list(ui, &pal, style, cfg, &snap.devices);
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
            let mut start_drag = false;

            if let Some(tex) = &self.logo_texture {
                let logo_sz = if style.compact_spacing { 18.0 } else { 22.0 };
                let logo_resp = ui
                    .add(
                        egui::Image::new((tex.id(), Vec2::splat(logo_sz)))
                            .corner_radius(CornerRadius::same(style.control_radius.min(6)))
                            .sense(Sense::drag()),
                    )
                    .on_hover_cursor(CursorIcon::Grab);
                if logo_resp.drag_started() {
                    start_drag = true;
                }
                ui.add_space(2.0);
            }
            let mut title_rt = RichText::new("WattPeek")
                .size(if style.compact_spacing { 14.0 } else { 16.0 })
                .strong()
                .color(pal.text);
            if style.use_mono_labels {
                title_rt = title_rt.monospace();
            }
            let title_resp = ui
                .add(egui::Label::new(title_rt).sense(Sense::drag()))
                .on_hover_cursor(CursorIcon::Grab);
            if title_resp.drag_started() {
                start_drag = true;
            }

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

            let icon_count = if cfg!(target_os = "windows") { 4.0 } else { 3.0 };
            let drag_w = (ui.available_width() - (style.icon_btn_size * icon_count + 20.0)).max(8.0);
            let (_, drag_resp) =
                ui.allocate_exact_size(Vec2::new(drag_w, style.icon_btn_size), Sense::drag());
            let drag_resp = drag_resp.on_hover_cursor(CursorIcon::Grab);
            if drag_resp.drag_started() {
                start_drag = true;
            }
            if start_drag {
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
                    if self.show_settings {
                        self.settings_scroll.reset();
                    }
                }
                #[cfg(target_os = "windows")]
                if header_icon_button(
                    ui,
                    pal,
                    style,
                    HeaderIcon::MiniBar,
                    false,
                    i18n::tooltip_mini_bar(lang),
                )
                .clicked()
                {
                    self.enter_mini_mode(ui.ctx(), cfg, false);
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

            let mut notify_full = cfg.notify_full_charge;
            if toggle_switch(
                ui,
                pal,
                style,
                i18n::notify_full_charge(lang),
                &mut notify_full,
            ) {
                self.client
                    .update_config(|c| c.notify_full_charge = notify_full);
            }

            let mut show_sleeping = cfg.show_sleeping;
            if toggle_switch(
                ui,
                pal,
                style,
                i18n::show_sleeping_devices(lang),
                &mut show_sleeping,
            ) {
                self.client
                    .update_config(|c| c.show_sleeping = show_sleeping);
            }

            ui.add_space(2.0);

            let mut tray_pct = cfg.tray_show_percent;
            if toggle_switch(ui, pal, style, i18n::tray_percent(lang), &mut tray_pct) {
                self.client
                    .update_config(|c| c.tray_show_percent = tray_pct);
            }

            #[cfg(target_os = "windows")]
            {
                let mut tb_widget = cfg.taskbar_widget;
                if toggle_switch(
                    ui,
                    pal,
                    style,
                    i18n::taskbar_widget_label(lang),
                    &mut tb_widget,
                ) {
                    self.client
                        .update_config(|c| c.taskbar_widget = tb_widget);
                }

                if cfg.taskbar_widget {
                    ui.columns(3, |cols| {
                        let options = [
                            (TaskbarPosition::Left, i18n::taskbar_pos_left(lang)),
                            (TaskbarPosition::NearTray, i18n::taskbar_pos_near_tray(lang)),
                            (TaskbarPosition::Custom, i18n::taskbar_pos_custom(lang)),
                        ];
                        for (idx, (pos, label)) in options.into_iter().enumerate() {
                            let selected = cfg.taskbar_position == pos;
                            let colors = if selected {
                                ButtonColors::primary(pal)
                            } else {
                                ButtonColors::neutral(pal)
                            };
                            let w = cols[idx].available_width();
                            if action_pill_button(&mut cols[idx], style, label, colors, Some(w))
                                .clicked()
                            {
                                self.client.update_config(|c| {
                                    c.taskbar_position = pos;
                                    if pos == TaskbarPosition::Custom
                                        && c.taskbar_custom_x.is_none()
                                    {
                                        c.taskbar_custom_x = Some(0.5);
                                    }
                                });
                            }
                        }
                    });

                    if cfg.taskbar_position == TaskbarPosition::Custom {
                        let mut pct = cfg.taskbar_custom_x.unwrap_or(0.5).clamp(0.0, 1.0) * 100.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().slider_width =
                                (ui.available_width() - 52.0).max(120.0);
                            if ui
                                .add(
                                    egui::Slider::new(&mut pct, 0.0..=100.0)
                                        .fixed_decimals(0)
                                        .suffix("%"),
                                )
                                .changed()
                            {
                                let ratio = (pct / 100.0).clamp(0.0, 1.0);
                                self.client.update_config(|c| {
                                    c.taskbar_position = TaskbarPosition::Custom;
                                    c.taskbar_custom_x = Some(ratio);
                                });
                            }
                        });
                    }

                    ui.label(
                        RichText::new(i18n::taskbar_drag_hint(lang))
                            .size(10.5)
                            .color(pal.muted),
                    );
                }
            }

            #[cfg(target_os = "windows")]
            {
                ui.add_space(4.0);
                LayoutStyle::draw_divider(ui, pal);
                ui.add_space(4.0);

                let overlay_title = if style.use_mono_labels {
                    RichText::new(i18n::overlay_section_header(lang, true))
                        .size(10.5)
                        .monospace()
                        .color(pal.muted)
                } else {
                    RichText::new(i18n::overlay_section_header(lang, false))
                        .size(11.5)
                        .strong()
                        .color(pal.text)
                };
                ui.label(overlay_title);

                for row in [OverlayPosition::PRESETS_TOP, OverlayPosition::PRESETS_BOTTOM] {
                    ui.columns(3, |cols| {
                        for (idx, preset) in row.into_iter().enumerate() {
                            let selected = cfg.mini_position == preset;
                            let colors = if selected {
                                ButtonColors::primary(pal)
                            } else {
                                ButtonColors::neutral(pal)
                            };
                            let w = cols[idx].available_width();
                            if action_pill_button(
                                &mut cols[idx],
                                style,
                                preset.arrow(),
                                colors,
                                Some(w),
                            )
                            .on_hover_text(preset.label(lang))
                            .clicked()
                            {
                                self.client.update_config(|c| c.mini_position = preset);
                            }
                        }
                    });
                }

                ui.columns(2, |cols| {
                    let w0 = cols[0].available_width();
                    let custom_selected = cfg.mini_position == OverlayPosition::Custom;
                    let move_colors = if custom_selected {
                        ButtonColors::primary(pal)
                    } else {
                        ButtonColors::neutral(pal)
                    };
                    if action_pill_button(
                        &mut cols[0],
                        style,
                        i18n::overlay_move_manually(lang),
                        move_colors,
                        Some(w0),
                    )
                    .clicked()
                    {
                        self.enter_mini_mode(cols[0].ctx(), cfg, true);
                    }

                    let w1 = cols[1].available_width();
                    if action_pill_button(
                        &mut cols[1],
                        style,
                        i18n::overlay_launch(lang),
                        ButtonColors::neutral(pal),
                        Some(w1),
                    )
                    .clicked()
                    {
                        self.enter_mini_mode(cols[1].ctx(), cfg, false);
                    }
                });

                ui.label(
                    RichText::new(i18n::overlay_hint(lang))
                        .size(10.5)
                        .color(pal.muted),
                );
            }

            ui.add_space(4.0);
            LayoutStyle::draw_divider(ui, pal);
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

        let scroll_height = (ui.available_height() - 26.0).max(160.0);
        let mut devices_scroll = std::mem::take(&mut self.devices_scroll);
        devices_scroll.show(ui, "devices_scroll", scroll_height, |ui| {
            self.render_devices_in_layout(ui, pal, cfg, &visible);
        });
        self.devices_scroll = devices_scroll;
    }

    fn render_devices_in_layout(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        cfg: &AppConfig,
        visible: &[&DeviceBattery],
    ) {
        let gap = 8.0_f32;
        let col_w = ((ui.available_width() - gap) * 0.5).max(120.0);
        let row_count = visible.len().div_ceil(2);
        for (row_idx, pair) in visible.chunks(2).enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                self.render_device_tile(ui, pal, cfg, pair[0], col_w);
                if let Some(second) = pair.get(1) {
                    self.render_device_tile(ui, pal, cfg, second, col_w);
                }
            });
            if row_idx + 1 < row_count {
                ui.add_space(gap);
            }
        }
    }

    fn render_device_tile(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        cfg: &AppConfig,
        dev: &DeviceBattery,
        width: f32,
    ) {
        let lang = cfg.language;
        let accent = level_color(dev.percent, dev.charging, pal.is_light);
        let target = dev.percent.unwrap_or(0) as f32;
        let dt = ui.ctx().input(|i| i.stable_dt).clamp(0.001, 0.05);
        let cur = self
            .animated_pct
            .entry(dev.id.clone())
            .or_insert(target * 0.65);
        let diff = target - *cur;
        if diff.abs() > 0.2 {
            let factor = 1.0 - (-10.0_f32 * dt).exp();
            *cur += diff * factor;
            ui.ctx().request_repaint();
        } else {
            *cur = target;
        }
        let frac = (*cur / 100.0).clamp(0.0, 1.0);

        let mut ring_accent = if dev.sleeping {
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 120)
        } else {
            accent
        };

        if dev.charging == ChargingState::Charging && !dev.sleeping {
            let pulse = 0.5 + 0.5 * (ui.ctx().input(|i| i.time) as f32 * 2.8).sin();
            let lift = pulse * 0.22;
            let brighten = |ch: u8| -> u8 {
                (ch as f32 + (255.0 - ch as f32) * lift)
                    .round()
                    .clamp(0.0, 255.0) as u8
            };
            ring_accent = Color32::from_rgb(
                brighten(accent.r()),
                brighten(accent.g()),
                brighten(accent.b()),
            );
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(33));
        }

        let card_fill = if dev.sleeping {
            Color32::from_rgba_unmultiplied(pal.card.r(), pal.card.g(), pal.card.b(), 180)
        } else {
            pal.card
        };
        let card_border = if dev.sleeping {
            Color32::from_rgba_unmultiplied(pal.border.r(), pal.border.g(), pal.border.b(), 120)
        } else {
            pal.border
        };
        let icon_color = if dev.sleeping { pal.muted } else { pal.text };
        let pct_color = if dev.sleeping {
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 150)
        } else {
            accent
        };

        let resp = Frame::NONE
            .fill(card_fill)
            .stroke(Stroke::new(1.0_f32, card_border))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(10, 9))
            .show(ui, |ui| {
                ui.set_width((width - 20.0).max(96.0));
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.vertical_centered(|ui| {
                    let ring_size = 74.0_f32;
                    let (ring_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(ring_size), Sense::hover());
                    let c = ring_rect.center();
                    let radius = 30.0_f32;
                    let stroke_w = 5.8_f32;
                    let p = ui.painter_at(ring_rect);

                    let track_col = if dev.percent.is_some() && !dev.sleeping {
                        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 48)
                    } else {
                        pal.bar_track
                    };
                    p.circle_stroke(c, radius, Stroke::new(stroke_w, track_col));
                    if dev.percent.is_some() && frac > 0.005 {
                        let segs = ((frac * 44.0).ceil() as usize).max(4);
                        let start_a = -std::f32::consts::FRAC_PI_2;
                        let sweep = std::f32::consts::TAU * frac;
                        let pts: Vec<Pos2> = (0..=segs)
                            .map(|i| {
                                let a = start_a + sweep * (i as f32 / segs as f32);
                                Pos2::new(c.x + radius * a.cos(), c.y + radius * a.sin())
                            })
                            .collect();
                        if let Some(&first) = pts.first() {
                            p.circle_filled(first, stroke_w * 0.5, ring_accent);
                        }
                        if let Some(&last) = pts.last() {
                            p.circle_filled(last, stroke_w * 0.5, ring_accent);
                        }
                        p.add(egui::Shape::line(pts, Stroke::new(stroke_w, ring_accent)));
                    }

                    let icon_rect = Rect::from_center_size(c, Vec2::splat(30.0));
                    draw_category_icon_scaled(
                        &p,
                        icon_rect,
                        dev.category,
                        icon_color,
                        pal.card,
                        1.15_f32,
                    );

                    ui.add_space(2.0);
                    let pct_str = match dev.percent {
                        Some(v) if dev.charging == ChargingState::Charging => format!("{v}% ⚡"),
                        Some(v) => format!("{v}%"),
                        None => "--%".to_string(),
                    };
                    ui.label(RichText::new(pct_str).size(18.5).strong().color(pct_color));

                    self.render_device_name_field(ui, pal, lang, dev, 12.5, true);

                    let sub = if dev.sleeping {
                        let now_epoch = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_secs())
                            .unwrap_or(0);
                        let elapsed_secs = now_epoch.saturating_sub(dev.updated_at_epoch);
                        i18n::sleeping_ago(lang, elapsed_secs)
                    } else if !dev.sub_batteries.is_empty() {
                        dev.sub_batteries
                            .iter()
                            .take(2)
                            .map(|s| format!("{} {}%", s.label, s.percent))
                            .collect::<Vec<_>>()
                            .join(" · ")
                    } else {
                        i18n::connection_label(dev.connection, lang).to_string()
                    };
                    ui.label(RichText::new(sub).size(10.5).color(pal.muted));
                });
            })
            .response;

        self.attach_device_context_menu(&resp, cfg, dev);
    }

    fn clamp_overlay_pos(ctx: &egui::Context, pos: Pos2, width: f32, height: f32) -> Pos2 {
        let mon = ctx
            .input(|i| i.viewport().monitor_size)
            .unwrap_or(Vec2::new(1920.0, 1080.0));
        let margin = 8.0_f32;
        let max_x = (mon.x - width - margin).max(margin);
        let max_y = (mon.y - height - margin).max(margin);
        Pos2::new(pos.x.clamp(margin, max_x), pos.y.clamp(margin, max_y))
    }

    fn compute_preset_pos(
        ctx: &egui::Context,
        preset: OverlayPosition,
        width: f32,
        height: f32,
        custom: Option<[f32; 2]>,
    ) -> Option<Pos2> {
        if preset == OverlayPosition::Custom {
            return custom
                .map(|[x, y]| Self::clamp_overlay_pos(ctx, Pos2::new(x, y), width, height));
        }
        let mon = ctx
            .input(|i| i.viewport().monitor_size)
            .unwrap_or(Vec2::new(1920.0, 1080.0));
        let margin_x = 16.0_f32;
        let margin_top = 14.0_f32;
        let margin_bottom = 58.0_f32;
        let x = match preset {
            OverlayPosition::TopLeft | OverlayPosition::BottomLeft => margin_x,
            OverlayPosition::TopCenter | OverlayPosition::BottomCenter => {
                ((mon.x - width) * 0.5).max(margin_x)
            }
            OverlayPosition::TopRight | OverlayPosition::BottomRight => {
                (mon.x - width - margin_x).max(margin_x)
            }
            OverlayPosition::Custom => margin_x,
        };
        let y = match preset {
            OverlayPosition::TopLeft | OverlayPosition::TopCenter | OverlayPosition::TopRight => {
                margin_top
            }
            OverlayPosition::BottomLeft
            | OverlayPosition::BottomCenter
            | OverlayPosition::BottomRight => (mon.y - height - margin_bottom).max(margin_top),
            OverlayPosition::Custom => margin_top,
        };
        Some(Pos2::new(x, y))
    }

    fn enter_mini_mode(&mut self, ctx: &egui::Context, cfg: &AppConfig, repositioning: bool) {
        self.saved_hud_pos = ctx.input(|i| i.viewport().outer_rect.map(|r| r.min));
        self.mini_mode = true;
        self.mini_repositioning = repositioning;
        self.pending_passthrough_frames = if repositioning { 0 } else { 3 };
        self.last_applied_preset = None;
        self.show_settings = false;
        self.show_close_modal = false;
        ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(false));
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(Vec2::new(120.0, 36.0)));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(
            self.last_mini_width,
            crate::MINI_HEIGHT,
        )));
        if let Some(pos) = Self::compute_preset_pos(
            ctx,
            cfg.mini_position,
            self.last_mini_width,
            crate::MINI_HEIGHT,
            cfg.mini_pos.or(self.last_saved_mini_pos),
        ) {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
            self.last_applied_preset = Some(cfg.mini_position);
        }
        if repositioning {
            apply_win32_window_mode(true, false, true, 235);
        } else {
            apply_win32_window_mode(true, false, false, 172);
        }
        ctx.request_repaint();
        self.client.update_config(|c| c.mini_mode = true);
    }

    fn lock_mini_position(&mut self, ctx: &egui::Context) {
        if let Some(pos) = ctx.input(|i| i.viewport().outer_rect.map(|r| r.min)) {
            let clamped =
                Self::clamp_overlay_pos(ctx, pos, self.last_mini_width, crate::MINI_HEIGHT);
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(clamped));
            let saved = [clamped.x, clamped.y];
            self.last_saved_mini_pos = Some(saved);
            self.client.update_config(|c| {
                c.mini_position = OverlayPosition::Custom;
                c.mini_pos = Some(saved);
            });
        }
        self.mini_repositioning = false;
        self.pending_passthrough_frames = 2;
        self.last_applied_preset = Some(OverlayPosition::Custom);
        ctx.request_repaint();
    }

    fn exit_mini_mode(&mut self, ctx: &egui::Context) {
        if self.mini_repositioning {
            if let Some(pos) = ctx.input(|i| i.viewport().outer_rect.map(|r| r.min)) {
                let clamped =
                    Self::clamp_overlay_pos(ctx, pos, self.last_mini_width, crate::MINI_HEIGHT);
                let saved = [clamped.x, clamped.y];
                self.last_saved_mini_pos = Some(saved);
                self.client.update_config(|c| {
                    c.mini_mode = false;
                    c.mini_pos = Some(saved);
                });
            } else {
                self.client.update_config(|c| c.mini_mode = false);
            }
        } else {
            self.client.update_config(|c| c.mini_mode = false);
        }
        self.mini_mode = false;
        self.mini_repositioning = false;
        self.pending_passthrough_frames = 0;
        ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(false));
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
        let mon = ctx
            .input(|i| i.viewport().monitor_size)
            .unwrap_or(Vec2::new(1920.0, 1080.0));
        let safe_pos = match self.saved_hud_pos {
            Some(pos) => Pos2::new(
                pos.x.clamp(20.0, (mon.x - crate::HUD_WIDTH - 20.0).max(20.0)),
                pos.y.clamp(20.0, (mon.y - crate::HUD_HEIGHT - 60.0).max(20.0)),
            ),
            None => Pos2::new(
                ((mon.x - crate::HUD_WIDTH) * 0.5).max(20.0),
                ((mon.y - crate::HUD_HEIGHT) * 0.5).max(20.0),
            ),
        };
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(safe_pos));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(
            crate::HUD_WIDTH,
            crate::HUD_HEIGHT,
        )));
        apply_win32_window_mode(false, false, true, 255);
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }

    fn render_mini_bar(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
        style: LayoutStyle,
        cfg: &AppConfig,
        devices: &[DeviceBattery],
    ) {
        let lang = cfg.language;
        let visible: Vec<&DeviceBattery> = devices
            .iter()
            .filter(|d| !d.hidden && !d.sleeping)
            .collect();
        let shown = visible.len().min(5);
        let extra = visible.len().saturating_sub(5);

        let lock_btn_w = if self.mini_repositioning { 28.0 } else { 0.0 };
        let target_w = if shown == 0 {
            crate::MINI_MIN_WIDTH + lock_btn_w
        } else {
            let extra_w = if extra > 0 { 22.0 } else { 0.0 };
            let seps_w = shown.saturating_sub(1) as f32 * 13.0;
            (26.0 + shown as f32 * 54.0 + seps_w + extra_w + lock_btn_w)
                .clamp(crate::MINI_MIN_WIDTH, crate::MINI_MAX_WIDTH)
        };

        let actual_size = ctx.screen_rect().size();
        let size_mismatch = (actual_size.y - crate::MINI_HEIGHT).abs() > 2.0
            || (actual_size.x - target_w).abs() > 2.0;
        let size_changed = (target_w - self.last_mini_width).abs() > 1.0 || size_mismatch;
        if size_changed {
            self.last_mini_width = target_w;
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(Vec2::new(120.0, 36.0)));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(
                target_w,
                crate::MINI_HEIGHT,
            )));
            ctx.request_repaint();
        }

        // Apply Win32 HWND_TOPMOST + MousePassthrough AFTER Windows has finished resizing the window.
        if self.pending_passthrough_frames > 0 {
            self.pending_passthrough_frames -= 1;
            if self.pending_passthrough_frames == 0 && !self.mini_repositioning {
                ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(true));
                apply_win32_window_mode(true, true, false, 172);
                self.last_topmost_refresh = ctx.input(|i| i.time);
            } else {
                ctx.request_repaint();
            }
        } else if !self.mini_repositioning {
            let now = ctx.input(|i| i.time);
            if now - self.last_topmost_refresh >= 1.0 {
                apply_win32_window_mode(true, true, false, 172);
                self.last_topmost_refresh = now;
            }
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }

        // If user released the mouse while repositioning with the overlay partly off-screen,
        // snap it cleanly back inside the monitor bounds.
        if self.mini_repositioning && !ctx.input(|i| i.pointer.any_down()) {
            if let Some(pos) = ctx.input(|i| i.viewport().outer_rect.map(|r| r.min)) {
                let clamped = Self::clamp_overlay_pos(ctx, pos, target_w, crate::MINI_HEIGHT);
                if (clamped.x - pos.x).abs() > 0.5 || (clamped.y - pos.y).abs() > 0.5 {
                    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(clamped));
                }
            }
        }

        // Keep preset-anchored overlay snapped cleanly to its corner/edge when size or preset changes.
        if !self.mini_repositioning
            && (size_changed || self.last_applied_preset != Some(cfg.mini_position))
        {
            if let Some(pos) = Self::compute_preset_pos(
                ctx,
                cfg.mini_position,
                target_w,
                crate::MINI_HEIGHT,
                cfg.mini_pos.or(self.last_saved_mini_pos),
            ) {
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
                self.last_applied_preset = Some(cfg.mini_position);
            }
        }

        let border_stroke = if self.mini_repositioning {
            Stroke::new(1.5_f32, pal.primary)
        } else {
            Stroke::new(1.0_f32, pal.border)
        };

        let frame = Frame::NONE
            .fill(pal.shell)
            .stroke(border_stroke)
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(10, 6));

        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            if self.mini_repositioning {
                let drag_resp = ui.interact(
                    ui.max_rect(),
                    egui::Id::new("mini_bar_drag"),
                    Sense::drag(),
                );
                if drag_resp.drag_started() {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
            }

            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                if visible.is_empty() {
                    ui.label(
                        RichText::new(i18n::mini_empty(lang))
                            .size(11.5)
                            .color(pal.muted),
                    );
                } else {
                    for (idx, dev) in visible.iter().take(5).enumerate() {
                        if idx > 0 {
                            let (sep_rect, _) =
                                ui.allocate_exact_size(Vec2::new(1.0, 14.0), Sense::hover());
                            ui.painter().rect_filled(
                                sep_rect,
                                CornerRadius::ZERO,
                                Color32::from_rgba_unmultiplied(
                                    pal.border.r(),
                                    pal.border.g(),
                                    pal.border.b(),
                                    180,
                                ),
                            );
                        }

                        let accent = level_color(dev.percent, dev.charging, pal.is_light);
                        let icon_col = if dev.percent.is_some() {
                            pal.text
                        } else {
                            pal.muted
                        };

                        ui.horizontal_centered(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let (icon_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                            draw_category_icon_scaled(
                                ui.painter(),
                                icon_rect,
                                dev.category,
                                icon_col,
                                pal.shell,
                                0.72_f32,
                            );

                            let pct_text = match dev.percent {
                                Some(v) if dev.charging == ChargingState::Charging => {
                                    format!("{v}%⚡")
                                }
                                Some(v) => format!("{v}%"),
                                None => "--%".to_string(),
                            };
                            ui.label(
                                RichText::new(pct_text)
                                    .size(12.5)
                                    .strong()
                                    .color(accent),
                            );
                        });
                    }
                    if extra > 0 {
                        ui.label(
                            RichText::new(format!("+{extra}"))
                                .size(10.5)
                                .color(pal.muted),
                        );
                    }
                }

                if self.mini_repositioning {
                    let lock_style = LayoutStyle {
                        icon_btn_size: 22.0,
                        btn_height: 22.0,
                        ..style
                    };
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if header_icon_button(
                            ui,
                            pal,
                            lock_style,
                            HeaderIcon::Check,
                            true,
                            i18n::overlay_lock_tooltip(lang),
                        )
                        .clicked()
                        {
                            self.lock_mini_position(ctx);
                        }
                    });
                }
            });
        });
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
                .color(if dev.sleeping { pal.muted } else { pal.text });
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
        ui.vertical_centered(|ui| {
            let mut count_rt = RichText::new(i18n::footer_devices_count(lang, count, cfg.dev_mode))
                .size(10.5)
                .color(pal.muted);
            if style.use_mono_labels {
                count_rt = count_rt.monospace();
            }
            ui.label(count_rt);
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
