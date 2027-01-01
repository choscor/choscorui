#![deny(unsafe_code)]

mod backend;
mod clipboard;
mod frame;
#[cfg(target_os = "linux")]
mod imaging;
mod input;
#[cfg(any(target_os = "linux", test))]
mod touch;
mod wayland;
mod x11;
#[cfg(any(target_os = "linux", test))]
mod x11_scale;

pub use backend::*;
pub use clipboard::*;
pub use frame::*;
#[cfg(target_os = "linux")]
pub use imaging::{decode_image, encode_png, image_codecs_support};
pub use input::*;
pub use wayland::*;
pub use x11::*;

#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
mod ffi;
#[cfg(target_os = "linux")]
pub use ffi::LoadError;
#[cfg(target_os = "linux")]
pub use ffi::{CountingAllocator, allocation_count};
#[cfg(target_os = "linux")]
mod process;
#[cfg(target_os = "linux")]
pub use process::{ProcessUsage, ProcessUsageError, process_usage};
#[cfg(target_os = "linux")]
mod native;
#[cfg(target_os = "linux")]
pub use native::*;

#[cfg(target_os = "linux")]
mod gles;
#[cfg(target_os = "linux")]
pub use gles::{GlesError, render_offscreen_gles};
#[cfg(target_os = "linux")]
mod paint;
#[cfg(target_os = "linux")]
mod text;
#[cfg(target_os = "linux")]
pub use paint::{CairoError, pdf_support, render_offscreen, render_pdf};
#[cfg(target_os = "linux")]
pub use text::{
    LinuxTextShaper, add_font_file, available_font_families, set_desktop_font, text_shaping_support,
};

#[cfg(target_os = "linux")]
pub mod atspi;
#[cfg(target_os = "linux")]
pub mod dbus;
#[cfg(target_os = "linux")]
pub mod services;
