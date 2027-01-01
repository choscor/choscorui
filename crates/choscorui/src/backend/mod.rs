#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::platform;
#[cfg(target_os = "macos")]
pub(crate) use macos::{NativeMenu, NativeWindow, Platform, capabilities, window_support};

#[cfg(not(target_os = "macos"))]
mod none;
#[cfg(not(target_os = "macos"))]
pub use none::platform;
#[cfg(not(target_os = "macos"))]
pub(crate) use none::{NativeMenu, NativeWindow, Platform, capabilities, window_support};
