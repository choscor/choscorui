use super::macros::{constants, functions, structs};
use super::system::{CloseHandle, wide};
use super::window::Hwnd;
use std::ffi::c_void;
use std::time::Duration;

functions! {
    link "kernel32" {
        fn GetSystemPowerStatus(lpSystemPowerStatus: *mut SYSTEM_POWER_STATUS) -> i32;
        fn GetTickCount() -> u32;
        fn PowerCreateRequest(Context: *mut REASON_CONTEXT) -> *mut c_void;
        fn PowerSetRequest(PowerRequest: *mut c_void, RequestType: u32) -> i32;
    }
    link "user32" {
        fn GetLastInputInfo(plii: *mut LASTINPUTINFO) -> i32;
        fn RegisterSuspendResumeNotification(hRecipient: *mut c_void, Flags: u32) -> *mut c_void;
        fn UnregisterSuspendResumeNotification(Handle: *mut c_void) -> i32;
    }
}

structs! {
    struct SYSTEM_POWER_STATUS {
        ACLineStatus: u8,
        BatteryFlag: u8,
        BatteryLifePercent: u8,
        SystemStatusFlag: u8,
        BatteryLifeTime: u32,
        BatteryFullLifeTime: u32,
    }
    struct LASTINPUTINFO {
        cbSize: u32,
        dwTime: u32,
    }
    struct REASON_CONTEXT {
        Version: u32,
        Flags: u32,
        Reason: [usize; 3],
    }
}

constants! {
    DEVICE_NOTIFY_WINDOW_HANDLE: u32 = 0;
    PBT_APMRESUMEAUTOMATIC: usize = 0x12;
    PBT_APMSUSPEND: usize = 4;
    POWER_REQUEST_CONTEXT_SIMPLE_STRING: u32 = 1;
    POWER_REQUEST_CONTEXT_VERSION: u32 = 0;
    PowerRequestDisplayRequired: u32 = 0;
    PowerRequestSystemRequired: u32 = 1;
    WM_POWERBROADCAST: u32 = 0x218;
}

pub(crate) fn status() -> Option<SYSTEM_POWER_STATUS> {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: the status is valid storage.
    let found = unsafe { GetSystemPowerStatus(&raw mut status) };
    (found != 0).then_some(status)
}

pub(crate) fn idle_time() -> Option<Duration> {
    let mut input = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: the structure is valid storage with its size.
    let found = unsafe { GetLastInputInfo(&raw mut input) };
    // SAFETY: the call has no conditions.
    let now = unsafe { GetTickCount() };
    (found != 0).then(|| Duration::from_millis(now.wrapping_sub(input.dwTime).into()))
}

pub(crate) struct Request(*mut c_void);

impl Request {
    pub(crate) fn new(reason: &str, display: bool) -> Option<Self> {
        let mut reason = wide(reason);
        let mut context = REASON_CONTEXT {
            Version: POWER_REQUEST_CONTEXT_VERSION,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: [reason.as_mut_ptr().expose_provenance(), 0, 0],
        };
        // SAFETY: the context holds a text that ends with a zero, and the
        // request keeps a copy of it.
        let handle = unsafe { PowerCreateRequest(&raw mut context) };
        if handle.is_null() || handle.addr() == usize::MAX {
            return None;
        }
        let request = Self(handle);
        let set = |kind| {
            // SAFETY: the request is live.
            unsafe { PowerSetRequest(request.0, kind) != 0 }
        };
        let held =
            set(PowerRequestSystemRequired) && (!display || set(PowerRequestDisplayRequired));
        held.then_some(request)
    }
}

impl Drop for Request {
    fn drop(&mut self) {
        // SAFETY: `self` owns the handle, and the last handle ends the request.
        unsafe { CloseHandle(self.0) };
    }
}

pub(crate) struct SleepNotices(*mut c_void);

impl SleepNotices {
    pub(crate) fn new(window: Hwnd) -> Option<Self> {
        // SAFETY: the window is live, and the flag names a window.
        let handle =
            unsafe { RegisterSuspendResumeNotification(window.raw(), DEVICE_NOTIFY_WINDOW_HANDLE) };
        (!handle.is_null()).then_some(Self(handle))
    }
}

impl Drop for SleepNotices {
    fn drop(&mut self) {
        // SAFETY: `self` owns the registration.
        unsafe { UnregisterSuspendResumeNotification(self.0) };
    }
}
