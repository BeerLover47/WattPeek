**English** | [Русский](README.ru.md)

# WattPeek `0.1.7 Beta`

Cross-platform battery monitor for wireless and USB devices (headsets, TWS earbuds, mice, keyboards, gamepads) written in Rust for **Windows** and **Ubuntu (Linux)**.

## Features

- **2×2 Ring Tiles HUD** — circular progress rings fitting up to 6 devices cleanly without scrolling (and smooth scrolling for 7+ devices).
- **Gaming Overlay (Windows)** — semi-transparent, click-through always-on-top mini-bar with 6 screen anchor presets (`↖ ↑ ↗` / `↙ ↓ ↘`) and free manual drag in **Settings** (click WattPeek in the system tray to restore the full HUD).
- **Taskbar Battery Widget (Windows)** — native transparent widget docked directly on the taskbar next to the system tray showing live device icons and percentages (click to toggle HUD).
- **Dynamic System Tray & Quick Menu** — live battery status icon and quick access to devices, overlay toggle, and settings.
- **Silent Low & Full-Battery Alerts** — unobtrusive notifications when a device runs low or finishes charging to 100%.
- **Sleeping Devices (`Last Seen`)** — caches inactive wireless devices for 24 hours so you can still check their last known battery level.
- **English / Russian UI** — switchable anytime in **Settings**.
- **10 Color Themes** — available in **Developer Mode**.

## Download

Download the latest build for your operating system (or browse all **[Releases](https://github.com/BeerLover47/WattPeek/releases)**):

- **Windows:** [WattPeek.zip](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.zip) — extract and run `WattPeek.exe`.
- **Ubuntu / Debian:**
  - [WattPeek.deb](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.deb) — one-command installation (installs the app, menu shortcut, icon, and `udev` rules for USB dongles):
    ```bash
    sudo apt install ./WattPeek.deb
    ```
  - or the portable archive [WattPeek-linux-x64.tar.gz](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek-linux-x64.tar.gz).

## Supported Devices

- **USB dongles & wired HID:**
  - **Logitech HID++ 1.0 / 2.0** (Unifying, Bolt, Lightspeed)
  - **SteelSeries Arctis / Arctis Nova** (Nova 5/5X/5P, Nova 7, Nova Pro, Arctis 1/7/7+/9/Pro)
  - **Compx / CX52850** 1K–8K mice (ATK, VXE, Lamzu, MCHOSE, Scyrox, etc.)
  - **Razer** (90-byte wireless HID protocol)
  - **Corsair & HyperX** (wireless headsets: VOID, Virtuoso, HS, Cloud Flight / II / Alpha)
  - **Sony PlayStation** (DualSense, DualSense Edge, DualShock 4)
  - **Generic USB HID Battery** (`Usage Page 0x85 / 0x84 / 0x06`, Feature and Input reports)
- **Windows:** Bluetooth PnP (`DEVPKEY_BLUETOOTH_BATTERY`), BLE GATT Battery Service (`0x180F` / `0x2A19`), and **`Windows.Gaming.Input` & `XInput` gamepads** (wireless, wired, and 2.4 GHz dongle controllers)
- **Linux:** `UPower`, `sysfs` (`/sys/class/power_supply`), and `BlueZ`

---

<details>
<summary><strong>For Developers: Building from Source, CLI Flags &amp; Diagnostics</strong></summary>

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

### CLI Flags (`--tray`, `--diag`) & Diagnostics

Both `windows/WattPeek.bat` and `linux/start.sh` forward command-line arguments directly to the binary:

- `--tray` — silent startup straight into the system tray (used by autostart)
- `--diag` — one-shot device poll printing JSON diagnostics (`VID/PID`, `UsagePage`, provider status) to the terminal

If your 2.4 GHz dongle or gamepad is not yet supported, open **Developer Mode → Device Diagnostics (Exp.)** in the app or run `wattpeek --diag` to inspect `VID/PID` details and copy a diagnostic report.

</details>
