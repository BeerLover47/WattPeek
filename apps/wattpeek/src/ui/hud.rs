use super::icons::{draw_category_icon_scaled, HeaderIcon};
use super::theme::{level_color, LayoutStyle, ThemePalette};
#[cfg(target_os = "windows")]
use super::widgets::header_chevron_button;
use super::widgets::{
    action_pill_button, draw_sparkline_interactive, header_icon_button, ButtonColors,
};
use super::WattPeekApp;
use crate::i18n;
use crate::ipc::{ClientMsg, UpdateInfo, UpdateStatus};
#[cfg(target_os = "windows")]
use battmon_core::OverlayPosition;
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
                        .size(14.5)
                        .strong()
                        .color(pal.text),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(i18n::empty_devices_hint(lang))
                        .size(12.5)
                        .color(pal.muted),
                );
                ui.add_space(16.0);
                if action_pill_button(
                    ui,
                    style,
                    i18n::refresh_button(lang),
                    ButtonColors::primary(pal),
                    None,
                )
                .on_hover_text(i18n::tooltip_refresh(lang))
                .clicked()
                {
                    self.client.send(ClientMsg::RefreshNow);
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
        let avail = ui.available_width();
        let cols: usize = if avail >= 500.0 { 3 } else { 2 };
        let col_w = ((avail - gap * (cols - 1) as f32) / cols as f32)
            .floor()
            .max(120.0);
        let row_count = visible.len().div_ceil(cols);
        for (row_idx, row) in visible.chunks(cols).enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for dev in row {
                    self.render_device_tile(ui, pal, cfg, dev, col_w);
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

        let window_secs: u64 = if self.history_window_7d {
            7 * 86_400
        } else {
            24 * 3_600
        };
        let now_epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let ref_ts = history
            .last()
            .map(|&(ts, _)| ts.max(now_epoch))
            .unwrap_or(now_epoch);
        let cutoff = ref_ts.saturating_sub(window_secs);
        let filtered: Vec<(u64, u8)> = history
            .iter()
            .copied()
            .filter(|&(ts, _)| ts >= cutoff)
            .collect();

        Frame::NONE
            .fill(pal.card)
            .stroke(Stroke::new(1.0_f32, border_col))
            .corner_radius(CornerRadius::same(style.panel_radius))
            .inner_margin(Margin::symmetric(12, 9))
            .show(ui, |ui| {
                ui.set_width(ui.available_width().max(120.0));
                ui.spacing_mut().item_spacing.y = 6.0;

                let total_w = ui.available_width();
                let right_reserve = if dev.percent.is_some() { 134.0 } else { 96.0 };
                let name_max_w = (total_w - right_reserve).max(48.0);

                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(name_max_w, 20.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_max_width(name_max_w);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(dev.display_name())
                                        .size(13.0)
                                        .strong()
                                        .color(pal.text),
                                )
                                .truncate(),
                            );
                        },
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;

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

                        let pill_7d = render_window_pill(
                            ui,
                            pal,
                            i18n::history_window_7d(lang),
                            self.history_window_7d,
                        );
                        if pill_7d.clicked() {
                            self.history_window_7d = true;
                        }

                        let pill_24h = render_window_pill(
                            ui,
                            pal,
                            i18n::history_window_24h(lang),
                            !self.history_window_7d,
                        );
                        if pill_24h.clicked() {
                            self.history_window_7d = false;
                        }
                    });
                });

                let hovered = draw_sparkline_interactive(ui, &filtered, pal.primary, pal);
                let stats = battmon_core::analyze_discharge(&filtered, dev.percent);

                let range_str = if filtered.is_empty() {
                    None
                } else if stats.min_pct == stats.max_pct {
                    Some(format!("{}%", stats.min_pct))
                } else {
                    Some(format!("{}% – {}%", stats.min_pct, stats.max_pct))
                };

                let (footer_left, left_color) = if let Some((ts, pct)) = hovered {
                    let ago = ref_ts.saturating_sub(ts);
                    (
                        format!("{pct}% · {}", i18n::hover_time_ago(lang, ago)),
                        pal.text,
                    )
                } else if let Some(rate) = stats.drain_pct_per_hour {
                    (
                        i18n::discharge_rate_summary(lang, rate, stats.estimated_hours_left),
                        pal.muted,
                    )
                } else {
                    (i18n::collecting_data(lang).to_string(), pal.muted)
                };

                ui.horizontal(|ui| {
                    ui.label(RichText::new(footer_left).size(11.5).color(left_color));
                    if let Some(right) = range_str {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(right).size(11.5).color(pal.muted));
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
                                let track_segs = 64_usize;
                                let track_pts: Vec<Pos2> = (0..track_segs)
                                    .map(|i| {
                                        let a =
                                            std::f32::consts::TAU * (i as f32 / track_segs as f32);
                                        Pos2::new(c.x + radius * a.cos(), c.y + radius * a.sin())
                                    })
                                    .collect();
                                p.add(egui::Shape::closed_line(
                                    track_pts,
                                    Stroke::new(stroke_w, track_col),
                                ));
                                if dev.percent.is_some() && frac > 0.005 {
                                    let segs = ((frac * 64.0).ceil() as usize).max(6);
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
                                    let cap_r = (stroke_w * 0.5 - 0.35).max(1.0);
                                    if let Some(&first) = pts.first() {
                                        p.circle_filled(first, cap_r, ring_accent);
                                    }
                                    if let Some(&last) = pts.last() {
                                        p.circle_filled(last, cap_r, ring_accent);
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
                                    RichText::new(pct_str).size(20.0).strong().color(pct_color),
                                );

                                ui.add(
                                    egui::Label::new(
                                        RichText::new(dev.display_name())
                                            .size(13.5)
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
                                ui.label(RichText::new(sub).size(12.0).color(pal.muted));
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

    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_footer(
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
                            open_url(&update.url);
                        }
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

fn render_window_pill(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    label: &str,
    active: bool,
) -> egui::Response {
    let font = egui::FontId::proportional(10.5);
    let fg = if active { Color32::WHITE } else { pal.muted };
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, fg);
    let w = (galley.size().x + 10.0).max(26.0);
    let h = 18.0_f32;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());

    let bg = if active {
        pal.primary
    } else if resp.hovered() {
        pal.btn_hover
    } else {
        pal.btn_bg
    };
    let rad = CornerRadius::same(4);
    let p = ui.painter_at(rect);
    p.rect_filled(rect, rad, bg);
    if !active {
        p.rect_stroke(
            rect,
            rad,
            Stroke::new(1.0_f32, pal.border),
            egui::StrokeKind::Inside,
        );
    }
    let text_color = if active {
        Color32::WHITE
    } else if resp.hovered() {
        pal.text
    } else {
        pal.muted
    };
    p.galley(
        Pos2::new(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        text_color,
    );
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

pub(super) fn open_url(url: &str) {
    if !url.starts_with("https://") || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return;
    }
    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let verb: Vec<u16> = OsStr::new("open")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let target: Vec<u16> = OsStr::new(url)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            );
        }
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
