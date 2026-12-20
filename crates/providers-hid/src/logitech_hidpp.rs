use battmon_core::{ChargingState, ConnectionKind, DeviceBattery, DeviceCategory, ProviderError};
use hidapi::{HidApi, HidDevice};
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

pub const LOGITECH_VENDOR_ID: u16 = 0x046D;
pub const HIDPP_USAGE_PAGE: u16 = 0xFF00;
pub const HIDPP_USAGE_PAGE_BOLT: u16 = 0xFF43;
pub const HIDPP_REPORT_SHORT: u8 = 0x10;
pub const HIDPP_REPORT_LONG: u8 = 0x11;
pub const HIDPP_SOFTWARE_ID: u8 = 0x0A;
pub const HIDPP_SHORT_LEN: usize = 7;
pub const HIDPP_LONG_LEN: usize = 20;

const HIDPP10_SUB_GET_REGISTER: u8 = 0x81;
const HIDPP10_ERR_MSG: u8 = 0x8F;
pub const HIDPP10_REG_BATTERY_STATUS: u8 = 0x07;
pub const HIDPP10_REG_BATTERY_MILEAGE: u8 = 0x0D;

const FEATURE_IROOT: u16 = 0x0000;
const FEATURE_DEVICE_NAME: u16 = 0x0005;
const FEATURE_BATTERY_STATUS: u16 = 0x1000;
const FEATURE_BATTERY_VOLTAGE: u16 = 0x1001;
const FEATURE_UNIFIED_BATTERY: u16 = 0x1004;
pub const FEATURE_ADC_MEASUREMENT: u16 = 0x1F20;
pub const LOGITECH_G535_PID: u16 = 0x0AC4;

/// Diagnostics-aware result of polling a single Logitech HID++ collection.
#[derive(Debug, Default)]
pub struct LogitechPollOutcome {
    pub devices: Vec<DeviceBattery>,
    pub sleeping_slots: Vec<u8>,
}

/// Builds a 20-byte HID++ 2.0 `IRoot::GetFeature(feature_id)` request packet.
pub fn build_get_feature_request(device_idx: u8, feature_id: u16) -> [u8; HIDPP_LONG_LEN] {
    let [hi, lo] = feature_id.to_be_bytes();
    let mut pkt = [0u8; HIDPP_LONG_LEN];
    pkt[0] = HIDPP_REPORT_LONG;
    pkt[1] = device_idx;
    pkt[2] = FEATURE_IROOT as u8;
    pkt[3] = HIDPP_SOFTWARE_ID; // func 0x00 << 4 | sw_id
    pkt[4] = hi;
    pkt[5] = lo;
    pkt
}

/// Builds a 20-byte HID++ 2.0 feature call packet with optional 3 parameter bytes.
pub fn build_feature_request(
    device_idx: u8,
    feature_idx: u8,
    func_id: u8,
    params: [u8; 3],
) -> [u8; HIDPP_LONG_LEN] {
    let mut pkt = [0u8; HIDPP_LONG_LEN];
    pkt[0] = HIDPP_REPORT_LONG;
    pkt[1] = device_idx;
    pkt[2] = feature_idx;
    pkt[3] = ((func_id & 0x0F) << 4) | (HIDPP_SOFTWARE_ID & 0x0F);
    pkt[4] = params[0];
    pkt[5] = params[1];
    pkt[6] = params[2];
    pkt
}

/// Builds a 7-byte HID++ 1.0 `GET_REGISTER` short (`0x10`) request packet.
pub fn build_hidpp10_get_register(device_idx: u8, register: u8) -> [u8; HIDPP_SHORT_LEN] {
    [
        HIDPP_REPORT_SHORT,
        device_idx,
        HIDPP10_SUB_GET_REGISTER,
        register,
        0x00,
        0x00,
        0x00,
    ]
}

/// Returns true if a HID++ response represents a protocol or offline-device error.
pub fn is_hidpp_error(buf: &[u8]) -> bool {
    if buf.len() < 4 {
        return true;
    }
    // HID++ 2.0 error (feature index 0xFF) or HID++ 1.0 error (sub-id 0x8F)
    buf[2] == 0xFF || (buf[0] == HIDPP_REPORT_SHORT && buf[2] == HIDPP10_ERR_MSG)
}

fn hidpp_error_code(buf: &[u8]) -> Option<u8> {
    if buf.len() >= 6 && is_hidpp_error(buf) {
        Some(buf[5])
    } else {
        None
    }
}

fn is_sleeping_error_code(code: u8) -> bool {
    // 0x04 ConnectFail, 0x05 Inactive (HID++ 2.0), 0x09 ResourceError (sleeping/offline)
    matches!(code, 0x04 | 0x05 | 0x09)
}

fn is_empty_slot_error_code(code: u8) -> bool {
    // 0x08 UnknownDevice
    code == 0x08
}

/// Parses `IRoot::GetFeature` response returning `Some(feature_index)` when supported (`!= 0`).
pub fn parse_get_feature_response(buf: &[u8]) -> Option<u8> {
    if buf.len() < 6 || is_hidpp_error(buf) {
        return None;
    }
    let idx = buf[4];
    if idx == 0 {
        None
    } else {
        Some(idx)
    }
}

/// Parses `x1004 Unified Battery::GetStatus` response -> `(percent, charging_state)`.
pub fn parse_unified_battery_0x1004(buf: &[u8]) -> Option<(u8, ChargingState)> {
    if buf.len() < 7 || is_hidpp_error(buf) || buf[4] > 100 {
        return None;
    }
    let charging = match buf[6] {
        0 => ChargingState::Discharging,
        1 | 2 | 4 => ChargingState::Charging,
        3 => ChargingState::Full,
        _ => ChargingState::Unknown,
    };
    let soc = if buf[4] != 0 {
        buf[4]
    } else {
        match buf[5] {
            8 => 90,
            4 => 50,
            2 => 20,
            1 => 5,
            _ if buf[6] == 3 => 100,
            _ => return None,
        }
    };
    Some((soc, charging))
}

/// Parses `x1000 Battery Level Status::GetBatteryLevelStatus` -> `(percent, charging_state)`.
pub fn parse_battery_status_0x1000(buf: &[u8]) -> Option<(u8, ChargingState)> {
    if buf.len() < 7 || is_hidpp_error(buf) || buf[4] > 100 {
        return None;
    }
    let level = buf[4];
    let charging = match buf[6] {
        0 => ChargingState::Discharging,
        1 | 2 | 4 => ChargingState::Charging,
        3 => ChargingState::Full,
        _ => ChargingState::Unknown,
    };
    Some((level, charging))
}

/// Parses `x1001 Battery Voltage::GetBatteryVoltage` -> `(percent_est, voltage_mv, charging_state)`.
pub fn parse_battery_voltage_0x1001(buf: &[u8]) -> Option<(u8, u16, ChargingState)> {
    if buf.len() < 7 || is_hidpp_error(buf) {
        return None;
    }
    let mv = u16::from_be_bytes([buf[4], buf[5]]);
    if !(2000..=5000).contains(&mv) {
        return None;
    }
    let flags = buf[6];
    let charging = if (flags & 0x80) != 0 {
        match flags & 0x07 {
            2 | 3 => ChargingState::Full,
            _ => ChargingState::Charging,
        }
    } else {
        ChargingState::Discharging
    };
    let pct = estimate_lipo_percent_from_mv(mv);
    Some((pct, mv, charging))
}

/// Parsed reading from HID++ 2.0 feature `0x1F20` (ADC measurement, used by wireless headsets).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdcMeasurementReading {
    Online {
        percent: u8,
        voltage_mv: u16,
        charging: ChargingState,
    },
    Sleeping,
}

/// Parses `x1F20 ADC Measurement::GetAdcMeasurement` response.
pub fn parse_adc_measurement_0x1f20(buf: &[u8]) -> Option<AdcMeasurementReading> {
    if buf.len() < 7 || is_hidpp_error(buf) {
        return None;
    }
    let flags = buf[6];
    if (flags & 0x01) == 0 {
        return Some(AdcMeasurementReading::Sleeping);
    }
    let mv = u16::from_be_bytes([buf[4], buf[5]]);
    if !(2000..=5000).contains(&mv) {
        return None;
    }
    let charging = if (flags & 0x02) != 0 {
        ChargingState::Charging
    } else {
        ChargingState::Discharging
    };
    let percent = estimate_lipo_percent_from_mv(mv);
    Some(AdcMeasurementReading::Online {
        percent,
        voltage_mv: mv,
        charging,
    })
}

/// Parses HID++ 1.0 short `0x10` register `0x07` (Battery Status) -> `(percent, charging_state)`.
pub fn parse_hidpp10_battery_status_0x07(buf: &[u8]) -> Option<(u8, ChargingState)> {
    if buf.len() < 7
        || is_hidpp_error(buf)
        || buf[0] != HIDPP_REPORT_SHORT
        || buf[2] != HIDPP10_SUB_GET_REGISTER
        || buf[3] != HIDPP10_REG_BATTERY_STATUS
    {
        return None;
    }
    let charging = match buf[5] {
        0x00 => ChargingState::Discharging,
        0x20 | 0x21 | 0x24 => ChargingState::Charging,
        0x22 | 0x23 => ChargingState::Full,
        _ => ChargingState::Unknown,
    };
    let base_pct = match buf[4] {
        1 => 5,
        2 => 15,
        3 => 20,
        4 => 35,
        5 => 50,
        6 => 75,
        7 => {
            if charging == ChargingState::Full {
                100
            } else {
                90
            }
        }
        _ => return None, // 0 = unknown/offline, >7 = invalid
    };
    Some((base_pct, charging))
}

/// Parses HID++ 1.0 short `0x10` register `0x0D` (Battery Mileage) -> `(percent, charging_state)`.
pub fn parse_hidpp10_battery_mileage_0x0d(buf: &[u8]) -> Option<(u8, ChargingState)> {
    if buf.len() < 7
        || is_hidpp_error(buf)
        || buf[0] != HIDPP_REPORT_SHORT
        || buf[2] != HIDPP10_SUB_GET_REGISTER
        || buf[3] != HIDPP10_REG_BATTERY_MILEAGE
    {
        return None;
    }
    let pct = buf[4];
    if pct > 100 {
        return None;
    }
    let charging = match buf[6] >> 6 {
        0 => ChargingState::Discharging,
        1 => ChargingState::Charging,
        2 => ChargingState::Full,
        _ => return None, // 3 = invalid / unavailable
    };
    // Offline / sleeping slots often respond with all-zero parameter bytes.
    if pct == 0 && buf[5] == 0 && buf[6] == 0 {
        return None;
    }
    Some((pct, charging))
}

/// Piecewise linear Li-ion/LiPo discharge approximation for single-cell wireless peripherals.
pub fn estimate_lipo_percent_from_mv(mv: u16) -> u8 {
    const CURVE: &[(u16, u8)] = &[
        (4180, 100),
        (4080, 90),
        (3980, 75),
        (3880, 60),
        (3800, 45),
        (3740, 30),
        (3680, 15),
        (3600, 5),
        (3450, 0),
    ];
    if mv >= CURVE[0].0 {
        return 100;
    }
    for pair in CURVE.windows(2) {
        let (v_hi, p_hi) = pair[0];
        let (v_lo, p_lo) = pair[1];
        if mv >= v_lo {
            let span_v = (v_hi - v_lo) as f32;
            let span_p = (p_hi - p_lo) as f32;
            let frac = (mv - v_lo) as f32 / span_v;
            return (p_lo as f32 + frac * span_p).round().clamp(0.0, 100.0) as u8;
        }
    }
    0
}

/// Maps HID++ `x0005` DeviceType enum to `DeviceCategory`.
pub fn map_hidpp_device_type(dev_type: u8, name: &str) -> DeviceCategory {
    match dev_type {
        0 | 2 => DeviceCategory::Keyboard,
        3..=5 => DeviceCategory::Mouse,
        8 => DeviceCategory::Headphones,
        _ => DeviceBattery::infer_category_from_name(name),
    }
}

/// Returns true for Logitech webcams (`0x0800..=0x09FF`), which can lock up if probed with HID++.
pub fn is_logitech_webcam(pid: u16) -> bool {
    (0x0800..=0x09FF).contains(&pid)
}

/// Returns true for Logitech headsets that use dedicated non-HID++ protocols (G930, ASTRO A50 Gen 5).
pub fn is_non_hidpp_logitech_pid(pid: u16) -> bool {
    matches!(pid, 0x0A1F | 0x0B1C)
}

/// Returns true if this Logitech HID interface should be probed with HID++.
pub fn is_hidpp_interface(pid: u16, usage_page: u16, usage: u16) -> bool {
    if is_logitech_webcam(pid) || is_non_hidpp_logitech_pid(pid) {
        return false;
    }
    if pid == LOGITECH_G535_PID && usage_page == 0x000C && (usage == 0x0001 || usage == 0) {
        return true;
    }
    is_hidpp_collection(usage_page)
}

/// Returns true if this Logitech HID interface supports 20-byte `0x11` long HID++ 2.0 packets.
pub fn supports_hidpp20_long_for_device(pid: u16, usage_page: u16, usage: u16) -> bool {
    if pid == LOGITECH_G535_PID && usage_page == 0x000C {
        return true;
    }
    supports_hidpp20_long(usage_page, usage)
}

/// Returns true if this HID collection allows 20-byte `0x11` long HID++ 2.0 packets.
/// On Windows, `0xFF00` separates 7-byte short (`usage == 0x0001`) and 20-byte long (`usage == 0x0002`),
/// whereas `0xFF43` (Bolt), `usage == 0`, and Linux `hidraw` accept `0x11`.
pub fn supports_hidpp20_long(usage_page: u16, usage: u16) -> bool {
    cfg!(target_os = "linux")
        || usage_page == 0
        || usage_page == HIDPP_USAGE_PAGE_BOLT
        || usage == 0
        || usage == 0x0002
}

/// Returns true if this HID collection allows 7-byte `0x10` short HID++ 1.0 packets.
pub fn supports_hidpp10_short(usage_page: u16, usage: u16) -> bool {
    cfg!(target_os = "linux")
        || usage_page == 0
        || (usage_page == HIDPP_USAGE_PAGE && (usage == 0 || usage == 0x0001))
}

fn exchange_hidpp_packet(dev: &HidDevice, req: &[u8]) -> Option<[u8; 32]> {
    if req.len() < 4 || dev.write(req).is_err() {
        return None;
    }
    let is_long = req[0] == HIDPP_REPORT_LONG;
    let expected_idx = req[1];
    let expected_feat_or_sub = req[2];
    let expected_sw_or_reg = if is_long { req[3] & 0x0F } else { req[3] };

    // Drain a few packets in case unrelated mouse/keyboard events arrive first.
    for _ in 0..8 {
        let mut buf = [0u8; 32];
        let n = dev.read_timeout(&mut buf, 180).ok()?;
        if n == 0 {
            break;
        }
        if n < 7 {
            continue;
        }
        let report_id = buf[0];
        if report_id != HIDPP_REPORT_SHORT && report_id != HIDPP_REPORT_LONG {
            continue;
        }
        if buf[1] != expected_idx && !(expected_idx == 0xFF && buf[1] == 0x00) {
            continue;
        }

        let is_match = if is_long {
            // Normal HID++ 2.0 reply, HID++ 2.0 error (0xFF), or HID++ 1.0 error (0x8F)
            (buf[2] == expected_feat_or_sub && (buf[3] & 0x0F) == expected_sw_or_reg)
                || (buf[2] == 0xFF
                    && buf[3] == expected_feat_or_sub
                    && (buf[4] & 0x0F) == expected_sw_or_reg)
                || (report_id == HIDPP_REPORT_SHORT
                    && buf[2] == HIDPP10_ERR_MSG
                    && buf[3] == expected_feat_or_sub
                    && (buf[4] & 0x0F) == expected_sw_or_reg)
        } else {
            // Normal HID++ 1.0 GET_REGISTER reply or HID++ 1.0 error (0x8F)
            report_id == HIDPP_REPORT_SHORT
                && ((buf[2] == expected_feat_or_sub && buf[3] == expected_sw_or_reg)
                    || (buf[2] == HIDPP10_ERR_MSG
                        && buf[3] == expected_feat_or_sub
                        && buf[4] == expected_sw_or_reg))
        };

        if is_match {
            return Some(buf);
        }
    }
    None
}

enum FeatureLookup {
    Index(u8),
    Unsupported,
    Sleeping,
    EmptySlot,
    ProtocolError,
}

fn lookup_feature_idx(dev: &HidDevice, device_idx: u8, feature_id: u16) -> FeatureLookup {
    let req = build_get_feature_request(device_idx, feature_id);
    let Some(resp) = exchange_hidpp_packet(dev, &req) else {
        return FeatureLookup::ProtocolError;
    };
    if let Some(err_code) = hidpp_error_code(&resp) {
        if is_empty_slot_error_code(err_code) {
            return FeatureLookup::EmptySlot;
        }
        if is_sleeping_error_code(err_code) {
            return FeatureLookup::Sleeping;
        }
        return FeatureLookup::ProtocolError;
    }
    match parse_get_feature_response(&resp) {
        Some(idx) => FeatureLookup::Index(idx),
        None => FeatureLookup::Unsupported,
    }
}

fn query_device_name(dev: &HidDevice, device_idx: u8, feat_idx: u8) -> Option<String> {
    let count_req = build_feature_request(device_idx, feat_idx, 0, [0, 0, 0]);
    let count_resp = exchange_hidpp_packet(dev, &count_req)?;
    if is_hidpp_error(&count_resp) {
        return None;
    }
    let total_len = (count_resp[4] as usize).min(64);
    if total_len == 0 {
        return None;
    }

    let mut name_bytes = Vec::with_capacity(total_len);
    while name_bytes.len() < total_len {
        let offset = name_bytes.len() as u8;
        let chunk_req = build_feature_request(device_idx, feat_idx, 1, [offset, 0, 0]);
        let Some(chunk_resp) = exchange_hidpp_packet(dev, &chunk_req) else {
            break;
        };
        if is_hidpp_error(&chunk_resp) {
            break;
        }
        let remaining = total_len - name_bytes.len();
        let take = remaining.min(16).min(chunk_resp.len().saturating_sub(4));
        name_bytes.extend_from_slice(&chunk_resp[4..4 + take]);
        if take == 0 {
            break;
        }
    }

    let name = String::from_utf8_lossy(&name_bytes)
        .trim_end_matches('\0')
        .trim()
        .to_string();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

enum SlotProbe {
    Online(DeviceBattery),
    Sleeping,
    EmptyOrUnsupported,
}

struct SlotContext<'a> {
    dev: &'a HidDevice,
    device_idx: u8,
    fallback_name: &'a str,
    pid: u16,
    is_receiver: bool,
    now: u64,
}

fn build_hidpp_device(
    ctx: &SlotContext<'_>,
    raw_name: Option<String>,
    category: DeviceCategory,
    percent: u8,
    charging: ChargingState,
    voltage_mv: Option<u16>,
) -> DeviceBattery {
    crate::build_hid_device(
        format!("hidpp:{:04x}:{:02x}", ctx.pid, ctx.device_idx),
        raw_name,
        category,
        if ctx.is_receiver {
            ConnectionKind::UsbDongle
        } else {
            ConnectionKind::WiredUsb
        },
        percent,
        charging,
        voltage_mv,
        "hid++",
        ctx.now,
    )
}

fn query_hidpp20_slot(ctx: &SlotContext<'_>) -> SlotProbe {
    let dev = ctx.dev;
    let device_idx = ctx.device_idx;
    let battery_reading = match lookup_feature_idx(dev, device_idx, FEATURE_UNIFIED_BATTERY) {
        FeatureLookup::Index(idx) => {
            let Some(resp) =
                exchange_hidpp_packet(dev, &build_feature_request(device_idx, idx, 1, [0, 0, 0]))
            else {
                return SlotProbe::Sleeping;
            };
            if hidpp_error_code(&resp).is_some_and(is_sleeping_error_code) {
                return SlotProbe::Sleeping;
            }
            let Some((pct, chg)) = parse_unified_battery_0x1004(&resp) else {
                return SlotProbe::EmptyOrUnsupported;
            };
            (pct, None, chg)
        }
        FeatureLookup::EmptySlot => return SlotProbe::EmptyOrUnsupported,
        FeatureLookup::Sleeping => return SlotProbe::Sleeping,
        FeatureLookup::ProtocolError => return SlotProbe::EmptyOrUnsupported,
        FeatureLookup::Unsupported => {
            match lookup_feature_idx(dev, device_idx, FEATURE_BATTERY_STATUS) {
                FeatureLookup::Index(idx) => {
                    let Some(resp) = exchange_hidpp_packet(
                        dev,
                        &build_feature_request(device_idx, idx, 0, [0, 0, 0]),
                    ) else {
                        return SlotProbe::Sleeping;
                    };
                    if hidpp_error_code(&resp).is_some_and(is_sleeping_error_code) {
                        return SlotProbe::Sleeping;
                    }
                    let Some((pct, chg)) = parse_battery_status_0x1000(&resp) else {
                        return SlotProbe::EmptyOrUnsupported;
                    };
                    (pct, None, chg)
                }
                FeatureLookup::EmptySlot => return SlotProbe::EmptyOrUnsupported,
                FeatureLookup::Sleeping => return SlotProbe::Sleeping,
                FeatureLookup::ProtocolError => return SlotProbe::EmptyOrUnsupported,
                FeatureLookup::Unsupported => {
                    match lookup_feature_idx(dev, device_idx, FEATURE_BATTERY_VOLTAGE) {
                        FeatureLookup::Index(idx) => {
                            let Some(resp) = exchange_hidpp_packet(
                                dev,
                                &build_feature_request(device_idx, idx, 0, [0, 0, 0]),
                            ) else {
                                return SlotProbe::Sleeping;
                            };
                            if hidpp_error_code(&resp).is_some_and(is_sleeping_error_code) {
                                return SlotProbe::Sleeping;
                            }
                            let Some((pct, mv, chg)) = parse_battery_voltage_0x1001(&resp) else {
                                return SlotProbe::EmptyOrUnsupported;
                            };
                            (pct, Some(mv), chg)
                        }
                        FeatureLookup::EmptySlot => return SlotProbe::EmptyOrUnsupported,
                        FeatureLookup::Sleeping => return SlotProbe::Sleeping,
                        FeatureLookup::ProtocolError => return SlotProbe::EmptyOrUnsupported,
                        FeatureLookup::Unsupported => {
                            match lookup_feature_idx(dev, device_idx, FEATURE_ADC_MEASUREMENT) {
                                FeatureLookup::Index(idx) => {
                                    let Some(resp) = exchange_hidpp_packet(
                                        dev,
                                        &build_feature_request(device_idx, idx, 0, [0, 0, 0]),
                                    ) else {
                                        return SlotProbe::Sleeping;
                                    };
                                    if hidpp_error_code(&resp).is_some_and(is_sleeping_error_code) {
                                        return SlotProbe::Sleeping;
                                    }
                                    match parse_adc_measurement_0x1f20(&resp) {
                                        Some(AdcMeasurementReading::Online {
                                            percent,
                                            voltage_mv,
                                            charging,
                                        }) => (percent, Some(voltage_mv), charging),
                                        Some(AdcMeasurementReading::Sleeping) => {
                                            return SlotProbe::Sleeping;
                                        }
                                        None => return SlotProbe::EmptyOrUnsupported,
                                    }
                                }
                                FeatureLookup::Sleeping => return SlotProbe::Sleeping,
                                _ => return SlotProbe::EmptyOrUnsupported,
                            }
                        }
                    }
                }
            }
        }
    };

    let (percent, voltage_mv, charging) = battery_reading;
    let mut raw_name = Some(ctx.fallback_name.to_string());
    let mut category = DeviceBattery::infer_category_from_name(ctx.fallback_name);

    if let FeatureLookup::Index(name_idx) = lookup_feature_idx(dev, device_idx, FEATURE_DEVICE_NAME)
    {
        if let Some(resolved) = query_device_name(dev, device_idx, name_idx) {
            category = DeviceBattery::infer_category_from_name(&resolved);
            raw_name = Some(resolved);
        }
        if let Some(type_resp) = exchange_hidpp_packet(
            dev,
            &build_feature_request(device_idx, name_idx, 2, [0, 0, 0]),
        ) {
            if !is_hidpp_error(&type_resp) {
                category =
                    map_hidpp_device_type(type_resp[4], raw_name.as_deref().unwrap_or_default());
            }
        }
    }

    SlotProbe::Online(build_hidpp_device(
        ctx, raw_name, category, percent, charging, voltage_mv,
    ))
}

fn query_hidpp10_slot(ctx: &SlotContext<'_>) -> SlotProbe {
    let mileage_req = build_hidpp10_get_register(ctx.device_idx, HIDPP10_REG_BATTERY_MILEAGE);
    if let Some(resp) = exchange_hidpp_packet(ctx.dev, &mileage_req) {
        if let Some(err_code) = hidpp_error_code(&resp) {
            if is_empty_slot_error_code(err_code) {
                return SlotProbe::EmptyOrUnsupported;
            }
            if is_sleeping_error_code(err_code) {
                return SlotProbe::Sleeping;
            }
        } else if let Some((pct, chg)) = parse_hidpp10_battery_mileage_0x0d(&resp) {
            let category = DeviceBattery::infer_category_from_name(ctx.fallback_name);
            return SlotProbe::Online(build_hidpp_device(
                ctx,
                Some(ctx.fallback_name.to_string()),
                category,
                pct,
                chg,
                None,
            ));
        }
    }

    let status_req = build_hidpp10_get_register(ctx.device_idx, HIDPP10_REG_BATTERY_STATUS);
    if let Some(resp) = exchange_hidpp_packet(ctx.dev, &status_req) {
        if let Some(err_code) = hidpp_error_code(&resp) {
            if is_empty_slot_error_code(err_code) {
                return SlotProbe::EmptyOrUnsupported;
            }
            if is_sleeping_error_code(err_code) {
                return SlotProbe::Sleeping;
            }
        } else if let Some((pct, chg)) = parse_hidpp10_battery_status_0x07(&resp) {
            let category = DeviceBattery::infer_category_from_name(ctx.fallback_name);
            return SlotProbe::Online(build_hidpp_device(
                ctx,
                Some(ctx.fallback_name.to_string()),
                category,
                pct,
                chg,
                None,
            ));
        }
    }

    SlotProbe::EmptyOrUnsupported
}

fn query_slot_with_fallback(
    ctx: &SlotContext<'_>,
    allow_long: bool,
    allow_short: bool,
) -> SlotProbe {
    if allow_long {
        match query_hidpp20_slot(ctx) {
            SlotProbe::Online(dev_bat) => return SlotProbe::Online(dev_bat),
            SlotProbe::Sleeping => return SlotProbe::Sleeping,
            SlotProbe::EmptyOrUnsupported => {}
        }
    }
    if allow_short {
        return query_hidpp10_slot(ctx);
    }
    SlotProbe::EmptyOrUnsupported
}

/// Returns true if `info` is a Logitech vendor HID++ collection (`0xFF00`, `0xFF43`, or `0`).
pub fn is_hidpp_collection(usage_page: u16) -> bool {
    usage_page == 0 || usage_page == HIDPP_USAGE_PAGE || usage_page == HIDPP_USAGE_PAGE_BOLT
}

/// Queries a Logitech HID++ collection while tracking already-resolved device IDs and sleeping slots.
pub fn poll_logitech_device_with_diagnostics(
    dev: &HidDevice,
    info: &hidapi::DeviceInfo,
    seen_device_ids: &mut HashSet<String>,
    now: u64,
) -> LogitechPollOutcome {
    let mut outcome = LogitechPollOutcome::default();
    let pid = info.product_id();
    let usage_page = info.usage_page();
    let usage = info.usage();
    if !is_hidpp_interface(pid, usage_page, usage) {
        return outcome;
    }

    let allow_long = supports_hidpp20_long_for_device(pid, usage_page, usage);
    let allow_short = supports_hidpp10_short(usage_page, usage) || allow_long;

    let fallback_name =
        crate::clean_product_name(info).unwrap_or_else(|| format!("Logitech Device ({pid:04x})"));

    let direct_id = format!("hidpp:{pid:04x}:ff");
    if !seen_device_ids.contains(&direct_id) {
        let ctx = SlotContext {
            dev,
            device_idx: 0xFF,
            fallback_name: &fallback_name,
            pid,
            is_receiver: false,
            now,
        };
        match query_slot_with_fallback(&ctx, allow_long, allow_short) {
            SlotProbe::Online(direct) => {
                seen_device_ids.insert(direct.id.clone());
                outcome.devices.push(direct);
                return outcome;
            }
            SlotProbe::Sleeping => outcome.sleeping_slots.push(0xFF),
            SlotProbe::EmptyOrUnsupported => {}
        }
    }

    for slot in 1u8..=6 {
        let slot_id = format!("hidpp:{pid:04x}:{slot:02x}");
        if seen_device_ids.contains(&slot_id) {
            continue;
        }
        let ctx = SlotContext {
            dev,
            device_idx: slot,
            fallback_name: &fallback_name,
            pid,
            is_receiver: true,
            now,
        };
        match query_slot_with_fallback(&ctx, allow_long, allow_short) {
            SlotProbe::Online(paired) => {
                seen_device_ids.insert(paired.id.clone());
                outcome.devices.push(paired);
            }
            SlotProbe::Sleeping => outcome.sleeping_slots.push(slot),
            SlotProbe::EmptyOrUnsupported => {}
        }
    }

    outcome
}

/// Queries a Logitech HID++ device (direct `0xFF` or paired receiver slots `1..=6`).
pub fn poll_logitech_device(
    dev: &HidDevice,
    info: &hidapi::DeviceInfo,
    now: u64,
) -> Vec<DeviceBattery> {
    let mut seen = HashSet::new();
    poll_logitech_device_with_diagnostics(dev, info, &mut seen, now).devices
}

/// Scans all connected Logitech HID++ interfaces (direct + Unifying/Bolt/Lightspeed slots 1..=6).
pub fn poll_logitech_devices() -> Result<Vec<DeviceBattery>, ProviderError> {
    let api = HidApi::new()
        .map_err(|e| ProviderError::Unavailable(format!("HidApi init failed: {e}")))?;

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let mut infos: Vec<_> = api
        .device_list()
        .filter(|i| {
            i.vendor_id() == LOGITECH_VENDOR_ID
                && is_hidpp_interface(i.product_id(), i.usage_page(), i.usage())
        })
        .collect();
    // Poll long HID++ 2.0 collections before short-only (usage == 0x0001) collections.
    infos.sort_by_key(|i| {
        !supports_hidpp20_long_for_device(i.product_id(), i.usage_page(), i.usage())
    });

    let mut seen_paths = HashSet::new();
    let mut seen_ids = HashSet::new();
    let mut results = Vec::new();

    for info in infos {
        let path_key = info.path().to_string_lossy().into_owned();
        if !seen_paths.insert(path_key) {
            continue;
        }
        let Ok(dev) = info.open_device(&api) else {
            continue;
        };
        results
            .extend(poll_logitech_device_with_diagnostics(&dev, info, &mut seen_ids, now).devices);
    }

    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_get_feature_packet() {
        let pkt = build_get_feature_request(0x01, 0x1004);
        assert_eq!(pkt[0], 0x11);
        assert_eq!(pkt[1], 0x01);
        assert_eq!(pkt[2], 0x00);
        assert_eq!(pkt[3], 0x0A);
        assert_eq!(pkt[4], 0x10);
        assert_eq!(pkt[5], 0x04);
    }

    #[test]
    fn parses_get_feature_and_rejects_errors() {
        let mut resp = [0u8; 20];
        resp[0] = 0x11;
        resp[1] = 0x01;
        resp[2] = 0x00;
        resp[3] = 0x0A;
        resp[4] = 0x07;
        assert_eq!(parse_get_feature_response(&resp), Some(7));

        resp[4] = 0x00;
        assert_eq!(parse_get_feature_response(&resp), None);

        resp[2] = 0xFF; // HID++ 2.0 error
        resp[4] = 0x07;
        assert_eq!(parse_get_feature_response(&resp), None);
    }

    #[test]
    fn parses_unified_battery_0x1004() {
        let mut resp = [0u8; 20];
        resp[0] = 0x11;
        resp[4] = 83;
        resp[6] = 1; // charging
        assert_eq!(
            parse_unified_battery_0x1004(&resp),
            Some((83, ChargingState::Charging))
        );

        resp[4] = 100;
        resp[6] = 3; // full
        assert_eq!(
            parse_unified_battery_0x1004(&resp),
            Some((100, ChargingState::Full))
        );

        resp[4] = 0xFF; // invalid/offline
        assert_eq!(parse_unified_battery_0x1004(&resp), None);
    }

    #[test]
    fn parses_battery_status_0x1000() {
        let mut resp = [0u8; 20];
        resp[0] = 0x11;
        resp[4] = 45;
        resp[6] = 0; // discharging
        assert_eq!(
            parse_battery_status_0x1000(&resp),
            Some((45, ChargingState::Discharging))
        );
    }

    #[test]
    fn parses_battery_voltage_0x1001() {
        let mut resp = [0u8; 20];
        resp[0] = 0x11;
        let mv = 3980u16.to_be_bytes();
        resp[4] = mv[0];
        resp[5] = mv[1];
        resp[6] = 0x00; // discharging
        let (pct, parsed_mv, chg) = parse_battery_voltage_0x1001(&resp).unwrap();
        assert_eq!(parsed_mv, 3980);
        assert_eq!(pct, 75);
        assert_eq!(chg, ChargingState::Discharging);

        resp[4] = 0;
        resp[5] = 0; // offline 0 mV
        assert_eq!(parse_battery_voltage_0x1001(&resp), None);
    }

    #[test]
    fn builds_and_parses_hidpp10_0x07_battery_status() {
        let req = build_hidpp10_get_register(0x02, HIDPP10_REG_BATTERY_STATUS);
        assert_eq!(req, [0x10, 0x02, 0x81, 0x07, 0x00, 0x00, 0x00]);

        let good = [0x10, 0x02, 0x81, 0x07, 0x05, 0x00, 0x00];
        assert_eq!(
            parse_hidpp10_battery_status_0x07(&good),
            Some((50, ChargingState::Discharging))
        );

        let charging = [0x10, 0x02, 0x81, 0x07, 0x03, 0x21, 0x00];
        assert_eq!(
            parse_hidpp10_battery_status_0x07(&charging),
            Some((20, ChargingState::Charging))
        );

        let full = [0x10, 0x02, 0x81, 0x07, 0x07, 0x22, 0x00];
        assert_eq!(
            parse_hidpp10_battery_status_0x07(&full),
            Some((100, ChargingState::Full))
        );

        // Offline / sleeping unknown level 0 or error 0x8F
        let unknown = [0x10, 0x02, 0x81, 0x07, 0x00, 0x00, 0x00];
        assert_eq!(parse_hidpp10_battery_status_0x07(&unknown), None);

        let err_offline = [0x10, 0x02, 0x8F, 0x81, 0x07, 0x09, 0x00];
        assert_eq!(parse_hidpp10_battery_status_0x07(&err_offline), None);
    }

    #[test]
    fn parses_hidpp10_0x0d_battery_mileage_and_filters_offline() {
        let req = build_hidpp10_get_register(0x01, HIDPP10_REG_BATTERY_MILEAGE);
        assert_eq!(req, [0x10, 0x01, 0x81, 0x0D, 0x00, 0x00, 0x00]);

        let discharging = [0x10, 0x01, 0x81, 0x0D, 64, 0x10, 0x00];
        assert_eq!(
            parse_hidpp10_battery_mileage_0x0d(&discharging),
            Some((64, ChargingState::Discharging))
        );

        let charging = [0x10, 0x01, 0x81, 0x0D, 88, 0x00, 0x40];
        assert_eq!(
            parse_hidpp10_battery_mileage_0x0d(&charging),
            Some((88, ChargingState::Charging))
        );

        let full = [0x10, 0x01, 0x81, 0x0D, 100, 0x00, 0x80];
        assert_eq!(
            parse_hidpp10_battery_mileage_0x0d(&full),
            Some((100, ChargingState::Full))
        );

        let zeroed_offline = [0x10, 0x01, 0x81, 0x0D, 0, 0, 0];
        assert_eq!(parse_hidpp10_battery_mileage_0x0d(&zeroed_offline), None);

        let invalid_pct = [0x10, 0x01, 0x81, 0x0D, 0xFF, 0, 0];
        assert_eq!(parse_hidpp10_battery_mileage_0x0d(&invalid_pct), None);
    }

    #[test]
    fn enforces_hidpp_collection_separation_rules() {
        assert!(supports_hidpp20_long(0xFF00, 0x0002));
        assert!(supports_hidpp20_long(0xFF00, 0x0000));
        assert!(supports_hidpp20_long(0xFF43, 0x0202));
        assert!(supports_hidpp10_short(0xFF00, 0x0001));
        if cfg!(not(target_os = "linux")) {
            assert!(!supports_hidpp20_long(0xFF00, 0x0001));
        }
    }

    #[test]
    fn parses_unified_battery_0x1004_coarse_fallback_and_slow_recharge() {
        let mut resp = [0u8; 20];
        resp[0] = 0x11;

        // Coarse bitmask fallback when buf[4] == 0
        for (bits, expected_pct) in [(8, 90), (4, 50), (2, 20), (1, 5)] {
            resp[4] = 0;
            resp[5] = bits;
            resp[6] = 0;
            assert_eq!(
                parse_unified_battery_0x1004(&resp),
                Some((expected_pct, ChargingState::Discharging))
            );
        }

        // Slow recharge (4) maps to Charging
        resp[4] = 62;
        resp[5] = 0;
        resp[6] = 4;
        assert_eq!(
            parse_unified_battery_0x1004(&resp),
            Some((62, ChargingState::Charging))
        );

        // buf[4] == 0, buf[5] == 0, Full (3) -> 100% Full
        resp[4] = 0;
        resp[5] = 0;
        resp[6] = 3;
        assert_eq!(
            parse_unified_battery_0x1004(&resp),
            Some((100, ChargingState::Full))
        );

        // buf[4] == 0, buf[5] == 0, Discharging -> None
        resp[4] = 0;
        resp[5] = 0;
        resp[6] = 0;
        assert_eq!(parse_unified_battery_0x1004(&resp), None);
    }

    #[test]
    fn parses_adc_measurement_0x1f20_online_charging_and_sleeping() {
        let mut resp = [0u8; 20];
        resp[0] = 0x11;
        resp[1] = 0xFF;
        resp[2] = 0x05;
        resp[3] = 0x0A;

        // Online discharging at 3980 mV (75%)
        let mv = 3980u16.to_be_bytes();
        resp[4] = mv[0];
        resp[5] = mv[1];
        resp[6] = 0x01; // active, not charging
        assert_eq!(
            parse_adc_measurement_0x1f20(&resp),
            Some(AdcMeasurementReading::Online {
                percent: 75,
                voltage_mv: 3980,
                charging: ChargingState::Discharging,
            })
        );

        // Online charging at 4080 mV (90%)
        let mv_chg = 4080u16.to_be_bytes();
        resp[4] = mv_chg[0];
        resp[5] = mv_chg[1];
        resp[6] = 0x03; // active + charging
        assert_eq!(
            parse_adc_measurement_0x1f20(&resp),
            Some(AdcMeasurementReading::Online {
                percent: 90,
                voltage_mv: 4080,
                charging: ChargingState::Charging,
            })
        );

        // Sleeping (bit 0 clear), even with 0 mV
        resp[4] = 0x00;
        resp[5] = 0x00;
        resp[6] = 0x00;
        assert_eq!(
            parse_adc_measurement_0x1f20(&resp),
            Some(AdcMeasurementReading::Sleeping)
        );

        // Active with out-of-range voltage -> None
        resp[4] = 0x01;
        resp[5] = 0x00;
        resp[6] = 0x01;
        assert_eq!(parse_adc_measurement_0x1f20(&resp), None);

        // HID++ error frame -> None
        resp[2] = 0xFF;
        resp[4] = mv[0];
        resp[5] = mv[1];
        resp[6] = 0x01;
        assert_eq!(parse_adc_measurement_0x1f20(&resp), None);
    }

    #[test]
    fn enforces_webcam_g535_and_non_hidpp_guards() {
        // Webcams are always rejected
        assert!(is_logitech_webcam(0x0800));
        assert!(is_logitech_webcam(0x085E));
        assert!(is_logitech_webcam(0x09FF));
        assert!(!is_logitech_webcam(0x07FF));
        assert!(!is_logitech_webcam(0x0A00));
        assert!(!is_logitech_webcam(0xC539));
        assert!(!is_hidpp_interface(0x085E, 0xFF00, 0x0002));
        assert!(!is_hidpp_interface(0x085E, 0x0000, 0x0000));

        // G930 (0x0A1F) and ASTRO A50 Gen 5 (0x0B1C) are excluded from HID++
        assert!(is_non_hidpp_logitech_pid(0x0A1F));
        assert!(is_non_hidpp_logitech_pid(0x0B1C));
        assert!(!is_non_hidpp_logitech_pid(LOGITECH_G535_PID));
        assert!(!is_hidpp_interface(0x0A1F, 0xFF00, 0x0001));
        assert!(!is_hidpp_interface(0x0B1C, 0xFF00, 0x0002));
        assert!(!is_hidpp_interface(0x0B1C, 0x0000, 0x0000));

        // G535 matches consumer control 0x000C / 0x0001 (and usage 0) and allows long HID++ 2.0
        assert!(is_hidpp_interface(LOGITECH_G535_PID, 0x000C, 0x0001));
        assert!(is_hidpp_interface(LOGITECH_G535_PID, 0x000C, 0x0000));
        assert!(!is_hidpp_interface(LOGITECH_G535_PID, 0x000C, 0x0002));
        assert!(!is_hidpp_interface(0xC539, 0x000C, 0x0001));
        assert!(supports_hidpp20_long_for_device(
            LOGITECH_G535_PID,
            0x000C,
            0x0001
        ));
    }
}
