#![cfg(windows)]
#![deny(unsafe_code)]

#[allow(unsafe_code)]
mod ffi;
mod native;
mod paint;
pub mod services;
mod text;

pub use ffi::com::HResult;
pub use native::*;
pub use paint::{PaintError, render_offscreen};
pub use text::{WindowsTextShaper, available_font_families, text_shaping_support};
