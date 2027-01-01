use super::com::{Guid, HResult, Unknown, created};
use super::imaging::create_instance;
use super::macros::{constants, functions, interfaces};
use super::shell::take_text;
use super::system::{text, wide};
use std::ffi::c_void;
use std::ops::Range;

functions! {
    link "kernel32" {
        fn GetUserPreferredUILanguages(
            dwFlags: u32,
            pulNumLanguages: *mut u32,
            pwszLanguagesBuffer: *mut u16,
            pcchLanguagesBuffer: *mut u32,
        ) -> i32;
    }
}

constants! {
    MUI_LANGUAGE_NAME: u32 = 8;
}

interfaces! {
    interface IEnumString: Unknown = "00000101-0000-0000-c000-000000000046" {
        3 => fn Next(celt: u32, rgelt: *mut *mut u16, pceltFetched: *mut u32) -> HResult;
    }
    interface ISpellingError: Unknown = "b7c82d61-fbe8-4b47-9b27-6c0d2e0de0a3" {
        3 => fn get_StartIndex(value: *mut u32) -> HResult;
        4 => fn get_Length(value: *mut u32) -> HResult;
    }
    interface IEnumSpellingError: Unknown = "803e3bd4-2828-4410-8290-418d1d73c762" {
        3 => fn Next(value: *mut *mut c_void) -> HResult;
    }
    interface ISpellChecker: Unknown = "b6fd0b71-e2bc-4653-8d05-f197e412770b" {
        4 => fn Check(text: *const u16, value: *mut *mut c_void) -> HResult;
        5 => fn Suggest(word: *const u16, value: *mut *mut c_void) -> HResult;
        6 => fn Add(word: *const u16) -> HResult;
    }
    interface ISpellCheckerFactory: Unknown = "8e018a9d-2415-4677-bf08-794ea61f94bb" {
        4 => fn IsSupported(languageTag: *const u16, value: *mut i32) -> HResult;
        5 => fn CreateSpellChecker(languageTag: *const u16, value: *mut *mut c_void) -> HResult;
    }
}

const FACTORY: Guid = Guid::parse("7ab36653-1796-484b-bdfa-e74f1db7c1dc");
const LANGUAGES_LENGTH: usize = 1024;

pub(crate) fn user_languages() -> Vec<String> {
    let mut buffer = [0_u16; LANGUAGES_LENGTH];
    let (mut count, mut length) = (0, buffer.len() as u32);
    // SAFETY: the buffer has the stated length, and the count is storage.
    let found = unsafe {
        GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &raw mut count,
            buffer.as_mut_ptr(),
            &raw mut length,
        )
    };
    if found == 0 {
        return Vec::new();
    }
    buffer
        .split(|unit| *unit == 0)
        .take_while(|name| !name.is_empty())
        .map(text)
        .collect()
}

pub(crate) struct Checker(ISpellChecker);

pub(crate) struct Checkers(ISpellCheckerFactory);

impl Checkers {
    pub(crate) fn new() -> Option<Self> {
        // SAFETY: the factory of Windows runs its checkers out of process.
        unsafe { create_instance(&FACTORY) }.ok().map(Self)
    }

    pub(crate) fn open(&self, language: &str) -> Option<Checker> {
        let language = wide(language);
        let mut supported = 0;
        // SAFETY: the tag ends with a zero, and the result is storage.
        unsafe { self.0.IsSupported(language.as_ptr(), &raw mut supported) }
            .ok()
            .ok()?;
        if supported == 0 {
            return None;
        }
        // SAFETY: the tag ends with a zero, and the result is storage.
        let call = |checker: *mut *mut c_void| unsafe {
            self.0.CreateSpellChecker(language.as_ptr(), checker)
        };
        // SAFETY: a success stores a new checker.
        unsafe { created(call) }.ok().map(Checker)
    }
}

impl Checker {
    pub(crate) fn errors(&self, text: &str) -> Result<Vec<Range<usize>>, HResult> {
        let text = wide(text);
        // SAFETY: the text ends with a zero, and the result is storage.
        let call = |errors: *mut *mut c_void| unsafe { self.0.Check(text.as_ptr(), errors) };
        // SAFETY: a success stores a new enumerator.
        let errors: IEnumSpellingError = unsafe { created(call) }?;
        let mut ranges = Vec::new();
        loop {
            // SAFETY: the result is valid storage.
            let call = |error: *mut *mut c_void| unsafe { errors.Next(error) };
            // SAFETY: a success stores null or a new error.
            let Ok(error) = (unsafe { created::<ISpellingError>(call) }) else {
                return Ok(ranges);
            };
            let (mut start, mut length) = (0, 0);
            // SAFETY: the result is valid storage.
            unsafe { error.get_StartIndex(&raw mut start) }.ok()?;
            // SAFETY: the result is valid storage.
            unsafe { error.get_Length(&raw mut length) }.ok()?;
            ranges.push(start as usize..(start + length) as usize);
        }
    }

    pub(crate) fn suggestions(&self, word: &str) -> Result<Vec<String>, HResult> {
        let word = wide(word);
        // SAFETY: the word ends with a zero, and the result is storage.
        let call = |words: *mut *mut c_void| unsafe { self.0.Suggest(word.as_ptr(), words) };
        // SAFETY: a success stores a new enumerator.
        let words: IEnumString = unsafe { created(call) }?;
        let mut suggestions = Vec::new();
        loop {
            let (mut word, mut count) = (std::ptr::null_mut(), 0);
            // SAFETY: there is storage for one text and for the count.
            unsafe { words.Next(1, &raw mut word, &raw mut count) }.ok()?;
            if count == 0 || word.is_null() {
                return Ok(suggestions);
            }
            // SAFETY: the enumerator gives a text that the caller owns.
            suggestions.push(String::from_utf16_lossy(&unsafe { take_text(word) }));
        }
    }

    pub(crate) fn learn(&self, word: &str) -> Result<(), HResult> {
        let word = wide(word);
        // SAFETY: the word ends with a zero.
        unsafe { self.0.Add(word.as_ptr()) }.ok()
    }
}
