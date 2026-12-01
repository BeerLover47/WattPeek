use battmon_core::{
    ChargingState, ConnectionKind, DeviceBattery, DeviceCategory,
};
use hidapi::{DeviceInfo, HidDevice};

const USAGE_PAGE_GENERIC_DEVICE: u16 = 0x0006;
const USAGE_PAGE_POWER_DEVICE: u16 = 0x0084;
const USAGE_PAGE_BATTERY_SYSTEM: u16 = 0x0085;

const USAGE_GENERIC_BATTERY_STRENGTH: u16 = 0x0020;
const USAGE_BATTERY_CHARGING: u16 = 0x0044;
const USAGE_BATTERY_DISCHARGING: u16 = 0x0045;
const USAGE_BATTERY_ABS_SOC: u16 = 0x0065;
const USAGE_BATTERY_REL_SOC: u16 = 0x0066;
const USAGE_BATTERY_REMAINING_CAP: u16 = 0x0068;

/// Location of a battery percentage or charging bit inside a HID Feature report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidBatteryField {
    pub report_id: u8,
    pub bit_offset: usize,
    pub bit_size: usize,
    pub logical_min: i32,
    pub logical_max: i32,
}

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

/// Parses a standard USB HID Report Descriptor and finds a Feature report exposing battery charge.
pub fn find_battery_feature_layout(desc: &[u8]) -> Option<HidBatteryLayout> {
    let mut stack: Vec<GlobalState> = Vec::new();
    let mut global = GlobalState::default();
    let mut local_usages: Vec<(u16, u16)> = Vec::new();
    let mut usage_min: Option<(u16, u16)> = None;
    let mut usage_max: Option<(u16, u16)> = None;
    let mut feature_offsets: std::collections::HashMap<u8, usize> =
        std::collections::HashMap::new();

    let mut level_field: Option<HidBatteryField> = None;
    let mut charging_field: Option<HidBatteryField> = None;

    let mut i = 0usize;
    while i < desc.len() {
        let prefix = desc[i];
        i += 1;
        if prefix == 0xFE {
            // Long item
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
            // Main
            0 => {
                let is_feature = tag == 0x0B;
                let flags = read_unsigned(payload);
                let is_const = (flags & 0x01) != 0;

                if is_feature {
                    let offset = feature_offsets.entry(global.report_id).or_insert(0);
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
                            let bit_off = *offset + idx * global.report_size;
                            let usage = expanded_usages
                                .get(idx)
                                .copied()
                                .or_else(|| expanded_usages.last().copied());

                            if let Some((up, u)) = usage {
                                let is_level = ((up == USAGE_PAGE_BATTERY_SYSTEM
                                    || up == USAGE_PAGE_POWER_DEVICE)
                                    && matches!(
                                        u,
                                        USAGE_BATTERY_REL_SOC
                                            | USAGE_BATTERY_ABS_SOC
                                            | USAGE_BATTERY_REMAINING_CAP
                                    ))
                                    || (up == USAGE_PAGE_GENERIC_DEVICE
                                        && u == USAGE_GENERIC_BATTERY_STRENGTH);

                                if is_level && level_field.is_none() {
                                    level_field = Some(HidBatteryField {
                                        report_id: global.report_id,
                                        bit_offset: bit_off,
                                        bit_size: global.report_size,
                                        logical_min: global.logical_min,
                                        logical_max: global.logical_max,
                                    });
                                } else if (up == USAGE_PAGE_BATTERY_SYSTEM
                                    || up == USAGE_PAGE_POWER_DEVICE)
                                    && u == USAGE_BATTERY_CHARGING
                                    && charging_field.is_none()
                                {
                                    charging_field = Some(HidBatteryField {
                                        report_id: global.report_id,
                                        bit_offset: bit_off,
                                        bit_size: global.report_size,
                                        logical_min: global.logical_min,
                                        logical_max: global.logical_max,
                                    });
                                } else if (up == USAGE_PAGE_BATTERY_SYSTEM
                                    || up == USAGE_PAGE_POWER_DEVICE)
                                    && u == USAGE_BATTERY_DISCHARGING
                                    && charging_field.is_none()
                                {
                                    // Keep charging detection simple; discharging bit is handled if needed.
                                }
                            }
                        }
                    }
                    *offset += global.report_size * global.report_count;
                }

                local_usages.clear();
                usage_min = None;
                usage_max = None;
            }
            // Global
            1 => match tag {
                0x00 => global.usage_page = read_unsigned(payload) as u16,
                0x01 => global.logical_min = read_signed(payload),
                0x02 => global.logical_max = read_signed(payload),
                0x07 => global.report_size = read_unsigned(payload) as usize,
                0x08 => global.report_id = read_unsigned(payload) as u8,
                0x09 => global.report_count = read_unsigned(payload) as usize,
                0x0A => stack.push(global.clone()),
                0x0B => {
                    if let Some(prev) = stack.pop() {
                        global = prev;
                    }
                }
                _ => {}
            },
            // Local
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

/// Extracts an unsigned integer bit-field from a HID payload (excluding leading Report ID byte).
pub fn extract_bits(payload: &[u8], bit_offset: usize, bit_size: usize) -> Option<u32> {
    if bit_size == 0 || bit_size > 32 {
        return None;
    }
    let needed_bytes = (bit_offset + bit_size).div_ceil(8);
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

/// Queries a generic HID device for a standard Battery System / Power Device Feature report.
pub fn try_poll_generic_hid_battery(
    dev: &HidDevice,
    info: &DeviceInfo,
    category: DeviceCategory,
    now: u64,
) -> Option<DeviceBattery> {
    let mut desc = [0u8; 4096];
    let desc_len = dev.get_report_descriptor(&mut desc).ok()?;
    let layout = find_battery_feature_layout(&desc[..desc_len])?;

    let mut report = [0u8; 64];
    report[0] = layout.level.report_id;
    let len = dev.get_feature_report(&mut report).ok()?;
    if len <= 1 {
        return None;
    }

    // hidapi includes Report ID in report[0] when report_id != 0 (and strips/keeps 0 depending on OS);
    // check payload starting at index 1 when report_id != 0 or report[0] == report_id.
    let payload = if layout.level.report_id != 0 || report[0] == 0 {
        &report[1..len]
    } else {
        &report[..len]
    };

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

    let raw_name = info
        .product_string()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let serial = info
        .serial_number()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{:04x}:{:04x}", info.vendor_id(), info.product_id()));

    Some(DeviceBattery {
        id: format!("hid:{serial}"),
        name: category.label_ru().into(),
        raw_name,
        alias: None,
        category,
        connection: ConnectionKind::UsbDongle,
        percent: Some(percent),
        sub_batteries: Vec::new(),
        charging,
        voltage_mv: None,
        source: "hid-battery".into(),
        updated_at_epoch: now,
        estimated_hours_left: None,
        hidden: false,
    })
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

        let layout = find_battery_feature_layout(desc).expect("battery layout should be found");
        assert_eq!(layout.level.report_id, 5);
        assert_eq!(layout.level.bit_offset, 0);
        assert_eq!(layout.level.bit_size, 8);
        assert_eq!(layout.level.logical_max, 100);

        let charging = layout.charging.expect("charging field should be found");
        assert_eq!(charging.bit_offset, 8);
        assert_eq!(charging.bit_size, 1);

        let payload = [68u8, 0x01];
        let raw_pct = extract_bits(&payload, layout.level.bit_offset, layout.level.bit_size).unwrap();
        assert_eq!(normalize_battery_value(raw_pct, &layout.level), 68);
        assert_eq!(
            extract_bits(&payload, charging.bit_offset, charging.bit_size),
            Some(1)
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
}
