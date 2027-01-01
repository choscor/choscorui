use crate::custom::ControlContext;
use choscorui_core::{Condition, ServiceError, TextBuffer};
use std::collections::HashMap;
use std::ops::Range;

pub(super) struct SpellCheck {
    enabled: bool,
    typing: bool,
    waiting: bool,
    checked: HashMap<String, Vec<Range<usize>>>,
    marks: Vec<Range<usize>>,
}

impl Default for SpellCheck {
    fn default() -> Self {
        Self {
            enabled: true,
            typing: false,
            waiting: false,
            checked: HashMap::new(),
            marks: Vec::new(),
        }
    }
}

impl SpellCheck {
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.clear();
        }
    }

    pub fn clear(&mut self) {
        self.marks.clear();
    }

    pub fn forget(&mut self) {
        self.checked.clear();
    }

    pub fn is_waiting(&self) -> bool {
        self.waiting
    }

    pub fn set_typing(&mut self, typing: bool) {
        self.typing = typing;
    }

    pub fn refresh(&mut self, cx: &ControlContext<'_>, buffer: &TextBuffer) {
        self.marks.clear();
        self.waiting = false;
        if !self.enabled || !cx.services().capabilities().spelling.is_supported() {
            return;
        }
        let mut before = std::mem::take(&mut self.checked);
        let mut start = 0;
        for paragraph in buffer.as_str().split('\n') {
            if !self.checked.contains_key(paragraph) {
                let ranges = before.remove(paragraph).or_else(|| {
                    let blank = paragraph.trim().is_empty();
                    if blank {
                        return Some(Vec::new());
                    }
                    let found = cx.services().misspelled(paragraph);
                    self.waiting = matches!(
                        found,
                        Err(ServiceError::Unavailable {
                            condition: Condition::Starting,
                            ..
                        })
                    );
                    found.ok()
                });
                let Some(ranges) = ranges else {
                    return;
                };
                self.checked.insert(paragraph.to_owned(), ranges);
            }
            let found = self.checked.get(paragraph).into_iter().flatten();
            self.marks.extend(found.filter_map(|range| {
                let first = buffer.byte_to_grapheme(start + range.start)?;
                Some(first..buffer.byte_to_grapheme(start + range.end)?)
            }));
            start += paragraph.len() + 1;
        }
    }

    pub fn shown(&self, caret: usize) -> impl Iterator<Item = &Range<usize>> {
        let typing = self.typing;
        self.marks
            .iter()
            .filter(move |mark| !(typing && mark.start < caret && caret <= mark.end))
    }

    pub fn at(&self, index: usize) -> Option<Range<usize>> {
        self.marks
            .iter()
            .find(|mark| mark.start <= index && index <= mark.end)
            .cloned()
    }
}
