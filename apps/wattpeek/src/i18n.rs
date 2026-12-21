use battmon_core::{ConnectionKind, DeviceCategory, NotificationEvent, UiLanguage};

#[inline]
fn tr(lang: UiLanguage, en: &'static str, ru: &'static str) -> &'static str {
    match lang {
        UiLanguage::En => en,
        UiLanguage::Ru => ru,
    }
}

// Header
pub fn tooltip_close(lang: UiLanguage) -> &'static str {
    tr(lang, "Minimize or exit", "Свернуть или закрыть")
}

pub fn tooltip_settings(lang: UiLanguage) -> &'static str {
    tr(lang, "Settings", "Настройки")
}

pub fn tooltip_refresh(lang: UiLanguage) -> &'static str {
    tr(lang, "Refresh devices", "Обновить устройства")
}

pub fn refresh_button(lang: UiLanguage) -> &'static str {
    tr(lang, "Refresh", "Обновить")
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn tooltip_mini_bar_position(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "Mini-bar position (right-click the icon also works)",
        "Позиция мини-полоски (или ПКМ по иконке)",
    )
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn mini_bar_anchor_title(lang: UiLanguage) -> &'static str {
    tr(lang, "Mini-bar position", "Позиция мини-полоски")
}

pub fn ui_scale_label(lang: UiLanguage) -> &'static str {
    tr(lang, "UI scale", "Масштаб")
}

pub fn reset_window_size(lang: UiLanguage) -> &'static str {
    tr(lang, "Reset window size", "Сбросить размер окна")
}

pub fn resize_hint(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "Drag window edges or corners to resize",
        "Размер окна меняется перетаскиванием краёв и углов",
    )
}

pub fn back_button(lang: UiLanguage) -> &'static str {
    tr(lang, "← Back", "← Назад")
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn tooltip_mini_bar(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "Mini-bar overlay (click-through, game-safe)",
        "Мини-полоска оверлей (пропускает мышь, безопасно для игр)",
    )
}

pub fn mini_empty(lang: UiLanguage) -> &'static str {
    tr(lang, "No devices", "Нет устройств")
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn overlay_move_manually(lang: UiLanguage) -> &'static str {
    tr(lang, "Move manually", "Переместить вручную")
}

pub fn overlay_lock_tooltip(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "Lock position & enable click-through (Enter)",
        "Зафиксировать позицию и пропуск мыши (Enter)",
    )
}

// Settings
pub fn language_label(lang: UiLanguage) -> &'static str {
    tr(lang, "Language", "Язык")
}

pub fn silent_notifications(lang: UiLanguage) -> &'static str {
    tr(lang, "Low-battery alerts", "Уведомления о разряде")
}

pub fn notifications_hint(lang: UiLanguage, threshold: u8) -> String {
    match lang {
        UiLanguage::En => {
            format!("Notify when a device drops to or below {threshold}%.")
        }
        UiLanguage::Ru => {
            format!("Уведомлять, когда заряд устройства падает до {threshold}% и ниже.")
        }
    }
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn taskbar_widget_label(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "Show battery on taskbar",
        "Показывать заряд на панели задач",
    )
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn taskbar_pos_near_tray(lang: UiLanguage) -> &'static str {
    tr(lang, "Near tray", "У трея")
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn taskbar_pos_custom(lang: UiLanguage) -> &'static str {
    tr(lang, "Custom", "Своя")
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn taskbar_position_header(lang: UiLanguage) -> &'static str {
    tr(lang, "POSITION", "РАСПОЛОЖЕНИЕ")
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn taskbar_style_label(lang: UiLanguage) -> &'static str {
    tr(lang, "APPEARANCE", "ОФОРМЛЕНИЕ")
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn taskbar_style_bars(lang: UiLanguage) -> &'static str {
    tr(lang, "Bars", "Полоски")
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn taskbar_style_rings(lang: UiLanguage) -> &'static str {
    tr(lang, "Rings", "Кольца")
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn taskbar_style_compact(lang: UiLanguage) -> &'static str {
    tr(lang, "Compact", "Компакт")
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn taskbar_style_minimal(lang: UiLanguage) -> &'static str {
    tr(lang, "Minimal", "Минимал")
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn taskbar_move_button(lang: UiLanguage) -> &'static str {
    tr(lang, "Move on taskbar", "Переместить")
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn taskbar_lock_button(lang: UiLanguage) -> &'static str {
    tr(lang, "Lock position", "Зафиксировать")
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn taskbar_drag_hint(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "Drag the widget along the taskbar, then click Lock position.",
        "Перетащите виджет вдоль панели задач, затем нажмите «Зафиксировать».",
    )
}

pub fn dev_mode(lang: UiLanguage) -> &'static str {
    tr(lang, "Advanced", "Расширенные")
}

pub fn dev_section_header(lang: UiLanguage) -> &'static str {
    tr(lang, "ADVANCED", "РАСШИРЕННЫЕ")
}

pub fn demo_mode_label(lang: UiLanguage) -> &'static str {
    tr(lang, "Demo mode", "Демо-режим")
}

pub fn theme_label(lang: UiLanguage) -> &'static str {
    tr(lang, "Interface theme", "Цвет интерфейса")
}

pub fn autostart(lang: UiLanguage) -> &'static str {
    tr(lang, "Launch on login", "Автозапуск при входе")
}

pub fn alert_threshold(lang: UiLanguage) -> &'static str {
    tr(lang, "Alert threshold", "Порог уведомлений")
}

pub fn exp_model_names(lang: UiLanguage) -> &'static str {
    tr(lang, "Model names (exp.)", "Названия моделей (эксп.)")
}

pub fn exp_fast_polling(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "Fast 5s polling (exp.)",
        "Быстрый опрос 5 сек (эксп.)",
    )
}

pub fn exp_diagnostics(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "Device diagnostics (exp.)",
        "Диагностика устройств (эксп.)",
    )
}

pub fn show_hidden_devices(lang: UiLanguage) -> &'static str {
    tr(lang, "Show hidden devices", "Показать скрытые устройства")
}

pub fn show_sleeping_devices(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "Show sleeping devices",
        "Показывать спящие устройства",
    )
}

pub fn notify_full_charge(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "Notify when charged to 100%",
        "Уведомлять при заряде 100%",
    )
}

pub fn sleeping_ago(lang: UiLanguage, elapsed_secs: u64) -> String {
    match lang {
        UiLanguage::En => {
            if elapsed_secs < 60 {
                "Sleeping · just now".into()
            } else if elapsed_secs < 3600 {
                format!("Sleeping · {}m ago", elapsed_secs / 60)
            } else {
                format!("Sleeping · {}h ago", elapsed_secs / 3600)
            }
        }
        UiLanguage::Ru => {
            if elapsed_secs < 60 {
                "Спит · только что".into()
            } else if elapsed_secs < 3600 {
                format!("Спит · {} мин назад", elapsed_secs / 60)
            } else {
                format!("Спит · {} ч назад", elapsed_secs / 3600)
            }
        }
    }
}

// Diagnostics
pub fn diag_providers(lang: UiLanguage) -> &'static str {
    tr(lang, "PROVIDERS", "ПРОВАЙДЕРЫ")
}

pub fn diag_copied(lang: UiLanguage) -> &'static str {
    tr(lang, "Copied", "Скопировано")
}

pub fn diag_copy_report(lang: UiLanguage) -> &'static str {
    tr(lang, "Copy report", "Копировать отчёт")
}

pub fn diag_request_device(lang: UiLanguage) -> &'static str {
    tr(lang, "Request device", "Запросить поддержку")
}

pub fn diag_request_device_tooltip(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "Copies diagnostics to clipboard and opens a GitHub device request issue",
        "Копирует диагностику в буфер и открывает форму запроса на GitHub",
    )
}

pub fn diag_empty_summary(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "No summary collected yet (click refresh).",
        "Сводка ещё не собрана (нажмите обновить).",
    )
}

pub fn diag_interfaces(lang: UiLanguage, count: usize) -> String {
    match lang {
        UiLanguage::En => format!("INTERFACES ({count})"),
        UiLanguage::Ru => format!("ИНТЕРФЕЙСЫ ({count})"),
    }
}

// Device list & cards
pub fn empty_devices_title(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "No wireless devices found",
        "Беспроводные устройства не найдены",
    )
}

pub fn empty_devices_hint(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "Connect headphones, a mouse, or a keyboard,\nthen click Refresh.",
        "Подключите наушники, мышь или клавиатуру\nи нажмите «Обновить».",
    )
}

pub fn connection_label(kind: ConnectionKind, lang: UiLanguage) -> &'static str {
    match kind {
        ConnectionKind::Bluetooth => "Bluetooth",
        ConnectionKind::BluetoothLE => "BLE",
        ConnectionKind::UsbDongle => tr(lang, "Wireless", "Беспроводная"),
        ConnectionKind::WiredUsb => "USB",
        ConnectionKind::Unknown => tr(lang, "System", "Система"),
    }
}

pub fn ctx_rename_device(lang: UiLanguage) -> &'static str {
    tr(lang, "Rename…", "Переименовать…")
}

pub fn ctx_device_type(lang: UiLanguage) -> &'static str {
    tr(lang, "Device type", "Тип устройства")
}

pub fn ctx_type_auto(lang: UiLanguage) -> &'static str {
    tr(lang, "Auto", "Авто")
}

pub fn category_picker_label(cat: DeviceCategory, lang: UiLanguage) -> &'static str {
    match cat {
        DeviceCategory::Headphones => tr(lang, "Headphones", "Наушники"),
        DeviceCategory::Earbuds => tr(lang, "Earbuds (TWS)", "Вкладыши (TWS)"),
        DeviceCategory::Mouse => tr(lang, "Mouse", "Мышь"),
        DeviceCategory::Keyboard => tr(lang, "Keyboard", "Клавиатура"),
        DeviceCategory::Gamepad => tr(lang, "Gamepad", "Геймпад"),
        DeviceCategory::Stylus => tr(lang, "Stylus", "Стилус"),
        DeviceCategory::Other => tr(lang, "Other", "Другое"),
    }
}

pub fn ctx_show_in_widgets(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "Show in taskbar & mini-bar",
        "Показывать в таскбаре и мини-баре",
    )
}

pub fn ctx_hide_device(lang: UiLanguage) -> &'static str {
    tr(lang, "Hide device", "Скрыть устройство")
}

pub fn rename_modal_title(lang: UiLanguage) -> &'static str {
    tr(lang, "Rename device", "Переименовать устройство")
}

pub fn rename_modal_placeholder(lang: UiLanguage) -> &'static str {
    tr(lang, "Custom name…", "Своё название…")
}

pub fn rename_save(lang: UiLanguage) -> &'static str {
    tr(lang, "Save", "Сохранить")
}

pub fn rename_reset(lang: UiLanguage) -> &'static str {
    tr(lang, "Reset", "Сбросить")
}

pub fn rename_cancel(lang: UiLanguage) -> &'static str {
    tr(lang, "Cancel", "Отмена")
}

// Footer
pub fn footer_devices_count(lang: UiLanguage, count: usize, demo_mode: bool) -> String {
    match lang {
        UiLanguage::En => {
            let tag = if demo_mode { " · DEMO" } else { "" };
            format!("Devices: {count}{tag}")
        }
        UiLanguage::Ru => {
            let tag = if demo_mode { " · ДЕМО" } else { "" };
            format!("Устройств: {count}{tag}")
        }
    }
}

// Close modal
pub fn close_modal_title(lang: UiLanguage) -> &'static str {
    tr(lang, "Minimize or exit?", "Скрыть или завершить?")
}

pub fn close_modal_desc(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "WattPeek will keep monitoring battery levels in the tray.",
        "В трее приложение продолжит следить за зарядом.",
    )
}

pub fn minimize_to_tray(lang: UiLanguage) -> &'static str {
    tr(lang, "Minimize to tray", "Свернуть в трей")
}

pub fn exit_app(lang: UiLanguage) -> &'static str {
    tr(lang, "Exit", "Завершить")
}

// Tray
pub fn tray_no_active_devices(lang: UiLanguage) -> &'static str {
    tr(lang, "No active devices", "Нет активных устройств")
}

pub fn tray_no_devices_found(lang: UiLanguage) -> &'static str {
    tr(lang, "No devices found", "Устройства не найдены")
}

pub fn tray_charging(lang: UiLanguage) -> &'static str {
    tr(lang, "charging", "заряжается")
}

pub fn tray_hide_to_tray(lang: UiLanguage) -> &'static str {
    tr(lang, "Hide to tray", "Скрыть в трей")
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn tray_show_overlay(lang: UiLanguage) -> &'static str {
    tr(lang, "Show overlay", "Показать оверлей")
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn tray_hide_overlay(lang: UiLanguage) -> &'static str {
    tr(lang, "Hide overlay", "Скрыть оверлей")
}

pub fn tray_show_window(lang: UiLanguage) -> &'static str {
    tr(lang, "Show window", "Показать окно")
}

pub fn tray_refresh_now(lang: UiLanguage) -> &'static str {
    tr(lang, "Refresh now", "Обновить сейчас")
}

pub fn tray_exit(lang: UiLanguage) -> &'static str {
    tr(lang, "Exit", "Выход")
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn tray_accessible_desc(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "WattPeek — wireless device battery",
        "WattPeek — заряд беспроводных устройств",
    )
}

// Desktop notifications
pub fn notif_full_title(_lang: UiLanguage, name: &str) -> String {
    format!("{name}: 100%")
}

pub fn notif_full_body(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "Battery is fully charged.",
        "Батарея полностью заряжена.",
    )
}

pub fn notification_text(event: &NotificationEvent, lang: UiLanguage) -> (String, String) {
    match event {
        NotificationEvent::LowBattery {
            device_name,
            percent,
            threshold,
            is_critical,
            ..
        } => match lang {
            UiLanguage::En => {
                let summary = if *is_critical {
                    format!("Critical battery: {device_name}")
                } else {
                    format!("Low battery: {device_name}")
                };
                let body =
                    format!("{percent}% remaining (threshold {threshold}%). Time to plug in.");
                (summary, body)
            }
            UiLanguage::Ru => {
                let summary = if *is_critical {
                    format!("Критический заряд: {device_name}")
                } else {
                    format!("Низкий заряд: {device_name}")
                };
                let body =
                    format!("Осталось {percent}% (порог {threshold}%). Пора подключить зарядку.");
                (summary, body)
            }
        },
        NotificationEvent::FullCharge { device_name, .. } => (
            notif_full_title(lang, device_name),
            notif_full_body(lang).to_string(),
        ),
    }
}

// Hotkey, updates & discharge history (v0.2.0)
pub fn settings_hotkey_title(lang: UiLanguage) -> &'static str {
    tr(lang, "Hotkey", "Горячая клавиша")
}

pub fn settings_updates_title(lang: UiLanguage) -> &'static str {
    tr(lang, "Updates", "Обновления")
}

pub fn copy_label(lang: UiLanguage) -> &'static str {
    tr(lang, "Copy", "Копировать")
}

pub fn global_hotkey_label(lang: UiLanguage) -> &'static str {
    tr(lang, "Global hotkey", "Глобальная горячая клавиша")
}

pub fn shortcut_label(lang: UiLanguage) -> &'static str {
    tr(lang, "Shortcut", "Комбинация")
}

pub fn press_keys_hint(lang: UiLanguage) -> &'static str {
    tr(lang, "Press keys…", "Нажмите клавиши…")
}

pub fn hotkey_linux_hint(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "On Linux, bind a system shortcut to: wattpeek --toggle",
        "На Linux назначьте системный хоткей на команду: wattpeek --toggle",
    )
}

pub fn check_updates_daily(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "Check for updates automatically",
        "Проверять обновления автоматически",
    )
}

pub fn check_updates_now(lang: UiLanguage) -> &'static str {
    tr(lang, "Check for updates", "Проверить обновления")
}

pub fn update_checking(lang: UiLanguage) -> &'static str {
    tr(lang, "Checking…", "Проверка…")
}

pub fn update_up_to_date(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "You are on the latest version",
        "Установлена последняя версия",
    )
}

pub fn update_downloading(lang: UiLanguage) -> &'static str {
    tr(lang, "Downloading update…", "Загрузка обновления…")
}

pub fn update_install_now(lang: UiLanguage, version: &str) -> String {
    match lang {
        UiLanguage::En => format!("Install {version}"),
        UiLanguage::Ru => format!("Установить {version}"),
    }
}

pub fn update_click_to_install(lang: UiLanguage, version: &str) -> String {
    match lang {
        UiLanguage::En => format!("Click to download and install {version}"),
        UiLanguage::Ru => format!("Нажмите, чтобы скачать и установить {version}"),
    }
}

pub fn update_available(lang: UiLanguage, version: &str) -> String {
    match lang {
        UiLanguage::En => format!("Update available: {version}"),
        UiLanguage::Ru => format!("Доступно обновление: {version}"),
    }
}

pub fn collecting_data(lang: UiLanguage) -> &'static str {
    tr(lang, "Collecting data…", "Сбор данных…")
}

pub fn history_window_24h(lang: UiLanguage) -> &'static str {
    tr(lang, "24h", "24ч")
}

pub fn history_window_7d(lang: UiLanguage) -> &'static str {
    tr(lang, "7d", "7д")
}

pub fn discharge_rate_summary(lang: UiLanguage, rate: f32, hours_left: Option<f32>) -> String {
    match (lang, hours_left) {
        (UiLanguage::En, Some(hours)) => format!("-{rate:.1}%/h · ≈ {hours:.1} h"),
        (UiLanguage::En, None) => format!("-{rate:.1}%/h"),
        (UiLanguage::Ru, Some(hours)) => format!("-{rate:.1}%/ч · ≈ {hours:.1} ч"),
        (UiLanguage::Ru, None) => format!("-{rate:.1}%/ч"),
    }
}

pub fn hover_time_ago(lang: UiLanguage, elapsed_secs: u64) -> String {
    match lang {
        UiLanguage::En => {
            if elapsed_secs < 60 {
                "just now".into()
            } else if elapsed_secs < 3_600 {
                format!("{}m ago", elapsed_secs / 60)
            } else if elapsed_secs < 86_400 {
                let h = elapsed_secs / 3_600;
                let m = (elapsed_secs % 3_600) / 60;
                if m == 0 {
                    format!("{h}h ago")
                } else {
                    format!("{h}h {m}m ago")
                }
            } else {
                let d = elapsed_secs / 86_400;
                let h = (elapsed_secs % 86_400) / 3_600;
                if h == 0 {
                    format!("{d}d ago")
                } else {
                    format!("{d}d {h}h ago")
                }
            }
        }
        UiLanguage::Ru => {
            if elapsed_secs < 60 {
                "только что".into()
            } else if elapsed_secs < 3_600 {
                format!("{}м назад", elapsed_secs / 60)
            } else if elapsed_secs < 86_400 {
                let h = elapsed_secs / 3_600;
                let m = (elapsed_secs % 3_600) / 60;
                if m == 0 {
                    format!("{h}ч назад")
                } else {
                    format!("{h}ч {m}м назад")
                }
            } else {
                let d = elapsed_secs / 86_400;
                let h = (elapsed_secs % 86_400) / 3_600;
                if h == 0 {
                    format!("{d}д назад")
                } else {
                    format!("{d}д {h}ч назад")
                }
            }
        }
    }
}

pub fn esc_hide_to_tray(lang: UiLanguage) -> &'static str {
    tr(lang, "Esc — hide to tray", "Esc — скрыть в трей")
}

pub fn update_whats_new(lang: UiLanguage, version: &str) -> String {
    match lang {
        UiLanguage::En => format!("What's new in {version}"),
        UiLanguage::Ru => format!("Что нового в {version}"),
    }
}

pub fn update_open_release_notes(lang: UiLanguage) -> &'static str {
    tr(lang, "Full notes on GitHub ↗", "Полный список на GitHub ↗")
}

#[cfg(target_os = "linux")]
pub fn udev_status_ok(lang: UiLanguage, accessible: usize, total: usize) -> String {
    match lang {
        UiLanguage::En => {
            if total == 0 {
                "HID permissions: OK (udev rules installed)".to_string()
            } else {
                format!("HID permissions: OK ({accessible}/{total} hidraw)")
            }
        }
        UiLanguage::Ru => {
            if total == 0 {
                "Права HID: ОК (правила udev установлены)".to_string()
            } else {
                format!("Права HID: ОК ({accessible}/{total} hidraw)")
            }
        }
    }
}

#[cfg(target_os = "linux")]
pub fn udev_rules_missing(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "udev rules not installed — 2.4G HID devices may be hidden",
        "Правила udev не установлены — 2.4G HID-устройства могут быть не видны",
    )
}

#[cfg(target_os = "linux")]
pub fn udev_hidraw_blocked(lang: UiLanguage, blocked: usize, total: usize) -> String {
    match lang {
        UiLanguage::En => {
            format!("{blocked}/{total} hidraw devices blocked — reload udev or replug dongle")
        }
        UiLanguage::Ru => {
            format!("Нет доступа к {blocked}/{total} hidraw — перезагрузите udev или переподключите донгл")
        }
    }
}

#[cfg(target_os = "linux")]
pub fn udev_copy_fix(lang: UiLanguage) -> &'static str {
    tr(lang, "Copy fix command", "Скопировать команду фикса")
}

#[cfg(target_os = "linux")]
pub fn udev_copied(lang: UiLanguage) -> &'static str {
    tr(lang, "Copied!", "Скопировано!")
}
