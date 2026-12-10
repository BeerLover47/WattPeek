use crate::config::AppConfig;
use crate::model::{ChargingState, DeviceBattery, DeviceCategory, NotificationEvent};
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_HISTORY_POINTS: usize = 60;
const HYSTERESIS_LOW_RESET: u8 = 5;
const HYSTERESIS_CRIT_RESET: u8 = 3;
const FULL_CHARGE_RESET_THRESHOLD: u8 = 95;
const SLEEP_CACHE_TTL_SECS: u64 = 86_400;

#[derive(Debug, Default, Clone, Copy)]
struct AlertState {
    low_sent: bool,
    critical_sent: bool,
    seen_charging_or_below_full: bool,
    full_sent: bool,
}

/// Aggregates devices from multiple providers, deduplicates, estimates runtime, and manages alert hysteresis.
pub struct DeviceAggregator {
    history: HashMap<String, VecDeque<(u64, u8)>>,
    alerts: HashMap<String, AlertState>,
    last_seen: HashMap<String, DeviceBattery>,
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
            last_seen: HashMap::new(),
        }
    }

    /// Returns a cloned snapshot of recorded battery history for devices with at least one point.
    pub fn history_snapshot(&self) -> HashMap<String, Vec<(u64, u8)>> {
        self.history
            .iter()
            .filter(|(_, q)| !q.is_empty())
            .map(|(id, q)| (id.clone(), q.iter().copied().collect()))
            .collect()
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
        let now_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        self.ingest_at(raw_devices, config, now_epoch)
    }

    /// Deterministic variant of [`Self::ingest`] using an explicit `now_epoch` for cache TTL evaluation.
    pub fn ingest_at(
        &mut self,
        raw_devices: Vec<DeviceBattery>,
        config: &AppConfig,
        now_epoch: u64,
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
        let mut active_ids = HashSet::with_capacity(devices.len());
        let mut active_dedup_keys = HashSet::with_capacity(devices.len());

        for dev in &mut devices {
            dev.sleeping = false;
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

            dev.hidden = config.hidden_devices.contains(&dev.id);

            active_ids.insert(dev.id.clone());
            active_dedup_keys.insert(Self::dedup_key(dev));

            if let Some(pct) = dev.percent {
                self.record_history(&dev.id, dev.updated_at_epoch, pct, dev.charging);
                if dev.estimated_hours_left.is_none() {
                    dev.estimated_hours_left = self.estimate_hours_left(&dev.id, pct, dev.charging);
                }
                if !dev.id.starts_with("mock:") {
                    self.last_seen.insert(dev.id.clone(), dev.clone());
                }
                if let Some(event) = self.evaluate_alert(dev, pct, config) {
                    notifications.push(event);
                }
            }
        }

        // Prune sleeping cache entries older than 24 hours.
        self.last_seen.retain(|_, cached| {
            now_epoch.saturating_sub(cached.updated_at_epoch) <= SLEEP_CACHE_TTL_SECS
        });

        if config.show_sleeping && !config.demo_mode {
            for (id, cached) in &self.last_seen {
                if active_ids.contains(id) || active_dedup_keys.contains(&Self::dedup_key(cached)) {
                    continue;
                }
                let mut sleeping_dev = cached.clone();
                sleeping_dev.sleeping = true;
                sleeping_dev.charging = ChargingState::Unknown;
                sleeping_dev.estimated_hours_left = None;
                sleeping_dev.name = if config.show_device_names {
                    sleeping_dev
                        .raw_name
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| sleeping_dev.category.label(config.language))
                        .to_string()
                } else {
                    sleeping_dev.category.label(config.language).to_string()
                };
                sleeping_dev.hidden = config.hidden_devices.contains(&sleeping_dev.id);
                devices.push(sleeping_dev);
            }
        }

        devices.sort_by(|a, b| {
            a.hidden
                .cmp(&b.hidden)
                .then_with(|| a.sleeping.cmp(&b.sleeping))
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
        if dev.sleeping {
            return None;
        }

        let state = self.alerts.entry(dev.id.clone()).or_default();

        if percent < FULL_CHARGE_RESET_THRESHOLD {
            state.full_sent = false;
        }

        let is_full = dev.charging == ChargingState::Full
            || (dev.charging == ChargingState::Charging && percent >= 100);

        if is_full {
            if percent
                > config
                    .critical_threshold
                    .saturating_add(HYSTERESIS_CRIT_RESET)
            {
                state.critical_sent = false;
            }
            if percent > config.low_threshold.saturating_add(HYSTERESIS_LOW_RESET) {
                state.low_sent = false;
            }
            if state.seen_charging_or_below_full
                && !state.full_sent
                && config.notifications_enabled
                && config.notify_full_charge
                && !dev.hidden
                && !dev.id.starts_with("mock:")
            {
                state.full_sent = true;
                state.seen_charging_or_below_full = false;
                return Some(NotificationEvent::FullCharge {
                    device_id: dev.id.clone(),
                    device_name: dev.display_name().to_string(),
                });
            }
            return None;
        }

        if dev.charging == ChargingState::Charging || percent < 100 {
            state.seen_charging_or_below_full = true;
        }

        if dev.charging == ChargingState::Charging {
            if percent
                > config
                    .critical_threshold
                    .saturating_add(HYSTERESIS_CRIT_RESET)
            {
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
        if percent
            > config
                .critical_threshold
                .saturating_add(HYSTERESIS_CRIT_RESET)
        {
            state.critical_sent = false;
        }

        if !config.notifications_enabled || dev.hidden {
            return None;
        }

        if percent <= config.critical_threshold && !state.critical_sent {
            state.critical_sent = true;
            state.low_sent = true;
            return Some(NotificationEvent::LowBattery {
                device_id: dev.id.clone(),
                device_name: dev.display_name().to_string(),
                percent,
                threshold: config.critical_threshold,
                is_critical: true,
            });
        }

        if percent <= config.low_threshold && !state.low_sent {
            state.low_sent = true;
            return Some(NotificationEvent::LowBattery {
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
            sleeping: false,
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

        let m1 = make_dev(
            "hid:1",
            Some("Mouse A"),
            DeviceCategory::Mouse,
            80,
            "hid",
            100,
        );
        let m2 = make_dev(
            "hid:2",
            Some("Mouse B"),
            DeviceCategory::Mouse,
            50,
            "hid",
            100,
        );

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
        assert!(matches!(
            alerts1[0],
            NotificationEvent::LowBattery {
                is_critical: false,
                ..
            }
        ));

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
        assert!(matches!(
            alerts4[0],
            NotificationEvent::LowBattery {
                is_critical: true,
                ..
            }
        ));

        let mut charging = make_dev("m1", None, DeviceCategory::Mouse, 35, "hid", 500);
        charging.charging = ChargingState::Charging;
        let (_, alerts5) = agg.ingest(vec![charging], &cfg);
        assert!(alerts5.is_empty());

        let (_, alerts6) = agg.ingest(
            vec![make_dev("m1", None, DeviceCategory::Mouse, 24, "hid", 600)],
            &cfg,
        );
        assert_eq!(alerts6.len(), 1);
        assert!(matches!(
            alerts6[0],
            NotificationEvent::LowBattery {
                is_critical: false,
                ..
            }
        ));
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
        let hist = agg.history_snapshot();
        assert_eq!(hist.get("m1"), Some(&vec![(1000, 80), (4600, 70)]));
    }

    #[test]
    fn promotes_headphones_with_sub_batteries_to_earbuds() {
        let mut agg = DeviceAggregator::new();
        let cfg = AppConfig::default();

        let mut dev = make_dev(
            "bz:1",
            Some("BT Audio"),
            DeviceCategory::Headphones,
            80,
            "bluez",
            100,
        );
        dev.sub_batteries.push(SubBattery {
            label: "L".into(),
            percent: 80,
            charging: ChargingState::Discharging,
        });
        let (devs, _) = agg.ingest(vec![dev], &cfg);
        assert_eq!(devs[0].category, DeviceCategory::Earbuds);
    }

    #[test]
    fn sleeping_device_retained_hidden_and_cleared_on_wakeup() {
        let mut agg = DeviceAggregator::new();
        let mut cfg = AppConfig {
            show_sleeping: true,
            ..Default::default()
        };

        let mut mouse = make_dev(
            "hid:m1",
            Some("Mouse A"),
            DeviceCategory::Mouse,
            65,
            "hid",
            1_000,
        );
        mouse.charging = ChargingState::Charging;
        let (devs1, _) = agg.ingest_at(vec![mouse], &cfg, 1_000);
        assert_eq!(devs1.len(), 1);
        assert!(!devs1[0].sleeping);

        // Next poll: mouse disappears (went to sleep), keyboard is active.
        let kbd = make_dev(
            "hid:k1",
            Some("Keyboard A"),
            DeviceCategory::Keyboard,
            90,
            "hid",
            1_300,
        );
        let (devs2, alerts2) = agg.ingest_at(vec![kbd], &cfg, 1_300);
        assert!(alerts2.is_empty());
        assert_eq!(devs2.len(), 2);
        // Active device sorted first, sleeping device second.
        assert_eq!(devs2[0].id, "hid:k1");
        assert!(!devs2[0].sleeping);
        assert_eq!(devs2[1].id, "hid:m1");
        assert!(devs2[1].sleeping);
        assert_eq!(devs2[1].percent, Some(65));
        assert_eq!(devs2[1].charging, ChargingState::Unknown);
        assert_eq!(devs2[1].updated_at_epoch, 1_000);

        // With show_sleeping = false, sleeping device is omitted.
        cfg.show_sleeping = false;
        let (devs3, _) = agg.ingest_at(vec![], &cfg, 1_400);
        assert!(devs3.is_empty());

        // Re-enable show_sleeping and wake the mouse up -> mouse sleeping cleared, keyboard now sleeping.
        cfg.show_sleeping = true;
        let woke = make_dev(
            "hid:m1",
            Some("Mouse A"),
            DeviceCategory::Mouse,
            64,
            "hid",
            1_500,
        );
        let (devs4, _) = agg.ingest_at(vec![woke], &cfg, 1_500);
        assert_eq!(devs4.len(), 2);
        assert_eq!(devs4[0].id, "hid:m1");
        assert!(!devs4[0].sleeping);
        assert_eq!(devs4[0].percent, Some(64));
        assert_eq!(devs4[1].id, "hid:k1");
        assert!(devs4[1].sleeping);

        // After > 24 hours without polling, sleeping cache entry is pruned.
        let (devs5, _) = agg.ingest_at(vec![], &cfg, 1_500 + SLEEP_CACHE_TTL_SECS + 1);
        assert!(devs5.is_empty());
    }

    #[test]
    fn full_charge_notification_fires_once_with_hysteresis() {
        let mut agg = DeviceAggregator::new();
        let cfg = AppConfig::default();

        // Charging at 90% -> arms full-charge detector, no alert yet.
        let mut d1 = make_dev(
            "hid:m1",
            Some("Mouse A"),
            DeviceCategory::Mouse,
            90,
            "hid",
            100,
        );
        d1.charging = ChargingState::Charging;
        let (_, alerts1) = agg.ingest_at(vec![d1], &cfg, 100);
        assert!(alerts1.is_empty());

        // Reaches 100% while charging -> fires FullCharge once.
        let mut d2 = make_dev(
            "hid:m1",
            Some("Mouse A"),
            DeviceCategory::Mouse,
            100,
            "hid",
            200,
        );
        d2.charging = ChargingState::Charging;
        let (_, alerts2) = agg.ingest_at(vec![d2], &cfg, 200);
        assert_eq!(
            alerts2,
            vec![NotificationEvent::FullCharge {
                device_id: "hid:m1".into(),
                device_name: "Mouse".into(),
            }]
        );

        // Stays Full at 100% -> no duplicate alert.
        let mut d3 = make_dev(
            "hid:m1",
            Some("Mouse A"),
            DeviceCategory::Mouse,
            100,
            "hid",
            300,
        );
        d3.charging = ChargingState::Full;
        let (_, alerts3) = agg.ingest_at(vec![d3], &cfg, 300);
        assert!(alerts3.is_empty());

        // Brief dip to 97% discharging and back to 100% Full -> still suppressed (>= 95%).
        let d4 = make_dev(
            "hid:m1",
            Some("Mouse A"),
            DeviceCategory::Mouse,
            97,
            "hid",
            400,
        );
        let (_, alerts4) = agg.ingest_at(vec![d4], &cfg, 400);
        assert!(alerts4.is_empty());

        let mut d5 = make_dev(
            "hid:m1",
            Some("Mouse A"),
            DeviceCategory::Mouse,
            100,
            "hid",
            500,
        );
        d5.charging = ChargingState::Full;
        let (_, alerts5) = agg.ingest_at(vec![d5], &cfg, 500);
        assert!(alerts5.is_empty());

        // Discharges below 95% (to 94%) -> resets hysteresis.
        let d6 = make_dev(
            "hid:m1",
            Some("Mouse A"),
            DeviceCategory::Mouse,
            94,
            "hid",
            600,
        );
        let (_, alerts6) = agg.ingest_at(vec![d6], &cfg, 600);
        assert!(alerts6.is_empty());

        // Charges back to Full -> fires FullCharge again.
        let mut d7 = make_dev(
            "hid:m1",
            Some("Mouse A"),
            DeviceCategory::Mouse,
            100,
            "hid",
            700,
        );
        d7.charging = ChargingState::Full;
        let (_, alerts7) = agg.ingest_at(vec![d7], &cfg, 700);
        assert_eq!(alerts7.len(), 1);
        assert!(matches!(alerts7[0], NotificationEvent::FullCharge { .. }));
    }

    #[test]
    fn history_snapshot_tracks_discharging_and_excludes_empty_or_charging() {
        let mut agg = DeviceAggregator::new();
        let cfg = AppConfig::default();

        // Empty initially.
        assert!(agg.history_snapshot().is_empty());

        // Device with no percent produces no history entry.
        let mut unknown_pct = make_dev(
            "hid:u1",
            Some("Unknown"),
            DeviceCategory::Mouse,
            0,
            "hid",
            100,
        );
        unknown_pct.percent = None;
        agg.ingest_at(vec![unknown_pct], &cfg, 100);
        assert!(agg.history_snapshot().is_empty());

        // Charging device produces no history entry.
        let mut charging_only = make_dev(
            "hid:c1",
            Some("Charger"),
            DeviceCategory::Keyboard,
            50,
            "hid",
            100,
        );
        charging_only.charging = ChargingState::Charging;
        agg.ingest_at(vec![charging_only], &cfg, 100);
        assert!(agg.history_snapshot().is_empty());

        // Discharging devices record exact (epoch, percent) points.
        let m1 = make_dev(
            "hid:m1",
            Some("Mouse A"),
            DeviceCategory::Mouse,
            85,
            "hid",
            1000,
        );
        let k1 = make_dev(
            "hid:k1",
            Some("Kbd A"),
            DeviceCategory::Keyboard,
            60,
            "hid",
            1000,
        );
        agg.ingest_at(vec![m1, k1], &cfg, 1000);

        // Same percent within <60s is skipped; percent change or >=60s is recorded.
        let m1_dup = make_dev(
            "hid:m1",
            Some("Mouse A"),
            DeviceCategory::Mouse,
            85,
            "hid",
            1030,
        );
        let k1_drop = make_dev(
            "hid:k1",
            Some("Kbd A"),
            DeviceCategory::Keyboard,
            59,
            "hid",
            1030,
        );
        agg.ingest_at(vec![m1_dup, k1_drop], &cfg, 1030);

        let m1_next = make_dev(
            "hid:m1",
            Some("Mouse A"),
            DeviceCategory::Mouse,
            84,
            "hid",
            1120,
        );
        let k1_steady = make_dev(
            "hid:k1",
            Some("Kbd A"),
            DeviceCategory::Keyboard,
            59,
            "hid",
            1120,
        );
        agg.ingest_at(vec![m1_next, k1_steady], &cfg, 1120);

        let snap = agg.history_snapshot();
        assert_eq!(snap.len(), 2);
        assert_eq!(snap.get("hid:m1"), Some(&vec![(1000, 85), (1120, 84)]));
        assert_eq!(
            snap.get("hid:k1"),
            Some(&vec![(1000, 60), (1030, 59), (1120, 59)])
        );

        // Switching m1 to Charging clears its history and excludes it from history_snapshot(),
        // while leaving k1 intact.
        let mut m1_charging = make_dev(
            "hid:m1",
            Some("Mouse A"),
            DeviceCategory::Mouse,
            86,
            "hid",
            1200,
        );
        m1_charging.charging = ChargingState::Charging;
        agg.ingest_at(vec![m1_charging], &cfg, 1200);

        let snap_after_charge = agg.history_snapshot();
        assert!(!snap_after_charge.contains_key("hid:m1"));
        assert_eq!(
            snap_after_charge.get("hid:k1"),
            Some(&vec![(1000, 60), (1030, 59), (1120, 59)])
        );

        // Resuming discharge on m1 starts a fresh history series.
        let m1_resumed = make_dev(
            "hid:m1",
            Some("Mouse A"),
            DeviceCategory::Mouse,
            95,
            "hid",
            1300,
        );
        agg.ingest_at(vec![m1_resumed], &cfg, 1300);
        assert_eq!(
            agg.history_snapshot().get("hid:m1"),
            Some(&vec![(1300, 95)])
        );
    }
}
