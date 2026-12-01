use async_trait::async_trait;
use battmon_core::{
    BatteryProvider, ChargingState, ConnectionKind, DeviceBattery, ProviderError,
};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::GUID;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDevicePropertyW, DIGCF_ALLCLASSES, DIGCF_PRESENT, HDEVINFO, SP_DEVINFO_DATA,
};
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_FriendlyName, DEVPKEY_Device_InstanceId, DEVPKEY_NAME, DEVPROPTYPE,
    DEVPROP_TYPE_BYTE, DEVPROP_TYPE_UINT32, DEVPROPKEY,
};

/// Official Windows PnP key `{104EA319-6EE2-4701-BD47-8DDBF425BBE5}, 2` (`DEVPKEY_Bluetooth_Battery`).
const DEVPKEY_BLUETOOTH_BATTERY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_values(
        0x104ea319,
        0x6ee2,
        0x4701,
        [0xbd, 0x47, 0x8d, 0xdb, 0xf4, 0x25, 0xbb, 0xe5],
    ),
    pid: 2,
};

/// Reads Bluetooth device battery percentages exposed by Windows PnP (`DEVPKEY_Bluetooth_Battery`).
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

struct DevInfoGuard(HDEVINFO);
impl Drop for DevInfoGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = SetupDiDestroyDeviceInfoList(self.0);
        }
    }
}

unsafe fn read_devprop_raw(
    set: HDEVINFO,
    data: &SP_DEVINFO_DATA,
    key: &DEVPROPKEY,
) -> Option<(DEVPROPTYPE, Vec<u8>)> {
    let mut prop_type = DEVPROPTYPE::default();
    let mut required = 0u32;
    let _ = SetupDiGetDevicePropertyW(set, data, key, &mut prop_type, None, Some(&mut required), 0);
    if required == 0 {
        return None;
    }
    let mut buf = vec![0u8; required as usize];
    SetupDiGetDevicePropertyW(
        set,
        data,
        key,
        &mut prop_type,
        Some(&mut buf),
        Some(&mut required),
        0,
    )
    .ok()?;
    buf.truncate(required as usize);
    Some((prop_type, buf))
}

unsafe fn read_devprop_string(
    set: HDEVINFO,
    data: &SP_DEVINFO_DATA,
    key: &DEVPROPKEY,
) -> Option<String> {
    let (_, buf) = read_devprop_raw(set, data, key)?;
    if buf.len() < 2 {
        return None;
    }
    let wide: Vec<u16> = buf
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .take_while(|&w| w != 0)
        .collect();
    let s = String::from_utf16_lossy(&wide).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

unsafe fn read_battery_percent(set: HDEVINFO, data: &SP_DEVINFO_DATA) -> Option<u8> {
    let (prop_type, buf) = read_devprop_raw(set, data, &DEVPKEY_BLUETOOTH_BATTERY)?;
    if prop_type == DEVPROP_TYPE_BYTE && !buf.is_empty() {
        Some(buf[0].min(100))
    } else if prop_type == DEVPROP_TYPE_UINT32 && buf.len() >= 4 {
        let val = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
        Some((val.min(100)) as u8)
    } else if !buf.is_empty() {
        Some(buf[0].min(100))
    } else {
        None
    }
}

fn scan_pnp_sync() -> Result<Vec<DeviceBattery>, ProviderError> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    unsafe {
        let dev_info = SetupDiGetClassDevsW(None, None, None, DIGCF_ALLCLASSES | DIGCF_PRESENT)
            .map_err(|e| ProviderError::Unavailable(format!("SetupDiGetClassDevsW: {e}")))?;
        let _guard = DevInfoGuard(dev_info);

        let mut devices = Vec::new();
        let mut idx = 0u32;
        let mut dev_data = SP_DEVINFO_DATA {
            cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };

        while SetupDiEnumDeviceInfo(dev_info, idx, &mut dev_data).is_ok() {
            idx += 1;

            let Some(percent) = read_battery_percent(dev_info, &dev_data) else {
                continue;
            };

            let raw_name = read_devprop_string(dev_info, &dev_data, &DEVPKEY_Device_FriendlyName)
                .or_else(|| read_devprop_string(dev_info, &dev_data, &DEVPKEY_NAME));

            let instance_id = read_devprop_string(dev_info, &dev_data, &DEVPKEY_Device_InstanceId)
                .unwrap_or_else(|| format!("winpnp:{idx}"));

            let connection = if instance_id.to_ascii_uppercase().contains("BTHLE") {
                ConnectionKind::BluetoothLE
            } else {
                ConnectionKind::Bluetooth
            };

            let category = DeviceBattery::infer_category_from_name(
                raw_name.as_deref().unwrap_or(&instance_id),
            );

            devices.push(DeviceBattery {
                id: format!("winpnp:{instance_id}"),
                category,
                connection,
                name: category.label_ru().into(),
                raw_name,
                alias: None,
                percent: Some(percent),
                sub_batteries: Vec::new(),
                charging: ChargingState::Unknown,
                voltage_mv: None,
                source: "win-pnp".into(),
                updated_at_epoch: now,
                estimated_hours_left: None,
                hidden: false,
            });
        }

        Ok(devices)
    }
}

#[async_trait]
impl BatteryProvider for WindowsPnpProvider {
    fn name(&self) -> &'static str {
        "win-pnp"
    }

    async fn poll_devices(&self) -> Result<Vec<DeviceBattery>, ProviderError> {
        tokio::task::spawn_blocking(scan_pnp_sync)
            .await
            .map_err(|e| ProviderError::Transport(format!("WinPnP task join error: {e}")))?
    }
}
