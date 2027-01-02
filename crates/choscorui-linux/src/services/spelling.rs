use crate::ffi::enchant::Dictionaries;
use std::ffi::CString;
use std::ops::Range;

pub(crate) struct Speller(Dictionaries);

fn languages(read: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .find_map(|name| read(name).filter(|value| !value.is_empty()));
    let preferred = read("LANGUAGE").unwrap_or_default();
    let mut languages = Vec::new();
    for name in preferred.split(':').chain(locale.as_deref()) {
        let name = name.split(['.', '@']).next().unwrap_or_default();
        let known = languages.iter().any(|language| language == name);
        if !known && !matches!(name, "" | "C" | "POSIX") {
            languages.push(name.to_owned());
        }
    }
    languages
}

fn joins(text: &str, at: usize, letter: char) -> bool {
    matches!(letter, '\'' | '’')
        && text[at + letter.len_utf8()..]
            .chars()
            .next()
            .is_some_and(char::is_alphabetic)
}

fn is_mark(letter: char) -> bool {
    matches!(letter, '\u{300}'..='\u{36f}')
}

fn words(text: &str) -> Vec<Range<usize>> {
    let mut words = Vec::new();
    let mut start = 0;
    for token in text.split_inclusive(char::is_whitespace) {
        let base = start;
        start += token.len();
        let technical = ["://", "@", "\\", "_"];
        if technical.iter().any(|sign| token.contains(sign)) || token.starts_with('/') {
            continue;
        }
        let mut word: Option<Range<usize>> = None;
        let mut numbered = false;
        for (at, letter) in token.char_indices().chain([(token.len(), ' ')]) {
            let end = base + at + letter.len_utf8();
            if letter.is_alphanumeric()
                || (word.is_some() && (is_mark(letter) || joins(token, at, letter)))
            {
                numbered |= letter.is_numeric();
                word.get_or_insert(base + at..end).end = end;
            } else {
                words.extend(word.take().filter(|_| !numbered));
                numbered = false;
            }
        }
    }
    words
}

impl Speller {
    pub(crate) fn from_env() -> Option<Self> {
        let preferred = Self::open(&languages(|name| std::env::var(name).ok()));
        preferred.or_else(|| Self::open(&["en_US".to_owned()]))
    }

    fn open(languages: &[String]) -> Option<Self> {
        let tags: Vec<CString> = languages
            .iter()
            .filter_map(|language| CString::new(language.as_str()).ok())
            .collect();
        Dictionaries::open(tags.iter().map(CString::as_c_str)).map(Self)
    }

    pub(crate) fn misspelled(&self, text: &str) -> Vec<Range<usize>> {
        let mut wrong = words(text);
        wrong.retain(|word| !self.accepts(&text[word.clone()]));
        wrong
    }

    fn accepts(&self, word: &str) -> bool {
        self.0.accepts(word) || (word.contains('’') && self.0.accepts(&word.replace('’', "'")))
    }

    pub(crate) fn suggestions(&self, word: &str) -> Vec<String> {
        self.0.suggestions(word)
    }

    pub(crate) fn learn(&self, word: &str) {
        self.0.learn(word);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_languages_of_the_user_come_in_order() {
        let read = |name: &str| match name {
            "LANGUAGE" => Some("vi:en_GB".to_owned()),
            "LC_ALL" => Some(String::new()),
            "LANG" => Some("vi.UTF-8".to_owned()),
            _ => None,
        };
        assert_eq!(languages(read), ["vi", "en_GB"]);
        assert!(languages(|name| (name == "LANG").then(|| "C.UTF-8".to_owned())).is_empty());
    }

    #[test]
    fn words_leave_out_numbers_addresses_and_paths() {
        let text = "Don't send ‘chào’ 2nd https://a.b/c me@x.org /usr/bin, l’été e\u{301}a.";
        let found: Vec<&str> = words(text).into_iter().map(|word| &text[word]).collect();
        assert_eq!(found, ["Don't", "send", "chào", "l’été", "e\u{301}a"]);
    }

    #[test]
    fn a_wrong_word_is_marked_and_gets_its_correction() {
        let speller = Speller::open(&["en_US".to_owned()])
            .expect("install libenchant-2-dev and hunspell-en-us, as in scripts/linux/Dockerfile");
        let text = "We don’t recieve the letter";
        let wrong = speller.misspelled(text);
        let wrong: Vec<&str> = wrong.into_iter().map(|word| &text[word]).collect();
        assert_eq!(wrong, ["recieve"]);
        assert!(
            speller
                .suggestions("recieve")
                .contains(&"receive".to_owned())
        );
    }
}
