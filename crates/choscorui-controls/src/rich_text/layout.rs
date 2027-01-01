use crate::style::TextMeasure;
use choscorui_core::{
    BlockAlignment, BlockKind, DesignTokens, FontSlant, FontWeight, ListNumbers, Point, Rect,
    RichBlock, RichDocument, Size, Space, SpanFormat, TypeSpec, first_strong_is_rtl,
    grapheme_boundaries,
};
use std::ops::Range;
use std::rc::Rc;

const HEADINGS: [f64; 6] = [1.75, 1.45, 1.25, 1.1, 1.0, 0.9];
const CODE: f64 = 0.92;
const BAR: f64 = 3.0;

#[derive(Clone, Debug)]
pub(super) struct Piece {
    pub range: Range<usize>,
    pub x: f64,
    pub width: f64,
    pub spec: TypeSpec,
    pub kind: BlockKind,
    pub format: SpanFormat,
}

#[derive(Clone, Debug)]
pub(super) struct Row {
    pub range: Range<usize>,
    pub rect: Rect,
    pub baseline: f64,
    pub rtl: bool,
    pub pieces: Vec<Piece>,
}

#[derive(Clone, Debug)]
pub(super) struct Marker {
    pub text: String,
    pub origin: Point,
    pub spec: TypeSpec,
}

#[derive(Clone, Debug)]
pub(super) enum Shade {
    Code(Rect),
    Quote(Rect),
}

#[derive(Clone, Debug, Default)]
pub(super) struct Page {
    pub rows: Vec<Row>,
    pub markers: Vec<Marker>,
    pub shades: Vec<Shade>,
    pub size: Size,
}

pub(super) struct Typesetter<'a> {
    pub base: TypeSpec,
    pub tokens: &'a DesignTokens,
    pub measure: &'a dyn TextMeasure,
    pub text: &'a str,
    pub width: f64,
}

struct Box {
    left: f64,
    width: f64,
    rtl: bool,
}

impl Typesetter<'_> {
    fn spec(&self, kind: BlockKind, format: &SpanFormat) -> TypeSpec {
        let mut spec = self.base;
        let scale = |spec: &mut TypeSpec, factor: f64| {
            spec.size *= factor;
            spec.line_height *= factor;
        };
        if let BlockKind::Heading(level) = kind {
            scale(&mut spec, HEADINGS[usize::from(level.clamp(1, 6)) - 1]);
            spec.weight = FontWeight::SEMIBOLD;
        }
        if format.bold {
            spec.weight = FontWeight::BOLD;
        }
        if format.italic {
            spec.slant = FontSlant::Italic;
        }
        if format.code || kind == BlockKind::Code {
            spec.family = self.tokens.font_mono;
            spec.size *= CODE;
        }
        spec
    }

    fn pieces(&self, block: &RichBlock, start: usize, line: &Range<usize>) -> Vec<Piece> {
        let mut pieces = Vec::new();
        for (span, run) in block.spans() {
            let range = (span.start + start).max(line.start)..(span.end + start).min(line.end);
            if range.is_empty() {
                continue;
            }
            let spec = self.spec(block.kind, &run.format);
            pieces.push(Piece {
                x: 0.0,
                width: self.measure.width(&self.text[range.clone()], &spec),
                range,
                spec,
                kind: block.kind,
                format: run.format.clone(),
            });
        }
        pieces
    }

    fn width_of(&self, block: &RichBlock, start: usize, line: &Range<usize>) -> f64 {
        let pieces = self.pieces(block, start, line);
        pieces.iter().map(|piece| piece.width).sum()
    }

    fn wrap(&self, block: &RichBlock, start: usize, width: f64) -> Vec<Range<usize>> {
        let end = start + block.len();
        let text = &self.text[start..end];
        if !width.is_finite() || self.width_of(block, start, &(start..end)) <= width {
            return std::iter::once(start..end).collect();
        }
        let mut lines = Vec::new();
        let mut line = start;
        let (mut used, mut at) = (0.0, start);
        for word in text.split_inclusive(' ') {
            let next = at + word.len();
            let ink = at..at + word.trim_end_matches(' ').len();
            let ink_width = self.width_of(block, start, &ink);
            if at > line && used + ink_width > width {
                lines.push(line..at);
                (line, used) = (at, 0.0);
            }
            if ink_width > width {
                for (from, to) in self.split_word(block, start, &ink, width) {
                    if to < ink.end {
                        lines.push(from..to);
                        line = to;
                    }
                }
                used = self.width_of(block, start, &(line..next));
            } else {
                used += self.width_of(block, start, &(at..next));
            }
            at = next;
        }
        lines.push(line..end);
        lines
    }

    fn split_word(
        &self,
        block: &RichBlock,
        start: usize,
        word: &Range<usize>,
        width: f64,
    ) -> Vec<(usize, usize)> {
        let mut parts = Vec::new();
        let mut from = word.start;
        let mut last = word.start;
        for boundary in grapheme_boundaries(&self.text[word.clone()])
            .into_iter()
            .skip(1)
        {
            let to = word.start + boundary;
            if last > from && self.width_of(block, start, &(from..to)) > width {
                parts.push((from, last));
                from = last;
            }
            last = to;
        }
        parts.push((from, word.end));
        parts
    }

    fn row(
        &self,
        block: &RichBlock,
        start: usize,
        line: Range<usize>,
        top: f64,
        area: &Box,
    ) -> Row {
        let mut pieces = self.pieces(block, start, &line);
        let plain = self.spec(block.kind, &SpanFormat::default());
        let (height, baseline) = pieces.iter().fold(
            (plain.line_height, plain.baseline()),
            |(height, baseline), piece| {
                let spec = &piece.spec;
                (height.max(spec.line_height), baseline.max(spec.baseline()))
            },
        );
        let width: f64 = pieces.iter().map(|piece| piece.width).sum();
        let ink = self.text[line.clone()].trim_end_matches(' ').len();
        let ink = self.width_of(block, start, &(line.start..line.start + ink));
        let spare = if area.width.is_finite() {
            (area.width - ink).max(0.0)
        } else {
            0.0
        };
        let from_start = match block.alignment {
            BlockAlignment::Start => 0.0,
            BlockAlignment::Center => spare / 2.0,
            BlockAlignment::End => spare,
        };
        let left = if area.rtl {
            area.left + area.width - from_start - width
        } else {
            area.left + from_start
        };
        let mut offset = 0.0;
        for piece in &mut pieces {
            piece.x = if area.rtl {
                left + width - offset - piece.width
            } else {
                left + offset
            };
            offset += piece.width;
        }
        Row {
            range: line,
            rect: Rect::from_xywh(left, top, width, height),
            baseline: top + baseline,
            rtl: area.rtl,
            pieces,
        }
    }

    pub(super) fn page(&self, document: &RichDocument, default_rtl: bool) -> Page {
        let mut page = Page::default();
        let mut numbers = ListNumbers::default();
        let gap = self.base.line_height * 0.5;
        let indent = self.tokens.gap(Space::S5);
        let pad = self.tokens.gap(Space::S3);
        let (mut top, mut start) = (0.0, 0);
        let blocks = document.blocks();
        for (index, block) in blocks.iter().enumerate() {
            let previous = index.checked_sub(1).map(|index| blocks[index].kind);
            let same = previous == Some(block.kind);
            let list = |kind| matches!(kind, BlockKind::Bullet | BlockKind::Numbered);
            let joined = match block.kind {
                BlockKind::Code | BlockKind::Quote => same,
                kind => list(kind) && previous.is_some_and(list),
            };
            if index > 0 {
                top += match (joined, block.kind) {
                    (true, BlockKind::Code | BlockKind::Quote) => 0.0,
                    (true, _) => gap / 2.0,
                    _ => gap,
                };
            }
            let code = block.kind == BlockKind::Code;
            let last_code =
                code && blocks.get(index + 1).map(|next| next.kind) != Some(BlockKind::Code);
            let block_top = top;
            if code && !same {
                top += pad / 2.0;
            }
            let inset = match block.kind {
                BlockKind::Bullet | BlockKind::Numbered => indent * f64::from(block.level + 1),
                BlockKind::Quote => pad + BAR,
                BlockKind::Code => pad,
                _ => 0.0,
            };
            let rtl = if code {
                false
            } else {
                first_strong_is_rtl(&self.text[start..start + block.len()]).unwrap_or(default_rtl)
            };
            let right = if code { pad } else { 0.0 };
            let area = Box {
                left: if rtl { 0.0 } else { inset },
                width: (self.width - inset - right).max(1.0),
                rtl,
            };
            let lines = self.wrap(block, start, area.width);
            let first = page.rows.len();
            for line in lines {
                let row = self.row(block, start, line, top, &area);
                top += row.rect.size.height;
                page.rows.push(row);
            }
            let number = numbers.next(block);
            if list(block.kind) {
                let text = match block.kind {
                    BlockKind::Bullet => ["•", "◦", "▪"][usize::from(block.level) % 3].to_owned(),
                    _ => format!("{number}."),
                };
                let spec = self.spec(block.kind, &SpanFormat::default());
                let width = self.measure.width(&text, &spec);
                let space = self.tokens.gap(Space::S2);
                let x = if rtl {
                    self.width - inset + space
                } else {
                    inset - space - width
                };
                page.markers.push(Marker {
                    text,
                    origin: Point::new(x, page.rows[first].baseline),
                    spec,
                });
            }
            if last_code {
                top += pad / 2.0;
            }
            let band = |left, width| Rect::from_xywh(left, block_top, width, top - block_top);
            match block.kind {
                BlockKind::Code => match page.shades.last_mut() {
                    Some(Shade::Code(rect)) if joined => rect.size.height = top - rect.min_y(),
                    _ => page.shades.push(Shade::Code(band(0.0, self.width))),
                },
                BlockKind::Quote => {
                    let x = if rtl { self.width - BAR } else { 0.0 };
                    page.shades.push(Shade::Quote(band(x, BAR)));
                }
                _ => {}
            }
            start += block.len() + 1;
        }
        let right = page.rows.iter().map(|row| row.rect.max_x());
        page.size = Size::new(right.fold(0.0, f64::max).ceil(), top);
        page
    }

    pub(super) fn offsets(&self, row: &Row) -> Rc<[f64]> {
        let mut offsets = vec![0.0];
        let mut before = 0.0;
        for piece in &row.pieces {
            let text = &self.text[piece.range.clone()];
            for end in grapheme_boundaries(text).into_iter().skip(1) {
                offsets.push(before + self.measure.width(&text[..end], &piece.spec));
            }
            before += piece.width;
        }
        offsets.into()
    }
}

impl Row {
    pub(super) fn x(&self, byte: usize, text: &str, measure: &dyn TextMeasure) -> f64 {
        let mut offset = 0.0;
        for piece in &self.pieces {
            if byte < piece.range.end {
                let end = byte.max(piece.range.start);
                offset += measure.width(&text[piece.range.start..end], &piece.spec);
                break;
            }
            offset += piece.width;
        }
        if self.rtl {
            self.rect.max_x() - offset
        } else {
            self.rect.min_x() + offset
        }
    }
}
