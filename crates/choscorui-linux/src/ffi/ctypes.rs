pub(crate) use std::ffi::c_void;

pub(crate) type CInt = i32;
pub(crate) type CUint = u32;
pub(crate) type CLong = i64;
pub(crate) type CUlong = u64;

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct CChar(pub(crate) std::ffi::c_char);
