use crate::ffi::com::HResult;
use crate::ffi::spelling::{Checker, Checkers, user_languages};
use std::ops::Range;

pub(super) struct Speller(Vec<Checker>);

fn byte_ranges(text: &str, units: &[Range<usize>]) -> Vec<Range<usize>> {
    let mut at = 0;
    let mut bytes: Vec<usize> = Vec::with_capacity(text.len() + 1);
    for letter in text.chars() {
        bytes.extend(std::iter::repeat_n(at, letter.len_utf16()));
        at += letter.len_utf8();
    }
    bytes.push(at);
    units
        .iter()
        .filter_map(|range| Some(*bytes.get(range.start)?..*bytes.get(range.end)?))
        .collect()
}

impl Speller {
    pub(super) fn new() -> Option<Self> {
        let checkers = Checkers::new()?;
        let preferred = user_languages();
        let mut open: Vec<Checker> = preferred
            .iter()
            .filter_map(|language| checkers.open(language))
            .collect();
        if open.is_empty() {
            open.extend(checkers.open("en-US"));
        }
        (!open.is_empty()).then_some(Self(open))
    }

    pub(super) fn misspelled(&self, text: &str) -> Result<Vec<Range<usize>>, HResult> {
        let text: String = text
            .chars()
            .map(|letter| if letter == '\0' { ' ' } else { letter })
            .collect();
        let mut wrong: Option<Vec<Range<usize>>> = None;
        for checker in &self.0 {
            let errors = checker.errors(&text)?;
            match &mut wrong {
                Some(wrong) => wrong.retain(|range| errors.contains(range)),
                None => wrong = Some(errors),
            }
        }
        Ok(byte_ranges(&text, &wrong.unwrap_or_default()))
    }

    pub(super) fn suggestions(&self, word: &str) -> Result<Vec<String>, HResult> {
        let mut suggestions = Vec::new();
        for checker in &self.0 {
            for suggestion in checker.suggestions(word)? {
                if !suggestions.contains(&suggestion) {
                    suggestions.push(suggestion);
                }
            }
        }
        Ok(suggestions)
    }

    pub(super) fn learn(&self, word: &str) -> Result<(), HResult> {
        self.0.iter().try_for_each(|checker| checker.learn(word))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_of_units_become_ranges_of_bytes() {
        let text = "é 👩 wrnog";
        assert_eq!(byte_ranges(text, &[0..1, 5..10]), [0..2, 8..13]);
        assert_eq!(&text[8..13], "wrnog");
        assert!(byte_ranges(text, std::slice::from_ref(&(5..99))).is_empty());
    }
}
