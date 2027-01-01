use super::com::{E_NOINTERFACE, Guid, HResult, Interface, S_OK, Unknown};
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering, fence};

#[repr(C)]
pub(super) struct Base<T> {
    query: unsafe extern "system" fn(*mut Object<T>, *const Guid, *mut *mut c_void) -> HResult,
    add: unsafe extern "system" fn(*mut Object<T>) -> u32,
    release: unsafe extern "system" fn(*mut Object<T>) -> u32,
}

impl<T> Base<T> {
    pub(super) const fn new() -> Self {
        Self {
            query,
            add,
            release,
        }
    }
}

#[repr(C)]
pub(super) struct Object<T> {
    table: *const c_void,
    count: AtomicU32,
    interfaces: &'static [Guid],
    pub(super) value: T,
}

/// # Safety
///
/// `table` must be the method table of each interface in `interfaces`. It must
/// start with the base for `T`.
pub(super) unsafe fn object<T, M>(
    table: &'static M,
    interfaces: &'static [Guid],
    value: T,
) -> Option<Unknown> {
    let object = Box::into_raw(Box::new(Object {
        table: (&raw const *table).cast(),
        count: AtomicU32::new(1),
        interfaces,
        value,
    }));
    // SAFETY: the object starts with its table, and the value takes the first
    // reference.
    unsafe { Unknown::from_raw(object.cast()) }
}

unsafe extern "system" fn query<T>(
    this: *mut Object<T>,
    iid: *const Guid,
    result: *mut *mut c_void,
) -> HResult {
    // SAFETY: the caller passes a valid identifier.
    let iid = unsafe { *iid };
    // SAFETY: the caller has a reference, so the object is live.
    let own = unsafe { &*this }.interfaces;
    let known = iid == Unknown::IID || own.contains(&iid);
    let object = if known {
        // SAFETY: as above.
        unsafe { add(this) };
        this.cast()
    } else {
        std::ptr::null_mut()
    };
    // SAFETY: the caller passes valid storage.
    unsafe { result.write(object) };
    if known { S_OK } else { E_NOINTERFACE }
}

unsafe extern "system" fn add<T>(this: *mut Object<T>) -> u32 {
    // SAFETY: the caller has a reference, so the object is live.
    let object = unsafe { &*this };
    object.count.fetch_add(1, Ordering::Relaxed) + 1
}

unsafe extern "system" fn release<T>(this: *mut Object<T>) -> u32 {
    // SAFETY: the caller has a reference, so the object is live.
    let object = unsafe { &*this };
    let left = object.count.fetch_sub(1, Ordering::Release) - 1;
    if left == 0 {
        fence(Ordering::Acquire);
        // SAFETY: this was the last reference to the box.
        drop(unsafe { Box::from_raw(this) });
    }
    left
}

#[cfg(test)]
mod tests {
    use super::super::macros::interface_types;
    use super::*;
    use std::rc::Rc;

    interface_types! {
        interface Own: Unknown = "00000001-0002-0003-0405-060708090a0b" {}
        interface Other: Unknown = "00000001-0002-0003-0405-060708090a0c" {}
    }

    static TABLE: Base<Rc<()>> = Base::new();

    #[test]
    fn an_object_lives_until_its_last_reference_and_answers_its_interfaces() {
        let value = Rc::new(());
        // SAFETY: both interfaces have only the base methods.
        let object = unsafe { object(&TABLE, &[Own::IID], Rc::clone(&value)) }.unwrap();
        let own: Own = object.cast().unwrap();
        assert_eq!(object.cast::<Other>().err(), Some(E_NOINTERFACE));
        drop(object);
        assert_eq!(Rc::strong_count(&value), 2);
        drop(own);
        assert_eq!(Rc::strong_count(&value), 1);
    }
}
