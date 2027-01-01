use crate::style::PaintContext;
use choscorui_core::{ColorRole, Rect, find_text};
use std::ops::Range;

const MATCH: f64 = 0.3;
const ACTIVE: f64 = 0.75;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TextMarks {
    ranges: Vec<Range<usize>>,
    active: Option<usize>,
}

impl TextMarks {
    pub fn find(text: &str, query: &str) -> Self {
        Self {
            ranges: find_text(text, query),
            active: None,
        }
    }

    pub fn len(&self) -> usize {
        self.ranges.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    #[must_use]
    pub fn active(mut self, index: Option<usize>) -> Self {
        self.active = index;
        self
    }

    pub fn active_range(&self) -> Option<Range<usize>> {
        self.ranges.get(self.active?).cloned()
    }

    pub fn paint(
        &self,
        cx: &mut PaintContext<'_>,
        rows: &[Range<usize>],
        place: impl Fn(&PaintContext<'_>, usize, Range<usize>) -> Rect,
    ) {
        for (index, mark) in self.ranges.iter().enumerate() {
            let alpha = if self.active == Some(index) {
                ACTIVE
            } else {
                MATCH
            };
            let color = cx.tokens.color(ColorRole::Chart4).with_alpha(alpha);
            let first = rows.partition_point(|row| row.end <= mark.start);
            for (row, range) in rows.iter().enumerate().skip(first) {
                if range.start >= mark.end {
                    break;
                }
                let part = mark.start.max(range.start)..mark.end.min(range.end);
                let rect = place(cx, row, part);
                cx.list.fill_rect(rect, color);
            }
        }
    }
}
