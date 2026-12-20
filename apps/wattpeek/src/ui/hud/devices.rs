use crate::i18n;
use crate::ipc::ClientMsg;
use crate::ui::icons::draw_category_icon_scaled;
use crate::ui::theme::{level_color, LayoutStyle, ThemePalette};
use crate::ui::widgets::{action_pill_button, draw_sparkline_interactive, ButtonColors};
use crate::ui::{RenameModalState, WattPeekApp};
use battmon_core::{AppConfig, ChargingState, DeviceBattery, DeviceCategory};
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Frame, Layout, Margin, Pos2, Rect, RichText,
    Sense, Stroke, Vec2,
};

impl WattPeekApp {
    pub(in crate::ui) fn render_device_list(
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
                            let pct_col = level_color(
                                dev.percent,
                                dev.charging,
                                cfg.low_threshold,
                                pal.is_light,
                            );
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
        let accent = level_color(dev.percent, dev.charging, cfg.low_threshold, pal.is_light);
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

        self.attach_device_context_menu(&resp, pal, cfg, dev);
    }

    fn attach_device_context_menu(
        &mut self,
        resp: &egui::Response,
        pal: &ThemePalette,
        cfg: &AppConfig,
        dev: &DeviceBattery,
    ) {
        let lang = cfg.language;
        let type_open_id = egui::Id::new(("ctx_device_type_open", &dev.id));
        if resp.secondary_clicked() {
            resp.ctx.data_mut(|d| d.insert_temp(type_open_id, false));
        }

        resp.context_menu(|ui| {
            ui.set_min_width(236.0);
            ui.spacing_mut().item_spacing.y = 2.0;

            let shown_in_widgets = !cfg.hidden_in_widgets.contains(&dev.id);
            if menu_toggle_row(ui, pal, i18n::ctx_show_in_widgets(lang), shown_in_widgets).clicked()
            {
                let id = dev.id.clone();
                self.client.update_config(|c| {
                    if !c.hidden_in_widgets.remove(&id) {
                        c.hidden_in_widgets.insert(id);
                    }
                });
            }

            if menu_action_row(ui, pal, i18n::ctx_rename_device(lang)).clicked() {
                let draft = cfg
                    .device_aliases
                    .get(&dev.id)
                    .cloned()
                    .unwrap_or_else(|| dev.display_name().to_string());
                self.rename_modal = Some(RenameModalState {
                    device_id: dev.id.clone(),
                    draft,
                    focus_requested: true,
                });
                ui.close_menu();
            }

            if menu_action_row(ui, pal, i18n::ctx_hide_device(lang)).clicked() {
                let id = dev.id.clone();
                self.client.update_config(|c| {
                    c.hidden_devices.insert(id);
                });
                ui.close_menu();
            }

            ui.separator();

            let type_open = ui
                .ctx()
                .data(|d| d.get_temp::<bool>(type_open_id))
                .unwrap_or(false);
            if menu_disclosure_row(ui, pal, i18n::ctx_device_type(lang), type_open).clicked() {
                ui.ctx()
                    .data_mut(|d| d.insert_temp(type_open_id, !type_open));
            }

            if type_open {
                ui.add_space(2.0);
                let is_auto = !cfg.device_categories.contains_key(&dev.id);
                if menu_radio_row(ui, pal, i18n::ctx_type_auto(lang), is_auto, 8.0).clicked() {
                    let id = dev.id.clone();
                    self.client.update_config(|c| {
                        c.device_categories.remove(&id);
                    });
                    ui.ctx().data_mut(|d| d.insert_temp(type_open_id, false));
                    ui.close_menu();
                }
                for cat in DeviceCategory::ALL {
                    let selected = cfg.device_categories.get(&dev.id) == Some(&cat);
                    if menu_radio_row(
                        ui,
                        pal,
                        i18n::category_picker_label(cat, lang),
                        selected,
                        8.0,
                    )
                    .clicked()
                    {
                        let id = dev.id.clone();
                        self.client.update_config(|c| {
                            c.device_categories.insert(id, cat);
                        });
                        ui.ctx().data_mut(|d| d.insert_temp(type_open_id, false));
                        ui.close_menu();
                    }
                }
            }
        });
    }

    pub(in crate::ui) fn render_rename_modal(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
        style: LayoutStyle,
        cfg: &AppConfig,
    ) {
        let Some(mut state) = self.rename_modal.take() else {
            return;
        };
        let lang = cfg.language;
        let screen = ctx.screen_rect();
        let mut close = false;
        let mut save = false;
        let mut reset = false;

        egui::Area::new(egui::Id::new("rename_device_modal"))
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

                let modal_w = (screen.width() - 32.0).clamp(240.0, 300.0);
                let modal_rect =
                    Rect::from_center_size(full_rect.center(), Vec2::new(modal_w, 148.0));

                if backdrop_resp.clicked() {
                    if let Some(pos) = backdrop_resp.interact_pointer_pos() {
                        if !modal_rect.contains(pos) {
                            close = true;
                            return;
                        }
                    }
                }

                ui.scope_builder(egui::UiBuilder::new().max_rect(modal_rect), |ui| {
                    Frame::NONE
                        .fill(pal.card_hover)
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .corner_radius(CornerRadius::same(style.panel_radius.max(4)))
                        .inner_margin(Margin::symmetric(16, 14))
                        .show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new(i18n::rename_modal_title(lang))
                                        .size(14.5)
                                        .strong()
                                        .color(pal.text),
                                );
                            });
                            ui.add_space(10.0);

                            let edit_resp = ui.add(
                                egui::TextEdit::singleline(&mut state.draft)
                                    .char_limit(64)
                                    .hint_text(i18n::rename_modal_placeholder(lang))
                                    .desired_width(f32::INFINITY),
                            );
                            if state.focus_requested {
                                edit_resp.request_focus();
                                state.focus_requested = false;
                            }
                            if (edit_resp.has_focus() || edit_resp.lost_focus())
                                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                            {
                                save = true;
                                close = true;
                            }

                            ui.add_space(12.0);
                            ui.columns(3, |cols| {
                                let w0 = cols[0].available_width();
                                if action_pill_button(
                                    &mut cols[0],
                                    style,
                                    i18n::rename_save(lang),
                                    ButtonColors::primary(pal),
                                    Some(w0),
                                )
                                .clicked()
                                {
                                    save = true;
                                    close = true;
                                }

                                let w1 = cols[1].available_width();
                                if action_pill_button(
                                    &mut cols[1],
                                    style,
                                    i18n::rename_reset(lang),
                                    ButtonColors::neutral(pal),
                                    Some(w1),
                                )
                                .clicked()
                                {
                                    reset = true;
                                    close = true;
                                }

                                let w2 = cols[2].available_width();
                                if action_pill_button(
                                    &mut cols[2],
                                    style,
                                    i18n::rename_cancel(lang),
                                    ButtonColors::neutral(pal),
                                    Some(w2),
                                )
                                .clicked()
                                {
                                    close = true;
                                }
                            });
                        });
                });
            });

        if save {
            let id = state.device_id.clone();
            let trimmed = state.draft.trim().to_string();
            self.client.update_config(|c| {
                if trimmed.is_empty() {
                    c.device_aliases.remove(&id);
                } else {
                    c.device_aliases.insert(id, trimmed);
                }
            });
        } else if reset {
            let id = state.device_id.clone();
            self.client.update_config(|c| {
                c.device_aliases.remove(&id);
            });
        }

        if !close {
            self.rename_modal = Some(state);
        }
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

fn menu_action_row(ui: &mut egui::Ui, pal: &ThemePalette, label: &str) -> egui::Response {
    let font = egui::FontId::proportional(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, Color32::PLACEHOLDER);
    let min_w = galley.size().x + 16.0;
    let w = ui.available_width().max(min_w);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
    let p = ui.painter_at(rect);

    if resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(4), pal.btn_hover);
    }

    p.galley(
        Pos2::new(rect.left() + 8.0, rect.center().y - galley.size().y * 0.5),
        galley,
        pal.text,
    );

    resp.on_hover_cursor(CursorIcon::PointingHand)
}

fn menu_toggle_row(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    label: &str,
    checked: bool,
) -> egui::Response {
    let font = egui::FontId::proportional(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, Color32::PLACEHOLDER);
    let toggle_w = 26.0_f32;
    let toggle_h = 14.0_f32;
    let min_w = galley.size().x + toggle_w + 28.0;
    let w = ui.available_width().max(min_w);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
    let p = ui.painter_at(rect);

    if resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(4), pal.btn_hover);
    }

    let text_color = if checked || resp.hovered() {
        pal.text
    } else {
        pal.muted
    };
    p.galley(
        Pos2::new(rect.left() + 8.0, rect.center().y - galley.size().y * 0.5),
        galley,
        text_color,
    );

    let track = Rect::from_min_size(
        Pos2::new(
            rect.right() - 8.0 - toggle_w,
            rect.center().y - toggle_h * 0.5,
        ),
        Vec2::new(toggle_w, toggle_h),
    );
    let track_rad = CornerRadius::same((toggle_h * 0.5) as u8);
    if checked {
        p.rect_filled(track, track_rad, pal.primary);
    } else {
        p.rect_filled(track, track_rad, pal.bar_track);
        p.rect_stroke(
            track,
            track_rad,
            Stroke::new(1.0_f32, pal.border),
            egui::StrokeKind::Inside,
        );
    }

    let knob_x = if checked {
        track.right() - toggle_h * 0.5
    } else {
        track.left() + toggle_h * 0.5
    };
    let knob_color = if checked {
        Color32::WHITE
    } else if pal.is_light {
        Color32::from_rgb(100, 116, 139)
    } else {
        Color32::from_rgb(203, 213, 225)
    };
    p.circle_filled(Pos2::new(knob_x, track.center().y), 4.6_f32, knob_color);

    resp.on_hover_cursor(CursorIcon::PointingHand)
}

fn menu_disclosure_row(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    label: &str,
    open: bool,
) -> egui::Response {
    let font = egui::FontId::proportional(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, Color32::PLACEHOLDER);
    let min_w = galley.size().x + 32.0;
    let w = ui.available_width().max(min_w);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
    let p = ui.painter_at(rect);

    if resp.hovered() || open {
        p.rect_filled(rect, CornerRadius::same(4), pal.btn_hover);
    }

    p.galley(
        Pos2::new(rect.left() + 8.0, rect.center().y - galley.size().y * 0.5),
        galley,
        pal.text,
    );

    let cx = rect.right() - 12.0;
    let cy = rect.center().y;
    let chev_col = if open || resp.hovered() {
        pal.text
    } else {
        pal.muted
    };
    let stroke = Stroke::new(1.5_f32, chev_col);
    if open {
        p.line_segment(
            [Pos2::new(cx - 3.5, cy - 1.5), Pos2::new(cx, cy + 2.0)],
            stroke,
        );
        p.line_segment(
            [Pos2::new(cx, cy + 2.0), Pos2::new(cx + 3.5, cy - 1.5)],
            stroke,
        );
    } else {
        p.line_segment(
            [Pos2::new(cx - 1.5, cy - 3.5), Pos2::new(cx + 2.0, cy)],
            stroke,
        );
        p.line_segment(
            [Pos2::new(cx + 2.0, cy), Pos2::new(cx - 1.5, cy + 3.5)],
            stroke,
        );
    }

    resp.on_hover_cursor(CursorIcon::PointingHand)
}

fn menu_radio_row(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    label: &str,
    selected: bool,
    indent: f32,
) -> egui::Response {
    let font = egui::FontId::proportional(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, Color32::PLACEHOLDER);
    let min_w = galley.size().x + 32.0 + indent;
    let w = ui.available_width().max(min_w);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
    let p = ui.painter_at(rect);

    if resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(4), pal.btn_hover);
    }

    let dot_center = Pos2::new(rect.left() + 12.0 + indent, rect.center().y);
    let ring_col = if selected { pal.primary } else { pal.muted };
    p.circle_stroke(dot_center, 4.8_f32, Stroke::new(1.2_f32, ring_col));
    if selected {
        p.circle_filled(dot_center, 2.5_f32, pal.primary);
    }

    let text_color = if selected || resp.hovered() {
        pal.text
    } else {
        pal.muted
    };
    p.galley(
        Pos2::new(
            rect.left() + 24.0 + indent,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        text_color,
    );

    resp.on_hover_cursor(CursorIcon::PointingHand)
}
