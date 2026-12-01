use crate::VendorPollStatus;
use battmon_core::{ChargingState, ConnectionKind, DeviceBattery, DeviceCategory};
use hidapi::{DeviceInfo, HidDevice};

pub const VID_COMPX_373B: u16 = 0x373B;
pub const VID_COMPX_3554: u16 = 0x3554;
pub const COMPX_REPORT_LEN: usize = 17;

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

fn query_compx_battery(dev: &HidDevice) -> Option<CompxReading> {
    let req = build_compx_battery_query();
    crate::write_and_read_matching(dev, &req, COMPX_REPORT_LEN, 160, 6, parse_compx_battery_response)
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

    match query_compx_battery(dev) {
        Some(CompxReading::Online {
            percent,
            charging,
            voltage_mv,
        }) => {
            let raw_name = crate::clean_product_name(info);
            let category = raw_name
                .as_deref()
                .map(DeviceBattery::infer_category_from_name)
                .filter(|&c| c != DeviceCategory::Other)
                .unwrap_or(DeviceCategory::Mouse);
            let serial = crate::device_serial_or_vid_pid(info);

            VendorPollStatus::Matched(vec![crate::build_hid_device(
                format!("compx:{vid:04x}:{pid:04x}:{serial}"),
                raw_name,
                category,
                ConnectionKind::UsbDongle,
                percent,
                charging,
                voltage_mv,
                "hid-compx",
                now,
            )])
        }
        Some(CompxReading::Sleeping) | None => {
            VendorPollStatus::Sleeping("Compx/CX52850 peripheral asleep or offline".into())
        }
    }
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
}
