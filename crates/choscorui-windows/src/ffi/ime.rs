use super::macros::{constants, functions, structs};
use super::window::{Hwnd, POINT, RECT};
use std::ffi::c_void;

functions! {
    link "imm32" {
        fn ImmAssociateContextEx(hWnd: *mut c_void, hIMC: *mut c_void, dwFlags: u32) -> i32;
        fn ImmGetCompositionStringW(
            hIMC: *mut c_void,
            dwIndex: u32,
            lpBuf: *mut c_void,
            dwBufLen: u32,
        ) -> i32;
        fn ImmGetContext(hWnd: *mut c_void) -> *mut c_void;
        fn ImmNotifyIME(hIMC: *mut c_void, dwAction: u32, dwIndex: u32, dwValue: u32) -> i32;
        fn ImmReleaseContext(hWnd: *mut c_void, hIMC: *mut c_void) -> i32;
        fn ImmSetCandidateWindow(hIMC: *mut c_void, lpCandidate: *mut CANDIDATEFORM) -> i32;
        fn ImmSetCompositionWindow(hIMC: *mut c_void, lpCompForm: *mut COMPOSITIONFORM) -> i32;
    }
}

structs! {
    struct COMPOSITIONFORM {
        dwStyle: u32,
        ptCurrentPos: POINT,
        rcArea: RECT,
    }
    struct CANDIDATEFORM {
        dwIndex: u32,
        dwStyle: u32,
        ptCurrentPos: POINT,
        rcArea: RECT,
    }
}

constants! {
    CFS_EXCLUDE: u32 = 0x80;
    CFS_POINT: u32 = 2;
    CPS_CANCEL: u32 = 4;
    GCS_COMPSTR: u32 = 8;
    GCS_CURSORPOS: u32 = 0x80;
    GCS_RESULTSTR: u32 = 0x800;
    IACE_DEFAULT: u32 = 0x10;
    ISC_SHOWUICOMPOSITIONWINDOW: u32 = 0x8000_0000;
    NI_COMPOSITIONSTR: u32 = 0x15;
}

pub(crate) struct InputContext {
    window: Hwnd,
    context: *mut c_void,
}

impl InputContext {
    pub(crate) fn of(window: Hwnd) -> Option<Self> {
        // SAFETY: Windows refuses a handle that is not a live window.
        let context = unsafe { ImmGetContext(window.raw()) };
        (!context.is_null()).then_some(Self { window, context })
    }

    pub(crate) fn text(&self, part: u32) -> Option<String> {
        // SAFETY: an empty buffer asks for the length in bytes.
        let bytes =
            unsafe { ImmGetCompositionStringW(self.context, part, std::ptr::null_mut(), 0) };
        let length = usize::try_from(bytes).ok()? / 2;
        let mut units = vec![0_u16; length];
        // SAFETY: the buffer has the stated length in bytes.
        let bytes = unsafe {
            ImmGetCompositionStringW(
                self.context,
                part,
                units.as_mut_ptr().cast(),
                (length * 2) as u32,
            )
        };
        units.truncate(usize::try_from(bytes).ok()? / 2);
        Some(String::from_utf16_lossy(&units))
    }

    pub(crate) fn cursor(&self) -> usize {
        // SAFETY: this part returns a number and needs no buffer.
        let position = unsafe {
            ImmGetCompositionStringW(self.context, GCS_CURSORPOS, std::ptr::null_mut(), 0)
        };
        usize::try_from(position & 0xFFFF).unwrap_or_default()
    }

    pub(crate) fn cancel(&self) {
        // SAFETY: the context is live.
        unsafe { ImmNotifyIME(self.context, NI_COMPOSITIONSTR, CPS_CANCEL, 0) };
    }

    pub(crate) fn place(&self, caret: RECT) {
        let at = POINT {
            x: caret.left,
            y: caret.top,
        };
        let mut composition = COMPOSITIONFORM {
            dwStyle: CFS_POINT,
            ptCurrentPos: at,
            rcArea: RECT::default(),
        };
        // SAFETY: the context is live, and the form is valid for the call.
        unsafe { ImmSetCompositionWindow(self.context, &raw mut composition) };
        let mut candidates = CANDIDATEFORM {
            dwIndex: 0,
            dwStyle: CFS_EXCLUDE,
            ptCurrentPos: at,
            rcArea: caret,
        };
        // SAFETY: as above.
        unsafe { ImmSetCandidateWindow(self.context, &raw mut candidates) };
    }
}

impl Drop for InputContext {
    fn drop(&mut self) {
        // SAFETY: the context came from this window.
        unsafe { ImmReleaseContext(self.window.raw(), self.context) };
    }
}

pub(crate) fn enable(window: Hwnd, enabled: bool) {
    let flags = if enabled { IACE_DEFAULT } else { 0 };
    // SAFETY: a null context with these flags selects the default context
    // of the window or none.
    unsafe { ImmAssociateContextEx(window.raw(), std::ptr::null_mut(), flags) };
}
