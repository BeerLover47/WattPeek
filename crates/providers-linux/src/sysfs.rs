use async_trait::async_trait;
use battmon_core::{BatteryProvider, ChargingState, ConnectionKind, DeviceBattery, ProviderError};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// Reads peripheral battery metrics directly from Linux `/sys/class/power_supply/*` (covers kernel HID/BT drivers of all vendors).
pub struct SysfsPowerProvider;

impl Default for SysfsPowerProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl SysfsPowerProvider {
    pub fn new() -> Self {
        Self
    }

    fn read_trimmed(dir: &Path, file: &str) -> Option<String> {
        fs::read_to_string(dir.join(file))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }

    fn map_status(status: Option<&str>) -> ChargingState {
        match status.unwrap_or_default().to_ascii_lowercase().as_str() {
            "charging" => ChargingState::Charging,
            "discharging" | "not charging" => ChargingState::Discharging,
            "full" => ChargingState::Full,
            _ => ChargingState::Unknown,
        }
    }

    fn parse_supply_dir(dir: &Path, now: u64) -> Option<DeviceBattery> {
        let entry_name = dir.file_name()?.to_string_lossy().into_owned();
        let supply_type = Self::read_trimmed(dir, "type")?;
        if !supply_type.eq_ignore_ascii_case("Battery") {
            return None;
        }

        let scope = Self::read_trimmed(dir, "scope").unwrap_or_else(|| "System".into());
        if !scope.eq_ignore_ascii_case("Device") {
            return None;
        }

        // Kernel HID/BT drivers expose `present` as 1 (or omit it when always present).
        if let Some(present) = Self::read_trimmed(dir, "present") {
            if present == "0" {
                return None;
            }
        }

        let capacity = Self::read_trimmed(dir, "capacity")
            .and_then(|v| v.parse::<u8>().ok())
            .map(|v| v.min(100))?;

        let status = Self::read_trimmed(dir, "status");
        let model = Self::read_trimmed(dir, "model_name");
        let manufacturer = Self::read_trimmed(dir, "manufacturer");
        let serial = Self::read_trimmed(dir, "serial_number");

        let raw_name = match (manufacturer, model) {
            (_, Some(m)) => Some(m),
            (Some(mfg), None) => Some(mfg),
            (None, None) => Some(entry_name.clone()),
        };

        let canonical_target = fs::canonicalize(dir)
            .ok()
            .map(|p| p.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();

        let hint = format!(
            "{} {} {}",
            entry_name,
            raw_name.as_deref().unwrap_or_default(),
            canonical_target
        );
        let category = DeviceBattery::infer_category_from_name(&hint);

        let connection = if canonical_target.contains("bluetooth") || entry_name.contains("bluez") {
            ConnectionKind::Bluetooth
        } else if canonical_target.contains("hid") || canonical_target.contains("usb") {
            ConnectionKind::UsbDongle
        } else {
            ConnectionKind::Unknown
        };

        let voltage_mv = Self::read_trimmed(dir, "voltage_now")
            .and_then(|v| v.parse::<u64>().ok())
            .map(|uv| (uv / 1000) as u16)
            .filter(|&mv| mv > 0);

        let stable_id = serial
            .map(|s| format!("sysfs:{s}"))
            .unwrap_or_else(|| format!("sysfs:{entry_name}"));

        Some(DeviceBattery {
            id: stable_id,
            name: category.label_ru().into(),
            raw_name,
            category,
            connection,
            percent: Some(capacity),
            sub_batteries: Vec::new(),
            charging: Self::map_status(status.as_deref()),
            voltage_mv,
            source: "sysfs".into(),
            updated_at_epoch: now,
            estimated_hours_left: None,
            hidden: false,
            sleeping: false,
        })
    }

    pub fn scan_root(root: &Path, now: u64) -> Vec<DeviceBattery> {
        let Ok(entries) = fs::read_dir(root) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for entry in entries.flatten() {
            if let Some(dev) = Self::parse_supply_dir(&entry.path(), now) {
                out.push(dev);
            }
        }
        out
    }
}

#[async_trait]
impl BatteryProvider for SysfsPowerProvider {
    fn name(&self) -> &'static str {
        "sysfs"
    }

    async fn poll_devices(&self) -> Result<Vec<DeviceBattery>, ProviderError> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Ok(Self::scan_root(Path::new("/sys/class/power_supply"), now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use battmon_core::DeviceCategory;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn parses_device_scoped_sysfs_battery_and_skips_laptop() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("bazelevs_sysfs_{nonce}"));
        let bat0 = tmp.join("BAT0");
        let ps_ctrl = tmp.join("ps-controller-battery-dc:af:68:11:22:33");
        fs::create_dir_all(&bat0).unwrap();
        fs::create_dir_all(&ps_ctrl).unwrap();

        fs::write(bat0.join("type"), "Battery\n").unwrap();
        fs::write(bat0.join("scope"), "System\n").unwrap();
        fs::write(bat0.join("capacity"), "92\n").unwrap();

        fs::write(ps_ctrl.join("type"), "Battery\n").unwrap();
        fs::write(ps_ctrl.join("scope"), "Device\n").unwrap();
        fs::write(ps_ctrl.join("capacity"), "65\n").unwrap();
        fs::write(ps_ctrl.join("status"), "Discharging\n").unwrap();
        fs::write(
            ps_ctrl.join("model_name"),
            "DualSense Wireless Controller\n",
        )
        .unwrap();
        fs::write(ps_ctrl.join("voltage_now"), "3850000\n").unwrap();

        let devs = SysfsPowerProvider::scan_root(&tmp, 1234);
        assert_eq!(devs.len(), 1);
        assert_eq!(devs[0].category, DeviceCategory::Gamepad);
        assert_eq!(devs[0].name, "Геймпад");
        assert_eq!(devs[0].percent, Some(65));
        assert_eq!(devs[0].voltage_mv, Some(3850));

        let _ = fs::remove_dir_all(&tmp);
    }
}
