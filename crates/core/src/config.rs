use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Application UI language (English by default, Russian as secondary).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum UiLanguage {
    #[default]
    En,
    Ru,
}

impl UiLanguage {
    pub const ALL: [UiLanguage; 2] = [UiLanguage::En, UiLanguage::Ru];

    pub fn label(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::Ru => "Русский",
        }
    }
}

/// UI color theme presets selectable in Developer Mode.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum UiTheme {
    #[default]
    Graphite,
    Obsidian,
    Ocean,
    Nord,
    Emerald,
    Violet,
    Crimson,
    Charcoal,
    MintLight,
    Light,
}

impl UiTheme {
    pub const ALL: [UiTheme; 10] = [
        UiTheme::Graphite,
        UiTheme::Obsidian,
        UiTheme::Ocean,
        UiTheme::Nord,
        UiTheme::Emerald,
        UiTheme::Violet,
        UiTheme::Crimson,
        UiTheme::Charcoal,
        UiTheme::MintLight,
        UiTheme::Light,
    ];

    pub fn label(self, lang: UiLanguage) -> &'static str {
        match lang {
            UiLanguage::En => match self {
                Self::Graphite => "Graphite",
                Self::Obsidian => "Obsidian",
                Self::Ocean => "Ocean",
                Self::Nord => "Nord",
                Self::Emerald => "Emerald",
                Self::Violet => "Violet",
                Self::Crimson => "Crimson",
                Self::Charcoal => "Amber",
                Self::MintLight => "Mint",
                Self::Light => "Light",
            },
            UiLanguage::Ru => match self {
                Self::Graphite => "Графит",
                Self::Obsidian => "Обсидиан",
                Self::Ocean => "Океан",
                Self::Nord => "Север",
                Self::Emerald => "Изумруд",
                Self::Violet => "Фиолет",
                Self::Crimson => "Рубин",
                Self::Charcoal => "Янтарь",
                Self::MintLight => "Мята",
                Self::Light => "Светлая",
            },
        }
    }

    pub fn label_ru(self) -> &'static str {
        self.label(UiLanguage::Ru)
    }
}

/// Selectable HUD interface layout presets.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum UiLayout {
    #[default]
    Flyout,
    Minimal,
    Compact,
    Meter,
    Studio,
}

impl UiLayout {
    pub const ALL: [UiLayout; 5] = [
        UiLayout::Flyout,
        UiLayout::Minimal,
        UiLayout::Compact,
        UiLayout::Meter,
        UiLayout::Studio,
    ];

    pub fn short_num(self) -> &'static str {
        match self {
            Self::Flyout => "1",
            Self::Minimal => "2",
            Self::Compact => "3",
            Self::Meter => "4",
            Self::Studio => "5",
        }
    }

    pub fn label(self, lang: UiLanguage) -> &'static str {
        match lang {
            UiLanguage::En => match self {
                Self::Flyout => "1 · System",
                Self::Minimal => "2 · Minimal",
                Self::Compact => "3 · Compact",
                Self::Meter => "4 · Meter",
                Self::Studio => "5 · Studio",
            },
            UiLanguage::Ru => match self {
                Self::Flyout => "1 · Системный",
                Self::Minimal => "2 · Минимал",
                Self::Compact => "3 · Компакт",
                Self::Meter => "4 · Шкала",
                Self::Studio => "5 · Студия",
            },
        }
    }

    pub fn label_ru(self) -> &'static str {
        self.label(UiLanguage::Ru)
    }
}

/// Persistent user configuration for WattPeek.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AppConfig {
    pub poll_interval_secs: u64,
    pub low_threshold: u8,
    pub critical_threshold: u8,
    pub notifications_enabled: bool,
    pub demo_mode: bool,
    pub dev_mode: bool,
    pub language: UiLanguage,
    pub theme: UiTheme,
    pub layout: UiLayout,
    pub show_device_names: bool,
    pub show_telemetry: bool,
    pub fast_polling: bool,
    pub tray_show_percent: bool,
    pub tray_device_id: Option<String>,
    pub aliases: HashMap<String, String>,
    pub hidden_devices: HashSet<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            poll_interval_secs: 20,
            low_threshold: 25,
            critical_threshold: 10,
            notifications_enabled: true,
            demo_mode: false,
            dev_mode: false,
            language: UiLanguage::En,
            theme: UiTheme::Graphite,
            layout: UiLayout::Flyout,
            show_device_names: false,
            show_telemetry: false,
            fast_polling: false,
            tray_show_percent: false,
            tray_device_id: None,
            aliases: HashMap::new(),
            hidden_devices: HashSet::new(),
        }
    }
}

impl AppConfig {
    /// Clamps numeric fields to safe ranges.
    pub fn sanitized(mut self) -> Self {
        self.poll_interval_secs = if self.fast_polling {
            5
        } else {
            self.poll_interval_secs.clamp(5, 300)
        };
        self.low_threshold = self.low_threshold.clamp(5, 50);
        self.critical_threshold = self.critical_threshold.clamp(1, self.low_threshold);
        self
    }

    pub fn effective_poll_secs(&self) -> u64 {
        if self.fast_polling {
            5
        } else {
            self.poll_interval_secs.clamp(5, 300)
        }
    }

    pub fn load_or_default(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(raw) => serde_json::from_str::<Self>(&raw)
                .map(Self::sanitized)
                .unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save_to_file(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
        std::fs::write(path, json)
    }
}
