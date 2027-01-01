use super::ctypes::{CChar, CInt};
use super::macros::{libraries, opaque_types};
use std::ffi::CStr;
use std::ptr::NonNull;

opaque_types! {
    pub(crate) EnchantBroker = "EnchantBroker";
    pub(crate) EnchantDict = "EnchantDict";
}

libraries! {
    pub(crate) struct Enchant {
        library: "libenchant-2",
        sonames: ["libenchant-2.so.2"],
        headers: ["enchant.h"],
        pkg_config: "enchant-2",
        package: "libenchant-2-dev",
        functions {
            fn enchant_broker_init() -> *mut EnchantBroker;
            fn enchant_broker_free(broker: *mut EnchantBroker);
            fn enchant_broker_request_dict(broker: *mut EnchantBroker, tag: *const CChar) -> *mut EnchantDict;
            fn enchant_broker_free_dict(broker: *mut EnchantBroker, dictionary: *mut EnchantDict);
            fn enchant_dict_check(dictionary: *mut EnchantDict, word: *const CChar, length: isize) -> CInt;
            fn enchant_dict_suggest(
                dictionary: *mut EnchantDict,
                word: *const CChar,
                length: isize,
                count: *mut usize,
            ) -> *mut *mut CChar;
            fn enchant_dict_add(dictionary: *mut EnchantDict, word: *const CChar, length: isize);
            fn enchant_dict_free_string_list(dictionary: *mut EnchantDict, list: *mut *mut CChar);
        }
    }
}

pub(crate) struct Dictionaries {
    lib: &'static Enchant,
    broker: NonNull<EnchantBroker>,
    open: Vec<NonNull<EnchantDict>>,
}

impl Dictionaries {
    pub(crate) fn open<'a>(tags: impl IntoIterator<Item = &'a CStr>) -> Option<Self> {
        let lib = Enchant::get().ok()?;
        // SAFETY: plain call that returns a new broker or null.
        let broker = NonNull::new(unsafe { (lib.enchant_broker_init)() })?;
        let mut dictionaries = Self {
            lib,
            broker,
            open: Vec::new(),
        };
        for tag in tags {
            // SAFETY: the broker is live and the tag ends with NUL.
            let dictionary = unsafe {
                (lib.enchant_broker_request_dict)(broker.as_ptr(), tag.as_ptr().cast::<CChar>())
            };
            dictionaries.open.extend(NonNull::new(dictionary));
        }
        (!dictionaries.open.is_empty()).then_some(dictionaries)
    }

    pub(crate) fn accepts(&self, word: &str) -> bool {
        let (text, length) = (word.as_ptr().cast::<CChar>(), word.len().cast_signed());
        word.is_empty()
            || self.open.iter().any(|dictionary| {
                // SAFETY: the dictionary is live, and `text` is valid for
                // reads of `length` bytes.
                unsafe { (self.lib.enchant_dict_check)(dictionary.as_ptr(), text, length) == 0 }
            })
    }

    pub(crate) fn suggestions(&self, word: &str) -> Vec<String> {
        if word.is_empty() {
            return Vec::new();
        }
        let (text, length) = (word.as_ptr().cast::<CChar>(), word.len().cast_signed());
        let mut found = Vec::new();
        for dictionary in &self.open {
            let mut count = 0;
            // SAFETY: the dictionary is live, `text` is valid for reads of
            // `length` bytes, and `count` is a valid out pointer.
            let list = unsafe {
                (self.lib.enchant_dict_suggest)(dictionary.as_ptr(), text, length, &raw mut count)
            };
            if list.is_null() {
                continue;
            }
            // SAFETY: the list holds `count` string pointers and stays valid
            // until its release below.
            let entries = unsafe { std::slice::from_raw_parts(list, count) };
            for entry in entries {
                // SAFETY: each entry is a C string that lives as long as the
                // list, and the copy happens before the release.
                let entry = unsafe { CStr::from_ptr(entry.cast()) };
                found.push(entry.to_string_lossy().into_owned());
            }
            // SAFETY: the list came from this dictionary, and this is its
            // only release.
            unsafe { (self.lib.enchant_dict_free_string_list)(dictionary.as_ptr(), list) };
        }
        found
    }

    pub(crate) fn learn(&self, word: &str) {
        let (text, length) = (word.as_ptr().cast::<CChar>(), word.len().cast_signed());
        if let (Some(dictionary), false) = (self.open.first(), word.is_empty()) {
            // SAFETY: the dictionary is live, and `text` is valid for reads
            // of `length` bytes.
            unsafe { (self.lib.enchant_dict_add)(dictionary.as_ptr(), text, length) };
        }
    }
}

impl Drop for Dictionaries {
    fn drop(&mut self) {
        for dictionary in &self.open {
            // SAFETY: the dictionary came from this broker, and this is its
            // only release.
            unsafe {
                (self.lib.enchant_broker_free_dict)(self.broker.as_ptr(), dictionary.as_ptr());
            }
        }
        // SAFETY: the broker is live, and its dictionaries are released.
        unsafe { (self.lib.enchant_broker_free)(self.broker.as_ptr()) };
    }
}
