<div align="center">

<p align="center">
  <a href="#wattpeek"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/lang/en-active-dark.svg"><img src="docs/lang/en-active-light.svg" alt="English" height="28"></picture></a>
  <a href="README.ru.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/lang/ru-inactive-dark.svg"><img src="docs/lang/ru-inactive-light.svg" alt="Русский" height="28"></picture></a>
</p>

<img src="docs/logo-raiju.png" width="96" alt="WattPeek Raiju logo">

<h1 id="wattpeek">WattPeek</h1>

<p>Lightweight cross-platform battery monitor for wireless and USB peripherals — without G HUB, Synapse, or SteelSeries GG.</p>

<p>
  <a href="https://github.com/BeerLover47/WattPeek/releases"><img src="https://img.shields.io/github/v/release/BeerLover47/WattPeek?style=flat-square&color=0d9488" alt="Latest release"></a>
  <a href="https://github.com/BeerLover47/WattPeek/releases"><img src="https://img.shields.io/github/downloads/BeerLover47/WattPeek/total?style=flat-square&color=3b82f6" alt="Total downloads"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-brightgreen.svg?style=flat-square" alt="MIT License"></a>
</p>

<p>
  <strong><a href="https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek-Setup.exe">Download for Windows (<code>WattPeek-Setup.exe</code>)</a></strong>
  &nbsp;·&nbsp;
  <strong><a href="https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.zip">Portable (<code>WattPeek.zip</code>)</a></strong>
  &nbsp;·&nbsp;
  <strong><a href="https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.deb">Ubuntu / Debian (<code>WattPeek.deb</code>)</a></strong>
  &nbsp;·&nbsp;
  <strong><a href="https://github.com/BeerLover47/WattPeek/releases">All Releases</a></strong>
</p>

</div>

> [!TIP]
> **Device missing or not showing up?** Open **Settings → Advanced → Diagnostics → Request device** — it copies your probe report and opens a pre-filled GitHub form.

<div align="center">

<p><strong>Taskbar widget (Windows)</strong></p>
<img src="docs/preview-taskbar.png" width="648" alt="WattPeek battery widget on the Windows taskbar">

<br><br>

<p><strong>Gaming overlay (Windows)</strong></p>
<img src="docs/preview-overlay.png" width="400" alt="WattPeek gaming overlay">

<br><br>

<p><strong>System tray menu (Windows)</strong></p>
<img src="docs/preview-tray-en.png" width="292" alt="WattPeek themed Windows system tray menu">

<br><br>

<p><strong>Resizable HUD (Windows &amp; Linux)</strong></p>
<img src="docs/preview-hud-en.png" width="340" alt="WattPeek resizable ring-tile HUD">

</div>

## What it does

- **Taskbar widget & gaming overlay (Windows)** — transparent battery strip on the taskbar (on primary, secondary, or all monitors) plus a compact overlay over games with corner presets or drag placement.
- **Resizable HUD & themes** — drag any edge or corner to resize the grid, adjust UI scale, and choose Auto (System) or 10 color themes.
- **24h / 7d discharge graph & quick controls** — click any device tile to view battery history, hover for exact readings, and see estimated remaining battery life; right-click to rename, change device type, toggle taskbar/mini-bar visibility, or hide.
- **Smart tray & notifications** — themed right-click tray menu with live battery bars, Raiju icon turns green while charging and crimson when an active device runs low, keeps track of sleeping devices, and alerts on low battery or full charge.
- **Global hotkey & 1-click updates** — toggle the HUD with `Ctrl+Shift+B` (customizable on Windows) or hide with `Esc`, and update Windows builds in one click from Settings.

> [!NOTE]
> The gaming overlay works in **Windowed** and **Borderless Fullscreen** modes. In **Exclusive Fullscreen**, Windows hides desktop overlays.

## Supported devices

| Protocol / Brand | Examples |
| --- | --- |
| Bluetooth / BLE GATT | AirPods, Bose, Sony WH/WF, Keychron, Surface Pen, standard BLE peripherals |
| Logitech HID++ | G Pro X Superlight 1/2, G305, MX Master, Bolt and Lightspeed receivers |
| Razer HID | Viper, DeathAdder, Basilisk, Barracuda X (2.4 GHz and USB) |
| SteelSeries HID | Arctis Nova 5 / 7 / Pro, Classic Arctis |
| LAMZU Aurora & CompX | LAMZU Maya X / Thorn / Atlantis (8K dongle), CompX 2.4G mice and keyboards (AULA F75) |
| Rongyuan & SONiX 2.4G | AJAZZ (AJ159 / AJ179 / AK820 / AK980), Attack Shark, Akko, MonsGeek, Type 84 Magnetic Pro, AULA F87/F108 |
| Corsair, HyperX & gamepads | Corsair Void / Bragi, HyperX Cloud Flight / II / Alpha, Xbox (XInput / GIP), DualSense / DS4 |

> [!NOTE]
> **Gamepads**: Most third-party gamepads (8BitDo, Flydigi, GameSir, etc.) do not expose battery level to Windows and are unfortunately not supported. Xbox controllers (XInput / GIP) report coarse steps (~100 / 70 / 40 / 10%), and DualSense / DS4 report in 10% steps. Wired controllers without a battery do not display a percentage.

## Installation

- **Windows (WinGet)**:
  ```powershell
  winget install BeerLover47.WattPeek
  ```
- **Windows (Installer)**: download and run [`WattPeek-Setup.exe`](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek-Setup.exe) — installs for your user without admin rights, adds a Start Menu shortcut, and uninstalls cleanly.
- **Windows (Portable)**: download [`WattPeek.zip`](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.zip), extract, and run `WattPeek.exe`.
- **Ubuntu / Debian**: download [`WattPeek.deb`](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.deb) and install (includes desktop shortcut, icons, and USB permissions):
  ```bash
  sudo apt install ./WattPeek.deb
  ```

<details>
<summary>Linux portable, CLI flags &amp; build from source</summary>

**Portable Linux archive** ([`WattPeek-linux-x64.tar.gz`](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek-linux-x64.tar.gz)): extract and run `./start.sh`. If USB dongles need non-root access to `/dev/hidraw*`, install [60-wattpeek-hid.rules](linux/60-wattpeek-hid.rules):

```bash
sudo cp 60-wattpeek-hid.rules /etc/udev/rules.d/ && sudo udevadm control --reload-rules && sudo udevadm trigger
```

**CLI flags**: `--tray` (start in tray), `--toggle` (toggle HUD of running daemon — useful for Linux / Wayland shortcuts), `--status` (JSON battery summary), `--waybar` (Waybar custom-module JSON), `--polybar` (compact bar text), `--diag` (print JSON diagnostics once), `--test-notify` (send a test notification).

**Build & test from source** (Rust edition 2021):

```bash
git clone https://github.com/BeerLover47/WattPeek.git
cd WattPeek
cargo build --release -p wattpeek
cargo test --workspace
```

</details>

[Changelog](CHANGELOG.md) · [История изменений (RU)](CHANGELOG.ru.md) · [Privacy Policy](PRIVACY.md) · [MIT License](LICENSE)
