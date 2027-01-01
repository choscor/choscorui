mod bidi;
mod breaks;
pub(crate) mod fonts;
mod shape;

use crate::ffi::{fontconfig, freetype::FreeType, harfbuzz::HarfBuzz};
use choscorui_core::{Support, TextLayout, TextLayoutError, TextShaper, TextStyle};

pub use fonts::{add_font_file, set_desktop_font};

#[derive(Clone, Copy, Debug, Default)]
pub struct LinuxTextShaper;

impl TextShaper for LinuxTextShaper {
    fn shape(
        &self,
        text: &str,
        style: &TextStyle,
        max_width: Option<f64>,
    ) -> Result<TextLayout, TextLayoutError> {
        shape::shape_text(text, style, max_width)
    }
}

pub fn text_shaping_support() -> Support {
    if FreeType::available() && HarfBuzz::available() && fontconfig::available() {
        Support::Supported
    } else {
        Support::Unsupported
    }
}

pub fn available_font_families() -> Vec<String> {
    fontconfig::families()
        .into_iter()
        .filter(|name| !name.starts_with('.'))
        .collect()
}
