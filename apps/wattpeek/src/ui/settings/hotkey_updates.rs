use crate::i18n;
use crate::ipc::{ClientMsg, UpdateInfo, UpdateStatus};
use crate::ui::theme::{LayoutStyle, ThemePalette};
use crate::ui::widgets::{action_pill_button, toggle_switch, ButtonColors};
use crate::ui::WattPeekApp;
use crate::url_open::open_https_url;
use battmon_core::{AppConfig, HotkeySpec};
use eframe::egui::{self, Align, Color32, CursorIcon, Layout, RichText, Sense};

fn egui_key_to_hotkey_token(key: egui::Key) -> Option<&'static str> {
    use egui::Key;
    match key {
        Key::A => Some("A"),
        Key::B => Some("B"),
        Key::C => Some("C"),
        Key::D => Some("D"),
        Key::E => Some("E"),
        Key::F => Some("F"),
        Key::G => Some("G"),
        Key::H => Some("H"),
        Key::I => Some("I"),
        Key::J => Some("J"),
        Key::K => Some("K"),
        Key::L => Some("L"),
        Key::M => Some("M"),
        Key::N => Some("N"),
        Key::O => Some("O"),
        Key::P => Some("P"),
        Key::Q => Some("Q"),
        Key::R => Some("R"),
        Key::S => Some("S"),
        Key::T => Some("T"),
        Key::U => Some("U"),
        Key::V => Some("V"),
        Key::W => Some("W"),
        Key::X => Some("X"),
        Key::Y => Some("Y"),
        Key::Z => Some("Z"),
        Key::Num0 => Some("0"),
        Key::Num1 => Some("1"),
        Key::Num2 => Some("2"),
        Key::Num3 => Some("3"),
        Key::Num4 => Some("4"),
        Key::Num5 => Some("5"),
        Key::Num6 => Some("6"),
        Key::Num7 => Some("7"),
        Key::Num8 => Some("8"),
        Key::Num9 => Some("9"),
        Key::F1 => Some("F1"),
        Key::F2 => Some("F2"),
        Key::F3 => Some("F3"),
        Key::F4 => Some("F4"),
        Key::F5 => Some("F5"),
        Key::F6 => Some("F6"),
        Key::F7 => Some("F7"),
        Key::F8 => Some("F8"),
        Key::F9 => Some("F9"),
        Key::F10 => Some("F10"),
        Key::F11 => Some("F11"),
        Key::F12 => Some("F12"),
        _ => None,
    }
}

fn format_hotkey_display(hotkey: &str) -> String {
    hotkey
        .split('+')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" + ")
}

impl WattPeekApp {
    pub(super) fn render_hotkey_and_updates_section(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        style: LayoutStyle,
        cfg: &AppConfig,
        update: Option<&UpdateInfo>,
        update_status: &UpdateStatus,
    ) {
        let lang = cfg.language;
        let hotkey_title = if style.use_mono_labels {
            RichText::new(i18n::settings_hotkey_title(lang))
                .size(11.5)
                .monospace()
                .color(pal.muted)
        } else {
            RichText::new(i18n::settings_hotkey_title(lang))
                .size(12.5)
                .strong()
                .color(pal.text)
        };
        ui.label(hotkey_title);

        if crate::hotkey::is_native_hotkey_supported() {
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

            if self.recording_hotkey {
                let mut captured: Option<String> = None;
                let mut cancelled = false;
                ui.ctx().input(|i| {
                    for event in &i.events {
                        if let egui::Event::Key {
                            key,
                            pressed: true,
                            modifiers,
                            ..
                        } = event
                        {
                            if *key == egui::Key::Escape {
                                cancelled = true;
                                break;
                            }
                            let has_ctrl = modifiers.ctrl || modifiers.command;
                            let has_shift = modifiers.shift;
                            let has_alt = modifiers.alt;
                            if !(has_ctrl || has_shift || has_alt) {
                                continue;
                            }
                            let Some(key_token) = egui_key_to_hotkey_token(*key) else {
                                continue;
                            };
                            let mut parts: Vec<&str> = Vec::with_capacity(4);
                            if has_ctrl {
                                parts.push("Ctrl");
                            }
                            if has_shift {
                                parts.push("Shift");
                            }
                            if has_alt {
                                parts.push("Alt");
                            }
                            parts.push(key_token);
                            let candidate = parts.join("+");
                            if let Ok(spec) = HotkeySpec::parse(&candidate) {
                                captured = Some(spec.to_string());
                                break;
                            }
                        }
                    }
                });

                if cancelled {
                    self.recording_hotkey = false;
                } else if let Some(canonical) = captured {
                    if canonical != cfg.hotkey {
                        self.client.update_config(|c| c.hotkey = canonical);
                    }
                    self.recording_hotkey = false;
                }
            }

            let display_hotkey = format_hotkey_display(&cfg.hotkey);
            let (pill_label, pill_colors) = if self.recording_hotkey {
                (i18n::press_keys_hint(lang), ButtonColors::primary(pal))
            } else {
                (display_hotkey.as_str(), ButtonColors::neutral(pal))
            };

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(i18n::shortcut_label(lang))
                        .size(if style.compact_spacing { 12.0 } else { 13.0 })
                        .color(pal.text),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    if action_pill_button(ui, style, pill_label, pill_colors, None).clicked() {
                        self.recording_hotkey = !self.recording_hotkey;
                    }
                    if self.recording_hotkey
                        && action_pill_button(
                            ui,
                            style,
                            "×",
                            ButtonColors::neutral(pal),
                            Some(style.btn_height),
                        )
                        .clicked()
                    {
                        self.recording_hotkey = false;
                    }
                });
            });
        } else {
            ui.label(
                RichText::new(i18n::hotkey_linux_hint(lang))
                    .size(11.0)
                    .color(pal.muted),
            );
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("wattpeek --toggle")
                        .size(11.5)
                        .monospace()
                        .color(pal.text),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if action_pill_button(
                        ui,
                        style,
                        i18n::copy_label(lang),
                        ButtonColors::neutral(pal),
                        None,
                    )
                    .clicked()
                    {
                        ui.ctx().copy_text("wattpeek --toggle".to_owned());
                    }
                });
            });
        }

        ui.add_space(4.0);
        LayoutStyle::draw_divider(ui, pal);
        ui.add_space(4.0);

        let updates_title = if style.use_mono_labels {
            RichText::new(i18n::settings_updates_title(lang))
                .size(11.5)
                .monospace()
                .color(pal.muted)
        } else {
            RichText::new(i18n::settings_updates_title(lang))
                .size(12.5)
                .strong()
                .color(pal.text)
        };
        ui.label(updates_title);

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

        if *update_status == UpdateStatus::Downloading {
            ui.label(
                RichText::new(i18n::update_downloading(lang))
                    .size(11.5)
                    .color(pal.primary_hover),
            );
        } else if let Some(info) = update {
            let can_auto_install = (cfg!(target_os = "windows") || cfg!(target_os = "linux"))
                && info.download_url.is_some();
            let install_label = i18n::update_install_now(lang, &info.version);
            if action_pill_button(
                ui,
                style,
                &install_label,
                ButtonColors::primary(pal),
                Some(ui.available_width()),
            )
            .clicked()
            {
                if can_auto_install {
                    self.client.send(ClientMsg::InstallUpdate);
                } else {
                    open_https_url(&info.url);
                }
            }
            if let Some(notes) = &info.notes {
                ui.add_space(4.0);
                style.panel_frame(pal, true).show(ui, |ui| {
                    ui.label(
                        RichText::new(i18n::update_whats_new(lang, &info.version))
                            .size(11.0)
                            .strong()
                            .color(pal.text),
                    );
                    ui.add_space(3.0);
                    ui.label(RichText::new(notes).size(10.5).color(pal.muted));
                    ui.add_space(3.0);
                    if ui
                        .add(
                            egui::Label::new(
                                RichText::new(i18n::update_open_release_notes(lang))
                                    .size(10.5)
                                    .color(pal.primary_hover),
                            )
                            .sense(Sense::click()),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        open_https_url(&info.url);
                    }
                });
            }
        } else {
            let is_checking = *update_status == UpdateStatus::Checking;
            let btn_label = if is_checking {
                i18n::update_checking(lang)
            } else {
                i18n::check_updates_now(lang)
            };
            if ui
                .add_enabled_ui(!is_checking, |ui| {
                    action_pill_button(
                        ui,
                        style,
                        btn_label,
                        ButtonColors::neutral(pal),
                        Some(ui.available_width()),
                    )
                })
                .inner
                .clicked()
            {
                self.client.send(ClientMsg::CheckUpdatesNow);
            }

            match update_status {
                UpdateStatus::UpToDate => {
                    ui.label(
                        RichText::new(i18n::update_up_to_date(lang))
                            .size(11.5)
                            .color(pal.muted),
                    );
                }
                UpdateStatus::Error(err) => {
                    let danger = if pal.is_light {
                        Color32::from_rgb(225, 29, 72)
                    } else {
                        Color32::from_rgb(251, 113, 133)
                    };
                    ui.label(RichText::new(err).size(11.0).color(danger));
                }
                _ => {}
            }
        }
    }
}
