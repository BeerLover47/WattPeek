#[cfg(target_os = "windows")]
mod ble_gatt;
#[cfg(target_os = "windows")]
mod pnp;

#[cfg(target_os = "windows")]
pub use ble_gatt::WindowsBleGattProvider;
#[cfg(target_os = "windows")]
pub use pnp::WindowsPnpProvider;

#[cfg(not(target_os = "windows"))]
mod stub {
    use async_trait::async_trait;
    use battmon_core::{BatteryProvider, DeviceBattery, ProviderError};

    pub struct WindowsPnpProvider;
    impl WindowsPnpProvider {
        pub fn new() -> Self {
            Self
        }
    }
    impl Default for WindowsPnpProvider {
        fn default() -> Self {
            Self::new()
        }
    }

    #[async_trait]
    impl BatteryProvider for WindowsPnpProvider {
        fn name(&self) -> &'static str {
            "win-pnp"
        }
        async fn poll_devices(&self) -> Result<Vec<DeviceBattery>, ProviderError> {
            Ok(Vec::new())
        }
    }

    pub struct WindowsBleGattProvider;
    impl WindowsBleGattProvider {
        pub fn new() -> Self {
            Self
        }
    }
    impl Default for WindowsBleGattProvider {
        fn default() -> Self {
            Self::new()
        }
    }

    #[async_trait]
    impl BatteryProvider for WindowsBleGattProvider {
        fn name(&self) -> &'static str {
            "ble-gatt"
        }
        async fn poll_devices(&self) -> Result<Vec<DeviceBattery>, ProviderError> {
            Ok(Vec::new())
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub use stub::{WindowsBleGattProvider, WindowsPnpProvider};
