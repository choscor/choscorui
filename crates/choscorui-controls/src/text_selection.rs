use crate::editing::{CaretMotion, EditingKey, editing_key, text_edit};
use crate::style::{Cursor, PaintContext, TextAlign, align_x};
use crate::{ControlContext, ControlEvent, EditCommand};
use choscorui_core::{
    ColorRole, EventReply, KeyEvent, Point, PointerButton, PointerEvent, Rect, TextBuffer,
    TextMotion, TypeSpec, grapheme_boundaries,
};
use std::cell::RefCell;
use std::ops::Range;

const HIGHLIGHT: f64 = 0.25;
const LINE_BREAK_WIDTH: f64 = 4.0;

#[derive(Clone, Debug)]
enum DragUnit {
    Character,
    Word(Range<usize>),
    Paragraph(Range<usize>),
}

#[derive(Clone, Debug)]
struct SelectableLine {
    graphemes: Range<usize>,
    offsets: Vec<f64>,
}

impl SelectableLine {
    fn width(&self) -> f64 {
        self.offsets.last().copied().unwrap_or(0.0)
    }

    fn offset(&self, caret: usize) -> f64 {
        let local = caret.clamp(self.graphemes.start, self.graphemes.end) - self.graphemes.start;
        self.offsets[local]
    }

    fn nearest(&self, offset: f64) -> usize {
        self.offsets
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| (*a - offset).abs().total_cmp(&(*b - offset).abs()))
            .map_or(self.graphemes.start, |(index, _)| {
                self.graphemes.start + index
            })
    }
}

#[derive(Debug, Default)]
struct Geometry {
    ranges: Vec<Range<usize>>,
    spec: Option<TypeSpec>,
    bounds: Rect,
    align: TextAlign,
    rtl: bool,
    line_height: f64,
    lines: Vec<SelectableLine>,
}

impl Geometry {
    fn rect(&self, index: usize) -> Rect {
        let width = self.lines[index].width();
        let x = align_x(self.bounds, width, self.align, self.rtl);
        let y = self.bounds.origin.y + self.line_height * index as f64;
        Rect::from_xywh(x, y, width, self.line_height)
    }

    fn caret_at(&self, point: Point) -> usize {
        if self.lines.is_empty() {
            return 0;
        }
        let row = ((point.y - self.bounds.origin.y) / self.line_height).floor();
        let index = (row.max(0.0) as usize).min(self.lines.len() - 1);
        let rect = self.rect(index);
        self.lines[index].nearest(if self.rtl {
            rect.max_x() - point.x
        } else {
            point.x - rect.origin.x
        })
    }

    fn line_of(&self, caret: usize) -> usize {
        self.lines
            .iter()
            .rposition(|line| line.graphemes.start <= caret)
            .unwrap_or(0)
    }

    fn caret_x(&self, index: usize, caret: usize) -> f64 {
        let (rect, offset) = (self.rect(index), self.lines[index].offset(caret));
        if self.rtl {
            rect.max_x() - offset
        } else {
            rect.origin.x + offset
        }
    }

    fn vertical(&self, caret: usize, down: bool) -> Option<usize> {
        let index = self.line_of(caret);
        let next = if down {
            index + 1
        } else {
            index.checked_sub(1)?
        };
        (next < self.lines.len()).then(|| {
            let y = self.rect(next).center().y;
            self.caret_at(Point::new(self.caret_x(index, caret), y))
        })
    }

    fn highlights(&self, selection: &Range<usize>) -> Vec<Rect> {
        let mut rects = Vec::new();
        for (index, line) in self.lines.iter().enumerate() {
            let start = selection.start.max(line.graphemes.start);
            let end = selection.end.min(line.graphemes.end);
            let continues = selection.end > line.graphemes.end;
            if start > end || (start == end && !continues) {
                continue;
            }
            let (a, b) = (self.caret_x(index, start), self.caret_x(index, end));
            let (mut left, mut right) = (a.min(b), a.max(b));
            if continues && self.rtl {
                left -= LINE_BREAK_WIDTH;
            } else if continues {
                right += LINE_BREAK_WIDTH;
            }
            let y = self.rect(index).origin.y;
            rects.push(Rect::from_xywh(left, y, right - left, self.line_height));
        }
        rects
    }
}

#[derive(Debug, Default)]
pub struct TextSelection {
    buffer: TextBuffer,
    drag: Option<DragUnit>,
    geometry: RefCell<Geometry>,
}

impl TextSelection {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn selected_text(&self) -> &str {
        self.buffer.selected_text()
    }

    pub fn set_text(&mut self, text: &str) {
        if self.buffer.as_str() != text {
            self.buffer = TextBuffer::new(text);
            self.buffer
                .set_selection(0, 0)
                .expect("the start of a text is a valid caret");
            self.drag = None;
            *self.geometry.borrow_mut() = Geometry::default();
        }
    }

    pub fn paint(
        &self,
        cx: &mut PaintContext<'_>,
        ranges: &[Range<usize>],
        spec: &TypeSpec,
        align: TextAlign,
    ) {
        let mut geometry = self.geometry.borrow_mut();
        if geometry.ranges != ranges || geometry.spec.as_ref() != Some(spec) {
            geometry.lines = ranges
                .iter()
                .filter_map(|range| self.line(cx, range, spec))
                .collect();
            geometry.ranges = ranges.to_vec();
            geometry.spec = Some(*spec);
        }
        geometry.bounds = cx.bounds;
        geometry.align = align;
        geometry.rtl = cx.rtl;
        geometry.line_height = spec.line_height;
        cx.cursor(cx.bounds, Cursor::Text);
        if cx.state.focused() {
            let color = cx.tokens.color(ColorRole::Primary).with_alpha(HIGHLIGHT);
            for rect in geometry.highlights(&self.buffer.selection()) {
                cx.list.fill_rect(rect, color);
            }
        }
    }

    fn line(
        &self,
        cx: &PaintContext<'_>,
        range: &Range<usize>,
        spec: &TypeSpec,
    ) -> Option<SelectableLine> {
        let text = self.buffer.as_str().get(range.clone())?;
        let start = self.buffer.byte_to_grapheme(range.start)?;
        let offsets: Vec<f64> = grapheme_boundaries(text)
            .into_iter()
            .map(|end| cx.text.width(&text[..end], spec))
            .collect();
        Some(SelectableLine {
            graphemes: start..start + offsets.len() - 1,
            offsets,
        })
    }

    pub fn event(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> EventReply {
        let before = self.buffer.selection();
        let reply = match event {
            ControlEvent::Pointer(event) => self.pointer(cx, *event),
            ControlEvent::Key(KeyEvent::Down { key, .. }) if cx.is_focused() => {
                match editing_key(*key, cx.modifiers(), cx.key_convention()) {
                    Some(EditingKey::Move {
                        motion,
                        extend: true,
                    }) => {
                        self.extend(motion);
                        EventReply::Stop
                    }
                    _ => EventReply::Continue,
                }
            }
            ControlEvent::Edit(EditCommand::SelectAll) => {
                self.select(0..self.buffer.grapheme_count());
                EventReply::Stop
            }
            ControlEvent::Edit(EditCommand::Copy) if !self.selected_text().is_empty() => {
                text_edit(cx, EditCommand::Copy, Some(self.selected_text()));
                EventReply::Stop
            }
            _ => EventReply::Continue,
        };
        if self.buffer.selection() != before {
            cx.request_paint();
        }
        reply
    }

    fn pointer(&mut self, cx: &mut ControlContext<'_>, event: PointerEvent) -> EventReply {
        let caret = self.geometry.borrow().caret_at(event.position());
        match event {
            PointerEvent::Down {
                button: PointerButton::Primary,
                ..
            } => {
                self.press(cx, caret);
                cx.capture_pointer(true);
            }
            PointerEvent::Move { .. } if self.drag.is_some() => self.drag_to(caret),
            PointerEvent::Up { .. } if self.drag.take().is_some() => cx.capture_pointer(false),
            _ => return EventReply::Continue,
        }
        EventReply::Stop
    }

    fn press(&mut self, cx: &ControlContext<'_>, caret: usize) {
        self.drag = Some(match cx.click_count() {
            0 | 1 => {
                let _ = self.buffer.set_caret(caret, cx.modifiers().shift);
                DragUnit::Character
            }
            2 => {
                let word = self.buffer.word_range(caret);
                self.select(word.clone());
                DragUnit::Word(word)
            }
            _ => {
                let paragraph = self.paragraph(caret);
                self.select(paragraph.clone());
                DragUnit::Paragraph(paragraph)
            }
        });
    }

    fn drag_to(&mut self, caret: usize) {
        let (from, over) = match &self.drag {
            Some(DragUnit::Word(word)) => (word.clone(), self.buffer.word_range(caret)),
            Some(DragUnit::Paragraph(paragraph)) => (paragraph.clone(), self.paragraph(caret)),
            Some(DragUnit::Character) => {
                let _ = self.buffer.set_caret(caret, true);
                return;
            }
            None => return,
        };
        self.select(from.start.min(over.start)..from.end.max(over.end));
    }

    fn select(&mut self, range: Range<usize>) {
        let _ = self.buffer.set_selection(range.start, range.end);
    }

    fn paragraph(&self, caret: usize) -> Range<usize> {
        let text = self.buffer.as_str();
        let byte = self.buffer.grapheme_to_byte(caret).unwrap_or(text.len());
        let start = text[..byte].rfind('\n').map_or(0, |at| at + 1);
        let end = text[byte..].find('\n').map_or(text.len(), |at| byte + at);
        let grapheme = |byte| self.buffer.byte_to_grapheme(byte).unwrap_or(caret);
        grapheme(start)..grapheme(end)
    }

    fn extend(&mut self, motion: CaretMotion) {
        let geometry = self.geometry.borrow();
        let (caret, count) = (self.buffer.caret(), self.buffer.grapheme_count());
        let (left, right, word_left, word_right) = if geometry.rtl {
            (
                TextMotion::Right,
                TextMotion::Left,
                TextMotion::WordRight,
                TextMotion::WordLeft,
            )
        } else {
            (
                TextMotion::Left,
                TextMotion::Right,
                TextMotion::WordLeft,
                TextMotion::WordRight,
            )
        };
        let line = geometry.lines.get(geometry.line_of(caret));
        let line = line.map_or(0..count, |line| line.graphemes.clone());
        let target = match motion {
            CaretMotion::Left => self.buffer.motion_target(left),
            CaretMotion::Right => self.buffer.motion_target(right),
            CaretMotion::WordLeft => self.buffer.motion_target(word_left),
            CaretMotion::WordRight => self.buffer.motion_target(word_right),
            CaretMotion::LineStart => line.start,
            CaretMotion::LineEnd => line.end,
            CaretMotion::Up => geometry.vertical(caret, false).unwrap_or(0),
            CaretMotion::Down => geometry.vertical(caret, true).unwrap_or(count),
            CaretMotion::PageUp | CaretMotion::DocumentStart => 0,
            CaretMotion::PageDown | CaretMotion::DocumentEnd => count,
        };
        drop(geometry);
        let _ = self.buffer.set_caret(target, true);
    }
}
