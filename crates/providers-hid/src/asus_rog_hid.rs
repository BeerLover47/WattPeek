use crate::VendorPollStatus;
use battmon_core::{ChargingState, ConnectionKind, DeviceBattery, DeviceCategory, SubBattery};
use hidapi::{DeviceInfo, HidDevice};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

pub const ASUS_VENDOR_ID: u16 = 0x0B05;

pub const ASUS_OMNI_PID: u16 = 0x1ACE;
pub const ASUS_SPEEDNOVA_PID: u16 = 0x1AD0;

const ASUS_GET: u8 = 0x12;
const ASUS_MOUSE_BATTERY: u8 = 0x07;
const ASUS_KEYBOARD_BATTERY: u8 = 0x01;
const ASUS_REPLY_MIN_LEN: usize = 12;

const OMNI_RECEIVER_INTERFACE: i32 = 2;
const OMNI_PAIR_LIST_CMD: u8 = 0xA0;
const OMNI_PAIRS_PAGE: u16 = 0xFF02;
const OMNI_PAIRS_REPORT_ID: u8 = 0x01;
const OMNI_KEYBOARD_PAGE: u16 = 0xFF00;
const OMNI_KEYBOARD_REPORT_ID: u8 = 0x02;
const OMNI_MOUSE_PAGE: u16 = 0xFF01;
const OMNI_MOUSE_REPORT_ID: u8 = 0x03;

const ROG_HEADSET_REPORT_ID: u8 = 0xCC;
const ROG_HEADSET_CMD_BATTERY: u8 = 0x07;
const ROG_HEADSET_CMD_CHARGING: u8 = 0x08;
const ROG_CETRA_OPEN_CMD_BATTERY: u8 = 0x12;
const STRIX_GO_REPORT_ID: u8 = 0xFF;
const STRIX_GO_REQUEST: [u8; 10] = [0xFF, 0x08, 0x00, 0xFD, 0x04, 0x12, 0xF1, 0x03, 0x52, 0x01];

const KEYBOARD_PERCENT_OFFSET: usize = 5;
const FALCHION_PERCENT_OFFSET: usize = 10;

const PERIPHERAL_TIMEOUT_MS: i32 = 350;
const HEADSET_TIMEOUT_MS: i32 = 800;

type OmniPairMap = HashMap<String, Vec<(u8, u16)>>;

/// Cache of parsed `(channel_report_id, paired_pid)` entries for each ROG Omni receiver,
/// keyed by receiver serial number or normalized USB instance path.
static OMNI_PAIR_CACHE: OnceLock<Mutex<OmniPairMap>> = OnceLock::new();

fn omni_pair_cache() -> &'static Mutex<OmniPairMap> {
    OMNI_PAIR_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn store_omni_pairs(cache_key: String, pairs: Vec<(u8, u16)>) {
    if let Ok(mut map) = omni_pair_cache().lock() {
        map.insert(cache_key, pairs);
    }
}

/// Battery byte encoding used by ASUS ROG / TUF wireless mice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseLevelFormat {
    /// Direct 0..=100 percentage at `offset` (byte 4 from echo).
    Percent(usize),
    /// Quarter step 0..=4 (`* 25%`) at `offset` (byte 4 from echo).
    Quarters(usize),
    /// Quarter step 0..=4 (`* 25%`) at `offset` (byte 6 on ROG Strix Carry, AA cells never charge).
    CellQuarters(usize),
}

const MOUSE_PERCENT: MouseLevelFormat = MouseLevelFormat::Percent(4);
const MOUSE_QUARTERS: MouseLevelFormat = MouseLevelFormat::Quarters(4);
const STRIX_CARRY_QUARTERS: MouseLevelFormat = MouseLevelFormat::CellQuarters(6);

/// Protocol family for standalone ASUS ROG / TUF peripherals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AsusStandaloneKind {
    Mouse(MouseLevelFormat),
    Keyboard(usize),
}

/// Registry entry for a standalone ASUS ROG / TUF mouse or keyboard.
#[derive(Debug, Clone, Copy)]
pub struct AsusPeripheralModel {
    pub name: &'static str,
    pub pids: &'static [u16],
    pub cable_pids: &'static [u16],
    pub interface: i32,
    pub kind: AsusStandaloneKind,
}

const fn mouse_model(
    name: &'static str,
    pids: &'static [u16],
    cable_pids: &'static [u16],
    interface: i32,
    format: MouseLevelFormat,
) -> AsusPeripheralModel {
    AsusPeripheralModel {
        name,
        pids,
        cable_pids,
        interface,
        kind: AsusStandaloneKind::Mouse(format),
    }
}

const fn keyboard_model(
    name: &'static str,
    pids: &'static [u16],
    cable_pids: &'static [u16],
    interface: i32,
    level_offset: usize,
) -> AsusPeripheralModel {
    AsusPeripheralModel {
        name,
        pids,
        cable_pids,
        interface,
        kind: AsusStandaloneKind::Keyboard(level_offset),
    }
}

pub const ASUS_PERIPHERAL_MODELS: &[AsusPeripheralModel] = &[
    // ---- Mice reporting direct percentage ----
    mouse_model(
        "ROG Chakram X",
        &[0x1A1A, 0x1A18],
        &[0x1A18],
        0,
        MOUSE_PERCENT,
    ),
    mouse_model(
        "ROG Gladius III Wireless",
        &[0x197F, 0x197D],
        &[0x197D],
        0,
        MOUSE_PERCENT,
    ),
    mouse_model(
        "ROG Gladius III Wireless AimPoint",
        &[0x1A72, 0x1A70],
        &[0x1A70],
        0,
        MOUSE_PERCENT,
    ),
    mouse_model(
        "ROG Gladius III Wireless AimPoint EVA-02 Edition",
        &[0x1B0C, 0x1B0A],
        &[0x1B0A],
        0,
        MOUSE_PERCENT,
    ),
    mouse_model(
        "ROG Harpe Ace Aim Lab Edition",
        &[0x1A94, 0x1A92],
        &[0x1A92],
        0,
        MOUSE_PERCENT,
    ),
    mouse_model(
        "ROG Harpe Ace Extreme",
        &[0x1B67],
        &[0x1B67],
        0,
        MOUSE_PERCENT,
    ),
    mouse_model("ROG Harpe Ace Mini", &[0x1B63], &[0x1B63], 0, MOUSE_PERCENT),
    mouse_model("ROG Harpe II Ace", &[0x1C69], &[0x1C69], 0, MOUSE_PERCENT),
    mouse_model(
        "ROG Keris Wireless AimPoint",
        &[0x1A68, 0x1A66],
        &[0x1A66],
        0,
        MOUSE_PERCENT,
    ),
    mouse_model("ROG Keris II Ace", &[0x1B16], &[0x1B16], 0, MOUSE_PERCENT),
    mouse_model(
        "ROG Keris II Origin",
        &[0x1C0C],
        &[0x1C0C],
        0,
        MOUSE_PERCENT,
    ),
    mouse_model(
        "ROG Keris II Origin KJP",
        &[0x1D4C],
        &[0x1D4C],
        0,
        MOUSE_PERCENT,
    ),
    mouse_model(
        "ROG Spatha X",
        &[0x1979, 0x1977],
        &[0x1977],
        0,
        MOUSE_PERCENT,
    ),
    mouse_model("TUF Gaming M4 Wireless", &[0x19F4], &[], 0, MOUSE_PERCENT),
    mouse_model("ASUS TX Gaming Mouse", &[0x1A8D], &[], 0, MOUSE_PERCENT),
    mouse_model(
        "ASUS TX Gaming Mini",
        &[0x1AF5, 0x1AF3],
        &[0x1AF3],
        0,
        MOUSE_PERCENT,
    ),
    mouse_model(
        "TUF Gaming Mini Miku Edition",
        &[0x1C57, 0x1C56],
        &[0x1C56],
        0,
        MOUSE_PERCENT,
    ),
    mouse_model(
        "ASUS TX Gaming Mini Miku Edition",
        &[0x1C5A],
        &[],
        0,
        MOUSE_PERCENT,
    ),
    mouse_model("ASUS MD200", &[0x1A24], &[], 2, MOUSE_PERCENT),
    mouse_model(
        "ASUS ProArt Mouse MD301",
        &[0x1CD3, 0x1CD5],
        &[0x1CD5],
        3,
        MOUSE_PERCENT,
    ),
    // ---- Older mice reporting quarters (0..=4) ----
    mouse_model(
        "ROG Chakram",
        &[0x18E5, 0x18E3],
        &[0x18E3],
        0,
        MOUSE_QUARTERS,
    ),
    mouse_model(
        "ROG Keris Wireless",
        &[0x1960, 0x195E],
        &[0x195E],
        0,
        MOUSE_QUARTERS,
    ),
    mouse_model(
        "ROG Keris Wireless EVA Edition",
        &[0x1A59, 0x1A57],
        &[0x1A57],
        0,
        MOUSE_QUARTERS,
    ),
    mouse_model(
        "ROG Pugio II",
        &[0x1908, 0x1906],
        &[0x1906],
        0,
        MOUSE_QUARTERS,
    ),
    mouse_model(
        "ROG Strix Impact II Wireless",
        &[0x1949, 0x1947],
        &[0x1947],
        0,
        MOUSE_QUARTERS,
    ),
    mouse_model("ROG Gladius II Wireless", &[0x18A0], &[], 2, MOUSE_QUARTERS),
    mouse_model("ROG Strix Carry", &[0x18B4], &[], 1, STRIX_CARRY_QUARTERS),
    // ---- Wireless keyboards ----
    keyboard_model(
        "ROG Azoth",
        &[0x1A85, 0x1A83],
        &[0x1A83],
        1,
        KEYBOARD_PERCENT_OFFSET,
    ),
    keyboard_model(
        "ROG Azoth Extreme",
        &[0x1B3F],
        &[0x1B3F],
        1,
        KEYBOARD_PERCENT_OFFSET,
    ),
    keyboard_model(
        "ROG Azoth Extreme SE",
        &[0x1CEF],
        &[0x1CEF],
        1,
        KEYBOARD_PERCENT_OFFSET,
    ),
    keyboard_model(
        "ROG Azoth X",
        &[0x1C25, 0x1C24],
        &[0x1C24],
        1,
        KEYBOARD_PERCENT_OFFSET,
    ),
    keyboard_model(
        "ROG Falchion",
        &[0x193E, 0x193C],
        &[0x193C],
        1,
        FALCHION_PERCENT_OFFSET,
    ),
    keyboard_model(
        "ROG Falchion RX Low Profile",
        &[0x1B04],
        &[0x1B04],
        1,
        FALCHION_PERCENT_OFFSET,
    ),
    keyboard_model(
        "ROG Strix Scope II 96 Wireless",
        &[0x1AAE],
        &[0x1AAE],
        1,
        KEYBOARD_PERCENT_OFFSET,
    ),
    keyboard_model(
        "ROG Strix Scope II 96 RX Wireless",
        &[0x1B78],
        &[0x1B78],
        1,
        KEYBOARD_PERCENT_OFFSET,
    ),
];

/// Paired mouse PIDs reported by an Omni receiver's `01 A0 00` pair list.
const OMNI_MICE: &[(u16, &str)] = &[
    (0x1B65, "ROG Harpe Ace Mini"),
    (0x1C0E, "ROG Keris II Origin"),
    (0x1D4E, "ROG Keris II Origin KJP"),
    (0x1A94, "ROG Harpe Ace Aim Lab Edition"),
    (0x1AD7, "ROG Strix Impact III Wireless"),
    (0x1A72, "ROG Gladius III Wireless AimPoint"),
    (0x1A68, "ROG Keris Wireless AimPoint"),
    (0x1A6A, "ROG Keris Wireless AimPoint"),
    (0x1B1A, "ROG Keris II Ace"),
    (0x1B18, "ROG Keris II Ace"),
    (0x1B68, "ROG Harpe Ace Extreme"),
    (0x1B69, "ROG Harpe Ace Extreme"),
];

/// Paired keyboard PIDs reported by an Omni receiver's `01 A0 00` pair list: `(pid, name, level_offset)`.
const OMNI_KEYBOARDS: &[(u16, &str, usize)] = &[
    (0x1A85, "ROG Azoth", KEYBOARD_PERCENT_OFFSET),
    (0x1B42, "ROG Azoth Extreme", KEYBOARD_PERCENT_OFFSET),
    (0x1CF1, "ROG Azoth Extreme SE", KEYBOARD_PERCENT_OFFSET),
    (
        0x1AB0,
        "ROG Strix Scope II 96 Wireless",
        KEYBOARD_PERCENT_OFFSET,
    ),
    (
        0x1B7A,
        "ROG Strix Scope II 96 RX Wireless",
        KEYBOARD_PERCENT_OFFSET,
    ),
    (
        0x1B06,
        "ROG Falchion RX Low Profile",
        FALCHION_PERCENT_OFFSET,
    ),
    (
        0x1CEA,
        "ROG Strix Morph 96 Wireless",
        KEYBOARD_PERCENT_OFFSET,
    ),
];

/// Protocol variant for ASUS ROG wireless headsets and earbuds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AsusHeadsetProtocol {
    /// Report `0xCC`, `12 07` level at byte 6 + `12 08` charging at byte 5.
    RogCcHeadset,
    /// Report `0xCC`, `12 07` L/R/Case at bytes 6..=8 + `12 08` charging bitmask at byte 5.
    RogCetraSpeedNova,
    /// Report `0xCC`, `12 12` L/R/Case at bytes 5..=7 (no charging query).
    RogCetraOpen,
    /// Feature report `0xFF` voltage-based level + charging state at byte 9.
    RogStrixGo24,
}

/// Registry entry for ASUS ROG wireless headsets and earbuds.
#[derive(Debug, Clone, Copy)]
pub struct AsusHeadsetModel {
    pub name: &'static str,
    pub pids: &'static [u16],
    pub category: DeviceCategory,
    pub protocol: AsusHeadsetProtocol,
}

pub const ASUS_HEADSET_MODELS: &[AsusHeadsetModel] = &[
    AsusHeadsetModel {
        name: "ASUS ROG Pelta",
        pids: &[0x1B84],
        category: DeviceCategory::Headphones,
        protocol: AsusHeadsetProtocol::RogCcHeadset,
    },
    AsusHeadsetModel {
        name: "ASUS ROG Delta II",
        pids: &[0x1AFA, 0x1D41],
        category: DeviceCategory::Headphones,
        protocol: AsusHeadsetProtocol::RogCcHeadset,
    },
    AsusHeadsetModel {
        name: "ASUS ROG Cetra True Wireless SpeedNova",
        pids: &[0x1AD3],
        category: DeviceCategory::Earbuds,
        protocol: AsusHeadsetProtocol::RogCetraSpeedNova,
    },
    AsusHeadsetModel {
        name: "ASUS ROG Cetra Open Wireless",
        pids: &[0x1CAC],
        category: DeviceCategory::Earbuds,
        protocol: AsusHeadsetProtocol::RogCetraOpen,
    },
    AsusHeadsetModel {
        name: "ASUS ROG Strix Go 2.4",
        pids: &[0x18D6],
        category: DeviceCategory::Headphones,
        protocol: AsusHeadsetProtocol::RogStrixGo24,
    },
];

/// Parsed reading from an ASUS ROG mouse, keyboard, or headset/earbuds query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AsusReading {
    Online {
        percent: Option<u8>,
        charging: ChargingState,
        voltage_mv: Option<u16>,
        sub_batteries: Vec<SubBattery>,
    },
    Sleeping,
}

pub fn find_asus_peripheral_model(pid: u16) -> Option<&'static AsusPeripheralModel> {
    ASUS_PERIPHERAL_MODELS
        .iter()
        .find(|m| m.pids.contains(&pid))
}

pub fn find_asus_headset_model(pid: u16) -> Option<&'static AsusHeadsetModel> {
    ASUS_HEADSET_MODELS.iter().find(|m| m.pids.contains(&pid))
}

pub fn lookup_omni_mouse_name(pid: u16) -> Option<&'static str> {
    OMNI_MICE.iter().find(|&&(p, _)| p == pid).map(|&(_, n)| n)
}

pub fn lookup_omni_keyboard(pid: u16) -> Option<(&'static str, usize)> {
    OMNI_KEYBOARDS
        .iter()
        .find(|&&(p, _, _)| p == pid)
        .map(|&(_, name, offset)| (name, offset))
}

/// Resolves the paired mouse name for a ROG SpeedNova 8K receiver from its USB product string.
pub fn speednova_mouse_name(product: Option<&str>) -> &'static str {
    if product.is_some_and(|p| p.to_ascii_uppercase().contains("EXTREME")) {
        "ROG Harpe II Extreme Edition 20"
    } else {
        "ROG Harpe II Ace"
    }
}

/// Extracts the shared USB device instance segment across sibling Windows HID collections
/// (e.g. `8&2a1b3c&0` from `\\?\hid#vid_0b05&pid_1ace&mi_02&col03#8&2a1b3c&0&0002#{...}`).
pub fn receiver_instance_key(path: &str) -> String {
    let segment = path.split('#').nth(2).unwrap_or(path);
    segment
        .rsplit_once('&')
        .map_or(segment, |(head, _)| head)
        .to_string()
}

fn receiver_cache_key(info: &DeviceInfo) -> String {
    if let Some(serial) = info
        .serial_number()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        format!("{:04x}:{serial}", info.product_id())
    } else {
        let path = info.path().to_string_lossy();
        format!("{:04x}:{}", info.product_id(), receiver_instance_key(&path))
    }
}

// ---------------------------------------------------------------------------
// Mouse & keyboard `12 07` / `12 01` protocol helpers
// ---------------------------------------------------------------------------

/// Builds an ASUS `GET` request prefix (`[report_id, 0x12, sub]`).
pub fn build_asus_get_prefix(report_id: u8, sub: u8) -> [u8; 3] {
    [report_id, ASUS_GET, sub]
}

/// Strips the leading report ID byte (or optional `0x00` Windows unnumbered prefix)
/// so byte 0 is the echoed command (`0x12`, `0xFF`, etc.).
pub fn slice_asus_body(buf: &[u8], report_id: u8) -> Option<&[u8]> {
    if report_id != 0 {
        return buf.strip_prefix(&[report_id]);
    }
    if buf.len() >= 13
        && buf[0] == 0x00
        && (buf[1] == ASUS_GET || buf[1..3] == [0xFF, 0xAA] || buf[1..4] == [0x00, 0x00, 0x00])
    {
        return Some(&buf[1..]);
    }
    Some(buf)
}

pub fn is_asus_no_answer(body: &[u8]) -> bool {
    body.len() >= 3 && (body[..2] == [0xFF, 0xAA] || body[..3] == [0x00, 0x00, 0x00])
}

pub fn is_asus_reply(body: &[u8], sub: u8) -> bool {
    body.len() >= ASUS_REPLY_MIN_LEN && body[0] == ASUS_GET && body[1] == sub
}

fn interpret_peripheral_level(level: Option<u8>, charging: bool) -> Option<AsusReading> {
    match level {
        Some(0) if !charging => Some(AsusReading::Sleeping),
        Some(pct) if pct > 0 => Some(AsusReading::Online {
            percent: Some(pct),
            charging: if charging {
                ChargingState::Charging
            } else {
                ChargingState::Discharging
            },
            voltage_mv: None,
            sub_batteries: Vec::new(),
        }),
        _ if charging => Some(AsusReading::Online {
            percent: None,
            charging: ChargingState::Charging,
            voltage_mv: None,
            sub_batteries: Vec::new(),
        }),
        _ => Some(AsusReading::Sleeping),
    }
}

/// Parses an ASUS mouse `12 07` response (with optional channel `report_id`).
pub fn parse_asus_mouse_response(
    buf: &[u8],
    report_id: u8,
    format: MouseLevelFormat,
) -> Option<AsusReading> {
    let body = slice_asus_body(buf, report_id)?;
    if is_asus_no_answer(body) {
        return Some(AsusReading::Sleeping);
    }
    if !is_asus_reply(body, ASUS_MOUSE_BATTERY) {
        return None;
    }

    let charging = body[9] != 0 && !matches!(format, MouseLevelFormat::CellQuarters(_));
    let level = match format {
        MouseLevelFormat::Percent(at) => (body[at] <= 100).then_some(body[at]),
        MouseLevelFormat::Quarters(at) | MouseLevelFormat::CellQuarters(at) => {
            (body[at] <= 4).then_some(body[at] * 25)
        }
    };
    interpret_peripheral_level(level, charging)
}

/// Parses an ASUS keyboard `12 01` response (with optional channel `report_id`).
pub fn parse_asus_keyboard_response(
    buf: &[u8],
    report_id: u8,
    level_offset: usize,
) -> Option<AsusReading> {
    let body = slice_asus_body(buf, report_id)?;
    if is_asus_no_answer(body) {
        return Some(AsusReading::Sleeping);
    }
    if !is_asus_reply(body, ASUS_KEYBOARD_BATTERY) {
        return None;
    }

    let charging = body[8] == 0x01;
    let level = (body[level_offset] <= 100).then_some(body[level_offset]);
    interpret_peripheral_level(level, charging)
}

// ---------------------------------------------------------------------------
// Omni receiver `01 A0 00` pair list parsing
// ---------------------------------------------------------------------------

/// Parses an Omni receiver `01 A0 00` pair list reply into `(channel_report_id, pid)` tuples.
/// Returns `None` for refusals (`01 FF AA`) or unrelated reports.
pub fn parse_omni_pairs(buf: &[u8]) -> Option<Vec<(u8, u16)>> {
    if buf.len() < 5 || buf[..3] != [OMNI_PAIRS_REPORT_ID, OMNI_PAIR_LIST_CMD, 0x00] {
        return None;
    }
    let pairs = buf[5..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|entry| (entry[2], u16::from_le_bytes([entry[0], entry[1]])))
        .take_while(|&(_, pid)| pid != 0)
        .collect();
    Some(pairs)
}

fn is_omni_pairs_answer(buf: &[u8]) -> bool {
    buf.len() >= 5
        && buf[0] == OMNI_PAIRS_REPORT_ID
        && (buf[1..3] == [OMNI_PAIR_LIST_CMD, 0x00] || buf[1..3] == [0xFF, 0xAA])
}

/// Resolves the paired mouse name from an Omni pair list.
/// Returns `None` if a pair list exists and contains no mouse channel or mouse PID.
pub fn resolve_omni_mouse_from_pairs(pairs: &[(u8, u16)]) -> Option<&'static str> {
    if let Some(name) = pairs
        .iter()
        .find_map(|&(_, pid)| lookup_omni_mouse_name(pid))
    {
        return Some(name);
    }
    pairs
        .iter()
        .any(|&(ch, _)| ch == OMNI_MOUSE_REPORT_ID)
        .then_some("ASUS ROG Mouse")
}

/// Resolves the paired keyboard `(name, level_offset)` from an Omni pair list.
pub fn resolve_omni_keyboard_from_pairs(pairs: &[(u8, u16)]) -> Option<(&'static str, usize)> {
    pairs.iter().find_map(|&(_, pid)| lookup_omni_keyboard(pid))
}

// ---------------------------------------------------------------------------
// ASUS ROG Headsets & Earbuds (`0xCC` and `0xFF` protocols)
// ---------------------------------------------------------------------------

/// Returns `true` when `buf` is a reply (valid data or `FF AA` refusal) to `CC 12 <sub>`.
pub fn is_rog_cc_reply(buf: &[u8], sub: u8) -> bool {
    buf.len() >= 9
        && buf[0] == ROG_HEADSET_REPORT_ID
        && (buf[1..3] == [ASUS_GET, sub] || buf[1..3] == [0xFF, 0xAA])
}

/// Extracts the data slice of a `CC 12 <sub>` reply, or `None` if the headset is asleep/refused.
pub fn slice_rog_cc_data(buf: &[u8], sub: u8) -> Option<&[u8]> {
    if !is_rog_cc_reply(buf, sub) || buf[1] != ASUS_GET || buf[5..7] == [0xFF, 0xAA] {
        return None;
    }
    Some(buf)
}

/// Parses a `CC 12 07` headset battery reply (ROG Pelta, ROG Delta II) with optional `CC 12 08` charging reply.
pub fn parse_rog_cc_headset_battery(
    battery_reply: &[u8],
    charging_reply: Option<&[u8]>,
) -> AsusReading {
    let Some(data) = slice_rog_cc_data(battery_reply, ROG_HEADSET_CMD_BATTERY) else {
        return AsusReading::Sleeping;
    };
    let level = data[6];
    if level > 100 {
        return AsusReading::Sleeping;
    }
    let charging = match charging_reply.and_then(|c| slice_rog_cc_data(c, ROG_HEADSET_CMD_CHARGING))
    {
        Some(c) if c[5] == 1 => ChargingState::Charging,
        Some(_) => ChargingState::Discharging,
        None => ChargingState::Unknown,
    };
    AsusReading::Online {
        percent: Some(level),
        charging,
        voltage_mv: None,
        sub_batteries: Vec::new(),
    }
}

fn build_earbuds_reading(
    left: u8,
    right: u8,
    case: u8,
    left_charging: ChargingState,
    right_charging: ChargingState,
    overall_charging: ChargingState,
) -> AsusReading {
    let valid = |v: u8| (1..=100).contains(&v).then_some(v);
    let left = valid(left);
    let right = valid(right);
    let case = valid(case);

    let min_bud = match (left, right) {
        (Some(l), Some(r)) => Some(l.min(r)),
        (Some(l), None) => Some(l),
        (None, Some(r)) => Some(r),
        (None, None) => None,
    };
    let Some(percent) = min_bud else {
        return AsusReading::Sleeping;
    };

    let mut sub_batteries = Vec::new();
    if let Some(l) = left {
        sub_batteries.push(SubBattery {
            label: "L".into(),
            percent: l,
            charging: left_charging,
        });
    }
    if let Some(r) = right {
        sub_batteries.push(SubBattery {
            label: "R".into(),
            percent: r,
            charging: right_charging,
        });
    }
    if let Some(c) = case {
        sub_batteries.push(SubBattery {
            label: "Case".into(),
            percent: c,
            charging: ChargingState::Unknown,
        });
    }

    AsusReading::Online {
        percent: Some(percent),
        charging: overall_charging,
        voltage_mv: None,
        sub_batteries,
    }
}

/// Parses ROG Cetra True Wireless SpeedNova `CC 12 07` (`L/R/Case` at `6..=8`) and `CC 12 08` replies.
pub fn parse_rog_cetra_speednova(
    battery_reply: &[u8],
    charging_reply: Option<&[u8]>,
) -> AsusReading {
    let Some(data) = slice_rog_cc_data(battery_reply, ROG_HEADSET_CMD_BATTERY) else {
        return AsusReading::Sleeping;
    };
    let (left_chg, right_chg, overall_chg) =
        match charging_reply.and_then(|c| slice_rog_cc_data(c, ROG_HEADSET_CMD_CHARGING)) {
            Some(c) => {
                let flags = c[5];
                let l = if (flags & 0x01) != 0 {
                    ChargingState::Charging
                } else {
                    ChargingState::Discharging
                };
                let r = if (flags & 0x02) != 0 {
                    ChargingState::Charging
                } else {
                    ChargingState::Discharging
                };
                let all = if (flags & 0x03) != 0 {
                    ChargingState::Charging
                } else {
                    ChargingState::Discharging
                };
                (l, r, all)
            }
            None => (
                ChargingState::Unknown,
                ChargingState::Unknown,
                ChargingState::Unknown,
            ),
        };
    build_earbuds_reading(data[6], data[7], data[8], left_chg, right_chg, overall_chg)
}

/// Parses ROG Cetra Open Wireless `CC 12 12` (`L/R/Case` at `5..=7`, no charging flag).
pub fn parse_rog_cetra_open(battery_reply: &[u8]) -> AsusReading {
    let Some(data) = slice_rog_cc_data(battery_reply, ROG_CETRA_OPEN_CMD_BATTERY) else {
        return AsusReading::Sleeping;
    };
    build_earbuds_reading(
        data[5],
        data[6],
        data[7],
        ChargingState::Unknown,
        ChargingState::Unknown,
        ChargingState::Unknown,
    )
}

/// Parses ROG Strix Go 2.4 Feature Report `0xFF` response (voltage in mV + charging indicator).
pub fn parse_rog_strix_go_feature(buf: &[u8]) -> AsusReading {
    if buf.len() < 13 || buf[0] != STRIX_GO_REPORT_ID || buf[1] != 0x1B {
        return AsusReading::Sleeping;
    }
    let mv = u16::from_le_bytes([buf[11], buf[12]]);
    let valid_mv = (3000..=4500).contains(&mv).then_some(mv);
    if buf[9] == 0x0A {
        return AsusReading::Online {
            percent: None,
            charging: ChargingState::Charging,
            voltage_mv: valid_mv,
            sub_batteries: Vec::new(),
        };
    }
    if !(3000..=4400).contains(&mv) {
        return AsusReading::Sleeping;
    }
    let percent = match mv {
        4100.. => 100,
        3800.. => 75,
        3700.. => 50,
        3500.. => 25,
        _ => 10,
    };
    AsusReading::Online {
        percent: Some(percent),
        charging: ChargingState::Discharging,
        voltage_mv: Some(mv),
        sub_batteries: Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// HID descriptor & transport helpers
// ---------------------------------------------------------------------------

fn has_full_io_reports(dev: &HidDevice) -> bool {
    match crate::hid_report_battery::inspect_device_reports(dev) {
        Some(desc) => desc.max_input_bytes() >= 63 && desc.max_output_bytes() >= 63,
        None => cfg!(target_os = "linux"),
    }
}

fn has_full_output_report(dev: &HidDevice) -> bool {
    match crate::hid_report_battery::inspect_device_reports(dev) {
        Some(desc) => desc.max_output_bytes() >= 63,
        None => cfg!(target_os = "linux"),
    }
}

fn has_full_feature_report(dev: &HidDevice) -> bool {
    match crate::hid_report_battery::inspect_device_reports(dev) {
        Some(desc) => desc.max_feature_bytes() >= 63,
        None => cfg!(target_os = "linux"),
    }
}

fn output_wire_len(dev: &HidDevice, report_id: u8) -> usize {
    if report_id == 0 {
        let payload = crate::hid_report_battery::inspect_device_reports(dev)
            .and_then(|d| d.output_bytes.get(&0).copied())
            .unwrap_or(64);
        payload.max(64) + 1
    } else {
        let payload = crate::hid_report_battery::inspect_device_reports(dev)
            .and_then(|d| d.output_bytes.get(&report_id).copied())
            .unwrap_or(63);
        (payload + 1).max(64)
    }
}

fn feature_wire_len(dev: &HidDevice, report_id: u8) -> usize {
    let payload = crate::hid_report_battery::inspect_device_reports(dev)
        .and_then(|d| d.feature_bytes.get(&report_id).copied())
        .unwrap_or(63);
    (payload + 1).max(64)
}

fn query_mouse(dev: &HidDevice, report_id: u8, format: MouseLevelFormat) -> Option<AsusReading> {
    let pkt_len = output_wire_len(dev, report_id);
    let prefix = build_asus_get_prefix(report_id, ASUS_MOUSE_BATTERY);
    crate::write_and_read_matching(dev, &prefix, pkt_len, PERIPHERAL_TIMEOUT_MS, 8, |buf| {
        parse_asus_mouse_response(buf, report_id, format)
    })
}

fn query_keyboard(dev: &HidDevice, report_id: u8, level_offset: usize) -> Option<AsusReading> {
    let pkt_len = output_wire_len(dev, report_id);
    let prefix = build_asus_get_prefix(report_id, ASUS_KEYBOARD_BATTERY);
    crate::write_and_read_matching(dev, &prefix, pkt_len, PERIPHERAL_TIMEOUT_MS, 8, |buf| {
        parse_asus_keyboard_response(buf, report_id, level_offset)
    })
}

fn query_omni_pairs(dev: &HidDevice) -> Option<Vec<(u8, u16)>> {
    let pkt_len = output_wire_len(dev, OMNI_PAIRS_REPORT_ID);
    let prefix = [OMNI_PAIRS_REPORT_ID, OMNI_PAIR_LIST_CMD, 0x00];
    let raw =
        crate::write_and_read_matching(dev, &prefix, pkt_len, PERIPHERAL_TIMEOUT_MS, 4, |buf| {
            is_omni_pairs_answer(buf).then(|| buf.to_vec())
        })?;
    parse_omni_pairs(&raw)
}

fn query_rog_cc_raw(dev: &HidDevice, sub: u8) -> Option<Vec<u8>> {
    let pkt_len = output_wire_len(dev, ROG_HEADSET_REPORT_ID);
    let prefix = [ROG_HEADSET_REPORT_ID, ASUS_GET, sub];
    crate::write_and_read_matching(dev, &prefix, pkt_len, HEADSET_TIMEOUT_MS, 4, |buf| {
        is_rog_cc_reply(buf, sub).then(|| buf.to_vec())
    })
}

fn query_rog_strix_go(dev: &HidDevice) -> AsusReading {
    let wire_len = feature_wire_len(dev, STRIX_GO_REPORT_ID);
    let mut tx = vec![0u8; wire_len];
    tx[..STRIX_GO_REQUEST.len()].copy_from_slice(&STRIX_GO_REQUEST);
    for _ in 0..2 {
        if dev.send_feature_report(&tx).is_err() {
            return AsusReading::Sleeping;
        }
        std::thread::sleep(Duration::from_millis(35));
        let mut rx = vec![0u8; wire_len];
        rx[0] = STRIX_GO_REPORT_ID;
        if let Ok(n) = dev.get_feature_report(&mut rx) {
            return parse_rog_strix_go_feature(&rx[..n]);
        }
    }
    AsusReading::Sleeping
}

fn reading_to_device(
    id: String,
    name: String,
    category: DeviceCategory,
    connection: ConnectionKind,
    reading: AsusReading,
    now: u64,
) -> Option<DeviceBattery> {
    let AsusReading::Online {
        percent,
        charging,
        voltage_mv,
        sub_batteries,
    } = reading
    else {
        return None;
    };
    let mut dev = crate::build_hid_device(
        id,
        Some(name),
        category,
        connection,
        percent.unwrap_or(0),
        charging,
        voltage_mv,
        "hid-asus-rog",
        now,
    );
    dev.percent = percent.map(|p| p.min(100));
    dev.sub_batteries = sub_batteries;
    Some(dev)
}

// ---------------------------------------------------------------------------
// Sub-pollers (Receivers, Standalone Peripherals, Headsets)
// ---------------------------------------------------------------------------

fn poll_receiver_mouse(
    dev: &HidDevice,
    info: &DeviceInfo,
    cache_key: &str,
    now: u64,
) -> VendorPollStatus {
    let pid = info.product_id();
    let name = if pid == ASUS_SPEEDNOVA_PID {
        speednova_mouse_name(info.product_string())
    } else {
        let cached = omni_pair_cache()
            .lock()
            .ok()
            .and_then(|map| map.get(cache_key).cloned());
        match cached {
            Some(pairs) => match resolve_omni_mouse_from_pairs(&pairs) {
                Some(n) => n,
                None => return VendorPollStatus::NotApplicable,
            },
            None => "ASUS ROG Mouse",
        }
    };

    match query_mouse(dev, OMNI_MOUSE_REPORT_ID, MOUSE_PERCENT) {
        Some(reading @ AsusReading::Online { .. }) => {
            let id = format!("asus-rog:{pid:04x}:mouse:{cache_key}");
            if let Some(device) = reading_to_device(
                id,
                name.to_string(),
                DeviceCategory::Mouse,
                ConnectionKind::UsbDongle,
                reading,
                now,
            ) {
                return VendorPollStatus::Matched(vec![device]);
            }
            VendorPollStatus::Sleeping(format!("{name} asleep or powered off"))
        }
        Some(AsusReading::Sleeping) | None => {
            VendorPollStatus::Sleeping(format!("{name} asleep or powered off"))
        }
    }
}

fn poll_omni_keyboard(
    dev: &HidDevice,
    info: &DeviceInfo,
    cache_key: &str,
    now: u64,
) -> VendorPollStatus {
    let cached = omni_pair_cache()
        .lock()
        .ok()
        .and_then(|map| map.get(cache_key).cloned());

    let (name, level_offset, has_cached_kb) = match cached {
        Some(pairs) => match resolve_omni_keyboard_from_pairs(&pairs) {
            Some((n, off)) => (n, off, true),
            None => return VendorPollStatus::NotApplicable,
        },
        None => ("ASUS ROG Keyboard", KEYBOARD_PERCENT_OFFSET, false),
    };

    match query_keyboard(dev, OMNI_KEYBOARD_REPORT_ID, level_offset) {
        Some(reading @ AsusReading::Online { .. }) => {
            let id = format!("asus-rog:{:04x}:keyboard:{cache_key}", info.product_id());
            if let Some(device) = reading_to_device(
                id,
                name.to_string(),
                DeviceCategory::Keyboard,
                ConnectionKind::UsbDongle,
                reading,
                now,
            ) {
                return VendorPollStatus::Matched(vec![device]);
            }
            VendorPollStatus::Sleeping(format!("{name} asleep or powered off"))
        }
        Some(AsusReading::Sleeping) | None => {
            if has_cached_kb {
                VendorPollStatus::Sleeping(format!("{name} asleep or powered off"))
            } else {
                VendorPollStatus::NotApplicable
            }
        }
    }
}

fn poll_shared_receiver(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let pid = info.product_id();
    let iface_ok = info.interface_number() == OMNI_RECEIVER_INTERFACE
        || (cfg!(target_os = "linux") && info.interface_number() < 0);
    if !iface_ok || !has_full_io_reports(dev) {
        return VendorPollStatus::NotApplicable;
    }

    let cache_key = receiver_cache_key(info);
    let up = info.usage_page();

    if pid == ASUS_OMNI_PID && up == OMNI_PAIRS_PAGE {
        if let Some(pairs) = query_omni_pairs(dev) {
            store_omni_pairs(cache_key, pairs);
        }
        return VendorPollStatus::NotApplicable;
    }
    if up == OMNI_MOUSE_PAGE {
        return poll_receiver_mouse(dev, info, &cache_key, now);
    }
    if pid == ASUS_OMNI_PID && up == OMNI_KEYBOARD_PAGE {
        return poll_omni_keyboard(dev, info, &cache_key, now);
    }

    // Linux hidraw exposes interface 2 as a single node carrying all report IDs (0x01, 0x02, 0x03).
    if cfg!(target_os = "linux") && up == 0 {
        if pid == ASUS_OMNI_PID {
            if let Some(pairs) = query_omni_pairs(dev) {
                store_omni_pairs(cache_key.clone(), pairs);
            }
        }

        let mut matched = Vec::new();
        let mut sleeping_detail: Option<String> = None;

        match poll_receiver_mouse(dev, info, &cache_key, now) {
            VendorPollStatus::Matched(devs) => matched.extend(devs),
            VendorPollStatus::Sleeping(msg) => sleeping_detail = Some(msg),
            _ => {}
        }
        if pid == ASUS_OMNI_PID {
            match poll_omni_keyboard(dev, info, &cache_key, now) {
                VendorPollStatus::Matched(devs) => matched.extend(devs),
                VendorPollStatus::Sleeping(msg) if sleeping_detail.is_none() => {
                    sleeping_detail = Some(msg);
                }
                _ => {}
            }
        }

        if !matched.is_empty() {
            return VendorPollStatus::Matched(matched);
        }
        if let Some(detail) = sleeping_detail {
            return VendorPollStatus::Sleeping(detail);
        }
    }

    VendorPollStatus::NotApplicable
}

fn poll_standalone_peripheral(
    dev: &HidDevice,
    info: &DeviceInfo,
    model: &AsusPeripheralModel,
    now: u64,
) -> VendorPollStatus {
    let iface_ok = info.interface_number() == model.interface
        || (cfg!(target_os = "linux") && info.interface_number() < 0);
    if !iface_ok {
        return VendorPollStatus::NotApplicable;
    }

    let up = info.usage_page();
    let up_ok = match model.kind {
        AsusStandaloneKind::Mouse(_) => up >= 0xFF00 || (cfg!(target_os = "linux") && up == 0),
        AsusStandaloneKind::Keyboard(_) => up == 0xFF00 || (cfg!(target_os = "linux") && up == 0),
    };
    if !up_ok || !has_full_io_reports(dev) {
        return VendorPollStatus::NotApplicable;
    }

    let reading = match model.kind {
        AsusStandaloneKind::Mouse(format) => query_mouse(dev, 0x00, format),
        AsusStandaloneKind::Keyboard(offset) => query_keyboard(dev, 0x00, offset),
    };

    let category = match model.kind {
        AsusStandaloneKind::Mouse(_) => DeviceCategory::Mouse,
        AsusStandaloneKind::Keyboard(_) => DeviceCategory::Keyboard,
    };
    let connection = if model.cable_pids.contains(&info.product_id()) {
        ConnectionKind::WiredUsb
    } else {
        ConnectionKind::UsbDongle
    };

    match reading {
        Some(reading @ AsusReading::Online { .. }) => {
            let serial = crate::device_serial_or_vid_pid(info);
            let id = format!("asus-rog:{:04x}:{serial}", info.product_id());
            let name = crate::clean_product_name(info).unwrap_or_else(|| model.name.to_string());
            if let Some(device) = reading_to_device(id, name, category, connection, reading, now) {
                return VendorPollStatus::Matched(vec![device]);
            }
            VendorPollStatus::Sleeping(format!("{} asleep or powered off", model.name))
        }
        Some(AsusReading::Sleeping) | None => {
            VendorPollStatus::Sleeping(format!("{} asleep or powered off", model.name))
        }
    }
}

fn poll_asus_headset(
    dev: &HidDevice,
    info: &DeviceInfo,
    model: &AsusHeadsetModel,
    now: u64,
) -> VendorPollStatus {
    let reading = match model.protocol {
        AsusHeadsetProtocol::RogCcHeadset
        | AsusHeadsetProtocol::RogCetraSpeedNova
        | AsusHeadsetProtocol::RogCetraOpen => {
            let up = info.usage_page();
            if !(up == 0xFF00 || (cfg!(target_os = "linux") && up == 0))
                || !has_full_output_report(dev)
            {
                return VendorPollStatus::NotApplicable;
            }
            match model.protocol {
                AsusHeadsetProtocol::RogCcHeadset => {
                    let Some(bat) = query_rog_cc_raw(dev, ROG_HEADSET_CMD_BATTERY) else {
                        return VendorPollStatus::Sleeping(format!(
                            "{} headset powered off or sleeping",
                            model.name
                        ));
                    };
                    if slice_rog_cc_data(&bat, ROG_HEADSET_CMD_BATTERY).is_none() {
                        return VendorPollStatus::Sleeping(format!(
                            "{} headset powered off or sleeping",
                            model.name
                        ));
                    }
                    let chg = query_rog_cc_raw(dev, ROG_HEADSET_CMD_CHARGING);
                    parse_rog_cc_headset_battery(&bat, chg.as_deref())
                }
                AsusHeadsetProtocol::RogCetraSpeedNova => {
                    let Some(bat) = query_rog_cc_raw(dev, ROG_HEADSET_CMD_BATTERY) else {
                        return VendorPollStatus::Sleeping(format!(
                            "{} earbuds docked or sleeping",
                            model.name
                        ));
                    };
                    if slice_rog_cc_data(&bat, ROG_HEADSET_CMD_BATTERY).is_none() {
                        return VendorPollStatus::Sleeping(format!(
                            "{} earbuds docked or sleeping",
                            model.name
                        ));
                    }
                    let chg = query_rog_cc_raw(dev, ROG_HEADSET_CMD_CHARGING);
                    parse_rog_cetra_speednova(&bat, chg.as_deref())
                }
                AsusHeadsetProtocol::RogCetraOpen => {
                    let Some(bat) = query_rog_cc_raw(dev, ROG_CETRA_OPEN_CMD_BATTERY) else {
                        return VendorPollStatus::Sleeping(format!(
                            "{} earbuds docked or sleeping",
                            model.name
                        ));
                    };
                    parse_rog_cetra_open(&bat)
                }
                AsusHeadsetProtocol::RogStrixGo24 => unreachable!(),
            }
        }
        AsusHeadsetProtocol::RogStrixGo24 => {
            if !has_full_feature_report(dev) {
                return VendorPollStatus::NotApplicable;
            }
            query_rog_strix_go(dev)
        }
    };

    let serial = crate::device_serial_or_vid_pid(info);
    let id = format!("asus-rog:{:04x}:{serial}", info.product_id());
    let name = crate::clean_product_name(info).unwrap_or_else(|| model.name.to_string());
    match reading_to_device(
        id,
        name,
        model.category,
        ConnectionKind::UsbDongle,
        reading,
        now,
    ) {
        Some(device) => VendorPollStatus::Matched(vec![device]),
        None => VendorPollStatus::Sleeping(format!("{} powered off or sleeping", model.name)),
    }
}

/// Polls an ASUS ROG / TUF (`VID 0x0B05`) wireless mouse, keyboard, Omni/SpeedNova receiver,
/// or wireless headset/earbuds using strictly read-only HID queries.
pub fn poll_asus_rog_with_status(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    if info.vendor_id() != ASUS_VENDOR_ID {
        return VendorPollStatus::NotApplicable;
    }

    let pid = info.product_id();
    if matches!(pid, ASUS_OMNI_PID | ASUS_SPEEDNOVA_PID) {
        return poll_shared_receiver(dev, info, now);
    }
    if let Some(model) = find_asus_peripheral_model(pid) {
        return poll_standalone_peripheral(dev, info, model, now);
    }
    if let Some(headset) = find_asus_headset_model(pid) {
        return poll_asus_headset(dev, info, headset, now);
    }

    VendorPollStatus::NotApplicable
}

#[cfg(test)]
mod tests {
    use super::*;

    fn padded64(hex: &str) -> Vec<u8> {
        let mut out: Vec<u8> = hex
            .split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect();
        out.resize(64, 0);
        out
    }

    #[test]
    fn builds_get_prefixes_for_standalone_and_omni_channels() {
        assert_eq!(
            build_asus_get_prefix(0x00, ASUS_MOUSE_BATTERY),
            [0x00, 0x12, 0x07]
        );
        assert_eq!(
            build_asus_get_prefix(0x00, ASUS_KEYBOARD_BATTERY),
            [0x00, 0x12, 0x01]
        );
        assert_eq!(
            build_asus_get_prefix(OMNI_MOUSE_REPORT_ID, ASUS_MOUSE_BATTERY),
            [0x03, 0x12, 0x07]
        );
        assert_eq!(
            build_asus_get_prefix(OMNI_KEYBOARD_REPORT_ID, ASUS_KEYBOARD_BATTERY),
            [0x02, 0x12, 0x01]
        );
    }

    #[test]
    fn parses_mouse_percent_quarters_strix_carry_and_charging() {
        // Harpe II Ace on SpeedNova receiver: 53%, discharging
        let harpe = padded64("03 12 07 00 00 35 02 14 fd 0e 00 00");
        assert_eq!(
            parse_asus_mouse_response(&harpe, 0x03, MOUSE_PERCENT),
            Some(AsusReading::Online {
                percent: Some(53),
                charging: ChargingState::Discharging,
                voltage_mv: None,
                sub_batteries: Vec::new(),
            })
        );

        // Standalone receiver (no report ID): 46%, discharging
        let tx_mini = padded64("12 07 00 00 2e 02 14 d7 0e 00 00 01");
        assert_eq!(
            parse_asus_mouse_response(&tx_mini, 0x00, MOUSE_PERCENT),
            Some(AsusReading::Online {
                percent: Some(46),
                charging: ChargingState::Discharging,
                voltage_mv: None,
                sub_batteries: Vec::new(),
            })
        );

        // Mouse charging: 75%, byte 9 from echo = 1
        let charging = padded64("03 12 07 00 00 4b 04 14 00 00 01");
        assert_eq!(
            parse_asus_mouse_response(&charging, 0x03, MOUSE_PERCENT),
            Some(AsusReading::Online {
                percent: Some(75),
                charging: ChargingState::Charging,
                voltage_mv: None,
                sub_batteries: Vec::new(),
            })
        );

        // Older mouse in quarters: 3/4 -> 75%
        let quarters = padded64("12 07 00 00 03 02 01");
        assert_eq!(
            parse_asus_mouse_response(&quarters, 0x00, MOUSE_QUARTERS),
            Some(AsusReading::Online {
                percent: Some(75),
                charging: ChargingState::Discharging,
                voltage_mv: None,
                sub_batteries: Vec::new(),
            })
        );

        // Strix Carry: quarter at byte 6, AA cells ignore charging byte 9
        let carry = padded64("12 07 00 00 02 01 03 00 00 01");
        assert_eq!(
            parse_asus_mouse_response(&carry, 0x00, STRIX_CARRY_QUARTERS),
            Some(AsusReading::Online {
                percent: Some(75),
                charging: ChargingState::Discharging,
                voltage_mv: None,
                sub_batteries: Vec::new(),
            })
        );
    }

    #[test]
    fn treats_ff_aa_empty_and_zero_discharging_as_sleeping() {
        assert_eq!(
            parse_asus_mouse_response(&padded64("03 ff aa"), 0x03, MOUSE_PERCENT),
            Some(AsusReading::Sleeping)
        );
        assert_eq!(
            parse_asus_mouse_response(&padded64("ff aa"), 0x00, MOUSE_PERCENT),
            Some(AsusReading::Sleeping)
        );
        assert_eq!(
            parse_asus_mouse_response(&padded64("03 00 00 00"), 0x03, MOUSE_PERCENT),
            Some(AsusReading::Sleeping)
        );
        assert_eq!(
            parse_asus_mouse_response(&padded64("03 12 07 00 00 00 ff"), 0x03, MOUSE_PERCENT),
            Some(AsusReading::Sleeping)
        );
        // Unrelated reports and wrong report ID are ignored (None)
        assert_eq!(
            parse_asus_mouse_response(&padded64("02 12 07 00 00 35"), 0x03, MOUSE_PERCENT),
            None
        );
        assert_eq!(
            parse_asus_mouse_response(&padded64("03 05 01 00"), 0x03, MOUSE_PERCENT),
            None
        );
    }

    #[test]
    fn parses_azoth_and_falchion_keyboard_responses() {
        // ROG Azoth charging at 77%
        let azoth = padded64("12 01 00 00 00 4d 02 00 01 14");
        assert_eq!(
            parse_asus_keyboard_response(&azoth, 0x00, KEYBOARD_PERCENT_OFFSET),
            Some(AsusReading::Online {
                percent: Some(77),
                charging: ChargingState::Charging,
                voltage_mv: None,
                sub_batteries: Vec::new(),
            })
        );

        // Original ROG Falchion: 7/10 gauge at byte 5, real 70% (0x46) at byte 10
        let falchion = padded64("12 01 00 00 00 07 02 01 00 14 46");
        assert_eq!(
            parse_asus_keyboard_response(&falchion, 0x00, FALCHION_PERCENT_OFFSET),
            Some(AsusReading::Online {
                percent: Some(70),
                charging: ChargingState::Discharging,
                voltage_mv: None,
                sub_batteries: Vec::new(),
            })
        );

        // Falchion RX Low Profile on Omni channel 0x02: 66%, not charging
        let falchion_omni = padded64("02 12 01 00 00 00 42 02 01 00 14 42 27 0f");
        assert_eq!(
            parse_asus_keyboard_response(&falchion_omni, 0x02, FALCHION_PERCENT_OFFSET),
            Some(AsusReading::Online {
                percent: Some(66),
                charging: ChargingState::Discharging,
                voltage_mv: None,
                sub_batteries: Vec::new(),
            })
        );

        // Asleep keyboard via FF AA
        assert_eq!(
            parse_asus_keyboard_response(&padded64("02 ff aa"), 0x02, FALCHION_PERCENT_OFFSET),
            Some(AsusReading::Sleeping)
        );
    }

    #[test]
    fn parses_omni_pair_list_and_resolves_devices() {
        // Falchion RX Low Profile (0x1B06, ch 0x02) + Harpe Ace Mini (0x1B65, ch 0x03)
        let pairs = parse_omni_pairs(&padded64("01 a0 00 02 00 06 1b 02 04 65 1b 03 05"))
            .expect("should parse Omni pair list");
        assert_eq!(pairs, vec![(0x02, 0x1B06), (0x03, 0x1B65)]);
        assert_eq!(
            resolve_omni_mouse_from_pairs(&pairs),
            Some("ROG Harpe Ace Mini")
        );
        assert_eq!(
            resolve_omni_keyboard_from_pairs(&pairs),
            Some(("ROG Falchion RX Low Profile", FALCHION_PERCENT_OFFSET))
        );

        // Keyboard-only receiver leaves mouse channel unmapped
        let kb_only =
            parse_omni_pairs(&padded64("01 a0 00 01 00 ea 1c 02 04")).expect("kb-only pairs");
        assert_eq!(resolve_omni_mouse_from_pairs(&kb_only), None);
        assert_eq!(
            resolve_omni_keyboard_from_pairs(&kb_only),
            Some(("ROG Strix Morph 96 Wireless", KEYBOARD_PERCENT_OFFSET))
        );

        // Unknown mouse on channel 0x03 falls back to generic ROG mouse name
        let unknown_mouse =
            parse_omni_pairs(&padded64("01 a0 00 01 00 34 12 03 05")).expect("unknown mouse");
        assert_eq!(
            resolve_omni_mouse_from_pairs(&unknown_mouse),
            Some("ASUS ROG Mouse")
        );

        // Refusal returns None
        assert_eq!(parse_omni_pairs(&padded64("01 ff aa")), None);

        // SpeedNova naming + Windows instance extraction
        assert_eq!(
            speednova_mouse_name(Some("ROG SPEEDNOVA 8K RECEIVER")),
            "ROG Harpe II Ace"
        );
        assert_eq!(
            speednova_mouse_name(Some("ROG HARPE II EXTREME")),
            "ROG Harpe II Extreme Edition 20"
        );
        let p1 = r"\\?\hid#vid_0b05&pid_1ace&mi_02&col01#8&2a1b3c&0&0000#{4d1e55b2}";
        let p3 = r"\\?\hid#vid_0b05&pid_1ace&mi_02&col03#8&2a1b3c&0&0002#{4d1e55b2}";
        assert_eq!(receiver_instance_key(p1), "8&2a1b3c&0");
        assert_eq!(receiver_instance_key(p1), receiver_instance_key(p3));
    }

    #[test]
    fn parses_all_five_asus_rog_headsets_and_earbuds() {
        // Registry check for all 5 headset/earbud models
        assert_eq!(
            find_asus_headset_model(0x1B84).unwrap().name,
            "ASUS ROG Pelta"
        );
        assert_eq!(
            find_asus_headset_model(0x1AFA).unwrap().name,
            "ASUS ROG Delta II"
        );
        assert_eq!(
            find_asus_headset_model(0x1D41).unwrap().name,
            "ASUS ROG Delta II"
        );
        assert_eq!(
            find_asus_headset_model(0x1AD3).unwrap().category,
            DeviceCategory::Earbuds
        );
        assert_eq!(
            find_asus_headset_model(0x1CAC).unwrap().category,
            DeviceCategory::Earbuds
        );
        assert_eq!(
            find_asus_headset_model(0x18D6).unwrap().name,
            "ASUS ROG Strix Go 2.4"
        );

        // 1 & 2. ROG Pelta / ROG Delta II: 77%, charging
        let pelta_bat = padded64("cc 12 07 00 00 05 4d 14 01");
        let pelta_chg = padded64("cc 12 08 00 00 01 00 00 00");
        assert_eq!(
            parse_rog_cc_headset_battery(&pelta_bat, Some(&pelta_chg)),
            AsusReading::Online {
                percent: Some(77),
                charging: ChargingState::Charging,
                voltage_mv: None,
                sub_batteries: Vec::new(),
            }
        );
        assert_eq!(
            parse_rog_cc_headset_battery(&padded64("cc ff aa 00 00 00 00 00 00"), None),
            AsusReading::Sleeping
        );
        assert_eq!(
            parse_rog_cc_headset_battery(&padded64("cc 12 07 00 00 ff aa 00 00"), None),
            AsusReading::Sleeping
        );

        // 3. ROG Cetra True Wireless SpeedNova: L=80%, R=64%, Case=95%, right bud charging
        let cetra_sn_bat = padded64("cc 12 07 00 00 00 50 40 5f");
        let cetra_sn_chg = padded64("cc 12 08 00 00 02 00 00 00");
        let sn_reading = parse_rog_cetra_speednova(&cetra_sn_bat, Some(&cetra_sn_chg));
        assert_eq!(
            sn_reading,
            AsusReading::Online {
                percent: Some(64),
                charging: ChargingState::Charging,
                voltage_mv: None,
                sub_batteries: vec![
                    SubBattery {
                        label: "L".into(),
                        percent: 80,
                        charging: ChargingState::Discharging,
                    },
                    SubBattery {
                        label: "R".into(),
                        percent: 64,
                        charging: ChargingState::Charging,
                    },
                    SubBattery {
                        label: "Case".into(),
                        percent: 95,
                        charging: ChargingState::Unknown,
                    },
                ],
            }
        );

        // 4. ROG Cetra Open Wireless: L=99%, R=99%, Case=86%
        let cetra_open = padded64("cc 12 12 00 00 63 63 56 00");
        let open_reading = parse_rog_cetra_open(&cetra_open);
        assert_eq!(
            open_reading,
            AsusReading::Online {
                percent: Some(99),
                charging: ChargingState::Unknown,
                voltage_mv: None,
                sub_batteries: vec![
                    SubBattery {
                        label: "L".into(),
                        percent: 99,
                        charging: ChargingState::Unknown,
                    },
                    SubBattery {
                        label: "R".into(),
                        percent: 99,
                        charging: ChargingState::Unknown,
                    },
                    SubBattery {
                        label: "Case".into(),
                        percent: 86,
                        charging: ChargingState::Unknown,
                    },
                ],
            }
        );

        // 5. ROG Strix Go 2.4: 3831 mV -> 75%, discharging; 0x0A -> charging without percent
        let mut go_75 = vec![0u8; 64];
        go_75[0] = 0xFF;
        go_75[1] = 0x1B;
        go_75[9] = 0x03;
        go_75[11..13].copy_from_slice(&3831u16.to_le_bytes());
        assert_eq!(
            parse_rog_strix_go_feature(&go_75),
            AsusReading::Online {
                percent: Some(75),
                charging: ChargingState::Discharging,
                voltage_mv: Some(3831),
                sub_batteries: Vec::new(),
            }
        );

        let mut go_chg = go_75;
        go_chg[9] = 0x0A;
        go_chg[11..13].copy_from_slice(&3897u16.to_le_bytes());
        assert_eq!(
            parse_rog_strix_go_feature(&go_chg),
            AsusReading::Online {
                percent: None,
                charging: ChargingState::Charging,
                voltage_mv: Some(3897),
                sub_batteries: Vec::new(),
            }
        );
        assert_eq!(
            parse_rog_strix_go_feature(&padded64("ff ff aa")),
            AsusReading::Sleeping
        );
    }
}
