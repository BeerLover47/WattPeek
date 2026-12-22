use crate::hid_report_battery::inspect_device_reports;
use crate::VendorPollStatus;
use battmon_core::{ChargingState, ConnectionKind, DeviceCategory};
use hidapi::{DeviceInfo, HidDevice};
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::Duration;

pub const SONY_VENDOR_ID: u16 = 0x054C;
pub const EPOS_VENDOR_ID: u16 = 0x1395;
pub const MCHOSE_VENDOR_ID: u16 = 0x3837;
pub const ATK_VENDOR_ID: u16 = 0x373B;
pub const FIFINE_VENDOR_ID: u16 = 0x3142;
pub const LENOVO_VENDOR_ID: u16 = 0x17EF;
pub const MOONDROP_VENDOR_ID: u16 = 0x35D8;

/// Protocol variant used by additional active-query wireless headsets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtraHeadsetProtocol {
    SonyInzone,
    EposH3Pro,
    MchoseX9,
    AtkNeptuneN9,
    FifineHt6,
    LenovoVoip,
    MoondropGm01Pro,
}

/// Static VID/PID registry entry for supported Sony INZONE, EPOS, MCHOSE, and ATK headsets.
#[derive(Debug, Clone, Copy)]
pub struct ExtraHeadsetModel {
    pub vid: u16,
    pub pid: u16,
    pub name: &'static str,
    pub protocol: ExtraHeadsetProtocol,
    pub usage_page: u16,
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub usage_id: u16,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub interface_number: i32,
    pub connection: ConnectionKind,
    pub source: &'static str,
    pub id_prefix: &'static str,
}

/// Parsed battery state returned by an extra headset protocol query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtraHeadsetReading {
    Online {
        percent: u8,
        charging: ChargingState,
    },
    Sleeping,
}

pub const EXTRA_HEADSET_MODELS: &[ExtraHeadsetModel] = &[
    ExtraHeadsetModel {
        vid: SONY_VENDOR_ID,
        pid: 0x0EBF,
        name: "Sony INZONE H5",
        protocol: ExtraHeadsetProtocol::SonyInzone,
        usage_page: 0xFF04,
        usage_id: 0x0002,
        interface_number: 0,
        connection: ConnectionKind::UsbDongle,
        source: "hid-sony-inzone",
        id_prefix: "sony-inzone",
    },
    ExtraHeadsetModel {
        vid: SONY_VENDOR_ID,
        pid: 0x0FA8,
        name: "Sony INZONE H9 II",
        protocol: ExtraHeadsetProtocol::SonyInzone,
        usage_page: 0xFF04,
        usage_id: 0x0001,
        interface_number: 5,
        connection: ConnectionKind::UsbDongle,
        source: "hid-sony-inzone",
        id_prefix: "sony-inzone",
    },
    ExtraHeadsetModel {
        vid: EPOS_VENDOR_ID,
        pid: 0x0303,
        name: "EPOS H3PRO Hybrid",
        protocol: ExtraHeadsetProtocol::EposH3Pro,
        usage_page: 0xFFFF,
        usage_id: 0x0001,
        interface_number: 3,
        connection: ConnectionKind::UsbDongle,
        source: "hid-epos",
        id_prefix: "epos",
    },
    ExtraHeadsetModel {
        vid: EPOS_VENDOR_ID,
        pid: 0x0101,
        name: "EPOS H3PRO Hybrid",
        protocol: ExtraHeadsetProtocol::EposH3Pro,
        usage_page: 0xFFFF,
        usage_id: 0x0001,
        interface_number: 3,
        connection: ConnectionKind::WiredUsb,
        source: "hid-epos",
        id_prefix: "epos",
    },
    ExtraHeadsetModel {
        vid: MCHOSE_VENDOR_ID,
        pid: 0x6045,
        name: "MCHOSE X9 Wireless",
        protocol: ExtraHeadsetProtocol::MchoseX9,
        usage_page: 0xFF90,
        usage_id: 0x0001,
        interface_number: 0,
        connection: ConnectionKind::UsbDongle,
        source: "hid-mchose",
        id_prefix: "mchose",
    },
    ExtraHeadsetModel {
        vid: ATK_VENDOR_ID,
        pid: 0x12D6,
        name: "ATK Neptune N9 V2 Ultra",
        protocol: ExtraHeadsetProtocol::AtkNeptuneN9,
        usage_page: 0xFF90,
        usage_id: 0x0001,
        interface_number: 0,
        connection: ConnectionKind::UsbDongle,
        source: "hid-atk",
        id_prefix: "atk",
    },
    ExtraHeadsetModel {
        vid: FIFINE_VENDOR_ID,
        pid: 0x00C3,
        name: "FIFINE HT6 Wireless",
        protocol: ExtraHeadsetProtocol::FifineHt6,
        usage_page: 0xFF90,
        usage_id: 0x0001,
        interface_number: 0,
        connection: ConnectionKind::UsbDongle,
        source: "hid-fifine",
        id_prefix: "fifine",
    },
    ExtraHeadsetModel {
        vid: LENOVO_VENDOR_ID,
        pid: 0xA07D,
        name: "Lenovo Wireless VoIP Headset",
        protocol: ExtraHeadsetProtocol::LenovoVoip,
        usage_page: 0xFF07,
        usage_id: 0x0222,
        interface_number: 3,
        connection: ConnectionKind::UsbDongle,
        source: "hid-lenovo",
        id_prefix: "lenovo",
    },
    ExtraHeadsetModel {
        vid: MOONDROP_VENDOR_ID,
        pid: 0x0133,
        name: "MOONDROP GM01 Pro",
        protocol: ExtraHeadsetProtocol::MoondropGm01Pro,
        usage_page: 0x000C,
        usage_id: 0x0001,
        interface_number: 3,
        connection: ConnectionKind::UsbDongle,
        source: "hid-moondrop",
        id_prefix: "moondrop",
    },
];

pub fn find_extra_headset_model(vid: u16, pid: u16) -> Option<&'static ExtraHeadsetModel> {
    EXTRA_HEADSET_MODELS
        .iter()
        .find(|m| m.vid == vid && m.pid == pid)
}

pub fn matches_extra_headset_interface(
    model: &ExtraHeadsetModel,
    usage_page: u16,
    usage: u16,
    interface_number: i32,
) -> bool {
    #[cfg(target_os = "linux")]
    {
        let _ = usage;
        (usage_page == model.usage_page || usage_page == 0)
            && (interface_number == model.interface_number || interface_number < 0)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = interface_number;
        usage_page == model.usage_page && (usage == model.usage_id || usage == 0)
    }
}

// ---------------------------------------------------------------------------
// Protocol 1: Sony INZONE H5 / H9 II (sony_inzone_protocol.hpp)
// ---------------------------------------------------------------------------

static SONY_INZONE_TID: AtomicU16 = AtomicU16::new(2);

fn next_sony_inzone_tid() -> u16 {
    loop {
        let tid = SONY_INZONE_TID.fetch_add(1, Ordering::Relaxed);
        if tid >= 2 {
            return tid;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SonyInzoneEvent {
    pub event_id: u8,
    pub event_type: u8,
    pub address: u8,
    pub transaction_id: u16,
    pub payload: Vec<u8>,
}

pub fn build_sony_inzone_command(
    address: u8,
    event_id: u8,
    event_type: u8,
    tid: u16,
    payload: &[u8],
) -> [u8; 64] {
    let mut buf = [0u8; 64];
    let payload_len = payload.len().min(50);
    let hid_length = 12 + payload_len;

    buf[0] = 0x02;
    buf[1] = hid_length as u8;
    buf[2] = 0x01;
    buf[3] = 0x00;
    buf[4] = 0xFC;
    buf[5] = (8 + payload_len) as u8;
    buf[6] = 0x96;
    buf[7] = 0xC3;
    buf[8] = address;
    buf[9] = event_id;
    buf[10] = event_type;
    buf[11..13].copy_from_slice(&tid.to_le_bytes());
    buf[13..13 + payload_len].copy_from_slice(&payload[..payload_len]);
    buf[13 + payload_len] = buf[6..=12 + payload_len]
        .iter()
        .fold(0u8, |acc, &b| acc.wrapping_add(b));
    buf
}

pub fn parse_sony_inzone_event(buf: &[u8]) -> Option<SonyInzoneEvent> {
    if buf.len() < 14 || buf[0] != 0x02 {
        return None;
    }

    let hid_length = buf[1] as usize;
    if !(12..=62).contains(&hid_length) || buf.len() <= hid_length + 1 {
        return None;
    }

    if buf[2] != 0x04
        || buf[3] != 0xFF
        || buf[5] != 0x00
        || buf[6] != 0x96
        || buf[7] != 0xC3
        || (buf[8] >> 4) != 0x01
    {
        return None;
    }

    let checksum = buf[5..=hid_length]
        .iter()
        .fold(0u8, |acc, &b| acc.wrapping_add(b));
    if checksum != buf[hid_length + 1] {
        return None;
    }

    let address = buf[8];
    let event_id = buf[9];
    let event_type = buf[10];
    let transaction_id = u16::from_le_bytes([buf[11], buf[12]]);
    let payload = if hid_length > 12 {
        buf[13..=hid_length].to_vec()
    } else {
        Vec::new()
    };

    Some(SonyInzoneEvent {
        event_id,
        event_type,
        address,
        transaction_id,
        payload,
    })
}

pub fn parse_sony_inzone_battery(
    ev: &SonyInzoneEvent,
    expected_tid: u16,
) -> Option<ExtraHeadsetReading> {
    if ev.event_id != 0x04
        || ev.transaction_id != expected_tid
        || !matches!(ev.event_type, 0x10 | 0xA0)
        || ev.payload.len() < 2
    {
        return None;
    }

    let charger = ev.payload[0];
    let percent = ev.payload[1];
    if percent == 0xFF {
        return Some(ExtraHeadsetReading::Sleeping);
    }
    if percent > 100 {
        return None;
    }

    let charging = if charger != 0 {
        ChargingState::Charging
    } else {
        ChargingState::Discharging
    };
    Some(ExtraHeadsetReading::Online { percent, charging })
}

fn query_sony_inzone(dev: &HidDevice) -> Option<ExtraHeadsetReading> {
    let tid = next_sony_inzone_tid();
    let cmd = build_sony_inzone_command(0x41, 0x04, 0x01, tid, &[]);
    if dev.write(&cmd).is_err() {
        return None;
    }

    let mut buf = [0u8; 64];
    for _ in 0..10 {
        let Ok(n) = dev.read_timeout(&mut buf, 200) else {
            break;
        };
        if n == 0 {
            break;
        }
        if let Some(reading) =
            parse_sony_inzone_event(&buf[..n]).and_then(|ev| parse_sony_inzone_battery(&ev, tid))
        {
            return Some(reading);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Protocol 2: EPOS H3PRO Hybrid (epos_h3pro_hybrid.hpp)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EposFrame {
    pub type_id: u16,
    pub target: u16,
    pub group: u16,
    pub command: u16,
    pub values: Vec<u16>,
}

pub fn epos_crc8(data: &[u8]) -> u8 {
    let mut crc: u8 = 0xFF;
    for &byte in data {
        crc ^= byte;
        for _ in 0..8 {
            if crc & 0x80 != 0 {
                crc = (crc << 1) ^ 0x07;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

pub fn build_epos_h3pro_request(target: u16, group: u16, command: u16) -> [u8; 107] {
    let mut report = [0u8; 107];
    let [group_lo, group_hi] = group.to_le_bytes();
    let [cmd_lo, cmd_hi] = command.to_le_bytes();
    let payload = [group_lo, group_hi, cmd_lo, cmd_hi];
    let crc = u16::from(epos_crc8(&payload));

    report[0] = 0x01;
    report[1] = 0xEB;
    report[2] = 0xFE;
    report[3..5].copy_from_slice(&0x0001u16.to_le_bytes());
    report[5..7].copy_from_slice(&0x0004u16.to_le_bytes());
    report[7..9].copy_from_slice(&target.to_le_bytes());
    report[9..11].copy_from_slice(&4u16.to_le_bytes());
    report[11..13].copy_from_slice(&crc.to_le_bytes());
    report[13..17].copy_from_slice(&payload);
    report
}

pub fn parse_epos_h3pro_frame(report: &[u8]) -> Option<EposFrame> {
    if report.len() < 13 || report[0] != 0x01 || report[1] != 0xEB || report[2] != 0xFE {
        return None;
    }

    let length = u16::from_le_bytes([report[9], report[10]]) as usize;
    if length < 4 || (length & 1) != 0 || 13 + length > report.len() {
        return None;
    }

    let payload = &report[13..13 + length];
    let expected_crc = u16::from_le_bytes([report[11], report[12]]);
    if expected_crc != u16::from(epos_crc8(payload)) {
        return None;
    }

    let type_id = u16::from_le_bytes([report[5], report[6]]);
    let target = u16::from_le_bytes([report[7], report[8]]);
    let group = u16::from_le_bytes([payload[0], payload[1]]);
    let command = u16::from_le_bytes([payload[2], payload[3]]);
    let values = payload[4..]
        .as_chunks::<2>()
        .0
        .iter()
        .copied()
        .map(u16::from_le_bytes)
        .collect();

    Some(EposFrame {
        type_id,
        target,
        group,
        command,
        values,
    })
}

enum EposReply {
    Values(Vec<u16>),
    Offline,
}

fn send_epos_h3pro(dev: &HidDevice, target: u16, group: u16, command: u16) -> Option<EposReply> {
    let req = build_epos_h3pro_request(target, group, command);
    if dev.write(&req).is_err() {
        return None;
    }

    let mut buf = [0u8; 128];
    for _ in 0..10 {
        let Ok(n) = dev.read_timeout(&mut buf, 200) else {
            break;
        };
        if n == 0 {
            break;
        }
        let Some(frame) = parse_epos_h3pro_frame(&buf[..n]) else {
            continue;
        };
        if frame.group != group || frame.command != command {
            continue;
        }
        if target == 0x0005 && frame.target == 0x0001 {
            return Some(EposReply::Offline);
        }
        if frame.target == target.saturating_sub(1) {
            return Some(EposReply::Values(frame.values));
        }
    }
    None
}

fn query_epos_h3pro(dev: &HidDevice, is_dongle: bool) -> Option<ExtraHeadsetReading> {
    if is_dongle {
        match send_epos_h3pro(dev, 0x0001, 0x01, 0x09)? {
            EposReply::Values(v) if v.len() == 1 => {
                if v[0] == 0 {
                    return Some(ExtraHeadsetReading::Sleeping);
                }
            }
            _ => return None,
        }
    }

    let target = if is_dongle { 0x0005 } else { 0x0001 };
    match send_epos_h3pro(dev, target, 0x12, 0x03)? {
        EposReply::Offline => Some(ExtraHeadsetReading::Sleeping),
        EposReply::Values(v) if v.len() == 1 && v[0] <= 100 => {
            let charging = if is_dongle {
                ChargingState::Discharging
            } else {
                ChargingState::Unknown
            };
            Some(ExtraHeadsetReading::Online {
                percent: v[0] as u8,
                charging,
            })
        }
        EposReply::Values(_) => None,
    }
}

// ---------------------------------------------------------------------------
// Protocol 3: MCHOSE X9 Wireless (mchose_x9.hpp)
// ---------------------------------------------------------------------------

pub fn parse_mchose_x9_battery(buf: &[u8]) -> Option<ExtraHeadsetReading> {
    if buf.len() < 4 || buf[0] != 0x55 || buf[1] != 0x65 || buf[3] != 0x02 || buf[2] > 100 {
        return None;
    }
    Some(ExtraHeadsetReading::Online {
        percent: buf[2],
        charging: ChargingState::Unknown,
    })
}

fn query_mchose_x9(dev: &HidDevice) -> Option<ExtraHeadsetReading> {
    crate::write_and_read_matching(
        dev,
        &[0x55, 0x65, 0x01],
        64,
        180,
        10,
        parse_mchose_x9_battery,
    )
}

// ---------------------------------------------------------------------------
// Protocol 4: ATK Neptune N9 V2 Ultra (atk_neptune_n9_v2_ultra.hpp)
// ---------------------------------------------------------------------------

pub fn parse_atk_neptune_battery(buf: &[u8]) -> Option<ExtraHeadsetReading> {
    if buf.len() < 5
        || buf[0] != 0x55
        || buf[1] != 0x65
        || !matches!(buf[3], 0x02 | 0x03)
        || buf[2] > 100
    {
        return None;
    }
    let charging = if buf[3] == 0x03 {
        ChargingState::Charging
    } else {
        ChargingState::Discharging
    };
    Some(ExtraHeadsetReading::Online {
        percent: buf[2],
        charging,
    })
}

fn query_atk_neptune(dev: &HidDevice) -> Option<ExtraHeadsetReading> {
    crate::write_and_read_matching(
        dev,
        &[0x55, 0x65, 0x01],
        64,
        180,
        10,
        parse_atk_neptune_battery,
    )
}

// ---------------------------------------------------------------------------
// Protocol 5: FIFINE HT6 Wireless (fifine_ht6.hpp)
// ---------------------------------------------------------------------------

pub fn parse_fifine_ht6_battery(buf: &[u8]) -> Option<ExtraHeadsetReading> {
    if buf.len() < 4 || buf[0] != 0x55 || (buf[1] != 0x65 && buf[1] != 0x0A && buf[3] != 0x1A) {
        return None;
    }
    if buf[1] == 0x0A || buf[3] == 0x1A {
        return Some(ExtraHeadsetReading::Sleeping);
    }
    if buf[2] > 100 {
        return None;
    }
    let charging = if buf[3] == 0x03 {
        ChargingState::Charging
    } else {
        ChargingState::Discharging
    };
    Some(ExtraHeadsetReading::Online {
        percent: buf[2],
        charging,
    })
}

fn query_fifine_ht6(dev: &HidDevice) -> Option<ExtraHeadsetReading> {
    crate::write_and_read_matching(
        dev,
        &[0x55, 0x65, 0x01, 0x00],
        64,
        180,
        10,
        parse_fifine_ht6_battery,
    )
}

// ---------------------------------------------------------------------------
// Protocol 6: Lenovo Wireless VoIP Headset (lenovo_wireless_voip.hpp)
// ---------------------------------------------------------------------------

pub fn build_lenovo_voip_status_request() -> [u8; 61] {
    let mut req = [0u8; 61];
    req[0] = 0x24;
    req[1] = 0x01;
    req
}

pub fn parse_lenovo_voip_battery(buf: &[u8]) -> Option<ExtraHeadsetReading> {
    if buf.len() < 8 || buf[0] != 0x27 || buf[1] != 0x01 {
        return None;
    }
    if buf[2] != 0 {
        return Some(ExtraHeadsetReading::Sleeping);
    }
    if buf[7] > 100 {
        return None;
    }
    Some(ExtraHeadsetReading::Online {
        percent: buf[7],
        charging: ChargingState::Unknown,
    })
}

fn query_lenovo_voip(dev: &HidDevice) -> Option<ExtraHeadsetReading> {
    let req = build_lenovo_voip_status_request();
    if dev.send_feature_report(&req).is_err() {
        return None;
    }

    let mut buf = [0u8; 61];
    for _ in 0..8 {
        let Ok(n) = dev.read_timeout(&mut buf, 200) else {
            break;
        };
        if n == 0 {
            break;
        }
        if let Some(reading) = parse_lenovo_voip_battery(&buf[..n]) {
            return Some(reading);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Protocol 7: MOONDROP GM01 Pro (moondrop_gm01_pro.hpp)
// ---------------------------------------------------------------------------

pub fn parse_moondrop_link(buf: &[u8]) -> Option<bool> {
    if buf.len() < 5 || buf[0] != 0x4B || buf[1] != 0x80 || buf[2] != 0x31 || buf[3] != 0x01 {
        return None;
    }
    Some(buf[4] != 0)
}

pub fn parse_moondrop_battery(buf: &[u8]) -> Option<ExtraHeadsetReading> {
    if buf.len() < 10
        || buf[0] != 0x4B
        || buf[1] != 0x80
        || buf[2] != 0x27
        || buf[3] != 0x06
        || buf[9] > 100
    {
        return None;
    }
    Some(ExtraHeadsetReading::Online {
        percent: buf[9],
        charging: ChargingState::Unknown,
    })
}

fn query_moondrop_gm01_pro(dev: &HidDevice) -> Option<ExtraHeadsetReading> {
    let linked = crate::write_and_read_matching(
        dev,
        &[0x4B, 0x80, 0x31, 0x00],
        64,
        200,
        10,
        parse_moondrop_link,
    )?;
    if !linked {
        return Some(ExtraHeadsetReading::Sleeping);
    }

    std::thread::sleep(Duration::from_millis(50));

    crate::write_and_read_matching(
        dev,
        &[0x4B, 0x80, 0x27, 0x00],
        64,
        200,
        10,
        parse_moondrop_battery,
    )
}

// ---------------------------------------------------------------------------
// Public Vendor Poller
// ---------------------------------------------------------------------------

pub fn poll_extra_headset_with_status(
    dev: &HidDevice,
    info: &DeviceInfo,
    now: u64,
) -> VendorPollStatus {
    let Some(model) = find_extra_headset_model(info.vendor_id(), info.product_id()) else {
        return VendorPollStatus::NotApplicable;
    };

    if !matches_extra_headset_interface(
        model,
        info.usage_page(),
        info.usage(),
        info.interface_number(),
    ) {
        return VendorPollStatus::NotApplicable;
    }

    // MOONDROP GM01 Pro shares UP 0x000C / U 0x0001 with its 3-byte Consumer Control volume collection.
    if model.protocol == ExtraHeadsetProtocol::MoondropGm01Pro
        && inspect_device_reports(dev)
            .is_some_and(|desc| desc.max_output_bytes() < 3 || desc.max_input_bytes() < 9)
    {
        return VendorPollStatus::NotApplicable;
    }

    let reading = match model.protocol {
        ExtraHeadsetProtocol::SonyInzone => query_sony_inzone(dev),
        ExtraHeadsetProtocol::EposH3Pro => {
            query_epos_h3pro(dev, model.connection == ConnectionKind::UsbDongle)
        }
        ExtraHeadsetProtocol::MchoseX9 => query_mchose_x9(dev),
        ExtraHeadsetProtocol::AtkNeptuneN9 => query_atk_neptune(dev),
        ExtraHeadsetProtocol::FifineHt6 => query_fifine_ht6(dev),
        ExtraHeadsetProtocol::LenovoVoip => query_lenovo_voip(dev),
        ExtraHeadsetProtocol::MoondropGm01Pro => query_moondrop_gm01_pro(dev),
    };

    match reading {
        Some(ExtraHeadsetReading::Online { percent, charging }) => {
            let serial = crate::device_serial_or_vid_pid(info);
            let id = format!("{}:{:04x}:{serial}", model.id_prefix, model.pid);
            let raw_name =
                Some(crate::clean_product_name(info).unwrap_or_else(|| model.name.to_string()));
            let device = crate::build_hid_device(
                id,
                raw_name,
                DeviceCategory::Headphones,
                model.connection,
                percent,
                charging,
                None,
                model.source,
                now,
            );
            VendorPollStatus::Matched(vec![device])
        }
        Some(ExtraHeadsetReading::Sleeping) | None => {
            VendorPollStatus::Sleeping(format!("{} headset powered off or sleeping", model.name))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_sony_event_packet(
        address: u8,
        event_id: u8,
        event_type: u8,
        tid: u16,
        payload: &[u8],
    ) -> Vec<u8> {
        let hid_length = 12 + payload.len();
        let mut buf = vec![0u8; 64];
        buf[0] = 0x02;
        buf[1] = hid_length as u8;
        buf[2] = 0x04;
        buf[3] = 0xFF;
        buf[4] = (9 + payload.len()) as u8;
        buf[5] = 0x00;
        buf[6] = 0x96;
        buf[7] = 0xC3;
        buf[8] = address;
        buf[9] = event_id;
        buf[10] = event_type;
        buf[11..13].copy_from_slice(&tid.to_le_bytes());
        buf[13..13 + payload.len()].copy_from_slice(payload);
        buf[hid_length + 1] = buf[5..=hid_length]
            .iter()
            .fold(0u8, |acc, &b| acc.wrapping_add(b));
        buf
    }

    fn make_epos_frame_report(
        type_id: u16,
        target: u16,
        group: u16,
        command: u16,
        values: &[u16],
    ) -> Vec<u8> {
        let mut payload = Vec::with_capacity(4 + values.len() * 2);
        payload.extend_from_slice(&group.to_le_bytes());
        payload.extend_from_slice(&command.to_le_bytes());
        for &val in values {
            payload.extend_from_slice(&val.to_le_bytes());
        }
        let crc = u16::from(epos_crc8(&payload));

        let mut report = vec![0u8; 107];
        report[0] = 0x01;
        report[1] = 0xEB;
        report[2] = 0xFE;
        report[3..5].copy_from_slice(&0x0001u16.to_le_bytes());
        report[5..7].copy_from_slice(&type_id.to_le_bytes());
        report[7..9].copy_from_slice(&target.to_le_bytes());
        report[9..11].copy_from_slice(&(payload.len() as u16).to_le_bytes());
        report[11..13].copy_from_slice(&crc.to_le_bytes());
        report[13..13 + payload.len()].copy_from_slice(&payload);
        report
    }

    #[test]
    fn registry_resolves_all_nine_models_and_rejects_unknown() {
        let cases = [
            (
                SONY_VENDOR_ID,
                0x0EBF,
                "Sony INZONE H5",
                ExtraHeadsetProtocol::SonyInzone,
                ConnectionKind::UsbDongle,
                "hid-sony-inzone",
                "sony-inzone",
            ),
            (
                SONY_VENDOR_ID,
                0x0FA8,
                "Sony INZONE H9 II",
                ExtraHeadsetProtocol::SonyInzone,
                ConnectionKind::UsbDongle,
                "hid-sony-inzone",
                "sony-inzone",
            ),
            (
                EPOS_VENDOR_ID,
                0x0303,
                "EPOS H3PRO Hybrid",
                ExtraHeadsetProtocol::EposH3Pro,
                ConnectionKind::UsbDongle,
                "hid-epos",
                "epos",
            ),
            (
                EPOS_VENDOR_ID,
                0x0101,
                "EPOS H3PRO Hybrid",
                ExtraHeadsetProtocol::EposH3Pro,
                ConnectionKind::WiredUsb,
                "hid-epos",
                "epos",
            ),
            (
                MCHOSE_VENDOR_ID,
                0x6045,
                "MCHOSE X9 Wireless",
                ExtraHeadsetProtocol::MchoseX9,
                ConnectionKind::UsbDongle,
                "hid-mchose",
                "mchose",
            ),
            (
                ATK_VENDOR_ID,
                0x12D6,
                "ATK Neptune N9 V2 Ultra",
                ExtraHeadsetProtocol::AtkNeptuneN9,
                ConnectionKind::UsbDongle,
                "hid-atk",
                "atk",
            ),
            (
                FIFINE_VENDOR_ID,
                0x00C3,
                "FIFINE HT6 Wireless",
                ExtraHeadsetProtocol::FifineHt6,
                ConnectionKind::UsbDongle,
                "hid-fifine",
                "fifine",
            ),
            (
                LENOVO_VENDOR_ID,
                0xA07D,
                "Lenovo Wireless VoIP Headset",
                ExtraHeadsetProtocol::LenovoVoip,
                ConnectionKind::UsbDongle,
                "hid-lenovo",
                "lenovo",
            ),
            (
                MOONDROP_VENDOR_ID,
                0x0133,
                "MOONDROP GM01 Pro",
                ExtraHeadsetProtocol::MoondropGm01Pro,
                ConnectionKind::UsbDongle,
                "hid-moondrop",
                "moondrop",
            ),
        ];

        assert_eq!(EXTRA_HEADSET_MODELS.len(), cases.len());
        for (vid, pid, name, protocol, connection, source, id_prefix) in cases {
            let model = find_extra_headset_model(vid, pid).expect("model should resolve");
            assert_eq!(model.name, name);
            assert_eq!(model.protocol, protocol);
            assert_eq!(model.connection, connection);
            assert_eq!(model.source, source);
            assert_eq!(model.id_prefix, id_prefix);
            assert!(matches_extra_headset_interface(
                model,
                model.usage_page,
                model.usage_id,
                model.interface_number,
            ));
        }

        assert!(find_extra_headset_model(SONY_VENDOR_ID, 0x0CE6).is_none());
        assert!(find_extra_headset_model(0x1234, 0x5678).is_none());
    }

    #[test]
    fn sony_inzone_command_builder_sets_header_and_checksum() {
        let cmd = build_sony_inzone_command(0x41, 0x04, 0x01, 0x0042, &[]);
        assert_eq!(cmd[0], 0x02);
        assert_eq!(cmd[1], 12);
        assert_eq!(cmd[2], 0x01);
        assert_eq!(cmd[3], 0x00);
        assert_eq!(cmd[4], 0xFC);
        assert_eq!(cmd[5], 8);
        assert_eq!(cmd[6], 0x96);
        assert_eq!(cmd[7], 0xC3);
        assert_eq!(cmd[8], 0x41);
        assert_eq!(cmd[9], 0x04);
        assert_eq!(cmd[10], 0x01);
        assert_eq!(&cmd[11..13], &0x0042u16.to_le_bytes());

        let expected_sum: u8 = [0x96u8, 0xC3, 0x41, 0x04, 0x01, 0x42, 0x00]
            .iter()
            .fold(0u8, |acc, &b| acc.wrapping_add(b));
        assert_eq!(cmd[13], expected_sum);

        let with_payload = build_sony_inzone_command(0x41, 0x04, 0x01, 0x0102, &[0xAA, 0xBB]);
        assert_eq!(with_payload[1], 14);
        assert_eq!(with_payload[5], 10);
        assert_eq!(&with_payload[13..15], &[0xAA, 0xBB]);
        let payload_sum = with_payload[6..=14]
            .iter()
            .fold(0u8, |acc, &b| acc.wrapping_add(b));
        assert_eq!(with_payload[15], payload_sum);
    }

    #[test]
    fn sony_inzone_event_and_battery_parsing() {
        let charging_pkt = make_sony_event_packet(0x14, 0x04, 0x10, 0x0007, &[0x01, 78]);
        let ev = parse_sony_inzone_event(&charging_pkt).expect("valid charging event");
        assert_eq!(ev.event_id, 0x04);
        assert_eq!(ev.event_type, 0x10);
        assert_eq!(ev.address, 0x14);
        assert_eq!(ev.transaction_id, 0x0007);
        assert_eq!(ev.payload, vec![0x01, 78]);
        assert_eq!(
            parse_sony_inzone_battery(&ev, 0x0007),
            Some(ExtraHeadsetReading::Online {
                percent: 78,
                charging: ChargingState::Charging,
            })
        );

        let discharging_pkt = make_sony_event_packet(0x14, 0x04, 0xA0, 0x0008, &[0x00, 42]);
        let ev_dis = parse_sony_inzone_event(&discharging_pkt).expect("valid discharging event");
        assert_eq!(
            parse_sony_inzone_battery(&ev_dis, 0x0008),
            Some(ExtraHeadsetReading::Online {
                percent: 42,
                charging: ChargingState::Discharging,
            })
        );

        let offline_pkt = make_sony_event_packet(0x14, 0x04, 0x10, 0x0009, &[0x00, 0xFF]);
        let ev_off = parse_sony_inzone_event(&offline_pkt).expect("valid offline event");
        assert_eq!(
            parse_sony_inzone_battery(&ev_off, 0x0009),
            Some(ExtraHeadsetReading::Sleeping)
        );

        // Wrong TID / unsolicited TID = 1 must be skipped
        let unsolicited_pkt = make_sony_event_packet(0x14, 0x04, 0x10, 1, &[0x00, 50]);
        let ev_unsolicited = parse_sony_inzone_event(&unsolicited_pkt).expect("parses event");
        assert!(parse_sony_inzone_battery(&ev_unsolicited, 0x0009).is_none());

        // Bad checksum rejected
        let mut bad_checksum = charging_pkt;
        bad_checksum[15] ^= 0xFF;
        assert!(parse_sony_inzone_event(&bad_checksum).is_none());

        // Destination != PC (upper nibble != 0x1) rejected
        let wrong_dest = make_sony_event_packet(0x41, 0x04, 0x10, 0x0007, &[0x00, 50]);
        assert!(parse_sony_inzone_event(&wrong_dest).is_none());

        // Out-of-range percent rejected
        let bad_pct_pkt = make_sony_event_packet(0x14, 0x04, 0x10, 0x000A, &[0x00, 101]);
        let ev_bad_pct = parse_sony_inzone_event(&bad_pct_pkt).expect("valid event frame");
        assert!(parse_sony_inzone_battery(&ev_bad_pct, 0x000A).is_none());
    }

    #[test]
    fn epos_crc8_request_builder_and_frame_parser() {
        // Known CRC-8 (poly 0x07, init 0xFF) vectors
        assert_eq!(epos_crc8(&[]), 0xFF);
        assert_eq!(epos_crc8(&[0xFF]), 0x00);
        assert_eq!(epos_crc8(&[0xFE]), 0x07);
        assert_eq!(epos_crc8(&[0x00]), 0xF3);

        let battery_payload = [0x12u8, 0x00, 0x03, 0x00];
        let crc = epos_crc8(&battery_payload);
        assert_ne!(crc, epos_crc8(&[0x12, 0x00, 0x04, 0x00]));

        let req = build_epos_h3pro_request(0x0005, 0x12, 0x03);
        assert_eq!(req.len(), 107);
        assert_eq!(&req[0..3], &[0x01, 0xEB, 0xFE]);
        assert_eq!(u16::from_le_bytes([req[3], req[4]]), 0x0001);
        assert_eq!(u16::from_le_bytes([req[5], req[6]]), 0x0004);
        assert_eq!(u16::from_le_bytes([req[7], req[8]]), 0x0005);
        assert_eq!(u16::from_le_bytes([req[9], req[10]]), 4);
        assert_eq!(u16::from_le_bytes([req[11], req[12]]), u16::from(crc));
        assert_eq!(&req[13..17], &battery_payload);

        // Valid battery reply from headset through dongle (target = 0x0004)
        let reply = make_epos_frame_report(0x0004, 0x0004, 0x12, 0x03, &[82]);
        let parsed = parse_epos_h3pro_frame(&reply).expect("valid epos reply");
        assert_eq!(
            parsed,
            EposFrame {
                type_id: 0x0004,
                target: 0x0004,
                group: 0x12,
                command: 0x03,
                values: vec![82],
            }
        );

        // Dongle unanswered frame (target == 0x0001) decodes cleanly with empty values
        let unanswered = make_epos_frame_report(0x0004, 0x0001, 0x12, 0x03, &[]);
        let parsed_unanswered =
            parse_epos_h3pro_frame(&unanswered).expect("valid dongle unanswered frame");
        assert_eq!(parsed_unanswered.target, 0x0001);
        assert_eq!(parsed_unanswered.group, 0x12);
        assert_eq!(parsed_unanswered.command, 0x03);
        assert!(parsed_unanswered.values.is_empty());

        // Bad CRC rejected
        let mut bad_crc = reply.clone();
        bad_crc[11] ^= 0x01;
        assert!(parse_epos_h3pro_frame(&bad_crc).is_none());

        // Truncated frames rejected
        assert!(parse_epos_h3pro_frame(&reply[..12]).is_none());
        assert!(parse_epos_h3pro_frame(&reply[..18]).is_none());

        // Odd length rejected
        let mut odd_len = reply;
        odd_len[9..11].copy_from_slice(&5u16.to_le_bytes());
        assert!(parse_epos_h3pro_frame(&odd_len).is_none());
    }

    #[test]
    fn mchose_x9_battery_parsing() {
        let valid = [0x55, 0x65, 85, 0x02, 0x00, 0x00];
        assert_eq!(
            parse_mchose_x9_battery(&valid),
            Some(ExtraHeadsetReading::Online {
                percent: 85,
                charging: ChargingState::Unknown,
            })
        );

        // Unrelated telemetry (buf[3] != 0x02) skipped
        assert!(parse_mchose_x9_battery(&[0x55, 0x65, 85, 0x01]).is_none());
        assert!(parse_mchose_x9_battery(&[0x55, 0x65, 85, 0x03]).is_none());

        // Out-of-range > 100% rejected
        assert!(parse_mchose_x9_battery(&[0x55, 0x65, 101, 0x02]).is_none());

        // Too short or wrong prefix rejected
        assert!(parse_mchose_x9_battery(&[0x55, 0x65, 50]).is_none());
        assert!(parse_mchose_x9_battery(&[0x54, 0x65, 50, 0x02]).is_none());
    }

    #[test]
    fn atk_neptune_n9_battery_parsing_real_fixtures() {
        let discharging = [0x55, 0x65, 0x5A, 0x02, 0x01, 0x00, 0x00, 0x02, 0x00, 0x04];
        assert_eq!(
            parse_atk_neptune_battery(&discharging),
            Some(ExtraHeadsetReading::Online {
                percent: 90,
                charging: ChargingState::Discharging,
            })
        );

        let charging = [0x55, 0x65, 0x64, 0x03, 0x01, 0x00, 0x00, 0x02, 0x00, 0x04];
        assert_eq!(
            parse_atk_neptune_battery(&charging),
            Some(ExtraHeadsetReading::Online {
                percent: 100,
                charging: ChargingState::Charging,
            })
        );

        // Unrelated buf[3] == 0x01 skipped
        let unrelated = [0x55, 0x65, 0x5A, 0x01, 0x01, 0x00, 0x00, 0x02, 0x00, 0x04];
        assert!(parse_atk_neptune_battery(&unrelated).is_none());

        // Out-of-range > 100% and too-short packets rejected
        assert!(parse_atk_neptune_battery(&[0x55, 0x65, 101, 0x02, 0x01]).is_none());
        assert!(parse_atk_neptune_battery(&[0x55, 0x65, 50, 0x02]).is_none());
    }

    #[test]
    fn fifine_ht6_battery_and_offline_parsing() {
        let discharging = [0x55, 0x65, 76, 0x02, 0x01, 0x00];
        assert_eq!(
            parse_fifine_ht6_battery(&discharging),
            Some(ExtraHeadsetReading::Online {
                percent: 76,
                charging: ChargingState::Discharging,
            })
        );

        let charging = [0x55, 0x65, 100, 0x03, 0x01, 0x00];
        assert_eq!(
            parse_fifine_ht6_battery(&charging),
            Some(ExtraHeadsetReading::Online {
                percent: 100,
                charging: ChargingState::Charging,
            })
        );

        // Headphones off (buf[1] == 0x0A) or wireless link lost (buf[3] == 0x1A)
        assert_eq!(
            parse_fifine_ht6_battery(&[0x55, 0x0A, 0x00, 0x00]),
            Some(ExtraHeadsetReading::Sleeping)
        );
        assert_eq!(
            parse_fifine_ht6_battery(&[0x55, 0x65, 0x00, 0x1A]),
            Some(ExtraHeadsetReading::Sleeping)
        );
        assert_eq!(
            parse_fifine_ht6_battery(&[0x55, 0x06, 0x00, 0x1A]),
            Some(ExtraHeadsetReading::Sleeping)
        );

        // Unrelated LED telemetry, >100%, wrong report ID, or short packet rejected
        assert!(parse_fifine_ht6_battery(&[0x55, 0x06, 0x01, 0x02]).is_none());
        assert!(parse_fifine_ht6_battery(&[0x55, 0x65, 101, 0x02]).is_none());
        assert!(parse_fifine_ht6_battery(&[0x54, 0x65, 50, 0x02]).is_none());
        assert!(parse_fifine_ht6_battery(&[0x55, 0x65, 50]).is_none());
    }

    #[test]
    fn lenovo_voip_request_and_battery_parsing() {
        let req = build_lenovo_voip_status_request();
        assert_eq!(req.len(), 61);
        assert_eq!(req[0], 0x24);
        assert_eq!(req[1], 0x01);
        assert!(req[2..].iter().all(|&b| b == 0));

        let mut online = [0u8; 61];
        online[0] = 0x27;
        online[1] = 0x01;
        online[2] = 0x00;
        online[7] = 84;
        assert_eq!(
            parse_lenovo_voip_battery(&online),
            Some(ExtraHeadsetReading::Online {
                percent: 84,
                charging: ChargingState::Unknown,
            })
        );

        // Non-zero error byte indicates headset disconnected from receiver
        let mut offline = online;
        offline[2] = 0x01;
        assert_eq!(
            parse_lenovo_voip_battery(&offline),
            Some(ExtraHeadsetReading::Sleeping)
        );

        // Wrong report ID, wrong command echo, >100%, or short report rejected
        let mut wrong_cmd = online;
        wrong_cmd[1] = 0x0E;
        assert!(parse_lenovo_voip_battery(&wrong_cmd).is_none());

        let mut wrong_id = online;
        wrong_id[0] = 0x24;
        assert!(parse_lenovo_voip_battery(&wrong_id).is_none());

        let mut over = online;
        over[7] = 101;
        assert!(parse_lenovo_voip_battery(&over).is_none());

        assert!(parse_lenovo_voip_battery(&online[..7]).is_none());
    }

    #[test]
    fn moondrop_gm01_pro_link_and_battery_parsing() {
        assert_eq!(
            parse_moondrop_link(&[0x4B, 0x80, 0x31, 0x01, 0x01]),
            Some(true)
        );
        assert_eq!(
            parse_moondrop_link(&[0x4B, 0x80, 0x31, 0x01, 0x00]),
            Some(false)
        );
        assert!(parse_moondrop_link(&[0x4B, 0x80, 0x31, 0x02, 0x01]).is_none());
        assert!(parse_moondrop_link(&[0x4B, 0x80, 0x27, 0x01, 0x01]).is_none());
        assert!(parse_moondrop_link(&[0x4B, 0x80, 0x31, 0x01]).is_none());

        let battery_reply = [0x4B, 0x80, 0x27, 0x06, 0x00, 0x00, 0x00, 0x00, 0x01, 0x32];
        assert_eq!(
            parse_moondrop_battery(&battery_reply),
            Some(ExtraHeadsetReading::Online {
                percent: 50,
                charging: ChargingState::Unknown,
            })
        );

        // Wrong data length, wrong command, >100%, or short report rejected
        assert!(parse_moondrop_battery(&[
            0x4B, 0x80, 0x27, 0x05, 0x00, 0x00, 0x00, 0x00, 0x01, 50
        ])
        .is_none());
        assert!(parse_moondrop_battery(&[
            0x4B, 0x80, 0x31, 0x06, 0x00, 0x00, 0x00, 0x00, 0x01, 50
        ])
        .is_none());
        assert!(parse_moondrop_battery(&[
            0x4B, 0x80, 0x27, 0x06, 0x00, 0x00, 0x00, 0x00, 0x01, 101
        ])
        .is_none());
        assert!(parse_moondrop_battery(&battery_reply[..9]).is_none());
    }
}
