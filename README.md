🇬🇧 **English** | [🇷🇺 Русский](README.ru.md)

# WattPeek `0.1.5 Beta`

Cross-platform battery monitor for wireless and USB devices (headsets, TWS earbuds, mice, keyboards, gamepads) written in Rust for **Windows** and **Ubuntu (Linux)**.

---

## Download Prebuilt Binaries (No Rust Required)

Visit **[Releases](https://github.com/BeerLover47/WattPeek/releases)** and download the package for your operating system:

- **Windows:** `WattPeek-windows-x64.zip` — extract the archive and run `WattPeek.exe` (Rust and Visual C++ Redistributable are not required).
- **Ubuntu / Debian:**
  - `wattpeek_0.1.5-beta_amd64.deb` — one-command installation (installs the application, app menu shortcut, icon, and `udev` rules for USB dongles):
    ```bash
    sudo apt install ./wattpeek_*.deb
    ```
  - or the portable archive `WattPeek-linux-x64.tar.gz`.

---

## Repository Layout

- `windows/` — quick launch script for Windows ([`WattPeek.bat`](windows/WattPeek.bat))
- `linux/` — launcher and Linux desktop integration ([`start.sh`](linux/start.sh), `udev` rules, and `.desktop` entry)
- `apps/wattpeek/` — UI (2×2 Ring Tiles HUD, semi-transparent click-through Floating Mini-Bar, 10 color themes, English / Russian localization), system tray, and background daemon
- `crates/` — core engine and device providers (`core`, `providers-hid`, `providers-windows`, `providers-linux`)

---

## Building from Source

### Windows

#### Requirements
- [Rust](https://rustup.rs/) (`cargo`, stable toolchain)
- MSVC Build Tools (via Visual Studio Installer with the *Desktop development with C++* workload)

#### Run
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

### Ubuntu (Linux)

#### Requirements
- [Rust](https://rustup.rs/) (`cargo`, stable toolchain)

#### Run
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

#### Rootless USB Dongle Access & Desktop Entry (Optional)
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

---

## Supported Devices & Protocols

- **USB dongles & wired HID (`providers-hid`):**
  - **Logitech HID++ 1.0 / 2.0** (Unifying, Bolt, Lightspeed)
  - **SteelSeries Arctis / Arctis Nova** (Nova 5/5X/5P, Nova 7, Nova Pro, Arctis 1/7/7+/9/Pro)
  - **Compx / CX52850** 1K–8K mice (ATK, VXE, Lamzu, MCHOSE, Scyrox, etc.)
  - **Razer** (90-byte wireless HID protocol)
  - **Corsair & HyperX** (wireless headsets: VOID, Virtuoso, HS, Cloud Flight / II / Alpha)
  - **Sony PlayStation** (DualSense, DualSense Edge, DualShock 4)
  - **Generic USB HID Battery** (`Usage Page 0x85 / 0x84 / 0x06`, Feature and Input reports)
- **Windows (`providers-windows`):**
  - Bluetooth PnP (`DEVPKEY_BLUETOOTH_BATTERY`)
  - BLE GATT Battery Service (`0x180F` / `0x2A19`)
  - **`Windows.Gaming.Input` & `XInput` gamepads** (wireless, wired, and 2.4 GHz dongle controllers)
- **Linux (`providers-linux`):**
  - `UPower`, `sysfs` (`/sys/class/power_supply`), `BlueZ`

---

## Useful CLI Flags

Both `windows/WattPeek.bat` and `linux/start.sh` forward command-line arguments directly to the binary:

- `--tray` — silent startup straight into the system tray (used by autostart)
- `--diag` — one-shot device poll printing JSON diagnostics (`VID/PID`, `UsagePage`, provider status) to the terminal

---

## UI Customization & Diagnostics

- Unified **2×2 Ring Tiles** HUD with circular progress rings, fitting up to 6 devices cleanly without scrolling (and smooth scrolling for 7+ devices), plus **10 color themes** in Developer Mode.
- Toggle the **Floating Mini-Bar** from the HUD header for a semi-transparent, click-through always-on-top battery strip with **6 screen anchor presets** (`↖ ↑ ↗` / `↙ ↓ ↘`) and **free manual drag** placement in **Settings** (click WattPeek in the system tray to restore the full HUD).
- Choose your preferred interface language (**English / Русский**) in **Settings**.
- If your 2.4 GHz dongle or gamepad is not yet supported, open **Developer Mode → Device Diagnostics (Exp.)** or run `wattpeek --diag` to inspect `VID/PID` details and copy a diagnostic report.
