macro_rules! libraries {
    ($(
        $(#[$meta:meta])*
        $vis:vis struct $table:ident {
            library: $library:literal,
            sonames: [$($soname:literal),+ $(,)?],
            headers: [$($header:literal),* $(,)?],
            pkg_config: $pkg:literal,
            package: $package:literal,
            functions {$(
                $(#[$fmeta:meta])*
                fn $name:ident($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty)?;
            )*}
            $(optional {$(
                $(#[$ometa:meta])*
                fn $oname:ident($($oarg:ident : $oty:ty),* $(,)?) $(-> $oret:ty)?;
            )*})?
            $(variadic {$(
                $(#[$vmeta:meta])*
                fn $vname:ident($($varg:ident : $vty:ty),* $(,)?) $(-> $vret:ty)?;
            )*})?
        }
    )*) => {$(
        $(#[$meta])*
        #[allow(non_snake_case, reason = "the fields keep the C symbol names")]
        $vis struct $table {
            $(
                $(#[$fmeta])*
                pub(crate) $name: unsafe extern "C" fn($($ty),*) $(-> $ret)?,
            )*
            $($(
                $(#[$ometa])*
                pub(crate) $oname: Option<unsafe extern "C" fn($($oty),*) $(-> $oret)?>,
            )*)?
            $($(
                $(#[$vmeta])*
                pub(crate) $vname: unsafe extern "C" fn($($vty,)* ...) $(-> $vret)?,
            )*)?
        }

        impl $table {
            pub(crate) const LIBRARY: $crate::ffi::dl::Library = $crate::ffi::dl::Library {
                name: $library,
                sonames: &[$($soname),+],
                headers: &[$($header),*],
                pkg_config: $pkg,
                package: $package,
            };

            pub(crate) fn get() -> Result<&'static Self, $crate::ffi::dl::LoadError> {
                static TABLE: std::sync::OnceLock<Result<$table, $crate::ffi::dl::LoadError>> =
                    std::sync::OnceLock::new();
                TABLE.get_or_init(Self::load).as_ref().map_err(Clone::clone)
            }

            #[allow(dead_code, reason = "not every library is probed by name")]
            pub(crate) fn available() -> bool {
                Self::get().is_ok()
            }

            fn load() -> Result<Self, $crate::ffi::dl::LoadError> {
                let handle = $crate::ffi::dl::Handle::open(&Self::LIBRARY)?;
                Ok(Self {
                    $(
                        $name: {
                            let symbol = handle.address(
                                &Self::LIBRARY,
                                concat!(stringify!($name), "\0"),
                            )?;
                            // SAFETY: the symbol is the C function of this
                            // name, and the binding check compares the
                            // declared signature with its header.
                            unsafe {
                                $crate::ffi::dl::function::<
                                    unsafe extern "C" fn($($ty),*) $(-> $ret)?,
                                >(symbol)
                            }
                        },
                    )*
                    $($(
                        $oname: match handle.address(
                            &Self::LIBRARY,
                            concat!(stringify!($oname), "\0"),
                        ) {
                            // SAFETY: as for the required symbols above.
                            Ok(symbol) => Some(unsafe {
                                $crate::ffi::dl::function::<
                                    unsafe extern "C" fn($($oty),*) $(-> $oret)?,
                                >(symbol)
                            }),
                            Err(_) => None,
                        },
                    )*)?
                    $($(
                        $vname: {
                            let symbol = handle.address(
                                &Self::LIBRARY,
                                concat!(stringify!($vname), "\0"),
                            )?;
                            // SAFETY: as for the required symbols above.
                            unsafe {
                                $crate::ffi::dl::function::<
                                    unsafe extern "C" fn($($vty,)* ...) $(-> $vret)?,
                                >(symbol)
                            }
                        },
                    )*)?
                })
            }

            #[cfg(test)]
            pub(crate) fn check_items() -> $crate::ffi::checks::LibraryItems {
                use $crate::ffi::ctype::CType;
                let mut functions = Vec::new();
                $(
                    functions.push($crate::ffi::checks::FunctionItem {
                        name: stringify!($name),
                        ret: <$crate::ffi::macros::libraries!(@ret $($ret)?) as CType>::spelling(),
                        args: vec![$(<$ty as CType>::spelling()),*],
                        variadic: false,
                        typedef: None,
                    });
                )*
                $($(
                    functions.push($crate::ffi::checks::FunctionItem {
                        name: stringify!($oname),
                        ret: <$crate::ffi::macros::libraries!(@ret $($oret)?) as CType>::spelling(),
                        args: vec![$(<$oty as CType>::spelling()),*],
                        variadic: false,
                        typedef: None,
                    });
                )*)?
                $($(
                    functions.push($crate::ffi::checks::FunctionItem {
                        name: stringify!($vname),
                        ret: <$crate::ffi::macros::libraries!(@ret $($vret)?) as CType>::spelling(),
                        args: vec![$(<$vty as CType>::spelling()),*],
                        variadic: true,
                        typedef: None,
                    });
                )*)?
                $crate::ffi::checks::LibraryItems {
                    library: Self::LIBRARY,
                    functions,
                }
            }
        }
    )*};
    (@ret) => { () };
    (@ret $ret:ty) => { $ret };
}

macro_rules! libc_functions {
    (
        headers: [$($header:literal),* $(,)?];
        $(
            $(#[$meta:meta])*
            $vis:vis fn $name:ident($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty)?;
        )*
    ) => {
        unsafe extern "C" {
            $(
                $(#[$meta])*
                $vis fn $name($($arg: $ty),*) $(-> $ret)?;
            )*
        }

        #[cfg(test)]
        pub(crate) fn check_items() -> $crate::ffi::checks::LibraryItems {
            use $crate::ffi::ctype::CType;
            $crate::ffi::checks::LibraryItems {
                library: $crate::ffi::dl::Library {
                    name: "libc",
                    sonames: &["libc.so.6"],
                    headers: &[$($header),*],
                    pkg_config: "",
                    package: "libc6-dev",
                },
                functions: vec![$(
                    $crate::ffi::checks::FunctionItem {
                        name: stringify!($name),
                        ret: <$crate::ffi::macros::libc_functions!(@ret $($ret)?) as CType>::spelling(),
                        args: vec![$(<$ty as CType>::spelling()),*],
                        variadic: false,
                        typedef: None,
                    },
                )*],
            }
        }
    };
    (@ret) => { () };
    (@ret $ret:ty) => { $ret };
}

macro_rules! ffi_struct {
    ($(
        $(#[$meta:meta])*
        $vis:vis struct $name:ident = $cname:literal {
            $(
                $(#[$fmeta:meta])*
                $fvis:vis $field:ident : $fty:ty,
            )*
        }
    )*) => {$(
        $(#[$meta])*
        #[repr(C)]
        #[derive(Clone, Copy, Debug)]
        $vis struct $name {
            $(
                $(#[$fmeta])*
                $fvis $field: $fty,
            )*
        }

        #[cfg(test)]
        impl $crate::ffi::ctype::CType for $name {
            fn spelling() -> String {
                $cname.to_owned()
            }
        }

        impl $name {
            #[cfg(test)]
            pub(crate) fn layout() -> $crate::ffi::checks::StructItem {
                $crate::ffi::checks::StructItem {
                    name: $cname,
                    size: size_of::<Self>(),
                    fields: vec![$(
                        (
                            $crate::ffi::checks::c_field(stringify!($field)),
                            std::mem::offset_of!(Self, $field),
                            size_of::<$fty>(),
                        ),
                    )*],
                }
            }
        }
    )*};
}

macro_rules! ffi_union {
    ($(
        $(#[$meta:meta])*
        $vis:vis union $name:ident = $cname:literal {
            $(
                $(#[$fmeta:meta])*
                $fvis:vis $field:ident : $fty:ty,
            )*
        }
    )*) => {$(
        $(#[$meta])*
        #[repr(C)]
        #[derive(Clone, Copy)]
        $vis union $name {
            $(
                $(#[$fmeta])*
                $fvis $field: $fty,
            )*
        }

        #[cfg(test)]
        impl $crate::ffi::ctype::CType for $name {
            fn spelling() -> String {
                $cname.to_owned()
            }
        }

        impl $name {
            #[cfg(test)]
            pub(crate) fn layout() -> $crate::ffi::checks::StructItem {
                $crate::ffi::checks::StructItem {
                    name: $cname,
                    size: size_of::<Self>(),
                    fields: vec![$(
                        (
                            $crate::ffi::checks::c_field(stringify!($field)),
                            std::mem::offset_of!(Self, $field),
                            size_of::<$fty>(),
                        ),
                    )*],
                }
            }
        }
    )*};
}

macro_rules! opaque_types {
    ($($(#[$meta:meta])* $vis:vis $name:ident = $cname:literal;)*) => {$(
        $(#[$meta])*
        #[repr(C)]
        $vis struct $name {
            _data: [u8; 0],
            _marker: std::marker::PhantomData<(*mut u8, std::marker::PhantomPinned)>,
        }

        #[cfg(test)]
        impl $crate::ffi::ctype::CType for $name {
            fn spelling() -> String {
                $cname.to_owned()
            }
        }
    )*};
}

macro_rules! ffi_enum {
    ($(
        $(#[$meta:meta])*
        $vis:vis enum $name:ident: $repr:ty = $cname:literal {
            $($(#[$cmeta:meta])* $constant:ident = $value:expr,)*
        }
    )*) => {$(
        $(#[$meta])*
        #[repr(transparent)]
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
        $vis struct $name(pub(crate) $repr);

        #[allow(dead_code, reason = "the table lists every value of the C enum that the crate may use")]
        impl $name {
            $($(#[$cmeta])* pub(crate) const $constant: Self = Self($value);)*
        }

        #[cfg(test)]
        impl $crate::ffi::ctype::CType for $name {
            fn spelling() -> String {
                $cname.to_owned()
            }
        }

        impl $name {
            #[cfg(test)]
            pub(crate) fn constants() -> Vec<$crate::ffi::checks::ConstItem> {
                vec![$($crate::ffi::checks::ConstItem {
                    name: stringify!($constant),
                    value: i128::from(Self::$constant.0),
                }),*]
            }
        }
    )*};
}

macro_rules! c_consts {
    (
        $(#[$tmeta:meta])*
        $tvis:vis fn $table:ident;
        $($(#[$meta:meta])* $vis:vis const $name:ident: $ty:ty = $value:expr $(=> $cname:literal)?;)*
    ) => {
        $($(#[$meta])* $vis const $name: $ty = $value;)*

        $(#[$tmeta])*
        #[cfg(test)]
        $tvis fn $table() -> Vec<$crate::ffi::checks::ConstItem> {
            vec![$($crate::ffi::checks::ConstItem {
                name: $crate::ffi::macros::c_consts!(@name $name $($cname)?),
                value: i128::from($name),
            }),*]
        }
    };
    (@name $name:ident) => { stringify!($name) };
    (@name $name:ident $cname:literal) => { $cname };
}

macro_rules! lookup_functions {
    (
        $(#[$meta:meta])*
        $vis:vis struct $table:ident in $library:ident {$(
            $(#[$fmeta:meta])*
            fn $name:ident($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty)? = $typedef:literal;
        )*}
    ) => {
        $(#[$meta])*
        #[allow(non_snake_case, reason = "the fields keep the C symbol names")]
        #[derive(Clone, Copy)]
        $vis struct $table {
            $(
                $(#[$fmeta])*
                pub(crate) $name: Option<unsafe extern "C" fn($($ty),*) $(-> $ret)?>,
            )*
        }

        impl $table {
            /// # Safety
            ///
            /// A non-null address that `lookup` returns for a name is the
            /// C function of that name.
            pub(crate) unsafe fn load(lookup: impl Fn(&'static str) -> *mut $crate::ffi::ctypes::c_void) -> Self {
                Self {
                    $(
                        $name: {
                            let symbol = lookup(concat!(stringify!($name), "\0"));
                            if symbol.is_null() {
                                None
                            } else {
                                // SAFETY: the caller guarantees the function
                                // of the name, and the binding check compares
                                // the declared signature with its typedef.
                                Some(unsafe {
                                    $crate::ffi::dl::function::<
                                        unsafe extern "C" fn($($ty),*) $(-> $ret)?,
                                    >(symbol)
                                })
                            }
                        },
                    )*
                }
            }

            #[cfg(test)]
            pub(crate) fn check_items() -> $crate::ffi::checks::LibraryItems {
                use $crate::ffi::ctype::CType;
                $crate::ffi::checks::LibraryItems {
                    library: $library::LIBRARY,
                    functions: vec![$(
                        $crate::ffi::checks::FunctionItem {
                            name: stringify!($name),
                            ret: <$crate::ffi::macros::lookup_functions!(@ret $($ret)?) as CType>::spelling(),
                            args: vec![$(<$ty as CType>::spelling()),*],
                            variadic: false,
                            typedef: Some($typedef),
                        },
                    )*],
                }
            }
        }
    };
    (@ret) => { () };
    (@ret $ret:ty) => { $ret };
}

macro_rules! callback {
    ($(
        $(#[$meta:meta])*
        $vis:vis fn $name:ident($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty)?
            [boundary $boundary:literal, fallback $fallback:expr]
        $body:block
    )*) => {$(
        $(#[$meta])*
        $vis unsafe extern "C" fn $name($($arg: $ty),*) $(-> $ret)? {
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| $body)) {
                Ok(value) => value,
                Err(_) => {
                    $crate::ffi::report_callback_panic($boundary);
                    $fallback
                }
            }
        }
    )*};
}

pub(crate) use {
    c_consts, callback, ffi_enum, ffi_struct, ffi_union, libc_functions, libraries,
    lookup_functions, opaque_types,
};
