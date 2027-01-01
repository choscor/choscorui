use super::macros::{constants, functions};
use super::window::Hwnd;
use std::ffi::{OsStr, OsString, c_void};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

functions! {
    link "kernel32" {
        fn GlobalAlloc(uFlags: u32, dwBytes: usize) -> *mut c_void;
        fn GlobalFree(hMem: *mut c_void) -> *mut c_void;
        fn GlobalLock(hMem: *mut c_void) -> *mut c_void;
        fn GlobalSize(hMem: *mut c_void) -> usize;
        fn GlobalUnlock(hMem: *mut c_void) -> i32;
    }
    link "user32" {
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn GetClipboardData(uFormat: u32) -> *mut c_void;
        fn GetClipboardSequenceNumber() -> u32;
        fn IsClipboardFormatAvailable(format: u32) -> i32;
        fn OpenClipboard(hWndNewOwner: *mut c_void) -> i32;
        fn RegisterClipboardFormatW(lpszFormat: *const u16) -> u32;
        fn SetClipboardData(uFormat: u32, hMem: *mut c_void) -> *mut c_void;
    }
}

constants! {
    CF_DIB: u32 = 8;
    CF_HDROP: u32 = 15;
    CF_UNICODETEXT: u32 = 13;
    GMEM_MOVEABLE: u32 = 2;
}

const OPEN_ATTEMPTS: u32 = 10;
const OPEN_DELAY: Duration = Duration::from_millis(5);

pub(crate) struct Global(*mut c_void);

impl Global {
    pub(crate) fn new(bytes: &[u8]) -> Option<Self> {
        // SAFETY: the call has no conditions.
        let raw = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) };
        let memory = (!raw.is_null()).then_some(Self(raw))?;
        // SAFETY: the value owns the live block.
        let target = unsafe { GlobalLock(raw) };
        if target.is_null() {
            return None;
        }
        // SAFETY: the block has room for the bytes, and nothing else uses it.
        unsafe { target.cast::<u8>().copy_from(bytes.as_ptr(), bytes.len()) };
        // SAFETY: the block is locked.
        unsafe { GlobalUnlock(raw) };
        Some(memory)
    }

    /// # Safety
    ///
    /// `raw` must be null or a live block whose ownership moves to the value.
    pub(super) unsafe fn from_raw(raw: *mut c_void) -> Option<Self> {
        (!raw.is_null()).then_some(Self(raw))
    }

    pub(super) fn as_raw(&self) -> *mut c_void {
        self.0
    }

    pub(crate) fn into_raw(self) -> *mut c_void {
        std::mem::ManuallyDrop::new(self).0
    }
}

impl Drop for Global {
    fn drop(&mut self) {
        // SAFETY: the value owns the block.
        unsafe { GlobalFree(self.0) };
    }
}

/// # Safety
///
/// `raw` must be null or a live global block.
pub(super) unsafe fn global_bytes(raw: *mut c_void) -> Option<Vec<u8>> {
    if raw.is_null() {
        return None;
    }
    // SAFETY: the caller passes a live block.
    let size = unsafe { GlobalSize(raw) };
    // SAFETY: as above.
    let source = unsafe { GlobalLock(raw) };
    if source.is_null() {
        return None;
    }
    // SAFETY: the locked block holds `size` bytes, and the copy ends before
    // the unlock.
    let bytes = unsafe { std::slice::from_raw_parts(source.cast::<u8>(), size) }.to_vec();
    // SAFETY: the block is locked.
    unsafe { GlobalUnlock(raw) };
    Some(bytes)
}

pub(crate) fn format(name: &str) -> u32 {
    let name = wide(OsStr::new(name));
    // SAFETY: the name ends with a zero.
    unsafe { RegisterClipboardFormatW(name.as_ptr()) }
}

pub(crate) fn sequence_number() -> u32 {
    // SAFETY: the call has no conditions.
    unsafe { GetClipboardSequenceNumber() }
}

pub(crate) struct Clipboard(());

impl Clipboard {
    pub(crate) fn open(owner: Hwnd) -> Option<Self> {
        for attempt in 0..OPEN_ATTEMPTS {
            if attempt > 0 {
                std::thread::sleep(OPEN_DELAY);
            }
            // SAFETY: the owner is a window of this thread.
            if unsafe { OpenClipboard(owner.raw()) } != 0 {
                return Some(Self(()));
            }
        }
        None
    }

    pub(crate) fn clear(&self) -> bool {
        // SAFETY: this thread has the clipboard open.
        unsafe { EmptyClipboard() != 0 }
    }

    pub(crate) fn has(&self, format: u32) -> bool {
        // SAFETY: the call has no conditions.
        unsafe { IsClipboardFormatAvailable(format) != 0 }
    }

    pub(crate) fn set(&self, format: u32, bytes: &[u8]) -> bool {
        let Some(memory) = Global::new(bytes) else {
            return false;
        };
        let raw = memory.into_raw();
        // SAFETY: this thread has the clipboard open, and the block is live.
        if unsafe { SetClipboardData(format, raw) }.is_null() {
            drop(Global(raw));
            return false;
        }
        true
    }

    pub(crate) fn get(&self, format: u32) -> Option<Vec<u8>> {
        // SAFETY: this thread has the clipboard open.
        let raw = unsafe { GetClipboardData(format) };
        // SAFETY: the clipboard keeps the block while it is open. The formats
        // that this crate reads are global blocks.
        unsafe { global_bytes(raw) }
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        // SAFETY: this thread has the clipboard open.
        unsafe { CloseClipboard() };
    }
}

pub(crate) fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

pub(crate) fn path_units(path: &Path) -> Vec<u16> {
    wide(path.as_os_str())
}

pub(crate) fn path_from_units(units: &[u16]) -> PathBuf {
    PathBuf::from(OsString::from_wide(units))
}
