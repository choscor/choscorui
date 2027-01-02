use super::macros::{constants, functions, structs};
use super::report_callback_panic;
use super::system::{module, wide};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

type Procedure = unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize;

functions! {
    link "user32" {
        fn AdjustWindowRectExForDpi(
            lpRect: *mut RECT,
            dwStyle: u32,
            bMenu: i32,
            dwExStyle: u32,
            dpi: u32,
        ) -> i32;
        fn ClientToScreen(hWnd: *mut c_void, lpPoint: *mut POINT) -> i32;
        fn CreateWindowExW(
            dwExStyle: u32,
            lpClassName: *const u16,
            lpWindowName: *const u16,
            dwStyle: u32,
            X: i32,
            Y: i32,
            nWidth: i32,
            nHeight: i32,
            hWndParent: *mut c_void,
            hMenu: *mut c_void,
            hInstance: *mut c_void,
            lpParam: *mut c_void,
        ) -> *mut c_void;
        fn DefWindowProcW(hWnd: *mut c_void, Msg: u32, wParam: usize, lParam: isize) -> isize;
        fn DestroyWindow(hWnd: *mut c_void) -> i32;
        fn DispatchMessageW(lpMsg: *const MSG) -> isize;
        fn EnableMenuItem(hMenu: *mut c_void, uIDEnableItem: u32, uEnable: u32) -> i32;
        fn EnableWindow(hWnd: *mut c_void, bEnable: i32) -> i32;
        fn GetActiveWindow() -> *mut c_void;
        fn GetClientRect(hWnd: *mut c_void, lpRect: *mut RECT) -> i32;
        fn GetDpiForSystem() -> u32;
        fn GetDpiForWindow(hwnd: *mut c_void) -> u32;
        fn GetSystemMenu(hWnd: *mut c_void, bRevert: i32) -> *mut c_void;
        fn GetWindowLongPtrW(hWnd: *mut c_void, nIndex: i32) -> isize;
        fn GetWindowPlacement(hWnd: *mut c_void, lpwndpl: *mut WINDOWPLACEMENT) -> i32;
        fn GetWindowRect(hWnd: *mut c_void, lpRect: *mut RECT) -> i32;
        fn IsIconic(hWnd: *mut c_void) -> i32;
        fn IsWindowVisible(hWnd: *mut c_void) -> i32;
        fn IsZoomed(hWnd: *mut c_void) -> i32;
        fn KillTimer(hWnd: *mut c_void, uIDEvent: usize) -> i32;
        fn PeekMessageW(
            lpMsg: *mut MSG,
            hWnd: *mut c_void,
            wMsgFilterMin: u32,
            wMsgFilterMax: u32,
            wRemoveMsg: u32,
        ) -> i32;
        fn PostMessageW(hWnd: *mut c_void, Msg: u32, wParam: usize, lParam: isize) -> i32;
        fn RegisterClassExW(unnamedParam1: *const WNDCLASSEXW) -> u16;
        fn ScreenToClient(hWnd: *mut c_void, lpPoint: *mut POINT) -> i32;
        fn SendMessageW(hWnd: *mut c_void, Msg: u32, wParam: usize, lParam: isize) -> isize;
        fn SetForegroundWindow(hWnd: *mut c_void) -> i32;
        fn SetTimer(
            hWnd: *mut c_void,
            nIDEvent: usize,
            uElapse: u32,
            lpTimerFunc: Option<unsafe extern "system" fn()>,
        ) -> usize;
        fn SetWindowDisplayAffinity(hWnd: *mut c_void, dwAffinity: u32) -> i32;
        fn SetWindowLongPtrW(hWnd: *mut c_void, nIndex: i32, dwNewLong: isize) -> isize;
        fn SetWindowPlacement(hWnd: *mut c_void, lpwndpl: *const WINDOWPLACEMENT) -> i32;
        fn SetWindowPos(
            hWnd: *mut c_void,
            hWndInsertAfter: *mut c_void,
            X: i32,
            Y: i32,
            cx: i32,
            cy: i32,
            uFlags: u32,
        ) -> i32;
        fn SetWindowTextW(hWnd: *mut c_void, lpString: *const u16) -> i32;
        fn ShowWindow(hWnd: *mut c_void, nCmdShow: i32) -> i32;
        fn TranslateMessage(lpMsg: *const MSG) -> i32;
    }
    link "dwmapi" {
        fn DwmSetWindowAttribute(
            hwnd: *mut c_void,
            dwAttribute: u32,
            pvAttribute: *const c_void,
            cbAttribute: u32,
        ) -> i32;
    }
}

structs! {
    #[derive(Eq, PartialEq)]
    struct POINT {
        x: i32,
        y: i32,
    }
    #[derive(Eq, PartialEq)]
    struct RECT {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    struct MSG {
        hwnd: *mut c_void,
        message: u32,
        wParam: usize,
        lParam: isize,
        time: u32,
        pt: POINT,
    }
    struct MINMAXINFO {
        ptReserved: POINT,
        ptMaxSize: POINT,
        ptMaxPosition: POINT,
        ptMinTrackSize: POINT,
        ptMaxTrackSize: POINT,
    }
    struct WINDOWPLACEMENT {
        length: u32,
        flags: u32,
        showCmd: u32,
        ptMinPosition: POINT,
        ptMaxPosition: POINT,
        rcNormalPosition: RECT,
    }
    struct CREATESTRUCTW {
        lpCreateParams: *mut c_void,
        hInstance: *mut c_void,
        hMenu: *mut c_void,
        hwndParent: *mut c_void,
        cy: i32,
        cx: i32,
        y: i32,
        x: i32,
        style: i32,
        lpszName: *const u16,
        lpszClass: *const u16,
        dwExStyle: u32,
    }
    struct WNDCLASSEXW {
        cbSize: u32,
        style: u32,
        lpfnWndProc: Option<Procedure>,
        cbClsExtra: i32,
        cbWndExtra: i32,
        hInstance: *mut c_void,
        hIcon: *mut c_void,
        hCursor: *mut c_void,
        hbrBackground: *mut c_void,
        lpszMenuName: *const u16,
        lpszClassName: *const u16,
        hIconSm: *mut c_void,
    }
}

constants! {
    CW_USEDEFAULT: i32 = i32::MIN;
    GWLP_USERDATA: i32 = -21;
    GWL_STYLE: i32 = -16;
    GWL_EXSTYLE: i32 = -20;
    PM_REMOVE: u32 = 1;
    HTCLIENT: isize = 1;
    HTCAPTION: isize = 2;
    MF_BYCOMMAND: u32 = 0;
    MF_ENABLED: u32 = 0;
    MF_GRAYED: u32 = 1;
    MA_NOACTIVATE: isize = 3;
    SC_CLOSE: u32 = 0xF060;
    SC_KEYMENU: u32 = 0xF100;
    SIZE_MINIMIZED: u32 = 1;
    SWP_NOSIZE: u32 = 1;
    SWP_NOMOVE: u32 = 2;
    SWP_NOZORDER: u32 = 4;
    SWP_NOACTIVATE: u32 = 0x10;
    SWP_FRAMECHANGED: u32 = 0x20;
    SWP_NOOWNERZORDER: u32 = 0x200;
    SW_HIDE: u32 = 0;
    SW_SHOWNORMAL: u32 = 1;
    SW_SHOWMAXIMIZED: u32 = 3;
    SW_SHOWNOACTIVATE: u32 = 4;
    SW_SHOW: u32 = 5;
    SW_MINIMIZE: u32 = 6;
    SW_RESTORE: u32 = 9;
    WDA_NONE: u32 = 0;
    WDA_EXCLUDEFROMCAPTURE: u32 = 0x11;
    WS_CAPTION: u32 = 0x00C0_0000;
    WS_CLIPCHILDREN: u32 = 0x0200_0000;
    WS_MAXIMIZEBOX: u32 = 0x0001_0000;
    WS_MINIMIZEBOX: u32 = 0x0002_0000;
    WS_POPUP: u32 = 0x8000_0000;
    WS_SYSMENU: u32 = 0x0008_0000;
    WS_THICKFRAME: u32 = 0x0004_0000;
    WS_VISIBLE: u32 = 0x1000_0000;
    WS_MAXIMIZE: u32 = 0x0100_0000;
    WS_MINIMIZE: u32 = 0x2000_0000;
    WS_EX_NOACTIVATE: u32 = 0x0800_0000;
    WS_EX_TOOLWINDOW: u32 = 0x80;
    WS_EX_TOPMOST: u32 = 8;
    WM_APP: u32 = 0x8000;
    WM_SETTINGCHANGE: u32 = 0x1A;
    WM_CANCELMODE: u32 = 0x001F;
    WM_CAPTURECHANGED: u32 = 0x0215;
    WM_CHAR: u32 = 0x0102;
    WM_CLOSE: u32 = 0x0010;
    WM_DPICHANGED: u32 = 0x02E0;
    WM_DESTROY: u32 = 2;
    WM_ERASEBKGND: u32 = 0x0014;
    WM_GETOBJECT: u32 = 0x003D;
    WM_GETMINMAXINFO: u32 = 0x0024;
    WM_IME_CHAR: u32 = 0x0286;
    WM_IME_COMPOSITION: u32 = 0x010F;
    WM_IME_ENDCOMPOSITION: u32 = 0x010E;
    WM_IME_SETCONTEXT: u32 = 0x0281;
    WM_IME_STARTCOMPOSITION: u32 = 0x010D;
    WM_KEYDOWN: u32 = 0x0100;
    WM_KEYUP: u32 = 0x0101;
    WM_KILLFOCUS: u32 = 0x0008;
    WM_LBUTTONDOWN: u32 = 0x0201;
    WM_LBUTTONUP: u32 = 0x0202;
    WM_MBUTTONDOWN: u32 = 0x0207;
    WM_MBUTTONUP: u32 = 0x0208;
    WM_MOUSEACTIVATE: u32 = 0x0021;
    WM_MOUSEHWHEEL: u32 = 0x020E;
    WM_MOUSELEAVE: u32 = 0x02A3;
    WM_MOUSEMOVE: u32 = 0x0200;
    WM_MOUSEWHEEL: u32 = 0x020A;
    WM_NCCREATE: u32 = 0x0081;
    WM_NCDESTROY: u32 = 0x0082;
    WM_NCLBUTTONDOWN: u32 = 0x00A1;
    WM_NCRBUTTONDOWN: u32 = 0x00A4;
    WM_NCRBUTTONUP: u32 = 0x00A5;
    WM_PAINT: u32 = 0x000F;
    WM_POINTERCAPTURECHANGED: u32 = 0x024C;
    WM_POINTERDOWN: u32 = 0x0246;
    WM_POINTERUP: u32 = 0x0247;
    WM_POINTERUPDATE: u32 = 0x0245;
    WM_RBUTTONDOWN: u32 = 0x0204;
    WM_RBUTTONUP: u32 = 0x0205;
    WM_SETCURSOR: u32 = 0x0020;
    WM_SETFOCUS: u32 = 0x0007;
    WM_SIZE: u32 = 0x0005;
    WM_SYSCHAR: u32 = 0x0106;
    WM_SYSCOMMAND: u32 = 0x0112;
    WM_SYSKEYDOWN: u32 = 0x0104;
    WM_SYSKEYUP: u32 = 0x0105;
    WM_TIMER: u32 = 0x0113;
    WM_XBUTTONDOWN: u32 = 0x020B;
    WM_XBUTTONUP: u32 = 0x020C;
}

const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const MESSAGE_ONLY: Hwnd = Hwnd(-3_isize as usize);
const CLASS: &str = "ChoscorUI";

static PANICS: AtomicUsize = AtomicUsize::new(0);

impl RECT {
    pub(crate) fn width(&self) -> i32 {
        self.right - self.left
    }

    pub(crate) fn height(&self) -> i32 {
        self.bottom - self.top
    }

    pub(crate) fn moved(self, x: i32, y: i32) -> Self {
        Self {
            left: self.left + x,
            top: self.top + y,
            right: self.right + x,
            bottom: self.bottom + y,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Hwnd(usize);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Order {
    Bottom,
    Normal,
    Topmost,
    Keep,
}

impl Order {
    fn raw(self) -> *mut c_void {
        let value: isize = match self {
            Self::Bottom => 1,
            Self::Normal => -2,
            Self::Topmost => -1,
            Self::Keep => 0,
        };
        value as *mut c_void
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Message {
    pub(crate) id: u32,
    pub(crate) wparam: usize,
    pub(crate) lparam: isize,
}

impl Message {
    pub(crate) fn low_word(value: usize) -> u32 {
        (value & 0xFFFF) as u32
    }

    pub(crate) fn high_word(value: usize) -> u32 {
        ((value >> 16) & 0xFFFF) as u32
    }

    pub(crate) fn point(&self) -> POINT {
        POINT {
            x: i32::from(self.lparam as u16 as i16),
            y: i32::from((self.lparam >> 16) as u16 as i16),
        }
    }

    pub(crate) fn suggested_rect(&self) -> Option<RECT> {
        (self.id == WM_DPICHANGED && self.lparam != 0).then(|| {
            // SAFETY: this message carries a pointer to a rectangle, and only
            // the window procedure makes messages.
            unsafe { *(self.lparam as *const RECT) }
        })
    }

    pub(crate) fn change_limits(&self, change: impl FnOnce(&mut MINMAXINFO)) {
        if self.id == WM_GETMINMAXINFO && self.lparam != 0 {
            // SAFETY: this message carries a pointer to the limits, which
            // the procedure can change until it returns.
            change(unsafe { &mut *(self.lparam as *mut MINMAXINFO) });
        }
    }
}

pub(crate) trait Handler {
    fn message(&self, window: Hwnd, message: &Message) -> Option<isize>;
}

pub(crate) struct Creation<'a> {
    pub(crate) title: &'a str,
    pub(crate) style: u32,
    pub(crate) extended: u32,
    pub(crate) frame: RECT,
    pub(crate) parent: Option<Hwnd>,
}

fn register() -> bool {
    static REGISTERED: OnceLock<bool> = OnceLock::new();
    *REGISTERED.get_or_init(|| {
        let name = wide(CLASS);
        let (large, small) = super::input::icons_of_program();
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedure),
            hInstance: module(),
            lpszClassName: name.as_ptr(),
            hIcon: large,
            hIconSm: small,
            ..WNDCLASSEXW::default()
        };
        // SAFETY: the class and its name are valid for the call, and the
        // procedure lives as long as the program.
        unsafe { RegisterClassExW(&raw const class) != 0 }
    })
}

type Shared = Rc<dyn Handler>;

pub(crate) fn create(creation: &Creation<'_>, handler: Shared) -> Option<Hwnd> {
    if !register() {
        return None;
    }
    let (class, title) = (wide(CLASS), wide(creation.title));
    let frame = creation.frame;
    let state = Box::into_raw(Box::new(handler));
    // SAFETY: the strings end with a zero. The procedure takes the state
    // when the window starts, and a failure before that returns null with
    // the state untouched.
    let window = unsafe {
        CreateWindowExW(
            creation.extended,
            class.as_ptr(),
            title.as_ptr(),
            creation.style,
            frame.left,
            frame.top,
            frame.width(),
            frame.height(),
            creation.parent.map_or(std::ptr::null_mut(), Hwnd::raw),
            std::ptr::null_mut(),
            module(),
            state.cast(),
        )
    };
    (!window.is_null()).then(|| Hwnd::from_raw(window))
}

pub(crate) fn create_message_window(handler: Shared) -> Option<Hwnd> {
    create(
        &Creation {
            title: "",
            style: 0,
            extended: 0,
            frame: RECT::default(),
            parent: Some(MESSAGE_ONLY),
        },
        handler,
    )
}

pub(crate) fn callback_panics() -> usize {
    PANICS.load(Ordering::Relaxed)
}

unsafe extern "system" fn procedure(
    window: *mut c_void,
    id: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if id == WM_NCCREATE {
        // SAFETY: this message carries a pointer to the creation data.
        let creation = unsafe { &*(lparam as *const CREATESTRUCTW) };
        // SAFETY: the window is live, and `create` passed the state.
        unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, creation.lpCreateParams as isize) };
    }
    // SAFETY: the window is live.
    let state = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *mut Shared;
    if !state.is_null() {
        // SAFETY: the state lives until the last message below, and this
        // clone keeps the handler when a nested message ends the window.
        let handler = unsafe { Rc::clone(&*state) };
        let message = Message { id, wparam, lparam };
        let handled = catch_unwind(AssertUnwindSafe(|| {
            handler.message(Hwnd::from_raw(window), &message)
        }));
        if id == WM_NCDESTROY {
            // SAFETY: the window is live until this message returns.
            unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, 0) };
            // SAFETY: this is the last message, and nothing reads the state
            // after the line above.
            drop(unsafe { Box::from_raw(state) });
        }
        match handled {
            Ok(Some(result)) => return result,
            Ok(None) => {}
            Err(_) => {
                PANICS.fetch_add(1, Ordering::Relaxed);
                report_callback_panic("window procedure");
            }
        }
    }
    // SAFETY: these are the arguments of this procedure.
    unsafe { DefWindowProcW(window, id, wparam, lparam) }
}

pub(crate) fn dispatch_waiting_message() -> bool {
    let mut message = MSG::default();
    // SAFETY: the message is valid storage.
    let found =
        unsafe { PeekMessageW(&raw mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) } != 0;
    if found {
        // SAFETY: the message came from the queue of this thread.
        unsafe { TranslateMessage(&raw const message) };
        // SAFETY: as above.
        unsafe { DispatchMessageW(&raw const message) };
    }
    found
}

pub(crate) fn outer_rect(client: RECT, style: u32, extended: u32, dpi: u32) -> RECT {
    let mut rect = client;
    // SAFETY: the rectangle is valid storage.
    unsafe { AdjustWindowRectExForDpi(&raw mut rect, style, 0, extended, dpi) };
    rect
}

pub(crate) fn active_window() -> Option<Hwnd> {
    // SAFETY: the call has no conditions.
    let window = unsafe { GetActiveWindow() };
    (!window.is_null()).then(|| Hwnd::from_raw(window))
}

pub(crate) fn system_dpi() -> u32 {
    // SAFETY: the call has no conditions.
    unsafe { GetDpiForSystem() }.max(1)
}

impl Hwnd {
    pub(super) fn from_raw(raw: *mut c_void) -> Self {
        Self(raw as usize)
    }

    pub(super) fn raw(self) -> *mut c_void {
        self.0 as *mut c_void
    }

    pub(crate) fn destroy(self) {
        // SAFETY: Windows refuses a handle that is not a live window.
        unsafe { DestroyWindow(self.raw()) };
    }

    pub(crate) fn post(self, id: u32, wparam: usize, lparam: isize) -> bool {
        // SAFETY: Windows refuses a handle that is not a live window, and
        // the messages that this crate posts carry no pointers.
        unsafe { PostMessageW(self.raw(), id, wparam, lparam) != 0 }
    }

    pub(crate) fn default(self, message: &Message) -> isize {
        // SAFETY: the message came to the procedure of this window, and the
        // callers change only its flags.
        unsafe { DefWindowProcW(self.raw(), message.id, message.wparam, message.lparam) }
    }

    pub(crate) fn cancel_mode(self) {
        // SAFETY: the message carries no pointers.
        unsafe { SendMessageW(self.raw(), WM_CANCELMODE, 0, 0) };
    }

    pub(crate) fn dpi(self) -> u32 {
        // SAFETY: the call returns zero for a window that does not exist.
        match unsafe { GetDpiForWindow(self.raw()) } {
            0 => 96,
            dpi => dpi,
        }
    }

    pub(crate) fn client_size(self) -> (u32, u32) {
        let mut rect = RECT::default();
        // SAFETY: the rectangle is valid storage.
        unsafe { GetClientRect(self.raw(), &raw mut rect) };
        (rect.width().unsigned_abs(), rect.height().unsigned_abs())
    }

    pub(crate) fn rect(self) -> RECT {
        let mut rect = RECT::default();
        // SAFETY: the rectangle is valid storage.
        unsafe { GetWindowRect(self.raw(), &raw mut rect) };
        rect
    }

    pub(crate) fn to_screen(self, mut point: POINT) -> POINT {
        // SAFETY: the point is valid storage.
        unsafe { ClientToScreen(self.raw(), &raw mut point) };
        point
    }

    pub(crate) fn to_client(self, mut point: POINT) -> POINT {
        // SAFETY: the point is valid storage.
        unsafe { ScreenToClient(self.raw(), &raw mut point) };
        point
    }

    pub(crate) fn show(self, command: u32) {
        // SAFETY: Windows refuses a handle that is not a live window.
        unsafe { ShowWindow(self.raw(), command as i32) };
    }

    pub(crate) fn place(self, rect: RECT, order: Order, flags: u32) {
        let flags = match order {
            Order::Keep => flags | SWP_NOZORDER,
            _ => flags,
        };
        // SAFETY: Windows refuses a handle that is not a live window.
        unsafe {
            SetWindowPos(
                self.raw(),
                order.raw(),
                rect.left,
                rect.top,
                rect.width(),
                rect.height(),
                flags,
            )
        };
    }

    pub(crate) fn set_title(self, title: &str) {
        let title = wide(title);
        // SAFETY: the title ends with a zero.
        unsafe { SetWindowTextW(self.raw(), title.as_ptr()) };
    }

    pub(crate) fn style(self) -> u32 {
        // SAFETY: the call returns zero for a window that does not exist.
        unsafe { GetWindowLongPtrW(self.raw(), GWL_STYLE) as u32 }
    }

    pub(crate) fn extended_style(self) -> u32 {
        // SAFETY: the call returns zero for a window that does not exist.
        unsafe { GetWindowLongPtrW(self.raw(), GWL_EXSTYLE) as u32 }
    }

    pub(crate) fn set_styles(self, style: u32, extended: u32) {
        // SAFETY: the two values are styles, and not pointers.
        unsafe { SetWindowLongPtrW(self.raw(), GWL_STYLE, style as isize) };
        // SAFETY: as above.
        unsafe { SetWindowLongPtrW(self.raw(), GWL_EXSTYLE, extended as isize) };
        self.place(
            RECT::default(),
            Order::Keep,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
        );
    }

    pub(crate) fn is_minimized(self) -> bool {
        // SAFETY: the call accepts each value.
        unsafe { IsIconic(self.raw()) != 0 }
    }

    pub(crate) fn is_maximized(self) -> bool {
        // SAFETY: the call accepts each value.
        unsafe { IsZoomed(self.raw()) != 0 }
    }

    pub(crate) fn is_visible(self) -> bool {
        // SAFETY: the call accepts each value.
        unsafe { IsWindowVisible(self.raw()) != 0 }
    }

    pub(crate) fn placement(self) -> WINDOWPLACEMENT {
        let mut placement = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..WINDOWPLACEMENT::default()
        };
        // SAFETY: the placement is valid storage with its size.
        unsafe { GetWindowPlacement(self.raw(), &raw mut placement) };
        placement
    }

    pub(crate) fn set_placement(self, placement: &WINDOWPLACEMENT) {
        // SAFETY: the placement is valid for the call.
        unsafe { SetWindowPlacement(self.raw(), placement) };
    }

    pub(crate) fn activate(self) {
        // SAFETY: Windows refuses a handle that is not a live window.
        unsafe { SetForegroundWindow(self.raw()) };
    }

    pub(crate) fn set_enabled(self, enabled: bool) {
        // SAFETY: Windows refuses a handle that is not a live window.
        unsafe { EnableWindow(self.raw(), i32::from(enabled)) };
    }

    pub(crate) fn set_owner(self, owner: Option<Hwnd>) {
        const GWLP_HWNDPARENT: i32 = -8;
        let owner = owner.map_or(0, |owner| owner.0 as isize);
        // SAFETY: the value is a window handle or null.
        unsafe { SetWindowLongPtrW(self.raw(), GWLP_HWNDPARENT, owner) };
    }

    pub(crate) fn set_closable(self, closable: bool) {
        // SAFETY: Windows refuses a handle that is not a live window.
        let menu = unsafe { GetSystemMenu(self.raw(), 0) };
        if !menu.is_null() {
            let state = if closable { MF_ENABLED } else { MF_GRAYED };
            // SAFETY: the menu belongs to the live window.
            unsafe { EnableMenuItem(menu, SC_CLOSE, MF_BYCOMMAND | state) };
        }
    }

    pub(crate) fn set_private(self, private: bool) {
        let affinity = if private {
            WDA_EXCLUDEFROMCAPTURE
        } else {
            WDA_NONE
        };
        // SAFETY: Windows refuses a handle that is not a live window.
        unsafe { SetWindowDisplayAffinity(self.raw(), affinity) };
    }

    pub(crate) fn set_dark_title_bar(self, dark: bool) {
        let value = i32::from(dark);
        // SAFETY: the attribute is a number of the stated size.
        unsafe {
            DwmSetWindowAttribute(
                self.raw(),
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&raw const value).cast(),
                size_of::<i32>() as u32,
            )
        };
    }

    pub(crate) fn start_timer(self, id: usize, milliseconds: u32) {
        // SAFETY: the timer has no callback, so it sends messages.
        unsafe { SetTimer(self.raw(), id, milliseconds, None) };
    }

    pub(crate) fn stop_timer(self, id: usize) {
        // SAFETY: Windows refuses a timer that does not exist.
        unsafe { KillTimer(self.raw(), id) };
    }
}
