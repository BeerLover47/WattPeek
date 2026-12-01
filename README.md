# WattPeek

Кроссплатформенный монитор заряда беспроводных и USB-устройств (наушники, TWS, мыши, клавиатуры, геймпады) на Rust для **Windows** и **Ubuntu (Linux)**.

## Поддерживаемые устройства и протоколы
- **USB-донглы и проводные HID-устройства (`providers-hid`):**
  - **Logitech HID++ 1.0 / 2.0** (Unifying, Bolt, Lightspeed, прямые подключения)
  - **SteelSeries Arctis / Arctis Nova** (Nova 5/5X/5P, Nova 7, Nova Pro, Arctis 1/7/7+/9/Pro)
  - **Compx / CX52850** 1K–8K мыши (ATK, VXE, Lamzu, MCHOSE, Scyrox и др.)
  - **Razer** (беспроводные мыши/периферия по 90-байтному HID-протоколу)
  - **Corsair & HyperX** (беспроводные гарнитуры VOID, Virtuoso, HS, Cloud Flight / II / Alpha)
  - **Sony PlayStation** (DualSense, DualSense Edge, DualShock 4)
  - **Стандартный USB HID Battery** (`Usage Page 0x85 / 0x84 / 0x06`, Feature и Input репорты)
- **Windows (`providers-windows`):**
  - Bluetooth Classic / HFP (`DEVPKEY_BLUETOOTH_BATTERY`)
  - Bluetooth LE GATT Battery Service (`0x180F` / `0x2A19`)
  - Беспроводные геймпады XInput (`XInputGetBatteryInformation`)
- **Linux (`providers-linux`):**
  - `UPower` (D-Bus), `sysfs` (`/sys/class/power_supply`), `BlueZ` (`org.bluez.Battery1`)

---

## Быстрый старт на Windows

### Требования
- [Rust](https://rustup.rs/) (`cargo`, стабильная версия)
- MSVC Build Tools (устанавливаются через Visual Studio Installer с компонентом *Разработка классических приложений на C++*)

### Сборка и установка
```powershell
git clone https://github.com/BeerLover47/WattPeek.git
cd WattPeek
cargo build --release -p wattpeek
```

Чтобы не запускать каждый раз из `target\release\`, установите приложение в `%LOCALAPPDATA%\WattPeek` с ярлыком в меню **Пуск**:
```powershell
.\packaging\windows\install.ps1
```

Либо быстрый запуск из исходников:
```powershell
cargo run --release -p wattpeek
```

---

## Быстрый старт на Ubuntu (Linux)

```bash
git clone https://github.com/BeerLover47/WattPeek.git
cd WattPeek
cargo build --release -p wattpeek
./target/release/wattpeek
```

### Установка в систему
```bash
mkdir -p ~/.local/bin ~/.local/share/applications
cp target/release/wattpeek ~/.local/bin/wattpeek
cp packaging/linux/wattpeek.desktop ~/.local/share/applications/wattpeek.desktop
```

Если USB-донглы не отдают заряд без `root`, разрешите доступ к `hidraw`:
```bash
sudo cp packaging/linux/60-wattpeek-hid.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger
```

---

## Полезные флаги
- `wattpeek` — запуск приложения и открытие окна (повторный запуск поднимает уже работающее окно)
- `wattpeek --tray` — тихий запуск сразу в системный трей (используется автозапуском)
- `wattpeek --diag` — разовый опрос реальных устройств и вывод JSON-диагностики (VID/PID, UsagePage, статусы провайдеров) в stdout

## Интерфейс и диагностика
- В окне доступны **5 стилей интерфейса** (переключение кнопками `1–5` внизу окна или в настройках) и **10 цветовых тем** в «Режиме разработчика».
- Если ваш 2.4 ГГц донгл ещё не поддерживается, включите **Режим разработчика → Диагностика устройств (эксп.)** (или запустите `wattpeek --diag`), чтобы увидеть VID/PID и скопировать отчёт.
