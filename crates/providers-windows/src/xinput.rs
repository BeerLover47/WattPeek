use async_trait::async_trait;
use battmon_core::{
    BatteryProvider, ChargingState, ConnectionKind, DeviceBattery, DeviceCategory, PollOutcome,
    ProbeEntry, ProbeOutcome, ProviderError, SubBattery, UiLanguage,
};
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::HRESULT;
use windows::Devices::Power::BatteryReport;
use windows::Gaming::Input::Gamepad;
use windows::System::Power::BatteryStatus;
use windows::Win32::Foundation::{
    ERROR_DEVICE_NOT_CONNECTED, ERROR_SUCCESS, RPC_E_CHANGED_MODE, S_FALSE, S_OK,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::UI::Input::XboxController::{
    XInputGetBatteryInformation, BATTERY_DEVTYPE, BATTERY_DEVTYPE_GAMEPAD,
    BATTERY_DEVTYPE_HEADSET, BATTERY_LEVEL, BATTERY_LEVEL_EMPTY, BATTERY_LEVEL_FULL,
    BATTERY_LEVEL_LOW, BATTERY_LEVEL_MEDIUM, BATTERY_TYPE, BATTERY_TYPE_ALKALINE,
    BATTERY_TYPE_DISCONNECTED, BATTERY_TYPE_NIMH, BATTERY_TYPE_UNKNOWN, BATTERY_TYPE_WIRED,
    XINPUT_BATTERY_INFORMATION, XUSER_MAX_COUNT,
};

/// Reads gamepad battery telemetry via `Windows.Gaming.Input` (exact mWh report) with
/// XInput (`0..4`) fallback and optional wireless headset sub-battery enrichment.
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

fn classify_com_init(hr: HRESULT) -> Result<bool, String> {
    if hr == S_OK || hr == S_FALSE {
        Ok(true)
    } else if hr == RPC_E_CHANGED_MODE {
        // Thread already initialized with another COM apartment model; usable without CoUninitialize.
        Ok(false)
    } else {
        Err(format!(
            "CoInitializeEx(COINIT_MULTITHREADED) failed: 0x{:08X}",
            hr.0 as u32
        ))
    }
}

/// Ensures COM MTA is initialized on `spawn_blocking` worker threads for WinRT `Gaming.Input` calls.
struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn init_mta() -> Result<Self, String> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let should_uninit = classify_com_init(hr)?;
        Ok(Self { should_uninit })
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

/// Computes an exact clamped battery percentage from WinRT `BatteryReport` mWh values.
pub(crate) fn compute_gip_battery_percent(
    remaining_mwh: Option<i32>,
    full_mwh: Option<i32>,
) -> Option<u8> {
    let rem = remaining_mwh?;
    let full = full_mwh?;
    if full <= 0 {
        return None;
    }
    let pct = (i64::from(rem) * 100) / i64::from(full);
    Some(pct.clamp(0, 100) as u8)
}

/// Maps WinRT `BatteryStatus` to `ChargingState`.
pub(crate) fn map_gip_battery_status(status: BatteryStatus, percent: Option<u8>) -> ChargingState {
    match status {
        BatteryStatus::Charging => ChargingState::Charging,
        BatteryStatus::Discharging => ChargingState::Discharging,
        BatteryStatus::Idle => {
            if percent == Some(100) {
                ChargingState::Full
            } else {
                ChargingState::Unknown
            }
        }
        BatteryStatus::NotPresent => ChargingState::Unknown,
        _ => ChargingState::Unknown,
    }
}

fn gip_status_label(status: BatteryStatus) -> &'static str {
    match status {
        BatteryStatus::Charging => "charging",
        BatteryStatus::Discharging => "discharging",
        BatteryStatus::Idle => "idle",
        BatteryStatus::NotPresent => "not present",
        _ => "unknown",
    }
}

#[derive(Debug, Clone, Copy)]
struct GipGamepadSample {
    remaining_mwh: Option<i32>,
    full_mwh: Option<i32>,
    status: Option<BatteryStatus>,
    is_wireless: Option<bool>,
}

fn make_gip_probe(
    label: impl Into<String>,
    outcome: ProbeOutcome,
    detail: impl Into<String>,
) -> ProbeEntry {
    ProbeEntry {
        provider: "win-gip".into(),
        label: label.into(),
        vendor_id: None,
        product_id: None,
        usage_page: None,
        usage: None,
        outcome,
        detail: detail.into(),
    }
}

fn evaluate_gip_gamepad(
    idx: u32,
    sample: GipGamepadSample,
    now: u64,
) -> Option<(DeviceBattery, ProbeEntry)> {
    if sample.status == Some(BatteryStatus::NotPresent) {
        return None;
    }
    let percent = compute_gip_battery_percent(sample.remaining_mwh, sample.full_mwh)?;
    let charging = sample
        .status
        .map(|s| map_gip_battery_status(s, Some(percent)))
        .unwrap_or(ChargingState::Unknown);
    let status_desc = sample.status.map(gip_status_label).unwrap_or("unknown");

    let (connection, raw_name) = if sample.is_wireless == Some(false) {
        (
            ConnectionKind::WiredUsb,
            format!("Xbox Controller #{}", idx + 1),
        )
    } else {
        (
            ConnectionKind::UsbDongle,
            format!("Xbox Wireless Controller #{}", idx + 1),
        )
    };

    let device = DeviceBattery {
        id: format!("gip:{idx}"),
        category: DeviceCategory::Gamepad,
        connection,
        name: DeviceCategory::Gamepad.label(UiLanguage::En).into(),
        raw_name: Some(raw_name),
        alias: None,
        percent: Some(percent),
        sub_batteries: Vec::new(),
        charging,
        voltage_mv: None,
        source: "win-gip".into(),
        updated_at_epoch: now,
        estimated_hours_left: None,
        hidden: false,
        sleeping: false,
    };

    let probe = make_gip_probe(
        format!("Gaming.Input Gamepad {}", idx + 1),
        ProbeOutcome::Matched,
        format!("Gaming.Input gamepad {percent}% ({status_desc})"),
    );

    Some((device, probe))
}

fn read_gip_sample(gamepad: &Gamepad) -> Option<GipGamepadSample> {
    let report: BatteryReport = gamepad.TryGetBatteryReport().ok()?;
    let remaining_mwh = report
        .RemainingCapacityInMilliwattHours()
        .ok()
        .and_then(|v| v.Value().ok());
    let full_mwh = report
        .FullChargeCapacityInMilliwattHours()
        .ok()
        .and_then(|v| v.Value().ok());
    let status = report.Status().ok();
    let is_wireless = gamepad.IsWireless().ok();
    Some(GipGamepadSample {
        remaining_mwh,
        full_mwh,
        status,
        is_wireless,
    })
}

fn poll_gaming_input_sync(
    now: u64,
    probes: &mut Vec<ProbeEntry>,
) -> BTreeMap<u32, (DeviceBattery, ProbeEntry)> {
    let mut gip_entries = BTreeMap::new();

    let _com = match ComGuard::init_mta() {
        Ok(guard) => guard,
        Err(err) => {
            probes.push(make_gip_probe(
                "Windows.Gaming.Input",
                ProbeOutcome::Skipped,
                err,
            ));
            return gip_entries;
        }
    };

    let gamepads = match Gamepad::Gamepads() {
        Ok(list) => list,
        Err(err) => {
            probes.push(make_gip_probe(
                "Windows.Gaming.Input",
                ProbeOutcome::Skipped,
                format!("Gamepad::Gamepads failed: {err}"),
            ));
            return gip_entries;
        }
    };

    let count = gamepads.Size().unwrap_or(0);
    for idx in 0..count {
        let Ok(gamepad) = gamepads.GetAt(idx) else {
            continue;
        };
        if let Some(sample) = read_gip_sample(&gamepad) {
            if let Some(entry) = evaluate_gip_gamepad(idx, sample, now) {
                gip_entries.insert(idx, entry);
            }
        }
    }

    gip_entries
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

fn query_headset_sub_battery<F>(query_headset: F) -> Option<SubBattery>
where
    F: FnOnce() -> Result<XINPUT_BATTERY_INFORMATION, u32>,
{
    let hs = query_headset().ok()?;
    if !is_wireless_battery_type(hs.BatteryType) {
        return None;
    }
    let hs_pct = map_battery_level(hs.BatteryLevel)?;
    Some(SubBattery {
        label: "Headset".into(),
        percent: hs_pct,
        charging: ChargingState::Unknown,
    })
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
        let device = DeviceBattery {
            id: format!("xinput:{slot}"),
            category: DeviceCategory::Gamepad,
            connection: ConnectionKind::WiredUsb,
            name: DeviceCategory::Gamepad.label(UiLanguage::En).into(),
            raw_name: Some(format!("XInput Controller #{}", slot + 1)),
            alias: None,
            percent: None,
            sub_batteries: Vec::new(),
            charging: ChargingState::Unknown,
            voltage_mv: None,
            source: "win-xinput".into(),
            updated_at_epoch: now,
            estimated_hours_left: None,
            hidden: false,
            sleeping: false,
        };
        return (
            Some(device),
            Some(make_probe(
                slot,
                ProbeOutcome::Matched,
                "Connected via XInput (no battery telemetry)",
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
    if let Some(hs) = query_headset_sub_battery(query_headset) {
        sub_batteries.push(hs);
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
        name: DeviceCategory::Gamepad.label(UiLanguage::En).into(),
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
        sleeping: false,
    };

    (
        Some(device),
        Some(make_probe(slot, ProbeOutcome::Matched, detail)),
    )
}

/// Returns `true` only when a `Gaming.Input` reading for a `BATTERY_TYPE_WIRED` slot
/// represents a real rechargeable battery actively charging below 100%.
fn is_trustworthy_wired_gip_reading(device: &DeviceBattery) -> bool {
    device.charging == ChargingState::Charging && device.percent.is_some_and(|pct| pct < 100)
}

fn apply_xinput_slot<F>(
    slot: u32,
    gamepad_res: Result<XINPUT_BATTERY_INFORMATION, u32>,
    query_headset: F,
    gip_entries: &mut BTreeMap<u32, (DeviceBattery, ProbeEntry)>,
    now: u64,
    outcome: &mut PollOutcome,
) where
    F: FnOnce() -> Result<XINPUT_BATTERY_INFORMATION, u32>,
{
    let gip_entry = gip_entries.remove(&slot);
    let is_wired = matches!(
        gamepad_res,
        Ok(info) if info.BatteryType == BATTERY_TYPE_WIRED
    );

    if let Some((mut gip_dev, gip_probe)) = gip_entry {
        if !is_wired || is_trustworthy_wired_gip_reading(&gip_dev) {
            if let Ok(info) = gamepad_res {
                if info.BatteryType != BATTERY_TYPE_DISCONNECTED {
                    if let Some(hs) = query_headset_sub_battery(query_headset) {
                        if gip_dev.sub_batteries.is_empty() {
                            gip_dev.sub_batteries.push(hs);
                        }
                    }
                }
            }
            outcome.devices.push(gip_dev);
            outcome.probes.push(gip_probe);
            return;
        }
        // XInput reports BATTERY_TYPE_WIRED and Gaming.Input is not actively charging (< 100%).
        // Ignore the synthetic wired 100%/Idle/Unknown Gaming.Input report and fall back to the
        // honest wired XInput device (percent: None, ChargingState::Unknown).
    }

    let (dev_opt, probe_opt) = evaluate_xinput_slot(slot, gamepad_res, query_headset, now);
    if let Some(probe) = probe_opt {
        outcome.probes.push(probe);
    }
    if let Some(dev) = dev_opt {
        outcome.devices.push(dev);
    }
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
    let mut gip_entries = poll_gaming_input_sync(now, &mut outcome.probes);

    for slot in 0..XUSER_MAX_COUNT {
        let gamepad_res = query_xinput_battery(slot, BATTERY_DEVTYPE_GAMEPAD);
        apply_xinput_slot(
            slot,
            gamepad_res,
            || query_xinput_battery(slot, BATTERY_DEVTYPE_HEADSET),
            &mut gip_entries,
            now,
            &mut outcome,
        );
    }

    for (_, (device, probe)) in gip_entries {
        outcome.devices.push(device);
        outcome.probes.push(probe);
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
        apply_xinput_slot, compute_gip_battery_percent, evaluate_gip_gamepad, evaluate_xinput_slot,
        is_wireless_battery_type, map_battery_level, map_gip_battery_status, poll_xinput_sync,
        GipGamepadSample,
    };
    use battmon_core::{ChargingState, ConnectionKind, DeviceCategory, PollOutcome, ProbeOutcome};
    use std::collections::BTreeMap;
    use windows::System::Power::BatteryStatus;
    use windows::Win32::Foundation::ERROR_DEVICE_NOT_CONNECTED;
    use windows::Win32::UI::Input::XboxController::{
        BATTERY_LEVEL, BATTERY_LEVEL_EMPTY, BATTERY_LEVEL_FULL, BATTERY_LEVEL_LOW,
        BATTERY_LEVEL_MEDIUM, BATTERY_TYPE, BATTERY_TYPE_ALKALINE, BATTERY_TYPE_DISCONNECTED,
        BATTERY_TYPE_NIMH, BATTERY_TYPE_UNKNOWN, BATTERY_TYPE_WIRED, XINPUT_BATTERY_INFORMATION,
    };

    #[test]
    fn computes_gip_battery_percentage_with_bounds() {
        assert_eq!(compute_gip_battery_percent(Some(750), Some(1000)), Some(75));
        assert_eq!(compute_gip_battery_percent(Some(0), Some(1000)), Some(0));
        assert_eq!(compute_gip_battery_percent(Some(1200), Some(1000)), Some(100));
        assert_eq!(compute_gip_battery_percent(Some(-50), Some(1000)), Some(0));
        assert_eq!(compute_gip_battery_percent(Some(500), Some(0)), None);
        assert_eq!(compute_gip_battery_percent(Some(500), Some(-100)), None);
        assert_eq!(compute_gip_battery_percent(None, Some(1000)), None);
        assert_eq!(compute_gip_battery_percent(Some(500), None), None);
    }

    #[test]
    fn maps_gip_battery_status_variants() {
        assert_eq!(
            map_gip_battery_status(BatteryStatus::Charging, Some(60)),
            ChargingState::Charging
        );
        assert_eq!(
            map_gip_battery_status(BatteryStatus::Discharging, Some(60)),
            ChargingState::Discharging
        );
        assert_eq!(
            map_gip_battery_status(BatteryStatus::Idle, Some(100)),
            ChargingState::Full
        );
        assert_eq!(
            map_gip_battery_status(BatteryStatus::Idle, Some(80)),
            ChargingState::Unknown
        );
        assert_eq!(
            map_gip_battery_status(BatteryStatus::NotPresent, None),
            ChargingState::Unknown
        );
    }

    #[test]
    fn evaluates_gip_gamepad_and_deduplicates_against_xinput_slot() {
        let sample = GipGamepadSample {
            remaining_mwh: Some(840),
            full_mwh: Some(1000),
            status: Some(BatteryStatus::Discharging),
            is_wireless: Some(true),
        };
        let (dev, probe) = evaluate_gip_gamepad(0, sample, 1000).expect("gip device expected");
        assert_eq!(dev.id, "gip:0");
        assert_eq!(dev.source, "win-gip");
        assert_eq!(dev.name, "Gamepad");
        assert_eq!(dev.percent, Some(84));
        assert_eq!(dev.charging, ChargingState::Discharging);
        assert_eq!(dev.connection, ConnectionKind::UsbDongle);
        assert_eq!(probe.provider, "win-gip");
        assert_eq!(probe.outcome, ProbeOutcome::Matched);

        // When Gaming.Input captured slot 0 and XInput reports a wireless battery type
        // (NIMH/ALKALINE), prefer Gaming.Input exact percentage and enrich headset sub-battery.
        for battery_type in [BATTERY_TYPE_NIMH, BATTERY_TYPE_ALKALINE] {
            let mut outcome = PollOutcome::default();
            let mut gip_entries = BTreeMap::new();
            gip_entries.insert(0u32, (dev.clone(), probe.clone()));

            apply_xinput_slot(
                0,
                Ok(XINPUT_BATTERY_INFORMATION {
                    BatteryType: battery_type,
                    BatteryLevel: BATTERY_LEVEL_MEDIUM,
                }),
                || {
                    Ok(XINPUT_BATTERY_INFORMATION {
                        BatteryType: BATTERY_TYPE_ALKALINE,
                        BatteryLevel: BATTERY_LEVEL_LOW,
                    })
                },
                &mut gip_entries,
                1000,
                &mut outcome,
            );

            assert_eq!(outcome.devices.len(), 1);
            assert_eq!(outcome.probes.len(), 1);
            assert_eq!(outcome.devices[0].source, "win-gip");
            assert_eq!(outcome.devices[0].percent, Some(84));
            assert_eq!(outcome.devices[0].sub_batteries.len(), 1);
            assert_eq!(outcome.devices[0].sub_batteries[0].label, "Headset");
            assert_eq!(outcome.devices[0].sub_batteries[0].percent, 35);
            assert!(gip_entries.is_empty());
        }
    }

    #[test]
    fn wired_xinput_slot_ignores_untrusted_gip_100_percent_and_emits_honest_none() {
        let cases = [
            // Typical wired/360-dongle report after Gaming.Input warms up: Idle + 100% -> Full
            GipGamepadSample {
                remaining_mwh: Some(1000),
                full_mwh: Some(1000),
                status: Some(BatteryStatus::Idle),
                is_wireless: Some(false),
            },
            // Unknown status + 100%
            GipGamepadSample {
                remaining_mwh: Some(1000),
                full_mwh: Some(1000),
                status: None,
                is_wireless: Some(false),
            },
            // Charging status but already at 100% (must not report fake 100% for wired slot)
            GipGamepadSample {
                remaining_mwh: Some(1000),
                full_mwh: Some(1000),
                status: Some(BatteryStatus::Charging),
                is_wireless: Some(false),
            },
            // Idle at sub-100% (not actively Charging)
            GipGamepadSample {
                remaining_mwh: Some(800),
                full_mwh: Some(1000),
                status: Some(BatteryStatus::Idle),
                is_wireless: Some(false),
            },
        ];

        for sample in cases {
            let gip_entry = evaluate_gip_gamepad(0, sample, 2000).expect("gip entry expected");
            let mut gip_entries = BTreeMap::new();
            gip_entries.insert(0u32, gip_entry);
            let mut outcome = PollOutcome::default();

            apply_xinput_slot(
                0,
                Ok(XINPUT_BATTERY_INFORMATION {
                    BatteryType: BATTERY_TYPE_WIRED,
                    BatteryLevel: BATTERY_LEVEL_FULL,
                }),
                || Err(ERROR_DEVICE_NOT_CONNECTED.0),
                &mut gip_entries,
                2000,
                &mut outcome,
            );

            assert_eq!(outcome.devices.len(), 1);
            assert_eq!(outcome.probes.len(), 1);
            let dev = &outcome.devices[0];
            assert_eq!(dev.id, "xinput:0");
            assert_eq!(dev.source, "win-xinput");
            assert_eq!(dev.percent, None);
            assert_eq!(dev.charging, ChargingState::Unknown);
            assert_eq!(dev.connection, ConnectionKind::WiredUsb);
            assert_eq!(outcome.probes[0].provider, "win-xinput");
            assert_eq!(outcome.probes[0].outcome, ProbeOutcome::Matched);
            assert!(gip_entries.is_empty());
        }
    }

    #[test]
    fn wired_xinput_slot_trusts_gip_when_actively_charging_below_100() {
        let sample = GipGamepadSample {
            remaining_mwh: Some(620),
            full_mwh: Some(1000),
            status: Some(BatteryStatus::Charging),
            is_wireless: Some(false),
        };
        let gip_entry = evaluate_gip_gamepad(0, sample, 3000).expect("gip entry expected");
        let mut gip_entries = BTreeMap::new();
        gip_entries.insert(0u32, gip_entry);
        let mut outcome = PollOutcome::default();

        apply_xinput_slot(
            0,
            Ok(XINPUT_BATTERY_INFORMATION {
                BatteryType: BATTERY_TYPE_WIRED,
                BatteryLevel: BATTERY_LEVEL_FULL,
            }),
            || Err(ERROR_DEVICE_NOT_CONNECTED.0),
            &mut gip_entries,
            3000,
            &mut outcome,
        );

        assert_eq!(outcome.devices.len(), 1);
        assert_eq!(outcome.probes.len(), 1);
        let dev = &outcome.devices[0];
        assert_eq!(dev.id, "gip:0");
        assert_eq!(dev.source, "win-gip");
        assert_eq!(dev.percent, Some(62));
        assert_eq!(dev.charging, ChargingState::Charging);
        assert_eq!(dev.connection, ConnectionKind::WiredUsb);
        assert_eq!(outcome.probes[0].provider, "win-gip");
        assert!(gip_entries.is_empty());
    }

    #[test]
    fn gip_only_gamepad_is_emitted_when_xinput_slot_is_not_connected() {
        let sample = GipGamepadSample {
            remaining_mwh: Some(770),
            full_mwh: Some(1000),
            status: Some(BatteryStatus::Discharging),
            is_wireless: Some(true),
        };
        let gip_entry = evaluate_gip_gamepad(0, sample, 4000).expect("gip entry expected");
        let mut gip_entries = BTreeMap::new();
        gip_entries.insert(0u32, gip_entry);
        let mut outcome = PollOutcome::default();

        apply_xinput_slot(
            0,
            Err(ERROR_DEVICE_NOT_CONNECTED.0),
            || Err(ERROR_DEVICE_NOT_CONNECTED.0),
            &mut gip_entries,
            4000,
            &mut outcome,
        );

        assert_eq!(outcome.devices.len(), 1);
        assert_eq!(outcome.devices[0].source, "win-gip");
        assert_eq!(outcome.devices[0].percent, Some(77));
        assert_eq!(outcome.devices[0].charging, ChargingState::Discharging);
        assert!(gip_entries.is_empty());
    }

    #[test]
    fn skips_gip_when_battery_not_present() {
        let sample = GipGamepadSample {
            remaining_mwh: Some(1000),
            full_mwh: Some(1000),
            status: Some(BatteryStatus::NotPresent),
            is_wireless: Some(false),
        };
        assert!(evaluate_gip_gamepad(0, sample, 1000).is_none());
    }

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
    fn skips_disconnected_and_reports_wired_honestly_without_fake_percent() {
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
        let dev = dev_wired.expect("wired XInput controller should be emitted honestly");
        assert_eq!(dev.id, "xinput:2");
        assert_eq!(dev.category, DeviceCategory::Gamepad);
        assert_eq!(dev.name, "Gamepad");
        assert_eq!(dev.raw_name.as_deref(), Some("XInput Controller #3"));
        assert_eq!(dev.connection, ConnectionKind::WiredUsb);
        assert_eq!(dev.percent, None);
        assert_eq!(dev.charging, ChargingState::Unknown);
        assert_eq!(dev.source, "win-xinput");

        let probe = probe_wired.expect("probe entry expected for wired controller");
        assert_eq!(probe.outcome, ProbeOutcome::Matched);
        assert_eq!(probe.detail, "Connected via XInput (no battery telemetry)");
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
        assert_eq!(dev.name, "Gamepad");
        assert_eq!(dev.connection, ConnectionKind::UsbDongle);
        assert_eq!(dev.source, "win-xinput");
        assert_eq!(dev.percent, Some(70));
        assert_eq!(dev.sub_batteries.len(), 1);
        assert_eq!(dev.sub_batteries[0].label, "Headset");
        assert_eq!(dev.sub_batteries[0].percent, 35);

        let probe = probe_opt.expect("probe entry expected");
        assert_eq!(probe.outcome, ProbeOutcome::Matched);
        assert_eq!(probe.provider, "win-xinput");
    }

    #[test]
    fn poll_xinput_sync_runs_without_panic() {
        let outcome = poll_xinput_sync();
        assert!(outcome.devices.len() <= 8);
        assert!(outcome.probes.len() <= 8);
    }
}
