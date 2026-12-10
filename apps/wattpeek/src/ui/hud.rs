use super::icons::{draw_category_icon_scaled, HeaderIcon};
use super::theme::{level_color, LayoutStyle, ThemePalette};
use super::widgets::{action_pill_button, draw_sparkline, header_icon_button, ButtonColors};
use super::WattPeekApp;
use crate::i18n;
use crate::ipc::{ClientMsg, UpdateInfo};
use battmon_core::{AppConfig, ChargingState, DeviceBattery, UiLanguage};
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Frame, Layout, Margin, Pos2, Rect, RichText,
    Sense, Stroke, Vec2, ViewportCommand,
};

impl WattPeekApp {
    pub(super) fn render_header(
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

            let icon_count = if cfg!(target_os = "windows") {
                4.0
            } else {
                3.0
            };
            let drag_w =
                (ui.available_width() - (style.icon_btn_size * icon_count + 20.0)).max(8.0);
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

    pub(super) fn render_device_list(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        style: LayoutStyle,
        cfg: &AppConfig,
        devices: &[DeviceBattery],
        histories: &std::collections::HashMap<String, Vec<(u64, u8)>>,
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
            self.render_devices_in_layout(ui, pal, style, cfg, &visible, histories);
        });
        self.devices_scroll = devices_scroll;
    }

    fn render_devices_in_layout(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        style: LayoutStyle,
        cfg: &AppConfig,
        visible: &[&DeviceBattery],
        histories: &std::collections::HashMap<String, Vec<(u64, u8)>>,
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

        let expanded_dev = self
            .expanded_device
            .as_deref()
            .and_then(|id| visible.iter().copied().find(|d| d.id == id));
        if let Some(dev) = expanded_dev {
            ui.add_space(gap);
            let history = histories.get(&dev.id).map(Vec::as_slice).unwrap_or(&[]);
            self.render_sparkline_card(ui, pal, style, cfg, dev, history);
        }
    }

    fn render_sparkline_card(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        style: LayoutStyle,
        cfg: &AppConfig,
        dev: &DeviceBattery,
        history: &[(u64, u8)],
    ) {
        let lang = cfg.language;
        let border_col =
            Color32::from_rgba_unmultiplied(pal.primary.r(), pal.primary.g(), pal.primary.b(), 150);

        Frame::NONE
            .fill(pal.card)
            .stroke(Stroke::new(1.0_f32, border_col))
            .corner_radius(CornerRadius::same(style.panel_radius))
            .inner_margin(Margin::symmetric(12, 9))
            .show(ui, |ui| {
                ui.set_width(ui.available_width().max(120.0));
                ui.spacing_mut().item_spacing.y = 6.0;

                ui.horizontal(|ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(dev.display_name())
                                .size(12.0)
                                .strong()
                                .color(pal.text),
                        )
                        .truncate(),
                    );
                    ui.label(
                        RichText::new(format!("· {}", i18n::discharge_history(lang)))
                            .size(11.0)
                            .color(pal.muted),
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let close_resp = ui
                            .add(
                                egui::Label::new(
                                    RichText::new("×").size(14.0).strong().color(pal.muted),
                                )
                                .sense(Sense::click()),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand);
                        if close_resp.clicked() {
                            self.expanded_device = None;
                        }

                        if let Some(pct) = dev.percent {
                            let pct_col = level_color(dev.percent, dev.charging, pal.is_light);
                            ui.label(
                                RichText::new(format!("{pct}%"))
                                    .size(11.5)
                                    .strong()
                                    .color(pct_col),
                            );
                        }
                    });
                });

                draw_sparkline(ui, history, pal.primary, pal);

                let (min_p, max_p) = history.iter().fold((100_u8, 0_u8), |(lo, hi), &(_, p)| {
                    let p = p.min(100);
                    (lo.min(p), hi.max(p))
                });
                let range_str = if min_p == max_p {
                    format!("{min_p}%")
                } else {
                    format!("{min_p}% – {max_p}%")
                };

                let (footer_left, footer_right) = if history.len() < 2 {
                    (i18n::collecting_data(lang).to_string(), None)
                } else if let Some(hours) = dev.estimated_hours_left {
                    (i18n::approx_hours_left(lang, hours), Some(range_str))
                } else {
                    (range_str, None)
                };

                ui.horizontal(|ui| {
                    ui.label(RichText::new(footer_left).size(10.5).color(pal.muted));
                    if let Some(right) = footer_right {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(right).size(10.0).color(pal.muted));
                        });
                    }
                });
            });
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

        let is_expanded = self.expanded_device.as_deref() == Some(dev.id.as_str());

        let card_fill = if dev.sleeping {
            Color32::from_rgba_unmultiplied(pal.card.r(), pal.card.g(), pal.card.b(), 180)
        } else {
            pal.card
        };
        let card_border = if is_expanded {
            Color32::from_rgba_unmultiplied(pal.primary.r(), pal.primary.g(), pal.primary.b(), 200)
        } else if dev.sleeping {
            Color32::from_rgba_unmultiplied(pal.border.r(), pal.border.g(), pal.border.b(), 120)
        } else {
            pal.border
        };
        let border_width = if is_expanded { 1.5_f32 } else { 1.0_f32 };
        let icon_color = if dev.sleeping { pal.muted } else { pal.text };
        let pct_color = if dev.sleeping {
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 150)
        } else {
            accent
        };

        let resp = ui
            .scope_builder(
                egui::UiBuilder::new()
                    .id_salt(("device_tile", &dev.id))
                    .sense(Sense::click()),
                |ui| {
                    Frame::NONE
                        .fill(card_fill)
                        .stroke(Stroke::new(border_width, card_border))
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
                                    Color32::from_rgba_unmultiplied(
                                        accent.r(),
                                        accent.g(),
                                        accent.b(),
                                        48,
                                    )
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
                                            Pos2::new(
                                                c.x + radius * a.cos(),
                                                c.y + radius * a.sin(),
                                            )
                                        })
                                        .collect();
                                    if let Some(&first) = pts.first() {
                                        p.circle_filled(first, stroke_w * 0.5, ring_accent);
                                    }
                                    if let Some(&last) = pts.last() {
                                        p.circle_filled(last, stroke_w * 0.5, ring_accent);
                                    }
                                    p.add(egui::Shape::line(
                                        pts,
                                        Stroke::new(stroke_w, ring_accent),
                                    ));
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
                                    Some(v) if dev.charging == ChargingState::Charging => {
                                        format!("{v}% ⚡")
                                    }
                                    Some(v) => format!("{v}%"),
                                    None => "--%".to_string(),
                                };
                                ui.label(
                                    RichText::new(pct_str).size(18.5).strong().color(pct_color),
                                );

                                ui.add(
                                    egui::Label::new(
                                        RichText::new(dev.display_name())
                                            .size(12.5)
                                            .strong()
                                            .color(if dev.sleeping { pal.muted } else { pal.text }),
                                    )
                                    .truncate()
                                    .selectable(false),
                                );

                                let sub = if dev.sleeping {
                                    let now_epoch = std::time::SystemTime::now()
                                        .duration_since(std::time::UNIX_EPOCH)
                                        .map(|d| d.as_secs())
                                        .unwrap_or(0);
                                    let elapsed_secs =
                                        now_epoch.saturating_sub(dev.updated_at_epoch);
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
                        });
                },
            )
            .response;

        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if resp.clicked() {
            if is_expanded {
                self.expanded_device = None;
            } else {
                self.expanded_device = Some(dev.id.clone());
            }
        }

        self.attach_device_context_menu(&resp, cfg, dev);
    }

    fn attach_device_context_menu(
        &self,
        resp: &egui::Response,
        cfg: &AppConfig,
        dev: &DeviceBattery,
    ) {
        let lang = cfg.language;
        resp.context_menu(|ui| {
            if ui.button(i18n::ctx_hide_device(lang)).clicked() {
                let id = dev.id.clone();
                self.client.update_config(|c| {
                    c.hidden_devices.insert(id);
                });
                ui.close_menu();
            }
        });
    }

    pub(super) fn render_footer(
        &self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        style: LayoutStyle,
        cfg: &AppConfig,
        devices: &[DeviceBattery],
        update: Option<&UpdateInfo>,
    ) {
        let lang = cfg.language;
        let count = devices.iter().filter(|d| !d.hidden).count();
        ui.horizontal(|ui| {
            let mut count_rt = RichText::new(i18n::footer_devices_count(lang, count, cfg.dev_mode))
                .size(10.5)
                .color(pal.muted);
            if style.use_mono_labels {
                count_rt = count_rt.monospace();
            }
            ui.label(count_rt);

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut ver_rt = RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                    .size(10.0)
                    .color(pal.muted);
                if style.use_mono_labels {
                    ver_rt = ver_rt.monospace();
                }
                ui.label(ver_rt);

                if let Some(update) = update {
                    let mut upd_rt = RichText::new(format!("⬆ {}", update.version))
                        .size(10.0)
                        .color(pal.primary_hover);
                    if style.use_mono_labels {
                        upd_rt = upd_rt.monospace();
                    }
                    let hover = format!(
                        "{}\n{}",
                        i18n::update_available(lang, &update.version),
                        update.url
                    );
                    let resp = ui
                        .add(egui::Label::new(upd_rt).truncate().sense(Sense::click()))
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(hover);
                    if resp.clicked() {
                        open_url(&update.url);
                    }
                }
            });
        });
    }

    pub(super) fn render_close_modal(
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

fn open_url(url: &str) {
    if !url.starts_with("https://") || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return;
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer").arg(url).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}
