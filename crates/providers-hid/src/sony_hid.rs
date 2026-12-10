use crate::VendorPollStatus;
use battmon_core::{ChargingState, ConnectionKind, DeviceBattery, DeviceCategory};
use hidapi::{DeviceInfo, HidDevice};

pub const SONY_VENDOR_ID: u16 = 0x054C;
const PID_DS4_V1: u16 = 0x05C4;
const PID_DS4_V2: u16 = 0x09CC;
const PID_DUALSENSE: u16 = 0x0CE6;
const PID_DUALSENSE_EDGE: u16 = 0x0DF2;

pub fn is_sony_controller(vid: u16, pid: u16) -> bool {
    vid == SONY_VENDOR_ID
        && matches!(
            pid,
            PID_DS4_V1 | PID_DS4_V2 | PID_DUALSENSE | PID_DUALSENSE_EDGE
        )
}

/// Returns true if the HID collection is a gamepad/joystick (`usage_page == 0x01 && usage in {0x04, 0x05}`)
/// or has unknown usage metadata (`usage_page == 0`).
pub fn is_sony_gamepad_collection(info: &DeviceInfo) -> bool {
    let up = info.usage_page();
    up == 0 || (up == 0x01 && matches!(info.usage(), 0x04 | 0x05))
}

/// Parses DualSense USB (report ID 0x01, len 64) or Bluetooth (report ID 0x31, len 78) battery byte.
pub fn parse_dualsense_input(buf: &[u8]) -> Option<(u8, ChargingState)> {
    if buf.is_empty() {
        return None;
    }
    let status_byte = match buf[0] {
        0x01 if buf.len() >= 55 => buf[53],
        0x31 if buf.len() >= 56 => buf[54],
        _ => return None,
    };
    let level_nibble = status_byte & 0x0F;
    let charge_nibble = (status_byte >> 4) & 0x0F;
    let percent = ((level_nibble.min(8) as f32 / 8.0) * 100.0).round() as u8;
    let charging = match charge_nibble {
        0 => ChargingState::Discharging,
        1 => ChargingState::Charging,
        2 => ChargingState::Full,
        _ => ChargingState::Unknown,
    };
    Some((percent, charging))
}

/// Parses DualShock 4 USB (report ID 0x01) or Bluetooth (report ID 0x11) battery byte.
pub fn parse_ds4_input(buf: &[u8]) -> Option<(u8, ChargingState)> {
    if buf.is_empty() {
        return None;
    }
    let status_byte = match buf[0] {
        0x01 if buf.len() >= 32 => buf[30],
        0x11 if buf.len() >= 34 => buf[32],
        _ => return None,
    };
    let cable = (status_byte & 0x10) != 0;
    let level = status_byte & 0x0F;
    let max_level = if cable { 11 } else { 9 };
    let percent = ((level.min(max_level) as f32 / max_level as f32) * 100.0)
        .round()
        .clamp(0.0, 100.0) as u8;
    let charging = if cable {
        if percent >= 100 {
            ChargingState::Full
        } else {
            ChargingState::Charging
        }
    } else {
        ChargingState::Discharging
    };
    Some((percent, charging))
}

fn parse_sony_report(pid: u16, slice: &[u8]) -> Option<(u8, ChargingState, ConnectionKind)> {
    let (percent, charging) = if matches!(pid, PID_DUALSENSE | PID_DUALSENSE_EDGE) {
        parse_dualsense_input(slice)?
    } else {
        parse_ds4_input(slice)?
    };
    let connection = if slice.first() == Some(&0x01) {
        ConnectionKind::WiredUsb
    } else {
        ConnectionKind::Bluetooth
    };
    Some((percent, charging, connection))
}

fn read_sony_report(dev: &HidDevice, pid: u16) -> Option<(u8, ChargingState, ConnectionKind)> {
    for _ in 0..4 {
        let mut buf = [0u8; 80];
        let Ok(n) = dev.read_timeout(&mut buf, 120) else {
            break;
        };
        if n == 0 {
            break;
        }
        if let Some(parsed) = parse_sony_report(pid, &buf[..n]) {
            return Some(parsed);
        }
    }

    // Fallback to GET_INPUT_REPORT if the controller is idle and read_timeout timed out.
    let candidate_ids: &[u8] = if matches!(pid, PID_DUALSENSE | PID_DUALSENSE_EDGE) {
        &[0x01, 0x31]
    } else {
        &[0x01, 0x11]
    };

    for &report_id in candidate_ids {
        let mut buf = [0u8; 80];
        buf[0] = report_id;
        if let Some(n) = crate::try_get_input_report(dev, &mut buf) {
            if n > 0 {
                if let Some(parsed) = parse_sony_report(pid, &buf[..n]) {
                    return Some(parsed);
                }
            }
        }
    }

    None
}

/// Polls a Sony PlayStation controller with diagnostic status distinguishing skipped vs sleeping collections.
pub fn poll_sony_controller_with_status(
    dev: &HidDevice,
    info: &DeviceInfo,
    now: u64,
) -> VendorPollStatus {
    let pid = info.product_id();
    if !is_sony_controller(info.vendor_id(), pid) || !is_sony_gamepad_collection(info) {
        return VendorPollStatus::NotApplicable;
    }

    let Some((percent, charging, connection)) = read_sony_report(dev, pid) else {
        return VendorPollStatus::Sleeping("No input report received (idle or sleeping)".into());
    };

    let serial = crate::device_serial_or_vid_pid(info);
    VendorPollStatus::Matched(vec![crate::build_hid_device(
        format!("sony:{serial}"),
        crate::clean_product_name(info),
        DeviceCategory::Gamepad,
        connection,
        percent,
        charging,
        None,
        "hid-sony",
        now,
    )])
}

/// Polls a Sony PlayStation controller if the collection exposes gamepad input reports.
pub fn try_poll_sony_controller(
    dev: &HidDevice,
    info: &DeviceInfo,
    now: u64,
) -> Option<DeviceBattery> {
    match poll_sony_controller_with_status(dev, info, now) {
        VendorPollStatus::Matched(mut devs) => devs.pop(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dualsense_usb_and_bt_battery() {
        let mut usb = [0u8; 64];
        usb[0] = 0x01;
        usb[53] = 0x14; // charging (1), level 4/8 => 50%
        assert_eq!(
            parse_dualsense_input(&usb),
            Some((50, ChargingState::Charging))
        );

        let mut bt = [0u8; 78];
        bt[0] = 0x31;
        bt[54] = 0x08; // discharging (0), level 8/8 => 100%
        assert_eq!(
            parse_dualsense_input(&bt),
            Some((100, ChargingState::Discharging))
        );
    }

    #[test]
    fn parses_ds4_battery() {
        let mut usb = [0u8; 64];
        usb[0] = 0x01;
        usb[30] = 0x05; // no cable, level 5/9 => ~56%
        assert_eq!(
            parse_ds4_input(&usb),
            Some((56, ChargingState::Discharging))
        );
    }
}
