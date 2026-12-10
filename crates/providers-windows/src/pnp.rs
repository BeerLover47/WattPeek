use async_trait::async_trait;
use battmon_core::{
    BatteryProvider, ChargingState, ConnectionKind, DeviceBattery, PollOutcome, ProbeEntry,
    ProbeOutcome, ProviderError,
};
use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::GUID;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDevicePropertyW, DIGCF_ALLCLASSES, DIGCF_PRESENT, HDEVINFO, SP_DEVINFO_DATA,
};
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_BusReportedDeviceDesc, DEVPKEY_Device_ContainerId, DEVPKEY_Device_FriendlyName,
    DEVPKEY_Device_InstanceId, DEVPKEY_NAME, DEVPROPKEY, DEVPROPTYPE, DEVPROP_TYPE_BOOLEAN,
    DEVPROP_TYPE_BYTE, DEVPROP_TYPE_GUID, DEVPROP_TYPE_UINT32,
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

/// Official Windows PnP key `{83DA6326-97A6-4088-9453-A1923F573B29}, 15` (`DEVPKEY_Device_IsConnected`).
const DEVPKEY_DEVICE_IS_CONNECTED: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x83da6326_97a6_4088_9453_a1923f573b29),
    pid: 15,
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

#[derive(Debug, Clone)]
struct ContainerNodeNames {
    instance_id: Option<String>,
    friendly_name: Option<String>,
    bus_desc: Option<String>,
    devpkey_name: Option<String>,
}

#[derive(Debug, Clone)]
struct BatteryNode {
    idx: u32,
    percent: u8,
    is_connected: Option<bool>,
    container_id: Option<GUID>,
    names: ContainerNodeNames,
}

#[derive(Debug, Clone)]
struct RootBtNode {
    container_id: Option<GUID>,
    names: ContainerNodeNames,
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

unsafe fn read_devprop_bool(
    set: HDEVINFO,
    data: &SP_DEVINFO_DATA,
    key: &DEVPROPKEY,
) -> Option<bool> {
    let (prop_type, buf) = read_devprop_raw(set, data, key)?;
    if buf.is_empty() {
        return None;
    }
    if prop_type == DEVPROP_TYPE_BOOLEAN || prop_type == DEVPROP_TYPE_BYTE {
        Some(buf[0] != 0)
    } else if prop_type == DEVPROP_TYPE_UINT32 && buf.len() >= 4 {
        Some(u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]) != 0)
    } else {
        Some(buf.iter().any(|&b| b != 0))
    }
}

unsafe fn read_devprop_guid(
    set: HDEVINFO,
    data: &SP_DEVINFO_DATA,
    key: &DEVPROPKEY,
) -> Option<GUID> {
    let (prop_type, buf) = read_devprop_raw(set, data, key)?;
    if prop_type != DEVPROP_TYPE_GUID || buf.len() < 16 {
        return None;
    }
    let guid = GUID::from_values(
        u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]),
        u16::from_le_bytes([buf[4], buf[5]]),
        u16::from_le_bytes([buf[6], buf[7]]),
        [
            buf[8], buf[9], buf[10], buf[11], buf[12], buf[13], buf[14], buf[15],
        ],
    );
    if guid == GUID::zeroed() {
        None
    } else {
        Some(guid)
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

fn is_bt_root_instance(instance_id: Option<&str>) -> bool {
    let Some(id) = instance_id else {
        return false;
    };
    let upper = id.to_ascii_uppercase();
    upper.starts_with("BTHENUM\\DEV_") || upper.starts_with("BTHLE\\DEV_")
}

fn is_generic_pnp_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return true;
    }
    lower == "bluetooth"
        || lower == "battery service"
        || lower.starts_with("bluetooth device")
        || lower.starts_with("microsoft bluetooth")
        || lower.starts_with("bluetooth le ")
        || lower.starts_with("bluetooth low energy")
        || lower.starts_with("bluetooth hid")
        || lower.starts_with("bluetooth audio")
        || lower.starts_with("bluetooth peripheral")
        || lower.contains("hands-free")
        || lower.contains("avrcp")
        || lower.starts_with("hid-compliant")
        || lower.starts_with("hid ")
        || lower.starts_with("generic ")
        || lower.contains("generic attribute")
        || lower.contains("rfcomm protocol")
        || lower.contains("transport driver")
        || lower.contains("audiogateway")
}

fn pick_name_from_candidate(names: &ContainerNodeNames, allow_generic: bool) -> Option<String> {
    [
        names.friendly_name.as_deref(),
        names.bus_desc.as_deref(),
        names.devpkey_name.as_deref(),
    ]
    .into_iter()
    .flatten()
    .map(str::trim)
    .filter(|s| !s.is_empty())
    .find(|s| allow_generic || !is_generic_pnp_name(s))
    .map(str::to_string)
}

fn find_name_in_container(siblings: &[ContainerNodeNames], allow_generic: bool) -> Option<String> {
    siblings
        .iter()
        .filter(|c| is_bt_root_instance(c.instance_id.as_deref()))
        .chain(siblings.iter())
        .find_map(|cand| pick_name_from_candidate(cand, allow_generic))
}

fn resolve_friendly_name(
    node_names: &ContainerNodeNames,
    container_id: Option<GUID>,
    containers: &HashMap<GUID, Vec<ContainerNodeNames>>,
) -> Option<String> {
    let siblings = container_id.and_then(|cid| containers.get(&cid).map(Vec::as_slice));

    pick_name_from_candidate(node_names, false)
        .or_else(|| siblings.and_then(|s| find_name_in_container(s, false)))
        .or_else(|| pick_name_from_candidate(node_names, true))
        .or_else(|| siblings.and_then(|s| find_name_in_container(s, true)))
}

fn make_probe(label: String, outcome: ProbeOutcome, detail: impl Into<String>) -> ProbeEntry {
    ProbeEntry {
        provider: "win-pnp".into(),
        label,
        vendor_id: None,
        product_id: None,
        usage_page: None,
        usage: None,
        outcome,
        detail: detail.into(),
    }
}

fn build_pnp_outcome(
    battery_nodes: Vec<BatteryNode>,
    bt_root_nodes: Vec<RootBtNode>,
    containers: &HashMap<GUID, Vec<ContainerNodeNames>>,
    now: u64,
) -> PollOutcome {
    let mut outcome = PollOutcome::default();
    let mut matched_containers: HashSet<GUID> = HashSet::new();

    for node in battery_nodes {
        let instance_id = node
            .names
            .instance_id
            .clone()
            .unwrap_or_else(|| format!("winpnp:{}", node.idx));
        let raw_name = resolve_friendly_name(&node.names, node.container_id, containers);
        let label = raw_name.clone().unwrap_or_else(|| instance_id.clone());

        if node.is_connected == Some(false) {
            outcome.probes.push(make_probe(
                label,
                ProbeOutcome::Sleeping,
                format!(
                    "Disconnected (DEVPKEY_Device_IsConnected=false, cached {}%) [{instance_id}]",
                    node.percent
                ),
            ));
            continue;
        }

        if let Some(cid) = node.container_id {
            matched_containers.insert(cid);
        }

        let connection = if instance_id.to_ascii_uppercase().contains("BTHLE") {
            ConnectionKind::BluetoothLE
        } else {
            ConnectionKind::Bluetooth
        };

        let category =
            DeviceBattery::infer_category_from_name(raw_name.as_deref().unwrap_or(&instance_id));

        outcome.devices.push(DeviceBattery {
            id: format!("winpnp:{instance_id}"),
            category,
            connection,
            name: category.label_ru().into(),
            raw_name,
            percent: Some(node.percent),
            sub_batteries: Vec::new(),
            charging: ChargingState::Unknown,
            voltage_mv: None,
            source: "win-pnp".into(),
            updated_at_epoch: now,
            estimated_hours_left: None,
            hidden: false,
            sleeping: false,
        });

        outcome.probes.push(make_probe(
            label,
            ProbeOutcome::Matched,
            format!("Battery {}% [{instance_id}]", node.percent),
        ));
    }

    for root in bt_root_nodes {
        if let Some(cid) = root.container_id {
            if matched_containers.contains(&cid) {
                continue;
            }
        }
        let instance_id = root
            .names
            .instance_id
            .clone()
            .unwrap_or_else(|| "<unknown Bluetooth root>".into());
        let label = resolve_friendly_name(&root.names, root.container_id, containers)
            .unwrap_or_else(|| instance_id.clone());
        outcome.probes.push(make_probe(
            label,
            ProbeOutcome::UnsupportedProtocol,
            format!("Connected Bluetooth node without DEVPKEY_BLUETOOTH_BATTERY [{instance_id}]"),
        ));
    }

    outcome
}

fn scan_pnp_sync() -> Result<PollOutcome, ProviderError> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    unsafe {
        let dev_info = SetupDiGetClassDevsW(None, None, None, DIGCF_ALLCLASSES | DIGCF_PRESENT)
            .map_err(|e| ProviderError::Unavailable(format!("SetupDiGetClassDevsW: {e}")))?;
        let _guard = DevInfoGuard(dev_info);

        let mut containers: HashMap<GUID, Vec<ContainerNodeNames>> = HashMap::new();
        let mut battery_nodes = Vec::new();
        let mut bt_root_nodes = Vec::new();

        let mut idx = 0u32;
        let mut dev_data = SP_DEVINFO_DATA {
            cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };

        while SetupDiEnumDeviceInfo(dev_info, idx, &mut dev_data).is_ok() {
            idx += 1;

            let percent = read_battery_percent(dev_info, &dev_data);
            let container_id = read_devprop_guid(dev_info, &dev_data, &DEVPKEY_Device_ContainerId);
            let instance_id = read_devprop_string(dev_info, &dev_data, &DEVPKEY_Device_InstanceId);
            let is_connected = read_devprop_bool(dev_info, &dev_data, &DEVPKEY_DEVICE_IS_CONNECTED);
            let is_bt_root =
                is_connected == Some(true) && is_bt_root_instance(instance_id.as_deref());

            if percent.is_some() || container_id.is_some() || is_bt_root {
                let names = ContainerNodeNames {
                    instance_id,
                    friendly_name: read_devprop_string(
                        dev_info,
                        &dev_data,
                        &DEVPKEY_Device_FriendlyName,
                    ),
                    bus_desc: read_devprop_string(
                        dev_info,
                        &dev_data,
                        &DEVPKEY_Device_BusReportedDeviceDesc,
                    ),
                    devpkey_name: read_devprop_string(dev_info, &dev_data, &DEVPKEY_NAME),
                };

                if let Some(cid) = container_id {
                    containers.entry(cid).or_default().push(names.clone());
                }

                if let Some(pct) = percent {
                    battery_nodes.push(BatteryNode {
                        idx,
                        percent: pct,
                        is_connected,
                        container_id,
                        names,
                    });
                } else if is_bt_root {
                    bt_root_nodes.push(RootBtNode {
                        container_id,
                        names,
                    });
                }
            }
        }

        Ok(build_pnp_outcome(
            battery_nodes,
            bt_root_nodes,
            &containers,
            now,
        ))
    }
}

#[async_trait]
impl BatteryProvider for WindowsPnpProvider {
    fn name(&self) -> &'static str {
        "win-pnp"
    }

    async fn poll_devices(&self) -> Result<Vec<DeviceBattery>, ProviderError> {
        Ok(self.poll_with_diagnostics().await?.devices)
    }

    async fn poll_with_diagnostics(&self) -> Result<PollOutcome, ProviderError> {
        tokio::task::spawn_blocking(scan_pnp_sync)
            .await
            .map_err(|e| ProviderError::Transport(format!("WinPnP task join error: {e}")))?
    }
}

#[cfg(test)]
mod tests {
    use super::{
        build_pnp_outcome, is_generic_pnp_name, resolve_friendly_name, BatteryNode,
        ContainerNodeNames, RootBtNode,
    };
    use battmon_core::{DeviceCategory, ProbeOutcome};
    use std::collections::HashMap;
    use windows::core::GUID;

    #[test]
    fn generic_pnp_names_are_detected() {
        assert!(is_generic_pnp_name(
            "Bluetooth Device (RFCOMM Protocol TDI)"
        ));
        assert!(is_generic_pnp_name("Hands-Free AG Audio"));
        assert!(is_generic_pnp_name("WH-1000XM5 Hands-Free"));
        assert!(is_generic_pnp_name(
            "Microsoft Bluetooth Avrcp Transport Driver"
        ));
        assert!(is_generic_pnp_name("Avrcp Transport"));
        assert!(is_generic_pnp_name("HID-compliant mouse"));
        assert!(!is_generic_pnp_name("WH-1000XM5"));
        assert!(!is_generic_pnp_name("Logitech MX Master 3S"));
    }

    #[test]
    fn resolves_clean_name_from_bus_desc_and_container_siblings() {
        let cid = GUID::from_u128(0x11223344_5566_7788_99aa_bbccddeeff00);

        let battery_node_names = ContainerNodeNames {
            instance_id: Some("BTHENUM\\{0000111e-0000-1000-8000-00805f9b34fb}\\1".into()),
            friendly_name: Some("Hands-Free AG Audio".into()),
            bus_desc: None,
            devpkey_name: Some("Microsoft Bluetooth Hands-Free Profile AudioGateway role".into()),
        };

        let parent_names = ContainerNodeNames {
            instance_id: Some("BTHENUM\\Dev_AABBCCDDEEFF\\1".into()),
            friendly_name: Some("Bluetooth Device".into()),
            bus_desc: Some("WH-1000XM5".into()),
            devpkey_name: None,
        };

        let mut containers = HashMap::new();
        containers.insert(cid, vec![battery_node_names.clone(), parent_names]);

        assert_eq!(
            resolve_friendly_name(&battery_node_names, Some(cid), &containers).as_deref(),
            Some("WH-1000XM5")
        );
    }

    #[test]
    fn skips_disconnected_nodes_and_records_diagnostics() {
        let cid_connected = GUID::from_u128(0xaaaa1111_2222_3333_4444_555566667777);
        let cid_disconnected = GUID::from_u128(0xbbbb1111_2222_3333_4444_555566667777);
        let cid_unsupported = GUID::from_u128(0xcccc1111_2222_3333_4444_555566667777);

        let connected_names = ContainerNodeNames {
            instance_id: Some("BTHLE\\Dev_112233445566\\1".into()),
            friendly_name: Some("MX Master 3S".into()),
            bus_desc: None,
            devpkey_name: None,
        };
        let disconnected_names = ContainerNodeNames {
            instance_id: Some("BTHENUM\\Dev_665544332211\\1".into()),
            friendly_name: Some("AirPods Pro".into()),
            bus_desc: None,
            devpkey_name: None,
        };
        let unsupported_names = ContainerNodeNames {
            instance_id: Some("BTHENUM\\Dev_001122334455\\1".into()),
            friendly_name: Some("JBL Flip 6".into()),
            bus_desc: None,
            devpkey_name: None,
        };

        let mut containers = HashMap::new();
        containers.insert(cid_connected, vec![connected_names.clone()]);
        containers.insert(cid_disconnected, vec![disconnected_names.clone()]);
        containers.insert(cid_unsupported, vec![unsupported_names.clone()]);

        let outcome = build_pnp_outcome(
            vec![
                BatteryNode {
                    idx: 1,
                    percent: 85,
                    is_connected: Some(true),
                    container_id: Some(cid_connected),
                    names: connected_names,
                },
                BatteryNode {
                    idx: 2,
                    percent: 40,
                    is_connected: Some(false),
                    container_id: Some(cid_disconnected),
                    names: disconnected_names,
                },
            ],
            vec![RootBtNode {
                container_id: Some(cid_unsupported),
                names: unsupported_names,
            }],
            &containers,
            12345,
        );

        assert_eq!(outcome.devices.len(), 1);
        assert_eq!(outcome.devices[0].raw_name.as_deref(), Some("MX Master 3S"));
        assert_eq!(outcome.devices[0].category, DeviceCategory::Mouse);
        assert_eq!(outcome.devices[0].percent, Some(85));

        assert_eq!(outcome.probes.len(), 3);
        assert_eq!(outcome.probes[0].outcome, ProbeOutcome::Matched);
        assert_eq!(outcome.probes[1].outcome, ProbeOutcome::Sleeping);
        assert_eq!(outcome.probes[2].outcome, ProbeOutcome::UnsupportedProtocol);
    }
}
