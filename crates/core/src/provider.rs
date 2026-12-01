use crate::model::{DeviceBattery, ProbeEntry};
use async_trait::async_trait;
use thiserror::Error;

/// Errors raised by platform or hardware battery providers.
#[derive(Debug, Error)]
pub enum ProviderError {
    #[error("provider unavailable on this system: {0}")]
    Unavailable(String),
    #[error("I/O or bus communication failed: {0}")]
    Transport(String),
    #[error("protocol parse error: {0}")]
    Protocol(String),
}

/// Combined devices and optional hardware probe entries returned by a provider poll.
#[derive(Debug, Clone, Default)]
pub struct PollOutcome {
    pub devices: Vec<DeviceBattery>,
    pub probes: Vec<ProbeEntry>,
}

/// Cross-platform abstraction over OS power APIs and direct HID drivers.
#[async_trait]
pub trait BatteryProvider: Send + Sync {
    fn name(&self) -> &'static str;

    /// Polls all currently reachable devices for this provider.
    async fn poll_devices(&self) -> Result<Vec<DeviceBattery>, ProviderError>;

    /// Polls devices along with diagnostic probe details for Developer Mode.
    async fn poll_with_diagnostics(&self) -> Result<PollOutcome, ProviderError> {
        let devices = self.poll_devices().await?;
        Ok(PollOutcome {
            devices,
            probes: Vec::new(),
        })
    }
}
