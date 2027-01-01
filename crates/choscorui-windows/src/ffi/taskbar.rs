use super::com::{Guid, HResult, Unknown};
use super::imaging::create_instance;
use super::input::Icon;
use super::macros::{constants, functions, interfaces, structs};
use super::system::wide;
use super::window::{Hwnd, RECT};
use std::ffi::c_void;
use std::ptr::null_mut;

functions! {
    link "shell32" {
        fn Shell_NotifyIconW(dwMessage: u32, lpData: *mut NOTIFYICONDATAW) -> i32;
        fn Shell_NotifyIconGetRect(
            identifier: *const NOTIFYICONIDENTIFIER,
            iconLocation: *mut RECT,
        ) -> HResult;
    }
    link "user32" {
        fn AppendMenuW(
            hMenu: *mut c_void,
            uFlags: u32,
            uIDNewItem: usize,
            lpNewItem: *const u16,
        ) -> i32;
        fn CreatePopupMenu() -> *mut c_void;
        fn DestroyMenu(hMenu: *mut c_void) -> i32;
        fn FlashWindowEx(pfwi: *mut FLASHWINFO) -> i32;
        fn RegisterWindowMessageW(lpString: *const u16) -> u32;
        fn TrackPopupMenuEx(
            hMenu: *mut c_void,
            uFlags: u32,
            x: i32,
            y: i32,
            hwnd: *mut c_void,
            lptpm: *mut c_void,
        ) -> i32;
    }
}

structs! {
    struct FLASHWINFO {
        cbSize: u32,
        hwnd: *mut c_void,
        dwFlags: u32,
        uCount: u32,
        dwTimeout: u32,
    }
    struct NOTIFYICONDATAW {
        cbSize: u32,
        hWnd: *mut c_void,
        uID: u32,
        uFlags: u32,
        uCallbackMessage: u32,
        hIcon: *mut c_void,
        szTip: [u16; 128],
        dwState: u32,
        dwStateMask: u32,
        szInfo: [u16; 256],
        uVersion: u32,
        szInfoTitle: [u16; 64],
        dwInfoFlags: u32,
        guidItem: Guid,
        hBalloonIcon: *mut c_void,
    }
    struct NOTIFYICONIDENTIFIER {
        cbSize: u32,
        hWnd: *mut c_void,
        uID: u32,
        guidItem: Guid,
    }
}

constants! {
    FLASHW_TIMERNOFG: u32 = 12;
    FLASHW_TRAY: u32 = 2;
    MF_CHECKED: u32 = 8;
    MF_GRAYED: u32 = 1;
    MF_POPUP: u32 = 0x10;
    MF_SEPARATOR: u32 = 0x800;
    NIF_ICON: u32 = 2;
    NIF_MESSAGE: u32 = 1;
    NIF_SHOWTIP: u32 = 0x80;
    NIF_TIP: u32 = 4;
    NIM_ADD: u32 = 0;
    NIM_DELETE: u32 = 2;
    NIM_MODIFY: u32 = 1;
    NIM_SETVERSION: u32 = 4;
    NIN_KEYSELECT: u32 = 0x401;
    NIN_SELECT: u32 = 0x400;
    NOTIFYICON_VERSION_4: u32 = 4;
    TBPF_NOPROGRESS: u32 = 0;
    TBPF_NORMAL: u32 = 2;
    TPM_NONOTIFY: u32 = 0x80;
    TPM_RETURNCMD: u32 = 0x100;
    TPM_RIGHTBUTTON: u32 = 2;
    WM_CONTEXTMENU: u32 = 0x7B;
}

interfaces! {
    interface ITaskbarList3: Unknown = "ea1afb91-9e28-4b86-90e9-9e9f8a5eefaf" {
        3 => fn HrInit() -> HResult;
        9 => fn SetProgressValue(hwnd: *mut c_void, ullCompleted: u64, ullTotal: u64) -> HResult;
        10 => fn SetProgressState(hwnd: *mut c_void, tbpFlags: u32) -> HResult;
        18 => fn SetOverlayIcon(
            hwnd: *mut c_void,
            hIcon: *mut c_void,
            pszDescription: *const u16,
        ) -> HResult;
    }
}

const TASKBAR: Guid = Guid::parse("56fdf344-fd6d-11d0-958a-006097c9a090");
const STEPS: u64 = 10_000;

pub(crate) fn shared_message(name: &str) -> u32 {
    let name = wide(name);
    // SAFETY: the name ends with a zero.
    unsafe { RegisterWindowMessageW(name.as_ptr()) }
}

pub(crate) struct TaskbarButtons(ITaskbarList3);

impl TaskbarButtons {
    pub(crate) fn new() -> Result<Self, HResult> {
        // SAFETY: the shell runs this class in the process.
        let list: ITaskbarList3 = unsafe { create_instance(&TASKBAR) }?;
        // SAFETY: the call has no conditions.
        unsafe { list.HrInit() }.ok()?;
        Ok(Self(list))
    }

    pub(crate) fn set_progress(&self, window: Hwnd, fraction: Option<f64>) -> Result<(), HResult> {
        let Some(fraction) = fraction else {
            // SAFETY: the window is a handle of this process.
            return unsafe { self.0.SetProgressState(window.raw(), TBPF_NOPROGRESS) }.ok();
        };
        // SAFETY: as above.
        unsafe { self.0.SetProgressState(window.raw(), TBPF_NORMAL) }.ok()?;
        let done = (fraction.clamp(0.0, 1.0) * STEPS as f64) as u64;
        // SAFETY: as above.
        unsafe { self.0.SetProgressValue(window.raw(), done, STEPS) }.ok()
    }

    pub(crate) fn set_badge(
        &self,
        window: Hwnd,
        badge: Option<(&Icon, &str)>,
    ) -> Result<(), HResult> {
        let (icon, text) = badge.map_or((null_mut(), ""), |(icon, text)| (icon.as_raw(), text));
        let text = wide(text);
        // SAFETY: the icon is null or live, and the text ends with a zero.
        unsafe { self.0.SetOverlayIcon(window.raw(), icon, text.as_ptr()) }.ok()
    }
}

pub(crate) fn flash(window: Hwnd, count: Option<u32>) {
    let mut flash = FLASHWINFO {
        cbSize: size_of::<FLASHWINFO>() as u32,
        hwnd: window.raw(),
        dwFlags: match count {
            Some(_) => FLASHW_TRAY,
            None => FLASHW_TRAY | FLASHW_TIMERNOFG,
        },
        uCount: count.unwrap_or(u32::MAX),
        dwTimeout: 0,
    };
    // SAFETY: the structure is valid storage with its size.
    unsafe { FlashWindowEx(&raw mut flash) };
}

pub(crate) struct NotifyIcon {
    window: Hwnd,
    id: u32,
}

impl NotifyIcon {
    pub(crate) fn add(
        window: Hwnd,
        id: u32,
        callback: u32,
        icon: &Icon,
        tooltip: &str,
    ) -> Option<Self> {
        let item = Self { window, id };
        let mut data = item.data(icon, tooltip);
        data.uFlags |= NIF_MESSAGE;
        data.uCallbackMessage = callback;
        // SAFETY: the data is valid storage with its size.
        if unsafe { Shell_NotifyIconW(NIM_ADD, &raw mut data) } == 0 {
            return None;
        }
        data.uVersion = NOTIFYICON_VERSION_4;
        // SAFETY: as above.
        unsafe { Shell_NotifyIconW(NIM_SETVERSION, &raw mut data) };
        Some(item)
    }

    fn data(&self, icon: &Icon, tooltip: &str) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window.raw(),
            uID: self.id,
            uFlags: NIF_ICON | NIF_TIP | NIF_SHOWTIP,
            hIcon: icon.as_raw(),
            ..NOTIFYICONDATAW::default()
        };
        let room = data.szTip.len() - 1;
        let mut length = 0;
        for letter in tooltip.chars().filter(|letter| *letter != '\0') {
            if length + letter.len_utf16() > room {
                break;
            }
            length += letter.encode_utf16(&mut data.szTip[length..]).len();
        }
        data
    }

    pub(crate) fn change(&self, icon: &Icon, tooltip: &str) -> bool {
        let mut data = self.data(icon, tooltip);
        // SAFETY: the data is valid storage with its size.
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &raw mut data) != 0 }
    }

    pub(crate) fn rect(&self) -> Option<RECT> {
        let item = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: self.window.raw(),
            uID: self.id,
            guidItem: Guid::default(),
        };
        let mut rect = RECT::default();
        // SAFETY: both structures are valid storage.
        let found = unsafe { Shell_NotifyIconGetRect(&raw const item, &raw mut rect) };
        found.ok().is_ok().then_some(rect)
    }
}

impl Drop for NotifyIcon {
    fn drop(&mut self) {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window.raw(),
            uID: self.id,
            ..NOTIFYICONDATAW::default()
        };
        // SAFETY: the data is valid storage with its size.
        unsafe { Shell_NotifyIconW(NIM_DELETE, &raw mut data) };
    }
}

pub(crate) struct PopupMenu(*mut c_void);

impl PopupMenu {
    pub(crate) fn new() -> Option<Self> {
        // SAFETY: the call has no conditions.
        let menu = unsafe { CreatePopupMenu() };
        (!menu.is_null()).then_some(Self(menu))
    }

    fn append(&self, flags: u32, id: usize, text: &str) -> bool {
        let text = wide(text);
        // SAFETY: the menu is live, and the text ends with a zero.
        unsafe { AppendMenuW(self.0, flags, id, text.as_ptr()) != 0 }
    }

    pub(crate) fn add_item(&self, id: usize, text: &str, enabled: bool, checked: bool) -> bool {
        let gray = if enabled { 0 } else { MF_GRAYED };
        let mark = if checked { MF_CHECKED } else { 0 };
        self.append(gray | mark, id, text)
    }

    pub(crate) fn add_separator(&self) -> bool {
        self.append(MF_SEPARATOR, 0, "")
    }

    pub(crate) fn add_menu(&self, text: &str, menu: Self) -> bool {
        let added = self.append(MF_POPUP, menu.0.expose_provenance(), text);
        if added {
            std::mem::forget(menu);
        }
        added
    }

    pub(crate) fn choose(&self, window: Hwnd, (x, y): (i32, i32)) -> usize {
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        // SAFETY: the menu and the window are live, and the last argument can
        // be null.
        let id = unsafe { TrackPopupMenuEx(self.0, flags, x, y, window.raw(), null_mut()) };
        usize::try_from(id).unwrap_or(0)
    }
}

impl Drop for PopupMenu {
    fn drop(&mut self) {
        // SAFETY: this value owns the menu and the menus inside it.
        unsafe { DestroyMenu(self.0) };
    }
}
