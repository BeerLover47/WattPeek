mod devices;

use crate::i18n;
use crate::ipc::{ClientMsg, UpdateInfo, UpdateStatus};
use crate::ui::icons::HeaderIcon;
use crate::ui::theme::{semibold_text, LayoutStyle, ThemePalette};
use crate::ui::widgets::{action_pill_button, custom_checkbox, header_icon_button, ButtonColors};
#[cfg(target_os = "windows")]
use crate::ui::widgets::{header_chevron_button, toggle_switch};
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
        #[cfg_attr(not(target_os = "windows"), allow(unused_variables))] mini_repositioning: bool,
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
                ui.add(egui::Image::new((tex.id(), Vec2::splat(22.0))));
                ui.add_space(2.0);
            }
            let title_rt = semibold_text("WattPeek", 17.0, pal.text);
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
                    i18n::tooltip_close_action(lang, cfg.close_action),
                );
                control_rects.push(close_btn.rect);
                if close_btn.clicked() {
                    self.request_close(ui.ctx(), cfg.close_action);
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
                    let group_rect =
                        self.render_mini_bar_button(ui, pal, style, cfg, mini_repositioning);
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

    /// Segmented Mini-Bar header button (Windows only): main icon part toggles the independent
    /// native overlay ON/OFF (right-click opens the anchor/toggle popup), the chevron opens the popup.
    /// Must be called inside a right-to-left layout. Returns the combined rect of both parts.
    #[cfg(target_os = "windows")]
    fn render_mini_bar_button(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        style: LayoutStyle,
        cfg: &AppConfig,
        mini_repositioning: bool,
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
                    cfg.mini_mode,
                    i18n::tooltip_mini_bar(lang, cfg.mini_mode),
                );
                (chevron, main)
            })
            .inner;

        if main.clicked() {
            ui.memory_mut(|m| m.close_popup());
            self.client.update_config(|c| c.mini_mode = !c.mini_mode);
            return main.rect.union(chevron.rect);
        }
        if chevron.clicked() || main.secondary_clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup_id));
        }

        let anchor = main.union(chevron.clone());
        let group_rect = anchor.rect;
        let mut picked: Option<OverlayPosition> = None;
        let mut toggle_reposition: Option<bool> = None;
        egui::popup::popup_below_widget(
            ui,
            popup_id,
            &anchor,
            egui::PopupCloseBehavior::CloseOnClickOutside,
            |ui| {
                ui.set_min_width(210.0);
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 5.0);

                let mut show_mini = cfg.mini_mode;
                if toggle_switch(
                    ui,
                    pal,
                    style,
                    i18n::mini_bar_show_label(lang),
                    &mut show_mini,
                ) {
                    self.client.update_config(|c| c.mini_mode = show_mini);
                }

                LayoutStyle::draw_divider(ui, pal);

                ui.label(
                    RichText::new(i18n::mini_bar_anchor_title(lang))
                        .size(11.0)
                        .color(pal.muted),
                );
                let cell_w = 66.0_f32;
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
                let w = cell_w * 3.0 + 8.0;
                if mini_repositioning {
                    if action_pill_button(
                        ui,
                        style,
                        i18n::taskbar_lock_button(lang),
                        ButtonColors::primary(pal),
                        Some(w),
                    )
                    .clicked()
                    {
                        toggle_reposition = Some(false);
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(i18n::mini_bar_drag_hint(lang))
                                .size(11.0)
                                .color(pal.muted),
                        )
                        .wrap(),
                    );
                } else {
                    let colors = if cfg.mini_position == custom {
                        ButtonColors::primary(pal)
                    } else {
                        ButtonColors::neutral(pal)
                    };
                    let custom_label =
                        format!("{} {}", custom.arrow(), i18n::overlay_move_manually(lang));
                    if action_pill_button(ui, style, &custom_label, colors, Some(w)).clicked() {
                        toggle_reposition = Some(true);
                    }
                }
            },
        );

        if let Some(position) = picked {
            self.client.update_config(|c| c.mini_position = position);
        }
        if let Some(enable_drag) = toggle_reposition {
            if enable_drag {
                self.client.update_config(|c| {
                    c.mini_mode = true;
                    c.mini_position = OverlayPosition::Custom;
                });
                self.client.send(ClientMsg::SetMiniReposition(true));
                ui.memory_mut(|m| m.close_popup());
            } else {
                self.client.send(ClientMsg::SetMiniReposition(false));
            }
        }
        group_rect
    }

    pub(in crate::ui) fn render_footer(
        &self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        cfg: &AppConfig,
        devices: &[DeviceBattery],
        update: Option<&UpdateInfo>,
        update_status: &UpdateStatus,
    ) {
        let lang = cfg.language;
        let count = devices.iter().filter(|d| !d.hidden).count();
        ui.horizontal(|ui| {
            let count_rt = RichText::new(i18n::footer_devices_count(lang, count, cfg.demo_mode))
                .size(11.5)
                .color(pal.muted);
            ui.label(count_rt);

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let ver_rt = RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                    .size(11.5)
                    .color(pal.muted);
                ui.label(ver_rt);

                if *update_status == UpdateStatus::Downloading {
                    let dl_rt = RichText::new(i18n::update_downloading(lang))
                        .size(11.5)
                        .color(pal.primary_hover);
                    ui.label(dl_rt);
                } else if let Some(update) = update {
                    let upd_rt = RichText::new(format!("⬆ {}", update.version))
                        .size(11.5)
                        .color(pal.primary_hover);
                    let can_auto_install = (cfg!(target_os = "windows")
                        || cfg!(target_os = "linux"))
                        && update.download_url.is_some();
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

                let modal_w = 296.0_f32;
                let modal_max_rect = Rect::from_center_size(
                    full_rect.center(),
                    Vec2::new(modal_w, full_rect.height().min(260.0)),
                );

                let frame_resp = ui
                    .scope_builder(
                        egui::UiBuilder::new().max_rect(modal_max_rect),
                        |ui| {
                            ui.vertical_centered(|ui| {
                                ui.add_space(
                                    ((ui.available_height() - 146.0).max(0.0)) * 0.5,
                                );
                                Frame::NONE
                                    .fill(pal.card)
                                    .stroke(Stroke::new(1.0_f32, pal.border))
                                    .corner_radius(CornerRadius::same(14))
                                    .inner_margin(Margin::symmetric(18, 16))
                                    .show(ui, |ui| {
                                        ui.set_width(modal_w - 36.0);
                                        ui.with_layout(
                                            Layout::top_down(Align::Min),
                                            |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.label(semibold_text(
                                                        i18n::close_modal_title(lang),
                                                        15.0,
                                                        pal.text,
                                                    ));
                                                    ui.with_layout(
                                                        Layout::right_to_left(Align::Center),
                                                        |ui| {
                                                            let btn_style = LayoutStyle {
                                                                icon_btn_size: 24.0,
                                                                ..style
                                                            };
                                                            if header_icon_button(
                                                                ui,
                                                                pal,
                                                                btn_style,
                                                                HeaderIcon::Close,
                                                                false,
                                                                i18n::rename_cancel(lang),
                                                            )
                                                            .clicked()
                                                            {
                                                                self.show_close_modal = false;
                                                            }
                                                        },
                                                    );
                                                });
                                                ui.add_space(12.0);
                                                custom_checkbox(
                                                    ui,
                                                    pal,
                                                    &mut self.close_remember,
                                                    i18n::close_modal_remember(lang),
                                                );
                                                ui.add_space(12.0);
                                                LayoutStyle::draw_divider(ui, pal);
                                                ui.add_space(12.0);

                                                ui.columns(2, |cols| {
                                                    cols[0].spacing_mut().item_spacing.x = 8.0;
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
                                                        if self.close_remember {
                                                            self.client.update_config(|c| {
                                                                c.close_action = battmon_core::CloseAction::MinimizeToTray;
                                                            });
                                                        }
                                                        if self
                                                            .client
                                                            .snapshot()
                                                            .mini_repositioning
                                                        {
                                                            self.client.send(
                                                                ClientMsg::SetMiniReposition(false),
                                                            );
                                                        }
                                                        self.show_close_modal = false;
                                                        self.client.send(ClientMsg::HideToTray);
                                                        ctx.send_viewport_cmd(
                                                            ViewportCommand::Close,
                                                        );
                                                    }

                                                    let exit_colors = if pal.is_light {
                                                        ButtonColors {
                                                            bg: pal.btn_bg,
                                                            hover: Color32::from_rgb(254, 226, 226),
                                                            border: pal.border,
                                                            fg: Color32::from_rgb(185, 28, 28),
                                                        }
                                                    } else {
                                                        ButtonColors {
                                                            bg: pal.btn_bg,
                                                            hover: Color32::from_rgb(98, 42, 54),
                                                            border: pal.border,
                                                            fg: Color32::from_rgb(253, 164, 175),
                                                        }
                                                    };
                                                    let w2 = cols[1].available_width();
                                                    if action_pill_button(
                                                        &mut cols[1],
                                                        style,
                                                        i18n::exit_app(lang),
                                                        exit_colors,
                                                        Some(w2),
                                                    )
                                                    .clicked()
                                                    {
                                                        if self.close_remember {
                                                            self.client.update_config(|c| {
                                                                c.close_action =
                                                                    battmon_core::CloseAction::Quit;
                                                            });
                                                        }
                                                        self.show_close_modal = false;
                                                        self.client.send(ClientMsg::QuitAll);
                                                        ctx.send_viewport_cmd(
                                                            ViewportCommand::Close,
                                                        );
                                                    }
                                                });
                                            },
                                        );
                                    })
                                    .response
                                    .rect
                            })
                            .inner
                        },
                    )
                    .inner;

                if backdrop_resp.clicked() {
                    if let Some(pos) = backdrop_resp.interact_pointer_pos() {
                        if !frame_resp.contains(pos) {
                            self.show_close_modal = false;
                        }
                    }
                }
            });
    }
}
