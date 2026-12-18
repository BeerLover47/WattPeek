<div align="center">

<p align="center">
  <a href="#wattpeek"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/lang/en-active-dark.svg"><img src="docs/lang/en-active-light.svg" alt="English" height="28"></picture></a>
  <a href="README.ru.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/lang/ru-inactive-dark.svg"><img src="docs/lang/ru-inactive-light.svg" alt="Русский" height="28"></picture></a>
</p>

<img src="docs/logo-raiju.png" width="96" alt="WattPeek Raiju logo" />

<h1 id="wattpeek">WattPeek</h1>

<p>Lightweight cross-platform battery monitor for wireless &amp; USB peripherals — no bloated G HUB, Synapse, or SteelSeries GG.</p>

<p>
  <a href="https://github.com/BeerLover47/WattPeek/releases"><img src="https://img.shields.io/github/v/release/BeerLover47/WattPeek?include_prereleases&style=flat-square&color=0d9488" alt="Latest Release" /></a>
  <a href="https://github.com/BeerLover47/WattPeek/releases"><img src="https://img.shields.io/github/downloads/BeerLover47/WattPeek/total?style=flat-square&color=3b82f6" alt="Downloads" /></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20%7C%20Ubuntu%20Linux-6366f1?style=flat-square" alt="Platforms" />
  <img src="https://img.shields.io/badge/built%20with-Rust-f97316?style=flat-square" alt="Built with Rust" />
  <a href="LICENSE"><img src="https://img.shields.io/github/license/BeerLover47/WattPeek?style=flat-square" alt="License" /></a>
</p>

<p>
  <strong><a href="https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek-Setup.exe">⬇ Download Installer for Windows (<code>WattPeek-Setup.exe</code>)</a></strong>
  &nbsp;·&nbsp;
  <strong><a href="https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.zip">Portable (<code>WattPeek.zip</code>)</a></strong>
  &nbsp;·&nbsp;
  <strong><a href="https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.deb">Ubuntu (<code>WattPeek.deb</code>)</a></strong>
  &nbsp;·&nbsp;
  <strong><a href="https://github.com/BeerLover47/WattPeek/releases">All Releases</a></strong>
</p>

</div>

---

<div align="center">

<p><strong>Taskbar Battery Widget (Windows)</strong></p>
<img src="docs/preview-taskbar.png" alt="WattPeek Taskbar Widget" />

<br /><br />

<p><strong>Compact Gaming Overlay (Click-Through, Windows)</strong></p>
<img src="docs/preview-overlay.png" width="460" alt="WattPeek Gaming Overlay" />

<br /><br />

<p><strong>Resizable Ring Tiles HUD (Windows &amp; Linux)</strong></p>
<img src="docs/preview-hud-en.png" width="340" alt="WattPeek HUD" />

</div>

---

## Key Features

- **Windows Taskbar Widget & Gaming Overlay** — native transparent taskbar strip + `30px` click-through gaming overlay with a header corner picker (`↖ ↑ ↗` / `↙ ↓ ↘` / manual drag).
- **Resizable Ring Tiles HUD** — drag any edge or corner (`2` or `3` adaptive columns), UI scale (`100% / 110% / 125%`), and Auto (System) + 10 color themes directly in Settings.
- **24h / 7d Discharge Graph** — click any device tile for persisted 7-day history (`history.json`), hover readout (`% · time ago`), and active drain rate (`-%/h · ≈ X h`).
- **Smart Tray & Alerts** — Raiju tray icon turns crimson red when any active device drops low, native dark/light Windows tray menu, sleeping devices (`Last Seen`), and 100% charge alerts.
- **Global Hotkey & 1-Click Updates** — click-to-record Windows hotkey (`Ctrl+Shift+B`), `wattpeek --toggle` on Linux/Wayland, `Esc` to hide, and automatic 1-click GitHub Releases updates.

<details>
<summary>Quick UI Guide — where everything lives</summary>

- **Header**: drag anywhere on the top bar; buttons left-to-right: **Refresh**, **Mini-Bar** + corner picker `▾` (Windows), **Settings**, **Minimize / Close**.
- **Device tiles**: left-click toggles the `24h / 7d` discharge graph (hover for exact `%` and time); right-click hides a device.
- **Settings**: Language (`EN / RU`), UI Scale, 10 Color Themes, Launch on login, Notifications & Sleeping devices, Taskbar widget, Hotkey & Updates, and **Advanced** (Demo mode, alert threshold, fast polling, diagnostics + **Request device**).

</details>

---

## Supported Devices

| Protocol / Brand | Examples |
|---|---|
| **Bluetooth / BLE GATT** | AirPods, Bose, Sony WH/WF, Keychron, Surface Pen, generic BLE peripherals |
| **Logitech HID++** | G Pro X Superlight 1/2, G305, MX Master, Bolt / Lightspeed receivers |
| **Razer HID** | Viper, DeathAdder, Basilisk, Barracuda X (2.4GHz & USB) |
| **SteelSeries HID** | Arctis Nova 5 / 7 / Pro, Classic Arctis |
| **LAMZU Aurora & Compx** | LAMZU Maya X / Thorn / Atlantis (8K dongle), Compx 2.4G mice & keyboards (AULA F75) |
| **Rongyuan & SONiX 2.4G** | AJAZZ (AJ159 / AJ179 / AK820 / AK980), Attack Shark, Akko, MonsGeek, Type 84 Magnetic Pro, AULA F87/F108 |
| **Corsair, HyperX & Gamepads** | Corsair Void/Bragi, HyperX Cloud Flight/II/Alpha, Xbox (XInput/GIP), DualSense / DS4 |

Device missing? Open **Settings → Advanced → Diagnostics → Request device** — it copies your probe report and opens a pre-filled GitHub issue.

---

## Install

- **Windows (Installer)**: Download and run [`WattPeek-Setup.exe`](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek-Setup.exe) — installs per-user into `%LocalAppData%\Programs\WattPeek` (no admin required) with Start Menu shortcut & clean uninstall.
- **Windows (Portable)**: Download [`WattPeek.zip`](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.zip), extract, and run `WattPeek.exe`.
- **Ubuntu / Debian**: Download [`WattPeek.deb`](https://github.com/BeerLover47/WattPeek/releases/latest/download/WattPeek.deb) and run:
  ```bash
  sudo apt install ./WattPeek.deb
  ```

<details>
<summary>Build from source</summary>

```bash
git clone https://github.com/BeerLover47/WattPeek.git
cd WattPeek
cargo build --release -p wattpeek
```

</details>

---

[Changelog](CHANGELOG.md) · [История изменений (RU)](CHANGELOG.ru.md) · [Privacy Policy](PRIVACY.md) · [MIT License](LICENSE)
