pub mod aggregator;
pub mod config;
pub mod mock;
pub mod model;
pub mod provider;

pub use aggregator::DeviceAggregator;
pub use config::{AppConfig, OverlayPosition, TaskbarPosition, UiLanguage, UiLayout, UiTheme};
pub use mock::MockProvider;
pub use model::{
    ChargingState, ConnectionKind, DeviceBattery, DeviceCategory, DiagnosticSnapshot,
    NotificationEvent, ProbeEntry, ProbeOutcome, ProviderStatus, SubBattery,
};
pub use provider::{BatteryProvider, PollOutcome, ProviderError};
