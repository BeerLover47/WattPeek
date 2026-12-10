use async_trait::async_trait;
use battmon_core::{
    BatteryProvider, ChargingState, ConnectionKind, DeviceBattery, PollOutcome, ProbeEntry,
    ProbeOutcome, ProviderError,
};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::{GUID, HRESULT};
use windows::Devices::Bluetooth::GenericAttributeProfile::{
    GattCharacteristic, GattCharacteristicsResult, GattCommunicationStatus, GattDeviceService,
    GattDeviceServicesResult, GattReadResult,
};
use windows::Devices::Bluetooth::{
    BluetoothCacheMode, BluetoothConnectionStatus, BluetoothLEDevice,
};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Storage::Streams::DataReader;
use windows::Win32::Foundation::{RPC_E_CHANGED_MODE, S_FALSE, S_OK};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

/// Standard Bluetooth SIG GATT Battery Service UUID (`0x180F`).
const UUID_BATTERY_SERVICE: GUID = GUID::from_u128(0x0000180f_0000_1000_8000_00805f9b34fb);
/// Standard Bluetooth SIG GATT Battery Level characteristic UUID (`0x2A19`).
const UUID_BATTERY_LEVEL: GUID = GUID::from_u128(0x00002a19_0000_1000_8000_00805f9b34fb);

/// Reads GATT Battery Service (`0x180F` / `0x2A19`) from connected BLE devices on Windows.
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

fn classify_com_init(hr: HRESULT) -> Result<bool, ProviderError> {
    if hr == S_OK || hr == S_FALSE {
        Ok(true)
    } else if hr == RPC_E_CHANGED_MODE {
        // Thread already initialized with another COM apartment model; usable without CoUninitialize.
        Ok(false)
    } else {
        Err(ProviderError::Unavailable(format!(
            "CoInitializeEx(COINIT_MULTITHREADED) failed: 0x{:08X}",
            hr.0 as u32
        )))
    }
}

/// Ensures COM MTA is initialized on `spawn_blocking` worker threads for WinRT BLE calls.
struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn init_mta() -> Result<Self, ProviderError> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let should_uninit = classify_com_init(hr)?;
        Ok(Self { should_uninit })
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

/// RAII guard that closes `BluetoothLEDevice` so Windows does not leak active GATT references.
struct BleDeviceGuard(BluetoothLEDevice);

impl Drop for BleDeviceGuard {
    fn drop(&mut self) {
        let _ = self.0.Close();
    }
}

/// RAII guard that closes `GattDeviceService` after reading characteristics.
struct GattServiceGuard(GattDeviceService);

impl Drop for GattServiceGuard {
    fn drop(&mut self) {
        let _ = self.0.Close();
    }
}

fn make_probe(label: String, outcome: ProbeOutcome, detail: impl Into<String>) -> ProbeEntry {
    ProbeEntry {
        provider: "ble-gatt".into(),
        label,
        vendor_id: None,
        product_id: None,
        usage_page: None,
        usage: None,
        outcome,
        detail: detail.into(),
    }
}

fn extract_battery_byte(read_res: &GattReadResult) -> Result<u8, String> {
    let val = read_res
        .Value()
        .map_err(|e| format!("GattReadResult::Value failed: {e}"))?;
    let reader =
        DataReader::FromBuffer(&val).map_err(|e| format!("DataReader::FromBuffer failed: {e}"))?;
    let len = reader
        .UnconsumedBufferLength()
        .map_err(|e| format!("UnconsumedBufferLength failed: {e}"))?;
    if len == 0 {
        return Err("Empty GATT Battery Level buffer".into());
    }
    reader
        .ReadByte()
        .map(|pct| pct.min(100))
        .map_err(|e| format!("DataReader::ReadByte failed: {e}"))
}

fn read_characteristic_battery(ch: &GattCharacteristic) -> Result<u8, String> {
    let uncached_err = match ch
        .ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached)
        .and_then(|op| op.get())
    {
        Ok(res) => match res.Status().ok() {
            Some(GattCommunicationStatus::Success) => match extract_battery_byte(&res) {
                Ok(pct) => return Ok(pct),
                Err(err) => err,
            },
            status => format!("uncached status={status:?}"),
        },
        Err(e) => format!("uncached error={e}"),
    };

    // Fall back to default/cached read if uncached read failed on this adapter or peripheral.
    match ch.ReadValueAsync().and_then(|op| op.get()) {
        Ok(res) => match res.Status().ok() {
            Some(GattCommunicationStatus::Success) => extract_battery_byte(&res),
            status => Err(format!(
                "GATT read failed ({uncached_err}; fallback status={status:?})"
            )),
        },
        Err(e) => Err(format!(
            "GATT read failed ({uncached_err}; fallback error={e})"
        )),
    }
}

enum ServiceReadResult {
    Battery(u8),
    Unsupported(String),
    Failed(String),
}

fn read_battery_from_service(service: &GattDeviceService) -> ServiceReadResult {
    let chars_res: GattCharacteristicsResult = match service
        .GetCharacteristicsForUuidAsync(UUID_BATTERY_LEVEL)
        .and_then(|op| op.get())
    {
        Ok(res) => res,
        Err(e) => {
            return ServiceReadResult::Failed(format!(
                "GetCharacteristicsForUuidAsync(0x2A19) failed: {e}"
            ))
        }
    };

    match chars_res.Status().ok() {
        Some(GattCommunicationStatus::Success) => {}
        Some(GattCommunicationStatus::ProtocolError) => {
            return ServiceReadResult::Unsupported(
                "Battery Level characteristic (0x2A19) protocol error".into(),
            );
        }
        status => {
            return ServiceReadResult::Failed(format!(
                "GetCharacteristicsForUuidAsync(0x2A19) status={status:?}"
            ));
        }
    }

    let Ok(chars) = chars_res.Characteristics() else {
        return ServiceReadResult::Unsupported(
            "Battery Level characteristic (0x2A19) unavailable".into(),
        );
    };

    let char_count = chars.Size().unwrap_or(0);
    if char_count == 0 {
        return ServiceReadResult::Unsupported(
            "Battery Level characteristic (0x2A19) missing".into(),
        );
    }

    let mut last_err = None;
    for idx in 0..char_count {
        let Ok(ch) = chars.GetAt(idx) else {
            continue;
        };
        match read_characteristic_battery(&ch) {
            Ok(pct) => return ServiceReadResult::Battery(pct),
            Err(err) => last_err = Some(err),
        }
    }

    ServiceReadResult::Failed(
        last_err.unwrap_or_else(|| "Failed to read Battery Level characteristic".into()),
    )
}

fn probe_ble_device(info: &DeviceInformation, now: u64) -> (Option<DeviceBattery>, ProbeEntry) {
    let info_name = info
        .Name()
        .ok()
        .map(|s| s.to_string().trim().to_string())
        .filter(|s| !s.is_empty());

    let Ok(id) = info.Id() else {
        let label = info_name.unwrap_or_else(|| "<unknown BLE device>".into());
        return (
            None,
            make_probe(
                label,
                ProbeOutcome::Skipped,
                "DeviceInformation::Id missing",
            ),
        );
    };
    let id_str = id.to_string();

    let ble_dev = match BluetoothLEDevice::FromIdAsync(&id).and_then(|op| op.get()) {
        Ok(dev) => BleDeviceGuard(dev),
        Err(e) => {
            let label = info_name.unwrap_or_else(|| id_str.clone());
            return (
                None,
                make_probe(
                    label,
                    ProbeOutcome::Skipped,
                    format!("BluetoothLEDevice::FromIdAsync failed: {e}"),
                ),
            );
        }
    };

    let raw_name = info_name.or_else(|| {
        ble_dev
            .0
            .Name()
            .ok()
            .map(|s| s.to_string().trim().to_string())
            .filter(|s| !s.is_empty())
    });
    let label = raw_name.clone().unwrap_or_else(|| id_str.clone());

    let services_res: GattDeviceServicesResult = match ble_dev
        .0
        .GetGattServicesForUuidAsync(UUID_BATTERY_SERVICE)
        .and_then(|op| op.get())
    {
        Ok(res) => res,
        Err(e) => {
            return (
                None,
                make_probe(
                    label,
                    ProbeOutcome::Skipped,
                    format!("GetGattServicesForUuidAsync(0x180F) failed: {e}"),
                ),
            );
        }
    };

    match services_res.Status().ok() {
        Some(GattCommunicationStatus::Success) => {}
        Some(GattCommunicationStatus::ProtocolError) => {
            return (
                None,
                make_probe(
                    label,
                    ProbeOutcome::UnsupportedProtocol,
                    "GATT Battery Service (0x180F) protocol error",
                ),
            );
        }
        status => {
            return (
                None,
                make_probe(
                    label,
                    ProbeOutcome::Skipped,
                    format!("GetGattServicesForUuidAsync(0x180F) status={status:?}"),
                ),
            );
        }
    }

    let Ok(services) = services_res.Services() else {
        return (
            None,
            make_probe(
                label,
                ProbeOutcome::UnsupportedProtocol,
                "No GATT Battery Service (0x180F)",
            ),
        );
    };

    let svc_count = services.Size().unwrap_or(0);
    if svc_count == 0 {
        return (
            None,
            make_probe(
                label,
                ProbeOutcome::UnsupportedProtocol,
                "No GATT Battery Service (0x180F)",
            ),
        );
    }

    let mut battery_pct = None;
    let mut unsupported_reason = None;
    let mut failure_reason = None;

    for s_idx in 0..svc_count {
        let Ok(service) = services.GetAt(s_idx) else {
            continue;
        };
        let svc_guard = GattServiceGuard(service);
        if battery_pct.is_none() {
            match read_battery_from_service(&svc_guard.0) {
                ServiceReadResult::Battery(pct) => {
                    battery_pct = Some(pct);
                }
                ServiceReadResult::Unsupported(reason) => {
                    unsupported_reason = Some(reason);
                }
                ServiceReadResult::Failed(reason) => {
                    failure_reason = Some(reason);
                }
            }
        }
    }

    let Some(pct) = battery_pct else {
        let (outcome, detail) = if let Some(reason) = failure_reason {
            (ProbeOutcome::Skipped, reason)
        } else {
            (
                ProbeOutcome::UnsupportedProtocol,
                unsupported_reason
                    .unwrap_or_else(|| "Battery Level characteristic (0x2A19) missing".into()),
            )
        };
        return (None, make_probe(label, outcome, detail));
    };

    let category = DeviceBattery::infer_category_from_name(raw_name.as_deref().unwrap_or_default());
    let device = DeviceBattery {
        id: format!("blegatt:{id_str}"),
        category,
        connection: ConnectionKind::BluetoothLE,
        name: category.label_ru().into(),
        raw_name,
        percent: Some(pct),
        sub_batteries: Vec::new(),
        charging: ChargingState::Unknown,
        voltage_mv: None,
        source: "ble-gatt".into(),
        updated_at_epoch: now,
        estimated_hours_left: None,
        hidden: false,
        sleeping: false,
    };
    let probe = make_probe(
        label,
        ProbeOutcome::Matched,
        format!("Battery {pct}% (0x180F/0x2A19, id: {id_str})"),
    );
    (Some(device), probe)
}

fn poll_ble_gatt_sync() -> Result<PollOutcome, ProviderError> {
    let _com = ComGuard::init_mta()?;

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let aqs = BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(
        BluetoothConnectionStatus::Connected,
    )
    .map_err(|e| ProviderError::Unavailable(format!("BLE selector: {e}")))?;

    let infos = DeviceInformation::FindAllAsyncAqsFilter(&aqs)
        .and_then(|op| op.get())
        .map_err(|e| ProviderError::Transport(format!("BLE FindAllAsync: {e}")))?;

    let mut outcome = PollOutcome::default();
    let count = infos.Size().unwrap_or(0);

    for i in 0..count {
        let Ok(info) = infos.GetAt(i) else {
            continue;
        };
        let (dev_opt, probe) = probe_ble_device(&info, now);
        outcome.probes.push(probe);
        if let Some(dev) = dev_opt {
            outcome.devices.push(dev);
        }
    }

    Ok(outcome)
}

#[async_trait]
impl BatteryProvider for WindowsBleGattProvider {
    fn name(&self) -> &'static str {
        "ble-gatt"
    }

    async fn poll_devices(&self) -> Result<Vec<DeviceBattery>, ProviderError> {
        Ok(self.poll_with_diagnostics().await?.devices)
    }

    async fn poll_with_diagnostics(&self) -> Result<PollOutcome, ProviderError> {
        tokio::task::spawn_blocking(poll_ble_gatt_sync)
            .await
            .map_err(|e| ProviderError::Transport(format!("BLE GATT task join error: {e}")))?
    }
}

#[cfg(test)]
mod tests {
    use super::{classify_com_init, ComGuard};
    use windows::Win32::Foundation::{E_FAIL, RPC_E_CHANGED_MODE, S_FALSE, S_OK};
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

    #[test]
    fn com_init_classification_handles_ok_false_and_changed_mode() {
        assert!(classify_com_init(S_OK).unwrap());
        assert!(classify_com_init(S_FALSE).unwrap());
        assert!(!classify_com_init(RPC_E_CHANGED_MODE).unwrap());
        assert!(classify_com_init(E_FAIL).is_err());
    }

    #[test]
    fn com_guard_works_on_fresh_and_sta_threads() {
        let mta_ok = std::thread::spawn(|| {
            let first = ComGuard::init_mta().expect("first MTA init");
            assert!(first.should_uninit);
            let second = ComGuard::init_mta().expect("second MTA init");
            assert!(second.should_uninit);
        })
        .join();
        assert!(mta_ok.is_ok());

        let sta_ok = std::thread::spawn(|| {
            let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            assert!(hr == S_OK || hr == S_FALSE);
            let guard = ComGuard::init_mta()
                .expect("MTA init on STA thread should ignore RPC_E_CHANGED_MODE");
            assert!(!guard.should_uninit);
            drop(guard);
            unsafe { CoUninitialize() };
        })
        .join();
        assert!(sta_ok.is_ok());
    }
}
