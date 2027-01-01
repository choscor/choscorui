use super::macros::{constants, functions, structs};
use super::system::wide;
use super::window::{Hwnd, RECT};
use std::ffi::c_void;

type EachMonitor = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut RECT, isize) -> i32;

functions! {
    link "user32" {
        fn EnumDisplayMonitors(
            hdc: *mut c_void,
            lprcClip: *const RECT,
            lpfnEnum: Option<EachMonitor>,
            dwData: isize,
        ) -> i32;
        fn GetMonitorInfoW(hMonitor: *mut c_void, lpmi: *mut MONITORINFOEXW) -> i32;
        fn MonitorFromWindow(hwnd: *mut c_void, dwFlags: u32) -> *mut c_void;
        fn SetProcessDpiAwarenessContext(value: *mut c_void) -> i32;
    }
    link "shcore" {
        fn GetDpiForMonitor(
            hmonitor: *mut c_void,
            dpiType: u32,
            dpiX: *mut u32,
            dpiY: *mut u32,
        ) -> i32;
    }
    link "shell32" {
        fn SetCurrentProcessExplicitAppUserModelID(AppID: *const u16) -> i32;
    }
}

structs! {
    struct MONITORINFOEXW {
        cbSize: u32,
        rcMonitor: RECT,
        rcWork: RECT,
        dwFlags: u32,
        szDevice: [u16; 32],
    }
}

constants! {
    MONITORINFOF_PRIMARY: u32 = 1;
    MONITOR_DEFAULTTONEAREST: u32 = 2;
}

const PER_MONITOR_V2: isize = -4;

#[derive(Clone, Debug)]
pub(crate) struct Monitor {
    pub(crate) name: String,
    pub(crate) frame: RECT,
    pub(crate) work: RECT,
    pub(crate) dpi: u32,
    pub(crate) primary: bool,
}

unsafe extern "system" fn collect(
    monitor: *mut c_void,
    _context: *mut c_void,
    _area: *mut RECT,
    found: isize,
) -> i32 {
    // SAFETY: `monitors` passes this list and waits for the last call.
    let found = unsafe { &mut *(found as *mut Vec<*mut c_void>) };
    found.push(monitor);
    1
}

fn describe(monitor: *mut c_void) -> Option<Monitor> {
    let mut info = MONITORINFOEXW {
        cbSize: size_of::<MONITORINFOEXW>() as u32,
        ..MONITORINFOEXW::default()
    };
    // SAFETY: the information is valid storage with its size, and Windows
    // refuses a monitor that went away.
    if unsafe { GetMonitorInfoW(monitor, &raw mut info) } == 0 {
        return None;
    }
    let (mut dpi, mut vertical) = (96_u32, 96_u32);
    // SAFETY: the two numbers are valid storage.
    unsafe { GetDpiForMonitor(monitor, 0, &raw mut dpi, &raw mut vertical) };
    Some(Monitor {
        name: super::system::text(&info.szDevice),
        frame: info.rcMonitor,
        work: info.rcWork,
        dpi: dpi.max(1),
        primary: info.dwFlags & MONITORINFOF_PRIMARY != 0,
    })
}

pub(crate) fn monitors() -> Vec<Monitor> {
    let mut found: Vec<*mut c_void> = Vec::new();
    // SAFETY: the callback gets the list, which lives through the call.
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(collect),
            (&raw mut found) as isize,
        )
    };
    let mut monitors: Vec<Monitor> = found.into_iter().filter_map(describe).collect();
    monitors.sort_by_key(|monitor| !monitor.primary);
    monitors
}

pub(crate) fn use_monitor_scales() {
    // SAFETY: the value is the number of an awareness. Windows refuses it
    // when the manifest of the program already selected one.
    unsafe { SetProcessDpiAwarenessContext(PER_MONITOR_V2 as *mut c_void) };
}

pub(crate) fn set_app_id(id: &str) {
    let id = wide(id);
    // SAFETY: the identifier ends with a zero.
    unsafe { SetCurrentProcessExplicitAppUserModelID(id.as_ptr()) };
}

impl Hwnd {
    pub(crate) fn monitor(self) -> Option<Monitor> {
        // SAFETY: the call returns a monitor for each value.
        describe(unsafe { MonitorFromWindow(self.raw(), MONITOR_DEFAULTTONEAREST) })
    }
}
