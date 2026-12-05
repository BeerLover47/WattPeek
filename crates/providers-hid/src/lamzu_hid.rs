use crate::VendorPollStatus;
use battmon_core::{ChargingState, ConnectionKind, DeviceCategory};
use hidapi::{DeviceInfo, HidDevice};
use std::time::Duration;

pub const LAMZU_VID: u16 = 0x373E;
pub const LAMZU_REPORT_LEN: usize = 64;

const LAMZU_PID_MAYA_X_WIRED: u16 = 0x001C;
const LAMZU_PID_MAYA_X_DONGLE: u16 = 0x001E;

/// Parsed status from a LAMZU Aurora HID battery response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LamzuReading {
    Online {
        percent: u8,
        charging: ChargingState,
    },
    Sleeping,
}

/// Structured result of probing a LAMZU vendor HID interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LamzuProbeResult {
    Online {
        percent: u8,
        charging: ChargingState,
    },
    Sleeping {
        detail: String,
    },
    Unmatched {
        detail: String,
    },
}

/// Returns true if `(vid, usage_page)` corresponds to a LAMZU Aurora vendor HID interface.
pub fn is_lamzu_vendor_interface(vid: u16, usage_page: u16) -> bool {
    if vid != LAMZU_VID {
        return false;
    }
    matches!(usage_page, 0xFFA0 | 0xFFFF) || (cfg!(target_os = "linux") && usage_page == 0)
}

/// Builds the 64-byte LAMZU Aurora battery query payload:
/// `[0x00, 0x00, 0x02, 0x02, 0x00, 0x83, 0x00, ...]`.
pub fn build_lamzu_battery_query() -> [u8; LAMZU_REPORT_LEN] {
    let mut pkt = [0u8; LAMZU_REPORT_LEN];
    pkt[2] = 0x02;
    pkt[3] = 0x02;
    pkt[5] = 0x83;
    pkt
}

/// Builds the 65-byte report-ID-prefixed feature report buffer (`[0x00, payload...]`).
pub fn build_lamzu_feature_report() -> [u8; LAMZU_REPORT_LEN + 1] {
    let mut tx = [0u8; LAMZU_REPORT_LEN + 1];
    tx[0] = 0x00;
    tx[1..].copy_from_slice(&build_lamzu_battery_query());
    tx
}

fn matches_full_header(p: &[u8]) -> bool {
    p.len() >= 8 && p[2] == 0x02 && p[3] == 0x02 && p[5] == 0x83
}

fn matches_partial_header(p: &[u8]) -> bool {
    p.len() >= 8 && ((p[2] == 0x02 && p[3] == 0x02) || p[5] == 0x83)
}

/// Extracts the unshifted LAMZU payload slice from either a 64-byte unshifted buffer
/// or a 65-byte report-ID-prefixed (`0x00`) buffer.
pub fn slice_lamzu_payload(buf: &[u8]) -> Option<&[u8]> {
    if matches_full_header(buf) {
        return Some(buf);
    }
    if buf.len() >= 9 && buf[0] == 0x00 && matches_full_header(&buf[1..]) {
        return Some(&buf[1..]);
    }
    if matches_partial_header(buf) {
        return Some(buf);
    }
    if buf.len() >= 9 && buf[0] == 0x00 && matches_partial_header(&buf[1..]) {
        return Some(&buf[1..]);
    }
    None
}

/// Parses a LAMZU Aurora battery response (handling both unshifted 64-byte and
/// report-ID-prefixed 65-byte buffers). Treats `0%` or `>100%` as sleeping/offline.
pub fn parse_lamzu_battery_response(buf: &[u8]) -> Option<LamzuReading> {
    let payload = slice_lamzu_payload(buf)?;
    let charging_flag = payload[6];
    let percent = payload[7];

    if percent == 0 || percent > 100 {
        return Some(LamzuReading::Sleeping);
    }

    let charging = if charging_flag != 0 {
        if percent == 100 {
            ChargingState::Full
        } else {
            ChargingState::Charging
        }
    } else {
        ChargingState::Discharging
    };

    Some(LamzuReading::Online { percent, charging })
}

/// Resolves a clean human-friendly LAMZU model name from `product_string` or PID fallback.
pub fn resolve_lamzu_name(pid: u16, product_string: Option<&str>) -> String {
    if let Some(raw) = product_string.map(str::trim).filter(|s| !s.is_empty()) {
        let lower = raw.to_ascii_lowercase();
        if lower.contains("maya x") {
            return "LAMZU Maya X".into();
        }
        let mut cleaned = raw.to_string();
        for suffix in [
            " 8k dongle",
            " 4k dongle",
            " dongle",
            " 8k receiver",
            " 4k receiver",
            " receiver",
        ] {
            if cleaned.to_ascii_lowercase().ends_with(suffix) {
                let new_len = cleaned.len().saturating_sub(suffix.len());
                cleaned.truncate(new_len);
                cleaned = cleaned.trim_end().to_string();
                break;
            }
        }
        if !cleaned.is_empty() {
            return cleaned;
        }
    }

    match pid {
        LAMZU_PID_MAYA_X_WIRED | LAMZU_PID_MAYA_X_DONGLE => "LAMZU Maya X".into(),
        _ => "LAMZU Mouse".into(),
    }
}

/// Resolves the connection kind (`UsbDongle` vs `WiredUsb`) for a LAMZU HID device.
pub fn resolve_lamzu_connection(pid: u16, product_string: Option<&str>) -> ConnectionKind {
    if pid == LAMZU_PID_MAYA_X_DONGLE {
        return ConnectionKind::UsbDongle;
    }
    if let Some(raw) = product_string {
        let lower = raw.to_ascii_lowercase();
        if lower.contains("dongle") || lower.contains("receiver") {
            return ConnectionKind::UsbDongle;
        }
    }
    ConnectionKind::WiredUsb
}

pub(crate) fn lamzu_device_id(info: &DeviceInfo) -> String {
    let serial = crate::device_serial_or_vid_pid(info);
    format!("lamzu:{:04x}:{serial}", info.product_id())
}

/// Formats up to the first `max_bytes` bytes of `buf` as space-separated uppercase hex.
pub fn format_hex_prefix(buf: &[u8], max_bytes: usize) -> String {
    buf.iter()
        .take(max_bytes)
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_non_zero(buf: &[u8]) -> bool {
    buf.iter().any(|&b| b != 0)
}

fn compact_err(err: impl std::fmt::Display) -> String {
    let raw = err.to_string();
    let single = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let truncated: String = single.chars().take(80).collect();
    if single.chars().count() > 80 {
        format!("{truncated}...")
    } else {
        truncated
    }
}

fn push_diag(diag_notes: &mut Vec<String>, note: String) {
    if !diag_notes.contains(&note) {
        diag_notes.push(note);
    }
}

fn interpret_lamzu_packet(
    buf: &[u8],
    tag: &str,
    diag_notes: &mut Vec<String>,
) -> Option<LamzuProbeResult> {
    if buf.is_empty() || !is_non_zero(buf) {
        return None;
    }
    match parse_lamzu_battery_response(buf) {
        Some(LamzuReading::Online { percent, charging }) => {
            Some(LamzuProbeResult::Online { percent, charging })
        }
        Some(LamzuReading::Sleeping) => Some(LamzuProbeResult::Sleeping {
            detail: format!(
                "LAMZU peripheral asleep or offline ({tag}={})",
                format_hex_prefix(buf, 16)
            ),
        }),
        None => {
            push_diag(diag_notes, format!("{tag}={}", format_hex_prefix(buf, 16)));
            None
        }
    }
}

fn query_lamzu_battery(dev: &HidDevice) -> LamzuProbeResult {
    let tx65 = build_lamzu_feature_report();
    let tx64 = build_lamzu_battery_query();
    let mut diag_notes: Vec<String> = Vec::new();

    // Step A: Feature Report path (65-byte report-ID-prefixed, then 64-byte raw).
    let feat_sent = match dev.send_feature_report(&tx65) {
        Ok(()) => true,
        Err(e65) => match dev.send_feature_report(&tx64) {
            Ok(()) => true,
            Err(e64) => {
                let s65 = compact_err(e65);
                let s64 = compact_err(e64);
                if s65 == s64 {
                    push_diag(&mut diag_notes, format!("feat_err={s65}"));
                } else {
                    push_diag(&mut diag_notes, format!("feat_err=65:{s65}|64:{s64}"));
                }
                false
            }
        },
    };

    if feat_sent {
        std::thread::sleep(Duration::from_millis(40));

        let mut rx = [0u8; LAMZU_REPORT_LEN + 1];
        rx[0] = 0x00;
        let mut got_feat_packet = false;
        match dev.get_feature_report(&mut rx) {
            Ok(len) if len > 0 && is_non_zero(&rx[..len]) => {
                got_feat_packet = true;
                if let Some(res) = interpret_lamzu_packet(&rx[..len], "feat_rx", &mut diag_notes) {
                    return res;
                }
            }
            Ok(_) => {}
            Err(e) => {
                push_diag(&mut diag_notes, format!("feat_get_err={}", compact_err(e)));
            }
        }

        if !got_feat_packet {
            let mut read_buf = [0u8; LAMZU_REPORT_LEN + 1];
            match dev.read_timeout(&mut read_buf, 180) {
                Ok(len) if len > 0 => {
                    if let Some(res) =
                        interpret_lamzu_packet(&read_buf[..len], "feat_read_rx", &mut diag_notes)
                    {
                        return res;
                    }
                }
                Ok(_) => {}
                Err(e) => {
                    push_diag(&mut diag_notes, format!("feat_read_err={}", compact_err(e)));
                }
            }
        }
    }

    // Step B: Output Report / WebHID path (critical for Windows FFA0:0001).
    let write_sent = match dev.write(&tx65) {
        Ok(_) => true,
        Err(e65) => match dev.write(&tx64) {
            Ok(_) => true,
            Err(e64) => {
                let s65 = compact_err(e65);
                let s64 = compact_err(e64);
                if s65 == s64 {
                    push_diag(&mut diag_notes, format!("write_err={s65}"));
                } else {
                    push_diag(&mut diag_notes, format!("write_err=65:{s65}|64:{s64}"));
                }
                false
            }
        },
    };

    if write_sent {
        let mut read_buf = [0u8; LAMZU_REPORT_LEN + 1];
        for _ in 0..3 {
            match dev.read_timeout(&mut read_buf, 200) {
                Ok(0) => break,
                Ok(len) => {
                    if let Some(res) =
                        interpret_lamzu_packet(&read_buf[..len], "write_rx", &mut diag_notes)
                    {
                        return res;
                    }
                }
                Err(e) => {
                    push_diag(
                        &mut diag_notes,
                        format!("write_read_err={}", compact_err(e)),
                    );
                    break;
                }
            }
        }
    }

    let detail = if diag_notes.is_empty() {
        "LAMZU HID query returned no response (feature + output report)".into()
    } else {
        format!("LAMZU HID unmatched ({})", diag_notes.join("; "))
    };
    LamzuProbeResult::Unmatched { detail }
}

/// Polls a LAMZU Aurora (`VID 0x373E`) vendor HID interface and returns
/// `Matched` / `Sleeping` / `Unmatched` / `NotApplicable`.
pub fn poll_lamzu_with_status(
    dev: &HidDevice,
    info: &DeviceInfo,
    now: u64,
) -> VendorPollStatus {
    let vid = info.vendor_id();
    let pid = info.product_id();
    if !is_lamzu_vendor_interface(vid, info.usage_page()) {
        return VendorPollStatus::NotApplicable;
    }

    match query_lamzu_battery(dev) {
        LamzuProbeResult::Online { percent, charging } => {
            let product = crate::clean_product_name(info);
            let name = resolve_lamzu_name(pid, product.as_deref());
            let connection = resolve_lamzu_connection(pid, product.as_deref());

            VendorPollStatus::Matched(vec![crate::build_hid_device(
                lamzu_device_id(info),
                Some(name),
                DeviceCategory::Mouse,
                connection,
                percent,
                charging,
                None,
                "hid-lamzu",
                now,
            )])
        }
        LamzuProbeResult::Sleeping { detail } => VendorPollStatus::Sleeping(detail),
        LamzuProbeResult::Unmatched { detail } => VendorPollStatus::Unmatched(detail),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_64_and_65_byte_query_packets() {
        let pkt = build_lamzu_battery_query();
        assert_eq!(pkt.len(), 64);
        assert_eq!(&pkt[..7], &[0x00, 0x00, 0x02, 0x02, 0x00, 0x83, 0x00]);
        assert!(pkt[7..].iter().all(|&b| b == 0));

        let feat = build_lamzu_feature_report();
        assert_eq!(feat.len(), 65);
        assert_eq!(feat[0], 0x00);
        assert_eq!(&feat[1..], &pkt);
    }

    #[test]
    fn matches_only_lamzu_vendor_usage_pages() {
        assert!(is_lamzu_vendor_interface(LAMZU_VID, 0xFFA0));
        assert!(is_lamzu_vendor_interface(LAMZU_VID, 0xFFFF));
        assert!(!is_lamzu_vendor_interface(LAMZU_VID, 0x0001));
        assert!(!is_lamzu_vendor_interface(0x1532, 0xFFA0));
    }

    #[test]
    fn parses_unshifted_64_byte_responses() {
        let mut discharging = [0u8; 64];
        discharging[2] = 0x02;
        discharging[3] = 0x02;
        discharging[5] = 0x83;
        discharging[6] = 0x00;
        discharging[7] = 74;
        assert_eq!(
            parse_lamzu_battery_response(&discharging),
            Some(LamzuReading::Online {
                percent: 74,
                charging: ChargingState::Discharging,
            })
        );

        let mut charging = discharging;
        charging[6] = 0x01;
        charging[7] = 52;
        assert_eq!(
            parse_lamzu_battery_response(&charging),
            Some(LamzuReading::Online {
                percent: 52,
                charging: ChargingState::Charging,
            })
        );

        let mut full = discharging;
        full[6] = 0x01;
        full[7] = 100;
        assert_eq!(
            parse_lamzu_battery_response(&full),
            Some(LamzuReading::Online {
                percent: 100,
                charging: ChargingState::Full,
            })
        );

        let mut sleeping = discharging;
        sleeping[6] = 0x00;
        sleeping[7] = 0;
        assert_eq!(
            parse_lamzu_battery_response(&sleeping),
            Some(LamzuReading::Sleeping)
        );
    }

    #[test]
    fn parses_report_id_shifted_65_byte_responses() {
        let mut resp = [0u8; 65];
        resp[0] = 0x00; // report ID
        resp[3] = 0x02;
        resp[4] = 0x02;
        resp[6] = 0x83;
        resp[7] = 0x00;
        resp[8] = 88;
        assert_eq!(
            parse_lamzu_battery_response(&resp),
            Some(LamzuReading::Online {
                percent: 88,
                charging: ChargingState::Discharging,
            })
        );

        resp[7] = 0x01;
        resp[8] = 41;
        assert_eq!(
            parse_lamzu_battery_response(&resp),
            Some(LamzuReading::Online {
                percent: 41,
                charging: ChargingState::Charging,
            })
        );

        resp[7] = 0x01;
        resp[8] = 100;
        assert_eq!(
            parse_lamzu_battery_response(&resp),
            Some(LamzuReading::Online {
                percent: 100,
                charging: ChargingState::Full,
            })
        );

        resp[7] = 0x00;
        resp[8] = 0;
        assert_eq!(
            parse_lamzu_battery_response(&resp),
            Some(LamzuReading::Sleeping)
        );

        let all_zeros = [0u8; 65];
        assert_eq!(parse_lamzu_battery_response(&all_zeros), None);
    }

    #[test]
    fn resolves_model_names_and_connections_for_maya_x() {
        assert_eq!(
            resolve_lamzu_name(0x001C, Some("LAMZU MAYA X")),
            "LAMZU Maya X"
        );
        assert_eq!(
            resolve_lamzu_name(0x001E, Some("LAMZU Maya X 8K Dongle")),
            "LAMZU Maya X"
        );
        assert_eq!(resolve_lamzu_name(0x001C, None), "LAMZU Maya X");
        assert_eq!(resolve_lamzu_name(0x001E, None), "LAMZU Maya X");
        assert_eq!(
            resolve_lamzu_name(0x0025, Some("LAMZU Thorn 4K Dongle")),
            "LAMZU Thorn"
        );

        assert_eq!(
            resolve_lamzu_connection(0x001C, Some("LAMZU MAYA X")),
            ConnectionKind::WiredUsb
        );
        assert_eq!(
            resolve_lamzu_connection(0x001E, Some("LAMZU Maya X 8K Dongle")),
            ConnectionKind::UsbDongle
        );
        assert_eq!(
            resolve_lamzu_connection(0x001E, None),
            ConnectionKind::UsbDongle
        );
        assert_eq!(
            resolve_lamzu_connection(0x0025, Some("LAMZU Thorn 4K Dongle")),
            ConnectionKind::UsbDongle
        );
    }

    #[test]
    fn formats_hex_prefix_and_interprets_output_report_packets() {
        let sample: Vec<u8> = (0u8..20).collect();
        assert_eq!(
            format_hex_prefix(&sample, 16),
            "00 01 02 03 04 05 06 07 08 09 0A 0B 0C 0D 0E 0F"
        );
        assert_eq!(format_hex_prefix(&[0x00, 0x02, 0x83], 16), "00 02 83");

        let mut diag_notes = Vec::new();

        // All-zero packet is skipped silently.
        assert_eq!(
            interpret_lamzu_packet(&[0u8; 64], "write_rx", &mut diag_notes),
            None
        );
        assert!(diag_notes.is_empty());

        // Non-zero unrecognized packet records first 16 hex bytes once.
        let mut unknown = [0u8; 64];
        unknown[0] = 0xAA;
        unknown[1] = 0xBB;
        unknown[2] = 0xCC;
        assert_eq!(
            interpret_lamzu_packet(&unknown, "write_rx", &mut diag_notes),
            None
        );
        assert_eq!(
            interpret_lamzu_packet(&unknown, "write_rx", &mut diag_notes),
            None
        );
        assert_eq!(
            diag_notes,
            vec!["write_rx=AA BB CC 00 00 00 00 00 00 00 00 00 00 00 00 00"]
        );

        // Valid Output Report response parses as Online.
        let mut valid = [0u8; 65];
        valid[0] = 0x00;
        valid[3] = 0x02;
        valid[4] = 0x02;
        valid[6] = 0x83;
        valid[7] = 0x01;
        valid[8] = 63;
        assert_eq!(
            interpret_lamzu_packet(&valid, "write_rx", &mut diag_notes),
            Some(LamzuProbeResult::Online {
                percent: 63,
                charging: ChargingState::Charging,
            })
        );

        // Sleeping Output Report response (0%) includes hex detail.
        valid[7] = 0x00;
        valid[8] = 0;
        match interpret_lamzu_packet(&valid, "write_rx", &mut diag_notes) {
            Some(LamzuProbeResult::Sleeping { detail }) => {
                assert!(detail.contains("write_rx=00 00 00 02 02 00 83 00 00"));
            }
            other => panic!("expected Sleeping, got {other:?}"),
        }
    }
}
