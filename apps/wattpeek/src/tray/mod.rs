mod icons;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "windows")]
mod windows;

use crate::i18n;
use battmon_core::{AppConfig, ChargingState, DeviceBattery, DeviceCategory, UiLanguage};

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

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
#[derive(Clone, Copy, PartialEq, Eq)]
enum TrayVisual {
    AppLogo,
    Glyph(TrayGlyph),
    Badge { percent: u8, charging: ChargingState },
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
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

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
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

#[cfg(target_os = "linux")]
pub use linux::spawn_tray;

#[cfg(target_os = "windows")]
pub use windows::spawn_tray;

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub fn spawn_tray(_backend: std::sync::Arc<crate::backend::DaemonBackend>) {}

#[cfg(test)]
mod tests {
    use super::icons::{render_app_logo_rgba, render_tray_badge_rgba};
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
