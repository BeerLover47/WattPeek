use async_trait::async_trait;
use battmon_core::{
    BatteryProvider, ChargingState, ConnectionKind, DeviceBattery, DeviceCategory, ProviderError,
};
use std::time::{SystemTime, UNIX_EPOCH};
use zbus::zvariant::OwnedObjectPath;
use zbus::{proxy, Connection};

#[proxy(
    interface = "org.freedesktop.UPower",
    default_service = "org.freedesktop.UPower",
    default_path = "/org/freedesktop/UPower"
)]
trait UPowerManager {
    fn enumerate_devices(&self) -> zbus::Result<Vec<OwnedObjectPath>>;
}

#[proxy(
    interface = "org.freedesktop.UPower.Device",
    default_service = "org.freedesktop.UPower"
)]
trait UPowerDevice {
    #[zbus(property)]
    fn native_path(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn model(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn vendor(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn serial(&self) -> zbus::Result<String>;
    #[zbus(property)]
    fn is_present(&self) -> zbus::Result<bool>;
    #[zbus(property)]
    fn power_supply(&self) -> zbus::Result<bool>;
    #[zbus(property)]
    fn percentage(&self) -> zbus::Result<f64>;
    #[zbus(property)]
    fn state(&self) -> zbus::Result<u32>;
    #[zbus(property, name = "Type")]
    fn device_type(&self) -> zbus::Result<u32>;
}

/// Reads wireless and peripheral batteries exposed by Linux `upowerd` over D-Bus.
pub struct UPowerProvider;

impl Default for UPowerProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl UPowerProvider {
    pub fn new() -> Self {
        Self
    }

    fn map_category(upower_type: u32, name: &str) -> DeviceCategory {
        match upower_type {
            5 => DeviceCategory::Mouse,
            6 => DeviceCategory::Keyboard,
            12 => DeviceCategory::Gamepad,
            17 | 18 | 21 | 22 => {
                if DeviceBattery::infer_category_from_name(name) == DeviceCategory::Earbuds {
                    DeviceCategory::Earbuds
                } else {
                    DeviceCategory::Headphones
                }
            }
            24 => DeviceCategory::Stylus,
            _ => DeviceBattery::infer_category_from_name(name),
        }
    }

    fn map_state(state: u32) -> ChargingState {
        match state {
            1 | 5 => ChargingState::Charging,
            2 | 3 | 6 => ChargingState::Discharging,
            4 => ChargingState::Full,
            _ => ChargingState::Unknown,
        }
    }

    fn map_connection(native_path: &str, upower_type: u32) -> ConnectionKind {
        let lower = native_path.to_ascii_lowercase();
        if lower.contains("bluez") || lower.contains(':') || upower_type == 16 {
            ConnectionKind::Bluetooth
        } else if lower.contains("hidpp") || lower.contains("hid") {
            ConnectionKind::UsbDongle
        } else if lower.contains("usb") {
            ConnectionKind::WiredUsb
        } else {
            ConnectionKind::Unknown
        }
    }
}

#[async_trait]
impl BatteryProvider for UPowerProvider {
    fn name(&self) -> &'static str {
        "upower"
    }

    async fn poll_devices(&self) -> Result<Vec<DeviceBattery>, ProviderError> {
        let conn = Connection::system()
            .await
            .map_err(|e| ProviderError::Unavailable(format!("D-Bus system bus: {e}")))?;

        let manager = UPowerManagerProxy::new(&conn)
            .await
            .map_err(|e| ProviderError::Unavailable(format!("UPower proxy: {e}")))?;

        let paths = manager
            .enumerate_devices()
            .await
            .map_err(|e| ProviderError::Transport(format!("EnumerateDevices: {e}")))?;

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let mut out = Vec::new();
        for path in paths {
            let Ok(dev_builder) = UPowerDeviceProxy::builder(&conn).path(path.clone()) else {
                continue;
            };
            let Ok(dev) = dev_builder.build().await else {
                continue;
            };

            let present = dev.is_present().await.unwrap_or(false);
            if !present {
                continue;
            }

            let power_supply = dev.power_supply().await.unwrap_or(false);
            let dev_type = dev.device_type().await.unwrap_or(0);
            if dev_type == 1 || power_supply {
                continue;
            }

            let model = dev.model().await.unwrap_or_default().trim().to_string();
            let vendor = dev.vendor().await.unwrap_or_default().trim().to_string();
            let native_path = dev.native_path().await.unwrap_or_default();
            let serial = dev.serial().await.unwrap_or_default();

            let raw_name = match (vendor.is_empty(), model.is_empty()) {
                (_, false) => Some(model),
                (false, true) => Some(vendor),
                (true, true) => None,
            };

            let hint = raw_name.as_deref().unwrap_or(path.as_str());
            let category = Self::map_category(dev_type, hint);

            let pct = dev
                .percentage()
                .await
                .ok()
                .filter(|v| v.is_finite() && *v >= 0.0)
                .map(|v| v.round().clamp(0.0, 100.0) as u8);

            let state = dev.state().await.unwrap_or(0);
            let stable_id = if !serial.trim().is_empty() {
                format!("upower:{}", serial.trim())
            } else if !native_path.trim().is_empty() {
                format!("upower:{}", native_path.trim())
            } else {
                format!("upower:{}", path.as_str())
            };

            out.push(DeviceBattery {
                id: stable_id,
                name: category.label_ru().into(),
                raw_name,
                alias: None,
                category,
                connection: Self::map_connection(&native_path, dev_type),
                percent: pct,
                sub_batteries: Vec::new(),
                charging: Self::map_state(state),
                voltage_mv: None,
                source: "upower".into(),
                updated_at_epoch: now,
                estimated_hours_left: None,
                hidden: false,
                sleeping: false,
            });
        }

        Ok(out)
    }
}
