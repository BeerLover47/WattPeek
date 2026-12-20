use super::hud::open_url;
use super::theme::{LayoutStyle, ThemePalette};
use super::widgets::{action_pill_button, toggle_switch, ButtonColors};
use super::WattPeekApp;
use crate::i18n;
use crate::ipc::{ClientMsg, UpdateInfo, UpdateStatus};
#[cfg(target_os = "windows")]
use battmon_core::TaskbarPosition;
use battmon_core::{AppConfig, DiagnosticSnapshot, HotkeySpec, ProbeOutcome, UiLanguage, UiTheme};
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Layout, Pos2, RichText, Sense, Stroke, Vec2,
};

const UI_SCALE_PRESETS: [(f32, &str); 3] = [(1.0, "100%"), (1.1, "110%"), (1.25, "125%")];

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

const MAX_ISSUE_URL_LEN: usize = 2000;

fn format_diagnostic_report(diag: &DiagnosticSnapshot) -> String {
    let mut lines = Vec::new();
    lines.push(format!(
        "WattPeek v{} Diagnostics (os={})",
        env!("CARGO_PKG_VERSION"),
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

fn encode_query_component(s: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0F) as usize] as char);
        }
    }
    out
}

#[cfg(target_os = "windows")]
fn detect_issue_os_option() -> Option<&'static str> {
    use std::ptr::null_mut;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ,
    };

    let subkey: Vec<u16> = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\0"
        .encode_utf16()
        .collect();
    let value_name: Vec<u16> = "CurrentBuildNumber\0".encode_utf16().collect();
    let mut hkey: HKEY = null_mut();
    let rc = unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey.as_ptr(), 0, KEY_READ, &mut hkey) };
    if rc != 0 || hkey.is_null() {
        return Some("Windows 10");
    }

    let mut reg_type = 0u32;
    let mut buf = [0u16; 32];
    let mut cb_data = std::mem::size_of_val(&buf) as u32;
    let q = unsafe {
        RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            null_mut(),
            &mut reg_type,
            buf.as_mut_ptr().cast::<u8>(),
            &mut cb_data,
        )
    };
    unsafe {
        RegCloseKey(hkey);
    }

    if q == 0 && reg_type == REG_SZ && cb_data >= 2 {
        let len = (cb_data as usize / 2).min(buf.len());
        let s = String::from_utf16_lossy(&buf[..len]);
        let build = s.trim_end_matches('\0').trim().parse::<u32>().unwrap_or(0);
        if build >= 22000 {
            return Some("Windows 11");
        }
    }
    Some("Windows 10")
}

#[cfg(target_os = "linux")]
fn detect_issue_os_option() -> Option<&'static str> {
    let lower = std::fs::read_to_string("/etc/os-release")
        .unwrap_or_default()
        .to_ascii_lowercase();
    if lower.contains("ubuntu") || lower.contains("debian") {
        Some("Ubuntu / Debian Linux")
    } else {
        Some("Other Linux")
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn detect_issue_os_option() -> Option<&'static str> {
    None
}

fn build_device_request_url(report: &str, os_option: Option<&str>) -> String {
    let mut url = String::from(
        "https://github.com/BeerLover47/WattPeek/issues/new?template=device_request.yml",
    );
    if let Some(os) = os_option {
        url.push_str("&os=");
        url.push_str(&encode_query_component(os));
    }
    url.push_str("&diagnostics=");

    let encoded_full = encode_query_component(report);
    if url.len() + encoded_full.len() <= MAX_ISSUE_URL_LEN {
        url.push_str(&encoded_full);
        return url;
    }

    let suffix = encode_query_component(
        "\n... (truncated — full report copied to clipboard, press Ctrl+V to replace)",
    );
    let mut added_any = false;
    for line in report.lines() {
        let sep = if added_any { "%0A" } else { "" };
        let encoded_line = encode_query_component(line);
        if url.len() + sep.len() + encoded_line.len() + suffix.len() > MAX_ISSUE_URL_LEN {
            break;
        }
        url.push_str(sep);
        url.push_str(&encoded_line);
        added_any = true;
    }

    if added_any {
        url.push_str(&suffix);
    } else {
        let trimmed = suffix.strip_prefix("%0A").unwrap_or(&suffix);
        if url.len() + trimmed.len() <= MAX_ISSUE_URL_LEN {
            url.push_str(trimmed);
        }
    }
    url
}

impl WattPeekApp {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_settings(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        style: LayoutStyle,
        cfg: &AppConfig,
        autostart_enabled: bool,
        diagnostics: &DiagnosticSnapshot,
        update: Option<&UpdateInfo>,
        update_status: &UpdateStatus,
    ) {
        let lang = cfg.language;
        style.panel_frame(pal, false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = if style.compact_spacing { 5.0 } else { 7.0 };

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(i18n::language_label(lang))
                        .size(if style.compact_spacing { 12.0 } else { 13.0 })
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

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(i18n::ui_scale_label(lang))
                        .size(if style.compact_spacing { 12.0 } else { 13.0 })
                        .color(pal.text),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = if style.compact_spacing { 4.0 } else { 5.0 };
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
                    .size(if style.compact_spacing { 12.0 } else { 13.0 })
                    .color(pal.text),
            );
            {
                let selected = cfg.theme == UiTheme::System;
                let row_h = if style.compact_spacing { 24.0 } else { 27.0 };
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::click());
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
                let font = if style.use_mono_labels {
                    egui::FontId::monospace(12.0)
                } else {
                    egui::FontId::proportional(12.0)
                };
                p.text(
                    Pos2::new(rect.left() + 24.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    UiTheme::System.label(lang),
                    font,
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
                    let row_h = if style.compact_spacing { 24.0 } else { 27.0 };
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
                        egui::FontId::monospace(12.0)
                    } else {
                        egui::FontId::proportional(12.0)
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
                            .size(11.0)
                            .color(pal.muted),
                    );
                }
            }

            ui.add_space(4.0);
            LayoutStyle::draw_divider(ui, pal);
            ui.add_space(4.0);

            let hotkey_updates_title = if style.use_mono_labels {
                RichText::new(i18n::settings_hotkey_updates_title(lang))
                    .size(11.5)
                    .monospace()
                    .color(pal.muted)
            } else {
                RichText::new(i18n::settings_hotkey_updates_title(lang))
                    .size(12.5)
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

            if *update_status == UpdateStatus::Downloading {
                ui.label(
                    RichText::new(i18n::update_downloading(lang))
                        .size(11.5)
                        .color(pal.primary_hover),
                );
            } else if let Some(info) = update {
                let can_auto_install = cfg!(target_os = "windows") && info.download_url.is_some();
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
                        open_url(&info.url);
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
                            open_url(&info.url);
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
                        .size(11.5)
                        .strong()
                        .color(pal.muted);
                    if style.use_mono_labels {
                        dev_hdr = dev_hdr.monospace();
                    }
                    ui.label(dev_hdr);

                    let mut demo = cfg.demo_mode;
                    if toggle_switch(ui, pal, style, i18n::demo_mode_label(lang), &mut demo) {
                        self.client.update_config(|c| c.demo_mode = demo);
                    }

                    let mut low_thresh = cfg.low_threshold;
                    let label_size = if style.compact_spacing { 12.0 } else { 13.0 };
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(i18n::alert_threshold(lang))
                                .size(label_size)
                                .color(pal.text),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{low_thresh}%"))
                                    .size(label_size)
                                    .strong()
                                    .color(pal.primary),
                            );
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

    fn render_diagnostics(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        style: LayoutStyle,
        lang: UiLanguage,
        diag: &DiagnosticSnapshot,
    ) {
        style.panel_frame(pal, false).show(ui, |ui| {
            ui.label(
                RichText::new(i18n::diag_providers(lang))
                    .size(10.5)
                    .strong()
                    .color(pal.muted),
            );
            ui.add_space(4.0);
            let now = ui.input(|i| i.time);
            let copied = self
                .diag_copied_until
                .map(|until| now < until)
                .unwrap_or(false);
            let full_w = ui.available_width();
            if action_pill_button(
                ui,
                style,
                i18n::diag_request_device(lang),
                ButtonColors::primary(pal),
                Some(full_w),
            )
            .on_hover_text(i18n::diag_request_device_tooltip(lang))
            .clicked()
            {
                let report = format_diagnostic_report(diag);
                ui.ctx().copy_text(report.clone());
                self.diag_copied_until = Some(now + 3.0);
                open_url(&build_device_request_url(&report, detect_issue_os_option()));
            }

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
                Some(full_w),
            )
            .clicked()
            {
                ui.ctx().copy_text(format_diagnostic_report(diag));
                self.diag_copied_until = Some(now + 2.0);
            }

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

#[cfg(test)]
mod tests {
    use super::{
        build_device_request_url, encode_query_component, format_diagnostic_report,
        MAX_ISSUE_URL_LEN,
    };
    use battmon_core::DiagnosticSnapshot;

    #[test]
    fn encode_query_component_encodes_spaces_newlines_and_utf8() {
        assert_eq!(encode_query_component("Windows 11"), "Windows+11");
        assert_eq!(
            encode_query_component("a=1&b=2\nline2"),
            "a%3D1%26b%3D2%0Aline2"
        );
        let ru = encode_query_component("Отчёт");
        assert!(!ru.chars().any(|c| c.is_whitespace() || c.is_control()));
        assert!(ru.starts_with('%'));
    }

    #[test]
    fn build_device_request_url_prefills_template_os_and_diagnostics() {
        let report = format_diagnostic_report(&DiagnosticSnapshot::default());
        assert!(report.contains(env!("CARGO_PKG_VERSION")));

        let url = build_device_request_url(&report, Some("Windows 11"));
        assert!(url.starts_with(
            "https://github.com/BeerLover47/WattPeek/issues/new?template=device_request.yml"
        ));
        assert!(url.contains("&os=Windows+11"));
        assert!(url.contains("&diagnostics=WattPeek+v"));
        assert!(url.len() <= MAX_ISSUE_URL_LEN);
        assert!(!url.chars().any(|c| c.is_whitespace() || c.is_control()));
    }

    #[test]
    fn build_device_request_url_caps_length_on_large_reports() {
        let mut lines = vec!["WattPeek v1.1.0 Diagnostics (os=windows)".to_string()];
        for i in 0..60 {
            lines.push(format!(
                "[hid] Vendor Device {i} vid_pid=1234:{i:04X} up_u=FF00:0001 outcome=UnsupportedProtocol detail=Openable vendor HID interface without a matching battery protocol"
            ));
        }
        let report = lines.join("\n");
        let url = build_device_request_url(&report, Some("Windows 11"));

        assert!(url.len() <= MAX_ISSUE_URL_LEN);
        assert!(url.contains("template=device_request.yml"));
        assert!(url.contains("Ctrl%2BV"));
        assert!(!url.chars().any(|c| c.is_whitespace() || c.is_control()));
    }
}
