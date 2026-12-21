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
        axis_to_custom_ratio, classify_layout, compute_widget_pos, custom_axis_bounds,
        effective_notify_rect, max_widget_span, LayoutMode, TaskbarGeometry, TaskbarOrientation,
    };
    use super::render::{render_and_present, RenderParams};
    use super::*;
    use battmon_core::{
        ChargingState, DeviceBattery, DeviceCategory, TaskbarPosition, TaskbarStyle,
    };
    use std::cell::RefCell;
    use std::ptr::{null, null_mut};
    use tracing::{info, warn};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowExW,
        FindWindowW, GetClassNameW, GetCursorPos, GetForegroundWindow, GetMessageW,
        GetWindowLongPtrW, GetWindowRect, IsWindowVisible, KillTimer, LoadCursorW, PostMessageW,
        RegisterClassExW, SetCursor, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
        TranslateMessage, GWLP_USERDATA, HTCLIENT, HWND_TOPMOST, IDC_HAND, IDC_SIZENS, IDC_SIZEWE,
        MSG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, WM_APP,
        WM_CAPTURECHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCHITTEST, WM_SETCURSOR,
        WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_POPUP,
    };

    const WM_WIDGET_REFRESH: u32 = WM_APP + 2;
    const WM_MOUSELEAVE: u32 = 0x02A3;
    const TIMER_ID: usize = 1;
    const TIMER_INTERVAL_MS: u32 = 400;
    const MAX_WIDGET_DEVICES: usize = 8;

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

    pub(crate) fn window_dpi(hwnd: HWND) -> u32 {
        type GetDpiForWindowFn = unsafe extern "system" fn(HWND) -> u32;
        let module_name = wide_null("user32.dll");
        unsafe {
            let hmod = GetModuleHandleW(module_name.as_ptr());
            if !hmod.is_null() {
                if let Some(proc) = GetProcAddress(hmod, c"GetDpiForWindow".as_ptr().cast()) {
                    let func: GetDpiForWindowFn = std::mem::transmute(proc);
                    let dpi = func(hwnd);
                    if dpi >= 96 {
                        return dpi;
                    }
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

    fn query_taskbar_geometry(
        self_hwnd: HWND,
        tray_icon_rect: Option<[i32; 4]>,
    ) -> Option<TaskbarGeometry> {
        unsafe {
            let shell_cls = wide_null("Shell_TrayWnd");
            let shell_tray = FindWindowW(shell_cls.as_ptr(), null());
            if shell_tray.is_null() || IsWindowVisible(shell_tray) == 0 {
                return None;
            }

            let notify_cls = wide_null("TrayNotifyWnd");
            let tray_notify = FindWindowExW(shell_tray, null_mut(), notify_cls.as_ptr(), null());
            if tray_notify.is_null() {
                return None;
            }

            let mut tray_rect: RECT = std::mem::zeroed();
            let mut notify_rect: RECT = std::mem::zeroed();
            if GetWindowRect(shell_tray, &mut tray_rect) == 0
                || GetWindowRect(tray_notify, &mut notify_rect) == 0
            {
                return None;
            }

            let tray_w = tray_rect.right.saturating_sub(tray_rect.left);
            let tray_h = tray_rect.bottom.saturating_sub(tray_rect.top);
            if tray_w > 16_384 || tray_h > 16_384 {
                return None;
            }
            let orientation = if tray_w >= tray_h {
                if tray_h < 20 || tray_w < 120 {
                    return None;
                }
                TaskbarOrientation::Horizontal
            } else {
                if tray_w < 28 || tray_h < 120 {
                    return None;
                }
                TaskbarOrientation::Vertical
            };

            // Reject transient mid-transition frames where Shell_TrayWnd already flipped
            // orientation/edge but TrayNotifyWnd still reports stale disjoint coordinates.
            let notify_w = notify_rect.right.saturating_sub(notify_rect.left);
            let notify_h = notify_rect.bottom.saturating_sub(notify_rect.top);
            let notify_consistent = match orientation {
                TaskbarOrientation::Horizontal => {
                    notify_rect.bottom > tray_rect.top
                        && notify_rect.top < tray_rect.bottom
                        && notify_w >= 40
                        && notify_w < tray_w
                }
                TaskbarOrientation::Vertical => {
                    notify_rect.right > tray_rect.left
                        && notify_rect.left < tray_rect.right
                        && notify_h >= 40
                        && notify_h < tray_h
                }
            };
            if !notify_consistent {
                return None;
            }

            let hmon = MonitorFromWindow(shell_tray, MONITOR_DEFAULTTONEAREST);
            if !hmon.is_null() {
                let mut mi: MONITORINFO = std::mem::zeroed();
                mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                if GetMonitorInfoW(hmon, &mut mi) != 0 {
                    let mr = mi.rcMonitor;
                    // Auto-hidden taskbar pushed off any of the 4 monitor edges.
                    match orientation {
                        TaskbarOrientation::Horizontal => {
                            if tray_rect.top >= mr.bottom - 4 || tray_rect.bottom <= mr.top + 4 {
                                return None;
                            }
                        }
                        TaskbarOrientation::Vertical => {
                            if tray_rect.left >= mr.right - 4 || tray_rect.right <= mr.left + 4 {
                                return None;
                            }
                        }
                    }

                    // Fullscreen app covering the taskbar's monitor.
                    let fg = GetForegroundWindow();
                    if !fg.is_null() && fg != shell_tray && fg != self_hwnd {
                        let cls = window_class_name(fg);
                        let is_desktop_or_shell = matches!(
                            cls.as_str(),
                            "Progman"
                                | "WorkerW"
                                | "Shell_TrayWnd"
                                | "Shell_SecondaryTrayWnd"
                                | "NotifyIconOverflowWindow"
                        );
                        if !is_desktop_or_shell {
                            let mut fg_rect: RECT = std::mem::zeroed();
                            if GetWindowRect(fg, &mut fg_rect) != 0
                                && fg_rect.left <= mr.left
                                && fg_rect.top <= mr.top
                                && fg_rect.right >= mr.right
                                && fg_rect.bottom >= mr.bottom
                            {
                                return None;
                            }
                        }
                    }
                }
            }

            let dpi = window_dpi(shell_tray);
            let scale = (dpi as f32 / 96.0).clamp(1.0, 3.0);
            let notify_rect =
                effective_notify_rect(&tray_rect, &notify_rect, tray_icon_rect, orientation, scale);
            let icons_centered = orientation == TaskbarOrientation::Horizontal
                && crate::system_theme::is_taskbar_centered();

            Some(TaskbarGeometry {
                tray_rect,
                notify_rect,
                dpi,
                orientation,
                icons_centered,
            })
        }
    }

    struct WidgetState {
        backend: Arc<DaemonBackend>,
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
        empty_since: Option<std::time::Instant>,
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

    impl WidgetState {
        fn new(backend: Arc<DaemonBackend>) -> Self {
            Self {
                backend,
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

        fn hide(&mut self, hwnd: HWND) {
            if self.visible {
                unsafe {
                    ShowWindow(hwnd, SW_HIDE);
                }
                self.visible = false;
                self.hovered = false;
                self.tracking_leave = false;
            }
        }

        fn refresh(&mut self, hwnd: HWND) {
            if self.dragging {
                return;
            }

            let snap = self.backend.snapshot();
            if !snap.config.taskbar_widget {
                self.hide(hwnd);
                return;
            }

            let (items, overflow_count) =
                collect_widget_items(&snap.devices, &snap.config.hidden_in_widgets);
            if items.is_empty() {
                // Grace period (~1.2s) before hiding so transient empty states never flicker.
                let since = *self.empty_since.get_or_insert_with(std::time::Instant::now);
                if since.elapsed() >= std::time::Duration::from_millis(1200) {
                    self.hide(hwnd);
                }
                return;
            }
            self.empty_since = None;

            let Some(geom) = query_taskbar_geometry(hwnd, self.backend.tray_icon_rect()) else {
                self.hide(hwnd);
                return;
            };

            let tray_rect_tuple = (
                geom.tray_rect.left,
                geom.tray_rect.top,
                geom.tray_rect.right,
                geom.tray_rect.bottom,
            );
            if self.last_tray_rect != tray_rect_tuple {
                self.last_tray_rect = tray_rect_tuple;
                // Wake the tray thread immediately so Shell_NotifyIconGetRect updates right
                // after fast Vertical <-> Horizontal taskbar switches.
                self.backend.wake_tray();
            }

            let light_theme = crate::system_theme::is_taskbar_light();
            let low_threshold = snap.config.low_threshold;
            let style = snap.config.taskbar_style;
            let layout_mode = classify_layout(&geom);
            let tray_thickness = geom.thickness();
            let max_span = max_widget_span(&geom);
            let repositioning = self.backend.is_taskbar_repositioning();

            let content_changed = !self.visible
                || self.last_items != items
                || self.last_overflow != overflow_count
                || self.last_max_span != max_span
                || self.last_light != light_theme
                || self.last_dpi != geom.dpi
                || self.last_style != style
                || self.last_layout_mode != layout_mode
                || self.last_tray_thickness != tray_thickness
                || self.last_hovered != self.hovered
                || self.last_pressed != self.mouse_down
                || self.last_repositioning != repositioning
                || self.last_low_threshold != low_threshold;

            if content_changed {
                let params = RenderParams {
                    items: &items,
                    overflow_count,
                    geom: &geom,
                    style,
                    light_theme,
                    hovered: self.hovered,
                    pressed: self.mouse_down,
                    repositioning,
                    low_threshold,
                    pos: snap.config.taskbar_position,
                    custom_ratio: snap.config.taskbar_custom_x,
                };
                if let Some(rect) = render_and_present(hwnd, &params) {
                    self.visible = true;
                    self.last_items = items;
                    self.last_overflow = overflow_count;
                    self.last_max_span = max_span;
                    self.last_light = light_theme;
                    self.last_dpi = geom.dpi;
                    self.last_style = style;
                    self.last_layout_mode = layout_mode;
                    self.last_tray_thickness = tray_thickness;
                    self.last_hovered = self.hovered;
                    self.last_pressed = self.mouse_down;
                    self.last_repositioning = repositioning;
                    self.last_orientation = geom.orientation;
                    self.last_low_threshold = low_threshold;
                    self.last_rect = rect;
                }
                return;
            }

            // Content unchanged: check if taskbar/tray_notify or position config moved.
            let (_, _, w, h) = self.last_rect;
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
                if (new_x, new_y) != (self.last_rect.0, self.last_rect.1) || actual_drifted {
                    SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        new_x,
                        new_y,
                        w,
                        h,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                    self.last_rect.0 = new_x;
                    self.last_rect.1 = new_y;
                } else {
                    // Keep Z-order above taskbar after taskbar clicks.
                    SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                    );
                }
            }
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<WidgetState>;
        match msg {
            WM_TIMER | WM_WIDGET_REFRESH => {
                if let Some(cell) = state_ptr.as_ref() {
                    if let Ok(mut state) = cell.try_borrow_mut() {
                        state.refresh(hwnd);
                    }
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
                                let (orientation, min_axis, max_axis) = if let Some(geom) =
                                    query_taskbar_geometry(hwnd, state.backend.tray_icon_rect())
                                {
                                    let (lo, hi) = custom_axis_bounds(&geom, w, h);
                                    (geom.orientation, lo, hi)
                                } else {
                                    let fallback = match state.drag_orientation {
                                        TaskbarOrientation::Horizontal => win_x,
                                        TaskbarOrientation::Vertical => win_y,
                                    };
                                    (state.drag_orientation, fallback, fallback)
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
                            if let Ok(mut state) = cell.try_borrow_mut() {
                                state.refresh(hwnd);
                            }
                        }
                    }
                }
                0
            }
            WM_MOUSEMOVE => {
                if let Some(cell) = state_ptr.as_ref() {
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
                            state.refresh(hwnd);
                        }
                        if state.mouse_down && state.drag_enabled {
                            let mut pt = POINT { x: 0, y: 0 };
                            if GetCursorPos(&mut pt) != 0 {
                                let cur_cursor = match state.drag_orientation {
                                    TaskbarOrientation::Horizontal => pt.x,
                                    TaskbarOrientation::Vertical => pt.y,
                                };
                                let delta = cur_cursor - state.drag_down_cursor;
                                if !state.dragging && delta.abs() > 6 {
                                    state.dragging = true;
                                }
                                if state.dragging {
                                    let (x, y, w, h) = state.last_rect;
                                    let next = (state.drag_start_win + delta)
                                        .clamp(state.drag_min, state.drag_max);
                                    let (new_x, new_y) = match state.drag_orientation {
                                        TaskbarOrientation::Horizontal => (next, y),
                                        TaskbarOrientation::Vertical => (x, next),
                                    };
                                    if (new_x, new_y) != (x, y) {
                                        SetWindowPos(
                                            hwnd,
                                            HWND_TOPMOST,
                                            new_x,
                                            new_y,
                                            w,
                                            h,
                                            SWP_NOACTIVATE | SWP_SHOWWINDOW,
                                        );
                                        state.last_rect.0 = new_x;
                                        state.last_rect.1 = new_y;
                                    }
                                }
                            }
                        }
                    }
                }
                0
            }
            WM_MOUSELEAVE => {
                if let Some(cell) = state_ptr.as_ref() {
                    if let Ok(mut state) = cell.try_borrow_mut() {
                        state.tracking_leave = false;
                        if state.hovered {
                            state.hovered = false;
                            state.refresh(hwnd);
                        }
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
                        // RefCell borrow is dropped before ReleaseCapture so synchronous
                        // WM_CAPTURECHANGED cannot alias or conflict.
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
                        if let Ok(mut state) = cell.try_borrow_mut() {
                            state.refresh(hwnd);
                        }
                    }
                }
                0
            }
            WM_CAPTURECHANGED => {
                if let Some(cell) = state_ptr.as_ref() {
                    if let Ok(mut state) = cell.try_borrow_mut() {
                        let was_down = state.mouse_down;
                        state.mouse_down = false;
                        state.dragging = false;
                        state.drag_enabled = false;
                        if was_down {
                            state.refresh(hwnd);
                        }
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

    pub fn spawn_taskbar_widget(backend: Arc<DaemonBackend>) {
        let rt_handle = tokio::runtime::Handle::current();

        std::thread::spawn(move || unsafe {
            let class_name = wide_null("WattPeekTaskbarWidget");
            let hinstance = GetModuleHandleW(null());

            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: null_mut(),
                hCursor: LoadCursorW(null_mut(), IDC_HAND),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: class_name.as_ptr(),
                hIconSm: null_mut(),
            };
            RegisterClassExW(&wc);

            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                class_name.as_ptr(),
                class_name.as_ptr(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                hinstance,
                null(),
            );
            if hwnd.is_null() {
                warn!("Failed to create WattPeekTaskbarWidget window");
                return;
            }

            let state = Box::into_raw(Box::new(RefCell::new(WidgetState::new(backend.clone()))));
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as isize);

            info!("Native Windows taskbar battery widget initialized");
            if let Some(cell) = state.as_ref() {
                if let Ok(mut st) = cell.try_borrow_mut() {
                    st.refresh(hwnd);
                }
            }

            SetTimer(hwnd, TIMER_ID, TIMER_INTERVAL_MS, None);

            let hwnd_raw = hwnd as isize;
            let b_wake = backend.clone();
            rt_handle.spawn(async move {
                loop {
                    b_wake.wait_tray_wake().await;
                    if hwnd_raw != 0 {
                        PostMessageW(hwnd_raw as HWND, WM_WIDGET_REFRESH, 0, 0);
                    }
                }
            });

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            KillTimer(hwnd, TIMER_ID);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            DestroyWindow(hwnd);
            drop(Box::from_raw(state));
        });
    }
}

#[cfg(target_os = "windows")]
pub(crate) use platform::{format_item_percent, wide_null, window_dpi, WidgetItem};

#[cfg(target_os = "windows")]
pub(crate) use render::{
    composite_gdi_text, create_segoe_font, draw_category_icon, draw_charging_bolt,
    draw_vertical_divider, measure_single_text, measure_texts, overflow_badge_fg,
    present_layered_bitmap, resolve_item_palette, sd_rounded_box, sd_segment, Canvas,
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
