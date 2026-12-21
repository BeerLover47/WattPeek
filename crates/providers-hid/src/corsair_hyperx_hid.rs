use crate::hid_report_battery::ReportDescriptorInfo;
use crate::VendorPollStatus;
use battmon_core::{ChargingState, ConnectionKind, DeviceCategory};
use hidapi::{DeviceInfo, HidDevice};

pub const CORSAIR_VENDOR_ID: u16 = 0x1B1C;
pub const HYPERX_KINGSTON_VENDOR_ID: u16 = 0x0951;
pub const HYPERX_HP_VENDOR_ID: u16 = 0x03F0;

/// Protocol variant used by a Corsair or HyperX wireless headset or mouse dongle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadsetProtocol {
    CorsairVoid,
    CorsairBragi,
    CorsairVoidV2W,
    HyperXCloudFlight,
    HyperXCloud2Wireless,
    HyperXCloudAlphaWireless,
    HyperXCloud3SWireless,
    HyperXCloudAlpha2Wireless,
    HyperXUniversalMouse,
    HyperXNgenuity2,
    HyperXCloudStingerCore,
}

/// Static VID/PID registry entry for supported Corsair and HyperX wireless headsets and mice.
#[derive(Debug, Clone, Copy)]
pub struct HeadsetModel {
    pub vid: u16,
    pub pid: u16,
    pub name: &'static str,
    pub protocol: HeadsetProtocol,
    pub category: DeviceCategory,
    pub connection: ConnectionKind,
    pub source: &'static str,
    pub id_prefix: &'static str,
}

const fn headset(
    vid: u16,
    pid: u16,
    name: &'static str,
    protocol: HeadsetProtocol,
    source: &'static str,
    id_prefix: &'static str,
) -> HeadsetModel {
    HeadsetModel {
        vid,
        pid,
        name,
        protocol,
        category: DeviceCategory::Headphones,
        connection: ConnectionKind::UsbDongle,
        source,
        id_prefix,
    }
}

const fn hyperx_mouse(
    vid: u16,
    pid: u16,
    name: &'static str,
    protocol: HeadsetProtocol,
    connection: ConnectionKind,
) -> HeadsetModel {
    HeadsetModel {
        vid,
        pid,
        name,
        protocol,
        category: DeviceCategory::Mouse,
        connection,
        source: "hid-hyperx",
        id_prefix: "hyperx",
    }
}

const HEADSET_MODELS: &[HeadsetModel] = &[
    // Corsair VOID / HS70 wireless series
    headset(
        CORSAIR_VENDOR_ID,
        0x0A14,
        "Corsair VOID Wireless",
        HeadsetProtocol::CorsairVoid,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x0A16,
        "Corsair VOID RGB Wireless",
        HeadsetProtocol::CorsairVoid,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x0A1A,
        "Corsair VOID PRO Wireless",
        HeadsetProtocol::CorsairVoid,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x0A1C,
        "Corsair VOID PRO Wireless SE",
        HeadsetProtocol::CorsairVoid,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x0A38,
        "Corsair HS70 Wireless",
        HeadsetProtocol::CorsairVoid,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x0A4F,
        "Corsair HS70 PRO Wireless",
        HeadsetProtocol::CorsairVoid,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x0A55,
        "Corsair VOID RGB ELITE Wireless",
        HeadsetProtocol::CorsairVoid,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x0A56,
        "Corsair VOID ELITE Wireless",
        HeadsetProtocol::CorsairVoid,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x1B27,
        "Corsair VOID Wireless",
        HeadsetProtocol::CorsairVoid,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x0A17,
        "Corsair VOID Wireless",
        HeadsetProtocol::CorsairVoid,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x0A1D,
        "Corsair VOID PRO Wireless",
        HeadsetProtocol::CorsairVoid,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x1B2A,
        "Corsair VOID Wireless",
        HeadsetProtocol::CorsairVoid,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x1B23,
        "Corsair VOID Wireless",
        HeadsetProtocol::CorsairVoid,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x1B29,
        "Corsair VOID Wireless",
        HeadsetProtocol::CorsairVoid,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x0A51,
        "Corsair VOID ELITE Wireless",
        HeadsetProtocol::CorsairVoid,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x0A52,
        "Corsair VOID ELITE Wireless",
        HeadsetProtocol::CorsairVoid,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x0A2B,
        "Corsair VOID Wireless",
        HeadsetProtocol::CorsairVoid,
        "hid-corsair",
        "corsair",
    ),
    // Corsair Bragi (Virtuoso / HS80 / HS55 / HS65 wireless)
    headset(
        CORSAIR_VENDOR_ID,
        0x0A3E,
        "Corsair Virtuoso RGB Wireless",
        HeadsetProtocol::CorsairBragi,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x0A40,
        "Corsair Virtuoso RGB Wireless SE",
        HeadsetProtocol::CorsairBragi,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x0A42,
        "Corsair Virtuoso RGB Wireless",
        HeadsetProtocol::CorsairBragi,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x0A5C,
        "Corsair Virtuoso RGB Wireless XT",
        HeadsetProtocol::CorsairBragi,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x0A64,
        "Corsair Virtuoso RGB Wireless XT",
        HeadsetProtocol::CorsairBragi,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x0A6B,
        "Corsair HS80 RGB Wireless",
        HeadsetProtocol::CorsairBragi,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x0A6E,
        "Corsair HS80 RGB Wireless",
        HeadsetProtocol::CorsairBragi,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x0A73,
        "Corsair HS80 MAX Wireless",
        HeadsetProtocol::CorsairBragi,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x0A75,
        "Corsair HS55 Wireless",
        HeadsetProtocol::CorsairBragi,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x0A97,
        "Corsair HS65 / HS80 MAX Wireless",
        HeadsetProtocol::CorsairBragi,
        "hid-corsair",
        "corsair",
    ),
    // Corsair Wireless V2 (VOID Wireless V2 / Virtuoso MAX)
    headset(
        CORSAIR_VENDOR_ID,
        0x2A08,
        "Corsair VOID Wireless V2",
        HeadsetProtocol::CorsairVoidV2W,
        "hid-corsair",
        "corsair",
    ),
    headset(
        CORSAIR_VENDOR_ID,
        0x2A02,
        "Corsair Virtuoso MAX Wireless",
        HeadsetProtocol::CorsairVoidV2W,
        "hid-corsair",
        "corsair",
    ),
    // HyperX Cloud Flight / Cloud Flight S
    headset(
        HYPERX_KINGSTON_VENDOR_ID,
        0x16C4,
        "HyperX Cloud Flight Wireless",
        HeadsetProtocol::HyperXCloudFlight,
        "hid-hyperx",
        "hyperx",
    ),
    headset(
        HYPERX_KINGSTON_VENDOR_ID,
        0x16C5,
        "HyperX Cloud Flight Wireless",
        HeadsetProtocol::HyperXCloudFlight,
        "hid-hyperx",
        "hyperx",
    ),
    headset(
        HYPERX_KINGSTON_VENDOR_ID,
        0x1723,
        "HyperX Cloud Flight S",
        HeadsetProtocol::HyperXCloud2Wireless,
        "hid-hyperx",
        "hyperx",
    ),
    // HyperX Cloud II Wireless (Kingston & HP)
    headset(
        HYPERX_KINGSTON_VENDOR_ID,
        0x1718,
        "HyperX Cloud II Wireless",
        HeadsetProtocol::HyperXCloud2Wireless,
        "hid-hyperx",
        "hyperx",
    ),
    headset(
        HYPERX_HP_VENDOR_ID,
        0x018B,
        "HyperX Cloud II Wireless",
        HeadsetProtocol::HyperXCloud2Wireless,
        "hid-hyperx",
        "hyperx",
    ),
    headset(
        HYPERX_HP_VENDOR_ID,
        0x0696,
        "HyperX Cloud II Core Wireless",
        HeadsetProtocol::HyperXCloud2Wireless,
        "hid-hyperx",
        "hyperx",
    ),
    // HyperX Cloud Alpha Wireless
    headset(
        HYPERX_HP_VENDOR_ID,
        0x098D,
        "HyperX Cloud Alpha Wireless",
        HeadsetProtocol::HyperXCloudAlphaWireless,
        "hid-hyperx",
        "hyperx",
    ),
    // HyperX Cloud III S Wireless
    headset(
        HYPERX_HP_VENDOR_ID,
        0x02CC,
        "HyperX Cloud III S Wireless",
        HeadsetProtocol::HyperXCloud3SWireless,
        "hid-hyperx",
        "hyperx",
    ),
    headset(
        HYPERX_HP_VENDOR_ID,
        0x06BE,
        "HyperX Cloud III S Wireless",
        HeadsetProtocol::HyperXCloud3SWireless,
        "hid-hyperx",
        "hyperx",
    ),
    // HyperX Cloud Alpha 2 Wireless
    headset(
        HYPERX_HP_VENDOR_ID,
        0x08BE,
        "HyperX Cloud Alpha 2 Wireless",
        HeadsetProtocol::HyperXCloudAlpha2Wireless,
        "hid-hyperx",
        "hyperx",
    ),
    // HyperX Cloud Stinger Core / Cloud Core Wireless (Feature 0xFF)
    headset(
        HYPERX_HP_VENDOR_ID,
        0x0A93,
        "HyperX Cloud Stinger Core Wireless",
        HeadsetProtocol::HyperXCloudStingerCore,
        "hid-hyperx",
        "hyperx",
    ),
    headset(
        HYPERX_HP_VENDOR_ID,
        0x0A8E,
        "HyperX Cloud Core Wireless",
        HeadsetProtocol::HyperXCloudStingerCore,
        "hid-hyperx",
        "hyperx",
    ),
    headset(
        HYPERX_KINGSTON_VENDOR_ID,
        0x1713,
        "HyperX Cloud Stinger Core Wireless",
        HeadsetProtocol::HyperXCloudStingerCore,
        "hid-hyperx",
        "hyperx",
    ),
    // HyperX NGENUITY Universal Wireless Mice (Pulsefire Haste 2 series)
    hyperx_mouse(
        HYPERX_HP_VENDOR_ID,
        0x0F98,
        "HyperX Pulsefire Haste 2 Wireless",
        HeadsetProtocol::HyperXUniversalMouse,
        ConnectionKind::UsbDongle,
    ),
    hyperx_mouse(
        HYPERX_HP_VENDOR_ID,
        0x0D97,
        "HyperX Pulsefire Haste 2 Wireless",
        HeadsetProtocol::HyperXUniversalMouse,
        ConnectionKind::WiredUsb,
    ),
    hyperx_mouse(
        HYPERX_HP_VENDOR_ID,
        0x0AB5,
        "HyperX Pulsefire Haste 2 Core Wireless",
        HeadsetProtocol::HyperXUniversalMouse,
        ConnectionKind::UsbDongle,
    ),
    hyperx_mouse(
        HYPERX_HP_VENDOR_ID,
        0x0DA0,
        "HyperX Pulsefire Haste 2 Mini Wireless",
        HeadsetProtocol::HyperXUniversalMouse,
        ConnectionKind::UsbDongle,
    ),
    // HyperX NGENUITY2 Wireless Mice (Pulsefire Haste Wireless / Dart)
    hyperx_mouse(
        HYPERX_HP_VENDOR_ID,
        0x028E,
        "HyperX Pulsefire Haste Wireless",
        HeadsetProtocol::HyperXNgenuity2,
        ConnectionKind::UsbDongle,
    ),
    hyperx_mouse(
        HYPERX_HP_VENDOR_ID,
        0x048E,
        "HyperX Pulsefire Haste Wireless",
        HeadsetProtocol::HyperXNgenuity2,
        ConnectionKind::WiredUsb,
    ),
    hyperx_mouse(
        HYPERX_KINGSTON_VENDOR_ID,
        0x16E1,
        "HyperX Pulsefire Dart",
        HeadsetProtocol::HyperXNgenuity2,
        ConnectionKind::UsbDongle,
    ),
];

/// Parsed headset status from Corsair / HyperX HID responses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadsetReading {
    Online {
        percent: u8,
        charging: ChargingState,
        voltage_mv: Option<u16>,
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

/// Returns true if the HID interface matches the expected usage page, usage, and interface number
/// for the given headset protocol.
pub fn matches_protocol_interface(
    protocol: HeadsetProtocol,
    usage_page: u16,
    usage: u16,
    interface_number: i32,
) -> bool {
    match protocol {
        HeadsetProtocol::HyperXCloud3SWireless => {
            (usage_page == 0x01C0 && (usage == 0x0001 || usage == 0))
                || (cfg!(target_os = "linux")
                    && usage_page == 0
                    && (interface_number == 3 || interface_number < 0))
        }
        HeadsetProtocol::HyperXCloudAlpha2Wireless => {
            (usage_page == 0xFF13 && (usage == 0xFF00 || usage == 0))
                || (cfg!(target_os = "linux")
                    && usage_page == 0
                    && (interface_number == 2 || interface_number < 0))
        }
        HeadsetProtocol::HyperXUniversalMouse => {
            matches!(usage_page, 0xFF00 | 0xFF13 | 0xFF90)
                || (cfg!(target_os = "linux")
                    && usage_page == 0
                    && (interface_number == 2 || interface_number < 0))
        }
        HeadsetProtocol::HyperXNgenuity2 => {
            (usage_page == 0xFF00
                && (usage == 0x0001 || usage == 0)
                && (interface_number == 2 || interface_number < 0))
                || (cfg!(target_os = "linux")
                    && usage_page == 0
                    && (interface_number == 2 || interface_number < 0))
        }
        HeadsetProtocol::HyperXCloudStingerCore => {
            (usage_page == 0xFF00
                && (usage == 0x0001 || usage == 0)
                && (interface_number == 3 || interface_number < 0))
                || (cfg!(target_os = "linux")
                    && usage_page == 0
                    && (interface_number == 3 || interface_number < 0))
        }
        HeadsetProtocol::CorsairVoidV2W => {
            is_vendor_interface(usage_page) && (interface_number == 4 || interface_number < 0)
        }
        _ => is_vendor_interface(usage_page),
    }
}

/// Returns true if a HID report descriptor exposes 64-byte Input and Output reports
/// (63+ payload bytes for numbered reports) required by HyperX Universal wireless mice.
pub fn is_hyperx_universal_mouse_reports(desc: &ReportDescriptorInfo) -> bool {
    desc.max_input_bytes() >= 63 && desc.max_output_bytes() >= 63
}

/// Returns true if a HID report descriptor exposes a 64-byte Feature report
/// (63+ payload bytes for Report ID `0xFF`) required by HyperX Cloud Stinger Core Wireless.
pub fn is_hyperx_stinger_reports(desc: &ReportDescriptorInfo) -> bool {
    desc.max_feature_bytes() >= 63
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
        1 | 2 => ChargingState::Discharging,
        4 => ChargingState::Charging,
        5 => ChargingState::Full,
        _ => ChargingState::Unknown,
    };
    let percent = data[2] & 0x7F;
    if percent > 100 {
        return Some(HeadsetReading::Sleeping);
    }
    Some(HeadsetReading::Online {
        percent,
        charging,
        voltage_mv: None,
    })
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

const CORSAIR_V2W_RECEIVER_EP: u8 = 0x08;
const CORSAIR_V2W_HEADSET_EP: u8 = 0x09;
const CORSAIR_V2W_WRITE_LEN: usize = 65;
const CORSAIR_V2W_READ_LEN: usize = 64;

/// Parses a Corsair Wireless V2 battery level reply (raw permille `10..=1000` at bytes `4..=5`).
pub fn parse_corsair_void_v2w_level(buf: &[u8]) -> Option<u8> {
    if buf.len() < 6 {
        return None;
    }
    let raw = u16::from_le_bytes([buf[4], buf[5]]);
    if !(10..=1000).contains(&raw) {
        return None;
    }
    Some((raw / 10) as u8)
}

/// Parses a Corsair Wireless V2 charging status reply (`[0x01, 0x01, 0x02, 0x00, state, 0x00]`).
pub fn parse_corsair_void_v2w_charging_reply(buf: &[u8]) -> Option<ChargingState> {
    if buf.len() < 6 || buf[0..4] != [0x01, 0x01, 0x02, 0x00] || buf[5] != 0x00 {
        return None;
    }
    match buf[4] {
        0x01 => Some(ChargingState::Charging),
        0x02 => Some(ChargingState::Discharging),
        _ => None,
    }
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
            voltage_mv: None,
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
                voltage_mv: None,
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
                voltage_mv: None,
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
    Some(HeadsetReading::Online {
        percent,
        charging,
        voltage_mv: None,
    })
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

/// Builds a 64-byte read command packet for HyperX Cloud III S Wireless.
pub fn build_hyperx_cloud3s_read(opcode: u8) -> [u8; 64] {
    let mut pkt = [0u8; 64];
    pkt[0] = 0x0C;
    pkt[1] = 0x02;
    pkt[2] = 0x03;
    pkt[3] = 0x01;
    pkt[4] = 0x00;
    pkt[5] = opcode;
    pkt
}

/// Parses a HyperX Cloud III S Wireless reply header and returns the parameter payload slice.
pub fn parse_hyperx_cloud3s_reply(buf: &[u8], opcode: u8, min_param_bytes: usize) -> Option<&[u8]> {
    if buf.len() < 6 + min_param_bytes || buf[0] != 0x0C || buf[3] != 0x01 || buf[5] != opcode {
        return None;
    }
    Some(&buf[6..])
}

/// Parses a HyperX Cloud III S Wireless battery (`0x06`) reply, including big-endian voltage in mV.
pub fn parse_hyperx_cloud3s_battery(buf: &[u8]) -> Option<HeadsetReading> {
    let p = parse_hyperx_cloud3s_reply(buf, 0x06, 3)?;
    let percent = p[0];
    if percent > 100 {
        return Some(HeadsetReading::Sleeping);
    }
    let raw_mv = u16::from_be_bytes([p[1], p[2]]);
    let voltage_mv = (2500..=5000).contains(&raw_mv).then_some(raw_mv);
    Some(HeadsetReading::Online {
        percent,
        charging: ChargingState::Unknown,
        voltage_mv,
    })
}

/// Parses a HyperX Cloud III S Wireless charger (`0x48`) reply.
pub fn parse_hyperx_cloud3s_charger(buf: &[u8]) -> Option<ChargingState> {
    let p = parse_hyperx_cloud3s_reply(buf, 0x48, 1)?;
    Some(match p[0] {
        0x01 => ChargingState::Charging,
        0x02 => ChargingState::Full,
        _ => ChargingState::Discharging,
    })
}

/// Parses a HyperX Cloud Alpha 2 Wireless / Universal Mouse connection status reply (`0x53 0x01`)
/// or NACK (`0xFF 0x02`).
pub fn parse_hyperx_alpha2_connection(buf: &[u8]) -> Option<Result<bool, ()>> {
    if buf.len() >= 16 && buf[0] == 0xFF && buf[1] == 0x02 && buf[14] == 0x52 && buf[15] == 0x01 {
        return Some(Err(()));
    }
    if buf.len() >= 3 && buf[0] == 0x53 && buf[1] == 0x01 {
        return Some(Ok(buf[2] != 0x00));
    }
    None
}

/// Parses a HyperX Cloud Alpha 2 Wireless / Universal Mouse battery reply (`0x51 0x02`)
/// or NACK (`0xFF 0x02`).
pub fn parse_hyperx_alpha2_battery(buf: &[u8]) -> Option<Result<HeadsetReading, ()>> {
    if buf.len() >= 16 && buf[0] == 0xFF && buf[1] == 0x02 && buf[14] == 0x50 && buf[15] == 0x02 {
        return Some(Err(()));
    }
    if buf.len() >= 4 && buf[0] == 0x51 && buf[1] == 0x02 {
        let percent = buf[2];
        if percent > 100 {
            return Some(Err(()));
        }
        let charging = match buf[3] {
            0x01 => ChargingState::Charging,
            0x02 => ChargingState::Full,
            _ => ChargingState::Discharging,
        };
        let voltage_mv = if buf.len() >= 8 {
            let raw_mv = u16::from_le_bytes([buf[6], buf[7]]);
            (2500..=5000).contains(&raw_mv).then_some(raw_mv)
        } else {
            None
        };
        return Some(Ok(HeadsetReading::Online {
            percent,
            charging,
            voltage_mv,
        }));
    }
    None
}

/// Parses a HyperX NGENUITY2 connection reply (`0x46 0x00 0x00 0x01 <awake>`).
pub fn parse_hyperx_ngenuity2_connection(buf: &[u8]) -> Option<bool> {
    let data = if buf.len() >= 7 && buf[0] == 0x00 && buf[1] == 0x46 {
        &buf[1..]
    } else {
        buf
    };
    if data.len() < 6 || data[0] != 0x46 || data[1] != 0x00 || data[2] != 0x00 {
        return None;
    }
    match (data[3], data[4]) {
        (0x01, 0x01) => Some(true),
        (0x01, 0x00) => Some(false),
        _ => None,
    }
}

/// Parses a HyperX NGENUITY2 heartbeat reply (`0x51 0x00 0x00 <nn> <percent> <charge>`).
pub fn parse_hyperx_ngenuity2_heartbeat(buf: &[u8]) -> Option<HeadsetReading> {
    let data = if buf.len() >= 7 && buf[0] == 0x00 && buf[1] == 0x51 {
        &buf[1..]
    } else {
        buf
    };
    if data.len() < 6 || data[0] != 0x51 || data[1] != 0x00 || data[2] != 0x00 {
        return None;
    }
    let percent = data[4];
    if !(1..=100).contains(&percent) {
        return Some(HeadsetReading::Sleeping);
    }
    let charging = match data[5] {
        0x01 => ChargingState::Charging,
        0x02 => ChargingState::Full,
        _ => ChargingState::Discharging,
    };
    Some(HeadsetReading::Online {
        percent,
        charging,
        voltage_mv: None,
    })
}

const STINGER_REPORT_ID: u8 = 0xFF;
const STINGER_LINK_REQ: [u8; 20] = [
    0xFF, 0x07, 0x00, 0xFD, 0x04, 0x00, 0x00, 0x02, 0x82, 0x03, 0x05, 0x29, 0x0F, 0x00, 0x00, 0x03,
    0x68, 0x10, 0x00, 0x00,
];
const STINGER_BATTERY_REQ: [u8; 12] = [
    0xFF, 0x07, 0x00, 0xFD, 0x04, 0x0C, 0xF1, 0x02, 0x01, 0x04, 0xF0, 0x0C,
];
/// 11-point LiPo cell voltage curve (mV) for 0%, 10%, ..., 100% on HyperX Cloud Stinger Core Wireless.
const STINGER_MV_CURVE: [u16; 11] = [
    3517, 3651, 3700, 3738, 3763, 3785, 3838, 3905, 3954, 4042, 4121,
];

/// Estimates battery percentage from cell voltage (mV) via piecewise linear interpolation
/// along the 11-point HyperX Cloud Stinger Core LiPo curve.
pub fn stinger_voltage_to_percent(mv: u16) -> u8 {
    let Some(above) = STINGER_MV_CURVE.iter().position(|&point| mv < point) else {
        return 100;
    };
    if above == 0 {
        return 0;
    }
    let low = u32::from(STINGER_MV_CURVE[above - 1]);
    let high = u32::from(STINGER_MV_CURVE[above]);
    let pct = (above as u32 - 1) * 10 + (u32::from(mv) - low) * 10 / (high - low);
    pct.min(100) as u8
}

/// Parses a HyperX Cloud Stinger Core Feature `0xFF` link response, rejecting idle `FF 01 00` frames.
pub fn parse_hyperx_stinger_link(buf: &[u8]) -> Option<bool> {
    if buf.len() < 13 || buf[0] != STINGER_REPORT_ID || (buf[1] == 0x01 && buf[2] == 0x00) {
        return None;
    }
    Some(buf[11] == 0x01)
}

/// Parses a HyperX Cloud Stinger Core Feature `0xFF 0x12 0x05` battery response.
pub fn parse_hyperx_stinger_battery(buf: &[u8]) -> Option<HeadsetReading> {
    if buf.len() < 13 || buf[0] != STINGER_REPORT_ID || buf[1] != 0x12 || buf[2] != 0x05 {
        return None;
    }
    let raw_mv = u16::from_le_bytes([buf[11], buf[12]]);
    match buf[9] {
        0x03 if (3000..=4400).contains(&raw_mv) => Some(HeadsetReading::Online {
            percent: stinger_voltage_to_percent(raw_mv),
            charging: ChargingState::Discharging,
            voltage_mv: Some(raw_mv),
        }),
        0x05 if (3000..=4400).contains(&raw_mv) => Some(HeadsetReading::Online {
            percent: stinger_voltage_to_percent(raw_mv),
            charging: ChargingState::Charging,
            voltage_mv: Some(raw_mv),
        }),
        0x06 => Some(HeadsetReading::Online {
            percent: 100,
            charging: ChargingState::Full,
            voltage_mv: (3000..=4400).contains(&raw_mv).then_some(raw_mv),
        }),
        _ => None,
    }
}

fn write_padded(dev: &HidDevice, prefix: &[u8], len: usize) -> bool {
    let mut pkt = vec![0u8; len];
    let copy_len = prefix.len().min(len);
    pkt[..copy_len].copy_from_slice(&prefix[..copy_len]);
    dev.write(&pkt).is_ok()
}

fn drain_hid_buffer(dev: &HidDevice, max_reads: usize, timeout_ms: i32) {
    let mut buf = [0u8; 128];
    for _ in 0..max_reads {
        match dev.read_timeout(&mut buf, timeout_ms) {
            Ok(n) if n > 0 => continue,
            _ => break,
        }
    }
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
        return Some(HeadsetReading::Online {
            percent,
            charging,
            voltage_mv: None,
        });
    }
    None
}

fn query_corsair_void_v2w(dev: &HidDevice) -> Option<HeadsetReading> {
    // 1. Wake without software mode (avoids audio pop)
    if !write_padded(
        dev,
        &[0x00, 0x02, CORSAIR_V2W_RECEIVER_EP, 0x02, 0x13],
        CORSAIR_V2W_WRITE_LEN,
    ) {
        return None;
    }
    if !write_padded(
        dev,
        &[0x00, 0x02, CORSAIR_V2W_RECEIVER_EP, 0x02, 0x12],
        CORSAIR_V2W_WRITE_LEN,
    ) {
        return None;
    }
    drain_hid_buffer(dev, 16, 5);

    if !write_padded(
        dev,
        &[0x00, 0x02, CORSAIR_V2W_HEADSET_EP, 0x02, 0x12],
        CORSAIR_V2W_WRITE_LEN,
    ) {
        return None;
    }
    let mut buf = [0u8; CORSAIR_V2W_READ_LEN];
    match dev.read_timeout(&mut buf, 200) {
        Ok(n) if n > 0 => {}
        _ => return Some(HeadsetReading::Sleeping),
    }
    drain_hid_buffer(dev, 16, 5);

    // 2. Battery level (up to 4 attempts)
    let mut percent = None;
    for _ in 0..4 {
        if !write_padded(
            dev,
            &[0x00, 0x02, CORSAIR_V2W_HEADSET_EP, 0x02, 0x0F],
            CORSAIR_V2W_WRITE_LEN,
        ) {
            return None;
        }
        match dev.read_timeout(&mut buf, 200) {
            Ok(n) if n > 0 => {
                if let Some(pct) = parse_corsair_void_v2w_level(&buf[..n]) {
                    percent = Some(pct);
                    break;
                }
            }
            _ => {}
        }
    }
    let Some(percent) = percent else {
        return Some(HeadsetReading::Sleeping);
    };

    // 3. Advisory charging check
    drain_hid_buffer(dev, 16, 5);
    let charging = if write_padded(
        dev,
        &[0x00, 0x02, CORSAIR_V2W_HEADSET_EP, 0x02, 0x10],
        CORSAIR_V2W_WRITE_LEN,
    ) {
        let mut saw_charging = false;
        let mut resolved = None;
        for attempt in 0..16 {
            let timeout = if attempt == 0 { 250 } else { 50 };
            match dev.read_timeout(&mut buf, timeout) {
                Ok(0) => {
                    resolved = Some(if saw_charging {
                        ChargingState::Charging
                    } else {
                        ChargingState::Discharging
                    });
                    break;
                }
                Err(_) => {
                    resolved = Some(ChargingState::Discharging);
                    break;
                }
                Ok(n) => match parse_corsair_void_v2w_charging_reply(&buf[..n]) {
                    Some(ChargingState::Discharging) => {
                        resolved = Some(ChargingState::Discharging);
                        break;
                    }
                    Some(ChargingState::Charging) => {
                        saw_charging = true;
                    }
                    _ => {}
                },
            }
        }
        resolved.unwrap_or(if saw_charging {
            ChargingState::Charging
        } else {
            ChargingState::Discharging
        })
    } else {
        ChargingState::Discharging
    };

    Some(HeadsetReading::Online {
        percent,
        charging,
        voltage_mv: None,
    })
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
    Some(HeadsetReading::Online {
        percent,
        charging,
        voltage_mv: None,
    })
}

fn query_hyperx_cloud3s(dev: &HidDevice) -> Option<HeadsetReading> {
    let link =
        crate::write_and_read_matching(dev, &build_hyperx_cloud3s_read(0x02), 64, 160, 8, |buf| {
            parse_hyperx_cloud3s_reply(buf, 0x02, 1).map(|p| p[0])
        })?;
    if link != 0x02 {
        return Some(HeadsetReading::Sleeping);
    }

    let reading = crate::write_and_read_matching(
        dev,
        &build_hyperx_cloud3s_read(0x06),
        64,
        160,
        8,
        parse_hyperx_cloud3s_battery,
    )?;
    let HeadsetReading::Online {
        percent,
        voltage_mv,
        ..
    } = reading
    else {
        return Some(HeadsetReading::Sleeping);
    };

    let charging = crate::write_and_read_matching(
        dev,
        &build_hyperx_cloud3s_read(0x48),
        64,
        160,
        8,
        parse_hyperx_cloud3s_charger,
    )
    .unwrap_or(ChargingState::Unknown);

    Some(HeadsetReading::Online {
        percent,
        charging,
        voltage_mv,
    })
}

fn query_hyperx_alpha2(dev: &HidDevice) -> Option<HeadsetReading> {
    let connected = crate::write_and_read_matching(
        dev,
        &[0x52, 0x01],
        64,
        180,
        12,
        parse_hyperx_alpha2_connection,
    )?;
    match connected {
        Ok(false) => return Some(HeadsetReading::Sleeping),
        Err(()) => return None,
        Ok(true) => {}
    }

    crate::write_and_read_matching(dev, &[0x50, 0x02], 64, 180, 12, parse_hyperx_alpha2_battery)?
        .ok()
}

fn query_hyperx_universal_mouse(dev: &HidDevice, on_cable: bool) -> Option<HeadsetReading> {
    if !on_cable {
        match crate::write_and_read_matching(
            dev,
            &[0x52, 0x01],
            64,
            180,
            24,
            parse_hyperx_alpha2_connection,
        ) {
            Some(Ok(false)) => return Some(HeadsetReading::Sleeping),
            Some(Err(())) => return None,
            Some(Ok(true)) | None => {}
        }
    }

    crate::write_and_read_matching(dev, &[0x50, 0x02], 64, 180, 24, parse_hyperx_alpha2_battery)?
        .ok()
}

fn query_hyperx_ngenuity2(dev: &HidDevice, on_cable: bool) -> Option<HeadsetReading> {
    if !on_cable {
        match crate::write_and_read_matching(
            dev,
            &[0x00, 0x46],
            65,
            200,
            32,
            parse_hyperx_ngenuity2_connection,
        ) {
            Some(true) => {}
            _ => return Some(HeadsetReading::Sleeping),
        }
    }

    crate::write_and_read_matching(
        dev,
        &[0x00, 0x51],
        65,
        200,
        32,
        parse_hyperx_ngenuity2_heartbeat,
    )
}

fn stinger_feature_exchange<T>(
    dev: &HidDevice,
    request: &[u8],
    report_len: usize,
    parser: impl Fn(&[u8]) -> Option<T>,
) -> Option<T> {
    let len = report_len.clamp(request.len().max(20), 65);
    let mut pkt = vec![0u8; len];
    pkt[..request.len()].copy_from_slice(request);
    if dev.send_feature_report(&pkt).is_err() {
        return None;
    }

    let mut buf = vec![0u8; len];
    for _ in 0..10 {
        std::thread::sleep(std::time::Duration::from_millis(20));
        buf.fill(0);
        buf[0] = STINGER_REPORT_ID;
        let Ok(n) = dev.get_feature_report(&mut buf) else {
            continue;
        };
        if let Some(parsed) = parser(&buf[..n]) {
            return Some(parsed);
        }
    }
    None
}

fn query_hyperx_stinger_core(dev: &HidDevice, report_len: usize) -> Option<HeadsetReading> {
    match stinger_feature_exchange(
        dev,
        &STINGER_LINK_REQ,
        report_len,
        parse_hyperx_stinger_link,
    ) {
        Some(true) => {}
        _ => return Some(HeadsetReading::Sleeping),
    }
    stinger_feature_exchange(
        dev,
        &STINGER_BATTERY_REQ,
        report_len,
        parse_hyperx_stinger_battery,
    )
}

/// Polls a Corsair or HyperX wireless headset or mouse dongle vendor interface.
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
    if !matches_protocol_interface(
        model.protocol,
        info.usage_page(),
        info.usage(),
        info.interface_number(),
    ) {
        return VendorPollStatus::NotApplicable;
    }

    let mut stinger_report_len = 64usize;
    if model.protocol == HeadsetProtocol::HyperXUniversalMouse
        && !(cfg!(target_os = "linux") && info.usage_page() == 0)
        && !crate::hid_report_battery::inspect_device_reports(dev)
            .is_some_and(|d| is_hyperx_universal_mouse_reports(&d))
    {
        return VendorPollStatus::NotApplicable;
    }
    if model.protocol == HeadsetProtocol::HyperXCloudStingerCore {
        let desc = crate::hid_report_battery::inspect_device_reports(dev);
        if !(cfg!(target_os = "linux") && info.usage_page() == 0)
            && !desc.as_ref().is_some_and(is_hyperx_stinger_reports)
        {
            return VendorPollStatus::NotApplicable;
        }
        if let Some(feat_bytes) = desc
            .as_ref()
            .and_then(|d| d.feature_bytes.get(&STINGER_REPORT_ID).copied())
        {
            stinger_report_len = feat_bytes + 1;
        }
    }

    let on_cable = model.connection == ConnectionKind::WiredUsb;
    let reading = match model.protocol {
        HeadsetProtocol::CorsairVoid => exchange_packet(dev, &[0xC9, 0x64], 64, parse_corsair_void),
        HeadsetProtocol::CorsairBragi => {
            let bragi = query_corsair_bragi(dev);
            if bragi.is_none()
                && pid == 0x0A97
                && (info.interface_number() == 4 || info.interface_number() < 0)
            {
                query_corsair_void_v2w(dev)
            } else {
                bragi
            }
        }
        HeadsetProtocol::CorsairVoidV2W => query_corsair_void_v2w(dev),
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
        HeadsetProtocol::HyperXCloud3SWireless => query_hyperx_cloud3s(dev),
        HeadsetProtocol::HyperXCloudAlpha2Wireless => query_hyperx_alpha2(dev),
        HeadsetProtocol::HyperXUniversalMouse => query_hyperx_universal_mouse(dev, on_cable),
        HeadsetProtocol::HyperXNgenuity2 => query_hyperx_ngenuity2(dev, on_cable),
        HeadsetProtocol::HyperXCloudStingerCore => {
            query_hyperx_stinger_core(dev, stinger_report_len)
        }
    };

    match reading {
        Some(HeadsetReading::Online {
            percent,
            charging,
            voltage_mv,
        }) => {
            let serial = crate::device_serial_or_vid_pid(info);
            let raw_name =
                crate::clean_product_name(info).unwrap_or_else(|| model.name.to_string());
            VendorPollStatus::Matched(vec![crate::build_hid_device(
                format!("{}:{pid:04x}:{serial}", model.id_prefix),
                Some(raw_name),
                model.category,
                model.connection,
                percent,
                charging,
                voltage_mv,
                model.source,
                now,
            )])
        }
        Some(HeadsetReading::Sleeping) | None => {
            VendorPollStatus::Sleeping(format!("{} powered off or sleeping", model.name))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_corsair_and_hyperx_registry_models() {
        for pid in [
            0x0A55, 0x1B27, 0x0A17, 0x0A1D, 0x1B2A, 0x1B23, 0x1B29, 0x0A51, 0x0A52, 0x0A2B,
        ] {
            assert_eq!(
                find_headset_model(CORSAIR_VENDOR_ID, pid).map(|m| m.protocol),
                Some(HeadsetProtocol::CorsairVoid),
                "expected CorsairVoid for pid {pid:#06x}"
            );
        }
        assert!(find_headset_model(CORSAIR_VENDOR_ID, 0x1B1C).is_none());

        for pid in [0x0A6B, 0x0A75, 0x0A97] {
            assert_eq!(
                find_headset_model(CORSAIR_VENDOR_ID, pid).map(|m| m.protocol),
                Some(HeadsetProtocol::CorsairBragi),
                "expected CorsairBragi for pid {pid:#06x}"
            );
        }
        for pid in [0x2A08, 0x2A02] {
            assert_eq!(
                find_headset_model(CORSAIR_VENDOR_ID, pid).map(|m| m.protocol),
                Some(HeadsetProtocol::CorsairVoidV2W),
                "expected CorsairVoidV2W for pid {pid:#06x}"
            );
        }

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
        assert_eq!(
            find_headset_model(HYPERX_HP_VENDOR_ID, 0x02CC).map(|m| m.protocol),
            Some(HeadsetProtocol::HyperXCloud3SWireless)
        );
        assert_eq!(
            find_headset_model(HYPERX_HP_VENDOR_ID, 0x06BE).map(|m| (m.protocol, m.category)),
            Some((
                HeadsetProtocol::HyperXCloud3SWireless,
                DeviceCategory::Headphones
            ))
        );
        assert_eq!(
            find_headset_model(HYPERX_HP_VENDOR_ID, 0x08BE).map(|m| m.protocol),
            Some(HeadsetProtocol::HyperXCloudAlpha2Wireless)
        );

        for (vid, pid) in [
            (HYPERX_HP_VENDOR_ID, 0x0A93),
            (HYPERX_HP_VENDOR_ID, 0x0A8E),
            (HYPERX_KINGSTON_VENDOR_ID, 0x1713),
        ] {
            let m = find_headset_model(vid, pid).expect("stinger core model should exist");
            assert_eq!(m.protocol, HeadsetProtocol::HyperXCloudStingerCore);
            assert_eq!(m.category, DeviceCategory::Headphones);
            assert_eq!(m.connection, ConnectionKind::UsbDongle);
        }

        for (pid, conn) in [
            (0x0F98, ConnectionKind::UsbDongle),
            (0x0D97, ConnectionKind::WiredUsb),
            (0x0AB5, ConnectionKind::UsbDongle),
            (0x0DA0, ConnectionKind::UsbDongle),
        ] {
            let m = find_headset_model(HYPERX_HP_VENDOR_ID, pid)
                .expect("universal mouse model should exist");
            assert_eq!(m.protocol, HeadsetProtocol::HyperXUniversalMouse);
            assert_eq!(m.category, DeviceCategory::Mouse);
            assert_eq!(m.connection, conn);
        }

        for (vid, pid, conn) in [
            (HYPERX_HP_VENDOR_ID, 0x028E, ConnectionKind::UsbDongle),
            (HYPERX_HP_VENDOR_ID, 0x048E, ConnectionKind::WiredUsb),
            (HYPERX_KINGSTON_VENDOR_ID, 0x16E1, ConnectionKind::UsbDongle),
        ] {
            let m = find_headset_model(vid, pid).expect("ngenuity2 mouse model should exist");
            assert_eq!(m.protocol, HeadsetProtocol::HyperXNgenuity2);
            assert_eq!(m.category, DeviceCategory::Mouse);
            assert_eq!(m.connection, conn);
        }
    }

    #[test]
    fn matches_protocol_specific_interfaces() {
        assert!(matches_protocol_interface(
            HeadsetProtocol::HyperXCloud3SWireless,
            0x01C0,
            0x0001,
            3,
        ));
        assert!(matches_protocol_interface(
            HeadsetProtocol::HyperXCloud3SWireless,
            0x01C0,
            0x0000,
            3,
        ));
        assert!(!matches_protocol_interface(
            HeadsetProtocol::HyperXCloud3SWireless,
            0x01C0,
            0x0002,
            3,
        ));
        assert!(!matches_protocol_interface(
            HeadsetProtocol::HyperXCloud3SWireless,
            0xFF00,
            0x0001,
            3,
        ));

        assert!(matches_protocol_interface(
            HeadsetProtocol::HyperXCloudAlpha2Wireless,
            0xFF13,
            0xFF00,
            2,
        ));
        assert!(matches_protocol_interface(
            HeadsetProtocol::HyperXCloudAlpha2Wireless,
            0xFF13,
            0x0000,
            2,
        ));
        assert!(!matches_protocol_interface(
            HeadsetProtocol::HyperXCloudAlpha2Wireless,
            0xFF13,
            0x0001,
            2,
        ));
        assert!(!matches_protocol_interface(
            HeadsetProtocol::HyperXCloudAlpha2Wireless,
            0xFF00,
            0xFF00,
            2,
        ));

        assert!(matches_protocol_interface(
            HeadsetProtocol::CorsairVoidV2W,
            0xFF42,
            0x0001,
            4,
        ));
        assert!(matches_protocol_interface(
            HeadsetProtocol::CorsairVoidV2W,
            0xFF42,
            0x0001,
            -1,
        ));
        assert!(!matches_protocol_interface(
            HeadsetProtocol::CorsairVoidV2W,
            0xFF42,
            0x0001,
            3,
        ));
        assert!(!matches_protocol_interface(
            HeadsetProtocol::CorsairVoidV2W,
            0x0001,
            0x0001,
            4,
        ));

        assert!(matches_protocol_interface(
            HeadsetProtocol::CorsairVoid,
            0xFF00,
            0x0001,
            0,
        ));
        assert!(!matches_protocol_interface(
            HeadsetProtocol::CorsairVoid,
            0x01C0,
            0x0001,
            0,
        ));

        for page in [0xFF00, 0xFF13, 0xFF90] {
            assert!(matches_protocol_interface(
                HeadsetProtocol::HyperXUniversalMouse,
                page,
                0x0001,
                2,
            ));
        }
        assert!(!matches_protocol_interface(
            HeadsetProtocol::HyperXUniversalMouse,
            0xFFFF,
            0x0001,
            1,
        ));

        assert!(matches_protocol_interface(
            HeadsetProtocol::HyperXNgenuity2,
            0xFF00,
            0x0001,
            2,
        ));
        assert!(!matches_protocol_interface(
            HeadsetProtocol::HyperXNgenuity2,
            0xFF00,
            0x0001,
            1,
        ));

        assert!(matches_protocol_interface(
            HeadsetProtocol::HyperXCloudStingerCore,
            0xFF00,
            0x0001,
            3,
        ));
        assert!(!matches_protocol_interface(
            HeadsetProtocol::HyperXCloudStingerCore,
            0xFF00,
            0x0001,
            2,
        ));

        let mut univ_desc = ReportDescriptorInfo::default();
        univ_desc.input_bytes.insert(0x51, 63);
        univ_desc.output_bytes.insert(0x50, 63);
        assert!(is_hyperx_universal_mouse_reports(&univ_desc));

        let mut feat_only_desc = ReportDescriptorInfo::default();
        feat_only_desc.feature_bytes.insert(0xFF, 63);
        assert!(!is_hyperx_universal_mouse_reports(&feat_only_desc));
        assert!(is_hyperx_stinger_reports(&feat_only_desc));
    }

    #[test]
    fn parses_corsair_void_and_bragi_packets() {
        assert_eq!(
            parse_corsair_void(&[0x64, 0x00, 82, 0x00, 0x01]),
            Some(HeadsetReading::Online {
                percent: 82,
                charging: ChargingState::Discharging,
                voltage_mv: None,
            })
        );
        assert_eq!(
            parse_corsair_void(&[0x64, 0x00, 12, 0x00, 0x02]),
            Some(HeadsetReading::Online {
                percent: 12,
                charging: ChargingState::Discharging,
                voltage_mv: None,
            })
        );
        assert_eq!(
            parse_corsair_void(&[0xC9, 0x64, 0x00, 0x80 | 64, 0x00, 0x04]),
            Some(HeadsetReading::Online {
                percent: 64,
                charging: ChargingState::Charging,
                voltage_mv: None,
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
    fn parses_corsair_void_v2w_packets() {
        let raw_750 = 750u16.to_le_bytes();
        assert_eq!(
            parse_corsair_void_v2w_level(&[0x01, 0x01, 0x02, 0x00, raw_750[0], raw_750[1]]),
            Some(75)
        );
        let raw_1000 = 1000u16.to_le_bytes();
        assert_eq!(
            parse_corsair_void_v2w_level(&[0x01, 0x01, 0x02, 0x00, raw_1000[0], raw_1000[1]]),
            Some(100)
        );
        let raw_2 = 2u16.to_le_bytes();
        assert_eq!(
            parse_corsair_void_v2w_level(&[0x01, 0x01, 0x02, 0x00, raw_2[0], raw_2[1]]),
            None
        );
        let raw_1001 = 1001u16.to_le_bytes();
        assert_eq!(
            parse_corsair_void_v2w_level(&[0x01, 0x01, 0x02, 0x00, raw_1001[0], raw_1001[1]]),
            None
        );
        assert_eq!(parse_corsair_void_v2w_level(&[0x01, 0x01, 0x02]), None);

        assert_eq!(
            parse_corsair_void_v2w_charging_reply(&[0x01, 0x01, 0x02, 0x00, 0x01, 0x00]),
            Some(ChargingState::Charging)
        );
        assert_eq!(
            parse_corsair_void_v2w_charging_reply(&[0x01, 0x01, 0x02, 0x00, 0x02, 0x00]),
            Some(ChargingState::Discharging)
        );
        assert_eq!(
            parse_corsair_void_v2w_charging_reply(&[0x01, 0x01, 0x02, 0x00, 0x01, 0x01]),
            None
        );
        assert_eq!(
            parse_corsair_void_v2w_charging_reply(&[0x02, 0x01, 0x02, 0x00, 0x01, 0x00]),
            None
        );
        assert_eq!(
            parse_corsair_void_v2w_charging_reply(&[0x01, 0x01, 0x02, 0x00, 0x03, 0x00]),
            None
        );
    }

    #[test]
    fn parses_hyperx_cloud_flight_cloud2_and_alpha() {
        assert_eq!(
            parse_hyperx_cloud_flight(&[0x21, 0xFF, 0x05, 0x0F, 73]),
            Some(HeadsetReading::Online {
                percent: 73,
                charging: ChargingState::Discharging,
                voltage_mv: None,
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
                voltage_mv: None,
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

    #[test]
    fn parses_hyperx_cloud3s_packets() {
        let cmd = build_hyperx_cloud3s_read(0x06);
        assert_eq!(cmd.len(), 64);
        assert_eq!(&cmd[..6], &[0x0C, 0x02, 0x03, 0x01, 0x00, 0x06]);
        assert!(cmd[6..].iter().all(|&b| b == 0));

        assert_eq!(
            parse_hyperx_cloud3s_reply(&[0x0C, 0x02, 0x03, 0x01, 0x00, 0x02, 0x02], 0x02, 1),
            Some(&[0x02][..])
        );
        assert_eq!(
            parse_hyperx_cloud3s_reply(&[0x0C, 0x02, 0x03, 0x01, 0x00, 0x06], 0x06, 3),
            None
        );

        // 0x0FA0 = 4000 mV (big-endian)
        assert_eq!(
            parse_hyperx_cloud3s_battery(&[0x0C, 0x02, 0x03, 0x01, 0x00, 0x06, 84, 0x0F, 0xA0]),
            Some(HeadsetReading::Online {
                percent: 84,
                charging: ChargingState::Unknown,
                voltage_mv: Some(4000),
            })
        );
        // Out-of-range voltage yields None
        assert_eq!(
            parse_hyperx_cloud3s_battery(&[0x0C, 0x02, 0x03, 0x01, 0x00, 0x06, 50, 0x00, 0x00]),
            Some(HeadsetReading::Online {
                percent: 50,
                charging: ChargingState::Unknown,
                voltage_mv: None,
            })
        );
        // 0xFF percent indicates sleeping
        assert_eq!(
            parse_hyperx_cloud3s_battery(&[0x0C, 0x02, 0x03, 0x01, 0x00, 0x06, 0xFF, 0x00, 0x00]),
            Some(HeadsetReading::Sleeping)
        );
        // Charger status (0x48): 1 = Charging, 2 = Full, else Discharging
        assert_eq!(
            parse_hyperx_cloud3s_charger(&[0x0C, 0x02, 0x03, 0x01, 0x00, 0x48, 0x01]),
            Some(ChargingState::Charging)
        );
        assert_eq!(
            parse_hyperx_cloud3s_charger(&[0x0C, 0x02, 0x03, 0x01, 0x00, 0x48, 0x02]),
            Some(ChargingState::Full)
        );
        assert_eq!(
            parse_hyperx_cloud3s_charger(&[0x0C, 0x02, 0x03, 0x01, 0x00, 0x48, 0x00]),
            Some(ChargingState::Discharging)
        );
    }

    #[test]
    fn parses_hyperx_alpha2_packets() {
        assert_eq!(
            parse_hyperx_alpha2_connection(&[0x53, 0x01, 0x01]),
            Some(Ok(true))
        );
        assert_eq!(
            parse_hyperx_alpha2_connection(&[0x53, 0x01, 0x00]),
            Some(Ok(false))
        );
        // ACK and notifications are skipped
        assert_eq!(parse_hyperx_alpha2_connection(&[0xFF, 0x01, 0x00]), None);
        assert_eq!(parse_hyperx_alpha2_connection(&[0xFB, 0x0A, 0x01]), None);

        let mut conn_nack = [0u8; 16];
        conn_nack[0] = 0xFF;
        conn_nack[1] = 0x02;
        conn_nack[14] = 0x52;
        conn_nack[15] = 0x01;
        assert_eq!(parse_hyperx_alpha2_connection(&conn_nack), Some(Err(())));

        // 0x0F90 = 3984 mV (little-endian: 0x90, 0x0F)
        assert_eq!(
            parse_hyperx_alpha2_battery(&[0x51, 0x02, 78, 0x01, 0x00, 0x00, 0x90, 0x0F]),
            Some(Ok(HeadsetReading::Online {
                percent: 78,
                charging: ChargingState::Charging,
                voltage_mv: Some(3984),
            }))
        );
        assert_eq!(
            parse_hyperx_alpha2_battery(&[0x51, 0x02, 62, 0x00, 0x00, 0x00, 0x90, 0x0F]),
            Some(Ok(HeadsetReading::Online {
                percent: 62,
                charging: ChargingState::Discharging,
                voltage_mv: Some(3984),
            }))
        );
        // Charger byte 0x02 = Full (Cloud Alpha 2 / Haste 2)
        assert_eq!(
            parse_hyperx_alpha2_battery(&[0x51, 0x02, 100, 0x02, 0x00, 0x00, 0x20, 0x10]),
            Some(Ok(HeadsetReading::Online {
                percent: 100,
                charging: ChargingState::Full,
                voltage_mv: Some(4128),
            }))
        );
        // Notification skipped
        assert_eq!(
            parse_hyperx_alpha2_battery(&[0xFB, 0x0A, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]),
            None
        );

        let mut bat_nack = [0u8; 16];
        bat_nack[0] = 0xFF;
        bat_nack[1] = 0x02;
        bat_nack[14] = 0x50;
        bat_nack[15] = 0x02;
        assert_eq!(parse_hyperx_alpha2_battery(&bat_nack), Some(Err(())));
    }

    #[test]
    fn parses_hyperx_ngenuity2_packets() {
        assert_eq!(
            parse_hyperx_ngenuity2_connection(&[0x46, 0x00, 0x00, 0x01, 0x01, 0x00]),
            Some(true)
        );
        assert_eq!(
            parse_hyperx_ngenuity2_connection(&[0x00, 0x46, 0x00, 0x00, 0x01, 0x00, 0x00]),
            Some(false)
        );
        assert_eq!(
            parse_hyperx_ngenuity2_connection(&[0x46, 0x00, 0x00, 0x02, 0xEC, 0xAC]),
            None
        );

        // Pulsefire Dart captured heartbeat: 0x39 = 57%, 0x01 = Charging
        assert_eq!(
            parse_hyperx_ngenuity2_heartbeat(&[0x51, 0x00, 0x00, 0x03, 0x39, 0x01]),
            Some(HeadsetReading::Online {
                percent: 57,
                charging: ChargingState::Charging,
                voltage_mv: None,
            })
        );
        // Pulsefire Haste discharging & full
        assert_eq!(
            parse_hyperx_ngenuity2_heartbeat(&[0x51, 0x00, 0x00, 0x09, 0x49, 0x00]),
            Some(HeadsetReading::Online {
                percent: 73,
                charging: ChargingState::Discharging,
                voltage_mv: None,
            })
        );
        assert_eq!(
            parse_hyperx_ngenuity2_heartbeat(&[0x51, 0x00, 0x00, 0x09, 0x64, 0x02]),
            Some(HeadsetReading::Online {
                percent: 100,
                charging: ChargingState::Full,
                voltage_mv: None,
            })
        );
        // Zero / 0xFF / >100 treated as sleeping / no level
        assert_eq!(
            parse_hyperx_ngenuity2_heartbeat(&[0x51, 0x00, 0x00, 0x09, 0x00, 0x01]),
            Some(HeadsetReading::Sleeping)
        );
        assert_eq!(
            parse_hyperx_ngenuity2_heartbeat(&[0x51, 0x00, 0x00, 0x09, 0xFF, 0x00]),
            Some(HeadsetReading::Sleeping)
        );
        // Unrelated event ignored
        assert_eq!(
            parse_hyperx_ngenuity2_heartbeat(&[0xFF, 0x03, 0x00, 0x00, 0x01, 0x00]),
            None
        );
    }

    #[test]
    fn parses_hyperx_stinger_core_packets_and_voltage_curve() {
        for (idx, &mv) in STINGER_MV_CURVE.iter().enumerate() {
            assert_eq!(stinger_voltage_to_percent(mv), (idx as u8) * 10);
        }
        assert_eq!(stinger_voltage_to_percent(3967), 81);
        assert_eq!(stinger_voltage_to_percent(3702), 20);
        assert_eq!(stinger_voltage_to_percent(3584), 5);
        assert_eq!(stinger_voltage_to_percent(4120), 99);
        assert_eq!(stinger_voltage_to_percent(3400), 0);
        assert_eq!(stinger_voltage_to_percent(4200), 100);

        // Idle report FF 01 00 must be ignored even if stale bytes remain
        let idle = [
            0xFF, 0x01, 0x00, 0xFE, 0x0C, 0x04, 0x1F, 0x0B, 0x01, 0x03, 0x05, 0x01, 0x0E,
        ];
        assert_eq!(parse_hyperx_stinger_link(&idle), None);
        assert_eq!(parse_hyperx_stinger_battery(&idle), None);

        let link_on = [
            0xFF, 0x12, 0x05, 0xFE, 0x0C, 0x04, 0x1F, 0x0B, 0x01, 0x03, 0x05, 0x01, 0x00,
        ];
        assert_eq!(parse_hyperx_stinger_link(&link_on), Some(true));
        let mut link_off = link_on;
        link_off[11] = 0x03;
        assert_eq!(parse_hyperx_stinger_link(&link_off), Some(false));

        // 0x0FF5 = 4085 mV -> 95%, discharging
        let bat_discharging = [
            0xFF, 0x12, 0x05, 0xFE, 0x0C, 0x04, 0x1F, 0x0B, 0x01, 0x03, 0x05, 0xF5, 0x0F,
        ];
        assert_eq!(
            parse_hyperx_stinger_battery(&bat_discharging),
            Some(HeadsetReading::Online {
                percent: 95,
                charging: ChargingState::Discharging,
                voltage_mv: Some(4085),
            })
        );

        // 0x1006 = 4102 mV, code 0x05 charging
        let bat_charging = [
            0xFF, 0x12, 0x05, 0xFE, 0x0C, 0x04, 0x1F, 0x0B, 0x01, 0x05, 0x03, 0x06, 0x10,
        ];
        assert_eq!(
            parse_hyperx_stinger_battery(&bat_charging),
            Some(HeadsetReading::Online {
                percent: 97,
                charging: ChargingState::Charging,
                voltage_mv: Some(4102),
            })
        );

        // 0x1022 = 4130 mV, code 0x06 full
        let bat_full = [
            0xFF, 0x12, 0x05, 0xFE, 0x0C, 0x04, 0x1F, 0x0B, 0x01, 0x06, 0x03, 0x22, 0x10,
        ];
        assert_eq!(
            parse_hyperx_stinger_battery(&bat_full),
            Some(HeadsetReading::Online {
                percent: 100,
                charging: ChargingState::Full,
                voltage_mv: Some(4130),
            })
        );

        // Out-of-range voltage on code 0x03 returns None
        let bat_invalid = [
            0xFF, 0x12, 0x05, 0xFE, 0x0C, 0x04, 0x1F, 0x0B, 0x01, 0x03, 0x05, 0x00, 0x00,
        ];
        assert_eq!(parse_hyperx_stinger_battery(&bat_invalid), None);
    }
}
