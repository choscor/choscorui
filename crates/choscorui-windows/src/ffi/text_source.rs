use super::com::{E_INVALIDARG, E_NOINTERFACE, Guid, HResult, Interface, S_OK, Unknown};
use super::direct_write::DWRITE_SCRIPT_ANALYSIS;
use std::cell::RefCell;
use std::ffi::c_void;
use std::marker::PhantomData;
use std::ops::Range;

const SOURCE: Guid = Guid::parse("688e1a58-5094-47c8-adc8-fbcea60ae92b");
const SINK: Guid = Guid::parse("5810cd44-0ca0-4701-b3fa-bec5182ae4f6");

#[repr(C)]
struct UnknownTable {
    query: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> HResult,
    add: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
struct SourceTable {
    unknown: UnknownTable,
    text_at:
        unsafe extern "system" fn(*mut TextSource<'_>, u32, *mut *const u16, *mut u32) -> HResult,
    text_before:
        unsafe extern "system" fn(*mut TextSource<'_>, u32, *mut *const u16, *mut u32) -> HResult,
    direction: unsafe extern "system" fn(*mut TextSource<'_>) -> u32,
    locale:
        unsafe extern "system" fn(*mut TextSource<'_>, u32, *mut u32, *mut *const u16) -> HResult,
    numbers:
        unsafe extern "system" fn(*mut TextSource<'_>, u32, *mut u32, *mut *mut c_void) -> HResult,
}

#[repr(C)]
struct SinkTable {
    unknown: UnknownTable,
    script: unsafe extern "system" fn(
        *mut ScriptSink,
        u32,
        u32,
        *const DWRITE_SCRIPT_ANALYSIS,
    ) -> HResult,
    breaks: unsafe extern "system" fn(*mut ScriptSink, u32, u32, *const c_void) -> HResult,
    level: unsafe extern "system" fn(*mut ScriptSink, u32, u32, u8, u8) -> HResult,
    numbers: unsafe extern "system" fn(*mut ScriptSink, u32, u32, *mut c_void) -> HResult,
}

static SOURCE_TABLE: SourceTable = SourceTable {
    unknown: UnknownTable {
        query: query_source,
        add: count,
        release: count,
    },
    text_at,
    text_before,
    direction,
    locale,
    numbers: source_numbers,
};

static SINK_TABLE: SinkTable = SinkTable {
    unknown: UnknownTable {
        query: query_sink,
        add: count,
        release: count,
    },
    script,
    breaks,
    level,
    numbers: sink_numbers,
};

#[repr(C)]
pub(super) struct TextSource<'a> {
    table: *const SourceTable,
    text: *const u16,
    length: u32,
    locale: *const u16,
    right_to_left: bool,
    borrowed: PhantomData<&'a [u16]>,
}

impl<'a> TextSource<'a> {
    pub(super) fn new(text: &'a [u16], locale: &'a [u16], right_to_left: bool) -> Self {
        Self {
            table: &raw const SOURCE_TABLE,
            text: text.as_ptr(),
            length: text.len() as u32,
            locale: locale.as_ptr(),
            right_to_left,
            borrowed: PhantomData,
        }
    }

    pub(super) fn as_raw(&self) -> *mut c_void {
        (&raw const *self).cast_mut().cast()
    }
}

#[repr(C)]
pub(super) struct ScriptSink {
    table: *const SinkTable,
    runs: RefCell<Vec<(Range<usize>, DWRITE_SCRIPT_ANALYSIS)>>,
}

impl ScriptSink {
    pub(super) fn new() -> Self {
        Self {
            table: &raw const SINK_TABLE,
            runs: RefCell::default(),
        }
    }

    pub(super) fn as_raw(&self) -> *mut c_void {
        (&raw const *self).cast_mut().cast()
    }

    pub(super) fn into_runs(self) -> Vec<(Range<usize>, DWRITE_SCRIPT_ANALYSIS)> {
        self.runs.into_inner()
    }
}

fn query(this: *mut c_void, known: bool, result: *mut *mut c_void) -> HResult {
    let (value, status) = if known {
        (this, S_OK)
    } else {
        (std::ptr::null_mut(), E_NOINTERFACE)
    };
    // SAFETY: the caller of the two methods below passes valid storage.
    unsafe { result.write(value) };
    status
}

unsafe extern "system" fn query_source(
    this: *mut c_void,
    iid: *const Guid,
    result: *mut *mut c_void,
) -> HResult {
    // SAFETY: the caller passes a valid identifier.
    let iid = unsafe { *iid };
    query(this, iid == SOURCE || iid == Unknown::IID, result)
}

unsafe extern "system" fn query_sink(
    this: *mut c_void,
    iid: *const Guid,
    result: *mut *mut c_void,
) -> HResult {
    // SAFETY: the caller passes a valid identifier.
    let iid = unsafe { *iid };
    query(this, iid == SINK || iid == Unknown::IID, result)
}

unsafe extern "system" fn count(_this: *mut c_void) -> u32 {
    1
}

unsafe extern "system" fn text_at(
    this: *mut TextSource<'_>,
    position: u32,
    text: *mut *const u16,
    length: *mut u32,
) -> HResult {
    // SAFETY: the source lives for the call that uses it.
    let source = unsafe { &*this };
    let (start, rest) = if position < source.length {
        // SAFETY: the position is inside the text.
        let start = unsafe { source.text.add(position as usize) };
        (start, source.length - position)
    } else {
        (std::ptr::null(), 0)
    };
    // SAFETY: the caller passes valid storage.
    unsafe { text.write(start) };
    // SAFETY: as above.
    unsafe { length.write(rest) };
    S_OK
}

unsafe extern "system" fn text_before(
    this: *mut TextSource<'_>,
    position: u32,
    text: *mut *const u16,
    length: *mut u32,
) -> HResult {
    // SAFETY: the source lives for the call that uses it.
    let source = unsafe { &*this };
    let (start, before) = if position == 0 || position > source.length {
        (std::ptr::null(), 0)
    } else {
        (source.text, position)
    };
    // SAFETY: the caller passes valid storage.
    unsafe { text.write(start) };
    // SAFETY: as above.
    unsafe { length.write(before) };
    S_OK
}

unsafe extern "system" fn direction(this: *mut TextSource<'_>) -> u32 {
    // SAFETY: the source lives for the call that uses it.
    let source = unsafe { &*this };
    u32::from(source.right_to_left)
}

unsafe extern "system" fn locale(
    this: *mut TextSource<'_>,
    position: u32,
    length: *mut u32,
    name: *mut *const u16,
) -> HResult {
    // SAFETY: the source lives for the call that uses it.
    let source = unsafe { &*this };
    // SAFETY: the caller passes valid storage.
    unsafe { length.write(source.length.saturating_sub(position)) };
    // SAFETY: as above.
    unsafe { name.write(source.locale) };
    S_OK
}

unsafe extern "system" fn source_numbers(
    this: *mut TextSource<'_>,
    position: u32,
    length: *mut u32,
    substitution: *mut *mut c_void,
) -> HResult {
    // SAFETY: the source lives for the call that uses it.
    let source = unsafe { &*this };
    // SAFETY: the caller passes valid storage.
    unsafe { length.write(source.length.saturating_sub(position)) };
    // SAFETY: as above.
    unsafe { substitution.write(std::ptr::null_mut()) };
    S_OK
}

unsafe extern "system" fn script(
    this: *mut ScriptSink,
    position: u32,
    length: u32,
    analysis: *const DWRITE_SCRIPT_ANALYSIS,
) -> HResult {
    // SAFETY: the sink lives for the call that uses it.
    let sink = unsafe { &*this };
    // SAFETY: the caller passes a valid analysis.
    let analysis = unsafe { *analysis };
    let Ok(mut runs) = sink.runs.try_borrow_mut() else {
        return E_INVALIDARG;
    };
    let start = position as usize;
    runs.push((start..start + length as usize, analysis));
    S_OK
}

unsafe extern "system" fn breaks(
    _this: *mut ScriptSink,
    _position: u32,
    _length: u32,
    _breakpoints: *const c_void,
) -> HResult {
    S_OK
}

unsafe extern "system" fn level(
    _this: *mut ScriptSink,
    _position: u32,
    _length: u32,
    _explicit: u8,
    _resolved: u8,
) -> HResult {
    S_OK
}

unsafe extern "system" fn sink_numbers(
    _this: *mut ScriptSink,
    _position: u32,
    _length: u32,
    _substitution: *mut c_void,
) -> HResult {
    S_OK
}
