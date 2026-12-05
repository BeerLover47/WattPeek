[English](README.md) | **Русский**

# WattPeek `0.1.7 Beta`

Кроссплатформенный монитор заряда беспроводных и USB-устройств (наушники, TWS, мыши, клавиатуры, геймпады) на Rust для **Windows** и **Ubuntu (Linux)**.

## Возможности

- **HUD «2×2 Ring Tiles»** — круговые индикаторы заряда, до 6 устройств на экране без прокрутки (и плавная прокрутка для 7+ устройств).
- **Игровой оверлей (Windows)** — полупрозрачный игровой оверлей поверх окон (пропускает клики мыши) с 6 пресетами привязки к экрану (`↖ ↑ ↗` / `↙ ↓ ↘`) и свободным ручным перетаскиванием в **Настройках** (клик по иконке WattPeek в трее возвращает полный HUD).
- **Виджет батареи на панели задач (Windows)** — нативный прозрачный виджет прямо на панели задач рядом с системным треем, показывающий иконки устройств и проценты заряда в реальном времени (клик открывает/скрывает HUD).
- **Динамическая иконка в трее и быстрое меню** — актуальный статус заряда и быстрый доступ к устройствам, оверлею и настройкам.
- **Тихие уведомления о низком и полном заряде** — ненавязчивые оповещения при разряде устройства и зарядке до 100%.
- **Спящие устройства (`Last Seen`)** — кэш на 24 часа для уснувших беспроводных устройств с отображением последнего известного уровня заряда.
- **Русский / English интерфейс** — выбор языка доступен в **Настройках**.
- **10 цветовых тем** — доступны в **Режиме разработчика**.

## Скачать

Скачайте сборку для вашей системы (или откройте все **[Releases](https://github.com/BeerLover47/WattPeek/releases)**):

- **Windows:** [WattPeek.zip](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.zip) — распакуйте и запустите `WattPeek.exe`.
- **Ubuntu / Debian:**
  - [WattPeek.deb](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.deb) — установка одной командой (сразу ставит программу, ярлык в меню, иконку и `udev`-правила для USB-донглов):
    ```bash
    sudo apt install ./WattPeek.deb
    ```
  - либо переносимый архив [WattPeek-linux-x64.tar.gz](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek-linux-x64.tar.gz).

## Поддерживаемые устройства

- **USB-донглы и проводные HID:**
  - **Logitech HID++ 1.0 / 2.0** (Unifying, Bolt, Lightspeed)
  - **SteelSeries Arctis / Arctis Nova** (Nova 5/5X/5P, Nova 7, Nova Pro, Arctis 1/7/7+/9/Pro)
  - **Compx / CX52850** 1K–8K мыши (ATK, VXE, Lamzu, MCHOSE, Scyrox и др.)
  - **Razer** (90-байтный беспроводной HID-протокол)
  - **Corsair и HyperX** (беспроводные гарнитуры: VOID, Virtuoso, HS, Cloud Flight / II / Alpha)
  - **Sony PlayStation** (DualSense, DualSense Edge, DualShock 4)
  - **Стандартный USB HID Battery** (`Usage Page 0x85 / 0x84 / 0x06`, Feature и Input репорты)
- **Windows:** Bluetooth PnP (`DEVPKEY_BLUETOOTH_BATTERY`), BLE GATT Battery Service (`0x180F` / `0x2A19`), **геймпады `Windows.Gaming.Input` и `XInput`** (беспроводные, проводные и через 2.4 ГГц донгл)
- **Linux:** `UPower`, `sysfs` (`/sys/class/power_supply`), `BlueZ`

---

<details>
<summary><strong>Для разработчиков: сборка из исходников, флаги CLI и диагностика</strong></summary>

### Сборка из исходников

#### Windows

**Требования:**
- [Rust](https://rustup.rs/) (`cargo`, стабильная версия)
- MSVC Build Tools (через Visual Studio Installer с компонентом *Разработка классических приложений на C++*)

**Запуск:**
1. Клонируйте репозиторий:
   ```powershell
   git clone https://github.com/BeerLover47/WattPeek.git
   cd WattPeek
   ```
2. Запустите **`windows\WattPeek.bat`** (двойным кликом или из терминала):
   ```powershell
   .\windows\WattPeek.bat
   ```
   При первом запуске скрипт сам соберёт `target\release\wattpeek.exe` и запустит приложение без окна консоли. При следующих запусках сразу откроет готовый бинарник.

#### Ubuntu (Linux)

**Требования:**
- [Rust](https://rustup.rs/) (`cargo`, стабильная версия)

**Запуск:**
1. Клонируйте репозиторий и выдайте права на запуск (один раз):
   ```bash
   git clone https://github.com/BeerLover47/WattPeek.git
   cd WattPeek
   chmod +x linux/start.sh
   ```
2. Запустите:
   ```bash
   ./linux/start.sh
   ```
   При первом запуске скрипт соберёт `target/release/wattpeek` и запустит приложение в фоне.

**Доступ к USB-донглам без `root` и ярлык (по желанию):**
```bash
sudo cp linux/60-wattpeek-hid.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger
```
Установка в меню приложений:
```bash
mkdir -p ~/.local/bin ~/.local/share/applications ~/.local/share/icons/hicolor/256x256/apps
cp target/release/wattpeek ~/.local/bin/wattpeek
cp apps/wattpeek/assets/icon.png ~/.local/share/icons/hicolor/256x256/apps/wattpeek.png
cp linux/wattpeek.desktop ~/.local/share/applications/wattpeek.desktop
```

### Флаги CLI (`--tray`, `--diag`) и диагностика

Скрипты `windows/WattPeek.bat` и `linux/start.sh` пробрасывают аргументы в приложение:

- `--tray` — тихий запуск сразу в системный трей (используется автозапуском)
- `--diag` — разовый опрос устройств и вывод JSON-диагностики (`VID/PID`, `UsagePage`, статусы провайдеров) в терминал

Если ваш 2.4 ГГц донгл или геймпад пока не поддерживается, откройте **Режим разработчика → Диагностика устройств (эксп.)** или запустите `wattpeek --diag`, чтобы посмотреть `VID/PID` и скопировать отчёт.

</details>
