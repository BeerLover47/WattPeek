use super::icons::{draw_category_icon_scaled, HeaderIcon};
use super::theme::{level_color, LayoutStyle, ThemePalette};
use super::widgets::header_icon_button;
use super::WattPeekApp;
use crate::i18n;
use battmon_core::{AppConfig, ChargingState, DeviceBattery, OverlayPosition};
use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, Margin, Pos2, RichText, Sense, Stroke, Vec2,
    ViewportCommand,
};

#[cfg(target_os = "windows")]
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: *mut std::ffi::c_void,
        dwattribute: u32,
        pvattribute: *const std::ffi::c_void,
        cbattribute: u32,
    ) -> i32;
}

#[cfg(target_os = "windows")]
pub(super) fn apply_win32_window_mode(
    topmost: bool,
    click_through: bool,
    focus: bool,
    alpha: u8,
) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetWindowLongPtrW, SetForegroundWindow, SetLayeredWindowAttributes,
        SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_NOTOPMOST, HWND_TOPMOST,
        LWA_ALPHA, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
        SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    };
    let title: Vec<u16> = "WattPeek\0".encode_utf16().collect();
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if hwnd.is_null() {
            return;
        }
        let corner_pref: u32 = 2; // DWMWCP_ROUND
        let _ = DwmSetWindowAttribute(
            hwnd,
            33, // DWMWA_WINDOW_CORNER_PREFERENCE
            (&corner_pref as *const u32).cast::<std::ffi::c_void>(),
            std::mem::size_of::<u32>() as u32,
        );
        let cur_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let mut ex = cur_ex;
        if topmost {
            ex &= !WS_EX_APPWINDOW;
            ex |= WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
            if click_through {
                ex |= WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
            } else {
                ex &= !(WS_EX_TRANSPARENT | WS_EX_NOACTIVATE);
            }
        } else {
            ex &= !(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE);
            ex |= WS_EX_APPWINDOW;
        }
        if alpha < 255 || click_through {
            ex |= WS_EX_LAYERED;
        }

        let taskbar_mask = WS_EX_TOOLWINDOW | WS_EX_APPWINDOW;
        let taskbar_changed = (cur_ex & taskbar_mask) != (ex & taskbar_mask);

        if taskbar_changed {
            ShowWindow(hwnd, SW_HIDE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex as isize);
            if (ex & WS_EX_LAYERED) != 0 {
                SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
            }
            ShowWindow(hwnd, if focus { SW_SHOW } else { SW_SHOWNOACTIVATE });
        } else {
            if ex != cur_ex {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex as isize);
            }
            if (ex & WS_EX_LAYERED) != 0 {
                SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
            }
        }

        let insert_after = if topmost {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        let flags = SWP_NOMOVE
            | SWP_NOSIZE
            | SWP_FRAMECHANGED
            | SWP_SHOWWINDOW
            | if focus { 0 } else { SWP_NOACTIVATE };
        SetWindowPos(hwnd, insert_after, 0, 0, 0, 0, flags);
        if focus {
            SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub(super) fn apply_win32_window_mode(
    _topmost: bool,
    _click_through: bool,
    _focus: bool,
    _alpha: u8,
) {
}

impl WattPeekApp {
    fn clamp_overlay_pos(ctx: &egui::Context, pos: Pos2, width: f32, height: f32) -> Pos2 {
        let mon = ctx
            .input(|i| i.viewport().monitor_size)
            .unwrap_or(Vec2::new(1920.0, 1080.0));
        let margin = 8.0_f32;
        let max_x = (mon.x - width - margin).max(margin);
        let max_y = (mon.y - height - margin).max(margin);
        Pos2::new(pos.x.clamp(margin, max_x), pos.y.clamp(margin, max_y))
    }

    fn compute_preset_pos(
        ctx: &egui::Context,
        preset: OverlayPosition,
        width: f32,
        height: f32,
        custom: Option<[f32; 2]>,
    ) -> Option<Pos2> {
        if preset == OverlayPosition::Custom {
            return custom
                .map(|[x, y]| Self::clamp_overlay_pos(ctx, Pos2::new(x, y), width, height));
        }
        let mon = ctx
            .input(|i| i.viewport().monitor_size)
            .unwrap_or(Vec2::new(1920.0, 1080.0));
        let margin_x = 16.0_f32;
        let margin_top = 14.0_f32;
        let margin_bottom = 58.0_f32;
        let x = match preset {
            OverlayPosition::TopLeft | OverlayPosition::BottomLeft => margin_x,
            OverlayPosition::TopCenter | OverlayPosition::BottomCenter => {
                ((mon.x - width) * 0.5).max(margin_x)
            }
            OverlayPosition::TopRight | OverlayPosition::BottomRight => {
                (mon.x - width - margin_x).max(margin_x)
            }
            OverlayPosition::Custom => margin_x,
        };
        let y = match preset {
            OverlayPosition::TopLeft | OverlayPosition::TopCenter | OverlayPosition::TopRight => {
                margin_top
            }
            OverlayPosition::BottomLeft
            | OverlayPosition::BottomCenter
            | OverlayPosition::BottomRight => (mon.y - height - margin_bottom).max(margin_top),
            OverlayPosition::Custom => margin_top,
        };
        Some(Pos2::new(x, y))
    }

    pub(super) fn enter_mini_mode(
        &mut self,
        ctx: &egui::Context,
        cfg: &AppConfig,
        repositioning: bool,
    ) {
        self.saved_hud_pos = ctx.input(|i| i.viewport().outer_rect.map(|r| r.min));
        self.mini_mode = true;
        self.mini_repositioning = repositioning;
        self.pending_passthrough_frames = if repositioning { 0 } else { 3 };
        self.last_applied_preset = None;
        self.show_settings = false;
        self.show_close_modal = false;
        ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(false));
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(Vec2::new(120.0, 36.0)));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(
            self.last_mini_width,
            crate::MINI_HEIGHT,
        )));
        if let Some(pos) = Self::compute_preset_pos(
            ctx,
            cfg.mini_position,
            self.last_mini_width,
            crate::MINI_HEIGHT,
            cfg.mini_pos.or(self.last_saved_mini_pos),
        ) {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
            self.last_applied_preset = Some(cfg.mini_position);
        }
        if repositioning {
            apply_win32_window_mode(true, false, true, 235);
        } else {
            apply_win32_window_mode(true, false, false, 172);
        }
        ctx.request_repaint();
        self.client.update_config(|c| c.mini_mode = true);
    }

    pub(super) fn lock_mini_position(&mut self, ctx: &egui::Context) {
        if let Some(pos) = ctx.input(|i| i.viewport().outer_rect.map(|r| r.min)) {
            let clamped =
                Self::clamp_overlay_pos(ctx, pos, self.last_mini_width, crate::MINI_HEIGHT);
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(clamped));
            let saved = [clamped.x, clamped.y];
            self.last_saved_mini_pos = Some(saved);
            self.client.update_config(|c| {
                c.mini_position = OverlayPosition::Custom;
                c.mini_pos = Some(saved);
            });
        }
        self.mini_repositioning = false;
        self.pending_passthrough_frames = 2;
        self.last_applied_preset = Some(OverlayPosition::Custom);
        ctx.request_repaint();
    }

    pub(super) fn exit_mini_mode(&mut self, ctx: &egui::Context) {
        if self.mini_repositioning {
            if let Some(pos) = ctx.input(|i| i.viewport().outer_rect.map(|r| r.min)) {
                let clamped =
                    Self::clamp_overlay_pos(ctx, pos, self.last_mini_width, crate::MINI_HEIGHT);
                let saved = [clamped.x, clamped.y];
                self.last_saved_mini_pos = Some(saved);
                self.client.update_config(|c| {
                    c.mini_mode = false;
                    c.mini_pos = Some(saved);
                });
            } else {
                self.client.update_config(|c| c.mini_mode = false);
            }
        } else {
            self.client.update_config(|c| c.mini_mode = false);
        }
        self.mini_mode = false;
        self.mini_repositioning = false;
        self.pending_passthrough_frames = 0;
        ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(false));
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
        let mon = ctx
            .input(|i| i.viewport().monitor_size)
            .unwrap_or(Vec2::new(1920.0, 1080.0));
        let safe_pos = match self.saved_hud_pos {
            Some(pos) => Pos2::new(
                pos.x.clamp(20.0, (mon.x - crate::HUD_WIDTH - 20.0).max(20.0)),
                pos.y.clamp(20.0, (mon.y - crate::HUD_HEIGHT - 60.0).max(20.0)),
            ),
            None => Pos2::new(
                ((mon.x - crate::HUD_WIDTH) * 0.5).max(20.0),
                ((mon.y - crate::HUD_HEIGHT) * 0.5).max(20.0),
            ),
        };
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(safe_pos));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(
            crate::HUD_WIDTH,
            crate::HUD_HEIGHT,
        )));
        apply_win32_window_mode(false, false, true, 255);
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }

    pub(super) fn render_mini_bar(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
        style: LayoutStyle,
        cfg: &AppConfig,
        devices: &[DeviceBattery],
    ) {
        let lang = cfg.language;
        let visible: Vec<&DeviceBattery> = devices
            .iter()
            .filter(|d| !d.hidden && !d.sleeping)
            .collect();
        let shown = visible.len().min(5);
        let extra = visible.len().saturating_sub(5);

        let lock_btn_w = if self.mini_repositioning { 28.0 } else { 0.0 };
        let target_w = if shown == 0 {
            crate::MINI_MIN_WIDTH + lock_btn_w
        } else {
            let extra_w = if extra > 0 { 22.0 } else { 0.0 };
            let seps_w = shown.saturating_sub(1) as f32 * 13.0;
            (26.0 + shown as f32 * 54.0 + seps_w + extra_w + lock_btn_w)
                .clamp(crate::MINI_MIN_WIDTH, crate::MINI_MAX_WIDTH)
        };

        let actual_size = ctx.screen_rect().size();
        let size_mismatch = (actual_size.y - crate::MINI_HEIGHT).abs() > 2.0
            || (actual_size.x - target_w).abs() > 2.0;
        let size_changed = (target_w - self.last_mini_width).abs() > 1.0 || size_mismatch;
        if size_changed {
            self.last_mini_width = target_w;
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(Vec2::new(120.0, 36.0)));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(
                target_w,
                crate::MINI_HEIGHT,
            )));
            ctx.request_repaint();
        }

        // Apply Win32 HWND_TOPMOST + MousePassthrough AFTER Windows has finished resizing the window.
        if self.pending_passthrough_frames > 0 {
            self.pending_passthrough_frames -= 1;
            if self.pending_passthrough_frames == 0 && !self.mini_repositioning {
                ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(true));
                apply_win32_window_mode(true, true, false, 172);
                self.last_topmost_refresh = ctx.input(|i| i.time);
            } else {
                ctx.request_repaint();
            }
        } else if !self.mini_repositioning {
            let now = ctx.input(|i| i.time);
            if now - self.last_topmost_refresh >= 1.0 {
                apply_win32_window_mode(true, true, false, 172);
                self.last_topmost_refresh = now;
            }
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }

        // If user released the mouse while repositioning with the overlay partly off-screen,
        // snap it cleanly back inside the monitor bounds.
        if self.mini_repositioning && !ctx.input(|i| i.pointer.any_down()) {
            if let Some(pos) = ctx.input(|i| i.viewport().outer_rect.map(|r| r.min)) {
                let clamped = Self::clamp_overlay_pos(ctx, pos, target_w, crate::MINI_HEIGHT);
                if (clamped.x - pos.x).abs() > 0.5 || (clamped.y - pos.y).abs() > 0.5 {
                    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(clamped));
                }
            }
        }

        // Keep preset-anchored overlay snapped cleanly to its corner/edge when size or preset changes.
        if !self.mini_repositioning
            && (size_changed || self.last_applied_preset != Some(cfg.mini_position))
        {
            if let Some(pos) = Self::compute_preset_pos(
                ctx,
                cfg.mini_position,
                target_w,
                crate::MINI_HEIGHT,
                cfg.mini_pos.or(self.last_saved_mini_pos),
            ) {
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
                self.last_applied_preset = Some(cfg.mini_position);
            }
        }

        let border_stroke = if self.mini_repositioning {
            Stroke::new(1.5_f32, pal.primary)
        } else {
            Stroke::new(1.0_f32, pal.border)
        };

        let frame = Frame::NONE
            .fill(pal.shell)
            .stroke(border_stroke)
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(10, 6));

        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            if self.mini_repositioning {
                let drag_resp = ui.interact(
                    ui.max_rect(),
                    egui::Id::new("mini_bar_drag"),
                    Sense::drag(),
                );
                if drag_resp.drag_started() {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
            }

            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                if visible.is_empty() {
                    ui.label(
                        RichText::new(i18n::mini_empty(lang))
                            .size(11.5)
                            .color(pal.muted),
                    );
                } else {
                    for (idx, dev) in visible.iter().take(5).enumerate() {
                        if idx > 0 {
                            let (sep_rect, _) =
                                ui.allocate_exact_size(Vec2::new(1.0, 14.0), Sense::hover());
                            ui.painter().rect_filled(
                                sep_rect,
                                CornerRadius::ZERO,
                                Color32::from_rgba_unmultiplied(
                                    pal.border.r(),
                                    pal.border.g(),
                                    pal.border.b(),
                                    180,
                                ),
                            );
                        }

                        let accent = level_color(dev.percent, dev.charging, pal.is_light);
                        let icon_col = if dev.percent.is_some() {
                            pal.text
                        } else {
                            pal.muted
                        };

                        ui.horizontal_centered(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let (icon_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                            draw_category_icon_scaled(
                                ui.painter(),
                                icon_rect,
                                dev.category,
                                icon_col,
                                pal.shell,
                                0.72_f32,
                            );

                            let pct_text = match dev.percent {
                                Some(v) if dev.charging == ChargingState::Charging => {
                                    format!("{v}%⚡")
                                }
                                Some(v) => format!("{v}%"),
                                None => "--%".to_string(),
                            };
                            ui.label(
                                RichText::new(pct_text)
                                    .size(12.5)
                                    .strong()
                                    .color(accent),
                            );
                        });
                    }
                    if extra > 0 {
                        ui.label(
                            RichText::new(format!("+{extra}"))
                                .size(10.5)
                                .color(pal.muted),
                        );
                    }
                }

                if self.mini_repositioning {
                    let lock_style = LayoutStyle {
                        icon_btn_size: 22.0,
                        btn_height: 22.0,
                        ..style
                    };
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if header_icon_button(
                            ui,
                            pal,
                            lock_style,
                            HeaderIcon::Check,
                            true,
                            i18n::overlay_lock_tooltip(lang),
                        )
                        .clicked()
                        {
                            self.lock_mini_position(ctx);
                        }
                    });
                }
            });
        });
    }
}
