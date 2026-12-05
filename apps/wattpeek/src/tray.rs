use crate::backend::DaemonBackend;
use crate::i18n;
use battmon_core::{AppConfig, ChargingState, DeviceBattery, DeviceCategory, UiLanguage};
use std::sync::Arc;

/// Builds the tray tooltip description used on Linux StatusNotifier.
#[cfg_attr(target_os = "windows", allow(dead_code))]
fn format_tray_tooltip(devices: &[DeviceBattery], lang: UiLanguage) -> String {
    let visible: Vec<_> = devices
        .iter()
        .filter(|d| !d.hidden && !d.sleeping)
        .take(4)
        .collect();
    if visible.is_empty() {
        return i18n::tray_no_active_devices(lang).to_string();
    }
    visible
        .iter()
        .map(|d| match d.percent {
            Some(p) => format!("{}: {}%", d.display_name(), p),
            None => format!("{}: --%", d.display_name()),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn shorten_name_chars(name: &str, max_chars: usize) -> String {
    let chars: Vec<char> = name.trim().chars().collect();
    if chars.len() <= max_chars {
        return chars.into_iter().collect();
    }
    if max_chars <= 1 {
        return chars.into_iter().take(max_chars).collect();
    }
    let mut out: String = chars.into_iter().take(max_chars - 1).collect();
    out.push('…');
    out
}

/// Formats a Windows tray tooltip strictly within the 63-char legacy `szTip` cap so percentages are never clipped.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn format_win_tooltip(devices: &[DeviceBattery], lang: UiLanguage) -> String {
    const MAX_TIP_UNITS: usize = 63;
    let visible: Vec<&DeviceBattery> = devices
        .iter()
        .filter(|d| !d.hidden && !d.sleeping)
        .take(3)
        .collect();
    if visible.is_empty() {
        return format!("WattPeek · {}", i18n::tray_no_active_devices(lang));
    }

    let pcts: Vec<String> = visible
        .iter()
        .map(|d| match d.percent {
            Some(p) => format!("{p}%"),
            None => "--%".into(),
        })
        .collect();

    let sep_len = visible.len().saturating_sub(1) * 3; // " · "
    let pct_sum: usize = pcts.iter().map(|s| s.chars().count() + 1).sum(); // " <pct>"
    let avail_for_names = MAX_TIP_UNITS.saturating_sub(sep_len + pct_sum);
    let per_name = (avail_for_names / visible.len()).max(4);

    let full = visible
        .iter()
        .zip(pcts.iter())
        .map(|(d, p)| format!("{} {p}", shorten_name_chars(d.display_name(), per_name)))
        .collect::<Vec<_>>()
        .join(" · ");

    if full.encode_utf16().count() <= MAX_TIP_UNITS {
        return full;
    }

    visible
        .iter()
        .zip(pcts.iter())
        .map(|(d, p)| format!("{} {p}", shorten_name_chars(d.category.label(lang), 8)))
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Builds a concise device row label for the tray context menu.
fn format_tray_device_label(dev: &DeviceBattery, lang: UiLanguage) -> String {
    let pct = dev
        .percent
        .map(|p| format!("{p}%"))
        .unwrap_or_else(|| "--%".into());
    let suffix = if dev.charging == ChargingState::Charging {
        format!(" · {}", i18n::tray_charging(lang))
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
    format!("{} — {pct}{suffix}", dev.display_name())
}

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
        let visible: Vec<&DeviceBattery> = devices
            .iter()
            .filter(|d| !d.hidden && !d.sleeping)
            .collect();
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum TrayVisual {
    AppLogo,
    Glyph(TrayGlyph),
    Badge { percent: u8, charging: ChargingState },
}

fn select_tray_device<'a>(
    devices: &'a [DeviceBattery],
    cfg: &AppConfig,
) -> Option<&'a DeviceBattery> {
    let visible: Vec<&DeviceBattery> = devices
        .iter()
        .filter(|d| !d.hidden && !d.sleeping && d.percent.is_some())
        .collect();
    if let Some(pinned_id) = cfg.tray_device_id.as_deref() {
        if let Some(pinned) = visible.iter().copied().find(|d| d.id == pinned_id) {
            return Some(pinned);
        }
    }
    visible.first().copied()
}

impl TrayVisual {
    fn from_snapshot(devices: &[DeviceBattery], cfg: &AppConfig) -> Self {
        if cfg.tray_show_percent {
            if let Some(dev) = select_tray_device(devices, cfg) {
                if let Some(percent) = dev.percent {
                    return Self::Badge {
                        percent: percent.min(100),
                        charging: dev.charging,
                    };
                }
            }
        }
        if cfg!(target_os = "windows") {
            Self::AppLogo
        } else {
            Self::Glyph(TrayGlyph::from_devices(devices))
        }
    }
}

const DIGIT_5X7: [[u8; 7]; 10] = [
    [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110], // 0
    [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110], // 1
    [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111], // 2
    [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110], // 3
    [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010], // 4
    [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110], // 5
    [0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110], // 6
    [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000], // 7
    [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110], // 8
    [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110], // 9
];

const DIGIT_4X7_100: [[u8; 7]; 2] = [
    [0b0110, 0b1010, 0b0010, 0b0010, 0b0010, 0b0010, 0b1111], // 1 (narrow)
    [0b0110, 0b1001, 0b1001, 0b1001, 0b1001, 0b1001, 0b0110], // 0 (narrow)
];

/// Renders a high-contrast 32x32 battery percentage badge in RGBA for dark/light taskbars.
fn render_tray_badge_rgba(percent: u8, charging: ChargingState) -> Vec<u8> {
    const N: usize = 32;
    let mut rgba = vec![0u8; N * N * 4];

    let set_px = |buf: &mut [u8], x: usize, y: usize, col: [u8; 4]| {
        if x < N && y < N {
            let idx = (y * N + x) * 4;
            buf[idx..idx + 4].copy_from_slice(&col);
        }
    };

    let cx = 15.5_f32;
    let cy = 15.5_f32;
    let half = 14.5_f32;
    let radius = 6.0_f32;
    for y in 0..N {
        for x in 0..N {
            let dx = (x as f32 - cx).abs() - (half - radius);
            let dy = (y as f32 - cy).abs() - (half - radius);
            let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius;
            if dist <= 0.4 {
                let is_border = dist > -1.0;
                let col = if is_border {
                    [62, 70, 94, 245]
                } else {
                    [20, 23, 32, 242]
                };
                set_px(&mut rgba, x, y, col);
            }
        }
    }

    let bar_col = if charging == ChargingState::Charging {
        [59, 130, 246, 255]
    } else if percent <= 25 {
        [239, 68, 68, 255]
    } else if percent <= 50 {
        [245, 158, 11, 255]
    } else {
        [34, 197, 94, 255]
    };
    let fill_w = ((24.0 * (percent.min(100) as f32 / 100.0)).round() as usize).clamp(2, 24);
    for y in 25..28 {
        for x in 4..28 {
            let col = if x - 4 < fill_w {
                bar_col
            } else {
                [48, 54, 70, 255]
            };
            set_px(&mut rgba, x, y, col);
        }
    }

    let text_col = [246, 248, 252, 255];
    let pct = percent.min(100);
    if pct == 100 {
        let glyphs = [DIGIT_4X7_100[0], DIGIT_4X7_100[1], DIGIT_4X7_100[1]];
        for (gi, glyph) in glyphs.iter().enumerate() {
            let ox = 3 + gi * 9;
            for (row, &bits) in glyph.iter().enumerate() {
                for col in 0..4 {
                    if (bits >> (3 - col)) & 1 == 1 {
                        for sy in 0..2 {
                            for sx in 0..2 {
                                set_px(&mut rgba, ox + col * 2 + sx, 6 + row * 2 + sy, text_col);
                            }
                        }
                    }
                }
            }
        }
    } else {
        let digits: Vec<usize> = if pct >= 10 {
            vec![(pct / 10) as usize, (pct % 10) as usize]
        } else {
            vec![pct as usize]
        };
        let total_w = digits.len() * 10 + (digits.len() - 1) * 2;
        let start_x = (N - total_w) / 2;
        for (di, &d) in digits.iter().enumerate() {
            let ox = start_x + di * 12;
            for (row, &bits) in DIGIT_5X7[d].iter().enumerate() {
                for col in 0..5 {
                    if (bits >> (4 - col)) & 1 == 1 {
                        for sy in 0..2 {
                            for sx in 0..2 {
                                set_px(&mut rgba, ox + col * 2 + sx, 6 + row * 2 + sy, text_col);
                            }
                        }
                    }
                }
            }
        }
    }

    rgba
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
            paint_ring(&mut alpha, 7.4, 8.2, 2.7, 0.9);
            paint_disc(&mut alpha, 4.6, 7.9, 1.45);
            paint_seg(&mut alpha, 7.8, 10.9, 8.3, 18.6, 1.0);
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

fn render_app_logo_rgba() -> (Vec<u8>, u32, u32) {
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon_64.png")) {
        return (icon.rgba, icon.width, icon.height);
    }
    (render_symbolic_rgba(TrayGlyph::Battery), 24, 24)
}

fn render_tray_visual(visual: TrayVisual) -> (Vec<u8>, u32, u32) {
    match visual {
        TrayVisual::AppLogo => render_app_logo_rgba(),
        TrayVisual::Glyph(glyph) => (render_symbolic_rgba(glyph), 24, 24),
        TrayVisual::Badge { percent, charging } => {
            (render_tray_badge_rgba(percent, charging), 32, 32)
        }
    }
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

    fn build_argb_icon(visual: TrayVisual) -> Vec<Icon> {
        let (mut data, width, height) = render_tray_visual(visual);
        for px in data.as_chunks_mut::<4>().0 {
            px.rotate_right(1);
        }
        vec![Icon {
            width: width as i32,
            height: height as i32,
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
            build_argb_icon(TrayVisual::from_snapshot(&snap.devices, &snap.config))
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
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, PostMessageW, TranslateMessage, MSG, WM_APP,
    };

    const WM_TRAY_REFRESH: u32 = WM_APP + 1;

    fn build_windows_menu(
        devices: &[DeviceBattery],
        hud_open: bool,
        mini_mode: bool,
        demo_active: bool,
        lang: UiLanguage,
    ) -> (Menu, Vec<String>) {
        let menu = Menu::new();
        let mut sig = Vec::new();
        let visible_devs: Vec<&DeviceBattery> = devices
            .iter()
            .filter(|d| !d.hidden && !d.sleeping)
            .collect();

        if visible_devs.is_empty() {
            let empty_label = i18n::tray_no_devices_found(lang);
            let empty_item = MenuItem::new(empty_label, false, None);
            let _ = menu.append(&empty_item);
            sig.push(empty_label.to_string());
        } else {
            for dev in visible_devs {
                let label = format_tray_device_label(dev, lang);
                sig.push(label.clone());
                let item = MenuItem::with_id("show_hud", label, true, None);
                let _ = menu.append(&item);
            }
        }

        let main_hud_open = hud_open && !mini_mode;
        let overlay_open = hud_open && mini_mode;

        let sep1 = PredefinedMenuItem::separator();
        let toggle_label = if main_hud_open {
            i18n::tray_hide_to_tray(lang)
        } else {
            i18n::tray_show_window(lang)
        };
        let overlay_label = if overlay_open {
            i18n::tray_hide_overlay(lang)
        } else {
            i18n::tray_show_overlay(lang)
        };
        let refresh_label = i18n::tray_refresh_now(lang);
        let demo_label = if demo_active {
            i18n::disable_demo_mode(lang)
        } else {
            i18n::enable_demo_mode(lang)
        };
        let exit_label = i18n::tray_exit(lang);
        sig.push(toggle_label.to_string());
        sig.push(overlay_label.to_string());
        sig.push(refresh_label.to_string());
        sig.push(demo_label.to_string());
        sig.push(exit_label.to_string());

        let show = MenuItem::with_id("toggle", toggle_label, true, None);
        let overlay = MenuItem::with_id("toggle_overlay", overlay_label, true, None);
        let refresh = MenuItem::with_id("refresh", refresh_label, true, None);
        let demo = MenuItem::with_id("demo", demo_label, true, None);
        let sep2 = PredefinedMenuItem::separator();
        let quit = MenuItem::with_id("quit", exit_label, true, None);
        let _ = menu.append_items(&[&sep1, &show, &overlay, &refresh, &demo, &sep2, &quit]);

        (menu, sig)
    }

    fn refresh_windows_tray(
        tray: &TrayIcon,
        backend: &DaemonBackend,
        last_visual: &mut Option<TrayVisual>,
        last_tooltip: &mut String,
        last_menu_sig: &mut Vec<String>,
    ) {
        let snap = backend.snapshot();
        let lang = snap.config.language;
        let visual = TrayVisual::from_snapshot(&snap.devices, &snap.config);
        if *last_visual != Some(visual) {
            let (rgba, w, h) = render_tray_visual(visual);
            if let Ok(icon) = Icon::from_rgba(rgba, w, h) {
                let _ = tray.set_icon(Some(icon));
            }
            *last_visual = Some(visual);
        }

        let tooltip = format_win_tooltip(&snap.devices, lang);
        if *last_tooltip != tooltip {
            let _ = tray.set_tooltip(Some(&tooltip));
            *last_tooltip = tooltip;
        }

        let (menu, menu_sig) = build_windows_menu(
            &snap.devices,
            backend.is_hud_open(),
            snap.config.mini_mode,
            snap.config.demo_mode,
            lang,
        );
        if *last_menu_sig != menu_sig {
            tray.set_menu(Some(Box::new(menu)));
            *last_menu_sig = menu_sig;
        }
    }

    pub fn spawn_tray(backend: Arc<DaemonBackend>) {
        let rt_handle = tokio::runtime::Handle::current();

        std::thread::spawn(move || {
            let b_menu = backend.clone();
            MenuEvent::set_event_handler(Some(move |ev: MenuEvent| match ev.id.0.as_str() {
                "show_hud" => b_menu.show_hud(),
                "toggle" => b_menu.toggle_hud(),
                "toggle_overlay" => b_menu.toggle_overlay(),
                "refresh" => b_menu.trigger_refresh(),
                "demo" => b_menu.update_config(|c| c.demo_mode = !c.demo_mode),
                "quit" => b_menu.quit_all(),
                _ => {}
            }));

            let snap = backend.snapshot();
            let lang = snap.config.language;
            let initial_visual = TrayVisual::from_snapshot(&snap.devices, &snap.config);
            let initial_tooltip = format_win_tooltip(&snap.devices, lang);
            let (initial_menu, mut last_menu_sig) = build_windows_menu(
                &snap.devices,
                backend.is_hud_open(),
                snap.config.mini_mode,
                snap.config.demo_mode,
                lang,
            );
            let mut last_visual = Some(initial_visual);
            let mut last_tooltip = initial_tooltip.clone();

            let (rgba, w, h) = render_tray_visual(initial_visual);
            let mut builder = TrayIconBuilder::new()
                .with_menu(Box::new(initial_menu))
                .with_menu_on_left_click(true)
                .with_tooltip(&initial_tooltip);
            if let Ok(icon) = Icon::from_rgba(rgba, w, h) {
                builder = builder.with_icon(icon);
            }
            let tray = builder.build();

            if let Ok(ref t) = tray {
                let hwnd_raw = t.window_handle() as isize;
                let b_wake = backend.clone();
                rt_handle.spawn(async move {
                    loop {
                        tokio::select! {
                            _ = b_wake.wait_tray_wake() => {}
                            _ = tokio::time::sleep(std::time::Duration::from_secs(10)) => {}
                        }
                        if hwnd_raw != 0 {
                            unsafe {
                                PostMessageW(hwnd_raw as _, WM_TRAY_REFRESH, 0, 0);
                            }
                        }
                    }
                });
            }

            unsafe {
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    if msg.message == WM_TRAY_REFRESH {
                        if let Ok(ref t) = tray {
                            refresh_windows_tray(
                                t,
                                &backend,
                                &mut last_visual,
                                &mut last_tooltip,
                                &mut last_menu_sig,
                            );
                        }
                        continue;
                    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use battmon_core::ConnectionKind;

    fn sample_dev(id: &str, pct: u8) -> DeviceBattery {
        DeviceBattery {
            id: id.into(),
            name: "Device".into(),
            raw_name: None,
            alias: None,
            category: DeviceCategory::Mouse,
            connection: ConnectionKind::UsbDongle,
            percent: Some(pct),
            sub_batteries: Vec::new(),
            charging: ChargingState::Discharging,
            voltage_mv: None,
            source: "test".into(),
            updated_at_epoch: 0,
            estimated_hours_left: None,
            hidden: false,
            sleeping: false,
        }
    }

    #[test]
    fn renders_32x32_badge_for_single_double_and_100_percent() {
        for pct in [5, 75, 100] {
            let rgba = render_tray_badge_rgba(pct, ChargingState::Discharging);
            assert_eq!(rgba.len(), 32 * 32 * 4);
            assert!(rgba.iter().skip(3).step_by(4).any(|&a| a > 200));
        }
    }

    #[test]
    fn selects_pinned_or_first_lowest_device_for_tray() {
        let devs = vec![sample_dev("mouse", 75), sample_dev("headset", 91)];
        let mut cfg = AppConfig::default();
        assert_eq!(
            select_tray_device(&devs, &cfg).map(|d| d.id.as_str()),
            Some("mouse")
        );

        cfg.tray_device_id = Some("headset".into());
        assert_eq!(
            select_tray_device(&devs, &cfg).map(|d| d.id.as_str()),
            Some("headset")
        );

        cfg.tray_device_id = Some("offline".into());
        assert_eq!(
            select_tray_device(&devs, &cfg).map(|d| d.id.as_str()),
            Some("mouse")
        );

        let mut sleeping_mouse = sample_dev("mouse", 75);
        sleeping_mouse.sleeping = true;
        let active_headset = sample_dev("headset", 91);
        cfg.tray_device_id = Some("mouse".into());
        assert_eq!(
            select_tray_device(&[sleeping_mouse, active_headset], &cfg).map(|d| d.id.as_str()),
            Some("headset")
        );
    }

    #[test]
    fn formats_windows_tooltip_within_63_utf16_preserving_all_percentages() {
        let mut d1 = sample_dev("mouse", 75);
        d1.name = "Wireless mouse 8k dongle-L".into();
        let mut d2 = sample_dev("headset", 91);
        d2.name = "SteelSeries Arctis Nova 5X".into();
        let tip = format_win_tooltip(&[d1, d2], UiLanguage::En);
        assert!(tip.encode_utf16().count() <= 63);
        assert!(tip.contains("75%"));
        assert!(tip.contains("91%"));

        assert_eq!(
            format_win_tooltip(&[], UiLanguage::En),
            "WattPeek · No active devices"
        );
        assert_eq!(
            format_win_tooltip(&[], UiLanguage::Ru),
            "WattPeek · Нет активных устройств"
        );
    }

    #[test]
    fn renders_app_logo_rgba() {
        let (rgba, w, h) = render_app_logo_rgba();
        assert!(w >= 24 && h >= 24);
        assert_eq!(rgba.len(), (w * h * 4) as usize);
    }
}
