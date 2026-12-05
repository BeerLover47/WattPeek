use crate::model::{
    ChargingState, ConnectionKind, DeviceBattery, DeviceCategory, SubBattery,
};
use crate::provider::{BatteryProvider, ProviderError};
use async_trait::async_trait;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Deterministic demo provider for UI previews and automated tests.
pub struct MockProvider {
    tick: AtomicU64,
}

impl Default for MockProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl MockProvider {
    pub fn new() -> Self {
        Self {
            tick: AtomicU64::new(0),
        }
    }

    fn now_epoch() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
}

#[async_trait]
impl BatteryProvider for MockProvider {
    fn name(&self) -> &'static str {
        "mock"
    }

    async fn poll_devices(&self) -> Result<Vec<DeviceBattery>, ProviderError> {
        let step = self.tick.fetch_add(1, Ordering::Relaxed);
        let now = Self::now_epoch();
        let mouse_pct = 74u8.saturating_sub((step % 15) as u8);
        let buds_left = 88u8.saturating_sub((step % 20) as u8);
        let buds_right = 84u8.saturating_sub((step % 20) as u8);
        let keyboard_pct = (18 + (step % 5) as u8).min(100);

        Ok(vec![
            DeviceBattery {
                id: "mock:mouse".into(),
                name: DeviceCategory::Mouse.label_ru().into(),
                raw_name: Some("Wireless Mouse".into()),
                alias: None,
                category: DeviceCategory::Mouse,
                connection: ConnectionKind::UsbDongle,
                percent: Some(mouse_pct),
                sub_batteries: vec![],
                charging: ChargingState::Discharging,
                voltage_mv: Some(3920),
                source: "hid".into(),
                updated_at_epoch: now,
                estimated_hours_left: Some(42.5),
                hidden: false,
                sleeping: false,
            },
            DeviceBattery {
                id: "mock:headphones".into(),
                name: DeviceCategory::Headphones.label_ru().into(),
                raw_name: Some("Over-Ear Headphones".into()),
                alias: None,
                category: DeviceCategory::Headphones,
                connection: ConnectionKind::Bluetooth,
                percent: Some(61),
                sub_batteries: vec![],
                charging: ChargingState::Discharging,
                voltage_mv: None,
                source: "upower".into(),
                updated_at_epoch: now,
                estimated_hours_left: Some(18.0),
                hidden: false,
                sleeping: false,
            },
            DeviceBattery {
                id: "mock:earbuds".into(),
                name: DeviceCategory::Earbuds.label_ru().into(),
                raw_name: Some("TWS Earbuds".into()),
                alias: None,
                category: DeviceCategory::Earbuds,
                connection: ConnectionKind::BluetoothLE,
                percent: Some(buds_left.min(buds_right)),
                sub_batteries: vec![
                    SubBattery {
                        label: "L".into(),
                        percent: buds_left,
                        charging: ChargingState::Discharging,
                    },
                    SubBattery {
                        label: "R".into(),
                        percent: buds_right,
                        charging: ChargingState::Discharging,
                    },
                    SubBattery {
                        label: "Кейс".into(),
                        percent: 95,
                        charging: ChargingState::Charging,
                    },
                ],
                charging: ChargingState::Discharging,
                voltage_mv: None,
                source: "bluez".into(),
                updated_at_epoch: now,
                estimated_hours_left: None,
                hidden: false,
                sleeping: false,
            },
            DeviceBattery {
                id: "mock:keyboard".into(),
                name: DeviceCategory::Keyboard.label_ru().into(),
                raw_name: Some("Mechanical Keyboard".into()),
                alias: None,
                category: DeviceCategory::Keyboard,
                connection: ConnectionKind::BluetoothLE,
                percent: Some(keyboard_pct),
                sub_batteries: vec![],
                charging: if step % 6 >= 3 {
                    ChargingState::Charging
                } else {
                    ChargingState::Discharging
                },
                voltage_mv: None,
                source: "ble-gatt".into(),
                updated_at_epoch: now,
                estimated_hours_left: None,
                hidden: false,
                sleeping: false,
            },
        ])
    }
}
