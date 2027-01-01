pub(crate) mod fonts;

use crate::ffi::direct_write::{DWRITE_SCRIPT_ANALYSIS, ShapeInput, ShapedRun};
use crate::ffi::system::wide;
use choscorui_core::{
    LineMetrics, ShapeRequest, ShapedGlyph, ShapingFonts, Support, TextLayout, TextLayoutError,
    TextShaper, TextStyle, shape_text,
};
pub use fonts::add_font_file;
use fonts::{Face, FontChain};
use std::ops::Range;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Default)]
pub struct WindowsTextShaper;

impl TextShaper for WindowsTextShaper {
    fn shape(
        &self,
        text: &str,
        style: &TextStyle,
        max_width: Option<f64>,
    ) -> Result<TextLayout, TextLayoutError> {
        style.validate()?;
        let chain = fonts::chain(style).ok_or(TextLayoutError::Unavailable)?;
        let mut fonts = ChainFonts {
            chain,
            size: style.size,
        };
        shape_text(&mut fonts, text, style, max_width)
    }
}

struct ChainFonts {
    chain: Rc<FontChain>,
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
        Some(font.metrics(self.size))
    }

    fn shape(&mut self, font: &Face, request: &ShapeRequest<'_>) -> Option<Vec<ShapedGlyph>> {
        let writer = fonts::writer()?;
        let item = Utf16Item::new(request);
        let locale = request
            .language
            .map_or_else(|| self.chain.locale.clone(), wide);
        let scripts = writer.scripts(&item.units, &locale, request.right_to_left)?;
        let mut glyphs = Vec::with_capacity(item.units.len());
        for (range, script) in visual(scripts, request.right_to_left) {
            let input = ShapeInput {
                text: item.units.get(range.clone())?,
                locale: &locale,
                right_to_left: request.right_to_left,
                size: self.size as f32,
            };
            let run = writer.shape(&font.face, &input, &script)?;
            glyphs.extend(shaped(&run, &item.bytes[range], request.right_to_left));
        }
        Some(glyphs)
    }
}

type Script = (Range<usize>, DWRITE_SCRIPT_ANALYSIS);

fn visual(mut scripts: Vec<Script>, right_to_left: bool) -> Vec<Script> {
    if right_to_left {
        scripts.reverse();
    }
    scripts
}

struct Utf16Item {
    units: Vec<u16>,
    bytes: Vec<usize>,
}

impl Utf16Item {
    fn new(request: &ShapeRequest<'_>) -> Self {
        let start = request.item.start;
        let text = &request.text[request.item.clone()];
        let mut item = Self {
            units: Vec::with_capacity(text.len()),
            bytes: Vec::with_capacity(text.len()),
        };
        for (offset, character) in text.char_indices() {
            let mut buffer = [0; 2];
            for unit in character.encode_utf16(&mut buffer) {
                item.units.push(*unit);
                item.bytes.push(start + offset);
            }
        }
        item
    }
}

fn shaped(run: &ShapedRun, bytes: &[usize], right_to_left: bool) -> Vec<ShapedGlyph> {
    let mut starts: Vec<Option<usize>> = vec![None; run.glyphs.len()];
    for (glyph, byte) in run.clusters.iter().zip(bytes) {
        if let Some(start) = starts.get_mut(usize::from(*glyph)) {
            start.get_or_insert(*byte);
        }
    }
    let mut cluster = bytes.first().copied().unwrap_or_default();
    let glyphs = starts.iter().enumerate().map(|(index, start)| {
        cluster = start.unwrap_or(cluster);
        let (advance, offset) = (f64::from(run.advances[index]), run.offsets[index]);
        let shift = f64::from(offset.advanceOffset);
        ShapedGlyph {
            glyph: u32::from(run.glyphs[index]),
            cluster,
            x_advance: advance,
            x_offset: if right_to_left { -shift } else { shift },
            y_offset: f64::from(offset.ascenderOffset),
        }
    });
    let mut glyphs: Vec<ShapedGlyph> = glyphs.collect();
    if right_to_left {
        glyphs.reverse();
    }
    glyphs
}

pub fn text_shaping_support() -> Support {
    if fonts::writer().is_some() {
        Support::Supported
    } else {
        Support::Unsupported
    }
}

pub fn font_files_support() -> Support {
    if fonts::can_add_files() {
        Support::Supported
    } else {
        Support::Unsupported
    }
}

pub fn available_font_families() -> Vec<String> {
    let mut families = fonts::families();
    families.sort_unstable();
    families.dedup();
    families
}
