use serde::{Deserialize, Serialize};
use std::collections::HashSet;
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

/// HUD interface layout (unified 2×2 tiles grid).
/// Legacy layout values in older `config.json` files deserialize cleanly into `Tiles`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum UiLayout {
    #[default]
    #[serde(other)]
    Tiles,
}

/// Screen anchor preset (or custom dragged position) for the click-through Mini-Bar overlay.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum OverlayPosition {
    TopLeft,
    TopCenter,
    #[default]
    TopRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
    Custom,
}

impl OverlayPosition {
    pub const PRESETS_TOP: [OverlayPosition; 3] = [
        OverlayPosition::TopLeft,
        OverlayPosition::TopCenter,
        OverlayPosition::TopRight,
    ];

    pub const PRESETS_BOTTOM: [OverlayPosition; 3] = [
        OverlayPosition::BottomLeft,
        OverlayPosition::BottomCenter,
        OverlayPosition::BottomRight,
    ];

    pub fn arrow(self) -> &'static str {
        match self {
            Self::TopLeft => "↖",
            Self::TopCenter => "↑",
            Self::TopRight => "↗",
            Self::BottomLeft => "↙",
            Self::BottomCenter => "↓",
            Self::BottomRight => "↘",
            Self::Custom => "✋",
        }
    }

    pub fn label(self, lang: UiLanguage) -> &'static str {
        match lang {
            UiLanguage::En => match self {
                Self::TopLeft => "Top left",
                Self::TopCenter => "Top center",
                Self::TopRight => "Top right",
                Self::BottomLeft => "Bottom left",
                Self::BottomCenter => "Bottom center",
                Self::BottomRight => "Bottom right",
                Self::Custom => "Custom position",
            },
            UiLanguage::Ru => match self {
                Self::TopLeft => "Сверху слева",
                Self::TopCenter => "Сверху по центру",
                Self::TopRight => "Сверху справа",
                Self::BottomLeft => "Снизу слева",
                Self::BottomCenter => "Снизу по центру",
                Self::BottomRight => "Снизу справа",
                Self::Custom => "Своя позиция",
            },
        }
    }
}

/// Horizontal anchor preset (or custom dragged position) for the Windows taskbar battery widget.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TaskbarPosition {
    Left,
    #[default]
    NearTray,
    Custom,
}

/// Persistent user configuration for WattPeek.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AppConfig {
    pub poll_interval_secs: u64,
    pub low_threshold: u8,
    pub critical_threshold: u8,
    pub notifications_enabled: bool,
    pub show_sleeping: bool,
    pub notify_full_charge: bool,
    pub demo_mode: bool,
    pub dev_mode: bool,
    pub language: UiLanguage,
    pub theme: UiTheme,
    pub layout: UiLayout,
    pub show_device_names: bool,
    pub show_telemetry: bool,
    pub fast_polling: bool,
    pub taskbar_widget: bool,
    pub taskbar_position: TaskbarPosition,
    pub taskbar_custom_x: Option<f32>,
    pub mini_mode: bool,
    pub mini_position: OverlayPosition,
    pub mini_pos: Option<[f32; 2]>,
    pub hotkey_enabled: bool,
    pub hotkey: String,
    pub check_updates: bool,
    pub hidden_devices: HashSet<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            poll_interval_secs: 20,
            low_threshold: 25,
            critical_threshold: 10,
            notifications_enabled: true,
            show_sleeping: true,
            notify_full_charge: true,
            demo_mode: false,
            dev_mode: false,
            language: UiLanguage::En,
            theme: UiTheme::Graphite,
            layout: UiLayout::Tiles,
            show_device_names: false,
            show_telemetry: false,
            fast_polling: false,
            taskbar_widget: true,
            taskbar_position: TaskbarPosition::NearTray,
            taskbar_custom_x: None,
            mini_mode: false,
            mini_position: OverlayPosition::TopRight,
            mini_pos: None,
            hotkey_enabled: true,
            hotkey: "Ctrl+Shift+B".to_string(),
            check_updates: true,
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
        self.taskbar_custom_x = self.taskbar_custom_x.map(|v| {
            if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                0.5
            }
        });
        match crate::hotkey::HotkeySpec::parse(&self.hotkey) {
            Ok(spec) => self.hotkey = spec.to_string(),
            Err(_) => self.hotkey = "Ctrl+Shift+B".to_string(),
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_layouts_deserialize_to_tiles() {
        for legacy in [
            "flyout",
            "minimal",
            "compact",
            "meter",
            "studio",
            "tiles",
            "future_mode",
        ] {
            let json = format!(r#"{{"layout":"{legacy}"}}"#);
            let cfg: AppConfig = serde_json::from_str(&json).expect("config should deserialize");
            assert_eq!(cfg.layout, UiLayout::Tiles);
        }
        assert_eq!(
            serde_json::to_string(&UiLayout::Tiles).unwrap(),
            r#""tiles""#
        );
    }

    #[test]
    fn taskbar_position_defaults_and_sanitizes() {
        let cfg: AppConfig = serde_json::from_str("{}").expect("empty config should deserialize");
        assert_eq!(cfg.taskbar_position, TaskbarPosition::NearTray);
        assert_eq!(cfg.taskbar_custom_x, None);

        let custom = serde_json::from_str::<AppConfig>(
            r#"{"taskbar_position":"custom","taskbar_custom_x":1.5}"#,
        )
        .expect("custom taskbar position should deserialize")
        .sanitized();
        assert_eq!(custom.taskbar_position, TaskbarPosition::Custom);
        assert_eq!(custom.taskbar_custom_x, Some(1.0));
    }

    #[test]
    fn hotkey_and_updates_defaults_and_sanitization() {
        let legacy: AppConfig =
            serde_json::from_str(r#"{"poll_interval_secs":30,"low_threshold":20}"#)
                .expect("legacy json without hotkey/update fields");
        assert!(legacy.hotkey_enabled);
        assert_eq!(legacy.hotkey, "Ctrl+Shift+B");
        assert!(legacy.check_updates);

        let empty_legacy: AppConfig = serde_json::from_str("{}").expect("empty legacy json");
        assert!(empty_legacy.hotkey_enabled);
        assert_eq!(empty_legacy.hotkey, "Ctrl+Shift+B");
        assert!(empty_legacy.check_updates);

        let explicit_off = serde_json::from_str::<AppConfig>(
            r#"{"hotkey_enabled":false,"check_updates":false,"hotkey":"  alt + control + b "}"#,
        )
        .expect("explicit flags and messy hotkey")
        .sanitized();
        assert!(!explicit_off.hotkey_enabled);
        assert!(!explicit_off.check_updates);
        assert_eq!(explicit_off.hotkey, "Ctrl+Alt+B");

        let normalized = serde_json::from_str::<AppConfig>(r#"{"hotkey":"alt + shift + f9"}"#)
            .expect("custom hotkey")
            .sanitized();
        assert_eq!(normalized.hotkey, "Shift+Alt+F9");

        let super_normalized =
            serde_json::from_str::<AppConfig>(r#"{"hotkey":"  super + shift + f1 "}"#)
                .expect("super alias hotkey")
                .sanitized();
        assert_eq!(super_normalized.hotkey, "Shift+Win+F1");

        for invalid_hotkey in [
            "",
            "   ",
            "B",
            "F5",
            "Ctrl+F99",
            "Ctrl+Shift",
            "Ctrl+A+B",
            "not-a-hotkey",
        ] {
            let cfg = AppConfig {
                hotkey: invalid_hotkey.to_string(),
                ..Default::default()
            }
            .sanitized();
            assert_eq!(
                cfg.hotkey, "Ctrl+Shift+B",
                "expected invalid hotkey '{invalid_hotkey}' to reset to default"
            );
        }
    }

    #[test]
    fn legacy_json_with_removed_fields_deserializes() {
        let cfg: AppConfig = serde_json::from_str(
            r#"{"poll_interval_secs":30,"aliases":{"dev1":"My Mouse"},"tray_show_percent":true,"tray_device_id":"mouse"}"#,
        )
        .expect("legacy config with removed fields should deserialize cleanly");
        assert_eq!(cfg.poll_interval_secs, 30);
    }
}
