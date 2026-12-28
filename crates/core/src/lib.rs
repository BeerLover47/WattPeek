pub mod aggregator;
pub mod config;
pub mod hotkey;
pub mod mock;
pub mod model;
pub mod provider;

pub use aggregator::{analyze_discharge, DeviceAggregator, DischargeStats};
pub use config::{
    AppConfig, CloseAction, OverlayPosition, TaskbarMonitorMode, TaskbarPosition, TaskbarStyle,
    UiLanguage, UiTheme,
};
pub use hotkey::{HotkeyKey, HotkeySpec};
pub use mock::{demo_history, MockProvider};
pub use model::{
    ChargingState, ConnectionKind, DeviceBattery, DeviceCategory, DiagnosticSnapshot,
    NotificationEvent, ProbeEntry, ProbeOutcome, ProviderStatus, SubBattery,
};
pub use provider::{BatteryProvider, PollOutcome, ProviderError};
