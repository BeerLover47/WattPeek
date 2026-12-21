use crate::config::AppConfig;
use crate::model::{ChargingState, DeviceBattery, DeviceCategory, NotificationEvent};
use std::collections::{HashMap, HashSet, VecDeque};
#[cfg(test)]
use std::time::{SystemTime, UNIX_EPOCH};

const HISTORY_RETENTION_SECS: u64 = 7 * 86_400;
const MAX_HISTORY_POINTS: usize = 2048;
const HISTORY_MIN_DEDUP_SECS: u64 = 300;
const DISCHARGE_MAX_SEGMENT_SECS: u64 = 45 * 60;
const DISCHARGE_MIN_ACTIVE_SECS: u64 = 30 * 60;
const DISCHARGE_MIN_DROP_PCT: u64 = 2;
const HYSTERESIS_LOW_RESET: u8 = 5;
const HYSTERESIS_CRIT_RESET: u8 = 3;
const FULL_CHARGE_RESET_THRESHOLD: u8 = 95;
const SLEEP_CACHE_TTL_SECS: u64 = 86_400;

/// Summary statistics computed from a device's battery history window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DischargeStats {
    pub min_pct: u8,
    pub max_pct: u8,
    pub drain_pct_per_hour: Option<f32>,
    pub estimated_hours_left: Option<f32>,
}

/// Analyzes battery history over active discharge segments only (ignoring charging rises,
/// long sleep/offline gaps > 45m, and sub-threshold sensor jitter).
pub fn analyze_discharge(history: &[(u64, u8)], current_percent: Option<u8>) -> DischargeStats {
    if history.is_empty() {
        let fallback = current_percent.map(|p| p.min(100)).unwrap_or(0);
        return DischargeStats {
            min_pct: fallback,
            max_pct: fallback,
            drain_pct_per_hour: None,
            estimated_hours_left: None,
        };
    }

    let (min_pct, max_pct) = history.iter().fold((100_u8, 0_u8), |(lo, hi), &(_, p)| {
        let p = p.min(100);
        (lo.min(p), hi.max(p))
    });

    let mut active_secs: u64 = 0;
    let mut total_drop: u64 = 0;

    for pair in history.windows(2) {
        let (t_prev, p_prev) = (pair[0].0, pair[0].1.min(100));
        let (t_next, p_next) = (pair[1].0, pair[1].1.min(100));
        if t_next <= t_prev {
            continue;
        }
        let dt = t_next - t_prev;
        if (1..=DISCHARGE_MAX_SEGMENT_SECS).contains(&dt) && p_next <= p_prev {
            active_secs = active_secs.saturating_add(dt);
            total_drop = total_drop.saturating_add(u64::from(p_prev - p_next));
        }
    }

    if active_secs < DISCHARGE_MIN_ACTIVE_SECS || total_drop < DISCHARGE_MIN_DROP_PCT {
        return DischargeStats {
            min_pct,
            max_pct,
            drain_pct_per_hour: None,
            estimated_hours_left: None,
        };
    }

    let rate = (total_drop as f32) / (active_secs as f32 / 3600.0);
    if !rate.is_finite() || rate <= 0.0 {
        return DischargeStats {
            min_pct,
            max_pct,
            drain_pct_per_hour: None,
            estimated_hours_left: None,
        };
    }

    let cur = current_percent
        .or_else(|| history.last().map(|&(_, p)| p))
        .map(|p| p.min(100));
    let estimated_hours_left = cur.map(|pct| {
        let raw = ((pct as f32) / rate).clamp(0.1, 999.0);
        (raw * 10.0).round() / 10.0
    });

    DischargeStats {
        min_pct,
        max_pct,
        drain_pct_per_hour: Some(rate),
        estimated_hours_left,
    }
}

fn apply_user_overrides(dev: &mut DeviceBattery, config: &AppConfig) {
    if let Some(&cat) = config.device_categories.get(&dev.id) {
        dev.category = cat;
    }

    let alias = config
        .device_aliases
        .get(&dev.id)
        .map(String::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());

    dev.name = if let Some(alias) = alias {
        alias.to_string()
    } else if config.show_device_names {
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
}

#[derive(Debug, Default, Clone, Copy)]
struct AlertState {
    low_sent: bool,
    critical_sent: bool,
    seen_charging: bool,
    seen_charging_or_below_full: bool,
    full_sent: bool,
}

/// Aggregates devices from multiple providers, deduplicates, estimates runtime, and manages alert hysteresis.
pub struct DeviceAggregator {
    history: HashMap<String, VecDeque<(u64, u8)>>,
    history_dirty: bool,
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
            history_dirty: false,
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

    /// Exports persisted history for real (non-mock) devices.
    pub fn export_history(&self) -> HashMap<String, Vec<(u64, u8)>> {
        self.history
            .iter()
            .filter(|(id, q)| !id.starts_with("mock:") && !q.is_empty())
            .map(|(id, q)| (id.clone(), q.iter().copied().collect()))
            .collect()
    }

    /// Imports persisted history, pruning points older than 7 days and capping at `MAX_HISTORY_POINTS`.
    pub fn import_history(&mut self, data: HashMap<String, Vec<(u64, u8)>>, now_epoch: u64) {
        let cutoff = now_epoch.saturating_sub(HISTORY_RETENTION_SECS);
        for (id, points) in data {
            if id.starts_with("mock:") {
                continue;
            }
            let mut filtered: Vec<(u64, u8)> = points
                .into_iter()
                .filter(|&(ts, _)| ts >= cutoff)
                .map(|(ts, pct)| (ts, pct.min(100)))
                .collect();
            if filtered.is_empty() {
                continue;
            }
            filtered.sort_by_key(|&(ts, _)| ts);
            if filtered.len() > MAX_HISTORY_POINTS {
                let drop_count = filtered.len() - MAX_HISTORY_POINTS;
                filtered.drain(..drop_count);
            }
            self.history.insert(id, VecDeque::from(filtered));
        }
    }

    /// Returns true if new history points were recorded since the last call to [`Self::take_history_dirty`].
    pub fn take_history_dirty(&mut self) -> bool {
        std::mem::replace(&mut self.history_dirty, false)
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
    #[cfg(test)]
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
            let auto_category = dev.category;
            apply_user_overrides(dev, config);

            active_ids.insert(dev.id.clone());
            active_dedup_keys.insert(Self::dedup_key(dev));

            if let Some(pct) = dev.percent {
                if !dev.id.starts_with("mock:") {
                    self.record_history(&dev.id, dev.updated_at_epoch, pct);
                }
                if dev.estimated_hours_left.is_none() {
                    dev.estimated_hours_left = self.estimate_hours_left(&dev.id, pct, dev.charging);
                }
                if !dev.id.starts_with("mock:") {
                    let mut cached = dev.clone();
                    cached.category = auto_category;
                    self.last_seen.insert(dev.id.clone(), cached);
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
                apply_user_overrides(&mut sleeping_dev, config);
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

    fn record_history(&mut self, id: &str, epoch: u64, percent: u8) {
        let queue = self.history.entry(id.to_string()).or_default();
        let cutoff = epoch.saturating_sub(HISTORY_RETENTION_SECS);
        while let Some(&(front_ts, _)) = queue.front() {
            if front_ts < cutoff {
                queue.pop_front();
            } else {
                break;
            }
        }
        let pct = percent.min(100);
        if let Some(&(last_ts, last_pct)) = queue.back() {
            if epoch <= last_ts || (last_pct == pct && epoch - last_ts < HISTORY_MIN_DEDUP_SECS) {
                return;
            }
        }
        queue.push_back((epoch, pct));
        while queue.len() > MAX_HISTORY_POINTS {
            queue.pop_front();
        }
        self.history_dirty = true;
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
        let points: Vec<(u64, u8)> = queue.iter().copied().collect();
        analyze_discharge(&points, Some(current_pct)).estimated_hours_left
    }

    fn evaluate_alert(
        &mut self,
        dev: &DeviceBattery,
        percent: u8,
        config: &AppConfig,
    ) -> Option<NotificationEvent> {
        if dev.sleeping || dev.id.starts_with("mock:") {
            return None;
        }

        let state = self.alerts.entry(dev.id.clone()).or_default();

        if dev.charging == ChargingState::Charging {
            state.seen_charging = true;
        }

        if percent < FULL_CHARGE_RESET_THRESHOLD {
            state.full_sent = false;
            if dev.charging != ChargingState::Charging {
                state.seen_charging = false;
            }
        }

        let is_full = dev.charging == ChargingState::Full
            || (percent >= 100 && (dev.charging == ChargingState::Charging || state.seen_charging));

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
                && config.notify_full_charge
                && !dev.hidden
            {
                state.full_sent = true;
                state.seen_charging = false;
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

        agg.ingest_at(
            vec![make_dev("m1", None, DeviceCategory::Mouse, 80, "hid", 1000)],
            &cfg,
            1000,
        );
        agg.ingest_at(
            vec![make_dev("m1", None, DeviceCategory::Mouse, 75, "hid", 2800)],
            &cfg,
            2800,
        );
        let (devs, _) = agg.ingest_at(
            vec![make_dev("m1", None, DeviceCategory::Mouse, 70, "hid", 4600)],
            &cfg,
            4600,
        );
        assert_eq!(devs[0].estimated_hours_left, Some(7.0));
        let hist = agg.history_snapshot();
        assert_eq!(
            hist.get("m1"),
            Some(&vec![(1000, 80), (2800, 75), (4600, 70)])
        );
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
    fn history_snapshot_deduplicates_5min_and_preserves_across_charging() {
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

        // Same percent within < 5 minutes (300s) is skipped; percent change is recorded immediately.
        let m1_dup = make_dev(
            "hid:m1",
            Some("Mouse A"),
            DeviceCategory::Mouse,
            85,
            "hid",
            1200,
        );
        let k1_drop = make_dev(
            "hid:k1",
            Some("Kbd A"),
            DeviceCategory::Keyboard,
            59,
            "hid",
            1200,
        );
        agg.ingest_at(vec![m1_dup, k1_drop], &cfg, 1200);

        // After >= 5 minutes (300s) at same percent, a point is recorded.
        let m1_next = make_dev(
            "hid:m1",
            Some("Mouse A"),
            DeviceCategory::Mouse,
            84,
            "hid",
            1500,
        );
        let k1_steady = make_dev(
            "hid:k1",
            Some("Kbd A"),
            DeviceCategory::Keyboard,
            59,
            "hid",
            1500,
        );
        agg.ingest_at(vec![m1_next, k1_steady], &cfg, 1500);

        let snap = agg.history_snapshot();
        assert_eq!(snap.len(), 2);
        assert_eq!(snap.get("hid:m1"), Some(&vec![(1000, 85), (1500, 84)]));
        assert_eq!(
            snap.get("hid:k1"),
            Some(&vec![(1000, 60), (1200, 59), (1500, 59)])
        );

        // Switching m1 to Charging preserves 7-day history and appends the charging point.
        let mut m1_charging = make_dev(
            "hid:m1",
            Some("Mouse A"),
            DeviceCategory::Mouse,
            95,
            "hid",
            1800,
        );
        m1_charging.charging = ChargingState::Charging;
        agg.ingest_at(vec![m1_charging], &cfg, 1800);

        let snap_after_charge = agg.history_snapshot();
        assert_eq!(
            snap_after_charge.get("hid:m1"),
            Some(&vec![(1000, 85), (1500, 84), (1800, 95)])
        );
    }

    #[test]
    fn analyze_discharge_rejects_jitter_and_short_windows() {
        // Empty history.
        let empty = analyze_discharge(&[], Some(50));
        assert_eq!(empty.min_pct, 50);
        assert_eq!(empty.max_pct, 50);
        assert_eq!(empty.drain_pct_per_hour, None);
        assert_eq!(empty.estimated_hours_left, None);

        // 1% sensor noise over 40 minutes -> total_drop < 2%, must NOT forecast.
        let jitter = analyze_discharge(&[(0, 36), (1200, 35), (2400, 35)], Some(35));
        assert_eq!(jitter.min_pct, 35);
        assert_eq!(jitter.max_pct, 36);
        assert_eq!(jitter.drain_pct_per_hour, None);
        assert_eq!(jitter.estimated_hours_left, None);

        // 5% drop over only 20 minutes (< 30m minimum) -> must NOT forecast.
        let too_short = analyze_discharge(&[(0, 80), (600, 77), (1200, 75)], Some(75));
        assert_eq!(too_short.drain_pct_per_hour, None);
        assert_eq!(too_short.estimated_hours_left, None);
    }

    #[test]
    fn analyze_discharge_ignores_charging_and_long_gaps() {
        // Discharge 80 -> 76 over 40m (2x 20m segments), then 3-hour sleep gap,
        // then charging 76 -> 100 over 20m, then discharge 100 -> 98 over 20m.
        // Active discharge segments:
        //   (0..1200): drop 2%, dt 1200s
        //   (1200..2400): drop 2%, dt 1200s
        //   (2400..13200): dt = 10800s > 2700s -> ignored
        //   (13200..14400): 76 -> 100 (charging rise) -> ignored
        //   (14400..15600): drop 2%, dt 1200s
        // Total active: 3600s (1.0h), total drop: 6% => rate = 6.0%/h.
        // At current_percent = 98 => 98 / 6 = 16.333 -> 16.3h.
        let history = vec![
            (0, 80),
            (1200, 78),
            (2400, 76),
            (13_200, 76),
            (14_400, 100),
            (15_600, 98),
        ];
        let stats = analyze_discharge(&history, Some(98));
        assert_eq!(stats.min_pct, 76);
        assert_eq!(stats.max_pct, 100);
        let rate = stats.drain_pct_per_hour.expect("expected valid drain rate");
        assert!((rate - 6.0).abs() < 1e-3, "got rate {rate}");
        assert_eq!(stats.estimated_hours_left, Some(16.3));
    }

    #[test]
    fn import_and_export_history_prunes_older_than_7_days_and_caps_points() {
        let mut agg = DeviceAggregator::new();
        let now = 2_000_000_u64;
        let seven_days = 7 * 86_400_u64;

        let mut data = HashMap::new();
        data.insert(
            "hid:mouse".to_string(),
            vec![
                (now - seven_days - 100, 99), // too old -> pruned
                (now - seven_days, 90),       // exact boundary -> kept
                (now - 3600, 80),
                (now, 75),
            ],
        );
        data.insert("mock:mouse".to_string(), vec![(now, 50)]); // mock -> ignored
        data.insert(
            "hid:stale".to_string(),
            vec![(now - seven_days - 1, 50)], // all points expired -> dropped
        );

        agg.import_history(data, now);
        let exported = agg.export_history();
        assert_eq!(exported.len(), 1);
        assert!(!exported.contains_key("mock:mouse"));
        assert!(!exported.contains_key("hid:stale"));
        assert_eq!(
            exported.get("hid:mouse"),
            Some(&vec![(now - seven_days, 90), (now - 3600, 80), (now, 75)])
        );
    }

    #[test]
    fn full_charge_fires_independently_of_low_battery_toggle() {
        let mut agg = DeviceAggregator::new();
        let cfg = AppConfig {
            notifications_enabled: false,
            notify_full_charge: true,
            ..Default::default()
        };

        let mut charging = make_dev(
            "steelseries:hs1",
            Some("Arctis Nova 5"),
            DeviceCategory::Headphones,
            96,
            "hid",
            100,
        );
        charging.charging = ChargingState::Charging;
        let (_, alerts1) = agg.ingest_at(vec![charging], &cfg, 100);
        assert!(alerts1.is_empty());

        let mut full = make_dev(
            "steelseries:hs1",
            Some("Arctis Nova 5"),
            DeviceCategory::Headphones,
            100,
            "hid",
            200,
        );
        full.charging = ChargingState::Full;
        let (_, alerts2) = agg.ingest_at(vec![full], &cfg, 200);
        assert_eq!(alerts2.len(), 1);
        assert!(matches!(alerts2[0], NotificationEvent::FullCharge { .. }));
    }

    #[test]
    fn full_charge_fires_when_charging_cuts_off_to_discharging_at_100() {
        let mut agg = DeviceAggregator::new();
        let cfg = AppConfig::default();

        // Already unplugged at 100% on startup must NOT spuriously fire FullCharge.
        let initial_100 = make_dev("hid:m0", None, DeviceCategory::Mouse, 100, "hid", 50);
        let (_, alerts0) = agg.ingest_at(vec![initial_100], &cfg, 50);
        assert!(alerts0.is_empty());

        // Actively charging at 98%, then controller stops charging at 100% and reports Discharging.
        let mut charging = make_dev("hid:m1", None, DeviceCategory::Mouse, 98, "hid", 100);
        charging.charging = ChargingState::Charging;
        let (_, alerts1) = agg.ingest_at(vec![charging], &cfg, 100);
        assert!(alerts1.is_empty());

        let finished = make_dev("hid:m1", None, DeviceCategory::Mouse, 100, "hid", 200);
        let (_, alerts2) = agg.ingest_at(vec![finished], &cfg, 200);
        assert_eq!(alerts2.len(), 1);
        assert!(matches!(alerts2[0], NotificationEvent::FullCharge { .. }));

        // Subsequent 100% polls do not repeat the alert.
        let still_100 = make_dev("hid:m1", None, DeviceCategory::Mouse, 100, "hid", 300);
        let (_, alerts3) = agg.ingest_at(vec![still_100], &cfg, 300);
        assert!(alerts3.is_empty());
    }

    #[test]
    fn mock_devices_never_emit_desktop_notifications() {
        let mut agg = DeviceAggregator::new();
        let cfg = AppConfig::default();
        let pen = make_dev(
            "mock:pen",
            Some("Surface Pen"),
            DeviceCategory::Stylus,
            10,
            "mock",
            100,
        );
        let (_, alerts) = agg.ingest_at(vec![pen], &cfg, 100);
        assert!(alerts.is_empty());
    }

    #[test]
    fn custom_alias_overrides_category_label_and_raw_name() {
        let mut agg = DeviceAggregator::new();
        let mut cfg = AppConfig {
            show_device_names: false,
            ..Default::default()
        };
        cfg.device_aliases
            .insert("hid:m1".into(), "  Work Mouse  ".into());

        let (devs1, _) = agg.ingest_at(
            vec![make_dev(
                "hid:m1",
                Some("Logitech MX Master 3S"),
                DeviceCategory::Mouse,
                75,
                "hid",
                100,
            )],
            &cfg,
            100,
        );
        assert_eq!(devs1[0].name, "Work Mouse");

        cfg.show_device_names = true;
        let (devs2, _) = agg.ingest_at(
            vec![make_dev(
                "hid:m1",
                Some("Logitech MX Master 3S"),
                DeviceCategory::Mouse,
                75,
                "hid",
                200,
            )],
            &cfg,
            200,
        );
        assert_eq!(devs2[0].name, "Work Mouse");

        // Whitespace-only alias falls back to raw_name when show_device_names = true.
        cfg.device_aliases.insert("hid:m1".into(), "   ".into());
        let (devs3, _) = agg.ingest_at(
            vec![make_dev(
                "hid:m1",
                Some("Logitech MX Master 3S"),
                DeviceCategory::Mouse,
                75,
                "hid",
                300,
            )],
            &cfg,
            300,
        );
        assert_eq!(devs3[0].name, "Logitech MX Master 3S");
    }

    #[test]
    fn category_override_changes_category_label_and_beats_auto_earbuds_promotion() {
        let mut agg = DeviceAggregator::new();
        let mut cfg = AppConfig::default();
        cfg.device_categories
            .insert("hid:d1".into(), DeviceCategory::Gamepad);
        cfg.device_categories
            .insert("bz:1".into(), DeviceCategory::Headphones);

        let d1 = make_dev(
            "hid:d1",
            Some("Generic HID"),
            DeviceCategory::Other,
            60,
            "hid",
            100,
        );
        let mut bz = make_dev(
            "bz:1",
            Some("AirPods Pro"),
            DeviceCategory::Headphones,
            80,
            "bluez",
            100,
        );
        bz.sub_batteries.push(SubBattery {
            label: "L".into(),
            percent: 80,
            charging: ChargingState::Discharging,
        });

        let (devs, _) = agg.ingest_at(vec![d1, bz], &cfg, 100);
        let dev_d1 = devs.iter().find(|d| d.id == "hid:d1").unwrap();
        assert_eq!(dev_d1.category, DeviceCategory::Gamepad);
        assert_eq!(dev_d1.name, "Gamepad");

        let dev_bz = devs.iter().find(|d| d.id == "bz:1").unwrap();
        assert_eq!(dev_bz.category, DeviceCategory::Headphones);
    }

    #[test]
    fn overrides_apply_and_reset_on_sleeping_devices() {
        let mut agg = DeviceAggregator::new();
        let mut cfg = AppConfig {
            show_sleeping: true,
            ..Default::default()
        };
        cfg.device_categories
            .insert("hid:m1".into(), DeviceCategory::Stylus);

        let mouse = make_dev(
            "hid:m1",
            Some("Mouse A"),
            DeviceCategory::Mouse,
            65,
            "hid",
            1_000,
        );
        let (devs1, _) = agg.ingest_at(vec![mouse], &cfg, 1_000);
        assert_eq!(devs1[0].category, DeviceCategory::Stylus);
        assert_eq!(devs1[0].name, "Stylus");

        // Device goes to sleep; user adds alias and changes category override while sleeping.
        cfg.device_aliases
            .insert("hid:m1".into(), "Desk Pointer".into());
        cfg.device_categories
            .insert("hid:m1".into(), DeviceCategory::Keyboard);
        let (devs2, _) = agg.ingest_at(vec![], &cfg, 1_300);
        assert_eq!(devs2.len(), 1);
        assert!(devs2[0].sleeping);
        assert_eq!(devs2[0].category, DeviceCategory::Keyboard);
        assert_eq!(devs2[0].name, "Desk Pointer");

        // User removes both overrides while still sleeping -> restores auto-inferred Mouse category & label.
        cfg.device_aliases.clear();
        cfg.device_categories.clear();
        let (devs3, _) = agg.ingest_at(vec![], &cfg, 1_400);
        assert_eq!(devs3.len(), 1);
        assert!(devs3[0].sleeping);
        assert_eq!(devs3[0].category, DeviceCategory::Mouse);
        assert_eq!(devs3[0].name, "Mouse");
    }
}
