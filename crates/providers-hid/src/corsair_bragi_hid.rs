use crate::hid_report_battery::ReportDescriptorInfo;
use crate::VendorPollStatus;
use battmon_core::{ChargingState, ConnectionKind, DeviceBattery, DeviceCategory};
use hidapi::{DeviceInfo, HidDevice};

pub const CORSAIR_VENDOR_ID: u16 = 0x1B1C;
pub const BRAGI_USAGE_PAGE: u16 = 0xFF42;
pub const BRAGI_USAGE: u16 = 0x0001;
pub const BRAGI_INTERFACE: i32 = 1;

pub const BRAGI_TARGET_SELF: u8 = 0x08;
pub const BRAGI_CMD_GET: u8 = 0x02;
pub const BRAGI_PROP_LEVEL: u8 = 0x0F;
pub const BRAGI_PROP_POWER: u8 = 0x10;
pub const BRAGI_PROP_PRODUCT: u8 = 0x12;
pub const BRAGI_PROP_LINKED: u8 = 0x36;

const BRAGI_SLOT_MASK: u8 = 0x07;
const BRAGI_MAX_SLOTS: u8 = 7;
const BRAGI_POWER_CHARGING: u32 = 1;
const BRAGI_POWER_DISCHARGING: u32 = 2;
const BRAGI_POWER_FULL: u32 = 3;

/// Maximum reads per property to reach 2-read agreement under concurrent iCUE traffic.
const BRAGI_AGREE_MAX_READS: usize = 4;
/// Two consecutive battery permille reads agree when within ±10 permille (±1%).
const BRAGI_LEVEL_DRIFT_PERMILLE: u32 = 10;
const BRAGI_DEFAULT_WRITE_LEN: usize = 65;
const BRAGI_MAX_WRITE_LEN: usize = 1025;
const BRAGI_READ_TIMEOUT_MS: i32 = 220;
const BRAGI_MAX_FRAMES_PER_GET: usize = 8;

const CORSAIR_BRAGI_SOURCE: &str = "hid-corsair-bragi";
const UNKNOWN_DEVICE_NAME: &str = "Corsair Wireless Device";

/// Static model registry entry for a Corsair SLIPSTREAM / Bragi wireless mouse or keyboard.
#[derive(Debug, Clone, Copy)]
pub struct BragiModel {
    pub key: &'static str,
    pub name: &'static str,
    pub category: DeviceCategory,
    pub pids: &'static [u16],
    pub supports_cable: bool,
}

/// Static registry entry for a Corsair SLIPSTREAM USB dongle / receiver.
#[derive(Debug, Clone, Copy)]
pub struct BragiReceiver {
    pub pid: u16,
    /// Model key of the device bundled with a single-device receiver, if any.
    pub own_model_key: Option<&'static str>,
}

const fn bragi_model(
    category: DeviceCategory,
    key: &'static str,
    name: &'static str,
    pids: &'static [u16],
    supports_cable: bool,
) -> BragiModel {
    BragiModel {
        key,
        name,
        category,
        pids,
        supports_cable,
    }
}

const BRAGI_MODELS: &[BragiModel] = &[
    bragi_model(
        DeviceCategory::Mouse,
        "dark-core-rgb-pro-se",
        "Corsair Dark Core RGB Pro SE",
        &[0x1B7E],
        true,
    ),
    bragi_model(
        DeviceCategory::Mouse,
        "dark-core-rgb-pro",
        "Corsair Dark Core RGB Pro",
        &[0x1B80],
        true,
    ),
    bragi_model(
        DeviceCategory::Mouse,
        "ironclaw-rgb-wireless",
        "Corsair Ironclaw RGB Wireless",
        &[0x1B4C],
        true,
    ),
    bragi_model(
        DeviceCategory::Mouse,
        "ironclaw-wireless-se",
        "Corsair Ironclaw Wireless SE",
        &[0x2B32],
        true,
    ),
    bragi_model(
        DeviceCategory::Mouse,
        "harpoon-rgb-wireless",
        "Corsair Harpoon RGB Wireless",
        &[0x1B5E],
        true,
    ),
    bragi_model(
        DeviceCategory::Mouse,
        "harpoon-v2-wireless",
        "Corsair Harpoon V2 Wireless",
        &[0x2B2E],
        true,
    ),
    bragi_model(
        DeviceCategory::Mouse,
        "sabre-rgb-pro-wireless",
        "Corsair Sabre RGB Pro Wireless",
        &[0x1B98],
        true,
    ),
    bragi_model(
        DeviceCategory::Mouse,
        "m65-rgb-ultra-wireless",
        "Corsair M65 RGB Ultra Wireless",
        &[0x1BB5, 0x1BD6],
        true,
    ),
    bragi_model(
        DeviceCategory::Mouse,
        "m75-wireless",
        "Corsair M75 Wireless",
        &[0x1BF1, 0x2B08],
        true,
    ),
    bragi_model(
        DeviceCategory::Mouse,
        "m75-air",
        "Corsair M75 Air",
        &[0x1BF2],
        true,
    ),
    bragi_model(
        DeviceCategory::Mouse,
        "scimitar-rgb-elite-wireless",
        "Corsair Scimitar RGB Elite Wireless",
        &[0x1BDB],
        true,
    ),
    bragi_model(
        DeviceCategory::Mouse,
        "scimitar-elite-wireless-se",
        "Corsair Scimitar Elite Wireless SE",
        &[0x2B22],
        true,
    ),
    bragi_model(
        DeviceCategory::Mouse,
        "nightsabre-wireless",
        "Corsair Nightsabre Wireless",
        &[0x1BB8],
        true,
    ),
    bragi_model(
        DeviceCategory::Mouse,
        "darkstar-wireless",
        "Corsair Darkstar Wireless",
        &[0x1BB2],
        true,
    ),
    bragi_model(
        DeviceCategory::Mouse,
        "m55-wireless",
        "Corsair M55 Wireless",
        &[0x1BFB],
        false,
    ),
    bragi_model(
        DeviceCategory::Mouse,
        "katar-pro-wireless",
        "Corsair Katar Pro Wireless",
        &[],
        false,
    ),
    bragi_model(
        DeviceCategory::Keyboard,
        "k57-rgb-wireless",
        "Corsair K57 RGB Wireless",
        &[0x1B6E],
        true,
    ),
    bragi_model(
        DeviceCategory::Keyboard,
        "k100-air",
        "Corsair K100 Air Wireless",
        &[0x1BAB],
        true,
    ),
    bragi_model(
        DeviceCategory::Keyboard,
        "k70-pro-mini-wireless",
        "Corsair K70 Pro Mini Wireless",
        &[0x1BB6, 0x1BD3],
        true,
    ),
    bragi_model(
        DeviceCategory::Keyboard,
        "k70-core-tkl-wireless",
        "Corsair K70 Core TKL Wireless",
        &[0x2B02],
        true,
    ),
    bragi_model(
        DeviceCategory::Keyboard,
        "k65-plus-wireless",
        "Corsair K65 Plus Wireless",
        &[0x2B10, 0x2B11, 0x2B23],
        true,
    ),
    bragi_model(
        DeviceCategory::Keyboard,
        "makr-75",
        "Corsair MAKR 75",
        &[0x2B04],
        true,
    ),
];

const BRAGI_RECEIVERS: &[BragiReceiver] = &[
    BragiReceiver {
        pid: 0x1BA6,
        own_model_key: None,
    },
    BragiReceiver {
        pid: 0x1BDC,
        own_model_key: None,
    },
    BragiReceiver {
        pid: 0x2B00,
        own_model_key: None,
    },
    BragiReceiver {
        pid: 0x1B7F,
        own_model_key: Some("dark-core-rgb-pro-se"),
    },
    BragiReceiver {
        pid: 0x1B81,
        own_model_key: Some("dark-core-rgb-pro"),
    },
    BragiReceiver {
        pid: 0x1B65,
        own_model_key: Some("harpoon-rgb-wireless"),
    },
    BragiReceiver {
        pid: 0x1B66,
        own_model_key: Some("ironclaw-rgb-wireless"),
    },
    BragiReceiver {
        pid: 0x1B62,
        own_model_key: Some("k57-rgb-wireless"),
    },
    BragiReceiver {
        pid: 0x1B94,
        own_model_key: Some("katar-pro-wireless"),
    },
    BragiReceiver {
        pid: 0x2B07,
        own_model_key: Some("k65-plus-wireless"),
    },
];

/// Looks up a Corsair Bragi mouse or keyboard model by its USB/child PID.
pub fn find_bragi_model(pid: u16) -> Option<&'static BragiModel> {
    BRAGI_MODELS.iter().find(|m| m.pids.contains(&pid))
}

/// Looks up a Corsair Bragi mouse or keyboard model by its stable key.
pub fn find_bragi_model_by_key(key: &str) -> Option<&'static BragiModel> {
    BRAGI_MODELS.iter().find(|m| m.key == key)
}

/// Looks up a Corsair SLIPSTREAM receiver by its USB PID.
pub fn find_bragi_receiver(pid: u16) -> Option<&'static BragiReceiver> {
    BRAGI_RECEIVERS.iter().find(|r| r.pid == pid)
}

/// Looks up a Corsair Bragi model that supports direct polling over its USB cable.
pub fn find_bragi_cable_model(pid: u16) -> Option<&'static BragiModel> {
    find_bragi_model(pid).filter(|m| m.supports_cable)
}

/// Returns true if the HID interface matches Corsair Bragi `0xFF42:0x0001` on interface 1
/// (or the Linux hidraw fallback when `usage_page == 0`).
pub fn matches_bragi_interface(usage_page: u16, usage: u16, interface_number: i32) -> bool {
    let iface_ok = interface_number == BRAGI_INTERFACE || interface_number < 0;
    (usage_page == BRAGI_USAGE_PAGE && (usage == BRAGI_USAGE || usage == 0) && iface_ok)
        || (cfg!(target_os = "linux") && usage_page == 0 && iface_ok)
}

/// Validates that the HID Report Descriptor exposes unnumbered (Report ID 0) Input and Output
/// reports of at least 64 payload bytes, returning the wire write buffer length (`payload + 1`).
///
/// Rejects numbered headset collections (`Report ID != 0`) and notification-only collections.
pub fn bragi_output_write_len(desc: &ReportDescriptorInfo) -> Option<usize> {
    let in_len = desc.input_bytes.get(&0).copied().unwrap_or(0);
    let out_len = desc.output_bytes.get(&0).copied().unwrap_or(0);
    if in_len >= 64 && out_len >= 64 {
        Some((out_len + 1).min(BRAGI_MAX_WRITE_LEN))
    } else {
        None
    }
}

/// Parsed answer to a Corsair Bragi `GET_PROPERTY` (`0x02`) request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BragiAnswer {
    Value(u32),
    /// Device refused the property read with status code (e.g. `0x05` = no such property).
    Refused(u8),
}

/// Result of querying a property with 2-read agreement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BragiRead {
    Absent,
    Unsettled,
    Settled(u32),
}

/// Battery telemetry read from one paired slot behind a SLIPSTREAM receiver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BragiChildReading {
    pub slot: u8,
    pub pid: Option<u16>,
    pub percent: u8,
    pub charging: ChargingState,
}

/// Builds the 4-byte Bragi `GET_PROPERTY` prefix (`[0x00, target, 0x02, property]`).
pub fn build_bragi_get_request(target: u8, property: u8) -> [u8; 4] {
    [0x00, target, BRAGI_CMD_GET, property]
}

/// Parses a Bragi `GET_PROPERTY` reply for `target`, accepting either slot index (`target & 0x07`)
/// or full target address (`target`), and tolerating an optional leading `0x00` report ID.
pub fn parse_bragi_answer(buf: &[u8], target: u8) -> Option<BragiAnswer> {
    let slot = target & BRAGI_SLOT_MASK;
    let matches_addr = |b: u8| b == slot || b == target;

    let data = if buf.len() >= 7 && buf[1] == BRAGI_CMD_GET && matches_addr(buf[0]) {
        buf
    } else if buf.len() >= 8
        && buf[0] == 0x00
        && buf[1] != BRAGI_CMD_GET
        && buf[2] == BRAGI_CMD_GET
        && matches_addr(buf[1])
    {
        &buf[1..]
    } else {
        return None;
    };

    Some(match data[2] {
        0x00 => BragiAnswer::Value(u32::from_le_bytes([data[3], data[4], data[5], data[6]])),
        status => BragiAnswer::Refused(status),
    })
}

/// Converts Bragi battery permille (`1..=1000`) to rounded percentage (`1..=100`).
/// Returns `None` for `0` (unknown / waking up) or `> 1000`.
pub fn bragi_permille_to_percent(tenths: u32) -> Option<u8> {
    if !(1..=1000).contains(&tenths) {
        return None;
    }
    Some(((tenths + 5) / 10).clamp(1, 100) as u8)
}

/// Resolves settled permille level and power state into `(percent, ChargingState)`.
///
/// On USB cable, a flat `1000` (100%) reading is accepted only when charge state is `3` (Full),
/// avoiding bogus 100% cable reports (e.g. Ironclaw RGB Wireless).
pub fn resolve_bragi_battery(
    tenths: Option<u32>,
    power: Option<u32>,
    on_cable: bool,
) -> Option<(u8, ChargingState)> {
    let charging = match power {
        Some(BRAGI_POWER_CHARGING) => ChargingState::Charging,
        Some(BRAGI_POWER_DISCHARGING) => ChargingState::Discharging,
        Some(BRAGI_POWER_FULL) => ChargingState::Full,
        _ => ChargingState::Discharging,
    };
    let tenths = tenths?;
    if on_cable && charging != ChargingState::Full && tenths >= 1000 {
        return None;
    }
    let percent = bragi_permille_to_percent(tenths)?;
    Some((percent, charging))
}

/// Determines which SLIPSTREAM slots (`1..=7`) to query from the receiver's `0x36` linked bitmap.
pub fn slots_to_query(linked_bitmap: Option<u32>) -> Vec<u8> {
    match linked_bitmap {
        Some(bits) => {
            let slots: Vec<u8> = (1..=BRAGI_MAX_SLOTS)
                .filter(|&slot| ((bits >> slot) & 1) == 1)
                .collect();
            if slots.is_empty() {
                vec![1]
            } else {
                slots
            }
        }
        None => vec![1, 2, 3],
    }
}

/// Transport abstraction for single Bragi property reads, enabling deterministic unit tests.
pub trait BragiLink {
    fn get(&mut self, target: u8, property: u8) -> Option<BragiAnswer>;
}

struct HidBragiLink<'a> {
    dev: &'a HidDevice,
    write_len: usize,
}

impl HidBragiLink<'_> {
    fn drain_stale(&self) {
        let mut buf = [0u8; 128];
        for _ in 0..8 {
            match self.dev.read_timeout(&mut buf, 2) {
                Ok(n) if n > 0 => continue,
                _ => break,
            }
        }
    }
}

impl BragiLink for HidBragiLink<'_> {
    fn get(&mut self, target: u8, property: u8) -> Option<BragiAnswer> {
        self.drain_stale();

        let prefix = build_bragi_get_request(target, property);
        let mut pkt = vec![0u8; self.write_len];
        pkt[..prefix.len()].copy_from_slice(&prefix);
        if self.dev.write(&pkt).is_err() {
            return None;
        }

        let mut buf = [0u8; BRAGI_MAX_WRITE_LEN];
        for _ in 0..BRAGI_MAX_FRAMES_PER_GET {
            let Ok(n) = self.dev.read_timeout(&mut buf, BRAGI_READ_TIMEOUT_MS) else {
                break;
            };
            if n == 0 {
                break;
            }
            if let Some(ans) = parse_bragi_answer(&buf[..n], target) {
                return Some(ans);
            }
        }
        None
    }
}

fn settled_value(read: BragiRead) -> Option<u32> {
    match read {
        BragiRead::Settled(v) => Some(v),
        BragiRead::Absent | BragiRead::Unsettled => None,
    }
}

/// Reads `property` from `target` until two consecutive reads satisfy `valid` and `same`
/// (up to `BRAGI_AGREE_MAX_READS = 4` attempts), defending against interleaved iCUE traffic.
pub fn read_property_agreed(
    link: &mut impl BragiLink,
    target: u8,
    property: u8,
    valid: impl Fn(u32) -> bool,
    same: impl Fn(u32, u32) -> bool,
) -> BragiRead {
    let mut prev: Option<u32> = None;
    for _ in 0..BRAGI_AGREE_MAX_READS {
        let Some(BragiAnswer::Value(now)) = link.get(target, property) else {
            return BragiRead::Absent;
        };
        if valid(now) && prev.is_some_and(|b| same(b, now)) {
            return BragiRead::Settled(now);
        }
        prev = valid(now).then_some(now);
    }
    BragiRead::Unsettled
}

/// Reads and confirms the 16-bit product ID (`0x12`) of `target`.
pub fn read_bragi_product(link: &mut impl BragiLink, target: u8) -> Option<u16> {
    let res = read_property_agreed(
        link,
        target,
        BRAGI_PROP_PRODUCT,
        |v| (1..0xFFFF).contains(&v),
        |a, b| a == b,
    );
    settled_value(res).map(|v| v as u16)
}

/// Reads and confirms battery level (`0x0F`, ±10 permille) and charge state (`0x10`) of `target`.
pub fn read_bragi_battery(
    link: &mut impl BragiLink,
    target: u8,
    on_cable: bool,
) -> Option<(u8, ChargingState)> {
    let level = read_property_agreed(
        link,
        target,
        BRAGI_PROP_LEVEL,
        |v| bragi_permille_to_percent(v).is_some(),
        |a, b| a.abs_diff(b) <= BRAGI_LEVEL_DRIFT_PERMILLE,
    );
    let tenths = settled_value(level)?;

    let power = read_property_agreed(
        link,
        target,
        BRAGI_PROP_POWER,
        |v| (BRAGI_POWER_CHARGING..=BRAGI_POWER_FULL).contains(&v),
        |a, b| a == b,
    );
    resolve_bragi_battery(Some(tenths), settled_value(power), on_cable)
}

/// Queries a SLIPSTREAM receiver for all awake paired devices across its slots.
pub fn read_bragi_receiver_children(link: &mut impl BragiLink) -> Vec<BragiChildReading> {
    let linked = match link.get(BRAGI_TARGET_SELF, BRAGI_PROP_LINKED) {
        Some(BragiAnswer::Value(bits)) => Some(bits),
        _ => None,
    };

    let mut children = Vec::new();
    for slot in slots_to_query(linked) {
        let target = BRAGI_TARGET_SELF | slot;
        let Some((percent, charging)) = read_bragi_battery(link, target, false) else {
            continue;
        };
        let pid = read_bragi_product(link, target);
        children.push(BragiChildReading {
            slot,
            pid,
            percent,
            charging,
        });
    }
    children
}

fn build_child_device(
    child: BragiChildReading,
    own_model: Option<&'static BragiModel>,
    now: u64,
) -> Option<DeviceBattery> {
    let model = child.pid.and_then(find_bragi_model).or(own_model);
    let (id, raw_name, category) = match (model, child.pid) {
        (Some(m), _) => (
            format!("corsair-bragi:{}", m.key),
            m.name.to_string(),
            m.category,
        ),
        (None, Some(pid)) => (
            format!("corsair-bragi:pid-{pid:04x}"),
            UNKNOWN_DEVICE_NAME.to_string(),
            DeviceCategory::Other,
        ),
        (None, None) => return None,
    };

    Some(crate::build_hid_device(
        id,
        Some(raw_name),
        category,
        ConnectionKind::UsbDongle,
        child.percent,
        child.charging,
        None,
        CORSAIR_BRAGI_SOURCE,
        now,
    ))
}

/// Polls a Corsair SLIPSTREAM receiver or wired-USB Bragi mouse/keyboard on `0xFF42:0x0001`.
pub fn poll_corsair_bragi_with_status(
    dev: &HidDevice,
    info: &DeviceInfo,
    now: u64,
) -> VendorPollStatus {
    if info.vendor_id() != CORSAIR_VENDOR_ID {
        return VendorPollStatus::NotApplicable;
    }
    let pid = info.product_id();
    let receiver = find_bragi_receiver(pid);
    let cable_model = if receiver.is_none() {
        find_bragi_cable_model(pid)
    } else {
        None
    };
    if receiver.is_none() && cable_model.is_none() {
        return VendorPollStatus::NotApplicable;
    }
    if !matches_bragi_interface(info.usage_page(), info.usage(), info.interface_number()) {
        return VendorPollStatus::NotApplicable;
    }

    let write_len = match crate::hid_report_battery::inspect_device_reports(dev) {
        Some(desc) => match bragi_output_write_len(&desc) {
            Some(len) => len,
            None => return VendorPollStatus::NotApplicable,
        },
        None => BRAGI_DEFAULT_WRITE_LEN,
    };

    let mut link = HidBragiLink { dev, write_len };

    if let Some(rx) = receiver {
        let own_model = rx.own_model_key.and_then(find_bragi_model_by_key);
        let children = read_bragi_receiver_children(&mut link);
        let devices: Vec<DeviceBattery> = children
            .into_iter()
            .filter_map(|child| build_child_device(child, own_model, now))
            .collect();
        if !devices.is_empty() {
            return VendorPollStatus::Matched(devices);
        }
        let label = own_model
            .map(|m| m.name)
            .unwrap_or("Corsair SLIPSTREAM receiver");
        return VendorPollStatus::Sleeping(format!("{label} has no awake paired devices"));
    }

    let model = cable_model.expect("checked above");
    match read_bragi_battery(&mut link, BRAGI_TARGET_SELF, true) {
        Some((percent, charging)) => {
            let raw_name =
                crate::clean_product_name(info).unwrap_or_else(|| model.name.to_string());
            VendorPollStatus::Matched(vec![crate::build_hid_device(
                format!("corsair-bragi:{}", model.key),
                Some(raw_name),
                model.category,
                ConnectionKind::WiredUsb,
                percent,
                charging,
                None,
                CORSAIR_BRAGI_SOURCE,
                now,
            )])
        }
        None => {
            VendorPollStatus::Sleeping(format!("{} battery unavailable over USB cable", model.name))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn frame(bytes: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; 64];
        out[..bytes.len()].copy_from_slice(bytes);
        out
    }

    /// Mock Bragi transport returning scripted replies for `(target, property)`.
    /// When multiple replies exist for the same `(target, property)`, pops from the front;
    /// when one remains, repeats it.
    struct ScriptLink {
        replies: Vec<(u8, u8, Vec<u8>)>,
        asked: Vec<(u8, u8)>,
    }

    impl ScriptLink {
        fn new(entries: &[(u8, u8, &[u8])]) -> Self {
            Self {
                replies: entries
                    .iter()
                    .map(|&(t, p, bytes)| (t, p, frame(bytes)))
                    .collect(),
                asked: Vec::new(),
            }
        }
    }

    impl BragiLink for ScriptLink {
        fn get(&mut self, target: u8, property: u8) -> Option<BragiAnswer> {
            self.asked.push((target, property));
            let same = |r: &(u8, u8, Vec<u8>)| r.0 == target && r.1 == property;
            let idx = self.replies.iter().position(same)?;
            let reply = if self.replies.iter().skip(idx + 1).any(same) {
                self.replies.remove(idx).2
            } else {
                self.replies[idx].2.clone()
            };
            parse_bragi_answer(&reply, target)
        }
    }

    #[test]
    fn registry_has_22_models_10_receivers_no_duplicates_and_no_headset_overlap() {
        assert_eq!(BRAGI_MODELS.len(), 22);
        assert_eq!(BRAGI_RECEIVERS.len(), 10);

        let mut seen_pids = HashSet::new();
        for pid in BRAGI_MODELS
            .iter()
            .flat_map(|m| m.pids.iter().copied())
            .chain(BRAGI_RECEIVERS.iter().map(|r| r.pid))
        {
            assert!(seen_pids.insert(pid), "duplicate PID {pid:#06x}");
            assert!(
                crate::corsair_hyperx_hid::find_headset_model(CORSAIR_VENDOR_ID, pid).is_none(),
                "PID {pid:#06x} overlaps headset table"
            );
        }

        let mut seen_keys = HashSet::new();
        for m in BRAGI_MODELS {
            assert!(seen_keys.insert(m.key), "duplicate model key {}", m.key);
        }
        for r in BRAGI_RECEIVERS {
            if let Some(key) = r.own_model_key {
                assert!(
                    find_bragi_model_by_key(key).is_some(),
                    "receiver {:#06x} references missing key {key}",
                    r.pid
                );
            }
        }

        // AA-battery mice do not support cable polling
        assert!(find_bragi_model(0x1BFB).is_some());
        assert!(find_bragi_cable_model(0x1BFB).is_none());
        assert!(find_bragi_cable_model(0x2B11).is_some());
        assert!(find_bragi_cable_model(0x1BDC).is_none());
    }

    #[test]
    fn matches_interface_and_rejects_numbered_or_notification_collections() {
        assert!(matches_bragi_interface(0xFF42, 0x0001, 1));
        assert!(matches_bragi_interface(0xFF42, 0x0001, -1));
        assert!(!matches_bragi_interface(0xFF42, 0x0002, 1));
        assert!(!matches_bragi_interface(0xFF42, 0x0001, 2));
        assert!(!matches_bragi_interface(0x0001, 0x0006, 1));

        let mut standard = ReportDescriptorInfo::default();
        standard.input_bytes.insert(0, 64);
        standard.output_bytes.insert(0, 64);
        assert_eq!(bragi_output_write_len(&standard), Some(65));

        let mut long_kb = ReportDescriptorInfo::default();
        long_kb.input_bytes.insert(0, 1024);
        long_kb.output_bytes.insert(0, 1024);
        assert_eq!(bragi_output_write_len(&long_kb), Some(1025));

        // Headset numbered report ID 0x02 must be rejected
        let mut headset_numbered = ReportDescriptorInfo::default();
        headset_numbered.input_bytes.insert(2, 63);
        headset_numbered.output_bytes.insert(2, 63);
        assert_eq!(bragi_output_write_len(&headset_numbered), None);

        // Notification-only collection (no output report) must be rejected
        let mut notify_only = ReportDescriptorInfo::default();
        notify_only.input_bytes.insert(0, 64);
        assert_eq!(bragi_output_write_len(&notify_only), None);
    }

    #[test]
    fn parses_bragi_answers_and_rejects_mismatched_slots_or_writes() {
        assert_eq!(
            build_bragi_get_request(0x09, BRAGI_PROP_LEVEL),
            [0x00, 0x09, 0x02, 0x0F]
        );
        assert_eq!(
            parse_bragi_answer(&frame(&[0x01, 0x02, 0x00, 0xAC, 0x03]), 0x09),
            Some(BragiAnswer::Value(940))
        );
        // Full target address in byte 0 also accepted
        assert_eq!(
            parse_bragi_answer(&frame(&[0x09, 0x02, 0x00, 0xAC, 0x03]), 0x09),
            Some(BragiAnswer::Value(940))
        );
        // Leading 0x00 report ID also tolerated
        let mut with_rid = vec![0x00];
        with_rid.extend_from_slice(&frame(&[0x01, 0x02, 0x00, 0xAC, 0x03]));
        assert_eq!(
            parse_bragi_answer(&with_rid, 0x09),
            Some(BragiAnswer::Value(940))
        );
        // Receiver refusal (status 0x05)
        assert_eq!(
            parse_bragi_answer(&frame(&[0x00, 0x02, 0x05, 0xA4, 0x6A, 0x00, 0x20]), 0x08),
            Some(BragiAnswer::Refused(0x05))
        );
        // Mismatched slot or command rejected
        assert_eq!(
            parse_bragi_answer(&frame(&[0x00, 0x02, 0x00, 0xAC, 0x03]), 0x09),
            None
        );
        assert_eq!(
            parse_bragi_answer(&frame(&[0x01, 0x02, 0x00, 0xAC, 0x03]), 0x08),
            None
        );
        assert_eq!(
            parse_bragi_answer(&frame(&[0x01, 0x01, 0x00, 0xAC, 0x03]), 0x09),
            None
        );
        assert_eq!(
            parse_bragi_answer(&[0x01, 0x02, 0x00, 0xAC, 0x03], 0x09),
            None
        );
    }

    #[test]
    fn rounds_permille_and_enforces_cable_vs_dongle_100_percent_rule() {
        assert_eq!(bragi_permille_to_percent(0), None);
        assert_eq!(bragi_permille_to_percent(1), Some(1));
        assert_eq!(bragi_permille_to_percent(9), Some(1));
        assert_eq!(bragi_permille_to_percent(873), Some(87));
        assert_eq!(bragi_permille_to_percent(875), Some(88));
        assert_eq!(bragi_permille_to_percent(1000), Some(100));
        assert_eq!(bragi_permille_to_percent(1001), None);

        // On USB cable, 1000 permille is valid ONLY when charge state == Full (3)
        assert_eq!(resolve_bragi_battery(Some(1000), Some(1), true), None);
        assert_eq!(resolve_bragi_battery(Some(1000), Some(2), true), None);
        assert_eq!(resolve_bragi_battery(Some(1000), None, true), None);
        assert_eq!(
            resolve_bragi_battery(Some(1000), Some(3), true),
            Some((100, ChargingState::Full))
        );
        assert_eq!(
            resolve_bragi_battery(Some(990), Some(1), true),
            Some((99, ChargingState::Charging))
        );
        // Behind receiver, 1000 permille is always valid
        assert_eq!(
            resolve_bragi_battery(Some(1000), Some(1), false),
            Some((100, ChargingState::Charging))
        );
        // AA-battery mouse without charge state defaults to Discharging
        assert_eq!(
            resolve_bragi_battery(Some(620), None, false),
            Some((62, ChargingState::Discharging))
        );
    }

    #[test]
    fn two_read_agreement_handles_icue_stray_frames_and_drift() {
        // Within ±10 permille drift agrees in 2 reads
        let mut drift_link = ScriptLink::new(&[
            (0x09, BRAGI_PROP_LEVEL, &[0x01, 0x02, 0x00, 0xAC, 0x03]), // 940
            (0x09, BRAGI_PROP_LEVEL, &[0x01, 0x02, 0x00, 0xA2, 0x03]), // 930
        ]);
        assert_eq!(
            read_property_agreed(
                &mut drift_link,
                0x09,
                BRAGI_PROP_LEVEL,
                |v| bragi_permille_to_percent(v).is_some(),
                |a, b| a.abs_diff(b) <= BRAGI_LEVEL_DRIFT_PERMILLE,
            ),
            BragiRead::Settled(930)
        );
        assert_eq!(drift_link.asked.len(), 2);

        // Stray iCUE PID frame first, then two matching level reads -> settles on 3rd read
        let mut stray_link = ScriptLink::new(&[
            (0x09, BRAGI_PROP_LEVEL, &[0x01, 0x02, 0x00, 0x7E, 0x1B]), // 0x1B7E stray
            (0x09, BRAGI_PROP_LEVEL, &[0x01, 0x02, 0x00, 0xAC, 0x03]), // 940
            (0x09, BRAGI_PROP_LEVEL, &[0x01, 0x02, 0x00, 0xAC, 0x03]), // 940
            (0x09, BRAGI_PROP_POWER, &[0x01, 0x02, 0x00, 0x01]),       // stray charging
            (0x09, BRAGI_PROP_POWER, &[0x01, 0x02, 0x00, 0x02]),       // discharging
            (0x09, BRAGI_PROP_POWER, &[0x01, 0x02, 0x00, 0x02]),       // discharging
        ]);
        assert_eq!(
            read_bragi_battery(&mut stray_link, 0x09, false),
            Some((94, ChargingState::Discharging))
        );

        // Alternating stray values never reach 2 consecutive agreements within 4 reads
        let mut noisy = ScriptLink::new(&[
            (0x09, BRAGI_PROP_LEVEL, &[0x01, 0x02, 0x00, 0xAC, 0x03]), // 940
            (0x09, BRAGI_PROP_LEVEL, &[0x01, 0x02, 0x00, 0x02, 0x00]), // 2
            (0x09, BRAGI_PROP_LEVEL, &[0x01, 0x02, 0x00, 0xAC, 0x03]), // 940
            (0x09, BRAGI_PROP_LEVEL, &[0x01, 0x02, 0x00, 0x02, 0x00]), // 2
        ]);
        assert_eq!(read_bragi_battery(&mut noisy, 0x09, false), None);

        // Refused property returns Absent immediately on 1st read
        let mut refused = ScriptLink::new(&[(0x08, BRAGI_PROP_LEVEL, &[0x00, 0x02, 0x05])]);
        assert_eq!(
            read_property_agreed(
                &mut refused,
                0x08,
                BRAGI_PROP_LEVEL,
                |v| bragi_permille_to_percent(v).is_some(),
                |a, b| a.abs_diff(b) <= BRAGI_LEVEL_DRIFT_PERMILLE,
            ),
            BragiRead::Absent
        );
        assert_eq!(refused.asked.len(), 1);
    }

    #[test]
    fn reads_multi_slot_slipstream_receiver_and_builds_devices() {
        assert_eq!(slots_to_query(Some(0x0C)), vec![2, 3]);
        assert_eq!(slots_to_query(Some(0x00)), vec![1]);
        assert_eq!(slots_to_query(None), vec![1, 2, 3]);

        // Bitmap 0x0C = slots 2 (M75 Wireless, 94% discharging) & 3 (K70 Core TKL, 30% charging)
        let mut link = ScriptLink::new(&[
            (0x08, BRAGI_PROP_LINKED, &[0x00, 0x02, 0x00, 0x0C]),
            (0x0A, BRAGI_PROP_LEVEL, &[0x02, 0x02, 0x00, 0xAC, 0x03]),
            (0x0A, BRAGI_PROP_POWER, &[0x02, 0x02, 0x00, 0x02]),
            (0x0A, BRAGI_PROP_PRODUCT, &[0x02, 0x02, 0x00, 0xF1, 0x1B]),
            (0x0B, BRAGI_PROP_LEVEL, &[0x03, 0x02, 0x00, 0x2C, 0x01]),
            (0x0B, BRAGI_PROP_POWER, &[0x03, 0x02, 0x00, 0x01]),
            (0x0B, BRAGI_PROP_PRODUCT, &[0x03, 0x02, 0x00, 0x02, 0x2B]),
        ]);
        let children = read_bragi_receiver_children(&mut link);
        assert_eq!(
            children,
            vec![
                BragiChildReading {
                    slot: 2,
                    pid: Some(0x1BF1),
                    percent: 94,
                    charging: ChargingState::Discharging,
                },
                BragiChildReading {
                    slot: 3,
                    pid: Some(0x2B02),
                    percent: 30,
                    charging: ChargingState::Charging,
                },
            ]
        );
        assert!(!link.asked.contains(&(0x09, BRAGI_PROP_LEVEL)));

        let devs: Vec<DeviceBattery> = children
            .into_iter()
            .filter_map(|c| build_child_device(c, None, 1000))
            .collect();
        assert_eq!(devs.len(), 2);
        assert_eq!(devs[0].id, "corsair-bragi:m75-wireless");
        assert_eq!(devs[0].category, DeviceCategory::Mouse);
        assert_eq!(devs[0].percent, Some(94));
        assert_eq!(devs[1].id, "corsair-bragi:k70-core-tkl-wireless");
        assert_eq!(devs[1].category, DeviceCategory::Keyboard);
        assert_eq!(devs[1].percent, Some(30));
        assert_eq!(devs[1].charging, ChargingState::Charging);

        // Bundled receiver fallback when child PID is unavailable (e.g. Katar Pro Wireless)
        let own = find_bragi_model_by_key("katar-pro-wireless");
        let katar = build_child_device(
            BragiChildReading {
                slot: 1,
                pid: None,
                percent: 61,
                charging: ChargingState::Discharging,
            },
            own,
            1000,
        )
        .expect("bundled receiver model should resolve");
        assert_eq!(katar.id, "corsair-bragi:katar-pro-wireless");
        assert_eq!(katar.category, DeviceCategory::Mouse);
    }

    #[test]
    fn reads_receiver_without_linked_bitmap_and_aa_battery_mouse() {
        // Receiver refuses 0x36 -> probes slots 1..=3; slot 1 answers 60% and refuses 0x10 (AA cells)
        let mut link = ScriptLink::new(&[
            (0x08, BRAGI_PROP_LINKED, &[0x00, 0x02, 0x05]),
            (0x09, BRAGI_PROP_LEVEL, &[0x01, 0x02, 0x00, 0x58, 0x02]), // 600
            (0x09, BRAGI_PROP_POWER, &[0x01, 0x02, 0x05]),
            (0x09, BRAGI_PROP_PRODUCT, &[0x01, 0x02, 0x00, 0xFB, 0x1B]), // M55 Wireless
        ]);
        let children = read_bragi_receiver_children(&mut link);
        assert_eq!(
            children,
            vec![BragiChildReading {
                slot: 1,
                pid: Some(0x1BFB),
                percent: 60,
                charging: ChargingState::Discharging,
            }]
        );
        assert!(link.asked.contains(&(0x0A, BRAGI_PROP_LEVEL)));
        assert!(link.asked.contains(&(0x0B, BRAGI_PROP_LEVEL)));
    }
}
