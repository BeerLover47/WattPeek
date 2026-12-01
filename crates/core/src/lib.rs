pub mod aggregator;
pub mod config;
pub mod mock;
pub mod model;
pub mod provider;

pub use aggregator::DeviceAggregator;
pub use config::{AppConfig, UiTheme};
pub use mock::MockProvider;
pub use model::{
    ChargingState, ConnectionKind, DeviceBattery, DeviceCategory, NotificationEvent, SubBattery,
};
pub use provider::{BatteryProvider, ProviderError};
