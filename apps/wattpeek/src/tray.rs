use crate::backend::DaemonBackend;
#[cfg(target_os = "linux")]
use battmon_core::ChargingState;
use battmon_core::{DeviceBattery, DeviceCategory};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq)]
enum TrayGlyph {
    Headphones,
    Earbuds,
    Mouse,
    Keyboard,
    Gamepad,
    Battery,
}

impl TrayGlyph {
    fn from_devices(devices: &[DeviceBattery]) -> Self {
        let visible: Vec<&DeviceBattery> = devices.iter().filter(|d| !d.hidden).collect();
        if let Some(audio) = visible
            .iter()
            .find(|d| matches!(d.category, DeviceCategory::Earbuds | DeviceCategory::Headphones))
        {
            return match audio.category {
                DeviceCategory::Earbuds => Self::Earbuds,
                _ => Self::Headphones,
            };
        }
        match visible.first().map(|d| d.category) {
            Some(DeviceCategory::Headphones) => Self::Headphones,
            Some(DeviceCategory::Earbuds) => Self::Earbuds,
            Some(DeviceCategory::Mouse) => Self::Mouse,
            Some(DeviceCategory::Keyboard) => Self::Keyboard,
            Some(DeviceCategory::Gamepad) => Self::Gamepad,
            _ => Self::Battery,
        }
    }
}

/// Renders a crisp 24x24 anti-aliased monochrome white symbolic icon in RGBA bytes.
fn render_symbolic_rgba(glyph: TrayGlyph) -> Vec<u8> {
    const N: usize = 24;
    let mut alpha = [0.0_f32; N * N];

    fn paint_ring(alpha: &mut [f32; N * N], cx: f32, cy: f32, r: f32, half_w: f32) {
        for y in 0..N {
            for x in 0..N {
                let d = (((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt() - r).abs()
                    - half_w;
                let cov = (0.75 - d).clamp(0.0, 1.0);
                let idx = y * N + x;
                alpha[idx] = alpha[idx].max(cov);
            }
        }
    }

    fn paint_disc(alpha: &mut [f32; N * N], cx: f32, cy: f32, r: f32) {
        for y in 0..N {
            for x in 0..N {
                let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt() - r;
                let cov = (0.75 - d).clamp(0.0, 1.0);
                let idx = y * N + x;
                alpha[idx] = alpha[idx].max(cov);
            }
        }
    }

    fn paint_seg(alpha: &mut [f32; N * N], x0: f32, y0: f32, x1: f32, y1: f32, half_w: f32) {
        let vx = x1 - x0;
        let vy = y1 - y0;
        let len2 = vx * vx + vy * vy;
        for y in 0..N {
            for x in 0..N {
                let px = x as f32;
                let py = y as f32;
                let t = if len2 > 1e-6 {
                    (((px - x0) * vx + (py - y0) * vy) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let dx = px - (x0 + t * vx);
                let dy = py - (y0 + t * vy);
                let d = (dx * dx + dy * dy).sqrt() - half_w;
                let cov = (0.75 - d).clamp(0.0, 1.0);
                let idx = y * N + x;
                alpha[idx] = alpha[idx].max(cov);
            }
        }
    }

    match glyph {
        TrayGlyph::Headphones => {
            let steps = 24;
            for i in 0..steps {
                let a0 = std::f32::consts::PI + (i as f32 / steps as f32) * std::f32::consts::PI;
                let a1 =
                    std::f32::consts::PI + ((i + 1) as f32 / steps as f32) * std::f32::consts::PI;
                paint_seg(
                    &mut alpha,
                    11.5 + 7.2 * a0.cos(),
                    11.8 + 7.2 * a0.sin(),
                    11.5 + 7.2 * a1.cos(),
                    11.8 + 7.2 * a1.sin(),
                    1.05,
                );
            }
            paint_seg(&mut alpha, 4.4, 12.2, 4.4, 17.5, 1.65);
            paint_seg(&mut alpha, 18.6, 12.2, 18.6, 17.5, 1.65);
        }
        TrayGlyph::Earbuds => {
            // Left TWS earbud: hollow capsule + outer tip + stem (matches HUD icon)
            paint_ring(&mut alpha, 7.4, 8.2, 2.7, 0.9);
            paint_disc(&mut alpha, 4.6, 7.9, 1.45);
            paint_seg(&mut alpha, 7.8, 10.9, 8.3, 18.6, 1.0);
            // Right TWS earbud: hollow capsule + outer tip + stem
            paint_ring(&mut alpha, 16.6, 8.2, 2.7, 0.9);
            paint_disc(&mut alpha, 19.4, 7.9, 1.45);
            paint_seg(&mut alpha, 16.2, 10.9, 15.7, 18.6, 1.0);
        }
        TrayGlyph::Mouse => {
            paint_seg(&mut alpha, 7.5, 7.5, 7.5, 16.5, 1.0);
            paint_seg(&mut alpha, 15.5, 7.5, 15.5, 16.5, 1.0);
            paint_seg(&mut alpha, 7.5, 7.5, 11.5, 4.2, 1.0);
            paint_seg(&mut alpha, 15.5, 7.5, 11.5, 4.2, 1.0);
            paint_seg(&mut alpha, 7.5, 16.5, 11.5, 19.5, 1.0);
            paint_seg(&mut alpha, 15.5, 16.5, 11.5, 19.5, 1.0);
            paint_seg(&mut alpha, 11.5, 7.0, 11.5, 10.5, 0.95);
        }
        TrayGlyph::Keyboard => {
            paint_seg(&mut alpha, 3.5, 7.0, 19.5, 7.0, 0.95);
            paint_seg(&mut alpha, 3.5, 16.5, 19.5, 16.5, 0.95);
            paint_seg(&mut alpha, 3.5, 7.0, 3.5, 16.5, 0.95);
            paint_seg(&mut alpha, 19.5, 7.0, 19.5, 16.5, 0.95);
            for kx in [7.0, 11.5, 16.0] {
                paint_disc(&mut alpha, kx, 10.5, 1.0);
            }
            paint_seg(&mut alpha, 7.5, 13.8, 15.5, 13.8, 0.95);
        }
        TrayGlyph::Gamepad => {
            paint_seg(&mut alpha, 4.0, 8.5, 19.0, 8.5, 1.0);
            paint_seg(&mut alpha, 4.0, 15.5, 19.0, 15.5, 1.0);
            paint_seg(&mut alpha, 4.0, 8.5, 3.2, 15.5, 1.0);
            paint_seg(&mut alpha, 19.0, 8.5, 19.8, 15.5, 1.0);
            paint_seg(&mut alpha, 6.8, 12.0, 9.8, 12.0, 0.9);
            paint_seg(&mut alpha, 8.3, 10.5, 8.3, 13.5, 0.9);
            paint_disc(&mut alpha, 15.0, 11.0, 1.0);
            paint_disc(&mut alpha, 16.8, 13.0, 1.0);
        }
        TrayGlyph::Battery => {
            paint_seg(&mut alpha, 9.5, 4.0, 13.5, 4.0, 1.0);
            paint_seg(&mut alpha, 7.0, 6.0, 16.0, 6.0, 1.0);
            paint_seg(&mut alpha, 7.0, 19.5, 16.0, 19.5, 1.0);
            paint_seg(&mut alpha, 7.0, 6.0, 7.0, 19.5, 1.0);
            paint_seg(&mut alpha, 16.0, 6.0, 16.0, 19.5, 1.0);
            paint_seg(&mut alpha, 9.8, 10.0, 13.2, 10.0, 1.3);
            paint_seg(&mut alpha, 9.8, 13.5, 13.2, 13.5, 1.3);
            paint_seg(&mut alpha, 9.8, 16.8, 13.2, 16.8, 1.3);
        }
    }

    let mut rgba = Vec::with_capacity(N * N * 4);
    for a in alpha {
        let byte_a = (a * 245.0).round() as u8;
        rgba.extend_from_slice(&[242, 244, 248, byte_a]);
    }
    rgba
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use ksni::{Category, Icon, MenuItem, Status, ToolTip, TrayMethods};
    use tracing::{info, warn};

    struct WattPeekTray {
        backend: Arc<DaemonBackend>,
    }

    fn gnome_symbolic_name(category: DeviceCategory) -> &'static str {
        match category {
            DeviceCategory::Headphones => "audio-headphones-symbolic",
            DeviceCategory::Earbuds => "audio-headphones-symbolic",
            DeviceCategory::Mouse => "input-mouse-symbolic",
            DeviceCategory::Keyboard => "input-keyboard-symbolic",
            DeviceCategory::Gamepad => "input-gaming-symbolic",
            DeviceCategory::Stylus => "input-tablet-symbolic",
            DeviceCategory::Other => "battery-symbolic",
        }
    }

    fn build_argb_icon(glyph: TrayGlyph) -> Vec<Icon> {
        let mut data = render_symbolic_rgba(glyph);
        for px in data.as_chunks_mut::<4>().0 {
            px.rotate_right(1);
        }
        vec![Icon {
            width: 24,
            height: 24,
            data,
        }]
    }

    impl ksni::Tray for WattPeekTray {
        fn id(&self) -> String {
            "wattpeek".into()
        }

        fn category(&self) -> Category {
            Category::Hardware
        }

        fn status(&self) -> Status {
            Status::Active
        }

        fn title(&self) -> String {
            "WattPeek".into()
        }

        fn icon_name(&self) -> String {
            // Leave empty so GNOME AppIndicator renders our custom `icon_pixmap` 1:1 with the HUD icons.
            String::new()
        }

        fn icon_pixmap(&self) -> Vec<Icon> {
            let snap = self.backend.snapshot();
            build_argb_icon(TrayGlyph::from_devices(&snap.devices))
        }

        fn icon_accessible_desc(&self) -> String {
            "WattPeek — заряд беспроводных устройств".into()
        }

        fn x_ayatana_label(&self) -> String {
            let snap = self.backend.snapshot();
            let pcts: Vec<String> = snap
                .devices
                .iter()
                .filter(|d| !d.hidden)
                .filter_map(|d| d.percent.map(|p| format!("{p}%")))
                .take(2)
                .collect();
            pcts.join(" · ")
        }

        fn x_ayatana_label_guide(&self) -> String {
            "100% · 100%".into()
        }

        fn tool_tip(&self) -> ToolTip {
            let snap = self.backend.snapshot();
            let visible: Vec<_> = snap.devices.iter().filter(|d| !d.hidden).take(4).collect();
            let description = if visible.is_empty() {
                "Нет активных устройств".to_string()
            } else {
                visible
                    .iter()
                    .map(|d| match d.percent {
                        Some(p) => format!("{}: {}%", d.display_name(), p),
                        None => format!("{}: --%", d.display_name()),
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            ToolTip {
                title: "WattPeek".into(),
                description,
                icon_name: self.icon_name(),
                icon_pixmap: self.icon_pixmap(),
            }
        }

        fn activate(&mut self, _x: i32, _y: i32) {
            self.backend.toggle_hud();
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            use ksni::menu::StandardItem;
            let snap = self.backend.snapshot();
            let demo_active = snap.config.demo_mode;
            let hud_open = self.backend.is_hud_open();

            let mut items: Vec<MenuItem<Self>> = Vec::new();
            let visible_devs: Vec<&DeviceBattery> =
                snap.devices.iter().filter(|d| !d.hidden).collect();

            if visible_devs.is_empty() {
                items.push(
                    StandardItem {
                        label: "Устройства не найдены".into(),
                        icon_name: "battery-symbolic".into(),
                        enabled: false,
                        ..Default::default()
                    }
                    .into(),
                );
            } else {
                for dev in visible_devs {
                    let pct = dev
                        .percent
                        .map(|p| format!("{p}%"))
                        .unwrap_or_else(|| "--%".into());
                    let suffix = if dev.charging == ChargingState::Charging {
                        " · заряжается".to_string()
                    } else if !dev.sub_batteries.is_empty() {
                        let sub = dev
                            .sub_batteries
                            .iter()
                            .map(|s| format!("{} {}%", s.label, s.percent))
                            .collect::<Vec<_>>()
                            .join(" ");
                        format!(" ({sub})")
                    } else {
                        String::new()
                    };
                    items.push(
                        StandardItem {
                            label: format!("{} — {pct}{suffix}", dev.display_name()),
                            icon_name: gnome_symbolic_name(dev.category).into(),
                            activate: Box::new(|this: &mut Self| {
                                this.backend.show_hud();
                            }),
                            ..Default::default()
                        }
                        .into(),
                    );
                }
            }

            items.push(MenuItem::Separator);

            items.push(
                StandardItem {
                    label: if hud_open {
                        "Скрыть в трей".into()
                    } else {
                        "Показать окно".into()
                    },
                    activate: Box::new(|this: &mut Self| {
                        this.backend.toggle_hud();
                    }),
                    ..Default::default()
                }
                .into(),
            );
            items.push(
                StandardItem {
                    label: "Обновить сейчас".into(),
                    activate: Box::new(|this: &mut Self| {
                        this.backend.trigger_refresh();
                    }),
                    ..Default::default()
                }
                .into(),
            );
            items.push(
                StandardItem {
                    label: if demo_active {
                        "Выключить демо-режим".into()
                    } else {
                        "Включить демо-режим".into()
                    },
                    activate: Box::new(|this: &mut Self| {
                        this.backend.update_config(|c| c.demo_mode = !c.demo_mode);
                    }),
                    ..Default::default()
                }
                .into(),
            );
            items.push(MenuItem::Separator);
            items.push(
                StandardItem {
                    label: "Выход".into(),
                    icon_name: "application-exit".into(),
                    activate: Box::new(|this: &mut Self| {
                        this.backend.quit_all();
                    }),
                    ..Default::default()
                }
                .into(),
            );

            items
        }
    }

    pub fn spawn_tray(backend: Arc<DaemonBackend>) {
        tokio::spawn(async move {
            let tray = WattPeekTray {
                backend: backend.clone(),
            };
            match tray.spawn().await {
                Ok(handle) => {
                    info!("Linux StatusNotifier tray registered");
                    loop {
                        tokio::select! {
                            _ = backend.wait_tray_wake() => {}
                            _ = tokio::time::sleep(std::time::Duration::from_secs(10)) => {}
                        }
                        if handle.is_closed() {
                            break;
                        }
                        let _ = handle.update(|_| {}).await;
                    }
                }
                Err(err) => {
                    warn!("StatusNotifier tray unavailable: {err}");
                }
            }
        });
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, TranslateMessage, MSG,
    };

    pub fn spawn_tray(backend: Arc<DaemonBackend>) {
        std::thread::spawn(move || {
            let b_menu = backend.clone();
            MenuEvent::set_event_handler(Some(move |ev: MenuEvent| match ev.id.0.as_str() {
                "toggle" => b_menu.toggle_hud(),
                "refresh" => b_menu.trigger_refresh(),
                "demo" => b_menu.update_config(|c| c.demo_mode = !c.demo_mode),
                "quit" => b_menu.quit_all(),
                _ => {}
            }));

            let b_click = backend.clone();
            TrayIconEvent::set_event_handler(Some(move |ev: TrayIconEvent| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = ev
                {
                    b_click.toggle_hud();
                }
            }));

            let menu = Menu::new();
            let show = MenuItem::with_id("toggle", "Показать / Скрыть окно", true, None);
            let refresh = MenuItem::with_id("refresh", "Обновить сейчас", true, None);
            let demo = MenuItem::with_id("demo", "Переключить демо-режим", true, None);
            let quit = MenuItem::with_id("quit", "Выход", true, None);
            let _ = menu.append_items(&[&show, &refresh, &demo, &quit]);

            let snap = backend.snapshot();
            let rgba = render_symbolic_rgba(TrayGlyph::from_devices(&snap.devices));
            let mut builder = TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_tooltip("WattPeek");
            if let Ok(icon) = Icon::from_rgba(rgba, 24, 24) {
                builder = builder.with_icon(icon);
            }
            let _tray = builder.build();

            unsafe {
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        });
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod platform {
    use super::*;
    pub fn spawn_tray(_backend: Arc<DaemonBackend>) {}
}

pub use platform::spawn_tray;
