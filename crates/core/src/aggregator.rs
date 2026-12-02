use crate::config::AppConfig;
use crate::model::{ChargingState, DeviceBattery, DeviceCategory, NotificationEvent};
use std::collections::{HashMap, VecDeque};

const MAX_HISTORY_POINTS: usize = 60;
const HYSTERESIS_LOW_RESET: u8 = 5;
const HYSTERESIS_CRIT_RESET: u8 = 3;

#[derive(Debug, Default, Clone, Copy)]
struct AlertState {
    low_sent: bool,
    critical_sent: bool,
}

/// Aggregates devices from multiple providers, deduplicates, estimates runtime, and manages alert hysteresis.
pub struct DeviceAggregator {
    history: HashMap<String, VecDeque<(u64, u8)>>,
    alerts: HashMap<String, AlertState>,
}

impl Default for DeviceAggregator {
    fn default() -> Self {
        Self::new()
    }
}

impl DeviceAggregator {
    pub fn new() -> Self {
        Self {
            history: HashMap::new(),
            alerts: HashMap::new(),
        }
    }

    /// Assigns source priority so direct HID/sysfs hardware telemetry wins over generic OS reports.
    fn source_priority(source: &str) -> u8 {
        if source.starts_with("hid") {
            return 50;
        }
        match source {
            "sysfs" => 45,
            "win-gip" => 44,
            "win-xinput" | "ble-gatt" => 40,
            "upower" | "win-pnp" => 30,
            "bluez" => 20,
            _ => 10,
        }
    }

    /// Builds a deduplication key using `raw_name` when present so distinct devices of the same category don't collide.
    fn dedup_key(device: &DeviceBattery) -> String {
        if let Some(raw) = &device.raw_name {
            let normalized: String = raw
                .to_ascii_lowercase()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect();
            if !normalized.is_empty() {
                return format!("raw:{normalized}");
            }
        }
        format!("id:{}", device.id.to_ascii_lowercase())
    }

    /// Merges raw snapshots from all providers, updates history, and returns sorted devices plus alert events.
    pub fn ingest(
        &mut self,
        raw_devices: Vec<DeviceBattery>,
        config: &AppConfig,
    ) -> (Vec<DeviceBattery>, Vec<NotificationEvent>) {
        let mut merged: HashMap<String, DeviceBattery> = HashMap::new();

        for dev in raw_devices {
            let key = Self::dedup_key(&dev);
            match merged.get_mut(&key) {
                Some(existing) => {
                    let incoming_prio = Self::source_priority(&dev.source);
                    let existing_prio = Self::source_priority(&existing.source);
                    if incoming_prio > existing_prio
                        || (incoming_prio == existing_prio
                            && dev.percent.is_some()
                            && existing.percent.is_none())
                    {
                        let mut winner = dev;
                        if winner.sub_batteries.is_empty() && !existing.sub_batteries.is_empty() {
                            winner.sub_batteries = std::mem::take(&mut existing.sub_batteries);
                        }
                        if winner.raw_name.is_none() {
                            winner.raw_name = existing.raw_name.take();
                        }
                        *existing = winner;
                    } else if existing.sub_batteries.is_empty() && !dev.sub_batteries.is_empty() {
                        existing.sub_batteries = dev.sub_batteries;
                    }
                }
                None => {
                    merged.insert(key, dev);
                }
            }
        }

        let mut devices: Vec<DeviceBattery> = merged.into_values().collect();
        let mut notifications = Vec::new();

        for dev in &mut devices {
            if dev.category == DeviceCategory::Headphones
                && (!dev.sub_batteries.is_empty()
                    || dev
                        .raw_name
                        .as_deref()
                        .map(DeviceBattery::infer_category_from_name)
                        == Some(DeviceCategory::Earbuds))
            {
                dev.category = DeviceCategory::Earbuds;
            }
            dev.name = if config.show_device_names {
                dev.raw_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| dev.category.label(config.language))
                    .to_string()
            } else {
                dev.category.label(config.language).to_string()
            };

            if let Some(alias) = config.aliases.get(&dev.id) {
                dev.alias = Some(alias.clone());
            }
            dev.hidden = config.hidden_devices.contains(&dev.id);

            if let Some(pct) = dev.percent {
                self.record_history(&dev.id, dev.updated_at_epoch, pct, dev.charging);
                if dev.estimated_hours_left.is_none() {
                    dev.estimated_hours_left = self.estimate_hours_left(&dev.id, pct, dev.charging);
                }
                if config.notifications_enabled && !dev.hidden {
                    if let Some(event) = self.evaluate_alert(dev, pct, config) {
                        notifications.push(event);
                    }
                }
            }
        }

        devices.sort_by(|a, b| {
            a.hidden
                .cmp(&b.hidden)
                .then_with(|| {
                    a.percent
                        .unwrap_or(u8::MAX)
                        .cmp(&b.percent.unwrap_or(u8::MAX))
                })
                .then_with(|| a.display_name().cmp(b.display_name()))
        });

        (devices, notifications)
    }

    fn record_history(&mut self, id: &str, epoch: u64, percent: u8, charging: ChargingState) {
        let queue = self.history.entry(id.to_string()).or_default();
        if charging == ChargingState::Charging {
            queue.clear();
            return;
        }
        if let Some(&(last_ts, last_pct)) = queue.back() {
            if epoch <= last_ts || (last_pct == percent && epoch - last_ts < 60) {
                return;
            }
        }
        queue.push_back((epoch, percent));
        while queue.len() > MAX_HISTORY_POINTS {
            queue.pop_front();
        }
    }

    fn estimate_hours_left(
        &self,
        id: &str,
        current_pct: u8,
        charging: ChargingState,
    ) -> Option<f32> {
        if charging != ChargingState::Discharging {
            return None;
        }
        let queue = self.history.get(id)?;
        let (first_ts, first_pct) = *queue.front()?;
        let (last_ts, last_pct) = *queue.back()?;
        let elapsed_secs = last_ts.saturating_sub(first_ts);
        if elapsed_secs < 300 || first_pct <= last_pct {
            return None;
        }
        let drop = (first_pct - last_pct) as f32;
        let rate_per_hour = drop / (elapsed_secs as f32 / 3600.0);
        if rate_per_hour <= 0.05 {
            return None;
        }
        Some(((current_pct as f32) / rate_per_hour * 10.0).round() / 10.0)
    }

    fn evaluate_alert(
        &mut self,
        dev: &DeviceBattery,
        percent: u8,
        config: &AppConfig,
    ) -> Option<NotificationEvent> {
        let state = self.alerts.entry(dev.id.clone()).or_default();

        if dev.charging == ChargingState::Charging || dev.charging == ChargingState::Full {
            if percent > config.critical_threshold.saturating_add(HYSTERESIS_CRIT_RESET) {
                state.critical_sent = false;
            }
            if percent > config.low_threshold.saturating_add(HYSTERESIS_LOW_RESET) {
                state.low_sent = false;
            }
            return None;
        }

        if percent > config.low_threshold.saturating_add(HYSTERESIS_LOW_RESET) {
            state.low_sent = false;
        }
        if percent > config.critical_threshold.saturating_add(HYSTERESIS_CRIT_RESET) {
            state.critical_sent = false;
        }

        if percent <= config.critical_threshold && !state.critical_sent {
            state.critical_sent = true;
            state.low_sent = true;
            return Some(NotificationEvent {
                device_id: dev.id.clone(),
                device_name: dev.display_name().to_string(),
                percent,
                threshold: config.critical_threshold,
                is_critical: true,
            });
        }

        if percent <= config.low_threshold && !state.low_sent {
            state.low_sent = true;
            return Some(NotificationEvent {
                device_id: dev.id.clone(),
                device_name: dev.display_name().to_string(),
                percent,
                threshold: config.low_threshold,
                is_critical: false,
            });
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ConnectionKind, DeviceCategory, SubBattery};

    fn make_dev(
        id: &str,
        raw_name: Option<&str>,
        cat: DeviceCategory,
        pct: u8,
        source: &str,
        epoch: u64,
    ) -> DeviceBattery {
        DeviceBattery {
            id: id.into(),
            name: cat.label_ru().into(),
            raw_name: raw_name.map(str::to_string),
            alias: None,
            category: cat,
            connection: ConnectionKind::UsbDongle,
            percent: Some(pct),
            sub_batteries: vec![],
            charging: ChargingState::Discharging,
            voltage_mv: None,
            source: source.into(),
            updated_at_epoch: epoch,
            estimated_hours_left: None,
            hidden: false,
        }
    }

    #[test]
    fn uses_category_label_by_default_and_deduplicates_by_raw_name() {
        let mut agg = DeviceAggregator::new();
        let cfg = AppConfig::default();

        let upower = make_dev(
            "upower:mouse",
            Some("Wireless Gaming Mouse"),
            DeviceCategory::Mouse,
            70,
            "upower",
            1000,
        );
        let mut hid = make_dev(
            "hid:mouse:1",
            Some("Wireless Gaming Mouse"),
            DeviceCategory::Mouse,
            72,
            "hid-battery",
            1000,
        );
        hid.voltage_mv = Some(3900);

        let (devices, _) = agg.ingest(vec![upower, hid], &cfg);
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].source, "hid-battery");
        assert_eq!(devices[0].name, "Mouse");
        assert_eq!(devices[0].percent, Some(72));
        assert_eq!(devices[0].voltage_mv, Some(3900));

        let ru_cfg = AppConfig {
            language: crate::config::UiLanguage::Ru,
            ..Default::default()
        };
        let (ru_devices, _) = agg.ingest(
            vec![make_dev(
                "hid:mouse:1",
                Some("Wireless Gaming Mouse"),
                DeviceCategory::Mouse,
                72,
                "hid-battery",
                1001,
            )],
            &ru_cfg,
        );
        assert_eq!(ru_devices[0].name, "Мышь");
    }

    #[test]
    fn keeps_two_different_devices_of_same_category_separate() {
        let mut agg = DeviceAggregator::new();
        let cfg = AppConfig::default();

        let m1 = make_dev("hid:1", Some("Mouse A"), DeviceCategory::Mouse, 80, "hid", 100);
        let m2 = make_dev("hid:2", Some("Mouse B"), DeviceCategory::Mouse, 50, "hid", 100);

        let (devices, _) = agg.ingest(vec![m1, m2], &cfg);
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].name, "Mouse");
        assert_eq!(devices[1].name, "Mouse");
    }

    #[test]
    fn notification_hysteresis_prevents_spam() {
        let mut agg = DeviceAggregator::new();
        let cfg = AppConfig::default(); // low=25, critical=10

        // Drop to 24% -> 1 low alert
        let (_, alerts1) = agg.ingest(
            vec![make_dev("m1", None, DeviceCategory::Mouse, 24, "hid", 100)],
            &cfg,
        );
        assert_eq!(alerts1.len(), 1);
        assert!(!alerts1[0].is_critical);

        // Bounce to 26% (still inside hysteresis <= 30%) and back to 22% -> no duplicate alert
        let (_, alerts2) = agg.ingest(
            vec![make_dev("m1", None, DeviceCategory::Mouse, 26, "hid", 200)],
            &cfg,
        );
        assert!(alerts2.is_empty());
        let (_, alerts3) = agg.ingest(
            vec![make_dev("m1", None, DeviceCategory::Mouse, 22, "hid", 300)],
            &cfg,
        );
        assert!(alerts3.is_empty());

        let (_, alerts4) = agg.ingest(
            vec![make_dev("m1", None, DeviceCategory::Mouse, 9, "hid", 400)],
            &cfg,
        );
        assert_eq!(alerts4.len(), 1);
        assert!(alerts4[0].is_critical);

        let mut charging = make_dev("m1", None, DeviceCategory::Mouse, 35, "hid", 500);
        charging.charging = ChargingState::Charging;
        let (_, alerts5) = agg.ingest(vec![charging], &cfg);
        assert!(alerts5.is_empty());

        let (_, alerts6) = agg.ingest(
            vec![make_dev("m1", None, DeviceCategory::Mouse, 24, "hid", 600)],
            &cfg,
        );
        assert_eq!(alerts6.len(), 1);
        assert!(!alerts6[0].is_critical);
    }

    #[test]
    fn estimates_remaining_hours_from_discharge_history() {
        let mut agg = DeviceAggregator::new();
        let cfg = AppConfig::default();

        agg.ingest(
            vec![make_dev("m1", None, DeviceCategory::Mouse, 80, "hid", 1000)],
            &cfg,
        );
        let (devs, _) = agg.ingest(
            vec![make_dev("m1", None, DeviceCategory::Mouse, 70, "hid", 4600)],
            &cfg,
        );
        assert_eq!(devs[0].estimated_hours_left, Some(7.0));
    }

    #[test]
    fn promotes_headphones_with_sub_batteries_to_earbuds() {
        let mut agg = DeviceAggregator::new();
        let cfg = AppConfig::default();

        let mut dev = make_dev("bz:1", Some("BT Audio"), DeviceCategory::Headphones, 80, "bluez", 100);
        dev.sub_batteries.push(SubBattery {
            label: "L".into(),
            percent: 80,
            charging: ChargingState::Discharging,
        });
        let (devs, _) = agg.ingest(vec![dev], &cfg);
        assert_eq!(devs[0].category, DeviceCategory::Earbuds);
    }
}
