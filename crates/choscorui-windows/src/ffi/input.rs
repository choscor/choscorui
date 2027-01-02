use super::clipboard::path_units;
use super::macros::{constants, functions, structs};
use super::window::{Hwnd, POINT};
use std::ffi::c_void;
use std::rc::Rc;

functions! {
    link "user32" {
        fn CopyIcon(hIcon: *mut c_void) -> *mut c_void;
        fn CreateIconIndirect(piconinfo: *const ICONINFO) -> *mut c_void;
        fn DestroyIcon(hIcon: *mut c_void) -> i32;
        fn GetCursorPos(lpPoint: *mut POINT) -> i32;
        fn GetKeyState(nVirtKey: i32) -> i16;
        fn GetPointerPenInfo(pointerId: u32, penInfo: *mut POINTER_PEN_INFO) -> i32;
        fn LoadCursorW(hInstance: *mut c_void, lpCursorName: *const u16) -> *mut c_void;
        fn LoadIconW(hInstance: *mut c_void, lpIconName: *const u16) -> *mut c_void;
        fn MapVirtualKeyW(uCode: u32, uMapType: u32) -> u32;
        fn MessageBeep(uType: u32) -> i32;
        fn ReleaseCapture() -> i32;
        fn SetCapture(hWnd: *mut c_void) -> *mut c_void;
        fn SetCursor(hCursor: *mut c_void) -> *mut c_void;
        fn TrackMouseEvent(lpEventTrack: *mut TRACKMOUSEEVENT) -> i32;
    }
    link "shell32" {
        fn ExtractIconExW(
            lpszFile: *const u16,
            nIconIndex: i32,
            phiconLarge: *mut *mut c_void,
            phiconSmall: *mut *mut c_void,
            nIcons: u32,
        ) -> u32;
    }
    link "gdi32" {
        fn CreateBitmap(
            nWidth: i32,
            nHeight: i32,
            nPlanes: u32,
            nBitCount: u32,
            lpBits: *const c_void,
        ) -> *mut c_void;
        fn DeleteObject(ho: *mut c_void) -> i32;
    }
}

structs! {
    struct ICONINFO {
        fIcon: i32,
        xHotspot: u32,
        yHotspot: u32,
        hbmMask: *mut c_void,
        hbmColor: *mut c_void,
    }
    struct TRACKMOUSEEVENT {
        cbSize: u32,
        dwFlags: u32,
        hwndTrack: *mut c_void,
        dwHoverTime: u32,
    }
    struct POINTER_INFO {
        pointerType: u32,
        pointerId: u32,
        frameId: u32,
        pointerFlags: u32,
        sourceDevice: *mut c_void,
        hwndTarget: *mut c_void,
        ptPixelLocation: POINT,
        ptHimetricLocation: POINT,
        ptPixelLocationRaw: POINT,
        ptHimetricLocationRaw: POINT,
        dwTime: u32,
        historyCount: u32,
        InputData: i32,
        dwKeyStates: u32,
        PerformanceCount: u64,
        ButtonChangeType: u32,
    }
    struct POINTER_PEN_INFO {
        pointerInfo: POINTER_INFO,
        penFlags: u32,
        penMask: u32,
        pressure: u32,
        rotation: u32,
        tiltX: i32,
        tiltY: i32,
    }
}

constants! {
    MAPVK_VK_TO_CHAR: u32 = 2;
    MAPVK_VK_TO_VSC: u32 = 0;
    PEN_FLAG_INVERTED: u32 = 2;
    PEN_FLAG_ERASER: u32 = 4;
    PEN_MASK_PRESSURE: u32 = 1;
    POINTER_FLAG_INCONTACT: u32 = 4;
    POINTER_FLAG_SECONDBUTTON: u32 = 0x20;
    POINTER_FLAG_CANCELED: u32 = 0x8000;
    TME_LEAVE: u32 = 2;
    VK_LBUTTON: u32 = 0x01;
    VK_BACK: u32 = 0x08;
    VK_TAB: u32 = 0x09;
    VK_RETURN: u32 = 0x0D;
    VK_SHIFT: u32 = 0x10;
    VK_CONTROL: u32 = 0x11;
    VK_MENU: u32 = 0x12;
    VK_CAPITAL: u32 = 0x14;
    VK_ESCAPE: u32 = 0x1B;
    VK_SPACE: u32 = 0x20;
    VK_PRIOR: u32 = 0x21;
    VK_NEXT: u32 = 0x22;
    VK_END: u32 = 0x23;
    VK_HOME: u32 = 0x24;
    VK_LEFT: u32 = 0x25;
    VK_UP: u32 = 0x26;
    VK_RIGHT: u32 = 0x27;
    VK_DOWN: u32 = 0x28;
    VK_DELETE: u32 = 0x2E;
    VK_LWIN: u32 = 0x5B;
    VK_RWIN: u32 = 0x5C;
    VK_APPS: u32 = 0x5D;
    VK_F1: u32 = 0x70;
    VK_F4: u32 = 0x73;
    VK_F24: u32 = 0x87;
    VK_LCONTROL: u32 = 0xA2;
    VK_RMENU: u32 = 0xA5;
    VK_PROCESSKEY: u32 = 0xE5;
    VK_PACKET: u32 = 0xE7;
    WHEEL_DELTA: u32 = 120;
    XBUTTON1: u32 = 1;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SystemCursor {
    Arrow = 32512,
    IBeam = 32513,
    Cross = 32515,
    NorthWestSouthEast = 32642,
    NorthEastSouthWest = 32643,
    WestEast = 32644,
    NorthSouth = 32645,
    EachDirection = 32646,
    No = 32648,
    Hand = 32649,
}

const IDI_APPLICATION: usize = 32512;

struct Owned(*mut c_void);

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: this value owns the cursor or the icon, and Windows keeps the picture
        // of a cursor that shows now.
        unsafe { DestroyIcon(self.0) };
    }
}

fn picture(
    (width, height): (u32, u32),
    pixels: &[u8],
    icon: i32,
    (x, y): (u32, u32),
) -> Option<Owned> {
    let row = width.div_ceil(16) as usize * 2;
    let mask = vec![0_u8; row * height as usize];
    let color = bitmap((width, height), 32, pixels)?;
    let mask = bitmap((width, height), 1, &mask)?;
    let info = ICONINFO {
        fIcon: icon,
        xHotspot: x,
        yHotspot: y,
        hbmMask: mask.0,
        hbmColor: color.0,
    };
    // SAFETY: the two bitmaps live through the call, which copies them.
    let handle = unsafe { CreateIconIndirect(&raw const info) };
    (!handle.is_null()).then(|| Owned(handle))
}

pub(super) fn icons_of_program() -> (*mut c_void, *mut c_void) {
    let (mut large, mut small) = (std::ptr::null_mut(), std::ptr::null_mut());
    if let Ok(program) = std::env::current_exe() {
        let program = path_units(&program);
        // SAFETY: the path ends with a zero, and there is storage for one
        // icon of each size.
        unsafe { ExtractIconExW(program.as_ptr(), 0, &raw mut large, &raw mut small, 1) };
    }
    (large, small)
}

pub(crate) struct Icon(Owned);

impl Icon {
    pub(crate) fn of_program() -> Option<Self> {
        let (large, small) = icons_of_program();
        let _large = (!large.is_null()).then(|| Owned(large));
        if !small.is_null() {
            return Some(Self(Owned(small)));
        }
        let name = IDI_APPLICATION as *const u16;
        // SAFETY: the name is the number of a system icon.
        let shared = unsafe { LoadIconW(std::ptr::null_mut(), name) };
        // SAFETY: the system icon is null or live.
        let copy = unsafe { CopyIcon(shared) };
        (!copy.is_null()).then(|| Self(Owned(copy)))
    }

    pub(crate) fn from_bgra(size: (u32, u32), pixels: &[u8]) -> Option<Self> {
        picture(size, pixels, 1, (0, 0)).map(Self)
    }

    pub(super) fn as_raw(&self) -> *mut c_void {
        self.0.0
    }
}

#[derive(Clone)]
pub(crate) struct Cursor {
    handle: *mut c_void,
    _owner: Option<Rc<Owned>>,
}

impl Cursor {
    pub(crate) fn system(shape: SystemCursor) -> Self {
        let name = shape as usize as *const u16;
        // SAFETY: the name is the number of a system cursor, which needs no
        // release.
        let handle = unsafe { LoadCursorW(std::ptr::null_mut(), name) };
        Self {
            handle,
            _owner: None,
        }
    }

    pub(crate) fn from_bgra(
        (width, height): (u32, u32),
        pixels: &[u8],
        (x, y): (u32, u32),
    ) -> Option<Self> {
        let owner = picture((width, height), pixels, 0, (x, y))?;
        Some(Self {
            handle: owner.0,
            _owner: Some(Rc::new(owner)),
        })
    }

    pub(crate) fn apply(&self) {
        // SAFETY: this value keeps the cursor.
        unsafe { SetCursor(self.handle) };
    }
}

pub(super) struct Picture(*mut c_void);

impl Picture {
    pub(super) fn as_raw(&self) -> *mut c_void {
        self.0
    }

    pub(super) fn into_raw(self) -> *mut c_void {
        std::mem::ManuallyDrop::new(self).0
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        // SAFETY: this value owns the bitmap.
        unsafe { DeleteObject(self.0) };
    }
}

pub(super) fn drag_bitmap(size: (u32, u32), bgra: &[u8]) -> Option<Picture> {
    bitmap(size, 32, bgra)
}

fn bitmap((width, height): (u32, u32), depth: u32, bits: &[u8]) -> Option<Picture> {
    let row = (width as usize * depth as usize).div_ceil(16) * 2;
    if bits.len() != row * height as usize {
        return None;
    }
    // SAFETY: the bits hold each row, which the check above ensures.
    let bitmap =
        unsafe { CreateBitmap(width as i32, height as i32, 1, depth, bits.as_ptr().cast()) };
    (!bitmap.is_null()).then_some(Picture(bitmap))
}

pub(crate) fn is_down(key: u32) -> bool {
    // SAFETY: the call accepts each value.
    unsafe { GetKeyState(key as i32) < 0 }
}

pub(crate) fn is_locked(key: u32) -> bool {
    // SAFETY: the call accepts each value.
    unsafe { GetKeyState(key as i32) & 1 != 0 }
}

pub(crate) fn key_character(key: u32) -> Option<char> {
    const DEAD: u32 = 0x8000_0000;
    // SAFETY: the call accepts each value.
    let mapped = unsafe { MapVirtualKeyW(key, MAPVK_VK_TO_CHAR) };
    char::from_u32(mapped & !DEAD).filter(|character| !character.is_control())
}

pub(crate) fn scan_code(key: u32) -> u32 {
    // SAFETY: the call accepts each value.
    unsafe { MapVirtualKeyW(key, MAPVK_VK_TO_VSC) }
}

pub(crate) fn cursor_position() -> POINT {
    let mut point = POINT::default();
    // SAFETY: the point is valid storage.
    unsafe { GetCursorPos(&raw mut point) };
    point
}

pub(crate) fn beep() {
    // SAFETY: the call has no conditions.
    unsafe { MessageBeep(0) };
}

pub(crate) fn release_capture() {
    // SAFETY: the call has no conditions.
    unsafe { ReleaseCapture() };
}

pub(crate) fn pen(pointer: u32) -> Option<POINTER_PEN_INFO> {
    let mut info = POINTER_PEN_INFO::default();
    // SAFETY: the information is valid storage, and Windows refuses an
    // identifier that is not a pen.
    (unsafe { GetPointerPenInfo(pointer, &raw mut info) } != 0).then_some(info)
}

impl Hwnd {
    pub(crate) fn capture_pointer(self) {
        // SAFETY: Windows refuses a handle that is not a live window.
        unsafe { SetCapture(self.raw()) };
    }

    pub(crate) fn track_leave(self) {
        let mut track = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.raw(),
            dwHoverTime: 0,
        };
        // SAFETY: the structure is valid and has its size.
        unsafe { TrackMouseEvent(&raw mut track) };
    }
}
