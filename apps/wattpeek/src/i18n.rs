use battmon_core::{ConnectionKind, NotificationEvent, UiLanguage};

#[inline]
fn tr(lang: UiLanguage, en: &'static str, ru: &'static str) -> &'static str {
    match lang {
        UiLanguage::En => en,
        UiLanguage::Ru => ru,
    }
}

// Header
pub fn demo_on(lang: UiLanguage) -> &'static str {
    tr(lang, "Demo: On", "Демо: Вкл")
}

pub fn demo_off(lang: UiLanguage) -> &'static str {
    tr(lang, "Demo: Off", "Демо: Выкл")
}

pub fn demo_tooltip(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "Sample devices to preview the interface without real hardware",
        "Тестовые устройства для просмотра интерфейса без реальных гаджетов",
    )
}

pub fn tooltip_close(lang: UiLanguage) -> &'static str {
    tr(lang, "Minimize or exit", "Свернуть или закрыть")
}

pub fn tooltip_settings(lang: UiLanguage) -> &'static str {
    tr(lang, "Settings", "Настройки")
}

pub fn tooltip_refresh(lang: UiLanguage) -> &'static str {
    tr(lang, "Refresh devices", "Обновить устройства")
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
pub fn overlay_section_header(lang: UiLanguage, mono: bool) -> &'static str {
    if mono {
        tr(lang, "MINI-BAR OVERLAY", "МИНИ-ПОЛОСКА (ОВЕРЛЕЙ)")
    } else {
        tr(
            lang,
            "Mini-bar overlay position",
            "Позиция мини-полоски (оверлей)",
        )
    }
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn overlay_move_manually(lang: UiLanguage) -> &'static str {
    tr(lang, "Move manually", "Переместить вручную")
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn overlay_launch(lang: UiLanguage) -> &'static str {
    tr(lang, "Launch overlay", "Включить оверлей")
}

pub fn overlay_lock_tooltip(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "Lock position & enable click-through (Enter)",
        "Зафиксировать позицию и пропуск мыши (Enter)",
    )
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn overlay_hint(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "Passes mouse clicks through (safe in games). Click WattPeek in tray to restore the HUD.",
        "Пропускает клики мыши (не мешает в играх). Чтобы вернуть окно — кликните по WattPeek в трее.",
    )
}

// Settings
pub fn language_label(lang: UiLanguage) -> &'static str {
    tr(lang, "Language", "Язык")
}

pub fn silent_notifications(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "Silent low-battery alerts",
        "Тихие уведомления о разряде",
    )
}

pub fn notifications_hint(lang: UiLanguage, threshold: u8) -> String {
    match lang {
        UiLanguage::En => {
            format!("Delivered silently to the notification center below {threshold}%.")
        }
        UiLanguage::Ru => {
            format!("Приходят без звука в центр уведомлений при заряде ниже {threshold}%.")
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
pub fn taskbar_pos_left(lang: UiLanguage) -> &'static str {
    tr(lang, "Left", "Слева")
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
pub fn taskbar_drag_hint(lang: UiLanguage) -> &'static str {
    tr(
        lang,
        "Tip: you can also drag the taskbar widget left/right directly.",
        "Совет: виджет можно просто перетащить мышкой вдоль панели задач.",
    )
}

pub fn dev_mode(lang: UiLanguage) -> &'static str {
    tr(lang, "Developer mode", "Режим разработчика")
}

pub fn dev_section_header(lang: UiLanguage) -> &'static str {
    tr(lang, "SETTINGS & EXPERIMENTS", "НАСТРОЙКИ И ЭКСПЕРИМЕНТЫ")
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
        "Connect headphones, a mouse, or a keyboard,\nor enable demo mode in the header.",
        "Подключите наушники, мышь или клавиатуру,\nлибо включите демо-режим в шапке.",
    )
}

pub fn enable_demo_mode(lang: UiLanguage) -> &'static str {
    tr(lang, "Enable demo mode", "Включить демо-режим")
}

pub fn disable_demo_mode(lang: UiLanguage) -> &'static str {
    tr(lang, "Disable demo mode", "Выключить демо-режим")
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

pub fn ctx_hide_device(lang: UiLanguage) -> &'static str {
    tr(lang, "Hide device", "Скрыть устройство")
}

// Footer
pub fn footer_devices_count(lang: UiLanguage, count: usize, dev_mode: bool) -> String {
    let mode_tag = if dev_mode { " · DEV" } else { "" };
    match lang {
        UiLanguage::En => format!("Devices: {count}{mode_tag}"),
        UiLanguage::Ru => format!("Устройств: {count}{mode_tag}"),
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
pub fn settings_hotkey_updates_title(lang: UiLanguage) -> &'static str {
    tr(lang, "Hotkey & Updates", "Горячая клавиша и обновления")
}

pub fn global_hotkey_label(lang: UiLanguage) -> &'static str {
    tr(lang, "Global hotkey", "Глобальная горячая клавиша")
}

pub fn shortcut_label(lang: UiLanguage) -> &'static str {
    tr(lang, "Shortcut", "Комбинация")
}

pub fn invalid_shortcut(lang: UiLanguage) -> &'static str {
    tr(lang, "Invalid shortcut", "Неверная комбинация")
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
        "Check for updates (daily)",
        "Проверять обновления (раз в день)",
    )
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

pub fn approx_hours_left(lang: UiLanguage, hours: f32) -> String {
    match lang {
        UiLanguage::En => format!("≈ {hours:.1} h left"),
        UiLanguage::Ru => format!("≈ {hours:.1} ч осталось"),
    }
}

pub fn discharge_history(lang: UiLanguage) -> &'static str {
    tr(lang, "Discharge history", "История разряда")
}

pub fn esc_hide_to_tray(lang: UiLanguage) -> &'static str {
    tr(lang, "Esc — hide to tray", "Esc — скрыть в трей")
}
