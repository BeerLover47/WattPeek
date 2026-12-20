use crate::VendorPollStatus;
use battmon_core::{ChargingState, ConnectionKind, DeviceBattery, DeviceCategory};
use hidapi::{DeviceInfo, HidDevice};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const RAZER_VENDOR_ID: u16 = 0x1532;

// Report 0x02 standard headsets
const PID_BLACKSHARK_V2_HYPERSPEED_DONGLE: u16 = 0x0565;
const PID_BLACKSHARK_V2_HYPERSPEED_CABLE: u16 = 0x056E;
const PID_KRAKEN_V4_DONGLE: u16 = 0x056C;
const PID_KRAKEN_V4_PRO_HUB: u16 = 0x0568;
const PID_KRAKEN_V4_PRO_CABLE: u16 = 0x0567;
const PID_KRAKEN_KITTY_V3_PRO_DONGLE: u16 = 0x0588;
const PID_KRAKEN_KITTY_V3_PRO_CABLE: u16 = 0x0587;

// Rate-limited Report 0x02 (BlackShark V3 family)
const PID_BLACKSHARK_V3: u16 = 0x057A;
const PID_BLACKSHARK_V3_PRO: u16 = 0x0577;

// Feature Report 0x07 (BlackShark V3 X HyperSpeed)
const PID_BLACKSHARK_V3_X_DONGLE: u16 = 0x057D;
const PID_BLACKSHARK_V3_X_CABLE: u16 = 0x057C;

// Feature Report 0xFF (BlackShark V2 Pro 2020)
const PID_BLACKSHARK_V2_PRO_2020: u16 = 0x0528;

// Explicitly excluded Airoha bridge mode-switching headsets (unsafe for strict read-only polling)
const PID_BLACKSHARK_V2_PRO_2023_EXCLUDED: u16 = 0x0555;
const PID_BARRACUDA_PRO_EXCLUDED: u16 = 0x053A;

// Report 0x02 protocol constants
const REPORT_02_ID: u8 = 0x02;
const ROUTE_HEADSET: u8 = 0x80;
const ROUTE_DIRECT: u8 = 0x00;
const CMD_FIRMWARE: u8 = 0x02;
const CMD_BATTERY: u8 = 0x21;
const CMD_CHARGING: u8 = 0x2A;
const STATUS_DONE: u8 = 0x02;
const NOT_READY: u8 = 0xFF;
const REPORT_02_TIMEOUT_MS: i32 = 800;

// BlackShark V3 / V3 Pro cooldowns (seconds)
pub const BS_V3_ONLINE_COOLDOWN_SECS: u64 = 300;
pub const BS_V3_OFFLINE_COOLDOWN_SECS: u64 = 60;

// Feature 0x07 (BlackShark V3 X HyperSpeed)
const V3X_REPORT_ID: u8 = 0x07;
const V3X_CLASS_POWER: u8 = 0x07;
const V3X_CMD_BATTERY: u8 = 0x80;
const V3X_CMD_CHARGING: u8 = 0x84;

// Feature 0xFF (BlackShark V2 Pro 2020)
const V2_PRO_2020_REPORT_ID: u8 = 0xFF;
const V2_PRO_2020_REQUEST: [u8; 9] = [0xFF, 0x0A, 0x00, 0xFD, 0x04, 0x12, 0xF1, 0x02, 0x05];
const V2_PRO_2020_FRESH_HDR: [u8; 9] = [0xFF, 0x0F, 0x05, 0xFE, 0x12, 0x04, 0x1F, 0x08, 0x05];

#[derive(Debug, Clone)]
struct CachedV3 {
    polled_at: u64,
    reading: Option<DeviceBattery>,
}

impl CachedV3 {
    fn cooldown_secs(&self) -> u64 {
        if self.reading.is_some() {
            BS_V3_ONLINE_COOLDOWN_SECS
        } else {
            BS_V3_OFFLINE_COOLDOWN_SECS
        }
    }

    fn is_within_cooldown(&self, now: u64) -> bool {
        now >= self.polled_at && (now - self.polled_at) < self.cooldown_secs()
    }
}

static BS_V3_CACHE: OnceLock<Mutex<HashMap<u16, CachedV3>>> = OnceLock::new();

fn bs_v3_cache() -> &'static Mutex<HashMap<u16, CachedV3>> {
    BS_V3_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn next_sequence() -> u8 {
    static NEXT: OnceLock<AtomicU8> = OnceLock::new();
    let counter = NEXT.get_or_init(|| {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.subsec_micros());
        AtomicU8::new(seed as u8)
    });
    counter.fetch_add(1, Ordering::Relaxed)
}

fn xor_bytes(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |acc, &b| acc ^ b)
}

/// Returns `true` for all Razer headset PIDs handled by this module as well as
/// excluded Airoha bridge PIDs (`0x0555`, `0x053A`) so `razer_hid.rs` never sends
/// 90-byte feature probes to them.
pub fn is_razer_headset_pid(pid: u16) -> bool {
    matches!(
        pid,
        PID_BLACKSHARK_V2_HYPERSPEED_DONGLE
            | PID_BLACKSHARK_V2_HYPERSPEED_CABLE
            | PID_KRAKEN_V4_DONGLE
            | PID_KRAKEN_V4_PRO_HUB
            | PID_KRAKEN_V4_PRO_CABLE
            | PID_KRAKEN_KITTY_V3_PRO_DONGLE
            | PID_KRAKEN_KITTY_V3_PRO_CABLE
            | PID_BLACKSHARK_V3
            | PID_BLACKSHARK_V3_PRO
            | PID_BLACKSHARK_V3_X_DONGLE
            | PID_BLACKSHARK_V3_X_CABLE
            | PID_BLACKSHARK_V2_PRO_2020
            | PID_BLACKSHARK_V2_PRO_2023_EXCLUDED
            | PID_BARRACUDA_PRO_EXCLUDED
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Report02Opts {
    cable: bool,
    counting: bool,
    cable_charges: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RazerHeadsetProtocol {
    Report02(Report02Opts),
    BlackSharkV3 { battery_zeros: u8 },
    Feature07V3X,
    FeatureFfV2Pro2020,
}

#[derive(Debug, Clone, Copy)]
struct RazerHeadsetSpec {
    name: &'static str,
    connection: ConnectionKind,
    protocol: RazerHeadsetProtocol,
}

fn find_razer_headset_spec(pid: u16) -> Option<RazerHeadsetSpec> {
    match pid {
        PID_BLACKSHARK_V2_HYPERSPEED_DONGLE => Some(RazerHeadsetSpec {
            name: "Razer BlackShark V2 HyperSpeed",
            connection: ConnectionKind::UsbDongle,
            protocol: RazerHeadsetProtocol::Report02(Report02Opts {
                cable: false,
                counting: true,
                cable_charges: false,
            }),
        }),
        PID_BLACKSHARK_V2_HYPERSPEED_CABLE => Some(RazerHeadsetSpec {
            name: "Razer BlackShark V2 HyperSpeed",
            connection: ConnectionKind::WiredUsb,
            protocol: RazerHeadsetProtocol::Report02(Report02Opts {
                cable: true,
                counting: true,
                cable_charges: false,
            }),
        }),
        PID_KRAKEN_V4_DONGLE => Some(RazerHeadsetSpec {
            name: "Razer Kraken V4",
            connection: ConnectionKind::UsbDongle,
            protocol: RazerHeadsetProtocol::Report02(Report02Opts {
                cable: false,
                counting: false,
                cable_charges: false,
            }),
        }),
        PID_KRAKEN_V4_PRO_HUB => Some(RazerHeadsetSpec {
            name: "Razer Kraken V4 Pro",
            connection: ConnectionKind::UsbDongle,
            protocol: RazerHeadsetProtocol::Report02(Report02Opts {
                cable: false,
                counting: false,
                cable_charges: false,
            }),
        }),
        PID_KRAKEN_V4_PRO_CABLE => Some(RazerHeadsetSpec {
            name: "Razer Kraken V4 Pro",
            connection: ConnectionKind::WiredUsb,
            protocol: RazerHeadsetProtocol::Report02(Report02Opts {
                cable: true,
                counting: false,
                cable_charges: true,
            }),
        }),
        PID_KRAKEN_KITTY_V3_PRO_DONGLE => Some(RazerHeadsetSpec {
            name: "Razer Kraken Kitty V3 Pro",
            connection: ConnectionKind::UsbDongle,
            protocol: RazerHeadsetProtocol::Report02(Report02Opts {
                cable: false,
                counting: false,
                cable_charges: false,
            }),
        }),
        PID_KRAKEN_KITTY_V3_PRO_CABLE => Some(RazerHeadsetSpec {
            name: "Razer Kraken Kitty V3 Pro",
            connection: ConnectionKind::WiredUsb,
            protocol: RazerHeadsetProtocol::Report02(Report02Opts {
                cable: true,
                counting: false,
                cable_charges: false,
            }),
        }),
        PID_BLACKSHARK_V3 => Some(RazerHeadsetSpec {
            name: "Razer BlackShark V3",
            connection: ConnectionKind::UsbDongle,
            protocol: RazerHeadsetProtocol::BlackSharkV3 { battery_zeros: 0 },
        }),
        PID_BLACKSHARK_V3_PRO => Some(RazerHeadsetSpec {
            name: "Razer BlackShark V3 Pro",
            connection: ConnectionKind::UsbDongle,
            protocol: RazerHeadsetProtocol::BlackSharkV3 { battery_zeros: 1 },
        }),
        PID_BLACKSHARK_V3_X_DONGLE => Some(RazerHeadsetSpec {
            name: "Razer BlackShark V3 X HyperSpeed",
            connection: ConnectionKind::UsbDongle,
            protocol: RazerHeadsetProtocol::Feature07V3X,
        }),
        PID_BLACKSHARK_V3_X_CABLE => Some(RazerHeadsetSpec {
            name: "Razer BlackShark V3 X HyperSpeed",
            connection: ConnectionKind::WiredUsb,
            protocol: RazerHeadsetProtocol::Feature07V3X,
        }),
        PID_BLACKSHARK_V2_PRO_2020 => Some(RazerHeadsetSpec {
            name: "Razer BlackShark V2 Pro (2020)",
            connection: ConnectionKind::UsbDongle,
            protocol: RazerHeadsetProtocol::FeatureFfV2Pro2020,
        }),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Protocol 1: Report 0x02 (BlackShark V2 HS, Kraken V4 / Pro / Kitty V3 Pro, V3 / V3 Pro)
// ---------------------------------------------------------------------------

/// Builds a 64-byte Report `0x02` read request with optional zero argument bytes (`zeros = 1`
/// for BlackShark V3 Pro battery query) and XOR checksum over `bytes[0..62]` at byte 62.
pub fn build_report_02_request(route: u8, command: u8, sequence: u8, zeros: u8) -> [u8; 64] {
    let mut frame = [0u8; 64];
    frame[0] = REPORT_02_ID;
    frame[2] = 0x60 | (sequence & 0x1F);
    frame[6] = 0x04 + zeros;
    frame[9] = route;
    frame[10] = command;
    frame[62] = xor_bytes(&frame[..62]);
    frame
}

/// Validates that `reply` is a genuine response to `request` (ignoring unsolicited `d[11] == 0x02`
/// frames and verifying both non-V3 and V3 XOR checksum variants).
pub fn is_report_02_answer(reply: &[u8], request: &[u8]) -> bool {
    if reply.len() < 64
        || request.len() < 11
        || reply[0] != REPORT_02_ID
        || reply[2] != request[2]
        || reply[10] != request[10]
        || reply[11] != 0x01
    {
        return false;
    }
    if reply[9] != request[9] && !(request[9] == ROUTE_DIRECT && reply[9] == ROUTE_HEADSET) {
        return false;
    }
    let sum = xor_bytes(&reply[1..62]);
    reply[62] == sum || reply[62] == (sum ^ reply[0])
}

/// Extracts the first value byte from a completed (`status == 0x02`) Report `0x02` answer.
pub fn extract_report_02_value(reply: &[u8]) -> Option<u8> {
    (reply.len() >= 14
        && reply[1] == STATUS_DONE
        && reply[12] >= 1
        && reply[6].checked_sub(4) == Some(reply[12]))
    .then(|| reply[13])
}

/// Converts raw Report `0x02` battery and charging values into `(percent, ChargingState)`.
/// Returns `None` if the headset is offline/not ready (`level > 100`).
pub fn interpret_report_02_state(
    level: u8,
    charging: Option<u8>,
    cable_charges: bool,
) -> Option<(u8, ChargingState)> {
    if level > 100 {
        return None;
    }
    let state = match charging {
        Some(c) if c != 0 && c != NOT_READY => ChargingState::Charging,
        Some(_) => ChargingState::Discharging,
        None if cable_charges && level < 100 => ChargingState::Charging,
        None if cable_charges && level == 100 => ChargingState::Full,
        None => ChargingState::Discharging,
    };
    Some((level, state))
}

fn is_report_02_collection(dev: &HidDevice, info: &DeviceInfo) -> bool {
    let up = info.usage_page();
    let usage = info.usage();
    let up_ok = (matches!(up, 0xFF14 | 0xFF00) && (usage == 0x0001 || usage == 0))
        || (cfg!(target_os = "linux") && up == 0);
    if !up_ok {
        return false;
    }
    match crate::hid_report_battery::inspect_device_reports(dev) {
        Some(desc) => desc.max_input_bytes() >= 63 && desc.max_output_bytes() >= 63,
        None => cfg!(target_os = "linux"),
    }
}

fn query_report_02_value(
    dev: &HidDevice,
    route: u8,
    command: u8,
    zeros: u8,
    counting: bool,
    timeout_ms: i32,
) -> Option<u8> {
    for _ in 0..2 {
        let seq = if counting { next_sequence() } else { 0 };
        let req = build_report_02_request(route, command, seq, zeros);
        let answer = crate::write_and_read_matching(dev, &req, 64, timeout_ms, 16, |buf| {
            is_report_02_answer(buf, &req).then(|| buf.to_vec())
        })?;
        match answer[1] {
            0x01 | 0x03 => std::thread::sleep(Duration::from_millis(50)),
            _ => return extract_report_02_value(&answer),
        }
    }
    None
}

fn poll_report_02_standard(
    dev: &HidDevice,
    info: &DeviceInfo,
    spec: &RazerHeadsetSpec,
    opts: Report02Opts,
    now: u64,
) -> VendorPollStatus {
    let route = if opts.cable {
        ROUTE_DIRECT
    } else {
        ROUTE_HEADSET
    };
    let Some(level) = query_report_02_value(
        dev,
        route,
        CMD_BATTERY,
        0,
        opts.counting,
        REPORT_02_TIMEOUT_MS,
    ) else {
        return VendorPollStatus::Sleeping(format!("{} powered off or sleeping", spec.name));
    };
    if level > 100 {
        return VendorPollStatus::Sleeping(format!("{} powered off or sleeping", spec.name));
    }
    let chg = query_report_02_value(
        dev,
        route,
        CMD_CHARGING,
        0,
        opts.counting,
        REPORT_02_TIMEOUT_MS,
    );
    let Some((percent, charging)) = interpret_report_02_state(level, chg, opts.cable_charges)
    else {
        return VendorPollStatus::Sleeping(format!("{} powered off or sleeping", spec.name));
    };

    let serial = crate::device_serial_or_vid_pid(info);
    let name = crate::clean_product_name(info).unwrap_or_else(|| spec.name.to_string());
    VendorPollStatus::Matched(vec![crate::build_hid_device(
        format!("razer-headset:{:04x}:{serial}", info.product_id()),
        Some(name),
        DeviceCategory::Headphones,
        spec.connection,
        percent,
        charging,
        None,
        "hid-razer-headset",
        now,
    )])
}

// ---------------------------------------------------------------------------
// Protocol 1b: Rate-limited BlackShark V3 / V3 Pro
// ---------------------------------------------------------------------------

fn check_v3_cache(
    cache: &HashMap<u16, CachedV3>,
    pid: u16,
    now: u64,
    model_name: &str,
) -> Option<VendorPollStatus> {
    let entry = cache.get(&pid)?;
    if !entry.is_within_cooldown(now) {
        return None;
    }
    match &entry.reading {
        Some(cached_dev) => {
            let mut updated = cached_dev.clone();
            updated.updated_at_epoch = now;
            Some(VendorPollStatus::Matched(vec![updated]))
        }
        None => Some(VendorPollStatus::Sleeping(format!(
            "{model_name} powered off or sleeping (cooldown)"
        ))),
    }
}

fn query_blackshark_v3_live(dev: &HidDevice, battery_zeros: u8) -> Option<(u8, ChargingState)> {
    // Synapse wake sequence (read-only firmware + receiver charging queries) before headset reads.
    for cmd in [CMD_FIRMWARE, CMD_CHARGING] {
        let wake = build_report_02_request(ROUTE_DIRECT, cmd, 0, 0);
        if dev.write(&wake).is_err() {
            return None;
        }
        std::thread::sleep(Duration::from_millis(3));
    }
    let chg = query_report_02_value(dev, ROUTE_HEADSET, CMD_CHARGING, 0, false, 300);
    let mut level =
        query_report_02_value(dev, ROUTE_HEADSET, CMD_BATTERY, battery_zeros, false, 600);
    if level == Some(NOT_READY) {
        std::thread::sleep(Duration::from_millis(700));
        level = query_report_02_value(dev, ROUTE_HEADSET, CMD_BATTERY, battery_zeros, false, 600);
    }
    let level = level?;
    interpret_report_02_state(level, chg, false)
}

fn poll_blackshark_v3(
    dev: &HidDevice,
    info: &DeviceInfo,
    spec: &RazerHeadsetSpec,
    battery_zeros: u8,
    now: u64,
) -> VendorPollStatus {
    let pid = info.product_id();
    if let Some(cached_status) = bs_v3_cache()
        .lock()
        .ok()
        .and_then(|cache| check_v3_cache(&cache, pid, now, spec.name))
    {
        return cached_status;
    }

    let device = query_blackshark_v3_live(dev, battery_zeros).map(|(percent, charging)| {
        let serial = crate::device_serial_or_vid_pid(info);
        let name = crate::clean_product_name(info).unwrap_or_else(|| spec.name.to_string());
        crate::build_hid_device(
            format!("razer-headset:{pid:04x}:{serial}"),
            Some(name),
            DeviceCategory::Headphones,
            spec.connection,
            percent,
            charging,
            None,
            "hid-razer-headset",
            now,
        )
    });

    if let Ok(mut cache) = bs_v3_cache().lock() {
        cache.insert(
            pid,
            CachedV3 {
                polled_at: now,
                reading: device.clone(),
            },
        );
    }

    match device {
        Some(d) => VendorPollStatus::Matched(vec![d]),
        None => VendorPollStatus::Sleeping(format!("{} powered off or sleeping", spec.name)),
    }
}

// ---------------------------------------------------------------------------
// Protocol 2: Feature Report 0x07 (BlackShark V3 X HyperSpeed)
// ---------------------------------------------------------------------------

/// Builds a 64-byte Feature Report `0x07` power-class read request for BlackShark V3 X HyperSpeed.
pub fn build_v3x_feature_request(transaction: u8, command: u8) -> [u8; 64] {
    let mut req = [0u8; 64];
    req[0] = V3X_REPORT_ID;
    req[2] = transaction;
    req[6] = 0x02;
    req[7] = V3X_CLASS_POWER;
    req[8] = command;
    req[62] = xor_bytes(&req[3..=60]);
    req
}

/// Validates a Feature Report `0x07` response against `request` and returns its status byte (`r[1]`).
pub fn parse_v3x_feature_status(reply: &[u8], request: &[u8]) -> Option<u8> {
    let matches = reply.len() >= 64
        && request.len() >= 9
        && reply[0] == V3X_REPORT_ID
        && reply[2] == request[2]
        && reply[7] == request[7]
        && reply[8] == request[8]
        && reply[6] >= 2
        && reply[62] == xor_bytes(&reply[3..=60]);
    matches.then(|| reply[1])
}

/// Interprets BlackShark V3 X battery (`1..=100`) and charging (`1` = charging) bytes.
pub fn interpret_v3x_state(level: Option<u8>, charging: Option<u8>) -> Option<(u8, ChargingState)> {
    match level {
        Some(pct @ 1..=100) => {
            let state = if charging == Some(1) {
                ChargingState::Charging
            } else {
                ChargingState::Discharging
            };
            Some((pct, state))
        }
        _ => None,
    }
}

fn feature_wire_len(dev: &HidDevice, report_id: u8) -> usize {
    let payload = crate::hid_report_battery::inspect_device_reports(dev)
        .and_then(|d| d.feature_bytes.get(&report_id).copied())
        .unwrap_or(63);
    (payload + 1).max(64)
}

fn query_v3x_feature_byte(dev: &HidDevice, command: u8) -> Option<u8> {
    let wire_len = feature_wire_len(dev, V3X_REPORT_ID);
    for _ in 0..4 {
        let req = build_v3x_feature_request(next_sequence(), command);
        let mut tx = vec![0u8; wire_len];
        tx[..64].copy_from_slice(&req);
        if dev.send_feature_report(&tx).is_err() {
            return None;
        }
        std::thread::sleep(Duration::from_millis(60));
        let mut rx = vec![0u8; wire_len];
        rx[0] = V3X_REPORT_ID;
        let Ok(n) = dev.get_feature_report(&mut rx) else {
            return None;
        };
        match parse_v3x_feature_status(&rx[..n], &req) {
            Some(STATUS_DONE) => return Some(rx[10]),
            None | Some(0x00) | Some(0x01) => std::thread::sleep(Duration::from_millis(50)),
            Some(_) => return None,
        }
    }
    None
}

fn poll_blackshark_v3_x(
    dev: &HidDevice,
    info: &DeviceInfo,
    spec: &RazerHeadsetSpec,
    now: u64,
) -> VendorPollStatus {
    let up = info.usage_page();
    if !(up >= 0xFF00 || (cfg!(target_os = "linux") && up == 0)) {
        return VendorPollStatus::NotApplicable;
    }
    let feat_ok = match crate::hid_report_battery::inspect_device_reports(dev) {
        Some(desc) => desc.max_feature_bytes() >= 63,
        None => cfg!(target_os = "linux"),
    };
    if !feat_ok {
        return VendorPollStatus::NotApplicable;
    }

    let level = query_v3x_feature_byte(dev, V3X_CMD_BATTERY);
    if !matches!(level, Some(1..=100)) {
        return VendorPollStatus::Sleeping(format!("{} powered off or sleeping", spec.name));
    }
    let chg = query_v3x_feature_byte(dev, V3X_CMD_CHARGING);
    let Some((percent, charging)) = interpret_v3x_state(level, chg) else {
        return VendorPollStatus::Sleeping(format!("{} powered off or sleeping", spec.name));
    };

    let serial = crate::device_serial_or_vid_pid(info);
    let name = crate::clean_product_name(info).unwrap_or_else(|| spec.name.to_string());
    VendorPollStatus::Matched(vec![crate::build_hid_device(
        format!("razer-headset:{:04x}:{serial}", info.product_id()),
        Some(name),
        DeviceCategory::Headphones,
        spec.connection,
        percent,
        charging,
        None,
        "hid-razer-headset",
        now,
    )])
}

// ---------------------------------------------------------------------------
// Protocol 3: Feature Report 0xFF (BlackShark V2 Pro 2020)
// ---------------------------------------------------------------------------

/// Parsed fresh Feature Report `0xFF` reply from Razer BlackShark V2 Pro (2020).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum V2Pro2020Reading {
    Online {
        percent: Option<u8>,
        charging: ChargingState,
        voltage_mv: Option<u16>,
    },
    Sleeping,
}

/// Parses a BlackShark V2 Pro (2020) Feature Report `0xFF` response.
/// Returns `None` if the reply is not fresh (e.g. stale cached `FF 01 00` header or echoed request).
pub fn parse_v2_pro_2020_feature(reply: &[u8]) -> Option<V2Pro2020Reading> {
    if reply.len() < 15 || reply[..9] != V2_PRO_2020_FRESH_HDR {
        return None;
    }
    let mv = u16::from_be_bytes([reply[12], reply[13]]);
    if mv == 0 {
        return Some(V2Pro2020Reading::Sleeping);
    }
    let power = reply[11];
    let level = (reply[14] <= 100).then_some(reply[14]);
    let valid_mv = (3000..=4500).contains(&mv).then_some(mv);
    match power {
        // On the charger, reported percentage jumps to an inaccurate 80% immediately; omit percent.
        0x09 => Some(V2Pro2020Reading::Online {
            percent: None,
            charging: ChargingState::Charging,
            voltage_mv: valid_mv,
        }),
        0x06 => Some(V2Pro2020Reading::Online {
            percent: level,
            charging: ChargingState::Full,
            voltage_mv: valid_mv,
        }),
        _ => Some(V2Pro2020Reading::Online {
            percent: level,
            charging: ChargingState::Discharging,
            voltage_mv: valid_mv,
        }),
    }
}

fn poll_blackshark_v2_pro_2020(
    dev: &HidDevice,
    info: &DeviceInfo,
    spec: &RazerHeadsetSpec,
    now: u64,
) -> VendorPollStatus {
    let up = info.usage_page();
    let usage = info.usage();
    let up_ok =
        (up == 0xFF00 && (usage == 0x0001 || usage == 0)) || (cfg!(target_os = "linux") && up == 0);
    if !up_ok {
        return VendorPollStatus::NotApplicable;
    }
    let feat_ok = match crate::hid_report_battery::inspect_device_reports(dev) {
        Some(desc) => desc.max_feature_bytes() >= 63,
        None => cfg!(target_os = "linux"),
    };
    if !feat_ok {
        return VendorPollStatus::NotApplicable;
    }

    let wire_len = feature_wire_len(dev, V2_PRO_2020_REPORT_ID);
    let mut tx = vec![0u8; wire_len];
    tx[..V2_PRO_2020_REQUEST.len()].copy_from_slice(&V2_PRO_2020_REQUEST);
    if dev.send_feature_report(&tx).is_err() {
        return VendorPollStatus::Sleeping(format!("{} powered off or sleeping", spec.name));
    }

    for _ in 0..5 {
        std::thread::sleep(Duration::from_millis(100));
        let mut rx = vec![0u8; wire_len];
        rx[0] = V2_PRO_2020_REPORT_ID;
        let Ok(n) = dev.get_feature_report(&mut rx) else {
            continue;
        };
        if let Some(reading) = parse_v2_pro_2020_feature(&rx[..n]) {
            return match reading {
                V2Pro2020Reading::Online {
                    percent,
                    charging,
                    voltage_mv,
                } => {
                    let serial = crate::device_serial_or_vid_pid(info);
                    let name =
                        crate::clean_product_name(info).unwrap_or_else(|| spec.name.to_string());
                    let mut device = crate::build_hid_device(
                        format!("razer-headset:{:04x}:{serial}", info.product_id()),
                        Some(name),
                        DeviceCategory::Headphones,
                        spec.connection,
                        percent.unwrap_or(0),
                        charging,
                        voltage_mv,
                        "hid-razer-headset",
                        now,
                    );
                    device.percent = percent;
                    VendorPollStatus::Matched(vec![device])
                }
                V2Pro2020Reading::Sleeping => {
                    VendorPollStatus::Sleeping(format!("{} powered off or sleeping", spec.name))
                }
            };
        }
    }

    VendorPollStatus::Sleeping(format!("{} powered off or sleeping", spec.name))
}

// ---------------------------------------------------------------------------
// Public Vendor Poller
// ---------------------------------------------------------------------------

/// Polls safe, read-only Razer (`VID 0x1532`) wireless headsets over Report `0x02`,
/// Feature `0x07`, and Feature `0xFF`. Airoha mode-switching bridge models (`0x0555`, `0x053A`)
/// are intentionally excluded and return `NotApplicable`.
pub fn poll_razer_headset_with_status(
    dev: &HidDevice,
    info: &DeviceInfo,
    now: u64,
) -> VendorPollStatus {
    if info.vendor_id() != RAZER_VENDOR_ID {
        return VendorPollStatus::NotApplicable;
    }

    let pid = info.product_id();
    if matches!(
        pid,
        PID_BLACKSHARK_V2_PRO_2023_EXCLUDED | PID_BARRACUDA_PRO_EXCLUDED
    ) {
        return VendorPollStatus::NotApplicable;
    }

    let Some(spec) = find_razer_headset_spec(pid) else {
        return VendorPollStatus::NotApplicable;
    };

    match spec.protocol {
        RazerHeadsetProtocol::Report02(opts) => {
            if !is_report_02_collection(dev, info) {
                return VendorPollStatus::NotApplicable;
            }
            poll_report_02_standard(dev, info, &spec, opts, now)
        }
        RazerHeadsetProtocol::BlackSharkV3 { battery_zeros } => {
            if !is_report_02_collection(dev, info) {
                return VendorPollStatus::NotApplicable;
            }
            poll_blackshark_v3(dev, info, &spec, battery_zeros, now)
        }
        RazerHeadsetProtocol::Feature07V3X => poll_blackshark_v3_x(dev, info, &spec, now),
        RazerHeadsetProtocol::FeatureFfV2Pro2020 => {
            poll_blackshark_v2_pro_2020(dev, info, &spec, now)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_bytes(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect()
    }

    fn report64(head: &str, checksum: u8) -> [u8; 64] {
        let mut r = [0u8; 64];
        let bytes = hex_bytes(head);
        r[..bytes.len()].copy_from_slice(&bytes);
        r[62] = checksum;
        r
    }

    fn feature64(head: &str) -> [u8; 64] {
        let mut r = [0u8; 64];
        let bytes = hex_bytes(head);
        r[..bytes.len()].copy_from_slice(&bytes);
        r
    }

    #[test]
    fn recognizes_all_headset_pids_including_excluded_airoha_bridges() {
        for pid in [
            0x0565, 0x056E, 0x056C, 0x0568, 0x0567, 0x0588, 0x0587, 0x057A, 0x0577, 0x057D, 0x057C,
            0x0528, 0x0555, 0x053A,
        ] {
            assert!(is_razer_headset_pid(pid), "expected PID {pid:04X} matched");
        }
        // Excluded Airoha bridge PIDs must have no active spec
        assert!(find_razer_headset_spec(0x0555).is_none());
        assert!(find_razer_headset_spec(0x053A).is_none());
        // Barracuda X 2021 (0x0536) and mice stay handled by razer_hid.rs
        assert!(!is_razer_headset_pid(0x0536));
        assert!(!is_razer_headset_pid(0x00B6));
    }

    #[test]
    fn builds_and_validates_report_02_frames_and_rejects_unsolicited() {
        let bat_req = build_report_02_request(ROUTE_HEADSET, CMD_BATTERY, 0, 0);
        assert_eq!(bat_req, report64("02 00 60 00 00 00 04 00 00 80 21", 0xC7));
        let chg_req = build_report_02_request(ROUTE_HEADSET, CMD_CHARGING, 0, 0);
        assert_eq!(chg_req, report64("02 00 60 00 00 00 04 00 00 80 2a", 0xCC));
        // Sequence fits into lower 5 bits of byte 2
        assert_eq!(
            build_report_02_request(ROUTE_HEADSET, CMD_BATTERY, 0x25, 0)[2],
            0x65
        );

        // Kraken V4 44% reply (checksum excludes byte 0)
        let answer = report64("02 02 60 00 00 00 05 00 80 80 21 01 01 2c", 0x6A);
        assert!(is_report_02_answer(&answer, &bat_req));
        assert_eq!(extract_report_02_value(&answer), Some(44));
        assert_eq!(
            interpret_report_02_state(44, Some(0), false),
            Some((44, ChargingState::Discharging))
        );
        assert_eq!(
            interpret_report_02_state(44, Some(1), false),
            Some((44, ChargingState::Charging))
        );
        assert_eq!(interpret_report_02_state(0xFF, None, false), None);

        // Kraken V4 Pro on cable charges without answering 0x2A
        assert_eq!(
            interpret_report_02_state(60, None, true),
            Some((60, ChargingState::Charging))
        );
        assert_eq!(
            interpret_report_02_state(100, None, true),
            Some((100, ChargingState::Full))
        );

        // Unsolicited pushed frame (byte 11 == 0x02) must be rejected
        let pushed = report64("02 0a 60 56 00 00 05 00 80 80 2a 02 01 01", 0x11);
        assert!(!is_report_02_answer(&pushed, &chg_req));

        // Wrong checksum rejected
        let bad_crc = report64("02 02 60 00 00 00 05 00 80 80 21 01 01 2c", 0x6B);
        assert!(!is_report_02_answer(&bad_crc, &bat_req));

        // Cable direct query accepting headset route answer (BlackShark V2 HS fw 1.7)
        let direct_req = build_report_02_request(ROUTE_DIRECT, CMD_BATTERY, 0, 0);
        assert!(is_report_02_answer(&answer, &direct_req));
    }

    #[test]
    fn blackshark_v3_pro_uses_one_zero_arg_and_enforces_cooldown_cache() {
        let pro_req = build_report_02_request(ROUTE_HEADSET, CMD_BATTERY, 0, 1);
        assert_eq!(
            pro_req,
            report64("02 00 60 00 00 00 05 00 00 80 21 00 00 00", 0xC6)
        );
        // BlackShark V3 / V3 Pro includes byte 0 (0x02) in its XOR checksum
        let v3_reply = report64("02 02 60 00 00 00 05 00 00 80 21 01 01 61", 0xA5);
        assert!(is_report_02_answer(&v3_reply, &pro_req));
        assert_eq!(extract_report_02_value(&v3_reply), Some(97));

        // Online cooldown: 300s, returning cached reading with refreshed timestamp
        let mut cache = HashMap::new();
        let dev = crate::build_hid_device(
            "razer-headset:0577:test".into(),
            Some("Razer BlackShark V3 Pro".into()),
            DeviceCategory::Headphones,
            ConnectionKind::UsbDongle,
            97,
            ChargingState::Discharging,
            None,
            "hid-razer-headset",
            1_000,
        );
        cache.insert(
            PID_BLACKSHARK_V3_PRO,
            CachedV3 {
                polled_at: 1_000,
                reading: Some(dev),
            },
        );

        match check_v3_cache(
            &cache,
            PID_BLACKSHARK_V3_PRO,
            1_299,
            "Razer BlackShark V3 Pro",
        ) {
            Some(VendorPollStatus::Matched(devs)) => {
                assert_eq!(devs.len(), 1);
                assert_eq!(devs[0].percent, Some(97));
                assert_eq!(devs[0].updated_at_epoch, 1_299);
            }
            _ => panic!("expected cached Matched within 300s cooldown"),
        }
        assert!(check_v3_cache(
            &cache,
            PID_BLACKSHARK_V3_PRO,
            1_300,
            "Razer BlackShark V3 Pro"
        )
        .is_none());

        // Offline cooldown: 60s
        cache.insert(
            PID_BLACKSHARK_V3,
            CachedV3 {
                polled_at: 2_000,
                reading: None,
            },
        );
        assert!(matches!(
            check_v3_cache(&cache, PID_BLACKSHARK_V3, 2_059, "Razer BlackShark V3"),
            Some(VendorPollStatus::Sleeping(_))
        ));
        assert!(check_v3_cache(&cache, PID_BLACKSHARK_V3, 2_060, "Razer BlackShark V3").is_none());
    }

    #[test]
    fn blackshark_v3_x_feature_07_framing_and_parsing() {
        let req = build_v3x_feature_request(0x41, V3X_CMD_BATTERY);
        assert_eq!(req, report64("07 00 41 00 00 00 02 07 80", 0x85));

        let mut reply = req;
        reply[1] = STATUS_DONE;
        reply[9] = 0x00;
        reply[10] = 73;
        reply[62] = xor_bytes(&reply[3..=60]);
        assert_eq!(parse_v3x_feature_status(&reply, &req), Some(STATUS_DONE));
        assert_eq!(
            interpret_v3x_state(Some(reply[10]), Some(1)),
            Some((73, ChargingState::Charging))
        );
        assert_eq!(
            interpret_v3x_state(Some(reply[10]), Some(0)),
            Some((73, ChargingState::Discharging))
        );

        // Unmodified echoed request has status 0x00 (not done)
        assert_eq!(parse_v3x_feature_status(&req, &req), Some(0x00));
        // Wrong transaction ID or corrupted checksum rejected
        let wrong_tx = build_v3x_feature_request(0x42, V3X_CMD_BATTERY);
        assert_eq!(parse_v3x_feature_status(&reply, &wrong_tx), None);
        let mut bad_crc = reply;
        bad_crc[10] = 99;
        assert_eq!(parse_v3x_feature_status(&bad_crc, &req), None);
        // Offline / unlinked values
        assert_eq!(interpret_v3x_state(Some(0xFF), Some(0xFF)), None);
        assert_eq!(interpret_v3x_state(Some(0), Some(0)), None);
    }

    #[test]
    fn blackshark_v2_pro_2020_feature_ff_parsing() {
        // 80%, on battery, 0x0EC0 = 3776 mV
        let on_bat = feature64("ff 0f 05 fe 12 04 1f 08 05 03 05 01 0e c0 50");
        assert_eq!(
            parse_v2_pro_2020_feature(&on_bat),
            Some(V2Pro2020Reading::Online {
                percent: Some(80),
                charging: ChargingState::Discharging,
                voltage_mv: Some(3776),
            })
        );

        // Charging (power 0x09): percentage omitted because firmware jumps to bogus 80%
        let charging = feature64("ff 0f 05 fe 12 04 1f 08 05 05 03 09 10 80 50");
        assert_eq!(
            parse_v2_pro_2020_feature(&charging),
            Some(V2Pro2020Reading::Online {
                percent: None,
                charging: ChargingState::Charging,
                voltage_mv: Some(4224),
            })
        );

        // Full on charger (power 0x06, 100%, 4232 mV)
        let full = feature64("ff 0f 05 fe 12 04 1f 08 05 06 05 06 10 88 64");
        assert_eq!(
            parse_v2_pro_2020_feature(&full),
            Some(V2Pro2020Reading::Online {
                percent: Some(100),
                charging: ChargingState::Full,
                voltage_mv: Some(4232),
            })
        );

        // Zero voltage -> sleeping/no headset
        let no_mv = feature64("ff 0f 05 fe 12 04 1f 08 05 03 05 01 00 00 50");
        assert_eq!(
            parse_v2_pro_2020_feature(&no_mv),
            Some(V2Pro2020Reading::Sleeping)
        );

        // Stale cached header (FF 01 00) and echoed request rejected
        let stale = feature64("ff 01 00 fe 12 04 1f 08 05 05 03 09 10 88 50");
        assert_eq!(parse_v2_pro_2020_feature(&stale), None);
        let echo = feature64("ff 0a 00 fd 04 12 f1 02 05");
        assert_eq!(parse_v2_pro_2020_feature(&echo), None);
    }
}
