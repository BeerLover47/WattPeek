use async_trait::async_trait;
use battmon_core::{
    BatteryProvider, ChargingState, ConnectionKind, DeviceBattery, ProviderError,
};
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};
use zbus::zvariant::{OwnedObjectPath, OwnedValue};
use zbus::{proxy, Connection};

type ManagedObjects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

#[proxy(
    interface = "org.freedesktop.DBus.ObjectManager",
    default_service = "org.bluez",
    default_path = "/"
)]
trait BluezObjectManager {
    fn get_managed_objects(&self) -> zbus::Result<ManagedObjects>;
}

/// Reads `org.bluez.Battery1` devices from the Linux BlueZ D-Bus ObjectManager.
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
        let conn = Connection::system()
            .await
            .map_err(|e| ProviderError::Unavailable(format!("D-Bus system bus: {e}")))?;

        let manager = BluezObjectManagerProxy::new(&conn)
            .await
            .map_err(|e| ProviderError::Unavailable(format!("BlueZ proxy: {e}")))?;

        let objects = manager
            .get_managed_objects()
            .await
            .map_err(|e| ProviderError::Unavailable(format!("BlueZ GetManagedObjects: {e}")))?;

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let mut out = Vec::new();
        for (path, ifaces) in objects {
            let Some(dev_props) = ifaces.get("org.bluez.Device1") else {
                continue;
            };
            let Some(bat_props) = ifaces.get("org.bluez.Battery1") else {
                continue;
            };

            let connected = dev_props
                .get("Connected")
                .and_then(|v| bool::try_from(v.clone()).ok())
                .unwrap_or(false);
            if !connected {
                continue;
            }

            let pct = bat_props
                .get("Percentage")
                .and_then(|v| u8::try_from(v.clone()).ok());
            if pct.is_none() {
                continue;
            }

            let raw_name = dev_props
                .get("Alias")
                .or_else(|| dev_props.get("Name"))
                .and_then(|v| String::try_from(v.clone()).ok());

            let icon_hint = dev_props
                .get("Icon")
                .and_then(|v| String::try_from(v.clone()).ok())
                .unwrap_or_default();

            let address = dev_props
                .get("Address")
                .and_then(|v| String::try_from(v.clone()).ok())
                .unwrap_or_else(|| path.as_str().to_string());

            let hint = format!("{} {}", icon_hint, raw_name.as_deref().unwrap_or_default());
            let category = DeviceBattery::infer_category_from_name(&hint);

            out.push(DeviceBattery {
                id: format!("bluez:{address}"),
                name: category.label_ru().into(),
                raw_name,
                alias: None,
                category,
                connection: ConnectionKind::Bluetooth,
                percent: pct,
                sub_batteries: Vec::new(),
                charging: ChargingState::Unknown,
                voltage_mv: None,
                source: "bluez".into(),
                updated_at_epoch: now,
                estimated_hours_left: None,
                hidden: false,
                sleeping: false,
            });
        }

        Ok(out)
    }
}
