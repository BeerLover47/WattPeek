# Changelog

All notable changes to WattPeek will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [v1.3.0] - 2026-12-29

### Added
- **Custom Native Win32 Tray Flyout** — replaced the default Windows tray right-click menu with a themed layered flyout (`tray/popup.rs`) featuring the Raiju logo, live device battery bars (with `sub_batteries` support and overflow count), crisp SDF action icons (`Open`/`Hide`, `Show/Hide mini-bar`, `Exit`), and a calm crimson **Exit** row.
- **Multi-Monitor Taskbar Widget Support (Windows)** — added a **Monitors** selector (`Primary`, `All`, `Extra`) supporting Windows 11 XAML secondary taskbars and negative-coordinate multi-monitor setups via a dedicated `WattPeekTaskbarController`.
- **Close-Window Behavior & Redesigned Modal** — added a **When closing window** setting (`Ask` / `Tray` / `Exit`, defaulting to `Ask`) alongside a cleaner left-aligned Fluent-style confirmation modal with a custom **Don't ask again** checkbox.

### Changed
- **Golos Text & Unified `ab_glyph` Text Rasterizer** — switched the entire app (HUD, taskbar widget, mini-bar overlay, and tray flyout) from `Liberation Sans` to embedded `Golos Text` (`Regular` + `SemiBold`, SIL OFL 1.1) and replaced GDI ClearType text rendering in native Win32 windows with pure-Rust `ab_glyph` (with an automatic GDI `Segoe UI` fallback for rare non-Latin/non-Cyrillic glyphs).
- **Cleaner Tray & Tooltip Copy** — removed the misleading **Refresh now** item from the Windows tray flyout, shortened the HUD toggle label to **Open** / **Hide**, removed redundant explanatory text from the close modal, and simplified the mini-bar header tooltip to **Show/Hide mini-bar**.
- **Non-Interactive Flyout Device Rows** — device rows in the Windows tray flyout are now static info rows, with the hand cursor restricted strictly to the three action buttons.

### Fixed
- **Crisp HiDPI Rendering (125%–200%+)** — embedded an explicit `PerMonitorV2` + `asInvoker` application manifest (`build.rs` + `wattpeek.manifest`), added premultiplied-alpha tray icon downscaling sized via `GetSystemMetricsForDpi(SM_CXSMICON, dpi)`, switched `window_dpi` to cached `GetDpiForMonitor`, and sharpened SDF icons and rings.
- **Taskbar Widget Flicker** — eliminated flicker during window focus changes and taskbar clicks by narrowing WinEvent hooks to `FOREGROUND` and `CAPTURESTART..=CAPTUREEND` and skipping z-order raises over fullscreen apps, menus, and the tray flyout.
- **Tray Flyout Alignment & Spacing** — aligned the header, device rows, and action labels onto a single vertical column with balanced divider padding, tighter row heights, and accurate `WM_SETCURSOR` hit-testing.

### Security
- **Win32, Manifest & Rendering Hardening** — pinned `shcore.dll` loads to `LOAD_LIBRARY_SEARCH_SYSTEM32` (CWE-427), added explicit `<trustInfo asInvoker>`, zeroed shared tray HWNDs before teardown, routed filtered `WM_SETTINGCHANGE` (`is_relevant_setting_change`) through `wnd_proc`, and added `NaN`, control-whitespace, UTF-16 surrogate-pair, and `saturating_add`/`checked_mul` bounds checks across text rendering and layout math.

## [v1.2.1] - 2026-12-23

### Added
- **Independent Native Win32 Mini-Bar Overlay & Toggle** — moved the Windows Mini-Bar overlay from the `eframe` HUD window into its own lightweight native Win32 layered window (`overlay_widget`), so it stays visible even while the HUD is open or minimized and uses no extra GPU process.
- **Mini-Bar Header Toggle & Popup Switch** — left-clicking the Mini-Bar header icon now toggles the overlay on/off (highlighted when active) without closing the HUD; the `▾` popup now includes a dedicated **Show mini-bar** switch above the 6 corner presets and **Move manually / Lock** flow (with an on-overlay `✓` button and multi-monitor drag support).

### Changed
- **Workspace Dead-Code & Dependency Cleanup** — removed ~550 lines of obsolete `eframe` mini-bar plumbing, simplified `LayoutStyle` (removing 7 constant flags and ~40 dead UI branches), tightened `providers-hid` module visibility and platform `#[cfg]` gates, and dropped unused dependencies/features (`tokio` in `providers-linux`, `Win32_Devices_HumanInterfaceDevice` in `providers-windows`, and `ureq`'s `json` feature).
- **Decoupled Tray & HUD Lifecycle** — tray menu "Show/Hide overlay" and "Show window / Hide to tray" now operate independently on Windows, and the Linux tray menu no longer misreports HUD state when `mini_mode` was previously saved.

### Security
- **Config & Overlay Win32 Hardening** — sanitized `mini_pos` against `NaN`/`Infinity` and out-of-range coordinates in `AppConfig::sanitized()`, enforced `RefCell`-safe Win32 `wnd_proc` ordering (no borrows held across `SetCapture`/`ReleaseCapture`/`SetWindowPos`/`ShowWindow`), aborted the overlay wake task cleanly before `DestroyWindow`, and verified GDI bounds (`1..=4096` + `checked_mul`).

## [v1.2.0] - 2026-12-21

### Added
- **4 Adaptive Windows Taskbar Widget Styles** — `Bars`, `Rings`, `Compact`, and `Minimal` modes adapting to horizontal, vertical, standard, and small Windows taskbars, supporting up to 8 devices with a `+N` overflow badge and a `Move` / `Lock` custom positioning flow clamped safely before the system tray.
- **Charging Tray State & Transparent Raiju Icons** — the Raiju icon now turns emerald green while any device is charging (joining cyan normal and crimson low-battery states), and app/HUD/tray icons now have transparent backgrounds so they blend cleanly on both light and dark themes.
- **Per-Device Customization Menu** — right-click any device card in the HUD to rename it, override its category icon, toggle visibility in the taskbar/mini-bar widgets, or hide the device.
- **Expanded Wireless Peripheral Support (~60+ devices)** — added HID battery protocols for SteelSeries (Arctis Nova / Prime / Aerox), Corsair (Bragi & Void headsets/mice), HyperX Cloud/Pulsefire, ASUS ROG, Airoha-based headsets (JBL, Jabra, Poly, Alienware, Fractal), and additional OEM 2.4G dongles and controllers.
- **Linux Enhancements** — GNOME global hotkey support (`gsettings`), CLI status output flags (`--status`, `--waybar`, `--polybar`), vendor-filtered `udev`/hidraw permission diagnostics, and 1-click verified `.deb` self-updates via `/usr/bin/pkexec`.

### Changed
- **Unified 3-Color Raiju Palette** — harmonized teal (normal), emerald green (charging), and crimson red (low) indicators across the tray, taskbar widget, mini-bar overlay, and HUD.
- **Settings & README Refresh** — split `Hotkey` and `Updates` into dedicated Settings sections with a one-click `wattpeek --toggle` Copy button, removed the `Left` taskbar preset (legacy configs auto-migrate to `Near tray`), refreshed README previews (2× Retina HUD/taskbar/overlay + 3-state Raiju header), and clarified gamepad battery limitations.
- **Modular App Architecture** — split the main `wattpeek` crate into focused `backend/`, `taskbar_widget/`, `ui/`, and `updater/` modules.

### Fixed
- **Linux Tray & Notifications** — fixed StatusNotifier tray startup races (`assume_sni_available` + exponential backoff retry) and added `wattpeek` icon and desktop-entry hints to Linux notifications.
- **Taskbar Orientation Flip** — prevented widget overlap/misalignment when switching quickly between horizontal and vertical Windows taskbars.

### Security
- **Win32 & Memory Safety** — enforced `SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)` and `LoadLibraryExW` with proper `FreeLibrary` (CWE-427), eliminated potential re-entrant `&mut` aliasing in `wnd_proc` via `RefCell`, and added GDI/RECT bounds checks.
- **IPC, Diagnostics & Linux Updater Hardening** — capped synchronous IPC line reads (`read_capped_line_sync`), redacted Bluetooth MAC addresses in diagnostic exports, hardened Linux `.deb` self-update with absolute paths (`/usr/bin/pkexec`, `/usr/bin/dpkg -i --`, `/bin/sh`), `!<arch>\n` magic verification, HTTPS redirect checks, and `SHA256SUMS.txt` validation, and removed `curl | sudo` suggestions from the udev helper.

## [v1.1.1] - 2026-12-20

### Security
- Added a per-session random auth token, 2-second handshake, line-size cap, and concurrent client limit to local IPC so browser tabs or other local processes can't control WattPeek over localhost.
- Windows 1-click updater now verifies `WattPeek.zip` against `SHA256SUMS.txt` from the release before extracting, uses a unique temp folder with Zip Slip / symlink checks, and drops the `cmd /C start` fallback.

### Fixed
- Replaced Win32 window-title lookup with the exact native `HWND` from `eframe` — fixes title collisions with other windows and prevents a startup freeze on NVIDIA / `wgpu` helper threads.
- Cancelling the Windows installer no longer closes a running WattPeek instance, and uninstalling now cleans up both `Run\WattPeek` and notification AUMID registry entries.
- In-app 1-click updates on Windows now keep the installed `DisplayVersion` registry key in sync for Windows Apps and Winget, and wait cleanly for the HUD process to exit before replacing `WattPeek.exe`.
- "Request device" button now opens the structured `device_request.yml` GitHub form with OS and diagnostics pre-filled.
- Added 22 missing Rongyuan / SONiX 2.4G vendor IDs to Linux udev rules (`60-wattpeek-hid.rules`), added `.deb` `postrm` cleanup, improved Linux Auto theme detection, and fixed `wattpeek.log` lines overwriting each other on rotation.
- Silenced a Linux `clippy` dead-code warning on `installing_update` and refreshed "What's New" notes when switching UI language.

### Changed
- Cleaned up `README.md` / `README.ru.md` with clear notes on exclusive-fullscreen overlays and gamepad battery steps, and removed the dynamic `choco install innosetup` fallback from CI (adding `SHA256SUMS.txt` to every release).

## [v1.1.0] - 2026-12-19

### Added
- **Windows Installer (`WattPeek-Setup.exe`)** — installs per-user into `%LocalAppData%\Programs\WattPeek` (no admin/UAC prompt), adds Start Menu shortcut with `WattPeek.App` identity, optional login autostart, and clean uninstall. Portable `WattPeek.zip` stays available too.
- **Auto (System) Theme** — automatically follows Windows & Linux dark/light mode (HUD and tray menu).
- **What's New in Updater** — shows the release changelog right below the Install button before updating.
- **GitHub Issue Templates & Privacy Policy** — structured device request / bug report forms, dark/light language pills in README, and `PRIVACY.md`.

## [v1.0.2] - 2026-12-18

### Added
- Support for **Rongyuan 2.4G** wireless receivers (AJAZZ 2.4G 8K `3151:5007`, AJ159/AJ179, Attack Shark, Akko, MonsGeek, and ~90 compatible dongles).
- Support for **SONiX 2.4G** wireless keyboard dongles (Type 84 Magnetic Pro `0C45:FEFE`, AJAZZ AK820/AK980, AULA F87/F108, and compatible `FF60:0061` boards).

### Fixed
- Windows notifications now come from **WattPeek** with the Raiju icon and default system sound (instead of silent Windows PowerShell toasts).
- 100% charge notifications now work even when low-battery alerts are turned off, and fire reliably when a device stops charging right at 100%.
- Renamed "Silent low-battery alerts" to "Low-battery alerts" so it's clear what the toggle actually controls, and stopped demo devices from firing notifications.

## [v1.0.1] - 2026-12-18

### Fixed
- Fixed "Request device" button opening the Documents folder instead of the browser on Windows (switched from `explorer.exe` to `ShellExecuteW`).

## [v1.0.0] - 2026-12-18

### Added
- **Raiju Brand Identity & Low-Battery Alert Tray** — new geometric Raiju lightning-fox logo (`icon.png`, `icon_64.png`, animated `docs/logo-raiju.png`) with a matching calm **Deep Teal (`#0d9488`)** default `Graphite` palette; the Windows system tray Raiju icon automatically turns crimson red when any active device drops to or below the low-battery threshold.
- **1-Click Windows Auto-Updater & Manual Update Check** — rate-limit-free GitHub release detection (via `/releases/latest` redirect every 2 hours), a **Check for updates** button with live status in Settings, and 1-click self-update on Windows (downloads `WattPeek.zip`, swaps `WattPeek.exe`, and relaunches automatically).
- **Request Device Support** — one-click button in **Settings → Advanced → Diagnostics** that copies your hardware probe report to the clipboard and opens a pre-filled GitHub device request issue.

### Changed
- **Cleaner Windows Archive & Rebuilt README** — renamed the inner folder inside `WattPeek.zip` from `WattPeek-windows-x64` to `WattPeek`, streamlined `README.md` / `README.ru.md` with an animated Raiju header, and added bilingual Russian release notes (`CHANGELOG.ru.md`) to GitHub Releases.

### Fixed
- **Taskbar Widget Flicker** — added a 1.2s empty-list grace period in the Windows taskbar widget and avoided redundant full hardware polls on UI-only config edits, eliminating flicker when toggling Demo mode.

## [v0.2.1] - 2026-12-18

### Added
- **24h / 7d Persisted Discharge History & Interactive Graph** — battery history is now persisted to disk (`history.json`, up to 7 days), with a `24h | 7d` window toggle, auto-scaled Y-axis, translucent area fill, interactive hover readout (`percent · time ago`), honest active-discharge drain rate (`-%/h · ≈ X h`), and a clean non-overlapping card header.
- **Frameless Window Resize & UI Scale** — drag any edge or corner of the HUD to resize (`340–640 × 420–960`, saved in `config.json`), with an automatic 3-column tile grid when widened (`>= 500px`), configurable UI scale (`100% / 110% / 125%`) + **Reset window size** in Settings, and bumped default base fonts for better readability at 100%.

### Changed
- **Compact Gaming Overlay & Header Anchor Picker (Windows)** — slimmed Mini-Bar overlay height to `30px` with exact font-metric auto-fit width (no empty gap before the `✓` lock button, up to 6 devices without `+1`), added a compact segmented Mini-Bar button in the header with an active-corner indicator and `▾` anchor popup (`↖ ↑ ↗` / `↙ ↓ ↘` / `Move manually`), and removed the duplicate overlay position block from Settings.
- **Header, Icons & Empty State Polish** — removed the `Demo` button from the HUD header (moved into **Advanced** settings, with a `· DEMO` badge in the footer when active), enabled full-header dragging (including top/side padding), and updated icons (crisp Refresh arrow, 8-tooth Settings gear, dedicated diagonal Stylus icon, horizontal Battery icon for Other, improved compact Keyboard icon) plus a primary **Refresh** button on the empty state.
- **Settings & Tray Polish** — moved **Interface theme** out of Developer Mode into main Settings, renamed Developer Mode to **Advanced**, replaced the hotkey text input with an interactive click-to-record key pill (with `×` / `Esc` cancel), synced the native Windows tray context menu dark/light theme with WattPeek's theme (`uxtheme.dll`), and removed Demo from tray menus.

### Fixed
- **Alert threshold slider overlap** — fixed layout overlap on the Alert threshold slider in **Advanced** settings.
- **Windows 11 frameless window border** — fixed the initial Windows 11 rounded border and right-edge 1px frame clipping on startup.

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

[Unreleased]: https://github.com/BeerLover47/WattPeek/compare/v1.1.1...HEAD
[v1.1.1]: https://github.com/BeerLover47/WattPeek/compare/v1.1.0...v1.1.1
[v1.1.0]: https://github.com/BeerLover47/WattPeek/compare/v1.0.2...v1.1.0
[v1.0.2]: https://github.com/BeerLover47/WattPeek/compare/v1.0.1...v1.0.2
[v1.0.1]: https://github.com/BeerLover47/WattPeek/compare/v1.0.0...v1.0.1
[v1.0.0]: https://github.com/BeerLover47/WattPeek/compare/v0.2.1...v1.0.0
[v0.2.1]: https://github.com/BeerLover47/WattPeek/compare/v0.2.0...v0.2.1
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
