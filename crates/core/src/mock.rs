use crate::model::{ChargingState, ConnectionKind, DeviceBattery, DeviceCategory, SubBattery};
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

        Ok(vec![mouse, headphones, keyboard, gamepad, earbuds, stylus])
    }
}

/// Generates a synthetic 2-hour discharge history (12 points spaced 10 minutes apart)
/// ending at `(now_epoch, current_pct)`, non-increasing toward `now_epoch` and capped at 100%.
pub fn demo_history(current_pct: u8, now_epoch: u64) -> Vec<(u64, u8)> {
    const STEP_SECS: u64 = 600;
    // Cumulative percentage offsets going backward from `now_epoch` (+1..2% per step).
    const OFFSETS_FROM_NOW: [u8; 12] = [0, 1, 3, 4, 5, 7, 8, 10, 11, 12, 14, 15];

    let clamped_current = current_pct.min(100);
    let mut points = Vec::with_capacity(12);
    for idx in 0..12 {
        let steps_back = 11 - idx;
        let ts = now_epoch.saturating_sub((steps_back as u64) * STEP_SECS);
        let pct = clamped_current
            .saturating_add(OFFSETS_FROM_NOW[steps_back])
            .min(100);
        points.push((ts, pct));
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_history_produces_12_non_increasing_points_ending_at_now() {
        let now = 1_700_000_000;
        let pts = demo_history(78, now);
        assert_eq!(pts.len(), 12);
        assert_eq!(pts.first().unwrap().0, now - 11 * 600);
        assert_eq!(pts.last().copied(), Some((now, 78)));
        for w in pts.windows(2) {
            assert_eq!(w[1].0 - w[0].0, 600);
            assert!(w[0].1 >= w[1].1);
            assert!(w[0].1 <= 100);
        }

        let high = demo_history(95, now);
        assert_eq!(high.len(), 12);
        assert_eq!(high.last().copied(), Some((now, 95)));
        assert!(high.iter().all(|&(_, p)| p <= 100));
        for w in high.windows(2) {
            assert!(w[1].0 > w[0].0);
            assert!(w[0].1 >= w[1].1);
        }
    }

    #[test]
    fn demo_history_handles_boundary_percentages_and_small_epochs() {
        let now = 1_700_000_000;

        // current_pct = 100 -> all 12 points clamped at 100, strictly increasing timestamps.
        let full = demo_history(100, now);
        assert_eq!(full.len(), 12);
        assert_eq!(full.last().copied(), Some((now, 100)));
        assert!(full.iter().all(|&(_, p)| p == 100));
        for w in full.windows(2) {
            assert!(w[1].0 > w[0].0);
        }

        // current_pct > 100 -> clamped to 100 everywhere.
        let over = demo_history(150, now);
        assert_eq!(over.len(), 12);
        assert_eq!(over.last().copied(), Some((now, 100)));
        assert!(over.iter().all(|&(_, p)| p <= 100));

        // current_pct = 0 -> non-increasing percentages ending at 0.
        let empty = demo_history(0, now);
        assert_eq!(empty.len(), 12);
        assert_eq!(empty.first().copied(), Some((now - 11 * 600, 15)));
        assert_eq!(empty.last().copied(), Some((now, 0)));
        for w in empty.windows(2) {
            assert!(w[1].0 > w[0].0);
            assert!(w[0].1 >= w[1].1);
            assert!(w[0].1 <= 100);
        }

        // Small now_epoch values must not underflow and must end at now_epoch.
        for small_now in [0_u64, 1, 599, 1_000, 6_599] {
            let pts = demo_history(42, small_now);
            assert_eq!(pts.len(), 12);
            assert_eq!(pts.last().copied(), Some((small_now, 42)));
            assert!(pts.iter().all(|&(_, p)| p <= 100));
            for w in pts.windows(2) {
                assert!(w[1].0 >= w[0].0);
                assert!(w[0].1 >= w[1].1);
            }
        }
    }
}
