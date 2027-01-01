mod layout;

use crate::style::{Cursor, PaintContext, TextMeasure};
use crate::{
    ControlContext, ControlEvent, ControlMessage, ControlValue, CustomControl, MeasureContext,
    TextMarks, TextRow, TextSelection,
};
use choscorui_core::{
    BlockKind, Color, ColorRole, DesignTokens, EventPhase, EventReply, FontWeight, Key, KeyEvent,
    Localizer, Measured, Point, PointerButton, PointerEvent, RadiusScale, Rect, RichDocument,
    SemanticAction, SemanticNode, SemanticParts, SemanticRole, SemanticState, Size, Space,
    SpanFormat, TextPreset, TextRun, TextSize, TypeSpec,
};
use layout::{Page, Piece, Shade, Typesetter};
use std::ops::Range;

const CLICK: f64 = 4.0;

#[derive(Clone, Debug, PartialEq)]
struct Link {
    range: Range<usize>,
    url: String,
    rects: Vec<Rect>,
}

#[derive(Debug)]
struct Shown {
    page: Page,
    width: f64,
    base: TypeSpec,
    rtl: bool,
    rows: Option<Vec<TextRow>>,
    links: Vec<Link>,
}

#[derive(Debug)]
pub struct RichText {
    document: RichDocument,
    text: String,
    preset: Option<TextPreset>,
    foreground: Option<Color>,
    selection: Option<TextSelection>,
    marks: TextMarks,
    found: Option<Rect>,
    shown: Option<Shown>,
    origin: Point,
    press: Option<Point>,
    link: Option<usize>,
}

impl RichText {
    pub fn new(document: RichDocument) -> Self {
        Self {
            text: document.plain_text(),
            document,
            preset: None,
            foreground: None,
            selection: None,
            marks: TextMarks::default(),
            found: None,
            shown: None,
            origin: Point::new(0.0, 0.0),
            press: None,
            link: None,
        }
    }

    #[must_use]
    pub fn selectable(mut self, selectable: bool) -> Self {
        self.selection = selectable.then(TextSelection::new);
        self
    }

    pub fn document(&self) -> &RichDocument {
        &self.document
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn set_document(&mut self, document: RichDocument) -> bool {
        if document == self.document {
            return false;
        }
        self.text = document.plain_text();
        self.document = document;
        self.shown = None;
        self.link = None;
        true
    }

    pub fn set_preset(&mut self, preset: Option<TextPreset>) {
        self.preset = preset;
    }

    pub fn set_foreground(&mut self, color: Option<Color>) {
        self.foreground = color;
    }

    pub fn set_marks(&mut self, marks: TextMarks) {
        self.marks = marks;
    }

    pub fn active_mark(&self) -> Option<Rect> {
        self.found
    }

    fn mark_rect(&self, measure: &dyn TextMeasure) -> Option<Rect> {
        let mark = self.marks.active_range()?;
        let rows = &self.shown.as_ref()?.page.rows;
        let row = rows.get(rows.partition_point(|row| row.range.end <= mark.start))?;
        let a = row.x(mark.start, &self.text, measure);
        let b = row.x(mark.end.min(row.range.end), &self.text, measure);
        let (top, height) = (row.rect.min_y(), row.rect.size.height);
        let rect = Rect::from_xywh(a.min(b), top, (b - a).abs(), height);
        Some(rect.translate(self.origin.x, self.origin.y))
    }

    fn base(&self, tokens: &DesignTokens) -> TypeSpec {
        match self.preset {
            Some(preset) => tokens.preset(preset),
            None => tokens.text(TextSize::Sm, FontWeight::REGULAR),
        }
    }

    fn arranged(&mut self, cx: &MeasureContext<'_>, width: f64) -> &Shown {
        let (base, rtl) = (self.base(cx.tokens), cx.rtl());
        let fresh = self
            .shown
            .as_ref()
            .is_some_and(|shown| shown.width == width && shown.base == base && shown.rtl == rtl);
        if !fresh {
            self.shown = None;
        }
        let (document, text, selectable) = (&self.document, &self.text, self.selection.is_some());
        self.shown.get_or_insert_with(|| {
            let setter = |width| Typesetter {
                base,
                tokens: cx.tokens,
                measure: cx.text,
                text,
                width,
            };
            let finite = if width.is_finite() {
                width
            } else {
                setter(f64::INFINITY).page(document, false).size.width
            };
            let setter = setter(finite);
            let page = setter.page(document, rtl);
            let rows = selectable.then(|| {
                let row = |row: &layout::Row| TextRow {
                    range: row.range.clone(),
                    rect: row.rect,
                    rtl: row.rtl,
                    offsets: setter.offsets(row),
                };
                page.rows.iter().map(row).collect()
            });
            Shown {
                links: links(&page),
                page,
                width,
                base,
                rtl,
                rows,
            }
        })
    }

    fn links(&self) -> &[Link] {
        self.shown.as_ref().map_or(&[], |shown| &shown.links)
    }

    fn link_at(&self, point: Point) -> Option<usize> {
        let local = Point::new(point.x - self.origin.x, point.y - self.origin.y);
        self.links()
            .iter()
            .position(|link| link.rects.iter().any(|rect| rect.contains(local)))
    }

    fn open(&self, cx: &mut ControlContext<'_>, index: usize) {
        if let Some(link) = self.links().get(index) {
            let url = ControlValue::Text(link.url.clone());
            cx.emit(ControlMessage::Changed(url));
        }
    }

    fn step(&mut self, cx: &mut ControlContext<'_>, forward: bool) -> EventReply {
        let count = self.links().len();
        if count == 0 {
            return EventReply::Continue;
        }
        let next = match self.link {
            None if forward => 0,
            None => count - 1,
            Some(index) if forward => (index + 1).min(count - 1),
            Some(index) => index.saturating_sub(1),
        };
        self.link = Some(next);
        cx.request_paint();
        cx.request_semantics();
        EventReply::Stop
    }

    fn paint_piece(
        &self,
        cx: &mut PaintContext<'_>,
        piece: &Piece,
        origin: Point,
        row: (Rect, f64),
    ) {
        let (rect, baseline) = row;
        let text = self.text[piece.range.clone()].trim_end_matches(' ');
        let format = &piece.format;
        let color = self.color(cx, piece.kind, format);
        let width = cx.text.width(text, &piece.spec);
        let trailing = if text.len() == piece.range.len() || !cx.rtl {
            0.0
        } else {
            piece.width - width
        };
        let x = origin.x + piece.x + trailing;
        if format.code && piece.kind != BlockKind::Code && !text.is_empty() {
            let pad = piece.spec.size * 0.2;
            let inset = (rect.size.height - piece.spec.size * 1.4).max(0.0) / 2.0;
            let shade = Rect::from_xywh(
                x - pad,
                origin.y + rect.min_y() + inset,
                width + pad * 2.0,
                rect.size.height - inset * 2.0,
            );
            let radius = cx.tokens.radius_for(RadiusScale::Sm, shade);
            let muted = cx.tokens.color(ColorRole::Muted);
            let _ = cx.list.fill_rounded_rect(shade, radius, muted);
        }
        draw_run(
            cx,
            Point::new(x, origin.y + baseline),
            text,
            &piece.spec,
            color,
        );
        let thickness = (piece.spec.size / 14.0).max(1.0);
        if format.underline || format.link.is_some() {
            let y = origin.y + baseline + (piece.spec.size * 0.12).max(1.0);
            let line = Rect::from_xywh(x, y, width, thickness);
            cx.list.fill_rect(line, color);
        }
        if format.strikethrough {
            let y = origin.y + baseline - piece.spec.size * 0.3;
            let line = Rect::from_xywh(x, y, width, thickness);
            cx.list.fill_rect(line, color);
        }
    }

    fn color(&self, cx: &PaintContext<'_>, kind: BlockKind, format: &SpanFormat) -> Color {
        let role = if format.link.is_some() {
            ColorRole::Primary
        } else if let Some(color) = format.color {
            return color;
        } else if kind == BlockKind::Quote {
            ColorRole::MutedForeground
        } else if let Some(color) = self.foreground {
            return color;
        } else {
            self.preset.map_or(ColorRole::Foreground, TextPreset::color)
        };
        cx.tokens.color(role)
    }

    fn paint_shades(&self, cx: &mut PaintContext<'_>, page: &Page, origin: Point) {
        for shade in &page.shades {
            match shade {
                Shade::Code(rect) => {
                    let rect = rect.translate(origin.x, origin.y);
                    let radius = cx.tokens.radius_for(RadiusScale::Md, rect);
                    let muted = cx.tokens.color(ColorRole::Muted);
                    let _ = cx.list.fill_rounded_rect(rect, radius, muted);
                }
                Shade::Quote(rect) => {
                    let border = cx.tokens.color(ColorRole::Border);
                    cx.list
                        .fill_rect(rect.translate(origin.x, origin.y), border);
                }
            }
        }
    }
}

fn links(page: &Page) -> Vec<Link> {
    let mut links: Vec<Link> = Vec::new();
    for row in &page.rows {
        for piece in &row.pieces {
            let Some(url) = &piece.format.link else {
                continue;
            };
            let rect =
                Rect::from_xywh(piece.x, row.rect.min_y(), piece.width, row.rect.size.height);
            match links.last_mut() {
                Some(last) if last.url == *url && last.range.end == piece.range.start => {
                    last.range.end = piece.range.end;
                    last.rects.push(rect);
                }
                _ => links.push(Link {
                    range: piece.range.clone(),
                    url: url.clone(),
                    rects: vec![rect],
                }),
            }
        }
    }
    links
}

fn draw_run(cx: &mut PaintContext<'_>, at: Point, text: &str, spec: &TypeSpec, color: Color) {
    let run = TextRun {
        family: spec.family.name(),
        size: spec.size,
        weight: spec.weight,
        slant: spec.slant,
        tracking: spec.tracking,
    };
    if !text.is_empty() && color.alpha > 0 {
        let _ = cx.list.draw_text_run(at, text, &run, color);
    }
}

impl CustomControl for RichText {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured {
        let width = cx.constraints.max.width;
        let shown = self.arranged(cx, width);
        let size = shown.page.size;
        let baseline = shown.page.rows.first().map(|row| row.baseline);
        let wide = !shown.page.shades.is_empty() && width.is_finite();
        Measured {
            size: Size::new(if wide { width } else { size.width }, size.height),
            baseline,
        }
    }

    fn arrange(&mut self, cx: &MeasureContext<'_>, bounds: Rect) {
        self.origin = bounds.origin;
        self.arranged(cx, bounds.size.width);
        self.found = self.mark_rect(cx.text);
        if let Some(selection) = &mut self.selection {
            selection.set_text(&self.text);
        }
    }

    fn event(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> EventReply {
        match event {
            ControlEvent::Pointer(PointerEvent::Down {
                position,
                button: PointerButton::Primary,
            }) if cx.phase() != EventPhase::Capture => {
                self.press = self.link_at(*position).map(|_| *position);
                if self.press.is_some() && self.selection.is_none() {
                    return EventReply::Stop;
                }
            }
            ControlEvent::Pointer(PointerEvent::Up { position, .. }) => {
                if let Some(start) = self.press.take()
                    && (position.x - start.x).hypot(position.y - start.y) < CLICK
                    && let Some(link) = self.link_at(*position)
                {
                    self.open(cx, link);
                }
            }
            ControlEvent::Key(KeyEvent::Down { key, .. }) if cx.is_focused() => {
                let plain = !cx.modifiers().shift && !cx.modifiers().command;
                match (key, self.link) {
                    (Key::Enter | Key::Space, Some(link)) if plain => {
                        self.open(cx, link);
                        return EventReply::Stop;
                    }
                    (Key::ArrowDown | Key::ArrowRight, _) if plain => return self.step(cx, true),
                    (Key::ArrowUp | Key::ArrowLeft, _) if plain => return self.step(cx, false),
                    _ => {}
                }
            }
            ControlEvent::FocusChanged(false) if self.link.take().is_some() => {
                cx.request_paint();
            }
            _ => {}
        }
        match &mut self.selection {
            Some(selection) => selection.event(cx, event),
            None => EventReply::Continue,
        }
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let Some(shown) = &self.shown else {
            return;
        };
        let (page, origin) = (&shown.page, cx.bounds.origin);
        self.paint_shades(cx, page, origin);
        if let (Some(selection), Some(rows)) = (&self.selection, &shown.rows) {
            let rows: Vec<TextRow> = rows
                .iter()
                .map(|row| TextRow {
                    rect: row.rect.translate(origin.x, origin.y),
                    ..row.clone()
                })
                .collect();
            selection.paint_rows(cx, &rows);
        }
        if !self.marks.is_empty() {
            let rows: Vec<Range<usize>> = page.rows.iter().map(|row| row.range.clone()).collect();
            self.marks.paint(cx, &rows, |cx, index, range| {
                let row = &page.rows[index];
                let measure: &dyn TextMeasure = cx.text;
                let a = row.x(range.start, &self.text, measure);
                let b = row.x(range.end, &self.text, measure);
                Rect::from_xywh(
                    origin.x + a.min(b),
                    origin.y + row.rect.min_y(),
                    (b - a).abs(),
                    row.rect.size.height,
                )
            });
        }
        for marker in &page.markers {
            let at = Point::new(origin.x + marker.origin.x, origin.y + marker.origin.y);
            let color = cx.tokens.color(ColorRole::MutedForeground);
            draw_run(cx, at, &marker.text, &marker.spec, color);
        }
        for row in &page.rows {
            for piece in &row.pieces {
                self.paint_piece(cx, piece, origin, (row.rect, row.baseline));
            }
        }
        for (index, link) in shown.links.iter().enumerate() {
            for rect in &link.rects {
                let rect = rect.translate(origin.x, origin.y);
                cx.cursor(rect, Cursor::Pointer);
                if self.link == Some(index) && cx.state.focused() {
                    cx.focus_ring(rect, cx.tokens.gap(Space::S1));
                }
            }
        }
    }

    fn semantics(&self) -> SemanticNode {
        SemanticNode {
            role: SemanticRole::StaticText,
            name: self.text.clone(),
            description: String::new(),
            value: None,
            state: SemanticState::default(),
            relations: Vec::new(),
            actions: Vec::new(),
            text: None,
        }
    }

    fn semantic_parts(&self, _strings: &Localizer, parts: &mut SemanticParts) {
        for (index, link) in self.links().iter().enumerate() {
            let rect = link.rects[0].translate(self.origin.x, self.origin.y);
            let name = &self.text[link.range.clone()];
            let part = parts.push(None, SemanticRole::Link, name, rect);
            part.node.actions = vec![SemanticAction::Activate];
            part.node.value = Some(link.url.clone());
            if self.link == Some(index) {
                parts.set_focused(Some(index));
            }
        }
    }

    fn focusable(&self) -> bool {
        self.selection.is_some() || self.document.blocks().iter().any(has_link)
    }

    fn tab_stop(&self) -> bool {
        self.document.blocks().iter().any(has_link)
    }
}

fn has_link(block: &choscorui_core::RichBlock) -> bool {
    block.runs().iter().any(|run| run.format.link.is_some())
}
