use crate::hid_report_battery::{inspect_device_reports, ReportDescriptorInfo};
use crate::VendorPollStatus;
use battmon_core::{ChargingState, ConnectionKind, DeviceCategory};
use hidapi::{DeviceInfo, HidDevice};
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

pub const AUDEZE_VENDOR_ID: u16 = 0x3329;
pub const HARMAN_VENDOR_ID: u16 = 0x0ECB;
pub const SKULLCANDY_VENDOR_ID: u16 = 0x34F0;
pub const DELL_ALIENWARE_VENDOR_ID: u16 = 0x413C;
pub const JABRA_VENDOR_ID: u16 = 0x0B0E;
pub const POLY_VENDOR_ID: u16 = 0x047F;
pub const FRACTAL_VENDOR_ID: u16 = 0x36BC;

/// Airoha RACE connection topology.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaceLink {
    Dongle,
    /// First-generation Audeze Maxwell dongle whose product string ends with `"Dongle"` when unlinked.
    AudezeDongle,
    /// Headset connected directly over USB-C cable (charging).
    Cable,
}

/// Active-query HID battery protocol variant for Airoha and brand-specific wireless headsets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrandHeadsetProtocol {
    AirohaRace { link: RaceLink },
    AlienwareAw920h,
    JblDeviceInfo,
    JblLegacyFeature,
    JabraGnp { address: u8 },
    PolyBt600,
    FractalScape,
}

/// Static VID/PID registry entry for Airoha RACE and brand-specific wireless headsets.
#[derive(Debug, Clone, Copy)]
pub struct BrandHeadsetModel {
    pub vid: u16,
    pub pid: u16,
    pub name: &'static str,
    pub protocol: BrandHeadsetProtocol,
    /// Expected HID usage page (`0` = any usage page, validated via report descriptor).
    pub usage_page: u16,
    /// Expected HID usage ID (`0` = any usage ID).
    pub usage_id: u16,
    /// Expected USB interface number (`-1` = any interface).
    pub interface_number: i32,
    pub connection: ConnectionKind,
    pub source: &'static str,
    pub id_prefix: &'static str,
}

/// Parsed battery state returned by an Airoha or brand headset query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrandHeadsetReading {
    Online {
        percent: u8,
        charging: ChargingState,
        name_override: Option<String>,
    },
    Sleeping,
}

pub const JABRA_BEHIND_DONGLE: u8 = 0x04;
pub const JABRA_ON_USB: u8 = 0x08;

pub const BRAND_HEADSET_MODELS: &[BrandHeadsetModel] = &[
    // ---- Airoha RACE: Audeze Maxwell & Maxwell 2 ----
    BrandHeadsetModel {
        vid: AUDEZE_VENDOR_ID,
        pid: 0x4B18,
        name: "Audeze Maxwell",
        protocol: BrandHeadsetProtocol::AirohaRace {
            link: RaceLink::AudezeDongle,
        },
        usage_page: 0xFF13,
        usage_id: 0x0001,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-audeze",
        id_prefix: "audeze",
    },
    BrandHeadsetModel {
        vid: AUDEZE_VENDOR_ID,
        pid: 0x4B19,
        name: "Audeze Maxwell",
        protocol: BrandHeadsetProtocol::AirohaRace {
            link: RaceLink::AudezeDongle,
        },
        usage_page: 0xFF13,
        usage_id: 0x0001,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-audeze",
        id_prefix: "audeze",
    },
    BrandHeadsetModel {
        vid: AUDEZE_VENDOR_ID,
        pid: 0x4B1A,
        name: "Audeze Maxwell",
        protocol: BrandHeadsetProtocol::AirohaRace {
            link: RaceLink::Cable,
        },
        usage_page: 0xFF13,
        usage_id: 0x0001,
        interface_number: -1,
        connection: ConnectionKind::WiredUsb,
        source: "hid-audeze",
        id_prefix: "audeze",
    },
    BrandHeadsetModel {
        vid: AUDEZE_VENDOR_ID,
        pid: 0x4B1E,
        name: "Audeze Maxwell",
        protocol: BrandHeadsetProtocol::AirohaRace {
            link: RaceLink::AudezeDongle,
        },
        usage_page: 0xFF13,
        usage_id: 0x0001,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-audeze",
        id_prefix: "audeze",
    },
    BrandHeadsetModel {
        vid: AUDEZE_VENDOR_ID,
        pid: 0x4B28,
        name: "Audeze Maxwell 2",
        protocol: BrandHeadsetProtocol::AirohaRace {
            link: RaceLink::Dongle,
        },
        usage_page: 0xFF13,
        usage_id: 0x0001,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-audeze",
        id_prefix: "audeze",
    },
    BrandHeadsetModel {
        vid: AUDEZE_VENDOR_ID,
        pid: 0x4B29,
        name: "Audeze Maxwell 2",
        protocol: BrandHeadsetProtocol::AirohaRace {
            link: RaceLink::Dongle,
        },
        usage_page: 0xFF13,
        usage_id: 0x0001,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-audeze",
        id_prefix: "audeze",
    },
    BrandHeadsetModel {
        vid: AUDEZE_VENDOR_ID,
        pid: 0x4BA9,
        name: "Audeze Maxwell 2",
        protocol: BrandHeadsetProtocol::AirohaRace {
            link: RaceLink::Dongle,
        },
        usage_page: 0xFF13,
        usage_id: 0x0001,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-audeze",
        id_prefix: "audeze",
    },
    // ---- Airoha RACE: AKG N9 Hybrid & Skullcandy PLYR ----
    BrandHeadsetModel {
        vid: HARMAN_VENDOR_ID,
        pid: 0x20D9,
        name: "AKG N9 Hybrid",
        protocol: BrandHeadsetProtocol::AirohaRace {
            link: RaceLink::Dongle,
        },
        usage_page: 0xFF13,
        usage_id: 0x0001,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-akg",
        id_prefix: "akg",
    },
    BrandHeadsetModel {
        vid: SKULLCANDY_VENDOR_ID,
        pid: 0x3210,
        name: "Skullcandy PLYR",
        protocol: BrandHeadsetProtocol::AirohaRace {
            link: RaceLink::Dongle,
        },
        usage_page: 0xFF13,
        usage_id: 0x0001,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-skullcandy",
        id_prefix: "skullcandy",
    },
    BrandHeadsetModel {
        vid: SKULLCANDY_VENDOR_ID,
        pid: 0x5310,
        name: "Skullcandy Crusher PLYR 720",
        protocol: BrandHeadsetProtocol::AirohaRace {
            link: RaceLink::Dongle,
        },
        usage_page: 0xFF13,
        usage_id: 0x0001,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-skullcandy",
        id_prefix: "skullcandy",
    },
    // ---- Alienware AW920H ----
    BrandHeadsetModel {
        vid: DELL_ALIENWARE_VENDOR_ID,
        pid: 0xA515,
        name: "Alienware AW920H",
        protocol: BrandHeadsetProtocol::AlienwareAw920h,
        usage_page: 0xFF13,
        usage_id: 0x0001,
        interface_number: 5,
        connection: ConnectionKind::UsbDongle,
        source: "hid-alienware",
        id_prefix: "alienware",
    },
    // ---- JBL Quantum (modern device-info protocol) ----
    BrandHeadsetModel {
        vid: HARMAN_VENDOR_ID,
        pid: 0x2125,
        name: "JBL Quantum 650 Wireless",
        protocol: BrandHeadsetProtocol::JblDeviceInfo,
        usage_page: 0xFF12,
        usage_id: 0x0000,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-jbl",
        id_prefix: "jbl",
    },
    BrandHeadsetModel {
        vid: HARMAN_VENDOR_ID,
        pid: 0x2126,
        name: "JBL Quantum 650 Wireless",
        protocol: BrandHeadsetProtocol::JblDeviceInfo,
        usage_page: 0xFF12,
        usage_id: 0x0000,
        interface_number: -1,
        connection: ConnectionKind::WiredUsb,
        source: "hid-jbl",
        id_prefix: "jbl",
    },
    BrandHeadsetModel {
        vid: HARMAN_VENDOR_ID,
        pid: 0x213B,
        name: "JBL Quantum 650X Wireless",
        protocol: BrandHeadsetProtocol::JblDeviceInfo,
        usage_page: 0xFF12,
        usage_id: 0x0000,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-jbl",
        id_prefix: "jbl",
    },
    BrandHeadsetModel {
        vid: HARMAN_VENDOR_ID,
        pid: 0x213D,
        name: "JBL Quantum 650X Wireless",
        protocol: BrandHeadsetProtocol::JblDeviceInfo,
        usage_page: 0xFF12,
        usage_id: 0x0000,
        interface_number: -1,
        connection: ConnectionKind::WiredUsb,
        source: "hid-jbl",
        id_prefix: "jbl",
    },
    BrandHeadsetModel {
        vid: HARMAN_VENDOR_ID,
        pid: 0x2127,
        name: "JBL Quantum 950 Wireless",
        protocol: BrandHeadsetProtocol::JblDeviceInfo,
        usage_page: 0xFF12,
        usage_id: 0x0000,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-jbl",
        id_prefix: "jbl",
    },
    BrandHeadsetModel {
        vid: HARMAN_VENDOR_ID,
        pid: 0x2128,
        name: "JBL Quantum 950 Wireless",
        protocol: BrandHeadsetProtocol::JblDeviceInfo,
        usage_page: 0xFF12,
        usage_id: 0x0000,
        interface_number: -1,
        connection: ConnectionKind::WiredUsb,
        source: "hid-jbl",
        id_prefix: "jbl",
    },
    BrandHeadsetModel {
        vid: HARMAN_VENDOR_ID,
        pid: 0x213E,
        name: "JBL Quantum 950X Wireless",
        protocol: BrandHeadsetProtocol::JblDeviceInfo,
        usage_page: 0xFF12,
        usage_id: 0x0000,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-jbl",
        id_prefix: "jbl",
    },
    BrandHeadsetModel {
        vid: HARMAN_VENDOR_ID,
        pid: 0x2140,
        name: "JBL Quantum 950X Wireless",
        protocol: BrandHeadsetProtocol::JblDeviceInfo,
        usage_page: 0xFF12,
        usage_id: 0x0000,
        interface_number: -1,
        connection: ConnectionKind::WiredUsb,
        source: "hid-jbl",
        id_prefix: "jbl",
    },
    BrandHeadsetModel {
        vid: HARMAN_VENDOR_ID,
        pid: 0x218D,
        name: "JBL Quantum 520 Wireless",
        protocol: BrandHeadsetProtocol::JblDeviceInfo,
        usage_page: 0xFF12,
        usage_id: 0x0000,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-jbl",
        id_prefix: "jbl",
    },
    BrandHeadsetModel {
        vid: HARMAN_VENDOR_ID,
        pid: 0x218E,
        name: "JBL Quantum 520 Wireless",
        protocol: BrandHeadsetProtocol::JblDeviceInfo,
        usage_page: 0xFF12,
        usage_id: 0x0000,
        interface_number: -1,
        connection: ConnectionKind::WiredUsb,
        source: "hid-jbl",
        id_prefix: "jbl",
    },
    BrandHeadsetModel {
        vid: HARMAN_VENDOR_ID,
        pid: 0x21A7,
        name: "JBL Quantum 520X Wireless",
        protocol: BrandHeadsetProtocol::JblDeviceInfo,
        usage_page: 0xFF12,
        usage_id: 0x0000,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-jbl",
        id_prefix: "jbl",
    },
    BrandHeadsetModel {
        vid: HARMAN_VENDOR_ID,
        pid: 0x21A9,
        name: "JBL Quantum 520X Wireless",
        protocol: BrandHeadsetProtocol::JblDeviceInfo,
        usage_page: 0xFF12,
        usage_id: 0x0000,
        interface_number: -1,
        connection: ConnectionKind::WiredUsb,
        source: "hid-jbl",
        id_prefix: "jbl",
    },
    BrandHeadsetModel {
        vid: HARMAN_VENDOR_ID,
        pid: 0x219A,
        name: "JBL Quantum 850 Wireless",
        protocol: BrandHeadsetProtocol::JblDeviceInfo,
        usage_page: 0xFF12,
        usage_id: 0x0000,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-jbl",
        id_prefix: "jbl",
    },
    BrandHeadsetModel {
        vid: HARMAN_VENDOR_ID,
        pid: 0x219B,
        name: "JBL Quantum 850 Wireless",
        protocol: BrandHeadsetProtocol::JblDeviceInfo,
        usage_page: 0xFF12,
        usage_id: 0x0000,
        interface_number: -1,
        connection: ConnectionKind::WiredUsb,
        source: "hid-jbl",
        id_prefix: "jbl",
    },
    // ---- JBL Quantum (legacy 0x68/0x49 feature reports) ----
    BrandHeadsetModel {
        vid: HARMAN_VENDOR_ID,
        pid: 0x206B,
        name: "JBL Quantum 350 Wireless",
        protocol: BrandHeadsetProtocol::JblLegacyFeature,
        usage_page: 0x0001,
        usage_id: 0x0000,
        interface_number: 3,
        connection: ConnectionKind::UsbDongle,
        source: "hid-jbl",
        id_prefix: "jbl",
    },
    BrandHeadsetModel {
        vid: HARMAN_VENDOR_ID,
        pid: 0x2115,
        name: "JBL Quantum 360 Wireless",
        protocol: BrandHeadsetProtocol::JblLegacyFeature,
        usage_page: 0x0000,
        usage_id: 0x0000,
        interface_number: 5,
        connection: ConnectionKind::UsbDongle,
        source: "hid-jbl",
        id_prefix: "jbl",
    },
    BrandHeadsetModel {
        vid: HARMAN_VENDOR_ID,
        pid: 0x205C,
        name: "JBL Quantum 610 Wireless",
        protocol: BrandHeadsetProtocol::JblLegacyFeature,
        usage_page: 0x0000,
        usage_id: 0x0000,
        interface_number: 5,
        connection: ConnectionKind::UsbDongle,
        source: "hid-jbl",
        id_prefix: "jbl",
    },
    BrandHeadsetModel {
        vid: HARMAN_VENDOR_ID,
        pid: 0x2069,
        name: "JBL Quantum 810 Wireless",
        protocol: BrandHeadsetProtocol::JblLegacyFeature,
        usage_page: 0x0000,
        usage_id: 0x0000,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-jbl",
        id_prefix: "jbl",
    },
    BrandHeadsetModel {
        vid: HARMAN_VENDOR_ID,
        pid: 0x2088,
        name: "JBL Quantum 910 Wireless",
        protocol: BrandHeadsetProtocol::JblLegacyFeature,
        usage_page: 0x0000,
        usage_id: 0x0000,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-jbl",
        id_prefix: "jbl",
    },
    // ---- Jabra Link 380 / 390 & Evolve2 65 Flex / Evolve3 75 ----
    BrandHeadsetModel {
        vid: JABRA_VENDOR_ID,
        pid: 0x24C7,
        name: "Jabra Headset (Link 380)",
        protocol: BrandHeadsetProtocol::JabraGnp {
            address: JABRA_BEHIND_DONGLE,
        },
        usage_page: 0xFF00,
        usage_id: 0x0001,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-jabra",
        id_prefix: "jabra",
    },
    BrandHeadsetModel {
        vid: JABRA_VENDOR_ID,
        pid: 0x24C8,
        name: "Jabra Headset (Link 380)",
        protocol: BrandHeadsetProtocol::JabraGnp {
            address: JABRA_BEHIND_DONGLE,
        },
        usage_page: 0xFF00,
        usage_id: 0x0001,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-jabra",
        id_prefix: "jabra",
    },
    BrandHeadsetModel {
        vid: JABRA_VENDOR_ID,
        pid: 0x24C9,
        name: "Jabra Headset (Link 380)",
        protocol: BrandHeadsetProtocol::JabraGnp {
            address: JABRA_BEHIND_DONGLE,
        },
        usage_page: 0xFF00,
        usage_id: 0x0001,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-jabra",
        id_prefix: "jabra",
    },
    BrandHeadsetModel {
        vid: JABRA_VENDOR_ID,
        pid: 0x24CA,
        name: "Jabra Headset (Link 380)",
        protocol: BrandHeadsetProtocol::JabraGnp {
            address: JABRA_BEHIND_DONGLE,
        },
        usage_page: 0xFF00,
        usage_id: 0x0001,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-jabra",
        id_prefix: "jabra",
    },
    BrandHeadsetModel {
        vid: JABRA_VENDOR_ID,
        pid: 0x2E50,
        name: "Jabra Headset (Link 390)",
        protocol: BrandHeadsetProtocol::JabraGnp {
            address: JABRA_BEHIND_DONGLE,
        },
        usage_page: 0xFF00,
        usage_id: 0x0005,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-jabra",
        id_prefix: "jabra",
    },
    BrandHeadsetModel {
        vid: JABRA_VENDOR_ID,
        pid: 0x2E51,
        name: "Jabra Headset (Link 390)",
        protocol: BrandHeadsetProtocol::JabraGnp {
            address: JABRA_BEHIND_DONGLE,
        },
        usage_page: 0xFF00,
        usage_id: 0x0005,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-jabra",
        id_prefix: "jabra",
    },
    BrandHeadsetModel {
        vid: JABRA_VENDOR_ID,
        pid: 0x2E56,
        name: "Jabra Headset (Link 390)",
        protocol: BrandHeadsetProtocol::JabraGnp {
            address: JABRA_BEHIND_DONGLE,
        },
        usage_page: 0xFF00,
        usage_id: 0x0005,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-jabra",
        id_prefix: "jabra",
    },
    BrandHeadsetModel {
        vid: JABRA_VENDOR_ID,
        pid: 0x2E57,
        name: "Jabra Headset (Link 390)",
        protocol: BrandHeadsetProtocol::JabraGnp {
            address: JABRA_BEHIND_DONGLE,
        },
        usage_page: 0xFF00,
        usage_id: 0x0005,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-jabra",
        id_prefix: "jabra",
    },
    BrandHeadsetModel {
        vid: JABRA_VENDOR_ID,
        pid: 0x2517,
        name: "Jabra Evolve2 65 Flex",
        protocol: BrandHeadsetProtocol::JabraGnp {
            address: JABRA_ON_USB,
        },
        usage_page: 0xFF00,
        usage_id: 0x0001,
        interface_number: -1,
        connection: ConnectionKind::WiredUsb,
        source: "hid-jabra",
        id_prefix: "jabra",
    },
    BrandHeadsetModel {
        vid: JABRA_VENDOR_ID,
        pid: 0x2518,
        name: "Jabra Evolve2 65 Flex",
        protocol: BrandHeadsetProtocol::JabraGnp {
            address: JABRA_ON_USB,
        },
        usage_page: 0xFF00,
        usage_id: 0x0001,
        interface_number: -1,
        connection: ConnectionKind::WiredUsb,
        source: "hid-jabra",
        id_prefix: "jabra",
    },
    BrandHeadsetModel {
        vid: JABRA_VENDOR_ID,
        pid: 0x2519,
        name: "Jabra Evolve2 65 Flex",
        protocol: BrandHeadsetProtocol::JabraGnp {
            address: JABRA_ON_USB,
        },
        usage_page: 0xFF00,
        usage_id: 0x0001,
        interface_number: -1,
        connection: ConnectionKind::WiredUsb,
        source: "hid-jabra",
        id_prefix: "jabra",
    },
    BrandHeadsetModel {
        vid: JABRA_VENDOR_ID,
        pid: 0x2546,
        name: "Jabra Evolve3 75",
        protocol: BrandHeadsetProtocol::JabraGnp {
            address: JABRA_ON_USB,
        },
        usage_page: 0xFF00,
        usage_id: 0x0005,
        interface_number: -1,
        connection: ConnectionKind::WiredUsb,
        source: "hid-jabra",
        id_prefix: "jabra",
    },
    BrandHeadsetModel {
        vid: JABRA_VENDOR_ID,
        pid: 0x2547,
        name: "Jabra Evolve3 75",
        protocol: BrandHeadsetProtocol::JabraGnp {
            address: JABRA_ON_USB,
        },
        usage_page: 0xFF00,
        usage_id: 0x0005,
        interface_number: -1,
        connection: ConnectionKind::WiredUsb,
        source: "hid-jabra",
        id_prefix: "jabra",
    },
    BrandHeadsetModel {
        vid: JABRA_VENDOR_ID,
        pid: 0x2548,
        name: "Jabra Evolve3 75",
        protocol: BrandHeadsetProtocol::JabraGnp {
            address: JABRA_ON_USB,
        },
        usage_page: 0xFF00,
        usage_id: 0x0005,
        interface_number: -1,
        connection: ConnectionKind::WiredUsb,
        source: "hid-jabra",
        id_prefix: "jabra",
    },
    // ---- Poly / Plantronics BT600 ----
    BrandHeadsetModel {
        vid: POLY_VENDOR_ID,
        pid: 0x02EE,
        name: "Poly Voyager (BT600)",
        protocol: BrandHeadsetProtocol::PolyBt600,
        usage_page: 0xFFA2,
        usage_id: 0x0003,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-poly",
        id_prefix: "poly",
    },
    BrandHeadsetModel {
        vid: POLY_VENDOR_ID,
        pid: 0x02F7,
        name: "Poly Voyager (BT600)",
        protocol: BrandHeadsetProtocol::PolyBt600,
        usage_page: 0xFFA2,
        usage_id: 0x0003,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-poly",
        id_prefix: "poly",
    },
    // ---- Fractal Design Scape ----
    BrandHeadsetModel {
        vid: FRACTAL_VENDOR_ID,
        pid: 0x0001,
        name: "Fractal Design Scape",
        protocol: BrandHeadsetProtocol::FractalScape,
        usage_page: 0xFF00,
        usage_id: 0x0001,
        interface_number: -1,
        connection: ConnectionKind::UsbDongle,
        source: "hid-fractal",
        id_prefix: "fractal",
    },
    BrandHeadsetModel {
        vid: FRACTAL_VENDOR_ID,
        pid: 0x2001,
        name: "Fractal Design Scape",
        protocol: BrandHeadsetProtocol::FractalScape,
        usage_page: 0xFF00,
        usage_id: 0x0001,
        interface_number: -1,
        connection: ConnectionKind::WiredUsb,
        source: "hid-fractal",
        id_prefix: "fractal",
    },
];

pub fn find_brand_headset_model(vid: u16, pid: u16) -> Option<&'static BrandHeadsetModel> {
    BRAND_HEADSET_MODELS
        .iter()
        .find(|m| m.vid == vid && m.pid == pid)
}

pub fn matches_brand_headset_interface(
    model: &BrandHeadsetModel,
    usage_page: u16,
    usage: u16,
    interface_number: i32,
) -> bool {
    if model.interface_number >= 0
        && interface_number >= 0
        && interface_number != model.interface_number
    {
        return false;
    }

    match model.protocol {
        BrandHeadsetProtocol::JblDeviceInfo => {
            #[cfg(target_os = "linux")]
            {
                let _ = usage;
                usage_page == 0xFF12 || usage_page == 0xFF13 || usage_page == 0
            }
            #[cfg(not(target_os = "linux"))]
            {
                let _ = usage;
                usage_page == 0xFF12 || usage_page == 0xFF13
            }
        }
        BrandHeadsetProtocol::JblLegacyFeature => {
            if model.usage_page == 0 {
                true
            } else {
                #[cfg(target_os = "linux")]
                {
                    let _ = usage;
                    usage_page == model.usage_page || usage_page == 0
                }
                #[cfg(not(target_os = "linux"))]
                {
                    usage_page == model.usage_page
                        && (model.usage_id == 0 || usage == model.usage_id)
                }
            }
        }
        _ => {
            #[cfg(target_os = "linux")]
            {
                let _ = usage;
                usage_page == model.usage_page || usage_page == 0
            }
            #[cfg(not(target_os = "linux"))]
            {
                usage_page == model.usage_page
                    && (model.usage_id == 0 || usage == model.usage_id || usage == 0)
            }
        }
    }
}

/// Validates a HID collection's Report Descriptor lengths/IDs against protocol expectations.
/// Note: `ReportDescriptorInfo` counts payload bytes (excluding the leading 1-byte Report ID).
pub fn matches_brand_headset_descriptor(
    protocol: BrandHeadsetProtocol,
    usage_page: u16,
    desc: Option<&ReportDescriptorInfo>,
) -> bool {
    match protocol {
        BrandHeadsetProtocol::JblDeviceInfo => match desc {
            Some(d) => d.max_feature_bytes() >= 10 && d.max_input_bytes() >= 15,
            None => usage_page == 0xFF12 || usage_page == 0xFF13,
        },
        BrandHeadsetProtocol::JblLegacyFeature => match desc {
            Some(d) => d.max_feature_bytes() >= 1,
            None => false,
        },
        BrandHeadsetProtocol::FractalScape => match desc {
            // 0x36BC:0x0001 is shared with non-headset Fractal USB products; require the control collection.
            Some(d) => d.max_output_bytes() >= 3 && d.max_input_bytes() >= 23,
            None => false,
        },
        BrandHeadsetProtocol::AirohaRace { .. } | BrandHeadsetProtocol::AlienwareAw920h => {
            match desc {
                Some(d) if usage_page == 0 => {
                    d.has_output_id(AIROHA_REPORT_OUT) && d.has_input_id(AIROHA_REPORT_IN)
                }
                _ => true,
            }
        }
        BrandHeadsetProtocol::JabraGnp { .. } => match desc {
            Some(d) if usage_page == 0 => d.has_output_id(0x05) && d.has_input_id(0x05),
            _ => true,
        },
        BrandHeadsetProtocol::PolyBt600 => match desc {
            Some(d) if usage_page == 0 => d.has_output_id(0x07) && d.has_input_id(0x07),
            _ => true,
        },
    }
}

// ---------------------------------------------------------------------------
// Shared Airoha / Alienware control-pipe transport (report 0x06 out / 0x07 in)
// ---------------------------------------------------------------------------

const AIROHA_REPORT_OUT: u8 = 0x06;
const AIROHA_REPORT_IN: u8 = 0x07;
const AIROHA_REPORT_LEN: usize = 62;
const AIROHA_ROUTE_HEADSET: u8 = 0x80;

const RACE_START: u8 = 0x05;
const RACE_REQUEST: u8 = 0x5A;
const RACE_ACK: u8 = 0x5B;
const RACE_RESULT: u8 = 0x5D;
const RACE_BATTERY_ID: u16 = 0x0CD6;

/// Whether a control-pipe input report `0x07` carries no new payload (`07 00 ..`).
pub fn is_empty_control_report(report: &[u8]) -> bool {
    report.get(1).is_none_or(|&length| length == 0)
}

/// Filters stale reports held by an Airoha or Alienware dongle across requests.
/// Once the dongle yields an empty report, subsequent matching bytes are treated as fresh.
pub fn is_news_control_report(report: &[u8], held: &mut Vec<u8>) -> bool {
    if is_empty_control_report(report) {
        held.clear();
        return false;
    }
    held.is_empty() || report != held.as_slice()
}

fn read_control_report_07(dev: &HidDevice, info: &DeviceInfo) -> Option<Vec<u8>> {
    let mut buf = [0u8; AIROHA_REPORT_LEN];
    buf[0] = AIROHA_REPORT_IN;
    let n = crate::get_control_input_report(dev, info, &mut buf)?;
    Some(buf[..n].to_vec())
}

enum ControlEvent<'a> {
    AttemptStart,
    Report(&'a [u8]),
}

struct ControlPipePoll {
    attempts: usize,
    wait_ms: u64,
    every_ms: u64,
}

fn query_control_pipe_06_07<T>(
    dev: &HidDevice,
    info: &DeviceInfo,
    request: &[u8],
    poll: ControlPipePoll,
    mut on_event: impl FnMut(ControlEvent<'_>) -> Option<T>,
) -> Option<T> {
    for _ in 0..poll.attempts {
        let _ = on_event(ControlEvent::AttemptStart);
        let mut held = Vec::new();
        for _ in 0..8 {
            let report = read_control_report_07(dev, info)?;
            if is_empty_control_report(&report) {
                held.clear();
                break;
            }
            held = report;
        }
        if dev.write(request).is_err() {
            return None;
        }
        let deadline = Instant::now() + Duration::from_millis(poll.wait_ms);
        while Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(poll.every_ms));
            let Some(report) = read_control_report_07(dev, info) else {
                continue;
            };
            if !is_news_control_report(&report, &mut held) {
                continue;
            }
            if let Some(parsed) = on_event(ControlEvent::Report(&report)) {
                return Some(parsed);
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Protocol 1: Airoha RACE (Audeze Maxwell / Maxwell 2, AKG N9 Hybrid, Skullcandy PLYR)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaceAnswer {
    Level(u8),
    Refused,
}

/// Builds a 62-byte Airoha RACE output report (`06 <n> 80 05 5A <len LE> <id LE> <payload>`).
pub fn build_race_request(id: u16, payload: &[u8]) -> [u8; 62] {
    let mut report = [0u8; AIROHA_REPORT_LEN];
    let payload_len = payload.len().min(AIROHA_REPORT_LEN - 9);
    let msg_len = 6 + payload_len;
    let body_len = (2 + payload_len) as u16;

    report[0] = AIROHA_REPORT_OUT;
    report[1] = msg_len as u8;
    report[2] = AIROHA_ROUTE_HEADSET;
    report[3] = RACE_START;
    report[4] = RACE_REQUEST;
    report[5..7].copy_from_slice(&body_len.to_le_bytes());
    report[7..9].copy_from_slice(&id.to_le_bytes());
    report[9..9 + payload_len].copy_from_slice(&payload[..payload_len]);
    report
}

/// Extracts only the valid byte slice of an input report `0x07`, ignoring stale tail bytes.
pub fn extract_race_fragment(report: &[u8]) -> &[u8] {
    if report.len() < 3 || report[0] != AIROHA_REPORT_IN {
        return &[];
    }
    let len = report[1] as usize;
    report.get(3..3 + len).unwrap_or(&[])
}

/// Scans a reassembled Airoha RACE byte stream for a battery result (`0x0CD6`) or refusal ACK.
pub fn parse_race_battery_stream(stream: &[u8]) -> Option<RaceAnswer> {
    let id = RACE_BATTERY_ID.to_le_bytes();
    let mut i = 0;
    while i + 4 <= stream.len() {
        let kind = stream[i + 1];
        if stream[i] != RACE_START || !(RACE_REQUEST..=RACE_RESULT).contains(&kind) {
            i += 1;
            continue;
        }
        let length = u16::from_le_bytes([stream[i + 2], stream[i + 3]]) as usize;
        let Some(body) = stream.get(i + 4..i + 4 + length) else {
            break;
        };
        if body.len() >= 3 && body[..2] == id {
            match kind {
                RACE_RESULT if body.len() >= 5 && body[2] == 0x00 && body[4] <= 100 => {
                    return Some(RaceAnswer::Level(body[4]));
                }
                RACE_ACK if body[2] != 0x00 => return Some(RaceAnswer::Refused),
                _ => {}
            }
        }
        i += 4 + length;
    }
    None
}

/// First-gen Audeze Maxwell dongles report a product name ending in `"Dongle"` when unlinked.
pub fn audeze_product_indicates_offline(product: Option<&str>) -> bool {
    product.is_some_and(|p| p.trim().to_ascii_lowercase().ends_with("dongle"))
}

pub fn race_answer_to_reading(answer: RaceAnswer, link: RaceLink) -> Option<BrandHeadsetReading> {
    match answer {
        RaceAnswer::Refused => Some(BrandHeadsetReading::Sleeping),
        RaceAnswer::Level(level) => match link {
            RaceLink::Cable => Some(BrandHeadsetReading::Online {
                percent: level,
                charging: ChargingState::Charging,
                name_override: None,
            }),
            // A newly powered-on headset momentarily reports 0% over the dongle.
            _ if level == 0 => None,
            _ => Some(BrandHeadsetReading::Online {
                percent: level,
                charging: ChargingState::Unknown,
                name_override: None,
            }),
        },
    }
}

fn query_airoha_race(
    dev: &HidDevice,
    info: &DeviceInfo,
    link: RaceLink,
    product: Option<&str>,
) -> Option<BrandHeadsetReading> {
    if link == RaceLink::AudezeDongle && audeze_product_indicates_offline(product) {
        return Some(BrandHeadsetReading::Sleeping);
    }

    let request = build_race_request(RACE_BATTERY_ID, &[0x00]);
    let mut stream = Vec::new();
    let answer = query_control_pipe_06_07(
        dev,
        info,
        &request,
        ControlPipePoll {
            attempts: 2,
            wait_ms: 800,
            every_ms: 50,
        },
        |event| match event {
            ControlEvent::AttemptStart => {
                stream.clear();
                None
            }
            ControlEvent::Report(report) => {
                stream.extend_from_slice(extract_race_fragment(report));
                parse_race_battery_stream(&stream)
            }
        },
    )?;
    race_answer_to_reading(answer, link)
}

// ---------------------------------------------------------------------------
// Protocol 2: Alienware AW920H (0x06 out / 0x07 get_input_report)
// ---------------------------------------------------------------------------

pub fn build_alienware_aw920h_request() -> [u8; 62] {
    let mut report = [0u8; AIROHA_REPORT_LEN];
    report[0] = AIROHA_REPORT_OUT;
    report[1] = 0xC0;
    report[2] = 0x0A;
    report
}

/// Parses an Alienware AW920H input report `0x07` (`07 C0 0A 09 00 <linked> <pct> <chg> <crit> .. <crit_pct> <mode> <xor>`).
pub fn parse_alienware_aw920h_reply(d: &[u8]) -> Option<BrandHeadsetReading> {
    if d.len() < 14 || d[..4] != [AIROHA_REPORT_IN, 0xC0, 0x0A, 0x09] || d[6] == 0 {
        return None;
    }
    let checksum = d[3..=12].iter().fold(0u8, |acc, &b| acc ^ b);
    if checksum != d[13] {
        return None;
    }
    if d[5] == 0 {
        return Some(BrandHeadsetReading::Sleeping);
    }
    let level = if d[8] == 1 { d[11] } else { d[6] };
    if level > 100 {
        return None;
    }
    let charging = if d[7] == 1 {
        ChargingState::Charging
    } else {
        ChargingState::Discharging
    };
    Some(BrandHeadsetReading::Online {
        percent: level,
        charging,
        name_override: None,
    })
}

fn query_alienware_aw920h(dev: &HidDevice, info: &DeviceInfo) -> Option<BrandHeadsetReading> {
    let request = build_alienware_aw920h_request();
    query_control_pipe_06_07(
        dev,
        info,
        &request,
        ControlPipePoll {
            attempts: 3,
            wait_ms: 180,
            every_ms: 15,
        },
        |event| match event {
            ControlEvent::AttemptStart => None,
            ControlEvent::Report(report) => parse_alienware_aw920h_reply(report),
        },
    )
}

// ---------------------------------------------------------------------------
// Protocol 3: JBL Quantum (Modern 0x88/0x86 Device Info + Legacy 0x68/0x49)
// ---------------------------------------------------------------------------

const JBL_BATTERY_REQUEST: [u8; 11] = [
    0x88, 0x00, 0xDD, 0x01, 0x00, 0x01, 0x00, 0x02, 0x00, 0x0D, 0x00,
];

pub fn build_jbl_info_request(report_len: usize) -> Vec<u8> {
    let mut req = vec![0u8; report_len.max(JBL_BATTERY_REQUEST.len())];
    req[..JBL_BATTERY_REQUEST.len()].copy_from_slice(&JBL_BATTERY_REQUEST);
    req
}

pub fn is_jbl_info_reply(d: &[u8]) -> bool {
    d.len() >= 16
        && d[..6] == [0x86, 0x00, 0xDD, 0x01, 0x00, 0x01]
        && (d[10] & 0x80 != 0 || (d[11..13] == [0x0D, 0x00] && d[13..15] != [0x00, 0x00]))
}

/// Parses a JBL Quantum modern `0x86 00 DD` battery info reply (bit 7 of byte 15 = charging).
pub fn parse_jbl_info_reply(d: &[u8]) -> Option<BrandHeadsetReading> {
    if !is_jbl_info_reply(d) {
        return None;
    }
    if d[10] & 0x80 != 0 {
        return Some(BrandHeadsetReading::Sleeping);
    }
    let level = d[15] & 0x7F;
    if level > 100 {
        return None;
    }
    let charging = if d[15] & 0x80 != 0 {
        ChargingState::Charging
    } else {
        ChargingState::Discharging
    };
    Some(BrandHeadsetReading::Online {
        percent: level,
        charging,
        name_override: None,
    })
}

fn query_jbl_device_info(
    dev: &HidDevice,
    desc: Option<&ReportDescriptorInfo>,
) -> Option<BrandHeadsetReading> {
    // Drain stale input reports before issuing the feature query.
    let mut buf = [0u8; 64];
    for _ in 0..4 {
        match dev.read_timeout(&mut buf, 10) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
    }

    let feat_len = desc
        .and_then(|d| d.feature_bytes.get(&0x88).copied())
        .map(|payload| payload + 1)
        .unwrap_or(64);
    let req = build_jbl_info_request(feat_len);
    if dev.send_feature_report(&req).is_err() {
        return None;
    }

    for _ in 0..8 {
        let Ok(n) = dev.read_timeout(&mut buf, 200) else {
            break;
        };
        if n == 0 {
            break;
        }
        if let Some(reading) = parse_jbl_info_reply(&buf[..n]) {
            return Some(reading);
        }
    }
    None
}

/// Extracts the payload byte of a legacy JBL one-byte feature report (`0x68` link / `0x49` level).
pub fn parse_jbl_feature_byte(report: &[u8], expected_id: u8) -> Option<u8> {
    if report.len() >= 2 && report[0] == expected_id {
        Some(report[1])
    } else {
        None
    }
}

pub fn parse_jbl_legacy_reading(
    link: Option<u8>,
    level: Option<u8>,
) -> Option<BrandHeadsetReading> {
    if link != Some(1) {
        return Some(BrandHeadsetReading::Sleeping);
    }
    match level {
        Some(percent @ 1..=100) => Some(BrandHeadsetReading::Online {
            percent,
            charging: ChargingState::Unknown,
            name_override: None,
        }),
        _ => None,
    }
}

fn read_jbl_legacy_feature(
    dev: &HidDevice,
    report_id: u8,
    desc: Option<&ReportDescriptorInfo>,
) -> Option<u8> {
    let report_len = desc
        .and_then(|d| {
            d.feature_bytes.get(&report_id).copied().or_else(|| {
                let max = d.max_feature_bytes();
                (max > 0).then_some(max)
            })
        })
        .map(|payload| payload + 1)
        .unwrap_or(64)
        .clamp(2, 64);
    let mut buf = vec![0u8; report_len];
    buf[0] = report_id;
    let n = dev.get_feature_report(&mut buf).ok()?;
    parse_jbl_feature_byte(&buf[..n], report_id)
}

fn query_jbl_legacy_feature(
    dev: &HidDevice,
    desc: Option<&ReportDescriptorInfo>,
) -> Option<BrandHeadsetReading> {
    let link = read_jbl_legacy_feature(dev, 0x68, desc);
    if link != Some(1) {
        return Some(BrandHeadsetReading::Sleeping);
    }
    let level = read_jbl_legacy_feature(dev, 0x49, desc);
    parse_jbl_legacy_reading(link, level)
}

// ---------------------------------------------------------------------------
// Protocol 4: Jabra GN Protocol (Report 0x05)
// ---------------------------------------------------------------------------

const JABRA_REPORT_ID: u8 = 0x05;
const JABRA_HOST: u8 = 0x00;
const JABRA_GET: u8 = 1;
const JABRA_RESPONSE: u8 = 3;
const JABRA_REFUSAL: u8 = 0xFE;
const JABRA_BATTERY_CMD: (u8, u8) = (0x12, 0x02);
const JABRA_NAME_CMD: (u8, u8) = (0x02, 0x00);

static JABRA_SEQ: AtomicU8 = AtomicU8::new(0x40);

pub fn build_jabra_request(to: u8, seq: u8, (command, sub): (u8, u8)) -> [u8; 64] {
    let mut report = [0u8; 64];
    report[0] = JABRA_REPORT_ID;
    report[1] = to;
    report[2] = JABRA_HOST;
    report[3] = seq;
    report[4] = (JABRA_GET << 6) | 6;
    report[5] = command;
    report[6] = sub;
    report
}

pub fn is_jabra_reply(d: &[u8], from: u8, seq: u8, (command, sub): (u8, u8)) -> bool {
    d.len() >= 7
        && d[0] == JABRA_REPORT_ID
        && d[1] == JABRA_HOST
        && d[3] == seq
        && (d[4] >> 6) == JABRA_RESPONSE
        && (d[5] == JABRA_REFUSAL || (d[2] == from && d[5] == command && d[6] == sub))
}

fn jabra_payload(d: &[u8]) -> &[u8] {
    let length = (d[4] & 0x3F) as usize;
    if length < 6 {
        return &[];
    }
    d.get(7..1 + length).unwrap_or(&[])
}

pub fn parse_jabra_battery(d: &[u8]) -> Option<BrandHeadsetReading> {
    if d.len() < 7 {
        return None;
    }
    if d[5] == JABRA_REFUSAL {
        return Some(BrandHeadsetReading::Sleeping);
    }
    let payload = jabra_payload(d);
    if payload.len() < 2 || payload[1] > 100 {
        return None;
    }
    let charging = if payload[0] & 0x01 != 0 {
        ChargingState::Charging
    } else {
        ChargingState::Discharging
    };
    Some(BrandHeadsetReading::Online {
        percent: payload[1],
        charging,
        name_override: None,
    })
}

pub fn parse_jabra_name(d: &[u8]) -> Option<String> {
    if d.len() < 7 || d[5] == JABRA_REFUSAL {
        return None;
    }
    let payload = jabra_payload(d);
    let n = *payload.first()? as usize;
    let raw = std::str::from_utf8(payload.get(1..1 + n)?).ok()?;
    let name = raw.trim_end_matches('\0').trim();
    if name.is_empty() || name.chars().any(char::is_control) {
        return None;
    }
    if name.to_ascii_lowercase().starts_with("jabra") {
        Some(name.to_string())
    } else {
        Some(format!("Jabra {name}"))
    }
}

fn jabra_exchange(
    dev: &HidDevice,
    address: u8,
    what: (u8, u8),
    timeout_ms: i32,
) -> Option<Vec<u8>> {
    let seq = JABRA_SEQ.fetch_add(1, Ordering::Relaxed);
    let req = build_jabra_request(address, seq, what);
    if dev.write(&req).is_err() {
        return None;
    }

    let mut buf = [0u8; 64];
    for _ in 0..16 {
        let Ok(n) = dev.read_timeout(&mut buf, timeout_ms) else {
            break;
        };
        if n == 0 {
            break;
        }
        if is_jabra_reply(&buf[..n], address, seq, what) {
            return Some(buf[..n].to_vec());
        }
    }
    None
}

fn query_jabra(dev: &HidDevice, address: u8) -> Option<BrandHeadsetReading> {
    let reply = jabra_exchange(dev, address, JABRA_BATTERY_CMD, 250)?;
    match parse_jabra_battery(&reply)? {
        BrandHeadsetReading::Online {
            percent, charging, ..
        } if address == JABRA_BEHIND_DONGLE => {
            let name_override = jabra_exchange(dev, address, JABRA_NAME_CMD, 150)
                .and_then(|r| parse_jabra_name(&r));
            Some(BrandHeadsetReading::Online {
                percent,
                charging,
                name_override,
            })
        }
        other => Some(other),
    }
}

// ---------------------------------------------------------------------------
// Protocol 5: Poly / Plantronics BT600 (Report 0x07)
// ---------------------------------------------------------------------------

const POLY_ADAPTER: u8 = 0x00;
const POLY_HEADSET: u8 = 0x20;
const POLY_FROM_HEADSET: u8 = 0x02;
const POLY_HELLO: u8 = 0x01;
const POLY_HELLO_ACK: u8 = 0x08;
const POLY_GET: u8 = 0x02;
const POLY_GET_REPLY: u8 = 0x03;
const POLY_BATTERY: (u8, u8) = (0x0A, 0x1A);
const POLY_SESSION: (u8, u8) = (0x01, 0x02);
const POLY_MAX_READS: usize = 24;

pub fn build_poly_frame(op: u8, (group, item): (u8, u8), to: u8) -> [u8; 64] {
    let mut report = [0u8; 64];
    let length = if op == POLY_GET { 0x06 } else { 0x07 };
    report[0] = 0x07;
    report[1] = 0x01;
    report[2] = 0x01;
    report[3] = 0x10;
    report[4] = length;
    report[5] = to;
    report[6] = 0x00;
    report[7] = 0x00;
    report[8] = op;
    report[9] = group;
    report[10] = item;
    report
}

pub fn is_poly_reply(d: &[u8], op: u8, (group, item): (u8, u8), from: u8) -> bool {
    d.len() > 10
        && d[..4] == [0x07, 0x01, 0x01, 0x10]
        && d[5] == from
        && d[8] == op
        && d[9] == group
        && d[10] == item
}

/// Parses a Poly BT600 battery reply: `<level> <number of levels> <charging>`.
pub fn parse_poly_battery(d: &[u8]) -> Option<BrandHeadsetReading> {
    let level = u16::from(*d.get(11)?);
    let levels = u16::from(*d.get(12)?);
    if levels < 2 || level >= levels {
        return None;
    }
    let percent = ((level * 100) / (levels - 1)) as u8;
    let charging = match d.get(13) {
        Some(&0) => ChargingState::Discharging,
        Some(_) => ChargingState::Charging,
        None => ChargingState::Unknown,
    };
    Some(BrandHeadsetReading::Online {
        percent,
        charging,
        name_override: None,
    })
}

fn poly_exchange(
    dev: &HidDevice,
    request: &[u8; 64],
    reply_op: u8,
    setting: (u8, u8),
    from: u8,
) -> Option<Vec<u8>> {
    if dev.write(request).is_err() {
        return None;
    }
    let mut buf = [0u8; 64];
    for _ in 0..POLY_MAX_READS {
        let Ok(n) = dev.read_timeout(&mut buf, 150) else {
            break;
        };
        if n == 0 {
            break;
        }
        if is_poly_reply(&buf[..n], reply_op, setting, from) {
            return Some(buf[..n].to_vec());
        }
    }
    None
}

fn query_poly_bt600(dev: &HidDevice) -> Option<BrandHeadsetReading> {
    // Session open sequence (read-only channel setup, modifies no headset settings).
    let _ = dev.write(&[0x06, 0x01]);
    let adapter_hello = build_poly_frame(POLY_HELLO, POLY_SESSION, POLY_ADAPTER);
    let _ = poly_exchange(
        dev,
        &adapter_hello,
        POLY_HELLO_ACK,
        POLY_SESSION,
        POLY_ADAPTER,
    );

    let headset_hello = build_poly_frame(POLY_HELLO, POLY_SESSION, POLY_HEADSET);
    if poly_exchange(
        dev,
        &headset_hello,
        POLY_HELLO_ACK,
        POLY_SESSION,
        POLY_FROM_HEADSET,
    )
    .is_none()
    {
        return Some(BrandHeadsetReading::Sleeping);
    }

    let battery_req = build_poly_frame(POLY_GET, POLY_BATTERY, POLY_HEADSET);
    let reply = poly_exchange(
        dev,
        &battery_req,
        POLY_GET_REPLY,
        POLY_BATTERY,
        POLY_FROM_HEADSET,
    )?;
    parse_poly_battery(&reply)
}

// ---------------------------------------------------------------------------
// Protocol 6: Fractal Design Scape (0x02 <who> 0x21)
// ---------------------------------------------------------------------------

const FRACTAL_DONGLE: u8 = 0x11;
const FRACTAL_HEADSET: u8 = 0xF1;
const FRACTAL_GET_STATE: u8 = 0x21;

pub fn is_fractal_state_reply(d: &[u8], who: u8) -> bool {
    d.len() >= 24 && d[..3] == [0x02, who, FRACTAL_GET_STATE]
}

pub fn parse_fractal_battery(d: &[u8]) -> Option<BrandHeadsetReading> {
    if !is_fractal_state_reply(d, FRACTAL_HEADSET) || d[15] > 100 {
        return None;
    }
    let charging = if d[23] == 1 {
        ChargingState::Charging
    } else {
        ChargingState::Discharging
    };
    Some(BrandHeadsetReading::Online {
        percent: d[15],
        charging,
        name_override: None,
    })
}

fn query_fractal_scape(dev: &HidDevice, is_dongle: bool) -> Option<BrandHeadsetReading> {
    if is_dongle {
        let linked = crate::write_and_read_matching(
            dev,
            &[0x02, FRACTAL_DONGLE, FRACTAL_GET_STATE],
            64,
            200,
            8,
            |d| is_fractal_state_reply(d, FRACTAL_DONGLE).then(|| d[4] == 1),
        );
        if linked != Some(true) {
            return Some(BrandHeadsetReading::Sleeping);
        }
    }

    crate::write_and_read_matching(
        dev,
        &[0x02, FRACTAL_HEADSET, FRACTAL_GET_STATE],
        64,
        200,
        8,
        parse_fractal_battery,
    )
}

// ---------------------------------------------------------------------------
// Public Vendor Poller
// ---------------------------------------------------------------------------

pub fn poll_airoha_or_brand_headset_with_status(
    dev: &HidDevice,
    info: &DeviceInfo,
    now: u64,
) -> VendorPollStatus {
    let Some(model) = find_brand_headset_model(info.vendor_id(), info.product_id()) else {
        return VendorPollStatus::NotApplicable;
    };

    if !matches_brand_headset_interface(
        model,
        info.usage_page(),
        info.usage(),
        info.interface_number(),
    ) {
        return VendorPollStatus::NotApplicable;
    }

    let desc = inspect_device_reports(dev);
    if !matches_brand_headset_descriptor(model.protocol, info.usage_page(), desc.as_ref()) {
        return VendorPollStatus::NotApplicable;
    }

    let reading = match model.protocol {
        BrandHeadsetProtocol::AirohaRace { link } => {
            query_airoha_race(dev, info, link, info.product_string())
        }
        BrandHeadsetProtocol::AlienwareAw920h => query_alienware_aw920h(dev, info),
        BrandHeadsetProtocol::JblDeviceInfo => query_jbl_device_info(dev, desc.as_ref()),
        BrandHeadsetProtocol::JblLegacyFeature => query_jbl_legacy_feature(dev, desc.as_ref()),
        BrandHeadsetProtocol::JabraGnp { address } => query_jabra(dev, address),
        BrandHeadsetProtocol::PolyBt600 => query_poly_bt600(dev),
        BrandHeadsetProtocol::FractalScape => {
            query_fractal_scape(dev, model.connection == ConnectionKind::UsbDongle)
        }
    };

    match reading {
        Some(BrandHeadsetReading::Online {
            percent,
            charging,
            name_override,
        }) => {
            let serial = crate::device_serial_or_vid_pid(info);
            let id = format!("{}:{:04x}:{serial}", model.id_prefix, model.pid);
            let raw_name = Some(
                name_override
                    .or_else(|| crate::clean_product_name(info))
                    .unwrap_or_else(|| model.name.to_string()),
            );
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
        Some(BrandHeadsetReading::Sleeping) | None => {
            VendorPollStatus::Sleeping(format!("{} headset powered off or sleeping", model.name))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const RACE_ACK_OK: [u8; 7] = [0x05, 0x5B, 0x03, 0x00, 0xD6, 0x0C, 0x00];
    const RACE_RESULT_62: [u8; 9] = [0x05, 0x5D, 0x05, 0x00, 0xD6, 0x0C, 0x00, 0x00, 0x3E];

    fn pad(len: usize, bytes: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; len];
        let n = bytes.len().min(len);
        out[..n].copy_from_slice(&bytes[..n]);
        out
    }

    fn report_07(fragment: &[u8], stale_tail: &[u8]) -> Vec<u8> {
        let mut raw = vec![0x07, fragment.len() as u8, 0x80];
        raw.extend_from_slice(fragment);
        raw.extend_from_slice(stale_tail);
        pad(62, &raw)
    }

    fn make_desc(
        input: &[(u8, usize)],
        output: &[(u8, usize)],
        feature: &[(u8, usize)],
    ) -> ReportDescriptorInfo {
        ReportDescriptorInfo {
            input_bytes: input.iter().copied().collect::<BTreeMap<_, _>>(),
            output_bytes: output.iter().copied().collect::<BTreeMap<_, _>>(),
            feature_bytes: feature.iter().copied().collect::<BTreeMap<_, _>>(),
        }
    }

    fn make_aw920h(
        linked: u8,
        level: u8,
        charging: u8,
        critical: u8,
        critical_level: u8,
    ) -> Vec<u8> {
        let mut r = vec![
            0x07,
            0xC0,
            0x0A,
            0x09,
            0x00,
            linked,
            level,
            charging,
            critical,
            0x1C,
            0x10,
            critical_level,
            0x02,
        ];
        let xor = r[3..=12].iter().fold(0u8, |acc, &b| acc ^ b);
        r.push(xor);
        pad(62, &r)
    }

    fn make_jbl_info(status_hi: u8, feature: u8, size: u8, value: u8) -> Vec<u8> {
        pad(
            64,
            &[
                0x86, 0x00, 0xDD, 0x01, 0x00, 0x01, 0x00, 0x05, 0x00, 0x00, status_hi, feature,
                0x00, size, 0x00, value,
            ],
        )
    }

    fn make_fractal(who: u8, linked: u8, level: u8, cable: u8) -> Vec<u8> {
        let mut r = pad(64, &[0x02, who, FRACTAL_GET_STATE]);
        r[4] = linked;
        r[15] = level;
        r[23] = cable;
        r
    }

    #[test]
    fn registry_covers_all_brand_headsets() {
        let expected = [
            (AUDEZE_VENDOR_ID, 0x4B18),
            (AUDEZE_VENDOR_ID, 0x4B19),
            (AUDEZE_VENDOR_ID, 0x4B1A),
            (AUDEZE_VENDOR_ID, 0x4B1E),
            (AUDEZE_VENDOR_ID, 0x4B28),
            (AUDEZE_VENDOR_ID, 0x4B29),
            (AUDEZE_VENDOR_ID, 0x4BA9),
            (HARMAN_VENDOR_ID, 0x20D9),
            (SKULLCANDY_VENDOR_ID, 0x3210),
            (SKULLCANDY_VENDOR_ID, 0x5310),
            (DELL_ALIENWARE_VENDOR_ID, 0xA515),
            (HARMAN_VENDOR_ID, 0x2125),
            (HARMAN_VENDOR_ID, 0x2126),
            (HARMAN_VENDOR_ID, 0x213B),
            (HARMAN_VENDOR_ID, 0x213D),
            (HARMAN_VENDOR_ID, 0x2127),
            (HARMAN_VENDOR_ID, 0x2128),
            (HARMAN_VENDOR_ID, 0x213E),
            (HARMAN_VENDOR_ID, 0x2140),
            (HARMAN_VENDOR_ID, 0x218D),
            (HARMAN_VENDOR_ID, 0x218E),
            (HARMAN_VENDOR_ID, 0x21A7),
            (HARMAN_VENDOR_ID, 0x21A9),
            (HARMAN_VENDOR_ID, 0x219A),
            (HARMAN_VENDOR_ID, 0x219B),
            (HARMAN_VENDOR_ID, 0x206B),
            (HARMAN_VENDOR_ID, 0x2115),
            (HARMAN_VENDOR_ID, 0x205C),
            (HARMAN_VENDOR_ID, 0x2069),
            (HARMAN_VENDOR_ID, 0x2088),
            (JABRA_VENDOR_ID, 0x24C7),
            (JABRA_VENDOR_ID, 0x2E50),
            (JABRA_VENDOR_ID, 0x2517),
            (JABRA_VENDOR_ID, 0x2546),
            (POLY_VENDOR_ID, 0x02EE),
            (POLY_VENDOR_ID, 0x02F7),
            (FRACTAL_VENDOR_ID, 0x0001),
            (FRACTAL_VENDOR_ID, 0x2001),
        ];

        for (vid, pid) in expected {
            assert!(
                find_brand_headset_model(vid, pid).is_some(),
                "missing model {vid:04X}:{pid:04X}"
            );
        }
        assert!(find_brand_headset_model(0x1234, 0x5678).is_none());
    }

    #[test]
    fn race_request_fragmentation_stale_filter_and_refusal() {
        let req = build_race_request(RACE_BATTERY_ID, &[0x00]);
        assert_eq!(
            &req[..10],
            &[0x06, 0x07, 0x80, 0x05, 0x5A, 0x03, 0x00, 0xD6, 0x0C, 0x00]
        );
        assert!(req[10..].iter().all(|&b| b == 0));

        // Combined ACK + RESULT (Maxwell 2 capture: 51%)
        let maxwell2 = pad(
            62,
            &[
                0x07, 0x10, 0x80, 0x05, 0x5B, 0x03, 0x00, 0xD6, 0x0C, 0x00, 0x05, 0x5D, 0x05, 0x00,
                0xD6, 0x0C, 0x00, 0x00, 0x33,
            ],
        );
        assert_eq!(
            parse_race_battery_stream(extract_race_fragment(&maxwell2)),
            Some(RaceAnswer::Level(51))
        );

        // Fragmented result split across two 0x07 reports (AKG N9 Hybrid: 50%)
        let mut stream = extract_race_fragment(&report_07(&RACE_ACK_OK, &[])).to_vec();
        assert!(parse_race_battery_stream(&stream).is_none());
        let split_res = [0x05, 0x5D, 0x05, 0x00, 0xD6, 0x0C, 0x00, 0x00, 0x32];
        stream.extend_from_slice(extract_race_fragment(&report_07(&split_res[..4], &[])));
        assert!(parse_race_battery_stream(&stream).is_none());
        stream.extend_from_slice(extract_race_fragment(&report_07(&split_res[4..], &[])));
        assert_eq!(
            parse_race_battery_stream(&stream),
            Some(RaceAnswer::Level(50))
        );

        // Unrelated RACE messages skipped around battery result
        let other_msg = [0x05, 0x5B, 0x06, 0x00, 0x01, 0x09, 0x22, 0x00, 0x00, 0xFF];
        let mixed = [other_msg.as_slice(), &RACE_RESULT_62, &other_msg].concat();
        assert_eq!(
            parse_race_battery_stream(&mixed),
            Some(RaceAnswer::Level(62))
        );

        // Stale bytes past report[1] ignored
        let stale_zero = report_07(&[], &RACE_RESULT_62);
        assert!(extract_race_fragment(&stale_zero).is_empty());
        let stale_ack_only = report_07(&RACE_ACK_OK, &RACE_RESULT_62);
        assert!(parse_race_battery_stream(extract_race_fragment(&stale_ack_only)).is_none());

        // Held stale report filtering (`is_news_control_report`)
        let reply = report_07(&[RACE_ACK_OK.as_slice(), &RACE_RESULT_62].concat(), &[]);
        let empty = pad(62, &[0x07, 0x00, 0x80]);
        let mut held = reply.clone();
        assert!(!is_news_control_report(&reply, &mut held));
        assert!(!is_news_control_report(&empty, &mut held));
        assert!(is_news_control_report(&reply, &mut held));

        // Refusal ACK, error status, and >100%
        assert_eq!(
            parse_race_battery_stream(&[0x05, 0x5B, 0x03, 0x00, 0xD6, 0x0C, 0x02]),
            Some(RaceAnswer::Refused)
        );
        assert!(
            parse_race_battery_stream(&[0x05, 0x5D, 0x05, 0x00, 0xD6, 0x0C, 0x01, 0x00, 50])
                .is_none()
        );
        assert!(
            parse_race_battery_stream(&[0x05, 0x5D, 0x05, 0x00, 0xD6, 0x0C, 0x00, 0x00, 101])
                .is_none()
        );

        // Audeze offline product name heuristic & cable charging
        assert!(audeze_product_indicates_offline(Some(
            "Audeze Maxwell Dongle"
        )));
        assert!(audeze_product_indicates_offline(Some(
            "Audeze Maxwell XBOX Dongle "
        )));
        assert!(!audeze_product_indicates_offline(Some(
            "Audeze Maxwell HID"
        )));
        assert_eq!(
            race_answer_to_reading(RaceAnswer::Level(62), RaceLink::Cable),
            Some(BrandHeadsetReading::Online {
                percent: 62,
                charging: ChargingState::Charging,
                name_override: None,
            })
        );
        assert!(race_answer_to_reading(RaceAnswer::Level(0), RaceLink::AudezeDongle).is_none());
        assert_eq!(
            race_answer_to_reading(RaceAnswer::Refused, RaceLink::Dongle),
            Some(BrandHeadsetReading::Sleeping)
        );
    }

    #[test]
    fn alienware_aw920h_checksum_critical_and_unlinked() {
        let captured = pad(
            62,
            &[
                0x07, 0xC0, 0x0A, 0x09, 0x00, 0x01, 0x5F, 0x00, 0x00, 0x1C, 0x10, 0x5F, 0x02, 0x06,
            ],
        );
        assert_eq!(
            parse_alienware_aw920h_reply(&captured),
            Some(BrandHeadsetReading::Online {
                percent: 95,
                charging: ChargingState::Discharging,
                name_override: None,
            })
        );

        assert_eq!(
            parse_alienware_aw920h_reply(&make_aw920h(1, 40, 1, 0, 40)),
            Some(BrandHeadsetReading::Online {
                percent: 40,
                charging: ChargingState::Charging,
                name_override: None,
            })
        );

        // Critical battery reads percentage from byte 11
        assert_eq!(
            parse_alienware_aw920h_reply(&make_aw920h(1, 5, 0, 1, 3)),
            Some(BrandHeadsetReading::Online {
                percent: 3,
                charging: ChargingState::Discharging,
                name_override: None,
            })
        );

        // Unlinked headset
        assert_eq!(
            parse_alienware_aw920h_reply(&make_aw920h(0, 80, 0, 0, 80)),
            Some(BrandHeadsetReading::Sleeping)
        );

        // Bad checksum, zero level, over 100, and empty reply rejected
        let mut bad_xor = make_aw920h(1, 95, 0, 0, 95);
        bad_xor[13] ^= 0x01;
        assert!(parse_alienware_aw920h_reply(&bad_xor).is_none());
        assert!(parse_alienware_aw920h_reply(&make_aw920h(1, 0, 0, 0, 0)).is_none());
        assert!(parse_alienware_aw920h_reply(&make_aw920h(1, 101, 0, 0, 0)).is_none());
        assert!(parse_alienware_aw920h_reply(&pad(62, &[0x07, 0x00, 0x80])).is_none());
    }

    #[test]
    fn jbl_modern_device_info_and_legacy_feature_reports() {
        let req = build_jbl_info_request(64);
        assert_eq!(req.len(), 64);
        assert_eq!(&req[..11], &JBL_BATTERY_REQUEST);
        assert!(req[11..].iter().all(|&b| b == 0));

        // Modern 0x86 00 DD replies
        let discharging = make_jbl_info(0x00, 0x0D, 0x01, 85);
        assert_eq!(
            parse_jbl_info_reply(&discharging),
            Some(BrandHeadsetReading::Online {
                percent: 85,
                charging: ChargingState::Discharging,
                name_override: None,
            })
        );
        let charging = make_jbl_info(0x00, 0x0D, 0x01, 0x80 | 40);
        assert_eq!(
            parse_jbl_info_reply(&charging),
            Some(BrandHeadsetReading::Online {
                percent: 40,
                charging: ChargingState::Charging,
                name_override: None,
            })
        );
        let err_reply = make_jbl_info(0x80, 0x00, 0x00, 0x00);
        assert_eq!(
            parse_jbl_info_reply(&err_reply),
            Some(BrandHeadsetReading::Sleeping)
        );
        assert!(parse_jbl_info_reply(&make_jbl_info(0x00, 0x0C, 0x01, 85)).is_none());
        assert!(parse_jbl_info_reply(&make_jbl_info(0x00, 0x0D, 0x00, 85)).is_none());
        assert!(parse_jbl_info_reply(&make_jbl_info(0x00, 0x0D, 0x01, 0x7F)).is_none());

        // Descriptor validation (payload bytes: 64B numbered report -> 63B payload)
        let jbl_desc = make_desc(&[(0x86, 63)], &[(0x87, 63)], &[(0x88, 63)]);
        assert!(matches_brand_headset_descriptor(
            BrandHeadsetProtocol::JblDeviceInfo,
            0xFF12,
            Some(&jbl_desc),
        ));
        let no_feat_desc = make_desc(&[(0x86, 63)], &[(0x87, 63)], &[]);
        assert!(!matches_brand_headset_descriptor(
            BrandHeadsetProtocol::JblDeviceInfo,
            0xFF12,
            Some(&no_feat_desc),
        ));

        // Legacy 0x68/0x49 feature reports (Quantum 610 capture: 68 01, 49 5A = 90%)
        assert_eq!(parse_jbl_feature_byte(&[0x68, 0x01], 0x68), Some(1));
        assert_eq!(parse_jbl_feature_byte(&[0x49, 0x5A], 0x49), Some(90));
        assert!(parse_jbl_feature_byte(&[0x49, 0x5A], 0x68).is_none());
        assert_eq!(
            parse_jbl_legacy_reading(Some(1), Some(90)),
            Some(BrandHeadsetReading::Online {
                percent: 90,
                charging: ChargingState::Unknown,
                name_override: None,
            })
        );
        assert_eq!(
            parse_jbl_legacy_reading(Some(0), Some(90)),
            Some(BrandHeadsetReading::Sleeping)
        );
        assert!(parse_jbl_legacy_reading(Some(1), Some(0)).is_none());
        assert!(parse_jbl_legacy_reading(Some(1), Some(101)).is_none());
    }

    #[test]
    fn jabra_gnp_battery_refusal_and_name_parsing() {
        let req = build_jabra_request(JABRA_BEHIND_DONGLE, 0x01, JABRA_BATTERY_CMD);
        assert_eq!(&req[..8], &[0x05, 0x04, 0x00, 0x01, 0x46, 0x12, 0x02, 0x00]);

        let reply = pad(
            64,
            &[
                0x05, 0x00, 0x04, 0x01, 0xCA, 0x12, 0x02, 0x00, 0x3C, 0x0E, 0x10,
            ],
        );
        assert!(is_jabra_reply(
            &reply,
            JABRA_BEHIND_DONGLE,
            0x01,
            JABRA_BATTERY_CMD
        ));
        assert_eq!(
            parse_jabra_battery(&reply),
            Some(BrandHeadsetReading::Online {
                percent: 60,
                charging: ChargingState::Discharging,
                name_override: None,
            })
        );

        let charging = pad(64, &[0x05, 0x00, 0x08, 0x01, 0xC8, 0x12, 0x02, 0x41, 0x5F]);
        assert!(is_jabra_reply(
            &charging,
            JABRA_ON_USB,
            0x01,
            JABRA_BATTERY_CMD
        ));
        assert_eq!(
            parse_jabra_battery(&charging),
            Some(BrandHeadsetReading::Online {
                percent: 95,
                charging: ChargingState::Charging,
                name_override: None,
            })
        );

        let refusal = pad(64, &[0x05, 0x00, 0x04, 0x01, 0xC6, 0xFE, 0xF3]);
        assert!(is_jabra_reply(
            &refusal,
            JABRA_BEHIND_DONGLE,
            0x01,
            JABRA_BATTERY_CMD
        ));
        assert_eq!(
            parse_jabra_battery(&refusal),
            Some(BrandHeadsetReading::Sleeping)
        );

        let mut name_reply = vec![0x05, 0x00, 0x04, 0x07, 0xC0 | (6 + 11), 0x02, 0x00, 10];
        name_reply.extend_from_slice(b"Evolve2 85");
        assert_eq!(
            parse_jabra_name(&pad(64, &name_reply)),
            Some("Jabra Evolve2 85".to_string())
        );
        assert!(parse_jabra_name(&refusal).is_none());
    }

    #[test]
    fn poly_bt600_frames_and_battery_scaling() {
        let hello = build_poly_frame(POLY_HELLO, POLY_SESSION, POLY_HEADSET);
        assert_eq!(
            &hello[..11],
            &[0x07, 0x01, 0x01, 0x10, 0x07, 0x20, 0x00, 0x00, 0x01, 0x01, 0x02]
        );
        let get = build_poly_frame(POLY_GET, POLY_BATTERY, POLY_HEADSET);
        assert_eq!(
            &get[..11],
            &[0x07, 0x01, 0x01, 0x10, 0x06, 0x20, 0x00, 0x00, 0x02, 0x0A, 0x1A]
        );

        let reply = pad(
            64,
            &[
                0x07, 0x01, 0x01, 0x10, 0x0C, 0x02, 0x00, 0x00, 0x03, 0x0A, 0x1A, 0x07, 0x0B, 0x00,
                0x02, 0xEE, 0x01,
            ],
        );
        assert!(is_poly_reply(
            &reply,
            POLY_GET_REPLY,
            POLY_BATTERY,
            POLY_FROM_HEADSET
        ));
        assert_eq!(
            parse_poly_battery(&reply),
            Some(BrandHeadsetReading::Online {
                percent: 70,
                charging: ChargingState::Discharging,
                name_override: None,
            })
        );

        let mut charging = reply.clone();
        charging[11] = 0x0A;
        charging[13] = 0x01;
        assert_eq!(
            parse_poly_battery(&charging),
            Some(BrandHeadsetReading::Online {
                percent: 100,
                charging: ChargingState::Charging,
                name_override: None,
            })
        );

        let mut bad_scale = reply;
        bad_scale[12] = 1;
        assert!(parse_poly_battery(&bad_scale).is_none());
    }

    #[test]
    fn fractal_scape_state_and_descriptor_checks() {
        let wireless = make_fractal(FRACTAL_HEADSET, 0, 73, 0);
        assert!(is_fractal_state_reply(&wireless, FRACTAL_HEADSET));
        assert!(!is_fractal_state_reply(&wireless, FRACTAL_DONGLE));
        assert_eq!(
            parse_fractal_battery(&wireless),
            Some(BrandHeadsetReading::Online {
                percent: 73,
                charging: ChargingState::Discharging,
                name_override: None,
            })
        );

        let on_cable = make_fractal(FRACTAL_HEADSET, 0, 73, 1);
        assert_eq!(
            parse_fractal_battery(&on_cable),
            Some(BrandHeadsetReading::Online {
                percent: 73,
                charging: ChargingState::Charging,
                name_override: None,
            })
        );

        assert!(parse_fractal_battery(&make_fractal(FRACTAL_HEADSET, 0, 0xFF, 0)).is_none());
        assert!(parse_fractal_battery(&[0x02, FRACTAL_HEADSET, 0x21, 0x00]).is_none());

        let valid_desc = make_desc(&[(0x02, 63)], &[(0x02, 63)], &[]);
        assert!(matches_brand_headset_descriptor(
            BrandHeadsetProtocol::FractalScape,
            0xFF00,
            Some(&valid_desc),
        ));
        let short_desc = make_desc(&[(0x02, 7)], &[(0x02, 63)], &[]);
        assert!(!matches_brand_headset_descriptor(
            BrandHeadsetProtocol::FractalScape,
            0xFF00,
            Some(&short_desc),
        ));
    }
}
