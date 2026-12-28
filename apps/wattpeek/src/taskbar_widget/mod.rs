use crate::backend::DaemonBackend;
use std::sync::Arc;

#[cfg(not(target_os = "windows"))]
pub fn spawn_taskbar_widget(_backend: Arc<DaemonBackend>) {}

#[cfg(target_os = "windows")]
mod layout;
#[cfg(target_os = "windows")]
mod render;

#[cfg(target_os = "windows")]
mod platform {
    use super::layout::{
        axis_to_custom_ratio, classify_layout, compute_secondary_notify_rect, compute_widget_pos,
        custom_axis_bounds, effective_notify_rect, max_widget_span, LayoutMode, TaskbarGeometry,
        TaskbarOrientation,
    };
    use super::render::{render_and_present, RenderParams};
    use super::*;
    use battmon_core::{
        ChargingState, DeviceBattery, DeviceCategory, TaskbarMonitorMode, TaskbarPosition,
        TaskbarStyle,
    };
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};
    use tracing::{info, warn};
    use windows_sys::Win32::Foundation::{
        FreeLibrary, HMODULE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::System::LibraryLoader::{
        GetModuleHandleW, GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumChildWindows,
        EnumWindows, FindWindowExW, FindWindowW, GetClassNameW, GetCursorPos, GetForegroundWindow,
        GetMessageW, GetWindow, GetWindowLongPtrW, GetWindowRect, IsWindow, IsWindowVisible,
        KillTimer, LoadCursorW, PostMessageW, RegisterClassExW, RegisterWindowMessageW, SetCursor,
        SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, GWLP_USERDATA,
        HTCLIENT, HWND_TOPMOST, IDC_HAND, IDC_SIZENS, IDC_SIZEWE, MSG, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSENDCHANGING, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, WM_APP, WM_CAPTURECHANGED,
        WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
        WM_NCHITTEST, WM_SETCURSOR, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    };

    const WM_WIDGET_REFRESH: u32 = WM_APP + 2;
    const WM_MOUSELEAVE: u32 = 0x02A3;
    const TIMER_ID: usize = 1;
    const TIMER_INTERVAL_MS: u32 = 400;
    const FULLSCREEN_HYSTERESIS: Duration = Duration::from_millis(180);
    const MAX_WIDGET_DEVICES: usize = 8;
    const MAX_SECONDARY_TASKBARS: usize = 16;
    const MAX_CHILD_SCAN: usize = 64;
    const MAX_ZORDER_WALK: usize = 128;
    const GW_HWNDNEXT: u32 = 2;
    const DWMWA_CLOAKED: u32 = 14;
    const EVENT_SYSTEM_FOREGROUND: u32 = 0x0003;
    const EVENT_SYSTEM_CAPTURESTART: u32 = 0x0008;
    const EVENT_SYSTEM_CAPTUREEND: u32 = 0x0009;
    const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;
    const WINEVENT_SKIPOWNPROCESS: u32 = 0x0002;

    type HWineventHook = *mut c_void;
    type WinEventProc = Option<
        unsafe extern "system" fn(
            h_win_event_hook: HWineventHook,
            event: u32,
            hwnd: HWND,
            id_object: i32,
            id_child: i32,
            id_event_thread: u32,
            dwms_event_time: u32,
        ),
    >;
    type SetWinEventHookFn = unsafe extern "system" fn(
        event_min: u32,
        event_max: u32,
        hmod_win_event_proc: HMODULE,
        pfn_win_event_proc: WinEventProc,
        id_process: u32,
        id_thread: u32,
        dw_flags: u32,
    ) -> HWineventHook;
    type UnhookWinEventFn = unsafe extern "system" fn(HWineventHook) -> i32;
    type DwmGetWindowAttributeFn = unsafe extern "system" fn(HWND, u32, *mut c_void, u32) -> i32;

    thread_local! {
        static ACTIVE_WIDGET_PAIRS: RefCell<Vec<(isize, isize)>> = const { RefCell::new(Vec::new()) };
        static TASKBAR_CREATED_MSG: RefCell<u32> = const { RefCell::new(0) };
        static THREAD_DWM: RefCell<Option<DwmapiGuard>> = const { RefCell::new(None) };
    }

    fn is_cloaked_cached(hwnd: HWND) -> bool {
        THREAD_DWM.with(|cell| {
            cell.try_borrow()
                .ok()
                .and_then(|g| g.as_ref().map(|d| d.is_cloaked(hwnd)))
                .unwrap_or(false)
        })
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(crate) struct WidgetItem {
        pub category: DeviceCategory,
        pub percent: Option<u8>,
        pub charging: ChargingState,
    }

    pub(super) fn collect_widget_items(
        devices: &[DeviceBattery],
        hidden_in_widgets: &std::collections::HashSet<String>,
    ) -> (Vec<WidgetItem>, usize) {
        let mut items = Vec::with_capacity(MAX_WIDGET_DEVICES);
        let mut overflow = 0usize;
        for d in devices.iter().filter(|d| {
            !d.hidden && !d.sleeping && d.percent.is_some() && !hidden_in_widgets.contains(&d.id)
        }) {
            if items.len() < MAX_WIDGET_DEVICES {
                items.push(WidgetItem {
                    category: d.category,
                    percent: d.percent.map(|p| p.min(100)),
                    charging: d.charging,
                });
            } else {
                overflow = overflow.saturating_add(1);
            }
        }
        (items, overflow)
    }

    pub(crate) fn format_item_percent(percent: Option<u8>) -> String {
        match percent {
            Some(p) => format!("{}%", p.min(100)),
            None => "--%".to_string(),
        }
    }

    pub(crate) fn wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub(crate) fn is_relevant_setting_change(wparam: WPARAM) -> bool {
        // 0 = generic broadcast, 47 = SPI_SETWORKAREA, 158 = SPI_SETLOGICALDPIOVERRIDE
        wparam == 0 || wparam == 47 || wparam == 158
    }

    pub(crate) fn window_dpi(hwnd: HWND) -> u32 {
        type GetDpiForMonitorFn =
            unsafe extern "system" fn(*mut c_void, i32, *mut u32, *mut u32) -> i32;
        type GetDpiForWindowFn = unsafe extern "system" fn(HWND) -> u32;
        // Pin shcore.dll once per process so 400ms ticks never hammer LoadLibraryExW/FreeLibrary.
        static DPI_FOR_MONITOR: OnceLock<Option<GetDpiForMonitorFn>> = OnceLock::new();
        static DPI_FOR_WINDOW: OnceLock<Option<GetDpiForWindowFn>> = OnceLock::new();

        unsafe {
            // Prefer GetDpiForMonitor first: Shell_TrayWnd can report a stale 96 DPI from
            // GetDpiForWindow right after live 100% <-> 125% <-> 150% scaling switches.
            let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            if !hmon.is_null() {
                let get_mon_dpi = *DPI_FOR_MONITOR.get_or_init(|| {
                    let shcore = wide_null("shcore.dll");
                    let h_shcore =
                        LoadLibraryExW(shcore.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
                    if h_shcore.is_null() {
                        return None;
                    }
                    let proc = GetProcAddress(h_shcore, c"GetDpiForMonitor".as_ptr().cast());
                    if let Some(p) = proc {
                        Some(std::mem::transmute::<
                            unsafe extern "system" fn() -> isize,
                            GetDpiForMonitorFn,
                        >(p))
                    } else {
                        FreeLibrary(h_shcore);
                        None
                    }
                });
                if let Some(func) = get_mon_dpi {
                    let mut dx = 0u32;
                    let mut dy = 0u32;
                    if func(hmon, 0, &mut dx, &mut dy) == 0 && dx >= 96 {
                        return dx;
                    }
                }
            }

            let get_win_dpi = *DPI_FOR_WINDOW.get_or_init(|| {
                let module_name = wide_null("user32.dll");
                let hmod = GetModuleHandleW(module_name.as_ptr());
                if hmod.is_null() {
                    return None;
                }
                GetProcAddress(hmod, c"GetDpiForWindow".as_ptr().cast()).map(|p| {
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, GetDpiForWindowFn>(
                        p,
                    )
                })
            });
            if let Some(func) = get_win_dpi {
                let dpi = func(hwnd);
                if dpi >= 96 {
                    return dpi;
                }
            }
        }
        96
    }

    fn window_class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 128];
        let len = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if len <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..len as usize])
    }

    struct DwmapiGuard {
        hmod: HMODULE,
        get_attr: Option<DwmGetWindowAttributeFn>,
    }

    impl DwmapiGuard {
        fn load() -> Self {
            let name = wide_null("dwmapi.dll");
            unsafe {
                let hmod = LoadLibraryExW(name.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
                if hmod.is_null() {
                    return Self {
                        hmod: null_mut(),
                        get_attr: None,
                    };
                }
                let get_attr = GetProcAddress(hmod, c"DwmGetWindowAttribute".as_ptr().cast())
                    .map(|p| std::mem::transmute::<_, DwmGetWindowAttributeFn>(p));
                Self { hmod, get_attr }
            }
        }

        fn is_cloaked(&self, hwnd: HWND) -> bool {
            let Some(func) = self.get_attr else {
                return false;
            };
            let mut cloaked: u32 = 0;
            let hr = unsafe {
                func(
                    hwnd,
                    DWMWA_CLOAKED,
                    (&mut cloaked as *mut u32).cast(),
                    std::mem::size_of::<u32>() as u32,
                )
            };
            hr == 0 && cloaked != 0
        }
    }

    impl Drop for DwmapiGuard {
        fn drop(&mut self) {
            if !self.hmod.is_null() {
                unsafe {
                    FreeLibrary(self.hmod);
                }
            }
        }
    }

    /// Returns `true` if `below` appears strictly beneath `top` within `MAX_ZORDER_WALK` siblings.
    unsafe fn is_window_above(top: HWND, below: HWND) -> bool {
        if top.is_null() || below.is_null() || top == below {
            return false;
        }
        let mut cur = GetWindow(top, GW_HWNDNEXT);
        for _ in 0..MAX_ZORDER_WALK {
            if cur.is_null() {
                return false;
            }
            if cur == below {
                return true;
            }
            cur = GetWindow(cur, GW_HWNDNEXT);
        }
        false
    }

    /// Lifts `widget_hwnd` above `shell_hwnd` only when it actually fell beneath it,
    /// and never over fullscreen apps, menus, or WattPeek's own tray flyout.
    unsafe fn ensure_above_taskbar(widget_hwnd: HWND, shell_hwnd: HWND) {
        if widget_hwnd.is_null()
            || shell_hwnd.is_null()
            || IsWindow(widget_hwnd) == 0
            || IsWindow(shell_hwnd) == 0
            || IsWindowVisible(widget_hwnd) == 0
            || IsWindowVisible(shell_hwnd) == 0
        {
            return;
        }
        let fg = GetForegroundWindow();
        if !fg.is_null() {
            let fg_cls = window_class_name(fg);
            if matches!(
                fg_cls.as_str(),
                "WattPeekTrayFlyout"
                    | "#32768"
                    | "NotifyIconOverflowWindow"
                    | "TopLevelWindowForOverflowXamlIsland"
                    | "XamlExplorerHostIslandWindow"
            ) {
                return;
            }
        }
        let hmon = MonitorFromWindow(shell_hwnd, MONITOR_DEFAULTTONEAREST);
        if !hmon.is_null() {
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(hmon, &mut mi) != 0
                && is_fullscreen_on_monitor(shell_hwnd, widget_hwnd, hmon, mi.rcMonitor)
            {
                return;
            }
        }
        if !is_window_above(widget_hwnd, shell_hwnd) {
            SetWindowPos(
                widget_hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOSENDCHANGING,
            );
        }
    }

    unsafe extern "system" fn win_event_proc(
        _hook: HWineventHook,
        _event: u32,
        _hwnd: HWND,
        _id_object: i32,
        _id_child: i32,
        _id_event_thread: u32,
        _dwms_event_time: u32,
    ) {
        // Copy pairs and drop RefCell borrow before calling SetWindowPos.
        let pairs: Vec<(isize, isize)> = ACTIVE_WIDGET_PAIRS
            .with(|cell| cell.try_borrow().map(|v| v.clone()).unwrap_or_default());
        for (widget_raw, shell_raw) in pairs {
            ensure_above_taskbar(widget_raw as HWND, shell_raw as HWND);
        }
    }

    struct WinEventHooksGuard {
        unhook: Option<UnhookWinEventFn>,
        hooks: Vec<HWineventHook>,
    }

    impl WinEventHooksGuard {
        fn install() -> Self {
            let user32 = wide_null("user32.dll");
            unsafe {
                let hmod = GetModuleHandleW(user32.as_ptr());
                if hmod.is_null() {
                    return Self {
                        unhook: None,
                        hooks: Vec::new(),
                    };
                }
                let Some(set_proc) = GetProcAddress(hmod, c"SetWinEventHook".as_ptr().cast())
                else {
                    return Self {
                        unhook: None,
                        hooks: Vec::new(),
                    };
                };
                let unhook = GetProcAddress(hmod, c"UnhookWinEvent".as_ptr().cast())
                    .map(|p| std::mem::transmute::<_, UnhookWinEventFn>(p));
                let set_hook: SetWinEventHookFn = std::mem::transmute(set_proc);
                let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
                let mut hooks = Vec::with_capacity(2);
                for (min_ev, max_ev) in [
                    (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
                    (EVENT_SYSTEM_CAPTURESTART, EVENT_SYSTEM_CAPTUREEND),
                ] {
                    let h = set_hook(
                        min_ev,
                        max_ev,
                        null_mut(),
                        Some(win_event_proc),
                        0,
                        0,
                        flags,
                    );
                    if !h.is_null() {
                        hooks.push(h);
                    }
                }
                Self { unhook, hooks }
            }
        }
    }

    impl Drop for WinEventHooksGuard {
        fn drop(&mut self) {
            if let Some(unhook) = self.unhook {
                for h in self.hooks.drain(..) {
                    if !h.is_null() {
                        unsafe {
                            let _ = unhook(h);
                        }
                    }
                }
            }
        }
    }

    unsafe extern "system" fn enum_secondary_taskbars_proc(hwnd: HWND, lparam: LPARAM) -> i32 {
        if lparam == 0 {
            return 0;
        }
        let out = &mut *(lparam as *mut Vec<isize>);
        if out.len() >= MAX_SECONDARY_TASKBARS {
            return 0;
        }
        if IsWindowVisible(hwnd) != 0 && window_class_name(hwnd) == "Shell_SecondaryTrayWnd" {
            out.push(hwnd as isize);
        }
        1
    }

    fn enumerate_taskbars(mode: TaskbarMonitorMode) -> Vec<(HWND, bool)> {
        let mut out = Vec::new();
        unsafe {
            if matches!(mode, TaskbarMonitorMode::Primary | TaskbarMonitorMode::All) {
                let shell_cls = wide_null("Shell_TrayWnd");
                let primary = FindWindowW(shell_cls.as_ptr(), null());
                if !primary.is_null() && IsWindowVisible(primary) != 0 {
                    out.push((primary, true));
                }
            }
            if matches!(
                mode,
                TaskbarMonitorMode::All | TaskbarMonitorMode::SecondaryOnly
            ) {
                let mut secondaries: Vec<isize> = Vec::new();
                EnumWindows(
                    Some(enum_secondary_taskbars_proc),
                    (&mut secondaries as *mut Vec<isize>) as LPARAM,
                );
                for raw in secondaries {
                    out.push((raw as HWND, false));
                }
            }
        }
        out
    }

    struct SecondaryChildScan {
        scanned: usize,
        clock_rect: Option<RECT>,
        has_xaml: bool,
    }

    unsafe extern "system" fn enum_secondary_children_proc(hwnd: HWND, lparam: LPARAM) -> i32 {
        if lparam == 0 {
            return 0;
        }
        let scan = &mut *(lparam as *mut SecondaryChildScan);
        if scan.scanned >= MAX_CHILD_SCAN {
            return 0;
        }
        scan.scanned += 1;
        let cls = window_class_name(hwnd);
        if cls == "Windows.UI.Composition.DesktopWindowContentBridge" {
            scan.has_xaml = true;
        } else if scan.clock_rect.is_none()
            && IsWindowVisible(hwnd) != 0
            && matches!(
                cls.as_str(),
                "ClockButton" | "TrayClockWClass" | "TrayNotifyWnd"
            )
        {
            let mut rc: RECT = std::mem::zeroed();
            if GetWindowRect(hwnd, &mut rc) != 0 {
                scan.clock_rect = Some(rc);
            }
        }
        if scan.clock_rect.is_some() && scan.has_xaml {
            0
        } else {
            1
        }
    }

    unsafe fn scan_secondary_taskbar(shell_hwnd: HWND) -> (Option<RECT>, bool) {
        let mut scan = SecondaryChildScan {
            scanned: 0,
            clock_rect: None,
            has_xaml: false,
        };
        EnumChildWindows(
            shell_hwnd,
            Some(enum_secondary_children_proc),
            (&mut scan as *mut SecondaryChildScan) as LPARAM,
        );
        (scan.clock_rect, scan.has_xaml)
    }

    unsafe fn is_fullscreen_on_monitor(
        shell_hwnd: HWND,
        self_hwnd: HWND,
        hmon: *mut c_void,
        mr: RECT,
    ) -> bool {
        let fg = GetForegroundWindow();
        if fg.is_null() || fg == shell_hwnd || fg == self_hwnd || IsWindowVisible(fg) == 0 {
            return false;
        }
        if is_cloaked_cached(fg) {
            return false;
        }
        let fg_mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        if fg_mon.is_null() || fg_mon != hmon {
            return false;
        }
        let cls = window_class_name(fg);
        let is_shell = matches!(
            cls.as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "NotifyIconOverflowWindow"
                | "TopLevelWindowForOverflowXamlIsland"
                | "Windows.UI.Core.CoreWindow"
                | "XamlExplorerHostIslandWindow"
                | "MultitaskingViewFrame"
                | "ForegroundStaging"
        );
        if is_shell {
            return false;
        }
        let mut fg_rect: RECT = std::mem::zeroed();
        GetWindowRect(fg, &mut fg_rect) != 0
            && fg_rect.left <= mr.left
            && fg_rect.top <= mr.top
            && fg_rect.right >= mr.right
            && fg_rect.bottom >= mr.bottom
    }

    enum GeometryStatus {
        Ready(TaskbarGeometry),
        Fullscreen,
        Hidden,
    }

    fn query_taskbar_geometry_for(
        shell_hwnd: HWND,
        is_primary: bool,
        self_hwnd: HWND,
        tray_icon_rect: Option<[i32; 4]>,
    ) -> GeometryStatus {
        unsafe {
            if shell_hwnd.is_null() || IsWindow(shell_hwnd) == 0 || IsWindowVisible(shell_hwnd) == 0
            {
                return GeometryStatus::Hidden;
            }

            let mut tray_rect: RECT = std::mem::zeroed();
            if GetWindowRect(shell_hwnd, &mut tray_rect) == 0 {
                return GeometryStatus::Hidden;
            }

            let tray_w = tray_rect.right.saturating_sub(tray_rect.left);
            let tray_h = tray_rect.bottom.saturating_sub(tray_rect.top);
            if tray_w > 16_384 || tray_h > 16_384 {
                return GeometryStatus::Hidden;
            }
            let orientation = if tray_w >= tray_h {
                if tray_h < 20 || tray_w < 120 {
                    return GeometryStatus::Hidden;
                }
                TaskbarOrientation::Horizontal
            } else {
                if tray_w < 28 || tray_h < 120 {
                    return GeometryStatus::Hidden;
                }
                TaskbarOrientation::Vertical
            };

            let hmon = MonitorFromWindow(shell_hwnd, MONITOR_DEFAULTTONEAREST);
            if !hmon.is_null() {
                let mut mi: MONITORINFO = std::mem::zeroed();
                mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                if GetMonitorInfoW(hmon, &mut mi) != 0 {
                    let mr = mi.rcMonitor;
                    // Auto-hidden taskbar pushed off any of the 4 monitor edges.
                    match orientation {
                        TaskbarOrientation::Horizontal => {
                            if tray_rect.top >= mr.bottom.saturating_sub(4)
                                || tray_rect.bottom <= mr.top.saturating_add(4)
                            {
                                return GeometryStatus::Hidden;
                            }
                        }
                        TaskbarOrientation::Vertical => {
                            if tray_rect.left >= mr.right.saturating_sub(4)
                                || tray_rect.right <= mr.left.saturating_add(4)
                            {
                                return GeometryStatus::Hidden;
                            }
                        }
                    }

                    if is_fullscreen_on_monitor(shell_hwnd, self_hwnd, hmon, mr) {
                        return GeometryStatus::Fullscreen;
                    }
                }
            }

            let dpi = window_dpi(shell_hwnd);
            let scale = (dpi as f32 / 96.0).clamp(1.0, 3.0);

            let notify_rect = if is_primary {
                let notify_cls = wide_null("TrayNotifyWnd");
                let tray_notify =
                    FindWindowExW(shell_hwnd, null_mut(), notify_cls.as_ptr(), null());
                if tray_notify.is_null() {
                    return GeometryStatus::Hidden;
                }
                let mut raw_notify: RECT = std::mem::zeroed();
                if GetWindowRect(tray_notify, &mut raw_notify) == 0 {
                    return GeometryStatus::Hidden;
                }
                let notify_w = raw_notify.right.saturating_sub(raw_notify.left);
                let notify_h = raw_notify.bottom.saturating_sub(raw_notify.top);
                let consistent = match orientation {
                    TaskbarOrientation::Horizontal => {
                        raw_notify.bottom > tray_rect.top
                            && raw_notify.top < tray_rect.bottom
                            && notify_w >= 40
                            && notify_w < tray_w
                    }
                    TaskbarOrientation::Vertical => {
                        raw_notify.right > tray_rect.left
                            && raw_notify.left < tray_rect.right
                            && notify_h >= 40
                            && notify_h < tray_h
                    }
                };
                if !consistent {
                    return GeometryStatus::Hidden;
                }
                effective_notify_rect(&tray_rect, &raw_notify, tray_icon_rect, orientation, scale)
            } else {
                let (clock_rect, is_win11_xaml) = scan_secondary_taskbar(shell_hwnd);
                compute_secondary_notify_rect(
                    tray_rect,
                    clock_rect,
                    is_win11_xaml,
                    orientation,
                    scale,
                )
            };

            let icons_centered = orientation == TaskbarOrientation::Horizontal
                && crate::system_theme::is_taskbar_centered();

            GeometryStatus::Ready(TaskbarGeometry {
                tray_rect,
                notify_rect,
                dpi,
                orientation,
                icons_centered,
            })
        }
    }

    struct SlotState {
        backend: Arc<DaemonBackend>,
        shell_hwnd: HWND,
        is_primary: bool,
        visible: bool,
        last_items: Vec<WidgetItem>,
        last_overflow: usize,
        last_max_span: i32,
        last_light: bool,
        last_dpi: u32,
        last_style: TaskbarStyle,
        last_layout_mode: LayoutMode,
        last_tray_thickness: i32,
        last_hovered: bool,
        last_pressed: bool,
        last_repositioning: bool,
        last_orientation: TaskbarOrientation,
        last_tray_rect: (i32, i32, i32, i32),
        last_low_threshold: u8,
        last_rect: (i32, i32, i32, i32),
        empty_since: Option<Instant>,
        fullscreen_since: Option<Instant>,
        hovered: bool,
        tracking_leave: bool,
        mouse_down: bool,
        dragging: bool,
        drag_enabled: bool,
        drag_orientation: TaskbarOrientation,
        drag_down_cursor: i32,
        drag_start_win: i32,
        drag_min: i32,
        drag_max: i32,
    }

    impl SlotState {
        fn new(backend: Arc<DaemonBackend>, shell_hwnd: HWND, is_primary: bool) -> Self {
            Self {
                backend,
                shell_hwnd,
                is_primary,
                visible: false,
                last_items: Vec::new(),
                last_overflow: 0,
                last_max_span: 0,
                last_light: false,
                last_dpi: 0,
                last_style: TaskbarStyle::MicroBar,
                last_layout_mode: LayoutMode::HorizontalStandard,
                last_tray_thickness: 0,
                last_hovered: false,
                last_pressed: false,
                last_repositioning: false,
                last_orientation: TaskbarOrientation::Horizontal,
                last_tray_rect: (0, 0, 0, 0),
                last_low_threshold: 25,
                last_rect: (0, 0, 0, 0),
                empty_since: None,
                fullscreen_since: None,
                hovered: false,
                tracking_leave: false,
                mouse_down: false,
                dragging: false,
                drag_enabled: false,
                drag_orientation: TaskbarOrientation::Horizontal,
                drag_down_cursor: 0,
                drag_start_win: 0,
                drag_min: 0,
                drag_max: 0,
            }
        }
    }

    /// Refreshes a slot while keeping every synchronous Win32 window mutation outside
    /// `RefCell` borrows so re-entrant `WM_CAPTURECHANGED` / `WM_DPICHANGED` never drop.
    fn refresh_slot(cell: &RefCell<SlotState>, hwnd: HWND) {
        let (backend, shell_hwnd, is_primary, dragging) = match cell.try_borrow() {
            Ok(s) => (s.backend.clone(), s.shell_hwnd, s.is_primary, s.dragging),
            Err(_) => return,
        };
        if dragging {
            return;
        }

        let snap = backend.snapshot();
        if !snap.config.taskbar_widget {
            let need_hide = cell.try_borrow_mut().ok().is_some_and(|mut s| {
                s.fullscreen_since = None;
                if s.visible {
                    s.visible = false;
                    s.hovered = false;
                    s.tracking_leave = false;
                    true
                } else {
                    false
                }
            });
            if need_hide {
                unsafe {
                    ShowWindow(hwnd, SW_HIDE);
                }
            }
            return;
        }

        let (items, overflow_count) =
            collect_widget_items(&snap.devices, &snap.config.hidden_in_widgets);
        if items.is_empty() {
            let need_hide = cell.try_borrow_mut().ok().is_some_and(|mut s| {
                let since = *s.empty_since.get_or_insert_with(Instant::now);
                if since.elapsed() >= Duration::from_millis(1200) && s.visible {
                    s.visible = false;
                    s.hovered = false;
                    s.tracking_leave = false;
                    true
                } else {
                    false
                }
            });
            if need_hide {
                unsafe {
                    ShowWindow(hwnd, SW_HIDE);
                }
            }
            return;
        }

        if let Ok(mut s) = cell.try_borrow_mut() {
            s.empty_since = None;
        }

        let geom = match query_taskbar_geometry_for(
            shell_hwnd,
            is_primary,
            hwnd,
            backend.tray_icon_rect(),
        ) {
            GeometryStatus::Ready(g) => {
                if let Ok(mut s) = cell.try_borrow_mut() {
                    s.fullscreen_since = None;
                }
                g
            }
            GeometryStatus::Fullscreen => {
                let need_hide = cell.try_borrow_mut().ok().is_some_and(|mut s| {
                    let since = *s.fullscreen_since.get_or_insert_with(Instant::now);
                    if since.elapsed() >= FULLSCREEN_HYSTERESIS && s.visible {
                        s.visible = false;
                        s.hovered = false;
                        s.tracking_leave = false;
                        true
                    } else {
                        false
                    }
                });
                if need_hide {
                    unsafe {
                        ShowWindow(hwnd, SW_HIDE);
                    }
                }
                return;
            }
            GeometryStatus::Hidden => {
                let need_hide = cell.try_borrow_mut().ok().is_some_and(|mut s| {
                    s.fullscreen_since = None;
                    if s.visible {
                        s.visible = false;
                        s.hovered = false;
                        s.tracking_leave = false;
                        true
                    } else {
                        false
                    }
                });
                if need_hide {
                    unsafe {
                        ShowWindow(hwnd, SW_HIDE);
                    }
                }
                return;
            }
        };

        let tray_rect_tuple = (
            geom.tray_rect.left,
            geom.tray_rect.top,
            geom.tray_rect.right,
            geom.tray_rect.bottom,
        );
        let light_theme = crate::system_theme::is_taskbar_light();
        let low_threshold = snap.config.low_threshold;
        let style = snap.config.taskbar_style;
        let layout_mode = classify_layout(&geom);
        let tray_thickness = geom.thickness();
        let max_span = max_widget_span(&geom);
        let repositioning = backend.is_taskbar_repositioning();

        let (wake_tray, content_changed, hovered, mouse_down, last_rect) =
            match cell.try_borrow_mut() {
                Ok(mut s) => {
                    let wt = if s.last_tray_rect != tray_rect_tuple {
                        s.last_tray_rect = tray_rect_tuple;
                        s.is_primary
                    } else {
                        false
                    };
                    let changed = !s.visible
                        || s.last_items != items
                        || s.last_overflow != overflow_count
                        || s.last_max_span != max_span
                        || s.last_light != light_theme
                        || s.last_dpi != geom.dpi
                        || s.last_style != style
                        || s.last_layout_mode != layout_mode
                        || s.last_tray_thickness != tray_thickness
                        || s.last_hovered != s.hovered
                        || s.last_pressed != s.mouse_down
                        || s.last_repositioning != repositioning
                        || s.last_low_threshold != low_threshold;
                    (wt, changed, s.hovered, s.mouse_down, s.last_rect)
                }
                Err(_) => return,
            };

        if wake_tray {
            backend.wake_tray();
        }

        if content_changed {
            let params = RenderParams {
                items: &items,
                overflow_count,
                geom: &geom,
                style,
                light_theme,
                hovered,
                pressed: mouse_down,
                repositioning,
                low_threshold,
                pos: snap.config.taskbar_position,
                custom_ratio: snap.config.taskbar_custom_x,
            };
            if let Some(rect) = render_and_present(hwnd, &params) {
                if let Ok(mut s) = cell.try_borrow_mut() {
                    s.visible = true;
                    s.last_items = items;
                    s.last_overflow = overflow_count;
                    s.last_max_span = max_span;
                    s.last_light = light_theme;
                    s.last_dpi = geom.dpi;
                    s.last_style = style;
                    s.last_layout_mode = layout_mode;
                    s.last_tray_thickness = tray_thickness;
                    s.last_hovered = hovered;
                    s.last_pressed = mouse_down;
                    s.last_repositioning = repositioning;
                    s.last_orientation = geom.orientation;
                    s.last_low_threshold = low_threshold;
                    s.last_rect = rect;
                }
            }
            return;
        }

        let (_, _, w, h) = last_rect;
        let (new_x, new_y) = compute_widget_pos(
            &geom,
            w,
            h,
            snap.config.taskbar_position,
            snap.config.taskbar_custom_x,
        );

        unsafe {
            let mut actual: RECT = std::mem::zeroed();
            let actual_drifted = GetWindowRect(hwnd, &mut actual) != 0
                && (actual.left, actual.top) != (new_x, new_y);
            if (new_x, new_y) != (last_rect.0, last_rect.1) || actual_drifted {
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    new_x,
                    new_y,
                    w,
                    h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOSENDCHANGING,
                );
                if let Ok(mut s) = cell.try_borrow_mut() {
                    s.last_rect.0 = new_x;
                    s.last_rect.1 = new_y;
                }
            } else {
                ensure_above_taskbar(hwnd, shell_hwnd);
            }
        }
    }

    struct ManagedSlot {
        hwnd: HWND,
        shell_hwnd: HWND,
        state_ptr: *mut RefCell<SlotState>,
    }

    impl ManagedSlot {
        unsafe fn destroy(self) {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            DestroyWindow(self.hwnd);
            drop(Box::from_raw(self.state_ptr));
        }
    }

    struct ControllerState {
        backend: Arc<DaemonBackend>,
        hinstance: HMODULE,
        widget_class: Vec<u16>,
        slots: HashMap<isize, ManagedSlot>,
    }

    impl ControllerState {
        fn new(backend: Arc<DaemonBackend>, hinstance: HMODULE, widget_class: Vec<u16>) -> Self {
            Self {
                backend,
                hinstance,
                widget_class,
                slots: HashMap::new(),
            }
        }

        fn sync_hook_pairs(&self) {
            let mut pairs = Vec::with_capacity(self.slots.len());
            for slot in self.slots.values() {
                if let Some(cell) = unsafe { slot.state_ptr.as_ref() } {
                    if cell.try_borrow().is_ok_and(|s| s.visible) {
                        pairs.push((slot.hwnd as isize, slot.shell_hwnd as isize));
                    }
                }
            }
            ACTIVE_WIDGET_PAIRS.with(|cell| {
                if let Ok(mut list) = cell.try_borrow_mut() {
                    *list = pairs;
                }
            });
        }

        fn create_slot(&self, shell_hwnd: HWND, is_primary: bool) -> Option<ManagedSlot> {
            unsafe {
                let hwnd = CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                    self.widget_class.as_ptr(),
                    self.widget_class.as_ptr(),
                    WS_POPUP,
                    0,
                    0,
                    1,
                    1,
                    null_mut(),
                    null_mut(),
                    self.hinstance,
                    null(),
                );
                if hwnd.is_null() {
                    warn!("Failed to create WattPeekTaskbarWidget window");
                    return None;
                }
                let state_ptr = Box::into_raw(Box::new(RefCell::new(SlotState::new(
                    self.backend.clone(),
                    shell_hwnd,
                    is_primary,
                ))));
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
                Some(ManagedSlot {
                    hwnd,
                    shell_hwnd,
                    state_ptr,
                })
            }
        }

        fn reconcile_and_refresh(&mut self) {
            let cfg = self.backend.config_snapshot();
            let discovered = if cfg.taskbar_widget {
                enumerate_taskbars(cfg.taskbar_monitors)
            } else {
                Vec::new()
            };

            let mut keep_map: HashMap<isize, bool> = HashMap::with_capacity(discovered.len());
            for (sh, is_primary) in &discovered {
                keep_map.insert(*sh as isize, *is_primary);
            }

            let stale_keys: Vec<isize> = self
                .slots
                .iter()
                .filter_map(|(&key, slot)| {
                    let valid = unsafe { IsWindow(slot.shell_hwnd) != 0 };
                    let wanted = keep_map.get(&key).copied();
                    let role_changed = wanted.is_some_and(|w| {
                        unsafe { slot.state_ptr.as_ref() }
                            .and_then(|c| c.try_borrow().ok())
                            .is_some_and(|s| s.is_primary != w)
                    });
                    if !valid || wanted.is_none() || role_changed {
                        Some(key)
                    } else {
                        None
                    }
                })
                .collect();

            if !stale_keys.is_empty() {
                // Prune stale pairs from ACTIVE_WIDGET_PAIRS before destroying their HWNDs.
                ACTIVE_WIDGET_PAIRS.with(|cell| {
                    if let Ok(mut list) = cell.try_borrow_mut() {
                        list.retain(|(_, sh)| !stale_keys.contains(sh));
                    }
                });
                for key in stale_keys {
                    if let Some(slot) = self.slots.remove(&key) {
                        unsafe { slot.destroy() };
                    }
                }
            }

            for (shell_hwnd, is_primary) in discovered {
                let key = shell_hwnd as isize;
                if !self.slots.contains_key(&key) {
                    if let Some(slot) = self.create_slot(shell_hwnd, is_primary) {
                        self.slots.insert(key, slot);
                    }
                }
            }
            for slot in self.slots.values() {
                if let Some(cell) = unsafe { slot.state_ptr.as_ref() } {
                    refresh_slot(cell, slot.hwnd);
                }
            }
            self.sync_hook_pairs();
        }

        fn destroy_all(&mut self) {
            ACTIVE_WIDGET_PAIRS.with(|cell| {
                if let Ok(mut list) = cell.try_borrow_mut() {
                    list.clear();
                }
            });
            for (_, slot) in self.slots.drain() {
                unsafe { slot.destroy() };
            }
        }
    }

    unsafe extern "system" fn widget_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<SlotState>;
        match msg {
            WM_ERASEBKGND => 1,
            WM_DPICHANGED | WM_DISPLAYCHANGE => {
                if let Some(cell) = state_ptr.as_ref() {
                    refresh_slot(cell, hwnd);
                }
                0
            }
            WM_LBUTTONDOWN => {
                if let Some(cell) = state_ptr.as_ref() {
                    let mut pt = POINT { x: 0, y: 0 };
                    if GetCursorPos(&mut pt) != 0 {
                        let captured = if let Ok(mut state) = cell.try_borrow_mut() {
                            let allow_drag = state.backend.is_taskbar_repositioning();
                            state.mouse_down = true;
                            state.dragging = false;
                            state.drag_enabled = allow_drag;
                            if allow_drag {
                                let (win_x, win_y, w, h) = state.last_rect;
                                let (orientation, min_axis, max_axis) =
                                    match query_taskbar_geometry_for(
                                        state.shell_hwnd,
                                        state.is_primary,
                                        hwnd,
                                        state.backend.tray_icon_rect(),
                                    ) {
                                        GeometryStatus::Ready(geom) => {
                                            let (lo, hi) = custom_axis_bounds(&geom, w, h);
                                            (geom.orientation, lo, hi)
                                        }
                                        _ => {
                                            let fallback = match state.drag_orientation {
                                                TaskbarOrientation::Horizontal => win_x,
                                                TaskbarOrientation::Vertical => win_y,
                                            };
                                            (state.drag_orientation, fallback, fallback)
                                        }
                                    };
                                state.drag_orientation = orientation;
                                state.drag_down_cursor = match orientation {
                                    TaskbarOrientation::Horizontal => pt.x,
                                    TaskbarOrientation::Vertical => pt.y,
                                };
                                state.drag_start_win = match orientation {
                                    TaskbarOrientation::Horizontal => win_x,
                                    TaskbarOrientation::Vertical => win_y,
                                };
                                state.drag_min = min_axis;
                                state.drag_max = max_axis;
                            }
                            true
                        } else {
                            false
                        };
                        if captured {
                            // Release RefCell borrow before SetCapture so any synchronous
                            // WM_CAPTURECHANGED callback cannot contend or alias &mut.
                            SetCapture(hwnd);
                            refresh_slot(cell, hwnd);
                        }
                    }
                }
                0
            }
            WM_MOUSEMOVE => {
                if let Some(cell) = state_ptr.as_ref() {
                    let mut move_target: Option<(i32, i32, i32, i32)> = None;
                    let mut hover_changed = false;
                    if let Ok(mut state) = cell.try_borrow_mut() {
                        if !state.tracking_leave {
                            let mut tme = TRACKMOUSEEVENT {
                                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                                dwFlags: TME_LEAVE,
                                hwndTrack: hwnd,
                                dwHoverTime: 0,
                            };
                            if TrackMouseEvent(&mut tme) != 0 {
                                state.tracking_leave = true;
                            }
                        }
                        if !state.hovered {
                            state.hovered = true;
                            hover_changed = true;
                        }
                        if state.mouse_down && state.drag_enabled {
                            let mut pt = POINT { x: 0, y: 0 };
                            if GetCursorPos(&mut pt) != 0 {
                                let cur_cursor = match state.drag_orientation {
                                    TaskbarOrientation::Horizontal => pt.x,
                                    TaskbarOrientation::Vertical => pt.y,
                                };
                                let delta = cur_cursor.saturating_sub(state.drag_down_cursor);
                                if !state.dragging && delta.unsigned_abs() > 6 {
                                    state.dragging = true;
                                }
                                if state.dragging {
                                    let (x, y, w, h) = state.last_rect;
                                    let next = state
                                        .drag_start_win
                                        .saturating_add(delta)
                                        .clamp(state.drag_min, state.drag_max);
                                    let (new_x, new_y) = match state.drag_orientation {
                                        TaskbarOrientation::Horizontal => (next, y),
                                        TaskbarOrientation::Vertical => (x, next),
                                    };
                                    if (new_x, new_y) != (x, y) {
                                        state.last_rect.0 = new_x;
                                        state.last_rect.1 = new_y;
                                        move_target = Some((new_x, new_y, w, h));
                                    }
                                }
                            }
                        }
                    }
                    if let Some((new_x, new_y, w, h)) = move_target {
                        SetWindowPos(
                            hwnd,
                            HWND_TOPMOST,
                            new_x,
                            new_y,
                            w,
                            h,
                            SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOSENDCHANGING,
                        );
                    } else if hover_changed {
                        refresh_slot(cell, hwnd);
                    }
                }
                0
            }
            WM_MOUSELEAVE => {
                if let Some(cell) = state_ptr.as_ref() {
                    let should_refresh = if let Ok(mut state) = cell.try_borrow_mut() {
                        state.tracking_leave = false;
                        if state.hovered {
                            state.hovered = false;
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    };
                    if should_refresh {
                        refresh_slot(cell, hwnd);
                    }
                }
                0
            }
            WM_LBUTTONUP => {
                if let Some(cell) = state_ptr.as_ref() {
                    let release_info = if let Ok(mut state) = cell.try_borrow_mut() {
                        if state.mouse_down {
                            let was_dragging = state.dragging;
                            let was_drag_enabled = state.drag_enabled;
                            let final_axis = match state.drag_orientation {
                                TaskbarOrientation::Horizontal => state.last_rect.0,
                                TaskbarOrientation::Vertical => state.last_rect.1,
                            };
                            let min_axis = state.drag_min;
                            let max_axis = state.drag_max;
                            let rect = state.last_rect;
                            let backend = state.backend.clone();
                            state.mouse_down = false;
                            state.dragging = false;
                            state.drag_enabled = false;
                            Some((
                                was_dragging,
                                was_drag_enabled,
                                final_axis,
                                min_axis,
                                max_axis,
                                rect,
                                backend,
                            ))
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some((
                        was_dragging,
                        was_drag_enabled,
                        final_axis,
                        min_axis,
                        max_axis,
                        rect,
                        backend,
                    )) = release_info
                    {
                        ReleaseCapture();
                        if was_dragging {
                            let ratio = axis_to_custom_ratio(final_axis, min_axis, max_axis);
                            backend.update_config(|c| {
                                c.taskbar_position = TaskbarPosition::Custom;
                                c.taskbar_custom_x = Some(ratio);
                            });
                        } else if !was_drag_enabled {
                            let mut pt = POINT { x: 0, y: 0 };
                            let inside = GetCursorPos(&mut pt) != 0
                                && pt.x >= rect.0
                                && pt.x < rect.0.saturating_add(rect.2)
                                && pt.y >= rect.1
                                && pt.y < rect.1.saturating_add(rect.3);
                            if inside {
                                backend.toggle_hud();
                            }
                        }
                        refresh_slot(cell, hwnd);
                    }
                }
                0
            }
            WM_CAPTURECHANGED => {
                if let Some(cell) = state_ptr.as_ref() {
                    let should_refresh = if let Ok(mut state) = cell.try_borrow_mut() {
                        let was_down = state.mouse_down;
                        state.mouse_down = false;
                        state.dragging = false;
                        state.drag_enabled = false;
                        was_down
                    } else {
                        false
                    };
                    if should_refresh {
                        refresh_slot(cell, hwnd);
                    }
                }
                0
            }
            WM_SETCURSOR => {
                let cursor_id = state_ptr
                    .as_ref()
                    .and_then(|cell| cell.try_borrow().ok())
                    .filter(|s| s.last_repositioning || s.dragging)
                    .map(|s| {
                        let orient = if s.dragging {
                            s.drag_orientation
                        } else {
                            s.last_orientation
                        };
                        match orient {
                            TaskbarOrientation::Horizontal => IDC_SIZEWE,
                            TaskbarOrientation::Vertical => IDC_SIZENS,
                        }
                    })
                    .unwrap_or(IDC_HAND);
                let cursor = LoadCursorW(null_mut(), cursor_id);
                if !cursor.is_null() {
                    SetCursor(cursor);
                    return 1;
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_NCHITTEST => HTCLIENT as isize,
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    unsafe extern "system" fn controller_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let ctrl_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<ControllerState>;
        let taskbar_created = TASKBAR_CREATED_MSG.with(|c| *c.borrow());
        if msg == WM_TIMER
            || msg == WM_WIDGET_REFRESH
            || msg == WM_DISPLAYCHANGE
            || (msg == WM_SETTINGCHANGE && is_relevant_setting_change(wparam))
            || (taskbar_created != 0 && msg == taskbar_created)
        {
            if let Some(cell) = ctrl_ptr.as_ref() {
                if let Ok(mut ctrl) = cell.try_borrow_mut() {
                    if taskbar_created != 0 && msg == taskbar_created {
                        ctrl.destroy_all();
                    }
                    ctrl.reconcile_and_refresh();
                }
            }
            return 0;
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    pub fn spawn_taskbar_widget(backend: Arc<DaemonBackend>) {
        let rt_handle = tokio::runtime::Handle::current();

        std::thread::spawn(move || unsafe {
            let hinstance = GetModuleHandleW(null());
            let widget_class = wide_null("WattPeekTaskbarWidget");
            let ctrl_class = wide_null("WattPeekTaskbarController");

            let tc_name = wide_null("TaskbarCreated");
            let tc_msg = RegisterWindowMessageW(tc_name.as_ptr());
            TASKBAR_CREATED_MSG.with(|c| {
                *c.borrow_mut() = tc_msg;
            });

            let widget_wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(widget_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: null_mut(),
                hCursor: LoadCursorW(null_mut(), IDC_HAND),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: widget_class.as_ptr(),
                hIconSm: null_mut(),
            };
            RegisterClassExW(&widget_wc);

            let ctrl_wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(controller_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: null_mut(),
                hCursor: null_mut(),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: ctrl_class.as_ptr(),
                hIconSm: null_mut(),
            };
            RegisterClassExW(&ctrl_wc);

            let ctrl_hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                ctrl_class.as_ptr(),
                ctrl_class.as_ptr(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                hinstance,
                null(),
            );
            if ctrl_hwnd.is_null() {
                warn!("Failed to create WattPeekTaskbarController window");
                return;
            }

            let ctrl_state = Box::into_raw(Box::new(RefCell::new(ControllerState::new(
                backend.clone(),
                hinstance,
                widget_class,
            ))));
            SetWindowLongPtrW(ctrl_hwnd, GWLP_USERDATA, ctrl_state as isize);

            THREAD_DWM.with(|cell| {
                if let Ok(mut g) = cell.try_borrow_mut() {
                    *g = Some(DwmapiGuard::load());
                }
            });
            let _hooks = WinEventHooksGuard::install();
            info!("Native Windows multi-monitor taskbar battery widget initialized");
            if let Some(cell) = ctrl_state.as_ref() {
                if let Ok(mut ctrl) = cell.try_borrow_mut() {
                    ctrl.reconcile_and_refresh();
                }
            }

            SetTimer(ctrl_hwnd, TIMER_ID, TIMER_INTERVAL_MS, None);

            let ctrl_hwnd_slot = Arc::new(Mutex::new(ctrl_hwnd as isize));
            let wake_slot = ctrl_hwnd_slot.clone();
            let b_wake = backend.clone();
            let wake_task = rt_handle.spawn(async move {
                loop {
                    b_wake.wait_tray_wake().await;
                    if let Ok(guard) = wake_slot.lock() {
                        if *guard != 0 {
                            PostMessageW(*guard as HWND, WM_WIDGET_REFRESH, 0, 0);
                        } else {
                            break;
                        }
                    }
                }
            });

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if let Ok(mut g) = ctrl_hwnd_slot.lock() {
                *g = 0;
            }
            wake_task.abort();
            drop(_hooks);
            KillTimer(ctrl_hwnd, TIMER_ID);
            if let Some(cell) = ctrl_state.as_ref() {
                if let Ok(mut ctrl) = cell.try_borrow_mut() {
                    ctrl.destroy_all();
                }
            }
            SetWindowLongPtrW(ctrl_hwnd, GWLP_USERDATA, 0);
            DestroyWindow(ctrl_hwnd);
            drop(Box::from_raw(ctrl_state));
            THREAD_DWM.with(|cell| {
                if let Ok(mut g) = cell.try_borrow_mut() {
                    *g = None;
                }
            });
        });
    }
}

#[cfg(target_os = "windows")]
pub(crate) use platform::{
    format_item_percent, is_relevant_setting_change, wide_null, window_dpi, WidgetItem,
};

#[cfg(target_os = "windows")]
pub(crate) use render::{
    draw_battery_bar, draw_category_icon, draw_charging_bolt, draw_horizontal_divider, draw_text,
    draw_vertical_divider, measure_item_texts, measure_text, overflow_badge_fg,
    present_layered_bitmap, present_layered_bitmap_opts, resolve_item_palette, sd_rounded_box,
    sd_segment, Canvas, TextStyle, TextWeight,
};

#[cfg(target_os = "windows")]
pub use platform::spawn_taskbar_widget;

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::platform::{collect_widget_items, format_item_percent};
    use battmon_core::{ChargingState, ConnectionKind, DeviceBattery, DeviceCategory};

    fn make_dev(
        id: &str,
        cat: DeviceCategory,
        pct: Option<u8>,
        hidden: bool,
        sleeping: bool,
    ) -> DeviceBattery {
        DeviceBattery {
            id: id.into(),
            name: id.into(),
            raw_name: None,
            category: cat,
            connection: ConnectionKind::UsbDongle,
            percent: pct,
            sub_batteries: Vec::new(),
            charging: ChargingState::Discharging,
            voltage_mv: None,
            source: "test".into(),
            updated_at_epoch: 0,
            estimated_hours_left: None,
            hidden,
            sleeping,
        }
    }

    #[test]
    fn filters_active_devices_and_caps_at_eight_with_overflow() {
        let devs = vec![
            make_dev("d1", DeviceCategory::Headphones, Some(15), false, false),
            make_dev("hidden", DeviceCategory::Mouse, Some(50), true, false),
            make_dev("sleep", DeviceCategory::Keyboard, Some(40), false, true),
            make_dev(
                "widget_hidden",
                DeviceCategory::Stylus,
                Some(55),
                false,
                false,
            ),
            make_dev("d2", DeviceCategory::Mouse, Some(22), false, false),
            make_dev("wired", DeviceCategory::Gamepad, None, false, false),
            make_dev("d3", DeviceCategory::Keyboard, Some(34), false, false),
            make_dev("d4", DeviceCategory::Gamepad, Some(45), false, false),
            make_dev("d5", DeviceCategory::Earbuds, Some(56), false, false),
            make_dev("d6", DeviceCategory::Headphones, Some(67), false, false),
            make_dev("d7", DeviceCategory::Mouse, Some(78), false, false),
            make_dev("d8", DeviceCategory::Keyboard, Some(89), false, false),
            make_dev("d9", DeviceCategory::Gamepad, Some(95), false, false),
            make_dev("d10", DeviceCategory::Earbuds, Some(100), false, false),
        ];
        let mut hidden_in_widgets = std::collections::HashSet::new();
        hidden_in_widgets.insert("widget_hidden".to_string());

        let (items, overflow) = collect_widget_items(&devs, &hidden_in_widgets);
        assert_eq!(items.len(), 8);
        assert_eq!(overflow, 2);
        assert_eq!(items[0].percent, Some(15));
        assert_eq!(items[1].percent, Some(22));
        assert_eq!(items[7].percent, Some(89));
        assert!(items.iter().all(|i| i.category != DeviceCategory::Stylus));
        assert!(items.iter().all(|i| i.percent.is_some()));
    }

    #[test]
    fn formats_percentages_cleanly() {
        assert_eq!(format_item_percent(Some(72)), "72%");
        assert_eq!(format_item_percent(Some(120)), "100%");
        assert_eq!(format_item_percent(None), "--%");
    }
}
