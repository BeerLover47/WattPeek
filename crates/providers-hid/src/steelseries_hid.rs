use crate::VendorPollStatus;
use battmon_core::{ChargingState, ConnectionKind, DeviceCategory};
use hidapi::{DeviceInfo, HidDevice};

pub const STEELSERIES_VENDOR_ID: u16 = 0x1038;

/// Protocol variant used by a SteelSeries wireless headset dongle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteelSeriesProtocol {
    Nova5,
    Nova7,
    NovaProWireless,
    Arctis7Plus,
    Arctis1,
    Arctis7,
    Arctis9,
    ArctisProWireless,
}

/// Static PID registry entry for a supported SteelSeries wireless headset.
#[derive(Debug, Clone, Copy)]
pub struct SteelSeriesModel {
    pub pid: u16,
    pub name: &'static str,
    pub protocol: SteelSeriesProtocol,
}

const STEELSERIES_MODELS: &[SteelSeriesModel] = &[
    // Arctis Nova 5 / 5X / 5P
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
    // Arctis Nova 7 / 7X / 7P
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
        pid: 0x2258,
        name: "SteelSeries Arctis Nova 7",
        protocol: SteelSeriesProtocol::Nova7,
    },
    // Arctis Nova Pro Wireless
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
        SteelSeriesProtocol::NovaProWireless => parse_nova_pro_b0(buf),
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
    if !is_steelseries_vendor_interface(info.usage_page()) {
        return VendorPollStatus::NotApplicable;
    }

    let reading = match model.protocol {
        SteelSeriesProtocol::Nova5
        | SteelSeriesProtocol::Nova7
        | SteelSeriesProtocol::Arctis7Plus => query_padded_report(dev, &[0x00, 0xB0], 65, |buf| {
            parse_steelseries_response(model.protocol, buf)
        }),
        SteelSeriesProtocol::NovaProWireless => {
            query_padded_report(dev, &[0x06, 0xB0], 64, parse_nova_pro_b0)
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
            0x2232, 0x2253, 0x2236, 0x2255, 0x2202, 0x2206, 0x220A, 0x220E, 0x2258, 0x12E0, 0x12E5,
            0x12AD, 0x1260, 0x1290, 0x1294, 0x12B3, 0x12C2, 0x2212, 0x2216,
        ] {
            assert!(
                find_steelseries_model(STEELSERIES_VENDOR_ID, pid).is_some(),
                "missing pid 0x{pid:04x}"
            );
        }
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
}
