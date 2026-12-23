//! Moves the overlay window to the monitor chosen in the settings (Windows).
//!
//! The overlay is one borderless window covering a whole monitor's work area, so
//! "which monitor" means moving and resizing that window. This uses the native
//! window calls directly because monitor rectangles are in physical pixels and
//! monitors can have different scale factors.

use keypeek_presentation::pers::runtime::runtime;
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SetWindowPos, ShowWindow, MONITORINFOF_PRIMARY, SWP_NOACTIVATE, SWP_NOZORDER, SW_SHOWNOACTIVATE,
};

#[derive(Clone, Copy, Debug)]
struct Monitor {
    work: RECT,
    primary: bool,
}

unsafe extern "system" fn collect(
    monitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    data: LPARAM,
) -> BOOL {
    let monitors = &mut *(data.0 as *mut Vec<Monitor>);
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(monitor, &mut info).as_bool() {
        monitors.push(Monitor {
            work: info.rcWork,
            primary: info.dwFlags & MONITORINFOF_PRIMARY != 0,
        });
    }
    BOOL(1)
}

/// Monitors in a stable order: primary first, then left to right, top to bottom.
fn monitors() -> Vec<Monitor> {
    let mut monitors: Vec<Monitor> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(collect),
            LPARAM(&mut monitors as *mut Vec<Monitor> as isize),
        );
    }
    monitors.sort_by_key(|m| (!m.primary, m.work.left, m.work.top));
    monitors
}

fn describe(index: usize, monitor: &Monitor) -> String {
    format!(
        "{}: {}x{} at {},{}{}",
        index + 1,
        monitor.work.right - monitor.work.left,
        monitor.work.bottom - monitor.work.top,
        monitor.work.left,
        monitor.work.top,
        if monitor.primary { " (primary)" } else { "" }
    )
}

pub struct MonitorPlacer {
    // As raw-window-handle gives it.
    hwnd: isize,
    /// What the window was last moved for; `None` = still where upstream created it.
    applied: Option<usize>,
}

impl MonitorPlacer {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Option<Self> {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};

        let Ok(RawWindowHandle::Win32(handle)) = cc.window_handle().map(|h| h.as_raw()) else {
            return None;
        };
        let names = monitors()
            .iter()
            .enumerate()
            .map(|(index, monitor)| describe(index, monitor))
            .collect();
        runtime().set_monitor_names(names);
        Some(Self {
            hwnd: handle.hwnd.get(),
            applied: None,
        })
    }

    /// Call once per frame; moves the window when the chosen monitor changed.
    pub fn sync(&mut self) {
        let wanted = runtime().monitor_choice();
        if wanted == self.applied {
            return;
        }
        // `None` after a move means "back to the primary monitor" (index 0).
        let index = wanted.unwrap_or(0);
        self.applied = wanted;

        let all = monitors();
        let Some(monitor) = all.get(index).or_else(|| all.first()) else {
            return;
        };
        let hwnd = HWND(self.hwnd as *mut core::ffi::c_void);
        unsafe {
            // Leave the maximized state first, or the new size does not stick.
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                hwnd,
                None,
                monitor.work.left,
                monitor.work.top,
                monitor.work.right - monitor.work.left,
                monitor.work.bottom - monitor.work.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}
