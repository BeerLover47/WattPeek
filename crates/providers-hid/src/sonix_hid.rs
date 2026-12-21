//! SONiX 2.4 GHz wireless keyboard dongle battery protocol.
//!
//! Covers `0C45:FEFE` (IO Type 84 Magnetic Pro BL 2.4G, AJAZZ AK980 V2 / AK820 Max Plus,
//! Attack Shark X85, EWEADN X87, etc.), `0C45:FDFD` (AJAZZ AK820 Pro), `0C45:FEFC`
//! (AULA F87 Pro V2C), `05AC:024F` (AJAZZ AK820 MAX, AULA F108 Pro on interface 3),
//! and compatible SONiX `FF60:0061` 32-byte 2.4 GHz keyboard dongles.
//!
//! Read-only protocol on the 33-byte (report ID `0x00` + 32-byte payload) vendor collection:
//! - Form 1 (`0x20 0x01`):
//!   - Request: `[0x00, 0x20, 0x01, 0x00, ..., sum(bytes[1..32])]`
//!   - Reply:   `[0x20, 0x01, 0x00, level, ...]` (`level` in `1..=100`, `0` = sleeping/off)
//! - Form 2 (`GET_DEVICE_INFO`, fallback when Form 1 gives `0` or no reply):
//!   - Request: `[0x00, 0xAA, 0x10, 0x18, 0x00, ...]`
//!   - Reply:   `[0x55, 0x10, ..., mode@24, level@25, charge@26, ...]`

use crate::VendorPollStatus;
use battmon_core::{ChargingState, ConnectionKind, DeviceCategory};
use hidapi::{DeviceInfo, HidDevice};
use std::time::{Duration, Instant};

const SONIX_PAYLOAD_LEN: usize = 32;
const SONIX_REPORT_LEN: usize = SONIX_PAYLOAD_LEN + 1;
const CMD_BATTERY: u8 = 0x20;
const ARG_BATTERY: u8 = 0x01;
const CMD_INFO: [u8; 2] = [0xAA, 0x10];
const REPLY_INFO: [u8; 2] = [0x55, 0x10];
const INFO_PAGE_LEN: u8 = 0x18;
const TIMEOUT_MS: u64 = 450;

#[derive(Debug, Clone, Copy)]
struct SonixDongleSpec {
    vid: u16,
    pid: u16,
    usage_page: u16,
    usage: u16,
    /// When `Some(iface)`, require `interface_number == iface` (needed for shared IDs like
    /// `05AC:024F` so QMK/VIA keyboards on interface 1 are never probed).
    required_iface: Option<i32>,
}

const SONIX_DONGLES: &[SonixDongleSpec] = &[
    SonixDongleSpec {
        vid: 0x0C45,
        pid: 0xFEFE,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x0C45,
        pid: 0xFDFD,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x0C45,
        pid: 0xFEFC,
        usage_page: 0xFF80,
        usage: 0x0001,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x05AC,
        pid: 0x024F,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: Some(3),
    },
    // Additional SONiX FF60:0061 2.4G keyboard dongles.
    SonixDongleSpec {
        vid: 0x342D,
        pid: 0xE479,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x342D,
        pid: 0xE411,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: Some(1),
    },
    SonixDongleSpec {
        vid: 0x342D,
        pid: 0xE489,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: Some(2),
    },
    SonixDongleSpec {
        vid: 0x342D,
        pid: 0xE485,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x342D,
        pid: 0xE4BC,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x342D,
        pid: 0xE4C2,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x342D,
        pid: 0xE407,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x342D,
        pid: 0xE51A,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x342D,
        pid: 0xE487,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x342D,
        pid: 0xE537,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x342D,
        pid: 0xE49F,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x342D,
        pid: 0xE4C5,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x342D,
        pid: 0xE471,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x342D,
        pid: 0xEA80,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x19F5,
        pid: 0x3245,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x19F5,
        pid: 0x32F5,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x362D,
        pid: 0xD028,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x362D,
        pid: 0xD030,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x362D,
        pid: 0xD101,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x362D,
        pid: 0xD107,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x36B0,
        pid: 0x30BD,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x36B0,
        pid: 0x3122,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x36B0,
        pid: 0x3035,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x36B0,
        pid: 0x3005,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x36B0,
        pid: 0x2003,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x0DB0,
        pid: 0x0CA0,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x0DB0,
        pid: 0x8A8F,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x373B,
        pid: 0x111F,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x373B,
        pid: 0x1053,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x373B,
        pid: 0x1151,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x373B,
        pid: 0x1193,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x373B,
        pid: 0x11FF,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x388D,
        pid: 0x0003,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x55D4,
        pid: 0x0664,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x6D66,
        pid: 0x8888,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0x6D66,
        pid: 0x8572,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0xFFFE,
        pid: 0x003D,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
    SonixDongleSpec {
        vid: 0xFFFE,
        pid: 0x0047,
        usage_page: 0xFF60,
        usage: 0x0061,
        required_iface: None,
    },
];

/// Returns true if `(vid, pid, interface_number, usage_page, usage)` matches a known SONiX 2.4G dongle.
pub fn is_sonix_interface(
    vid: u16,
    pid: u16,
    interface_number: i32,
    usage_page: u16,
    usage: u16,
) -> bool {
    let Some(spec) = SONIX_DONGLES.iter().find(|d| d.vid == vid && d.pid == pid) else {
        return false;
    };
    if let Some(req_iface) = spec.required_iface {
        if interface_number != req_iface {
            return false;
        }
    }
    (usage_page == spec.usage_page && usage == spec.usage)
        || (cfg!(target_os = "linux")
            && usage_page == 0
            && (spec.required_iface.is_some() || interface_number >= 1))
}

/// Parses Report ID 0 `(input_bytes, output_bytes)` from a HID Report Descriptor.
pub fn io_report_lengths_id0(desc: &[u8]) -> (usize, usize) {
    let mut stack: Vec<(usize, usize, u8)> = Vec::new();
    let mut report_size = 0usize;
    let mut report_count = 0usize;
    let mut report_id = 0u8;
    let mut in_bits = 0usize;
    let mut out_bits = 0usize;

    let mut i = 0usize;
    while i < desc.len() {
        let prefix = desc[i];
        i += 1;
        if prefix == 0xFE {
            if i + 1 >= desc.len() {
                break;
            }
            let len = desc[i] as usize;
            i = i.saturating_add(2 + len);
            continue;
        }
        let len = match prefix & 0x03 {
            0 => 0,
            1 => 1,
            2 => 2,
            _ => 4,
        };
        if i + len > desc.len() {
            break;
        }
        let payload = &desc[i..i + len];
        i += len;

        let item_type = (prefix >> 2) & 0x03;
        let tag = (prefix >> 4) & 0x0F;
        let val = payload
            .iter()
            .take(4)
            .enumerate()
            .fold(0u32, |acc, (idx, &b)| acc | ((b as u32) << (8 * idx)))
            as usize;

        match item_type {
            0 if tag == 0x08 && report_id == 0 => {
                in_bits = in_bits.saturating_add(report_size.saturating_mul(report_count));
            }
            0 if tag == 0x09 && report_id == 0 => {
                out_bits = out_bits.saturating_add(report_size.saturating_mul(report_count));
            }
            1 => match tag {
                0x07 => report_size = val,
                0x08 => report_id = val as u8,
                0x09 => report_count = val,
                0x0A => {
                    if stack.len() < 32 {
                        stack.push((report_size, report_count, report_id));
                    }
                }
                0x0B => {
                    if let Some((rs, rc, rid)) = stack.pop() {
                        report_size = rs;
                        report_count = rc;
                        report_id = rid;
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    (in_bits / 8, out_bits / 8)
}

/// Builds the 33-byte SONiX `0x20 0x01` battery query (`[0x00, 0x20, 0x01, ..., checksum]`).
pub fn build_battery_request() -> [u8; SONIX_REPORT_LEN] {
    let mut pkt = [0u8; SONIX_REPORT_LEN];
    pkt[0] = 0x00;
    pkt[1] = CMD_BATTERY;
    pkt[2] = ARG_BATTERY;
    pkt[SONIX_REPORT_LEN - 1] = pkt[1..SONIX_REPORT_LEN - 1]
        .iter()
        .fold(0u8, |acc, &b| acc.wrapping_add(b));
    pkt
}

/// Builds the 33-byte SONiX `GET_DEVICE_INFO` (`0xAA 0x10 0x18`) query.
pub fn build_info_request() -> [u8; SONIX_REPORT_LEN] {
    let mut pkt = [0u8; SONIX_REPORT_LEN];
    pkt[0] = 0x00;
    pkt[1..3].copy_from_slice(&CMD_INFO);
    pkt[3] = INFO_PAGE_LEN;
    pkt
}

/// Strips optional leading `0x00` Report ID from a SONiX input report.
fn strip_report_id0(buf: &[u8]) -> &[u8] {
    if buf.len() >= SONIX_REPORT_LEN && buf[0] == 0x00 {
        &buf[1..]
    } else {
        buf
    }
}

/// Parses a SONiX `0x20 0x01` reply. Returns:
/// - `Some(Some(pct))` when `pct` is in `1..=100`
/// - `Some(None)` when the command echoed with `0` (sleeping/off or unsupported)
/// - `None` when the packet is not a reply to `0x20 0x01`
pub fn parse_battery_reply(buf: &[u8]) -> Option<Option<u8>> {
    let p = strip_report_id0(buf);
    if p.len() < 4 || p[0] != CMD_BATTERY || p[1] != ARG_BATTERY || p[2] != 0x00 {
        return None;
    }
    let level = p[3];
    if (1..=100).contains(&level) {
        Some(Some(level))
    } else {
        Some(None)
    }
}

/// Parses a SONiX `GET_DEVICE_INFO` (`0x55 0x10`) reply.
///
/// Payload layout (without report ID):
/// - `p[0..2]`: `[0x55, 0x10]`
/// - `p[24]`: work mode (`0..=3`, `2` = 2.4 GHz)
/// - `p[25]`: battery percentage (`1..=100`)
pub fn parse_info_reply(buf: &[u8]) -> Option<Option<u8>> {
    let p = strip_report_id0(buf);
    if p.len() < 26 || p[0..2] != REPLY_INFO {
        return None;
    }
    let mode = p[24];
    let level = p[25];
    if mode <= 3 && (1..=100).contains(&level) {
        Some(Some(level))
    } else {
        Some(None)
    }
}

/// Strips trailing `" 2.4G"` / `" 2.4GHz"` link tags from a SONiX keyboard name.
pub fn clean_keyboard_name(product: Option<&str>) -> Option<String> {
    let mut name = product?.trim().to_string();
    for suffix in [" 2.4GHz", " 2.4Ghz", " 2.4G", " 2.4g"] {
        if let Some(stripped) = name.strip_suffix(suffix) {
            name = stripped.trim().to_string();
            break;
        }
    }
    let lower = name.to_ascii_lowercase();
    if name.is_empty() || lower == "2.4g dongle" || lower == "dongle" || lower == "usb device" {
        return None;
    }
    Some(name)
}

fn flush_input(dev: &HidDevice) {
    let mut drain = [0u8; 65];
    for _ in 0..8 {
        match dev.read_timeout(&mut drain, 0) {
            Ok(n) if n > 0 => continue,
            _ => break,
        }
    }
}

fn exchange_query(
    dev: &HidDevice,
    req: &[u8; SONIX_REPORT_LEN],
    parser: fn(&[u8]) -> Option<Option<u8>>,
    sample_rx: &mut Option<Vec<u8>>,
) -> Option<Option<u8>> {
    flush_input(dev);
    if dev.write(req).is_err() {
        return None;
    }
    let deadline = Instant::now() + Duration::from_millis(TIMEOUT_MS);
    let mut buf = [0u8; 65];
    for _ in 0..64 {
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            return None;
        }
        let Ok(n) = dev.read_timeout(&mut buf, rem.as_millis().min(i32::MAX as u128) as i32) else {
            return None;
        };
        if n == 0 {
            return None;
        }
        let slice = &buf[..n];
        if sample_rx.is_none() && !slice.iter().all(|&b| b == 0) {
            *sample_rx = Some(slice[..n.min(16)].to_vec());
        }
        if let Some(res) = parser(slice) {
            return Some(res);
        }
    }
    None
}

fn is_32_byte_io_collection(dev: &HidDevice) -> bool {
    let mut desc = [0u8; 4096];
    let Ok(len) = dev.get_report_descriptor(&mut desc) else {
        return true;
    };
    let (in_len, out_len) = io_report_lengths_id0(&desc[..len]);
    // Only reject when the descriptor explicitly declares a non-32-byte collection (e.g. 64-byte).
    (in_len == 0 || in_len == SONIX_PAYLOAD_LEN) && (out_len == 0 || out_len == SONIX_PAYLOAD_LEN)
}

/// Polls a SONiX 2.4 GHz wireless keyboard dongle (`FF60:0061` / `FF80:0001`).
pub fn poll_sonix_with_status(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let vid = info.vendor_id();
    let pid = info.product_id();
    if !is_sonix_interface(
        vid,
        pid,
        info.interface_number(),
        info.usage_page(),
        info.usage(),
    ) {
        return VendorPollStatus::NotApplicable;
    }

    // Some SONiX dongles expose both a 64-byte and a 32-byte FF60:0061 collection;
    // only the 32-byte collection handles battery queries.
    if !is_32_byte_io_collection(dev) {
        return VendorPollStatus::NotApplicable;
    }

    let mut sample_rx: Option<Vec<u8>> = None;
    let bat_req = build_battery_request();

    // Form 1 (`0x20 0x01`): retry once if silent while the 2.4G link wakes up.
    let mut form1 = exchange_query(dev, &bat_req, parse_battery_reply, &mut sample_rx);
    if form1.is_none() {
        form1 = exchange_query(dev, &bat_req, parse_battery_reply, &mut sample_rx);
    }

    let mut level = form1.flatten();

    // Form 2 (`GET_DEVICE_INFO 0xAA 0x10 0x18`) fallback for 0C45:* / newer SONiX firmware
    // (e.g. AK820 Max Plus, AULA F87 Pro V2, Type 84 Magnetic Pro) when Form 1 gave 0 or silence.
    if level.is_none() && (vid == 0x0C45 || form1.is_none()) {
        let info_req = build_info_request();
        if let Some(Some(info_level)) =
            exchange_query(dev, &info_req, parse_info_reply, &mut sample_rx)
        {
            level = Some(info_level);
        }
    }

    if let Some(percent) = level {
        let product = crate::clean_product_name(info);
        let raw_name = clean_keyboard_name(product.as_deref());
        let serial = crate::device_serial_or_vid_pid(info);

        return VendorPollStatus::Matched(vec![crate::build_hid_device(
            format!("sonix:{vid:04x}:{pid:04x}:{serial}"),
            raw_name,
            DeviceCategory::Keyboard,
            ConnectionKind::UsbDongle,
            percent,
            ChargingState::Unknown,
            None,
            "hid-sonix",
            now,
        )]);
    }

    let detail = match sample_rx {
        Some(bytes) => format!(
            "SONiX 2.4G keyboard sleeping or no reading (rx=[{}])",
            crate::format_hex(&bytes)
        ),
        None => "SONiX 2.4G keyboard sleeping (no reply)".into(),
    };
    VendorPollStatus::Sleeping(detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_bytes(s: &str) -> Vec<u8> {
        s.split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect()
    }

    #[test]
    fn matches_sonix_dongles_and_protects_qmk_on_05ac() {
        assert!(is_sonix_interface(0x0C45, 0xFEFE, 3, 0xFF60, 0x0061));
        assert!(is_sonix_interface(0x0C45, 0xFEFE, 1, 0xFF60, 0x0061));
        assert!(!is_sonix_interface(0x0C45, 0xFEFE, 3, 0xFF59, 0x0061));
        assert!(is_sonix_interface(0x0C45, 0xFEFC, 3, 0xFF80, 0x0001));
        // 05AC:024F must ONLY match interface 3 (not QMK/VIA on interface 1)
        assert!(is_sonix_interface(0x05AC, 0x024F, 3, 0xFF60, 0x0061));
        assert!(!is_sonix_interface(0x05AC, 0x024F, 1, 0xFF60, 0x0061));
    }

    #[test]
    fn builds_valid_requests() {
        let req = build_battery_request();
        assert_eq!(req.len(), 33);
        assert_eq!(req[0], 0x00);
        assert_eq!(req[1], 0x20);
        assert_eq!(req[2], 0x01);
        assert_eq!(req[32], 0x21);

        let info = build_info_request();
        assert_eq!(info.len(), 33);
        assert_eq!(&info[..4], &[0x00, 0xAA, 0x10, 0x18]);
    }

    #[test]
    fn parses_form1_battery_replies_prefixed_and_stripped() {
        let mut stripped = [0u8; 32];
        stripped[..4].copy_from_slice(&[0x20, 0x01, 0x00, 0x49]);
        assert_eq!(parse_battery_reply(&stripped), Some(Some(73)));

        let mut prefixed = [0u8; 33];
        prefixed[..5].copy_from_slice(&[0x00, 0x20, 0x01, 0x00, 0x64]);
        assert_eq!(parse_battery_reply(&prefixed), Some(Some(100)));

        // Zero level = keyboard sleeping/off
        let mut sleeping = [0u8; 32];
        sleeping[..4].copy_from_slice(&[0x20, 0x01, 0x00, 0x00]);
        assert_eq!(parse_battery_reply(&sleeping), Some(None));

        // Echo of request (0 at level byte) gives None level
        assert_eq!(parse_battery_reply(&build_battery_request()), Some(None));

        // Unrelated packet is ignored
        assert_eq!(parse_battery_reply(&[0x0F, 0x01, 0x01, 0x11]), None);
    }

    #[test]
    fn parses_form2_device_info_hardware_captures() {
        // Real capture: AJAZZ AK820 Max Plus at 99% (0x63), hidapi-stripped (32 bytes)
        let ak820 = hex_bytes(
            "55 10 18 00 00 00 00 00 00 00 00 92 45 0C 44 80 49 01 00 00 66 01 04 10 02 63 00 00 05 00 00 00",
        );
        assert_eq!(ak820.len(), 32);
        assert_eq!(parse_info_reply(&ak820), Some(Some(99)));
        assert_eq!(parse_battery_reply(&ak820), None);

        // Same capture with leading Report ID 0x00 (33 bytes)
        let mut ak820_prefixed = vec![0x00];
        ak820_prefixed.extend_from_slice(&ak820);
        assert_eq!(parse_info_reply(&ak820_prefixed), Some(Some(99)));

        // Real capture: AULA F87 Pro V2 at 48% (0x30)
        let aula = hex_bytes(
            "55 10 18 00 00 00 00 00 00 00 00 12 A6 38 11 27 66 01 00 00 66 01 00 00 02 30 00 00 00 00 00 00",
        );
        assert_eq!(parse_info_reply(&aula), Some(Some(48)));
    }

    #[test]
    fn discriminates_32_byte_vs_64_byte_descriptor() {
        let desc32: &[u8] = &[
            0x06, 0x60, 0xFF, // Usage Page (0xFF60)
            0x09, 0x61, // Usage (0x61)
            0x75, 0x08, // Report Size (8)
            0x95, 0x20, // Report Count (32)
            0x81, 0x02, // Input
            0x95, 0x20, // Report Count (32)
            0x91, 0x02, // Output
        ];
        assert_eq!(io_report_lengths_id0(desc32), (32, 32));

        let desc64: &[u8] = &[
            0x06, 0x60, 0xFF, // Usage Page (0xFF60)
            0x09, 0x61, // Usage (0x61)
            0x75, 0x08, // Report Size (8)
            0x95, 0x40, // Report Count (64)
            0x81, 0x02, // Input
            0x95, 0x40, // Report Count (64)
            0x91, 0x02, // Output
        ];
        assert_eq!(io_report_lengths_id0(desc64), (64, 64));
    }

    #[test]
    fn cleans_keyboard_names() {
        assert_eq!(
            clean_keyboard_name(Some("Type 84 Magnetic Pro BL 2.4G")).as_deref(),
            Some("Type 84 Magnetic Pro BL")
        );
        assert_eq!(clean_keyboard_name(Some("2.4G Dongle")), None);
    }
}
