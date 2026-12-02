# Changelog

All notable changes to WattPeek will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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

[Unreleased]: https://github.com/BeerLover47/WattPeek/compare/v0.1.4-beta...HEAD
[v0.1.4-beta]: https://github.com/BeerLover47/WattPeek/compare/v0.1.31-beta...v0.1.4-beta
[v0.1.31-beta]: https://github.com/BeerLover47/WattPeek/compare/v0.1.3-beta...v0.1.31-beta
[v0.1.3-beta]: https://github.com/BeerLover47/WattPeek/compare/v0.1.2-beta...v0.1.3-beta
[v0.1.2-beta]: https://github.com/BeerLover47/WattPeek/compare/v0.1.1-beta...v0.1.2-beta
[v0.1.1-beta]: https://github.com/BeerLover47/WattPeek/compare/v0.1.0-beta...v0.1.1-beta
[v0.1.0-beta]: https://github.com/BeerLover47/WattPeek/releases/tag/v0.1.0-beta
