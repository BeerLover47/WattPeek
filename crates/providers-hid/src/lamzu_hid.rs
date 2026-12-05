use crate::VendorPollStatus;
use battmon_core::{ChargingState, ConnectionKind, DeviceCategory};
use hidapi::{DeviceInfo, HidDevice};
use std::time::Duration;

pub const LAMZU_VID: u16 = 0x373E;
pub const LAMZU_REPORT_LEN: usize = 64;

const LAMZU_PID_MAYA_X_WIRED: u16 = 0x001C;
const LAMZU_PID_MAYA_X_DONGLE: u16 = 0x001E;

/// Parsed status from a LAMZU Aurora HID battery response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LamzuReading {
    Online {
        percent: u8,
        charging: ChargingState,
    },
    Sleeping,
}

/// Returns true if `(vid, usage_page)` corresponds to a LAMZU Aurora vendor HID interface.
pub fn is_lamzu_vendor_interface(vid: u16, usage_page: u16) -> bool {
    if vid != LAMZU_VID {
        return false;
    }
    matches!(usage_page, 0xFFA0 | 0xFFFF) || (cfg!(target_os = "linux") && usage_page == 0)
}

/// Builds the 64-byte LAMZU Aurora battery query payload:
/// `[0x00, 0x00, 0x02, 0x02, 0x00, 0x83, 0x00, ...]`.
pub fn build_lamzu_battery_query() -> [u8; LAMZU_REPORT_LEN] {
    let mut pkt = [0u8; LAMZU_REPORT_LEN];
    pkt[2] = 0x02;
    pkt[3] = 0x02;
    pkt[5] = 0x83;
    pkt
}

/// Builds the 65-byte report-ID-prefixed feature report buffer (`[0x00, payload...]`).
pub fn build_lamzu_feature_report() -> [u8; LAMZU_REPORT_LEN + 1] {
    let mut tx = [0u8; LAMZU_REPORT_LEN + 1];
    tx[0] = 0x00;
    tx[1..].copy_from_slice(&build_lamzu_battery_query());
    tx
}

fn matches_full_header(p: &[u8]) -> bool {
    p.len() >= 8 && p[2] == 0x02 && p[3] == 0x02 && p[5] == 0x83
}

fn matches_partial_header(p: &[u8]) -> bool {
    p.len() >= 8 && ((p[2] == 0x02 && p[3] == 0x02) || p[5] == 0x83)
}

/// Extracts the unshifted LAMZU payload slice from either a 64-byte unshifted buffer
/// or a 65-byte report-ID-prefixed (`0x00`) buffer.
pub fn slice_lamzu_payload(buf: &[u8]) -> Option<&[u8]> {
    if matches_full_header(buf) {
        return Some(buf);
    }
    if buf.len() >= 9 && buf[0] == 0x00 && matches_full_header(&buf[1..]) {
        return Some(&buf[1..]);
    }
    if matches_partial_header(buf) {
        return Some(buf);
    }
    if buf.len() >= 9 && buf[0] == 0x00 && matches_partial_header(&buf[1..]) {
        return Some(&buf[1..]);
    }
    None
}

/// Parses a LAMZU Aurora battery response (handling both unshifted 64-byte and
/// report-ID-prefixed 65-byte buffers). Treats `0%` or `>100%` as sleeping/offline.
pub fn parse_lamzu_battery_response(buf: &[u8]) -> Option<LamzuReading> {
    let payload = slice_lamzu_payload(buf)?;
    let charging_flag = payload[6];
    let percent = payload[7];

    if percent == 0 || percent > 100 {
        return Some(LamzuReading::Sleeping);
    }

    let charging = if charging_flag != 0 {
        if percent == 100 {
            ChargingState::Full
        } else {
            ChargingState::Charging
        }
    } else {
        ChargingState::Discharging
    };

    Some(LamzuReading::Online { percent, charging })
}

/// Resolves a clean human-friendly LAMZU model name from `product_string` or PID fallback.
pub fn resolve_lamzu_name(pid: u16, product_string: Option<&str>) -> String {
    if let Some(raw) = product_string.map(str::trim).filter(|s| !s.is_empty()) {
        let lower = raw.to_ascii_lowercase();
        if lower.contains("maya x") {
            return "LAMZU Maya X".into();
        }
        let mut cleaned = raw.to_string();
        for suffix in [
            " 8k dongle",
            " 4k dongle",
            " dongle",
            " 8k receiver",
            " 4k receiver",
            " receiver",
        ] {
            if cleaned.to_ascii_lowercase().ends_with(suffix) {
                let new_len = cleaned.len().saturating_sub(suffix.len());
                cleaned.truncate(new_len);
                cleaned = cleaned.trim_end().to_string();
                break;
            }
        }
        if !cleaned.is_empty() {
            return cleaned;
        }
    }

    match pid {
        LAMZU_PID_MAYA_X_WIRED | LAMZU_PID_MAYA_X_DONGLE => "LAMZU Maya X".into(),
        _ => "LAMZU Mouse".into(),
    }
}

/// Resolves the connection kind (`UsbDongle` vs `WiredUsb`) for a LAMZU HID device.
pub fn resolve_lamzu_connection(pid: u16, product_string: Option<&str>) -> ConnectionKind {
    if pid == LAMZU_PID_MAYA_X_DONGLE {
        return ConnectionKind::UsbDongle;
    }
    if let Some(raw) = product_string {
        let lower = raw.to_ascii_lowercase();
        if lower.contains("dongle") || lower.contains("receiver") {
            return ConnectionKind::UsbDongle;
        }
    }
    ConnectionKind::WiredUsb
}

pub(crate) fn lamzu_device_id(info: &DeviceInfo) -> String {
    let serial = crate::device_serial_or_vid_pid(info);
    format!("lamzu:{:04x}:{serial}", info.product_id())
}

fn query_lamzu_battery(dev: &HidDevice) -> Option<LamzuReading> {
    let tx65 = build_lamzu_feature_report();
    let tx64 = build_lamzu_battery_query();

    if dev.send_feature_report(&tx65).is_err() && dev.send_feature_report(&tx64).is_err() {
        return None;
    }

    std::thread::sleep(Duration::from_millis(40));

    let mut rx = [0u8; LAMZU_REPORT_LEN + 1];
    rx[0] = 0x00;
    if let Ok(len) = dev.get_feature_report(&mut rx) {
        if len > 0 && rx[..len].iter().any(|&b| b != 0) {
            if let Some(reading) = parse_lamzu_battery_response(&rx[..len]) {
                return Some(reading);
            }
        }
    }

    let mut read_buf = [0u8; LAMZU_REPORT_LEN + 1];
    if let Ok(len) = dev.read_timeout(&mut read_buf, 150) {
        if len > 0 && read_buf[..len].iter().any(|&b| b != 0) {
            return parse_lamzu_battery_response(&read_buf[..len]);
        }
    }

    None
}

/// Polls a LAMZU Aurora (`VID 0x373E`) vendor HID interface and returns
/// `Matched` / `Sleeping` / `NotApplicable`.
pub fn poll_lamzu_with_status(
    dev: &HidDevice,
    info: &DeviceInfo,
    now: u64,
) -> VendorPollStatus {
    let vid = info.vendor_id();
    let pid = info.product_id();
    if !is_lamzu_vendor_interface(vid, info.usage_page()) {
        return VendorPollStatus::NotApplicable;
    }

    match query_lamzu_battery(dev) {
        Some(LamzuReading::Online { percent, charging }) => {
            let product = crate::clean_product_name(info);
            let name = resolve_lamzu_name(pid, product.as_deref());
            let connection = resolve_lamzu_connection(pid, product.as_deref());

            VendorPollStatus::Matched(vec![crate::build_hid_device(
                lamzu_device_id(info),
                Some(name),
                DeviceCategory::Mouse,
                connection,
                percent,
                charging,
                None,
                "hid-lamzu",
                now,
            )])
        }
        Some(LamzuReading::Sleeping) | None => {
            VendorPollStatus::Sleeping("LAMZU peripheral asleep or offline".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_64_and_65_byte_query_packets() {
        let pkt = build_lamzu_battery_query();
        assert_eq!(pkt.len(), 64);
        assert_eq!(&pkt[..7], &[0x00, 0x00, 0x02, 0x02, 0x00, 0x83, 0x00]);
        assert!(pkt[7..].iter().all(|&b| b == 0));

        let feat = build_lamzu_feature_report();
        assert_eq!(feat.len(), 65);
        assert_eq!(feat[0], 0x00);
        assert_eq!(&feat[1..], &pkt);
    }

    #[test]
    fn matches_only_lamzu_vendor_usage_pages() {
        assert!(is_lamzu_vendor_interface(LAMZU_VID, 0xFFA0));
        assert!(is_lamzu_vendor_interface(LAMZU_VID, 0xFFFF));
        assert!(!is_lamzu_vendor_interface(LAMZU_VID, 0x0001));
        assert!(!is_lamzu_vendor_interface(0x1532, 0xFFA0));
    }

    #[test]
    fn parses_unshifted_64_byte_responses() {
        let mut discharging = [0u8; 64];
        discharging[2] = 0x02;
        discharging[3] = 0x02;
        discharging[5] = 0x83;
        discharging[6] = 0x00;
        discharging[7] = 74;
        assert_eq!(
            parse_lamzu_battery_response(&discharging),
            Some(LamzuReading::Online {
                percent: 74,
                charging: ChargingState::Discharging,
            })
        );

        let mut charging = discharging;
        charging[6] = 0x01;
        charging[7] = 52;
        assert_eq!(
            parse_lamzu_battery_response(&charging),
            Some(LamzuReading::Online {
                percent: 52,
                charging: ChargingState::Charging,
            })
        );

        let mut full = discharging;
        full[6] = 0x01;
        full[7] = 100;
        assert_eq!(
            parse_lamzu_battery_response(&full),
            Some(LamzuReading::Online {
                percent: 100,
                charging: ChargingState::Full,
            })
        );

        let mut sleeping = discharging;
        sleeping[6] = 0x00;
        sleeping[7] = 0;
        assert_eq!(
            parse_lamzu_battery_response(&sleeping),
            Some(LamzuReading::Sleeping)
        );
    }

    #[test]
    fn parses_report_id_shifted_65_byte_responses() {
        let mut resp = [0u8; 65];
        resp[0] = 0x00; // report ID
        resp[3] = 0x02;
        resp[4] = 0x02;
        resp[6] = 0x83;
        resp[7] = 0x00;
        resp[8] = 88;
        assert_eq!(
            parse_lamzu_battery_response(&resp),
            Some(LamzuReading::Online {
                percent: 88,
                charging: ChargingState::Discharging,
            })
        );

        resp[7] = 0x01;
        resp[8] = 41;
        assert_eq!(
            parse_lamzu_battery_response(&resp),
            Some(LamzuReading::Online {
                percent: 41,
                charging: ChargingState::Charging,
            })
        );

        resp[7] = 0x01;
        resp[8] = 100;
        assert_eq!(
            parse_lamzu_battery_response(&resp),
            Some(LamzuReading::Online {
                percent: 100,
                charging: ChargingState::Full,
            })
        );

        resp[7] = 0x00;
        resp[8] = 0;
        assert_eq!(
            parse_lamzu_battery_response(&resp),
            Some(LamzuReading::Sleeping)
        );

        let all_zeros = [0u8; 65];
        assert_eq!(parse_lamzu_battery_response(&all_zeros), None);
    }

    #[test]
    fn resolves_model_names_and_connections_for_maya_x() {
        assert_eq!(
            resolve_lamzu_name(0x001C, Some("LAMZU MAYA X")),
            "LAMZU Maya X"
        );
        assert_eq!(
            resolve_lamzu_name(0x001E, Some("LAMZU Maya X 8K Dongle")),
            "LAMZU Maya X"
        );
        assert_eq!(resolve_lamzu_name(0x001C, None), "LAMZU Maya X");
        assert_eq!(resolve_lamzu_name(0x001E, None), "LAMZU Maya X");
        assert_eq!(
            resolve_lamzu_name(0x0025, Some("LAMZU Thorn 4K Dongle")),
            "LAMZU Thorn"
        );

        assert_eq!(
            resolve_lamzu_connection(0x001C, Some("LAMZU MAYA X")),
            ConnectionKind::WiredUsb
        );
        assert_eq!(
            resolve_lamzu_connection(0x001E, Some("LAMZU Maya X 8K Dongle")),
            ConnectionKind::UsbDongle
        );
        assert_eq!(
            resolve_lamzu_connection(0x001E, None),
            ConnectionKind::UsbDongle
        );
        assert_eq!(
            resolve_lamzu_connection(0x0025, Some("LAMZU Thorn 4K Dongle")),
            ConnectionKind::UsbDongle
        );
    }
}
