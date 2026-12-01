use battmon_core::{
    ChargingState, ConnectionKind, DeviceBattery, DeviceCategory, ProviderError,
};
use hidapi::{HidApi, HidDevice};
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

pub const LOGITECH_VENDOR_ID: u16 = 0x046D;
pub const HIDPP_USAGE_PAGE: u16 = 0xFF00;
pub const HIDPP_REPORT_SHORT: u8 = 0x10;
pub const HIDPP_REPORT_LONG: u8 = 0x11;
pub const HIDPP_SOFTWARE_ID: u8 = 0x0A;
pub const HIDPP_LONG_LEN: usize = 20;

const FEATURE_IROOT: u16 = 0x0000;
const FEATURE_DEVICE_NAME: u16 = 0x0005;
const FEATURE_BATTERY_STATUS: u16 = 0x1000;
const FEATURE_BATTERY_VOLTAGE: u16 = 0x1001;
const FEATURE_UNIFIED_BATTERY: u16 = 0x1004;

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

/// Returns true if a HID++ response represents a protocol or offline-device error.
pub fn is_hidpp_error(buf: &[u8]) -> bool {
    if buf.len() < 4 {
        return true;
    }
    // HID++ 2.0 error (feature index 0xFF) or HID++ 1.0 error (sub-id 0x8F)
    buf[2] == 0xFF || (buf[0] == HIDPP_REPORT_SHORT && buf[2] == 0x8F)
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
    if buf.len() < 7 || is_hidpp_error(buf) {
        return None;
    }
    let soc = buf[4].min(100);
    let charging = match buf[6] {
        0 => ChargingState::Discharging,
        1 | 2 => ChargingState::Charging,
        3 => ChargingState::Full,
        _ => ChargingState::Unknown,
    };
    Some((soc, charging))
}

/// Parses `x1000 Battery Level Status::GetBatteryLevelStatus` -> `(percent, charging_state)`.
pub fn parse_battery_status_0x1000(buf: &[u8]) -> Option<(u8, ChargingState)> {
    if buf.len() < 7 || is_hidpp_error(buf) {
        return None;
    }
    let level = buf[4].min(100);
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

fn exchange_hidpp(dev: &HidDevice, req: &[u8; HIDPP_LONG_LEN]) -> Option<[u8; 32]> {
    if dev.write(req).ok()? == 0 {
        return None;
    }
    let expected_idx = req[1];
    let expected_feat = req[2];
    let expected_sw = req[3] & 0x0F;

    // Drain a few packets in case unrelated mouse/keyboard events arrive first.
    for _ in 0..8 {
        let mut buf = [0u8; 32];
        let n = dev.read_timeout(&mut buf, 180).ok()?;
        if n < 7 {
            continue;
        }
        let report_id = buf[0];
        if report_id != HIDPP_REPORT_SHORT && report_id != HIDPP_REPORT_LONG {
            continue;
        }
        if buf[1] != expected_idx {
            continue;
        }
        // Match normal response or HID++ 2.0 error referencing our request.
        let is_match = (buf[2] == expected_feat && (buf[3] & 0x0F) == expected_sw)
            || (buf[2] == 0xFF && buf[3] == expected_feat && (buf[4] & 0x0F) == expected_sw);
        if is_match {
            return Some(buf);
        }
    }
    None
}

fn query_feature_idx(dev: &HidDevice, device_idx: u8, feature_id: u16) -> Option<u8> {
    let req = build_get_feature_request(device_idx, feature_id);
    let resp = exchange_hidpp(dev, &req)?;
    parse_get_feature_response(&resp)
}

fn query_device_name(dev: &HidDevice, device_idx: u8, feat_idx: u8) -> Option<String> {
    let count_req = build_feature_request(device_idx, feat_idx, 0, [0, 0, 0]);
    let count_resp = exchange_hidpp(dev, &count_req)?;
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
        let Some(chunk_resp) = exchange_hidpp(dev, &chunk_req) else {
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

fn query_slot(
    dev: &HidDevice,
    device_idx: u8,
    fallback_name: &str,
    pid: u16,
    is_receiver: bool,
    now: u64,
) -> Option<DeviceBattery> {
    // Check Unified Battery (0x1004), Battery Status (0x1000), or Battery Voltage (0x1001).
    let (percent, voltage_mv, charging) =
        if let Some(idx) = query_feature_idx(dev, device_idx, FEATURE_UNIFIED_BATTERY) {
            let resp = exchange_hidpp(dev, &build_feature_request(device_idx, idx, 1, [0, 0, 0]))?;
            let (pct, chg) = parse_unified_battery_0x1004(&resp)?;
            (pct, None, chg)
        } else if let Some(idx) = query_feature_idx(dev, device_idx, FEATURE_BATTERY_STATUS) {
            let resp = exchange_hidpp(dev, &build_feature_request(device_idx, idx, 0, [0, 0, 0]))?;
            let (pct, chg) = parse_battery_status_0x1000(&resp)?;
            (pct, None, chg)
        } else {
            let idx = query_feature_idx(dev, device_idx, FEATURE_BATTERY_VOLTAGE)?;
            let resp = exchange_hidpp(dev, &build_feature_request(device_idx, idx, 0, [0, 0, 0]))?;
            let (pct, mv, chg) = parse_battery_voltage_0x1001(&resp)?;
            (pct, Some(mv), chg)
        };

    let mut raw_name = Some(fallback_name.to_string());
    let mut category = DeviceBattery::infer_category_from_name(fallback_name);

    if let Some(name_idx) = query_feature_idx(dev, device_idx, FEATURE_DEVICE_NAME) {
        if let Some(resolved) = query_device_name(dev, device_idx, name_idx) {
            category = DeviceBattery::infer_category_from_name(&resolved);
            raw_name = Some(resolved);
        }
        if let Some(type_resp) =
            exchange_hidpp(dev, &build_feature_request(device_idx, name_idx, 2, [0, 0, 0]))
        {
            if !is_hidpp_error(&type_resp) {
                category = map_hidpp_device_type(
                    type_resp[4],
                    raw_name.as_deref().unwrap_or_default(),
                );
            }
        }
    }

    Some(DeviceBattery {
        id: format!("hidpp:{pid:04x}:{device_idx:02x}"),
        name: category.label_ru().into(),
        raw_name,
        alias: None,
        category,
        connection: if is_receiver {
            ConnectionKind::UsbDongle
        } else {
            ConnectionKind::WiredUsb
        },
        percent: Some(percent),
        sub_batteries: Vec::new(),
        charging,
        voltage_mv,
        source: "hid++".into(),
        updated_at_epoch: now,
        estimated_hours_left: None,
        hidden: false,
    })
}

/// Queries a Logitech HID++ device (direct `0xFF` or paired receiver slots `1..=6`).
pub fn poll_logitech_device(
    dev: &HidDevice,
    info: &hidapi::DeviceInfo,
    now: u64,
) -> Vec<DeviceBattery> {
    let usage_page = info.usage_page();
    if usage_page != 0 && usage_page != HIDPP_USAGE_PAGE {
        return Vec::new();
    }

    let fallback_name = info
        .product_string()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Logitech Device ({:04x})", info.product_id()));
    let pid = info.product_id();

    if let Some(direct) = query_slot(dev, 0xFF, &fallback_name, pid, false, now) {
        return vec![direct];
    }

    let mut out = Vec::new();
    for slot in 1u8..=6 {
        if let Some(paired) = query_slot(dev, slot, &fallback_name, pid, true, now) {
            out.push(paired);
        }
    }
    out
}

/// Scans all connected Logitech HID++ interfaces (direct + Unifying/Bolt/Lightspeed slots 1..=6).
pub fn poll_logitech_devices() -> Result<Vec<DeviceBattery>, ProviderError> {
    let api = HidApi::new()
        .map_err(|e| ProviderError::Unavailable(format!("HidApi init failed: {e}")))?;

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let mut seen_paths = HashSet::new();
    let mut results = Vec::new();

    for info in api.device_list() {
        if info.vendor_id() != LOGITECH_VENDOR_ID {
            continue;
        }
        let path_key = info.path().to_string_lossy().into_owned();
        if !seen_paths.insert(path_key) {
            continue;
        }
        let Ok(dev) = info.open_device(&api) else {
            continue;
        };
        results.extend(poll_logitech_device(&dev, info, now));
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
    }
}
