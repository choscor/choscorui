use super::macros::{constants, functions, structs};
use std::ffi::c_void;
use std::time::Duration;

functions! {
    link "ntdll" {
        fn RtlDllShutdownInProgress() -> u8;
    }
    link "kernel32" {
        fn CloseHandle(hObject: *mut c_void) -> i32;
        fn CreateWaitableTimerExW(
            lpTimerAttributes: *mut c_void,
            lpTimerName: *const u16,
            dwFlags: u32,
            dwDesiredAccess: u32,
        ) -> *mut c_void;
        fn SetWaitableTimer(
            hTimer: *mut c_void,
            lpDueTime: *const i64,
            lPeriod: i32,
            pfnCompletionRoutine: Option<unsafe extern "system" fn()>,
            lpArgToCompletionRoutine: *mut c_void,
            fResume: i32,
        ) -> i32;
        fn GetCurrentProcess() -> *mut c_void;
        fn GetModuleHandleW(lpModuleName: *const u16) -> *mut c_void;
        fn GetProcessTimes(
            hProcess: *mut c_void,
            lpCreationTime: *mut FILETIME,
            lpExitTime: *mut FILETIME,
            lpKernelTime: *mut FILETIME,
            lpUserTime: *mut FILETIME,
        ) -> i32;
        fn K32GetProcessMemoryInfo(
            Process: *mut c_void,
            ppsmemCounters: *mut PROCESS_MEMORY_COUNTERS,
            cb: u32,
        ) -> i32;
        fn OpenProcess(
            dwDesiredAccess: u32,
            bInheritHandle: i32,
            dwProcessId: u32,
        ) -> *mut c_void;
        fn WaitForSingleObject(hHandle: *mut c_void, dwMilliseconds: u32) -> u32;
        fn GetUserDefaultLocaleName(lpLocaleName: *mut u16, cchLocaleName: i32) -> i32;
    }
    link "user32" {
        fn MsgWaitForMultipleObjectsEx(
            nCount: u32,
            pHandles: *const *mut c_void,
            dwMilliseconds: u32,
            dwWakeMask: u32,
            dwFlags: u32,
        ) -> u32;
        fn SystemParametersInfoW(
            uiAction: u32,
            uiParam: u32,
            pvParam: *mut c_void,
            fWinIni: u32,
        ) -> i32;
    }
    link "advapi32" {
        fn RegGetValueW(
            hkey: *mut c_void,
            lpSubKey: *const u16,
            lpValue: *const u16,
            dwFlags: u32,
            pdwType: *mut u32,
            pvData: *mut c_void,
            pcbData: *mut u32,
        ) -> i32;
        fn RegSetKeyValueW(
            hKey: *mut c_void,
            lpSubKey: *const u16,
            lpValueName: *const u16,
            dwType: u32,
            lpData: *const c_void,
            cbData: u32,
        ) -> i32;
    }
}

structs! {
    struct FILETIME {
        dwLowDateTime: u32,
        dwHighDateTime: u32,
    }
    struct PROCESS_MEMORY_COUNTERS {
        cb: u32,
        PageFaultCount: u32,
        PeakWorkingSetSize: usize,
        WorkingSetSize: usize,
        QuotaPeakPagedPoolUsage: usize,
        QuotaPagedPoolUsage: usize,
        QuotaPeakNonPagedPoolUsage: usize,
        QuotaNonPagedPoolUsage: usize,
        PagefileUsage: usize,
        PeakPagefileUsage: usize,
    }
    struct LOGFONTW {
        lfHeight: i32,
        lfWidth: i32,
        lfEscapement: i32,
        lfOrientation: i32,
        lfWeight: i32,
        lfItalic: u8,
        lfUnderline: u8,
        lfStrikeOut: u8,
        lfCharSet: u8,
        lfOutPrecision: u8,
        lfClipPrecision: u8,
        lfQuality: u8,
        lfPitchAndFamily: u8,
        lfFaceName: [u16; 32],
    }
    struct HIGHCONTRASTW {
        cbSize: u32,
        dwFlags: u32,
        lpszDefaultScheme: *mut u16,
    }
    struct NONCLIENTMETRICSW {
        cbSize: u32,
        iBorderWidth: i32,
        iScrollWidth: i32,
        iScrollHeight: i32,
        iCaptionWidth: i32,
        iCaptionHeight: i32,
        lfCaptionFont: LOGFONTW,
        iSmCaptionWidth: i32,
        iSmCaptionHeight: i32,
        lfSmCaptionFont: LOGFONTW,
        iMenuWidth: i32,
        iMenuHeight: i32,
        lfMenuFont: LOGFONTW,
        lfStatusFont: LOGFONTW,
        lfMessageFont: LOGFONTW,
        iPaddedBorderWidth: i32,
    }
}

constants! {
    SYNCHRONIZE: u32 = 0x0010_0000;
    WAIT_TIMEOUT: u32 = 258;
    HCF_HIGHCONTRASTON: u32 = 1;
    SPI_GETHIGHCONTRAST: u32 = 0x42;
    SPI_GETNONCLIENTMETRICS: u32 = 0x29;
    SPI_GETWHEELSCROLLLINES: u32 = 0x68;
    SPI_GETWHEELSCROLLCHARS: u32 = 0x6C;
    SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
    TIMER_ALL_ACCESS: u32 = 0x1F_0003;
    QS_ALLINPUT: u32 = 0x1CFF;
    MWMO_INPUTAVAILABLE: u32 = 4;
    REG_SZ: u32 = 1;
    RRF_RT_REG_DWORD: u32 = 0x10;
}

const HIGH_RESOLUTION: u32 = 2;
const CURRENT_USER: usize = 0x8000_0001;

pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16()
        .filter(|unit| *unit != 0)
        .chain(Some(0))
        .collect()
}

pub(super) fn text(units: &[u16]) -> String {
    let end = units
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

pub(crate) fn message_font() -> String {
    let mut metrics = NONCLIENTMETRICSW {
        cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
        ..NONCLIENTMETRICSW::default()
    };
    // SAFETY: the metrics are valid storage with their size.
    unsafe {
        SystemParametersInfoW(
            SPI_GETNONCLIENTMETRICS,
            metrics.cbSize,
            (&raw mut metrics).cast(),
            0,
        )
    };
    text(&metrics.lfMessageFont.lfFaceName)
}

pub(crate) fn parameter(action: u32) -> Option<u32> {
    let mut value = 0_u32;
    // SAFETY: each action that this crate asks for stores one number.
    let found = unsafe { SystemParametersInfoW(action, 0, (&raw mut value).cast(), 0) };
    (found != 0).then_some(value)
}

pub(crate) fn high_contrast() -> bool {
    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..HIGHCONTRASTW::default()
    };
    // SAFETY: the structure is valid storage with its size.
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            (&raw mut contrast).cast(),
            0,
        )
    };
    contrast.dwFlags & HCF_HIGHCONTRASTON != 0
}

pub(crate) fn user_locale() -> String {
    let mut name = [0_u16; 85];
    // SAFETY: the name is valid storage with its length.
    unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
    text(&name)
}

pub(super) fn module() -> *mut c_void {
    // SAFETY: a null name means the program, and the handle needs no release.
    unsafe { GetModuleHandleW(std::ptr::null()) }
}

fn current_user() -> *mut c_void {
    CURRENT_USER as i32 as isize as *mut c_void
}

pub(crate) fn set_user_text(key: &str, name: &str, value: &str) -> bool {
    let (key, name, value) = (wide(key), wide(name), wide(value));
    // SAFETY: the names and the value end with a zero, and the value has the
    // stated size.
    let status = unsafe {
        RegSetKeyValueW(
            current_user(),
            key.as_ptr(),
            name.as_ptr(),
            REG_SZ,
            value.as_ptr().cast(),
            size_of_val(value.as_slice()) as u32,
        )
    };
    status == 0
}

pub(crate) fn user_setting(key: &str, name: &str) -> Option<u32> {
    let (key, name) = (wide(key), wide(name));
    let mut value = 0_u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the names end with a zero, and the value has the stated size.
    let status = unsafe {
        RegGetValueW(
            current_user(),
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut value).cast(),
            &raw mut size,
        )
    };
    (status == 0).then_some(value)
}

pub(crate) fn memory_use() -> Option<(u64, u64)> {
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..PROCESS_MEMORY_COUNTERS::default()
    };
    // SAFETY: the call has no conditions.
    let process = unsafe { GetCurrentProcess() };
    // SAFETY: the counters are valid storage with their size.
    let found = unsafe { K32GetProcessMemoryInfo(process, &raw mut counters, counters.cb) };
    (found != 0).then_some((
        counters.WorkingSetSize as u64,
        counters.PeakWorkingSetSize as u64,
    ))
}

pub(crate) fn is_running(process: u32) -> bool {
    // SAFETY: Windows refuses an identifier without a process.
    let handle = unsafe { OpenProcess(SYNCHRONIZE, 0, process) };
    if handle.is_null() {
        return false;
    }
    // SAFETY: the handle is live.
    let waited = unsafe { WaitForSingleObject(handle, 0) };
    // SAFETY: this function owns the handle.
    unsafe { CloseHandle(handle) };
    waited == WAIT_TIMEOUT
}

pub(crate) fn processor_time() -> Option<Duration> {
    let [mut created, mut ended, mut kernel, mut user] = [FILETIME::default(); 4];
    // SAFETY: the call has no conditions.
    let process = unsafe { GetCurrentProcess() };
    // SAFETY: the four times are valid storage.
    let found = unsafe {
        GetProcessTimes(
            process,
            &raw mut created,
            &raw mut ended,
            &raw mut kernel,
            &raw mut user,
        )
    };
    let ticks =
        |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    (found != 0).then(|| Duration::from_nanos((ticks(kernel) + ticks(user)) * 100))
}

pub(crate) struct UntilExit<T>(Option<T>);

impl<T> UntilExit<T> {
    pub(crate) const fn new(value: T) -> Self {
        Self(Some(value))
    }

    pub(crate) fn get(&self) -> Option<&T> {
        self.0.as_ref()
    }
}

impl<T> Drop for UntilExit<T> {
    fn drop(&mut self) {
        // SAFETY: the call has no conditions.
        if unsafe { RtlDllShutdownInProgress() } != 0 {
            std::mem::forget(self.0.take());
        }
    }
}

pub(crate) struct PreciseTimer(*mut c_void);

impl PreciseTimer {
    pub(crate) fn new() -> Option<Self> {
        [HIGH_RESOLUTION, 0].into_iter().find_map(|flags| {
            // SAFETY: the timer has no name and the default attributes.
            let timer = unsafe {
                CreateWaitableTimerExW(
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    flags,
                    TIMER_ALL_ACCESS,
                )
            };
            (!timer.is_null()).then_some(Self(timer))
        })
    }

    pub(crate) fn wait_for_message(&self, timeout: Duration) {
        let ticks = i64::try_from(timeout.as_nanos() / 100).unwrap_or(i64::MAX);
        let due = -ticks;
        // SAFETY: the timer is live, and the time is valid for the call.
        unsafe { SetWaitableTimer(self.0, &raw const due, 0, None, std::ptr::null_mut(), 0) };
        let limit = u32::try_from(timeout.as_millis())
            .unwrap_or(u32::MAX - 2)
            .saturating_add(2)
            .min(u32::MAX - 1);
        // SAFETY: the one handle is the live timer.
        unsafe {
            MsgWaitForMultipleObjectsEx(
                1,
                &raw const self.0,
                limit,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            )
        };
    }
}

impl Drop for PreciseTimer {
    fn drop(&mut self) {
        // SAFETY: `self` owns the handle.
        unsafe { CloseHandle(self.0) };
    }
}
