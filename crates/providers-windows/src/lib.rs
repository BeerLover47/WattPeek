#[cfg(target_os = "windows")]
mod ble_gatt;
#[cfg(target_os = "windows")]
mod pnp;
#[cfg(target_os = "windows")]
mod xinput;

#[cfg(target_os = "windows")]
pub use ble_gatt::WindowsBleGattProvider;
#[cfg(target_os = "windows")]
pub use pnp::WindowsPnpProvider;
#[cfg(target_os = "windows")]
pub use xinput::WindowsXInputProvider;

#[cfg(not(target_os = "windows"))]
mod stub {
    use async_trait::async_trait;
    use battmon_core::{BatteryProvider, DeviceBattery, PollOutcome, ProviderError};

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
        async fn poll_with_diagnostics(&self) -> Result<PollOutcome, ProviderError> {
            Ok(PollOutcome::default())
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
        async fn poll_with_diagnostics(&self) -> Result<PollOutcome, ProviderError> {
            Ok(PollOutcome::default())
        }
    }

    pub struct WindowsXInputProvider;
    impl WindowsXInputProvider {
        pub fn new() -> Self {
            Self
        }
    }
    impl Default for WindowsXInputProvider {
        fn default() -> Self {
            Self::new()
        }
    }

    #[async_trait]
    impl BatteryProvider for WindowsXInputProvider {
        fn name(&self) -> &'static str {
            "win-xinput"
        }
        async fn poll_devices(&self) -> Result<Vec<DeviceBattery>, ProviderError> {
            Ok(Vec::new())
        }
        async fn poll_with_diagnostics(&self) -> Result<PollOutcome, ProviderError> {
            Ok(PollOutcome::default())
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub use stub::{WindowsBleGattProvider, WindowsPnpProvider, WindowsXInputProvider};
