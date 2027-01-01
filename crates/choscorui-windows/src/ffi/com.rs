use super::macros::functions;
use std::ffi::c_void;
use std::fmt;
use std::marker::PhantomData;
use std::ptr::NonNull;
use std::sync::Once;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub(crate) struct Guid {
    pub(crate) data1: u32,
    pub(crate) data2: u16,
    pub(crate) data3: u16,
    pub(crate) data4: [u8; 8],
}

impl Guid {
    pub(crate) const fn parse(text: &str) -> Self {
        let text = text.as_bytes();
        assert!(text.len() == 36, "a GUID has 36 characters");
        let mut value = 0_u128;
        let mut index = 0;
        while index < text.len() {
            let digit = match text[index] {
                digit @ b'0'..=b'9' => digit - b'0',
                digit @ b'a'..=b'f' => digit - b'a' + 10,
                digit @ b'A'..=b'F' => digit - b'A' + 10,
                b'-' => {
                    index += 1;
                    continue;
                }
                _ => panic!("a GUID has hexadecimal digits"),
            };
            value = (value << 4) | digit as u128;
            index += 1;
        }
        Self {
            data1: (value >> 96) as u32,
            data2: (value >> 80) as u16,
            data3: (value >> 64) as u16,
            data4: (value as u64).to_be_bytes(),
        }
    }
}

#[repr(transparent)]
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct HResult(pub(crate) i32);

pub(crate) const S_OK: HResult = HResult(0);
pub(crate) const E_NOTIMPL: HResult = HResult(0x8000_4001_u32 as i32);
pub(crate) const E_NOINTERFACE: HResult = HResult(0x8000_4002_u32 as i32);
pub(crate) const E_POINTER: HResult = HResult(0x8000_4003_u32 as i32);
pub(crate) const E_FAIL: HResult = HResult(0x8000_4005_u32 as i32);
pub(crate) const E_INVALIDARG: HResult = HResult(0x8007_0057_u32 as i32);

impl HResult {
    pub(crate) fn ok(self) -> Result<(), Self> {
        if self.0 < 0 { Err(self) } else { Ok(()) }
    }
}

impl fmt::Debug for HResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:#010x}", self.0)
    }
}

impl fmt::Display for HResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

impl std::error::Error for HResult {}

#[repr(transparent)]
#[derive(Debug)]
pub(crate) struct Unknown(NonNull<c_void>);

type QueryInterface =
    unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> HResult;
type Count = unsafe extern "system" fn(*mut c_void) -> u32;

impl Unknown {
    pub(crate) fn as_raw(&self) -> *mut c_void {
        self.0.as_ptr()
    }

    /// # Safety
    ///
    /// `raw` must be null or an interface pointer whose reference moves to
    /// the returned value.
    pub(super) unsafe fn from_raw(raw: *mut c_void) -> Option<Self> {
        NonNull::new(raw).map(Self)
    }

    /// # Safety
    ///
    /// `M` must be the type of the method in slot `slot` of the interface.
    pub(super) unsafe fn method<M: Copy>(&self, slot: usize) -> M {
        const {
            assert!(size_of::<M>() == size_of::<*const c_void>());
        }
        let object = self.0.as_ptr().cast::<*const M>();
        // SAFETY: an interface pointer points to the pointer of its table.
        let table = unsafe { *object };
        // SAFETY: the caller names a slot of the table.
        let method = unsafe { table.add(slot) };
        // SAFETY: the slot holds a method of the type that the caller names.
        unsafe { *method }
    }

    fn query(&self, iid: &Guid) -> Result<Self, HResult> {
        let mut raw = std::ptr::null_mut();
        // SAFETY: slot 0 of each interface is QueryInterface.
        let query: QueryInterface = unsafe { self.method(0) };
        // SAFETY: the object is live, and both pointers are valid.
        unsafe { query(self.as_raw(), iid, &raw mut raw) }.ok()?;
        // SAFETY: a successful query returns a new reference.
        unsafe { Self::from_raw(raw) }.ok_or(E_POINTER)
    }
}

impl Clone for Unknown {
    fn clone(&self) -> Self {
        // SAFETY: slot 1 of each interface is AddRef.
        let add: Count = unsafe { self.method(1) };
        // SAFETY: the object is live.
        unsafe { add(self.as_raw()) };
        Self(self.0)
    }
}

impl Drop for Unknown {
    fn drop(&mut self) {
        // SAFETY: slot 2 of each interface is Release.
        let release: Count = unsafe { self.method(2) };
        // SAFETY: `self` owns one reference to the live object.
        unsafe { release(self.as_raw()) };
    }
}

functions! {
    link "ole32" {
        fn CoIncrementMTAUsage(pCookie: *mut *mut c_void) -> HResult;
        fn OleInitialize(pvReserved: *mut c_void) -> HResult;
        fn OleUninitialize();
    }
}

pub(super) fn permit_objects() {
    static SHARED: Once = Once::new();
    SHARED.call_once(|| {
        let mut cookie = std::ptr::null_mut();
        // SAFETY: the cookie is valid storage.
        unsafe { CoIncrementMTAUsage(&raw mut cookie) };
    });
}

pub(crate) struct Apartment {
    entered: bool,
    thread: PhantomData<*const ()>,
}

impl Apartment {
    pub(crate) fn enter() -> Self {
        // SAFETY: the argument is always null.
        let entered = unsafe { OleInitialize(std::ptr::null_mut()) }.ok().is_ok();
        Self {
            entered,
            thread: PhantomData,
        }
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.entered {
            // SAFETY: this value entered the apartment on the same thread.
            unsafe { OleUninitialize() };
        }
    }
}

pub(crate) trait Interface: Sized {
    const IID: Guid;

    fn from_unknown(unknown: Unknown) -> Self;
    fn unknown(&self) -> &Unknown;

    fn as_raw(&self) -> *mut c_void {
        self.unknown().as_raw()
    }

    fn cast<T: Interface>(&self) -> Result<T, HResult> {
        self.unknown().query(&T::IID).map(T::from_unknown)
    }
}

impl Interface for Unknown {
    const IID: Guid = Guid::parse("00000000-0000-0000-c000-000000000046");

    fn from_unknown(unknown: Unknown) -> Self {
        unknown
    }

    fn unknown(&self) -> &Unknown {
        self
    }
}

/// # Safety
///
/// When `call` succeeds, it must store null or a new reference to an object
/// of the interface `T` in its argument.
pub(super) unsafe fn created<T: Interface>(
    call: impl FnOnce(*mut *mut c_void) -> HResult,
) -> Result<T, HResult> {
    let mut raw = std::ptr::null_mut();
    call(&raw mut raw).ok()?;
    // SAFETY: the caller promises a new reference.
    unsafe { Unknown::from_raw(raw) }
        .map(T::from_unknown)
        .ok_or(E_POINTER)
}

/// # Safety
///
/// `raw` must be null or a live interface pointer of the type `T`.
pub(super) unsafe fn borrowed<T: Interface>(raw: *mut c_void) -> Option<T> {
    // SAFETY: the value does not release the reference of the caller,
    // because `ManuallyDrop` keeps it.
    let unknown = unsafe { Unknown::from_raw(raw) }?;
    let unknown = std::mem::ManuallyDrop::new(unknown);
    Some(T::from_unknown(Unknown::clone(&unknown)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guid_reads_its_text_form() {
        assert_eq!(
            Guid::parse("2cd90694-12e2-11dc-9fed-001143a055f9"),
            Guid {
                data1: 0x2cd9_0694,
                data2: 0x12e2,
                data3: 0x11dc,
                data4: [0x9f, 0xed, 0x00, 0x11, 0x43, 0xa0, 0x55, 0xf9],
            }
        );
    }
}
