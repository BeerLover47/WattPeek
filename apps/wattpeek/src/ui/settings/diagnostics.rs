use crate::i18n;
use crate::ui::theme::{LayoutStyle, ThemePalette};
use crate::ui::widgets::{action_pill_button, ButtonColors};
use crate::ui::WattPeekApp;
use crate::url_open::open_https_url;
use battmon_core::{DiagnosticSnapshot, ProbeOutcome, UiLanguage};
use eframe::egui::{self, Color32, RichText};

const MAX_ISSUE_URL_LEN: usize = 2000;

fn is_mac_6_octet(bytes: &[u8], i: usize) -> bool {
    if i + 17 > bytes.len() {
        return false;
    }
    let sep = bytes[i + 2];
    if sep != b':' && sep != b'-' {
        return false;
    }
    if i > 0 {
        let prev = bytes[i - 1];
        if prev == sep {
            return false;
        }
        if prev.is_ascii_hexdigit() {
            let preceded_by_ble = i >= 11 && bytes[i - 11..i].eq_ignore_ascii_case(b"bluetoothle");
            if !preceded_by_ble {
                return false;
            }
        }
    }
    if i + 17 < bytes.len() {
        let next = bytes[i + 17];
        if next.is_ascii_hexdigit() || next == sep {
            return false;
        }
    }
    for k in 0..17 {
        let b = bytes[i + k];
        if k % 3 == 2 {
            if b != sep {
                return false;
            }
        } else if !b.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

fn has_12_hex_at(bytes: &[u8], start: usize) -> bool {
    start + 12 <= bytes.len() && bytes[start..start + 12].iter().all(u8::is_ascii_hexdigit)
}

/// Scrubs Bluetooth/BLE MAC addresses and PnP 12-hex hardware IDs while preserving
/// USB VID:PID pairs, HID usage pages, and Bluetooth service GUIDs needed for debugging.
fn redact_hardware_ids(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;

    while i < bytes.len() {
        if is_mac_6_octet(bytes, i) {
            out.push_str("[MAC]");
            i += 17;
            continue;
        }

        // `Dev_<12 hex>` (e.g. `BTHLE\Dev_AABBCCDDEEFF\1`)
        if i + 4 + 12 <= bytes.len()
            && bytes[i..i + 4].eq_ignore_ascii_case(b"dev_")
            && has_12_hex_at(bytes, i + 4)
            && !bytes.get(i + 16).is_some_and(|b| b.is_ascii_hexdigit())
        {
            out.push_str(&input[i..i + 4]);
            out.push_str("[REDACTED]");
            i += 16;
            continue;
        }

        // `BluetoothLE<12 hex>` without colon separators
        if i + 11 + 12 <= bytes.len()
            && bytes[i..i + 11].eq_ignore_ascii_case(b"bluetoothle")
            && has_12_hex_at(bytes, i + 11)
            && !bytes
                .get(i + 23)
                .is_some_and(|b| b.is_ascii_hexdigit() || *b == b':')
        {
            out.push_str(&input[i..i + 11]);
            out.push_str("[REDACTED]");
            i += 23;
            continue;
        }

        // `&<12 hex>` followed by a PnP delimiter or end-of-string (e.g. `&10D38063490F_C00000000`)
        if bytes[i] == b'&'
            && has_12_hex_at(bytes, i + 1)
            && bytes.get(i + 13).is_none_or(|b| {
                matches!(b, b'_' | b'\\' | b']' | b' ' | b'\t' | b'\n' | b',' | b')')
            })
        {
            out.push_str("&[REDACTED]");
            i += 13;
            continue;
        }

        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn format_diagnostic_report(diag: &DiagnosticSnapshot) -> String {
    let mut lines = Vec::new();
    lines.push(format!(
        "WattPeek v{} Diagnostics (os={})",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS
    ));
    for p in &diag.providers {
        match &p.error {
            Some(err) => lines.push(format!("provider {} => ERR: {err}", p.name)),
            None => lines.push(format!(
                "provider {} => ok ({} devices)",
                p.name, p.device_count
            )),
        }
    }
    for pr in &diag.probes {
        let vid_pid = match (pr.vendor_id, pr.product_id) {
            (Some(v), Some(p)) => format!("{v:04X}:{p:04X}"),
            _ => "-".into(),
        };
        let up = match (pr.usage_page, pr.usage) {
            (Some(up), Some(u)) => format!("{up:04X}:{u:04X}"),
            (Some(up), None) => format!("{up:04X}"),
            _ => "-".into(),
        };
        let label = redact_hardware_ids(&pr.label);
        let detail = redact_hardware_ids(&pr.detail);
        lines.push(format!(
            "[{}] {} vid_pid={} up_u={} outcome={:?} detail={}",
            pr.provider, label, vid_pid, up, pr.outcome, detail
        ));
    }
    lines.join("\n")
}

fn encode_query_component(s: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0F) as usize] as char);
        }
    }
    out
}

#[cfg(target_os = "windows")]
fn detect_issue_os_option() -> Option<&'static str> {
    use std::ptr::null_mut;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ,
    };

    let subkey: Vec<u16> = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\0"
        .encode_utf16()
        .collect();
    let value_name: Vec<u16> = "CurrentBuildNumber\0".encode_utf16().collect();
    let mut hkey: HKEY = null_mut();
    let rc = unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey.as_ptr(), 0, KEY_READ, &mut hkey) };
    if rc != 0 || hkey.is_null() {
        return Some("Windows 10");
    }

    let mut reg_type = 0u32;
    let mut buf = [0u16; 32];
    let mut cb_data = std::mem::size_of_val(&buf) as u32;
    let q = unsafe {
        RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            null_mut(),
            &mut reg_type,
            buf.as_mut_ptr().cast::<u8>(),
            &mut cb_data,
        )
    };
    unsafe {
        RegCloseKey(hkey);
    }

    if q == 0 && reg_type == REG_SZ && cb_data >= 2 {
        let len = (cb_data as usize / 2).min(buf.len());
        let s = String::from_utf16_lossy(&buf[..len]);
        let build = s.trim_end_matches('\0').trim().parse::<u32>().unwrap_or(0);
        if build >= 22000 {
            return Some("Windows 11");
        }
    }
    Some("Windows 10")
}

#[cfg(target_os = "linux")]
fn detect_issue_os_option() -> Option<&'static str> {
    let lower = std::fs::read_to_string("/etc/os-release")
        .unwrap_or_default()
        .to_ascii_lowercase();
    if lower.contains("ubuntu") || lower.contains("debian") {
        Some("Ubuntu / Debian Linux")
    } else {
        Some("Other Linux")
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn detect_issue_os_option() -> Option<&'static str> {
    None
}

fn build_device_request_url(report: &str, os_option: Option<&str>) -> String {
    let mut url = String::from(
        "https://github.com/BeerLover47/WattPeek/issues/new?template=device_request.yml",
    );
    if let Some(os) = os_option {
        url.push_str("&os=");
        url.push_str(&encode_query_component(os));
    }
    url.push_str("&diagnostics=");

    let encoded_full = encode_query_component(report);
    if url.len() + encoded_full.len() <= MAX_ISSUE_URL_LEN {
        url.push_str(&encoded_full);
        return url;
    }

    let suffix = encode_query_component(
        "\n... (truncated — full report copied to clipboard, press Ctrl+V to replace)",
    );
    let mut added_any = false;
    for line in report.lines() {
        let sep = if added_any { "%0A" } else { "" };
        let encoded_line = encode_query_component(line);
        if url.len() + sep.len() + encoded_line.len() + suffix.len() > MAX_ISSUE_URL_LEN {
            break;
        }
        url.push_str(sep);
        url.push_str(&encoded_line);
        added_any = true;
    }

    if added_any {
        url.push_str(&suffix);
    } else {
        let trimmed = suffix.strip_prefix("%0A").unwrap_or(&suffix);
        if url.len() + trimmed.len() <= MAX_ISSUE_URL_LEN {
            url.push_str(trimmed);
        }
    }
    url
}

impl WattPeekApp {
    pub(super) fn render_diagnostics(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        style: LayoutStyle,
        lang: UiLanguage,
        diag: &DiagnosticSnapshot,
    ) {
        style.panel_frame(pal, false).show(ui, |ui| {
            ui.label(
                RichText::new(i18n::diag_providers(lang))
                    .size(10.5)
                    .strong()
                    .color(pal.muted),
            );
            ui.add_space(4.0);
            let now = ui.input(|i| i.time);
            let copied = self
                .diag_copied_until
                .map(|until| now < until)
                .unwrap_or(false);
            let full_w = ui.available_width();
            if action_pill_button(
                ui,
                style,
                i18n::diag_request_device(lang),
                ButtonColors::primary(pal),
                Some(full_w),
            )
            .on_hover_text(i18n::diag_request_device_tooltip(lang))
            .clicked()
            {
                let report = format_diagnostic_report(diag);
                ui.ctx().copy_text(report.clone());
                self.diag_copied_until = Some(now + 3.0);
                open_https_url(&build_device_request_url(&report, detect_issue_os_option()));
            }

            let btn_text = if copied {
                i18n::diag_copied(lang)
            } else {
                i18n::diag_copy_report(lang)
            };
            if action_pill_button(
                ui,
                style,
                btn_text,
                ButtonColors::neutral(pal),
                Some(full_w),
            )
            .clicked()
            {
                ui.ctx().copy_text(format_diagnostic_report(diag));
                self.diag_copied_until = Some(now + 2.0);
            }

            ui.add_space(4.0);
            #[cfg(target_os = "linux")]
            {
                render_linux_udev_banner(ui, pal, style, lang, true);
                ui.add_space(4.0);
            }
            if diag.providers.is_empty() {
                ui.label(
                    RichText::new(i18n::diag_empty_summary(lang))
                        .size(10.0)
                        .color(pal.muted),
                );
            } else {
                let summary = diag
                    .providers
                    .iter()
                    .map(|p| {
                        if p.ok {
                            format!("{}: {}", p.name, p.device_count)
                        } else {
                            format!("{}: err", p.name)
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" · ");
                ui.label(RichText::new(summary).size(10.0).color(pal.text));
            }

            if !diag.probes.is_empty() {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(i18n::diag_interfaces(lang, diag.probes.len()))
                        .size(9.5)
                        .strong()
                        .color(pal.muted),
                );
                ui.add_space(2.0);
                for probe in diag.probes.iter().take(24) {
                    let ids = match (probe.vendor_id, probe.product_id) {
                        (Some(v), Some(p)) => format!("{v:04X}:{p:04X}"),
                        _ => probe.provider.clone(),
                    };
                    let up_info = match (probe.usage_page, probe.usage) {
                        (Some(up), Some(u)) => format!(" UP:{up:04X}/U:{u:04X}"),
                        (Some(up), None) => format!(" UP:{up:04X}"),
                        _ => String::new(),
                    };
                    let outcome_color = match probe.outcome {
                        ProbeOutcome::Matched => Color32::from_rgb(74, 222, 128),
                        ProbeOutcome::Sleeping => Color32::from_rgb(250, 204, 21),
                        ProbeOutcome::UnsupportedProtocol => Color32::from_rgb(251, 146, 60),
                        ProbeOutcome::AccessDenied | ProbeOutcome::Skipped => pal.muted,
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!("[{ids}{up_info}]"))
                                .size(9.5)
                                .monospace()
                                .color(pal.muted),
                        );
                        ui.label(RichText::new(&probe.label).size(10.0).color(pal.text));
                        ui.label(
                            RichText::new(format!("· {}", probe.outcome.label(lang)))
                                .size(9.5)
                                .color(outcome_color),
                        );
                    });
                    if !probe.detail.is_empty() {
                        ui.label(
                            RichText::new(format!("  {}", probe.detail))
                                .size(9.0)
                                .color(pal.muted),
                        );
                    }
                }
            }
        });
    }
}

#[cfg(target_os = "linux")]
pub(super) fn render_linux_udev_banner(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    style: LayoutStyle,
    lang: UiLanguage,
    show_when_ok: bool,
) {
    let status = crate::udev_check::check_cached();
    if !status.has_issue() && !show_when_ok {
        return;
    }

    if !show_when_ok {
        ui.add_space(4.0);
    }

    style.panel_frame(pal, false).show(ui, |ui| {
        if !status.has_issue() {
            let ok_color = if pal.is_light {
                Color32::from_rgb(22, 163, 74)
            } else {
                Color32::from_rgb(74, 222, 128)
            };
            ui.label(
                RichText::new(i18n::udev_status_ok(
                    lang,
                    status.accessible_hidraw,
                    status.total_hidraw,
                ))
                .size(10.5)
                .color(ok_color),
            );
            return;
        }

        let warn_color = if pal.is_light {
            Color32::from_rgb(217, 119, 6)
        } else {
            Color32::from_rgb(251, 191, 36)
        };
        let msg = if !status.rules_installed {
            i18n::udev_rules_missing(lang).to_string()
        } else {
            i18n::udev_hidraw_blocked(lang, status.blocked_hidraw, status.total_hidraw)
        };
        ui.label(RichText::new(msg).size(10.5).color(warn_color));
        ui.add_space(3.0);

        let now = ui.input(|i| i.time);
        let copied_id = egui::Id::new("wattpeek_udev_fix_copied_until");
        let copied_until: f64 = ui.ctx().data(|d| d.get_temp(copied_id).unwrap_or(0.0));
        let label = if now < copied_until {
            i18n::udev_copied(lang)
        } else {
            i18n::udev_copy_fix(lang)
        };
        if action_pill_button(
            ui,
            style,
            label,
            ButtonColors::neutral(pal),
            Some(ui.available_width()),
        )
        .clicked()
        {
            ui.ctx().copy_text(status.fix_command());
            ui.ctx().data_mut(|d| d.insert_temp(copied_id, now + 2.0));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{
        build_device_request_url, encode_query_component, format_diagnostic_report,
        redact_hardware_ids, MAX_ISSUE_URL_LEN,
    };
    use battmon_core::DiagnosticSnapshot;

    #[test]
    fn redact_hardware_ids_scrubs_macs_and_pnp_addresses_while_keeping_guids_and_vid_pid() {
        let pnp = "Disconnected [BTHENUM\\{0000111E-0000-1000-8000-00805F9B34FB}_LOCALMFG&005D\\9&F8223&0&10D38063490F_C00000000]";
        let redacted_pnp = redact_hardware_ids(pnp);
        assert!(!redacted_pnp.contains("10D38063490F"));
        assert!(redacted_pnp.contains("{0000111E-0000-1000-8000-00805F9B34FB}"));
        assert!(redacted_pnp.contains("&[REDACTED]_C00000000"));

        assert_eq!(
            redact_hardware_ids("BTHLE\\Dev_AABBCCDDEEFF\\1"),
            "BTHLE\\Dev_[REDACTED]\\1"
        );
        assert_eq!(
            redact_hardware_ids("BluetoothLE#BluetoothLE10:20:30:40:50:60-aa:bb:cc:dd:ee:ff"),
            "BluetoothLE#BluetoothLE[MAC]-[MAC]"
        );
        assert_eq!(
            redact_hardware_ids("vid_pid=3151:5007 up_u=FFFF:0001 Отчёт"),
            "vid_pid=3151:5007 up_u=FFFF:0001 Отчёт"
        );
    }

    #[test]
    fn encode_query_component_encodes_spaces_newlines_and_utf8() {
        assert_eq!(encode_query_component("Windows 11"), "Windows+11");
        assert_eq!(
            encode_query_component("a=1&b=2\nline2"),
            "a%3D1%26b%3D2%0Aline2"
        );
        let ru = encode_query_component("Отчёт");
        assert!(!ru.chars().any(|c| c.is_whitespace() || c.is_control()));
        assert!(ru.starts_with('%'));
    }

    #[test]
    fn build_device_request_url_prefills_template_os_and_diagnostics() {
        let report = format_diagnostic_report(&DiagnosticSnapshot::default());
        assert!(report.contains(env!("CARGO_PKG_VERSION")));

        let url = build_device_request_url(&report, Some("Windows 11"));
        assert!(url.starts_with(
            "https://github.com/BeerLover47/WattPeek/issues/new?template=device_request.yml"
        ));
        assert!(url.contains("&os=Windows+11"));
        assert!(url.contains("&diagnostics=WattPeek+v"));
        assert!(url.len() <= MAX_ISSUE_URL_LEN);
        assert!(!url.chars().any(|c| c.is_whitespace() || c.is_control()));
    }

    #[test]
    fn build_device_request_url_caps_length_on_large_reports() {
        let mut lines = vec!["WattPeek v1.1.0 Diagnostics (os=windows)".to_string()];
        for i in 0..60 {
            lines.push(format!(
                "[hid] Vendor Device {i} vid_pid=1234:{i:04X} up_u=FF00:0001 outcome=UnsupportedProtocol detail=Openable vendor HID interface without a matching battery protocol"
            ));
        }
        let report = lines.join("\n");
        let url = build_device_request_url(&report, Some("Windows 11"));

        assert!(url.len() <= MAX_ISSUE_URL_LEN);
        assert!(url.contains("template=device_request.yml"));
        assert!(url.contains("Ctrl%2BV"));
        assert!(!url.chars().any(|c| c.is_whitespace() || c.is_control()));
    }
}
