#[cfg(test)]
use super::cf::{CfRetained, CfType};
#[cfg(test)]
use super::class::Sel;
#[cfg(test)]
use super::encode::Bool;
#[cfg(test)]
use std::ptr::NonNull;

#[cfg(test)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Shape {
    Void,
    Pointer,
    Signed(usize),
    Unsigned(usize),
    Float(usize),
    Struct(&'static str, usize),
    Opaque(&'static str),
    Array(usize),
}

#[cfg(test)]
pub(crate) trait CShape {
    const SHAPE: Shape;
    const OWNED: bool = false;
}

#[cfg(test)]
macro_rules! number_shape {
    ($kind:ident: $($ty:ty),*) => {$(
        impl CShape for $ty {
            const SHAPE: Shape = Shape::$kind(size_of::<$ty>());
        }
    )*};
}

#[cfg(test)]
number_shape!(Signed: i8, i16, i32, i64, isize);
#[cfg(test)]
number_shape!(Unsigned: u8, u16, u32, u64, usize, bool);
#[cfg(test)]
number_shape!(Float: f32, f64);

#[cfg(test)]
impl CShape for () {
    const SHAPE: Shape = Shape::Void;
}

#[cfg(test)]
impl CShape for Bool {
    const SHAPE: Shape = if cfg!(target_arch = "aarch64") {
        Shape::Unsigned(1)
    } else {
        Shape::Signed(1)
    };
}

#[cfg(test)]
macro_rules! pointer_shape {
    ($(<$($param:ident),*> $ty:ty),* $(,)?) => {$(
        impl<$($param: ?Sized),*> CShape for $ty {
            const SHAPE: Shape = Shape::Pointer;
        }
    )*};
}

#[cfg(test)]
pointer_shape!(
    <T> *const T,
    <T> *mut T,
    <T> &T,
    <T> Option<&T>,
    <T> &mut T,
    <T> Option<&mut T>,
    <T> NonNull<T>,
    <T> Option<NonNull<T>>,
    <> Sel,
    <> Option<Sel>,
);

#[cfg(test)]
impl<T: CfType> CShape for Option<CfRetained<T>> {
    const SHAPE: Shape = Shape::Pointer;
    const OWNED: bool = true;
}

#[cfg(test)]
impl<C> CShape for Option<super::retained::Retained<C>> {
    const SHAPE: Shape = Shape::Pointer;
    const OWNED: bool = true;
}

#[cfg(test)]
impl<T, const N: usize> CShape for [T; N] {
    const SHAPE: Shape = Shape::Array(size_of::<[T; N]>());
}

#[cfg(test)]
macro_rules! function_shape {
    ($($arg:ident),*) => {
        impl<R $(, $arg)*> CShape for unsafe extern "C" fn($($arg),*) -> R {
            const SHAPE: Shape = Shape::Pointer;
        }
        impl<R $(, $arg)*> CShape for Option<unsafe extern "C" fn($($arg),*) -> R> {
            const SHAPE: Shape = Shape::Pointer;
        }
    };
}

#[cfg(test)]
function_shape!(A0);
#[cfg(test)]
function_shape!(A0, A1);
#[cfg(test)]
function_shape!(A0, A1, A2);

#[cfg(test)]
#[derive(Debug)]
pub(crate) enum CItem {
    Static {
        name: &'static str,
        shape: Shape,
    },
    Function {
        name: &'static str,
        args: &'static [Shape],
        ret: Shape,
        owned: bool,
    },
}

#[cfg(test)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct SdkConst {
    pub(crate) name: &'static str,
    pub(crate) sdk: &'static str,
    pub(crate) value: i128,
}

#[cfg(test)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct CStruct {
    pub(crate) name: &'static str,
    pub(crate) size: usize,
    pub(crate) align: usize,
    pub(crate) fields: &'static [(&'static str, usize)],
}

macro_rules! c_functions {
    (
        $(#[link($($link:tt)*)])?
        $(statics {$(
            $(#[cfg($static_cfg:meta)])*
            $static_vis:vis $static_safety:ident static $static:ident : $static_ty:ty;
        )*})?
        functions {$(
            $(#[cfg($cfg:meta)])*
            $vis:vis $safety:ident fn $name:ident($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty)?;
        )*}
    ) => {
        $(#[link($($link)*)])?
        unsafe extern "C-unwind" {
            $($(
                $(#[cfg($static_cfg)])*
                $static_vis $static_safety static $static: $static_ty;
            )*)?
            $(
                $(#[cfg($cfg)])*
                $vis $safety fn $name($($arg: $ty),*) $(-> $ret)?;
            )*
        }

        #[cfg(test)]
        pub(crate) fn c_items() -> Vec<$crate::ffi::sdk::CItem> {
            use $crate::ffi::sdk::{CItem, CShape};
            let mut items = Vec::new();
            $($(
                $(#[cfg($static_cfg)])*
                items.push(CItem::Static {
                    name: stringify!($static),
                    shape: <$static_ty as CShape>::SHAPE,
                });
            )*)?
            $(
                $(#[cfg($cfg)])*
                items.push(CItem::Function {
                    name: stringify!($name),
                    args: const { &[$(<$ty as CShape>::SHAPE),*] },
                    ret: <$crate::ffi::sdk::c_functions!(@ret $($ret)?) as CShape>::SHAPE,
                    owned: <$crate::ffi::sdk::c_functions!(@ret $($ret)?) as CShape>::OWNED,
                });
            )*
            items
        }
    };
    (@ret) => { () };
    (@ret $ret:ty) => { $ret };
}
pub(crate) use c_functions;

macro_rules! sdk_const {
    ($(
        $(#[doc = $doc:literal])*
        $vis:vis $name:ident : $ty:ty = $value:expr, sdk = $($sdk:ident)|+;
    )*) => {
        $(
            $(#[doc = $doc])*
            $vis const $name: $ty = $value;
        )*

        #[cfg(test)]
        pub(crate) const SDK_CONSTS: &[$crate::ffi::sdk::SdkConst] = &[$(
            $crate::ffi::sdk::SdkConst {
                name: stringify!($name),
                sdk: stringify!($($sdk)|+),
                value: $name as i128,
            }
        ),*];
    };
}
pub(crate) use sdk_const;

macro_rules! ffi_struct {
    ($(
        $(#[$meta:meta])*
        $vis:vis struct $name:ident = $c_name:ident {$(
            $(#[$field_meta:meta])*
            $field_vis:vis $field:ident $(as $c_field:ident)? : $field_ty:ty
        ),* $(,)?}
    )*) => {
        $(
            $(#[$meta])*
            #[repr(C)]
            $vis struct $name {$(
                $(#[$field_meta])*
                $field_vis $field: $field_ty,
            )*}

            #[cfg(test)]
            impl $crate::ffi::sdk::CShape for $name {
                const SHAPE: $crate::ffi::sdk::Shape =
                    $crate::ffi::sdk::Shape::Struct(stringify!($c_name), size_of::<$name>());
            }
        )*

        #[cfg(test)]
        pub(crate) const STRUCTS: &[$crate::ffi::sdk::CStruct] = &[$(
            $crate::ffi::sdk::CStruct {
                name: stringify!($c_name),
                size: size_of::<$name>(),
                align: align_of::<$name>(),
                fields: &[$((
                    $crate::ffi::sdk::ffi_struct!(@field $field $($c_field)?),
                    ::std::mem::offset_of!($name, $field),
                )),*],
            }
        ),*];
    };
    (@field $field:ident) => { stringify!($field) };
    (@field $field:ident $c_field:ident) => { stringify!($c_field) };
}
pub(crate) use ffi_struct;
