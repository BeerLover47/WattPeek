**English** | [Русский](README.ru.md)

<div align="center">

<img src="apps/wattpeek/assets/icon.png" width="84" alt="WattPeek logo" />

<h1>WattPeek</h1>

<p>Lightweight cross-platform battery monitor for wireless &amp; USB peripherals — no bloated Logitech G HUB, Razer Synapse, or SteelSeries GG required.</p>

<p>
  <a href="https://github.com/BeerLover47/WattPeek/releases"><img src="https://img.shields.io/github/v/release/BeerLover47/WattPeek?include_prereleases&style=flat-square&color=10b981" alt="Latest Release" /></a>
  <a href="https://github.com/BeerLover47/WattPeek/releases"><img src="https://img.shields.io/github/downloads/BeerLover47/WattPeek/total?style=flat-square&color=3b82f6" alt="Downloads" /></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20%7C%20Ubuntu%20Linux-6366f1?style=flat-square" alt="Platforms: Windows 10/11 | Ubuntu Linux" />
  <img src="https://img.shields.io/badge/built%20with-Rust-f97316?style=flat-square" alt="Built with Rust" />
  <a href="LICENSE"><img src="https://img.shields.io/github/license/BeerLover47/WattPeek?style=flat-square" alt="License" /></a>
</p>

<p>
  <strong><a href="https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.zip">⬇ Download for Windows (<code>WattPeek.zip</code>)</a></strong>
  &nbsp;·&nbsp;
  <strong><a href="https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.deb">⬇ Download for Ubuntu (<code>WattPeek.deb</code>)</a></strong>
  &nbsp;·&nbsp;
  <strong><a href="https://github.com/BeerLover47/WattPeek/releases">All Releases</a></strong>
</p>

</div>

---

<div align="center">

<p><strong>Taskbar Battery Widget (Windows)</strong></p>
<img src="docs/preview-taskbar.png" alt="WattPeek Taskbar Widget" />

<br /><br />

<p><strong>Gaming Overlay (Click-Through, Windows)</strong></p>
<img src="docs/preview-overlay.png" width="460" alt="WattPeek Gaming Overlay" />

<br /><br />

<p><strong>2×2 Ring Tiles HUD (Windows &amp; Linux)</strong></p>
<img src="docs/preview-hud-en.png" width="340" alt="WattPeek 2x2 HUD" />

</div>

---

## Key Features

- **Windows Taskbar Widget & Theme-Synced Tray** — native transparent widget next to the system tray (`Left` / `Near tray` / `Custom` + direct mouse drag), auto-adapts to dark/light taskbar, hides in fullscreen games, and syncs the Windows tray menu dark/light theme with WattPeek.
- **Compact Click-Through Gaming Overlay (Windows)** — slim `30px` auto-fit Mini-Bar strip that passes mouse clicks straight through; toggle and pick any of the 6 screen anchors (`↖ ↑ ↗` / `↙ ↓ ↘`) or `Move manually` directly from the header `▾` picker.
- **Resizable Adaptive HUD & UI Scale** — drag any edge or corner (`340–640 × 420–960`) with automatic 2/3-column tile switching (`>= 500px`), configurable UI scale (`100% / 110% / 125%`), smooth progress ring & charging animations, and 10 color themes in **Settings**.
- **24h / 7d Persisted Discharge History & Interactive Graph** — click any device tile to expand its persisted discharge chart (`history.json`, up to 7 days) with a `24h | 7d` toggle, hover readout (`% · time ago`), and active-discharge drain rate & runtime forecast.
- **Sleeping Devices (`Last Seen`) & Smart Alerts** — remembers sleeping peripherals for 24h (`Sleeping · 12m ago`), silent low-battery alerts, and one-shot "Charged to 100%" notifications.
- **Click-to-Record Global Hotkey (`Ctrl+Shift+B`), `--toggle` & `Esc` to Hide** — interactive key-pill recorder in **Settings** for the Windows system-wide hotkey, `wattpeek --toggle` for custom shortcuts on Linux/Wayland/GNOME, plus `Esc` to dismiss modals/settings or hide the HUD to the tray.
- **Automatic Update Check** — quietly checks GitHub Releases once a day in the background and shows a clickable update badge in the HUD footer (can be toggled in **Settings**).
- **Cross-Platform & Bilingual** — Windows 10/11 and Ubuntu/Debian Linux, with instant English / Русский switching in **Settings**.

<details>
<summary>🧭 Quick UI Guide — where everything lives</summary>

- **Header**: drag anywhere on the top bar to move the HUD; icons left-to-right: **Refresh**, **Mini-Bar** + `▾` corner picker (Windows), **Settings**, **Close / Minimize**.
- **Device tiles**: left-click a tile to expand/collapse the `24h / 7d` discharge graph (hover the chart for exact `%` and time); right-click a tile to hide the device.
- **Settings**: Language, **UI scale** (`100% / 110% / 125%`) + **Reset window size**, 10 **Interface themes**, Notifications & Sleeping devices, Taskbar widget (Windows), Global Hotkey (click the pill to record) & Updates, and **Advanced** (Demo mode, autostart, alert threshold, fast polling, diagnostics).

</details>

---

## Supported Devices & Protocols

| Brand / Protocol | Examples / Details |
| :--- | :--- |
| **Logitech HID++** | `1.0` / `2.0` receivers and devices (Unifying, Bolt, Lightspeed) |
| **SteelSeries Arctis / Nova** | Nova 5 / 5X / 5P, Nova 7, Nova Pro, Arctis 1 / 7 / 7+ / 9 / Pro |
| **Compx / CX52850** | 1K–8K wireless peripherals (ATK, VXE, Lamzu, MCHOSE, Scyrox mice; AULA F75 keyboards, etc.) |
| **LAMZU (Aurora `0x373E`)** | Maya X & 8K Dongle, Maya, Thorn, Atlantis, and other Aurora-firmware models |
| **Razer** | 90-byte wireless HID battery protocol |
| **Corsair & HyperX** | Wireless headsets (VOID, Virtuoso, HS, Cloud Flight / II / Alpha) |
| **Sony PlayStation** | DualSense, DualSense Edge, DualShock 4 |
| **Generic USB HID Battery** | `Usage Page 0x85 / 0x84 / 0x06` (Feature & Input reports) |
| **Windows Native** | Bluetooth PnP (`DEVPKEY_BLUETOOTH_BATTERY`), BLE GATT (`0x180F` / `0x2A19`), `XInput` & `Windows.Gaming.Input` gamepads |
| **Linux Native** | `UPower`, `sysfs` (`/sys/class/power_supply`), and `BlueZ` |

> [!NOTE]
> Some wireless models do not report battery telemetry over their 2.4 GHz dongle even to their own official software (for example, *8BitDo Ultimate 2C* in 2.4 GHz mode or *Razer Barracuda X 2021*), so no PC app can read their percentage over 2.4 GHz. Switching to Bluetooth mode often enables battery reporting if supported by the device.

---

## Installation

- **Windows:** download **[WattPeek.zip](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.zip)**, extract, and run `WattPeek.exe`.
- **Ubuntu / Debian:** download **[WattPeek.deb](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.deb)** and install (includes app menu entry, icon, and `udev` rules for rootless USB dongle access):
  ```bash
  sudo apt install ./WattPeek.deb
  ```
  Or grab the portable archive **[WattPeek-linux-x64.tar.gz](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek-linux-x64.tar.gz)**.

---

<details>
<summary>For Developers: Building from Source &amp; CLI Flags</summary>

### Building from Source

#### Windows

**Requirements:**
- [Rust](https://rustup.rs/) (`cargo`, stable toolchain)
- MSVC Build Tools (via Visual Studio Installer with the *Desktop development with C++* workload)

**Run:**
1. Clone the repository:
   ```powershell
   git clone https://github.com/BeerLover47/WattPeek.git
   cd WattPeek
   ```
2. Run **`windows\WattPeek.bat`** (double-click or from a terminal):
   ```powershell
   .\windows\WattPeek.bat
   ```
   On the first run, the script builds `target\release\wattpeek.exe` and launches the app without a console window. Subsequent runs launch the compiled binary directly.

#### Ubuntu (Linux)

**Requirements:**
- [Rust](https://rustup.rs/) (`cargo`, stable toolchain)

**Run:**
1. Clone the repository and make the launcher executable (one-time setup):
   ```bash
   git clone https://github.com/BeerLover47/WattPeek.git
   cd WattPeek
   chmod +x linux/start.sh
   ```
2. Launch WattPeek:
   ```bash
   ./linux/start.sh
   ```
   On the first run, the script builds `target/release/wattpeek` and starts the app in the background.

**Rootless USB Dongle Access & Desktop Entry (Optional):**
```bash
sudo cp linux/60-wattpeek-hid.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger
```
Install into the application menu:
```bash
mkdir -p ~/.local/bin ~/.local/share/applications ~/.local/share/icons/hicolor/256x256/apps
cp target/release/wattpeek ~/.local/bin/wattpeek
cp apps/wattpeek/assets/icon.png ~/.local/share/icons/hicolor/256x256/apps/wattpeek.png
cp linux/wattpeek.desktop ~/.local/share/applications/wattpeek.desktop
```

### CLI Flags (`--tray`, `--toggle`, `--diag`) &amp; Diagnostics

Both `windows/WattPeek.bat` and `linux/start.sh` forward command-line arguments directly to the binary:

- `--tray` — silent startup straight into the system tray (used by autostart)
- `--toggle` — toggles the HUD window open/hidden (handy for custom keyboard shortcuts on Ubuntu/Wayland/GNOME)
- `--diag` — one-shot device poll printing JSON diagnostics (`VID/PID`, `UsagePage`, provider status) to the terminal

If your 2.4 GHz dongle or gamepad is not yet supported, open **Settings → Advanced → Device diagnostics (exp.)** in the app or run `wattpeek --diag` to inspect `VID/PID` details and copy a diagnostic report.

</details>
