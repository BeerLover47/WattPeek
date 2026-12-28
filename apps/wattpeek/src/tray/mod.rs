mod icons;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "windows")]
mod popup;
#[cfg(target_os = "windows")]
mod windows;

use crate::i18n;
#[cfg(any(target_os = "linux", test))]
use battmon_core::{ChargingState, DeviceCategory};
use battmon_core::{DeviceBattery, UiLanguage};

/// Builds the tray tooltip description used on Linux StatusNotifier.
#[cfg(target_os = "linux")]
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

#[cfg(any(target_os = "windows", test))]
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
#[cfg(any(target_os = "windows", test))]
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
#[cfg(target_os = "linux")]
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

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrayGlyph {
    Headphones,
    Earbuds,
    Mouse,
    Keyboard,
    Gamepad,
    Battery,
}

#[cfg(any(target_os = "linux", test))]
impl TrayGlyph {
    fn from_devices(devices: &[DeviceBattery]) -> Self {
        let visible: Vec<&DeviceBattery> = devices
            .iter()
            .filter(|d| !d.hidden && !d.sleeping)
            .collect();
        if let Some(audio) = visible.iter().find(|d| {
            matches!(
                d.category,
                DeviceCategory::Earbuds | DeviceCategory::Headphones
            )
        }) {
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

pub(crate) use icons::render_app_logo_rgba;

#[cfg(target_os = "linux")]
pub use linux::spawn_tray;

#[cfg(target_os = "windows")]
pub use windows::spawn_tray;

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub fn spawn_tray(_backend: std::sync::Arc<crate::backend::DaemonBackend>) {}

#[cfg(test)]
mod tests {
    use super::icons::{
        render_app_logo_charging_rgba, render_app_logo_low_rgba, render_app_logo_rgba,
        render_symbolic_rgba,
    };
    use super::*;
    use battmon_core::ConnectionKind;

    fn sample_dev(id: &str, pct: u8) -> DeviceBattery {
        DeviceBattery {
            id: id.into(),
            name: "Device".into(),
            raw_name: None,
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
        for light_surface in [false, true] {
            let (rgba, w, h) = render_app_logo_rgba(light_surface);
            assert_eq!((w, h), (64, 64));
            assert_eq!(rgba.len(), (w * h * 4) as usize);
            // Corners must be transparent (no dark rounded square tile backdrop).
            assert_eq!(rgba[3], 0, "top-left corner should be transparent");
            assert_eq!(
                rgba[((w - 1) * 4 + 3) as usize],
                0,
                "top-right corner should be transparent"
            );
            assert_eq!(
                rgba[(((h - 1) * w) * 4 + 3) as usize],
                0,
                "bottom-left corner should be transparent"
            );
            assert_eq!(
                rgba[(((h - 1) * w + (w - 1)) * 4 + 3) as usize],
                0,
                "bottom-right corner should be transparent"
            );

            let (low_rgba, lw, lh) = render_app_logo_low_rgba(light_surface);
            assert_eq!((lw, lh), (w, h));
            assert_eq!(low_rgba.len(), rgba.len());
            let red_pixels = low_rgba
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|px| px[3] > 100 && px[0] > px[1].saturating_add(80))
                .count();
            assert!(
                red_pixels > 50,
                "expected red alert emblem pixels in low-battery Raiju logo (light={light_surface}), got {red_pixels}"
            );
        }

        let (dark_rgba, _, _) = render_app_logo_rgba(false);
        let (light_rgba, _, _) = render_app_logo_rgba(true);
        assert_ne!(
            dark_rgba, light_rgba,
            "light surface variant should deepen body contrast"
        );
    }

    #[test]
    fn renders_charging_logo_rgba_with_green_emblem() {
        for light_surface in [false, true] {
            let (charging_rgba, w, h) = render_app_logo_charging_rgba(light_surface);
            assert_eq!((w, h), (64, 64));
            assert_eq!(charging_rgba.len(), (w * h * 4) as usize);
            assert_eq!(
                charging_rgba[3], 0,
                "charging logo corner must stay transparent"
            );

            let (low_rgba, lw, lh) = render_app_logo_low_rgba(light_surface);
            assert_eq!((lw, lh), (w, h));
            assert_ne!(charging_rgba, low_rgba);

            let green_pixels = charging_rgba
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|px| {
                    px[3] > 100
                        && px[1] > px[0].saturating_add(80)
                        && px[1] > px[2].saturating_add(40)
                })
                .count();
            assert!(
                green_pixels > 50,
                "expected vivid green emblem pixels in charging Raiju logo (light={light_surface}), got {green_pixels}"
            );
        }
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn resolves_tray_logo_state_with_low_over_charging_priority() {
        use super::windows::{resolve_tray_logo_state, TrayLogoState};

        let healthy = sample_dev("mouse", 75);
        assert_eq!(
            resolve_tray_logo_state(std::slice::from_ref(&healthy), 20),
            TrayLogoState::Normal
        );

        let mut charging = sample_dev("headset", 55);
        charging.charging = ChargingState::Charging;
        assert_eq!(
            resolve_tray_logo_state(&[healthy.clone(), charging.clone()], 20),
            TrayLogoState::Charging
        );

        let low = sample_dev("kb", 15);
        assert_eq!(
            resolve_tray_logo_state(&[charging.clone(), low.clone()], 20),
            TrayLogoState::LowBattery
        );

        let mut hidden_charging = charging.clone();
        hidden_charging.hidden = true;
        let mut sleeping_charging = charging;
        sleeping_charging.sleeping = true;
        let mut hidden_low = low.clone();
        hidden_low.hidden = true;
        let mut sleeping_low = low;
        sleeping_low.sleeping = true;
        assert_eq!(
            resolve_tray_logo_state(
                &[
                    healthy,
                    hidden_charging,
                    sleeping_charging,
                    hidden_low,
                    sleeping_low,
                ],
                20
            ),
            TrayLogoState::Normal
        );
    }

    #[test]
    fn renders_symbolic_glyphs_for_linux_tray() {
        assert_eq!(TrayGlyph::from_devices(&[]), TrayGlyph::Battery);

        let mouse = sample_dev("mouse", 75);
        assert_eq!(
            TrayGlyph::from_devices(std::slice::from_ref(&mouse)),
            TrayGlyph::Mouse
        );

        let mut earbuds = sample_dev("buds", 80);
        earbuds.category = DeviceCategory::Earbuds;
        assert_eq!(
            TrayGlyph::from_devices(&[mouse.clone(), earbuds.clone()]),
            TrayGlyph::Earbuds
        );

        let mut hidden_buds = earbuds.clone();
        hidden_buds.hidden = true;
        let mut sleeping_mouse = mouse.clone();
        sleeping_mouse.sleeping = true;
        assert_eq!(
            TrayGlyph::from_devices(&[hidden_buds, sleeping_mouse]),
            TrayGlyph::Battery
        );

        for glyph in [
            TrayGlyph::Headphones,
            TrayGlyph::Earbuds,
            TrayGlyph::Mouse,
            TrayGlyph::Keyboard,
            TrayGlyph::Gamepad,
            TrayGlyph::Battery,
        ] {
            let rgba = render_symbolic_rgba(glyph);
            assert_eq!(rgba.len(), 24 * 24 * 4);
            assert!(
                rgba.iter().skip(3).step_by(4).any(|&a| a > 0),
                "expected non-zero alpha pixels for {glyph:?}"
            );
        }
    }
}
