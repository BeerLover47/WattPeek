use crate::VendorPollStatus;
use battmon_core::{ChargingState, ConnectionKind, DeviceBattery, DeviceCategory};
use hidapi::{DeviceInfo, HidDevice};

pub const VID_COMPX_373B: u16 = 0x373B;
pub const VID_COMPX_3554: u16 = 0x3554;
pub const COMPX_REPORT_LEN: usize = 17;
pub const COMPX_KB_REPORT_LEN: usize = 20;
const COMPX_KB_REPORT_ID: u8 = 0x13;
const COMPX_KB_CMD_BATTERY: u8 = 0x4A;

/// Parsed status from a Compx / CX52850 wireless dongle response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompxReading {
    Online {
        percent: u8,
        charging: ChargingState,
        voltage_mv: Option<u16>,
    },
    Sleeping,
}

/// Returns true if `(vid, usage_page)` corresponds to a Compx / CX52850 vendor HID interface.
pub fn is_compx_vendor_interface(vid: u16, usage_page: u16) -> bool {
    if !matches!(vid, VID_COMPX_373B | VID_COMPX_3554) {
        return false;
    }
    usage_page == 0xFF02 || (cfg!(target_os = "linux") && matches!(usage_page, 0xFF00 | 0))
}

/// Computes the Compx 8-bit checksum (`0x55 - sum(bytes)` mod 256).
pub fn compx_checksum(prefix: &[u8]) -> u8 {
    let sum = prefix.iter().fold(0u8, |acc, &b| acc.wrapping_add(b));
    0x55u8.wrapping_sub(sum)
}

/// Builds the 17-byte Compx battery query `[0x08, 0x04, 0..0, checksum]`.
pub fn build_compx_battery_query() -> [u8; COMPX_REPORT_LEN] {
    let mut pkt = [0u8; COMPX_REPORT_LEN];
    pkt[0] = 0x08;
    pkt[1] = 0x04;
    pkt[16] = compx_checksum(&pkt[..16]);
    pkt
}

/// Parses a Compx `[0x08, 0x04, ...]` battery response, treating zeroed/invalid payloads as sleeping.
pub fn parse_compx_battery_response(buf: &[u8]) -> Option<CompxReading> {
    if buf.len() < 10 || buf[0] != 0x08 || buf[1] != 0x04 {
        return None;
    }

    let percent = buf[6];
    if percent > 100 {
        return Some(CompxReading::Sleeping);
    }

    let charging = match buf[7] {
        0 => ChargingState::Discharging,
        1 => ChargingState::Charging,
        2 => ChargingState::Full,
        _ => ChargingState::Unknown,
    };

    let be_mv = u16::from_be_bytes([buf[8], buf[9]]);
    let le_mv = u16::from_le_bytes([buf[8], buf[9]]);
    let valid_mv = |v: u16| (2500..=4500).contains(&v);
    let voltage_mv = match (valid_mv(be_mv), valid_mv(le_mv)) {
        (true, false) => Some(be_mv),
        (false, true) => Some(le_mv),
        (true, true) => {
            // When both byte orders fall in 2500..=4500 mV, pick the one matching Li-ion SoC.
            let approx_mv = 3400i32 + (percent as i32) * 8;
            if (be_mv as i32 - approx_mv).abs() <= (le_mv as i32 - approx_mv).abs() {
                Some(be_mv)
            } else {
                Some(le_mv)
            }
        }
        (false, false) => None,
    };

    // Dongle replies with zeroed battery & voltage fields when mouse is sleeping/disconnected.
    if percent == 0 && voltage_mv.is_none() && buf[7] == 0 {
        return Some(CompxReading::Sleeping);
    }

    Some(CompxReading::Online {
        percent,
        charging,
        voltage_mv,
    })
}

/// Builds the 20-byte Compx 2.4G keyboard battery query `[0x13, 0x4A, 0..0, sum]`.
pub fn build_compx_keyboard_query() -> [u8; COMPX_KB_REPORT_LEN] {
    let mut buf = [0u8; COMPX_KB_REPORT_LEN];
    buf[0] = COMPX_KB_REPORT_ID;
    buf[1] = COMPX_KB_CMD_BATTERY;
    buf[19] = buf[..19].iter().fold(0u8, |acc, &b| acc.wrapping_add(b));
    buf
}

/// Parses a Compx 2.4G keyboard battery response (both 20-byte with Report ID `0x13` and unshifted).
pub fn parse_compx_keyboard_response(buf: &[u8]) -> Option<(u8, ChargingState)> {
    let (percent, state) = if buf.len() >= 7
        && buf[0] == COMPX_KB_REPORT_ID
        && (buf[1] & 0x7F) == COMPX_KB_CMD_BATTERY
    {
        (buf[5], buf[6])
    } else if buf.len() >= 6 && (buf[0] & 0x7F) == COMPX_KB_CMD_BATTERY {
        (buf[4], buf[5])
    } else {
        return None;
    };

    if !(1..=100).contains(&percent) {
        return None;
    }

    let charging = if (state & 0x10) != 0 {
        if percent == 100 {
            ChargingState::Full
        } else {
            ChargingState::Charging
        }
    } else {
        ChargingState::Discharging
    };

    Some((percent, charging))
}

fn is_generic_compx_receiver_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    lower.is_empty()
        || lower == "cx 2.4g wireless receiver"
        || lower == "2.4g wireless receiver"
        || lower == "wireless receiver"
        || (lower.starts_with("cx ") && lower.contains("receiver"))
}

fn compx_keyboard_friendly_name(raw_name: Option<String>) -> Option<String> {
    match raw_name {
        Some(name) if !is_generic_compx_receiver_name(&name) => Some(name),
        _ => Some("Wireless Keyboard".into()),
    }
}

fn query_compx_battery(dev: &HidDevice) -> (Option<CompxReading>, Option<Vec<u8>>) {
    let req = build_compx_battery_query();
    if dev.write(&req).is_err() {
        return (None, None);
    }

    let mut buf = [0u8; 128];
    let mut sample_nonzero: Option<Vec<u8>> = None;
    for _ in 0..6 {
        let Ok(n) = dev.read_timeout(&mut buf, 160) else {
            break;
        };
        if n == 0 {
            break;
        }
        let slice = &buf[..n];
        if sample_nonzero.is_none() && !slice.iter().all(|&b| b == 0) {
            sample_nonzero = Some(slice[..n.min(12)].to_vec());
        }
        if let Some(parsed) = parse_compx_battery_response(slice) {
            return (Some(parsed), sample_nonzero);
        }
    }
    (None, sample_nonzero)
}

fn query_compx_keyboard(dev: &HidDevice) -> (Option<(u8, ChargingState)>, Option<Vec<u8>>) {
    let kb_tx = build_compx_keyboard_query();
    let mut sample_nonzero: Option<Vec<u8>> = None;

    if dev.write(&kb_tx).is_ok() {
        let mut buf = [0u8; 64];
        for _ in 0..3 {
            let Ok(n) = dev.read_timeout(&mut buf, 180) else {
                break;
            };
            if n == 0 {
                break;
            }
            let slice = &buf[..n];
            if slice.iter().all(|&b| b == 0) {
                continue;
            }
            if sample_nonzero.is_none() {
                sample_nonzero = Some(slice[..n.min(12)].to_vec());
            }
            if let Some(parsed) = parse_compx_keyboard_response(slice) {
                return (Some(parsed), sample_nonzero);
            }
        }
    } else if dev.send_feature_report(&kb_tx).is_ok() {
        let mut rx = [0u8; 64];
        rx[0] = COMPX_KB_REPORT_ID;
        if let Ok(n) = dev.get_feature_report(&mut rx) {
            let slice = &rx[..n];
            if !slice.is_empty() && !slice.iter().all(|&b| b == 0) {
                sample_nonzero = Some(slice[..n.min(12)].to_vec());
                if let Some(parsed) = parse_compx_keyboard_response(slice) {
                    return (Some(parsed), sample_nonzero);
                }
            }
        }
    }

    (None, sample_nonzero)
}

/// Polls a Compx / CX52850 dongle interface and returns `Matched` / `Sleeping` / `NotApplicable`.
pub fn poll_compx_with_status(
    dev: &HidDevice,
    info: &DeviceInfo,
    now: u64,
) -> VendorPollStatus {
    let vid = info.vendor_id();
    let pid = info.product_id();
    if !is_compx_vendor_interface(vid, info.usage_page()) {
        return VendorPollStatus::NotApplicable;
    }

    let (mouse_res, mouse_rx) = query_compx_battery(dev);
    if let Some(CompxReading::Online {
        percent,
        charging,
        voltage_mv,
    }) = mouse_res
    {
        let raw_name = crate::clean_product_name(info);
        let category = raw_name
            .as_deref()
            .map(DeviceBattery::infer_category_from_name)
            .filter(|&c| c != DeviceCategory::Other)
            .unwrap_or(DeviceCategory::Mouse);
        let serial = crate::device_serial_or_vid_pid(info);

        return VendorPollStatus::Matched(vec![crate::build_hid_device(
            format!("compx:{vid:04x}:{pid:04x}:{serial}"),
            raw_name,
            category,
            ConnectionKind::UsbDongle,
            percent,
            charging,
            voltage_mv,
            "hid-compx",
            now,
        )]);
    }

    let (kb_res, kb_rx) = query_compx_keyboard(dev);
    if let Some((percent, charging)) = kb_res {
        let raw_name = compx_keyboard_friendly_name(crate::clean_product_name(info));
        let serial = crate::device_serial_or_vid_pid(info);

        return VendorPollStatus::Matched(vec![crate::build_hid_device(
            format!("compx:{vid:04x}:{pid:04x}:{serial}"),
            raw_name,
            DeviceCategory::Keyboard,
            ConnectionKind::UsbDongle,
            percent,
            charging,
            None,
            "hid-compx",
            now,
        )]);
    }

    let mut diag_parts = Vec::new();
    if let Some(bytes) = mouse_rx {
        diag_parts.push(format!("mouse_rx=[{}]", crate::format_hex(&bytes)));
    }
    if let Some(bytes) = kb_rx {
        diag_parts.push(format!("kb_rx=[{}]", crate::format_hex(&bytes)));
    }

    let detail = if diag_parts.is_empty() {
        "Compx/CX52850 peripheral asleep or offline".into()
    } else {
        format!(
            "Compx/CX52850 peripheral asleep or offline ({})",
            diag_parts.join("; ")
        )
    };
    VendorPollStatus::Sleeping(detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_17_byte_query_with_checksum_0x49() {
        let pkt = build_compx_battery_query();
        assert_eq!(pkt.len(), 17);
        assert_eq!(pkt[0], 0x08);
        assert_eq!(pkt[1], 0x04);
        assert!(pkt[2..16].iter().all(|&b| b == 0));
        assert_eq!(pkt[16], 0x49);
    }

    #[test]
    fn parses_online_be_and_le_voltage_packets() {
        // BE voltage: 4120 mV = 0x1018, 92%, discharging
        let mut resp_be = [0u8; 17];
        resp_be[0] = 0x08;
        resp_be[1] = 0x04;
        resp_be[6] = 92;
        resp_be[7] = 0;
        let [hi, lo] = 4120u16.to_be_bytes();
        resp_be[8] = hi;
        resp_be[9] = lo;
        assert_eq!(
            parse_compx_battery_response(&resp_be),
            Some(CompxReading::Online {
                percent: 92,
                charging: ChargingState::Discharging,
                voltage_mv: Some(4120),
            })
        );

        // LE voltage: 3850 mV = 0x0F0A -> [0x0A, 0x0F], 60%, charging
        let mut resp_le = [0u8; 17];
        resp_le[0] = 0x08;
        resp_le[1] = 0x04;
        resp_le[6] = 60;
        resp_le[7] = 1;
        let [l0, l1] = 3850u16.to_le_bytes();
        resp_le[8] = l0;
        resp_le[9] = l1;
        assert_eq!(
            parse_compx_battery_response(&resp_le),
            Some(CompxReading::Online {
                percent: 60,
                charging: ChargingState::Charging,
                voltage_mv: Some(3850),
            })
        );
    }

    #[test]
    fn treats_zeroed_or_invalid_responses_as_sleeping() {
        let mut zeroed = [0u8; 17];
        zeroed[0] = 0x08;
        zeroed[1] = 0x04;
        assert_eq!(
            parse_compx_battery_response(&zeroed),
            Some(CompxReading::Sleeping)
        );

        let mut invalid_pct = [0u8; 17];
        invalid_pct[0] = 0x08;
        invalid_pct[1] = 0x04;
        invalid_pct[6] = 255;
        assert_eq!(
            parse_compx_battery_response(&invalid_pct),
            Some(CompxReading::Sleeping)
        );
    }

    #[test]
    fn builds_valid_20_byte_keyboard_query_with_checksum_0x5d() {
        let pkt = build_compx_keyboard_query();
        assert_eq!(pkt.len(), 20);
        assert_eq!(pkt[0], 0x13);
        assert_eq!(pkt[1], 0x4A);
        assert!(pkt[2..19].iter().all(|&b| b == 0));
        assert_eq!(pkt[19], 0x5D);
    }

    #[test]
    fn parses_compx_keyboard_responses_discharging_charging_full_and_invalid() {
        // Standard 20-byte report with Report ID 0x13: discharging at 78%
        let mut resp = [0u8; 20];
        resp[0] = 0x13;
        resp[1] = 0x4A;
        resp[5] = 78;
        resp[6] = 0x00;
        assert_eq!(
            parse_compx_keyboard_response(&resp),
            Some((78, ChargingState::Discharging))
        );

        // High bit set on command byte (0xCA = 0x80 | 0x4A) + charging bit 0x10 at 65%
        resp[1] = 0xCA;
        resp[5] = 65;
        resp[6] = 0x10;
        assert_eq!(
            parse_compx_keyboard_response(&resp),
            Some((65, ChargingState::Charging))
        );

        // Charging bit 0x10 at 100% => Full
        resp[5] = 100;
        resp[6] = 0x11;
        assert_eq!(
            parse_compx_keyboard_response(&resp),
            Some((100, ChargingState::Full))
        );

        // Unshifted buffer (Report ID 0x13 stripped by OS): cmd at [0], percent at [4], state at [5]
        let mut unshifted = [0u8; 19];
        unshifted[0] = 0x4A;
        unshifted[4] = 42;
        unshifted[5] = 0x10;
        assert_eq!(
            parse_compx_keyboard_response(&unshifted),
            Some((42, ChargingState::Charging))
        );

        // Invalid / zero percent or wrong command => None
        resp[5] = 0;
        assert_eq!(parse_compx_keyboard_response(&resp), None);
        resp[5] = 101;
        assert_eq!(parse_compx_keyboard_response(&resp), None);
        resp[1] = 0x05;
        resp[5] = 50;
        assert_eq!(parse_compx_keyboard_response(&resp), None);
    }

    #[test]
    fn maps_generic_compx_receiver_name_to_wireless_keyboard() {
        assert_eq!(
            compx_keyboard_friendly_name(Some("CX 2.4G Wireless Receiver".into())),
            Some("Wireless Keyboard".into())
        );
        assert_eq!(
            compx_keyboard_friendly_name(None),
            Some("Wireless Keyboard".into())
        );
        assert_eq!(
            compx_keyboard_friendly_name(Some("AULA F75".into())),
            Some("AULA F75".into())
        );
    }
}
