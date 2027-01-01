use super::{Element, Refusal};
use choscorui_core::semantic_text::{self, Unit};
use std::cell::Cell;
use std::ops::Range;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum End {
    Start,
    Stop,
}

pub(crate) struct TextRange {
    pub(crate) element: Element,
    place: Cell<[usize; 2]>,
}

fn forward(text: &str, at: usize, unit: Option<Unit>) -> usize {
    unit.map_or_else(
        || semantic_text::char_count(text),
        |unit| semantic_text::unit_at(text, at, unit).end,
    )
}

fn back(text: &str, at: usize, unit: Option<Unit>) -> usize {
    match unit {
        Some(unit) if at > 0 => semantic_text::unit_at(text, at - 1, unit).start,
        _ => 0,
    }
}

fn walk(text: &str, from: usize, unit: Option<Unit>, steps: i32) -> (usize, i32) {
    let (mut at, mut done) = (from, 0);
    while done != steps {
        let next = if steps > 0 {
            forward(text, at, unit)
        } else {
            back(text, at, unit)
        };
        if next == at {
            break;
        }
        at = next;
        done += steps.signum();
    }
    (at, done)
}

fn unit(raw: i32) -> Option<Unit> {
    match raw {
        0 => Some(Unit::Char),
        2 => Some(Unit::Word),
        3 | 4 => Some(Unit::Line),
        _ => None,
    }
}

impl TextRange {
    pub(super) fn new(element: Element, range: Range<usize>) -> Self {
        Self {
            element,
            place: Cell::new([range.start, range.end.max(range.start)]),
        }
    }

    fn content(&self) -> Result<String, Refusal> {
        let text = self.element.text()?;
        let length = semantic_text::char_count(&text);
        self.place.set(self.place.get().map(|at| at.min(length)));
        Ok(text)
    }

    pub(crate) fn copy(&self) -> Self {
        let [start, stop] = self.place.get();
        Self::new(self.element.clone(), start..stop)
    }

    pub(crate) fn same(&self, other: &Self) -> bool {
        self.element == other.element && self.place == other.place
    }

    pub(crate) fn at(&self, end: End) -> usize {
        self.place.get()[end as usize]
    }

    fn is_empty(&self) -> bool {
        self.at(End::Start) == self.at(End::Stop)
    }

    pub(crate) fn place(&self, end: End, at: usize) {
        let [start, stop] = self.place.get();
        self.place.set(match end {
            End::Start => [at, stop.max(at)],
            End::Stop => [start.min(at), at],
        });
    }

    pub(crate) fn text(&self, limit: i32) -> Result<String, Refusal> {
        let text = self.content()?;
        let [start, stop] = self.place.get();
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        Ok(semantic_text::slice(
            &text,
            start..stop.min(start.saturating_add(limit)),
        ))
    }

    pub(crate) fn expand(&self, raw: i32) -> Result<(), Refusal> {
        let text = self.content()?;
        let length = semantic_text::char_count(&text);
        let range = match unit(raw) {
            None => 0..length,
            Some(unit) => {
                let start = self.at(End::Start);
                let last = start.min(length.saturating_sub(1));
                semantic_text::unit_at(&text, last, unit)
            }
        };
        self.place.set([range.start, range.end]);
        Ok(())
    }

    pub(crate) fn shift(&self, raw: i32, steps: i32) -> Result<i32, Refusal> {
        let text = self.content()?;
        if self.is_empty() {
            let (at, done) = walk(&text, self.at(End::Start), unit(raw), steps);
            self.place.set([at, at]);
            return Ok(done);
        }
        self.expand(raw)?;
        let length = semantic_text::char_count(&text);
        let (mut at, mut done) = walk(&text, self.at(End::Start), unit(raw), steps);
        if at == length && done > 0 {
            at = back(&text, at, unit(raw));
            done -= 1;
        }
        self.place.set([at, at]);
        self.expand(raw)?;
        Ok(done)
    }

    pub(crate) fn shift_end(&self, end: End, raw: i32, steps: i32) -> Result<i32, Refusal> {
        let text = self.content()?;
        let (at, done) = walk(&text, self.at(end), unit(raw), steps);
        self.place(end, at);
        Ok(done)
    }

    pub(crate) fn find(
        &self,
        needle: &str,
        backward: bool,
        ignore_case: bool,
    ) -> Result<Option<Self>, Refusal> {
        let fold = |character: char| {
            if ignore_case {
                character.to_lowercase().collect::<String>()
            } else {
                character.to_string()
            }
        };
        let words: Vec<String> = self.text(-1)?.chars().map(fold).collect();
        let needle: Vec<String> = needle.chars().map(fold).collect();
        if needle.is_empty() {
            return Ok(None);
        }
        let mut places = words.windows(needle.len());
        let place = if backward {
            places.rposition(|part| part == needle)
        } else {
            places.position(|part| part == needle)
        };
        let start = self.at(End::Start);
        Ok(place.map(|place| {
            let range = start + place..start + place + needle.len();
            Self::new(self.element.clone(), range)
        }))
    }

    pub(crate) fn rectangles(&self) -> Result<Vec<f64>, Refusal> {
        self.content()?;
        if self.is_empty() {
            return Ok(Vec::new());
        }
        self.element.bounds().map(Vec::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_stop_at_the_ends_of_the_text() {
        let text = "one two\nthree";
        let word = Some(Unit::Word);
        assert_eq!(walk(text, 0, word, 2), (8, 2));
        assert_eq!(walk(text, 0, word, 9), (13, 3));
        assert_eq!(walk(text, 13, word, -2), (4, -2));
        assert_eq!(walk(text, 5, Some(Unit::Char), -9), (0, -5));
        assert_eq!(walk(text, 2, Some(Unit::Line), 1), (8, 1));
        assert_eq!(walk(text, 2, None, 1), (13, 1));
        assert_eq!(walk("", 0, word, 1), (0, 0));
    }
}
