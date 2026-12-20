mod devices;

use crate::i18n;
use crate::ipc::{ClientMsg, UpdateInfo, UpdateStatus};
use crate::ui::icons::HeaderIcon;
use crate::ui::theme::{LayoutStyle, ThemePalette};
#[cfg(target_os = "windows")]
use crate::ui::widgets::header_chevron_button;
use crate::ui::widgets::{action_pill_button, header_icon_button, ButtonColors};
use crate::ui::WattPeekApp;
use crate::url_open::open_https_url;
#[cfg(target_os = "windows")]
use battmon_core::OverlayPosition;
use battmon_core::{AppConfig, DeviceBattery, UiLanguage};
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Frame, Layout, Margin, Pos2, Rect, RichText,
    Sense, Stroke, Vec2, ViewportCommand,
};

impl WattPeekApp {
    pub(in crate::ui) fn render_header(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        style: LayoutStyle,
        cfg: &AppConfig,
    ) {
        // Whole header band (incl. the shell margin above/beside it) is a background drag zone.
        // It is registered BEFORE the header controls so the buttons stay on top; a drag that
        // starts on any interactive control is ignored below.
        let row_h = style.icon_btn_size.max(style.btn_height);
        let screen = ui.ctx().screen_rect();
        let band = Rect::from_min_max(
            screen.min,
            Pos2::new(screen.max.x, ui.max_rect().top() + row_h + 2.0),
        );
        let prev_clip = ui.clip_rect();
        ui.set_clip_rect(prev_clip.union(band));
        let band_resp = ui.interact(band, ui.id().with("header_drag_band"), Sense::drag());
        ui.set_clip_rect(prev_clip);

        let mut control_rects: Vec<Rect> = Vec::with_capacity(7);

        ui.horizontal(|ui| {
            if let Some(tex) = &self.logo_texture {
                let logo_sz = if style.compact_spacing { 18.0 } else { 22.0 };
                ui.add(
                    egui::Image::new((tex.id(), Vec2::splat(logo_sz)))
                        .corner_radius(CornerRadius::same(style.control_radius.min(6))),
                );
                ui.add_space(2.0);
            }
            let mut title_rt = RichText::new("WattPeek")
                .size(if style.compact_spacing { 15.0 } else { 17.0 })
                .strong()
                .color(pal.text);
            if style.use_mono_labels {
                title_rt = title_rt.monospace();
            }
            ui.add(egui::Label::new(title_rt).selectable(false));

            let lang = cfg.language;

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let close_btn = header_icon_button(
                    ui,
                    pal,
                    style,
                    HeaderIcon::Close,
                    false,
                    i18n::tooltip_close(lang),
                );
                control_rects.push(close_btn.rect);
                if close_btn.clicked() {
                    self.show_close_modal = true;
                }
                let settings_btn = header_icon_button(
                    ui,
                    pal,
                    style,
                    HeaderIcon::Settings,
                    self.show_settings,
                    i18n::tooltip_settings(lang),
                );
                control_rects.push(settings_btn.rect);
                if settings_btn.clicked() {
                    self.show_settings = !self.show_settings;
                    if self.show_settings {
                        self.settings_scroll.reset();
                    }
                }
                #[cfg(target_os = "windows")]
                {
                    let group_rect = self.render_mini_bar_button(ui, pal, style, cfg);
                    control_rects.push(group_rect);
                }
                let refresh_btn = header_icon_button(
                    ui,
                    pal,
                    style,
                    HeaderIcon::Refresh,
                    false,
                    i18n::tooltip_refresh(lang),
                );
                control_rects.push(refresh_btn.rect);
                if refresh_btn.clicked() {
                    self.client.send(ClientMsg::RefreshNow);
                }
            });
        });

        let over_control = |pos: Option<Pos2>| {
            pos.is_some_and(|p| control_rects.iter().any(|r| r.expand(1.0).contains(p)))
        };
        let resizing_edge = self.resize_hover.is_some();
        if band_resp.contains_pointer()
            && !resizing_edge
            && !over_control(ui.ctx().pointer_hover_pos())
            && !ui.ctx().is_using_pointer()
        {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        if band_resp.drag_started()
            && !resizing_edge
            && !over_control(ui.ctx().input(|i| i.pointer.press_origin()))
        {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
    }

    /// Segmented Mini-Bar header button (Windows only): main icon part enters the overlay
    /// (right-click opens the anchor popup), the small chevron part opens the anchor popup.
    /// Must be called inside a right-to-left layout. Returns the combined rect of both parts.
    #[cfg(target_os = "windows")]
    fn render_mini_bar_button(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        style: LayoutStyle,
        cfg: &AppConfig,
    ) -> Rect {
        let lang = cfg.language;
        let popup_id = egui::Id::new("mini_bar_anchor_popup");
        let popup_open = ui.memory(|m| m.is_popup_open(popup_id));

        let (chevron, main) = ui
            .scope(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                // Right-to-left: the chevron is added first so it sits to the right of the icon.
                let chevron = header_chevron_button(
                    ui,
                    pal,
                    style,
                    popup_open,
                    i18n::tooltip_mini_bar_position(lang),
                );
                let main = header_icon_button(
                    ui,
                    pal,
                    style,
                    HeaderIcon::MiniBar(cfg.mini_position),
                    false,
                    i18n::tooltip_mini_bar(lang),
                );
                (chevron, main)
            })
            .inner;

        if main.clicked() {
            ui.memory_mut(|m| m.close_popup());
            self.enter_mini_mode(ui.ctx(), cfg, false);
            return main.rect.union(chevron.rect);
        }
        if chevron.clicked() || main.secondary_clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup_id));
        }

        let anchor = main.union(chevron.clone());
        let group_rect = anchor.rect;
        let mut picked: Option<OverlayPosition> = None;
        egui::popup::popup_below_widget(
            ui,
            popup_id,
            &anchor,
            egui::PopupCloseBehavior::CloseOnClickOutside,
            |ui| {
                ui.set_min_width(132.0);
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                ui.label(
                    RichText::new(i18n::mini_bar_anchor_title(lang))
                        .size(11.0)
                        .color(pal.muted),
                );
                let cell_w = 40.0_f32;
                for row in [
                    OverlayPosition::PRESETS_TOP,
                    OverlayPosition::PRESETS_BOTTOM,
                ] {
                    ui.horizontal(|ui| {
                        for preset in row {
                            let colors = if cfg.mini_position == preset {
                                ButtonColors::primary(pal)
                            } else {
                                ButtonColors::neutral(pal)
                            };
                            if action_pill_button(ui, style, preset.arrow(), colors, Some(cell_w))
                                .on_hover_text(preset.label(lang))
                                .clicked()
                            {
                                picked = Some(preset);
                            }
                        }
                    });
                }
                let custom = OverlayPosition::Custom;
                let colors = if cfg.mini_position == custom {
                    ButtonColors::primary(pal)
                } else {
                    ButtonColors::neutral(pal)
                };
                let custom_label = format!("{} {}", custom.arrow(), custom.label(lang));
                let w = cell_w * 3.0 + 8.0;
                if action_pill_button(ui, style, &custom_label, colors, Some(w))
                    .on_hover_text(i18n::overlay_move_manually(lang))
                    .clicked()
                {
                    picked = Some(custom);
                }
            },
        );

        if let Some(position) = picked {
            ui.memory_mut(|m| m.close_popup());
            if position == OverlayPosition::Custom {
                self.enter_mini_mode(ui.ctx(), cfg, true);
            } else {
                self.client.update_config(|c| c.mini_position = position);
            }
        }
        group_rect
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::ui) fn render_footer(
        &self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        style: LayoutStyle,
        cfg: &AppConfig,
        devices: &[DeviceBattery],
        update: Option<&UpdateInfo>,
        update_status: &UpdateStatus,
    ) {
        let lang = cfg.language;
        let count = devices.iter().filter(|d| !d.hidden).count();
        ui.horizontal(|ui| {
            let mut count_rt =
                RichText::new(i18n::footer_devices_count(lang, count, cfg.demo_mode))
                    .size(11.5)
                    .color(pal.muted);
            if style.use_mono_labels {
                count_rt = count_rt.monospace();
            }
            ui.label(count_rt);

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut ver_rt = RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                    .size(11.5)
                    .color(pal.muted);
                if style.use_mono_labels {
                    ver_rt = ver_rt.monospace();
                }
                ui.label(ver_rt);

                if *update_status == UpdateStatus::Downloading {
                    let mut dl_rt = RichText::new(i18n::update_downloading(lang))
                        .size(11.5)
                        .color(pal.primary_hover);
                    if style.use_mono_labels {
                        dl_rt = dl_rt.monospace();
                    }
                    ui.label(dl_rt);
                } else if let Some(update) = update {
                    let mut upd_rt = RichText::new(format!("⬆ {}", update.version))
                        .size(11.5)
                        .color(pal.primary_hover);
                    if style.use_mono_labels {
                        upd_rt = upd_rt.monospace();
                    }
                    let can_auto_install =
                        cfg!(target_os = "windows") && update.download_url.is_some();
                    let hover = if can_auto_install {
                        i18n::update_click_to_install(lang, &update.version)
                    } else {
                        format!(
                            "{}\n{}",
                            i18n::update_available(lang, &update.version),
                            update.url
                        )
                    };
                    let resp = ui
                        .add(egui::Label::new(upd_rt).truncate().sense(Sense::click()))
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(hover);
                    if resp.clicked() {
                        if can_auto_install {
                            self.client.send(ClientMsg::InstallUpdate);
                        } else {
                            open_https_url(&update.url);
                        }
                    }
                }
            });
        });
    }

    pub(in crate::ui) fn render_close_modal(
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
                                    .on_hover_text(i18n::esc_hide_to_tray(lang))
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
