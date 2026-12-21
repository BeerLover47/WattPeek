//! Read-only HID battery protocols for wireless game controllers.
//!
//! Supported controllers (strictly read-only or passive listening — zero mode-switch packets):
//! - **Nintendo Switch Pro Controller & Joy-Con L/R** (`0x057E`: `0x2009`, `0x2006`, `0x2007`):
//!   strictly passive read-only (up to 3 reads × 40ms, zero writes).
//! - **8BitDo Ultimate 2 Wireless** (`0x2DC8`: `0x310B`, `0x6013`): read-only `81 04 20` link
//!   + `81 04 21` battery + `81 04 00` info fallback.
//! - **Flydigi Vader 5 Pro / Apex 5 / Apex 6** (`0x37D7`: `0x2401`, `0x2501`, `0x2502`):
//!   read-only `5A A5 01 02 00` info query on `UP 0xFFA0` (never `0xFFEE`).
//! - **GameSir Nova 2 / Nova 2 Lite & Super Nova / Tarantula Pro** (`0x3537`: `0x1098`,
//!   `0x100F`, `0x103E`): read-only battery queries.
//! - **BEITONG KP40D** (`0x20BC:0x515C`, `UP 0x00FF:0x0003`, iface 1): read-only `02 15`.
//! - **NVIDIA SHIELD Controller 2017** (`0x0955:0x7214`, USB-only): read-only `04 07 00` + `04 3A 00`.
//! - **Valve Steam Controller** (2015 `0x28DE:0x1142` & 2026 `0x28DE:0x1304`/`0x1305`):
//!   strictly passive read-only listening bounded to 80ms total (zero writes).

use crate::hid_report_battery::{inspect_device_reports, ReportDescriptorInfo};
use crate::VendorPollStatus;
use battmon_core::{ChargingState, ConnectionKind, DeviceBattery, DeviceCategory};
use hidapi::{DeviceInfo, HidDevice};
use std::time::{Duration, Instant};

// ---- Vendor IDs ----

pub const VID_NINTENDO: u16 = 0x057E;
pub const VID_8BITDO: u16 = 0x2DC8;
pub const VID_FLYDIGI: u16 = 0x37D7;
pub const VID_GAMESIR: u16 = 0x3537;
pub const VID_BEITONG: u16 = 0x20BC;
pub const VID_NVIDIA: u16 = 0x0955;
pub const VID_VALVE: u16 = 0x28DE;

/// Parsed battery outcome for a game controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControllerReading {
    Online {
        percent: Option<u8>,
        charging: ChargingState,
        voltage_mv: Option<u16>,
    },
    Sleeping,
}

// ---- Shared helpers ----

fn strip_optional_id0(buf: &[u8], expected_payload_len: usize) -> &[u8] {
    if buf.len() > expected_payload_len && buf[0] == 0x00 {
        &buf[1..]
    } else {
        buf
    }
}

fn usage_matches(usage_page: u16, usage: u16, expected_page: u16, expected_usage: u16) -> bool {
    if usage_page == expected_page && (expected_usage == 0 || usage == expected_usage || usage == 0)
    {
        return true;
    }
    cfg!(target_os = "linux") && usage_page == 0
}

#[allow(clippy::too_many_arguments)]
fn build_gamepad_device(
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
            DeviceCategory::Gamepad,
            connection,
            pct,
            charging,
            voltage_mv,
            source,
            now,
        ),
        None => DeviceBattery {
            id,
            name: DeviceCategory::Gamepad.label_ru().into(),
            raw_name,
            category: DeviceCategory::Gamepad,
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

/// Writes `prefix` padded to `pkt_len` and reads within a strict wall-clock deadline (`budget_ms`)
/// so noisy gamepad state streams never stall the poll loop.
fn write_and_read_bounded<T>(
    dev: &HidDevice,
    prefix: &[u8],
    pkt_len: usize,
    budget_ms: u64,
    max_reads: usize,
    parser: impl Fn(&[u8]) -> Option<T>,
) -> Option<T> {
    let mut pkt = vec![0u8; pkt_len];
    let n = prefix.len().min(pkt_len);
    pkt[..n].copy_from_slice(&prefix[..n]);
    if dev.write(&pkt).is_err() {
        return None;
    }

    let deadline = Instant::now() + Duration::from_millis(budget_ms);
    let mut buf = [0u8; 128];
    for _ in 0..max_reads {
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            break;
        }
        let Ok(read_n) = dev.read_timeout(&mut buf, rem.as_millis().min(100) as i32) else {
            break;
        };
        if read_n == 0 {
            break;
        }
        if let Some(parsed) = parser(&buf[..read_n]) {
            return Some(parsed);
        }
    }
    None
}

// ============================================================================
// 1. Nintendo Switch Pro Controller & Joy-Con L/R (0x057E, passive read-only)
// ============================================================================

pub fn nintendo_model_name(pid: u16) -> Option<&'static str> {
    match pid {
        0x2006 => Some("Joy-Con (L)"),
        0x2007 => Some("Joy-Con (R)"),
        0x2009 => Some("Nintendo Switch Pro Controller"),
        _ => None,
    }
}

/// Parses Nintendo Switch full input report (`0x30`, `0x31`) or subcommand reply (`0x21`).
/// Byte 2 upper nibble: bits 7..5 = 5-step level (`0..=4` -> `0/25/50/75/100%`), bit 4 = charging.
pub fn parse_nintendo_input(buf: &[u8]) -> Option<(u8, ChargingState)> {
    if buf.len() < 3 || !matches!(buf[0], 0x21 | 0x30 | 0x31) {
        return None;
    }
    let step = buf[2] >> 5;
    if step > 4 {
        return None;
    }
    let chg_bit = (buf[2] & 0x10) != 0;
    let charging = if chg_bit {
        if step == 4 {
            ChargingState::Full
        } else {
            ChargingState::Charging
        }
    } else {
        ChargingState::Discharging
    };
    Some((step * 25, charging))
}

fn poll_nintendo(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let pid = info.product_id();
    let Some(model_name) = nintendo_model_name(pid) else {
        return VendorPollStatus::NotApplicable;
    };
    let up = info.usage_page();
    let gamepad_collection = (up == 0x0001 && matches!(info.usage(), 0x0004 | 0x0005))
        || (cfg!(target_os = "linux") && up == 0);
    if !gamepad_collection {
        return VendorPollStatus::NotApplicable;
    }

    // Strictly passive read-only: up to 3 reads × 40ms, zero writes.
    let mut buf = [0u8; 64];
    for _ in 0..3 {
        let Ok(n) = dev.read_timeout(&mut buf, 40) else {
            break;
        };
        if n == 0 {
            break;
        }
        if let Some((percent, charging)) = parse_nintendo_input(&buf[..n]) {
            let path_lower = info.path().to_string_lossy().to_ascii_lowercase();
            let connection = if path_lower.contains("{00001124-")
                || path_lower.contains("bth")
                || matches!(pid, 0x2006 | 0x2007)
            {
                ConnectionKind::Bluetooth
            } else {
                ConnectionKind::WiredUsb
            };
            let serial = crate::device_serial_or_vid_pid(info);
            return VendorPollStatus::Matched(vec![build_gamepad_device(
                format!("switch:{pid:04x}:{serial}"),
                Some(model_name.to_string()),
                connection,
                Some(percent),
                charging,
                None,
                "hid-nintendo",
                now,
            )]);
        }
    }

    VendorPollStatus::Sleeping(format!(
        "{model_name} no full input report (idle or simple mode)"
    ))
}

// ============================================================================
// 2. 8BitDo Ultimate 2 Wireless (0x2DC8:0x310B / 0x6013)
// ============================================================================

const U2_CMD_LINK: [u8; 2] = [0x20, 0x01];
const U2_CMD_BATTERY: [u8; 2] = [0x21, 0x01];
const U2_CMD_INFO: [u8; 2] = [0x00, 0x01];
const U2_DATA_OFF: usize = 18;
const U2_CONTROLLER_PID: u16 = 0x6012;

pub fn is_ultimate2_channel(usage_page: u16, usage: u16, desc: &ReportDescriptorInfo) -> bool {
    let page_ok = (matches!(usage_page, 0xFF7A | 0xFFA0) && (usage == 0x0001 || usage == 0))
        || (cfg!(target_os = "linux") && usage_page == 0);
    page_ok && desc.max_input_bytes() >= 63 && desc.max_output_bytes() >= 63
}

pub fn build_u2_request(command: [u8; 2], length: u8) -> [u8; 8] {
    [0x81, 0x04, command[0], command[1], 0x00, 0x00, length, 0x00]
}

pub fn is_u2_reply(d: &[u8], command: [u8; 2]) -> bool {
    d.len() >= U2_DATA_OFF + 6 && d[..4] == [0x02, 0x04, 0x04, 0x00] && d[4..6] == command
}

pub fn parse_u2_battery(d: &[u8]) -> Option<(u8, ChargingState)> {
    if !is_u2_reply(d, U2_CMD_BATTERY) || d[6..8] != [0x06, 0x00] {
        return None;
    }
    let level = d[U2_DATA_OFF] & 0x7F;
    if !(1..=100).contains(&level) {
        return None;
    }
    let chg_bit = (d[U2_DATA_OFF] & 0x80) != 0;
    let charging = if chg_bit {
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

pub fn is_u2_wired_controller_info(d: &[u8]) -> bool {
    is_u2_reply(d, U2_CMD_INFO)
        && u16::from_le_bytes([d[U2_DATA_OFF + 4], d[U2_DATA_OFF + 5]]) == U2_CONTROLLER_PID
}

fn poll_8bitdo_ultimate2(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let pid = info.product_id();
    if !matches!(pid, 0x310B | 0x6013) {
        return VendorPollStatus::NotApplicable;
    }
    let Some(desc) = inspect_device_reports(dev) else {
        return VendorPollStatus::NotApplicable;
    };
    if !is_ultimate2_channel(info.usage_page(), info.usage(), &desc) {
        return VendorPollStatus::NotApplicable;
    }

    let link = write_and_read_bounded(dev, &build_u2_request(U2_CMD_LINK, 0), 64, 250, 8, |b| {
        is_u2_reply(b, U2_CMD_LINK).then(|| b[U2_DATA_OFF])
    });
    if link == Some(0) {
        return VendorPollStatus::Sleeping("8BitDo Ultimate 2 controller docked or off".into());
    }

    let serial = crate::device_serial_or_vid_pid(info);
    let raw_name = Some("8BitDo Ultimate 2 Wireless".to_string());

    if let Some((percent, charging)) = write_and_read_bounded(
        dev,
        &build_u2_request(U2_CMD_BATTERY, 6),
        64,
        250,
        8,
        parse_u2_battery,
    ) {
        return VendorPollStatus::Matched(vec![build_gamepad_device(
            format!("8bitdo:ultimate2:{serial}"),
            raw_name,
            ConnectionKind::UsbDongle,
            Some(percent),
            charging,
            None,
            "hid-8bitdo",
            now,
        )]);
    }

    // Fallback: controller on USB cable answers info with its own PID 0x6012 (charging, no percent).
    let is_wired =
        write_and_read_bounded(dev, &build_u2_request(U2_CMD_INFO, 0), 64, 250, 8, |b| {
            is_u2_reply(b, U2_CMD_INFO).then(|| is_u2_wired_controller_info(b))
        });
    if is_wired == Some(true) {
        return VendorPollStatus::Matched(vec![build_gamepad_device(
            format!("8bitdo:ultimate2:{serial}"),
            raw_name,
            ConnectionKind::WiredUsb,
            None,
            ChargingState::Charging,
            None,
            "hid-8bitdo",
            now,
        )]);
    }

    VendorPollStatus::Sleeping("8BitDo Ultimate 2 asleep or unreachable".into())
}

// ============================================================================
// 3. Flydigi Vader 5 Pro / Apex 5 / Apex 6 (0x37D7, UP 0xFFA0)
// ============================================================================

const FLYDIGI_CMD_INFO: u8 = 0x01;

struct FlydigiSpec {
    pid: u16,
    name: &'static str,
    report_id: u8,
    models: &'static [u8],
    steps: u8,
}

const FLYDIGI_SPECS: &[FlydigiSpec] = &[
    FlydigiSpec {
        pid: 0x2401,
        name: "Flydigi Vader 5 Pro",
        report_id: 0x00,
        models: &[130],
        steps: 5,
    },
    FlydigiSpec {
        pid: 0x2501,
        name: "Flydigi Apex 5",
        report_id: 0x03,
        models: &[128, 129, 133, 134, 135],
        steps: 5,
    },
    FlydigiSpec {
        pid: 0x2502,
        name: "Flydigi Apex 6",
        report_id: 0x00,
        models: &[149, 150, 152],
        steps: 10,
    },
];

pub fn build_flydigi_info_request(report_id: u8) -> [u8; 6] {
    [report_id, 0x5A, 0xA5, FLYDIGI_CMD_INFO, 0x02, 0x00]
}

pub fn slice_flydigi_reply(buf: &[u8], command: u8) -> Option<&[u8]> {
    let body = if buf.first() == Some(&0x04) {
        &buf[1..]
    } else {
        strip_optional_id0(buf, 32)
    };
    (body.len() >= 12 && body[0] == 0x5A && body[1] == 0xA5 && body[2] == command).then_some(body)
}

pub fn parse_flydigi_state(
    body: &[u8],
    models: &[u8],
    steps: u8,
) -> Option<(ControllerReading, ConnectionKind)> {
    if body.len() < 12 {
        return None;
    }
    let state = body[11] >> 4;
    let step = body[11] & 0x0F;
    if !models.contains(&body[5]) || body[6] > 2 || step > steps || steps == 0 {
        return None;
    }
    let connection = if body[6] == 1 {
        ConnectionKind::WiredUsb
    } else {
        ConnectionKind::UsbDongle
    };
    let reading = match state {
        0 => ControllerReading::Online {
            percent: Some(((u16::from(step) * 100) / u16::from(steps)) as u8),
            charging: ChargingState::Discharging,
            voltage_mv: None,
        },
        1 => ControllerReading::Online {
            percent: None,
            charging: ChargingState::Charging,
            voltage_mv: None,
        },
        2 => ControllerReading::Online {
            percent: Some(100),
            charging: ChargingState::Full,
            voltage_mv: None,
        },
        _ => return None,
    };
    Some((reading, connection))
}

fn poll_flydigi(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let pid = info.product_id();
    let Some(spec) = FLYDIGI_SPECS.iter().find(|s| s.pid == pid) else {
        return VendorPollStatus::NotApplicable;
    };
    // Strictly UP 0xFFA0:0x0001 (never write to the 0xFFEE collection).
    if !usage_matches(info.usage_page(), info.usage(), 0xFFA0, 0x0001) {
        return VendorPollStatus::NotApplicable;
    }

    let req = build_flydigi_info_request(spec.report_id);
    let pkt_len = if spec.report_id == 0x00 { 33 } else { 32 };
    let Some((reading, connection)) = write_and_read_bounded(dev, &req, pkt_len, 350, 256, |b| {
        slice_flydigi_reply(b, FLYDIGI_CMD_INFO)
            .and_then(|body| parse_flydigi_state(body, spec.models, spec.steps))
    }) else {
        return VendorPollStatus::Sleeping(format!("{} asleep or no reply", spec.name));
    };

    match reading {
        ControllerReading::Online {
            percent,
            charging,
            voltage_mv,
        } => {
            let serial = crate::device_serial_or_vid_pid(info);
            VendorPollStatus::Matched(vec![build_gamepad_device(
                format!("flydigi:{pid:04x}:{serial}"),
                Some(spec.name.to_string()),
                connection,
                percent,
                charging,
                voltage_mv,
                "hid-flydigi",
                now,
            )])
        }
        ControllerReading::Sleeping => VendorPollStatus::Sleeping(format!("{} asleep", spec.name)),
    }
}

// ============================================================================
// 4. GameSir Nova 2 / Nova 2 Lite & Super Nova / Tarantula Pro (0x3537)
// ============================================================================

fn parse_gamesir_level(level: u8) -> Option<ControllerReading> {
    match level {
        0xFF => Some(ControllerReading::Online {
            percent: None,
            charging: ChargingState::Charging,
            voltage_mv: None,
        }),
        1..=100 => Some(ControllerReading::Online {
            percent: Some(level),
            charging: ChargingState::Discharging,
            voltage_mv: None,
        }),
        _ => None,
    }
}

pub fn parse_gamesir_nova2_reply(buf: &[u8]) -> Option<ControllerReading> {
    let d = strip_optional_id0(buf, 64);
    if d.len() < 19 || d[0] != 0x01 {
        return None;
    }
    parse_gamesir_level(d[18])
}

pub fn is_gamesir_super_nova_reply(d: &[u8]) -> bool {
    d.len() >= 15
        && d[0] == 0x06
        && d[2] == 0x0A
        && d[3] == 0x01
        && d[1] >= 14
        && usize::from(d[1]) < d.len()
}

pub fn parse_gamesir_super_nova_reply(d: &[u8]) -> Option<ControllerReading> {
    if !is_gamesir_super_nova_reply(d) {
        return None;
    }
    parse_gamesir_level(d[13])
}

pub fn gamesir_super_nova_name(product: Option<&str>) -> String {
    if let Some(p) = product.map(str::trim).filter(|s| !s.is_empty()) {
        let lower = p.to_ascii_lowercase();
        if lower.contains("nova") || lower.contains("tarantula") {
            return if lower.contains("gamesir") {
                p.to_string()
            } else {
                format!("GameSir {p}")
            };
        }
    }
    "GameSir Super Nova".to_string()
}

fn poll_gamesir(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let pid = info.product_id();
    let up = info.usage_page();
    let serial = crate::device_serial_or_vid_pid(info);

    // Nova 2 / Nova 2 Lite (0x1098 receiver, 0x100F cable, UP 0xFF7A)
    if matches!(pid, 0x1098 | 0x100F) {
        let Some(desc) = inspect_device_reports(dev) else {
            return VendorPollStatus::NotApplicable;
        };
        let page_ok = up == 0xFF7A || (cfg!(target_os = "linux") && up == 0);
        if !page_ok || desc.max_output_bytes() < 2 || desc.max_input_bytes() < 19 {
            return VendorPollStatus::NotApplicable;
        }
        let Some(reading) = write_and_read_bounded(
            dev,
            &[0x00, 0x01, 0x01],
            65,
            400,
            256,
            parse_gamesir_nova2_reply,
        ) else {
            return VendorPollStatus::Sleeping("GameSir Nova 2 asleep or no reply".into());
        };
        if let ControllerReading::Online {
            percent,
            charging,
            voltage_mv,
        } = reading
        {
            let conn = if pid == 0x100F {
                ConnectionKind::WiredUsb
            } else {
                ConnectionKind::UsbDongle
            };
            let name =
                crate::clean_product_name(info).unwrap_or_else(|| "GameSir Nova 2".to_string());
            return VendorPollStatus::Matched(vec![build_gamepad_device(
                format!("gamesir:nova2:{serial}"),
                Some(name),
                conn,
                percent,
                charging,
                voltage_mv,
                "hid-gamesir",
                now,
            )]);
        }
        return VendorPollStatus::Sleeping("GameSir Nova 2 asleep".into());
    }

    // Super Nova / Tarantula Pro (0x103E, UP 0xFFA0)
    if pid == 0x103E {
        let Some(desc) = inspect_device_reports(dev) else {
            return VendorPollStatus::NotApplicable;
        };
        let page_ok = up == 0xFFA0 || (cfg!(target_os = "linux") && up == 0);
        if !page_ok
            || !(31..=32).contains(&desc.max_output_bytes())
            || !(63..=64).contains(&desc.max_input_bytes())
            || desc.max_feature_bytes() != 0
        {
            return VendorPollStatus::NotApplicable;
        }
        let Some(reading) = write_and_read_bounded(
            dev,
            &[0x07, 0x03, 0x0A, 0x01],
            32,
            400,
            256,
            parse_gamesir_super_nova_reply,
        ) else {
            return VendorPollStatus::Sleeping("GameSir Super Nova asleep or no reply".into());
        };
        if let ControllerReading::Online {
            percent,
            charging,
            voltage_mv,
        } = reading
        {
            let name = gamesir_super_nova_name(info.product_string());
            return VendorPollStatus::Matched(vec![build_gamepad_device(
                format!("gamesir:103e:{serial}"),
                Some(name),
                ConnectionKind::UsbDongle,
                percent,
                charging,
                voltage_mv,
                "hid-gamesir",
                now,
            )]);
        }
        return VendorPollStatus::Sleeping("GameSir Super Nova asleep".into());
    }

    VendorPollStatus::NotApplicable
}

// ============================================================================
// 5. BEITONG KP40D (0x20BC:0x515C)
// ============================================================================

pub fn parse_beitong_kp40d(d: &[u8]) -> Option<(u8, ChargingState)> {
    if d.len() < 5 || d[0] != 0x02 || d[1] != 0x15 || !matches!(d[4], 0x50 | 0x51) {
        return None;
    }
    if !(1..=100).contains(&d[2]) {
        return None;
    }
    let charging = if d[4] == 0x51 {
        ChargingState::Charging
    } else {
        ChargingState::Discharging
    };
    Some((d[2], charging))
}

fn poll_beitong(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    if info.product_id() != 0x515C
        || !usage_matches(info.usage_page(), info.usage(), 0x00FF, 0x0003)
    {
        return VendorPollStatus::NotApplicable;
    }
    let iface = info.interface_number();
    if iface >= 0 && iface != 1 {
        return VendorPollStatus::NotApplicable;
    }

    let Some((percent, charging)) =
        write_and_read_bounded(dev, &[0x02, 0x15], 64, 350, 20, parse_beitong_kp40d)
    else {
        return VendorPollStatus::Sleeping("BEITONG KP40D asleep or no reply".into());
    };
    let serial = crate::device_serial_or_vid_pid(info);
    VendorPollStatus::Matched(vec![build_gamepad_device(
        format!("beitong:515c:{serial}"),
        Some("BEITONG KP40D".into()),
        ConnectionKind::UsbDongle,
        Some(percent),
        charging,
        None,
        "hid-beitong",
        now,
    )])
}

// ============================================================================
// 6. NVIDIA SHIELD Controller 2017 (0x0955:0x7214, USB-only)
// ============================================================================

const SHIELD_CMD_BATTERY: u8 = 0x07;
const SHIELD_CMD_CHARGER: u8 = 0x3A;

/// Returns true only for USB HID device paths, skipping Bluetooth paths so Windows BT
/// doesn't duplicate the controller.
pub fn is_shield_usb_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    if lower.contains("{00001124-")
        || lower.contains("{00001812-")
        || lower.contains("bth")
        || lower.contains("bluetooth")
    {
        return false;
    }
    if cfg!(target_os = "windows") {
        lower.contains("hid#vid_")
    } else {
        true
    }
}

pub fn is_shield_reply(d: &[u8], command: u8) -> bool {
    d.len() >= 15 && d[0] == 0x03 && d[1] == command && d[2] == 0x00
}

pub fn parse_shield_battery(d: &[u8]) -> Option<(u8, u16)> {
    if !is_shield_reply(d, SHIELD_CMD_BATTERY) {
        return None;
    }
    let voltage_mv = u16::from_le_bytes([d[3], d[4]]);
    (voltage_mv != 0 && d[14] <= 100).then_some((d[14], voltage_mv))
}

pub fn parse_shield_charger(d: &[u8]) -> ChargingState {
    if !is_shield_reply(d, SHIELD_CMD_CHARGER) || d[3] != 1 {
        return ChargingState::Discharging;
    }
    match d[5] {
        2 => ChargingState::Charging,
        3 => ChargingState::Full,
        _ => ChargingState::Discharging,
    }
}

fn poll_nvidia_shield(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    if info.product_id() != 0x7214 {
        return VendorPollStatus::NotApplicable;
    }
    let path = info.path().to_string_lossy();
    if !is_shield_usb_path(&path) {
        return VendorPollStatus::NotApplicable;
    }
    let Some(desc) = inspect_device_reports(dev) else {
        return VendorPollStatus::NotApplicable;
    };
    if desc.max_output_bytes() < 32 || desc.max_input_bytes() < 32 {
        return VendorPollStatus::NotApplicable;
    }

    let Some((percent, voltage_mv)) = write_and_read_bounded(
        dev,
        &[0x04, SHIELD_CMD_BATTERY, 0x00],
        33,
        350,
        256,
        parse_shield_battery,
    ) else {
        return VendorPollStatus::Sleeping("NVIDIA SHIELD Controller no battery reply".into());
    };

    let charging =
        write_and_read_bounded(dev, &[0x04, SHIELD_CMD_CHARGER, 0x00], 33, 250, 128, |b| {
            is_shield_reply(b, SHIELD_CMD_CHARGER).then(|| parse_shield_charger(b))
        })
        .unwrap_or(ChargingState::Discharging);

    let serial = crate::device_serial_or_vid_pid(info);
    VendorPollStatus::Matched(vec![build_gamepad_device(
        format!("shield:7214:{serial}"),
        Some("NVIDIA SHIELD Controller".into()),
        ConnectionKind::WiredUsb,
        Some(percent),
        charging,
        (2500..=4500).contains(&voltage_mv).then_some(voltage_mv),
        "hid-shield",
        now,
    )])
}

// ============================================================================
// 7. Valve Steam Controller (2015 0x1142 & 2026 0x1304/0x1305, passive <=80ms)
// ============================================================================

const STEAM_PASSIVE_BUDGET_MS: u64 = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteamReport {
    Battery {
        percent: u8,
        charging: ChargingState,
        voltage_mv: Option<u16>,
    },
    State,
    Connected,
    Disconnected,
    Other,
}

pub fn is_steam_controller_slot(
    pid: u16,
    usage_page: u16,
    usage: u16,
    iface: i32,
    desc: &ReportDescriptorInfo,
) -> bool {
    let page_ok = usage_page == 0xFF00 || (cfg!(target_os = "linux") && usage_page == 0);
    if !page_ok || desc.max_input_bytes() < 14 {
        return false;
    }
    match pid {
        // Puck (0x1304) & Steam Machine receiver (0x1305): slots are interfaces 2..=5, usage 0x0001
        0x1304 | 0x1305 => (2..=5).contains(&iface) && (usage == 0x0001 || usage == 0),
        // 2015 wireless adapter: slots are interfaces 1..=4 (interface 0 is keyboard)
        0x1142 => (1..=4).contains(&iface),
        _ => false,
    }
}

pub fn parse_steam_2026_report(buf: &[u8]) -> SteamReport {
    let d = strip_optional_id0(buf, 64);
    match d.first() {
        Some(&0x43) if d.len() >= 15 && d[2] <= 100 => {
            let charging = match d[1] {
                1 => ChargingState::Discharging,
                2 => ChargingState::Charging,
                4 => ChargingState::Full,
                _ => return SteamReport::Other,
            };
            SteamReport::Battery {
                percent: d[2],
                charging,
                voltage_mv: None,
            }
        }
        Some(&0x79 | &0x46) if d.len() >= 2 => match d[1] {
            1 => SteamReport::Disconnected,
            2 => SteamReport::Connected,
            _ => SteamReport::Other,
        },
        Some(&0x42 | &0x45 | &0x47) => SteamReport::State,
        _ => SteamReport::Other,
    }
}

pub fn parse_steam_2015_report(buf: &[u8]) -> SteamReport {
    let d = strip_optional_id0(buf, 64);
    if d.len() < 15 || d[0] != 0x01 || d[1] != 0x00 {
        return SteamReport::Other;
    }
    match d[2] {
        0x04 if d[3] == 0x0B && d[14] <= 100 && (d[12] | d[13]) != 0 => {
            let mv = u16::from_le_bytes([d[12], d[13]]);
            SteamReport::Battery {
                percent: d[14],
                charging: ChargingState::Discharging,
                voltage_mv: (1800..=4500).contains(&mv).then_some(mv),
            }
        }
        0x03 if d[4] == 0x01 => SteamReport::Disconnected,
        0x03 if d[4] == 0x02 => SteamReport::Connected,
        0x01 => SteamReport::State,
        _ => SteamReport::Other,
    }
}

fn poll_steam_controller(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let pid = info.product_id();
    let (model_name, parser): (&'static str, fn(&[u8]) -> SteamReport) = match pid {
        0x1304 | 0x1305 => ("Steam Controller", parse_steam_2026_report),
        0x1142 => ("Steam Controller (2015)", parse_steam_2015_report),
        _ => return VendorPollStatus::NotApplicable,
    };

    let Some(desc) = inspect_device_reports(dev) else {
        return VendorPollStatus::NotApplicable;
    };
    let iface = info.interface_number();
    if !is_steam_controller_slot(pid, info.usage_page(), info.usage(), iface, &desc) {
        return VendorPollStatus::NotApplicable;
    }

    // Strictly passive read-only listening bounded to 80ms total (zero writes so Steam/SDL
    // are never disturbed).
    let deadline = Instant::now() + Duration::from_millis(STEAM_PASSIVE_BUDGET_MS);
    let mut buf = [0u8; 65];
    for _ in 0..64 {
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            break;
        }
        let Ok(n) = dev.read_timeout(&mut buf, rem.as_millis().min(40) as i32) else {
            break;
        };
        if n == 0 {
            break;
        }
        match parser(&buf[..n]) {
            SteamReport::Battery {
                percent,
                charging,
                voltage_mv,
            } => {
                let slot = iface.max(0);
                return VendorPollStatus::Matched(vec![build_gamepad_device(
                    format!("steam:{pid:04x}:if{slot}"),
                    Some(model_name.to_string()),
                    ConnectionKind::UsbDongle,
                    Some(percent),
                    charging,
                    voltage_mv,
                    "hid-steam",
                    now,
                )]);
            }
            SteamReport::Disconnected => break,
            SteamReport::State | SteamReport::Connected | SteamReport::Other => {}
        }
    }

    VendorPollStatus::Sleeping(format!(
        "{model_name} slot {} quiet or no battery frame within {STEAM_PASSIVE_BUDGET_MS}ms",
        iface.max(0)
    ))
}

// ============================================================================
// Public unified poller
// ============================================================================

/// Polls supported wireless/USB game controllers using read-only or passive HID protocols.
pub fn poll_controller_with_status(
    dev: &HidDevice,
    info: &DeviceInfo,
    now: u64,
) -> VendorPollStatus {
    match info.vendor_id() {
        VID_NINTENDO => poll_nintendo(dev, info, now),
        VID_8BITDO => poll_8bitdo_ultimate2(dev, info, now),
        VID_FLYDIGI => poll_flydigi(dev, info, now),
        VID_GAMESIR => poll_gamesir(dev, info, now),
        VID_BEITONG => poll_beitong(dev, info, now),
        VID_NVIDIA => poll_nvidia_shield(dev, info, now),
        VID_VALVE => poll_steam_controller(dev, info, now),
        _ => VendorPollStatus::NotApplicable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(len: usize, head: &[u8]) -> Vec<u8> {
        let mut v = vec![0u8; len];
        let n = head.len().min(len);
        v[..n].copy_from_slice(&head[..n]);
        v
    }

    fn at(len: usize, head: &[u8], idx: usize, val: u8) -> Vec<u8> {
        let mut v = pad(len, head);
        v[idx] = val;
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

    // ---- 1. Nintendo Switch ----

    #[test]
    fn nintendo_switch_input_reports_parse_high_nibble_and_reject_simple_mode() {
        assert_eq!(
            nintendo_model_name(0x2009),
            Some("Nintendo Switch Pro Controller")
        );
        assert_eq!(nintendo_model_name(0x2006), Some("Joy-Con (L)"));
        assert_eq!(nintendo_model_name(0x2007), Some("Joy-Con (R)"));
        assert_eq!(nintendo_model_name(0x200E), None);

        assert_eq!(
            parse_nintendo_input(&pad(49, &[0x30, 0x5A, 0x80])),
            Some((100, ChargingState::Discharging))
        );
        assert_eq!(
            parse_nintendo_input(&pad(49, &[0x30, 0x5A, 0x6E])),
            Some((75, ChargingState::Discharging))
        );
        assert_eq!(
            parse_nintendo_input(&pad(49, &[0x21, 0x5A, 0x51])),
            Some((50, ChargingState::Charging))
        );
        assert_eq!(
            parse_nintendo_input(&pad(49, &[0x31, 0x5A, 0x91])),
            Some((100, ChargingState::Full))
        );
        assert_eq!(
            parse_nintendo_input(&pad(49, &[0x30, 0x5A, 0x00])),
            Some((0, ChargingState::Discharging))
        );
        // Simple-mode report 0x3F and undefined step > 4 rejected
        assert_eq!(parse_nintendo_input(&pad(12, &[0x3F, 0x00, 0x80])), None);
        assert_eq!(parse_nintendo_input(&pad(49, &[0x30, 0x5A, 0xA0])), None);
        assert_eq!(parse_nintendo_input(&[0x30, 0x5A]), None);
    }

    // ---- 2. 8BitDo Ultimate 2 Wireless ----

    #[test]
    fn ultimate2_requests_channel_battery_and_wired_info() {
        assert!(is_ultimate2_channel(0xFF7A, 0x0001, &desc_with(63, 63, 0)));
        assert!(is_ultimate2_channel(0xFFA0, 0x0001, &desc_with(64, 64, 0)));
        assert!(!is_ultimate2_channel(0xFF7A, 0x0001, &desc_with(32, 32, 0)));
        assert!(!is_ultimate2_channel(0x0001, 0x0005, &desc_with(64, 64, 0)));

        assert_eq!(
            build_u2_request(U2_CMD_LINK, 0),
            [0x81, 0x04, 0x20, 0x01, 0, 0, 0, 0]
        );
        assert_eq!(
            build_u2_request(U2_CMD_BATTERY, 6),
            [0x81, 0x04, 0x21, 0x01, 0, 0, 0x06, 0]
        );

        let head = [0x02, 0x04, 0x04, 0x00, 0x21, 0x01, 0x06, 0x00];
        assert_eq!(
            parse_u2_battery(&at(64, &head, 18, 73)),
            Some((73, ChargingState::Discharging))
        );
        assert_eq!(
            parse_u2_battery(&at(64, &head, 18, 0x80 | 41)),
            Some((41, ChargingState::Charging))
        );
        assert_eq!(
            parse_u2_battery(&at(64, &head, 18, 0x80 | 100)),
            Some((100, ChargingState::Full))
        );
        assert_eq!(parse_u2_battery(&at(64, &head, 18, 0)), None);
        assert_eq!(parse_u2_battery(&at(64, &head, 18, 101)), None);

        let mut info = pad(64, &[0x02, 0x04, 0x04, 0x00, 0x00, 0x01, 0x08, 0x00]);
        info[22..24].copy_from_slice(&[0x12, 0x60]);
        assert!(is_u2_wired_controller_info(&info));
        info[22..24].copy_from_slice(&[0x13, 0x60]);
        assert!(!is_u2_wired_controller_info(&info));
    }

    // ---- 3. Flydigi ----

    #[test]
    fn flydigi_vader5_apex5_apex6_parsing() {
        assert_eq!(
            build_flydigi_info_request(0x03),
            [0x03, 0x5A, 0xA5, 0x01, 0x02, 0x00]
        );
        assert_eq!(
            build_flydigi_info_request(0x00),
            [0x00, 0x5A, 0xA5, 0x01, 0x02, 0x00]
        );

        // Captured Apex 5 reply (report ID 0x04, model 0x80=128, conn 2, bat 0x05 => 100%)
        let apex5: [u8; 32] = [
            0x04, 0x5A, 0xA5, 0x01, 0x01, 0x00, 0x80, 0x02, 0x00, 0x00, 0x00, 0x00, 0x05, 0x45,
            0x01, 0x00, 0x70, 0x45, 0x21, 0x31, 0x45, 0x25, 0x00, 0x00, 0x01, 0x28, 0x00, 0x00,
            0x11, 0x31, 0x1F, 0x00,
        ];
        let body = slice_flydigi_reply(&apex5, FLYDIGI_CMD_INFO).unwrap();
        assert_eq!(
            parse_flydigi_state(body, &[128, 129, 133, 134, 135], 5),
            Some((
                ControllerReading::Online {
                    percent: Some(100),
                    charging: ChargingState::Discharging,
                    voltage_mv: None,
                },
                ConnectionKind::UsbDongle
            ))
        );

        // Vader 5 Pro charging on cable (state=1 -> charging, percent=None)
        let vader_cable = at(32, &[0x5A, 0xA5, 0x01, 0x01, 0x00, 130, 1], 11, 0x15);
        let vb = slice_flydigi_reply(&vader_cable, FLYDIGI_CMD_INFO).unwrap();
        assert_eq!(
            parse_flydigi_state(vb, &[130], 5),
            Some((
                ControllerReading::Online {
                    percent: None,
                    charging: ChargingState::Charging,
                    voltage_mv: None,
                },
                ConnectionKind::WiredUsb
            ))
        );

        // Apex 6 (10 steps): step 7 => 70%
        let apex6 = at(32, &[0x5A, 0xA5, 0x01, 0x01, 0x00, 150, 2], 11, 0x07);
        let a6b = slice_flydigi_reply(&apex6, FLYDIGI_CMD_INFO).unwrap();
        assert_eq!(
            parse_flydigi_state(a6b, &[149, 150, 152], 10),
            Some((
                ControllerReading::Online {
                    percent: Some(70),
                    charging: ChargingState::Discharging,
                    voltage_mv: None,
                },
                ConnectionKind::UsbDongle
            ))
        );

        // Wrong model / out-of-range step rejected
        assert_eq!(parse_flydigi_state(body, &[130], 5), None);
    }

    // ---- 4. GameSir ----

    #[test]
    fn gamesir_nova2_and_super_nova_parsing() {
        let nova = at(64, &[0x01, 0xF4, 0x96, 0x50, 0x03, 0x25], 18, 0x49);
        assert_eq!(
            parse_gamesir_nova2_reply(&nova),
            Some(ControllerReading::Online {
                percent: Some(73),
                charging: ChargingState::Discharging,
                voltage_mv: None,
            })
        );
        let nova_chg = at(64, &[0x01, 0xF4], 18, 0xFF);
        assert_eq!(
            parse_gamesir_nova2_reply(&nova_chg),
            Some(ControllerReading::Online {
                percent: None,
                charging: ChargingState::Charging,
                voltage_mv: None,
            })
        );
        // State stream (0xF4) ignored
        assert_eq!(
            parse_gamesir_nova2_reply(&at(64, &[0xF4, 0x00], 18, 50)),
            None
        );

        let sn = pad(
            64,
            &[
                0x06, 0x0E, 0x0A, 0x01, 0x05, 0x01, 0x02, 0xA1, 0xB2, 0xC3, 0xD4, 0xE5, 0xF6, 0x60,
                0x03,
            ],
        );
        assert_eq!(
            parse_gamesir_super_nova_reply(&sn),
            Some(ControllerReading::Online {
                percent: Some(96),
                charging: ChargingState::Discharging,
                voltage_mv: None,
            })
        );
        assert_eq!(
            gamesir_super_nova_name(Some("Tarantula Pro")),
            "GameSir Tarantula Pro"
        );
        assert_eq!(
            gamesir_super_nova_name(Some("GameSir-Super Nova")),
            "GameSir-Super Nova"
        );
    }

    // ---- 5. BEITONG KP40D ----

    #[test]
    fn beitong_kp40d_parsing() {
        assert_eq!(
            parse_beitong_kp40d(&pad(64, &[0x02, 0x15, 0x58, 0x00, 0x50])),
            Some((88, ChargingState::Discharging))
        );
        assert_eq!(
            parse_beitong_kp40d(&pad(64, &[0x02, 0x15, 0x60, 0x00, 0x51])),
            Some((96, ChargingState::Charging))
        );
        assert_eq!(
            parse_beitong_kp40d(&pad(64, &[0x02, 0x25, 0x58, 0x00, 0x50])),
            None
        );
        assert_eq!(
            parse_beitong_kp40d(&pad(64, &[0x02, 0x15, 0x58, 0x00, 0x52])),
            None
        );
        assert_eq!(
            parse_beitong_kp40d(&pad(64, &[0x02, 0x15, 0x00, 0x00, 0x50])),
            None
        );
    }

    // ---- 6. NVIDIA SHIELD ----

    #[test]
    fn nvidia_shield_usb_path_and_replies() {
        assert!(!is_shield_usb_path(
            r"\\?\hid#{00001124-0000-1000-8000-00805f9b34fb}_vid&00020955_pid&7214"
        ));
        assert!(!is_shield_usb_path(
            r"\\?\hid#{00001812-0000-1000-8000-00805f9b34fb}&dev&vid&020955&pid&7214"
        ));
        assert!(is_shield_usb_path(
            r"\\?\HID#VID_0955&PID_7214&MI_00#8&1&0&0000#{4d1e55b2}"
        ));

        let mut bat = pad(33, &[0x03, 0x07, 0x00]);
        bat[3..5].copy_from_slice(&3950u16.to_le_bytes());
        bat[14] = 81;
        assert_eq!(parse_shield_battery(&bat), Some((81, 3950)));
        bat[3..5].copy_from_slice(&0u16.to_le_bytes());
        assert_eq!(parse_shield_battery(&bat), None);

        assert_eq!(
            parse_shield_charger(&pad(33, &[0x03, 0x3A, 0x00, 1, 2, 2])),
            ChargingState::Charging
        );
        assert_eq!(
            parse_shield_charger(&pad(33, &[0x03, 0x3A, 0x00, 1, 2, 3])),
            ChargingState::Full
        );
        assert_eq!(
            parse_shield_charger(&pad(33, &[0x03, 0x3A, 0x00, 0, 2, 2])),
            ChargingState::Discharging
        );
    }

    // ---- 7. Valve Steam Controller ----

    #[test]
    fn steam_controller_slots_and_2015_2026_reports() {
        let d64 = desc_with(64, 64, 0);
        assert!(is_steam_controller_slot(0x1304, 0xFF00, 0x0001, 2, &d64));
        assert!(is_steam_controller_slot(0x1305, 0xFF00, 0x0001, 5, &d64));
        assert!(!is_steam_controller_slot(0x1304, 0xFF00, 0x0002, 6, &d64));
        assert!(!is_steam_controller_slot(0x1304, 0xFF00, 0x0001, 1, &d64));

        assert!(is_steam_controller_slot(0x1142, 0xFF00, 0x0001, 1, &d64));
        assert!(is_steam_controller_slot(0x1142, 0xFF00, 0x0001, 4, &d64));
        assert!(!is_steam_controller_slot(0x1142, 0xFF00, 0x0001, 0, &d64));
        assert!(!is_steam_controller_slot(0x1302, 0xFF00, 0x0001, 2, &d64));

        // 2026 controller reports
        assert_eq!(
            parse_steam_2026_report(&pad(15, &[0x43, 0x01, 0x5F])),
            SteamReport::Battery {
                percent: 95,
                charging: ChargingState::Discharging,
                voltage_mv: None,
            }
        );
        assert_eq!(
            parse_steam_2026_report(&pad(64, &[0x43, 0x04, 0x64])),
            SteamReport::Battery {
                percent: 100,
                charging: ChargingState::Full,
                voltage_mv: None,
            }
        );
        assert_eq!(
            parse_steam_2026_report(&pad(15, &[0x43, 0x02, 0x30])),
            SteamReport::Battery {
                percent: 48,
                charging: ChargingState::Charging,
                voltage_mv: None,
            }
        );
        assert_eq!(
            parse_steam_2026_report(&[0x79, 0x02]),
            SteamReport::Connected
        );
        assert_eq!(
            parse_steam_2026_report(&[0x46, 0x01]),
            SteamReport::Disconnected
        );
        assert_eq!(
            parse_steam_2026_report(&pad(54, &[0x42])),
            SteamReport::State
        );

        // 2015 adapter reports (both 64B stripped and 65B leading-0x00)
        let mut r2015 = pad(64, &[0x01, 0x00, 0x04, 0x0B]);
        r2015[12..14].copy_from_slice(&2850u16.to_le_bytes());
        r2015[14] = 74;
        assert_eq!(
            parse_steam_2015_report(&r2015),
            SteamReport::Battery {
                percent: 74,
                charging: ChargingState::Discharging,
                voltage_mv: Some(2850),
            }
        );
        let mut prefixed = vec![0x00];
        prefixed.extend_from_slice(&r2015);
        assert_eq!(
            parse_steam_2015_report(&prefixed),
            SteamReport::Battery {
                percent: 74,
                charging: ChargingState::Discharging,
                voltage_mv: Some(2850),
            }
        );
        assert_eq!(
            parse_steam_2015_report(&pad(64, &[0x01, 0x00, 0x03, 0x01, 0x01])),
            SteamReport::Disconnected
        );
    }
}
