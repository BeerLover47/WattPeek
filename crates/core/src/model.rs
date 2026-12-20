use crate::config::UiLanguage;
use serde::{Deserialize, Serialize};

/// Category of a tracked wireless or USB peripheral.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum DeviceCategory {
    Headphones,
    Earbuds,
    Mouse,
    Keyboard,
    Gamepad,
    Stylus,
    Other,
}

impl DeviceCategory {
    pub const ALL: [DeviceCategory; 7] = [
        DeviceCategory::Mouse,
        DeviceCategory::Keyboard,
        DeviceCategory::Headphones,
        DeviceCategory::Earbuds,
        DeviceCategory::Gamepad,
        DeviceCategory::Stylus,
        DeviceCategory::Other,
    ];

    /// Human-readable category label in the requested UI language.
    pub fn label(self, lang: UiLanguage) -> &'static str {
        match lang {
            UiLanguage::En => match self {
                Self::Headphones | Self::Earbuds => "Headphones",
                Self::Mouse => "Mouse",
                Self::Keyboard => "Keyboard",
                Self::Gamepad => "Gamepad",
                Self::Stylus => "Stylus",
                Self::Other => "Device",
            },
            UiLanguage::Ru => match self {
                Self::Headphones | Self::Earbuds => "Наушники",
                Self::Mouse => "Мышь",
                Self::Keyboard => "Клавиатура",
                Self::Gamepad => "Геймпад",
                Self::Stylus => "Стилус",
                Self::Other => "Устройство",
            },
        }
    }

    /// Human-readable Russian category label kept for compatibility.
    pub fn label_ru(self) -> &'static str {
        self.label(UiLanguage::Ru)
    }
}

/// Transport used by the peripheral.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionKind {
    Bluetooth,
    BluetoothLE,
    UsbDongle,
    WiredUsb,
    Unknown,
}

/// Battery charging state.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum ChargingState {
    Charging,
    Discharging,
    Full,
    Unknown,
}

/// Secondary battery cell (e.g. left/right earbuds or charging case).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubBattery {
    pub label: String,
    pub percent: u8,
    pub charging: ChargingState,
}

/// Normalized device battery telemetry shared across OS providers and UI.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DeviceBattery {
    pub id: String,
    /// Display name (category label by default, or raw name when `show_device_names` is enabled).
    pub name: String,
    /// Raw hardware/OS product string kept internally for classification, deduplication, and future display.
    pub raw_name: Option<String>,
    pub category: DeviceCategory,
    pub connection: ConnectionKind,
    pub percent: Option<u8>,
    pub sub_batteries: Vec<SubBattery>,
    pub charging: ChargingState,
    pub voltage_mv: Option<u16>,
    pub source: String,
    pub updated_at_epoch: u64,
    pub estimated_hours_left: Option<f32>,
    pub hidden: bool,
    #[serde(default)]
    pub sleeping: bool,
}

impl DeviceBattery {
    /// Returns the device's display name.
    pub fn display_name(&self) -> &str {
        &self.name
    }

    /// Infers a category heuristically from a device name when OS/HID metadata is generic.
    pub fn infer_category_from_name(name: &str) -> DeviceCategory {
        let lower = name.to_ascii_lowercase();
        if lower.contains("mouse")
            || lower.contains("mice")
            || lower.contains("superlight")
            || lower.contains("mx master")
            || lower.contains("mx anywhere")
            || lower.contains("deathadder")
            || lower.contains("viper")
            || lower.contains("basilisk")
            || lower.contains("aerox")
            || lower.contains("g305")
            || lower.contains("g502")
            || lower.contains("g703")
            || lower.contains("g903")
        {
            DeviceCategory::Mouse
        } else if lower.contains("keyboard")
            || lower.contains("kbd")
            || lower.contains("keychron")
            || lower.contains("mx keys")
            || lower.contains("g915")
            || lower.contains("nuphy")
            || lower.contains("wooting")
        {
            DeviceCategory::Keyboard
        } else if lower.contains("controller")
            || lower.contains("gamepad")
            || lower.contains("dualsense")
            || lower.contains("dualshock")
            || lower.contains("wireless controller")
            || lower.contains("xbox")
            || lower.contains("joy-con")
            || lower.contains("pro controller")
        {
            DeviceCategory::Gamepad
        } else if lower.contains("pen") || lower.contains("stylus") || lower.contains("pencil") {
            DeviceCategory::Stylus
        } else if lower.contains("airpods max")
            || lower.contains("wh-")
            || lower.contains("qc35")
            || lower.contains("qc45")
            || lower.contains("nc700")
            || (lower.contains("quietcomfort")
                && !lower.contains("earbuds")
                && !lower.contains("buds"))
            || lower.contains("momentum 4")
            || lower.contains("momentum 3")
            || lower.contains("arctis")
            || lower.contains("hyperx cloud")
            || lower.contains("cloud alpha")
            || lower.contains("cloud ii")
            || lower.contains("cloud iii")
            || lower.contains("cloud flight")
            || lower.contains("cloud stinger")
            || lower.contains("g pro x")
            || lower.contains("g733")
            || lower.contains("g535")
            || lower.contains("g435")
            || lower.contains("g935")
            || lower.contains("barracuda")
            || lower.contains("blackshark")
            || lower.contains("kraken")
            || lower.contains("corsair void")
            || lower.contains("hs80")
            || lower.contains("virtuoso")
            || lower.contains("studio3")
            || lower.contains("solo3")
            || lower.contains("solo4")
            || lower.contains("studio pro")
            || lower.contains("marshall major")
            || lower.contains("marshall monitor")
            || lower.contains("ath-m")
            || lower.contains("px7")
            || lower.contains("px8")
            || lower.contains("over-ear")
            || lower.contains("on-ear")
        {
            DeviceCategory::Headphones
        } else if lower.contains("earbuds")
            || lower.contains("buds")
            || lower.contains("airpods")
            || lower.contains("wf-")
            || lower.contains("freebuds")
            || lower.contains("linkbuds")
            || lower.contains("tws")
            || lower.contains("in-ear")
            || lower.contains("nothing ear")
            || lower.contains("ear (")
            || lower.contains("ear 2")
            || lower.contains("powerbeats")
            || lower.contains("beats fit")
            || lower.contains("soundcore liberty")
            || lower.contains("space a40")
            || lower.contains("qcy")
            || lower.contains("haylou")
            || lower.contains("motif")
            || lower.contains("minor")
            || lower.contains("tour pro")
            || lower.contains("tune flex")
            || lower.contains("live free")
            || lower.contains("momentum true")
            || lower.contains("soundpeats")
            || lower.contains("enco ")
        {
            DeviceCategory::Earbuds
        } else if lower.contains("headphone")
            || lower.contains("headset")
            || lower.contains("audio")
            || lower.contains("ear")
            || lower.contains("jbl")
            || lower.contains("marshall")
            || lower.contains("sennheiser")
            || lower.contains("bose")
        {
            DeviceCategory::Headphones
        } else {
            DeviceCategory::Other
        }
    }
}

#[cfg(test)]
mod tests {
    use super::DeviceBattery;
    use super::DeviceCategory;

    #[test]
    fn distinguishes_earbuds_and_over_ear_headphones() {
        assert_eq!(
            DeviceBattery::infer_category_from_name("AirPods Pro (2nd gen)"),
            DeviceCategory::Earbuds
        );
        assert_eq!(
            DeviceBattery::infer_category_from_name("AirPods Max"),
            DeviceCategory::Headphones
        );
        assert_eq!(
            DeviceBattery::infer_category_from_name("Sony WF-1000XM5"),
            DeviceCategory::Earbuds
        );
        assert_eq!(
            DeviceBattery::infer_category_from_name("Sony WH-1000XM5"),
            DeviceCategory::Headphones
        );
        assert_eq!(
            DeviceBattery::infer_category_from_name("Galaxy Buds2 Pro"),
            DeviceCategory::Earbuds
        );
        assert_eq!(
            DeviceBattery::infer_category_from_name("SteelSeries Arctis Nova 7"),
            DeviceCategory::Headphones
        );
        assert_eq!(
            DeviceBattery::infer_category_from_name("Bose QuietComfort Earbuds II"),
            DeviceCategory::Earbuds
        );
        assert_eq!(
            DeviceBattery::infer_category_from_name("Bose QuietComfort 45"),
            DeviceCategory::Headphones
        );
        assert_eq!(DeviceCategory::Earbuds.label_ru(), "Наушники");
    }
}

/// Battery notification event emitted by the aggregator.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NotificationEvent {
    LowBattery {
        device_id: String,
        device_name: String,
        percent: u8,
        threshold: u8,
        is_critical: bool,
    },
    FullCharge {
        device_id: String,
        device_name: String,
    },
}

/// Outcome of probing a single hardware interface or wireless endpoint.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProbeOutcome {
    Matched,
    Sleeping,
    AccessDenied,
    UnsupportedProtocol,
    #[default]
    Skipped,
}

impl ProbeOutcome {
    pub fn label(self, lang: UiLanguage) -> &'static str {
        match lang {
            UiLanguage::En => match self {
                Self::Matched => "supported",
                Self::Sleeping => "sleeping / offline",
                Self::AccessDenied => "locked by OS",
                Self::UnsupportedProtocol => "no protocol",
                Self::Skipped => "skipped",
            },
            UiLanguage::Ru => match self {
                Self::Matched => "поддерживается",
                Self::Sleeping => "спит / оффлайн",
                Self::AccessDenied => "занято ОС",
                Self::UnsupportedProtocol => "нет протокола",
                Self::Skipped => "пропущено",
            },
        }
    }

    pub fn label_ru(self) -> &'static str {
        self.label(UiLanguage::Ru)
    }
}

/// Diagnostic entry for a detected USB/HID/Bluetooth/XInput endpoint.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProbeEntry {
    pub provider: String,
    pub label: String,
    pub vendor_id: Option<u16>,
    pub product_id: Option<u16>,
    pub usage_page: Option<u16>,
    pub usage: Option<u16>,
    pub outcome: ProbeOutcome,
    pub detail: String,
}

/// Execution summary for one provider poll pass.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProviderStatus {
    pub name: String,
    pub ok: bool,
    pub device_count: usize,
    pub error: Option<String>,
}

/// Combined diagnostic snapshot for Developer Mode UI and issue reporting.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiagnosticSnapshot {
    pub providers: Vec<ProviderStatus>,
    pub probes: Vec<ProbeEntry>,
    pub updated_at_epoch: u64,
}
