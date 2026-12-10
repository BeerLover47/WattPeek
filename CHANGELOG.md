# Changelog

All notable changes to WattPeek will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [v0.2.0] - 2026-12-10

### Added
- **Global hotkey (`Ctrl+Shift+B`), `--toggle` CLI flag & `Esc` to hide** — configurable Windows system-wide hotkey (`Ctrl+Shift+B`, editable in Settings) plus the cross-platform `wattpeek --toggle` CLI flag to toggle the HUD open/hidden (convenient for binding custom system shortcuts on Linux/Wayland/GNOME), and `Esc` to dismiss modals/settings or hide the HUD to the tray.
- **Discharge sparkline & runtime forecast** — click any device tile to expand a session discharge sparkline with an estimated remaining runtime forecast (including synthetic history in Demo Mode).
- **Automatic GitHub update check** — quietly checks GitHub Releases once a day in the background and shows a clickable update badge in the HUD footer (can be toggled in Settings).
- **Linux packaging & HID polish** — added LAMZU Aurora (`0x373E`) to `linux/60-wattpeek-hid.rules`, added `udevadm trigger` to `.deb` `postinst`, fixed portable `linux/start.sh` to detect the bundled `./wattpeek` binary, added Linux `usage_page == 0` fallback for Razer Barracuda X, and cleaned up the Linux tray menu & settings.

### Removed
- **Device renaming** — removed custom device aliases (inline rename and context-menu entry); devices always show their detected name.
- **Battery % tray badge & pin-to-tray** — removed the legacy single-device tray percentage badge (`tray_show_percent`) and tile "Show in tray" pin action (superseded by the Windows Taskbar Widget and Linux StatusNotifier panel label).

## [v0.1.9] - 2026-12-07

### Added
- **App version in HUD footer** — displays the current build version (`v0.1.9`) cleanly in the bottom-right corner of the footer for easier bug reporting and screenshots.

### Changed
- **Linux system tray icon** — always renders the crisp symbolic device icon (headphones, earbuds, mouse, keyboard, gamepad) in the GNOME/StatusNotifier tray instead of replacing it with the small numeric badge, keeping percentages cleanly alongside via the tray label.
- **UI & tray modularization** — split monolithic `ui.rs` and `tray.rs` into clean submodules (`ui/{mod,theme,icons,widgets,hud,settings,overlay}.rs` and `tray/{mod,icons,linux,windows}.rs`).

### Fixed
- **Demo Mode sticky tiles** — toggling Demo Mode off now immediately clears `mock:*` devices in both the HUD and daemon (with stale-poll protection), and adds a 6-second per-provider timeout so slow or stalled D-Bus / HID probes can never block updates.

## [v0.1.8-beta] - 2026-12-05

### Added
- **LAMZU Aurora wireless & 8K dongle mice (`VID 0x373E`)** — added 64-byte HID battery driver supporting LAMZU Maya X (wired & 8K Dongle), Maya, Thorn, Atlantis, and other Aurora-firmware models.
- **Compx 2.4G wireless keyboards (`3554:FA09`, e.g. AULA F75)** — added 20-byte HID battery query (`Report ID 0x13`, command `0x4A`) with automatic fallback alongside Compx mice.

### Changed
- **Overlay screen-boundary clamping** — manually dragged Mini-Bar overlay now automatically stays inside the current monitor bounds across any resolution.
- **Expanded Demo Mode** — now showcases 6 devices covering all icon categories and battery ring states.

## [v0.1.7-beta] - 2026-12-05

### Added
- **Windows Taskbar Battery Widget** — native transparent widget docked directly on the Windows 10/11 taskbar to the left of the system tray chevron showing live device icons and percentages; auto-adapts to dark/light taskbar themes, auto-hides in fullscreen apps, clicks to toggle the HUD, and can be toggled in Settings.
- **Sleeping devices (`Last Seen` 24h cache)** — remembers recently seen wireless devices for up to 24 hours when they go to sleep (`Sleeping · 12m ago`), with a toggle in Settings.
- **"Charged to 100%" notification** — desktop alert when a charging device reaches 100% (with hysteresis to avoid repeated alerts), with a toggle in Settings.
- **Micro-animations** — smooth progress ring fill transitions and subtle charging pulse animations.

### Changed
- **Redesigned 2×2 Ring Tiles HUD & Overlay** — larger bold progress rings with tinted tracks, crisp filled white device icons, larger percentage typography, clean frameless header buttons, centered footer, and a cleaner single-border overlay.
- **Linux UI polish** — hides Windows-only click-through gaming overlay controls on Linux builds.
- **Simplified release artifact filenames** — Windows and Debian/Ubuntu packages now use permanent unversioned release names (`WattPeek.zip` and `WattPeek.deb`).

## [v0.1.5-beta] - 2026-12-03

### Added
- **Floating Mini-Bar (Always-on-Top click-through overlay)** — semi-transparent, click-through Always-on-Top overlay strip (`MousePassthrough`, safe for games — never captures mouse clicks) displaying per-device category icons and color-coded percentages separated by clean dividers, with 6 screen anchor presets (`↖ ↑ ↗` / `↙ ↓ ↘`) plus free manual drag placement (`Move manually` -> `✓` to lock custom coordinates) in Settings; click WattPeek in the system tray to restore the full HUD.

### Changed
- **Unified 2×2 Ring Tiles HUD** — replaced the 6 separate layout presets with a single unified **2×2 Ring Tiles** grid featuring circular progress rings around each device category icon, fitting up to 6 devices cleanly without scrolling (with smooth scroll for 7+ devices).
- **Dedicated Settings screen** — opening Settings now shows a clean standalone screen with a `← Back` / `← Назад` header button and `Esc` keyboard shortcut instead of stacking the device list below.

### Fixed
- **Smooth interpolated scrolling** — added `SmoothScrollState` to eliminate choppy mouse-wheel scrolling in Settings and the device list.

## [v0.1.4-beta] - 2026-12-03

### Added
- English / Russian UI localization with a language selector in Settings, plus bilingual documentation ([`README.md`](README.md) and [`README.ru.md`](README.ru.md)).
- `Windows.Gaming.Input` and honest `XInput` gamepad support on Windows, displaying wired and 2.4 GHz dongle controllers without reporting fabricated battery levels.
- HID gamepad diagnostics for inspecting controller `VID/PID` and report descriptors.
- Automated GitHub Release notes generation from `CHANGELOG.md` and git commit history.

### Changed
- Switched Windows release packaging to `WattPeek-windows-x64.zip` (containing `WattPeek.exe`, `README.md`, `README.ru.md`, and `LICENSE`) and included `README.ru.md` in `WattPeek-linux-x64.tar.gz`.

### Removed
- Removed the experimental voltage/source toggle from the UI and configuration.

## [v0.1.31-beta] - 2026-12-02

### Changed
- Enabled DX12 with WARP software fallback on Windows (`wgpu` renderer).
- Consolidated GitHub Actions CI triggers for release builds.

## [v0.1.3-beta] - 2026-12-02

### Changed
- Switched the Windows UI renderer to `wgpu` (DX12 / WARP).

## [v0.1.2-beta] - 2026-12-02

### Added
- Startup and panic logging for the HUD to `wattpeek.log`.

## [v0.1.1-beta] - 2026-12-02

### Fixed
- Centered the HUD window on startup across DPI scaling and multi-monitor setups.

## [v0.1.0-beta] - 2026-12-02

### Added
- Initial cross-platform beta release for **Windows** and **Ubuntu (Linux)**.
- Universal USB HID dongle & wired device providers (`providers-hid`): Logitech HID++ 1.0/2.0, SteelSeries Arctis/Nova, Compx/CX52850, Razer, Corsair & HyperX, Sony PlayStation, and Generic USB HID Battery.
- Native OS providers for Windows (Bluetooth PnP, BLE GATT, XInput) and Linux (`UPower`, `sysfs`, `BlueZ`).
- HUD with 5 layouts, 10 color themes, system tray integration, background daemon, and `--tray` / `--diag` CLI flags.
- Top-level launchers (`windows/WattPeek.bat`, `linux/start.sh`) and GitHub Actions release packaging (`.exe`, `.deb`, `.tar.gz`).

[Unreleased]: https://github.com/BeerLover47/WattPeek/compare/v0.2.0...HEAD
[v0.2.0]: https://github.com/BeerLover47/WattPeek/compare/v0.1.9...v0.2.0
[v0.1.9]: https://github.com/BeerLover47/WattPeek/compare/v0.1.8-beta...v0.1.9
[v0.1.8-beta]: https://github.com/BeerLover47/WattPeek/compare/v0.1.7-beta...v0.1.8-beta
[v0.1.7-beta]: https://github.com/BeerLover47/WattPeek/compare/v0.1.5-beta...v0.1.7-beta
[v0.1.5-beta]: https://github.com/BeerLover47/WattPeek/compare/v0.1.4-beta...v0.1.5-beta
[v0.1.4-beta]: https://github.com/BeerLover47/WattPeek/compare/v0.1.31-beta...v0.1.4-beta
[v0.1.31-beta]: https://github.com/BeerLover47/WattPeek/compare/v0.1.3-beta...v0.1.31-beta
[v0.1.3-beta]: https://github.com/BeerLover47/WattPeek/compare/v0.1.2-beta...v0.1.3-beta
[v0.1.2-beta]: https://github.com/BeerLover47/WattPeek/compare/v0.1.1-beta...v0.1.2-beta
[v0.1.1-beta]: https://github.com/BeerLover47/WattPeek/compare/v0.1.0-beta...v0.1.1-beta
[v0.1.0-beta]: https://github.com/BeerLover47/WattPeek/releases/tag/v0.1.0-beta
