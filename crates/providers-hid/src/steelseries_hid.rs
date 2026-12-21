use crate::VendorPollStatus;
use battmon_core::{ChargingState, ConnectionKind, DeviceCategory, SubBattery};
use hidapi::{DeviceInfo, HidDevice};

pub const STEELSERIES_VENDOR_ID: u16 = 0x1038;

/// Protocol variant used by a SteelSeries wireless headset dongle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteelSeriesProtocol {
    Nova5,
    Nova7,
    Nova7Gen2,
    GameBuds,
    NovaProWireless,
    NovaProOmni,
    Arctis7Plus,
    Arctis1,
    Arctis7,
    Arctis9,
    ArctisProWireless,
}

/// Parsed left/right earbud battery readings from SteelSeries Arctis GameBuds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GamebudsReading {
    Online { left: Option<u8>, right: Option<u8> },
    Sleeping,
}

/// Static PID registry entry for a supported SteelSeries wireless headset.
#[derive(Debug, Clone, Copy)]
pub struct SteelSeriesModel {
    pub pid: u16,
    pub name: &'static str,
    pub protocol: SteelSeriesProtocol,
}

const STEELSERIES_MODELS: &[SteelSeriesModel] = &[
    // Arctis Nova 5 / 5X / 5P & Nova 3P / 3X Wireless
    SteelSeriesModel {
        pid: 0x2232,
        name: "SteelSeries Arctis Nova 5",
        protocol: SteelSeriesProtocol::Nova5,
    },
    SteelSeriesModel {
        pid: 0x2253,
        name: "SteelSeries Arctis Nova 5X",
        protocol: SteelSeriesProtocol::Nova5,
    },
    SteelSeriesModel {
        pid: 0x2236,
        name: "SteelSeries Arctis Nova 5P",
        protocol: SteelSeriesProtocol::Nova5,
    },
    SteelSeriesModel {
        pid: 0x2255,
        name: "SteelSeries Arctis Nova 5X",
        protocol: SteelSeriesProtocol::Nova5,
    },
    SteelSeriesModel {
        pid: 0x2269,
        name: "SteelSeries Arctis Nova 3P Wireless",
        protocol: SteelSeriesProtocol::Nova5,
    },
    SteelSeriesModel {
        pid: 0x226D,
        name: "SteelSeries Arctis Nova 3X Wireless",
        protocol: SteelSeriesProtocol::Nova5,
    },
    // Arctis Nova 7 / 7X / 7P (discrete 0..=4 level protocol)
    SteelSeriesModel {
        pid: 0x2202,
        name: "SteelSeries Arctis Nova 7",
        protocol: SteelSeriesProtocol::Nova7,
    },
    SteelSeriesModel {
        pid: 0x2206,
        name: "SteelSeries Arctis Nova 7X",
        protocol: SteelSeriesProtocol::Nova7,
    },
    SteelSeriesModel {
        pid: 0x220A,
        name: "SteelSeries Arctis Nova 7P",
        protocol: SteelSeriesProtocol::Nova7,
    },
    SteelSeriesModel {
        pid: 0x220E,
        name: "SteelSeries Arctis Nova 7",
        protocol: SteelSeriesProtocol::Nova7,
    },
    SteelSeriesModel {
        pid: 0x223A,
        name: "SteelSeries Arctis Nova 7 Diablo IV",
        protocol: SteelSeriesProtocol::Nova7,
    },
    SteelSeriesModel {
        pid: 0x227A,
        name: "SteelSeries Arctis Nova 7 WoW Edition",
        protocol: SteelSeriesProtocol::Nova7,
    },
    SteelSeriesModel {
        pid: 0x22A4,
        name: "SteelSeries Arctis Nova 7X",
        protocol: SteelSeriesProtocol::Nova7,
    },
    // Arctis Nova 7 Gen 2 / Jan 2026 direct-percentage protocol
    SteelSeriesModel {
        pid: 0x2258,
        name: "SteelSeries Arctis Nova 7X v2",
        protocol: SteelSeriesProtocol::Nova7Gen2,
    },
    SteelSeriesModel {
        pid: 0x22A1,
        name: "SteelSeries Arctis Nova 7",
        protocol: SteelSeriesProtocol::Nova7Gen2,
    },
    SteelSeriesModel {
        pid: 0x227E,
        name: "SteelSeries Arctis Nova 7 Gen 2",
        protocol: SteelSeriesProtocol::Nova7Gen2,
    },
    SteelSeriesModel {
        pid: 0x229E,
        name: "SteelSeries Arctis Nova 7X v2",
        protocol: SteelSeriesProtocol::Nova7Gen2,
    },
    SteelSeriesModel {
        pid: 0x22AD,
        name: "SteelSeries Arctis Nova 7X v2",
        protocol: SteelSeriesProtocol::Nova7Gen2,
    },
    SteelSeriesModel {
        pid: 0x22A9,
        name: "SteelSeries Arctis Nova 7 Diablo IV",
        protocol: SteelSeriesProtocol::Nova7Gen2,
    },
    SteelSeriesModel {
        pid: 0x22A5,
        name: "SteelSeries Arctis Nova 7X",
        protocol: SteelSeriesProtocol::Nova7Gen2,
    },
    SteelSeriesModel {
        pid: 0x22A7,
        name: "SteelSeries Arctis Nova 7P v2",
        protocol: SteelSeriesProtocol::Nova7Gen2,
    },
    SteelSeriesModel {
        pid: 0x2298,
        name: "SteelSeries Arctis Nova 7P v2",
        protocol: SteelSeriesProtocol::Nova7Gen2,
    },
    // Arctis GameBuds
    SteelSeriesModel {
        pid: 0x230A,
        name: "SteelSeries Arctis GameBuds",
        protocol: SteelSeriesProtocol::GameBuds,
    },
    // Arctis Nova Pro Wireless / Omni
    SteelSeriesModel {
        pid: 0x12E0,
        name: "SteelSeries Arctis Nova Pro Wireless",
        protocol: SteelSeriesProtocol::NovaProWireless,
    },
    SteelSeriesModel {
        pid: 0x12E5,
        name: "SteelSeries Arctis Nova Pro Wireless X",
        protocol: SteelSeriesProtocol::NovaProWireless,
    },
    SteelSeriesModel {
        pid: 0x2290,
        name: "SteelSeries Arctis Nova Pro Omni",
        protocol: SteelSeriesProtocol::NovaProOmni,
    },
    // Classic Arctis 1 / 7 / 7+ / 9 / Pro Wireless
    SteelSeriesModel {
        pid: 0x1260,
        name: "SteelSeries Arctis 7 (2017)",
        protocol: SteelSeriesProtocol::Arctis7,
    },
    SteelSeriesModel {
        pid: 0x12AD,
        name: "SteelSeries Arctis 7 (2019)",
        protocol: SteelSeriesProtocol::Arctis7,
    },
    SteelSeriesModel {
        pid: 0x1290,
        name: "SteelSeries Arctis Pro Wireless",
        protocol: SteelSeriesProtocol::ArctisProWireless,
    },
    SteelSeriesModel {
        pid: 0x1294,
        name: "SteelSeries Arctis Pro Wireless",
        protocol: SteelSeriesProtocol::ArctisProWireless,
    },
    SteelSeriesModel {
        pid: 0x12B3,
        name: "SteelSeries Arctis 1 Wireless",
        protocol: SteelSeriesProtocol::Arctis1,
    },
    SteelSeriesModel {
        pid: 0x12C2,
        name: "SteelSeries Arctis 9 Wireless",
        protocol: SteelSeriesProtocol::Arctis9,
    },
    SteelSeriesModel {
        pid: 0x2212,
        name: "SteelSeries Arctis 7+",
        protocol: SteelSeriesProtocol::Arctis7Plus,
    },
    SteelSeriesModel {
        pid: 0x2216,
        name: "SteelSeries Arctis 7P+/7X+",
        protocol: SteelSeriesProtocol::Arctis7Plus,
    },
];

/// Parsed headset battery status from a SteelSeries HID response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteelSeriesReading {
    Online {
        percent: u8,
        charging: ChargingState,
    },
    Sleeping,
}

/// Looks up a SteelSeries model in the static PID registry.
pub fn find_steelseries_model(vid: u16, pid: u16) -> Option<&'static SteelSeriesModel> {
    if vid != STEELSERIES_VENDOR_ID {
        return None;
    }
    STEELSERIES_MODELS.iter().find(|m| m.pid == pid)
}

/// Returns true if the HID interface targets SteelSeries vendor pages (`0xFF00` / `0xFFC0`, or `0` on Linux).
pub fn is_steelseries_vendor_interface(usage_page: u16) -> bool {
    usage_page == 0xFF00 || usage_page == 0xFFC0 || (cfg!(target_os = "linux") && usage_page == 0)
}

fn is_nova_pro_omni_interface(info: &DeviceInfo) -> bool {
    if cfg!(target_os = "linux") {
        (info.usage_page() == 0xFFC0 || info.usage_page() == 0)
            && (info.interface_number() == 3 || info.interface_number() < 0)
    } else {
        info.usage_page() == 0xFFC0 && (info.usage() == 0x0001 || info.usage() == 0)
    }
}

fn strip_leading_zero_report_id(buf: &[u8]) -> &[u8] {
    if buf.first() == Some(&0x00) && buf.len() > 1 {
        &buf[1..]
    } else {
        buf
    }
}

/// Parses Nova 5 (`0xB0`) response, handling optional leading `0x00` Report ID shift.
pub fn parse_nova5_b0(buf: &[u8]) -> Option<SteelSeriesReading> {
    let data = strip_leading_zero_report_id(buf);
    if data.len() < 5 || data[0] != 0xB0 {
        return None;
    }
    if matches!(data[1], 0x00 | 0x02) {
        return Some(SteelSeriesReading::Sleeping);
    }
    let percent = data[3];
    if percent > 100 {
        return Some(SteelSeriesReading::Sleeping);
    }
    let charging = match data[4] {
        0x01 => ChargingState::Charging,
        0x02 => ChargingState::Full,
        0x03 => ChargingState::Discharging,
        _ => ChargingState::Unknown,
    };
    Some(SteelSeriesReading::Online { percent, charging })
}

/// Parses Nova 7 (`0xB0`) response, handling optional leading `0x00` Report ID shift.
pub fn parse_nova7_b0(buf: &[u8]) -> Option<SteelSeriesReading> {
    let data = strip_leading_zero_report_id(buf);
    if data.len() < 4 || data[0] != 0xB0 {
        return None;
    }
    if matches!(data[1], 0x00 | 0x02) || data[3] == 0x00 {
        return Some(SteelSeriesReading::Sleeping);
    }
    let raw = data[2];
    let percent = if raw <= 4 {
        raw * 25
    } else if raw <= 100 {
        raw
    } else {
        return Some(SteelSeriesReading::Sleeping);
    };
    let charging = match data[3] {
        0x01 => ChargingState::Charging,
        0x02 => ChargingState::Full,
        0x03 => ChargingState::Discharging,
        _ => ChargingState::Unknown,
    };
    Some(SteelSeriesReading::Online { percent, charging })
}

/// Parses Nova 7 Gen 2 (`0xB0`) direct-percentage response, handling optional leading `0x00` Report ID shift.
pub fn parse_nova7_gen2_b0(buf: &[u8]) -> Option<SteelSeriesReading> {
    let data = strip_leading_zero_report_id(buf);
    if data.len() < 4 || data[0] != 0xB0 {
        return None;
    }
    if data[3] == 0x00 {
        return Some(SteelSeriesReading::Sleeping);
    }
    let percent = data[2];
    if percent > 100 {
        return Some(SteelSeriesReading::Sleeping);
    }
    let charging = match data[3] {
        0x01 => ChargingState::Charging,
        0x02 => ChargingState::Full,
        0x03 => ChargingState::Discharging,
        _ => ChargingState::Unknown,
    };
    Some(SteelSeriesReading::Online { percent, charging })
}

/// Parses Arctis GameBuds (`0xB0`) response, handling optional leading `0x00` Report ID shift.
pub fn parse_gamebuds_b0(buf: &[u8]) -> Option<GamebudsReading> {
    let data = strip_leading_zero_report_id(buf);
    if data.len() < 7 || data[0] != 0xB0 {
        return None;
    }
    const BUD_ACTIVE: u8 = 0x03;
    let left = (data[3] == BUD_ACTIVE && data[5] <= 100).then_some(data[5]);
    let right = (data[4] == BUD_ACTIVE && data[6] <= 100).then_some(data[6]);
    if left.is_none() && right.is_none() {
        Some(GamebudsReading::Sleeping)
    } else {
        Some(GamebudsReading::Online { left, right })
    }
}

/// Parses Nova Pro Wireless (`0x06, 0xB0`) response.
pub fn parse_nova_pro_b0(buf: &[u8]) -> Option<SteelSeriesReading> {
    let data = if buf.len() >= 2 && buf[0] == 0x06 && buf[1] == 0xB0 {
        buf
    } else {
        return None;
    };
    if data.len() < 16 {
        return None;
    }
    let charging = match data[15] {
        0x00 | 0x01 => return Some(SteelSeriesReading::Sleeping),
        0x02 => ChargingState::Charging,
        _ => ChargingState::Discharging,
    };
    let raw = data[6];
    let percent = if raw <= 8 {
        ((raw as f32 / 8.0) * 100.0).round() as u8
    } else if raw <= 100 {
        raw
    } else {
        return Some(SteelSeriesReading::Sleeping);
    };
    Some(SteelSeriesReading::Online { percent, charging })
}

/// Parses Arctis Nova Pro Omni (`0x01, 0xB0`) response.
pub fn parse_nova_pro_omni_b0(buf: &[u8]) -> Option<SteelSeriesReading> {
    if buf.len() < 16 || buf[0] != 0x01 || buf[1] != 0xB0 {
        return None;
    }
    let charging = match buf[15] {
        0x01 => return Some(SteelSeriesReading::Sleeping),
        0x02 => ChargingState::Charging,
        _ => ChargingState::Discharging,
    };
    let percent = buf[6];
    if percent > 100 {
        return Some(SteelSeriesReading::Sleeping);
    }
    Some(SteelSeriesReading::Online { percent, charging })
}

/// Parses Arctis 7+ (`0xB0`) response, handling optional leading `0x00` Report ID shift.
pub fn parse_arctis7_plus_b0(buf: &[u8]) -> Option<SteelSeriesReading> {
    let data = strip_leading_zero_report_id(buf);
    if data.len() < 4 || data[0] != 0xB0 {
        return None;
    }
    if matches!(data[1], 0x00..=0x02) {
        return Some(SteelSeriesReading::Sleeping);
    }
    let percent = data[2];
    if percent > 100 {
        return Some(SteelSeriesReading::Sleeping);
    }
    let charging = match data[3] {
        0x01 => ChargingState::Charging,
        0x02 => ChargingState::Full,
        0x03 => ChargingState::Discharging,
        _ => ChargingState::Unknown,
    };
    Some(SteelSeriesReading::Online { percent, charging })
}

/// Parses Arctis 1 Wireless (`0x06, 0x12`) response.
pub fn parse_arctis1_12(buf: &[u8]) -> Option<SteelSeriesReading> {
    if buf.len() < 5 || buf[0] != 0x06 || buf[1] != 0x12 {
        return None;
    }
    if matches!(buf[2], 0x00 | 0x01) {
        return Some(SteelSeriesReading::Sleeping);
    }
    let percent = buf[3];
    if percent > 100 {
        return Some(SteelSeriesReading::Sleeping);
    }
    let charging = match buf[4] {
        0x01 => ChargingState::Charging,
        0x00 => ChargingState::Discharging,
        _ => ChargingState::Unknown,
    };
    Some(SteelSeriesReading::Online { percent, charging })
}

/// Parses classic Arctis 7 (`0x06, 0x18`) response.
pub fn parse_arctis7_18(buf: &[u8]) -> Option<SteelSeriesReading> {
    if buf.len() < 3 || buf[0] != 0x06 || buf[1] != 0x18 {
        return None;
    }
    let percent = buf[2];
    if percent == 0 || percent > 100 {
        return Some(SteelSeriesReading::Sleeping);
    }
    Some(SteelSeriesReading::Online {
        percent,
        charging: ChargingState::Unknown,
    })
}

/// Parses Arctis 9 (`0x20`) response, handling optional leading `0x00` Report ID shift.
pub fn parse_arctis9_20(buf: &[u8]) -> Option<SteelSeriesReading> {
    let data = strip_leading_zero_report_id(buf);
    if data.len() < 5 || data[0] != 0x20 {
        return None;
    }
    let raw = data[3];
    if raw == 0 {
        return Some(SteelSeriesReading::Sleeping);
    }
    const MIN_RAW: u8 = 0x64;
    const MAX_RAW: u8 = 0x9A;
    let percent = if raw <= MIN_RAW {
        0
    } else if raw >= MAX_RAW {
        100
    } else {
        (((raw - MIN_RAW) as f32 / (MAX_RAW - MIN_RAW) as f32) * 100.0).round() as u8
    };
    let charging = match data[4] {
        0x01 => ChargingState::Charging,
        0x00 => ChargingState::Discharging,
        _ => ChargingState::Unknown,
    };
    Some(SteelSeriesReading::Online { percent, charging })
}

/// Parses a SteelSeries response packet according to the specified protocol variant.
pub fn parse_steelseries_response(
    protocol: SteelSeriesProtocol,
    buf: &[u8],
) -> Option<SteelSeriesReading> {
    match protocol {
        SteelSeriesProtocol::Nova5 => parse_nova5_b0(buf),
        SteelSeriesProtocol::Nova7 => parse_nova7_b0(buf),
        SteelSeriesProtocol::Nova7Gen2 => parse_nova7_gen2_b0(buf),
        SteelSeriesProtocol::GameBuds => parse_gamebuds_b0(buf).map(|r| match r {
            GamebudsReading::Sleeping => SteelSeriesReading::Sleeping,
            GamebudsReading::Online { left, right } => match (left, right) {
                (Some(l), Some(r)) => SteelSeriesReading::Online {
                    percent: l.min(r),
                    charging: ChargingState::Discharging,
                },
                (Some(v), None) | (None, Some(v)) => SteelSeriesReading::Online {
                    percent: v,
                    charging: ChargingState::Discharging,
                },
                (None, None) => SteelSeriesReading::Sleeping,
            },
        }),
        SteelSeriesProtocol::NovaProWireless => parse_nova_pro_b0(buf),
        SteelSeriesProtocol::NovaProOmni => parse_nova_pro_omni_b0(buf),
        SteelSeriesProtocol::Arctis7Plus => parse_arctis7_plus_b0(buf),
        SteelSeriesProtocol::Arctis1 => parse_arctis1_12(buf),
        SteelSeriesProtocol::Arctis7 => parse_arctis7_18(buf),
        SteelSeriesProtocol::Arctis9 => parse_arctis9_20(buf),
        SteelSeriesProtocol::ArctisProWireless => {
            let data = strip_leading_zero_report_id(buf);
            let raw = *data.first()?;
            if raw <= 4 {
                Some(SteelSeriesReading::Online {
                    percent: raw * 25,
                    charging: ChargingState::Unknown,
                })
            } else {
                Some(SteelSeriesReading::Sleeping)
            }
        }
    }
}

fn query_padded_report(
    dev: &HidDevice,
    prefix: &[u8],
    len: usize,
    parser: impl Fn(&[u8]) -> Option<SteelSeriesReading>,
) -> Option<SteelSeriesReading> {
    crate::write_and_read_matching(dev, prefix, len, 160, 5, parser)
}

fn query_arctis_pro_wireless(dev: &HidDevice) -> Option<SteelSeriesReading> {
    let mut conn_pkt = [0u8; 32];
    conn_pkt[0] = 0x41;
    conn_pkt[1] = 0xAA;
    if dev.write(&conn_pkt).is_err() {
        return None;
    }
    let mut conn_buf = [0u8; 32];
    let n = dev.read_timeout(&mut conn_buf, 160).ok()?;
    if n == 0 || conn_buf[0] == 0x00 {
        return Some(SteelSeriesReading::Sleeping);
    }
    query_padded_report(dev, &[0x40, 0xAA], 32, |buf| {
        parse_steelseries_response(SteelSeriesProtocol::ArctisProWireless, buf)
    })
}

/// Polls a SteelSeries wireless headset dongle interface and returns `Matched` / `Sleeping` / `NotApplicable`.
pub fn poll_steelseries_with_status(
    dev: &HidDevice,
    info: &DeviceInfo,
    now: u64,
) -> VendorPollStatus {
    let Some(model) = find_steelseries_model(info.vendor_id(), info.product_id()) else {
        return VendorPollStatus::NotApplicable;
    };
    let interface_ok = if model.protocol == SteelSeriesProtocol::NovaProOmni {
        is_nova_pro_omni_interface(info)
    } else {
        is_steelseries_vendor_interface(info.usage_page())
    };
    if !interface_ok {
        return VendorPollStatus::NotApplicable;
    }

    if model.protocol == SteelSeriesProtocol::GameBuds {
        return match crate::write_and_read_matching(
            dev,
            &[0x00, 0xB0],
            65,
            160,
            5,
            parse_gamebuds_b0,
        ) {
            Some(GamebudsReading::Online { left, right }) => {
                let percent = match (left, right) {
                    (Some(l), Some(r)) => Some(l.min(r)),
                    (Some(v), None) | (None, Some(v)) => Some(v),
                    (None, None) => None,
                };
                let Some(percent) = percent else {
                    return VendorPollStatus::Sleeping(format!(
                        "{} earbuds docked or sleeping",
                        model.name
                    ));
                };
                let serial = crate::device_serial_or_vid_pid(info);
                let raw_name =
                    crate::clean_product_name(info).unwrap_or_else(|| model.name.to_string());
                let mut dev_battery = crate::build_hid_device(
                    format!("steelseries:{:04x}:{serial}", model.pid),
                    Some(raw_name),
                    DeviceCategory::Earbuds,
                    ConnectionKind::UsbDongle,
                    percent,
                    ChargingState::Discharging,
                    None,
                    "hid-steelseries",
                    now,
                );
                if let Some(l) = left {
                    dev_battery.sub_batteries.push(SubBattery {
                        label: "L".into(),
                        percent: l,
                        charging: ChargingState::Discharging,
                    });
                }
                if let Some(r) = right {
                    dev_battery.sub_batteries.push(SubBattery {
                        label: "R".into(),
                        percent: r,
                        charging: ChargingState::Discharging,
                    });
                }
                VendorPollStatus::Matched(vec![dev_battery])
            }
            Some(GamebudsReading::Sleeping) | None => {
                VendorPollStatus::Sleeping(format!("{} earbuds docked or sleeping", model.name))
            }
        };
    }

    let reading = match model.protocol {
        SteelSeriesProtocol::Nova5
        | SteelSeriesProtocol::Nova7
        | SteelSeriesProtocol::Nova7Gen2
        | SteelSeriesProtocol::Arctis7Plus => query_padded_report(dev, &[0x00, 0xB0], 65, |buf| {
            parse_steelseries_response(model.protocol, buf)
        }),
        SteelSeriesProtocol::GameBuds => None,
        SteelSeriesProtocol::NovaProWireless => {
            query_padded_report(dev, &[0x06, 0xB0], 64, parse_nova_pro_b0)
        }
        SteelSeriesProtocol::NovaProOmni => {
            crate::write_and_read_matching(dev, &[0x01, 0xB0], 64, 160, 10, parse_nova_pro_omni_b0)
        }
        SteelSeriesProtocol::Arctis1 => {
            query_padded_report(dev, &[0x06, 0x12], 64, parse_arctis1_12)
        }
        SteelSeriesProtocol::Arctis7 => {
            query_padded_report(dev, &[0x06, 0x18], 64, parse_arctis7_18)
        }
        SteelSeriesProtocol::Arctis9 => {
            query_padded_report(dev, &[0x00, 0x20], 65, parse_arctis9_20)
        }
        SteelSeriesProtocol::ArctisProWireless => query_arctis_pro_wireless(dev),
    };

    match reading {
        Some(SteelSeriesReading::Online { percent, charging }) => {
            let serial = crate::device_serial_or_vid_pid(info);
            let raw_name =
                crate::clean_product_name(info).unwrap_or_else(|| model.name.to_string());
            VendorPollStatus::Matched(vec![crate::build_hid_device(
                format!("steelseries:{:04x}:{serial}", model.pid),
                Some(raw_name),
                DeviceCategory::Headphones,
                ConnectionKind::UsbDongle,
                percent,
                charging,
                None,
                "hid-steelseries",
                now,
            )])
        }
        Some(SteelSeriesReading::Sleeping) | None => {
            VendorPollStatus::Sleeping(format!("{} headset powered off or sleeping", model.name))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_all_registered_steelseries_models() {
        for pid in [
            0x2232, 0x2253, 0x2236, 0x2255, 0x2269, 0x226D, 0x2202, 0x2206, 0x220A, 0x220E, 0x223A,
            0x227A, 0x22A4, 0x2258, 0x22A1, 0x227E, 0x229E, 0x22AD, 0x22A9, 0x22A5, 0x22A7, 0x2298,
            0x230A, 0x12E0, 0x12E5, 0x2290, 0x12AD, 0x1260, 0x1290, 0x1294, 0x12B3, 0x12C2, 0x2212,
            0x2216,
        ] {
            assert!(
                find_steelseries_model(STEELSERIES_VENDOR_ID, pid).is_some(),
                "missing pid 0x{pid:04x}"
            );
        }
        assert_eq!(
            find_steelseries_model(STEELSERIES_VENDOR_ID, 0x2258)
                .unwrap()
                .protocol,
            SteelSeriesProtocol::Nova7Gen2
        );
        assert_eq!(
            find_steelseries_model(STEELSERIES_VENDOR_ID, 0x227E)
                .unwrap()
                .protocol,
            SteelSeriesProtocol::Nova7Gen2
        );
        assert_eq!(
            find_steelseries_model(STEELSERIES_VENDOR_ID, 0x2269)
                .unwrap()
                .protocol,
            SteelSeriesProtocol::Nova5
        );
        assert_eq!(
            find_steelseries_model(STEELSERIES_VENDOR_ID, 0x226D)
                .unwrap()
                .protocol,
            SteelSeriesProtocol::Nova5
        );
        assert_eq!(
            find_steelseries_model(STEELSERIES_VENDOR_ID, 0x230A)
                .unwrap()
                .protocol,
            SteelSeriesProtocol::GameBuds
        );
        assert_eq!(
            find_steelseries_model(STEELSERIES_VENDOR_ID, 0x2290)
                .unwrap()
                .protocol,
            SteelSeriesProtocol::NovaProOmni
        );
        assert!(find_steelseries_model(0x1234, 0x2253).is_none());
    }

    #[test]
    fn parses_nova5_real_packet_fixture_and_report_id_shift() {
        let raw = [0xB0, 0x03, 0x03, 0x61, 0x03, 0x64, 0x64, 0x00];
        assert_eq!(
            parse_nova5_b0(&raw),
            Some(SteelSeriesReading::Online {
                percent: 97,
                charging: ChargingState::Discharging,
            })
        );

        // Same fixture with leading 0x00 Report ID byte
        let shifted = [0x00, 0xB0, 0x03, 0x03, 0x61, 0x01, 0x64, 0x64, 0x00];
        assert_eq!(
            parse_nova5_b0(&shifted),
            Some(SteelSeriesReading::Online {
                percent: 97,
                charging: ChargingState::Charging,
            })
        );

        // Offline / sleeping headset must not report 0%
        let offline = [0xB0, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
        assert_eq!(parse_nova5_b0(&offline), Some(SteelSeriesReading::Sleeping));
    }

    #[test]
    fn parses_nova7_and_nova_pro_and_classic_arctis() {
        let nova7_on = [0x00, 0xB0, 0x03, 0x03, 0x03, 0x00];
        assert_eq!(
            parse_nova7_b0(&nova7_on),
            Some(SteelSeriesReading::Online {
                percent: 75,
                charging: ChargingState::Discharging,
            })
        );
        let nova7_off = [0xB0, 0x00, 0x00, 0x00];
        assert_eq!(
            parse_nova7_b0(&nova7_off),
            Some(SteelSeriesReading::Sleeping)
        );

        let mut nova_pro = [0u8; 16];
        nova_pro[0] = 0x06;
        nova_pro[1] = 0xB0;
        nova_pro[6] = 6; // 6/8 -> 75%
        nova_pro[15] = 0x02; // charging
        assert_eq!(
            parse_nova_pro_b0(&nova_pro),
            Some(SteelSeriesReading::Online {
                percent: 75,
                charging: ChargingState::Charging,
            })
        );

        let arctis7_plus = [0xB0, 0x03, 84, 0x03];
        assert_eq!(
            parse_arctis7_plus_b0(&arctis7_plus),
            Some(SteelSeriesReading::Online {
                percent: 84,
                charging: ChargingState::Discharging,
            })
        );

        let arctis1 = [0x06, 0x12, 0x03, 62, 0x01];
        assert_eq!(
            parse_arctis1_12(&arctis1),
            Some(SteelSeriesReading::Online {
                percent: 62,
                charging: ChargingState::Charging,
            })
        );
    }

    #[test]
    fn parses_nova7_gen2_direct_percentage_and_status() {
        // Values 1..=4 remain direct percentages (not scaled by 25).
        let low = [0xB0, 0x03, 3, 0x03];
        assert_eq!(
            parse_nova7_gen2_b0(&low),
            Some(SteelSeriesReading::Online {
                percent: 3,
                charging: ChargingState::Discharging,
            })
        );

        let mid = [0xB0, 0x03, 82, 0x01];
        assert_eq!(
            parse_nova7_gen2_b0(&mid),
            Some(SteelSeriesReading::Online {
                percent: 82,
                charging: ChargingState::Charging,
            })
        );

        // Leading 0x00 Report ID shift.
        let shifted = [0x00, 0xB0, 0x03, 82, 0x02];
        assert_eq!(
            parse_steelseries_response(SteelSeriesProtocol::Nova7Gen2, &shifted),
            Some(SteelSeriesReading::Online {
                percent: 82,
                charging: ChargingState::Full,
            })
        );

        // data[1] == 0x02 must stay online when data[3] is active.
        let status_in_byte3 = [0xB0, 0x02, 55, 0x03];
        assert_eq!(
            parse_nova7_gen2_b0(&status_in_byte3),
            Some(SteelSeriesReading::Online {
                percent: 55,
                charging: ChargingState::Discharging,
            })
        );

        // data[3] == 0x00 means sleeping/offline.
        let sleeping = [0xB0, 0x03, 55, 0x00];
        assert_eq!(
            parse_nova7_gen2_b0(&sleeping),
            Some(SteelSeriesReading::Sleeping)
        );

        // Out-of-range percentage (> 100) means sleeping/invalid.
        let invalid = [0xB0, 0x03, 101, 0x03];
        assert_eq!(
            parse_nova7_gen2_b0(&invalid),
            Some(SteelSeriesReading::Sleeping)
        );
    }

    #[test]
    fn parses_nova3_wireless_via_nova5_protocol() {
        let nova3 = [0xB0, 0x03, 0x00, 74, 0x01];
        assert_eq!(
            parse_nova5_b0(&nova3),
            Some(SteelSeriesReading::Online {
                percent: 74,
                charging: ChargingState::Charging,
            })
        );
        assert_eq!(
            parse_steelseries_response(SteelSeriesProtocol::Nova5, &nova3),
            Some(SteelSeriesReading::Online {
                percent: 74,
                charging: ChargingState::Charging,
            })
        );
    }

    #[test]
    fn parses_gamebuds_dual_earbud_packets() {
        // Both buds active: left = 85%, right = 60% -> min = 60%.
        let both_active = [0xB0, 0x00, 0x00, 0x03, 0x03, 85, 60];
        assert_eq!(
            parse_gamebuds_b0(&both_active),
            Some(GamebudsReading::Online {
                left: Some(85),
                right: Some(60),
            })
        );
        assert_eq!(
            parse_steelseries_response(SteelSeriesProtocol::GameBuds, &both_active),
            Some(SteelSeriesReading::Online {
                percent: 60,
                charging: ChargingState::Discharging,
            })
        );

        // One bud docked (0x02 reporting 0%) must be ignored.
        let left_docked = [0xB0, 0x00, 0x00, 0x02, 0x03, 0, 78];
        assert_eq!(
            parse_gamebuds_b0(&left_docked),
            Some(GamebudsReading::Online {
                left: None,
                right: Some(78),
            })
        );
        assert_eq!(
            parse_steelseries_response(SteelSeriesProtocol::GameBuds, &left_docked),
            Some(SteelSeriesReading::Online {
                percent: 78,
                charging: ChargingState::Discharging,
            })
        );

        // Both buds docked -> Sleeping.
        let both_docked = [0xB0, 0x00, 0x00, 0x02, 0x02, 0, 0];
        assert_eq!(
            parse_gamebuds_b0(&both_docked),
            Some(GamebudsReading::Sleeping)
        );
        assert_eq!(
            parse_steelseries_response(SteelSeriesProtocol::GameBuds, &both_docked),
            Some(SteelSeriesReading::Sleeping)
        );

        // Leading 0x00 Report ID shift.
        let shifted = [0x00, 0xB0, 0x00, 0x00, 0x03, 0x02, 91, 0];
        assert_eq!(
            parse_gamebuds_b0(&shifted),
            Some(GamebudsReading::Online {
                left: Some(91),
                right: None,
            })
        );

        // Out-of-range (> 100) ignored / sleeping when no valid bud remains.
        let one_oob = [0xB0, 0x00, 0x00, 0x03, 0x03, 105, 64];
        assert_eq!(
            parse_gamebuds_b0(&one_oob),
            Some(GamebudsReading::Online {
                left: None,
                right: Some(64),
            })
        );
        let both_oob = [0xB0, 0x00, 0x00, 0x03, 0x03, 101, 255];
        assert_eq!(
            parse_gamebuds_b0(&both_oob),
            Some(GamebudsReading::Sleeping)
        );
    }

    #[test]
    fn parses_nova_pro_omni_responses() {
        // Online discharging (status 0x08, direct percentage 84%).
        let mut online = [0u8; 64];
        online[0] = 0x01;
        online[1] = 0xB0;
        online[6] = 84;
        online[15] = 0x08;
        assert_eq!(
            parse_nova_pro_omni_b0(&online),
            Some(SteelSeriesReading::Online {
                percent: 84,
                charging: ChargingState::Discharging,
            })
        );
        assert_eq!(
            parse_steelseries_response(SteelSeriesProtocol::NovaProOmni, &online),
            Some(SteelSeriesReading::Online {
                percent: 84,
                charging: ChargingState::Discharging,
            })
        );

        // Cable charging (status 0x02, 45%).
        let mut charging = online;
        charging[6] = 45;
        charging[15] = 0x02;
        assert_eq!(
            parse_nova_pro_omni_b0(&charging),
            Some(SteelSeriesReading::Online {
                percent: 45,
                charging: ChargingState::Charging,
            })
        );

        // Headset offline (status 0x01).
        let mut offline = online;
        offline[6] = 0;
        offline[15] = 0x01;
        assert_eq!(
            parse_nova_pro_omni_b0(&offline),
            Some(SteelSeriesReading::Sleeping)
        );

        // Out-of-range battery percentage (> 100).
        let mut invalid = online;
        invalid[6] = 101;
        assert_eq!(
            parse_nova_pro_omni_b0(&invalid),
            Some(SteelSeriesReading::Sleeping)
        );

        // Unsolicited report ID 0x07 must return None so read loop skips it.
        let mut unsolicited = [0u8; 64];
        unsolicited[0] = 0x07;
        unsolicited[1] = 0xB0;
        unsolicited[6] = 80;
        unsolicited[15] = 0x08;
        assert_eq!(parse_nova_pro_omni_b0(&unsolicited), None);

        // Short report (< 16 bytes) returns None.
        assert_eq!(parse_nova_pro_omni_b0(&online[..15]), None);
    }
}
