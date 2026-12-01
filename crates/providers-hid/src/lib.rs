pub mod hid_report_battery;
pub mod logitech_hidpp;
pub mod sony_hid;

use async_trait::async_trait;
use battmon_core::{BatteryProvider, DeviceBattery, DeviceCategory, ProviderError};
use hidapi::{DeviceInfo, HidApi};
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

/// Cross-platform universal USB/HID battery provider (Windows & Linux via `hidapi`).
/// Scans all HID peripherals: generic HID Battery/Power descriptors, Sony PlayStation, and Logitech HID++.
pub struct HidBatteryProvider;

impl HidBatteryProvider {
    pub fn new() -> Self {
        Self
    }
}

impl Default for HidBatteryProvider {
    fn default() -> Self {
        Self::new()
    }
}

fn infer_category_from_hid(info: &DeviceInfo) -> DeviceCategory {
    match (info.usage_page(), info.usage()) {
        (0x01, 0x02) => DeviceCategory::Mouse,
        (0x01, 0x06) | (0x01, 0x07) => DeviceCategory::Keyboard,
        (0x01, 0x04) | (0x01, 0x05) => DeviceCategory::Gamepad,
        (0x0B, _) | (0x0C, _) => DeviceCategory::Headphones,
        (0x0D, _) => DeviceCategory::Stylus,
        _ => {
            let hint = info.product_string().unwrap_or_default();
            DeviceBattery::infer_category_from_name(hint)
        }
    }
}

fn poll_all_hid_devices() -> Result<Vec<DeviceBattery>, ProviderError> {
    let api = HidApi::new()
        .map_err(|e| ProviderError::Unavailable(format!("HidApi init failed: {e}")))?;

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let mut seen_paths = HashSet::new();
    let mut results = Vec::new();

    for info in api.device_list() {
        let path_key = info.path().to_string_lossy().into_owned();
        if !seen_paths.insert(path_key) {
            continue;
        }
        let Ok(dev) = info.open_device(&api) else {
            continue;
        };

        // 1. Vendor-specific protocols where standard HID battery reports are absent.
        if info.vendor_id() == logitech_hidpp::LOGITECH_VENDOR_ID {
            let hidpp = logitech_hidpp::poll_logitech_device(&dev, info, now);
            if !hidpp.is_empty() {
                results.extend(hidpp);
                continue;
            }
        }

        if sony_hid::is_sony_controller(info.vendor_id(), info.product_id()) {
            if let Some(sony) = sony_hid::try_poll_sony_controller(&dev, info, now) {
                results.push(sony);
                continue;
            }
        }

        // 2. Universal USB HID Battery System / Power Device / Generic Battery Strength descriptor.
        let category = infer_category_from_hid(info);
        if let Some(generic) =
            hid_report_battery::try_poll_generic_hid_battery(&dev, info, category, now)
        {
            results.push(generic);
        }
    }

    Ok(results)
}

#[async_trait]
impl BatteryProvider for HidBatteryProvider {
    fn name(&self) -> &'static str {
        "hid"
    }

    async fn poll_devices(&self) -> Result<Vec<DeviceBattery>, ProviderError> {
        tokio::task::spawn_blocking(poll_all_hid_devices)
            .await
            .map_err(|e| ProviderError::Transport(format!("HID task join error: {e}")))?
    }
}
