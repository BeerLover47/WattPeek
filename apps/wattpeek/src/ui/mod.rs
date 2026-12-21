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
    self, Align, CursorIcon, FontData, FontDefinitions, FontFamily, Frame, Layout, Margin, Pos2,
    Rect, ResizeDirection, RichText, Stroke, Vec2, ViewportCommand,
};
use overlay::apply_win32_window_mode;
use std::sync::Arc;
use theme::{LayoutStyle, ThemePalette};
use widgets::{action_pill_button, ButtonColors, SmoothScrollState};

pub(super) struct RenameModalState {
    pub device_id: String,
    pub draft: String,
    pub focus_requested: bool,
}

pub struct WattPeekApp {
    client: Arc<HudClient>,
    show_settings: bool,
    recording_hotkey: bool,
    show_diagnostics: bool,
    diag_copied_until: Option<f64>,
    show_close_modal: bool,
    pub(super) rename_modal: Option<RenameModalState>,
    applied_theme: Option<UiTheme>,
    logo_texture: Option<egui::TextureHandle>,
    logo_is_light: bool,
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
    pub(super) history_window_7d: bool,
    /// Window edge/corner currently under the pointer (frameless resize hit zone).
    resize_hover: Option<ResizeDirection>,
    /// State of a user-initiated frameless resize, used to persist the final size.
    resize_track: Option<ResizeTrack>,
    /// Re-apply HUD size/limits once a new zoom factor has taken effect.
    pending_hud_resize: bool,
    /// Ensures native Win11 rounded corners + DWM border are applied on initial HUD launch.
    initial_win32_applied: bool,
    /// Native Win32 HWND captured from `eframe::CreationContext` (0 on non-Windows).
    hud_hwnd: isize,
}

#[derive(Clone, Copy)]
struct ResizeTrack {
    last_size: Vec2,
    stable_since: f64,
    started_at: f64,
}

/// Side hit-zone thickness and corner hit-zone size for frameless window resizing.
const RESIZE_EDGE: f32 = 6.0;
const RESIZE_CORNER: f32 = 10.0;

fn resize_direction_at(rect: Rect, pos: Pos2) -> Option<ResizeDirection> {
    if !rect.contains(pos) {
        return None;
    }
    let left = pos.x - rect.left();
    let right = rect.right() - pos.x;
    let top = pos.y - rect.top();
    let bottom = rect.bottom() - pos.y;
    let near_l = left <= RESIZE_CORNER;
    let near_r = right <= RESIZE_CORNER;
    let near_t = top <= RESIZE_CORNER;
    let near_b = bottom <= RESIZE_CORNER;
    match () {
        _ if near_t && near_l => Some(ResizeDirection::NorthWest),
        _ if near_t && near_r => Some(ResizeDirection::NorthEast),
        _ if near_b && near_l => Some(ResizeDirection::SouthWest),
        _ if near_b && near_r => Some(ResizeDirection::SouthEast),
        _ if left <= RESIZE_EDGE => Some(ResizeDirection::West),
        _ if right <= RESIZE_EDGE => Some(ResizeDirection::East),
        _ if top <= RESIZE_EDGE => Some(ResizeDirection::North),
        _ if bottom <= RESIZE_EDGE => Some(ResizeDirection::South),
        _ => None,
    }
}

fn resize_cursor(dir: ResizeDirection) -> CursorIcon {
    match dir {
        ResizeDirection::East | ResizeDirection::West => CursorIcon::ResizeHorizontal,
        ResizeDirection::North | ResizeDirection::South => CursorIcon::ResizeVertical,
        ResizeDirection::NorthWest | ResizeDirection::SouthEast => CursorIcon::ResizeNwSe,
        ResizeDirection::NorthEast | ResizeDirection::SouthWest => CursorIcon::ResizeNeSw,
    }
}

impl WattPeekApp {
    pub fn new(cc: &eframe::CreationContext<'_>, client: Arc<HudClient>) -> Self {
        install_cyrillic_font(&cc.egui_ctx);
        let initial_cfg = client.snapshot().config;
        let initial_resolved = crate::system_theme::resolve_theme(initial_cfg.theme);
        configure_visuals(&cc.egui_ctx, initial_resolved);
        // UI scale is driven by settings (cfg.ui_scale); avoid Ctrl+/- fighting with it.
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        cc.egui_ctx.set_zoom_factor(initial_cfg.clamped_ui_scale());
        client.bind_egui_ctx(cc.egui_ctx.clone());

        let initial_logo_light = ThemePalette::from_theme(initial_resolved).is_light;
        let logo_texture = Some(load_logo_texture(&cc.egui_ctx, initial_logo_light));

        Self {
            client,
            show_settings: false,
            recording_hotkey: false,
            show_diagnostics: false,
            diag_copied_until: None,
            show_close_modal: false,
            rename_modal: None,
            applied_theme: Some(initial_resolved),
            logo_texture,
            logo_is_light: initial_logo_light,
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
            history_window_7d: false,
            resize_hover: None,
            resize_track: None,
            pending_hud_resize: false,
            initial_win32_applied: false,
            hud_hwnd: overlay::extract_win32_hwnd(cc),
        }
    }

    /// Keeps egui's zoom factor in sync with `cfg.ui_scale`; once a new zoom has taken
    /// effect, re-applies the HUD window size so the whole layout scales uniformly.
    fn sync_ui_scale(&mut self, ctx: &egui::Context, cfg: &battmon_core::AppConfig) {
        let target = cfg.clamped_ui_scale();
        if (ctx.zoom_factor() - target).abs() > 0.001 {
            ctx.set_zoom_factor(target);
            self.pending_hud_resize = true;
        } else if self.pending_hud_resize {
            self.pending_hud_resize = false;
            if !self.mini_mode {
                Self::apply_hud_window_size(ctx, cfg.clamped_hud_size());
            }
        }
    }

    /// Frameless edge/corner resize: hit-tests the pointer against the window border and
    /// hands the drag over to the OS via `BeginResize`. Only active in the full HUD.
    fn handle_frameless_resize(&mut self, ctx: &egui::Context) {
        self.resize_hover = None;
        if self.mini_mode || self.show_close_modal || self.rename_modal.is_some() {
            return;
        }
        let screen = ctx.screen_rect();
        let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        if ctx.is_using_pointer() && !ctx.input(|i| i.pointer.primary_pressed()) {
            return;
        }
        let Some(dir) = resize_direction_at(screen, pos) else {
            return;
        };
        self.resize_hover = Some(dir);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
            let now = ctx.input(|i| i.time);
            self.resize_track = Some(ResizeTrack {
                last_size: screen.size(),
                stable_since: now,
                started_at: now,
            });
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    /// Persists the HUD size after a user-initiated resize has settled.
    /// The OS modal resize loop may swallow the mouse-up, so "settled" means the size
    /// has been stable for a moment rather than relying solely on the pointer state.
    fn track_resize_completion(&mut self, ctx: &egui::Context, cfg: &battmon_core::AppConfig) {
        let Some(mut track) = self.resize_track else {
            return;
        };
        if self.mini_mode {
            self.resize_track = None;
            return;
        }
        let now = ctx.input(|i| i.time);
        let size = ctx.screen_rect().size();
        if (size - track.last_size).length() > 0.5 {
            track.last_size = size;
            track.stable_since = now;
        }
        let stable_for = now - track.stable_since;
        let pointer_down = ctx.input(|i| i.pointer.primary_down());
        if stable_for >= 0.35 && now - track.started_at >= 0.35 {
            if let Some([w, h]) = battmon_core::config::clamp_hud_size([size.x, size.y]) {
                let differs = match cfg.clamped_hud_size() {
                    Some([sw, sh]) => (sw - w).abs() > 2.0 || (sh - h).abs() > 2.0,
                    None => {
                        (crate::HUD_WIDTH - w).abs() > 2.0 || (crate::HUD_HEIGHT - h).abs() > 2.0
                    }
                };
                if differs {
                    let saved = [w.round(), h.round()];
                    self.client.update_config(|c| c.hud_size = Some(saved));
                }
            }
            // Keep tracking for a while: the user may pause mid-resize, and the pointer
            // state is unreliable around the OS modal resize loop.
            if (stable_for >= 2.0 && !pointer_down) || stable_for >= 5.0 {
                self.resize_track = None;
                return;
            }
        }
        self.resize_track = Some(track);
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
}

fn load_logo_texture(ctx: &egui::Context, light_surface: bool) -> egui::TextureHandle {
    let (rgba, w, h) = crate::tray::render_app_logo_rgba(light_surface);
    let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
    ctx.load_texture("wattpeek_logo", img, egui::TextureOptions::LINEAR)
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
                apply_win32_window_mode(self.hud_hwnd, false, false, true, 255);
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
            if self.recording_hotkey {
                self.recording_hotkey = false;
            } else if self.rename_modal.is_some() {
                self.rename_modal = None;
            } else if self.show_close_modal {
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

        if !self.show_settings {
            self.recording_hotkey = false;
        }

        if self.mini_mode
            && self.mini_repositioning
            && ctx.input(|i| i.key_pressed(egui::Key::Enter))
        {
            self.lock_mini_position(ctx);
        }

        let snap = self.client.snapshot();
        if snap.taskbar_repositioning && (!self.show_settings || self.mini_mode) {
            self.client
                .send(crate::ipc::ClientMsg::SetTaskbarReposition(false));
        }
        let cfg = &snap.config;
        let autostart_enabled = snap.autostart_enabled;
        let resolved_theme = crate::system_theme::resolve_theme(cfg.theme);
        let pal = ThemePalette::from_theme(resolved_theme);
        let style = LayoutStyle::tiles();

        if self.applied_theme != Some(resolved_theme) {
            configure_visuals(ctx, resolved_theme);
            if self.logo_is_light != pal.is_light {
                self.logo_texture = Some(load_logo_texture(ctx, pal.is_light));
                self.logo_is_light = pal.is_light;
            }
            self.applied_theme = Some(resolved_theme);
        }

        self.sync_ui_scale(ctx, cfg);

        if self.mini_mode {
            self.resize_hover = None;
            self.resize_track = None;
            self.render_mini_bar(ctx, &pal, style, cfg, &snap.devices);
            return;
        }

        if !self.initial_win32_applied {
            self.initial_win32_applied = true;
            apply_win32_window_mode(self.hud_hwnd, false, false, true, 255);
        }

        self.handle_frameless_resize(ctx);
        self.track_resize_completion(ctx, cfg);

        let shell_margin = if style.compact_spacing {
            Margin::symmetric(14, 12)
        } else {
            Margin::symmetric(16, 14)
        };
        let shell_frame = Frame::NONE.fill(pal.shell).inner_margin(shell_margin);

        egui::CentralPanel::default()
            .frame(shell_frame)
            .show(ctx, |ui| {
                let border_rect = ctx.screen_rect().shrink(0.5);
                ui.painter().rect_stroke(
                    border_rect,
                    egui::CornerRadius::ZERO,
                    Stroke::new(1.0_f32, pal.border),
                    egui::StrokeKind::Inside,
                );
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
                            self.recording_hotkey = false;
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
                            snap.taskbar_repositioning,
                            &snap.diagnostics,
                            snap.update.as_ref(),
                            &snap.update_status,
                        );
                    });
                    self.settings_scroll = settings_scroll;
                } else {
                    self.render_device_list(ui, &pal, style, cfg, &snap.devices, &snap.histories);
                }

                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    self.render_footer(
                        ui,
                        &pal,
                        style,
                        cfg,
                        &snap.devices,
                        snap.update.as_ref(),
                        &snap.update_status,
                    );
                });
            });

        if self.show_close_modal {
            self.render_close_modal(ctx, &pal, style, cfg.language);
        }
        if self.rename_modal.is_some() {
            self.render_rename_modal(ctx, &pal, style, cfg);
        }

        // Resize cursor wins over any widget hover cursor set during this frame.
        if let Some(dir) = self.resize_hover {
            ctx.set_cursor_icon(resize_cursor(dir));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{resize_direction_at, ResizeDirection};
    use eframe::egui::{Pos2, Rect};

    #[test]
    fn resize_hit_zones() {
        let r = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(368.0, 590.0));
        assert_eq!(resize_direction_at(r, Pos2::new(184.0, 300.0)), None);
        assert_eq!(
            resize_direction_at(r, Pos2::new(2.0, 300.0)),
            Some(ResizeDirection::West)
        );
        assert_eq!(
            resize_direction_at(r, Pos2::new(366.0, 300.0)),
            Some(ResizeDirection::East)
        );
        assert_eq!(
            resize_direction_at(r, Pos2::new(184.0, 3.0)),
            Some(ResizeDirection::North)
        );
        assert_eq!(
            resize_direction_at(r, Pos2::new(184.0, 587.0)),
            Some(ResizeDirection::South)
        );
        assert_eq!(
            resize_direction_at(r, Pos2::new(8.0, 8.0)),
            Some(ResizeDirection::NorthWest)
        );
        assert_eq!(
            resize_direction_at(r, Pos2::new(360.0, 585.0)),
            Some(ResizeDirection::SouthEast)
        );
        assert_eq!(
            resize_direction_at(r, Pos2::new(3.0, 588.0)),
            Some(ResizeDirection::SouthWest)
        );
        assert_eq!(
            resize_direction_at(r, Pos2::new(365.0, 2.0)),
            Some(ResizeDirection::NorthEast)
        );
        // 8px from the side (outside the 6px edge zone, away from corners) is not a hit.
        assert_eq!(resize_direction_at(r, Pos2::new(8.0, 300.0)), None);
    }
}
