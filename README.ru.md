[🇬🇧 English](README.md) | 🇷🇺 **Русский**

# WattPeek `0.1.5 Beta`

Кроссплатформенный монитор заряда беспроводных и USB-устройств (наушники, TWS, мыши, клавиатуры, геймпады) на Rust для **Windows** и **Ubuntu (Linux)**.

---

## Скачать готовую сборку (без установки Rust)

Перейдите в раздел **[Releases](https://github.com/BeerLover47/WattPeek/releases)** и скачайте файл для вашей системы:

- **Windows:** `WattPeek-windows-x64.zip` — распакуйте архив и запустите `WattPeek.exe` (Rust и Visual C++ Redistributable не требуются).
- **Ubuntu / Debian:**
  - `wattpeek_0.1.5-beta_amd64.deb` — установка одной командой (сразу ставит программу, ярлык в меню, иконку и `udev`-правила для USB-донглов):
    ```bash
    sudo apt install ./wattpeek_*.deb
    ```
  - либо переносимый архив `WattPeek-linux-x64.tar.gz`.

---

## Структура репозитория

- `windows/` — быстрый запуск на Windows ([`WattPeek.bat`](windows/WattPeek.bat))
- `linux/` — запуск и системная интеграция на Linux ([`start.sh`](linux/start.sh), `udev`-правила и `.desktop`)
- `apps/wattpeek/` — интерфейс (единый HUD **2×2 Ring Tiles**, полупрозрачный клик-сквозь мини-бар, 10 цветовых тем, переключение языка EN / RU), трей и фоновый демон
- `crates/` — ядро и провайдеры (`core`, `providers-hid`, `providers-windows`, `providers-linux`)

---

## Сборка из исходников (для разработчиков)

### Windows

#### Требования
- [Rust](https://rustup.rs/) (`cargo`, стабильная версия)
- MSVC Build Tools (через Visual Studio Installer с компонентом *Разработка классических приложений на C++*)

#### Запуск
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

### Ubuntu (Linux)

#### Требования
- [Rust](https://rustup.rs/) (`cargo`, стабильная версия)

#### Запуск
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

#### Доступ к USB-донглам без `root` и ярлык (по желанию)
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

---

## Поддерживаемые устройства и протоколы

- **USB-донглы и проводные HID (`providers-hid`):**
  - **Logitech HID++ 1.0 / 2.0** (Unifying, Bolt, Lightspeed)
  - **SteelSeries Arctis / Arctis Nova** (Nova 5/5X/5P, Nova 7, Nova Pro, Arctis 1/7/7+/9/Pro)
  - **Compx / CX52850** 1K–8K мыши (ATK, VXE, Lamzu, MCHOSE, Scyrox и др.)
  - **Razer** (90-байтный беспроводной HID-протокол)
  - **Corsair & HyperX** (беспроводные гарнитуры VOID, Virtuoso, HS, Cloud Flight / II / Alpha)
  - **Sony PlayStation** (DualSense, DualSense Edge, DualShock 4)
  - **Стандартный USB HID Battery** (`Usage Page 0x85 / 0x84 / 0x06`, Feature и Input репорты)
- **Windows (`providers-windows`):**
  - Bluetooth PnP (`DEVPKEY_BLUETOOTH_BATTERY`)
  - BLE GATT Battery Service (`0x180F` / `0x2A19`)
  - **Геймпады `Windows.Gaming.Input` и `XInput`** (беспроводные, проводные и через 2.4 ГГц донгл)
- **Linux (`providers-linux`):**
  - `UPower`, `sysfs` (`/sys/class/power_supply`), `BlueZ`

---

## Полезные флаги

Скрипты `windows/WattPeek.bat` и `linux/start.sh` пробрасывают аргументы в приложение:

- `--tray` — тихий запуск сразу в системный трей (используется автозапуском)
- `--diag` — разовый опрос устройств и вывод JSON-диагностики (`VID/PID`, `UsagePage`, статусы провайдеров) в терминал

---

## Интерфейс и диагностика

- Единый HUD **2×2 Ring Tiles** с круговыми индикаторами заряда вмещает до 6 устройств без прокрутки (а для 7+ устройств работает плавная прокрутка), также в «Режиме разработчика» доступны **10 цветовых тем**.
- Переключайтесь в **плавающий мини-бар** из заголовка окна — полупрозрачную клик-сквозь панель поверх всех окон (безопасную для игр) с **6 пресетами привязки к экрану** (`↖ ↑ ↗` / `↙ ↓ ↘`) и **свободным ручным перетаскиванием** в **Настройках** (клик по иконке WattPeek в трее возвращает полный HUD).
- В **Настройках** можно выбрать язык интерфейса (**English / Русский**).
- Если ваш 2.4 ГГц донгл или геймпад пока не поддерживается, откройте **Режим разработчика → Диагностика устройств (эксп.)** или запустите `wattpeek --diag`, чтобы посмотреть `VID/PID` и скопировать отчёт.
