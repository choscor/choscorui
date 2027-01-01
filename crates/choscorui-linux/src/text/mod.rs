pub(crate) mod fonts;

use crate::ffi::harfbuzz::{HarfBuzz, HbBuffer};
use crate::ffi::{fontconfig, freetype::FreeType};
use choscorui_core::{
    LineMetrics, ShapeRequest, ShapedGlyph, ShapingFonts, Support, TextLayout, TextLayoutError,
    TextShaper, TextStyle, shape_text,
};
use fonts::{Face, FontChain};
use std::rc::Rc;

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
        style.validate()?;
        let chain = fonts::chain(style).ok_or(TextLayoutError::Unavailable)?;
        let buffer = HbBuffer::new().ok_or(TextLayoutError::Unavailable)?;
        let mut fonts = ChainFonts {
            chain,
            buffer,
            size: style.size,
        };
        shape_text(&mut fonts, text, style, max_width)
    }
}

struct ChainFonts {
    chain: Rc<FontChain>,
    buffer: HbBuffer,
    size: f64,
}

impl ShapingFonts for ChainFonts {
    type Font = Face;

    fn primary(&self) -> Rc<Face> {
        Rc::clone(&self.chain.primary)
    }

    fn font_for(&self, grapheme: &str) -> Rc<Face> {
        self.chain.face_for(grapheme)
    }

    fn covers(&self, font: &Face, grapheme: &str) -> bool {
        font.covers(grapheme)
    }

    fn name<'a>(&self, font: &'a Face) -> &'a str {
        &font.name
    }

    fn metrics(&self, font: &Face) -> Option<LineMetrics> {
        Some(font.sized(self.size)?.metrics)
    }

    fn shape(&mut self, font: &Face, request: &ShapeRequest<'_>) -> Option<Vec<ShapedGlyph>> {
        let sized = font.sized(self.size)?;
        Some(self.buffer.shape(&sized.hb, request))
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
