use crate::InputMask;
use choscorui_core::grapheme_boundaries;
use std::fmt;
use std::ops::Range;
use std::rc::Rc;

#[derive(Clone)]
pub enum CharClass {
    Digits,
    AsciiAlphanumeric,
    Custom(Rc<dyn Fn(char) -> bool>),
}

impl CharClass {
    pub fn allows(&self, ch: char) -> bool {
        match self {
            Self::Digits => ch.is_ascii_digit(),
            Self::AsciiAlphanumeric => ch.is_ascii_alphanumeric(),
            Self::Custom(allows) => allows(ch),
        }
    }
}

impl fmt::Debug for CharClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Digits => f.write_str("Digits"),
            Self::AsciiAlphanumeric => f.write_str("AsciiAlphanumeric"),
            Self::Custom(_) => f.write_str("Custom"),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Accepted {
    Insert(String),
    Value { text: String, caret: usize },
}

type TextRule = Rc<dyn Fn(&str) -> bool>;

#[derive(Clone, Default)]
pub struct InputFilter {
    chars: Option<CharClass>,
    max_length: Option<usize>,
    rule: Option<TextRule>,
    mask: Option<InputMask>,
}

impl fmt::Debug for InputFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InputFilter")
            .field("chars", &self.chars)
            .field("max_length", &self.max_length)
            .field("rule", &self.rule.is_some())
            .field("mask", &self.mask)
            .finish()
    }
}

impl InputFilter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn masked(mask: InputMask) -> Self {
        Self {
            mask: Some(mask),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn chars(mut self, class: CharClass) -> Self {
        self.chars = Some(class);
        self
    }

    #[must_use]
    pub fn max_length(mut self, length: usize) -> Self {
        self.max_length = Some(length);
        self
    }

    #[must_use]
    pub fn rule(mut self, rule: impl Fn(&str) -> bool + 'static) -> Self {
        self.rule = Some(Rc::new(rule));
        self
    }

    pub fn mask(&self) -> Option<&InputMask> {
        self.mask.as_ref()
    }

    pub fn is_open(&self) -> bool {
        self.chars.is_none()
            && self.max_length.is_none()
            && self.rule.is_none()
            && self.mask.is_none()
    }

    pub fn accept(&self, current: &str, range: Range<usize>, insert: &str) -> Option<Accepted> {
        let bounds = grapheme_boundaries(current);
        let count = bounds.len() - 1;
        let range = range.start.min(count)..range.end.min(count).max(range.start.min(count));
        if let Some(mask) = &self.mask {
            return mask_edit(mask, current, &bounds, range, insert);
        }
        if insert.is_empty() {
            return Some(Accepted::Insert(String::new()));
        }
        if let Some(class) = &self.chars
            && !insert.chars().all(|ch| class.allows(ch))
        {
            return None;
        }
        let mut insert = insert.to_owned();
        if let Some(max) = self.max_length {
            let room = max.saturating_sub(count - range.len());
            let inserted = grapheme_boundaries(&insert);
            if room == 0 {
                return None;
            }
            if inserted.len() - 1 > room {
                insert.truncate(inserted[room]);
            }
        }
        if let Some(rule) = &self.rule {
            let text = splice(current, &bounds, &range, &insert);
            if !rule(&text) {
                return None;
            }
        }
        Some(Accepted::Insert(insert))
    }
}

fn splice(current: &str, bounds: &[usize], range: &Range<usize>, insert: &str) -> String {
    let mut text = String::with_capacity(current.len() + insert.len());
    text.push_str(&current[..bounds[range.start]]);
    text.push_str(insert);
    text.push_str(&current[bounds[range.end]..]);
    text
}

fn mask_edit(
    mask: &InputMask,
    current: &str,
    bounds: &[usize],
    range: Range<usize>,
    insert: &str,
) -> Option<Accepted> {
    let candidate = splice(current, bounds, &range, insert);
    let caret = range.start + grapheme_boundaries(insert).len() - 1;
    let caret_byte = grapheme_boundaries(&candidate)
        .get(caret)
        .copied()
        .unwrap_or(candidate.len());
    let after = mask.apply(&candidate);
    let mut typed = mask.apply(&candidate[..caret_byte]).value.chars().count();
    let mut value: Vec<char> = after.value.chars().collect();
    if insert.is_empty() {
        let without = mask.apply(current).value;
        if after.value == without && !range.is_empty() && typed > 0 {
            value.remove(typed - 1);
            typed -= 1;
        }
    } else {
        let base = splice(current, bounds, &range, "");
        if after.value == mask.apply(&base).value {
            return None;
        }
    }
    let value: String = value.into_iter().collect();
    let text = mask.apply(&value).display;
    let prefix: String = value.chars().take(typed).collect();
    let caret = if typed >= value.chars().count() {
        grapheme_boundaries(&text).len() - 1
    } else {
        grapheme_boundaries(&mask.apply(&prefix).display).len() - 1
    };
    Some(Accepted::Value { text, caret })
}
