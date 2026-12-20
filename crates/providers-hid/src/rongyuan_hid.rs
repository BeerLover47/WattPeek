//! Rongyuan (RY) 2.4 GHz wireless receiver battery protocol.
//!
//! Used by AJAZZ (`3151:5007` 8K dock, `3151:402D` AJ179 Pro, etc.), Attack Shark,
//! Akko, MonsGeek, and many OEM 2.4 GHz wireless mice & keyboards.
//!
//! Read-only protocol on interface 2 (`usage_page = 0xFFFF`, `usage = 0x0002`):
//! - `SET_FEATURE`: `[0x00, 0xF7, 0x00, ...]` (report ID `0x00` + opcode `0xF7`)
//! - Wait ~25 ms
//! - `GET_FEATURE` (report ID `0x00`, or `0x05` fallback):
//!   `[report_id, can_read, kb_pct, mouse_pct, kb_offline, mouse_offline, can_send, ...]`
//!   (without leading report ID on Linux hidraw unnumbered reports).

use crate::VendorPollStatus;
use battmon_core::{ChargingState, ConnectionKind, DeviceCategory};
use hidapi::{DeviceInfo, HidDevice};
use std::time::Duration;

const RONGYUAN_CMD_STATUS: u8 = 0xF7;
const FALLBACK_FEATURE_LENS: &[usize] = &[65, 9, 17, 33, 67];

/// Known Rongyuan 2.4 GHz receiver `(vid << 16) | pid` pairs.
const RONGYUAN_RECEIVERS: &[u32] = &[
    0x046A_012F,
    0x0DB0_197E,
    0x0DB0_8E9A,
    0x145F_0376,
    0x145F_038D,
    0x14A5_C045,
    0x25AA_2008,
    0x25AA_4008,
    0x25AA_4018,
    0x3151_4011,
    0x3151_4014,
    0x3151_4017,
    0x3151_4021,
    0x3151_4027,
    0x3151_402D,
    0x3151_4038,
    0x3151_5006,
    0x3151_5007,
    0x3151_5008,
    0x3151_5020,
    0x3151_5026,
    0x3151_502B,
    0x3151_5031,
    0x3151_5037,
    0x3151_5038,
    0x3151_503D,
    0x3151_503F,
    0x3151_5040,
    0x3151_5042,
    0x3151_5045,
    0x3151_504B,
    0x3151_504E,
    0x3151_5050,
    0x3151_5052,
    0x3151_5055,
    0x3151_505A,
    0x342D_E3E0,
    0x342D_E3E1,
    0x342D_E3E2,
    0x342D_E3E6,
    0x342D_E3E7,
    0x342D_E3E8,
    0x342D_E3F5,
    0x342D_E3F6,
    0x342D_E3F7,
    0x342D_E3FB,
    0x342D_E3FC,
    0x342D_E3FD,
    0x347A_A302,
    0x347A_A305,
    0x374A_A205,
    0x374A_A217,
    0x374A_A220,
    0x374A_A223,
    0x374A_A226,
    0x374A_A229,
    0x374A_A234,
    0x374A_A237,
    0x374A_A251,
    0x374A_A263,
    0x374A_A268,
    0x374A_A272,
    0x374A_A311,
    0x374A_A314,
    0x374A_A319,
    0x374A_A322,
    0x374A_A329,
    0x374A_A340,
    0x374A_A355,
    0x379A_1804,
    0x379A_1806,
    0x379A_1807,
    0x38A9_0002,
    0x38EE_0000,
    0x38EE_0002,
    0x38EE_0004,
    0x38EE_0039,
    0x391D_1A04,
    0x391D_1A08,
    0x391D_1A0E,
    0x391D_1A13,
    0x391D_1A25,
    0x391D_1A2B,
    0x391D_1A34,
    0x391D_2017,
    0x391D_2A05,
    0x39AB_7000,
    0x39AB_7003,
    0x39AB_7006,
    0x39AB_7007,
    0x39AB_7008,
    0x39AB_7009,
];

/// Parsed slot readings from a Rongyuan `0xF7` status response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RongyuanStatus {
    pub keyboard_percent: Option<u8>,
    pub mouse_percent: Option<u8>,
    pub keyboard_online: bool,
    pub mouse_online: bool,
}

pub fn is_rongyuan_receiver(vid: u16, pid: u16) -> bool {
    let key = ((vid as u32) << 16) | (pid as u32);
    RONGYUAN_RECEIVERS.contains(&key)
}

/// Returns true if `(vid, pid, interface_number, usage_page, usage)` matches
/// the Rongyuan control collection (`FFFF:0002` on interface 2).
pub fn is_rongyuan_interface(
    vid: u16,
    pid: u16,
    interface_number: i32,
    usage_page: u16,
    usage: u16,
) -> bool {
    if !is_rongyuan_receiver(vid, pid) {
        return false;
    }
    let iface_ok = interface_number == 2 || interface_number < 0;
    (usage_page == 0xFFFF && usage == 0x0002 && iface_ok)
        || (cfg!(target_os = "linux") && interface_number == 2 && usage_page == 0)
}

/// Builds a Rongyuan `0xF7` status poll feature report buffer of `report_len` bytes (including Report ID `0x00`).
pub fn build_status_feature_report(report_len: usize) -> Vec<u8> {
    let len = report_len.max(7);
    let mut cmd = vec![0u8; len];
    cmd[0] = 0x00;
    cmd[1] = RONGYUAN_CMD_STATUS;
    cmd
}

/// Extracts the payload from a Rongyuan `GET_FEATURE` buffer, handling both
/// Windows Report-ID-prefixed frames (`0x00` or `0x05`) and unprefixed Linux hidraw frames.
pub fn slice_status_payload(buf: &[u8], expected_payload_len: usize) -> Option<&[u8]> {
    if buf.len() >= 7
        && (buf.len() > expected_payload_len || matches!(buf[0], 0x00 | 0x05))
        && (buf.len() == expected_payload_len + 1 || buf[0] == 0x05)
    {
        return Some(&buf[1..]);
    }
    if buf.len() >= 6 && buf.len() == expected_payload_len {
        return Some(buf);
    }
    if buf.len() >= 7 && matches!(buf[0], 0x00 | 0x05) {
        return Some(&buf[1..]);
    }
    if buf.len() >= 6 {
        return Some(buf);
    }
    None
}

/// Parses a Rongyuan `0xF7` status response into keyboard and mouse battery percentages.
///
/// Payload layout (after optional report ID):
/// - `p[0]`: `can_read` (`0` or `1`)
/// - `p[1]`: keyboard battery (`0..=100`, `0` when unpaired/unknown)
/// - `p[2]`: mouse battery (`0..=100`, `0` when unpaired/unknown)
/// - `p[3]`: keyboard offline flag (`0` = online, `1` = offline/idle)
/// - `p[4]`: mouse offline flag (`0` = online, `1` = offline/idle)
/// - `p[5]`: `can_send` / ready flag
pub fn parse_rongyuan_status(buf: &[u8], expected_payload_len: usize) -> Option<RongyuanStatus> {
    let p = slice_status_payload(buf, expected_payload_len)?;
    if p.len() < 6 {
        return None;
    }

    // All-zero frame means the 2.4 GHz telemetry link is not ready yet.
    if (p[1] | p[2] | p[3] | p[4] | p[5]) == 0 {
        return None;
    }

    // Reject transient reconnect garbage frames (e.g. `05 AD 04 ...`).
    if p[0] > 1 || p[3] > 1 || p[4] > 1 {
        return None;
    }

    let kb_pct = (1..=100).contains(&p[1]).then_some(p[1]);
    let ms_pct = (1..=100).contains(&p[2]).then_some(p[2]);

    Some(RongyuanStatus {
        keyboard_percent: kb_pct,
        mouse_percent: ms_pct,
        keyboard_online: p[3] == 0,
        mouse_online: p[4] == 0,
    })
}

/// Strips generic transport words (`2.4G`, `8K`, `Receiver`, `Wireless`, etc.) from a receiver name.
fn extract_brand(product: &str) -> String {
    let mut parts = Vec::new();
    for word in product.split_whitespace() {
        let upper = word.to_ascii_uppercase();
        if matches!(
            upper.as_str(),
            "2.4G"
                | "2.4GHZ"
                | "8K"
                | "4K"
                | "2K"
                | "1K"
                | "RECEIVER"
                | "WIRELESS"
                | "DONGLE"
                | "USB"
                | "KEYBOARD"
                | "MOUSE"
        ) {
            continue;
        }
        parts.push(word);
    }
    parts.join(" ")
}

/// Resolves a clean display name for a Rongyuan mouse or keyboard slot.
pub fn resolve_slot_name(
    vid: u16,
    pid: u16,
    product: Option<&str>,
    is_keyboard: bool,
) -> Option<String> {
    let raw = product.map(str::trim).unwrap_or("");
    let brand = extract_brand(raw);
    let brand_upper = brand.to_ascii_uppercase();
    let other_brand = !brand.is_empty() && !brand_upper.contains("ATTACK SHARK");

    if vid == 0x3151 && pid == 0x402D && !is_keyboard && !other_brand {
        return Some("Attack Shark R3".into());
    }
    if vid == 0x3151 && pid == 0x5038 && is_keyboard {
        return Some("MonsGeek Keyboard".into());
    }
    if vid == 0x3151 && pid == 0x5006 && is_keyboard && raw.contains("Akko") {
        return Some("Akko Air 01".into());
    }

    let is_generic = raw.is_empty()
        || raw.to_ascii_lowercase().contains("receiver")
        || raw.to_ascii_lowercase().contains("2.4g")
        || raw.to_ascii_lowercase().contains("dongle");

    if is_generic && !brand.is_empty() {
        return Some(format!(
            "{brand} {}",
            if is_keyboard { "Keyboard" } else { "Mouse" }
        ));
    }
    if !raw.is_empty() && !is_generic {
        return Some(raw.to_string());
    }
    None
}

/// Parses the Report ID 0 Feature report payload byte length from a HID Report Descriptor.
pub fn feature_report_len_id0(desc: &[u8]) -> Option<usize> {
    let mut stack: Vec<(usize, usize, u8)> = Vec::new();
    let mut report_size = 0usize;
    let mut report_count = 0usize;
    let mut report_id = 0u8;
    let mut feature_bits_id0 = 0usize;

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
            0 if tag == 0x0B && report_id == 0 => {
                feature_bits_id0 =
                    feature_bits_id0.saturating_add(report_size.saturating_mul(report_count));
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

    let bytes = feature_bits_id0 / 8;
    (6..=128).contains(&bytes).then_some(bytes)
}

fn candidate_feature_lens(dev: &HidDevice) -> Vec<usize> {
    let mut lens = Vec::with_capacity(FALLBACK_FEATURE_LENS.len() + 1);
    let mut desc = [0u8; 4096];
    if let Ok(len) = dev.get_report_descriptor(&mut desc) {
        if let Some(payload_len) = feature_report_len_id0(&desc[..len]) {
            lens.push(payload_len + 1);
        }
    }
    for &fallback in FALLBACK_FEATURE_LENS {
        if !lens.contains(&fallback) {
            lens.push(fallback);
        }
    }
    lens
}

fn query_rongyuan_status(dev: &HidDevice) -> (Option<RongyuanStatus>, Option<Vec<u8>>) {
    let lens = candidate_feature_lens(dev);
    let mut active_len: Option<usize> = None;
    let mut sample_rx: Option<Vec<u8>> = None;

    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(80));
        }

        let sent_len = if let Some(len) = active_len {
            let cmd = build_status_feature_report(len);
            if dev.send_feature_report(&cmd).is_ok() {
                Some(len)
            } else {
                None
            }
        } else {
            let mut found = None;
            for &len in &lens {
                let cmd = build_status_feature_report(len);
                if dev.send_feature_report(&cmd).is_ok() {
                    found = Some(len);
                    active_len = Some(len);
                    break;
                }
            }
            found
        };

        let Some(report_len) = sent_len else {
            return (None, sample_rx);
        };
        let payload_len = report_len.saturating_sub(1);

        std::thread::sleep(Duration::from_millis(25));

        for &report_id in &[0x00u8, 0x05u8] {
            let mut rx = vec![0u8; report_len.max(65)];
            rx[0] = report_id;
            if let Ok(n) = dev.get_feature_report(&mut rx) {
                let slice = &rx[..n];
                if sample_rx.is_none() && !slice.is_empty() {
                    sample_rx = Some(slice[..n.min(12)].to_vec());
                }
                if let Some(status) = parse_rongyuan_status(slice, payload_len) {
                    return (Some(status), Some(slice[..n.min(12)].to_vec()));
                }
            }
        }
    }

    (None, sample_rx)
}

/// Polls a Rongyuan 2.4 GHz wireless receiver interface (`FFFF:0002`).
pub fn poll_rongyuan_with_status(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let vid = info.vendor_id();
    let pid = info.product_id();
    if !is_rongyuan_interface(
        vid,
        pid,
        info.interface_number(),
        info.usage_page(),
        info.usage(),
    ) {
        return VendorPollStatus::NotApplicable;
    }

    let (status_opt, sample_rx) = query_rongyuan_status(dev);
    let Some(status) = status_opt else {
        let detail = match sample_rx {
            Some(bytes) => format!(
                "Rongyuan receiver link not ready (F7 rx=[{}])",
                crate::format_hex(&bytes)
            ),
            None => "Rongyuan receiver silent (no F7 feature reply)".into(),
        };
        return VendorPollStatus::Sleeping(detail);
    };

    let product = crate::clean_product_name(info);
    let serial = crate::device_serial_or_vid_pid(info);
    let mut found = Vec::new();

    // Emit any slot with a valid 1..=100% reading: active slots have offline==0, and idle-sleeping
    // paired mice/keyboards (e.g. AJAZZ 8K dock after 20s idle) still report their valid percentage
    // while unpaired slots report 0%.
    if let Some(pct) = status.mouse_percent {
        found.push(crate::build_hid_device(
            format!("rongyuan:{vid:04x}:{pid:04x}:{serial}:ms"),
            resolve_slot_name(vid, pid, product.as_deref(), false),
            DeviceCategory::Mouse,
            ConnectionKind::UsbDongle,
            pct,
            ChargingState::Unknown,
            None,
            "hid-rongyuan",
            now,
        ));
    }

    if let Some(pct) = status.keyboard_percent {
        found.push(crate::build_hid_device(
            format!("rongyuan:{vid:04x}:{pid:04x}:{serial}:kb"),
            resolve_slot_name(vid, pid, product.as_deref(), true),
            DeviceCategory::Keyboard,
            ConnectionKind::UsbDongle,
            pct,
            ChargingState::Unknown,
            None,
            "hid-rongyuan",
            now,
        ));
    }

    if !found.is_empty() {
        return VendorPollStatus::Matched(found);
    }

    let detail = match sample_rx {
        Some(bytes) => format!(
            "Rongyuan receiver paired devices sleeping (F7 rx=[{}])",
            crate::format_hex(&bytes)
        ),
        None => "Rongyuan receiver paired devices sleeping".into(),
    };
    VendorPollStatus::Sleeping(detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_only_rongyuan_control_collection() {
        assert!(is_rongyuan_interface(0x3151, 0x5007, 2, 0xFFFF, 0x0002));
        assert!(is_rongyuan_interface(0x3151, 0x5007, -1, 0xFFFF, 0x0002));
        // Usage 0x0001 on FFFF is NOT the control collection
        assert!(!is_rongyuan_interface(0x3151, 0x5007, 2, 0xFFFF, 0x0001));
        // Unknown VID:PID must not match
        assert!(!is_rongyuan_interface(0x1234, 0x5678, 2, 0xFFFF, 0x0002));
    }

    #[test]
    fn builds_valid_f7_status_feature_report() {
        let cmd = build_status_feature_report(65);
        assert_eq!(cmd.len(), 65);
        assert_eq!(cmd[0], 0x00);
        assert_eq!(cmd[1], 0xF7);
        assert!(cmd[2..].iter().all(|&b| b == 0));
    }

    #[test]
    fn parses_windows_report_00_and_05_and_linux_unprefixed_replies() {
        // Windows GET_FEATURE(0x00): mouse online at 82%, keyboard offline
        let mut win00 = [0u8; 65];
        win00[0] = 0x00;
        win00[1] = 0x01; // can_read
        win00[2] = 0x00; // kb %
        win00[3] = 82; // mouse %
        win00[4] = 0x01; // kb offline
        win00[5] = 0x00; // mouse online
        win00[6] = 0x01; // can_send
        assert_eq!(
            parse_rongyuan_status(&win00, 64),
            Some(RongyuanStatus {
                keyboard_percent: None,
                mouse_percent: Some(82),
                keyboard_online: false,
                mouse_online: true,
            })
        );

        // Windows AJAZZ 3151:5007 GET_FEATURE(0x05) capture: `05 00 00 64 01 01 01 02`
        let mut win05 = [0u8; 65];
        win05[..8].copy_from_slice(&[0x05, 0x00, 0x00, 0x64, 0x01, 0x01, 0x01, 0x02]);
        assert_eq!(
            parse_rongyuan_status(&win05, 64),
            Some(RongyuanStatus {
                keyboard_percent: None,
                mouse_percent: Some(100),
                keyboard_online: false,
                mouse_online: false,
            })
        );

        // Linux hidraw unprefixed 64-byte reply: both keyboard (74%) and mouse (55%) online
        let mut linux = [0u8; 64];
        linux[0] = 0x00; // can_read
        linux[1] = 74; // kb %
        linux[2] = 55; // mouse %
        linux[3] = 0x00; // kb online
        linux[4] = 0x00; // mouse online
        linux[5] = 0x01; // can_send
        assert_eq!(
            parse_rongyuan_status(&linux, 64),
            Some(RongyuanStatus {
                keyboard_percent: Some(74),
                mouse_percent: Some(55),
                keyboard_online: true,
                mouse_online: true,
            })
        );
    }

    #[test]
    fn rejects_all_zero_and_transient_garbage_frames() {
        let zero = [0u8; 65];
        assert_eq!(parse_rongyuan_status(&zero, 64), None);

        let mut garbage = [0u8; 65];
        garbage[..8].copy_from_slice(&[0x05, 0xAD, 0x04, 0x55, 0x01, 0x00, 0x01, 0x00]);
        assert_eq!(parse_rongyuan_status(&garbage, 64), None);
    }

    #[test]
    fn resolves_clean_slot_names() {
        assert_eq!(
            resolve_slot_name(0x3151, 0x5007, Some("AJAZZ 2.4G 8K"), false).as_deref(),
            Some("AJAZZ Mouse")
        );
        assert_eq!(
            resolve_slot_name(0x3151, 0x402D, Some("2.4G Wireless Mouse"), false).as_deref(),
            Some("Attack Shark R3")
        );
        assert_eq!(
            resolve_slot_name(0x3151, 0x402D, Some("AJAZZ 2.4G 8K"), false).as_deref(),
            Some("AJAZZ Mouse")
        );
        assert_eq!(
            resolve_slot_name(
                0x3151,
                0x5038,
                Some("MonsGeek 2.4G Wireless Keyboard"),
                true
            )
            .as_deref(),
            Some("MonsGeek Keyboard")
        );
    }
}
