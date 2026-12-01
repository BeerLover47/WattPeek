use async_trait::async_trait;
use battmon_core::{
    BatteryProvider, ChargingState, ConnectionKind, DeviceBattery, DeviceCategory, PollOutcome,
    ProbeEntry, ProbeOutcome, ProviderError, SubBattery,
};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::{ERROR_DEVICE_NOT_CONNECTED, ERROR_SUCCESS};
use windows::Win32::UI::Input::XboxController::{
    XInputGetBatteryInformation, BATTERY_DEVTYPE, BATTERY_DEVTYPE_GAMEPAD,
    BATTERY_DEVTYPE_HEADSET, BATTERY_LEVEL, BATTERY_LEVEL_EMPTY, BATTERY_LEVEL_FULL,
    BATTERY_LEVEL_LOW, BATTERY_LEVEL_MEDIUM, BATTERY_TYPE, BATTERY_TYPE_ALKALINE,
    BATTERY_TYPE_DISCONNECTED, BATTERY_TYPE_NIMH, BATTERY_TYPE_UNKNOWN, BATTERY_TYPE_WIRED,
    XINPUT_BATTERY_INFORMATION, XUSER_MAX_COUNT,
};

/// Reads wireless XInput gamepad (and attached headset) battery status across slots `0..4`.
pub struct WindowsXInputProvider;

impl WindowsXInputProvider {
    pub fn new() -> Self {
        Self
    }
}

impl Default for WindowsXInputProvider {
    fn default() -> Self {
        Self::new()
    }
}

/// Maps XInput discrete battery level enum to an approximate percentage.
pub(crate) fn map_battery_level(level: BATTERY_LEVEL) -> Option<u8> {
    match level {
        BATTERY_LEVEL_EMPTY => Some(10),
        BATTERY_LEVEL_LOW => Some(35),
        BATTERY_LEVEL_MEDIUM => Some(70),
        BATTERY_LEVEL_FULL => Some(100),
        _ => None,
    }
}

/// Returns `true` when the XInput battery type represents a wireless power source.
pub(crate) fn is_wireless_battery_type(battery_type: BATTERY_TYPE) -> bool {
    !matches!(battery_type, BATTERY_TYPE_DISCONNECTED | BATTERY_TYPE_WIRED)
}

fn battery_type_label(battery_type: BATTERY_TYPE) -> &'static str {
    match battery_type {
        BATTERY_TYPE_DISCONNECTED => "disconnected",
        BATTERY_TYPE_WIRED => "wired",
        BATTERY_TYPE_ALKALINE => "alkaline",
        BATTERY_TYPE_NIMH => "nimh",
        BATTERY_TYPE_UNKNOWN => "unknown",
        _ => "other",
    }
}

fn make_probe(slot: u32, outcome: ProbeOutcome, detail: impl Into<String>) -> ProbeEntry {
    ProbeEntry {
        provider: "win-xinput".into(),
        label: format!("XInput Slot {}", slot + 1),
        vendor_id: None,
        product_id: None,
        usage_page: None,
        usage: None,
        outcome,
        detail: detail.into(),
    }
}

fn evaluate_xinput_slot<F>(
    slot: u32,
    gamepad_res: Result<XINPUT_BATTERY_INFORMATION, u32>,
    query_headset: F,
    now: u64,
) -> (Option<DeviceBattery>, Option<ProbeEntry>)
where
    F: FnOnce() -> Result<XINPUT_BATTERY_INFORMATION, u32>,
{
    let info = match gamepad_res {
        Ok(info) => info,
        Err(code) if code == ERROR_DEVICE_NOT_CONNECTED.0 => return (None, None),
        Err(code) => {
            return (
                None,
                Some(make_probe(
                    slot,
                    ProbeOutcome::Skipped,
                    format!("XInputGetBatteryInformation failed (code {code})"),
                )),
            );
        }
    };

    if info.BatteryType == BATTERY_TYPE_DISCONNECTED {
        return (None, None);
    }

    if info.BatteryType == BATTERY_TYPE_WIRED {
        return (
            None,
            Some(make_probe(
                slot,
                ProbeOutcome::Skipped,
                "Wired controller (BATTERY_TYPE_WIRED)",
            )),
        );
    }

    let Some(percent) = map_battery_level(info.BatteryLevel) else {
        return (
            None,
            Some(make_probe(
                slot,
                ProbeOutcome::UnsupportedProtocol,
                format!(
                    "Unrecognized XInput battery level {} (type {})",
                    info.BatteryLevel.0,
                    battery_type_label(info.BatteryType)
                ),
            )),
        );
    };

    let mut sub_batteries = Vec::new();
    if let Ok(hs) = query_headset() {
        if is_wireless_battery_type(hs.BatteryType) {
            if let Some(hs_pct) = map_battery_level(hs.BatteryLevel) {
                sub_batteries.push(SubBattery {
                    label: "Гарнитура".into(),
                    percent: hs_pct,
                    charging: ChargingState::Unknown,
                });
            }
        }
    }

    let detail = if let Some(hs) = sub_batteries.first() {
        format!(
            "Wireless gamepad {}% ({}), headset {}%",
            percent,
            battery_type_label(info.BatteryType),
            hs.percent
        )
    } else {
        format!(
            "Wireless gamepad {}% ({})",
            percent,
            battery_type_label(info.BatteryType)
        )
    };

    let device = DeviceBattery {
        id: format!("xinput:{slot}"),
        category: DeviceCategory::Gamepad,
        connection: ConnectionKind::UsbDongle,
        name: DeviceCategory::Gamepad.label_ru().into(),
        raw_name: Some(format!("Xbox Wireless Controller #{}", slot + 1)),
        alias: None,
        percent: Some(percent),
        sub_batteries,
        charging: ChargingState::Unknown,
        voltage_mv: None,
        source: "win-xinput".into(),
        updated_at_epoch: now,
        estimated_hours_left: None,
        hidden: false,
    };

    (
        Some(device),
        Some(make_probe(slot, ProbeOutcome::Matched, detail)),
    )
}

fn query_xinput_battery(
    slot: u32,
    dev_type: BATTERY_DEVTYPE,
) -> Result<XINPUT_BATTERY_INFORMATION, u32> {
    let mut info = XINPUT_BATTERY_INFORMATION::default();
    let code = unsafe { XInputGetBatteryInformation(slot, dev_type, &mut info) };
    if code == ERROR_SUCCESS.0 {
        Ok(info)
    } else {
        Err(code)
    }
}

fn poll_xinput_sync() -> PollOutcome {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let mut outcome = PollOutcome::default();

    for slot in 0..XUSER_MAX_COUNT {
        let gamepad_res = query_xinput_battery(slot, BATTERY_DEVTYPE_GAMEPAD);
        let (dev_opt, probe_opt) = evaluate_xinput_slot(
            slot,
            gamepad_res,
            || query_xinput_battery(slot, BATTERY_DEVTYPE_HEADSET),
            now,
        );
        if let Some(probe) = probe_opt {
            outcome.probes.push(probe);
        }
        if let Some(dev) = dev_opt {
            outcome.devices.push(dev);
        }
    }

    outcome
}

#[async_trait]
impl BatteryProvider for WindowsXInputProvider {
    fn name(&self) -> &'static str {
        "win-xinput"
    }

    async fn poll_devices(&self) -> Result<Vec<DeviceBattery>, ProviderError> {
        Ok(self.poll_with_diagnostics().await?.devices)
    }

    async fn poll_with_diagnostics(&self) -> Result<PollOutcome, ProviderError> {
        tokio::task::spawn_blocking(poll_xinput_sync)
            .await
            .map_err(|e| ProviderError::Transport(format!("XInput task join error: {e}")))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        evaluate_xinput_slot, is_wireless_battery_type, map_battery_level, poll_xinput_sync,
    };
    use battmon_core::{ConnectionKind, DeviceCategory, ProbeOutcome};
    use windows::Win32::Foundation::ERROR_DEVICE_NOT_CONNECTED;
    use windows::Win32::UI::Input::XboxController::{
        BATTERY_LEVEL, BATTERY_LEVEL_EMPTY, BATTERY_LEVEL_FULL, BATTERY_LEVEL_LOW,
        BATTERY_LEVEL_MEDIUM, BATTERY_TYPE, BATTERY_TYPE_ALKALINE, BATTERY_TYPE_DISCONNECTED,
        BATTERY_TYPE_NIMH, BATTERY_TYPE_UNKNOWN, BATTERY_TYPE_WIRED, XINPUT_BATTERY_INFORMATION,
    };

    #[test]
    fn maps_xinput_battery_levels() {
        assert_eq!(map_battery_level(BATTERY_LEVEL_EMPTY), Some(10));
        assert_eq!(map_battery_level(BATTERY_LEVEL_LOW), Some(35));
        assert_eq!(map_battery_level(BATTERY_LEVEL_MEDIUM), Some(70));
        assert_eq!(map_battery_level(BATTERY_LEVEL_FULL), Some(100));
        assert_eq!(map_battery_level(BATTERY_LEVEL(99)), None);
    }

    #[test]
    fn classifies_wireless_vs_wired_or_disconnected_types() {
        assert!(!is_wireless_battery_type(BATTERY_TYPE_DISCONNECTED));
        assert!(!is_wireless_battery_type(BATTERY_TYPE_WIRED));
        assert!(is_wireless_battery_type(BATTERY_TYPE_ALKALINE));
        assert!(is_wireless_battery_type(BATTERY_TYPE_NIMH));
        assert!(is_wireless_battery_type(BATTERY_TYPE_UNKNOWN));
        assert!(is_wireless_battery_type(BATTERY_TYPE(42)));
    }

    #[test]
    fn skips_wired_and_disconnected_slots() {
        let (dev_not_conn, probe_not_conn) = evaluate_xinput_slot(
            0,
            Err(ERROR_DEVICE_NOT_CONNECTED.0),
            || Err(ERROR_DEVICE_NOT_CONNECTED.0),
            100,
        );
        assert!(dev_not_conn.is_none());
        assert!(probe_not_conn.is_none());

        let (dev_disc, probe_disc) = evaluate_xinput_slot(
            1,
            Ok(XINPUT_BATTERY_INFORMATION {
                BatteryType: BATTERY_TYPE_DISCONNECTED,
                BatteryLevel: BATTERY_LEVEL_EMPTY,
            }),
            || Err(ERROR_DEVICE_NOT_CONNECTED.0),
            100,
        );
        assert!(dev_disc.is_none());
        assert!(probe_disc.is_none());

        let (dev_wired, probe_wired) = evaluate_xinput_slot(
            2,
            Ok(XINPUT_BATTERY_INFORMATION {
                BatteryType: BATTERY_TYPE_WIRED,
                BatteryLevel: BATTERY_LEVEL_FULL,
            }),
            || Err(ERROR_DEVICE_NOT_CONNECTED.0),
            100,
        );
        assert!(dev_wired.is_none());
        assert_eq!(probe_wired.unwrap().outcome, ProbeOutcome::Skipped);
    }

    #[test]
    fn builds_wireless_gamepad_with_optional_headset_sub_battery() {
        let (dev_opt, probe_opt) = evaluate_xinput_slot(
            0,
            Ok(XINPUT_BATTERY_INFORMATION {
                BatteryType: BATTERY_TYPE_NIMH,
                BatteryLevel: BATTERY_LEVEL_MEDIUM,
            }),
            || {
                Ok(XINPUT_BATTERY_INFORMATION {
                    BatteryType: BATTERY_TYPE_ALKALINE,
                    BatteryLevel: BATTERY_LEVEL_LOW,
                })
            },
            500,
        );

        let dev = dev_opt.expect("wireless gamepad expected");
        assert_eq!(dev.id, "xinput:0");
        assert_eq!(dev.category, DeviceCategory::Gamepad);
        assert_eq!(dev.connection, ConnectionKind::UsbDongle);
        assert_eq!(dev.source, "win-xinput");
        assert_eq!(dev.percent, Some(70));
        assert_eq!(dev.sub_batteries.len(), 1);
        assert_eq!(dev.sub_batteries[0].percent, 35);

        let probe = probe_opt.expect("probe entry expected");
        assert_eq!(probe.outcome, ProbeOutcome::Matched);
        assert_eq!(probe.provider, "win-xinput");
    }

    #[test]
    fn poll_xinput_sync_runs_without_panic() {
        let outcome = poll_xinput_sync();
        assert!(outcome.devices.len() <= 4);
        assert!(outcome.probes.len() <= 4);
    }
}
