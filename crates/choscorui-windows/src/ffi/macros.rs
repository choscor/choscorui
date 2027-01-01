macro_rules! functions {
    ($(
        link $(as $kind:literal)? $library:literal {$(
            fn $name:ident($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty)?;
        )*}
    )*) => {
        $(
            #[link(name = $library $(, kind = $kind)?)]
            #[allow(non_snake_case, reason = "the arguments keep the names of the headers")]
            unsafe extern "system" {$(
                pub(super) fn $name($($arg: $ty),*) $(-> $ret)?;
            )*}
        )*

        #[cfg(test)]
        pub(super) fn functions() -> Vec<$crate::ffi::checks::Function> {
            use $crate::ffi::checks::{CValue, Function};
            vec![$($(
                Function {
                    name: stringify!($name),
                    arguments: vec![$(<$ty as CValue>::value()),*],
                    returned: $crate::ffi::macros::functions!(@size $($ret)?),
                },
            )*)*]
        }
    };
    (@size) => { 0 };
    (@size $ret:ty) => { size_of::<$ret>() };
}

macro_rules! structs {
    ($(
        $(#[$meta:meta])*
        struct $name:ident {
            $($field:ident : $ty:ty,)*
        }
    )*) => {
        $(
            $(#[$meta])*
            #[repr(C)]
            #[derive(Clone, Copy, Debug)]
            #[allow(non_snake_case, non_camel_case_types, reason = "the names of the headers")]
            #[allow(clippy::upper_case_acronyms, reason = "the names of the headers")]
            pub(crate) struct $name {
                $(pub(crate) $field: $ty,)*
            }

            impl Default for $name {
                fn default() -> Self {
                    // SAFETY: each field is a number, a pointer, a handle, or
                    // an array of them, and zero is a value of each.
                    unsafe { std::mem::zeroed() }
                }
            }

            #[cfg(test)]
            impl $crate::ffi::checks::CValue for $name {
                fn value() -> String {
                    concat!(stringify!($name), "{}").to_owned()
                }

                fn pointer() -> String {
                    concat!("static_cast<", stringify!($name), "*>(nullptr)").to_owned()
                }
            }
        )*

        #[cfg(test)]
        pub(super) fn structs() -> Vec<$crate::ffi::checks::Struct> {
            vec![$(
                $crate::ffi::checks::Struct {
                    name: stringify!($name),
                    size: size_of::<$name>(),
                    fields: vec![$((
                        stringify!($field),
                        std::mem::offset_of!($name, $field),
                        size_of::<$ty>(),
                    )),*],
                },
            )*]
        }
    };
}

macro_rules! constants {
    ($($name:ident: $ty:ty = $value:expr;)*) => {
        $(
            #[allow(non_upper_case_globals, reason = "the names of the headers")]
            pub(crate) const $name: $ty = $value;
        )*

        #[cfg(test)]
        #[allow(clippy::unnecessary_cast, reason = "the constants have different types")]
        pub(super) fn constants() -> Vec<$crate::ffi::checks::Constant> {
            vec![$(
                $crate::ffi::checks::Constant {
                    name: stringify!($name),
                    value: $name as i64,
                },
            )*]
        }
    };
}

macro_rules! interface_types {
    ($(
        interface $name:ident: $base:ty = $iid:literal {$(
            $slot:literal => fn $method:ident($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty)?;
        )*}
    )*) => {
        $(
            #[repr(transparent)]
            #[derive(Clone, Debug)]
            pub(crate) struct $name($base);

            impl std::ops::Deref for $name {
                type Target = $base;

                fn deref(&self) -> &$base {
                    &self.0
                }
            }

            impl $crate::ffi::com::Interface for $name {
                const IID: $crate::ffi::com::Guid = $crate::ffi::com::Guid::parse($iid);

                fn from_unknown(unknown: $crate::ffi::com::Unknown) -> Self {
                    Self(<$base as $crate::ffi::com::Interface>::from_unknown(unknown))
                }

                fn unknown(&self) -> &$crate::ffi::com::Unknown {
                    $crate::ffi::com::Interface::unknown(&self.0)
                }
            }

            #[allow(non_snake_case, reason = "the methods keep the names of the headers")]
            #[allow(clippy::too_many_arguments, reason = "the arguments of the headers")]
            impl $name {$(
                unsafe fn $method(&self, $($arg: $ty),*) $(-> $ret)? {
                    type Method = unsafe extern "system" fn(
                        *mut std::ffi::c_void, $($ty),*
                    ) $(-> $ret)?;
                    let this = $crate::ffi::com::Interface::unknown(self);
                    // SAFETY: the binding check compares the slot and the
                    // arguments of this method with the headers.
                    let method: Method = unsafe { this.method($slot) };
                    // SAFETY: the caller keeps the conditions of the method.
                    unsafe { method(this.as_raw(), $($arg),*) }
                }
            )*}
        )*
    };
}

macro_rules! interfaces {
    (@size) => { 0 };
    (@size $ret:ty) => { size_of::<$ret>() };
    ($(
        interface $name:ident: $base:ty = $iid:literal {$(
            $slot:literal => fn $method:ident($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty)?;
        )*}
    )*) => {
        $crate::ffi::macros::interface_types! {$(
            interface $name: $base = $iid {$(
                $slot => fn $method($($arg: $ty),*) $(-> $ret)?;
            )*}
        )*}

        #[cfg(test)]
        pub(super) fn interfaces() -> Vec<$crate::ffi::checks::InterfaceItem> {
            use $crate::ffi::checks::{CValue, InterfaceItem, Method};
            vec![$(
                InterfaceItem {
                    name: stringify!($name),
                    iid: <$name as $crate::ffi::com::Interface>::IID,
                    methods: vec![$(
                        Method {
                            name: stringify!($method),
                            slot: $slot,
                            arguments: vec![$(<$ty as CValue>::value()),*],
                            returned: $crate::ffi::macros::interfaces!(@size $($ret)?),
                        },
                    )*],
                },
            )*]
        }
    };
}

pub(super) use {constants, functions, interface_types, interfaces, structs};
