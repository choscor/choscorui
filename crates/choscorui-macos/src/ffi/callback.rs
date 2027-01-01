use super::class::{AnyClass, Obj, Sel, lookup_class};
use super::encode::{Bool, Encode};
use super::foundation::{AUTORELEASE, NSObject};
use super::geometry::{NSPoint, NSRange, NSRect};
use super::retained::Retained;
use super::runtime;
use crate::Error;
use std::ffi::{CStr, CString};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::NonNull;
use std::sync::OnceLock;

#[cfg(test)]
#[derive(Clone, Copy, Debug)]
pub(crate) enum Origin {
    Super(&'static CStr),
    Protocol(&'static CStr),
    Own,
}

pub(crate) type EncodeFn = fn(&mut String);

pub(crate) struct Method {
    pub(in crate::ffi) selector: &'static CStr,
    pub(in crate::ffi) imp: *const (),
    pub(in crate::ffi) encode: EncodeFn,
    #[cfg(test)]
    pub(in crate::ffi) origin: Origin,
    #[cfg(test)]
    pub(in crate::ffi) signature: fn() -> crate::ffi::header::Signature,
}

impl Method {
    pub(in crate::ffi) fn encoding(&self) -> String {
        let mut out = String::new();
        (self.encode)(&mut out);
        out
    }

    #[cfg(test)]
    pub(in crate::ffi) fn is_own(&self) -> bool {
        matches!(self.origin, Origin::Own)
    }
}

pub(crate) trait MethodArgs {
    fn encode(out: &mut String);
}

macro_rules! method_args {
    ($($arg:ident),*) => {
        impl<$($arg: Encode),*> MethodArgs for ($($arg,)*) {
            fn encode(_out: &mut String) {
                $($arg::encode(_out);)*
            }
        }
    };
}

method_args!();
method_args!(A0);
method_args!(A0, A1);
method_args!(A0, A1, A2);

pub(in crate::ffi) fn method_encoding<R: Encode, A: MethodArgs>(out: &mut String) {
    R::encode(out);
    out.push_str("@:");
    A::encode(out);
}

pub(crate) struct ClassDef {
    pub(in crate::ffi) name: &'static CStr,
    pub(in crate::ffi) superclass: &'static CStr,
    pub(in crate::ffi) protocols: &'static [&'static CStr],
    pub(in crate::ffi) methods: &'static [Method],
}

#[cfg(test)]
pub(crate) struct ClassEntry {
    pub(crate) register: fn() -> Result<(), Error>,
    pub(crate) definition: fn() -> ClassDef,
}

pub(in crate::ffi) fn define(class: ClassDef) -> Result<(), Error> {
    let superclass = lookup_class(class.superclass).ok_or(Error::AppKitUnavailable)?;
    let protocols = class
        .protocols
        .iter()
        .map(|name| runtime::get_protocol(name).ok_or(Error::AppKitUnavailable))
        .collect::<Result<Vec<_>, _>>()?;
    let new = runtime::allocate_class(superclass, class.name).ok_or(Error::AppKitUnavailable)?;
    let complete = protocols
        .into_iter()
        .all(|protocol| runtime::add_protocol(new, protocol))
        && class.methods.iter().all(|method| add_method(new, method));
    if !complete {
        // SAFETY: `new` is the class pair allocated above. It is not
        // registered, so it has no instances and no subclasses.
        unsafe { runtime::dispose_class(new) };
        return Err(Error::AppKitUnavailable);
    }
    runtime::register_class(new);
    Ok(())
}

fn add_method(class: &AnyClass, method: &Method) -> bool {
    let Ok(types) = CString::new(method.encoding()) else {
        return false;
    };
    let types: &'static CStr = Box::leak(types.into_boxed_c_str());
    // SAFETY: `define_classes!` builds `imp` and `encoding` from one list of
    // argument and return types, so the trampoline matches `types`.
    unsafe { runtime::add_method(class, Sel::register(method.selector), method.imp, types) }
}

pub(crate) trait CallbackRet {
    type Raw: Encode;
    fn into_raw(self) -> Self::Raw;
}

macro_rules! plain_return {
    ($($ty:ty),* $(,)?) => {$(
        impl CallbackRet for $ty {
            type Raw = $ty;
            fn into_raw(self) -> Self::Raw {
                self
            }
        }
    )*};
}

plain_return!((), usize, isize, NSPoint, NSRange, NSRect);

impl CallbackRet for bool {
    type Raw = Bool;
    fn into_raw(self) -> Self::Raw {
        Bool::new(self)
    }
}

impl<C> CallbackRet for Option<Retained<C>> {
    type Raw = ReturnedObject<C>;
    fn into_raw(self) -> Self::Raw {
        ReturnedObject(self.map(|object| {
            AUTORELEASE.send(object.cast(), ());
            object.into_raw()
        }))
    }
}

#[repr(transparent)]
pub(crate) struct ReturnedObject<C>(Option<NonNull<Obj<C>>>);

impl<C> Encode for ReturnedObject<C> {
    fn encode(out: &mut String) {
        out.push('@');
    }
}

impl<T: Encode> Encode for Option<&mut T> {
    fn encode(out: &mut String) {
        out.push('^');
        T::encode(out);
    }
}

pub(in crate::ffi) fn guard<C, R: CallbackRet>(
    this: &Obj<C>,
    selector: Sel,
    fallback: R,
    handler: impl FnOnce() -> R,
) -> R::Raw {
    match catch_unwind(AssertUnwindSafe(handler)) {
        Ok(result) => result.into_raw(),
        Err(_) => {
            report_method_panic(this.cast(), selector);
            fallback.into_raw()
        }
    }
}

#[cold]
#[inline(never)]
fn report_method_panic(object: &Obj<NSObject>, selector: Sel) {
    report_panic(&format!(
        "-[{} {}]",
        runtime::class_name(object),
        runtime::selector_name(selector)
    ));
}

pub(in crate::ffi) fn register_once(
    cell: &OnceLock<Result<(), Error>>,
    definition: fn() -> ClassDef,
) -> Result<(), Error> {
    *cell.get_or_init(|| define(definition()))
}

#[cold]
#[inline(never)]
pub(in crate::ffi) fn report_panic(callback: &str) {
    eprintln!("choscorui-macos: {callback} panicked; the callback returned its fallback");
}

macro_rules! define_classes {
    ($(
        $class:ident : $superclass:ident, adopts [$($protocol:ident),* $(,)?] {
            $(
                $origin:ident $(($marker:ident))? $selector:literal
                ($($arg:ident : $ty:ty),* $(,)?) $(-> $ret:ty = $fallback:expr)?
                => $handler:path;
            )*
        }
    )*) => {
        $(
            impl $class {
                pub(crate) fn register() -> Result<(), $crate::Error> {
                    static CLASS: ::std::sync::OnceLock<Result<(), $crate::Error>> =
                        ::std::sync::OnceLock::new();
                    $crate::ffi::callback::register_once(&CLASS, Self::definition)
                }

                pub(in crate::ffi) fn definition() -> $crate::ffi::callback::ClassDef {
                    $crate::ffi::callback::ClassDef {
                        name: <Self as $crate::ffi::class::Receiver>::NAME,
                        superclass: <$superclass as $crate::ffi::class::Receiver>::NAME,
                        protocols: &[$(<$protocol as $crate::ffi::class::Receiver>::NAME),*],
                        methods: const { &[$($crate::ffi::callback::Method {
                            selector: $selector,
                            imp: {
                                extern "C" fn trampoline(
                                    this: &$crate::ffi::class::Obj<$class>,
                                    selector: $crate::ffi::class::Sel,
                                    $($arg: $ty),*
                                ) -> <$crate::ffi::callback::define_classes!(@ret $($ret)?)
                                    as $crate::ffi::callback::CallbackRet>::Raw
                                {
                                    $crate::ffi::callback::guard(
                                        this,
                                        selector,
                                        $crate::ffi::callback::define_classes!(@fallback $($fallback)?),
                                        || $handler(this $(, $arg)*),
                                    )
                                }
                                trampoline as *const ()
                            },
                            encode: $crate::ffi::callback::method_encoding::<
                                <$crate::ffi::callback::define_classes!(@ret $($ret)?)
                                    as $crate::ffi::callback::CallbackRet>::Raw,
                                ($($ty,)*),
                            >,
                            #[cfg(test)]
                            origin: $crate::ffi::callback::define_classes!(@origin $origin $(($marker))?),
                            #[cfg(test)]
                            signature: $crate::ffi::header::signature::<
                                ($($ty,)*),
                                $crate::ffi::callback::define_classes!(@ret $($ret)?),
                            >,
                        }),*] },
                    }
                }
            }
        )*

        #[cfg(test)]
        pub(crate) const CLASSES: &[$crate::ffi::callback::ClassEntry] = &[$(
            $crate::ffi::callback::ClassEntry {
                register: $class::register,
                definition: $class::definition,
            }
        ),*];
    };
    (@ret) => { () };
    (@ret $ret:ty) => { $ret };
    (@fallback) => { () };
    (@fallback $fallback:expr) => { $fallback };
    (@origin Super($marker:ident)) => {
        $crate::ffi::callback::Origin::Super(<$marker as $crate::ffi::class::Receiver>::NAME)
    };
    (@origin Protocol($marker:ident)) => {
        $crate::ffi::callback::Origin::Protocol(<$marker as $crate::ffi::class::Receiver>::NAME)
    };
    (@origin Own) => {
        $crate::ffi::callback::Origin::Own
    };
}
pub(crate) use define_classes;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffi::class::objc_class;
    use crate::ffi::foundation::NSObject;
    use crate::ffi::msg::Msg;
    use crate::ffi::retained::alloc_init;
    use crate::ffi::{Obj, Pool};

    objc_class!(ChoscoruiV2PanickingTarget: NSObject);

    fn panicking_value(_: &Obj<ChoscoruiV2PanickingTarget>) -> isize {
        panic!("a deliberate panic in a callback");
    }

    fn panicking_flag(_: &Obj<ChoscoruiV2PanickingTarget>, _: Bool) -> bool {
        panic!("a deliberate panic in a callback");
    }

    define_classes! {
        ChoscoruiV2PanickingTarget: NSObject, adopts [] {
            Own c"choscoruiPanickingValue" () -> isize = -1 => panicking_value;
            Own c"choscoruiPanickingFlag:" (flag: Bool) -> bool = true => panicking_flag;
        }
    }

    const PANICKING_VALUE: Msg<ChoscoruiV2PanickingTarget, (), isize> =
        Msg::instance(c"choscoruiPanickingValue");
    const PANICKING_FLAG: Msg<ChoscoruiV2PanickingTarget, (bool,), bool> =
        Msg::instance(c"choscoruiPanickingFlag:");

    #[test]
    fn a_panicking_callback_returns_its_fallback() {
        let _pool = Pool::new().unwrap();
        for class in CLASSES {
            (class.register)().unwrap();
        }
        let target = alloc_init::<ChoscoruiV2PanickingTarget>().unwrap();
        assert_eq!(PANICKING_VALUE.send(&target, ()), -1);
        assert!(PANICKING_FLAG.send(&target, (false,)));
    }

    #[test]
    fn encodings_come_from_the_rust_types() {
        let definition = ChoscoruiV2PanickingTarget::definition();
        let encodings: Vec<String> = definition.methods.iter().map(Method::encoding).collect();
        let flag = if cfg!(target_arch = "aarch64") {
            "B@:B"
        } else {
            "c@:c"
        };
        assert_eq!(encodings, ["q@:", flag]);
        assert_eq!(definition.superclass, c"NSObject");
    }
}
