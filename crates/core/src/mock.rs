use crate::model::{
    ChargingState, ConnectionKind, DeviceBattery, DeviceCategory, SubBattery,
};
use crate::provider::{BatteryProvider, ProviderError};
use async_trait::async_trait;
use std::time::{SystemTime, UNIX_EPOCH};

/// Deterministic demo provider for UI previews and automated tests.
#[derive(Debug, Default)]
pub struct MockProvider;

impl MockProvider {
    pub fn new() -> Self {
        Self
    }

    fn now_epoch() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    fn sample_device(
        id: &str,
        name: &str,
        category: DeviceCategory,
        connection: ConnectionKind,
        percent: u8,
        charging: ChargingState,
        updated_at_epoch: u64,
    ) -> DeviceBattery {
        DeviceBattery {
            id: id.into(),
            name: name.into(),
            raw_name: Some(name.into()),
            alias: None,
            category,
            connection,
            percent: Some(percent),
            sub_batteries: Vec::new(),
            charging,
            voltage_mv: None,
            source: "mock".into(),
            updated_at_epoch,
            estimated_hours_left: None,
            hidden: false,
            sleeping: false,
        }
    }
}

#[async_trait]
impl BatteryProvider for MockProvider {
    fn name(&self) -> &'static str {
        "mock"
    }

    async fn poll_devices(&self) -> Result<Vec<DeviceBattery>, ProviderError> {
        let now = Self::now_epoch();

        let mut mouse = Self::sample_device(
            "mock:mouse",
            "Superlight 2",
            DeviceCategory::Mouse,
            ConnectionKind::UsbDongle,
            78,
            ChargingState::Discharging,
            now,
        );
        mouse.voltage_mv = Some(3920);
        mouse.estimated_hours_left = Some(42.5);

        let mut headphones = Self::sample_device(
            "mock:headphones",
            "Arctis Nova 7",
            DeviceCategory::Headphones,
            ConnectionKind::UsbDongle,
            91,
            ChargingState::Discharging,
            now,
        );
        headphones.estimated_hours_left = Some(26.0);

        let mut keyboard = Self::sample_device(
            "mock:keyboard",
            "Keychron Q1 Pro",
            DeviceCategory::Keyboard,
            ConnectionKind::Bluetooth,
            34,
            ChargingState::Discharging,
            now,
        );
        keyboard.estimated_hours_left = Some(11.5);

        let gamepad = Self::sample_device(
            "mock:gamepad",
            "DualSense",
            DeviceCategory::Gamepad,
            ConnectionKind::WiredUsb,
            84,
            ChargingState::Charging,
            now,
        );

        let mut earbuds = Self::sample_device(
            "mock:earbuds",
            "AirPods Pro",
            DeviceCategory::Earbuds,
            ConnectionKind::Bluetooth,
            62,
            ChargingState::Discharging,
            now,
        );
        earbuds.sub_batteries = vec![
            SubBattery {
                label: "L".into(),
                percent: 62,
                charging: ChargingState::Discharging,
            },
            SubBattery {
                label: "R".into(),
                percent: 70,
                charging: ChargingState::Discharging,
            },
            SubBattery {
                label: "Case".into(),
                percent: 95,
                charging: ChargingState::Charging,
            },
        ];

        let mut stylus = Self::sample_device(
            "mock:stylus",
            "Surface Pen",
            DeviceCategory::Stylus,
            ConnectionKind::Bluetooth,
            15,
            ChargingState::Discharging,
            now,
        );
        stylus.estimated_hours_left = Some(2.5);

        Ok(vec![
            mouse,
            headphones,
            keyboard,
            gamepad,
            earbuds,
            stylus,
        ])
    }
}
