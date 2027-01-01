#![cfg(windows)]
#![deny(unsafe_code)]

mod accessibility;
#[allow(unsafe_code)]
mod ffi;
mod imaging;
mod native;
mod paint;
mod printing;
pub mod services;
mod text;

pub use accessibility::AccessibleWindow;
pub use ffi::com::HResult;
pub use imaging::{decode_image, encode_png, image_codecs_support};
pub use native::*;
pub use paint::{PaintError, render_offscreen};
pub use text::{
    WindowsTextShaper, add_font_file, available_font_families, font_files_support,
    text_shaping_support,
};
