use crate::VendorPollStatus;
use battmon_core::{ChargingState, ConnectionKind, DeviceCategory};
use hidapi::{DeviceInfo, HidDevice};

pub const STEELSERIES_VENDOR_ID: u16 = 0x1038;

const CMD_BATTERY_WIRED: u8 = 0x92;
const CMD_BATTERY_WIRELESS: u8 = 0xD2;
const CMD_RIVAL_BATTERY: [u8; 2] = [0xAA, 0x01];
const CHARGING_FLAG: u8 = 0x80;

/// Protocol variant used by a SteelSeries wireless mouse or Apex wireless keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteelSeriesPeripheralProtocol {
    /// Aerox 3/5/9 Wireless (Gen 1) and Prime / Prime Mini Wireless (`0xD2` wireless / `0x92` wired).
    Aerox,
    /// Aerox 3 Wireless Gen 2 (`0xD2` wireless / `0x92` wired, `[cmd, status, percent, 0]`).
    AeroxGen2,
    /// Rival 3 Wireless (Gen 1 & Gen 2) and Rival 650 Wireless (`0xAA 0x01`, `[level, ?, charging]`).
    Rival,
    /// Apex Pro TKL Wireless Gen 3 (`0xD2` wireless / `0x92` wired on `UP 0xFFC0`, 2-attempt retry).
    ApexProGen3,
}

/// Static PID registry entry for a supported SteelSeries wireless mouse or keyboard.
#[derive(Debug, Clone, Copy)]
pub struct SteelSeriesPeripheralModel {
    pub pid: u16,
    pub name: &'static str,
    pub category: DeviceCategory,
    pub connection: ConnectionKind,
    pub interface: Option<i32>,
    pub protocol: SteelSeriesPeripheralProtocol,
}

/// Parsed battery status from a SteelSeries mouse or keyboard HID response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteelSeriesPeripheralReading {
    Online {
        percent: u8,
        charging: ChargingState,
    },
    /// Device responded, but its fuel gauge has not settled yet (e.g. `0xFF` on Aerox 3 Gen 2).
    LevelUnknown,
    Sleeping,
}

const fn mouse(
    pid: u16,
    name: &'static str,
    interface: i32,
    protocol: SteelSeriesPeripheralProtocol,
    wireless: bool,
) -> SteelSeriesPeripheralModel {
    SteelSeriesPeripheralModel {
        pid,
        name,
        category: DeviceCategory::Mouse,
        connection: if wireless {
            ConnectionKind::UsbDongle
        } else {
            ConnectionKind::WiredUsb
        },
        interface: Some(interface),
        protocol,
    }
}

const STEELSERIES_PERIPHERAL_MODELS: &[SteelSeriesPeripheralModel] = &[
    // Aerox 3 Wireless (Gen 1)
    mouse(
        0x1838,
        "SteelSeries Aerox 3 Wireless",
        3,
        SteelSeriesPeripheralProtocol::Aerox,
        true,
    ),
    mouse(
        0x1878,
        "SteelSeries Aerox 3 Wireless",
        3,
        SteelSeriesPeripheralProtocol::Aerox,
        true,
    ),
    mouse(
        0x183A,
        "SteelSeries Aerox 3 Wireless",
        3,
        SteelSeriesPeripheralProtocol::Aerox,
        false,
    ),
    mouse(
        0x187A,
        "SteelSeries Aerox 3 Wireless",
        3,
        SteelSeriesPeripheralProtocol::Aerox,
        false,
    ),
    // Aerox 3 Wireless Gen 2
    mouse(
        0x1890,
        "SteelSeries Aerox 3 Wireless Gen 2",
        3,
        SteelSeriesPeripheralProtocol::AeroxGen2,
        true,
    ),
    mouse(
        0x1892,
        "SteelSeries Aerox 3 Wireless Gen 2",
        3,
        SteelSeriesPeripheralProtocol::AeroxGen2,
        false,
    ),
    // Aerox 5 Wireless
    mouse(
        0x1852,
        "SteelSeries Aerox 5 Wireless",
        3,
        SteelSeriesPeripheralProtocol::Aerox,
        true,
    ),
    mouse(
        0x185C,
        "SteelSeries Aerox 5 Wireless",
        3,
        SteelSeriesPeripheralProtocol::Aerox,
        true,
    ),
    mouse(
        0x1860,
        "SteelSeries Aerox 5 Wireless",
        3,
        SteelSeriesPeripheralProtocol::Aerox,
        true,
    ),
    mouse(
        0x1854,
        "SteelSeries Aerox 5 Wireless",
        3,
        SteelSeriesPeripheralProtocol::Aerox,
        false,
    ),
    mouse(
        0x185E,
        "SteelSeries Aerox 5 Wireless",
        3,
        SteelSeriesPeripheralProtocol::Aerox,
        false,
    ),
    mouse(
        0x1862,
        "SteelSeries Aerox 5 Wireless",
        3,
        SteelSeriesPeripheralProtocol::Aerox,
        false,
    ),
    // Aerox 9 Wireless
    mouse(
        0x1858,
        "SteelSeries Aerox 9 Wireless",
        3,
        SteelSeriesPeripheralProtocol::Aerox,
        true,
    ),
    mouse(
        0x1874,
        "SteelSeries Aerox 9 Wireless",
        3,
        SteelSeriesPeripheralProtocol::Aerox,
        true,
    ),
    mouse(
        0x185A,
        "SteelSeries Aerox 9 Wireless",
        3,
        SteelSeriesPeripheralProtocol::Aerox,
        false,
    ),
    mouse(
        0x1876,
        "SteelSeries Aerox 9 Wireless",
        3,
        SteelSeriesPeripheralProtocol::Aerox,
        false,
    ),
    // Prime Wireless & Prime Mini Wireless
    mouse(
        0x1840,
        "SteelSeries Prime Wireless",
        3,
        SteelSeriesPeripheralProtocol::Aerox,
        true,
    ),
    mouse(
        0x1842,
        "SteelSeries Prime Wireless",
        3,
        SteelSeriesPeripheralProtocol::Aerox,
        false,
    ),
    mouse(
        0x1848,
        "SteelSeries Prime Mini Wireless",
        3,
        SteelSeriesPeripheralProtocol::Aerox,
        true,
    ),
    mouse(
        0x184A,
        "SteelSeries Prime Mini Wireless",
        3,
        SteelSeriesPeripheralProtocol::Aerox,
        false,
    ),
    // Rival 3 Wireless (Gen 1 & Gen 2)
    mouse(
        0x1830,
        "SteelSeries Rival 3 Wireless",
        3,
        SteelSeriesPeripheralProtocol::Rival,
        true,
    ),
    mouse(
        0x1872,
        "SteelSeries Rival 3 Wireless Gen 2",
        3,
        SteelSeriesPeripheralProtocol::Rival,
        true,
    ),
    // Rival 650 Wireless
    mouse(
        0x1726,
        "SteelSeries Rival 650 Wireless",
        0,
        SteelSeriesPeripheralProtocol::Rival,
        true,
    ),
    mouse(
        0x172B,
        "SteelSeries Rival 650 Wireless",
        0,
        SteelSeriesPeripheralProtocol::Rival,
        false,
    ),
    // Apex Pro TKL Wireless Gen 3 (2.4 GHz dongle & USB cable)
    SteelSeriesPeripheralModel {
        pid: 0x1644,
        name: "SteelSeries Apex Pro TKL Wireless Gen 3",
        category: DeviceCategory::Keyboard,
        connection: ConnectionKind::UsbDongle,
        interface: None,
        protocol: SteelSeriesPeripheralProtocol::ApexProGen3,
    },
    SteelSeriesPeripheralModel {
        pid: 0x1646,
        name: "SteelSeries Apex Pro TKL Wireless Gen 3",
        category: DeviceCategory::Keyboard,
        connection: ConnectionKind::WiredUsb,
        interface: None,
        protocol: SteelSeriesPeripheralProtocol::ApexProGen3,
    },
];

/// Looks up a SteelSeries wireless mouse or keyboard in the static PID registry.
pub fn find_steelseries_peripheral_model(
    vid: u16,
    pid: u16,
) -> Option<&'static SteelSeriesPeripheralModel> {
    if vid != STEELSERIES_VENDOR_ID {
        return None;
    }
    STEELSERIES_PERIPHERAL_MODELS.iter().find(|m| m.pid == pid)
}

/// Returns the single-byte battery command (`0xD2` wireless or `0x92` wired) for Aerox/Prime/Apex models.
pub fn aerox_command_byte(connection: ConnectionKind) -> u8 {
    match connection {
        ConnectionKind::UsbDongle => CMD_BATTERY_WIRELESS,
        _ => CMD_BATTERY_WIRED,
    }
}

/// Checks whether a HID collection's usage page and USB interface number match the target SteelSeries peripheral.
pub fn is_steelseries_peripheral_interface(
    model: &SteelSeriesPeripheralModel,
    usage_page: u16,
    interface_number: i32,
) -> bool {
    let usage_page_ok = match model.protocol {
        SteelSeriesPeripheralProtocol::ApexProGen3 => {
            usage_page == 0xFFC0 || (cfg!(target_os = "linux") && usage_page == 0)
        }
        _ => {
            usage_page == 0xFFC0
                || usage_page == 0xFF00
                || (cfg!(target_os = "linux") && usage_page == 0)
        }
    };
    if !usage_page_ok {
        return false;
    }
    if interface_number >= 0
        && model
            .interface
            .is_some_and(|expected_iface| interface_number != expected_iface)
    {
        return false;
    }
    true
}

fn strip_leading_zero(buf: &[u8]) -> &[u8] {
    if buf.first() == Some(&0x00) && buf.len() > 1 {
        &buf[1..]
    } else {
        buf
    }
}

/// Parses Aerox 3/5/9 Wireless (Gen 1) and Prime / Prime Mini Wireless `0xD2`/`0x92` responses.
pub fn parse_aerox_response(buf: &[u8], expected_cmd: u8) -> Option<SteelSeriesPeripheralReading> {
    let data = strip_leading_zero(buf);
    if data.len() < 2 || data[0] != expected_cmd {
        return None;
    }
    let raw = data[1];
    let steps = raw & !CHARGING_FLAG;
    if !(1..=21).contains(&steps) {
        return Some(SteelSeriesPeripheralReading::Sleeping);
    }
    let percent = (steps - 1) * 5;
    let charging = if (raw & CHARGING_FLAG) != 0 {
        ChargingState::Charging
    } else {
        ChargingState::Discharging
    };
    Some(SteelSeriesPeripheralReading::Online { percent, charging })
}

/// Parses Aerox 3 Wireless Gen 2 `0xD2`/`0x92` responses (`[cmd, status, level, 0]`).
pub fn parse_aerox_gen2_response(
    buf: &[u8],
    expected_cmd: u8,
) -> Option<SteelSeriesPeripheralReading> {
    let data = strip_leading_zero(buf);
    if data.len() >= 2 && data[0] == 0x40 && data[1] == 0xFF {
        return Some(SteelSeriesPeripheralReading::Sleeping);
    }
    if data.len() < 3 || data[0] != expected_cmd {
        return None;
    }
    let status = data[1];
    let level = data[2];
    if level > 100 {
        return Some(SteelSeriesPeripheralReading::LevelUnknown);
    }
    let charging = match status {
        0x00 => ChargingState::Discharging,
        0x01 => ChargingState::Charging,
        0x02 => ChargingState::Full,
        _ => ChargingState::Unknown,
    };
    Some(SteelSeriesPeripheralReading::Online {
        percent: level,
        charging,
    })
}

/// Parses Rival 3 Wireless (Gen 1 & Gen 2) and Rival 650 Wireless `0xAA 0x01` responses (`[level, ?, charging]`).
pub fn parse_rival_response(buf: &[u8]) -> Option<SteelSeriesPeripheralReading> {
    let data = if buf.len() >= 4 && buf[0] == 0x00 && buf[1] != 0x00 {
        &buf[1..]
    } else {
        buf
    };
    if data.len() < 3 {
        return None;
    }
    let level = data[0];
    let is_charging = data[2] != 0;
    if level > 100 || (level == 0 && !is_charging) {
        return Some(SteelSeriesPeripheralReading::Sleeping);
    }
    let charging = if is_charging {
        ChargingState::Charging
    } else {
        ChargingState::Discharging
    };
    Some(SteelSeriesPeripheralReading::Online {
        percent: level,
        charging,
    })
}

/// Parses Apex Pro TKL Wireless Gen 3 `0xD2`/`0x92` responses (`[cmd, value]`).
pub fn parse_apex_pro_gen3_response(
    buf: &[u8],
    expected_cmd: u8,
) -> Option<SteelSeriesPeripheralReading> {
    let data = strip_leading_zero(buf);
    if data.len() < 2 || data[0] != expected_cmd {
        return None;
    }
    let raw = data[1];
    let steps = raw & !CHARGING_FLAG;
    if !(1..=21).contains(&steps) {
        return Some(SteelSeriesPeripheralReading::Sleeping);
    }
    let percent = (steps - 1) * 5;
    let charging = if (raw & CHARGING_FLAG) != 0 {
        if percent == 100 {
            ChargingState::Full
        } else {
            ChargingState::Charging
        }
    } else {
        ChargingState::Discharging
    };
    Some(SteelSeriesPeripheralReading::Online { percent, charging })
}

fn query_peripheral(
    dev: &HidDevice,
    model: &SteelSeriesPeripheralModel,
    pkt_len: usize,
) -> Option<SteelSeriesPeripheralReading> {
    match model.protocol {
        SteelSeriesPeripheralProtocol::Aerox => {
            let cmd = aerox_command_byte(model.connection);
            crate::write_and_read_matching(dev, &[0x00, cmd], pkt_len, 160, 6, |buf| {
                parse_aerox_response(buf, cmd)
            })
        }
        SteelSeriesPeripheralProtocol::AeroxGen2 => {
            let cmd = aerox_command_byte(model.connection);
            crate::write_and_read_matching(dev, &[0x00, cmd], pkt_len, 160, 6, |buf| {
                parse_aerox_gen2_response(buf, cmd)
            })
        }
        SteelSeriesPeripheralProtocol::Rival => crate::write_and_read_matching(
            dev,
            &[0x00, CMD_RIVAL_BATTERY[0], CMD_RIVAL_BATTERY[1]],
            pkt_len,
            160,
            5,
            parse_rival_response,
        ),
        SteelSeriesPeripheralProtocol::ApexProGen3 => {
            let cmd = aerox_command_byte(model.connection);
            // A busy Apex Pro TKL Gen 3 can occasionally drop a wireless query; retry once on silence.
            for _ in 0..2 {
                if let Some(reading) =
                    crate::write_and_read_matching(dev, &[0x00, cmd], pkt_len, 160, 6, |buf| {
                        parse_apex_pro_gen3_response(buf, cmd)
                    })
                {
                    return Some(reading);
                }
            }
            None
        }
    }
}

/// Polls a SteelSeries wireless mouse or Apex wireless keyboard HID interface.
pub fn poll_steelseries_mouse_with_status(
    dev: &HidDevice,
    info: &DeviceInfo,
    now: u64,
) -> VendorPollStatus {
    let Some(model) = find_steelseries_peripheral_model(info.vendor_id(), info.product_id()) else {
        return VendorPollStatus::NotApplicable;
    };
    if !is_steelseries_peripheral_interface(model, info.usage_page(), info.interface_number()) {
        return VendorPollStatus::NotApplicable;
    }

    // Verify the collection actually supports bidirectional input/output reports so receive-only
    // collections (e.g. 0xFFC1 on Apex Pro Gen 3) are never probed.
    let desc_info = crate::hid_report_battery::inspect_device_reports(dev);
    if desc_info
        .as_ref()
        .is_some_and(|d| d.max_input_bytes() == 0 || d.max_output_bytes() == 0)
    {
        return VendorPollStatus::NotApplicable;
    }

    let out_payload_len = desc_info
        .as_ref()
        .map(|d| {
            d.output_bytes
                .get(&0)
                .copied()
                .unwrap_or_else(|| d.max_output_bytes())
        })
        .filter(|&n| n > 0)
        .unwrap_or(64);
    let pkt_len = (out_payload_len + 1).clamp(3, 65);

    match query_peripheral(dev, model, pkt_len) {
        Some(SteelSeriesPeripheralReading::Online { percent, charging }) => {
            let serial = crate::device_serial_or_vid_pid(info);
            let raw_name =
                crate::clean_product_name(info).unwrap_or_else(|| model.name.to_string());
            VendorPollStatus::Matched(vec![crate::build_hid_device(
                format!("steelseries:{:04x}:{serial}", model.pid),
                Some(raw_name),
                model.category,
                model.connection,
                percent,
                charging,
                None,
                "hid-steelseries",
                now,
            )])
        }
        Some(SteelSeriesPeripheralReading::LevelUnknown) => VendorPollStatus::Sleeping(format!(
            "{} battery level temporarily unavailable",
            model.name
        )),
        Some(SteelSeriesPeripheralReading::Sleeping) | None => {
            VendorPollStatus::Sleeping(format!("{} powered off or sleeping", model.name))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn resolves_all_26_registered_steelseries_peripherals_without_duplicates() {
        let mut seen = HashSet::new();
        for model in STEELSERIES_PERIPHERAL_MODELS {
            assert!(
                seen.insert(model.pid),
                "duplicate SteelSeries peripheral PID 0x{:04X}",
                model.pid
            );
            assert!(
                find_steelseries_peripheral_model(STEELSERIES_VENDOR_ID, model.pid).is_some(),
                "missing PID 0x{:04X}",
                model.pid
            );
        }
        assert_eq!(STEELSERIES_PERIPHERAL_MODELS.len(), 26);

        // Verify wireless vs wired connection and command selection across families.
        let aerox3_wl = find_steelseries_peripheral_model(STEELSERIES_VENDOR_ID, 0x1838).unwrap();
        assert_eq!(aerox3_wl.protocol, SteelSeriesPeripheralProtocol::Aerox);
        assert_eq!(aerox3_wl.connection, ConnectionKind::UsbDongle);
        assert_eq!(aerox_command_byte(aerox3_wl.connection), 0xD2);

        let aerox3_cable =
            find_steelseries_peripheral_model(STEELSERIES_VENDOR_ID, 0x183A).unwrap();
        assert_eq!(aerox3_cable.connection, ConnectionKind::WiredUsb);
        assert_eq!(aerox_command_byte(aerox3_cable.connection), 0x92);

        let aerox3_g2 = find_steelseries_peripheral_model(STEELSERIES_VENDOR_ID, 0x1890).unwrap();
        assert_eq!(aerox3_g2.protocol, SteelSeriesPeripheralProtocol::AeroxGen2);

        let rival3 = find_steelseries_peripheral_model(STEELSERIES_VENDOR_ID, 0x1830).unwrap();
        assert_eq!(rival3.protocol, SteelSeriesPeripheralProtocol::Rival);
        assert_eq!(rival3.interface, Some(3));

        let rival3_g2 = find_steelseries_peripheral_model(STEELSERIES_VENDOR_ID, 0x1872).unwrap();
        assert_eq!(rival3_g2.protocol, SteelSeriesPeripheralProtocol::Rival);

        let rival650_wl = find_steelseries_peripheral_model(STEELSERIES_VENDOR_ID, 0x1726).unwrap();
        assert_eq!(rival650_wl.protocol, SteelSeriesPeripheralProtocol::Rival);
        assert_eq!(rival650_wl.interface, Some(0));
        assert_eq!(rival650_wl.connection, ConnectionKind::UsbDongle);

        let rival650_cable =
            find_steelseries_peripheral_model(STEELSERIES_VENDOR_ID, 0x172B).unwrap();
        assert_eq!(rival650_cable.connection, ConnectionKind::WiredUsb);

        let apex_wl = find_steelseries_peripheral_model(STEELSERIES_VENDOR_ID, 0x1644).unwrap();
        assert_eq!(apex_wl.category, DeviceCategory::Keyboard);
        assert_eq!(apex_wl.protocol, SteelSeriesPeripheralProtocol::ApexProGen3);
        assert_eq!(apex_wl.connection, ConnectionKind::UsbDongle);
        assert_eq!(aerox_command_byte(apex_wl.connection), 0xD2);

        let apex_cable = find_steelseries_peripheral_model(STEELSERIES_VENDOR_ID, 0x1646).unwrap();
        assert_eq!(apex_cable.category, DeviceCategory::Keyboard);
        assert_eq!(apex_cable.connection, ConnectionKind::WiredUsb);
        assert_eq!(aerox_command_byte(apex_cable.connection), 0x92);

        assert!(find_steelseries_peripheral_model(0x1234, 0x1838).is_none());
    }

    #[test]
    fn parses_aerox_and_prime_d2_92_packets() {
        // Wireless 0xD2, charging bit set, steps = 21 -> (21 - 1) * 5 = 100%.
        assert_eq!(
            parse_aerox_response(&[0xD2, 0x95], CMD_BATTERY_WIRELESS),
            Some(SteelSeriesPeripheralReading::Online {
                percent: 100,
                charging: ChargingState::Charging,
            })
        );

        // Leading 0x00 Report ID shift on wired 0x92, steps = 11 -> 50% discharging.
        assert_eq!(
            parse_aerox_response(&[0x00, 0x92, 0x0B], CMD_BATTERY_WIRED),
            Some(SteelSeriesPeripheralReading::Online {
                percent: 50,
                charging: ChargingState::Discharging,
            })
        );

        // 0% valid minimum (steps = 1 -> 0%).
        assert_eq!(
            parse_aerox_response(&[0xD2, 0x01], CMD_BATTERY_WIRELESS),
            Some(SteelSeriesPeripheralReading::Online {
                percent: 0,
                charging: ChargingState::Discharging,
            })
        );

        // Out-of-range steps (0 or > 21) -> sleeping / off.
        assert_eq!(
            parse_aerox_response(&[0xD2, 0x00], CMD_BATTERY_WIRELESS),
            Some(SteelSeriesPeripheralReading::Sleeping)
        );
        assert_eq!(
            parse_aerox_response(&[0xD2, 0x16], CMD_BATTERY_WIRELESS),
            Some(SteelSeriesPeripheralReading::Sleeping)
        );
        assert_eq!(
            parse_aerox_response(&[0xD2, 0xFF], CMD_BATTERY_WIRELESS),
            Some(SteelSeriesPeripheralReading::Sleeping)
        );

        // Mismatched command or too short -> None.
        assert_eq!(
            parse_aerox_response(&[0x92, 0x0B], CMD_BATTERY_WIRELESS),
            None
        );
        assert_eq!(parse_aerox_response(&[0xD2], CMD_BATTERY_WIRELESS), None);
    }

    #[test]
    fn parses_aerox_gen2_packets() {
        // On battery over receiver (with and without leading 0x00).
        for (raw_pct, expected) in [(0x62, 98), (0x36, 54), (0x03, 3), (0x00, 0)] {
            assert_eq!(
                parse_aerox_gen2_response(&[0x00, 0xD2, 0x00, raw_pct, 0x00], CMD_BATTERY_WIRELESS),
                Some(SteelSeriesPeripheralReading::Online {
                    percent: expected,
                    charging: ChargingState::Discharging,
                })
            );
        }

        // Charging on cable.
        assert_eq!(
            parse_aerox_gen2_response(&[0x92, 0x01, 0x23, 0x00], CMD_BATTERY_WIRED),
            Some(SteelSeriesPeripheralReading::Online {
                percent: 35,
                charging: ChargingState::Charging,
            })
        );

        // Charged/full on cable.
        assert_eq!(
            parse_aerox_gen2_response(&[0x92, 0x02, 0x64, 0x00], CMD_BATTERY_WIRED),
            Some(SteelSeriesPeripheralReading::Online {
                percent: 100,
                charging: ChargingState::Full,
            })
        );

        // Unknown level (0xFF) right after plugging/unplugging cable.
        assert_eq!(
            parse_aerox_gen2_response(&[0x92, 0x01, 0xFF, 0x00], CMD_BATTERY_WIRED),
            Some(SteelSeriesPeripheralReading::LevelUnknown)
        );

        // Asleep/off sentinel (40 FF 00 00).
        assert_eq!(
            parse_aerox_gen2_response(&[0x00, 0x40, 0xFF, 0x00, 0x00], CMD_BATTERY_WIRELESS),
            Some(SteelSeriesPeripheralReading::Sleeping)
        );

        // Unrelated event report or truncated packet -> None.
        assert_eq!(
            parse_aerox_gen2_response(&[0x11, 0x00, 0x00, 0x00], CMD_BATTERY_WIRED),
            None
        );
        assert_eq!(
            parse_aerox_gen2_response(&[0x00, 0xD2, 0x00], CMD_BATTERY_WIRELESS),
            None
        );
    }

    #[test]
    fn parses_rival_3_and_rival_650_aa_01_packets() {
        // Rival 3 Wireless (Gen 1 / Gen 2) discharging.
        assert_eq!(
            parse_rival_response(&[80, 0x00, 0x00]),
            Some(SteelSeriesPeripheralReading::Online {
                percent: 80,
                charging: ChargingState::Discharging,
            })
        );

        // Rival 650 Wireless charging on cable (unshifted & leading 0x00 shifted).
        assert_eq!(
            parse_rival_response(&[45, 0x00, 0x01]),
            Some(SteelSeriesPeripheralReading::Online {
                percent: 45,
                charging: ChargingState::Charging,
            })
        );
        assert_eq!(
            parse_rival_response(&[0x00, 72, 0x00, 0x01]),
            Some(SteelSeriesPeripheralReading::Online {
                percent: 72,
                charging: ChargingState::Charging,
            })
        );

        // 0% while plugged in and charging is valid.
        assert_eq!(
            parse_rival_response(&[0, 0x00, 0x01]),
            Some(SteelSeriesPeripheralReading::Online {
                percent: 0,
                charging: ChargingState::Charging,
            })
        );

        // All-zero or out-of-range (> 100) indicates sleeping/offline mouse.
        assert_eq!(
            parse_rival_response(&[0x00, 0x00, 0x00]),
            Some(SteelSeriesPeripheralReading::Sleeping)
        );
        assert_eq!(
            parse_rival_response(&[0xFF, 0x00, 0x00]),
            Some(SteelSeriesPeripheralReading::Sleeping)
        );
        assert_eq!(
            parse_rival_response(&[0x00, 0xFF, 0x00, 0x00]),
            Some(SteelSeriesPeripheralReading::Sleeping)
        );
        assert_eq!(
            parse_rival_response(&[101, 0x00, 0x00]),
            Some(SteelSeriesPeripheralReading::Sleeping)
        );

        // Too short -> None.
        assert_eq!(parse_rival_response(&[50, 0x00]), None);
    }

    #[test]
    fn parses_apex_pro_tkl_gen3_packets() {
        // Wireless 0xD2, 70% discharging (steps = 15 = 0x0F).
        assert_eq!(
            parse_apex_pro_gen3_response(&[0xD2, 0x0F], CMD_BATTERY_WIRELESS),
            Some(SteelSeriesPeripheralReading::Online {
                percent: 70,
                charging: ChargingState::Discharging,
            })
        );

        // Cable 0x92, 60% charging (steps = 13 = 0x0D, bit 7 set -> 0x8D).
        assert_eq!(
            parse_apex_pro_gen3_response(&[0x00, 0x92, 0x8D], CMD_BATTERY_WIRED),
            Some(SteelSeriesPeripheralReading::Online {
                percent: 60,
                charging: ChargingState::Charging,
            })
        );

        // Cable 0x92, 100% with charger bit set -> Full (0x95).
        assert_eq!(
            parse_apex_pro_gen3_response(&[0x92, 0x95], CMD_BATTERY_WIRED),
            Some(SteelSeriesPeripheralReading::Online {
                percent: 100,
                charging: ChargingState::Full,
            })
        );

        // Out-of-range / sleeping values.
        assert_eq!(
            parse_apex_pro_gen3_response(&[0xD2, 0x00], CMD_BATTERY_WIRELESS),
            Some(SteelSeriesPeripheralReading::Sleeping)
        );
        assert_eq!(
            parse_apex_pro_gen3_response(&[0xD2, 0xFF], CMD_BATTERY_WIRELESS),
            Some(SteelSeriesPeripheralReading::Sleeping)
        );

        // Unrelated command byte ignored.
        assert_eq!(
            parse_apex_pro_gen3_response(&[0x40, 0x0F], CMD_BATTERY_WIRELESS),
            None
        );
    }

    #[test]
    fn filters_peripheral_interfaces_safely() {
        let apex = find_steelseries_peripheral_model(STEELSERIES_VENDOR_ID, 0x1644).unwrap();
        assert!(is_steelseries_peripheral_interface(apex, 0xFFC0, 1));
        assert!(!is_steelseries_peripheral_interface(apex, 0xFFC1, 1));
        assert!(!is_steelseries_peripheral_interface(apex, 0xFF00, 1));

        let aerox = find_steelseries_peripheral_model(STEELSERIES_VENDOR_ID, 0x1838).unwrap();
        assert!(is_steelseries_peripheral_interface(aerox, 0xFFC0, 3));
        assert!(is_steelseries_peripheral_interface(aerox, 0xFF00, 3));
        assert!(!is_steelseries_peripheral_interface(aerox, 0xFFC0, 0));
        assert!(!is_steelseries_peripheral_interface(aerox, 0x0001, 3));

        let rival650 = find_steelseries_peripheral_model(STEELSERIES_VENDOR_ID, 0x1726).unwrap();
        assert!(is_steelseries_peripheral_interface(rival650, 0xFFC0, 0));
        assert!(is_steelseries_peripheral_interface(rival650, 0xFFC0, -1));
        assert!(!is_steelseries_peripheral_interface(rival650, 0xFFC0, 1));
    }
}
