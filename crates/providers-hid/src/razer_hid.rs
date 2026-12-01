use crate::VendorPollStatus;
use battmon_core::{ChargingState, ConnectionKind, DeviceBattery, DeviceCategory};
use hidapi::{DeviceInfo, HidDevice};
use std::time::Duration;

pub const RAZER_VENDOR_ID: u16 = 0x1532;
pub const RAZER_REPORT_LEN: usize = 90;
pub const RAZER_TRANSACTION_IDS: [u8; 3] = [0x1F, 0x3F, 0xFF];

const RAZER_STATUS_BUSY: u8 = 0x01;
const RAZER_STATUS_SUCCESS: u8 = 0x02;
const RAZER_CMD_CLASS_POWER: u8 = 0x07;
const RAZER_CMD_GET_BATTERY: u8 = 0x80;
const RAZER_CMD_GET_CHARGING: u8 = 0x84;

/// Computes the OpenRazer 8-bit XOR checksum over `bytes[2..88]`.
pub fn razer_crc(report: &[u8; RAZER_REPORT_LEN]) -> u8 {
    report[2..88].iter().fold(0u8, |acc, &b| acc ^ b)
}

/// Builds a 90-byte Razer HID protocol packet with valid CRC at byte 88.
pub fn build_razer_report(
    transaction_id: u8,
    command_class: u8,
    command_id: u8,
    data_size: u8,
) -> [u8; RAZER_REPORT_LEN] {
    let mut pkt = [0u8; RAZER_REPORT_LEN];
    pkt[1] = transaction_id;
    pkt[5] = data_size;
    pkt[6] = command_class;
    pkt[7] = command_id;
    pkt[88] = razer_crc(&pkt);
    pkt
}

/// Extracts a 90-byte Razer report from a `get_feature_report` buffer (handling optional leading `0x00` Report ID).
pub fn slice_razer_feature_response(buf: &[u8]) -> Option<&[u8]> {
    if buf.len() > RAZER_REPORT_LEN && buf[0] == 0x00 {
        Some(&buf[1..1 + RAZER_REPORT_LEN])
    } else if buf.len() >= RAZER_REPORT_LEN {
        Some(&buf[..RAZER_REPORT_LEN])
    } else {
        None
    }
}

/// Parses a Razer `0x07 0x80` battery response, verifying `status == 0x02` and scaling `0..=255` -> `0..=100%`.
pub fn parse_razer_battery_report(
    report: &[u8],
    expected_tx_id: u8,
) -> Option<u8> {
    if report.len() < RAZER_REPORT_LEN
        || report[0] != RAZER_STATUS_SUCCESS
        || report[1] != expected_tx_id
        || report[6] != RAZER_CMD_CLASS_POWER
        || report[7] != RAZER_CMD_GET_BATTERY
    {
        return None;
    }
    let raw = report[9];
    Some(((raw as f32 / 255.0) * 100.0).round().clamp(0.0, 100.0) as u8)
}

/// Parses a Razer `0x07 0x84` charging status response, verifying `status == 0x02`.
pub fn parse_razer_charging_report(
    report: &[u8],
    expected_tx_id: u8,
) -> Option<ChargingState> {
    if report.len() < RAZER_REPORT_LEN
        || report[0] != RAZER_STATUS_SUCCESS
        || report[1] != expected_tx_id
        || report[6] != RAZER_CMD_CLASS_POWER
        || report[7] != RAZER_CMD_GET_CHARGING
    {
        return None;
    }
    Some(if report[9] != 0 {
        ChargingState::Charging
    } else {
        ChargingState::Discharging
    })
}

/// Checks whether a HID Report Descriptor declares a 90-byte Feature report on Report ID `0`.
pub fn has_90_byte_feature_report(desc: &[u8]) -> bool {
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
            .fold(0u32, |acc, (idx, &b)| acc | ((b as u32) << (8 * idx))) as usize;

        match item_type {
            0 if tag == 0x0B && report_id == 0 => {
                feature_bits_id0 += report_size * report_count;
            }
            1 => match tag {
                0x07 => report_size = val,
                0x08 => report_id = val as u8,
                0x09 => report_count = val,
                0x0A => stack.push((report_size, report_count, report_id)),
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

    feature_bits_id0 >= RAZER_REPORT_LEN * 8
}

fn exchange_razer_command(
    dev: &HidDevice,
    tx_id: u8,
    cmd_class: u8,
    cmd_id: u8,
) -> Option<[u8; RAZER_REPORT_LEN]> {
    let report = build_razer_report(tx_id, cmd_class, cmd_id, 0x02);
    let mut tx = [0u8; RAZER_REPORT_LEN + 1];
    tx[0] = 0x00;
    tx[1..].copy_from_slice(&report);

    if dev.send_feature_report(&tx).is_err() {
        return None;
    }

    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(15));
        let mut rx = [0u8; RAZER_REPORT_LEN + 1];
        rx[0] = 0x00;
        let Ok(len) = dev.get_feature_report(&mut rx) else {
            return None;
        };
        let slice = slice_razer_feature_response(&rx[..len])?;
        if slice[0] == RAZER_STATUS_BUSY {
            continue;
        }
        let mut out = [0u8; RAZER_REPORT_LEN];
        out.copy_from_slice(slice);
        return Some(out);
    }

    None
}

fn is_razer_control_interface(dev: &HidDevice, info: &DeviceInfo) -> bool {
    let mut desc = [0u8; 4096];
    if let Ok(len) = dev.get_report_descriptor(&mut desc) {
        return has_90_byte_feature_report(&desc[..len]);
    }
    info.usage_page() >= 0xFF00
}

/// Polls a Razer (`VID 0x1532`) HID interface supporting the 90-byte Feature Report `0x00` protocol.
pub fn poll_razer_with_status(
    dev: &HidDevice,
    info: &DeviceInfo,
    now: u64,
) -> VendorPollStatus {
    if info.vendor_id() != RAZER_VENDOR_ID || !is_razer_control_interface(dev, info) {
        return VendorPollStatus::NotApplicable;
    }

    for tx_id in RAZER_TRANSACTION_IDS {
        let Some(bat_resp) =
            exchange_razer_command(dev, tx_id, RAZER_CMD_CLASS_POWER, RAZER_CMD_GET_BATTERY)
        else {
            continue;
        };
        let Some(percent) = parse_razer_battery_report(&bat_resp, tx_id) else {
            continue;
        };
        let charging =
            exchange_razer_command(dev, tx_id, RAZER_CMD_CLASS_POWER, RAZER_CMD_GET_CHARGING)
                .and_then(|resp| parse_razer_charging_report(&resp, tx_id))
                .unwrap_or(ChargingState::Unknown);

        // Razer dongles often reply with 0% and not charging when peripheral is asleep.
        if bat_resp[9] == 0 && charging != ChargingState::Charging {
            return VendorPollStatus::Sleeping(
                "Razer peripheral asleep or powered off".into(),
            );
        }

        let raw_name = crate::clean_product_name(info);
        let category = raw_name
            .as_deref()
            .map(DeviceBattery::infer_category_from_name)
            .filter(|&c| c != DeviceCategory::Other)
            .unwrap_or(DeviceCategory::Mouse);
        let serial = crate::device_serial_or_vid_pid(info);
        let connection = if raw_name
            .as_deref()
            .map(|n| {
                let l = n.to_ascii_lowercase();
                l.contains("dongle")
                    || l.contains("receiver")
                    || l.contains("hyperspeed")
                    || l.contains("wireless")
            })
            .unwrap_or(true)
        {
            ConnectionKind::UsbDongle
        } else {
            ConnectionKind::WiredUsb
        };

        return VendorPollStatus::Matched(vec![crate::build_hid_device(
            format!("razer:{:04x}:{serial}", info.product_id()),
            raw_name,
            category,
            connection,
            percent,
            charging,
            None,
            "hid-razer",
            now,
        )]);
    }

    VendorPollStatus::Sleeping("Razer peripheral did not respond (asleep or unsupported)".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_razer_90_byte_packets_with_valid_crc() {
        let bat_pkt = build_razer_report(0x1F, 0x07, 0x80, 0x02);
        assert_eq!(bat_pkt[1], 0x1F);
        assert_eq!(bat_pkt[5], 0x02);
        assert_eq!(bat_pkt[6], 0x07);
        assert_eq!(bat_pkt[7], 0x80);
        // XOR of 0x02 ^ 0x07 ^ 0x80 = 0x85
        assert_eq!(bat_pkt[88], 0x85);

        let chg_pkt = build_razer_report(0x3F, 0x07, 0x84, 0x02);
        assert_eq!(chg_pkt[88], 0x02 ^ 0x07 ^ 0x84);
    }

    #[test]
    fn parses_razer_battery_and_charging_responses_verifying_status_0x02() {
        let mut resp = [0u8; RAZER_REPORT_LEN];
        resp[0] = 0x02;
        resp[1] = 0x1F;
        resp[6] = 0x07;
        resp[7] = 0x80;
        resp[9] = 128; // ~50%
        assert_eq!(parse_razer_battery_report(&resp, 0x1F), Some(50));
        assert_eq!(parse_razer_battery_report(&resp, 0x3F), None);

        resp[0] = 0x04; // no response / sleeping
        assert_eq!(parse_razer_battery_report(&resp, 0x1F), None);

        let mut chg = [0u8; RAZER_REPORT_LEN];
        chg[0] = 0x02;
        chg[1] = 0xFF;
        chg[6] = 0x07;
        chg[7] = 0x84;
        chg[9] = 1;
        assert_eq!(
            parse_razer_charging_report(&chg, 0xFF),
            Some(ChargingState::Charging)
        );
        chg[9] = 0;
        assert_eq!(
            parse_razer_charging_report(&chg, 0xFF),
            Some(ChargingState::Discharging)
        );
    }

    #[test]
    fn detects_90_byte_feature_report_in_descriptor() {
        let desc: &[u8] = &[
            0x06, 0x00, 0xFF, // Usage Page (0xFF00)
            0x09, 0x01,       // Usage (1)
            0x75, 0x08,       // Report Size (8)
            0x95, 0x5A,       // Report Count (90)
            0xB1, 0x02,       // Feature (Data, Var, Abs)
        ];
        assert!(has_90_byte_feature_report(desc));

        let non_razer: &[u8] = &[
            0x05, 0x01, // Generic Desktop
            0x75, 0x08,
            0x95, 0x08,
            0x81, 0x02, // Input
        ];
        assert!(!has_90_byte_feature_report(non_razer));
    }
}
