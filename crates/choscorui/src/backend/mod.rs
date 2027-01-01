#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::platform;
#[cfg(target_os = "macos")]
pub(crate) use macos::{NativeMenu, NativeWindow, Platform, capabilities, window_support};

#[cfg(target_os = "linux")]
use choscorui_linux as system;
#[cfg(windows)]
use choscorui_windows as system;
#[cfg(any(target_os = "linux", windows))]
mod desktop;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::platform;
#[cfg(target_os = "linux")]
use linux::set_title_bar_scheme;
#[cfg(target_os = "linux")]
pub(crate) use linux::{NativeMenu, NativeWindow, Platform, capabilities, window_support};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::platform;
#[cfg(windows)]
use windows::set_title_bar_scheme;
#[cfg(windows)]
pub(crate) use windows::{NativeMenu, NativeWindow, Platform, capabilities, window_support};

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod none;
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub use none::platform;
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub(crate) use none::{NativeMenu, NativeWindow, Platform, capabilities, window_support};

#[derive(Clone, Debug, Default)]
pub(crate) struct Delivery {
    pub(crate) focused: bool,
    pub(crate) close_requested: bool,
    pub(crate) closed: bool,
    pub(crate) blocked: bool,
    pub(crate) drag_failed: Option<String>,
}
