use super::icons::render_symbolic_rgba;
use super::{format_tray_device_label, format_tray_tooltip, TrayGlyph};
use crate::backend::DaemonBackend;
use crate::i18n;
use battmon_core::{DeviceBattery, DeviceCategory};
use ksni::{Category, Icon, MenuItem, Status, ToolTip, TrayMethods};
use std::sync::Arc;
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
        String::new()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        let snap = self.backend.snapshot();
        build_argb_icon(TrayGlyph::from_devices(&snap.devices))
    }

    fn icon_accessible_desc(&self) -> String {
        i18n::tray_accessible_desc(self.backend.config_snapshot().language).into()
    }

    fn x_ayatana_label(&self) -> String {
        let snap = self.backend.snapshot();
        let pcts: Vec<String> = snap
            .devices
            .iter()
            .filter(|d| !d.hidden && !d.sleeping)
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
        ToolTip {
            title: "WattPeek".into(),
            description: format_tray_tooltip(&snap.devices, snap.config.language),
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
        let lang = snap.config.language;
        let demo_active = snap.config.demo_mode;
        let hud_open = self.backend.is_hud_open();
        let main_hud_open = hud_open && !snap.config.mini_mode;
        let overlay_open = hud_open && snap.config.mini_mode;

        let mut items: Vec<MenuItem<Self>> = Vec::new();
        let visible_devs: Vec<&DeviceBattery> = snap
            .devices
            .iter()
            .filter(|d| !d.hidden && !d.sleeping)
            .collect();

        if visible_devs.is_empty() {
            items.push(
                StandardItem {
                    label: i18n::tray_no_devices_found(lang).into(),
                    icon_name: "battery-symbolic".into(),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
            );
        } else {
            for dev in visible_devs {
                items.push(
                    StandardItem {
                        label: format_tray_device_label(dev, lang),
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
                label: if main_hud_open {
                    i18n::tray_hide_to_tray(lang).into()
                } else {
                    i18n::tray_show_window(lang).into()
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
                label: if overlay_open {
                    i18n::tray_hide_overlay(lang).into()
                } else {
                    i18n::tray_show_overlay(lang).into()
                },
                activate: Box::new(|this: &mut Self| {
                    this.backend.toggle_overlay();
                }),
                ..Default::default()
            }
            .into(),
        );
        items.push(
            StandardItem {
                label: i18n::tray_refresh_now(lang).into(),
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
                    i18n::disable_demo_mode(lang).into()
                } else {
                    i18n::enable_demo_mode(lang).into()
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
                label: i18n::tray_exit(lang).into(),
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
