mod diagnostics;
mod hotkey_updates;

use crate::i18n;
#[cfg(target_os = "windows")]
use crate::ipc::ClientMsg;
use crate::ipc::{UpdateInfo, UpdateStatus};
use crate::ui::theme::{semibold_text, LayoutStyle, ThemePalette};
use crate::ui::widgets::{action_pill_button, toggle_switch, ButtonColors};
use crate::ui::WattPeekApp;
use battmon_core::{AppConfig, CloseAction, DiagnosticSnapshot, UiLanguage, UiTheme};
#[cfg(target_os = "windows")]
use battmon_core::{TaskbarMonitorMode, TaskbarPosition, TaskbarStyle};
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Layout, Pos2, RichText, Sense, Stroke, Vec2,
};

const UI_SCALE_PRESETS: [(f32, &str); 3] = [(1.0, "100%"), (1.1, "110%"), (1.25, "125%")];

impl WattPeekApp {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::ui) fn render_settings(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        style: LayoutStyle,
        cfg: &AppConfig,
        autostart_enabled: bool,
        #[cfg_attr(not(target_os = "windows"), allow(unused_variables))]
        taskbar_repositioning: bool,
        diagnostics: &DiagnosticSnapshot,
        update: Option<&UpdateInfo>,
        update_status: &UpdateStatus,
    ) {
        let lang = cfg.language;
        style.panel_frame(pal, false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 7.0;

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(i18n::language_label(lang))
                        .size(13.0)
                        .color(pal.text),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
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

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(i18n::ui_scale_label(lang))
                        .size(13.0)
                        .color(pal.text),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let current = cfg.clamped_ui_scale();
                    for (scale, label) in UI_SCALE_PRESETS.into_iter().rev() {
                        let selected = (current - scale).abs() < 0.01;
                        let colors = if selected {
                            ButtonColors::primary(pal)
                        } else {
                            ButtonColors::neutral(pal)
                        };
                        if action_pill_button(ui, style, label, colors, None).clicked() && !selected
                        {
                            self.client.update_config(|c| c.ui_scale = scale);
                        }
                    }
                });
            });

            ui.label(
                RichText::new(i18n::resize_hint(lang))
                    .size(11.5)
                    .color(pal.muted),
            );
            if cfg.hud_size.is_some()
                && action_pill_button(
                    ui,
                    style,
                    i18n::reset_window_size(lang),
                    ButtonColors::neutral(pal),
                    Some(ui.available_width()),
                )
                .clicked()
            {
                self.client.update_config(|c| c.hud_size = None);
                Self::apply_hud_window_size(ui.ctx(), None);
            }

            ui.add_space(4.0);
            ui.label(
                RichText::new(i18n::theme_label(lang))
                    .size(13.0)
                    .color(pal.text),
            );
            {
                let selected = cfg.theme == UiTheme::System;
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 27.0), Sense::click());
                let p = ui.painter_at(rect);
                let bg = if selected {
                    pal.primary
                } else if resp.hovered() {
                    pal.btn_hover
                } else {
                    Color32::TRANSPARENT
                };
                let rad = CornerRadius::same(style.control_radius);
                if bg != Color32::TRANSPARENT {
                    p.rect_filled(rect, rad, bg);
                }
                let stroke_col = if selected {
                    pal.primary
                } else {
                    Color32::from_rgba_unmultiplied(
                        pal.border.r(),
                        pal.border.g(),
                        pal.border.b(),
                        110,
                    )
                };
                p.rect_stroke(
                    rect,
                    rad,
                    Stroke::new(1.0_f32, stroke_col),
                    egui::StrokeKind::Inside,
                );
                // Split dark/light swatch dot for System theme.
                let center = Pos2::new(rect.left() + 13.0, rect.center().y);
                p.circle_filled(center, 5.0_f32, Color32::from_rgb(30, 38, 52));
                p.circle_stroke(
                    center,
                    5.0_f32,
                    Stroke::new(1.0_f32, Color32::from_rgb(203, 213, 225)),
                );
                let right_half = egui::Rect::from_min_max(
                    Pos2::new(center.x, center.y - 5.0),
                    Pos2::new(center.x + 5.0, center.y + 5.0),
                );
                p.with_clip_rect(right_half).circle_filled(
                    center,
                    4.5_f32,
                    Color32::from_rgb(241, 245, 249),
                );
                p.text(
                    Pos2::new(rect.left() + 24.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    UiTheme::System.label(lang),
                    egui::FontId::proportional(12.0),
                    if selected { Color32::WHITE } else { pal.text },
                );
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.client.update_config(|c| c.theme = UiTheme::System);
                }
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                let pill_w = ((ui.available_width() - 6.0) * 0.5).floor().max(110.0);
                for theme in UiTheme::ALL {
                    let t_pal = ThemePalette::from_theme(theme);
                    let selected = cfg.theme == theme;
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(pill_w, 27.0), Sense::click());
                    let p = ui.painter_at(rect);
                    let bg = if selected {
                        pal.primary
                    } else if resp.hovered() {
                        pal.btn_hover
                    } else {
                        Color32::TRANSPARENT
                    };
                    let rad = CornerRadius::same(style.control_radius);
                    if bg != Color32::TRANSPARENT {
                        p.rect_filled(rect, rad, bg);
                    }
                    let stroke_col = if selected {
                        pal.primary
                    } else {
                        Color32::from_rgba_unmultiplied(
                            pal.border.r(),
                            pal.border.g(),
                            pal.border.b(),
                            110,
                        )
                    };
                    p.rect_stroke(
                        rect,
                        rad,
                        Stroke::new(1.0_f32, stroke_col),
                        egui::StrokeKind::Inside,
                    );
                    p.circle_filled(
                        Pos2::new(rect.left() + 13.0, rect.center().y),
                        5.0_f32,
                        t_pal.swatch,
                    );
                    p.text(
                        Pos2::new(rect.left() + 24.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        theme.label(lang),
                        egui::FontId::proportional(12.0),
                        if selected { Color32::WHITE } else { pal.text },
                    );
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.client.update_config(|c| c.theme = theme);
                    }
                }
            });

            ui.add_space(4.0);
            LayoutStyle::draw_divider(ui, pal);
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
                    .size(11.0)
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

            let mut auto = autostart_enabled;
            if toggle_switch(ui, pal, style, i18n::autostart(lang), &mut auto) {
                self.client.set_autostart(auto);
            }

            ui.add_space(2.0);
            ui.label(
                RichText::new(i18n::close_action_label(lang))
                    .size(12.5)
                    .color(pal.text),
            );
            ui.columns(3, |cols| {
                let options = [
                    (CloseAction::Ask, i18n::close_action_ask(lang)),
                    (CloseAction::MinimizeToTray, i18n::close_action_tray(lang)),
                    (CloseAction::Quit, i18n::close_action_quit(lang)),
                ];
                for (idx, (action, label)) in options.into_iter().enumerate() {
                    let selected = cfg.close_action == action;
                    let colors = if selected {
                        ButtonColors::primary(pal)
                    } else {
                        ButtonColors::neutral(pal)
                    };
                    let w = cols[idx].available_width();
                    if action_pill_button(&mut cols[idx], style, label, colors, Some(w)).clicked() {
                        self.client.update_config(|c| c.close_action = action);
                    }
                }
            });

            #[cfg(target_os = "windows")]
            {
                ui.add_space(2.0);
                let mut tb_widget = cfg.taskbar_widget;
                if toggle_switch(
                    ui,
                    pal,
                    style,
                    i18n::taskbar_widget_label(lang),
                    &mut tb_widget,
                ) {
                    self.client.update_config(|c| c.taskbar_widget = tb_widget);
                }

                if cfg.taskbar_widget {
                    ui.add_space(2.0);
                    style.panel_frame(pal, true).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;

                        ui.label(semibold_text(
                            i18n::taskbar_monitors_header(lang),
                            11.0,
                            pal.muted,
                        ));

                        ui.columns(3, |cols| {
                            let options = [
                                (
                                    TaskbarMonitorMode::Primary,
                                    i18n::taskbar_mon_primary(lang),
                                    None,
                                ),
                                (TaskbarMonitorMode::All, i18n::taskbar_mon_all(lang), None),
                                (
                                    TaskbarMonitorMode::SecondaryOnly,
                                    i18n::taskbar_mon_secondary(lang),
                                    Some(i18n::taskbar_mon_secondary_tooltip(lang)),
                                ),
                            ];
                            for (idx, (mode, label, tip)) in options.into_iter().enumerate() {
                                let selected = cfg.taskbar_monitors == mode;
                                let colors = if selected {
                                    ButtonColors::primary(pal)
                                } else {
                                    ButtonColors::neutral(pal)
                                };
                                let w = cols[idx].available_width();
                                let mut resp = action_pill_button(
                                    &mut cols[idx],
                                    style,
                                    label,
                                    colors,
                                    Some(w),
                                );
                                if let Some(t) = tip {
                                    resp = resp.on_hover_text(t);
                                }
                                if resp.clicked() {
                                    self.client.update_config(|c| c.taskbar_monitors = mode);
                                }
                            }
                        });

                        ui.add_space(2.0);
                        LayoutStyle::draw_divider(ui, pal);
                        ui.add_space(2.0);

                        ui.label(semibold_text(
                            i18n::taskbar_position_header(lang),
                            11.0,
                            pal.muted,
                        ));

                        ui.columns(2, |cols| {
                            let options = [
                                (TaskbarPosition::NearTray, i18n::taskbar_pos_near_tray(lang)),
                                (TaskbarPosition::Custom, i18n::taskbar_pos_custom(lang)),
                            ];
                            for (idx, (pos, label)) in options.into_iter().enumerate() {
                                let selected = match pos {
                                    TaskbarPosition::NearTray => {
                                        cfg.taskbar_position != TaskbarPosition::Custom
                                    }
                                    _ => cfg.taskbar_position == pos,
                                };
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
                                        if pos == TaskbarPosition::Custom
                                            && c.taskbar_custom_x.is_none()
                                        {
                                            c.taskbar_custom_x = Some(1.0);
                                        }
                                        c.taskbar_position = pos;
                                    });
                                }
                            }
                        });

                        if cfg.taskbar_position == TaskbarPosition::Custom {
                            let (btn_label, btn_colors) = if taskbar_repositioning {
                                (i18n::taskbar_lock_button(lang), ButtonColors::primary(pal))
                            } else {
                                (i18n::taskbar_move_button(lang), ButtonColors::neutral(pal))
                            };
                            if action_pill_button(
                                ui,
                                style,
                                btn_label,
                                btn_colors,
                                Some(ui.available_width()),
                            )
                            .clicked()
                            {
                                self.client
                                    .send(ClientMsg::SetTaskbarReposition(!taskbar_repositioning));
                            }
                            if taskbar_repositioning {
                                ui.label(
                                    RichText::new(i18n::taskbar_drag_hint(lang))
                                        .size(11.0)
                                        .color(pal.muted),
                                );
                            }
                        }

                        ui.add_space(2.0);
                        LayoutStyle::draw_divider(ui, pal);
                        ui.add_space(2.0);

                        ui.label(semibold_text(
                            i18n::taskbar_style_label(lang),
                            11.0,
                            pal.muted,
                        ));

                        let style_rows = [
                            [
                                (TaskbarStyle::MicroBar, i18n::taskbar_style_bars(lang)),
                                (TaskbarStyle::MiniRing, i18n::taskbar_style_rings(lang)),
                            ],
                            [
                                (TaskbarStyle::Compact, i18n::taskbar_style_compact(lang)),
                                (TaskbarStyle::Minimal, i18n::taskbar_style_minimal(lang)),
                            ],
                        ];
                        for row in style_rows {
                            ui.columns(2, |cols| {
                                for (idx, (tb_style, label)) in row.into_iter().enumerate() {
                                    let selected = cfg.taskbar_style == tb_style;
                                    let colors = if selected {
                                        ButtonColors::primary(pal)
                                    } else {
                                        ButtonColors::neutral(pal)
                                    };
                                    let w = cols[idx].available_width();
                                    if action_pill_button(
                                        &mut cols[idx],
                                        style,
                                        label,
                                        colors,
                                        Some(w),
                                    )
                                    .clicked()
                                    {
                                        self.client.update_config(|c| c.taskbar_style = tb_style);
                                    }
                                }
                            });
                        }
                    });
                }
            }

            ui.add_space(4.0);
            LayoutStyle::draw_divider(ui, pal);
            ui.add_space(4.0);

            self.render_hotkey_and_updates_section(ui, pal, style, cfg, update, update_status);

            #[cfg(target_os = "linux")]
            diagnostics::render_linux_udev_banner(ui, pal, style, lang, false);

            ui.add_space(4.0);
            LayoutStyle::draw_divider(ui, pal);
            ui.add_space(2.0);

            let mut dev_mode = cfg.dev_mode;
            if toggle_switch(ui, pal, style, i18n::dev_mode(lang), &mut dev_mode) {
                self.client.update_config(|c| c.dev_mode = dev_mode);
            }

            if cfg.dev_mode {
                ui.add_space(4.0);
                style.panel_frame(pal, true).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 7.0;
                    ui.label(semibold_text(
                        i18n::dev_section_header(lang),
                        11.5,
                        pal.muted,
                    ));

                    let mut demo = cfg.demo_mode;
                    if toggle_switch(ui, pal, style, i18n::demo_mode_label(lang), &mut demo) {
                        self.client.update_config(|c| c.demo_mode = demo);
                    }

                    let mut low_thresh = cfg.low_threshold;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(i18n::alert_threshold(lang))
                                .size(13.0)
                                .color(pal.text),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(semibold_text(format!("{low_thresh}%"), 13.0, pal.primary));
                        });
                    });
                    ui.scope(|ui| {
                        ui.spacing_mut().slider_width = ui.available_width().max(120.0);
                        if ui
                            .add(egui::Slider::new(&mut low_thresh, 5..=50).show_value(false))
                            .changed()
                        {
                            self.client.update_config(|c| c.low_threshold = low_thresh);
                        }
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
                    if toggle_switch(ui, pal, style, i18n::exp_diagnostics(lang), &mut show_diag) {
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
}
