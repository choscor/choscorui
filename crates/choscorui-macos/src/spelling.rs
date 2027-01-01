use crate::desktop::{ns_string, shared_application};
use crate::ffi::block::{GlobalBlock, SpellingArgs, SpellingHandler};
use crate::ffi::foundation::{NSString, array_items, string};
use crate::ffi::geometry::NSRange;
use crate::ffi::retained::Retained;
use crate::ffi::window::{
    CHECK_SPELLING, CHECK_TYPE_SPELLING, LEARN_WORD, NSSpellChecker, REQUEST_CHECKING,
    SPELL_CHECKER, SPELLING_GUESSES,
};
use crate::{DesktopError, Pool};
use std::ops::Range;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU8, Ordering};

const IDLE: u8 = 0;
const ASKED: u8 = 1;
const READY: u8 = 2;
const MISTAKES: &str = "qzxvkj teh wrod";

static SERVER: AtomicU8 = AtomicU8::new(IDLE);

struct Answer;

impl SpellingHandler for Answer {
    fn checked(mistakes: usize) {
        SERVER.store(if mistakes > 0 { READY } else { IDLE }, Ordering::SeqCst);
    }
}

fn checker() -> Result<Retained<NSSpellChecker>, DesktopError> {
    shared_application()?;
    SPELL_CHECKER
        .class_send(())?
        .ok_or(DesktopError::AppKitUnavailable)
}

fn ready(checker: &Retained<NSSpellChecker>) -> Result<(), DesktopError> {
    static BLOCK: LazyLock<GlobalBlock<SpellingArgs>> =
        LazyLock::new(GlobalBlock::spelling::<Answer>);
    let asked = SERVER.compare_exchange(IDLE, ASKED, Ordering::SeqCst, Ordering::SeqCst);
    if asked.is_ok() {
        let text = ns_string(MISTAKES)?;
        let range = NSRange {
            location: 0,
            length: MISTAKES.len(),
        };
        let block = BLOCK.as_block();
        REQUEST_CHECKING.send(checker, (&text, range, CHECK_TYPE_SPELLING, None, 0, block));
    }
    if SERVER.load(Ordering::SeqCst) == READY {
        Ok(())
    } else {
        Err(DesktopError::Starting)
    }
}

fn byte_at(text: &str, unit: usize) -> usize {
    let mut units = 0;
    for (byte, ch) in text.char_indices() {
        if units >= unit {
            return byte;
        }
        units += ch.len_utf16();
    }
    text.len()
}

pub fn misspelled(text: &str) -> Result<Vec<Range<usize>>, DesktopError> {
    let _pool = Pool::new()?;
    let checker = checker()?;
    ready(&checker)?;
    let native = ns_string(text)?;
    let length = text.encode_utf16().count();
    let mut found = Vec::new();
    let mut from = 0;
    while from < length {
        let Ok(start) = isize::try_from(from) else {
            break;
        };
        let word = CHECK_SPELLING.send(&checker, (&native, start));
        if word.length == 0 || word.location < from || word.location >= length {
            break;
        }
        from = word.location + word.length;
        found.push(byte_at(text, word.location)..byte_at(text, from));
    }
    Ok(found)
}

pub fn spelling_suggestions(word: &str) -> Result<Vec<String>, DesktopError> {
    let _pool = Pool::new()?;
    let checker = checker()?;
    let native = ns_string(word)?;
    let range = NSRange {
        location: 0,
        length: word.encode_utf16().count(),
    };
    let guesses = SPELLING_GUESSES.send(&checker, (range, &native, None, 0));
    Ok(guesses.map_or_else(Vec::new, |guesses| {
        array_items(&guesses)
            .filter_map(|guess| guess.downcast::<NSString>())
            .filter_map(string)
            .collect()
    }))
}

pub fn learn_spelling(word: &str) -> Result<(), DesktopError> {
    let _pool = Pool::new()?;
    LEARN_WORD.send(&*checker()?, (&*ns_string(word)?,));
    Ok(())
}
