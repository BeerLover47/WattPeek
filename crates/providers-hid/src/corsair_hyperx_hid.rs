use crate::VendorPollStatus;
use battmon_core::{ChargingState, ConnectionKind, DeviceCategory};
use hidapi::{DeviceInfo, HidDevice};

pub const CORSAIR_VENDOR_ID: u16 = 0x1B1C;
pub const HYPERX_KINGSTON_VENDOR_ID: u16 = 0x0951;
pub const HYPERX_HP_VENDOR_ID: u16 = 0x03F0;

/// Protocol variant used by a Corsair or HyperX wireless headset dongle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadsetProtocol {
    CorsairVoid,
    CorsairBragi,
    HyperXCloudFlight,
    HyperXCloud2Wireless,
    HyperXCloudAlphaWireless,
}

/// Static VID/PID registry entry for supported Corsair and HyperX wireless headsets.
#[derive(Debug, Clone, Copy)]
pub struct HeadsetModel {
    pub vid: u16,
    pub pid: u16,
    pub name: &'static str,
    pub protocol: HeadsetProtocol,
    pub source: &'static str,
    pub id_prefix: &'static str,
}

const HEADSET_MODELS: &[HeadsetModel] = &[
    // Corsair VOID / HS70 wireless series
    HeadsetModel {
        vid: CORSAIR_VENDOR_ID,
        pid: 0x0A14,
        name: "Corsair VOID Wireless",
        protocol: HeadsetProtocol::CorsairVoid,
        source: "hid-corsair",
        id_prefix: "corsair",
    },
    HeadsetModel {
        vid: CORSAIR_VENDOR_ID,
        pid: 0x0A16,
        name: "Corsair VOID RGB Wireless",
        protocol: HeadsetProtocol::CorsairVoid,
        source: "hid-corsair",
        id_prefix: "corsair",
    },
    HeadsetModel {
        vid: CORSAIR_VENDOR_ID,
        pid: 0x0A1A,
        name: "Corsair VOID PRO Wireless",
        protocol: HeadsetProtocol::CorsairVoid,
        source: "hid-corsair",
        id_prefix: "corsair",
    },
    HeadsetModel {
        vid: CORSAIR_VENDOR_ID,
        pid: 0x0A1C,
        name: "Corsair VOID PRO Wireless SE",
        protocol: HeadsetProtocol::CorsairVoid,
        source: "hid-corsair",
        id_prefix: "corsair",
    },
    HeadsetModel {
        vid: CORSAIR_VENDOR_ID,
        pid: 0x0A38,
        name: "Corsair HS70 Wireless",
        protocol: HeadsetProtocol::CorsairVoid,
        source: "hid-corsair",
        id_prefix: "corsair",
    },
    HeadsetModel {
        vid: CORSAIR_VENDOR_ID,
        pid: 0x0A4F,
        name: "Corsair HS70 PRO Wireless",
        protocol: HeadsetProtocol::CorsairVoid,
        source: "hid-corsair",
        id_prefix: "corsair",
    },
    HeadsetModel {
        vid: CORSAIR_VENDOR_ID,
        pid: 0x0A55,
        name: "Corsair VOID RGB ELITE Wireless",
        protocol: HeadsetProtocol::CorsairVoid,
        source: "hid-corsair",
        id_prefix: "corsair",
    },
    HeadsetModel {
        vid: CORSAIR_VENDOR_ID,
        pid: 0x0A56,
        name: "Corsair VOID ELITE Wireless",
        protocol: HeadsetProtocol::CorsairVoid,
        source: "hid-corsair",
        id_prefix: "corsair",
    },
    // Corsair Bragi (Virtuoso / HS80 / HS55 / HS65 wireless)
    HeadsetModel {
        vid: CORSAIR_VENDOR_ID,
        pid: 0x0A3E,
        name: "Corsair Virtuoso RGB Wireless",
        protocol: HeadsetProtocol::CorsairBragi,
        source: "hid-corsair",
        id_prefix: "corsair",
    },
    HeadsetModel {
        vid: CORSAIR_VENDOR_ID,
        pid: 0x0A40,
        name: "Corsair Virtuoso RGB Wireless SE",
        protocol: HeadsetProtocol::CorsairBragi,
        source: "hid-corsair",
        id_prefix: "corsair",
    },
    HeadsetModel {
        vid: CORSAIR_VENDOR_ID,
        pid: 0x0A42,
        name: "Corsair Virtuoso RGB Wireless",
        protocol: HeadsetProtocol::CorsairBragi,
        source: "hid-corsair",
        id_prefix: "corsair",
    },
    HeadsetModel {
        vid: CORSAIR_VENDOR_ID,
        pid: 0x0A5C,
        name: "Corsair Virtuoso RGB Wireless XT",
        protocol: HeadsetProtocol::CorsairBragi,
        source: "hid-corsair",
        id_prefix: "corsair",
    },
    HeadsetModel {
        vid: CORSAIR_VENDOR_ID,
        pid: 0x0A64,
        name: "Corsair Virtuoso RGB Wireless XT",
        protocol: HeadsetProtocol::CorsairBragi,
        source: "hid-corsair",
        id_prefix: "corsair",
    },
    HeadsetModel {
        vid: CORSAIR_VENDOR_ID,
        pid: 0x0A6B,
        name: "Corsair HS80 RGB Wireless",
        protocol: HeadsetProtocol::CorsairBragi,
        source: "hid-corsair",
        id_prefix: "corsair",
    },
    HeadsetModel {
        vid: CORSAIR_VENDOR_ID,
        pid: 0x0A6E,
        name: "Corsair HS80 RGB Wireless",
        protocol: HeadsetProtocol::CorsairBragi,
        source: "hid-corsair",
        id_prefix: "corsair",
    },
    HeadsetModel {
        vid: CORSAIR_VENDOR_ID,
        pid: 0x0A73,
        name: "Corsair HS80 MAX Wireless",
        protocol: HeadsetProtocol::CorsairBragi,
        source: "hid-corsair",
        id_prefix: "corsair",
    },
    HeadsetModel {
        vid: CORSAIR_VENDOR_ID,
        pid: 0x0A75,
        name: "Corsair HS55 Wireless",
        protocol: HeadsetProtocol::CorsairBragi,
        source: "hid-corsair",
        id_prefix: "corsair",
    },
    HeadsetModel {
        vid: CORSAIR_VENDOR_ID,
        pid: 0x0A97,
        name: "Corsair HS65 Wireless",
        protocol: HeadsetProtocol::CorsairBragi,
        source: "hid-corsair",
        id_prefix: "corsair",
    },
    // HyperX Cloud Flight / Cloud Flight S
    HeadsetModel {
        vid: HYPERX_KINGSTON_VENDOR_ID,
        pid: 0x16C4,
        name: "HyperX Cloud Flight Wireless",
        protocol: HeadsetProtocol::HyperXCloudFlight,
        source: "hid-hyperx",
        id_prefix: "hyperx",
    },
    HeadsetModel {
        vid: HYPERX_KINGSTON_VENDOR_ID,
        pid: 0x16C5,
        name: "HyperX Cloud Flight Wireless",
        protocol: HeadsetProtocol::HyperXCloudFlight,
        source: "hid-hyperx",
        id_prefix: "hyperx",
    },
    HeadsetModel {
        vid: HYPERX_KINGSTON_VENDOR_ID,
        pid: 0x1723,
        name: "HyperX Cloud Flight S",
        protocol: HeadsetProtocol::HyperXCloud2Wireless,
        source: "hid-hyperx",
        id_prefix: "hyperx",
    },
    // HyperX Cloud II Wireless (Kingston & HP)
    HeadsetModel {
        vid: HYPERX_KINGSTON_VENDOR_ID,
        pid: 0x1718,
        name: "HyperX Cloud II Wireless",
        protocol: HeadsetProtocol::HyperXCloud2Wireless,
        source: "hid-hyperx",
        id_prefix: "hyperx",
    },
    HeadsetModel {
        vid: HYPERX_HP_VENDOR_ID,
        pid: 0x018B,
        name: "HyperX Cloud II Wireless",
        protocol: HeadsetProtocol::HyperXCloud2Wireless,
        source: "hid-hyperx",
        id_prefix: "hyperx",
    },
    HeadsetModel {
        vid: HYPERX_HP_VENDOR_ID,
        pid: 0x0696,
        name: "HyperX Cloud II Core Wireless",
        protocol: HeadsetProtocol::HyperXCloud2Wireless,
        source: "hid-hyperx",
        id_prefix: "hyperx",
    },
    // HyperX Cloud Alpha Wireless
    HeadsetModel {
        vid: HYPERX_HP_VENDOR_ID,
        pid: 0x098D,
        name: "HyperX Cloud Alpha Wireless",
        protocol: HeadsetProtocol::HyperXCloudAlphaWireless,
        source: "hid-hyperx",
        id_prefix: "hyperx",
    },
];

/// Parsed headset status from Corsair / HyperX HID responses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadsetReading {
    Online {
        percent: u8,
        charging: ChargingState,
    },
    Sleeping,
}

/// Looks up a Corsair or HyperX wireless headset model by `(vid, pid)`.
pub fn find_headset_model(vid: u16, pid: u16) -> Option<&'static HeadsetModel> {
    HEADSET_MODELS.iter().find(|m| m.vid == vid && m.pid == pid)
}

/// Returns true if `usage_page` is a vendor HID interface (`0xFF00..=0xFFFF`, or `0` on Linux).
pub fn is_vendor_interface(usage_page: u16) -> bool {
    usage_page >= 0xFF00 || (cfg!(target_os = "linux") && usage_page == 0)
}

/// Parses Corsair VOID / HS70 `[0xC9, 0x64]` battery response.
pub fn parse_corsair_void(buf: &[u8]) -> Option<HeadsetReading> {
    let data = if buf.first() == Some(&0xC9) && buf.len() > 1 {
        &buf[1..]
    } else {
        buf
    };
    if data.len() < 5 || data[0] != 0x64 {
        return None;
    }
    let charging = match data[4] {
        0 => return Some(HeadsetReading::Sleeping),
        1 => ChargingState::Discharging,
        4 => ChargingState::Charging,
        5 => ChargingState::Full,
        _ => ChargingState::Unknown,
    };
    let percent = data[2] & 0x7F;
    if percent > 100 {
        return Some(HeadsetReading::Sleeping);
    }
    Some(HeadsetReading::Online { percent, charging })
}

/// Parses a Corsair Bragi `GET_PROPERTY` (`0x02`) response, returning raw `u16` property value.
pub fn parse_corsair_bragi_property(buf: &[u8]) -> Option<Result<u16, ()>> {
    let data = if buf.len() >= 6 && buf[0] == 0x00 && buf[1] != 0x02 && buf[2] == 0x02 {
        &buf[1..]
    } else if buf.len() >= 5 && buf[1] == 0x02 {
        buf
    } else {
        return None;
    };

    if data[2] != 0x00 {
        // Error code (e.g. disconnected / sleeping subdevice)
        return Some(Err(()));
    }
    Some(Ok(u16::from_le_bytes([data[3], data[4]])))
}

/// Parses HyperX Cloud Flight (`0x21, 0xFF, ...`) response.
pub fn parse_hyperx_cloud_flight(buf: &[u8]) -> Option<HeadsetReading> {
    if buf.len() < 5 || buf[0] != 0x21 || buf[1] != 0xFF {
        return None;
    }
    let raw = buf[4];
    match buf[3] {
        0x11 => Some(HeadsetReading::Online {
            percent: 100,
            charging: ChargingState::Full,
        }),
        0x10 => {
            let percent = if raw <= 20 {
                (raw * 5).min(100)
            } else if raw <= 100 {
                raw
            } else {
                (((raw.saturating_sub(140) as f32) / 95.0) * 100.0)
                    .round()
                    .clamp(0.0, 100.0) as u8
            };
            Some(HeadsetReading::Online {
                percent,
                charging: ChargingState::Charging,
            })
        }
        0x0F => {
            if raw == 0 {
                return Some(HeadsetReading::Sleeping);
            }
            let percent = if raw <= 100 {
                raw
            } else {
                (((raw.saturating_sub(140) as f32) / 95.0) * 100.0)
                    .round()
                    .clamp(0.0, 100.0) as u8
            };
            Some(HeadsetReading::Online {
                percent,
                charging: ChargingState::Discharging,
            })
        }
        _ => Some(HeadsetReading::Sleeping),
    }
}

/// Parses HyperX Cloud II Wireless / Flight S (`0x06, 0xFF, 0xBB, ...`) response.
pub fn parse_hyperx_cloud2_wireless(buf: &[u8]) -> Option<HeadsetReading> {
    if buf.len() < 9 || buf[0] != 0x06 || buf[1] != 0xFF || buf[2] != 0xBB {
        return None;
    }
    let percent = buf[7];
    if percent == 0 || percent > 100 {
        return Some(HeadsetReading::Sleeping);
    }
    let charging = if buf[4] == 0x01 || buf[8] == 0x01 {
        if percent >= 100 {
            ChargingState::Full
        } else {
            ChargingState::Charging
        }
    } else {
        ChargingState::Discharging
    };
    Some(HeadsetReading::Online { percent, charging })
}

/// Parses HyperX Cloud Alpha Wireless (`0x21, 0xBB, 0x0B` / `0x0C`) responses.
pub fn parse_hyperx_cloud_alpha_battery(buf: &[u8]) -> Option<u8> {
    if buf.len() < 4 || buf[0] != 0x21 || buf[1] != 0xBB || buf[2] != 0x0B {
        return None;
    }
    let pct = buf[3];
    if pct == 0 || pct > 100 {
        None
    } else {
        Some(pct)
    }
}

pub fn parse_hyperx_cloud_alpha_charging(buf: &[u8]) -> Option<ChargingState> {
    if buf.len() < 4 || buf[0] != 0x21 || buf[1] != 0xBB || buf[2] != 0x0C {
        return None;
    }
    Some(if buf[3] == 0x01 {
        ChargingState::Charging
    } else {
        ChargingState::Discharging
    })
}

fn exchange_packet<T>(
    dev: &HidDevice,
    prefix: &[u8],
    len: usize,
    parser: impl Fn(&[u8]) -> Option<T>,
) -> Option<T> {
    crate::write_and_read_matching(dev, prefix, len, 160, 5, parser)
}

fn query_corsair_bragi(dev: &HidDevice) -> Option<HeadsetReading> {
    for subdev in [0x01u8, 0x00u8] {
        let Some(lvl_res) = exchange_packet(
            dev,
            &[0x00, 0x08, subdev, 0x02, 0x0F],
            65,
            parse_corsair_bragi_property,
        ) else {
            continue;
        };
        let Ok(permille) = lvl_res else {
            return Some(HeadsetReading::Sleeping);
        };
        if permille > 1000 {
            return Some(HeadsetReading::Sleeping);
        }
        let percent = ((permille as f32 / 10.0).round() as u8).min(100);
        let charging = match exchange_packet(
            dev,
            &[0x00, 0x08, subdev, 0x02, 0x10],
            65,
            parse_corsair_bragi_property,
        ) {
            Some(Ok(0)) => return Some(HeadsetReading::Sleeping),
            Some(Ok(1)) => ChargingState::Discharging,
            Some(Ok(2)) => ChargingState::Charging,
            Some(Ok(3)) => ChargingState::Full,
            _ => ChargingState::Unknown,
        };
        return Some(HeadsetReading::Online { percent, charging });
    }
    None
}

fn query_hyperx_alpha(dev: &HidDevice) -> Option<HeadsetReading> {
    let mut pkt = [0u8; 64];
    pkt[0] = 0x21;
    pkt[1] = 0xBB;
    pkt[2] = 0x0B;
    if dev.write(&pkt).is_err() {
        return None;
    }

    let mut percent = None;
    for _ in 0..5 {
        let mut buf = [0u8; 64];
        let Ok(n) = dev.read_timeout(&mut buf, 160) else {
            break;
        };
        if n == 0 {
            break;
        }
        if buf.len() >= 4 && buf[0] == 0x21 && buf[1] == 0xBB && buf[2] == 0x0B {
            percent = parse_hyperx_cloud_alpha_battery(&buf[..n]);
            if percent.is_none() {
                return Some(HeadsetReading::Sleeping);
            }
            break;
        }
    }

    let percent = percent?;
    let charging = exchange_packet(
        dev,
        &[0x21, 0xBB, 0x0C],
        64,
        parse_hyperx_cloud_alpha_charging,
    )
    .unwrap_or(ChargingState::Unknown);
    Some(HeadsetReading::Online { percent, charging })
}

/// Polls a Corsair or HyperX wireless headset dongle vendor interface.
pub fn poll_corsair_hyperx_with_status(
    dev: &HidDevice,
    info: &DeviceInfo,
    now: u64,
) -> VendorPollStatus {
    let vid = info.vendor_id();
    let pid = info.product_id();
    let Some(model) = find_headset_model(vid, pid) else {
        return VendorPollStatus::NotApplicable;
    };
    if !is_vendor_interface(info.usage_page()) {
        return VendorPollStatus::NotApplicable;
    }

    let reading = match model.protocol {
        HeadsetProtocol::CorsairVoid => exchange_packet(dev, &[0xC9, 0x64], 64, parse_corsair_void),
        HeadsetProtocol::CorsairBragi => query_corsair_bragi(dev),
        HeadsetProtocol::HyperXCloudFlight => {
            exchange_packet(dev, &[0x21, 0xFF, 0x05], 64, parse_hyperx_cloud_flight)
        }
        HeadsetProtocol::HyperXCloud2Wireless => exchange_packet(
            dev,
            &[0x06, 0xFF, 0xBB, 0x02],
            64,
            parse_hyperx_cloud2_wireless,
        ),
        HeadsetProtocol::HyperXCloudAlphaWireless => query_hyperx_alpha(dev),
    };

    match reading {
        Some(HeadsetReading::Online { percent, charging }) => {
            let serial = crate::device_serial_or_vid_pid(info);
            let raw_name =
                crate::clean_product_name(info).unwrap_or_else(|| model.name.to_string());
            VendorPollStatus::Matched(vec![crate::build_hid_device(
                format!("{}:{pid:04x}:{serial}", model.id_prefix),
                Some(raw_name),
                DeviceCategory::Headphones,
                ConnectionKind::UsbDongle,
                percent,
                charging,
                None,
                model.source,
                now,
            )])
        }
        Some(HeadsetReading::Sleeping) | None => {
            VendorPollStatus::Sleeping(format!("{} headset powered off or sleeping", model.name))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_corsair_and_hyperx_registry_models() {
        assert_eq!(
            find_headset_model(CORSAIR_VENDOR_ID, 0x0A55).map(|m| m.protocol),
            Some(HeadsetProtocol::CorsairVoid)
        );
        assert_eq!(
            find_headset_model(CORSAIR_VENDOR_ID, 0x0A6B).map(|m| m.protocol),
            Some(HeadsetProtocol::CorsairBragi)
        );
        assert_eq!(
            find_headset_model(HYPERX_KINGSTON_VENDOR_ID, 0x16C4).map(|m| m.protocol),
            Some(HeadsetProtocol::HyperXCloudFlight)
        );
        assert_eq!(
            find_headset_model(HYPERX_KINGSTON_VENDOR_ID, 0x1718).map(|m| m.protocol),
            Some(HeadsetProtocol::HyperXCloud2Wireless)
        );
        assert_eq!(
            find_headset_model(HYPERX_HP_VENDOR_ID, 0x098D).map(|m| m.protocol),
            Some(HeadsetProtocol::HyperXCloudAlphaWireless)
        );
    }

    #[test]
    fn parses_corsair_void_and_bragi_packets() {
        assert_eq!(
            parse_corsair_void(&[0x64, 0x00, 82, 0x00, 0x01]),
            Some(HeadsetReading::Online {
                percent: 82,
                charging: ChargingState::Discharging,
            })
        );
        assert_eq!(
            parse_corsair_void(&[0xC9, 0x64, 0x00, 0x80 | 64, 0x00, 0x04]),
            Some(HeadsetReading::Online {
                percent: 64,
                charging: ChargingState::Charging,
            })
        );
        assert_eq!(
            parse_corsair_void(&[0x64, 0x00, 0, 0x00, 0x00]),
            Some(HeadsetReading::Sleeping)
        );

        let permille = 785u16.to_le_bytes();
        assert_eq!(
            parse_corsair_bragi_property(&[0x00, 0x02, 0x00, permille[0], permille[1], 0x00]),
            Some(Ok(785))
        );
        assert_eq!(
            parse_corsair_bragi_property(&[0x00, 0x00, 0x02, 0x05, 0x00, 0x00]),
            Some(Err(()))
        );
    }

    #[test]
    fn parses_hyperx_cloud_flight_cloud2_and_alpha() {
        assert_eq!(
            parse_hyperx_cloud_flight(&[0x21, 0xFF, 0x05, 0x0F, 73]),
            Some(HeadsetReading::Online {
                percent: 73,
                charging: ChargingState::Discharging,
            })
        );
        assert_eq!(
            parse_hyperx_cloud_flight(&[0x21, 0xFF, 0x05, 0x00, 0x00]),
            Some(HeadsetReading::Sleeping)
        );

        let mut c2 = [0u8; 10];
        c2[0] = 0x06;
        c2[1] = 0xFF;
        c2[2] = 0xBB;
        c2[3] = 0x02;
        c2[7] = 91;
        c2[8] = 0x01;
        assert_eq!(
            parse_hyperx_cloud2_wireless(&c2),
            Some(HeadsetReading::Online {
                percent: 91,
                charging: ChargingState::Charging,
            })
        );

        c2[7] = 0;
        assert_eq!(
            parse_hyperx_cloud2_wireless(&c2),
            Some(HeadsetReading::Sleeping)
        );

        assert_eq!(
            parse_hyperx_cloud_alpha_battery(&[0x21, 0xBB, 0x0B, 88]),
            Some(88)
        );
        assert_eq!(
            parse_hyperx_cloud_alpha_battery(&[0x21, 0xBB, 0x0B, 0]),
            None
        );
        assert_eq!(
            parse_hyperx_cloud_alpha_charging(&[0x21, 0xBB, 0x0C, 0x01]),
            Some(ChargingState::Charging)
        );
    }
}
