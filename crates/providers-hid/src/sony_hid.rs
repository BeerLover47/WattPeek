use battmon_core::{ChargingState, ConnectionKind, DeviceBattery, DeviceCategory};
use hidapi::{DeviceInfo, HidDevice};

pub const SONY_VENDOR_ID: u16 = 0x054C;
const PID_DS4_V1: u16 = 0x05C4;
const PID_DS4_V2: u16 = 0x09CC;
const PID_DUALSENSE: u16 = 0x0CE6;
const PID_DUALSENSE_EDGE: u16 = 0x0DF2;

pub fn is_sony_controller(vid: u16, pid: u16) -> bool {
    vid == SONY_VENDOR_ID && matches!(pid, PID_DS4_V1 | PID_DS4_V2 | PID_DUALSENSE | PID_DUALSENSE_EDGE)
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

pub fn try_poll_sony_controller(
    dev: &HidDevice,
    info: &DeviceInfo,
    now: u64,
) -> Option<DeviceBattery> {
    let pid = info.product_id();
    if !is_sony_controller(info.vendor_id(), pid) {
        return None;
    }

    let mut buf = [0u8; 80];
    let n = dev.read_timeout(&mut buf, 120).ok()?;
    let slice = &buf[..n];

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

    let raw_name = info
        .product_string()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let serial = info
        .serial_number()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{:04x}:{pid:04x}", info.vendor_id()));

    Some(DeviceBattery {
        id: format!("sony:{serial}"),
        name: DeviceCategory::Gamepad.label_ru().into(),
        raw_name,
        alias: None,
        category: DeviceCategory::Gamepad,
        connection,
        percent: Some(percent),
        sub_batteries: Vec::new(),
        charging,
        voltage_mv: None,
        source: "hid-sony".into(),
        updated_at_epoch: now,
        estimated_hours_left: None,
        hidden: false,
    })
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
