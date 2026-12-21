use std::collections::HashSet;

#[cfg(any(target_os = "linux", test))]
const BUNDLED_UDEV_RULES: &str = include_str!("../../../linux/60-wattpeek-hid.rules");

#[cfg(target_os = "linux")]
const CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(5);
#[cfg(target_os = "linux")]
const UDEV_RULE_PATHS: &[&str] = &[
    "/etc/udev/rules.d/60-wattpeek-hid.rules",
    "/lib/udev/rules.d/60-wattpeek-hid.rules",
    "/usr/lib/udev/rules.d/60-wattpeek-hid.rules",
];
#[cfg(target_os = "linux")]
const O_NONBLOCK: i32 = 0o4000;

const FIX_RELOAD_RULES_CMD: &str = "sudo udevadm control --reload-rules && sudo udevadm trigger";
const FIX_COPY_BUNDLED_FALLBACK_CMD: &str =
    "sudo cp 60-wattpeek-hid.rules /etc/udev/rules.d/ && sudo udevadm control --reload-rules && sudo udevadm trigger";

#[cfg(target_os = "linux")]
static CACHE: std::sync::Mutex<Option<(std::time::Instant, HidPermissionStatus)>> =
    std::sync::Mutex::new(None);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HidPermissionStatus {
    pub rules_installed: bool,
    pub total_hidraw: usize,
    pub accessible_hidraw: usize,
    pub blocked_hidraw: usize,
}

impl HidPermissionStatus {
    pub fn has_issue(&self) -> bool {
        !self.rules_installed || self.blocked_hidraw > 0
    }

    pub fn fix_command(&self) -> String {
        if self.rules_installed {
            return FIX_RELOAD_RULES_CMD.to_string();
        }
        format_install_rules_command(find_local_rules_file().as_deref())
    }
}

fn format_install_rules_command(local_rules_path: Option<&str>) -> String {
    let Some(path) = local_rules_path.filter(|p| !p.is_empty()) else {
        return FIX_COPY_BUNDLED_FALLBACK_CMD.to_string();
    };
    let is_safe_bare = path
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'/' | b'-'));
    if is_safe_bare {
        format!(
            "sudo cp {path} /etc/udev/rules.d/60-wattpeek-hid.rules && sudo udevadm control --reload-rules && sudo udevadm trigger"
        )
    } else {
        let escaped = path.replace('\'', "'\\''");
        format!(
            "sudo cp '{escaped}' /etc/udev/rules.d/60-wattpeek-hid.rules && sudo udevadm control --reload-rules && sudo udevadm trigger"
        )
    }
}

fn find_local_rules_file() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    for candidate in [
        dir.join("60-wattpeek-hid.rules"),
        dir.join("linux").join("60-wattpeek-hid.rules"),
    ] {
        if candidate.is_file() {
            return Some(candidate.to_string_lossy().into_owned());
        }
    }
    None
}

/// Extracts all 16-bit hex vendor IDs declared with `ATTRS{idVendor}=="xxxx"` in udev rules.
pub(crate) fn parse_rule_vendor_ids(rules: &str) -> HashSet<u16> {
    const NEEDLE: &str = "ATTRS{idVendor}==\"";
    let mut vids = HashSet::new();
    for line in rules.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some(pos) = trimmed.find(NEEDLE) else {
            continue;
        };
        let rest = &trimmed[pos + NEEDLE.len()..];
        let Some((hex, _)) = rest.split_once('"') else {
            continue;
        };
        if let Ok(vid) = u16::from_str_radix(hex.trim(), 16) {
            vids.insert(vid);
        }
    }
    vids
}

/// Extracts the 16-bit vendor ID from a Linux `/sys/class/hidraw/<dev>/device/uevent`
/// `HID_ID=BBBB:VVVVVVVV:PPPPPPPP` line.
pub(crate) fn parse_uevent_vendor_id(uevent: &str) -> Option<u16> {
    for line in uevent.lines() {
        let Some(val) = line.trim().strip_prefix("HID_ID=") else {
            continue;
        };
        let mut parts = val.split(':');
        let _bus = parts.next()?;
        let vid_hex = parts.next()?.trim();
        if let Ok(vid_u32) = u32::from_str_radix(vid_hex, 16) {
            return u16::try_from(vid_u32).ok();
        }
    }
    None
}

#[cfg(target_os = "linux")]
pub fn check_cached() -> HidPermissionStatus {
    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((checked_at, status)) = *guard {
        if checked_at.elapsed() < CACHE_TTL {
            return status;
        }
    }
    let status = check_now();
    *guard = Some((std::time::Instant::now(), status));
    status
}

#[cfg(target_os = "linux")]
fn check_now() -> HidPermissionStatus {
    use std::os::unix::fs::OpenOptionsExt;
    use std::path::Path;

    let rules_installed = UDEV_RULE_PATHS.iter().any(|p| Path::new(p).is_file());
    let supported_vids = parse_rule_vendor_ids(BUNDLED_UDEV_RULES);
    let mut total_hidraw = 0usize;
    let mut accessible_hidraw = 0usize;

    if let Ok(entries) = std::fs::read_dir("/dev") {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if !name_str.starts_with("hidraw") {
                continue;
            }
            let uevent_path = Path::new("/sys/class/hidraw")
                .join(name_str.as_ref())
                .join("device/uevent");
            let Ok(uevent) = std::fs::read_to_string(&uevent_path) else {
                continue;
            };
            let Some(vid) = parse_uevent_vendor_id(&uevent) else {
                continue;
            };
            // Only probe vendors covered by 60-wattpeek-hid.rules so unrelated devices
            // (wired keyboards, I2C touchpads, YubiKeys, RGB hubs) never trigger false warnings.
            if !supported_vids.contains(&vid) {
                continue;
            }

            total_hidraw += 1;
            let open_ok = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .custom_flags(O_NONBLOCK)
                .open(entry.path())
                .is_ok();
            if open_ok {
                accessible_hidraw += 1;
            }
        }
    }

    let blocked_hidraw = total_hidraw.saturating_sub(accessible_hidraw);
    HidPermissionStatus {
        rules_installed,
        total_hidraw,
        accessible_hidraw,
        blocked_hidraw,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bundled_udev_rule_vendor_ids() {
        let vids = parse_rule_vendor_ids(BUNDLED_UDEV_RULES);
        for expected in [0x046d, 0x1532, 0x1038, 0x3554, 0x1b1c, 0x0951] {
            assert!(
                vids.contains(&expected),
                "expected vendor {expected:04x} in bundled udev rules"
            );
        }
    }

    #[test]
    fn parses_uevent_hid_id_formats() {
        let usb = "DRIVER=hid-generic\nHID_ID=0003:0000046D:0000C547\nHID_NAME=Logitech\n";
        assert_eq!(parse_uevent_vendor_id(usb), Some(0x046d));

        let ble = "HID_ID=0005:00001532:000000B7\n";
        assert_eq!(parse_uevent_vendor_id(ble), Some(0x1532));

        assert_eq!(parse_uevent_vendor_id("DRIVER=hid-generic\n"), None);
        assert_eq!(
            parse_uevent_vendor_id("HID_ID=0003:00100000:00000001"),
            None
        );
    }

    #[test]
    fn status_commands_are_safe_and_never_pipe_curl_to_sudo() {
        let ok = HidPermissionStatus {
            rules_installed: true,
            total_hidraw: 2,
            accessible_hidraw: 2,
            blocked_hidraw: 0,
        };
        assert!(!ok.has_issue());
        assert_eq!(ok.fix_command(), FIX_RELOAD_RULES_CMD);

        let missing = HidPermissionStatus {
            rules_installed: false,
            total_hidraw: 0,
            accessible_hidraw: 0,
            blocked_hidraw: 0,
        };
        assert!(missing.has_issue());
        assert!(!missing.fix_command().contains("curl"));
        assert!(!format_install_rules_command(None).contains("curl"));
        assert_eq!(
            format_install_rules_command(Some("/opt/my app/60-wattpeek-hid.rules")),
            "sudo cp '/opt/my app/60-wattpeek-hid.rules' /etc/udev/rules.d/60-wattpeek-hid.rules && sudo udevadm control --reload-rules && sudo udevadm trigger"
        );

        let blocked = HidPermissionStatus {
            rules_installed: true,
            total_hidraw: 3,
            accessible_hidraw: 1,
            blocked_hidraw: 2,
        };
        assert!(blocked.has_issue());
        assert_eq!(blocked.fix_command(), FIX_RELOAD_RULES_CMD);
    }
}
