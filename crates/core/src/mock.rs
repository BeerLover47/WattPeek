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

/// Generates a realistic 7-day synthetic battery history (~57 points) with discharge slopes
/// and a mid-week charge cycle, ending at `(now_epoch, current_pct.min(100))`.
pub fn demo_history(current_pct: u8, now_epoch: u64) -> Vec<(u64, u8)> {
    const HOUR: u64 = 3_600;
    const HALF_HOUR: u64 = 1_800;

    let clamped_current = current_pct.min(100);
    let target_24h = clamped_current.saturating_add(18).min(100);
    let target_4h = clamped_current.saturating_add(6).min(100);

    let mut points = Vec::with_capacity(60);

    // Phase 1: Day -7 to Day -4 (168h..=100h ago, every 4h): discharge 92% -> 24%.
    for step in 0..18_u64 {
        let hours_ago = 168 - step * 4;
        let pct = 92_u8.saturating_sub((step as u8) * 4);
        points.push((now_epoch.saturating_sub(hours_ago * HOUR), pct));
    }

    // Phase 2: Mid-week charge cycle (96h..=93h ago): 20% -> 100%.
    for &(hours_ago, pct) in &[(96_u64, 20_u8), (95, 52), (94, 84), (93, 100)] {
        points.push((now_epoch.saturating_sub(hours_ago * HOUR), pct));
    }

    // Phase 3: Day -4 to Day -1 (88h..=24h ago, every 4h): discharge 99% -> target_24h.
    let p3_start = 99.0_f32;
    let p3_end = f32::from(target_24h);
    for step in 0..17_u64 {
        let hours_ago = 88 - step * 4;
        let frac = step as f32 / 16.0;
        let pct = (p3_start + (p3_end - p3_start) * frac)
            .round()
            .clamp(0.0, 100.0) as u8;
        points.push((now_epoch.saturating_sub(hours_ago * HOUR), pct));
    }

    // Phase 4: Last 24h (22h..=4h ago, every 2h): discharge target_24h -> target_4h.
    let p4_start = f32::from(target_24h);
    let p4_end = f32::from(target_4h);
    for step in 0..10_u64 {
        let hours_ago = 22 - step * 2;
        let frac = (step + 1) as f32 / 10.0;
        let pct = (p4_start + (p4_end - p4_start) * frac)
            .round()
            .clamp(0.0, 100.0) as u8;
        points.push((now_epoch.saturating_sub(hours_ago * HOUR), pct));
    }

    // Phase 5: Last 4h (210m..=0m ago, every 30m): active discharge target_4h -> clamped_current.
    let p5_start = f32::from(target_4h);
    let p5_end = f32::from(clamped_current);
    for step in 0..8_u64 {
        let half_hours_ago = 7 - step;
        let frac = (step + 1) as f32 / 8.0;
        let pct = if step == 7 {
            clamped_current
        } else {
            (p5_start + (p5_end - p5_start) * frac)
                .round()
                .clamp(0.0, 100.0) as u8
        };
        points.push((now_epoch.saturating_sub(half_hours_ago * HALF_HOUR), pct));
    }

    points
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aggregator::analyze_discharge;

    #[test]
    fn demo_history_spans_7_days_with_charge_cycle_and_ends_at_now() {
        let now = 1_700_000_000;
        let pts = demo_history(78, now);
        assert!((48..=72).contains(&pts.len()), "len={}", pts.len());
        assert_eq!(pts.first().unwrap().0, now - 7 * 86_400);
        assert_eq!(pts.last().copied(), Some((now, 78)));
        assert!(pts.iter().all(|&(_, p)| p <= 100));
        for w in pts.windows(2) {
            assert!(w[1].0 > w[0].0);
        }
        // Contains a charge cycle (at least one upward jump >= 30%).
        assert!(pts.windows(2).any(|w| w[1].1 >= w[0].1.saturating_add(30)));

        // Both 24h and 7d windows yield an honest discharge forecast.
        let stats_7d = analyze_discharge(&pts, Some(78));
        assert!(stats_7d.drain_pct_per_hour.is_some());
        assert!(stats_7d.estimated_hours_left.is_some());

        let cutoff_24h = now - 86_400;
        let pts_24h: Vec<(u64, u8)> = pts
            .iter()
            .copied()
            .filter(|&(ts, _)| ts >= cutoff_24h)
            .collect();
        let stats_24h = analyze_discharge(&pts_24h, Some(78));
        assert!(stats_24h.drain_pct_per_hour.is_some());
        assert!(stats_24h.estimated_hours_left.is_some());
    }

    #[test]
    fn demo_history_handles_boundary_percentages_and_small_epochs() {
        let now = 1_700_000_000;

        for (input, expected_end) in [(100_u8, 100_u8), (150, 100), (0, 0)] {
            let pts = demo_history(input, now);
            assert!((48..=72).contains(&pts.len()));
            assert_eq!(pts.last().copied(), Some((now, expected_end)));
            assert!(pts.iter().all(|&(_, p)| p <= 100));
            for w in pts.windows(2) {
                assert!(w[1].0 > w[0].0);
            }
        }

        // Small now_epoch values must not underflow and must end at now_epoch.
        for small_now in [0_u64, 1, 599, 1_000, 100_000] {
            let pts = demo_history(42, small_now);
            assert!((48..=72).contains(&pts.len()));
            assert_eq!(pts.last().copied(), Some((small_now, 42)));
            assert!(pts.iter().all(|&(_, p)| p <= 100));
            for w in pts.windows(2) {
                assert!(w[1].0 >= w[0].0);
            }
        }
    }
}
