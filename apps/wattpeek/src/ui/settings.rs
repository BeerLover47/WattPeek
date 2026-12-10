use super::theme::{LayoutStyle, ThemePalette};
use super::widgets::{action_pill_button, toggle_switch, ButtonColors};
use super::WattPeekApp;
use crate::i18n;
use battmon_core::{AppConfig, DiagnosticSnapshot, HotkeySpec, ProbeOutcome, UiLanguage, UiTheme};
#[cfg(target_os = "windows")]
use battmon_core::{OverlayPosition, TaskbarPosition};
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Layout, Pos2, RichText, Sense, Stroke, Vec2,
};

fn format_diagnostic_report(diag: &DiagnosticSnapshot) -> String {
    let mut lines = Vec::new();
    lines.push(format!(
        "WattPeek Diagnostics (os={})",
        std::env::consts::OS
    ));
    for p in &diag.providers {
        match &p.error {
            Some(err) => lines.push(format!("provider {} => ERR: {err}", p.name)),
            None => lines.push(format!(
                "provider {} => ok ({} devices)",
                p.name, p.device_count
            )),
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

impl WattPeekApp {
    pub(super) fn render_settings(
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
                    ui.spacing_mut().item_spacing.x = if style.compact_spacing { 4.0 } else { 5.0 };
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

                for row in [
                    OverlayPosition::PRESETS_TOP,
                    OverlayPosition::PRESETS_BOTTOM,
                ] {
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
            ui.add_space(4.0);

            let hotkey_updates_title = if style.use_mono_labels {
                RichText::new(i18n::settings_hotkey_updates_title(lang))
                    .size(10.5)
                    .monospace()
                    .color(pal.muted)
            } else {
                RichText::new(i18n::settings_hotkey_updates_title(lang))
                    .size(11.5)
                    .strong()
                    .color(pal.text)
            };
            ui.label(hotkey_updates_title);

            if cfg!(windows) {
                let mut hotkey_enabled = cfg.hotkey_enabled;
                if toggle_switch(
                    ui,
                    pal,
                    style,
                    i18n::global_hotkey_label(lang),
                    &mut hotkey_enabled,
                ) {
                    self.client
                        .update_config(|c| c.hotkey_enabled = hotkey_enabled);
                }

                let draft_id = egui::Id::new("wattpeek_hotkey_draft");
                let input_id = egui::Id::new("wattpeek_hotkey_input");
                let is_focused = ui.ctx().memory(|m| m.has_focus(input_id));

                let mut draft = ui
                    .ctx()
                    .data_mut(|d| d.get_temp::<(String, bool, String)>(draft_id))
                    .unwrap_or_else(|| (cfg.hotkey.clone(), false, cfg.hotkey.clone()));

                if !is_focused && draft.2 != cfg.hotkey {
                    draft.0 = cfg.hotkey.clone();
                    draft.1 = false;
                    draft.2 = cfg.hotkey.clone();
                }

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(i18n::shortcut_label(lang))
                            .size(if style.compact_spacing { 11.5 } else { 12.0 })
                            .color(pal.text),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut draft.0)
                                .id(input_id)
                                .desired_width(136.0),
                        );
                        if resp.changed() {
                            draft.1 = false;
                        }
                        let esc_pressed = ui.input(|i| i.key_pressed(egui::Key::Escape));
                        let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if resp.lost_focus() && esc_pressed {
                            draft = (cfg.hotkey.clone(), false, cfg.hotkey.clone());
                        } else if resp.lost_focus() || (resp.has_focus() && enter_pressed) {
                            match HotkeySpec::parse(&draft.0) {
                                Ok(spec) => {
                                    let canonical = spec.to_string();
                                    draft.0 = canonical.clone();
                                    draft.1 = false;
                                    draft.2 = canonical.clone();
                                    if canonical != cfg.hotkey {
                                        self.client.update_config(|c| c.hotkey = canonical);
                                    }
                                }
                                Err(_) => {
                                    draft.1 = true;
                                }
                            }
                        }
                    });
                });

                if draft.1 {
                    let danger = if pal.is_light {
                        Color32::from_rgb(225, 29, 72)
                    } else {
                        Color32::from_rgb(251, 113, 133)
                    };
                    ui.label(
                        RichText::new(i18n::invalid_shortcut(lang))
                            .size(10.5)
                            .color(danger),
                    );
                }

                ui.ctx().data_mut(|d| d.insert_temp(draft_id, draft));
            } else {
                ui.label(
                    RichText::new(i18n::hotkey_linux_hint(lang))
                        .size(10.5)
                        .color(pal.muted),
                );
            }

            let mut check_updates = cfg.check_updates;
            if toggle_switch(
                ui,
                pal,
                style,
                i18n::check_updates_daily(lang),
                &mut check_updates,
            ) {
                self.client
                    .update_config(|c| c.check_updates = check_updates);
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

                    ui.label(
                        RichText::new(i18n::theme_label(lang))
                            .size(12.0)
                            .color(pal.text),
                    );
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
                                self.client.update_config(|c| c.low_threshold = low_thresh);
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
                    if action_pill_button(ui, style, btn_text, ButtonColors::neutral(pal), None)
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
                        ui.label(RichText::new(&probe.label).size(10.0).color(pal.text));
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
}
