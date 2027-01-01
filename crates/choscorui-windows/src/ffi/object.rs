use super::com::{E_NOINTERFACE, Guid, HResult, Interface, S_OK, Unknown};
use std::ffi::c_void;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicU32, Ordering, fence};

#[repr(C)]
pub(super) struct Base<T> {
    query: unsafe extern "system" fn(*mut Face<T>, *const Guid, *mut *mut c_void) -> HResult,
    add: unsafe extern "system" fn(*mut Face<T>) -> u32,
    release: unsafe extern "system" fn(*mut Face<T>) -> u32,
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

pub(super) struct Table<T> {
    interfaces: &'static [Guid],
    methods: *const c_void,
    target: PhantomData<T>,
}

impl<T> Table<T> {
    /// # Safety
    ///
    /// `methods` must be the method table of each interface in `interfaces`.
    /// It must start with the base for `T`.
    pub(super) const unsafe fn new<M>(interfaces: &'static [Guid], methods: &'static M) -> Self {
        Self {
            interfaces,
            methods: (&raw const *methods).cast(),
            target: PhantomData,
        }
    }
}

#[repr(C)]
pub(super) struct Face<T> {
    methods: *const c_void,
    object: *mut Object<T>,
}

struct Object<T> {
    faces: Vec<Face<T>>,
    interfaces: Vec<&'static [Guid]>,
    count: AtomicU32,
    value: T,
}

pub(super) fn object<T>(tables: &[Table<T>], value: T) -> Option<Unknown> {
    let object = Box::into_raw(Box::new(Object {
        faces: Vec::new(),
        interfaces: tables.iter().map(|table| table.interfaces).collect(),
        count: AtomicU32::new(1),
        value,
    }));
    let faces = tables.iter().map(|table| Face {
        methods: table.methods,
        object,
    });
    let faces: Vec<Face<T>> = faces.collect();
    let first = faces.as_ptr().cast_mut();
    // SAFETY: nothing else has the new object.
    unsafe { (*object).faces = faces };
    // SAFETY: a face starts with its table, the object keeps the faces, and
    // the value takes the first reference.
    unsafe { Unknown::from_raw(first.cast()) }
}

/// # Safety
///
/// `this` must be a face of a live object, and the object must live as long as
/// the result.
unsafe fn owner<'a, T>(this: *mut Face<T>) -> &'a Object<T> {
    // SAFETY: the caller promises a live face.
    let object = unsafe { (*this).object };
    // SAFETY: a face belongs to the object that it names.
    unsafe { &*object }
}

/// # Safety
///
/// `this` must be a face of a live object, and the object must live as long as
/// the result.
pub(super) unsafe fn value<'a, T>(this: *mut Face<T>) -> &'a T {
    // SAFETY: the caller promises a live face.
    &unsafe { owner(this) }.value
}

unsafe extern "system" fn query<T>(
    this: *mut Face<T>,
    iid: *const Guid,
    result: *mut *mut c_void,
) -> HResult {
    // SAFETY: the caller passes a valid identifier.
    let iid = unsafe { *iid };
    // SAFETY: the caller has a reference, so the object is live.
    let object = unsafe { owner(this) };
    let place = if iid == Unknown::IID {
        Some(0)
    } else {
        let mut lists = object.interfaces.iter();
        lists.position(|list| list.contains(&iid))
    };
    let face = place.and_then(|place| object.faces.get(place));
    let found = face.map_or(std::ptr::null(), |face| &raw const *face);
    if face.is_some() {
        // SAFETY: as above.
        unsafe { add(this) };
    }
    // SAFETY: the caller passes valid storage.
    unsafe { result.write(found.cast_mut().cast()) };
    if face.is_some() { S_OK } else { E_NOINTERFACE }
}

unsafe extern "system" fn add<T>(this: *mut Face<T>) -> u32 {
    // SAFETY: the caller has a reference, so the object is live.
    let object = unsafe { owner(this) };
    object.count.fetch_add(1, Ordering::Relaxed) + 1
}

unsafe extern "system" fn release<T>(this: *mut Face<T>) -> u32 {
    // SAFETY: the caller has a reference, so the object is live.
    let object = unsafe { owner(this) };
    let left = object.count.fetch_sub(1, Ordering::Release) - 1;
    if left == 0 {
        fence(Ordering::Acquire);
        // SAFETY: the object is still live.
        let object = unsafe { (*this).object };
        // SAFETY: this was the last reference to the box.
        drop(unsafe { Box::from_raw(object) });
    }
    left
}

#[cfg(test)]
mod tests {
    use super::super::macros::interface_types;
    use super::*;
    use std::rc::Rc;

    interface_types! {
        interface First: Unknown = "00000001-0002-0003-0405-060708090a0b" {}
        interface Second: Unknown = "00000001-0002-0003-0405-060708090a0c" {}
        interface Other: Unknown = "00000001-0002-0003-0405-060708090a0d" {}
    }

    static BASE: Base<Rc<()>> = Base::new();

    #[test]
    fn an_object_lives_until_its_last_reference_and_answers_its_interfaces() {
        let value = Rc::new(());
        let tables = [&[First::IID], &[Second::IID]].map(|list| {
            // SAFETY: both interfaces have only the base methods.
            unsafe { Table::new(list, &BASE) }
        });
        let object = object(&tables, Rc::clone(&value)).unwrap();
        let second: Second = object.cast().unwrap();
        assert_ne!(second.as_raw(), object.as_raw());
        let first: First = second.cast().unwrap();
        let identity: Unknown = second.cast().unwrap();
        assert_eq!(first.as_raw(), object.as_raw());
        assert_eq!(identity.as_raw(), object.as_raw());
        assert_eq!(second.cast::<Other>().err(), Some(E_NOINTERFACE));
        drop((object, first, identity));
        assert_eq!(Rc::strong_count(&value), 2);
        drop(second);
        assert_eq!(Rc::strong_count(&value), 1);
    }
}
