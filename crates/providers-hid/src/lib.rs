pub mod airoha_headset_hid;
pub mod asus_rog_hid;
pub mod compx_hid;
pub mod controllers_hid;
pub mod corsair_bragi_hid;
pub mod corsair_hyperx_hid;
pub mod headset_extra_hid;
pub mod hid_report_battery;
pub mod lamzu_hid;
pub mod logitech_headset_hid;
pub mod logitech_hidpp;
pub mod mice_brands_hid;
pub mod mice_oem_hid;
pub mod razer_headset_hid;
pub mod razer_hid;
pub mod rongyuan_hid;
pub mod sonix_hid;
pub mod sony_hid;
pub mod steelseries_hid;
pub mod steelseries_mouse_hid;

use async_trait::async_trait;
use battmon_core::{
    BatteryProvider, ChargingState, ConnectionKind, DeviceBattery, DeviceCategory, PollOutcome,
    ProbeEntry, ProbeOutcome, ProviderError,
};
use hidapi::{DeviceInfo, HidApi, HidDevice};
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

/// Result of probing one HID interface against a vendor-specific battery protocol.
pub enum VendorPollStatus {
    Matched(Vec<DeviceBattery>),
    Sleeping(String),
    Unmatched(String),
    NotApplicable,
}

type VendorPollFn = fn(&HidDevice, &DeviceInfo, u64) -> VendorPollStatus;

const VENDOR_POLLERS: &[VendorPollFn] = &[
    sony_hid::poll_sony_controller_with_status,
    controllers_hid::poll_controller_with_status,
    logitech_headset_hid::poll_logitech_headset_with_status,
    steelseries_hid::poll_steelseries_with_status,
    steelseries_mouse_hid::poll_steelseries_mouse_with_status,
    razer_headset_hid::poll_razer_headset_with_status,
    corsair_bragi_hid::poll_corsair_bragi_with_status,
    corsair_hyperx_hid::poll_corsair_hyperx_with_status,
    asus_rog_hid::poll_asus_rog_with_status,
    airoha_headset_hid::poll_airoha_or_brand_headset_with_status,
    headset_extra_hid::poll_extra_headset_with_status,
    mice_brands_hid::poll_brand_mouse_with_status,
    mice_oem_hid::poll_oem_mouse_with_status,
    compx_hid::poll_compx_with_status,
    lamzu_hid::poll_lamzu_with_status,
    razer_hid::poll_razer_with_status,
    rongyuan_hid::poll_rongyuan_with_status,
    sonix_hid::poll_sonix_with_status,
];

/// Cross-platform universal USB/HID battery provider (Windows & Linux via `hidapi`).
/// Scans standard HID Battery/Power descriptors as well as Logitech, Sony (DualSense/DualShock/INZONE),
/// SteelSeries, EPOS, MCHOSE, ATK, Compx/CX52850, LAMZU Aurora, Razer, Corsair, HyperX, Rongyuan,
/// and SONiX wireless protocols.
pub struct HidBatteryProvider;

impl HidBatteryProvider {
    pub fn new() -> Self {
        Self
    }
}

impl Default for HidBatteryProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(target_os = "windows")]
mod win_hid_input {
    use std::ffi::CStr;
    use std::os::raw::c_void;

    const GENERIC_READ: u32 = 0x8000_0000;
    const FILE_SHARE_READ: u32 = 0x0000_0001;
    const FILE_SHARE_WRITE: u32 = 0x0000_0002;
    const OPEN_EXISTING: u32 = 3;
    const INVALID_HANDLE_VALUE: isize = -1;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(
            lp_file_name: *const u16,
            dw_desired_access: u32,
            dw_share_mode: u32,
            lp_security_attributes: *const c_void,
            dw_creation_disposition: u32,
            dw_flags_and_attributes: u32,
            h_template_file: isize,
        ) -> isize;
        fn CloseHandle(h_object: isize) -> i32;
    }

    #[link(name = "hid")]
    extern "system" {
        fn HidD_GetInputReport(
            hid_device_object: isize,
            report_buffer: *mut c_void,
            report_buffer_length: u32,
        ) -> u8;
    }

    /// Reads a HID Input Report over the USB control pipe (`HidD_GetInputReport`) on Windows.
    /// `buf[0]` must be pre-populated with the requested Report ID.
    pub fn get_input_report_by_path(path: &CStr, buf: &mut [u8]) -> Option<usize> {
        if buf.is_empty() || buf.len() > u32::MAX as usize {
            return None;
        }
        let path_str = path.to_str().ok()?;
        let wide: Vec<u16> = path_str.encode_utf16().chain(std::iter::once(0)).collect();

        // SAFETY: `wide` is NUL-terminated UTF-16 valid for the duration of `CreateFileW`,
        // `buf` points to `buf.len()` writable bytes, and `handle` is closed unconditionally
        // before returning when valid.
        unsafe {
            let mut handle = CreateFileW(
                wide.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                0,
            );
            if handle == INVALID_HANDLE_VALUE {
                handle = CreateFileW(
                    wide.as_ptr(),
                    0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    0,
                    0,
                );
            }
            if handle == INVALID_HANDLE_VALUE {
                return None;
            }
            let ok =
                HidD_GetInputReport(handle, buf.as_mut_ptr().cast::<c_void>(), buf.len() as u32)
                    != 0;
            CloseHandle(handle);
            ok.then_some(buf.len())
        }
    }
}

pub(crate) fn try_get_input_report(dev: &HidDevice, buf: &mut [u8]) -> Option<usize> {
    #[cfg(not(target_os = "windows"))]
    {
        dev.get_input_report(buf).ok()
    }
    #[cfg(target_os = "windows")]
    {
        let _ = (dev, buf);
        None
    }
}

/// Reads a HID Input Report over the control pipe (`HidD_GetInputReport` on Windows,
/// `HidDevice::get_input_report` on Linux/macOS). Only call on strictly matched devices
/// that require control-pipe input reports (Airoha RACE, Alienware AW920H, Apple Magic).
pub(crate) fn get_control_input_report(
    dev: &HidDevice,
    info: &DeviceInfo,
    buf: &mut [u8],
) -> Option<usize> {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = info;
        dev.get_input_report(buf).ok()
    }
    #[cfg(target_os = "windows")]
    {
        let _ = dev;
        win_hid_input::get_input_report_by_path(info.path(), buf)
    }
}

pub(crate) fn write_and_read_matching<T>(
    dev: &HidDevice,
    prefix: &[u8],
    pkt_len: usize,
    timeout_ms: i32,
    max_reads: usize,
    parser: impl Fn(&[u8]) -> Option<T>,
) -> Option<T> {
    let mut pkt = vec![0u8; pkt_len];
    let copy_len = prefix.len().min(pkt_len);
    pkt[..copy_len].copy_from_slice(&prefix[..copy_len]);
    if dev.write(&pkt).is_err() {
        return None;
    }

    let mut buf = [0u8; 128];
    for _ in 0..max_reads {
        let Ok(n) = dev.read_timeout(&mut buf, timeout_ms) else {
            break;
        };
        if n == 0 {
            break;
        }
        if let Some(parsed) = parser(&buf[..n]) {
            return Some(parsed);
        }
    }
    None
}

pub(crate) fn format_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn clean_product_name(info: &DeviceInfo) -> Option<String> {
    info.product_string()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub(crate) fn device_serial_or_vid_pid(info: &DeviceInfo) -> String {
    info.serial_number()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{:04x}:{:04x}", info.vendor_id(), info.product_id()))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_hid_device(
    id: String,
    raw_name: Option<String>,
    category: DeviceCategory,
    connection: ConnectionKind,
    percent: u8,
    charging: ChargingState,
    voltage_mv: Option<u16>,
    source: &str,
    now: u64,
) -> DeviceBattery {
    DeviceBattery {
        id,
        name: category.label_ru().into(),
        raw_name,
        category,
        connection,
        percent: Some(percent.min(100)),
        sub_batteries: Vec::new(),
        charging,
        voltage_mv,
        source: source.into(),
        updated_at_epoch: now,
        estimated_hours_left: None,
        hidden: false,
        sleeping: false,
    }
}

fn infer_category_from_hid(info: &DeviceInfo) -> DeviceCategory {
    match (info.usage_page(), info.usage()) {
        (0x01, 0x02) => DeviceCategory::Mouse,
        (0x01, 0x06) | (0x01, 0x07) => DeviceCategory::Keyboard,
        (0x01, 0x04) | (0x01, 0x05) => DeviceCategory::Gamepad,
        (0x0B, _) | (0x0C, _) => DeviceCategory::Headphones,
        (0x0D, _) => DeviceCategory::Stylus,
        _ => {
            let hint = info.product_string().unwrap_or_default();
            DeviceBattery::infer_category_from_name(hint)
        }
    }
}

fn is_standard_kb_mouse(usage_page: u16, usage: u16) -> bool {
    usage_page == 0x0001 && matches!(usage, 0x0002 | 0x0006)
}

fn is_hid_gamepad_collection(usage_page: u16, usage: u16) -> bool {
    usage_page == 0x0001 && matches!(usage, 0x0004 | 0x0005)
}

fn probe_label(info: &DeviceInfo) -> String {
    let product = clean_product_name(info);
    let mfg = info
        .manufacturer_string()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    match (mfg, product) {
        (Some(m), Some(p)) if !p.to_ascii_lowercase().contains(&m.to_ascii_lowercase()) => {
            format!("{m} {p}")
        }
        (_, Some(p)) => p,
        (Some(m), None) => format!("{m} ({:04x}:{:04x})", info.vendor_id(), info.product_id()),
        (None, None) => format!("HID {:04x}:{:04x}", info.vendor_id(), info.product_id()),
    }
}

fn make_probe(info: &DeviceInfo, outcome: ProbeOutcome, detail: impl Into<String>) -> ProbeEntry {
    ProbeEntry {
        provider: "hid".into(),
        label: probe_label(info),
        vendor_id: Some(info.vendor_id()),
        product_id: Some(info.product_id()),
        usage_page: Some(info.usage_page()),
        usage: Some(info.usage()),
        outcome,
        detail: detail.into(),
    }
}

fn format_matched_detail(dev: &DeviceBattery) -> String {
    let name = dev.raw_name.as_deref().unwrap_or(&dev.name);
    let pct = dev
        .percent
        .map(|p| format!("{p}%"))
        .unwrap_or_else(|| "?".into());
    format!("{name}: {pct} ({})", dev.source)
}

fn append_descriptor_summary(dev: &HidDevice, base: String) -> String {
    let mut desc = [0u8; 4096];
    let Ok(len) = dev.get_report_descriptor(&mut desc) else {
        return base;
    };
    match hid_report_battery::summarize_report_descriptor(&desc[..len]) {
        Some(summary) => format!("{base} ({summary})"),
        None => base,
    }
}

fn compact_probes(probes: Vec<ProbeEntry>) -> Vec<ProbeEntry> {
    let matched_vid_pids: HashSet<(Option<u16>, Option<u16>)> = probes
        .iter()
        .filter(|p| p.outcome == ProbeOutcome::Matched)
        .map(|p| (p.vendor_id, p.product_id))
        .collect();

    let active_vid_pids: HashSet<(Option<u16>, Option<u16>)> = probes
        .iter()
        .filter(|p| matches!(p.outcome, ProbeOutcome::Matched | ProbeOutcome::Sleeping))
        .map(|p| (p.vendor_id, p.product_id))
        .collect();

    let mut seen_keys = HashSet::new();
    let mut compacted = Vec::with_capacity(probes.len());

    for probe in probes {
        let vp = (probe.vendor_id, probe.product_id);
        if probe.outcome == ProbeOutcome::UnsupportedProtocol && active_vid_pids.contains(&vp) {
            continue;
        }
        if probe.outcome == ProbeOutcome::Sleeping && matched_vid_pids.contains(&vp) {
            continue;
        }
        let dedup_key = (
            probe.vendor_id,
            probe.product_id,
            probe.usage_page,
            probe.usage,
            probe.outcome as u8,
            probe.detail.clone(),
        );
        if seen_keys.insert(dedup_key) {
            compacted.push(probe);
        }
    }

    compacted
}

fn poll_all_hid_with_diagnostics() -> Result<PollOutcome, ProviderError> {
    let api = HidApi::new()
        .map_err(|e| ProviderError::Unavailable(format!("HidApi init failed: {e}")))?;

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    // Poll Logitech long HID++ 2.0 collections before short-only (usage 0x0001) collections,
    // and LAMZU primary Aurora vendor collection (0xFFA0) before secondary 0xFFFF collections.
    let mut infos: Vec<&DeviceInfo> = api.device_list().collect();
    infos.sort_by_key(|i| {
        let logi_deprioritize = i.vendor_id() == logitech_hidpp::LOGITECH_VENDOR_ID
            && logitech_hidpp::is_hidpp_interface(i.product_id(), i.usage_page(), i.usage())
            && !logitech_hidpp::supports_hidpp20_long_for_device(
                i.product_id(),
                i.usage_page(),
                i.usage(),
            );
        let lamzu_deprioritize = i.vendor_id() == lamzu_hid::LAMZU_VID && i.usage_page() != 0xFFA0;
        (logi_deprioritize, lamzu_deprioritize)
    });

    let mut seen_paths = HashSet::new();
    let mut seen_device_ids = HashSet::new();
    let mut devices = Vec::new();
    let mut probes = Vec::new();

    for info in infos {
        let path_key = info.path().to_string_lossy().into_owned();
        if !seen_paths.insert(path_key) {
            continue;
        }

        let dev = match info.open_device(&api) {
            Ok(dev) => dev,
            Err(err) => {
                if !is_standard_kb_mouse(info.usage_page(), info.usage()) {
                    probes.push(make_probe(
                        info,
                        ProbeOutcome::AccessDenied,
                        format!("Open failed: {err}"),
                    ));
                }
                continue;
            }
        };

        // 1. Logitech HID++ (2.0 long + 1.0 short register fallback across Windows collections).
        if info.vendor_id() == logitech_hidpp::LOGITECH_VENDOR_ID
            && logitech_hidpp::is_hidpp_interface(
                info.product_id(),
                info.usage_page(),
                info.usage(),
            )
        {
            let pid_prefix = format!("hidpp:{:04x}:", info.product_id());
            let had_existing_for_pid = seen_device_ids
                .iter()
                .any(|id: &String| id.starts_with(&pid_prefix));

            let logi = logitech_hidpp::poll_logitech_device_with_diagnostics(
                &dev,
                info,
                &mut seen_device_ids,
                now,
            );
            if !logi.devices.is_empty() {
                for d in logi.devices {
                    probes.push(make_probe(
                        info,
                        ProbeOutcome::Matched,
                        format_matched_detail(&d),
                    ));
                    devices.push(d);
                }
                continue;
            }
            if !logi.sleeping_slots.is_empty() {
                probes.push(make_probe(
                    info,
                    ProbeOutcome::Sleeping,
                    format!("Paired HID++ slots sleeping: {:?}", logi.sleeping_slots),
                ));
                continue;
            }
            if !had_existing_for_pid {
                probes.push(make_probe(
                    info,
                    ProbeOutcome::Sleeping,
                    "No awake Logitech HID++ devices on receiver",
                ));
            }
            continue;
        }

        // 2. Registered vendor dongle protocols (Sony, SteelSeries, Compx, LAMZU, Razer, Corsair, HyperX).
        // Skip duplicate LAMZU vendor interfaces (FFA0/FFFF) once this device already responded.
        if lamzu_hid::is_lamzu_vendor_interface(info.vendor_id(), info.usage_page())
            && seen_device_ids.contains(&lamzu_hid::lamzu_device_id(info))
        {
            continue;
        }
        let mut handled_by_vendor = false;
        for poller in VENDOR_POLLERS {
            match poller(&dev, info, now) {
                VendorPollStatus::Matched(matched) => {
                    for d in matched {
                        if seen_device_ids.insert(d.id.clone()) {
                            probes.push(make_probe(
                                info,
                                ProbeOutcome::Matched,
                                format_matched_detail(&d),
                            ));
                            devices.push(d);
                        }
                    }
                    handled_by_vendor = true;
                    break;
                }
                VendorPollStatus::Sleeping(detail) => {
                    probes.push(make_probe(info, ProbeOutcome::Sleeping, detail));
                    handled_by_vendor = true;
                    break;
                }
                VendorPollStatus::Unmatched(detail) => {
                    probes.push(make_probe(
                        info,
                        ProbeOutcome::UnsupportedProtocol,
                        append_descriptor_summary(&dev, detail),
                    ));
                    handled_by_vendor = true;
                    break;
                }
                VendorPollStatus::NotApplicable => {}
            }
        }
        if handled_by_vendor {
            continue;
        }

        // 3. Universal USB HID Battery System / Power Device / Generic Battery Strength descriptor.
        let category = infer_category_from_hid(info);
        if let Some(generic) =
            hid_report_battery::try_poll_generic_hid_battery(&dev, info, category, now)
        {
            if seen_device_ids.insert(generic.id.clone()) {
                probes.push(make_probe(
                    info,
                    ProbeOutcome::Matched,
                    format_matched_detail(&generic),
                ));
                devices.push(generic);
            }
            continue;
        }

        // 4. Record openable vendor or gamepad interfaces that lack a known battery parser (never write blindly).
        if info.usage_page() >= 0xFF00 {
            probes.push(make_probe(
                info,
                ProbeOutcome::UnsupportedProtocol,
                append_descriptor_summary(
                    &dev,
                    "Openable vendor HID interface without a matching battery protocol".into(),
                ),
            ));
        } else if is_hid_gamepad_collection(info.usage_page(), info.usage()) {
            probes.push(make_probe(
                info,
                ProbeOutcome::UnsupportedProtocol,
                append_descriptor_summary(
                    &dev,
                    "HID gamepad interface without a battery protocol".into(),
                ),
            ));
        }
    }

    Ok(PollOutcome {
        devices,
        probes: compact_probes(probes),
    })
}

#[async_trait]
impl BatteryProvider for HidBatteryProvider {
    fn name(&self) -> &'static str {
        "hid"
    }

    async fn poll_devices(&self) -> Result<Vec<DeviceBattery>, ProviderError> {
        Ok(self.poll_with_diagnostics().await?.devices)
    }

    async fn poll_with_diagnostics(&self) -> Result<PollOutcome, ProviderError> {
        tokio::task::spawn_blocking(poll_all_hid_with_diagnostics)
            .await
            .map_err(|e| ProviderError::Transport(format!("HID task join error: {e}")))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_probe(vid: u16, pid: u16, up: u16, u: u16, outcome: ProbeOutcome) -> ProbeEntry {
        ProbeEntry {
            provider: "hid".into(),
            label: format!("Test {vid:04x}:{pid:04x}"),
            vendor_id: Some(vid),
            product_id: Some(pid),
            usage_page: Some(up),
            usage: Some(u),
            outcome,
            detail: "detail".into(),
        }
    }

    #[test]
    fn skips_standard_keyboard_and_mouse_collections() {
        assert!(is_standard_kb_mouse(0x01, 0x02));
        assert!(is_standard_kb_mouse(0x01, 0x06));
        assert!(!is_standard_kb_mouse(0x01, 0x05)); // Gamepad
        assert!(!is_standard_kb_mouse(0xFF00, 0x02)); // Vendor
    }

    #[test]
    fn compacts_redundant_probes_while_preserving_unknown_vendor_entries() {
        let probes = vec![
            sample_probe(0x1038, 0x2253, 0xFFC0, 0x01, ProbeOutcome::Matched),
            sample_probe(0x1038, 0x2253, 0xFF00, 0x01, ProbeOutcome::Sleeping),
            sample_probe(
                0x1038,
                0x2253,
                0xFF01,
                0x01,
                ProbeOutcome::UnsupportedProtocol,
            ),
            sample_probe(
                0xDEAD,
                0xBEEF,
                0xFF00,
                0x01,
                ProbeOutcome::UnsupportedProtocol,
            ),
            sample_probe(
                0xDEAD,
                0xBEEF,
                0xFF00,
                0x01,
                ProbeOutcome::UnsupportedProtocol,
            ),
        ];

        let out = compact_probes(probes);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].outcome, ProbeOutcome::Matched);
        assert_eq!(out[1].vendor_id, Some(0xDEAD));
        assert_eq!(out[1].outcome, ProbeOutcome::UnsupportedProtocol);
    }

    #[test]
    fn identifies_and_compacts_hid_gamepad_collection_probes() {
        assert!(is_hid_gamepad_collection(0x0001, 0x0004)); // Joystick
        assert!(is_hid_gamepad_collection(0x0001, 0x0005)); // Gamepad
        assert!(!is_hid_gamepad_collection(0x0001, 0x0002)); // Mouse
        assert!(!is_hid_gamepad_collection(0xFF00, 0x0005)); // Vendor page

        let probes = vec![
            // Sony DualSense matched on gamepad collection: unsupported entry on same VID:PID should drop.
            sample_probe(0x054C, 0x0CE6, 0x0001, 0x0005, ProbeOutcome::Matched),
            sample_probe(
                0x054C,
                0x0CE6,
                0x0001,
                0x0005,
                ProbeOutcome::UnsupportedProtocol,
            ),
            // Third-party gamepad dongle with duplicate unsupported gamepad probes: keep one.
            sample_probe(
                0x2DC8,
                0x3106,
                0x0001,
                0x0005,
                ProbeOutcome::UnsupportedProtocol,
            ),
            sample_probe(
                0x2DC8,
                0x3106,
                0x0001,
                0x0005,
                ProbeOutcome::UnsupportedProtocol,
            ),
        ];

        let out = compact_probes(probes);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].vendor_id, Some(0x054C));
        assert_eq!(out[0].outcome, ProbeOutcome::Matched);
        assert_eq!(out[1].vendor_id, Some(0x2DC8));
        assert_eq!(out[1].product_id, Some(0x3106));
        assert_eq!(out[1].outcome, ProbeOutcome::UnsupportedProtocol);
    }
}
