use super::encode::Encode;
use super::runtime;
use crate::Error;
use std::ffi::{CStr, c_void};
use std::marker::{PhantomData, PhantomPinned};
use std::ptr::NonNull;

#[repr(C)]
pub(crate) struct Obj<C> {
    _opaque: [u8; 0],
    _marker: PhantomData<(*mut C, PhantomPinned)>,
}

#[repr(C)]
pub(crate) struct AnyClass {
    _opaque: [u8; 0],
    _marker: PhantomData<(*mut u8, PhantomPinned)>,
}

#[repr(C)]
pub(crate) struct AnyProtocol {
    _opaque: [u8; 0],
    _marker: PhantomData<(*mut u8, PhantomPinned)>,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ReceiverKind {
    Class,
    Protocol,
}

pub(crate) trait Receiver: 'static {
    const NAME: &'static CStr;
    #[cfg(test)]
    const KIND: ReceiverKind;
    #[cfg(test)]
    const IMPLEMENTATION: Option<&'static CStr> = None;
}

pub(crate) trait ClassType: Receiver {
    fn class() -> Result<&'static AnyClass, Error> {
        lookup_class(Self::NAME).ok_or(Error::AppKitUnavailable)
    }
}

pub(crate) trait IsA<S: ClassType>: ClassType {}

pub(crate) trait ProtocolType: Receiver {
    fn protocol() -> Result<&'static AnyProtocol, Error> {
        runtime::get_protocol(Self::NAME).ok_or(Error::AppKitUnavailable)
    }
}

pub(crate) fn lookup_class(name: &CStr) -> Option<&'static AnyClass> {
    runtime::get_class(name)
}

impl<C> Obj<C> {
    pub(crate) fn upcast<S: ClassType>(&self) -> &Obj<S>
    where
        C: IsA<S>,
    {
        self.cast()
    }

    pub(crate) fn addr(&self) -> usize {
        std::ptr::from_ref(self).addr()
    }

    pub(in crate::ffi) fn cast<D>(&self) -> &Obj<D> {
        let pointer = NonNull::from(self).cast::<Obj<D>>();
        // SAFETY: `Obj` is a zero-sized opaque handle, so the cast keeps
        // the same object pointer and the same borrow.
        unsafe { pointer.as_ref() }
    }
}

impl<C> Encode for &Obj<C>
where
    C: Receiver,
{
    fn encode(out: &mut String) {
        out.push('@');
    }
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Sel(NonNull<c_void>);

impl Sel {
    pub(crate) fn register(name: &CStr) -> Self {
        runtime::register_selector(name)
    }
}

macro_rules! objc_class {
    ($name:ident $(= $runtime:literal)?) => {
        pub(crate) enum $name {}
        $crate::ffi::class::objc_class!(@receiver $name, $crate::ffi::class::objc_class!(@runtime $name $($runtime)?), None);
        impl $crate::ffi::class::IsA<$name> for $name {}
    };
    ($name:ident $(= $runtime:literal)? $(in $implementation:literal)? : $superclass:ident $(: $ancestor:ident)*) => {
        pub(crate) enum $name {}
        $crate::ffi::class::objc_class!(
            @receiver $name,
            $crate::ffi::class::objc_class!(@runtime $name $($runtime)?),
            $crate::ffi::class::objc_class!(@implementation $($implementation)?)
        );
        $crate::ffi::class::objc_class!(@chain $name: $superclass $(: $ancestor)*);
    };
    (@runtime $name:ident) => {
        stringify!($name)
    };
    (@runtime $name:ident $runtime:literal) => {
        $runtime
    };
    (@implementation) => {
        None
    };
    (@implementation $implementation:literal) => {
        Some(match ::std::ffi::CStr::from_bytes_with_nul(concat!($implementation, "\0").as_bytes()) {
            Ok(name) => name,
            Err(_) => panic!("class names contain no NUL"),
        })
    };
    (@receiver $name:ident, $runtime:expr, $implementation:expr) => {
        impl $crate::ffi::class::Receiver for $name {
            const NAME: &'static ::std::ffi::CStr =
                match ::std::ffi::CStr::from_bytes_with_nul(concat!($runtime, "\0").as_bytes()) {
                    Ok(name) => name,
                    Err(_) => panic!("class names contain no NUL"),
                };
            #[cfg(test)]
            const KIND: $crate::ffi::class::ReceiverKind = $crate::ffi::class::ReceiverKind::Class;
            #[cfg(test)]
            const IMPLEMENTATION: Option<&'static ::std::ffi::CStr> = $implementation;
        }
        impl $crate::ffi::class::ClassType for $name {}
    };
    (@chain $name:ident : $superclass:ident $(: $ancestor:ident)*) => {
        impl $crate::ffi::class::IsA<$name> for $name {}
        impl $crate::ffi::class::IsA<$superclass> for $name {}
        $(impl $crate::ffi::class::IsA<$ancestor> for $name {})*
        impl ::std::ops::Deref for $crate::ffi::class::Obj<$name> {
            type Target = $crate::ffi::class::Obj<$superclass>;
            fn deref(&self) -> &Self::Target {
                self.cast()
            }
        }
    };
}
pub(crate) use objc_class;

macro_rules! objc_protocol {
    ($name:ident $(= $runtime:literal)?) => {
        pub(crate) enum $name {}
        impl $crate::ffi::class::Receiver for $name {
            const NAME: &'static ::std::ffi::CStr =
                match ::std::ffi::CStr::from_bytes_with_nul(
                    concat!($crate::ffi::class::objc_class!(@runtime $name $($runtime)?), "\0").as_bytes(),
                ) {
                    Ok(name) => name,
                    Err(_) => panic!("protocol names contain no NUL"),
                };
            #[cfg(test)]
            const KIND: $crate::ffi::class::ReceiverKind = $crate::ffi::class::ReceiverKind::Protocol;
        }
        impl $crate::ffi::class::ProtocolType for $name {}
        impl ::std::ops::Deref for $crate::ffi::class::Obj<$name> {
            type Target = $crate::ffi::class::Obj<$crate::ffi::foundation::NSObject>;
            fn deref(&self) -> &Self::Target {
                self.cast()
            }
        }
    };
}
pub(crate) use objc_protocol;

impl Encode for &'static AnyProtocol {
    fn encode(out: &mut String) {
        out.push('@');
    }
}

impl Encode for &'static AnyClass {
    fn encode(out: &mut String) {
        out.push('#');
    }
}

impl Encode for Sel {
    fn encode(out: &mut String) {
        out.push(':');
    }
}
