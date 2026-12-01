use async_trait::async_trait;
use battmon_core::{
    BatteryProvider, ChargingState, ConnectionKind, DeviceBattery, ProviderError,
};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::GUID;
use windows::Devices::Bluetooth::BluetoothConnectionStatus;
use windows::Devices::Bluetooth::BluetoothLEDevice;
use windows::Devices::Bluetooth::GenericAttributeProfile::{
    GattCharacteristicsResult, GattCommunicationStatus, GattDeviceServicesResult,
    GattReadResult,
};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Storage::Streams::DataReader;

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

fn poll_ble_gatt_sync() -> Result<Vec<DeviceBattery>, ProviderError> {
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

    let mut out = Vec::new();
    let count = infos.Size().unwrap_or(0);

    for i in 0..count {
        let Ok(info) = infos.GetAt(i) else {
            continue;
        };
        let Ok(id) = info.Id() else {
            continue;
        };

        let Ok(ble_dev) = BluetoothLEDevice::FromIdAsync(&id).and_then(|op| op.get()) else {
            continue;
        };

        let Ok(services_res): Result<GattDeviceServicesResult, _> = ble_dev
            .GetGattServicesForUuidAsync(UUID_BATTERY_SERVICE)
            .and_then(|op| op.get())
        else {
            continue;
        };
        if services_res.Status().ok() != Some(GattCommunicationStatus::Success) {
            continue;
        }
        let Ok(services) = services_res.Services() else {
            continue;
        };
        let Ok(service) = services.GetAt(0) else {
            continue;
        };

        let Ok(chars_res): Result<GattCharacteristicsResult, _> = service
            .GetCharacteristicsForUuidAsync(UUID_BATTERY_LEVEL)
            .and_then(|op| op.get())
        else {
            continue;
        };
        if chars_res.Status().ok() != Some(GattCommunicationStatus::Success) {
            continue;
        }
        let Ok(chars) = chars_res.Characteristics() else {
            continue;
        };
        let Ok(ch) = chars.GetAt(0) else {
            continue;
        };

        let Ok(read_res): Result<GattReadResult, _> = ch.ReadValueAsync().and_then(|op| op.get())
        else {
            continue;
        };
        if read_res.Status().ok() != Some(GattCommunicationStatus::Success) {
            continue;
        }
        let Ok(val) = read_res.Value() else {
            continue;
        };
        let Ok(reader) = DataReader::FromBuffer(&val) else {
            continue;
        };
        let Ok(pct) = reader.ReadByte() else {
            continue;
        };

        let raw_name = info.Name().ok().map(|s| s.to_string());
        let category = DeviceBattery::infer_category_from_name(
            raw_name.as_deref().unwrap_or_default(),
        );
        let id_str = id.to_string();
        out.push(DeviceBattery {
            id: format!("blegatt:{id_str}"),
            category,
            connection: ConnectionKind::BluetoothLE,
            name: category.label_ru().into(),
            raw_name,
            alias: None,
            percent: Some(pct.min(100)),
            sub_batteries: Vec::new(),
            charging: ChargingState::Unknown,
            voltage_mv: None,
            source: "ble-gatt".into(),
            updated_at_epoch: now,
            estimated_hours_left: None,
            hidden: false,
        });
    }

    Ok(out)
}

#[async_trait]
impl BatteryProvider for WindowsBleGattProvider {
    fn name(&self) -> &'static str {
        "ble-gatt"
    }

    async fn poll_devices(&self) -> Result<Vec<DeviceBattery>, ProviderError> {
        tokio::task::spawn_blocking(poll_ble_gatt_sync)
            .await
            .map_err(|e| ProviderError::Transport(format!("BLE GATT task join error: {e}")))?
    }
}
