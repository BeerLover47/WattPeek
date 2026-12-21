//! Read-only vendor HID battery protocols for enthusiast wireless gaming mice.
//!
//! Supported brands (strictly read-only status/battery queries):
//! - **VAXEE / ZYGEN** (`0x3057`, `UP 0xFF05`, feature report `0x0E`, 64B)
//! - **Ninjutso Sora V2 & Sprime PM1** (`0x1915`, `UP 0xFFA0`, feature report `0x05`, `>= 31B`)
//! - **Ninjutso Ten / Ten Air** (`0x093A`, `UP 0xFF01`, feature report `0x06`, `15..=16B`)
//! - **Endgame Gear OP1w 4k / v2 & XM2w 4k / v2** (`0x3367`, `UP 0xFF01:0x0002`, feature report `0xA1`, 64B)
//! - **Cooler Master MM712 / MM731** (`0x2516`, iface 3, `UP 0xFF0A`, output `46 81 00` -> input `47 81`)
//! - **BenQ ZOWIE EC-CW** (`0x04A5`, 64B vendor collection, output `A5 03` -> input `LL HH PP EC`)
//! - **ROCCAT Kone Pro Air** (`0x1E7D:0x2C8E`, iface 2, `UP 0xFF00`, output `90 0A` -> input `90 0A`)
//! - **Finalmouse UltralightX** (`0x361D:0x0100`, `UP 0xFF00`, output `04` -> input `05`, 7-point voltage curve)

use crate::hid_report_battery::{inspect_device_reports, ReportDescriptorInfo};
use crate::VendorPollStatus;
use battmon_core::{ChargingState, ConnectionKind, DeviceBattery, DeviceCategory};
use hidapi::{DeviceInfo, HidDevice};
use std::thread;
use std::time::{Duration, Instant};

// ---- Vendor & Product ID tables ----

pub const VID_VAXEE: u16 = 0x3057;
pub const VID_NORDIC: u16 = 0x1915;
pub const VID_PIXART: u16 = 0x093A;
pub const VID_ENDGAME_GEAR: u16 = 0x3367;
pub const VID_COOLER_MASTER: u16 = 0x2516;
pub const VID_BENQ_ZOWIE: u16 = 0x04A5;
pub const VID_ROCCAT: u16 = 0x1E7D;
pub const VID_FINALMOUSE: u16 = 0x361D;

const VAXEE_DONGLE_PIDS: &[u16] = &[0x0005, 0x1001, 0x1002, 0x2001, 0x2002];
const VAXEE_CABLE_PIDS: &[u16] = &[
    0x1003, 0x1004, 0x1005, 0x1006, 0x1007, 0x1008, 0x1009, 0x1010, 0x1011, 0x1012, 0x1013, 0x1014,
    0x1015,
];

const SORA_V2_PIDS: &[u16] = &[0xAE1C, 0xAE11];
const SORA_V2_CABLE_PIDS: &[u16] = &[0xAE11];
const PM1_PIDS: &[u16] = &[0xAC1C, 0xAC11, 0xAC12, 0xAC13];
const PM1_CABLE_PIDS: &[u16] = &[0xAC11, 0xAC12, 0xAC13];

const TEN_PIDS: &[u16] = &[0xEB01, 0xE020];
const TEN_CABLE_PIDS: &[u16] = &[0xE020];

const ENDGAME_PIDS: &[u16] = &[0x1970, 0x1972, 0x1984, 0x1968, 0x1982];
const ENDGAME_CABLE_PIDS: &[u16] = &[0x1972, 0x1984, 0x1968, 0x1982];

const COOLER_MASTER_PIDS: &[u16] = &[0x01B7, 0x0169, 0x0167];
const COOLER_MASTER_CABLE_PIDS: &[u16] = &[0x0169, 0x0167];

const ZOWIE_CW_PIDS: &[u16] = &[0x8006, 0x8005];
const ZOWIE_CW_CABLE_PIDS: &[u16] = &[0x8005];

const ROCCAT_KONE_PRO_AIR_PID: u16 = 0x2C8E;
const FINALMOUSE_ULX_PID: u16 = 0x0100;

/// Parsed battery outcome for an enthusiast brand mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrandMouseReading {
    Online {
        percent: Option<u8>,
        charging: ChargingState,
        voltage_mv: Option<u16>,
    },
    Sleeping,
}

// ---- Shared low-level helpers ----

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

#[allow(clippy::too_many_arguments)]
fn build_mouse_device(
    id: String,
    raw_name: Option<String>,
    connection: ConnectionKind,
    percent: Option<u8>,
    charging: ChargingState,
    voltage_mv: Option<u16>,
    source: &str,
    now: u64,
) -> DeviceBattery {
    match percent {
        Some(pct) => crate::build_hid_device(
            id,
            raw_name,
            DeviceCategory::Mouse,
            connection,
            pct,
            charging,
            voltage_mv,
            source,
            now,
        ),
        None => DeviceBattery {
            id,
            name: DeviceCategory::Mouse.label_ru().into(),
            raw_name,
            category: DeviceCategory::Mouse,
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

fn usage_matches(usage_page: u16, usage: u16, expected_page: u16, expected_usage: u16) -> bool {
    if usage_page == expected_page && (usage == expected_usage || usage == 0) {
        return true;
    }
    cfg!(target_os = "linux") && usage_page == 0
}

// ============================================================================
// 1. VAXEE / ZYGEN (0x3057)
// ============================================================================

const VAXEE_REPORT_ID: u8 = 0x0E;
const VAXEE_HEADER: u8 = 0xA5;
const VAXEE_CMD_LEVEL: u8 = 0x0B;
const VAXEE_CMD_CHARGING: u8 = 0x10;

pub fn is_vaxee_pid(pid: u16) -> bool {
    VAXEE_DONGLE_PIDS.contains(&pid) || VAXEE_CABLE_PIDS.contains(&pid)
}

pub fn build_vaxee_request(command: u8) -> [u8; 64] {
    let mut pkt = [0u8; 64];
    pkt[0] = VAXEE_REPORT_ID;
    pkt[1] = VAXEE_HEADER;
    pkt[2] = command;
    pkt[3] = 0x01; // read (never 0x02 write)
    pkt[4] = 0x01; // 1 byte of data
    pkt
}

pub fn parse_vaxee_value(reply: &[u8], command: u8) -> Option<u8> {
    if reply.len() >= 6
        && reply[0] == VAXEE_REPORT_ID
        && reply[1] == VAXEE_HEADER
        && reply[2] == command
        && reply[4] == 0x01
    {
        Some(reply[5])
    } else {
        None
    }
}

pub fn parse_vaxee_reading(level: Option<u8>, charging: Option<u8>) -> Option<BrandMouseReading> {
    match (level, charging) {
        (Some(steps), Some(chg)) if steps <= 20 => Some(BrandMouseReading::Online {
            percent: Some(steps * 5),
            charging: if chg != 0 {
                ChargingState::Charging
            } else {
                ChargingState::Discharging
            },
            voltage_mv: None,
        }),
        _ => None,
    }
}

pub fn vaxee_model_name(pid: u16) -> Option<&'static str> {
    match pid {
        0x1003 => Some("VAXEE XE Wireless"),
        0x1004 => Some("ZYGEN NP-01S Wireless"),
        0x1005 => Some("VAXEE AX Wireless"),
        0x1006 => Some("ZYGEN NP-01 Wireless"),
        0x1007 => Some("VAXEE XE-S Wireless"),
        0x1008 => Some("VAXEE XE-S-L Wireless"),
        0x1009 => Some("VAXEE x NINJUTSO Sora Wireless"),
        0x1010 => Some("VAXEE E1 Wireless"),
        0x1011 => Some("ZYGEN NP-01S V2 Wireless"),
        0x1012 => Some("VAXEE XE V2 Wireless"),
        0x1013 => Some("ZYGEN NP-01S Ergo Wireless"),
        0x1014 => Some("ZYGEN NP-01S V3 Wireless"),
        0x1015 => Some("ZYGEN NP-01 Ergo Wireless"),
        _ => None,
    }
}

fn vaxee_get(dev: &HidDevice, command: u8) -> Option<u8> {
    let req = build_vaxee_request(command);
    if dev.send_feature_report(&req).is_err() {
        return None;
    }
    thread::sleep(Duration::from_millis(100));
    get_feature_buf(dev, VAXEE_REPORT_ID, 64).and_then(|r| parse_vaxee_value(&r, command))
}

fn poll_vaxee(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let pid = info.product_id();
    if !is_vaxee_pid(pid) || !usage_matches(info.usage_page(), info.usage(), 0xFF05, 0x0001) {
        return VendorPollStatus::NotApplicable;
    }
    if cfg!(target_os = "linux")
        && info.usage_page() == 0
        && !inspect_device_reports(dev).is_some_and(|d| d.has_feature_id(VAXEE_REPORT_ID))
    {
        return VendorPollStatus::NotApplicable;
    }

    let mut reading = None;
    for attempt in 0..2 {
        if attempt > 0 {
            thread::sleep(Duration::from_millis(250));
        }
        // Always query both level and charging so a stale level echo is never left behind.
        let level = vaxee_get(dev, VAXEE_CMD_LEVEL);
        let charging = vaxee_get(dev, VAXEE_CMD_CHARGING);
        if let Some(res) = parse_vaxee_reading(level, charging) {
            reading = Some(res);
            break;
        }
    }

    let Some(BrandMouseReading::Online {
        percent,
        charging,
        voltage_mv,
    }) = reading
    else {
        return VendorPollStatus::Sleeping("VAXEE mouse sleeping or not linked".into());
    };

    let connection = if VAXEE_CABLE_PIDS.contains(&pid) {
        ConnectionKind::WiredUsb
    } else {
        ConnectionKind::UsbDongle
    };
    let raw_name = vaxee_model_name(pid)
        .map(str::to_string)
        .or_else(|| crate::clean_product_name(info))
        .or_else(|| Some("VAXEE Wireless Mouse".into()));
    let serial = crate::device_serial_or_vid_pid(info);

    VendorPollStatus::Matched(vec![build_mouse_device(
        format!("vaxee:{pid:04x}:{serial}"),
        raw_name,
        connection,
        percent,
        charging,
        voltage_mv,
        "hid-vaxee",
        now,
    )])
}

// ============================================================================
// 2. Ninjutso Sora V2 & Sprime PM1 (0x1915, shared Nordic VID)
// ============================================================================

const STATUS_15_REPORT_ID: u8 = 0x05;
const STATUS_15_CMD: u8 = 0x15;

pub fn is_status_15_collection(usage_page: u16, usage: u16, desc: &ReportDescriptorInfo) -> bool {
    usage_matches(usage_page, usage, 0xFFA0, 0x0001) && desc.max_feature_bytes() >= 31
}

pub fn build_status_15_request() -> [u8; 32] {
    let mut pkt = [0u8; 32];
    pkt[0] = STATUS_15_REPORT_ID;
    pkt[1] = STATUS_15_CMD;
    pkt[4] = 0x01;
    pkt
}

pub fn parse_status_15_reply(
    reply: &[u8],
    cable: bool,
    has_full_flag: bool,
) -> Option<BrandMouseReading> {
    if reply.len() < 13
        || reply[0] != STATUS_15_REPORT_ID
        || reply[1] != STATUS_15_CMD
        || reply[9] > 100
    {
        return None;
    }
    if !cable && reply[12] == 0 {
        return Some(BrandMouseReading::Sleeping);
    }
    let chg = reply[10] != 0;
    if has_full_flag && reply[11] != 0 {
        return Some(BrandMouseReading::Online {
            percent: Some(100),
            charging: if chg {
                ChargingState::Full
            } else {
                ChargingState::Discharging
            },
            voltage_mv: None,
        });
    }
    if reply[9] == 0 {
        return Some(BrandMouseReading::Online {
            percent: None,
            charging: if chg {
                ChargingState::Charging
            } else {
                ChargingState::Discharging
            },
            voltage_mv: None,
        });
    }
    Some(BrandMouseReading::Online {
        percent: Some(reply[9]),
        charging: if chg {
            ChargingState::Charging
        } else {
            ChargingState::Discharging
        },
        voltage_mv: None,
    })
}

fn poll_status_15(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let pid = info.product_id();
    let (default_name, id_prefix, source, cable, has_full_flag) = if SORA_V2_PIDS.contains(&pid) {
        (
            "Ninjutso Sora V2",
            "ninjutso",
            "hid-ninjutso",
            SORA_V2_CABLE_PIDS.contains(&pid),
            false,
        )
    } else if PM1_PIDS.contains(&pid) {
        (
            "Sprime PM1",
            "sprime",
            "hid-sprime",
            PM1_CABLE_PIDS.contains(&pid),
            true,
        )
    } else {
        return VendorPollStatus::NotApplicable;
    };

    // Shared Nordic VID (0x1915): require descriptor verification before writing.
    let Some(desc) = inspect_device_reports(dev) else {
        return VendorPollStatus::NotApplicable;
    };
    if !is_status_15_collection(info.usage_page(), info.usage(), &desc) {
        return VendorPollStatus::NotApplicable;
    }

    let req = build_status_15_request();
    let mut last = BrandMouseReading::Sleeping;
    for attempt in 0..4 {
        if attempt > 0 {
            thread::sleep(Duration::from_millis(90));
        }
        if dev.send_feature_report(&req).is_err() {
            break;
        }
        thread::sleep(Duration::from_millis(15));
        let Some(reply) = get_feature_buf(dev, STATUS_15_REPORT_ID, 64) else {
            continue;
        };
        if let Some(parsed) = parse_status_15_reply(&reply, cable, has_full_flag) {
            last = parsed;
            if matches!(parsed, BrandMouseReading::Online { .. }) {
                break;
            }
        }
    }

    match last {
        BrandMouseReading::Online {
            percent: Some(pct),
            charging,
            voltage_mv,
        } => {
            let connection = if cable {
                ConnectionKind::WiredUsb
            } else {
                ConnectionKind::UsbDongle
            };
            let raw_name =
                Some(crate::clean_product_name(info).unwrap_or_else(|| default_name.into()));
            let serial = crate::device_serial_or_vid_pid(info);
            VendorPollStatus::Matched(vec![build_mouse_device(
                format!("{id_prefix}:{pid:04x}:{serial}"),
                raw_name,
                connection,
                Some(pct),
                charging,
                voltage_mv,
                source,
                now,
            )])
        }
        BrandMouseReading::Online {
            percent: None,
            charging: ChargingState::Charging,
            voltage_mv,
        } => {
            let connection = if cable {
                ConnectionKind::WiredUsb
            } else {
                ConnectionKind::UsbDongle
            };
            let raw_name =
                Some(crate::clean_product_name(info).unwrap_or_else(|| default_name.into()));
            let serial = crate::device_serial_or_vid_pid(info);
            VendorPollStatus::Matched(vec![build_mouse_device(
                format!("{id_prefix}:{pid:04x}:{serial}"),
                raw_name,
                connection,
                None,
                ChargingState::Charging,
                voltage_mv,
                source,
                now,
            )])
        }
        _ => VendorPollStatus::Sleeping(format!("{default_name} sleeping or not linked")),
    }
}

// ============================================================================
// 3. Ninjutso Ten / Ten Air (0x093A, shared PixArt VID)
// ============================================================================

const TEN_REPORT_ID: u8 = 0x06;
const TEN_CMD_CHARGING: u8 = 0x11;
const TEN_CMD_LEVEL: u8 = 0x12;
const TEN_CMD_LINKED: u8 = 0x13;

pub fn is_ten_collection(usage_page: u16, usage: u16, desc: &ReportDescriptorInfo) -> bool {
    usage_matches(usage_page, usage, 0xFF01, 0x0001)
        && (15..=16).contains(&desc.max_feature_bytes())
}

pub fn build_ten_request(command: u8) -> [u8; 16] {
    let mut pkt = [0u8; 16];
    pkt[0] = TEN_REPORT_ID;
    pkt[1] = command;
    pkt[4] = 0x01;
    pkt
}

pub fn parse_ten_value(reply: &[u8], command: u8) -> Option<u8> {
    if reply.len() >= 9 && reply[0] == TEN_REPORT_ID && reply[1] == command {
        Some(reply[8])
    } else {
        None
    }
}

pub fn parse_ten_reading(level: u8, charging: u8) -> BrandMouseReading {
    let chg = if charging != 0 {
        ChargingState::Charging
    } else {
        ChargingState::Discharging
    };
    if (1..=100).contains(&level) {
        BrandMouseReading::Online {
            percent: Some(level),
            charging: chg,
            voltage_mv: None,
        }
    } else {
        BrandMouseReading::Online {
            percent: None,
            charging: chg,
            voltage_mv: None,
        }
    }
}

fn ten_get(dev: &HidDevice, command: u8) -> Option<u8> {
    let req = build_ten_request(command);
    if dev.send_feature_report(&req).is_err() {
        return None;
    }
    for _ in 0..3 {
        thread::sleep(Duration::from_millis(30));
        if let Some(v) =
            get_feature_buf(dev, TEN_REPORT_ID, 16).and_then(|r| parse_ten_value(&r, command))
        {
            return Some(v);
        }
    }
    None
}

fn poll_ninjutso_ten(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let pid = info.product_id();
    if !TEN_PIDS.contains(&pid) {
        return VendorPollStatus::NotApplicable;
    }
    // Shared PixArt VID (0x093A): require descriptor verification.
    let Some(desc) = inspect_device_reports(dev) else {
        return VendorPollStatus::NotApplicable;
    };
    if !is_ten_collection(info.usage_page(), info.usage(), &desc) {
        return VendorPollStatus::NotApplicable;
    }

    let Some(linked) = ten_get(dev, TEN_CMD_LINKED) else {
        return VendorPollStatus::Sleeping("Ninjutso Ten not responding".into());
    };
    if linked != 1 {
        return VendorPollStatus::Sleeping("Ninjutso Ten asleep or not linked".into());
    }
    let (Some(level), Some(charging)) =
        (ten_get(dev, TEN_CMD_LEVEL), ten_get(dev, TEN_CMD_CHARGING))
    else {
        return VendorPollStatus::Sleeping("Ninjutso Ten level read failed".into());
    };

    match parse_ten_reading(level, charging) {
        BrandMouseReading::Online {
            percent: Some(pct),
            charging,
            voltage_mv,
        } => {
            let connection = if TEN_CABLE_PIDS.contains(&pid) {
                ConnectionKind::WiredUsb
            } else {
                ConnectionKind::UsbDongle
            };
            let raw_name = Some(
                crate::clean_product_name(info)
                    .unwrap_or_else(|| "Ninjutso Ten / Ten Air".to_string()),
            );
            let serial = crate::device_serial_or_vid_pid(info);
            VendorPollStatus::Matched(vec![build_mouse_device(
                format!("ninjutso-ten:{pid:04x}:{serial}"),
                raw_name,
                connection,
                Some(pct),
                charging,
                voltage_mv,
                "hid-ninjutso",
                now,
            )])
        }
        _ => VendorPollStatus::Sleeping("Ninjutso Ten reported unknown level".into()),
    }
}

// ============================================================================
// 4. Endgame Gear OP1w 4k / v2 & XM2w 4k / v2 (0x3367)
// ============================================================================

const ENDGAME_REPORT_ID: u8 = 0xA1;
const ENDGAME_CMD_MOUSE_INFO: u8 = 0x0E;
const ENDGAME_CMD_PROBE: u8 = 0x0F;
const ENDGAME_CMD_LEVEL: u8 = 0xB4;
const ENDGAME_TARGET_MOUSE: u8 = 0x0F;
const ENDGAME_STATUS_OK: u8 = 0x01;
const ENDGAME_STATUS_BUSY: u8 = 0x03;
const ENDGAME_DATA_OFF: usize = 16;

pub fn build_endgame_request(command: u8, target: u8) -> [u8; 64] {
    let mut pkt = [0u8; 64];
    pkt[0] = ENDGAME_REPORT_ID;
    pkt[1] = command;
    pkt[2] = target;
    pkt
}

pub fn parse_endgame_mouse_pid(reply: &[u8]) -> Option<u16> {
    let d = reply.get(ENDGAME_DATA_OFF..ENDGAME_DATA_OFF + 4)?;
    (reply.len() >= ENDGAME_DATA_OFF + 4
        && reply[0] == ENDGAME_REPORT_ID
        && reply[1] == ENDGAME_STATUS_OK
        && d[0] == 0x67
        && d[1] == 0x33)
        .then(|| u16::from_le_bytes([d[2], d[3]]))
}

pub fn parse_endgame_level(reply: &[u8]) -> Option<u8> {
    let level = *reply.get(ENDGAME_DATA_OFF)?;
    (reply[0] == ENDGAME_REPORT_ID && reply[1] == ENDGAME_STATUS_OK && level <= 100)
        .then_some(level)
}

pub fn parse_endgame_reading(level: Option<u8>, cable: bool) -> BrandMouseReading {
    match (level, cable) {
        (Some(100), true) => BrandMouseReading::Online {
            percent: Some(100),
            charging: ChargingState::Full,
            voltage_mv: None,
        },
        (_, true) => BrandMouseReading::Online {
            percent: None,
            charging: ChargingState::Charging,
            voltage_mv: None,
        },
        (Some(pct), false) => BrandMouseReading::Online {
            percent: Some(pct),
            charging: ChargingState::Discharging,
            voltage_mv: None,
        },
        (None, false) => BrandMouseReading::Sleeping,
    }
}

pub fn endgame_model_name(pid: u16) -> Option<&'static str> {
    match pid {
        0x1972 => Some("Endgame Gear OP1w 4k"),
        0x1984 => Some("Endgame Gear OP1w 4k v2"),
        0x1968 => Some("Endgame Gear XM2w 4k"),
        0x1982 => Some("Endgame Gear XM2w 4k v2"),
        _ => None,
    }
}

fn endgame_command(dev: &HidDevice, command: u8, target: u8) -> Option<Vec<u8>> {
    let req = build_endgame_request(command, target);
    if dev.send_feature_report(&req).is_err() {
        return None;
    }
    for wait_ms in [150u64, 200, 400, 600] {
        thread::sleep(Duration::from_millis(wait_ms));
        let reply = get_feature_buf(dev, ENDGAME_REPORT_ID, 64)?;
        if reply.len() < ENDGAME_DATA_OFF + 4 || reply[0] != ENDGAME_REPORT_ID {
            return None;
        }
        if reply[1] != ENDGAME_STATUS_BUSY {
            return Some(reply);
        }
    }
    None
}

fn poll_endgame_gear(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let pid = info.product_id();
    if !ENDGAME_PIDS.contains(&pid)
        || !usage_matches(info.usage_page(), info.usage(), 0xFF01, 0x0002)
    {
        return VendorPollStatus::NotApplicable;
    }
    if cfg!(target_os = "linux")
        && info.usage_page() == 0
        && !inspect_device_reports(dev).is_some_and(|d| d.has_feature_id(ENDGAME_REPORT_ID))
    {
        return VendorPollStatus::NotApplicable;
    }

    let cable = ENDGAME_CABLE_PIDS.contains(&pid);
    let mut mouse_pid = endgame_command(dev, ENDGAME_CMD_MOUSE_INFO, 0x00)
        .and_then(|r| parse_endgame_mouse_pid(&r));
    if mouse_pid.is_none() && !cable {
        // After a failed exchange, the dongle needs a read-only probe (0x0F -> 0x0F) to clear its state.
        let cleared = endgame_command(dev, ENDGAME_CMD_PROBE, ENDGAME_TARGET_MOUSE)
            .is_some_and(|r| r[1] == ENDGAME_STATUS_OK);
        if cleared {
            mouse_pid = endgame_command(dev, ENDGAME_CMD_MOUSE_INFO, 0x00)
                .and_then(|r| parse_endgame_mouse_pid(&r));
        }
    }

    let Some(resolved_pid) = mouse_pid else {
        return VendorPollStatus::Sleeping("Endgame Gear mouse sleeping or unreachable".into());
    };

    let level = endgame_command(dev, ENDGAME_CMD_LEVEL, 0x00).and_then(|r| parse_endgame_level(&r));
    match parse_endgame_reading(level, cable) {
        BrandMouseReading::Online {
            percent,
            charging,
            voltage_mv,
        } => {
            let connection = if cable {
                ConnectionKind::WiredUsb
            } else {
                ConnectionKind::UsbDongle
            };
            let raw_name = endgame_model_name(resolved_pid)
                .map(str::to_string)
                .or_else(|| crate::clean_product_name(info))
                .or_else(|| Some("Endgame Gear 4k Mouse".into()));
            VendorPollStatus::Matched(vec![build_mouse_device(
                format!("endgame:{resolved_pid:04x}"),
                raw_name,
                connection,
                percent,
                charging,
                voltage_mv,
                "hid-endgame",
                now,
            )])
        }
        BrandMouseReading::Sleeping => {
            VendorPollStatus::Sleeping("Endgame Gear mouse sleeping".into())
        }
    }
}

// ============================================================================
// 5. Cooler Master MM712 / MM731 (0x2516)
// ============================================================================

#[cfg(test)]
pub fn is_cooler_master_status(buf: &[u8]) -> bool {
    let d = strip_optional_id0(buf, 13);
    d.len() >= 13 && d[0] == 0x47 && d[1] == 0x81
}

pub fn parse_cooler_master_status(buf: &[u8]) -> Option<(u8, BrandMouseReading)> {
    let d = strip_optional_id0(buf, 13);
    if d.len() < 13 || d[0] != 0x47 || d[1] != 0x81 {
        return None;
    }
    let model_byte = d[2];
    let charging = if d[11] != 0 {
        ChargingState::Charging
    } else {
        ChargingState::Discharging
    };
    let percent = (1..=100).contains(&d[10]).then_some(d[10]);
    Some((
        model_byte,
        BrandMouseReading::Online {
            percent,
            charging,
            voltage_mv: None,
        },
    ))
}

pub fn cooler_master_model_name(pid: u16, model_byte: u8) -> Option<&'static str> {
    match (pid, model_byte) {
        (0x0169, _) | (0x01B7, 0x50) => Some("Cooler Master MM712"),
        (0x0167, _) | (0x01B7, 0x70) => Some("Cooler Master MM731"),
        _ => None,
    }
}

fn poll_cooler_master(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let pid = info.product_id();
    if !COOLER_MASTER_PIDS.contains(&pid)
        || !usage_matches(info.usage_page(), info.usage(), 0xFF0A, 0x0001)
    {
        return VendorPollStatus::NotApplicable;
    }
    // Dongle interface 4 shares usage 0xFF0A:0x0001; only interface 3 is used by Cooler Master.
    let iface = info.interface_number();
    if iface >= 0 && iface != 3 {
        return VendorPollStatus::NotApplicable;
    }

    let out_len = inspect_device_reports(dev)
        .map(|d| d.max_output_bytes())
        .filter(|&n| n >= 32)
        .unwrap_or(64)
        + 1;
    let Some((model_byte, reading)) = crate::write_and_read_matching(
        dev,
        &[0x00, 0x46, 0x81, 0x00],
        out_len,
        150,
        8,
        parse_cooler_master_status,
    ) else {
        return VendorPollStatus::Sleeping("Cooler Master mouse sleeping or no reply".into());
    };

    match reading {
        BrandMouseReading::Online {
            percent: Some(pct),
            charging,
            voltage_mv,
        } => {
            let connection = if COOLER_MASTER_CABLE_PIDS.contains(&pid) {
                ConnectionKind::WiredUsb
            } else {
                ConnectionKind::UsbDongle
            };
            let raw_name = cooler_master_model_name(pid, model_byte)
                .map(str::to_string)
                .or_else(|| crate::clean_product_name(info))
                .or_else(|| Some("Cooler Master Wireless Mouse".into()));
            let serial = crate::device_serial_or_vid_pid(info);
            VendorPollStatus::Matched(vec![build_mouse_device(
                format!("coolermaster:{pid:04x}:{serial}"),
                raw_name,
                connection,
                Some(pct),
                charging,
                voltage_mv,
                "hid-coolermaster",
                now,
            )])
        }
        _ => VendorPollStatus::Sleeping("Cooler Master mouse reported unknown level".into()),
    }
}

// ============================================================================
// 6. BenQ ZOWIE EC-CW (0x04A5)
// ============================================================================

pub fn is_zowie_cw_collection(usage_page: u16, desc: &ReportDescriptorInfo) -> bool {
    let page_ok = usage_page >= 0xFF00
        || usage_page == 0x00FF
        || (cfg!(target_os = "linux") && usage_page == 0);
    page_ok && desc.max_output_bytes() == 64 && desc.max_input_bytes() >= 4
}

pub fn parse_zowie_cw_reply(buf: &[u8]) -> Option<BrandMouseReading> {
    let d = strip_optional_id0(buf, 64);
    if d.len() < 4 || d[3] != 0xEC {
        return None;
    }
    let mv = u16::from_le_bytes([d[0], d[1]]);
    if mv != 0 && !(3000..=4500).contains(&mv) {
        return None;
    }
    if mv == 0 {
        return Some(BrandMouseReading::Sleeping);
    }
    let percent = (1..=100).contains(&d[2]).then_some(d[2]);
    Some(BrandMouseReading::Online {
        percent,
        charging: ChargingState::Discharging,
        voltage_mv: Some(mv),
    })
}

fn poll_zowie_ec_cw(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let pid = info.product_id();
    if !ZOWIE_CW_PIDS.contains(&pid) {
        return VendorPollStatus::NotApplicable;
    }
    let Some(desc) = inspect_device_reports(dev) else {
        return VendorPollStatus::NotApplicable;
    };
    if !is_zowie_cw_collection(info.usage_page(), &desc) {
        return VendorPollStatus::NotApplicable;
    }

    // ONLY send `A5 03`: other `A5` commands can restart/unpair the ZOWIE receiver.
    let Some(reading) =
        crate::write_and_read_matching(dev, &[0x00, 0xA5, 0x03], 65, 250, 4, parse_zowie_cw_reply)
    else {
        return VendorPollStatus::Sleeping("ZOWIE EC-CW no reply".into());
    };

    match reading {
        BrandMouseReading::Online {
            percent: Some(pct),
            charging,
            voltage_mv,
        } => {
            let connection = if ZOWIE_CW_CABLE_PIDS.contains(&pid) {
                ConnectionKind::WiredUsb
            } else {
                ConnectionKind::UsbDongle
            };
            let raw_name =
                Some(crate::clean_product_name(info).unwrap_or_else(|| "ZOWIE EC-CW".into()));
            let serial = crate::device_serial_or_vid_pid(info);
            VendorPollStatus::Matched(vec![build_mouse_device(
                format!("zowie:{pid:04x}:{serial}"),
                raw_name,
                connection,
                Some(pct),
                charging,
                voltage_mv,
                "hid-zowie",
                now,
            )])
        }
        _ => VendorPollStatus::Sleeping("ZOWIE EC-CW mouse asleep or away".into()),
    }
}

// ============================================================================
// 7. ROCCAT Kone Pro Air (0x1E7D:0x2C8E)
// ============================================================================

pub fn parse_kone_pro_air_status(buf: &[u8]) -> Option<BrandMouseReading> {
    let d = strip_optional_id0(buf, 11);
    if d.len() < 11 || d[0] != 0x90 || d[1] != 0x0A {
        return None;
    }
    if d[2] != 0x04 {
        return Some(BrandMouseReading::Sleeping);
    }
    // Only trust percentage when both reported level positions ([5] and [10]) agree.
    let percent = (d[5] == d[10] && (1..=100).contains(&d[5])).then_some(d[5]);
    Some(BrandMouseReading::Online {
        percent,
        charging: ChargingState::Discharging,
        voltage_mv: None,
    })
}

fn poll_roccat_kone_pro_air(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    if info.product_id() != ROCCAT_KONE_PRO_AIR_PID
        || !usage_matches(info.usage_page(), info.usage(), 0xFF00, 0x0001)
    {
        return VendorPollStatus::NotApplicable;
    }
    let iface = info.interface_number();
    if iface >= 0 && iface != 2 {
        return VendorPollStatus::NotApplicable;
    }

    let out_len = inspect_device_reports(dev)
        .map(|d| d.max_output_bytes())
        .filter(|&n| n >= 16)
        .unwrap_or(64)
        + 1;
    let Some(reading) = crate::write_and_read_matching(
        dev,
        &[0x00, 0x90, 0x0A],
        out_len,
        150,
        8,
        parse_kone_pro_air_status,
    ) else {
        return VendorPollStatus::Sleeping("ROCCAT Kone Pro Air no reply".into());
    };

    match reading {
        BrandMouseReading::Online {
            percent: Some(pct),
            charging,
            voltage_mv,
        } => {
            let raw_name = Some(
                crate::clean_product_name(info).unwrap_or_else(|| "ROCCAT Kone Pro Air".into()),
            );
            let serial = crate::device_serial_or_vid_pid(info);
            VendorPollStatus::Matched(vec![build_mouse_device(
                format!("roccat:2c8e:{serial}"),
                raw_name,
                ConnectionKind::UsbDongle,
                Some(pct),
                charging,
                voltage_mv,
                "hid-roccat",
                now,
            )])
        }
        _ => VendorPollStatus::Sleeping("ROCCAT Kone Pro Air asleep or level unavailable".into()),
    }
}

// ============================================================================
// 8. Finalmouse UltralightX (0x361D:0x0100)
// ============================================================================

const FINALMOUSE_OUT_ID: u8 = 0x04;
const FINALMOUSE_IN_ID: u8 = 0x05;
const FINALMOUSE_CMD_VOLTAGE: u8 = 5;
const FINALMOUSE_CMD_LINK: u8 = 36;
const FINALMOUSE_CMD_CHARGING: u8 = 37;
const FINALMOUSE_CMD_CHARGE: u8 = 38;

pub fn build_finalmouse_request(command: u8) -> [u8; 64] {
    let mut pkt = [0u8; 64];
    pkt[0] = FINALMOUSE_OUT_ID;
    pkt[1] = 0x02;
    pkt[2] = 0x80 | command; // high bit = read
    pkt[3] = 0x00;
    pkt
}

pub fn parse_finalmouse_data(buf: &[u8], command: u8) -> Option<&[u8]> {
    if buf.len() < 4 || buf[0] != FINALMOUSE_IN_ID || (buf[2] & 0x7F) != command {
        return None;
    }
    let data_len = buf[3] as usize;
    buf.get(4..4 + data_len)
}

/// Converts Finalmouse UltralightX battery millivolts to percentage via the 7-point XPanel curve.
pub fn finalmouse_voltage_to_percent(millivolts: u16) -> Option<u8> {
    const CURVE: [(f64, f64); 7] = [
        (3000.0, 0.2),
        (3620.0, 5.0),
        (3660.0, 10.0),
        (3740.0, 25.0),
        (3880.0, 50.0),
        (4170.0, 75.0),
        (4380.0, 100.0),
    ];
    if millivolts == 0 || millivolts >= 5000 {
        return None;
    }
    let mv = f64::from(millivolts);
    if mv < CURVE[0].0 {
        return Some(0);
    }
    for pair in CURVE.windows(2) {
        let ((low, from), (high, to)) = (pair[0], pair[1]);
        if mv <= high {
            let pct = (from + (to - from) * (mv - low) / (high - low) + 0.5).floor();
            return Some(pct.clamp(0.0, 100.0) as u8);
        }
    }
    Some(100)
}

pub fn resolve_finalmouse_reading(
    percent: Option<u8>,
    charging: bool,
    millivolts: Option<u16>,
) -> BrandMouseReading {
    if let Some(pct) = percent.filter(|&p| p <= 100) {
        return BrandMouseReading::Online {
            percent: Some(pct),
            charging: if charging {
                ChargingState::Charging
            } else {
                ChargingState::Discharging
            },
            voltage_mv: millivolts.filter(|&mv| (2500..5000).contains(&mv)),
        };
    }
    if charging {
        return BrandMouseReading::Online {
            percent: None,
            charging: ChargingState::Charging,
            voltage_mv: None,
        };
    }
    match millivolts.and_then(finalmouse_voltage_to_percent) {
        Some(pct) => BrandMouseReading::Online {
            percent: Some(pct),
            charging: ChargingState::Discharging,
            voltage_mv: millivolts,
        },
        None => BrandMouseReading::Online {
            percent: None,
            charging: ChargingState::Discharging,
            voltage_mv: None,
        },
    }
}

fn finalmouse_get(dev: &HidDevice, command: u8, min_len: usize) -> Option<Vec<u8>> {
    let req = build_finalmouse_request(command);
    if dev.write(&req).is_err() {
        return None;
    }
    let deadline = Instant::now() + Duration::from_millis(350);
    let mut buf = [0u8; 65];
    for _ in 0..16 {
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            break;
        }
        let Ok(n) = dev.read_timeout(&mut buf, rem.as_millis().min(100) as i32) else {
            break;
        };
        if n == 0 {
            break;
        }
        if let Some(payload) =
            parse_finalmouse_data(&buf[..n], command).filter(|p| p.len() >= min_len)
        {
            return Some(payload.to_vec());
        }
    }
    None
}

fn poll_finalmouse_ulx(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    if info.product_id() != FINALMOUSE_ULX_PID
        || !usage_matches(info.usage_page(), info.usage(), 0xFF00, 0x0001)
    {
        return VendorPollStatus::NotApplicable;
    }
    if cfg!(target_os = "linux")
        && info.usage_page() == 0
        && !inspect_device_reports(dev)
            .is_some_and(|d| d.has_output_id(FINALMOUSE_OUT_ID) && d.has_input_id(FINALMOUSE_IN_ID))
    {
        return VendorPollStatus::NotApplicable;
    }

    match finalmouse_get(dev, FINALMOUSE_CMD_LINK, 1) {
        Some(link) if link[0] != 0 => {}
        _ => {
            return VendorPollStatus::Sleeping("Finalmouse UltralightX sleeping or unlinked".into())
        }
    }

    let charging = finalmouse_get(dev, FINALMOUSE_CMD_CHARGING, 1).is_some_and(|c| c[0] == 1);
    let percent = finalmouse_get(dev, FINALMOUSE_CMD_CHARGE, 3)
        .map(|c| c[0])
        .filter(|&p| p <= 100);
    let millivolts = if percent.is_none() && !charging {
        finalmouse_get(dev, FINALMOUSE_CMD_VOLTAGE, 2).map(|v| u16::from_le_bytes([v[0], v[1]]))
    } else {
        None
    };

    let reading = resolve_finalmouse_reading(percent, charging, millivolts);
    match reading {
        BrandMouseReading::Online {
            percent: pct,
            charging: chg,
            voltage_mv,
        } if pct.is_some() || chg == ChargingState::Charging => {
            let raw_name = Some(
                crate::clean_product_name(info).unwrap_or_else(|| "Finalmouse UltralightX".into()),
            );
            let serial = crate::device_serial_or_vid_pid(info);
            VendorPollStatus::Matched(vec![build_mouse_device(
                format!("finalmouse:0100:{serial}"),
                raw_name,
                ConnectionKind::UsbDongle,
                pct,
                chg,
                voltage_mv,
                "hid-finalmouse",
                now,
            )])
        }
        _ => VendorPollStatus::Sleeping("Finalmouse UltralightX level unavailable".into()),
    }
}

// ============================================================================
// Public unified poller
// ============================================================================

/// Polls an enthusiast brand wireless mouse HID interface using read-only vendor commands.
pub fn poll_brand_mouse_with_status(
    dev: &HidDevice,
    info: &DeviceInfo,
    now: u64,
) -> VendorPollStatus {
    match info.vendor_id() {
        VID_VAXEE => poll_vaxee(dev, info, now),
        VID_NORDIC => poll_status_15(dev, info, now),
        VID_PIXART => poll_ninjutso_ten(dev, info, now),
        VID_ENDGAME_GEAR => poll_endgame_gear(dev, info, now),
        VID_COOLER_MASTER => poll_cooler_master(dev, info, now),
        VID_BENQ_ZOWIE => poll_zowie_ec_cw(dev, info, now),
        VID_ROCCAT => poll_roccat_kone_pro_air(dev, info, now),
        VID_FINALMOUSE => poll_finalmouse_ulx(dev, info, now),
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

    fn pad_packet(len: usize, prefix: &[u8]) -> Vec<u8> {
        let mut pkt = vec![0u8; len];
        let n = prefix.len().min(len);
        pkt[..n].copy_from_slice(&prefix[..n]);
        pkt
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

    // ---- 1. VAXEE / ZYGEN ----

    #[test]
    fn vaxee_request_and_response_parsing() {
        let req_lvl = build_vaxee_request(VAXEE_CMD_LEVEL);
        assert_eq!(req_lvl.len(), 64);
        assert_eq!(&req_lvl[..5], &[0x0E, 0xA5, 0x0B, 0x01, 0x01]);
        assert!(req_lvl[5..].iter().all(|&b| b == 0));

        let level_reply = pad_packet(64, &hex("0E A5 0B 01 01 0E"));
        let chg_reply = pad_packet(64, &hex("0E A5 10 01 01 01"));
        assert_eq!(parse_vaxee_value(&level_reply, VAXEE_CMD_LEVEL), Some(14));
        assert_eq!(parse_vaxee_value(&chg_reply, VAXEE_CMD_CHARGING), Some(1));
        assert_eq!(parse_vaxee_value(&chg_reply, VAXEE_CMD_LEVEL), None);
        assert_eq!(
            parse_vaxee_reading(Some(14), Some(1)),
            Some(BrandMouseReading::Online {
                percent: Some(70),
                charging: ChargingState::Charging,
                voltage_mv: None,
            })
        );
        assert_eq!(parse_vaxee_reading(Some(21), Some(0)), None);
        assert_eq!(parse_vaxee_reading(Some(10), None), None);
        assert_eq!(vaxee_model_name(0x1011), Some("ZYGEN NP-01S V2 Wireless"));
        assert_eq!(vaxee_model_name(0x1001), None);
    }

    // ---- 2. Ninjutso Sora V2 & Sprime PM1 ----

    #[test]
    fn sora_v2_and_pm1_collection_and_parsing() {
        assert!(is_status_15_collection(
            0xFFA0,
            0x0001,
            &desc_with(0, 0, 703)
        ));
        assert!(is_status_15_collection(
            0xFFA0,
            0x0001,
            &desc_with(0, 0, 31)
        ));
        assert!(!is_status_15_collection(
            0xFFA0,
            0x0001,
            &desc_with(0, 0, 15)
        ));
        assert!(!is_status_15_collection(
            0xFF00,
            0x0001,
            &desc_with(64, 64, 64)
        ));

        let req = build_status_15_request();
        assert_eq!(&req[..5], &[0x05, 0x15, 0x00, 0x00, 0x01]);

        let make_reply = |lvl: u8, chg: u8, full: u8, linked: u8| {
            let mut r = pad_packet(32, &[0x05, 0x15]);
            r[9] = lvl;
            r[10] = chg;
            r[11] = full;
            r[12] = linked;
            r
        };

        assert_eq!(
            parse_status_15_reply(&make_reply(82, 0, 0, 1), false, false),
            Some(BrandMouseReading::Online {
                percent: Some(82),
                charging: ChargingState::Discharging,
                voltage_mv: None,
            })
        );
        assert_eq!(
            parse_status_15_reply(&make_reply(82, 0, 0, 0), false, false),
            Some(BrandMouseReading::Sleeping)
        );
        // On cable, linked == 0 is ignored
        assert_eq!(
            parse_status_15_reply(&make_reply(64, 1, 0, 0), true, false),
            Some(BrandMouseReading::Online {
                percent: Some(64),
                charging: ChargingState::Charging,
                voltage_mv: None,
            })
        );
        // PM1 full flag
        assert_eq!(
            parse_status_15_reply(&make_reply(98, 1, 1, 0), true, true),
            Some(BrandMouseReading::Online {
                percent: Some(100),
                charging: ChargingState::Full,
                voltage_mv: None,
            })
        );
        // Level > 100 or wrong report rejected
        assert_eq!(
            parse_status_15_reply(&make_reply(101, 0, 0, 1), false, false),
            None
        );
        assert_eq!(
            parse_status_15_reply(&pad_packet(32, &[0x04, 0x15]), false, false),
            None
        );
    }

    // ---- 3. Ninjutso Ten / Ten Air ----

    #[test]
    fn ninjutso_ten_collection_request_and_parsing() {
        assert!(is_ten_collection(0xFF01, 0x0001, &desc_with(0, 0, 15)));
        assert!(is_ten_collection(0xFF01, 0x0001, &desc_with(0, 0, 16)));
        assert!(!is_ten_collection(0xFF01, 0x0001, &desc_with(0, 0, 63)));
        assert!(!is_ten_collection(0xFF01, 0x0002, &desc_with(0, 0, 15)));

        assert_eq!(
            build_ten_request(TEN_CMD_LEVEL),
            hex("06 12 00 00 01 00 00 00 00 00 00 00 00 00 00 00").as_slice()
        );
        assert_eq!(
            parse_ten_value(
                &hex("06 13 00 00 00 00 01 00 01 00 00 00 00 00 00 00"),
                TEN_CMD_LINKED
            ),
            Some(1)
        );
        assert_eq!(
            parse_ten_value(
                &hex("06 12 00 00 00 00 01 00 5D 00 00 00 00 00 00 00"),
                TEN_CMD_LEVEL
            ),
            Some(93)
        );
        assert_eq!(
            parse_ten_value(
                &hex("06 12 00 00 00 00 01 00 5D 00 00 00 00 00 00 00"),
                TEN_CMD_CHARGING
            ),
            None
        );
        assert_eq!(
            parse_ten_reading(93, 0),
            BrandMouseReading::Online {
                percent: Some(93),
                charging: ChargingState::Discharging,
                voltage_mv: None,
            }
        );
        assert_eq!(
            parse_ten_reading(0, 1),
            BrandMouseReading::Online {
                percent: None,
                charging: ChargingState::Charging,
                voltage_mv: None,
            }
        );
    }

    // ---- 4. Endgame Gear ----

    #[test]
    fn endgame_gear_mouse_info_and_battery_parsing() {
        let make_reply = |status: u8, data: &[u8]| {
            let mut r = pad_packet(64, &[0xA1, status]);
            r[16..16 + data.len()].copy_from_slice(data);
            r
        };

        let info_v2 = make_reply(0x01, &hex("67 33 84 19 83 19 01 07"));
        assert_eq!(parse_endgame_mouse_pid(&info_v2), Some(0x1984));
        assert_eq!(endgame_model_name(0x1984), Some("Endgame Gear OP1w 4k v2"));
        // Mouse-info payload still sitting in buffer has 0x67 = 103 > 100 at [16], rejected as level
        assert_eq!(parse_endgame_level(&info_v2), None);

        let bat_reply = make_reply(0x01, &hex("41 B4 0F"));
        assert_eq!(parse_endgame_level(&bat_reply), Some(65));
        assert_eq!(parse_endgame_mouse_pid(&bat_reply), None);

        // Busy / sleeping statuses rejected
        assert_eq!(
            parse_endgame_mouse_pid(&make_reply(0x11, &hex("67 33 84 19"))),
            None
        );
        assert_eq!(
            parse_endgame_level(&make_reply(0x08, &hex("41 B4 0F"))),
            None
        );

        // Cable semantics
        assert_eq!(
            parse_endgame_reading(Some(55), true),
            BrandMouseReading::Online {
                percent: None,
                charging: ChargingState::Charging,
                voltage_mv: None,
            }
        );
        assert_eq!(
            parse_endgame_reading(Some(100), true),
            BrandMouseReading::Online {
                percent: Some(100),
                charging: ChargingState::Full,
                voltage_mv: None,
            }
        );
        assert_eq!(
            parse_endgame_reading(None, false),
            BrandMouseReading::Sleeping
        );
    }

    // ---- 5. Cooler Master MM712 / MM731 ----

    #[test]
    fn cooler_master_mm712_and_mm731_parsing() {
        let mm712 = pad_packet(32, &hex("47 81 50 03 00 00 F2 9B 1E 00 19 00 01 00 02 FF"));
        assert!(is_cooler_master_status(&mm712));
        assert_eq!(
            parse_cooler_master_status(&mm712),
            Some((
                0x50,
                BrandMouseReading::Online {
                    percent: Some(25),
                    charging: ChargingState::Discharging,
                    voltage_mv: None,
                }
            ))
        );
        assert_eq!(
            cooler_master_model_name(0x01B7, 0x50),
            Some("Cooler Master MM712")
        );

        let mm731 = pad_packet(32, &hex("47 81 70 02 00 00 0F 98 1E 00 27 01 01 00 02 FF"));
        assert_eq!(
            parse_cooler_master_status(&mm731),
            Some((
                0x70,
                BrandMouseReading::Online {
                    percent: Some(39),
                    charging: ChargingState::Charging,
                    voltage_mv: None,
                }
            ))
        );
        assert_eq!(
            cooler_master_model_name(0x01B7, 0x70),
            Some("Cooler Master MM731")
        );

        assert_eq!(
            parse_cooler_master_status(&pad_packet(32, &hex("45 81 02 01"))),
            None
        );
    }

    // ---- 6. ZOWIE EC-CW ----

    #[test]
    fn zowie_ec_cw_collection_and_parsing() {
        assert!(is_zowie_cw_collection(0xFF00, &desc_with(64, 64, 0)));
        assert!(is_zowie_cw_collection(0x00FF, &desc_with(64, 64, 0)));
        assert!(!is_zowie_cw_collection(0x0001, &desc_with(8, 0, 0)));
        assert!(!is_zowie_cw_collection(0xFF03, &desc_with(0, 15, 0)));

        let awake = pad_packet(64, &hex("D0 0F 55 EC"));
        assert_eq!(
            parse_zowie_cw_reply(&awake),
            Some(BrandMouseReading::Online {
                percent: Some(85),
                charging: ChargingState::Discharging,
                voltage_mv: Some(4048),
            })
        );

        let asleep = pad_packet(64, &hex("00 00 00 EC"));
        assert_eq!(
            parse_zowie_cw_reply(&asleep),
            Some(BrandMouseReading::Sleeping)
        );

        assert_eq!(
            parse_zowie_cw_reply(&pad_packet(64, &hex("D0 0F 55 00"))),
            None
        );
        assert_eq!(
            parse_zowie_cw_reply(&pad_packet(64, &hex("A5 03 00 EC"))),
            None
        );
    }

    // ---- 7. ROCCAT Kone Pro Air ----

    #[test]
    fn roccat_kone_pro_air_parsing() {
        let awake = pad_packet(64, &hex("90 0A 04 00 00 1E 00 00 A0 0A 1E"));
        assert_eq!(
            parse_kone_pro_air_status(&awake),
            Some(BrandMouseReading::Online {
                percent: Some(30),
                charging: ChargingState::Discharging,
                voltage_mv: None,
            })
        );

        // Disagreement between byte [5] and [10] -> unknown level
        let disagree = pad_packet(64, &hex("90 0A 04 00 00 14 01 00 44 0B 1C"));
        assert_eq!(
            parse_kone_pro_air_status(&disagree),
            Some(BrandMouseReading::Online {
                percent: None,
                charging: ChargingState::Discharging,
                voltage_mv: None,
            })
        );

        let asleep = pad_packet(64, &hex("90 0A 03 00 EC FA 0D 00"));
        assert_eq!(
            parse_kone_pro_air_status(&asleep),
            Some(BrandMouseReading::Sleeping)
        );
        assert_eq!(
            parse_kone_pro_air_status(&pad_packet(64, &hex("10 50 03 00"))),
            None
        );
    }

    // ---- 8. Finalmouse UltralightX ----

    #[test]
    fn finalmouse_ulx_packets_and_seven_point_curve() {
        assert_eq!(
            &build_finalmouse_request(36)[..4],
            &[0x04, 0x02, 0xA4, 0x00]
        );
        assert_eq!(&build_finalmouse_request(5)[..4], &[0x04, 0x02, 0x85, 0x00]);
        assert_eq!(
            &build_finalmouse_request(38)[..4],
            &[0x04, 0x02, 0xA6, 0x00]
        );

        let voltage_pkt = pad_packet(64, &hex("05 04 05 02 B9 0F"));
        assert_eq!(
            parse_finalmouse_data(&voltage_pkt, FINALMOUSE_CMD_VOLTAGE),
            Some(&[0xB9, 0x0F][..])
        );
        assert_eq!(
            parse_finalmouse_data(&voltage_pkt, FINALMOUSE_CMD_LINK),
            None
        );
        assert_eq!(
            parse_finalmouse_data(&pad_packet(64, &hex("05 03 A4 01 01")), FINALMOUSE_CMD_LINK),
            Some(&[0x01][..])
        );

        // 7-point XPanel curve verification
        assert_eq!(finalmouse_voltage_to_percent(3000), Some(0));
        assert_eq!(finalmouse_voltage_to_percent(2900), Some(0));
        assert_eq!(finalmouse_voltage_to_percent(3620), Some(5));
        assert_eq!(finalmouse_voltage_to_percent(3660), Some(10));
        assert_eq!(finalmouse_voltage_to_percent(3740), Some(25));
        assert_eq!(finalmouse_voltage_to_percent(3880), Some(50));
        assert_eq!(finalmouse_voltage_to_percent(4025), Some(63));
        assert_eq!(finalmouse_voltage_to_percent(4170), Some(75));
        assert_eq!(finalmouse_voltage_to_percent(4380), Some(100));
        assert_eq!(finalmouse_voltage_to_percent(4450), Some(100));
        assert_eq!(finalmouse_voltage_to_percent(0), None);
        assert_eq!(finalmouse_voltage_to_percent(5000), None);

        // Resolution priority: direct percent > charging without level > voltage curve
        assert_eq!(
            resolve_finalmouse_reading(Some(81), false, Some(3880)),
            BrandMouseReading::Online {
                percent: Some(81),
                charging: ChargingState::Discharging,
                voltage_mv: Some(3880),
            }
        );
        assert_eq!(
            resolve_finalmouse_reading(None, true, Some(4300)),
            BrandMouseReading::Online {
                percent: None,
                charging: ChargingState::Charging,
                voltage_mv: None,
            }
        );
        assert_eq!(
            resolve_finalmouse_reading(None, false, Some(3880)),
            BrandMouseReading::Online {
                percent: Some(50),
                charging: ChargingState::Discharging,
                voltage_mv: Some(3880),
            }
        );
    }
}
