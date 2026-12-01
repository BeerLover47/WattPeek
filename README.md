# WattPeek

Лёгкий кроссплатформенный HUD на **чистом Rust (`eframe` / `egui`)** для отслеживания заряда беспроводных устройств (внутриканальные и накладные наушники, мышки, клавиатуры, геймпады) на **Ubuntu** и **Windows** без лишних системных зависимостей.

## Возможности
- **Ubuntu (Linux):** подписка на `UPower`, `BlueZ` (`zbus`) и прямое чтение `/sys/class/power_supply/*` (драйверы ядра для любых вендоров).
- **Windows:** чтение PnP-свойства `DEVPKEY_Bluetooth_Battery` и BLE GATT Battery Service (`0x180F` / `0x2A19`).
- **USB / HID (Windows + Linux):** универсальный сканер HID-устройств (`hidapi`) — стандартные HID Battery/Power дескрипторы (`0x84`/`0x85`/`0x06:0x20`), Sony DualSense/DualShock 4 и Logitech HID++ 2.0+.
- **Интерфейс и интеграция:** отображение по категориям («Наушники», «Мышь», «Клавиатура», «Геймпад») с разными иконками для внутриканальных и накладных наушников, системный трей (`ksni` на Linux, `tray-icon` на Windows), 10 цветовых тем и автозапуск (Windows + Linux) в режиме разработчика, тихие уведомления о низком заряде (порог 25% по умолчанию) и встроенный Демо-режим.

## Сборка и запуск (без `sudo apt install`)
```bash
cargo test --workspace
cargo run --release -p wattpeek
```

*(Опционально)* Чтобы разрешить чтение USB-донглов по `hidraw` на Ubuntu без `root`:
```bash
sudo cp packaging/linux/60-wattpeek-hid.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger
```
