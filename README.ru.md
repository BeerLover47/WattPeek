[English](README.md) | **Русский**

<div align="center">

<img src="apps/wattpeek/assets/icon.png" width="84" alt="Логотип WattPeek" />

<h1>WattPeek</h1>

<p>Лёгкий кроссплатформенный монитор заряда беспроводных и USB-устройств — без тяжёлых Logitech G HUB, Razer Synapse и SteelSeries GG.</p>

<p>
  <a href="https://github.com/BeerLover47/WattPeek/releases"><img src="https://img.shields.io/github/v/release/BeerLover47/WattPeek?include_prereleases&style=flat-square&color=10b981" alt="Последний релиз" /></a>
  <a href="https://github.com/BeerLover47/WattPeek/releases"><img src="https://img.shields.io/github/downloads/BeerLover47/WattPeek/total?style=flat-square&color=3b82f6" alt="Загрузки" /></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20%7C%20Ubuntu%20Linux-6366f1?style=flat-square" alt="Платформы: Windows 10/11 | Ubuntu Linux" />
  <img src="https://img.shields.io/badge/built%20with-Rust-f97316?style=flat-square" alt="Написано на Rust" />
  <a href="LICENSE"><img src="https://img.shields.io/github/license/BeerLover47/WattPeek?style=flat-square" alt="Лицензия" /></a>
</p>

<p>
  <strong><a href="https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.zip">⬇ Скачать для Windows (<code>WattPeek.zip</code>)</a></strong>
  &nbsp;·&nbsp;
  <strong><a href="https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.deb">⬇ Скачать для Ubuntu (<code>WattPeek.deb</code>)</a></strong>
  &nbsp;·&nbsp;
  <strong><a href="https://github.com/BeerLover47/WattPeek/releases">Все релизы</a></strong>
</p>

</div>

---

<div align="center">

<p><strong>Виджет батареи на панели задач (Windows)</strong></p>
<img src="docs/preview-taskbar.png" alt="Виджет WattPeek на панели задач" />

<br /><br />

<p><strong>Игровой оверлей (пропускает клики, Windows)</strong></p>
<img src="docs/preview-overlay.png" alt="Игровой оверлей WattPeek" />

<br /><br />

<p><strong>HUD «2×2 Ring Tiles» (Windows и Linux)</strong></p>
<img src="docs/preview-hud.png" width="340" alt="HUD WattPeek 2x2" />

</div>

---

## Возможности

- **Виджет на панели задач (Windows)** — нативный прозрачный виджет рядом с системным треем (`Слева` / `У трея` / `Своя позиция` + перетаскивание мышью), автоматически подстраивается под светлую/тёмную тему и скрывается в полноэкранных играх.
- **Игровой оверлей (Windows)** — полупрозрачная панель поверх всех окон, которая пропускает клики мыши насквозь; 6 пресетов привязки к экрану (`↖ ↑ ↗` / `↙ ↓ ↘`) и ручное перетаскивание.
- **HUD «2×2 Ring Tiles»** — выразительные круговые индикаторы с плавной анимацией заполнения и пульсацией при зарядке, до 6 устройств без прокрутки (плавный скролл для 7+) и 10 цветовых тем в Режиме разработчика.
- **График разряда и прогноз времени работы** — нажмите на плитку любого устройства, чтобы развернуть спарклайн разряда за сессию и оценку оставшегося времени работы (включая синтетическую историю в Демо-режиме).
- **Спящие устройства (`Last Seen`) и умные уведомления** — запоминает уснувшую периферию на 24 часа (`Спит · 12м назад`), тихо предупреждает о низком заряде и присылает однократное уведомление при зарядке до 100%.
- **Глобальная горячая клавиша (`Ctrl+Shift+B`), `--toggle` и скрытие по `Esc`** — настраиваемый системный хоткей `Ctrl+Shift+B` на Windows (редактируется в **Настройках**) и флаг `wattpeek --toggle` для системных шорткатов на Linux/Wayland/GNOME, а также `Esc` для закрытия модальных окон/настроек или скрытия HUD в трей.
- **Автопроверка обновлений** — раз в день незаметно проверяет GitHub Releases в фоне и показывает кликабельный значок обновления в нижней панели HUD (можно отключить в **Настройках**).
- **Кроссплатформенность и два языка** — Windows 10/11 и Ubuntu/Debian Linux, мгновенное переключение English / Русский в **Настройках**.

---

## Поддерживаемые устройства и протоколы

| Бренд / Протокол | Примеры / Детали |
| :--- | :--- |
| **Logitech HID++** | Приёмники и устройства `1.0` / `2.0` (Unifying, Bolt, Lightspeed) |
| **SteelSeries Arctis / Nova** | Nova 5 / 5X / 5P, Nova 7, Nova Pro, Arctis 1 / 7 / 7+ / 9 / Pro |
| **Compx / CX52850** | Беспроводная периферия 1K–8K (мыши ATK, VXE, Lamzu, MCHOSE, Scyrox; клавиатуры AULA F75 и др.) |
| **LAMZU (Aurora `0x373E`)** | Maya X и 8K Dongle, Maya, Thorn, Atlantis и другие модели на прошивке Aurora |
| **Razer** | 90-байтный беспроводной HID-протокол |
| **Corsair и HyperX** | Беспроводные гарнитуры (VOID, Virtuoso, HS, Cloud Flight / II / Alpha) |
| **Sony PlayStation** | DualSense, DualSense Edge, DualShock 4 |
| **Стандартный USB HID Battery** | `Usage Page 0x85 / 0x84 / 0x06` (Feature и Input репорты) |
| **Windows Native** | Bluetooth PnP (`DEVPKEY_BLUETOOTH_BATTERY`), BLE GATT (`0x180F` / `0x2A19`), геймпады `XInput` и `Windows.Gaming.Input` |
| **Linux Native** | `UPower`, `sysfs` (`/sys/class/power_supply`) и `BlueZ` |

> [!NOTE]
> Некоторые беспроводные модели вообще не передают телеметрию заряда через донгл 2.4 ГГц даже в собственном официальном ПО (например, *8BitDo Ultimate 2C* в режиме 2.4 ГГц или *Razer Barracuda X 2021*), поэтому ни одно приложение на ПК не сможет прочитать процент заряда по 2.4 ГГц. Переключение в режим Bluetooth часто позволяет отображать заряд, если устройство это поддерживает.

---

## Установка

- **Windows:** скачайте **[WattPeek.zip](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.zip)**, распакуйте архив и запустите `WattPeek.exe`.
- **Ubuntu / Debian:** скачайте **[WattPeek.deb](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.deb)** и установите пакет (сразу добавляет ярлык в меню, иконку и `udev`-правила для доступа к USB-донглам без `root`):
  ```bash
  sudo apt install ./WattPeek.deb
  ```
  Либо используйте переносимый архив **[WattPeek-linux-x64.tar.gz](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek-linux-x64.tar.gz)**.

---

<details>
<summary>Для разработчиков: сборка из исходников и флаги CLI</summary>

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

### Флаги CLI (`--tray`, `--toggle`, `--diag`) и диагностика

Скрипты `windows/WattPeek.bat` и `linux/start.sh` пробрасывают аргументы в приложение:

- `--tray` — тихий запуск сразу в системный трей (используется автозапуском)
- `--toggle` — переключает окно HUD (открыть/скрыть), удобно для назначения системной горячей клавиши в Ubuntu/Wayland/GNOME
- `--diag` — разовый опрос устройств и вывод JSON-диагностики (`VID/PID`, `UsagePage`, статусы провайдеров) в терминал

Если ваш 2.4 ГГц донгл или геймпад пока не поддерживается, откройте **Режим разработчика → Диагностика устройств (эксп.)** или запустите `wattpeek --diag`, чтобы посмотреть `VID/PID` и скопировать отчёт.

</details>
