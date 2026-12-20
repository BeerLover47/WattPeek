use battmon_core::{ChargingState, ConnectionKind, DeviceBattery, DeviceCategory};
use hidapi::{DeviceInfo, HidDevice};
use std::collections::HashMap;

const USAGE_PAGE_GENERIC_DEVICE: u16 = 0x0006;
const USAGE_PAGE_POWER_DEVICE: u16 = 0x0084;
const USAGE_PAGE_BATTERY_SYSTEM: u16 = 0x0085;

const USAGE_GENERIC_BATTERY_STRENGTH: u16 = 0x0020;
const USAGE_BATTERY_CHARGING: u16 = 0x0044;
const USAGE_BATTERY_ABS_SOC: u16 = 0x0065;
const USAGE_BATTERY_REL_SOC: u16 = 0x0066;
const USAGE_BATTERY_REMAINING_CAP: u16 = 0x0068;

const HID_MAIN_TAG_INPUT: u8 = 0x08;
const HID_MAIN_TAG_FEATURE: u8 = 0x0B;

const MAX_STACK_DEPTH: usize = 32;
const MAX_REPORT_COUNT: usize = 1024;
const MAX_REPORT_SIZE_BITS: usize = 256;
const MAX_REPORT_BITS: usize = 65_536;

/// Location of a battery percentage or charging bit inside a HID report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidBatteryField {
    pub report_id: u8,
    pub bit_offset: usize,
    pub bit_size: usize,
    pub logical_min: i32,
    pub logical_max: i32,
}

/// Extracted HID report field layout for battery level and optional charging state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidBatteryLayout {
    pub level: HidBatteryField,
    pub charging: Option<HidBatteryField>,
}

#[derive(Debug, Clone, Default)]
struct GlobalState {
    usage_page: u16,
    logical_min: i32,
    logical_max: i32,
    report_size: usize,
    report_count: usize,
    report_id: u8,
}

fn read_unsigned(data: &[u8]) -> u32 {
    let mut val = 0u32;
    for (i, &b) in data.iter().take(4).enumerate() {
        val |= (b as u32) << (8 * i);
    }
    val
}

fn read_signed(data: &[u8]) -> i32 {
    match data.len() {
        0 => 0,
        1 => (data[0] as i8) as i32,
        2 => i16::from_le_bytes([data[0], data[1]]) as i32,
        4 => i32::from_le_bytes([data[0], data[1], data[2], data[3]]),
        _ => read_unsigned(data) as i32,
    }
}

fn is_battery_level_usage(usage_page: u16, usage: u16) -> bool {
    ((usage_page == USAGE_PAGE_BATTERY_SYSTEM || usage_page == USAGE_PAGE_POWER_DEVICE)
        && matches!(
            usage,
            USAGE_BATTERY_REL_SOC | USAGE_BATTERY_ABS_SOC | USAGE_BATTERY_REMAINING_CAP
        ))
        || (usage_page == USAGE_PAGE_GENERIC_DEVICE && usage == USAGE_GENERIC_BATTERY_STRENGTH)
}

fn is_charging_usage(usage_page: u16, usage: u16) -> bool {
    (usage_page == USAGE_PAGE_BATTERY_SYSTEM || usage_page == USAGE_PAGE_POWER_DEVICE)
        && usage == USAGE_BATTERY_CHARGING
}

/// Shared HID Report Descriptor parser parameterized by Main item tag (`0x0B` Feature or `0x08` Input).
fn find_battery_layout(desc: &[u8], target_tag: u8) -> Option<HidBatteryLayout> {
    let mut stack: Vec<GlobalState> = Vec::new();
    let mut global = GlobalState::default();
    let mut local_usages: Vec<(u16, u16)> = Vec::new();
    let mut usage_min: Option<(u16, u16)> = None;
    let mut usage_max: Option<(u16, u16)> = None;
    let mut offsets: HashMap<u8, usize> = HashMap::new();

    let mut level_field: Option<HidBatteryField> = None;
    let mut charging_field: Option<HidBatteryField> = None;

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

        let size_code = prefix & 0x03;
        let len = match size_code {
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

        match item_type {
            // Main item
            0 => {
                let flags = read_unsigned(payload);
                let is_const = (flags & 0x01) != 0;

                if tag == target_tag {
                    if global.report_size > MAX_REPORT_SIZE_BITS
                        || global.report_count > MAX_REPORT_COUNT
                    {
                        return None;
                    }
                    let total_bits = global.report_size.checked_mul(global.report_count)?;
                    let offset = offsets.entry(global.report_id).or_insert(0);
                    let next_offset = offset.checked_add(total_bits)?;
                    if next_offset > MAX_REPORT_BITS {
                        return None;
                    }
                    if !is_const && global.report_size > 0 && global.report_count > 0 {
                        let expanded_usages: Vec<(u16, u16)> =
                            if let (Some(u_min), Some(u_max)) = (usage_min, usage_max) {
                                (u_min.1..=u_max.1)
                                    .take(global.report_count)
                                    .map(|u| (u_min.0, u))
                                    .collect()
                            } else {
                                local_usages.clone()
                            };

                        for idx in 0..global.report_count {
                            let bit_off =
                                offset.checked_add(idx.checked_mul(global.report_size)?)?;
                            let usage = expanded_usages
                                .get(idx)
                                .copied()
                                .or_else(|| expanded_usages.last().copied());

                            if let Some((up, u)) = usage {
                                let field = HidBatteryField {
                                    report_id: global.report_id,
                                    bit_offset: bit_off,
                                    bit_size: global.report_size,
                                    logical_min: global.logical_min,
                                    logical_max: global.logical_max,
                                };
                                if is_battery_level_usage(up, u) && level_field.is_none() {
                                    level_field = Some(field);
                                } else if is_charging_usage(up, u) && charging_field.is_none() {
                                    charging_field = Some(field);
                                }
                            }
                        }
                    }
                    *offset = next_offset;
                }

                local_usages.clear();
                usage_min = None;
                usage_max = None;
            }
            // Global item
            1 => match tag {
                0x00 => global.usage_page = read_unsigned(payload) as u16,
                0x01 => global.logical_min = read_signed(payload),
                0x02 => global.logical_max = read_signed(payload),
                0x07 => global.report_size = read_unsigned(payload) as usize,
                0x08 => global.report_id = read_unsigned(payload) as u8,
                0x09 => global.report_count = read_unsigned(payload) as usize,
                0x0A => {
                    if stack.len() >= MAX_STACK_DEPTH {
                        return None;
                    }
                    stack.push(global.clone());
                }
                0x0B => {
                    if let Some(prev) = stack.pop() {
                        global = prev;
                    }
                }
                _ => {}
            },
            // Local item
            2 => {
                let raw = read_unsigned(payload);
                let (up, u) = if len == 4 {
                    (((raw >> 16) & 0xFFFF) as u16, (raw & 0xFFFF) as u16)
                } else {
                    (global.usage_page, raw as u16)
                };
                match tag {
                    0x00 => local_usages.push((up, u)),
                    0x01 => usage_min = Some((up, u)),
                    0x02 => usage_max = Some((up, u)),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    level_field.map(|level| HidBatteryLayout {
        level,
        charging: charging_field,
    })
}

/// Parses a standard USB HID Report Descriptor and finds a Feature report exposing battery charge.
pub fn find_battery_feature_layout(desc: &[u8]) -> Option<HidBatteryLayout> {
    find_battery_layout(desc, HID_MAIN_TAG_FEATURE)
}

/// Parses a standard USB HID Report Descriptor and finds an Input report exposing battery charge.
pub fn find_battery_input_layout(desc: &[u8]) -> Option<HidBatteryLayout> {
    find_battery_layout(desc, HID_MAIN_TAG_INPUT)
}

/// Extracts an unsigned integer bit-field from a HID payload (excluding leading Report ID byte).
pub fn extract_bits(payload: &[u8], bit_offset: usize, bit_size: usize) -> Option<u32> {
    if bit_size == 0 || bit_size > 32 {
        return None;
    }
    let total_bits = bit_offset.checked_add(bit_size)?;
    let needed_bytes = total_bits.div_ceil(8);
    if payload.len() < needed_bytes {
        return None;
    }
    let mut val = 0u32;
    for b_idx in 0..bit_size {
        let total_bit = bit_offset + b_idx;
        let byte = payload[total_bit / 8];
        let bit = (byte >> (total_bit % 8)) & 1;
        val |= (bit as u32) << b_idx;
    }
    Some(val)
}

/// Normalizes a raw HID battery value into `0..=100` using its descriptor logical range.
pub fn normalize_battery_value(raw: u32, field: &HidBatteryField) -> u8 {
    let min = field.logical_min.max(0) as u32;
    let max = if field.logical_max > field.logical_min {
        field.logical_max as u32
    } else {
        100
    };
    if raw <= min {
        return 0;
    }
    if raw >= max {
        return 100;
    }
    let span = max - min;
    if span == 100 {
        return (raw - min) as u8;
    }
    (((raw - min) as f32 / span as f32) * 100.0)
        .round()
        .clamp(0.0, 100.0) as u8
}

/// Extracts `(percent, charging)` from a HID payload (with Report ID already stripped).
pub fn extract_battery_from_payload(
    payload: &[u8],
    layout: &HidBatteryLayout,
) -> Option<(u8, ChargingState)> {
    let raw_pct = extract_bits(payload, layout.level.bit_offset, layout.level.bit_size)?;
    let percent = normalize_battery_value(raw_pct, &layout.level);

    let charging = layout
        .charging
        .as_ref()
        .filter(|c| c.report_id == layout.level.report_id)
        .and_then(|c| extract_bits(payload, c.bit_offset, c.bit_size))
        .map(|v| {
            if v != 0 {
                ChargingState::Charging
            } else {
                ChargingState::Discharging
            }
        })
        .unwrap_or(ChargingState::Unknown);

    Some((percent, charging))
}

fn slice_control_report_payload(buf: &[u8], report_id: u8) -> Option<&[u8]> {
    if buf.is_empty() {
        return None;
    }
    if report_id != 0 {
        if buf.len() > 1 && buf[0] == report_id {
            Some(&buf[1..])
        } else {
            None
        }
    } else if buf[0] == 0 && buf.len() > 1 {
        Some(&buf[1..])
    } else {
        Some(buf)
    }
}

fn poll_feature_battery(dev: &HidDevice, layout: &HidBatteryLayout) -> Option<(u8, ChargingState)> {
    let mut report = [0u8; 128];
    report[0] = layout.level.report_id;
    let len = dev.get_feature_report(&mut report).ok()?;
    let payload = slice_control_report_payload(&report[..len], layout.level.report_id)?;
    extract_battery_from_payload(payload, layout)
}

fn poll_input_battery(dev: &HidDevice, layout: &HidBatteryLayout) -> Option<(u8, ChargingState)> {
    let target_id = layout.level.report_id;

    // Drain up to a few queued input reports in case unrelated report IDs arrive first.
    for _ in 0..6 {
        let mut buf = [0u8; 128];
        let Ok(n) = dev.read_timeout(&mut buf, 80) else {
            break;
        };
        if n == 0 {
            break;
        }
        let payload = if target_id == 0 {
            &buf[..n]
        } else if n > 1 && buf[0] == target_id {
            &buf[1..n]
        } else {
            continue;
        };
        if let Some(parsed) = extract_battery_from_payload(payload, layout) {
            return Some(parsed);
        }
    }

    // Fallback to HID GET_INPUT_REPORT over control endpoint when idle (supported on Linux/macOS).
    let mut rep = [0u8; 128];
    rep[0] = target_id;
    let len = crate::try_get_input_report(dev, &mut rep)?;
    let payload = slice_control_report_payload(&rep[..len], target_id)?;
    extract_battery_from_payload(payload, layout)
}

/// Queries a generic HID device for a standard Battery System / Power Device Feature or Input report.
pub fn try_poll_generic_hid_battery(
    dev: &HidDevice,
    info: &DeviceInfo,
    category: DeviceCategory,
    now: u64,
) -> Option<DeviceBattery> {
    let mut desc = [0u8; 4096];
    let desc_len = dev.get_report_descriptor(&mut desc).ok()?;
    let desc = &desc[..desc_len];

    let reading = find_battery_feature_layout(desc)
        .and_then(|layout| poll_feature_battery(dev, &layout))
        .or_else(|| {
            find_battery_input_layout(desc).and_then(|layout| poll_input_battery(dev, &layout))
        })?;

    let (percent, charging) = reading;
    let serial = crate::device_serial_or_vid_pid(info);

    Some(crate::build_hid_device(
        format!("hid:{serial}"),
        crate::clean_product_name(info),
        category,
        ConnectionKind::UsbDongle,
        percent,
        charging,
        None,
        "hid-battery",
        now,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_hid_battery_descriptor_and_normalizes() {
        // Usage Page (Battery System 0x85), Report ID (0x05), Usage (RelSOC 0x66),
        // Logical Min (0), Logical Max (100), Report Size (8), Report Count (1), Feature (Data, Var, Abs),
        // Usage (Charging 0x44), Logical Max (1), Report Size (1), Report Count (1), Feature
        let desc: &[u8] = &[
            0x05, 0x85, // Usage Page (Battery System)
            0x85, 0x05, // Report ID (5)
            0x09, 0x66, // Usage (RelativeStateOfCharge)
            0x15, 0x00, // Logical Min (0)
            0x25, 0x64, // Logical Max (100)
            0x75, 0x08, // Report Size (8)
            0x95, 0x01, // Report Count (1)
            0xB1, 0x02, // Feature (Data, Var, Abs)
            0x09, 0x44, // Usage (Charging)
            0x25, 0x01, // Logical Max (1)
            0x75, 0x01, // Report Size (1)
            0x95, 0x01, // Report Count (1)
            0xB1, 0x02, // Feature (Data, Var, Abs)
        ];

        assert!(find_battery_input_layout(desc).is_none());
        let layout = find_battery_feature_layout(desc).expect("battery layout should be found");
        assert_eq!(layout.level.report_id, 5);
        assert_eq!(layout.level.bit_offset, 0);
        assert_eq!(layout.level.bit_size, 8);
        assert_eq!(layout.level.logical_max, 100);

        let charging = layout
            .charging
            .as_ref()
            .expect("charging field should be found");
        assert_eq!(charging.bit_offset, 8);
        assert_eq!(charging.bit_size, 1);

        let payload = [68u8, 0x01];
        assert_eq!(
            extract_battery_from_payload(&payload, &layout),
            Some((68, ChargingState::Charging))
        );
    }

    #[test]
    fn parses_generic_device_battery_strength_scaled_0_to_255() {
        let desc: &[u8] = &[
            0x05, 0x06, // Usage Page (Generic Device Controls)
            0x09, 0x20, // Usage (Battery Strength)
            0x15, 0x00, // Logical Min (0)
            0x26, 0xFF, 0x00, // Logical Max (255)
            0x75, 0x08, // Report Size (8)
            0x95, 0x01, // Report Count (1)
            0xB1, 0x02, // Feature
        ];

        let layout = find_battery_feature_layout(desc).unwrap();
        assert_eq!(layout.level.logical_max, 255);
        assert_eq!(normalize_battery_value(128, &layout.level), 50);
    }

    #[test]
    fn parses_input_report_battery_layout_and_extracts() {
        // Simulates a HID Input report (tag 0x08 -> prefix 0x81) after a constant header byte,
        // using Power Device (0x84) / Battery System (0x85) and Report ID 0x09.
        let desc: &[u8] = &[
            0x05, 0x85, // Usage Page (Battery System)
            0x85, 0x09, // Report ID (9)
            0x75, 0x08, // Report Size (8)
            0x95, 0x01, // Report Count (1)
            0x81, 0x01, // Input (Const) -> 8 bits padding
            0x09, 0x66, // Usage (RelativeStateOfCharge)
            0x15, 0x00, // Logical Min (0)
            0x25, 0x64, // Logical Max (100)
            0x75, 0x08, // Report Size (8)
            0x95, 0x01, // Report Count (1)
            0x81, 0x02, // Input (Data, Var, Abs)
            0x05, 0x84, // Usage Page (Power Device)
            0x09, 0x44, // Usage (Charging)
            0x25, 0x01, // Logical Max (1)
            0x75, 0x01, // Report Size (1)
            0x95, 0x01, // Report Count (1)
            0x81, 0x02, // Input (Data, Var, Abs)
        ];

        assert!(find_battery_feature_layout(desc).is_none());
        let layout = find_battery_input_layout(desc).expect("input layout should be found");
        assert_eq!(layout.level.report_id, 9);
        assert_eq!(layout.level.bit_offset, 8);
        assert_eq!(layout.level.bit_size, 8);
        let chg = layout.charging.as_ref().expect("charging bit expected");
        assert_eq!(chg.bit_offset, 16);
        assert_eq!(chg.bit_size, 1);

        let report = [0x09u8, 0x00, 77, 0x00];
        let payload = slice_control_report_payload(&report, 0x09).unwrap();
        assert_eq!(
            extract_battery_from_payload(payload, &layout),
            Some((77, ChargingState::Discharging))
        );
    }

    #[test]
    fn rejects_malicious_huge_report_count_and_bit_offset_overflow() {
        // Report Size (8), Report Count (0xFFFFFFFF), Feature (Data)
        let malicious_desc: &[u8] = &[
            0x05, 0x85, // Usage Page (Battery System)
            0x09, 0x66, // Usage (RelativeStateOfCharge)
            0x75, 0x08, // Report Size (8)
            0x97, 0xFF, 0xFF, 0xFF, 0xFF, // Report Count (4294967295)
            0xB1, 0x02, // Feature (Data, Var, Abs)
        ];
        assert!(find_battery_feature_layout(malicious_desc).is_none());
        assert_eq!(extract_bits(&[0xFF], usize::MAX - 2, 8), None);
    }
}
