mod hud;
mod icons;
mod overlay;
mod settings;
mod theme;
mod widgets;

use crate::i18n;
use crate::ipc::HudClient;
use battmon_core::{OverlayPosition, UiTheme};
use eframe::egui::{
    self, Align, FontData, FontDefinitions, FontFamily, Frame, Layout, Margin, Pos2, RichText,
    Stroke, ViewportCommand,
};
use overlay::apply_win32_window_mode;
use std::sync::Arc;
use theme::{LayoutStyle, ThemePalette};
use widgets::{action_pill_button, ButtonColors, SmoothScrollState};

pub struct WattPeekApp {
    client: Arc<HudClient>,
    show_settings: bool,
    show_diagnostics: bool,
    diag_copied_until: Option<f64>,
    show_close_modal: bool,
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
    pub(super) expanded_device: Option<String>,
}

impl WattPeekApp {
    pub fn new(cc: &eframe::CreationContext<'_>, client: Arc<HudClient>) -> Self {
        install_cyrillic_font(&cc.egui_ctx);
        let initial_cfg = client.snapshot().config;
        let initial_theme = initial_cfg.theme;
        configure_visuals(&cc.egui_ctx, initial_theme);
        client.bind_egui_ctx(cc.egui_ctx.clone());

        let logo_texture =
            eframe::icon_data::from_png_bytes(include_bytes!("../../assets/icon_64.png"))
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
            expanded_device: None,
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
            "../../assets/LiberationSans-Regular.ttf"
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

        if ctx.input(|i| i.viewport().close_requested())
            && !self.show_close_modal
            && !self.client.is_closing()
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.show_close_modal = true;
        }

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.show_close_modal {
                self.show_close_modal = false;
            } else if !ctx.wants_keyboard_input() {
                if self.mini_mode {
                    self.exit_mini_mode(ctx);
                } else if self.show_settings {
                    self.show_settings = false;
                } else {
                    self.client.send(crate::ipc::ClientMsg::HideToTray);
                }
            }
        }

        if self.mini_mode
            && self.mini_repositioning
            && ctx.input(|i| i.key_pressed(egui::Key::Enter))
        {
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
                    self.render_device_list(ui, &pal, style, cfg, &snap.devices, &snap.histories);
                }

                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    self.render_footer(ui, &pal, style, cfg, &snap.devices, snap.update.as_ref());
                });
            });

        if self.show_close_modal {
            self.render_close_modal(ctx, &pal, style, cfg.language);
        }
    }
}
