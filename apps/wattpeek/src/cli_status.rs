use crate::ipc::SnapshotDto;
use battmon_core::{ChargingState, ConnectionKind, DeviceBattery, DeviceCategory, SubBattery};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusFormat {
    Json,
    Waybar,
    Polybar,
}

#[derive(Debug, Serialize)]
struct StatusDeviceJson<'a> {
    id: &'a str,
    name: &'a str,
    category: DeviceCategory,
    connection: ConnectionKind,
    percent: Option<u8>,
    charging: ChargingState,
    sleeping: bool,
    sub_batteries: &'a [SubBattery],
}

#[derive(Debug, Serialize)]
struct StatusJson<'a> {
    device_count: usize,
    lowest_percent: Option<u8>,
    charging_any: bool,
    devices: Vec<StatusDeviceJson<'a>>,
}

#[derive(Debug, Serialize)]
struct WaybarOutput<'a> {
    text: String,
    tooltip: String,
    percentage: u8,
    class: &'a str,
    alt: &'a str,
}

fn category_glyph(category: DeviceCategory) -> &'static str {
    match category {
        DeviceCategory::Headphones | DeviceCategory::Earbuds => "🎧",
        DeviceCategory::Mouse => "🖱",
        DeviceCategory::Keyboard => "⌨",
        DeviceCategory::Gamepad => "🎮",
        DeviceCategory::Stylus => "✏",
        DeviceCategory::Other => "🔋",
    }
}

fn visible_devices(snap: &SnapshotDto, for_bar: bool) -> Vec<&DeviceBattery> {
    snap.devices
        .iter()
        .filter(|d| {
            !d.hidden
                && (!d.sleeping || snap.config.show_sleeping)
                && (!for_bar || !snap.config.hidden_in_widgets.contains(&d.id))
        })
        .collect()
}

fn format_compact_text(devices: &[&DeviceBattery]) -> String {
    devices
        .iter()
        .filter_map(|d| {
            let pct = d.percent?;
            let bolt = if d.charging == ChargingState::Charging {
                "⚡"
            } else {
                ""
            };
            Some(format!("{} {}%{}", category_glyph(d.category), pct, bolt))
        })
        .collect::<Vec<_>>()
        .join("  ")
}

fn format_tooltip(devices: &[&DeviceBattery]) -> String {
    if devices.is_empty() {
        return "WattPeek: no devices".to_string();
    }
    devices
        .iter()
        .map(|d| {
            let mut line = match d.percent {
                Some(pct) => format!("{}: {}%", d.display_name(), pct),
                None => format!("{}: —", d.display_name()),
            };
            if !d.sub_batteries.is_empty() {
                let subs = d
                    .sub_batteries
                    .iter()
                    .map(|s| format!("{} {}%", s.label, s.percent))
                    .collect::<Vec<_>>()
                    .join(", ");
                line.push_str(&format!(" ({subs})"));
            }
            if d.charging == ChargingState::Charging {
                line.push_str(" ⚡");
            } else if d.sleeping && d.percent.is_none() {
                line.push_str(" (sleeping)");
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn classify_waybar<'a>(
    devices: &[&DeviceBattery],
    low_threshold: u8,
    critical_threshold: u8,
) -> (u8, &'a str) {
    let active: Vec<&DeviceBattery> = devices
        .iter()
        .copied()
        .filter(|d| d.percent.is_some())
        .collect();
    if active.is_empty() {
        return (0, "empty");
    }
    let min_pct = active.iter().filter_map(|d| d.percent).min().unwrap_or(0);
    let min_discharging_pct = active
        .iter()
        .filter(|d| d.charging != ChargingState::Charging)
        .filter_map(|d| d.percent)
        .min();
    let charging_any = active.iter().any(|d| d.charging == ChargingState::Charging);
    let class = if min_discharging_pct.is_some_and(|p| p <= critical_threshold) {
        "critical"
    } else if min_discharging_pct.is_some_and(|p| p <= low_threshold) {
        "low"
    } else if charging_any {
        "charging"
    } else {
        "normal"
    };
    (min_pct, class)
}

pub fn format_status(snap: &SnapshotDto, format: StatusFormat) -> String {
    let for_bar = matches!(format, StatusFormat::Waybar | StatusFormat::Polybar);
    let visible = visible_devices(snap, for_bar);
    match format {
        StatusFormat::Json => {
            let lowest_percent = visible.iter().filter_map(|d| d.percent).min();
            let charging_any = visible
                .iter()
                .any(|d| d.charging == ChargingState::Charging);
            let devices = visible
                .iter()
                .map(|d| StatusDeviceJson {
                    id: &d.id,
                    name: d.display_name(),
                    category: d.category,
                    connection: d.connection,
                    percent: d.percent,
                    charging: d.charging,
                    sleeping: d.sleeping,
                    sub_batteries: &d.sub_batteries,
                })
                .collect();
            let payload = StatusJson {
                device_count: visible.len(),
                lowest_percent,
                charging_any,
                devices,
            };
            serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string())
        }
        StatusFormat::Waybar => {
            let text = format_compact_text(&visible);
            let tooltip = format_tooltip(&visible);
            let (percentage, class) = classify_waybar(
                &visible,
                snap.config.low_threshold,
                snap.config.critical_threshold,
            );
            let out = WaybarOutput {
                text,
                tooltip,
                percentage,
                class,
                alt: class,
            };
            serde_json::to_string(&out).unwrap_or_else(|_| "{}".to_string())
        }
        StatusFormat::Polybar => format_compact_text(&visible),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use battmon_core::AppConfig;

    fn sample_device(
        id: &str,
        name: &str,
        category: DeviceCategory,
        percent: Option<u8>,
        charging: ChargingState,
    ) -> DeviceBattery {
        DeviceBattery {
            id: id.to_string(),
            name: name.to_string(),
            raw_name: Some(name.to_string()),
            category,
            connection: ConnectionKind::UsbDongle,
            percent,
            sub_batteries: Vec::new(),
            charging,
            voltage_mv: None,
            source: "test".to_string(),
            updated_at_epoch: 0,
            estimated_hours_left: None,
            hidden: false,
            sleeping: false,
        }
    }

    #[test]
    fn empty_snapshot_formats_cleanly() {
        let snap = SnapshotDto::default();

        let waybar: serde_json::Value =
            serde_json::from_str(&format_status(&snap, StatusFormat::Waybar)).unwrap();
        assert_eq!(waybar["text"], "");
        assert_eq!(waybar["percentage"], 0);
        assert_eq!(waybar["class"], "empty");
        assert_eq!(waybar["alt"], "empty");
        assert_eq!(waybar["tooltip"], "WattPeek: no devices");

        assert_eq!(format_status(&snap, StatusFormat::Polybar), "");

        let json: serde_json::Value =
            serde_json::from_str(&format_status(&snap, StatusFormat::Json)).unwrap();
        assert_eq!(json["device_count"], 0);
        assert!(json["lowest_percent"].is_null());
        assert_eq!(json["charging_any"], false);
    }

    #[test]
    fn multiple_devices_filter_hidden_widget_hidden_and_include_sub_batteries() {
        let mut earbuds = sample_device(
            "e1",
            "Earbuds",
            DeviceCategory::Earbuds,
            Some(62),
            ChargingState::Discharging,
        );
        earbuds.sub_batteries = vec![
            SubBattery {
                label: "L".to_string(),
                percent: 62,
                charging: ChargingState::Discharging,
            },
            SubBattery {
                label: "R".to_string(),
                percent: 70,
                charging: ChargingState::Discharging,
            },
        ];

        let mouse = sample_device(
            "m1",
            "Mouse",
            DeviceCategory::Mouse,
            Some(85),
            ChargingState::Charging,
        );

        let widget_hidden = sample_device(
            "w1",
            "Stylus",
            DeviceCategory::Stylus,
            Some(40),
            ChargingState::Discharging,
        );

        let mut hidden = sample_device(
            "h1",
            "Hidden",
            DeviceCategory::Keyboard,
            Some(5),
            ChargingState::Discharging,
        );
        hidden.hidden = true;

        let mut cfg = AppConfig::default();
        cfg.hidden_in_widgets.insert("w1".to_string());

        let snap = SnapshotDto {
            devices: vec![earbuds, mouse, widget_hidden, hidden],
            config: cfg,
            ..Default::default()
        };

        let json: serde_json::Value =
            serde_json::from_str(&format_status(&snap, StatusFormat::Json)).unwrap();
        assert_eq!(json["device_count"], 3);
        assert_eq!(json["lowest_percent"], 40);
        assert_eq!(json["charging_any"], true);

        let waybar: serde_json::Value =
            serde_json::from_str(&format_status(&snap, StatusFormat::Waybar)).unwrap();
        assert_eq!(waybar["text"], "🎧 62%  🖱 85%⚡");
        assert_eq!(waybar["percentage"], 62);
        assert_eq!(waybar["class"], "charging");
        assert_eq!(
            waybar["tooltip"],
            "Earbuds: 62% (L 62%, R 70%)\nMouse: 85% ⚡"
        );
        assert_eq!(
            format_status(&snap, StatusFormat::Polybar),
            "🎧 62%  🖱 85%⚡"
        );
    }

    #[test]
    fn waybar_class_handles_thresholds_and_charging_low_device() {
        let cfg = AppConfig {
            low_threshold: 25,
            critical_threshold: 10,
            ..Default::default()
        };

        let low_snap = SnapshotDto {
            devices: vec![sample_device(
                "m1",
                "Mouse",
                DeviceCategory::Mouse,
                Some(20),
                ChargingState::Discharging,
            )],
            config: cfg.clone(),
            ..Default::default()
        };
        let low: serde_json::Value =
            serde_json::from_str(&format_status(&low_snap, StatusFormat::Waybar)).unwrap();
        assert_eq!(low["class"], "low");
        assert_eq!(low["percentage"], 20);

        let crit_snap = SnapshotDto {
            devices: vec![sample_device(
                "m1",
                "Mouse",
                DeviceCategory::Mouse,
                Some(10),
                ChargingState::Discharging,
            )],
            config: cfg.clone(),
            ..Default::default()
        };
        let crit: serde_json::Value =
            serde_json::from_str(&format_status(&crit_snap, StatusFormat::Waybar)).unwrap();
        assert_eq!(crit["class"], "critical");
        assert_eq!(crit["percentage"], 10);

        // Low device plugged in to charge + healthy discharging headset must classify as charging.
        let charging_low_snap = SnapshotDto {
            devices: vec![
                sample_device(
                    "m1",
                    "Mouse",
                    DeviceCategory::Mouse,
                    Some(10),
                    ChargingState::Charging,
                ),
                sample_device(
                    "h1",
                    "Headset",
                    DeviceCategory::Headphones,
                    Some(90),
                    ChargingState::Discharging,
                ),
            ],
            config: cfg,
            ..Default::default()
        };
        let charging: serde_json::Value =
            serde_json::from_str(&format_status(&charging_low_snap, StatusFormat::Waybar)).unwrap();
        assert_eq!(charging["class"], "charging");
        assert_eq!(charging["percentage"], 10);
    }
}
