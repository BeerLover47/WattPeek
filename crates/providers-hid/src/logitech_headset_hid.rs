use crate::hid_report_battery::inspect_device_reports;
use crate::logitech_hidpp::{is_logitech_webcam, is_non_hidpp_logitech_pid, LOGITECH_VENDOR_ID};
use crate::VendorPollStatus;
use battmon_core::{ChargingState, ConnectionKind, DeviceCategory};
use hidapi::{DeviceInfo, HidDevice};
use std::time::Duration;

pub const ASTRO_LEGACY_VENDOR_ID: u16 = 0x9886;
pub const ASTRO_A50_GEN5_PID: u16 = 0x0B1C;
pub const ASTRO_A50_GEN4_PID: u16 = 0x002C;
pub const LOGITECH_G930_PID: u16 = 0x0A1F;

pub const CENTURION_USAGE_PAGE: u16 = 0xFFA0;
pub const ASTRO_USAGE_PAGE: u16 = 0xFF32;
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub const ASTRO_USAGE_ID: u16 = 0x0074;
pub const G930_USAGE_PAGE: u16 = 0xFF00;
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub const G930_USAGE_ID: u16 = 0x0001;

const FRAME_SIZE: usize = 64;

// ---- Centurion protocol constants ----

/// Legacy Centurion report prefix (G PRO X 2 LIGHTSPEED).
pub const CENTURION_PREFIX_LEGACY: &[u8] = &[0x51];
/// Addressed Centurion report prefix (G522, G325, G PRO X 3, ASTRO A20 X).
pub const CENTURION_PREFIX_ADDRESSED: &[u8] = &[0x50, 0x23];

/// Software ID echoed in replies (avoids HeadsetControl `0x01`, Solaar `0x0B`, G HUB `0x0A`/`0x0C`).
pub const CENTURION_SOFTWARE_ID: u8 = 0x06;
const CENTURION_ROOT_INDEX: u8 = 0x00;
const CENTURION_FN_GET_FEATURE: u8 = 0x00;
const CENTURION_FN_GET_BATTERY: u8 = 0x00;
const CENTURION_FN_GET_NAME_LEN: u8 = 0x00;
const CENTURION_FN_GET_NAME_CHUNK: u8 = 0x10;
const CENTURION_BRIDGE_SEND: u8 = 0x10;

pub const CENTURION_FEATURE_BRIDGE: u16 = 0x0003;
pub const CENTURION_FEATURE_DEVICE_NAME: u16 = 0x0101;
pub const CENTURION_FEATURE_BATTERY: u16 = 0x0104;

const CENTURION_READ_TIMEOUT_MS: i32 = 220;
const CENTURION_MAX_READS: usize = 16;

// ---- ASTRO A50 Gen 5 constants ----

const A50_GEN5_REPORT_ID: u8 = 0x02;
const A50_GEN5_MARKER: u8 = 0x0C;
const A50_GEN5_CMD_BATTERY: u8 = 0x06;
const A50_GEN5_HANDLE_BATTERY: u8 = 0x0C;
#[cfg(target_os = "linux")]
const A50_GEN5_INTERFACE: i32 = 8;

// ---- ASTRO A50 Gen 4 constants ----

const A50_GEN4_REPORT_ID: u8 = 0x02;
const A50_GEN4_STATUS_OK: u8 = 0x02;
const A50_GEN4_CMD_LINK: u8 = 0x54;
const A50_GEN4_CMD_BATTERY: u8 = 0x7C;
const A50_GEN4_LINK_BIT: u8 = 0x02;
#[cfg(target_os = "linux")]
const A50_GEN4_INTERFACE: i32 = 6;

// ---- Logitech G930 constants ----

const G930_REPORT_ID: u8 = 0xFF;
const G930_BATTERY_MIN: u8 = 44;
const G930_BATTERY_MAX: u8 = 91;
const G930_BATTERY_MAX_VALID: u8 = 120;

/// Known Logitech Centurion headset model metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CenturionModel {
    pub pid: u16,
    pub name: &'static str,
    pub prefix: &'static [u8],
    pub bridged: bool,
    pub connection: ConnectionKind,
}

pub const CENTURION_MODELS: &[CenturionModel] = &[
    CenturionModel {
        pid: 0x0AF7,
        name: "Logitech G PRO X 2 LIGHTSPEED",
        prefix: CENTURION_PREFIX_LEGACY,
        bridged: true,
        connection: ConnectionKind::UsbDongle,
    },
    CenturionModel {
        pid: 0x0B18,
        name: "Logitech G522 LIGHTSPEED",
        prefix: CENTURION_PREFIX_ADDRESSED,
        bridged: true,
        connection: ConnectionKind::UsbDongle,
    },
    CenturionModel {
        pid: 0x0B21,
        name: "Logitech G325 LIGHTSPEED",
        prefix: CENTURION_PREFIX_ADDRESSED,
        bridged: true,
        connection: ConnectionKind::UsbDongle,
    },
    CenturionModel {
        pid: 0x0B45,
        name: "Logitech G PRO X 3 LIGHTSPEED",
        prefix: CENTURION_PREFIX_ADDRESSED,
        bridged: true,
        connection: ConnectionKind::UsbDongle,
    },
    CenturionModel {
        pid: 0x0B35,
        name: "Logitech ASTRO A20 X",
        prefix: CENTURION_PREFIX_ADDRESSED,
        bridged: true,
        connection: ConnectionKind::UsbDongle,
    },
    CenturionModel {
        pid: 0x0B2E,
        name: "Logitech ASTRO A20 X",
        prefix: CENTURION_PREFIX_ADDRESSED,
        bridged: false,
        connection: ConnectionKind::WiredUsb,
    },
];

pub fn find_centurion_model(vid: u16, pid: u16) -> Option<&'static CenturionModel> {
    if vid != LOGITECH_VENDOR_ID {
        return None;
    }
    CENTURION_MODELS.iter().find(|m| m.pid == pid)
}

/// Parsed Centurion reply classification for a single incoming frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CenturionReply {
    Data(Vec<u8>),
    Refused,
    Gone,
    Other,
}

/// Parsed reading for any non-HID++ Logitech/ASTRO headset protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadsetBatteryReading {
    Online {
        percent: u8,
        charging: ChargingState,
    },
    Sleeping,
}

// ---------------------------------------------------------------------------
// Protocol 1: Logitech Centurion (CPL)
// ---------------------------------------------------------------------------

pub fn build_centurion_frame(prefix: &[u8], payload: &[u8]) -> [u8; FRAME_SIZE] {
    let mut frame = [0u8; FRAME_SIZE];
    let header_len = prefix.len() + 2;
    if header_len >= FRAME_SIZE {
        return frame;
    }
    let max_payload = FRAME_SIZE - header_len;
    let take = payload.len().min(max_payload);
    frame[..prefix.len()].copy_from_slice(prefix);
    frame[prefix.len()] = (take + 1) as u8;
    frame[prefix.len() + 1] = 0x00; // flags = 0x00 (single-frame message)
    frame[header_len..header_len + take].copy_from_slice(&payload[..take]);
    frame
}

pub fn build_centurion_direct_request(
    prefix: &[u8],
    feature: u8,
    function: u8,
    params: &[u8],
) -> [u8; FRAME_SIZE] {
    let mut payload = Vec::with_capacity(2 + params.len());
    payload.push(feature);
    payload.push(function | CENTURION_SOFTWARE_ID);
    payload.extend_from_slice(params);
    build_centurion_frame(prefix, &payload)
}

pub fn build_centurion_bridged_request(
    prefix: &[u8],
    bridge: u8,
    feature: u8,
    function: u8,
    params: &[u8],
) -> [u8; FRAME_SIZE] {
    let size = (params.len() + 3) as u8;
    let mut payload = Vec::with_capacity(7 + params.len());
    payload.push(bridge);
    payload.push(CENTURION_BRIDGE_SEND | CENTURION_SOFTWARE_ID);
    payload.push(0x00);
    payload.push(size);
    payload.push(0x00);
    payload.push(feature);
    payload.push(function | CENTURION_SOFTWARE_ID);
    payload.extend_from_slice(params);
    build_centurion_frame(prefix, &payload)
}

pub fn extract_centurion_payload<'a>(prefix: &[u8], report: &'a [u8]) -> Option<&'a [u8]> {
    match report.strip_prefix(prefix)? {
        [length, 0x00, rest @ ..] if *length >= 2 => rest.get(..usize::from(*length) - 1),
        _ => None,
    }
}

pub fn parse_centurion_direct_reply(payload: &[u8], feature: u8, function: u8) -> CenturionReply {
    let echo = function | CENTURION_SOFTWARE_ID;
    match payload {
        [0xFF, f, e, ..] if *f == feature && *e == echo => CenturionReply::Refused,
        [f, e, params @ ..] if *f == feature && *e == echo => CenturionReply::Data(params.to_vec()),
        _ => CenturionReply::Other,
    }
}

pub fn parse_centurion_bridged_reply(
    payload: &[u8],
    bridge: u8,
    feature: u8,
    function: u8,
) -> CenturionReply {
    let echo = function | CENTURION_SOFTWARE_ID;
    match payload {
        // Receiver refuses to forward through bridge (headset powered off / disconnected)
        [0xFF, b, e, ..]
            if *b == bridge && *e == (CENTURION_BRIDGE_SEND | CENTURION_SOFTWARE_ID) =>
        {
            CenturionReply::Gone
        }
        // Bridge disconnect event: [bridge, 0x00, 0x00, 0x00]
        [b, 0x00, 0x00, 0x00, ..] if *b == bridge => CenturionReply::Gone,
        // Bridged sub-message from child device 0
        [b, CENTURION_BRIDGE_SEND, 0x00, size, rest @ ..] if *b == bridge => {
            match rest.get(..usize::from(*size)) {
                Some([0x00, 0xFF, f, e, ..]) if *f == feature && *e == echo => {
                    CenturionReply::Refused
                }
                Some([0x00, f, e, params @ ..]) if *f == feature && *e == echo => {
                    CenturionReply::Data(params.to_vec())
                }
                _ => CenturionReply::Other,
            }
        }
        _ => CenturionReply::Other,
    }
}

pub fn parse_centurion_feature_index(params: &[u8]) -> Option<u8> {
    match params {
        [index, _, _, ..] if *index != 0 => Some(*index),
        _ => None,
    }
}

pub fn parse_centurion_battery(params: &[u8]) -> Option<(u8, ChargingState)> {
    let [percent, _, charge_state, ..] = params else {
        return None;
    };
    if *percent > 100 {
        return None;
    }
    let charging = match *charge_state {
        0 => ChargingState::Discharging,
        1 | 2 => ChargingState::Charging,
        3 => ChargingState::Full,
        _ => ChargingState::Unknown,
    };
    Some((*percent, charging))
}

fn sanitize_utf8_name(bytes: &[u8]) -> Option<String> {
    let trimmed = match bytes.iter().position(|&b| b == 0) {
        Some(pos) => &bytes[..pos],
        None => bytes,
    };
    let text = std::str::from_utf8(trimmed).ok()?;
    let cleaned = text.trim();
    if cleaned.len() < 2 || cleaned.chars().any(|c| c.is_control()) {
        return None;
    }
    Some(cleaned.to_string())
}

fn centurion_exchange(
    dev: &HidDevice,
    prefix: &[u8],
    request: &[u8; FRAME_SIZE],
    classify: impl Fn(&[u8]) -> CenturionReply,
) -> CenturionReply {
    if dev.write(request).is_err() {
        return CenturionReply::Gone;
    }
    let mut buf = [0u8; 128];
    for _ in 0..CENTURION_MAX_READS {
        let Ok(n) = dev.read_timeout(&mut buf, CENTURION_READ_TIMEOUT_MS) else {
            break;
        };
        if n == 0 {
            break;
        }
        if let Some(payload) = extract_centurion_payload(prefix, &buf[..n]) {
            let reply = classify(payload);
            if reply != CenturionReply::Other {
                return reply;
            }
        }
    }
    CenturionReply::Gone
}

fn centurion_ask_direct(
    dev: &HidDevice,
    prefix: &[u8],
    feature: u8,
    function: u8,
    params: &[u8],
) -> CenturionReply {
    let req = build_centurion_direct_request(prefix, feature, function, params);
    centurion_exchange(dev, prefix, &req, |p| {
        parse_centurion_direct_reply(p, feature, function)
    })
}

fn centurion_ask_bridged(
    dev: &HidDevice,
    prefix: &[u8],
    bridge: u8,
    feature: u8,
    function: u8,
    params: &[u8],
) -> CenturionReply {
    let req = build_centurion_bridged_request(prefix, bridge, feature, function, params);
    centurion_exchange(dev, prefix, &req, |p| {
        parse_centurion_bridged_reply(p, bridge, feature, function)
    })
}

fn centurion_query_name(dev: &HidDevice, prefix: &[u8], bridge: Option<u8>) -> Option<String> {
    let ask = |feature: u8, function: u8, params: &[u8]| match bridge {
        Some(b) => centurion_ask_bridged(dev, prefix, b, feature, function, params),
        None => centurion_ask_direct(dev, prefix, feature, function, params),
    };

    let CenturionReply::Data(found) = ask(
        CENTURION_ROOT_INDEX,
        CENTURION_FN_GET_FEATURE,
        &CENTURION_FEATURE_DEVICE_NAME.to_be_bytes(),
    ) else {
        return None;
    };
    let name_idx = parse_centurion_feature_index(&found)?;

    let CenturionReply::Data(first) = ask(name_idx, CENTURION_FN_GET_NAME_LEN, &[]) else {
        return None;
    };
    if first.is_empty() {
        return None;
    }

    // Some firmware returns the UTF-8 string directly in function 0; otherwise byte 0 is the
    // string length and function 0x10 reads chunks at byte offsets (like HID++ 0x0005).
    if first.len() >= 3 && first[0].is_ascii_graphic() {
        if let Some(direct_name) = sanitize_utf8_name(&first) {
            return Some(direct_name);
        }
    }

    let total_len = usize::from(first[0]).min(64);
    if total_len == 0 {
        return None;
    }
    let mut name_bytes = Vec::with_capacity(total_len);
    for _ in 0..8 {
        if name_bytes.len() >= total_len {
            break;
        }
        let offset = name_bytes.len() as u8;
        let CenturionReply::Data(chunk) = ask(name_idx, CENTURION_FN_GET_NAME_CHUNK, &[offset])
        else {
            break;
        };
        if chunk.is_empty() {
            break;
        }
        let take = (total_len - name_bytes.len()).min(chunk.len());
        name_bytes.extend_from_slice(&chunk[..take]);
    }
    sanitize_utf8_name(&name_bytes)
}

enum CenturionQueryOutcome {
    Online {
        percent: u8,
        charging: ChargingState,
        connection: ConnectionKind,
        name: Option<String>,
    },
    Sleeping(String),
    NoResponse,
    Unsupported(String),
}

fn query_centurion_with_prefix(
    dev: &HidDevice,
    prefix: &[u8],
    known_bridged: Option<bool>,
    query_name: bool,
) -> CenturionQueryOutcome {
    let bridge = match known_bridged {
        Some(false) => None,
        Some(true) => match centurion_ask_direct(
            dev,
            prefix,
            CENTURION_ROOT_INDEX,
            CENTURION_FN_GET_FEATURE,
            &CENTURION_FEATURE_BRIDGE.to_be_bytes(),
        ) {
            CenturionReply::Data(found) => match parse_centurion_feature_index(&found) {
                Some(idx) => Some(idx),
                None => {
                    return CenturionQueryOutcome::Unsupported(
                        "Centurion receiver reported no bridge feature (0x0003)".into(),
                    );
                }
            },
            CenturionReply::Refused => {
                return CenturionQueryOutcome::Unsupported(
                    "Centurion receiver refused bridge feature lookup".into(),
                );
            }
            CenturionReply::Gone | CenturionReply::Other => {
                return CenturionQueryOutcome::NoResponse;
            }
        },
        None => match centurion_ask_direct(
            dev,
            prefix,
            CENTURION_ROOT_INDEX,
            CENTURION_FN_GET_FEATURE,
            &CENTURION_FEATURE_BRIDGE.to_be_bytes(),
        ) {
            CenturionReply::Data(found) => parse_centurion_feature_index(&found),
            CenturionReply::Refused => None,
            CenturionReply::Gone | CenturionReply::Other => {
                return CenturionQueryOutcome::NoResponse;
            }
        },
    };

    let (connection, bat_lookup) = match bridge {
        Some(b) => (
            ConnectionKind::UsbDongle,
            centurion_ask_bridged(
                dev,
                prefix,
                b,
                CENTURION_ROOT_INDEX,
                CENTURION_FN_GET_FEATURE,
                &CENTURION_FEATURE_BATTERY.to_be_bytes(),
            ),
        ),
        None => (
            ConnectionKind::WiredUsb,
            centurion_ask_direct(
                dev,
                prefix,
                CENTURION_ROOT_INDEX,
                CENTURION_FN_GET_FEATURE,
                &CENTURION_FEATURE_BATTERY.to_be_bytes(),
            ),
        ),
    };

    let bat_idx = match bat_lookup {
        CenturionReply::Data(found) => match parse_centurion_feature_index(&found) {
            Some(idx) => idx,
            None => {
                return CenturionQueryOutcome::Unsupported(
                    "Centurion device does not expose battery feature 0x0104".into(),
                );
            }
        },
        CenturionReply::Refused => {
            return CenturionQueryOutcome::Unsupported(
                "Centurion device refused battery feature 0x0104 lookup".into(),
            );
        }
        CenturionReply::Gone | CenturionReply::Other => {
            return CenturionQueryOutcome::Sleeping(
                "Logitech Centurion headset powered off or sleeping".into(),
            );
        }
    };

    let bat_reply = match bridge {
        Some(b) => centurion_ask_bridged(dev, prefix, b, bat_idx, CENTURION_FN_GET_BATTERY, &[]),
        None => centurion_ask_direct(dev, prefix, bat_idx, CENTURION_FN_GET_BATTERY, &[]),
    };

    match bat_reply {
        CenturionReply::Data(params) => match parse_centurion_battery(&params) {
            Some((percent, charging)) => {
                let name = if query_name {
                    centurion_query_name(dev, prefix, bridge)
                } else {
                    None
                };
                CenturionQueryOutcome::Online {
                    percent,
                    charging,
                    connection,
                    name,
                }
            }
            None => CenturionQueryOutcome::Unsupported(
                "Centurion battery reply contained invalid percentage".into(),
            ),
        },
        CenturionReply::Refused => CenturionQueryOutcome::Unsupported(
            "Centurion device refused battery level query".into(),
        ),
        CenturionReply::Gone | CenturionReply::Other => CenturionQueryOutcome::Sleeping(
            "Logitech Centurion headset stopped responding during battery read".into(),
        ),
    }
}

pub fn matches_centurion_interface(vid: u16, pid: u16, usage_page: u16, usage: u16) -> bool {
    if vid != LOGITECH_VENDOR_ID || is_logitech_webcam(pid) || is_non_hidpp_logitech_pid(pid) {
        return false;
    }
    let is_known = find_centurion_model(vid, pid).is_some();
    #[cfg(target_os = "linux")]
    {
        let _ = usage;
        usage_page == CENTURION_USAGE_PAGE || (is_known && usage_page == 0)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = is_known;
        usage_page == CENTURION_USAGE_PAGE && (usage == 0x0001 || usage == 0)
    }
}

fn poll_centurion(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    let vid = info.vendor_id();
    let pid = info.product_id();
    if !matches_centurion_interface(vid, pid, info.usage_page(), info.usage()) {
        return VendorPollStatus::NotApplicable;
    }

    let known = find_centurion_model(vid, pid);
    let desc = inspect_device_reports(dev);

    // Build candidate prefixes (known models use their exact prefix; unknown 0xFFA0 devices
    // inspect their report descriptor to avoid probing non-Centurion interfaces).
    let mut prefixes: Vec<&'static [u8]> = Vec::new();
    if let Some(model) = known {
        if let Some(ref d) = desc {
            let expected_id = model.prefix[0];
            if !d.output_bytes.is_empty() && !d.has_output_id(expected_id) {
                return VendorPollStatus::NotApplicable;
            }
        }
        prefixes.push(model.prefix);
    } else if let Some(ref d) = desc {
        if d.has_output_id(0x51) {
            prefixes.push(CENTURION_PREFIX_LEGACY);
        }
        if d.has_output_id(0x50) {
            prefixes.push(CENTURION_PREFIX_ADDRESSED);
        }
        if prefixes.is_empty() {
            if !d.output_bytes.is_empty() {
                return VendorPollStatus::NotApplicable;
            }
            prefixes.push(CENTURION_PREFIX_LEGACY);
            prefixes.push(CENTURION_PREFIX_ADDRESSED);
        }
    } else {
        prefixes.push(CENTURION_PREFIX_LEGACY);
        prefixes.push(CENTURION_PREFIX_ADDRESSED);
    }

    let mut last_sleeping: Option<String> = None;
    let mut last_unsupported: Option<String> = None;

    for prefix in prefixes {
        match query_centurion_with_prefix(dev, prefix, known.map(|m| m.bridged), known.is_none()) {
            CenturionQueryOutcome::Online {
                percent,
                charging,
                connection,
                name,
            } => {
                let raw_name = known
                    .map(|m| m.name.to_string())
                    .or(name)
                    .or_else(|| crate::clean_product_name(info))
                    .unwrap_or_else(|| format!("Logitech Headset ({pid:04x})"));
                let final_conn = known.map(|m| m.connection).unwrap_or(connection);
                let device = crate::build_hid_device(
                    format!(
                        "logitech-centurion:{}",
                        crate::device_serial_or_vid_pid(info)
                    ),
                    Some(raw_name),
                    DeviceCategory::Headphones,
                    final_conn,
                    percent,
                    charging,
                    None,
                    "hid-logitech-centurion",
                    now,
                );
                return VendorPollStatus::Matched(vec![device]);
            }
            CenturionQueryOutcome::Sleeping(msg) => {
                last_sleeping = Some(msg);
            }
            CenturionQueryOutcome::Unsupported(msg) => {
                last_unsupported = Some(msg);
            }
            CenturionQueryOutcome::NoResponse => {}
        }
    }

    if let Some(msg) = last_sleeping {
        return VendorPollStatus::Sleeping(msg);
    }
    if let Some(msg) = last_unsupported {
        return VendorPollStatus::Unmatched(msg);
    }
    if let Some(model) = known {
        return VendorPollStatus::Sleeping(format!("{} did not respond", model.name));
    }
    VendorPollStatus::NotApplicable
}

// ---------------------------------------------------------------------------
// Protocol 2: Logitech ASTRO A50 Gen 5 (046D:0B1C, UP 0xFF32, U 0x0074, iface 8)
// ---------------------------------------------------------------------------

pub fn matches_astro_a50_gen5_interface(
    vid: u16,
    pid: u16,
    usage_page: u16,
    usage: u16,
    interface_number: i32,
) -> bool {
    if vid != LOGITECH_VENDOR_ID || pid != ASTRO_A50_GEN5_PID {
        return false;
    }
    #[cfg(target_os = "linux")]
    {
        let _ = usage;
        (usage_page == ASTRO_USAGE_PAGE || usage_page == 0)
            && (interface_number == A50_GEN5_INTERFACE || interface_number < 0)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = interface_number;
        usage_page == ASTRO_USAGE_PAGE && (usage == ASTRO_USAGE_ID || usage == 0)
    }
}

pub fn build_astro_a50_gen5_battery_request() -> [u8; FRAME_SIZE] {
    let mut pkt = [0u8; FRAME_SIZE];
    pkt[0] = A50_GEN5_REPORT_ID;
    pkt[1] = A50_GEN5_MARKER;
    pkt[2] = 0x03;
    pkt[3] = 0x00;
    pkt[4] = A50_GEN5_CMD_BATTERY;
    pkt[5] = A50_GEN5_HANDLE_BATTERY;
    pkt
}

pub fn parse_astro_a50_gen5_battery_reply(buf: &[u8]) -> Option<(u8, ChargingState)> {
    if buf.len() < 9
        || buf[0] != A50_GEN5_REPORT_ID
        || buf[1] != A50_GEN5_MARKER
        || buf[4] != A50_GEN5_CMD_BATTERY
        || buf[2] < 6
    {
        return None;
    }
    let percent = buf[6];
    if percent > 100 {
        return None;
    }
    let charging = if buf[8] != 0 {
        ChargingState::Charging
    } else {
        ChargingState::Discharging
    };
    Some((percent, charging))
}

fn poll_astro_a50_gen5(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    if !matches_astro_a50_gen5_interface(
        info.vendor_id(),
        info.product_id(),
        info.usage_page(),
        info.usage(),
        info.interface_number(),
    ) {
        return VendorPollStatus::NotApplicable;
    }

    let req = build_astro_a50_gen5_battery_request();
    let Some((percent, charging)) = crate::write_and_read_matching(
        dev,
        &req[..6],
        FRAME_SIZE,
        220,
        8,
        parse_astro_a50_gen5_battery_reply,
    ) else {
        return VendorPollStatus::Sleeping(
            "Logitech ASTRO A50 Gen 5 did not respond to battery query".into(),
        );
    };

    let raw_name =
        crate::clean_product_name(info).unwrap_or_else(|| "Logitech ASTRO A50 Gen 5".into());
    let device = crate::build_hid_device(
        format!(
            "logitech-astro-a50g5:{}",
            crate::device_serial_or_vid_pid(info)
        ),
        Some(raw_name),
        DeviceCategory::Headphones,
        ConnectionKind::UsbDongle,
        percent,
        charging,
        None,
        "hid-logitech-astro-a50",
        now,
    );
    VendorPollStatus::Matched(vec![device])
}

// ---------------------------------------------------------------------------
// Protocol 3: Logitech ASTRO A50 Gen 4 (9886:002C, UP 0xFF32, U 0x0074, iface 6)
// ---------------------------------------------------------------------------

pub fn matches_astro_a50_gen4_interface(
    vid: u16,
    pid: u16,
    usage_page: u16,
    usage: u16,
    interface_number: i32,
) -> bool {
    if vid != ASTRO_LEGACY_VENDOR_ID || pid != ASTRO_A50_GEN4_PID {
        return false;
    }
    #[cfg(target_os = "linux")]
    {
        let _ = usage;
        (usage_page == ASTRO_USAGE_PAGE || usage_page == 0)
            && (interface_number == A50_GEN4_INTERFACE || interface_number < 0)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = interface_number;
        usage_page == ASTRO_USAGE_PAGE && (usage == ASTRO_USAGE_ID || usage == 0)
    }
}

pub fn build_astro_a50_gen4_request(cmd: u8) -> [u8; FRAME_SIZE] {
    let mut pkt = [0u8; FRAME_SIZE];
    pkt[0] = A50_GEN4_REPORT_ID;
    pkt[1] = cmd;
    pkt
}

pub fn parse_astro_a50_gen4_link_reply(buf: &[u8]) -> Option<bool> {
    if buf.len() < 4 || buf[0] != A50_GEN4_REPORT_ID || buf[1] != A50_GEN4_STATUS_OK {
        return None;
    }
    Some((buf[3] & A50_GEN4_LINK_BIT) != 0)
}

pub fn parse_astro_a50_gen4_battery_reply(buf: &[u8]) -> Option<(u8, ChargingState)> {
    if buf.len() < 4 || buf[0] != A50_GEN4_REPORT_ID || buf[1] != A50_GEN4_STATUS_OK {
        return None;
    }
    let raw = buf[3];
    let percent = raw & 0x7F;
    if percent > 100 {
        return None;
    }
    let charging = if (raw & 0x80) != 0 {
        ChargingState::Charging
    } else {
        ChargingState::Discharging
    };
    Some((percent, charging))
}

fn poll_astro_a50_gen4(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    if !matches_astro_a50_gen4_interface(
        info.vendor_id(),
        info.product_id(),
        info.usage_page(),
        info.usage(),
        info.interface_number(),
    ) {
        return VendorPollStatus::NotApplicable;
    }

    let link_req = build_astro_a50_gen4_request(A50_GEN4_CMD_LINK);
    let Some(linked) = crate::write_and_read_matching(
        dev,
        &link_req[..2],
        FRAME_SIZE,
        250,
        4,
        parse_astro_a50_gen4_link_reply,
    ) else {
        return VendorPollStatus::Sleeping(
            "ASTRO A50 Gen 4 base station did not respond to link query".into(),
        );
    };

    if !linked {
        return VendorPollStatus::Sleeping(
            "ASTRO A50 Gen 4 headset is not linked to base station".into(),
        );
    }

    let Some((percent, charging)) = crate::write_and_read_matching(
        dev,
        &[A50_GEN4_REPORT_ID, A50_GEN4_CMD_BATTERY],
        FRAME_SIZE,
        250,
        4,
        parse_astro_a50_gen4_battery_reply,
    ) else {
        return VendorPollStatus::Sleeping(
            "ASTRO A50 Gen 4 base station did not respond to battery query".into(),
        );
    };

    let raw_name =
        crate::clean_product_name(info).unwrap_or_else(|| "Logitech ASTRO A50 Gen 4".into());
    let device = crate::build_hid_device(
        format!(
            "logitech-astro-a50g4:{}",
            crate::device_serial_or_vid_pid(info)
        ),
        Some(raw_name),
        DeviceCategory::Headphones,
        ConnectionKind::UsbDongle,
        percent,
        charging,
        None,
        "hid-logitech-astro-a50",
        now,
    );
    VendorPollStatus::Matched(vec![device])
}

// ---------------------------------------------------------------------------
// Protocol 4: Logitech G930 (046D:0A1F, UP 0xFF00, U 0x0001)
// ---------------------------------------------------------------------------

pub fn matches_g930_interface(vid: u16, pid: u16, usage_page: u16, usage: u16) -> bool {
    if vid != LOGITECH_VENDOR_ID || pid != LOGITECH_G930_PID {
        return false;
    }
    #[cfg(target_os = "linux")]
    {
        let _ = usage;
        usage_page == G930_USAGE_PAGE || usage_page == 0
    }
    #[cfg(not(target_os = "linux"))]
    {
        usage_page == G930_USAGE_PAGE && (usage == G930_USAGE_ID || usage == 0)
    }
}

pub fn build_g930_battery_feature_request() -> [u8; FRAME_SIZE] {
    let mut pkt = [0u8; FRAME_SIZE];
    let prefix: [u8; 11] = [
        G930_REPORT_ID,
        0x09,
        0x00,
        0xFD,
        0xF4,
        0x10,
        0x05,
        0xB1,
        0xBF,
        0xA0,
        0x04,
    ];
    pkt[..prefix.len()].copy_from_slice(&prefix);
    pkt
}

pub fn parse_g930_battery_reply(buf: &[u8]) -> Option<HeadsetBatteryReading> {
    if buf.len() < 14 {
        return None;
    }
    let raw = buf[13];
    if !(G930_BATTERY_MIN..=G930_BATTERY_MAX_VALID).contains(&raw) {
        return Some(HeadsetBatteryReading::Sleeping);
    }
    let clamped = raw.clamp(G930_BATTERY_MIN, G930_BATTERY_MAX);
    let span = u32::from(G930_BATTERY_MAX - G930_BATTERY_MIN);
    let percent = ((u32::from(clamped - G930_BATTERY_MIN) * 100 + span / 2) / span) as u8;
    Some(HeadsetBatteryReading::Online {
        percent: percent.min(100),
        charging: ChargingState::Unknown,
    })
}

fn poll_g930(dev: &HidDevice, info: &DeviceInfo, now: u64) -> VendorPollStatus {
    if !matches_g930_interface(
        info.vendor_id(),
        info.product_id(),
        info.usage_page(),
        info.usage(),
    ) {
        return VendorPollStatus::NotApplicable;
    }

    let req = build_g930_battery_feature_request();
    if dev.send_feature_report(&req).is_err() {
        return VendorPollStatus::Unmatched("Logitech G930 feature report send failed".into());
    }

    let mut resp = [0u8; FRAME_SIZE];
    let mut last_len = 0usize;
    for attempt in 0..3 {
        resp = [0u8; FRAME_SIZE];
        resp[0] = G930_REPORT_ID;
        match dev.get_feature_report(&mut resp) {
            Ok(n) => last_len = n,
            Err(_) => {
                return VendorPollStatus::Sleeping(
                    "Logitech G930 did not respond to feature report read".into(),
                );
            }
        }
        if attempt < 2 {
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    match parse_g930_battery_reply(&resp[..last_len]) {
        Some(HeadsetBatteryReading::Online { percent, charging }) => {
            let raw_name =
                crate::clean_product_name(info).unwrap_or_else(|| "Logitech G930".into());
            let device = crate::build_hid_device(
                format!("logitech-g930:{}", crate::device_serial_or_vid_pid(info)),
                Some(raw_name),
                DeviceCategory::Headphones,
                ConnectionKind::UsbDongle,
                percent,
                charging,
                None,
                "hid-logitech-g930",
                now,
            );
            VendorPollStatus::Matched(vec![device])
        }
        Some(HeadsetBatteryReading::Sleeping) => {
            VendorPollStatus::Sleeping("Logitech G930 headset powered off or sleeping".into())
        }
        None => VendorPollStatus::Unmatched("Logitech G930 feature report too short".into()),
    }
}

// ---------------------------------------------------------------------------
// Unified entry point for all non-HID++ Logitech / ASTRO headsets
// ---------------------------------------------------------------------------

pub fn poll_logitech_headset_with_status(
    dev: &HidDevice,
    info: &DeviceInfo,
    now: u64,
) -> VendorPollStatus {
    match (info.vendor_id(), info.product_id()) {
        (LOGITECH_VENDOR_ID, ASTRO_A50_GEN5_PID) => poll_astro_a50_gen5(dev, info, now),
        (ASTRO_LEGACY_VENDOR_ID, ASTRO_A50_GEN4_PID) => poll_astro_a50_gen4(dev, info, now),
        (LOGITECH_VENDOR_ID, LOGITECH_G930_PID) => poll_g930(dev, info, now),
        (LOGITECH_VENDOR_ID, _) => poll_centurion(dev, info, now),
        _ => VendorPollStatus::NotApplicable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_centurion_report(prefix: &[u8], payload: &[u8]) -> [u8; FRAME_SIZE] {
        build_centurion_frame(prefix, payload)
    }

    #[test]
    fn centurion_builds_exact_direct_and_bridged_frames() {
        let req_prox2 = build_centurion_direct_request(
            CENTURION_PREFIX_LEGACY,
            CENTURION_ROOT_INDEX,
            CENTURION_FN_GET_FEATURE,
            &CENTURION_FEATURE_BRIDGE.to_be_bytes(),
        );
        assert_eq!(req_prox2[..7], [0x51, 0x05, 0x00, 0x00, 0x06, 0x00, 0x03]);

        let req_addr = build_centurion_direct_request(
            CENTURION_PREFIX_ADDRESSED,
            CENTURION_ROOT_INDEX,
            CENTURION_FN_GET_FEATURE,
            &CENTURION_FEATURE_BRIDGE.to_be_bytes(),
        );
        assert_eq!(
            req_addr[..8],
            [0x50, 0x23, 0x05, 0x00, 0x00, 0x06, 0x00, 0x03]
        );

        let bridged_prox2 = build_centurion_bridged_request(
            CENTURION_PREFIX_LEGACY,
            0x03,
            CENTURION_ROOT_INDEX,
            CENTURION_FN_GET_FEATURE,
            &CENTURION_FEATURE_BATTERY.to_be_bytes(),
        );
        assert_eq!(
            bridged_prox2[..12],
            [0x51, 0x0A, 0x00, 0x03, 0x16, 0x00, 0x05, 0x00, 0x00, 0x06, 0x01, 0x04]
        );

        let bridged_g522 = build_centurion_bridged_request(
            CENTURION_PREFIX_ADDRESSED,
            0x03,
            0x02,
            CENTURION_FN_GET_BATTERY,
            &[],
        );
        assert_eq!(
            bridged_g522[..11],
            [0x50, 0x23, 0x08, 0x00, 0x03, 0x16, 0x00, 0x03, 0x00, 0x02, 0x06]
        );
    }

    #[test]
    fn centurion_extracts_payload_and_filters_unsolicited_or_fragmented_frames() {
        let rep = make_centurion_report(
            CENTURION_PREFIX_ADDRESSED,
            &[0x03, 0x10, 0x00, 0x06, 0x00, 0x07, 0x06, 0x5A, 0x5A, 0x00],
        );
        assert_eq!(
            rep[..14],
            [0x50, 0x23, 0x0B, 0x00, 0x03, 0x10, 0x00, 0x06, 0x00, 0x07, 0x06, 0x5A, 0x5A, 0x00]
        );
        let payload = extract_centurion_payload(CENTURION_PREFIX_ADDRESSED, &rep).unwrap();
        assert_eq!(
            parse_centurion_bridged_reply(payload, 0x03, 0x07, CENTURION_FN_GET_BATTERY),
            CenturionReply::Data(vec![0x5A, 0x5A, 0x00])
        );
        assert_eq!(
            parse_centurion_battery(&[0x5A, 0x5A, 0x00]),
            Some((90, ChargingState::Discharging))
        );

        // Wrong prefix rejected
        assert_eq!(
            extract_centurion_payload(CENTURION_PREFIX_LEGACY, &rep),
            None
        );

        // Fragmented message (flags != 0x00) rejected
        let mut frag = rep;
        frag[3] = 0x01;
        assert_eq!(
            extract_centurion_payload(CENTURION_PREFIX_ADDRESSED, &frag),
            None
        );

        // Bridge ACK (no headset reply yet) and another program's SW ID -> Other
        assert_eq!(
            parse_centurion_bridged_reply(&[0x03, 0x16], 0x03, 0x04, CENTURION_FN_GET_BATTERY),
            CenturionReply::Other
        );
        assert_eq!(
            parse_centurion_bridged_reply(
                &[0x03, 0x10, 0x00, 0x06, 0x00, 0x04, 0x0A, 0x64, 0x64, 0x00],
                0x03,
                0x04,
                CENTURION_FN_GET_BATTERY,
            ),
            CenturionReply::Other
        );

        // Receiver bridge refusal or disconnect event -> Gone
        assert_eq!(
            parse_centurion_bridged_reply(
                &[0xFF, 0x03, 0x16, 0x0B],
                0x03,
                CENTURION_ROOT_INDEX,
                CENTURION_FN_GET_FEATURE,
            ),
            CenturionReply::Gone
        );
        assert_eq!(
            parse_centurion_bridged_reply(
                &[0x03, 0x00, 0x00, 0x00],
                0x03,
                0x02,
                CENTURION_FN_GET_BATTERY,
            ),
            CenturionReply::Gone
        );

        // Headset refusal -> Refused
        assert_eq!(
            parse_centurion_bridged_reply(
                &[0x03, 0x10, 0x00, 0x05, 0x00, 0xFF, 0x04, 0x06, 0x01],
                0x03,
                0x04,
                CENTURION_FN_GET_BATTERY,
            ),
            CenturionReply::Refused
        );
    }

    #[test]
    fn centurion_parses_direct_replies_battery_states_and_feature_index() {
        assert_eq!(
            parse_centurion_direct_reply(
                &[0x00, 0x06, 0x03, 0x00, 0x01],
                CENTURION_ROOT_INDEX,
                CENTURION_FN_GET_FEATURE,
            ),
            CenturionReply::Data(vec![0x03, 0x00, 0x01])
        );
        assert_eq!(parse_centurion_feature_index(&[0x03, 0x00, 0x01]), Some(3));
        assert_eq!(parse_centurion_feature_index(&[0x00, 0x00, 0x00]), None);

        assert_eq!(
            parse_centurion_direct_reply(
                &[0xFF, 0x00, 0x06, 0x05],
                CENTURION_ROOT_INDEX,
                CENTURION_FN_GET_FEATURE,
            ),
            CenturionReply::Refused
        );

        assert_eq!(
            parse_centurion_battery(&[45, 45, 0]),
            Some((45, ChargingState::Discharging))
        );
        assert_eq!(
            parse_centurion_battery(&[70, 70, 1]),
            Some((70, ChargingState::Charging))
        );
        assert_eq!(
            parse_centurion_battery(&[89, 90, 2]),
            Some((89, ChargingState::Charging))
        );
        assert_eq!(
            parse_centurion_battery(&[100, 100, 3]),
            Some((100, ChargingState::Full))
        );
        assert_eq!(parse_centurion_battery(&[101, 100, 0]), None);
        assert_eq!(parse_centurion_battery(&[50]), None);

        assert_eq!(
            sanitize_utf8_name(b"G PRO X 2 LIGHTSPEED\0\0"),
            Some("G PRO X 2 LIGHTSPEED".to_string())
        );
        assert_eq!(sanitize_utf8_name(b"\x01\x02"), None);
    }

    #[test]
    fn centurion_model_table_and_interface_matching() {
        assert_eq!(
            find_centurion_model(0x046D, 0x0AF7).unwrap().prefix,
            CENTURION_PREFIX_LEGACY
        );
        assert_eq!(
            find_centurion_model(0x046D, 0x0B18).unwrap().prefix,
            CENTURION_PREFIX_ADDRESSED
        );
        assert!(!find_centurion_model(0x046D, 0x0B2E).unwrap().bridged);
        assert!(find_centurion_model(0x046D, 0x0B35).unwrap().bridged);

        // Accepts known and unknown 0x046D on 0xFFA0, rejects webcams and non-Logitech
        assert!(matches_centurion_interface(0x046D, 0x0AF7, 0xFFA0, 0x0001));
        assert!(matches_centurion_interface(0x046D, 0x0BFF, 0xFFA0, 0x0001));
        assert!(!matches_centurion_interface(0x046D, 0x085E, 0xFFA0, 0x0001));
        assert!(!matches_centurion_interface(0x046D, 0x0B1C, 0xFFA0, 0x0001));
        assert!(!matches_centurion_interface(0x1234, 0x0AF7, 0xFFA0, 0x0001));
    }

    #[test]
    fn astro_a50_gen5_builds_and_parses_battery_frames() {
        let req = build_astro_a50_gen5_battery_request();
        assert_eq!(req[..6], [0x02, 0x0C, 0x03, 0x00, 0x06, 0x0C]);
        assert!(req[6..].iter().all(|&b| b == 0));

        // Discharging 84%
        let mut rep = [0u8; 64];
        rep[..9].copy_from_slice(&[0x02, 0x0C, 0x06, 0x00, 0x06, 0x00, 84, 80, 0x00]);
        assert_eq!(
            parse_astro_a50_gen5_battery_reply(&rep),
            Some((84, ChargingState::Discharging))
        );

        // Docked / charging 95%
        rep[6] = 95;
        rep[8] = 0x01;
        assert_eq!(
            parse_astro_a50_gen5_battery_reply(&rep),
            Some((95, ChargingState::Charging))
        );

        // Bare ACK (len == 3) or unrelated command (0x08 volume) ignored
        let mut ack = [0u8; 64];
        ack[..6].copy_from_slice(&[0x02, 0x0C, 0x03, 0x00, 0x06, 0x0C]);
        assert_eq!(parse_astro_a50_gen5_battery_reply(&ack), None);

        let mut vol = [0u8; 64];
        vol[..9].copy_from_slice(&[0x02, 0x0C, 0x06, 0x00, 0x08, 0x00, 0x0E, 0x00, 12]);
        assert_eq!(parse_astro_a50_gen5_battery_reply(&vol), None);

        // Out-of-range percentage rejected
        rep[6] = 101;
        assert_eq!(parse_astro_a50_gen5_battery_reply(&rep), None);
    }

    #[test]
    fn astro_a50_gen4_builds_and_parses_link_and_battery_frames() {
        assert_eq!(
            build_astro_a50_gen4_request(A50_GEN4_CMD_LINK)[..2],
            [0x02, 0x54]
        );
        assert_eq!(
            build_astro_a50_gen4_request(A50_GEN4_CMD_BATTERY)[..2],
            [0x02, 0x7C]
        );

        // Linked (bit 1 set)
        assert_eq!(
            parse_astro_a50_gen4_link_reply(&[0x02, 0x02, 0x01, 0x02]),
            Some(true)
        );
        assert_eq!(
            parse_astro_a50_gen4_link_reply(&[0x02, 0x02, 0x01, 0x03]),
            Some(true)
        );
        // Not linked (sleeping / off)
        assert_eq!(
            parse_astro_a50_gen4_link_reply(&[0x02, 0x02, 0x01, 0x00]),
            Some(false)
        );
        assert_eq!(
            parse_astro_a50_gen4_link_reply(&[0x02, 0x02, 0x01, 0x01]),
            Some(false)
        );
        // Error or no-data status rejected
        assert_eq!(
            parse_astro_a50_gen4_link_reply(&[0x02, 0x01, 0x01, 0x02]),
            None
        );
        assert_eq!(
            parse_astro_a50_gen4_link_reply(&[0x02, 0x00, 0x00, 0x00]),
            None
        );

        // Battery: 72% discharging (0x48), 97% charging (0x80 | 97 = 0xE1)
        assert_eq!(
            parse_astro_a50_gen4_battery_reply(&[0x02, 0x02, 0x01, 0x48]),
            Some((72, ChargingState::Discharging))
        );
        assert_eq!(
            parse_astro_a50_gen4_battery_reply(&[0x02, 0x02, 0x01, 0xE1]),
            Some((97, ChargingState::Charging))
        );
        // Invalid >100%
        assert_eq!(
            parse_astro_a50_gen4_battery_reply(&[0x02, 0x02, 0x01, 101]),
            None
        );
        assert_eq!(
            parse_astro_a50_gen4_battery_reply(&[0x02, 0x02, 0x01, 0xFF]),
            None
        );
    }

    #[test]
    fn g930_builds_feature_request_and_maps_battery_range() {
        let req = build_g930_battery_feature_request();
        assert_eq!(
            req[..11],
            [0xFF, 0x09, 0x00, 0xFD, 0xF4, 0x10, 0x05, 0xB1, 0xBF, 0xA0, 0x04]
        );
        assert!(req[11..].iter().all(|&b| b == 0));

        let mut buf = [0u8; 64];
        buf[0] = 0xFF;

        // Offline / sleeping (< 44 or > 120)
        buf[13] = 0;
        assert_eq!(
            parse_g930_battery_reply(&buf),
            Some(HeadsetBatteryReading::Sleeping)
        );
        buf[13] = 43;
        assert_eq!(
            parse_g930_battery_reply(&buf),
            Some(HeadsetBatteryReading::Sleeping)
        );
        buf[13] = 121;
        assert_eq!(
            parse_g930_battery_reply(&buf),
            Some(HeadsetBatteryReading::Sleeping)
        );

        // Min (44 -> 0%), midpoint (68 -> 51%), max (91 -> 100%), clamped high (110 -> 100%)
        buf[13] = 44;
        assert_eq!(
            parse_g930_battery_reply(&buf),
            Some(HeadsetBatteryReading::Online {
                percent: 0,
                charging: ChargingState::Unknown,
            })
        );
        buf[13] = 68;
        assert_eq!(
            parse_g930_battery_reply(&buf),
            Some(HeadsetBatteryReading::Online {
                percent: 51,
                charging: ChargingState::Unknown,
            })
        );
        buf[13] = 91;
        assert_eq!(
            parse_g930_battery_reply(&buf),
            Some(HeadsetBatteryReading::Online {
                percent: 100,
                charging: ChargingState::Unknown,
            })
        );
        buf[13] = 110;
        assert_eq!(
            parse_g930_battery_reply(&buf),
            Some(HeadsetBatteryReading::Online {
                percent: 100,
                charging: ChargingState::Unknown,
            })
        );

        // Too short
        assert_eq!(parse_g930_battery_reply(&buf[..13]), None);
    }
}
