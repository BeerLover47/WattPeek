#[cfg(target_os = "linux")]
mod bluez;
#[cfg(target_os = "linux")]
mod sysfs;
#[cfg(target_os = "linux")]
mod upower;

#[cfg(target_os = "linux")]
pub use bluez::BluezProvider;
#[cfg(target_os = "linux")]
pub use sysfs::SysfsPowerProvider;
#[cfg(target_os = "linux")]
pub use upower::UPowerProvider;

#[cfg(not(target_os = "linux"))]
mod stub {
    use async_trait::async_trait;
    use battmon_core::{BatteryProvider, DeviceBattery, ProviderError};

    pub struct UPowerProvider;
    impl Default for UPowerProvider {
        fn default() -> Self {
            Self::new()
        }
    }
    impl UPowerProvider {
        pub fn new() -> Self {
            Self
        }
    }

    #[async_trait]
    impl BatteryProvider for UPowerProvider {
        fn name(&self) -> &'static str {
            "upower"
        }
        async fn poll_devices(&self) -> Result<Vec<DeviceBattery>, ProviderError> {
            Ok(Vec::new())
        }
    }

    pub struct BluezProvider;
    impl BluezProvider {
        pub fn new() -> Self {
            Self
        }
    }
    impl Default for BluezProvider {
        fn default() -> Self {
            Self::new()
        }
    }

    #[async_trait]
    impl BatteryProvider for BluezProvider {
        fn name(&self) -> &'static str {
            "bluez"
        }
        async fn poll_devices(&self) -> Result<Vec<DeviceBattery>, ProviderError> {
            Ok(Vec::new())
        }
    }

    pub struct SysfsPowerProvider;
    impl Default for SysfsPowerProvider {
        fn default() -> Self {
            Self::new()
        }
    }
    impl SysfsPowerProvider {
        pub fn new() -> Self {
            Self
        }
    }

    #[async_trait]
    impl BatteryProvider for SysfsPowerProvider {
        fn name(&self) -> &'static str {
            "sysfs"
        }
        async fn poll_devices(&self) -> Result<Vec<DeviceBattery>, ProviderError> {
            Ok(Vec::new())
        }
    }
}

#[cfg(not(target_os = "linux"))]
pub use stub::{BluezProvider, SysfsPowerProvider, UPowerProvider};
