//! Read-only vendor HID battery protocols for OEM mouse platforms and Apple Magic peripherals.
//!
//! Supported families (strictly read-only queries — never changes DPI, LEDs, mode, or pairing):
//! - **Keychron mice** (`0x3434`): 8K Ultra-Link / Link-KM Type-C / 8K cables (`UP 0xFFC1`),
//!   4K Nordic receiver (`0xD038`, `UP 0xFF0A`), 1K Telink receivers (`0xD030`/`0xD031`, `UP 0x008C`),
//!   and Nape Pro (`0x0440` / Link-KM `0xD026`, `UP 0xFF60`).
//! - **Pulsar X2 V3 / X2 V3 eS / Xlite V4 / X3** (`0x3710`, Sonix 64B feature on `UP 0xFFFF`).
//! - **MCHOSE V2 & V3** (`0x5253` & `0x3837` on `UP 0xFF01`).
//! - **ATK / VXE BitMouse** (`0x373B` on `UP 0xFF05` only — never collides with `compx_hid` `0xFF02`).
//! - **MSI Versa 300 Elite & Clutch GM31** (`0x0DB0`, interface 1).
//! - **Telink / Nordic / Sinowealth / Togran / Artery OEM mice**:
//!   Machenike L7, Darmoshark M3 / M3S / M3S Pro, AJAZZ AJ179, AULA SC580,
//!   Delux M800 Pro, Niceboy MW400, Sinowealth/Redragon `0x258A:0x002F`,
//!   DAREU A980 Pro (`0x260D`), Royal Kludge MG6 Pro (`0x2E3C`).
//! - **Apple Magic Keyboard / Trackpad / Mouse** (`0x05AC` / `0x004C`, strictly allowlisted
//!   Apple Magic PIDs, never matching `0x05AC:0x024F` SONiX keyboards; reads Report `0x90`).

use crate::hid_report_battery::{inspect_device_reports, ReportDescriptorInfo};
use crate::VendorPollStatus;
use battmon_core::{ChargingState, ConnectionKind, DeviceBattery, DeviceCategory};
use hidapi::{DeviceInfo, HidDevice};
use std::sync::atomic::{AtomicU8, Ordering};
use std::thread;
use std::time::Duration;

// ---- Vendor IDs ----

pub const VID_KEYCHRON: u16 = 0x3434;
pub const VID_TELINK: u16 = 0x248A;
pub const VID_NORDIC: u16 = 0x1915;
pub const VID_PULSAR: u16 = 0x3710;
pub const VID_MCHOSE_V1: u16 = 0x5253;
pub const VID_MCHOSE_V2: u16 = 0x3837;
pub const VID_ATK_BITMOUSE: u16 = 0x373B;
pub const VID_MSI: u16 = 0x0DB0;
pub const VID_AJAZZ_RX: u16 = 0x249A;
pub const VID_AULA_RX: u16 = 0x089D;
pub const VID_AULA_CABLE: u16 = 0x088D;
pub const VID_SINOWEALTH: u16 = 0x258A;
pub const VID_DAREU: u16 = 0x260D;
pub const VID_ARTERY_RK: u16 = 0x2E3C;
pub const VID_APPLE_USB: u16 = 0x05AC;
pub const VID_APPLE_BT: u16 = 0x004C;

/// Parsed battery outcome for an OEM platform mouse or Apple Magic device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OemBatteryReading {
    Online {
        percent: Option<u8>,
        charging: ChargingState,
        voltage_mv: Option<u16>,
    },
    Sleeping,
}

// ---- Shared helpers ----

fn le_u16(d: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([d[at], d[at + 1]])
}

fn byte_sum(bytes: &[u8]) -> u32 {
    bytes.iter().map(|&b| u32::from(b)).sum()
}

fn xor_bytes(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |acc, &b| acc ^ b)
}

fn strip_optional_id0(buf: &[u8], expected_payload_len: usize) -> &[u8] {
    if buf.len() > expected_payload_len && buf[0] == 0x00 {
        &buf[1..]
    } else {
        buf
    }
}

fn get_feature_buf(dev: &HidDevice, report_id: u8, len: usize) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; len];
    buf[0] = report_id;
    let n = dev.get_feature_report(&mut buf).ok()?;
    if n == 0 {
        return None;
    }
    buf.truncate(n);
    Some(buf)
}

fn usage_matches(usage_page: u16, usage: u16, expected_page: u16, expected_usage: u16) -> bool {
    if usage_page == expected_page && (expected_usage == 0 || usage == expected_usage || usage == 0)
    {
        return true;
    }
    cfg!(target_os = "linux") && usage_page == 0
}

fn battery_reading(level: u8, charging: bool, full: bool) -> OemBatteryReading {
    if level > 100 || (level == 0 && !charging && !full) {
        return OemBatteryReading::Sleeping;
    }
    let state = if full {
        ChargingState::Full
    } else if charging {
        ChargingState::Charging
    } else {
        ChargingState::Discharging
    };
    OemBatteryReading::Online {
        percent: Some(level),
        charging: state,
        voltage_mv: None,
    }
}

/// Bit 7 = charging, bits 0..=6 = percentage (`0..=100`).
pub fn parse_power_byte(b: u8) -> OemBatteryReading {
    battery_reading(b & 0x7F, (b & 0x80) != 0, false)
}

/// Parses up to three 5-byte receiver slots `(vid, pid, status)` starting at `offset`.
pub fn parse_receiver_slots(r: &[u8], offset: usize, big_endian: bool) -> Vec<(u16, u16, u8)> {
    let word = |a: u8, b: u8| {
        if big_endian {
            u16::from_be_bytes([a, b])
        } else {
            u16::from_le_bytes([a, b])
        }
    };
    let (chunks, _) = r.get(offset..).unwrap_or_default().as_chunks::<5>();
    chunks
        .iter()
        .take(3)
        .map(|s| (word(s[0], s[1]), word(s[2], s[3]), s[4]))
        .filter(|&(vid, pid, _)| vid != 0 || pid != 0)
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn build_oem_device(
    id: String,
    raw_name: Option<String>,
    category: DeviceCategory,
    connection: ConnectionKind,
    percent: Option<u8>,
    charging: ChargingState,
    voltage_mv: Option<u16>,
    source: &str,
    now: u64,
) -> DeviceBattery {
    match percent {
        Some(pct) => crate::build_hid_device(
            id, raw_name, category, connection, pct, charging, voltage_mv, source, now,
        ),
        None => DeviceBattery {
            id,
            name: category.label_ru().into(),
            raw_name,
            category,
            connection,
            percent: None,
            sub_batteries: Vec::new(),
            charging,
            voltage_mv,
            source: source.into(),
            updated_at_epoch: now,
            estimated_hours_left: None,
            hidden: false,
            sleeping: false,
        },
    }
}

fn finish_mouse(
    reading: OemBatteryReading,
    id: String,
    raw_name: Option<String>,
    connection: ConnectionKind,
    source: &str,
    sleep_detail: &str,
    now: u64,
) -> VendorPollStatus {
    match reading {
        OemBatteryReading::Online {
            percent,
            charging,
            voltage_mv,
        } if percent.is_some() || charging == ChargingState::Charging => {
            VendorPollStatus::Matched(vec![build_oem_device(
                id,
                raw_name,
                DeviceCategory::Mouse,
                connection,
                percent,
                charging,
                voltage_mv,
                source,
                now,
            )])
        }
        _ => VendorPollStatus::Sleeping(sleep_detail.into()),
    }
}

// ============================================================================
// 1. Keychron mice (0x3434) + shared DMS/Nordic helpers
// ============================================================================

const KEYCHRON_ULTRA_LINK_8K: u16 = 0xD028;
const KEYCHRON_LINK_KM_TYPE_C: u16 = 0xD029;
const KEYCHRON_LINK_KM: u16 = 0xD026;
const KEYCHRON_LINK_4K: u16 = 0xD038;
const KEYCHRON_LINK_1K: &[u16] = &[0xD030, 0xD031];
const KEYCHRON_8K_CABLE: &[u16] = &[
    0xD048, 0xD049, 0xD050, 0xD051, 0xD052, 0xD053, 0xD054, 0xD055, 0xD056, 0xD060,
];
const KEYCHRON_NAPE_CABLE: u16 = 0x0440;
const KEYCHRON_NAPE_SLOT_PID: u16 = 0x4004;
const SLOT_CONNECTED: u8 = 1;

const KEYCHRON_MICE: &[(u16, &str)] = &[
    (0xD032, "Keychron M3"),
    (0xD033, "Keychron M3"),
    (0xD035, "Keychron M1"),
    (0xD036, "Keychron M3 Mini"),
    (0xD03E, "Keychron M3 Mini"),
    (0xD03B, "Keychron M2"),
    (0xD03D, "Keychron M2 Mini"),
    (0xD03F, "Keychron M6"),
    (0xD044, "Keychron M7"),
    (0xD048, "Keychron M5 8K"),
    (0xD049, "Keychron M6 8K"),
    (0xD050, "Keychron M3 8K"),
    (0xD051, "Keychron M3 Mini 8K"),
    (0xD052, "Keychron M2 8K"),
    (0xD053, "Keychron M4 8K"),
    (0xD054, "Keychron M1 8K"),
    (0xD055, "Keychron M2 Mini 8K"),
    (0xD056, "Keychron M7 8K"),
    (0xD060, "Keychron M6"),
];

const KEYCHRON_4K_MODELS: &[(u16, &str)] = &[
    (0x0620, "Keychron M3 Mini 4K"),
    (0x0621, "Keychron M4 4K"),
    (0x0622, "Keychron M3 Mini 4K"),
    (0x0623, "Keychron M2 4K"),
    (0x0624, "Keychron M6 4K"),
    (0x07A0, "Keychron M3 4K"),
];

pub fn keychron_mouse_name(pid: u16) -> Option<&'static str> {
    KEYCHRON_MICE
        .iter()
        .find(|&&(p, _)| p == pid)
        .map(|&(_, name)| name)
}

pub fn is_keychron_mouse_id(pid: u16) -> bool {
    (pid >> 8) == 0xD0
}

pub fn pick_keychron_slot(
    paired: &[(u16, u16, u8)],
    accept_pid: impl Fn(u16) -> bool,
) -> Option<(u16, bool)> {
    let mut mice = paired
        .iter()
        .filter(|&&(vid, pid, _)| vid == VID_KEYCHRON && accept_pid(pid));
    let first = mice
        .clone()
        .find(|&&(_, _, status)| status == SLOT_CONNECTED)
        .or_else(|| mice.next())?;
    Some((first.1, first.2 == SLOT_CONNECTED))
}

pub fn parse_keychron_8k_status(buf: &[u8]) -> Option<OemBatteryReading> {
    if buf.len() < 21 || buf[0] != 0xB4 || buf[1] != 0x06 {
        return None;
    }
    Some(parse_power_byte(buf[20]))
}

pub fn build_nordic_request(command: u8, what: u8) -> [u8; 65] {
    let mut r = [0u8; 65];
    r[1] = command;
    r[3] = 0x81;
    r[4] = what;
    r[64] = 0xA1u8.wrapping_sub(byte_sum(&r[1..64]) as u8);
    r
}

pub fn is_nordic_8k_receiver(own_reply: &[u8]) -> bool {
    let d = strip_optional_id0(own_reply, 13);
    d.len() >= 8 && matches!(le_u16(d, 6), VID_KEYCHRON | 0x362D)
}

pub fn parse_keychron_4k_state(buf: &[u8]) -> Option<OemBatteryReading> {
    let d = strip_optional_id0(buf, 13);
    if d.len() < 13 || d[0] != 0x41 || d[3] != 0x01 {
        return None;
    }
    Some(battery_reading(d[6], matches!(d[5], 1 | 3), d[5] == 2))
}

pub fn parse_nape_pro_battery(buf: &[u8]) -> Option<OemBatteryReading> {
    let d = strip_optional_id0(buf, 4);
    if d.len() < 4 || d[0] != 0xA7 || d[1] != 0x31 {
        return None;
    }
    Some(battery_reading(d[2], d[3] == 1, d[3] == 2))
}

// ---- Shared Telink DMS feature report 0x51 (Keychron 1K, Machenike L7, Darmoshark M3/M3S) ----

const DMS_REPORT_ID: u8 = 0x51;
const DMS_CMD_BOND: u8 = 0x03;
const DMS_CMD_STATUS: u8 = 0x06;
const DMS_REPORT_LEN: usize = 21;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DmsStatus {
    pub vid: u16,
    pub pid: u16,
    /// `0` on cable, `1` on receiver.
    pub mode: u8,
    pub linked: bool,
    pub level: u8,
    pub power: u8,
}

pub fn is_dms_collection(usage_page: u16, usage: u16, desc: &ReportDescriptorInfo) -> bool {
    usage_matches(usage_page, usage, 0x008C, 0x0001) && desc.max_feature_bytes() >= 20
}

pub fn parse_dms_status(r: &[u8]) -> Option<DmsStatus> {
    if r.len() < 13 || r[0] != DMS_REPORT_ID || r[1] != DMS_CMD_STATUS || r[2] != 0x01 {
        return None;
    }
    Some(DmsStatus {
        vid: le_u16(r, 4),
        pid: le_u16(r, 6),
        mode: r[10] & 0x07,
        linked: (r[10] & 0x08) != 0,
        level: r[11],
        power: r[12],
    })
}

pub fn parse_keychron_1k_reading(s: &DmsStatus) -> OemBatteryReading {
    let p = s.power & 0x03;
    battery_reading(s.level, p == 1, p == 2)
}

fn dms_ask(dev: &HidDevice, command: u8) -> Option<Vec<u8>> {
    let mut tx = [0u8; DMS_REPORT_LEN];
    tx[0] = DMS_REPORT_ID;
    tx[1] = command;
    if dev.send_feature_report(&tx).is_err() {
        return None;
    }
    for _ in 0..15 {
        thread::sleep(Duration::from_millis(30));
        let reply = get_feature_buf(dev, DMS_REPORT_ID, DMS_REPORT_LEN)?;
        if reply.len() >= 13 && reply[0] == DMS_REPORT_ID && reply[1] == command {
            return Some(reply);
        }
    }
    None
}

fn poll_keychron(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let pid = info.product_id();
    let up = info.usage_page();
    let u = info.usage();

    // 1a. Keychron 4K Nordic receiver (0xD038, UP 0xFF0A)
    if pid == KEYCHRON_LINK_4K && usage_matches(up, u, 0xFF0A, 0x0001) {
        let req_own = build_nordic_request(0x01, 0x01);
        let own = crate::write_and_read_matching(dev, &req_own, 65, 150, 8, |b| {
            let d = strip_optional_id0(b, 13);
            (d.len() >= 13 && d[0] == 0x01 && d[3] == 0x01).then(|| d.to_vec())
        });
        let Some(own) = own else {
            return VendorPollStatus::Sleeping("Keychron 4K receiver no reply".into());
        };
        if is_nordic_8k_receiver(&own) {
            return VendorPollStatus::NotApplicable;
        }
        let req_pwr = build_nordic_request(0x41, 0x01);
        let Some(reading) =
            crate::write_and_read_matching(dev, &req_pwr, 65, 150, 8, parse_keychron_4k_state)
        else {
            return VendorPollStatus::Sleeping("Keychron 4K mouse asleep".into());
        };
        let req_model = build_nordic_request(0x40, 0x00);
        let model_name = crate::write_and_read_matching(dev, &req_model, 65, 120, 6, |b| {
            let d = strip_optional_id0(b, 13);
            (d.len() >= 13 && d[0] == 0x40 && d[3] == 0x00).then(|| le_u16(d, 4))
        })
        .and_then(|m| {
            KEYCHRON_4K_MODELS
                .iter()
                .find(|&&(id, _)| id == m)
                .map(|&(_, name)| name.to_string())
        })
        .or_else(|| crate::clean_product_name(info))
        .or_else(|| Some("Keychron 4K Mouse".into()));
        let serial = crate::device_serial_or_vid_pid(info);
        return finish_mouse(
            reading,
            format!("keychron-4k:{serial}"),
            model_name,
            ConnectionKind::UsbDongle,
            "hid-keychron",
            "Keychron 4K mouse asleep",
            now,
        );
    }

    // 1b. Keychron Nape Pro cable (0x0440) or Link-KM receiver (0xD026) on UP 0xFF60:0x0061 (32B)
    if matches!(pid, KEYCHRON_NAPE_CABLE | KEYCHRON_LINK_KM) && usage_matches(up, u, 0xFF60, 0x0061)
    {
        if !inspect_device_reports(dev).is_some_and(|d| d.max_output_bytes() == 32) {
            return VendorPollStatus::NotApplicable;
        }
        if pid == KEYCHRON_LINK_KM {
            let slots = crate::write_and_read_matching(dev, &[0x00, 0xB2], 33, 150, 8, |b| {
                let d = strip_optional_id0(b, 17);
                (d.len() >= 17 && d[0] == 0xB2).then(|| parse_receiver_slots(d, 2, true))
            });
            let Some((_, connected)) =
                slots.and_then(|s| pick_keychron_slot(&s, |p| p == KEYCHRON_NAPE_SLOT_PID))
            else {
                // No Nape Pro paired on this Link-KM receiver (e.g. keyboard only).
                return VendorPollStatus::NotApplicable;
            };
            if !connected {
                return VendorPollStatus::Sleeping("Keychron Nape Pro asleep".into());
            }
        }
        let Some(reading) = crate::write_and_read_matching(
            dev,
            &[0x00, 0xA7, 0x31],
            33,
            150,
            8,
            parse_nape_pro_battery,
        ) else {
            return VendorPollStatus::Sleeping("Keychron Nape Pro no reply".into());
        };
        let conn = if pid == KEYCHRON_NAPE_CABLE {
            ConnectionKind::WiredUsb
        } else {
            ConnectionKind::UsbDongle
        };
        return finish_mouse(
            reading,
            "keychron:nape-pro".into(),
            Some("Keychron Nape Pro".into()),
            conn,
            "hid-keychron",
            "Keychron Nape Pro asleep",
            now,
        );
    }

    // 1c. Keychron 1K Telink receivers (0xD030 / 0xD031) on UP 0x008C:0x0001
    if KEYCHRON_LINK_1K.contains(&pid) {
        let Some(desc) = inspect_device_reports(dev) else {
            return VendorPollStatus::NotApplicable;
        };
        if !is_dms_collection(up, u, &desc) {
            return VendorPollStatus::NotApplicable;
        }
        let paired = dms_ask(dev, DMS_CMD_BOND).map(|r| parse_receiver_slots(&r, 3, false));
        let Some((mouse_pid, connected)) =
            paired.and_then(|s| pick_keychron_slot(&s, |p| keychron_mouse_name(p).is_some()))
        else {
            return VendorPollStatus::NotApplicable;
        };
        if !connected {
            return VendorPollStatus::Sleeping("Keychron 1K mouse asleep".into());
        }
        let Some(status) = dms_ask(dev, DMS_CMD_STATUS).and_then(|r| parse_dms_status(&r)) else {
            return VendorPollStatus::Sleeping("Keychron 1K mouse status timeout".into());
        };
        if status.vid != VID_KEYCHRON || keychron_mouse_name(status.pid).is_none() {
            return VendorPollStatus::Sleeping("Keychron 1K status mismatched mouse".into());
        }
        let reading = parse_keychron_1k_reading(&status);
        let name = keychron_mouse_name(status.pid)
            .or_else(|| keychron_mouse_name(mouse_pid))
            .unwrap_or("Keychron Mouse")
            .to_string();
        return finish_mouse(
            reading,
            format!("keychron:{:04x}", status.pid),
            Some(name),
            ConnectionKind::UsbDongle,
            "hid-keychron",
            "Keychron 1K mouse asleep",
            now,
        );
    }

    // 1d. Keychron 8K Ultra-Link (0xD028), Link-KM Type-C (0xD029), & 8K cables on UP 0xFFC1
    let is_8k_rx = matches!(pid, KEYCHRON_ULTRA_LINK_8K | KEYCHRON_LINK_KM_TYPE_C);
    let is_8k_cable = KEYCHRON_8K_CABLE.contains(&pid);
    if (is_8k_rx || is_8k_cable) && usage_matches(up, u, 0xFFC1, 0x0001) {
        let Some(desc) = inspect_device_reports(dev) else {
            return VendorPollStatus::NotApplicable;
        };
        if desc.max_output_bytes() < 20 || desc.max_input_bytes() < 20 {
            return VendorPollStatus::NotApplicable;
        }
        let out_len = desc.max_output_bytes().max(63) + 1;
        let mouse_pid = if is_8k_rx {
            let slots =
                crate::write_and_read_matching(dev, &[0xB5, 0x03], out_len.min(64), 150, 8, |b| {
                    (b.len() >= 18 && b[1] == 0x03).then(|| parse_receiver_slots(b, 3, false))
                });
            let accept = |p: u16| {
                if pid == KEYCHRON_ULTRA_LINK_8K {
                    is_keychron_mouse_id(p)
                } else {
                    keychron_mouse_name(p).is_some()
                }
            };
            let Some((m_pid, connected)) = slots.and_then(|s| pick_keychron_slot(&s, accept))
            else {
                return VendorPollStatus::NotApplicable;
            };
            if !connected {
                return VendorPollStatus::Sleeping("Keychron 8K mouse asleep".into());
            }
            m_pid
        } else {
            pid
        };

        let Some(reading) = crate::write_and_read_matching(
            dev,
            &[0xB3, 0x06],
            out_len.min(64),
            150,
            8,
            parse_keychron_8k_status,
        ) else {
            return VendorPollStatus::Sleeping("Keychron 8K mouse no battery reply".into());
        };
        let conn = if is_8k_cable {
            ConnectionKind::WiredUsb
        } else {
            ConnectionKind::UsbDongle
        };
        let name = keychron_mouse_name(mouse_pid)
            .unwrap_or("Keychron Wireless Mouse")
            .to_string();
        return finish_mouse(
            reading,
            format!("keychron:{mouse_pid:04x}"),
            Some(name),
            conn,
            "hid-keychron",
            "Keychron 8K mouse asleep",
            now,
        );
    }

    VendorPollStatus::NotApplicable
}

// ============================================================================
// 2. Pulsar X2 V3 / X2 V3 eS / Xlite V4 / X3 (0x3710, Sonix 64B feature)
// ============================================================================

const PULSAR_PIDS: &[u16] = &[0x5402, 0x3402, 0x5403, 0x3406];
const PULSAR_CABLE_PIDS: &[u16] = &[0x3402, 0x3406];
const PULSAR_BATTERY_REG: [u8; 3] = [0x08, 0x81, 0x01];

pub fn is_pulsar_collection(usage_page: u16, usage: u16, desc: &ReportDescriptorInfo) -> bool {
    usage_matches(usage_page, usage, 0xFFFF, 0x0001) && desc.max_feature_bytes() >= 64
}

pub fn build_pulsar_request() -> [u8; 65] {
    let mut r = [0u8; 65];
    r[2..5].copy_from_slice(&PULSAR_BATTERY_REG);
    let total = byte_sum(&r[1..63]) as u16;
    r[63..65].copy_from_slice(&total.to_le_bytes());
    r
}

pub fn parse_pulsar_level(r: &[u8]) -> Option<u8> {
    // Handle both 65-byte Windows (leading 0x00 report ID) and 64-byte unnumbered buffers.
    let p = if r.len() >= 65 && r[0] == 0x00 {
        &r[1..]
    } else if r.len() >= 64 {
        r
    } else {
        return None;
    };
    (p[0] == 0x01 && p[1..4] == PULSAR_BATTERY_REG).then_some(p[6])
}

fn poll_pulsar(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let pid = info.product_id();
    if !PULSAR_PIDS.contains(&pid) {
        return VendorPollStatus::NotApplicable;
    }
    let Some(desc) = inspect_device_reports(dev) else {
        return VendorPollStatus::NotApplicable;
    };
    if !is_pulsar_collection(info.usage_page(), info.usage(), &desc) {
        return VendorPollStatus::NotApplicable;
    }

    let wired = PULSAR_CABLE_PIDS.contains(&pid);
    let req = build_pulsar_request();
    for _ in 0..3 {
        if dev.send_feature_report(&req).is_err() {
            break;
        }
        for _ in 0..6 {
            thread::sleep(Duration::from_millis(50));
            let Some(reply) = get_feature_buf(dev, 0x00, 65) else {
                break;
            };
            if let Some(level) = parse_pulsar_level(&reply) {
                let reading = battery_reading(level, wired, false);
                let conn = if wired {
                    ConnectionKind::WiredUsb
                } else {
                    ConnectionKind::UsbDongle
                };
                let default_name = match pid {
                    0x5403 | 0x3406 => "Pulsar X2 V3 eS",
                    _ => "Pulsar X2 V3",
                };
                let raw_name = if wired {
                    crate::clean_product_name(info).or_else(|| Some(default_name.into()))
                } else {
                    Some("Pulsar Wireless Mouse".into())
                };
                let serial = crate::device_serial_or_vid_pid(info);
                return finish_mouse(
                    reading,
                    format!("pulsar:{pid:04x}:{serial}"),
                    raw_name,
                    conn,
                    "hid-pulsar",
                    "Pulsar mouse asleep",
                    now,
                );
            }
        }
    }

    VendorPollStatus::Sleeping("Pulsar mouse asleep or no reply".into())
}

// ============================================================================
// 3. MCHOSE V2 & V3 (0x5253 & 0x3837, UP 0xFF01)
// ============================================================================

const MCHOSE_V2_5253_PIDS: &[u16] = &[0x1020, 0x0031];
const MCHOSE_V2_3837_PIDS: &[u16] = &[
    0x100B, 0x100C, 0x1001, 0x4015, 0x4018, 0x4019, 0x4021, 0x4023,
];
const MCHOSE_V2_CABLE_PIDS: &[u16] = &[0x0031, 0x4015, 0x4018, 0x4019, 0x4021, 0x4023];

const MCHOSE_V3_RX_PIDS: &[u16] = &[0x1014, 0x1018, 0x1016, 0x102C, 0x102D];
const MCHOSE_V3_CABLE_PIDS: &[u16] = &[
    0x4026, 0x4027, 0x4028, 0x4029, 0x402A, 0x4030, 0x4031, 0x4032, 0x4033, 0x4034, 0x4035, 0x4036,
    0x4037, 0x4038,
];

const MCHOSE_SHORT_ID: u8 = 0x11;
const MCHOSE_LONG_ID: u8 = 0x12;
const MCHOSE_CMD_STATUS: u8 = 0x06;
const MCHOSE_VENDORS: &[u16] = &[0x5253, 0x3837, 0x41E4, 0x0BDA];
const MCHOSE_V3_REPORT_ID: u8 = 0x4D;

const MCHOSE_MODELS: &[(u16, &str)] = &[
    (0x0031, "MCHOSE M7 Ultra"),
    (0x00B0, "MCHOSE L7 Pro"),
    (0x4015, "MCHOSE L7 Pro+"),
    (0x4018, "MCHOSE A7 V2 Pro"),
    (0x4019, "MCHOSE A7 V2 Ultra"),
    (0x4021, "MCHOSE A7 V2 Ultra+"),
    (0x4023, "MCHOSE A7 V2 Pro+"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MchoseV2Status {
    Level {
        model: u16,
        level: u8,
        charging: bool,
    },
    Empty,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MchoseV3Info {
    Info {
        linked: bool,
        charging: bool,
        level: u8,
    },
    Busy,
    Other,
}

pub fn build_mchose_v2_request(report_id: u8) -> Vec<u8> {
    let len = if report_id == MCHOSE_SHORT_ID { 21 } else { 65 };
    let mut r = vec![0xFF; len];
    r[0] = report_id;
    r[1] = !MCHOSE_CMD_STATUS;
    r
}

pub fn parse_mchose_v2_status(r: &[u8]) -> MchoseV2Status {
    if r.len() < 13
        || !matches!(r[0], MCHOSE_SHORT_ID | MCHOSE_LONG_ID)
        || r[1] != !MCHOSE_CMD_STATUS
    {
        return MchoseV2Status::Other;
    }
    let p: Vec<u8> = r[2..13].iter().map(|&b| !b).collect();
    if p.iter().all(|&b| b == 0) {
        return MchoseV2Status::Empty;
    }
    if !MCHOSE_VENDORS.contains(&le_u16(&p, 0)) || p[9] > 100 {
        return MchoseV2Status::Other;
    }
    MchoseV2Status::Level {
        model: le_u16(&p, 2),
        level: p[9],
        charging: p[10] != 0,
    }
}

fn read_mchose_v2_with(mut exchange: impl FnMut(u8) -> Option<MchoseV2Status>) -> MchoseV2Status {
    let mut all = MchoseV2Status::Other;
    for report_id in [MCHOSE_SHORT_ID, MCHOSE_LONG_ID] {
        let mut seen = None;
        for _ in 0..6 {
            match exchange(report_id) {
                Some(lvl @ MchoseV2Status::Level { .. }) => {
                    let agrees = seen == Some(lvl);
                    seen = Some(lvl);
                    if agrees {
                        break;
                    }
                }
                Some(MchoseV2Status::Empty) => all = MchoseV2Status::Empty,
                Some(MchoseV2Status::Other) => {}
                None => break,
            }
        }
        if let Some(lvl) = seen {
            return lvl;
        }
    }
    all
}

pub fn build_mchose_v3_request() -> [u8; 9] {
    let mut r = [
        MCHOSE_V3_REPORT_ID,
        0x01,
        0x01,
        0x00,
        0x00,
        0x09,
        0x00,
        0x00,
        0x00,
    ];
    r[8] = xor_bytes(&r[2..8]);
    r
}

pub fn parse_mchose_v3_info(r: &[u8]) -> MchoseV3Info {
    if r.len() < 10 || r[0] != MCHOSE_V3_REPORT_ID || r[1] != 0x01 || r[4] != 0x00 || r[5] != 0x09 {
        return MchoseV3Info::Other;
    }
    let end = 8 + r[3] as usize;
    if end >= r.len() {
        return MchoseV3Info::Other;
    }
    let data = &r[8..end];
    if data == [0xFF] {
        return MchoseV3Info::Busy;
    }
    if data.len() < 14
        || r[end] != xor_bytes(&r[2..end])
        || le_u16(data, 0) != VID_MCHOSE_V2
        || data[12] > 100
    {
        return MchoseV3Info::Other;
    }
    MchoseV3Info::Info {
        linked: data[10] != 0,
        charging: data[11] == 1,
        level: data[12],
    }
}

fn poll_mchose(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let vid = info.vendor_id();
    let pid = info.product_id();
    if !usage_matches(info.usage_page(), info.usage(), 0xFF01, 0x0001) {
        return VendorPollStatus::NotApplicable;
    }

    let is_v2 = (vid == VID_MCHOSE_V1 && MCHOSE_V2_5253_PIDS.contains(&pid))
        || (vid == VID_MCHOSE_V2 && MCHOSE_V2_3837_PIDS.contains(&pid));
    let is_v3 = vid == VID_MCHOSE_V2
        && (MCHOSE_V3_RX_PIDS.contains(&pid) || MCHOSE_V3_CABLE_PIDS.contains(&pid));

    if !is_v2 && !is_v3 {
        return VendorPollStatus::NotApplicable;
    }

    if is_v2 {
        let status = read_mchose_v2_with(|report_id| {
            let req = build_mchose_v2_request(report_id);
            if dev.send_feature_report(&req).is_err() {
                return None;
            }
            thread::sleep(Duration::from_millis(80));
            let len = if report_id == MCHOSE_SHORT_ID { 21 } else { 65 };
            Some(
                get_feature_buf(dev, report_id, len)
                    .map_or(MchoseV2Status::Other, |r| parse_mchose_v2_status(&r)),
            )
        });
        let conn = if MCHOSE_V2_CABLE_PIDS.contains(&pid) {
            ConnectionKind::WiredUsb
        } else {
            ConnectionKind::UsbDongle
        };
        let serial = crate::device_serial_or_vid_pid(info);
        return match status {
            MchoseV2Status::Level {
                model,
                level,
                charging,
            } => {
                let raw_name = MCHOSE_MODELS
                    .iter()
                    .find(|&&(m, _)| m == model)
                    .map(|&(_, name)| name.to_string())
                    .or_else(|| crate::clean_product_name(info))
                    .or_else(|| Some("MCHOSE Wireless Mouse".into()));
                finish_mouse(
                    battery_reading(level, charging, false),
                    format!("mchose-mouse:{vid:04x}:{pid:04x}:{serial}"),
                    raw_name,
                    conn,
                    "hid-mchose-mouse",
                    "MCHOSE mouse asleep",
                    now,
                )
            }
            _ => VendorPollStatus::Sleeping("MCHOSE V2 mouse asleep or no reply".into()),
        };
    }

    // MCHOSE V3
    let req = build_mchose_v3_request();
    let conn = if MCHOSE_V3_CABLE_PIDS.contains(&pid) {
        ConnectionKind::WiredUsb
    } else {
        ConnectionKind::UsbDongle
    };
    let serial = crate::device_serial_or_vid_pid(info);
    let raw_name =
        crate::clean_product_name(info).or_else(|| Some("MCHOSE V3 Wireless Mouse".into()));

    for _ in 0..2 {
        let reply = crate::write_and_read_matching(dev, &req, 64, 300, 8, |b| {
            let parsed = parse_mchose_v3_info(b);
            (parsed != MchoseV3Info::Other).then_some(parsed)
        });
        match reply {
            Some(MchoseV3Info::Info {
                linked: true,
                charging,
                level,
            }) => {
                return finish_mouse(
                    battery_reading(level, charging, false),
                    format!("mchose-v3:{pid:04x}:{serial}"),
                    raw_name,
                    conn,
                    "hid-mchose-mouse",
                    "MCHOSE V3 mouse asleep",
                    now,
                );
            }
            Some(MchoseV3Info::Busy) => {}
            _ => break,
        }
    }

    VendorPollStatus::Sleeping("MCHOSE V3 mouse asleep or unreachable".into())
}

// ============================================================================
// 4. ATK / VXE BitMouse (0x373B, strictly UP 0xFF05 — never 0xFF02!)
// ============================================================================

const ATK_NEARLINK_PID: u16 = 0x1216;
const ATK_ZERO_RX_PIDS: &[u16] = &[0x1155, 0x124F];
const ATK_ZERO_CABLE_PID: u16 = 0x1154;
const BITMOUSE_CMD_LEVEL: u8 = 0x07;
const BITMOUSE_CMD_CHARGING: u8 = 0x0F;

pub fn is_atk_bitmouse_interface(vid: u16, pid: u16, usage_page: u16, usage: u16) -> bool {
    if vid != VID_ATK_BITMOUSE {
        return false;
    }
    let known_pid =
        pid == ATK_NEARLINK_PID || ATK_ZERO_RX_PIDS.contains(&pid) || pid == ATK_ZERO_CABLE_PID;
    if !known_pid {
        return false;
    }
    // Strictly UP 0xFF05 on Windows so compx_hid (0xFF02) and sonix_hid (0xFF60) are never touched.
    if usage_page == 0xFF05 && (usage == 0x0001 || usage == 0) {
        return true;
    }
    cfg!(target_os = "linux") && usage_page == 0
}

pub fn build_bitmouse_request(target: u8, command: u8) -> [u8; 64] {
    let mut r = [0u8; 64];
    r[0] = 0x08;
    r[2] = 0x72;
    r[3] = 0x02;
    r[5] = target;
    r[6] = command;
    r[7] = 0x01;
    r[1] = byte_sum(&r[2..]) as u8;
    r
}

pub fn parse_bitmouse_value(d: &[u8], command: u8, strict_zero: bool) -> Option<u8> {
    if d.len() < 8 || d[0] != 0x08 || d[1] != 0x72 || d[5] != command {
        return None;
    }
    let good = if strict_zero {
        d[2] == 0x00 && d[6] == 0x01
    } else {
        d[2] != 0xFF && d[6] >= 1
    };
    good.then_some(d[7])
}

fn poll_atk_bitmouse(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let pid = info.product_id();
    if !is_atk_bitmouse_interface(info.vendor_id(), pid, info.usage_page(), info.usage()) {
        return VendorPollStatus::NotApplicable;
    }
    if cfg!(target_os = "linux")
        && info.usage_page() == 0
        && !inspect_device_reports(dev).is_some_and(|d| {
            d.has_output_id(0x08) && d.has_input_id(0x08) && d.max_output_bytes() >= 63
        })
    {
        return VendorPollStatus::NotApplicable;
    }

    let strict_zero = pid != ATK_NEARLINK_PID;
    let cable = pid == ATK_ZERO_CABLE_PID;
    let target = u8::from(!cable);

    let ask = |cmd: u8| -> Option<u8> {
        let req = build_bitmouse_request(target, cmd);
        crate::write_and_read_matching(dev, &req, 64, 180, 8, |b| {
            if b.len() >= 8 && b[0] == 0x08 && b[1] == 0x72 && b[5] == cmd {
                Some(parse_bitmouse_value(b, cmd, strict_zero))
            } else {
                None
            }
        })
        .flatten()
    };

    let Some(level) = ask(BITMOUSE_CMD_LEVEL).filter(|l| (1..=100).contains(l)) else {
        return VendorPollStatus::Sleeping("ATK/VXE BitMouse asleep or no reply".into());
    };
    let charging = ask(BITMOUSE_CMD_CHARGING) == Some(1);
    let default_name = if strict_zero {
        "ATK ZERO"
    } else {
        "ATK / VXE NearLink"
    };
    let raw_name = Some(crate::clean_product_name(info).unwrap_or_else(|| default_name.into()));
    let serial = crate::device_serial_or_vid_pid(info);
    let conn = if cable {
        ConnectionKind::WiredUsb
    } else {
        ConnectionKind::UsbDongle
    };

    finish_mouse(
        battery_reading(level, charging, false),
        format!("bitmouse:{pid:04x}:{serial}"),
        raw_name,
        conn,
        "hid-bitmouse",
        "ATK/VXE BitMouse asleep",
        now,
    )
}

// ============================================================================
// 5. MSI Versa 300 Elite & Clutch GM31 (0x0DB0)
// ============================================================================

const MSI_VERSA_300_PID: u16 = 0x9E22;
const MSI_GM31_RX_PID: u16 = 0x0D3C;
const MSI_GM31_CABLE_PID: u16 = 0x0D3B;

pub fn parse_msi_status(buf: &[u8]) -> Option<OemBatteryReading> {
    let d = strip_optional_id0(buf, 15);
    if d.len() < 15 || d[0] != 0x0F || d[1] != 0x20 {
        return None;
    }
    Some(parse_power_byte(d[14]))
}

fn poll_msi(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let pid = info.product_id();
    let (default_name, expected_page, expected_usage, cable) = match pid {
        MSI_VERSA_300_PID => ("MSI VERSA 300 ELITE WIRELESS", 0xFF0D, 0x00B0, false),
        MSI_GM31_RX_PID => (
            "MSI CLUTCH GM31 LIGHTWEIGHT WIRELESS",
            0xFF00,
            0x0001,
            false,
        ),
        MSI_GM31_CABLE_PID => ("MSI CLUTCH GM31 LIGHTWEIGHT WIRELESS", 0xFF00, 0x0001, true),
        _ => return VendorPollStatus::NotApplicable,
    };

    if !usage_matches(
        info.usage_page(),
        info.usage(),
        expected_page,
        expected_usage,
    ) {
        return VendorPollStatus::NotApplicable;
    }
    let iface = info.interface_number();
    if iface >= 0 && iface != 1 {
        return VendorPollStatus::NotApplicable;
    }

    // Send ONLY `0F 20` status read (never `41 80`, which switches the mouse to software control).
    let Some(reading) =
        crate::write_and_read_matching(dev, &[0x00, 0x0F, 0x20], 65, 200, 8, parse_msi_status)
    else {
        return VendorPollStatus::Sleeping(format!("{default_name} asleep or no reply"));
    };

    let raw_name = Some(crate::clean_product_name(info).unwrap_or_else(|| default_name.into()));
    let serial = crate::device_serial_or_vid_pid(info);
    let conn = if cable {
        ConnectionKind::WiredUsb
    } else {
        ConnectionKind::UsbDongle
    };

    finish_mouse(
        reading,
        format!("msi:{pid:04x}:{serial}"),
        raw_name,
        conn,
        "hid-msi",
        "MSI mouse asleep",
        now,
    )
}

// ============================================================================
// 6. OEM platform mice: Darmoshark, Machenike, AJAZZ, AULA, Delux, Niceboy,
//    Sinowealth/Redragon, DAREU, Royal Kludge
// ============================================================================

// ---- 6a. Machenike L7 & Darmoshark M3 / M3S (0x248A, DMS 0x51) ----

pub fn parse_machenike_l7_reading(s: &DmsStatus, cable: bool) -> OemBatteryReading {
    let ours = (s.vid, s.pid) == (VID_TELINK, 0xFF4E) && s.mode == u8::from(!cable);
    if !ours || s.level > 100 || s.power > 1 || !(cable || s.linked) {
        return OemBatteryReading::Sleeping;
    }
    battery_reading(s.level, s.power == 1, false)
}

// ---- 6b. Darmoshark M3S Pro (0x1915:0x0723, Nordic 64B) ----

pub fn is_darmoshark_m3s_pro_collection(
    usage_page: u16,
    usage: u16,
    iface: i32,
    desc: &ReportDescriptorInfo,
) -> bool {
    (iface < 0 || iface == 3)
        && usage_matches(usage_page, usage, 0xFF0A, 0x0001)
        && desc.max_input_bytes() == 64
        && desc.max_output_bytes() == 64
}

pub fn parse_darmoshark_m3s_pro_reply(buf: &[u8]) -> Option<OemBatteryReading> {
    let d = strip_optional_id0(buf, 64);
    if d.len() < 64
        || d[0] != 0x41
        || d[2] != 0x8C
        || d[3] != 0x01
        || byte_sum(&d[..64]) as u8 != 0xA1
    {
        return None;
    }
    Some(battery_reading(d[6], false, false))
}

fn poll_darmoshark_m3s_pro(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    if info.product_id() != 0x0723 {
        return VendorPollStatus::NotApplicable;
    }
    let Some(desc) = inspect_device_reports(dev) else {
        return VendorPollStatus::NotApplicable;
    };
    if !is_darmoshark_m3s_pro_collection(
        info.usage_page(),
        info.usage(),
        info.interface_number(),
        &desc,
    ) {
        return VendorPollStatus::NotApplicable;
    }

    let req = build_nordic_request(0x41, 0x01);
    let Some(reading) =
        crate::write_and_read_matching(dev, &req, 65, 180, 8, parse_darmoshark_m3s_pro_reply)
    else {
        return VendorPollStatus::Sleeping("Darmoshark M3S Pro asleep".into());
    };
    let serial = crate::device_serial_or_vid_pid(info);
    finish_mouse(
        reading,
        format!("darmoshark:0723:{serial}"),
        Some("Darmoshark M3S Pro".into()),
        ConnectionKind::UsbDongle,
        "hid-darmoshark",
        "Darmoshark M3S Pro asleep",
        now,
    )
}

// ---- 6c. AJAZZ AJ179 & AULA SC580 (32-byte device-info frame) ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XichenDeviceInfo {
    Info {
        model: [u8; 4],
        power: u8,
        level: u8,
        linked: bool,
    },
    Away,
    Again,
}

pub fn parse_xichen_device_info(buf: &[u8], command: u8) -> Option<XichenDeviceInfo> {
    let d = strip_optional_id0(buf, 32);
    if d.len() < 32 || d[0] != command {
        return None;
    }
    Some(match d[1] {
        0 if d[31] == byte_sum(&d[4..31]) as u8 => XichenDeviceInfo::Info {
            model: [d[4], d[5], d[6], d[7]],
            power: d[12],
            level: d[13],
            linked: d[14] != 0,
        },
        2 => XichenDeviceInfo::Away,
        _ => XichenDeviceInfo::Again,
    })
}

pub fn parse_aj179_reading(
    info: XichenDeviceInfo,
    receiver: bool,
) -> (OemBatteryReading, Option<&'static str>) {
    let XichenDeviceInfo::Info {
        model,
        power,
        level,
        linked,
    } = info
    else {
        return (OemBatteryReading::Sleeping, None);
    };
    let model_name = match &model {
        b"M179" => Some("AJAZZ AJ179"),
        b"M603" => Some("AJAZZ Wireless Mouse"),
        _ => None,
    };
    if receiver && !linked {
        return (OemBatteryReading::Sleeping, model_name);
    }
    (battery_reading(level, power == 1, power == 2), model_name)
}

pub fn parse_sc580_reading(info: XichenDeviceInfo) -> OemBatteryReading {
    match info {
        XichenDeviceInfo::Info {
            linked: true,
            power: 1,
            ..
        } => OemBatteryReading::Online {
            percent: None,
            charging: ChargingState::Charging,
            voltage_mv: None,
        },
        XichenDeviceInfo::Info {
            linked: true,
            power,
            level,
            ..
        } => battery_reading(level, false, power == 2),
        _ => OemBatteryReading::Sleeping,
    }
}

fn ask_xichen_info(dev: &HidDevice, command: u8, packets: u8) -> Option<XichenDeviceInfo> {
    for _ in 0..3 {
        let res =
            crate::write_and_read_matching(dev, &[0x00, command, 0x00, packets], 33, 150, 8, |b| {
                parse_xichen_device_info(b, command)
            });
        match res {
            Some(XichenDeviceInfo::Again) => thread::sleep(Duration::from_millis(120)),
            other => return other,
        }
    }
    None
}

fn poll_aj179(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let iface = info.interface_number();
    if iface >= 0 && iface != 2 {
        return VendorPollStatus::NotApplicable;
    }
    let Some(desc) = inspect_device_reports(dev) else {
        return VendorPollStatus::NotApplicable;
    };
    if desc.max_input_bytes() != 32 || desc.max_output_bytes() != 32 {
        return VendorPollStatus::NotApplicable;
    }

    let receiver = info.vendor_id() != VID_TELINK;
    let Some(dev_info) = ask_xichen_info(dev, 0x10, 0x00) else {
        return VendorPollStatus::Sleeping("AJAZZ AJ179 asleep or no reply".into());
    };
    let (reading, model_name) = parse_aj179_reading(dev_info, receiver);
    let raw_name = model_name
        .map(str::to_string)
        .or_else(|| crate::clean_product_name(info));
    let conn = if receiver {
        ConnectionKind::UsbDongle
    } else {
        ConnectionKind::WiredUsb
    };
    let serial = crate::device_serial_or_vid_pid(info);
    finish_mouse(
        reading,
        format!(
            "aj179:{:04x}:{:04x}:{serial}",
            info.vendor_id(),
            info.product_id()
        ),
        raw_name,
        conn,
        "hid-ajazz",
        "AJAZZ AJ179 asleep",
        now,
    )
}

fn poll_aula_sc580(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let vid = info.vendor_id();
    let pid = info.product_id();
    let cable = (vid, pid) == (VID_AULA_CABLE, 0x062E);
    let rx = (vid, pid) == (VID_AULA_RX, 0x062F);
    if !(cable || rx) || !usage_matches(info.usage_page(), info.usage(), 0xFF02, 0x0000) {
        return VendorPollStatus::NotApplicable;
    }

    let Some(dev_info) = ask_xichen_info(dev, 0x30, 0x01) else {
        return VendorPollStatus::Sleeping("AULA SC580 asleep or no reply".into());
    };
    let reading = parse_sc580_reading(dev_info);
    let conn = if cable {
        ConnectionKind::WiredUsb
    } else {
        ConnectionKind::UsbDongle
    };
    let serial = crate::device_serial_or_vid_pid(info);
    finish_mouse(
        reading,
        format!("aula-sc580:{pid:04x}:{serial}"),
        Some("AULA SC580".into()),
        conn,
        "hid-aula",
        "AULA SC580 asleep",
        now,
    )
}

// ---- 6d. Delux M800 Pro (0x248A:0x5B2F/0x5B2E, feature 0x0C) ----

static DELUX_SEQ: AtomicU8 = AtomicU8::new(0);

pub fn parse_delux_model(r: &[u8]) -> Option<[u8; 4]> {
    let model: [u8; 4] = r.get(8..12)?.try_into().ok()?;
    let valid = r[0] == 0x0C
        && r[2] == 0x20
        && model
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
    valid.then_some(model)
}

pub fn parse_delux_reading(r: &[u8], receiver: bool) -> OemBatteryReading {
    if r.len() < 20 || r[0] != 0x0C || r[2] != 0x20 || (receiver && r[6] == 0) {
        return OemBatteryReading::Sleeping;
    }
    match r[19] {
        2 => battery_reading(100, false, true),
        state => battery_reading(r[18], state == 1, false),
    }
}

fn poll_delux_m800(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let Some(desc) = inspect_device_reports(dev) else {
        return VendorPollStatus::NotApplicable;
    };
    if !usage_matches(info.usage_page(), info.usage(), 0xFF00, 0x0001)
        || desc.max_feature_bytes() < 32
    {
        return VendorPollStatus::NotApplicable;
    }

    let receiver = info.product_id() == 0x5B2F;
    let mut reading = OemBatteryReading::Sleeping;
    let mut model = None;
    for _ in 0..2 {
        let seq = DELUX_SEQ.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        let mut req = [0u8; 33];
        req[0] = 0x0C;
        req[1] = 0x01;
        req[2] = 0x20;
        req[3] = 0x00;
        req[4] = seq;
        if dev.send_feature_report(&req).is_err() {
            break;
        }
        thread::sleep(Duration::from_millis(20));
        let Some(reply) = get_feature_buf(dev, 0x0C, 65) else {
            break;
        };
        if let Some(m) = parse_delux_model(&reply) {
            model = Some(m);
        }
        reading = parse_delux_reading(&reply, receiver);
        if matches!(reading, OemBatteryReading::Online { .. }) {
            break;
        }
    }

    let raw_name = crate::clean_product_name(info)
        .filter(|s| !s.to_ascii_lowercase().contains("receiver"))
        .or_else(|| (model.as_ref() == Some(b"M802")).then(|| "Delux M800 Pro".into()));
    let conn = if receiver {
        ConnectionKind::UsbDongle
    } else {
        ConnectionKind::WiredUsb
    };
    let serial = crate::device_serial_or_vid_pid(info);
    finish_mouse(
        reading,
        format!("delux:{:04x}:{serial}", info.product_id()),
        raw_name,
        conn,
        "hid-delux",
        "Delux M800 Pro asleep",
        now,
    )
}

// ---- 6e. Niceboy MW400 (0x248A:0xFA02, voltage-based) ----

pub fn parse_niceboy_reply(buf: &[u8]) -> Option<OemBatteryReading> {
    if buf.len() < 7 || buf[0] != 0x05 || buf[2] != 0xFA || buf[3] != 0x48 {
        return None;
    }
    const TABLE: [(u16, u8); 9] = [
        (4200, 100),
        (4100, 90),
        (4000, 80),
        (3900, 70),
        (3800, 60),
        (3700, 50),
        (3500, 40),
        (3400, 30),
        (3200, 20),
    ];
    let mv = (u32::from(le_u16(buf, 4)) * 990 / 240) as u16;
    if !(2500..=4500).contains(&mv) {
        return Some(OemBatteryReading::Sleeping);
    }
    let pct = TABLE
        .iter()
        .find(|&&(v, _)| mv >= v)
        .map_or(10, |&(_, pct)| pct);
    Some(OemBatteryReading::Online {
        percent: Some(pct),
        charging: if buf[6] != 0 {
            ChargingState::Charging
        } else {
            ChargingState::Discharging
        },
        voltage_mv: Some(mv),
    })
}

fn poll_niceboy_mw400(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let iface = info.interface_number();
    if iface > 0 {
        return VendorPollStatus::NotApplicable;
    }
    let Some(desc) = inspect_device_reports(dev) else {
        return VendorPollStatus::NotApplicable;
    };
    if !usage_matches(info.usage_page(), info.usage(), 0x0001, 0x0000)
        || !(32..=33).contains(&desc.max_input_bytes())
        || !(32..=33).contains(&desc.max_output_bytes())
    {
        return VendorPollStatus::NotApplicable;
    }

    let Some(reading) = crate::write_and_read_matching(
        dev,
        &[0x05, 0x24, 0xFA, 0x48],
        33,
        150,
        8,
        parse_niceboy_reply,
    ) else {
        return VendorPollStatus::Sleeping("Niceboy MW400 asleep".into());
    };
    let serial = crate::device_serial_or_vid_pid(info);
    finish_mouse(
        reading,
        format!("niceboy:fa02:{serial}"),
        Some("Niceboy MW400".into()),
        ConnectionKind::UsbDongle,
        "hid-niceboy",
        "Niceboy MW400 asleep",
        now,
    )
}

// ---- Telink 0x248A dispatcher ----

fn poll_telink(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let pid = info.product_id();
    match pid {
        // Machenike L7 (0xFF4C receiver / 0xFF4E cable): require product string "L7 Mix"
        0xFF4C | 0xFF4E => {
            let Some(desc) = inspect_device_reports(dev) else {
                return VendorPollStatus::NotApplicable;
            };
            let is_l7_name = info
                .product_string()
                .is_some_and(|p| p.to_ascii_lowercase().contains("l7 mix"));
            if !is_l7_name || !is_dms_collection(info.usage_page(), info.usage(), &desc) {
                return VendorPollStatus::NotApplicable;
            }
            let cable = pid == 0xFF4E;
            let Some(status) = dms_ask(dev, DMS_CMD_STATUS).and_then(|r| parse_dms_status(&r))
            else {
                return VendorPollStatus::Sleeping("Machenike L7 asleep".into());
            };
            let reading = parse_machenike_l7_reading(&status, cable);
            let conn = if cable {
                ConnectionKind::WiredUsb
            } else {
                ConnectionKind::UsbDongle
            };
            finish_mouse(
                reading,
                "machenike:l7".into(),
                Some("Machenike L7".into()),
                conn,
                "hid-machenike",
                "Machenike L7 asleep",
                now,
            )
        }
        // Darmoshark M3 (0xFF30/0xFF12) & M3S (0xFF31)
        0xFF30 | 0xFF12 | 0xFF31 => {
            let Some(desc) = inspect_device_reports(dev) else {
                return VendorPollStatus::NotApplicable;
            };
            if !is_dms_collection(info.usage_page(), info.usage(), &desc) {
                return VendorPollStatus::NotApplicable;
            }
            let (mouse_pid, name) = if pid == 0xFF31 {
                (0xFF18, "Darmoshark M3S")
            } else {
                (0xFF12, "Darmoshark M3")
            };
            let cable = pid == mouse_pid;
            if !cable {
                let linked = dms_ask(dev, DMS_CMD_BOND)
                    .map(|r| parse_receiver_slots(&r, 3, false))
                    .is_some_and(|s| s.contains(&(VID_TELINK, mouse_pid, SLOT_CONNECTED)));
                if !linked {
                    return VendorPollStatus::Sleeping(format!("{name} asleep"));
                }
            }
            let Some(status) = dms_ask(dev, DMS_CMD_STATUS).and_then(|r| parse_dms_status(&r))
            else {
                return VendorPollStatus::Sleeping(format!("{name} status timeout"));
            };
            let reading = if (status.vid, status.pid) == (VID_TELINK, mouse_pid) {
                battery_reading(status.level, false, false)
            } else {
                OemBatteryReading::Sleeping
            };
            let conn = if cable {
                ConnectionKind::WiredUsb
            } else {
                ConnectionKind::UsbDongle
            };
            finish_mouse(
                reading,
                format!("darmoshark:{mouse_pid:04x}"),
                Some(name.into()),
                conn,
                "hid-darmoshark",
                "Darmoshark mouse asleep",
                now,
            )
        }
        // AJAZZ AJ179 cable PIDs
        0x5C2E | 0x5D2E | 0x5E2E => poll_aj179(dev, info, now),
        // Delux M800 Pro
        0x5B2F | 0x5B2E => poll_delux_m800(dev, info, now),
        // Niceboy MW400
        0xFA02 => poll_niceboy_mw400(dev, info, now),
        _ => VendorPollStatus::NotApplicable,
    }
}

// ---- 6f. Sinowealth stock receiver / Redragon (0x258A:0x002F) ----

pub fn is_sinowealth_receiver_collection(
    usage_page: u16,
    usage: u16,
    iface: i32,
    desc: &ReportDescriptorInfo,
) -> bool {
    (iface < 0 || iface == 1)
        && usage_matches(usage_page, usage, 0xFF00, 0x0001)
        && (7..=8).contains(&desc.max_feature_bytes())
        && desc.max_input_bytes() == 0
        && desc.max_output_bytes() == 0
}

pub fn parse_sinowealth_link(reply: &[u8]) -> bool {
    reply.len() >= 4 && reply[0] == 0x05 && reply[1] == 0x80 && reply[2] == 0x01
}

pub fn parse_sinowealth_level(reply: &[u8]) -> Option<OemBatteryReading> {
    if reply.len() < 4 || reply[0] != 0x05 || reply[1] != 0x90 || reply[2] != 0x11 {
        return None;
    }
    Some(battery_reading(reply[3], false, false))
}

fn poll_sinowealth_receiver(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    if info.product_id() != 0x002F {
        return VendorPollStatus::NotApplicable;
    }
    let Some(desc) = inspect_device_reports(dev) else {
        return VendorPollStatus::NotApplicable;
    };
    if !is_sinowealth_receiver_collection(
        info.usage_page(),
        info.usage(),
        info.interface_number(),
        &desc,
    ) {
        return VendorPollStatus::NotApplicable;
    }

    let ask = |cmd: u8| -> Option<Vec<u8>> {
        let mut req = [0u8; 8];
        req[0] = 0x05;
        req[1] = cmd;
        if dev.send_feature_report(&req).is_err() {
            return None;
        }
        thread::sleep(Duration::from_millis(100));
        get_feature_buf(dev, 0x05, 8)
    };

    if !ask(0x80).is_some_and(|r| parse_sinowealth_link(&r)) {
        return VendorPollStatus::Sleeping("Sinowealth receiver mouse asleep".into());
    }
    let Some(reading) = ask(0x90).and_then(|r| parse_sinowealth_level(&r)) else {
        return VendorPollStatus::Sleeping("Sinowealth receiver no battery reply".into());
    };
    let raw_name =
        crate::clean_product_name(info).filter(|s| !s.to_ascii_lowercase().contains("receiver"));
    let serial = crate::device_serial_or_vid_pid(info);
    finish_mouse(
        reading,
        format!("sinowealth:002f:{serial}"),
        raw_name,
        ConnectionKind::UsbDongle,
        "hid-sinowealth",
        "Sinowealth mouse asleep",
        now,
    )
}

// ---- 6g. DAREU A980 Pro (0x260D:0x1131/0x1148, Togran feature 0x0A) ----

const TOGRAN_REPORT_ID: u8 = 0x0A;

pub fn is_togran_answer(r: &[u8], class: u8, command: u8) -> bool {
    r.len() >= 11
        && r[0] == TOGRAN_REPORT_ID
        && (r[1] & 0x0F) == 2
        && r[3] == class
        && r[4] == command
}

pub fn parse_togran_present(r: &[u8]) -> Option<(u8, u16)> {
    let count = usize::from(*r.get(7)?).min(5);
    let slice = r.get(8..8 + 3 * count)?;
    let (entries, _) = slice.as_chunks::<3>();
    entries
        .iter()
        .zip(1u8..)
        .find(|(entry, _)| entry[0] != 0)
        .map(|(entry, slot)| (slot, u16::from_be_bytes([entry[1], entry[2]])))
}

pub fn parse_togran_battery(r: &[u8]) -> OemBatteryReading {
    if r.len() < 10 {
        return OemBatteryReading::Sleeping;
    }
    let max = if r[9] == 0 { 100u32 } else { u32::from(r[9]) };
    let raw = u32::from(r[8]);
    if raw > max {
        return OemBatteryReading::Sleeping;
    }
    let pct = (raw * 100 / max) as u8;
    battery_reading(pct, r[7] == 1, false)
}

fn togran_ask(dev: &HidDevice, slot: u8, len: u8, class: u8, cmd: u8) -> Option<Vec<u8>> {
    let mut req = [0u8; 65];
    req[0] = TOGRAN_REPORT_ID;
    req[1] = slot << 4;
    req[2] = len;
    req[3] = class;
    req[4] = cmd;
    if dev.send_feature_report(&req).is_err() {
        return None;
    }
    for _ in 0..15 {
        thread::sleep(Duration::from_millis(30));
        let reply = get_feature_buf(dev, TOGRAN_REPORT_ID, 65)?;
        if is_togran_answer(&reply, class, cmd) {
            return Some(reply);
        }
    }
    None
}

fn poll_dareu(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let pid = info.product_id();
    if !matches!(pid, 0x1131 | 0x1148) {
        return VendorPollStatus::NotApplicable;
    }
    let Some(desc) = inspect_device_reports(dev) else {
        return VendorPollStatus::NotApplicable;
    };
    if !usage_matches(info.usage_page(), info.usage(), 0x000C, 0x0001)
        || !(64..=65).contains(&desc.max_feature_bytes())
    {
        return VendorPollStatus::NotApplicable;
    }

    let cable = pid == 0x1148;
    let (slot, raw_name) = if cable {
        (0u8, Some("DAREU A980 Pro".to_string()))
    } else {
        let Some((slot, mouse_pid)) =
            togran_ask(dev, 0, 6, 0x00, 0xA0).and_then(|r| parse_togran_present(&r))
        else {
            return VendorPollStatus::Sleeping("DAREU mouse asleep or not present".into());
        };
        let name = if mouse_pid == 0x1148 {
            "DAREU A980 Pro"
        } else {
            "DAREU Wireless Mouse"
        };
        (slot, Some(name.to_string()))
    };

    let Some(reply) = togran_ask(dev, slot, 4, 0x07, 0x80) else {
        return VendorPollStatus::Sleeping("DAREU battery query timed out".into());
    };
    let reading = parse_togran_battery(&reply);
    let conn = if cable {
        ConnectionKind::WiredUsb
    } else {
        ConnectionKind::UsbDongle
    };
    let serial = crate::device_serial_or_vid_pid(info);
    finish_mouse(
        reading,
        format!("dareu:{pid:04x}:{serial}"),
        raw_name,
        conn,
        "hid-dareu",
        "DAREU mouse asleep",
        now,
    )
}

// ---- 6h. Royal Kludge MG6 Pro (0x2E3C, Artery chip VID) ----

pub fn is_rk_mg6_collection(
    pid: u16,
    usage_page: u16,
    usage: u16,
    desc: &ReportDescriptorInfo,
) -> bool {
    let expected_page = match pid {
        0x00A6 | 0x00E6 => 0xFF00,
        0x00A5 | 0x00E5 => 0xFFF2,
        _ => return false,
    };
    usage_matches(usage_page, usage, expected_page, 0x0001)
        && desc.max_input_bytes() == 64
        && desc.max_output_bytes() == 64
}

pub fn parse_rk_mg6_battery(buf: &[u8], cable: bool) -> Option<OemBatteryReading> {
    let d = strip_optional_id0(buf, 11);
    if d.len() < 11 || (d[0] & 0x1F) != 0x01 || (d[1] & 0x0F) != 0x01 || d[2] != 0x02 {
        return None;
    }
    if (d[3] & 0x10) == 0 {
        return Some(OemBatteryReading::Sleeping);
    }
    let mv = le_u16(d, 4);
    let level = le_u16(d, 6);
    if level > 100 {
        return Some(OemBatteryReading::Sleeping);
    }
    let charging = cable || d[10] != 0;
    let voltage_mv = (2500..=4500).contains(&mv).then_some(mv);
    match battery_reading(level as u8, charging, false) {
        OemBatteryReading::Online {
            percent, charging, ..
        } => Some(OemBatteryReading::Online {
            percent,
            charging,
            voltage_mv,
        }),
        OemBatteryReading::Sleeping => Some(OemBatteryReading::Sleeping),
    }
}

fn poll_rk_mg6_pro(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let pid = info.product_id();
    let Some(desc) = inspect_device_reports(dev) else {
        return VendorPollStatus::NotApplicable;
    };
    if !is_rk_mg6_collection(pid, info.usage_page(), info.usage(), &desc) {
        return VendorPollStatus::NotApplicable;
    }

    let cable = matches!(pid, 0x00A5 | 0x00E5);
    let Some(reading) =
        crate::write_and_read_matching(dev, &[0x00, 0x01, 0x01, 0x02, 0x01], 65, 150, 8, |b| {
            parse_rk_mg6_battery(b, cable)
        })
    else {
        return VendorPollStatus::Sleeping("Royal Kludge MG6 Pro asleep".into());
    };
    let conn = if cable {
        ConnectionKind::WiredUsb
    } else {
        ConnectionKind::UsbDongle
    };
    let serial = crate::device_serial_or_vid_pid(info);
    finish_mouse(
        reading,
        format!("rk-mg6:{pid:04x}:{serial}"),
        Some("Royal Kludge MG6 Pro".into()),
        conn,
        "hid-royal-kludge",
        "Royal Kludge MG6 Pro asleep",
        now,
    )
}

// ============================================================================
// 7. Apple Magic Keyboard / Trackpad / Mouse (0x05AC / 0x004C, Report 0x90)
// ============================================================================

const APPLE_BATTERY_REPORT_ID: u8 = 0x90;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppleMagicModel {
    pub pid: u16,
    pub name: &'static str,
    pub category: DeviceCategory,
}

/// Strictly allowlisted Apple Magic PIDs (NEVER includes `0x024F` SONiX spoofed keyboards).
pub const APPLE_MAGIC_MODELS: &[AppleMagicModel] = &[
    // Magic Keyboards (from src_providers_apple_keyboard.rs)
    AppleMagicModel {
        pid: 0x0267,
        name: "Magic Keyboard",
        category: DeviceCategory::Keyboard,
    },
    AppleMagicModel {
        pid: 0x026C,
        name: "Magic Keyboard with Numeric Keypad",
        category: DeviceCategory::Keyboard,
    },
    AppleMagicModel {
        pid: 0x029C,
        name: "Magic Keyboard",
        category: DeviceCategory::Keyboard,
    },
    AppleMagicModel {
        pid: 0x029A,
        name: "Magic Keyboard with Touch ID",
        category: DeviceCategory::Keyboard,
    },
    AppleMagicModel {
        pid: 0x029F,
        name: "Magic Keyboard with Touch ID and Numeric Keypad",
        category: DeviceCategory::Keyboard,
    },
    AppleMagicModel {
        pid: 0x0320,
        name: "Magic Keyboard",
        category: DeviceCategory::Keyboard,
    },
    AppleMagicModel {
        pid: 0x0321,
        name: "Magic Keyboard with Touch ID",
        category: DeviceCategory::Keyboard,
    },
    AppleMagicModel {
        pid: 0x0322,
        name: "Magic Keyboard with Touch ID and Numeric Keypad",
        category: DeviceCategory::Keyboard,
    },
    // Magic Trackpad 2 / USB-C
    AppleMagicModel {
        pid: 0x0265,
        name: "Magic Trackpad",
        category: DeviceCategory::Mouse,
    },
    AppleMagicModel {
        pid: 0x0324,
        name: "Magic Trackpad",
        category: DeviceCategory::Mouse,
    },
    // Magic Mouse 2 / USB-C
    AppleMagicModel {
        pid: 0x0269,
        name: "Magic Mouse",
        category: DeviceCategory::Mouse,
    },
    AppleMagicModel {
        pid: 0x0323,
        name: "Magic Mouse",
        category: DeviceCategory::Mouse,
    },
];

pub fn find_apple_magic_model(vid: u16, pid: u16) -> Option<&'static AppleMagicModel> {
    if !matches!(vid, VID_APPLE_USB | VID_APPLE_BT) {
        return None;
    }
    APPLE_MAGIC_MODELS.iter().find(|m| m.pid == pid)
}

/// Parses Apple Magic HID Report `0x90`: `[0x90, status, level, ..]`.
pub fn parse_apple_magic_report_90(buf: &[u8]) -> Option<(u8, ChargingState)> {
    let [APPLE_BATTERY_REPORT_ID, status, level, ..] = *buf else {
        return None;
    };
    if !(1..=100).contains(&level) {
        return None;
    }
    let charger = (status & 0x02) != 0;
    let charging = if charger {
        if level == 100 {
            ChargingState::Full
        } else {
            ChargingState::Charging
        }
    } else {
        ChargingState::Discharging
    };
    Some((level, charging))
}

fn poll_apple_magic(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let vid = info.vendor_id();
    let pid = info.product_id();
    let Some(model) = find_apple_magic_model(vid, pid) else {
        return VendorPollStatus::NotApplicable;
    };

    // Read Report 0x90 over the control pipe (`HidD_GetInputReport` on Windows,
    // `HidDevice::get_input_report` on Linux/macOS), falling back to `get_feature_report`.
    let mut buf = [0u8; 128];
    buf[0] = APPLE_BATTERY_REPORT_ID;
    let parsed = crate::get_control_input_report(dev, info, &mut buf)
        .and_then(|n| parse_apple_magic_report_90(&buf[..n]))
        .or_else(|| {
            let mut fbuf = [0u8; 128];
            fbuf[0] = APPLE_BATTERY_REPORT_ID;
            dev.get_feature_report(&mut fbuf)
                .ok()
                .and_then(|n| parse_apple_magic_report_90(&fbuf[..n]))
        });

    let Some((percent, charging)) = parsed else {
        // An Apple Magic device has several HID collections; non-battery collections return no 0x90.
        return VendorPollStatus::NotApplicable;
    };

    let path_lower = info.path().to_string_lossy().to_ascii_lowercase();
    let connection =
        if vid == VID_APPLE_BT || path_lower.contains("{00001124-") || path_lower.contains("bth") {
            ConnectionKind::Bluetooth
        } else {
            ConnectionKind::WiredUsb
        };
    let serial = crate::device_serial_or_vid_pid(info);
    let raw_name = Some(crate::clean_product_name(info).unwrap_or_else(|| model.name.to_string()));

    VendorPollStatus::Matched(vec![crate::build_hid_device(
        format!("apple:{pid:04x}:{serial}"),
        raw_name,
        model.category,
        connection,
        percent,
        charging,
        None,
        "hid-apple",
        now,
    )])
}

// ============================================================================
// Public unified poller
// ============================================================================

/// Polls OEM wireless mouse platforms (Keychron, Pulsar, MCHOSE, ATK BitMouse, MSI,
/// Darmoshark, Machenike, AJAZZ, AULA, Delux, Niceboy, Sinowealth, DAREU, RK) and Apple Magic.
pub fn poll_oem_mouse_with_status(
    dev: &HidDevice,
    info: &DeviceInfo,
    now: u64,
) -> VendorPollStatus {
    match info.vendor_id() {
        VID_KEYCHRON => poll_keychron(dev, info, now),
        VID_PULSAR => poll_pulsar(dev, info, now),
        VID_MCHOSE_V1 | VID_MCHOSE_V2 => poll_mchose(dev, info, now),
        VID_ATK_BITMOUSE => poll_atk_bitmouse(dev, info, now),
        VID_MSI => poll_msi(dev, info, now),
        VID_TELINK => poll_telink(dev, info, now),
        VID_NORDIC => poll_darmoshark_m3s_pro(dev, info, now),
        VID_AJAZZ_RX if info.product_id() == 0x5C2F => poll_aj179(dev, info, now),
        VID_AULA_RX | VID_AULA_CABLE => poll_aula_sc580(dev, info, now),
        VID_SINOWEALTH => poll_sinowealth_receiver(dev, info, now),
        VID_DAREU => poll_dareu(dev, info, now),
        VID_ARTERY_RK => poll_rk_mg6_pro(dev, info, now),
        VID_APPLE_USB | VID_APPLE_BT => poll_apple_magic(dev, info, now),
        _ => VendorPollStatus::NotApplicable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect()
    }

    fn pad(len: usize, head: &[u8]) -> Vec<u8> {
        let mut v = vec![0u8; len];
        let n = head.len().min(len);
        v[..n].copy_from_slice(&head[..n]);
        v
    }

    fn desc_with(in_len: usize, out_len: usize, feat_len: usize) -> ReportDescriptorInfo {
        let mut info = ReportDescriptorInfo::default();
        if in_len > 0 {
            info.input_bytes.insert(0, in_len);
        }
        if out_len > 0 {
            info.output_bytes.insert(0, out_len);
        }
        if feat_len > 0 {
            info.feature_bytes.insert(0, feat_len);
        }
        info
    }

    // ---- Keychron ----

    #[test]
    fn keychron_slots_8k_4k_1k_and_nape_pro() {
        // 8K Ultra-Link slot list
        let slot_pkt = pad(64, &hex("B6 03 02 34 34 49 D0 00 34 34 48 D0 01"));
        let slots = parse_receiver_slots(&slot_pkt, 3, false);
        assert_eq!(slots, vec![(0x3434, 0xD049, 0), (0x3434, 0xD048, 1)]);
        assert_eq!(
            pick_keychron_slot(&slots, is_keychron_mouse_id),
            Some((0xD048, true))
        );
        // Keyboard-only receiver returns None
        assert_eq!(
            pick_keychron_slot(&[(0x3434, 0x0A50, 1)], is_keychron_mouse_id),
            None
        );

        // 8K status byte 20
        let mut st = pad(64, &[0xB4, 0x06]);
        st[20] = 0xE4; // 100% + charging
        assert_eq!(
            parse_keychron_8k_status(&st),
            Some(OemBatteryReading::Online {
                percent: Some(100),
                charging: ChargingState::Charging,
                voltage_mv: None,
            })
        );
        assert_eq!(parse_keychron_8k_status(&pad(64, &[0xB4, 0x04])), None);

        // 4K Nordic checksum & replies
        assert_eq!(build_nordic_request(0x01, 0x01)[64], 0x1E);
        assert_eq!(build_nordic_request(0x41, 0x01)[64], 0xDE);
        assert_eq!(build_nordic_request(0x40, 0x00)[64], 0xE0);
        assert!(is_nordic_8k_receiver(&pad(
            64,
            &hex("01 00 81 01 00 00 34 34 00 00 01 40")
        )));
        assert!(!is_nordic_8k_receiver(&pad(
            64,
            &hex("01 00 81 01 00 00 12 05 00 00 00 00 00")
        )));
        assert_eq!(
            parse_keychron_4k_state(&pad(64, &hex("41 00 81 01 00 01 49 02"))),
            Some(OemBatteryReading::Online {
                percent: Some(73),
                charging: ChargingState::Charging,
                voltage_mv: None,
            })
        );
        assert_eq!(
            parse_keychron_4k_state(&pad(64, &hex("41 00 81 01 00 02 64"))),
            Some(OemBatteryReading::Online {
                percent: Some(100),
                charging: ChargingState::Full,
                voltage_mv: None,
            })
        );

        // 1K DMS status
        let dms = parse_dms_status(&hex("51 06 01 00 34 34 33 D0 00 00 01 57 00")).unwrap();
        assert_eq!((dms.vid, dms.pid), (0x3434, 0xD033));
        assert_eq!(
            parse_keychron_1k_reading(&dms),
            OemBatteryReading::Online {
                percent: Some(87),
                charging: ChargingState::Discharging,
                voltage_mv: None,
            }
        );

        // Nape Pro
        let km = pad(32, &hex("B2 03 34 34 40 04 01"));
        assert_eq!(
            parse_receiver_slots(&km, 2, true),
            vec![(0x3434, 0x4004, 1)]
        );
        assert_eq!(
            parse_nape_pro_battery(&pad(32, &[0xA7, 0x31, 88, 1])),
            Some(OemBatteryReading::Online {
                percent: Some(88),
                charging: ChargingState::Charging,
                voltage_mv: None,
            })
        );
    }

    // ---- Pulsar ----

    #[test]
    fn pulsar_request_and_reply_parsing() {
        assert!(is_pulsar_collection(0xFFFF, 0x0001, &desc_with(0, 0, 64)));
        assert!(!is_pulsar_collection(0xFFFF, 0x0001, &desc_with(0, 0, 32)));

        let req = build_pulsar_request();
        assert_eq!(&req[..5], &[0x00, 0x00, 0x08, 0x81, 0x01]);
        assert_eq!(&req[63..65], &[0x8A, 0x00]);

        let win_reply = pad(65, &[0x00, 0x01, 0x08, 0x81, 0x01, 0x00, 0x00, 92]);
        assert_eq!(parse_pulsar_level(&win_reply), Some(92));
        let linux_reply = pad(64, &[0x01, 0x08, 0x81, 0x01, 0x00, 0x00, 77]);
        assert_eq!(parse_pulsar_level(&linux_reply), Some(77));
        let pending = pad(65, &[0x00, 0x02, 0x08, 0x81, 0x01, 0x00, 0x00, 92]);
        assert_eq!(parse_pulsar_level(&pending), None);
    }

    // ---- MCHOSE V2 & V3 ----

    #[test]
    fn mchose_v2_and_v3_parsing() {
        let req_short = build_mchose_v2_request(MCHOSE_SHORT_ID);
        assert_eq!(req_short.len(), 21);
        assert_eq!(&req_short[..3], &[0x11, 0xF9, 0xFF]);

        // Captured Realtek-vendor A5 Ultra response
        let a5 = pad(65, &hex("11 F9 25 F4 9D B8 FF FD F5 FC F6 C3 FF C0"));
        assert_eq!(
            parse_mchose_v2_status(&a5),
            MchoseV2Status::Level {
                model: 0x4762,
                level: 60,
                charging: false,
            }
        );
        assert_eq!(
            parse_mchose_v2_status(&pad(65, &req_short)),
            MchoseV2Status::Empty
        );

        // Long fallback when short only echoes
        let mut calls = (0usize, 0usize);
        let a5_lvl = MchoseV2Status::Level {
            model: 0x4762,
            level: 60,
            charging: false,
        };
        let res = read_mchose_v2_with(|rep| {
            if rep == MCHOSE_SHORT_ID {
                calls.0 += 1;
                Some(MchoseV2Status::Empty)
            } else {
                calls.1 += 1;
                Some(if calls.1 % 2 == 1 {
                    MchoseV2Status::Empty
                } else {
                    a5_lvl
                })
            }
        });
        assert_eq!(res, a5_lvl);
        assert_eq!(calls, (6, 4));

        // V3 request & response
        assert_eq!(
            build_mchose_v3_request(),
            [0x4D, 0x01, 0x01, 0x00, 0x00, 0x09, 0x00, 0x00, 0x08]
        );
        let data = hex("37 38 26 40 04 00 00 00 00 10 02 01 55 00 08 E4");
        let mut r = vec![0x4D, 0x01, 0x01, data.len() as u8, 0x00, 0x09, 0x00, 0x00];
        r.extend_from_slice(&data);
        r.push(xor_bytes(&r[2..]));
        assert_eq!(
            parse_mchose_v3_info(&pad(64, &r)),
            MchoseV3Info::Info {
                linked: true,
                charging: true,
                level: 85,
            }
        );
        assert_eq!(
            parse_mchose_v3_info(&pad(64, &hex("4D 01 01 01 00 09 00 00 FF 00"))),
            MchoseV3Info::Busy
        );
    }

    // ---- ATK / VXE BitMouse ----

    #[test]
    fn atk_bitmouse_strict_usage_page_and_packets() {
        assert!(is_atk_bitmouse_interface(0x373B, 0x1216, 0xFF05, 0x0001));
        assert!(is_atk_bitmouse_interface(0x373B, 0x1155, 0xFF05, 0x0001));
        // Must NEVER match compx_hid (0xFF02) or sonix_hid (0xFF60) or unknown PIDs
        assert!(!is_atk_bitmouse_interface(0x373B, 0x1216, 0xFF02, 0x0001));
        assert!(!is_atk_bitmouse_interface(0x373B, 0x111F, 0xFF60, 0x0061));
        assert!(!is_atk_bitmouse_interface(0x373B, 0x9999, 0xFF05, 0x0001));

        assert_eq!(
            &build_bitmouse_request(1, BITMOUSE_CMD_LEVEL)[..8],
            &hex("08 7D 72 02 00 01 07 01")[..]
        );
        let nl_reply = pad(64, &hex("08 72 00 05 00 07 01 5A BC 10"));
        assert_eq!(parse_bitmouse_value(&nl_reply, 0x07, false), Some(90));
        assert_eq!(parse_bitmouse_value(&nl_reply, 0x07, true), Some(90));
        assert_eq!(
            parse_bitmouse_value(&pad(64, &hex("08 72 FF 3A 01 07 01 3C")), 0x07, false),
            None
        );
        assert_eq!(
            parse_bitmouse_value(&pad(64, &hex("08 72 01 3A 01 07 01 3C")), 0x07, true),
            None
        );
        assert_eq!(
            parse_bitmouse_value(&pad(64, &hex("08 72 01 3A 01 07 01 3C")), 0x07, false),
            Some(60)
        );
    }

    // ---- MSI ----

    #[test]
    fn msi_status_parsing() {
        let r = pad(64, &hex("0F 20 00 00 23 05 7A 91 00 00 00 00 05 80 56"));
        assert_eq!(
            parse_msi_status(&r),
            Some(OemBatteryReading::Online {
                percent: Some(86),
                charging: ChargingState::Discharging,
                voltage_mv: None,
            })
        );
        assert_eq!(parse_msi_status(&pad(64, &hex("FF AA 00 00 0F 20"))), None);
    }

    // ---- OEM mice (Machenike, Darmoshark, AJAZZ, AULA, Delux, Niceboy, Sinowealth, DAREU, RK) ----

    #[test]
    fn machenike_darmoshark_ajazz_aula_delux_niceboy_sinowealth_dareu_rk() {
        // Machenike L7
        let l7_rx = parse_dms_status(&hex(
            "51 06 01 00 8A 24 4E FF 05 01 09 40 00 00 00 00 00 00 00 00 00",
        ))
        .unwrap();
        assert_eq!(
            parse_machenike_l7_reading(&l7_rx, false),
            OemBatteryReading::Online {
                percent: Some(64),
                charging: ChargingState::Discharging,
                voltage_mv: None,
            }
        );
        let l7_unlinked = parse_dms_status(&hex(
            "51 06 01 00 8A 24 4E FF 05 01 01 40 01 00 00 00 00 00 00 00 00",
        ))
        .unwrap();
        assert_eq!(
            parse_machenike_l7_reading(&l7_unlinked, false),
            OemBatteryReading::Sleeping
        );

        // Darmoshark M3S Pro
        let mut m3s = pad(64, &hex("41 00 8C 01 00 00 5A"));
        m3s[63] = 0xA1u8.wrapping_sub(byte_sum(&m3s[..63]) as u8);
        assert_eq!(
            parse_darmoshark_m3s_pro_reply(&m3s),
            Some(OemBatteryReading::Online {
                percent: Some(90),
                charging: ChargingState::Discharging,
                voltage_mv: None,
            })
        );
        m3s[6] = 0x5B;
        assert_eq!(parse_darmoshark_m3s_pro_reply(&m3s), None);

        // AJAZZ AJ179 & AULA SC580
        let aj = hex("10 00 01 0B 4D 31 37 39 00 00 95 01 00 51 01 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 D6");
        let aj_info = parse_xichen_device_info(&aj, 0x10).unwrap();
        assert_eq!(
            parse_aj179_reading(aj_info, true),
            (
                OemBatteryReading::Online {
                    percent: Some(81),
                    charging: ChargingState::Discharging,
                    voltage_mv: None,
                },
                Some("AJAZZ AJ179")
            )
        );
        assert_eq!(
            parse_sc580_reading(XichenDeviceInfo::Info {
                model: *b"M137",
                power: 1,
                level: 100,
                linked: true,
            }),
            OemBatteryReading::Online {
                percent: None,
                charging: ChargingState::Charging,
                voltage_mv: None,
            }
        );

        // Delux M800 Pro
        let mut delux = pad(33, &hex("0C 01 20 00 05 00 01 00 4D 38 30 32"));
        delux[18] = 81;
        delux[19] = 0;
        assert_eq!(parse_delux_model(&delux), Some(*b"M802"));
        assert_eq!(
            parse_delux_reading(&delux, true),
            OemBatteryReading::Online {
                percent: Some(81),
                charging: ChargingState::Discharging,
                voltage_mv: None,
            }
        );

        // Niceboy MW400
        assert_eq!(
            parse_niceboy_reply(&hex("05 49 FA 48 EA 03 00")),
            Some(OemBatteryReading::Online {
                percent: Some(90),
                charging: ChargingState::Discharging,
                voltage_mv: Some(4133),
            })
        );

        // Sinowealth stock receiver
        assert!(is_sinowealth_receiver_collection(
            0xFF00,
            0x0001,
            1,
            &desc_with(0, 0, 7)
        ));
        assert!(parse_sinowealth_link(&[0x05, 0x80, 0x01, 0x00]));
        assert_eq!(
            parse_sinowealth_level(&[0x05, 0x90, 0x11, 75]),
            Some(OemBatteryReading::Online {
                percent: Some(75),
                charging: ChargingState::Discharging,
                voltage_mv: None,
            })
        );

        // DAREU A980 Pro
        let list = pad(65, &hex("0A 02 06 00 A0 00 00 02 00 11 48 01 11 48"));
        assert!(is_togran_answer(&list, 0x00, 0xA0));
        assert_eq!(parse_togran_present(&list), Some((2, 0x1148)));
        let d_bat = pad(65, &hex("0A 22 04 07 80 00 00 01 03 04"));
        assert_eq!(
            parse_togran_battery(&d_bat),
            OemBatteryReading::Online {
                percent: Some(75),
                charging: ChargingState::Charging,
                voltage_mv: None,
            }
        );

        // Royal Kludge MG6 Pro
        assert!(is_rk_mg6_collection(
            0x00A6,
            0xFF00,
            0x0001,
            &desc_with(64, 64, 0)
        ));
        assert!(!is_rk_mg6_collection(
            0x00A6,
            0xFFF2,
            0x0001,
            &desc_with(64, 64, 0)
        ));
        let rk = pad(64, &hex("01 01 02 11 06 10 5F 00 00 00 00"));
        assert_eq!(
            parse_rk_mg6_battery(&rk, false),
            Some(OemBatteryReading::Online {
                percent: Some(95),
                charging: ChargingState::Discharging,
                voltage_mv: Some(4102),
            })
        );
    }

    // ---- Apple Magic ----

    #[test]
    fn apple_magic_allowlist_never_matches_sonix_024f_and_parses_report_90() {
        assert!(find_apple_magic_model(0x05AC, 0x0267).is_some());
        assert!(find_apple_magic_model(0x004C, 0x029A).is_some());
        assert!(find_apple_magic_model(0x004C, 0x0265).is_some());
        assert!(find_apple_magic_model(0x004C, 0x0269).is_some());
        // CRITICAL: 05AC:024F (SONiX keyboard) must NEVER match Apple Magic!
        assert!(find_apple_magic_model(0x05AC, 0x024F).is_none());
        assert!(find_apple_magic_model(0x004C, 0x024F).is_none());

        assert_eq!(
            parse_apple_magic_report_90(&[0x90, 0x03, 0x64]),
            Some((100, ChargingState::Full))
        );
        assert_eq!(
            parse_apple_magic_report_90(&[0x90, 0x03, 0x4A]),
            Some((74, ChargingState::Charging))
        );
        assert_eq!(
            parse_apple_magic_report_90(&[0x90, 0x01, 0x4A]),
            Some((74, ChargingState::Discharging))
        );
        assert_eq!(
            parse_apple_magic_report_90(&[0x90, 0x04, 0x4A]),
            Some((74, ChargingState::Discharging))
        );
        assert_eq!(parse_apple_magic_report_90(&[0x90, 0x01, 0x00]), None);
        assert_eq!(parse_apple_magic_report_90(&[0x90, 0x01, 0x65]), None);
        assert_eq!(parse_apple_magic_report_90(&[0x91, 0x01, 0x50]), None);
    }
}
