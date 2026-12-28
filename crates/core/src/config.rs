use crate::model::DeviceCategory;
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

/// UI color theme presets.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum UiTheme {
    System,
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
                Self::System => "Auto (System)",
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
                Self::System => "Как в системе",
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
    #[default]
    #[serde(alias = "left")]
    NearTray,
    Custom,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TaskbarStyle {
    #[default]
    MicroBar,
    MiniRing,
    Compact,
    Minimal,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TaskbarMonitorMode {
    #[default]
    Primary,
    All,
    SecondaryOnly,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum CloseAction {
    #[default]
    Ask,
    MinimizeToTray,
    Quit,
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
    pub show_device_names: bool,
    pub fast_polling: bool,
    pub taskbar_widget: bool,
    pub taskbar_monitors: TaskbarMonitorMode,
    pub taskbar_position: TaskbarPosition,
    pub taskbar_style: TaskbarStyle,
    pub taskbar_custom_x: Option<f32>,
    pub close_action: CloseAction,
    pub mini_mode: bool,
    pub mini_position: OverlayPosition,
    pub mini_pos: Option<[f32; 2]>,
    pub hotkey_enabled: bool,
    pub hotkey: String,
    pub check_updates: bool,
    pub hidden_devices: HashSet<String>,
    pub hidden_in_widgets: HashSet<String>,
    pub device_aliases: HashMap<String, String>,
    pub device_categories: HashMap<String, DeviceCategory>,
    /// Saved HUD window inner size `[width, height]` (None = default size).
    pub hud_size: Option<[f32; 2]>,
    /// UI zoom factor (1.0 = 100%).
    pub ui_scale: f32,
}

pub const HUD_MIN_WIDTH: f32 = 340.0;
pub const HUD_MAX_WIDTH: f32 = 640.0;
pub const HUD_MIN_HEIGHT: f32 = 420.0;
pub const HUD_MAX_HEIGHT: f32 = 960.0;
pub const UI_SCALE_MIN: f32 = 0.85;
pub const UI_SCALE_MAX: f32 = 1.5;

const MAX_CONFIG_FILE_BYTES: u64 = 512 * 1024;
const MAX_HIDDEN_DEVICES: usize = 256;
const MAX_DEVICE_ID_BYTES: usize = 256;
const MAX_DEVICE_ALIAS_CHARS: usize = 64;

/// Clamps a HUD size to the allowed range; returns None for non-finite values.
pub fn clamp_hud_size(size: [f32; 2]) -> Option<[f32; 2]> {
    let [w, h] = size;
    if !w.is_finite() || !h.is_finite() {
        return None;
    }
    Some([
        w.clamp(HUD_MIN_WIDTH, HUD_MAX_WIDTH),
        h.clamp(HUD_MIN_HEIGHT, HUD_MAX_HEIGHT),
    ])
}

/// Clamps a UI scale factor to the allowed range (non-finite -> 1.0).
pub fn clamp_ui_scale(scale: f32) -> f32 {
    if scale.is_finite() {
        scale.clamp(UI_SCALE_MIN, UI_SCALE_MAX)
    } else {
        1.0
    }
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
            show_device_names: false,
            fast_polling: false,
            taskbar_widget: true,
            taskbar_monitors: TaskbarMonitorMode::Primary,
            taskbar_position: TaskbarPosition::NearTray,
            taskbar_style: TaskbarStyle::MicroBar,
            taskbar_custom_x: None,
            close_action: CloseAction::Ask,
            mini_mode: false,
            mini_position: OverlayPosition::TopRight,
            mini_pos: None,
            hotkey_enabled: true,
            hotkey: "Ctrl+Shift+B".to_string(),
            check_updates: true,
            hidden_devices: HashSet::new(),
            hidden_in_widgets: HashSet::new(),
            device_aliases: HashMap::new(),
            device_categories: HashMap::new(),
            hud_size: None,
            ui_scale: 1.0,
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
        self.mini_pos = self.mini_pos.and_then(|[x, y]| {
            if x.is_finite() && y.is_finite() {
                Some([x.clamp(-32_768.0, 32_768.0), y.clamp(-32_768.0, 32_768.0)])
            } else {
                None
            }
        });
        match crate::hotkey::HotkeySpec::parse(&self.hotkey) {
            Ok(spec) => self.hotkey = spec.to_string(),
            Err(_) => self.hotkey = "Ctrl+Shift+B".to_string(),
        }
        self.hud_size = self.hud_size.and_then(clamp_hud_size);
        self.ui_scale = clamp_ui_scale(self.ui_scale);
        sanitize_device_id_set(&mut self.hidden_devices);
        sanitize_device_id_set(&mut self.hidden_in_widgets);

        let mut aliases: Vec<(String, String)> = self
            .device_aliases
            .into_iter()
            .filter_map(|(id, alias)| {
                if id.is_empty() || id.len() > MAX_DEVICE_ID_BYTES {
                    return None;
                }
                let stripped: String = alias.chars().filter(|c| !c.is_control()).collect();
                let truncated: String = stripped
                    .trim()
                    .chars()
                    .take(MAX_DEVICE_ALIAS_CHARS)
                    .collect();
                let cleaned = truncated.trim().to_string();
                if cleaned.is_empty() {
                    None
                } else {
                    Some((id, cleaned))
                }
            })
            .collect();
        if aliases.len() > MAX_HIDDEN_DEVICES {
            aliases.sort_by(|a, b| a.0.cmp(&b.0));
            aliases.truncate(MAX_HIDDEN_DEVICES);
        }
        self.device_aliases = aliases.into_iter().collect();

        let mut categories: Vec<(String, DeviceCategory)> = self
            .device_categories
            .into_iter()
            .filter(|(id, _)| !id.is_empty() && id.len() <= MAX_DEVICE_ID_BYTES)
            .collect();
        if categories.len() > MAX_HIDDEN_DEVICES {
            categories.sort_by(|a, b| a.0.cmp(&b.0));
            categories.truncate(MAX_HIDDEN_DEVICES);
        }
        self.device_categories = categories.into_iter().collect();

        self
    }

    /// Saved HUD size clamped to the allowed range, or None if never resized.
    pub fn clamped_hud_size(&self) -> Option<[f32; 2]> {
        self.hud_size.and_then(clamp_hud_size)
    }

    /// UI zoom factor clamped to the allowed range.
    pub fn clamped_ui_scale(&self) -> f32 {
        clamp_ui_scale(self.ui_scale)
    }

    pub fn effective_poll_secs(&self) -> u64 {
        if self.fast_polling {
            5
        } else {
            self.poll_interval_secs.clamp(5, 300)
        }
    }

    pub fn load_or_default(path: &Path) -> Self {
        let size_ok = std::fs::metadata(path)
            .map(|m| m.len() <= MAX_CONFIG_FILE_BYTES)
            .unwrap_or(false);
        if !size_ok {
            return Self::default();
        }
        match std::fs::read_to_string(path) {
            Ok(raw) => serde_json::from_str::<Self>(&raw)
                .map(Self::sanitized)
                .unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save_to_file(&self, path: &Path) -> std::io::Result<()> {
        if let Ok(meta) = std::fs::symlink_metadata(path) {
            if meta.file_type().is_symlink() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "Refusing to overwrite symlinked config file",
                ));
            }
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
        let tmp_path = path.with_extension("json.tmp");
        if let Ok(meta) = std::fs::symlink_metadata(&tmp_path) {
            if meta.file_type().is_symlink() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "Refusing to write to symlinked temp config file",
                ));
            }
        }
        write_config_bytes(&tmp_path, json.as_bytes())?;
        if std::fs::rename(&tmp_path, path).is_err() {
            let _ = std::fs::remove_file(&tmp_path);
            write_config_bytes(path, json.as_bytes())?;
        }
        Ok(())
    }
}

fn sanitize_device_id_set(set: &mut HashSet<String>) {
    if set.len() > MAX_HIDDEN_DEVICES
        || set
            .iter()
            .any(|id| id.is_empty() || id.len() > MAX_DEVICE_ID_BYTES)
    {
        let mut kept: Vec<String> = set
            .drain()
            .filter(|id| !id.is_empty() && id.len() <= MAX_DEVICE_ID_BYTES)
            .collect();
        kept.sort();
        kept.truncate(MAX_HIDDEN_DEVICES);
        *set = kept.into_iter().collect();
    }
}

fn write_config_bytes(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(bytes)?;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        Ok(())
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_layouts_are_ignored_on_deserialize() {
        for legacy in [
            "flyout",
            "minimal",
            "compact",
            "meter",
            "studio",
            "tiles",
            "future_mode",
        ] {
            let json = format!(r#"{{"layout":"{legacy}","poll_interval_secs":35}}"#);
            let cfg: AppConfig = serde_json::from_str(&json).expect("config should deserialize");
            assert_eq!(cfg.poll_interval_secs, 35);
        }
    }

    #[test]
    fn mini_pos_sanitizes_non_finite_and_out_of_range_values() {
        let out_of_range = AppConfig {
            mini_pos: Some([-999_999.0, 999_999.0]),
            ..Default::default()
        }
        .sanitized();
        assert_eq!(out_of_range.mini_pos, Some([-32_768.0, 32_768.0]));

        let nan_pos = AppConfig {
            mini_pos: Some([f32::NAN, 120.0]),
            ..Default::default()
        }
        .sanitized();
        assert_eq!(nan_pos.mini_pos, None);

        let inf_pos = AppConfig {
            mini_pos: Some([120.0, f32::INFINITY]),
            ..Default::default()
        }
        .sanitized();
        assert_eq!(inf_pos.mini_pos, None);

        let valid = AppConfig {
            mini_pos: Some([100.0, 200.0]),
            ..Default::default()
        }
        .sanitized();
        assert_eq!(valid.mini_pos, Some([100.0, 200.0]));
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

        let legacy_left = serde_json::from_str::<AppConfig>(r#"{"taskbar_position":"left"}"#)
            .expect("legacy left taskbar position should deserialize")
            .sanitized();
        assert_eq!(legacy_left.taskbar_position, TaskbarPosition::NearTray);
    }

    #[test]
    fn taskbar_style_defaults_and_round_trips() {
        let cfg: AppConfig = serde_json::from_str("{}").expect("empty config should deserialize");
        assert_eq!(cfg.taskbar_style, TaskbarStyle::MicroBar);

        let legacy: AppConfig =
            serde_json::from_str(r#"{"taskbar_widget":true,"taskbar_position":"left"}"#)
                .expect("legacy config without taskbar_style should deserialize");
        assert_eq!(legacy.taskbar_style, TaskbarStyle::MicroBar);

        for (raw, expected) in [
            ("micro_bar", TaskbarStyle::MicroBar),
            ("mini_ring", TaskbarStyle::MiniRing),
            ("compact", TaskbarStyle::Compact),
            ("minimal", TaskbarStyle::Minimal),
        ] {
            let json = format!(r#"{{"taskbar_style":"{raw}"}}"#);
            let parsed: AppConfig =
                serde_json::from_str(&json).expect("taskbar_style should deserialize");
            assert_eq!(parsed.taskbar_style, expected);
            assert_eq!(
                serde_json::to_string(&expected).unwrap(),
                format!(r#""{raw}""#)
            );
        }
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

    #[test]
    fn legacy_json_without_hud_size_and_ui_scale_uses_defaults() {
        let cfg: AppConfig = serde_json::from_str(
            r#"{"poll_interval_secs":30,"mini_position":"bottom_left","check_updates":false}"#,
        )
        .expect("legacy config without hud_size/ui_scale");
        assert_eq!(cfg.hud_size, None);
        assert_eq!(cfg.ui_scale, 1.0);
        assert_eq!(cfg.clamped_hud_size(), None);
        let sanitized = cfg.sanitized();
        assert_eq!(sanitized.hud_size, None);
        assert_eq!(sanitized.ui_scale, 1.0);
    }

    #[test]
    fn hud_size_and_ui_scale_clamp() {
        let cfg =
            serde_json::from_str::<AppConfig>(r#"{"hud_size":[100.0,5000.0],"ui_scale":3.0}"#)
                .expect("out of range values")
                .sanitized();
        assert_eq!(cfg.hud_size, Some([HUD_MIN_WIDTH, HUD_MAX_HEIGHT]));
        assert_eq!(cfg.ui_scale, UI_SCALE_MAX);

        let low = serde_json::from_str::<AppConfig>(r#"{"hud_size":[9999.0,1.0],"ui_scale":0.1}"#)
            .expect("out of range values")
            .sanitized();
        assert_eq!(low.hud_size, Some([HUD_MAX_WIDTH, HUD_MIN_HEIGHT]));
        assert_eq!(low.ui_scale, UI_SCALE_MIN);

        let ok = serde_json::from_str::<AppConfig>(r#"{"hud_size":[420.0,700.0],"ui_scale":1.25}"#)
            .expect("valid values")
            .sanitized();
        assert_eq!(ok.hud_size, Some([420.0, 700.0]));
        assert_eq!(ok.ui_scale, 1.25);

        let non_finite = AppConfig {
            hud_size: Some([f32::NAN, 500.0]),
            ui_scale: f32::INFINITY,
            ..Default::default()
        };
        assert_eq!(non_finite.clamped_hud_size(), None);
        assert_eq!(non_finite.clamped_ui_scale(), 1.0);
        let non_finite = non_finite.sanitized();
        assert_eq!(non_finite.hud_size, None);
        assert_eq!(non_finite.ui_scale, 1.0);

        // Malformed type falls back to full defaults rather than failing silently mid-way.
        assert!(serde_json::from_str::<AppConfig>(r#"{"hud_size":"big"}"#).is_err());
    }

    #[test]
    fn hidden_devices_is_capped_by_sanitize() {
        let mut cfg = AppConfig::default();
        cfg.hidden_devices.insert(String::new());
        cfg.hidden_devices
            .insert("x".repeat(MAX_DEVICE_ID_BYTES + 1));
        for i in 0..300 {
            cfg.hidden_devices.insert(format!("dev:{i:03}"));
        }
        let clean = cfg.sanitized();
        assert_eq!(clean.hidden_devices.len(), MAX_HIDDEN_DEVICES);
        assert!(clean
            .hidden_devices
            .iter()
            .all(|id| !id.is_empty() && id.len() <= MAX_DEVICE_ID_BYTES));
    }

    #[test]
    fn legacy_json_without_device_overrides_uses_empty_defaults() {
        let cfg: AppConfig = serde_json::from_str(
            r#"{"poll_interval_secs":30,"show_device_names":true,"hidden_devices":["dev:1"]}"#,
        )
        .expect("legacy config without per-device override fields");
        assert!(cfg.hidden_in_widgets.is_empty());
        assert!(cfg.device_aliases.is_empty());
        assert!(cfg.device_categories.is_empty());
        let clean = cfg.sanitized();
        assert!(clean.hidden_in_widgets.is_empty());
        assert!(clean.device_aliases.is_empty());
        assert!(clean.device_categories.is_empty());
    }

    #[test]
    fn device_overrides_and_hidden_in_widgets_are_sanitized() {
        let mut cfg = AppConfig::default();

        // hidden_in_widgets: invalid entries + >256 entries
        cfg.hidden_in_widgets.insert(String::new());
        cfg.hidden_in_widgets
            .insert("w".repeat(MAX_DEVICE_ID_BYTES + 1));
        for i in 0..300 {
            cfg.hidden_in_widgets.insert(format!("wdev:{i:03}"));
        }

        // device_aliases: invalid keys, control chars, trimming, >64 char truncation, empty after strip
        cfg.device_aliases
            .insert(String::new(), "Empty Key".to_string());
        cfg.device_aliases
            .insert("k".repeat(MAX_DEVICE_ID_BYTES + 1), "Long Key".to_string());
        cfg.device_aliases
            .insert("dev:blank".to_string(), " \t\n\r\x07 ".to_string());
        cfg.device_aliases.insert(
            "dev:ctrl".to_string(),
            "  My\x00\n\t Mouse\x1b  ".to_string(),
        );
        let long_alias = format!("  {}   extra  ", "a".repeat(62));
        cfg.device_aliases
            .insert("dev:long".to_string(), long_alias);

        let clean = cfg.sanitized();
        assert_eq!(clean.hidden_in_widgets.len(), MAX_HIDDEN_DEVICES);
        assert!(clean
            .hidden_in_widgets
            .iter()
            .all(|id| !id.is_empty() && id.len() <= MAX_DEVICE_ID_BYTES));
        assert!(clean.hidden_in_widgets.contains("wdev:000"));
        assert!(!clean.hidden_in_widgets.contains("wdev:299"));

        assert!(!clean.device_aliases.contains_key(""));
        assert!(!clean.device_aliases.contains_key("dev:blank"));
        assert_eq!(
            clean.device_aliases.get("dev:ctrl").map(String::as_str),
            Some("My Mouse")
        );
        // 62 'a's + 2 spaces truncated to 64 chars, then trimmed again -> 62 'a's
        assert_eq!(
            clean.device_aliases.get("dev:long").map(String::as_str),
            Some("a".repeat(62).as_str())
        );

        // Cap device_aliases and device_categories at 256 deterministically by sorted key
        let mut big = AppConfig::default();
        big.device_categories
            .insert(String::new(), DeviceCategory::Mouse);
        big.device_categories.insert(
            "c".repeat(MAX_DEVICE_ID_BYTES + 1),
            DeviceCategory::Keyboard,
        );
        for i in 0..300 {
            let key = format!("dev:{i:03}");
            big.device_aliases.insert(key.clone(), format!("Alias {i}"));
            big.device_categories.insert(key, DeviceCategory::Gamepad);
        }
        let clean_big = big.sanitized();
        assert_eq!(clean_big.device_aliases.len(), MAX_HIDDEN_DEVICES);
        assert!(clean_big.device_aliases.contains_key("dev:000"));
        assert!(clean_big.device_aliases.contains_key("dev:255"));
        assert!(!clean_big.device_aliases.contains_key("dev:256"));

        assert_eq!(clean_big.device_categories.len(), MAX_HIDDEN_DEVICES);
        assert!(clean_big.device_categories.contains_key("dev:000"));
        assert!(clean_big.device_categories.contains_key("dev:255"));
        assert!(!clean_big.device_categories.contains_key("dev:256"));
    }

    #[test]
    fn taskbar_monitors_and_close_action_round_trip_and_default() {
        let legacy: AppConfig = serde_json::from_str(r#"{"taskbar_widget":true}"#)
            .expect("legacy config without taskbar_monitors/close_action");
        assert_eq!(legacy.taskbar_monitors, TaskbarMonitorMode::Primary);
        assert_eq!(legacy.close_action, CloseAction::Ask);

        for mode in [
            TaskbarMonitorMode::Primary,
            TaskbarMonitorMode::All,
            TaskbarMonitorMode::SecondaryOnly,
        ] {
            for action in [
                CloseAction::Ask,
                CloseAction::MinimizeToTray,
                CloseAction::Quit,
            ] {
                let cfg = AppConfig {
                    taskbar_monitors: mode,
                    close_action: action,
                    ..Default::default()
                };
                let json = serde_json::to_string(&cfg).expect("serialize config");
                let back: AppConfig = serde_json::from_str(&json).expect("deserialize config");
                assert_eq!(back.taskbar_monitors, mode);
                assert_eq!(back.close_action, action);
            }
        }
    }
}
